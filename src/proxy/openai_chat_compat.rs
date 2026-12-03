use super::sse_transport::raw::{rewrite_sse_data_payload, sse_data_payload, RawSseEventDecoder};
use bytes::Bytes;
use serde_json::Value;

use super::ProxyError;

const MAX_OPENAI_CHAT_SSE_EVENT_BYTES: usize = 128 * 1024 * 1024;

/// Native Chat validates each choice independently before publishing its bytes.
/// Bridges already validate generated deltas against their tool and text state.
#[derive(Debug, Default)]
pub(super) struct ChatStreamTerminal {
    choices: Vec<(u64, Option<Box<str>>)>,
    done: bool,
}

impl ChatStreamTerminal {
    pub(super) fn retained_bytes(&self) -> usize {
        self.choices.capacity() * std::mem::size_of::<(u64, Option<Box<str>>)>()
            + self
                .choices
                .iter()
                .filter_map(|(_, reason)| reason.as_ref())
                .map(|reason| reason.len())
                .sum::<usize>()
    }

    pub(super) fn observe(&mut self, value: &Value, native: bool) -> Result<(), ProxyError> {
        if self.done {
            return Err(ProxyError::bad_gateway("Chat emitted data after [DONE]"));
        }
        let Some(choices) = value.get("choices") else {
            return Ok(());
        };
        let choices = choices
            .as_array()
            .ok_or_else(|| ProxyError::bad_gateway("Chat choices must be an array"))?;
        for (position, choice) in choices.iter().enumerate() {
            let index = match choice.get("index") {
                Some(index) => index
                    .as_u64()
                    .ok_or_else(|| ProxyError::bad_gateway("invalid Chat choice index"))?,
                None => position as u64,
            };
            let reason = choice
                .get("finish_reason")
                .filter(|v| !v.is_null())
                .map(|v| {
                    v.as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                        ProxyError::bad_gateway("Chat finish_reason must be a nonempty string")
                    })
                })
                .transpose()?;
            let pos = self.choices.iter().position(|(key, _)| *key == index);
            let finish = match pos {
                Some(pos) => &mut self.choices[pos].1,
                None => {
                    // Chat Completions permits up to 128 output choices. Sparse
                    // wire indices must never determine the allocation size.
                    if self.choices.len() >= 128 {
                        return Err(ProxyError::bad_gateway("too many Chat choices"));
                    }
                    self.choices.push((index, None));
                    &mut self.choices.last_mut().expect("inserted Chat choice").1
                }
            };
            if let Some(previous) = finish.as_deref() {
                let payload = super::transforms::openai_chat_choice_payload(choice);
                if native
                    && (reason.is_some_and(|next| next != previous)
                        || !super::transforms::openai_chat_visible_text_fragments(payload)
                            .is_empty()
                        || super::chat_reasoning::text(payload).is_some()
                        || payload.get("function_call").is_some_and(|v| !v.is_null())
                        || payload
                            .get("tool_calls")
                            .and_then(Value::as_array)
                            .is_some_and(|calls| !calls.is_empty()))
                {
                    return Err(ProxyError::bad_gateway(
                        "Chat choice emitted data after finish_reason",
                    ));
                }
            } else if let Some(reason) = reason {
                *finish = Some(reason.into());
            }
        }
        Ok(())
    }

    pub(super) fn complete(&mut self) -> Result<(), ProxyError> {
        if self.done
            || self.choices.is_empty()
            || self.choices.iter().any(|(_, finish)| finish.is_none())
        {
            return Err(ProxyError::bad_gateway(
                "Chat [DONE] requires a preceding finish_reason for every choice",
            ));
        }
        self.done = true;
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<(), ProxyError> {
        if self.done {
            Ok(())
        } else {
            Err(ProxyError::bad_gateway("Chat stream ended before [DONE]"))
        }
    }
}

#[derive(Debug)]
pub(crate) struct OpenAiChatStreamCanonicalizer {
    decoder: RawSseEventDecoder,
    fallback_created: i64,
    frozen_created: Option<i64>,
    path: &'static str,
    terminal: Option<ChatStreamTerminal>,
}

impl OpenAiChatStreamCanonicalizer {
    pub(crate) fn retained_bytes(&self) -> usize {
        self.decoder.retained_bytes()
            + self
                .terminal
                .as_ref()
                .map_or(0, ChatStreamTerminal::retained_bytes)
    }

    pub(crate) fn new(path: &'static str) -> Self {
        Self::with_fallback_created(path, unix_timestamp_seconds())
    }

