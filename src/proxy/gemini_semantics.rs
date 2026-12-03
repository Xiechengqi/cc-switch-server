use std::collections::BTreeMap;

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::ProxyError;
use crate::domain::usage::store::{reported_usage_from_json, InputTokenSemantics, TokenUsage};

pub(super) const MAX_CANDIDATES: usize = 128;

pub(super) fn candidate_index(candidate: &Value, position: usize) -> Result<i64, ProxyError> {
    match candidate.get("index") {
        None => Ok(position as i64),
        Some(value) => value
            .as_i64()
            .filter(|index| (0..=i32::MAX as i64).contains(index))
            .ok_or_else(|| ProxyError::bad_gateway("invalid Gemini candidate index")),
    }
}

pub(super) fn finish_reason(candidate: &Value) -> Option<&str> {
    candidate
        .get("finishReason")
        .or_else(|| candidate.get("finish_reason"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|reason| !reason.is_empty() && *reason != "FINISH_REASON_UNSPECIFIED")
}

pub(super) fn is_content_filter(reason: &str) -> bool {
    matches!(
        reason,
        "SAFETY"
            | "RECITATION"
            | "BLOCKLIST"
            | "PROHIBITED_CONTENT"
            | "SPII"
            | "LANGUAGE"
            | "MODEL_ARMOR"
            | "IMAGE_SAFETY"
            | "IMAGE_PROHIBITED_CONTENT"
            | "IMAGE_RECITATION"
    )
}

pub(super) fn is_generation_error(reason: &str) -> bool {
    matches!(
        reason,
        "MALFORMED_FUNCTION_CALL"
            | "UNEXPECTED_TOOL_CALL"
            | "MALFORMED_RESPONSE"
            | "TOO_MANY_TOOL_CALLS"
            | "MISSING_THOUGHT_SIGNATURE"
            | "NO_IMAGE"
    )
}

pub(crate) fn gemini_rpc_status(status: StatusCode) -> &'static str {
    match status {
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => "INVALID_ARGUMENT",
        StatusCode::UNAUTHORIZED => "UNAUTHENTICATED",
        StatusCode::FORBIDDEN => "PERMISSION_DENIED",
        StatusCode::NOT_FOUND => "NOT_FOUND",
        StatusCode::CONFLICT => "ABORTED",
        StatusCode::TOO_MANY_REQUESTS => "RESOURCE_EXHAUSTED",
        StatusCode::GATEWAY_TIMEOUT => "DEADLINE_EXCEEDED",
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE => "UNAVAILABLE",
        _ => "INTERNAL",
    }
}

pub(super) fn rpc_stream_error(status: StatusCode, reason: &str, message: &str) -> Value {
    json!({"error":{
        "code":status.as_u16(), "status":gemini_rpc_status(status), "message":message,
        "details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo",
            "reason":reason.to_ascii_uppercase(),"domain":"tokenswitch"}]
    }})
}

#[derive(Debug, Default)]
struct Candidate {
    has_checkpoint: bool,
    finish_reason: Option<String>,
    output: bool,
    refusal: bool,
}

/// Shared by native streaming, first-event admission and non-stream aggregation.
/// Usage, role-only shells and opaque signatures are not generated output.
#[derive(Debug, Default)]
pub(super) struct GeminiTerminal {
    v1internal_route: Option<super::ProxyRoute>,
    failed: bool,
    output_counts: GeminiOutputCounts,
    candidates: BTreeMap<i64, Candidate>,
    blocked: bool,
    usage: TokenUsage,
}

