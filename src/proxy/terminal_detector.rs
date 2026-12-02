use serde_json::Value;

use super::adapters::UpstreamFormat;
use super::responses_transport::{ResponsesTransportDecoder, ResponsesTransportItem};

const MAX_TERMINAL_EVENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_OPENAI_RESPONSES_TERMINAL_EVENT_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TerminalDetectorError {
    EventTooLarge,
    Protocol(String),
}

impl TerminalDetectorError {
    pub(super) fn proxy_message(&self, max_event_bytes: usize) -> String {
        match self {
            Self::EventTooLarge => {
                format!("Upstream terminal event exceeded the {max_event_bytes} byte limit")
            }
            Self::Protocol(message) => message.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UpstreamTerminal {
    Completed,
    Incomplete,
    Failed,
}

#[derive(Debug)]
pub(super) struct UpstreamTerminalDetector {
    format: UpstreamFormat,
    pending: Vec<u8>,
    terminal: Option<UpstreamTerminal>,
    chat_failure: Option<&'static str>,
    chat_length: bool,
    chat_has_output: bool,
    gemini_candidates: Option<super::gemini_semantics::GeminiTerminal>,
    gemini_failure: Option<String>,
    max_event_bytes: usize,
    responses: Option<ResponsesTransportDecoder>,
    timing: Option<super::request_timing::ForwardTiming>,
}

impl UpstreamTerminalDetector {
    pub(super) fn new(format: UpstreamFormat) -> Self {
        let max_event_bytes = match format {
            UpstreamFormat::OpenAiResponses => MAX_OPENAI_RESPONSES_TERMINAL_EVENT_BYTES,
            _ => MAX_TERMINAL_EVENT_BYTES,
        };
        Self {
            format,
            timing: None,
            pending: Vec::new(),
            terminal: None,
            chat_failure: None,
            chat_length: false,
            chat_has_output: false,
            gemini_candidates: None,
            gemini_failure: None,
            max_event_bytes,
            responses: (format == UpstreamFormat::OpenAiResponses).then(|| {
                ResponsesTransportDecoder::new(
                    MAX_TERMINAL_EVENT_BYTES,
                    MAX_OPENAI_RESPONSES_TERMINAL_EVENT_BYTES,
                )
            }),
        }
    }

    pub(super) fn set_timing(&mut self, timing: Option<super::request_timing::ForwardTiming>) {
        self.timing = timing;
    }

    pub(super) fn timing(&self) -> Option<super::request_timing::ForwardTiming> {
        self.timing.clone()
    }

    pub(super) fn max_event_bytes(&self) -> usize {
        self.max_event_bytes
    }

    pub(super) fn terminal(&self) -> Option<UpstreamTerminal> {
        self.terminal
    }

    pub(super) fn observe_gemini_candidates(
        &mut self,
        v1internal_route: Option<super::ProxyRoute>,
    ) {
        self.gemini_candidates = Some(
            v1internal_route
                .map(super::gemini_semantics::GeminiTerminal::for_v1internal_route)
                .unwrap_or_default(),
        );
    }

    pub(super) fn generation_failure(&self) -> Option<&str> {
        self.chat_failure.or(self.gemini_failure.as_deref())
    }

    pub(super) fn generation_prelude_ready(&self) -> bool {
        self.chat_has_output
            || self.generation_failure().is_some()
            || self
                .gemini_candidates
                .as_ref()
                .is_some_and(|state| state.ready())
    }

    pub(super) fn finish(&mut self) -> Result<(), super::ProxyError> {
        // Apply the full event size limit at EOF. Chat requires a framed terminal.
        if self.responses.is_none() && self.terminal.is_none() {
            self.drain_events(true).map_err(|error| {
                super::ProxyError::bad_gateway(error.proxy_message(self.max_event_bytes))
            })?;
        }
        if self.gemini_candidates.is_none() || self.terminal.is_some() {
            return Ok(());
        }
        let tail = std::mem::take(&mut self.pending);
        if !tail.is_empty() {
            self.terminal = event_terminal(self, &tail);
        }
        let state = self
            .gemini_candidates
            .as_ref()
            .expect("Gemini candidate observer");
        if self.gemini_failure.is_some() {
            self.terminal = Some(UpstreamTerminal::Failed);
        } else if self.terminal.is_none() {
            state.validate()?;
            self.terminal = Some(if state.incomplete() {
                UpstreamTerminal::Incomplete
            } else {
                UpstreamTerminal::Completed
            });
        }
        Ok(())
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.pending
            .capacity()
            .saturating_add(
                self.gemini_candidates
                    .as_ref()
                    .map_or(0, |state| state.retained_bytes()),
            )
            .saturating_add(self.gemini_failure.as_ref().map_or(0, String::capacity))
            .saturating_add(
                self.responses
                    .as_ref()
                    .map_or(0, ResponsesTransportDecoder::retained_bytes),
            )
    }

    pub(super) fn push(&mut self, chunk: &[u8]) -> Result<(), TerminalDetectorError> {
        if self.terminal.is_some() {
            return Ok(());
        }
        if let Some(decoder) = self.responses.as_mut() {
            let items = decoder.push(chunk).map_err(|error| {
                if error.is_capacity() {
                    TerminalDetectorError::EventTooLarge
                } else {
                    TerminalDetectorError::Protocol(error.to_string())
                }
            })?;
            for item in items {
                let ResponsesTransportItem::Json {
                    declared_event,
                    value,
                } = item
                else {
                    continue;
                };
                if let Some(timing) = &self.timing {
                    timing.observe_responses_value(
                        &value,
                        declared_event.as_deref(),
                        &super::response_semantics::classify_value(&value),
                    );
                }
                if let Some(terminal) = declared_event
                    .as_deref()
                    .and_then(|event| declared_event_terminal(self.format, event))
                    .or_else(|| value_terminal(self.format, &value))
                {
                    self.terminal = Some(terminal);
                    break;
                }
            }
            return Ok(());
        }
        self.pending.extend_from_slice(chunk);
        self.drain_events(false)
    }

    fn drain_events(&mut self, finish: bool) -> Result<(), TerminalDetectorError> {
        while let Some((event_end, delimiter_len)) =
            super::sse_transport::next_event_boundary(&self.pending)
        {
            if event_end > self.max_event_bytes {
                return Err(TerminalDetectorError::EventTooLarge);
            }
            let event = self.pending[..event_end].to_vec();
            self.pending.drain(..event_end + delimiter_len);
            if let Some(terminal) = event_terminal(self, &event) {
                self.terminal = Some(terminal);
                self.pending.clear();
                return Ok(());
            }
        }
        let prefix = if finish {
            0
        } else {
            super::sse_transport::delimiter_prefix_len(&self.pending)
        };
        if self.pending.len().saturating_sub(prefix) > self.max_event_bytes {
            return Err(TerminalDetectorError::EventTooLarge);
        }
        Ok(())
    }
}

fn value_terminal(format: UpstreamFormat, value: &Value) -> Option<UpstreamTerminal> {
    if format != UpstreamFormat::OpenAiResponses
        && (value.get("error").is_some_and(|error| !error.is_null())
            || value.get("type").and_then(Value::as_str) == Some("error"))
    {
        return Some(UpstreamTerminal::Failed);
    }
    match format {
        UpstreamFormat::OpenAiResponses => {
            let event_type = value.get("type").and_then(Value::as_str);
            let status = value
                .get("response")
                .and_then(|response| response.get("status"))
                .or_else(|| value.get("status"))
                .and_then(Value::as_str);
            match event_type.or(status) {
                Some("response.completed" | "completed") => Some(UpstreamTerminal::Completed),
                Some("response.incomplete" | "incomplete") => Some(UpstreamTerminal::Incomplete),
                Some(
                    "response.failed" | "response.cancelled" | "response.canceled" | "failed"
                    | "cancelled" | "canceled",
                ) => Some(UpstreamTerminal::Failed),
                _ => None,
            }
        }
        UpstreamFormat::OpenAiChat => None,
        UpstreamFormat::AnthropicMessages => match value.get("type").and_then(Value::as_str) {
            Some("message_stop") => Some(UpstreamTerminal::Completed),
            Some("error") => Some(UpstreamTerminal::Failed),
            _ => None,
        },
        UpstreamFormat::GeminiNative => {
            gemini_terminal(value).then_some(UpstreamTerminal::Completed)
        }
    }
}

fn event_terminal(
    detector: &mut UpstreamTerminalDetector,
    event: &[u8],
) -> Option<UpstreamTerminal> {
    let format = detector.format;
    let Ok(text) = std::str::from_utf8(event) else {
        return None;
    };
    let mut declared_event = None;
    let data = super::sse_transport::lines_with_endings(text)
        .filter_map(|(line, _)| {
            if let Some(value) = sse_field(line, "event") {
                declared_event = Some(value.trim());
                None
            } else {
                sse_field(line, "data").map(str::trim_start)
            }
        })
        .collect::<Vec<_>>();
    let payload = if data.is_empty() {
        let text = text.trim();
        (text.starts_with('{') || text == "[DONE]").then_some(text.to_string())
    } else {
        Some(data.join("\n").trim().to_string())
    };
    if let Some(terminal) = declared_event.and_then(|event| declared_event_terminal(format, event))
    {
        return Some(terminal);
    }
    payload
        .as_deref()
        .and_then(|payload| payload_terminal(detector, payload))
}

fn declared_event_terminal(format: UpstreamFormat, event: &str) -> Option<UpstreamTerminal> {
    match format {
        UpstreamFormat::OpenAiResponses => match event {
            "response.completed" => Some(UpstreamTerminal::Completed),
            "response.incomplete" => Some(UpstreamTerminal::Incomplete),
            "response.failed" | "response.cancelled" | "response.canceled" => {
                Some(UpstreamTerminal::Failed)
            }
            _ => None,
        },
        UpstreamFormat::OpenAiChat => (event == "error").then_some(UpstreamTerminal::Failed),
        UpstreamFormat::AnthropicMessages => match event {
            "message_stop" => Some(UpstreamTerminal::Completed),
            "error" => Some(UpstreamTerminal::Failed),
            _ => None,
        },
        UpstreamFormat::GeminiNative => (event == "error").then_some(UpstreamTerminal::Failed),
    }
}

fn payload_terminal(
    detector: &mut UpstreamTerminalDetector,
    payload: &str,
) -> Option<UpstreamTerminal> {
    let format = detector.format;
    if payload == "[DONE]" {
        return (format == UpstreamFormat::OpenAiChat).then_some(
            if detector.chat_failure.is_some() {
                UpstreamTerminal::Failed
            } else if detector.chat_length {
                UpstreamTerminal::Incomplete
            } else {
                UpstreamTerminal::Completed
            },
        );
    }
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return None;
    };
    if format == UpstreamFormat::OpenAiChat {
        detector.chat_failure = detector
            .chat_failure
            .or_else(|| super::transforms::chat_choice_failure(&value));
        if let Some(choices) = value.get("choices").and_then(Value::as_array) {
            detector.chat_has_output |= choices
                .iter()
                .any(super::request_timing::chat_choice_has_output);
            detector.chat_length |= choices
                .iter()
                .any(|choice| choice["finish_reason"] == "length");
        }
    }
    if let Some(timing) = &detector.timing {
        match format {
            UpstreamFormat::AnthropicMessages => timing.observe_anthropic_value(&value),
            UpstreamFormat::GeminiNative => timing.observe_gemini_value(&value),
            UpstreamFormat::OpenAiChat => timing.observe_chat_value(&value),
            _ => {}
        }
    }
    if let Some(state) = detector.gemini_candidates.as_mut() {
        if value_terminal(format, &value) == Some(UpstreamTerminal::Failed) {
            return Some(UpstreamTerminal::Failed);
        }
        if detector.gemini_failure.is_none() {
            if let Err(error) = state.observe(value.get("response").unwrap_or(&value)) {
                detector.gemini_failure = Some(error.message);
            }
        }
        // Candidates and usage can arrive in separate events. EOF closes the set.
        return None;
    }
    value_terminal(format, &value)
}

pub(super) fn gemini_terminal(value: &Value) -> bool {
    let value = value.get("response").unwrap_or(value);
    value
        .pointer("/promptFeedback/blockReason")
        .or_else(|| value.pointer("/prompt_feedback/block_reason"))
        .and_then(Value::as_str)
        .is_some_and(|reason| !reason.trim().is_empty())
        || value
            .get("candidates")
            .and_then(Value::as_array)
            .is_some_and(|candidates| {
                !candidates.is_empty()
                    && candidates.iter().all(|candidate| {
                        candidate
                            .get("finishReason")
                            .or_else(|| candidate.get("finish_reason"))
                            .and_then(Value::as_str)
                            .is_some_and(|reason| !reason.trim().is_empty())
                    })
            })
}

fn sse_field<'a>(line: &'a str, field: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(field)?.strip_prefix(':')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_terminals_across_chunk_boundaries() {
        let fixtures = [
            (
                UpstreamFormat::OpenAiResponses,
                "event: response.completed\r\ndata: {\"type\":\"response.completed\"}\r\n\r\n",
            ),
            (UpstreamFormat::OpenAiChat, "data: [DONE]\n\n"),
            (
                UpstreamFormat::AnthropicMessages,
                "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
            ),
            (
                UpstreamFormat::GeminiNative,
                "data: {\"candidates\":[{\"finishReason\":\"STOP\"}]}\n\n",
            ),
        ];
        for (format, fixture) in fixtures {
            // CR dispatches the blank line even when its LF is in the next read.
            let terminal_at = fixture.len() - usize::from(fixture.ends_with("\r\n"));
            for split in 1..fixture.len() {
                let mut detector = UpstreamTerminalDetector::new(format);
                detector.push(&fixture.as_bytes()[..split]).unwrap();
                assert_eq!(
                    detector.terminal(),
                    (split >= terminal_at).then_some(UpstreamTerminal::Completed),
                    "format={format:?} split={split}"
                );
                detector.push(&fixture.as_bytes()[split..]).unwrap();
                assert_eq!(
                    detector.terminal(),
                    Some(UpstreamTerminal::Completed),
                    "format={format:?} split={split}"
                );
            }
        }
    }

    #[test]
    fn delayed_lf_does_not_count_toward_the_next_event_limit() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::OpenAiChat);
        detector.max_event_bytes = b"data: [DONE]".len();
        detector.push(b": keepalive\n\r").unwrap();
        detector.push(b"\ndata: [DONE]\n\n").unwrap();
        assert_eq!(detector.terminal(), Some(UpstreamTerminal::Completed));
    }

    #[test]
    fn ignores_keepalive_and_non_terminal_events() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::OpenAiResponses);
        detector.push(b": keepalive\n\n").unwrap();
        detector
            .push(b"data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\n")
            .unwrap();
        detector
            .push(b"data: {\"type\":\"response.created\",\"error\":null}\n\n")
            .unwrap();
        assert_eq!(detector.terminal(), None);
    }

    #[test]
    fn responses_requires_response_terminal_and_rejects_bare_done_as_authority() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::OpenAiResponses);
        detector.push(b"data: [DONE]\n\n").unwrap();
        assert_eq!(detector.terminal(), None);

        detector
            .push(b"event: response.completed\ndata: {\"type\":\"response.completed\"}\n\n")
            .unwrap();
        assert_eq!(detector.terminal(), Some(UpstreamTerminal::Completed));
    }

    #[test]
    fn responses_error_frame_is_not_terminal() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::OpenAiResponses);
        detector
            .push(
                b"event: error\ndata: {\"type\":\"error\",\"error\":{\"code\":\"server_is_overloaded\",\"message\":\"overloaded\"}}\n\n",
            )
            .unwrap();
        assert_eq!(detector.terminal(), None);

        detector
            .push(
                b"event: response.failed\ndata: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"server_is_overloaded\"}}}\n\n",
            )
            .unwrap();
        assert_eq!(detector.terminal(), Some(UpstreamTerminal::Failed));
    }

    #[test]
    fn detects_blocked_gemini_prompt() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::GeminiNative);
        detector
            .push(b"data: {\"response\":{\"promptFeedback\":{\"blockReason\":\"SAFETY\"}}}\n\n")
            .unwrap();
        assert_eq!(detector.terminal(), Some(UpstreamTerminal::Completed));
    }

    #[test]
    fn protocol_event_capacities_preserve_large_responses_support() {
        assert_eq!(
            UpstreamTerminalDetector::new(UpstreamFormat::OpenAiResponses).max_event_bytes(),
            MAX_OPENAI_RESPONSES_TERMINAL_EVENT_BYTES
        );
        for format in [
            UpstreamFormat::OpenAiChat,
            UpstreamFormat::AnthropicMessages,
            UpstreamFormat::GeminiNative,
        ] {
            assert_eq!(
                UpstreamTerminalDetector::new(format).max_event_bytes(),
                MAX_TERMINAL_EVENT_BYTES,
                "format={format:?}"
            );
        }
    }

    #[test]
    fn responses_reports_malformed_payload_as_protocol_error() {
        let mut detector = UpstreamTerminalDetector::new(UpstreamFormat::OpenAiResponses);
        let error = detector
            .push(b"<!doctype html>\n\n")
            .expect_err("HTML must not be classified as an oversized terminal event");
        assert!(matches!(error, TerminalDetectorError::Protocol(_)));
        assert!(error
            .proxy_message(detector.max_event_bytes())
            .contains("unknown non-control field"));
    }
}