    fn with_fallback_created(path: &'static str, fallback_created: i64) -> Self {
        Self {
            decoder: RawSseEventDecoder::new(MAX_OPENAI_CHAT_SSE_EVENT_BYTES),
            fallback_created: fallback_created.max(1),
            frozen_created: None,
            path,
            terminal: None,
        }
    }

    pub(crate) fn require_terminal(mut self) -> Self {
        self.terminal = Some(ChatStreamTerminal::default());
        self
    }

    pub(crate) fn push(&mut self, chunk: Bytes) -> Result<Bytes, ProxyError> {
        let events = self.decoder.push(&chunk).inspect_err(|_error| {
            crate::metrics::record_openai_chat_compat("invalid_chunk", self.path);
        })?;
        self.canonicalize_events(events)
    }

    pub(crate) fn finish(&mut self) -> Result<Bytes, ProxyError> {
        let events = self.decoder.finish().inspect_err(|_error| {
            crate::metrics::record_openai_chat_compat("invalid_chunk", self.path);
        })?;
        let output = self.canonicalize_events(events)?;
        if let Some(terminal) = self.terminal.as_ref() {
            terminal.finish()?;
        }
        Ok(output)
    }

    fn canonicalize_events(&mut self, events: Vec<Vec<u8>>) -> Result<Bytes, ProxyError> {
        let mut output = Vec::new();
        for event in events {
            output.extend_from_slice(&self.canonicalize_event(event)?);
        }
        Ok(Bytes::from(output))
    }

    fn canonicalize_event(&mut self, event: Vec<u8>) -> Result<Vec<u8>, ProxyError> {
        let Some(payload) = sse_data_payload(&event) else {
            return Ok(event);
        };
        let payload = trim_ascii_whitespace(&payload);
        if payload == b"[DONE]" {
            if let Some(terminal) = self.terminal.as_mut() {
                terminal.complete()?;
            }
            return Ok(event);
        }
        if payload.is_empty() || matches!(payload, b"ping" | b"keepalive") {
            return Ok(event);
        }
        let mut value = match serde_json::from_slice::<Value>(payload) {
            Ok(value) => value,
            Err(_) => {
                crate::metrics::record_openai_chat_compat("invalid_chunk", self.path);
                if self.terminal.is_some() {
                    return Err(ProxyError::bad_gateway("invalid JSON in native Chat SSE"));
                }
                return Ok(event);
            }
        };
        if let Some(terminal) = self.terminal.as_mut() {
            terminal.observe(&value, true)?;
        }
        if !looks_like_chat_stream_chunk(&value) {
            return Ok(event);
        }

        let field_present = value.get("created").is_some();
        let observed = value.get("created").and_then(valid_created);
        let created = match self.frozen_created {
            Some(created) => created,
            None => {
                let created = observed.unwrap_or(self.fallback_created);
                self.frozen_created = Some(created);
                created
            }
        };
        let action = if observed == Some(created) {
            "preserved"
        } else if field_present {
            "created_rewritten"
        } else {
            "created_injected"
        };
        crate::metrics::record_openai_chat_compat(action, self.path);
        if action == "preserved" {
            return Ok(event);
        }

        value["created"] = Value::from(created);
        let payload = serde_json::to_vec(&value).map_err(|error| {
            ProxyError::bad_gateway(format!(
                "encode normalized OpenAI Chat stream chunk: {error}"
            ))
        })?;
        Ok(rewrite_sse_data_payload(&event, &payload))
    }
}

pub(crate) fn normalize_chat_completion_bytes(
    body: Bytes,
    path: &'static str,
) -> Result<Bytes, ProxyError> {
    let mut value = match serde_json::from_slice::<Value>(&body) {
        Ok(value) => value,
        Err(_) => {
            crate::metrics::record_openai_chat_compat("invalid_chunk", path);
            return Ok(body);
        }
    };
    if !looks_like_chat_completion(&value) {
        return Ok(body);
    }
    let field_present = value.get("created").is_some();
    if value.get("created").and_then(valid_created).is_some() {
        crate::metrics::record_openai_chat_compat("preserved", path);
        return Ok(body);
    }
    value["created"] = Value::from(unix_timestamp_seconds());
    crate::metrics::record_openai_chat_compat(
        if field_present {
            "created_rewritten"
        } else {
            "created_injected"
        },
        path,
    );
    serde_json::to_vec(&value)
        .map(Bytes::from)
        .map_err(|error| {
            ProxyError::bad_gateway(format!("encode normalized OpenAI Chat response: {error}"))
        })
}