impl GeminiTerminal {
    pub(super) fn for_v1internal_route(route: super::ProxyRoute) -> Self {
        Self {
            v1internal_route: Some(route),
            ..Default::default()
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        self.candidates
            .values()
            .map(|candidate| 96 + candidate.finish_reason.as_ref().map_or(0, String::capacity))
            .sum()
    }

    pub(super) fn usage(&self) -> TokenUsage {
        self.usage.with_derived_total()
    }

    pub(super) fn observe(&mut self, response: &Value) -> Result<(), ProxyError> {
        self.check_response(response, true)
    }

    // Native clients receive upstream generation failures in Google's wire format.
    pub(super) fn observe_native_wire(&mut self, response: &Value) -> Result<(), ProxyError> {
        self.check_response(response, false)
    }

    fn check_response(
        &mut self,
        response: &Value,
        reject_generation_errors: bool,
    ) -> Result<(), ProxyError> {
        if self.failed {
            return Err(ProxyError::bad_gateway(
                "Gemini candidate stream already failed",
            ));
        }
        let result = self.observe_response(response, reject_generation_errors);
        self.failed = result.is_err();
        result
    }

    fn observe_response(
        &mut self,
        response: &Value,
        reject_generation_errors: bool,
    ) -> Result<(), ProxyError> {
        super::streaming::merge_usage(
            &mut self.usage,
            self.output_counts
                .reported_usage(response, InputTokenSemantics::Inclusive),
            InputTokenSemantics::Inclusive,
        );
        let object = response.as_object().ok_or_else(|| {
            ProxyError::bad_gateway("Gemini v1internal response must be a JSON object")
        })?;
        self.blocked |= response
            .pointer("/promptFeedback/blockReason")
            .or_else(|| response.pointer("/prompt_feedback/block_reason"))
            .and_then(Value::as_str)
            .is_some_and(|reason| {
                !reason.trim().is_empty() && reason.trim() != "BLOCK_REASON_UNSPECIFIED"
            });
        if let Some(candidates) = object.get("candidates") {
            let candidates = candidates.as_array().ok_or_else(|| {
                ProxyError::bad_gateway("Gemini v1internal candidates must be an array")
            })?;
            for (position, candidate) in candidates.iter().enumerate() {
                if !candidate.is_object() {
                    return Err(ProxyError::bad_gateway(
                        "Gemini v1internal candidate must be a JSON object",
                    ));
                }
                let index = candidate_index(candidate, position)?;
                if !self.candidates.contains_key(&index) && self.candidates.len() >= MAX_CANDIDATES
                {
                    return Err(ProxyError::bad_gateway(
                        "Gemini response exceeds 128 candidates",
                    ));
                }
                let state = self.candidates.entry(index).or_default();
                let reason = finish_reason(candidate);
                if let Some(previous) = state.finish_reason.as_deref() {
                    if reason.is_some_and(|reason| reason != previous)
                        || candidate
                            .pointer("/content/parts")
                            .and_then(Value::as_array)
                            .is_some_and(|parts| {
                                parts.iter().any(|part| {
                                    part.as_object().is_none_or(|part| {
                                        part.iter().any(|(key, value)| {
                                            key != "text" || value.as_str() != Some("")
                                        })
                                    })
                                })
                            })
                    {
                        return Err(ProxyError::bad_gateway(format!("Gemini candidate {index} emitted content or a conflicting finishReason after completion")));
                    }
                }
                if let Some(token) = candidate
                    .get("continuationToken")
                    .or_else(|| candidate.get("continuation_token"))
                {
                    state.has_checkpoint = nonempty(Some(token));
                }
                state.output |= candidate_has_output(candidate);
                if let Some(reason) = reason {
                    if reason == "CONTINUATION" {
                        if !state.has_checkpoint {
                            return Err(ProxyError::bad_gateway(
                                "Gemini CONTINUATION has no checkpoint for its candidate",
                            ));
                        }
                        if self
                            .v1internal_route
                            .is_some_and(|route| route != super::ProxyRoute::Gemini)
                        {
                            return Err(ProxyError::bad_gateway("Gemini generation requires a continuation that this client protocol cannot represent"));
                        }
                        state.output = true;
                    }
                    if reject_generation_errors && is_generation_error(reason) {
                        return Err(ProxyError::bad_gateway(format!(
                            "Gemini generation failed with {reason}"
                        )));
                    }
                    if state.finish_reason.is_none() {
                        state.finish_reason = Some(reason.to_string());
                    }
                    state.refusal |= is_content_filter(reason);
                }
            }
        }
        Ok(())
    }

    pub(super) fn incomplete(&self) -> bool {
        self.candidates.values().any(|candidate| {
            matches!(
                candidate.finish_reason.as_deref(),
                Some("MAX_TOKENS" | "CONTINUATION")
            )
        })
    }

    pub(super) fn ready(&self) -> bool {
        self.blocked
            || self
                .candidates
                .values()
                .any(|candidate| candidate.output || candidate.refusal)
    }

    pub(super) fn validate(&self) -> Result<(), ProxyError> {
        if self.failed {
            return Err(ProxyError::bad_gateway(
                "Gemini candidate stream already failed",
            ));
        }
        if self.candidates.is_empty() && self.blocked {
            return Ok(());
        }
        if !self.candidates.is_empty()
            && self
                .candidates
                .values()
                .all(|candidate| candidate.finish_reason.is_some())
            && self.ready()
        {
            return Ok(());
        }
        Err(ProxyError::bad_gateway("Gemini stream ended without generated output and terminal candidate finishReason values or blocked prompt feedback"))
    }
}

/// Candidate and thought token counts are independent cumulative counters.
#[derive(Debug, Default)]
pub(super) struct GeminiOutputCounts {
    candidates: Option<u64>,
    thoughts: Option<u64>,
}

impl GeminiOutputCounts {
    pub(super) fn reported_usage(
        &mut self,
        value: &Value,
        semantics: InputTokenSemantics,
    ) -> TokenUsage {
        let mut reported = reported_usage_from_json(value, semantics);
        let response = value.get("response").unwrap_or(value);
        if let Some(metadata) = response
            .get("usageMetadata")
            .or_else(|| response.get("usage_metadata"))
        {
            let read = |camel: &str, snake: &str| {
                metadata
                    .get(camel)
                    .and_then(Value::as_u64)
                    .or_else(|| metadata.get(snake).and_then(Value::as_u64))
            };
            self.candidates =
                read("candidatesTokenCount", "candidates_token_count").or(self.candidates);
            self.thoughts = read("thoughtsTokenCount", "thoughts_token_count").or(self.thoughts);
            if self.candidates.is_some() || self.thoughts.is_some() {
                reported.output_tokens = Some(
                    self.candidates
                        .unwrap_or(0)
                        .saturating_add(self.thoughts.unwrap_or(0)),
                );
            }
        }
        reported
    }
}

pub(super) fn merge_usage_metadata(
    target: &mut serde_json::Map<String, Value>,
    incoming: &serde_json::Map<String, Value>,
) {
    for (key, value) in incoming {
        if value.is_null() {
            continue;
        }
        let key = match key.as_str() {
            "prompt_token_count" => "promptTokenCount",
            "cached_content_token_count" => "cachedContentTokenCount",
            "candidates_token_count" => "candidatesTokenCount",
            "thoughts_token_count" => "thoughtsTokenCount",
            "total_token_count" => "totalTokenCount",
            "tool_use_prompt_token_count" => "toolUsePromptTokenCount",
            key => key,
        };
        super::stream_transforms::merge_json_value(target.entry(key).or_insert(Value::Null), value);
    }
}

fn nonempty(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|text| !text.trim().is_empty())
}

fn candidate_has_output(candidate: &Value) -> bool {
    if [
        "/groundingMetadata/groundingChunks",
        "/grounding_metadata/grounding_chunks",
    ]
    .iter()
    .any(|pointer| {
        candidate
            .pointer(pointer)
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
    }) {
        return true;
    }
    candidate
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .is_some_and(|parts| {
            parts.iter().any(|part| {
                nonempty(part.get("text"))
                    || nonempty(
                        part.pointer("/functionCall/name")
                            .or_else(|| part.pointer("/function_call/name")),
                    )
                    || nonempty(
                        part.pointer("/inlineData/data")
                            .or_else(|| part.pointer("/inline_data/data")),
                    )
                    || nonempty(
                        part.pointer("/fileData/fileUri")
                            .or_else(|| part.pointer("/file_data/file_uri")),
                    )
                    || nonempty(
                        part.pointer("/executableCode/code")
                            .or_else(|| part.pointer("/executable_code/code")),
                    )
                    || nonempty(
                        part.pointer("/codeExecutionResult/output")
                            .or_else(|| part.pointer("/code_execution_result/output")),
                    )
                    || nonempty(
                        part.pointer("/codeExecutionResult/outcome")
                            .or_else(|| part.pointer("/code_execution_result/outcome")),
                    )
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_metadata_or_another_candidate_can_follow_a_gemini_finish() {
        let initial = json!({"candidates":[{"index":0,"content":{"parts":[{"text":"first"}]},"finishReason":"STOP"}]});
        let valid = [
            json!({"candidates":[{"index":1,"content":{"parts":[{"text":"second"}]},"finishReason":"MAX_TOKENS"}]}),
            json!({"candidates":[{"index":0,"citationMetadata":{"citationSources":[{"uri":"https://example.test"}]}}]}),
            json!({"candidates":[{"index":0,"finishReason":"STOP","groundingMetadata":{"groundingChunks":[{}]}}]}),
            json!({"usageMetadata":{"promptTokenCount":9}}),
        ];
        for late in [
            json!({"candidates":[{"index":0,"content":{"parts":[{"text":"late"}]}}]}),
            json!({"candidates":[{"index":0,"content":{"parts":[{"functionCall":{"name":"late"}}]}}]}),
            json!({"candidates":[{"index":0,"finishReason":"MAX_TOKENS"}]}),
        ] {
            let mut terminal = GeminiTerminal::default();
            terminal.observe(&initial).unwrap();
            assert!(terminal.observe(&late).is_err());
            assert!(!terminal.incomplete());
        }
        let mut aggregate = super::super::streaming::GeminiV1InternalSseAggregator::new(
            crate::proxy::ProxyRoute::Gemini,
        );
        for document in std::iter::once(&initial).chain(&valid) {
            for part in format!("data: {document}\r\n\r\n").as_bytes().chunks(3) {
                aggregate.push(part).unwrap();
            }
        }
        let whole = aggregate.finish().unwrap();
        assert_eq!(whole["candidates"][0]["finishReason"], "STOP");
        assert!(whole["candidates"][0]["citationMetadata"].is_object());
        assert!(whole["candidates"][0]["groundingMetadata"].is_object());
        assert_eq!(whole["candidates"][1]["finishReason"], "MAX_TOKENS");
        assert_eq!(whole["usageMetadata"]["promptTokenCount"], 9);
    }

    #[test]
    fn gemini_native_shells_signatures_and_abnormal_terminals_are_not_success() {
        for payload in [
            json!({"usageMetadata":{"totalTokenCount":2}}),
            json!({"candidates":[{"content":{"role":"model","parts":[{"thoughtSignature":"opaque"}]},"finishReason":"STOP"}]}),
            json!({"candidates":[{"finishReason":"STOP"}]}),
        ] {
            let mut state = GeminiTerminal::default();
            state.observe(&payload).unwrap();
            assert!(!state.ready());
            assert!(state.validate().is_err());
        }
        for reason in [
            "MALFORMED_FUNCTION_CALL",
            "UNEXPECTED_TOOL_CALL",
            "MALFORMED_RESPONSE",
        ] {
            assert!(GeminiTerminal::default()
                .observe(&json!({"candidates":[{"finishReason":reason}]}))
                .is_err());
        }
    }

    #[test]
    fn gemini_native_thought_tools_media_grounding_and_refusals_are_output() {
        for candidate in [
            json!({"content":{"parts":[{"thought":true,"text":"reasoning"}]}}),
            json!({"content":{"parts":[{"functionCall":{"name":"run","args":{}}}]}}),
            json!({"content":{"parts":[{"inlineData":{"data":"AA=="}}]}}),
            json!({"groundingMetadata":{"groundingChunks":[{"web":{"uri":"https://example.test"}}]}}),
            json!({"finishReason":"SAFETY"}),
        ] {
            let mut candidate = candidate;
            let mut state = GeminiTerminal::default();
            state
                .observe(&json!({"candidates":[candidate.clone()]}))
                .unwrap();
            assert!(state.ready());
            if candidate.get("finishReason").is_none() {
                candidate["finishReason"] = json!("STOP");
            }
            state.observe(&json!({"candidates":[candidate]})).unwrap();
            state.validate().unwrap();
        }
        let mut blocked = GeminiTerminal::default();
        blocked
            .observe(&json!({"promptFeedback":{"blockReason":"SAFETY"}}))
            .unwrap();
        blocked.validate().unwrap();
    }
}