pub(crate) fn valid_created(value: &Value) -> Option<i64> {
    value.as_i64().filter(|value| *value > 0)
}

pub(crate) fn preferred_created(input: &Value) -> i64 {
    input
        .get("created_at")
        .and_then(valid_created)
        .or_else(|| input.get("created").and_then(valid_created))
        .unwrap_or_else(unix_timestamp_seconds)
}

pub(crate) fn unix_timestamp_seconds() -> i64 {
    (crate::infra::time::now_ms() / 1_000)
        .min(i64::MAX as u128)
        .max(1) as i64
}

fn looks_like_chat_stream_chunk(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if object.get("error").is_some_and(|error| !error.is_null()) {
        return false;
    }
    match object.get("object") {
        Some(Value::String(kind)) => kind == "chat.completion.chunk",
        Some(_) => false,
        None => object.get("choices").is_some_and(Value::is_array),
    }
}

fn looks_like_chat_completion(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    if object.get("error").is_some_and(|error| !error.is_null()) {
        return false;
    }
    match object.get("object") {
        Some(Value::String(kind)) => kind == "chat.completion",
        Some(_) => false,
        None => object.get("choices").is_some_and(Value::is_array),
    }
}

fn trim_ascii_whitespace(mut value: &[u8]) -> &[u8] {
    while value.first().is_some_and(u8::is_ascii_whitespace) {
        value = &value[1..];
    }
    while value.last().is_some_and(u8::is_ascii_whitespace) {
        value = &value[..value.len() - 1];
    }
    value
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize)]
    struct StrictChatChunk {
        object: String,
        created: i64,
        choices: Vec<Value>,
    }

    fn normalize(input: &[u8], created: i64) -> Vec<u8> {
        let mut canonicalizer =
            OpenAiChatStreamCanonicalizer::with_fallback_created("test", created);
        let mut output = canonicalizer
            .push(Bytes::copy_from_slice(input))
            .unwrap()
            .to_vec();
        output.extend_from_slice(&canonicalizer.finish().unwrap());
        output
    }

    fn parsed_chunks(stream: &[u8]) -> Vec<StrictChatChunk> {
        let mut chunks = Vec::new();
        for event in RawSseEventDecoder::new(1024 * 1024).push(stream).unwrap() {
            let Some(payload) = sse_data_payload(&event) else {
                continue;
            };
            if trim_ascii_whitespace(&payload) == b"[DONE]" {
                continue;
            }
            if let Ok(chunk) = serde_json::from_slice::<StrictChatChunk>(&payload) {
                chunks.push(chunk);
            }
        }
        chunks
    }

    #[test]
    fn canonicalizer_fallback_is_stable_across_all_chunk_kinds() {
        let input = concat!(
            ": keepalive\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"created\":null,\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"created\":99,\"choices\":[{\"delta\":{\"reasoning_content\":\"plan\"}}]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"choices\":[{\"delta\":{\"tool_calls\":[]}}]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"choices\":[],\"usage\":{\"total_tokens\":2}}\n\n",
            "data: [DONE]\n\n"
        );
        let output = normalize(input.as_bytes(), 42);
        let chunks = parsed_chunks(&output);
        assert_eq!(chunks.len(), 6);
        assert!(chunks.iter().all(|chunk| chunk.created == 42));
        assert!(chunks
            .iter()
            .all(|chunk| chunk.object == "chat.completion.chunk"));
        assert!(chunks.iter().any(|chunk| chunk.choices.is_empty()));
        assert!(output.ends_with(b"data: [DONE]\n\n"));
    }

    #[test]
    fn canonicalizer_freezes_first_valid_created() {
        let input = concat!(
            "data: {\"object\":\"chat.completion.chunk\",\"created\":7,\"choices\":[]}\n\n",
            "data: {\"object\":\"chat.completion.chunk\",\"created\":8,\"choices\":[]}\n\n"
        );
        let output = normalize(input.as_bytes(), 42);
        let chunks = parsed_chunks(&output);
        assert_eq!(
            chunks.iter().map(|chunk| chunk.created).collect::<Vec<_>>(),
            vec![7, 7]
        );
    }

    #[test]
    fn canonicalizer_handles_every_split_and_line_ending() {
        for input in [
            b"event: message\ndata: {\"object\":\"chat.completion.chunk\",\"choices\":[]}\n\n".as_slice(),
            b"event: message\r\ndata: {\"object\":\"chat.completion.chunk\",\"choices\":[]}\r\n\r\n".as_slice(),
            b"event: message\rdata: {\"object\":\"chat.completion.chunk\",\"choices\":[]}\r\r".as_slice(),
        ] {
            let expected = normalize(input, 73);
            for split in 0..=input.len() {
                let mut canonicalizer =
                    OpenAiChatStreamCanonicalizer::with_fallback_created("test", 73);
                let mut actual = canonicalizer
                    .push(Bytes::copy_from_slice(&input[..split]))
                    .unwrap()
                    .to_vec();
                actual.extend_from_slice(
                    &canonicalizer
                        .push(Bytes::copy_from_slice(&input[split..]))
                        .unwrap(),
                );
                actual.extend_from_slice(&canonicalizer.finish().unwrap());
                assert_eq!(actual, expected, "split={split}, input={input:?}");
            }
        }
    }

    #[test]
    fn canonicalizer_preserves_untouched_events_byte_for_byte() {
        let input = b": comment\r\nid: 7\r\nretry: 1000\r\nevent: chunk\r\ndata: {\"object\":\"chat.completion.chunk\",\"created\":17,\"choices\":[]}\r\n\r\ndata: [DONE]\r\n\r\n";
        assert_eq!(normalize(input, 99), input);
    }

    #[test]
    fn canonicalizer_rewrites_multiline_data_and_preserves_control_fields() {
        let input = b"event: chunk\nid: abc\ndata: {\"object\":\"chat.completion.chunk\",\ndata: \"choices\":[]}\n\n";
        let output = normalize(input, 31);
        let text = std::str::from_utf8(&output).unwrap();
        assert!(text.starts_with("event: chunk\nid: abc\ndata: "));
        assert_eq!(text.matches("data:").count(), 1);
        assert_eq!(parsed_chunks(&output)[0].created, 31);
    }

    #[test]
    fn canonicalizer_leaves_errors_and_invalid_json_unchanged() {
        for input in [
            b"data: {\"error\":{\"message\":\"bad\"}}\n\n".as_slice(),
            b"data: {not-json}\n\n".as_slice(),
            b"data: \xff\n\n".as_slice(),
        ] {
            assert_eq!(normalize(input, 5), input);
        }
    }

    #[test]
    fn null_error_does_not_hide_a_success_chat_envelope() {
        let stream = normalize(
            br#"data: {"object":"chat.completion.chunk","error":null,"choices":[]}

"#,
            19,
        );
        assert_eq!(parsed_chunks(&stream)[0].created, 19);

        let body = Bytes::from_static(br#"{"object":"chat.completion","error":null,"choices":[]}"#);
        let normalized = normalize_chat_completion_bytes(body, "test").unwrap();
        assert!(
            serde_json::from_slice::<Value>(&normalized).unwrap()["created"]
                .as_i64()
                .is_some_and(|created| created > 0)
        );
    }

    #[test]
    fn normalizes_nonstream_chat_created_without_touching_errors() {
        for invalid in [
            "",
            ",\"created\":null",
            ",\"created\":0",
            ",\"created\":-1",
            ",\"created\":1.5",
            ",\"created\":\"7\"",
        ] {
            let body = Bytes::from(format!(
                "{{\"id\":\"c\",\"object\":\"chat.completion\",\"choices\":[]{invalid}}}"
            ));
            let normalized = normalize_chat_completion_bytes(body, "test").unwrap();
            let value: Value = serde_json::from_slice(&normalized).unwrap();
            assert!(
                value.get("created").and_then(valid_created).is_some(),
                "invalid={invalid}"
            );
        }

        let valid = Bytes::from_static(
            br#"{"id":"c","object":"chat.completion","created":7,"choices":[]}"#,
        );
        assert_eq!(
            normalize_chat_completion_bytes(valid.clone(), "test").unwrap(),
            valid
        );

        let error = Bytes::from_static(br#"{"error":{"message":"bad"}}"#);
        assert_eq!(
            normalize_chat_completion_bytes(error.clone(), "test").unwrap(),
            error
        );
    }

    #[test]
    fn invalid_created_values_are_rejected() {
        for value in [
            json_value("null"),
            json_value("0"),
            json_value("-1"),
            json_value("1.5"),
            json_value("\"7\""),
        ] {
            assert_eq!(valid_created(&value), None, "value={value}");
        }
        assert_eq!(valid_created(&Value::from(7)), Some(7));
    }

    #[test]
    fn raw_chat_emits_a_blank_cr_before_eof_and_preserves_a_later_lf() {
        for field_ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
            let field = [b"data: [DONE]".as_slice(), field_ending].concat();
            let mut stream = OpenAiChatStreamCanonicalizer::new("passthrough");
            assert!(stream
                .push(Bytes::copy_from_slice(&field))
                .unwrap()
                .is_empty());
            assert_eq!(
                stream.push(Bytes::from_static(b"\r")).unwrap().as_ref(),
                [field.as_slice(), b"\r"].concat()
            );
            let rest = Bytes::from_static(b"\n: next\n\n");
            assert_eq!(stream.push(rest.clone()).unwrap(), rest);
            assert!(stream.finish().unwrap().is_empty());
        }

        let exact = b"data: 1\n\r";
        let mut decoder = RawSseEventDecoder::new(exact.len());
        assert!(decoder.push(exact).unwrap().is_empty());
        assert!(decoder.push(b"\n").is_err());
        let mut decoder = RawSseEventDecoder::new(exact.len());
        assert!(decoder.push(exact).unwrap().is_empty());
        assert_eq!(decoder.finish().unwrap(), [exact.to_vec()]);
    }

    #[test]
    fn raw_decoder_applies_the_limit_per_event_not_per_network_chunk() {
        let event = b"data: 1\n\n";
        let input = [event.as_slice(), event.as_slice(), event.as_slice()].concat();
        let mut decoder = RawSseEventDecoder::new(event.len());
        assert_eq!(decoder.push(&input).unwrap().len(), 3);

        let mut decoder = RawSseEventDecoder::new(event.len());
        assert!(decoder.push(b"data: too-large").is_err());
    }

    fn json_value(value: &str) -> Value {
        serde_json::from_str(value).unwrap()
    }
}

#[cfg(test)]
mod ollama_r5_terminal_tests {
    use super::*;

    #[test]
    fn native_chat_finishes_each_choice_and_leaves_unrestricted_passthrough_alone() {
        let choices = |choices: Value| serde_json::json!({"choices": choices});
        let first = choices(serde_json::json!([
            {"index":7,"delta":{"content":"alpha"},"finish_reason":"stop"},
            {"index":1,"delta":{"content":"beta"}}
        ]));
        let last = choices(
            serde_json::json!([{"index":1,"delta":{"content":"!"},"finish_reason":"length"}]),
        );
        let mut stream = ChatStreamTerminal::default();
        stream.observe(&first, true).unwrap();
        assert!(stream.complete().is_err());
        stream.observe(&last, true).unwrap();
        stream.complete().unwrap();
        stream.finish().unwrap();

        let late = choices(serde_json::json!([{"index":7,"delta":{"reasoning_content":"late"}}]));
        let wire = Bytes::from(format!("data: {first}\n\ndata: {late}\n\n"));
        assert!(OpenAiChatStreamCanonicalizer::new("passthrough")
            .require_terminal()
            .push(wire.clone())
            .is_err());
        let mut unrestricted = OpenAiChatStreamCanonicalizer::new("passthrough");
        assert!(std::str::from_utf8(&unrestricted.push(wire).unwrap())
            .unwrap()
            .contains("late"));
    }

    #[test]
    fn ollama_r5_raw_chat_terminal_requires_finish_and_handles_fragmentation() {
        let mut stream = OpenAiChatStreamCanonicalizer::new("passthrough").require_terminal();
        let wire = b"data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":7}}\n\ndata: [DONE]\n\n";
        let mut output = Vec::new();
        for chunk in wire.chunks(3) {
            output.extend_from_slice(&stream.push(Bytes::copy_from_slice(chunk)).unwrap());
        }
        output.extend_from_slice(&stream.finish().unwrap());
        assert!(String::from_utf8(output).unwrap().contains("[DONE]"));
        for wire in [
            "data: [DONE]\n\n",
            "data: {\"choices\":[{\"finish_reason\":\"\"}]}\n\ndata: [DONE]\n\n",
            "data: {\"choices\":[{\"finish_reason\":\"stop\"}]}\n\n",
        ] {
            let mut stream = OpenAiChatStreamCanonicalizer::new("passthrough").require_terminal();
            assert!(
                stream
                    .push(Bytes::from(wire))
                    .and_then(|_| stream.finish())
                    .is_err(),
                "{wire}"
            );
        }
    }
}
