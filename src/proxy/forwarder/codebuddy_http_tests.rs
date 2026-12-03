use super::*;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, post};
use bytes::Bytes;
use serde_json::{json, Value};

use crate::domain::codebuddy::{
    CodeBuddySite, CODEBUDDY_ACCOUNTS_PATH, CODEBUDDY_CHAT_PATH, CODEBUDDY_CONFIG_PATH,
    CODEBUDDY_REFRESH_PATH,
};
use crate::domain::providers::model::{AppKind, AuthBinding, Provider, ProviderMeta, ProviderType};
use crate::domain::providers::registry::ProfileId;
use crate::domain::providers::store::{ProviderStore, StoredProvider};

include!("workbuddy_value_tests.rs");
include!("buddy_reasoning_tests.rs");
include!("buddy_codex_tests.rs");
include!("buddy_r6_tests.rs");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodeBuddyGenerationReply {
    Value(WorkBuddyValueReply),
    Success,
    SuccessZeroCache,
    MissingChoiceFinish,
    ErrorAfterStop {
        numeric: bool,
    },
    SparseUsage,
    EchoCustomTool,
    ParallelTools(BuddyToolEnding),
    ToolFragments(BuddyToolFragments),
    BashArguments {
        valid: bool,
        prefix: bool,
    },
    HttpUnauthorized,
    HttpUnauthorizedWithLimitCode,
    HttpUnauthorizedWithTerminalCode(i64),
    OversizedHttpUnauthorized,
    LateLicenseRejected,
    ChannelRejected,
    LateChannelRejected,
    LargeAggregate,
    LargeToolStream,
    MixedSseLineEndings,
    UsageTailWithoutChoices,
    CapturedIntlUsage {
        prompt: u64,
        cached: u64,
        completion: u64,
        reasoning: u64,
    },
    WhitespaceFragments,
    DuplicateDone,
    DataAfterDone,
    DataAfterFinishReason,
    InvalidChoiceIndex,
    DuplicateChoice,
    InvalidToolIndex,
    InvalidToolCallsShape,
    LegacyFunctionCall,
    InvalidUsageShape,
    BusinessErrorWithChoices,
    TruncatedBeforeDone,
    UsageTailBeforeDoneTruncated,
    StallBeforeDone,
    StallAfterDone,
    StallAfterFinishReason,
}

#[derive(Debug, Clone)]
struct CodeBuddyRequestObservation {
    uri: String,
    headers: BTreeMap<String, String>,
    body: Value,
}

#[derive(Clone)]
struct CodeBuddyFixtureState {
    site: CodeBuddySite,
    replies: Arc<Vec<CodeBuddyGenerationReply>>,
    generation_requests: Arc<AtomicUsize>,
    config_requests: Arc<AtomicUsize>,
    catalog_override: Arc<Mutex<Option<Value>>>,
    refresh_requests: Arc<AtomicUsize>,
    account_requests: Arc<AtomicUsize>,
    upstream_body_dropped: Arc<AtomicBool>,
    observations: Arc<Mutex<Vec<CodeBuddyRequestObservation>>>,
    value_admission_dir: Arc<Mutex<Option<std::path::PathBuf>>>,
}

impl CodeBuddyFixtureState {
    fn new(site: CodeBuddySite, replies: Vec<CodeBuddyGenerationReply>) -> Self {
        Self {
            site,
            replies: Arc::new(replies),
            generation_requests: Default::default(),
            config_requests: Default::default(),
            catalog_override: Default::default(),
            refresh_requests: Default::default(),
            account_requests: Default::default(),
            upstream_body_dropped: Default::default(),
            observations: Default::default(),
            value_admission_dir: Default::default(),
        }
    }

    fn count(&self, counter: &AtomicUsize) -> usize {
        counter.load(Ordering::SeqCst)
    }

    fn generation_observations(&self) -> Vec<CodeBuddyRequestObservation> {
        self.observations.lock().unwrap().clone()
    }
}

fn site_model(site: CodeBuddySite) -> &'static str {
    match site {
        CodeBuddySite::Intl => "default-model",
        CodeBuddySite::Cn => "default",
    }
}

fn site_domain(site: CodeBuddySite) -> &'static str {
    match site {
        CodeBuddySite::Intl => "www.codebuddy.ai",
        CodeBuddySite::Cn => "copilot.tencent.com",
    }
}

fn observed_headers(headers: &HeaderMap) -> BTreeMap<String, String> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_string(), value.to_string()))
        })
        .collect()
}

async fn codebuddy_config(
    State(state): State<CodeBuddyFixtureState>,
    headers: HeaderMap,
) -> Response {
    state.config_requests.fetch_add(1, Ordering::SeqCst);
    let headers = observed_headers(&headers);
    assert_eq!(
        headers.get("x-domain").map(String::as_str),
        Some(site_domain(state.site))
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            state.catalog_override.lock().unwrap().clone().unwrap_or_else(|| json!({
                "code": 0,
                "data": {
                    "enterpriseId": "",
                    "models": [{
                        "id": site_model(state.site),
                        "name": "Fixture model",
                        "supportsToolCall": true,
                        "supportsReasoning": true,
                        "reasoning": {"defaultEffort":"high", "supportedEfforts": ["low", "medium", "high"]},
                        "maxInputTokens": 200000,
                        "maxOutputTokens": 8192
                    }]
                }
            }))
            .to_string(),
        ))
        .unwrap()
}

async fn codebuddy_accounts(State(state): State<CodeBuddyFixtureState>) -> Response {
    state.account_requests.fetch_add(1, Ordering::SeqCst);
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"code": 0, "data": {"uid": "fixture-user"}}).to_string(),
        ))
        .unwrap()
}

async fn codebuddy_refresh(
    State(state): State<CodeBuddyFixtureState>,
    headers: HeaderMap,
) -> Response {
    let request = state.refresh_requests.fetch_add(1, Ordering::SeqCst);
    let headers = observed_headers(&headers);
    assert!(headers
        .get("x-refresh-token")
        .is_some_and(|value| !value.is_empty()));
    assert_eq!(
        headers.get("x-auth-refresh-source").map(String::as_str),
        Some("plugin")
    );
    assert_eq!(
        headers.get("x-domain").map(String::as_str),
        Some(site_domain(state.site))
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({
                "code": 0,
                "data": {
                    "accessToken": format!("refreshed-access-{request}"),
                    "refreshToken": format!("refreshed-refresh-{request}"),
                    "tokenType": "Bearer",
                    "expiresIn": 3600,
                    "domain": site_domain(state.site)
                }
            })
            .to_string(),
        ))
        .unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuddyToolEnding {
    Complete,
    Length,
    PartialArguments,
    ChangedResponseId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuddyToolFragments {
    Complete,
    Split,
    Repeated,
    Conflict,
    MissingName,
    CumulativeArguments,
}

impl BuddyToolFragments {
    fn response(self) -> Response {
        let parts: &[(Option<&str>, &str)] = match self {
            Self::Complete => &[(Some("lookup"), r#"{"q":"one"}"#)],
            Self::Split => &[(Some("look"), "{"), (Some("up"), r#""q":"one"}"#)],
            Self::Repeated => &[(Some("lookup"), "{"), (Some("lookup"), r#""q":"one"}"#)],
            Self::Conflict => &[(Some("lookup"), "{"), (Some("write"), r#""q":"one"}"#)],
            Self::MissingName => &[(None, r#"{"q":"one"}"#)],
            Self::CumulativeArguments => &[(Some("lookup"), r#"{"q":"#), (None, r#"{"q":"one"}"#)],
        };
        let mut chunks = vec![chat_chunk("prefix", None)];
        for &(name, args) in parts {
            let mut function = json!({"arguments":args});
            if let Some(name) = name {
                function["name"] = json!(name);
            }
            let call = json!({"index":0,"id":"call_a","type":"function","function":function});
            let frame =
                json!({"id":BUDDY_CHAT_ID,"choices":[{"index":0,"delta":{"tool_calls":[call]}}]});
            chunks.push(Bytes::from(format!("data: {frame}\n\n")));
        }
        chunks.push(chat_chunk("", Some("tool_calls")));
        chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
        sse_response(chunks)
    }
}

const BUDDY_CHAT_ID: &str = "chatcmpl-codebuddy-fixture";

fn buddy_parallel_tool_stream(ending: BuddyToolEnding) -> Response {
    let first_id = match ending {
        BuddyToolEnding::ChangedResponseId => "chatcmpl-before-change",
        _ => BUDDY_CHAT_ID,
    };
    let mut chunks = Vec::new();
    for (call_id, value) in [("call_a", "one"), ("call_b", "two")] {
        let arguments = if matches!(ending, BuddyToolEnding::PartialArguments) {
            "{".to_string()
        } else {
            json!({"q": value}).to_string()
        };
        let call = json!({"index":0, "id":call_id, "type":"function",
            "function":{"name":"lookup", "arguments":arguments}});
        let frame = json!({"id":first_id, "choices":[{"index":0,"delta":{"tool_calls":[call]}}]});
        chunks.push(Bytes::from(format!("data: {frame}\n\n")));
    }
    let reason = match ending {
        BuddyToolEnding::Length | BuddyToolEnding::PartialArguments => "length",
        _ => "tool_calls",
    };
    chunks.push(chat_chunk("", Some(reason)));
    chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
    sse_response(chunks)
}

fn chat_chunk(content: &str, finish_reason: Option<&str>) -> Bytes {
    chat_chunk_for_model("fixture-model", content, finish_reason)
}

fn chat_chunk_for_model(model: &str, content: &str, finish_reason: Option<&str>) -> Bytes {
    Bytes::from(format!(
        "data: {}\n\n",
        json!({
            "id": BUDDY_CHAT_ID,
            "object": "chat.completion.chunk",
            "created": 1,
            "model": model,
            "choices": [{
                "index": 0,
                "delta": {"content": content, "reasoning_content": if content.is_empty() { "" } else { "think" }},
                "finish_reason": finish_reason
            }]
        })
    ))
}

fn tool_chunks_with_cache(cache_read_tokens: u64, cache_write_tokens: u64) -> Vec<Bytes> {
    vec![
        Bytes::from(format!(
            "data: {}\n\n",
            json!({
                "id": "chatcmpl-codebuddy-fixture",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "fixture-model",
                "choices": [{
                    "index": 0,
                    "delta": {
                        "content": "ready",
                        "reasoning_content": "think",
                        "tool_calls": [{
                            "index": 0,
                            "id": "call-fixture",
                            "type": "function",
                            "function": {"name": "lookup", "arguments": "{\"q\":"}
                        }]
                    },
                    "finish_reason": null
                }]
            })
        )),
        Bytes::from(format!(
            "data: {}\n\n",
            json!({
                "id": "chatcmpl-codebuddy-fixture",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "fixture-model",
                "choices": [{
                    "index": 0,
                    "delta": {"tool_calls": [{"index": 0, "function": {"arguments": "\"fixture\"}"}}]},
                    "finish_reason": "tool_calls"
                }]
            })
        )),
        Bytes::from(format!(
            "data: {}\n\n",
            json!({
                "id": "chatcmpl-codebuddy-fixture",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "fixture-model",
                "choices": [],
                "usage": {
                    "prompt_tokens": 10,
                    "completion_tokens": 3,
                    "total_tokens": 13,
                    "credit": 0.02,
                    "completion_thinking_tokens": 2,
                    "cache_read_tokens": cache_read_tokens,
                    "cache_write_tokens": cache_write_tokens,
                    "cached_tokens": 1,
                    "cache_read_input_tokens": 1,
                    "cache_creation_input_tokens": 0,
                    "prompt_cache_hit_tokens": 1,
                    "prompt_cache_miss_tokens": 9,
                    "prompt_cache_write_tokens": 0,
                    "completion_tokens_details": {},
                    "prompt_tokens_details": {
                        "cached_tokens": 2,
                        "cache_write_tokens": 1
                    }
                }
            })
        )),
    ]
}

fn tool_chunks() -> Vec<Bytes> {
    tool_chunks_with_cache(3, 2)
}

fn mixed_line_ending_stream() -> Response {
    let mut bytes = Vec::new();
    for (index, chunk) in tool_chunks().into_iter().enumerate() {
        let chunk = chunk.as_ref();
        bytes.extend_from_slice(chunk.strip_suffix(b"\n\n").unwrap());
        bytes.extend_from_slice(if index % 2 == 0 { b"\n\r\n" } else { b"\r\n\n" });
    }
    bytes.extend_from_slice(b"data: [DONE]\r\r");
    sse_response(vec![Bytes::from(bytes)])
}

fn sse_response(chunks: Vec<Bytes>) -> Response {
    let stream = async_stream::stream! {
        for chunk in chunks {
            yield Ok::<Bytes, std::convert::Infallible>(chunk);
            tokio::task::yield_now().await;
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(stream))
        .unwrap()
}

fn stalling_sse_response(first: Bytes, upstream_body_dropped: Arc<AtomicBool>) -> Response {
    struct UpstreamBodyDropGuard(Arc<AtomicBool>);

    impl Drop for UpstreamBodyDropGuard {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    let stream = async_stream::stream! {
        let _drop_guard = UpstreamBodyDropGuard(upstream_body_dropped);
        yield Ok::<Bytes, std::convert::Infallible>(first);
        std::future::pending::<()>().await;
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(stream))
        .unwrap()
}

fn success_response() -> Response {
    let mut chunks = tool_chunks();
    // Split the terminal across network body frames. The decoder must not
    // publish it until the following EOF validates the complete lifecycle.
    chunks.push(Bytes::from_static(b"data: [DO"));
    chunks.push(Bytes::from_static(b"NE]\n\n"));
    sse_response(chunks)
}

fn zero_cache_success_response() -> Response {
    let mut chunks = tool_chunks_with_cache(0, 0);
    chunks.push(Bytes::from_static(b"data: [DO"));
    chunks.push(Bytes::from_static(b"NE]\n\n"));
    sse_response(chunks)
}

fn large_memory_response(include_text: bool) -> Response {
    let fragment = "x".repeat(1_024);
    let mut chunks = Vec::with_capacity(99);
    chunks.push(chat_chunk("memory-prefix", None));
    for index in 0..96 {
        chunks.push(Bytes::from(format!(
            "data: {}\n\n",
            json!({
                "id": "chatcmpl-codebuddy-memory",
                "object": "chat.completion.chunk",
                "created": 1,
                "model": "fixture-model",
                "choices": [{
                    "index": 0,
                    "delta": {
                        "content": if include_text { fragment.as_str() } else { "" },
                        "reasoning_content": if include_text { fragment.as_str() } else { "" },
                        "tool_calls": [{
                            "index": 0,
                            "id": "call-memory",
                            "type": "function",
                            "function": {
                                "name": "lookup",
                                "arguments": if index == 0 {
                                    "{\"payload\":\""
                                } else if index == 95 {
                                    "\"}"
                                } else {
                                    fragment.as_str()
                                }
                            }
                        }]
                    },
                    "finish_reason": if index == 95 { Some("tool_calls") } else { None }
                }]
            })
        )));
    }
    chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
    sse_response(chunks)
}

async fn codebuddy_generation(
    State(state): State<CodeBuddyFixtureState>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body: Value = serde_json::from_slice(&body).unwrap();
    let first_tool_name = body
        .pointer("/tools/0/function/name")
        .cloned()
        .unwrap_or(Value::Null);
    let custom_input = body
        .pointer("/tools/0/function/parameters/properties/input")
        .is_some();
    if let Some(dir) = state.value_admission_dir.lock().unwrap().as_ref() {
        let db = rusqlite::Connection::open(crate::repository::server_sqlite::database_path(dir))
            .unwrap();
        let pending: i64 = db
            .query_row(
                "SELECT count(*) FROM value_quota_attempts WHERE metering_status='pending'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            pending, 1,
            "a durable admission must exist before generation is received"
        );
    }
    state
        .observations
        .lock()
        .unwrap()
        .push(CodeBuddyRequestObservation {
            uri: uri.to_string(),
            headers: observed_headers(&headers),
            body,
        });
    let request = state.generation_requests.fetch_add(1, Ordering::SeqCst);
    let reply = state
        .replies
        .get(request)
        .copied()
        .or_else(|| state.replies.last().copied())
        .unwrap_or(CodeBuddyGenerationReply::Success);
    match reply {
        CodeBuddyGenerationReply::ErrorAfterStop { numeric } => {
            let (header, error) = if numeric {
                ("", json!({"code":11102, "message":"missing model"}))
            } else {
                ("event: error\n", json!({"code":"upstream_stream_error","message":"upstream unavailable"}))
            };
            let payload = json!({"error":error,"usage":{"prompt_tokens":11,"completion_tokens":7,"prompt_tokens_details":{"cached_tokens":3}}});
            sse_response(vec![
                chat_chunk("buddy-prefix", None),
                chat_chunk("", Some("stop")),
                Bytes::from(format!("{header}data: {payload}\n\n")),
                Bytes::from_static(b"data: [DONE]\n\n"),
            ])
        }
        CodeBuddyGenerationReply::MissingChoiceFinish => sse_response(vec![
            chat_chunk("buddy-prefix", None), Bytes::from_static(b"data: [DONE]\n\n")
        ]),
        CodeBuddyGenerationReply::SparseUsage => {
            let snapshot = |usage: Value| Bytes::from(format!("data: {}\n\n", json!({"choices":[],"usage":usage})));
            let input = snapshot(json!({"prompt_tokens":11,"prompt_tokens_details":{"cached_tokens":3}}));
            sse_response(vec![
                chat_chunk("buddy-prefix", Some("stop")), input.clone(), input,
                snapshot(json!({"completion_tokens":0})), snapshot(json!({"completion_tokens":7})),
                Bytes::from_static(b"data: [DONE]\n\n")
            ])
        }
        CodeBuddyGenerationReply::Value(value) => workbuddy_value_reply(value),
        CodeBuddyGenerationReply::BashArguments { valid, prefix } => {
            let mut chunks = Vec::new();
            if prefix { chunks.push(chat_chunk("before-tool", None)); }
            chunks.push(Bytes::from(format!("data: {}\n\n", json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"bash-call","type":"function","function":{"name":"Bash","arguments":if valid {"{\"command\":\"printf fixture\"}"} else {"{}"}}}]},"finish_reason":"tool_calls"}]}))));
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            sse_response(chunks)
        },
        CodeBuddyGenerationReply::Success if first_tool_name == "lookup" && !custom_input => success_response(),
        CodeBuddyGenerationReply::Success if custom_input => sse_response(vec![
            Bytes::from(format!("data: {}\n\n", json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call-custom","type":"function","function":{"name":first_tool_name,"arguments":"{\"input\":\"pwd\"}"}}]},"finish_reason":"tool_calls"}]}))),
            Bytes::from_static(b"data: [DONE]\n\n")
        ]),
        CodeBuddyGenerationReply::Success => {
            // Text-only requests must not receive undeclared lookup calls.
            let mut chunks = Vec::new();
            for chunk in tool_chunks() {
                let text = std::str::from_utf8(&chunk).unwrap();
                let mut value: Value = serde_json::from_str(text.trim().strip_prefix("data: ").unwrap()).unwrap();
                if let Some(delta) = value.pointer_mut("/choices/0/delta").and_then(Value::as_object_mut) { delta.remove("tool_calls"); }
                if value.pointer("/choices/0/finish_reason") == Some(&json!("tool_calls")) { value["choices"][0]["finish_reason"] = json!("stop"); }
                chunks.push(Bytes::from(format!("data: {value}\n\n")));
            }
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            sse_response(chunks)
        },
        CodeBuddyGenerationReply::ToolFragments(kind) => kind.response(),
        CodeBuddyGenerationReply::ParallelTools(ending) => buddy_parallel_tool_stream(ending),
        CodeBuddyGenerationReply::EchoCustomTool => sse_response(vec![
            Bytes::from(format!("data: {}\n\n", json!({"id":"chatcmpl-custom", "choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call-custom","type":"function","function":{"name":first_tool_name,"arguments":"{\"input\":\"pwd\"}"}}]},"finish_reason":"tool_calls"}]}))),
            Bytes::from_static(b"data: [DONE]\n\n")
        ]),
        CodeBuddyGenerationReply::SuccessZeroCache => zero_cache_success_response(),
        CodeBuddyGenerationReply::HttpUnauthorized => Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"message": "expired"}).to_string()))
            .unwrap(),
        CodeBuddyGenerationReply::HttpUnauthorizedWithLimitCode => Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"code": 14003, "msg": "too many requests"}).to_string(),
            ))
            .unwrap(),
        CodeBuddyGenerationReply::HttpUnauthorizedWithTerminalCode(code) => Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"code": code, "msg": "authorization unavailable"}).to_string(),
            ))
            .unwrap(),
        CodeBuddyGenerationReply::OversizedHttpUnauthorized => Response::builder()
            .status(StatusCode::UNAUTHORIZED)
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"message": "x".repeat(256 * 1024)}).to_string(),
            ))
            .unwrap(),
        CodeBuddyGenerationReply::LateLicenseRejected => sse_response(vec![
            chat_chunk("discard-me", None),
            Bytes::from_static(b"data: {\"code\":12005,\"message\":\"expired\"}\n\n"),
        ]),
        CodeBuddyGenerationReply::ChannelRejected => sse_response(vec![Bytes::from_static(
            b"data: {\"code\":11128,\"message\":\"Illegal API invocation from an unapproved channel\"}\n\n",
        )]),
        CodeBuddyGenerationReply::LateChannelRejected => sse_response(vec![
            chat_chunk("partial-output", None),
            Bytes::from_static(b"data: {\"code\":11128,\"message\":\"Illegal API invocation from an unapproved channel\"}\n\n"),
        ]),
        CodeBuddyGenerationReply::LargeAggregate => large_memory_response(true),
        CodeBuddyGenerationReply::LargeToolStream => large_memory_response(false),
        CodeBuddyGenerationReply::MixedSseLineEndings => mixed_line_ending_stream(),
        CodeBuddyGenerationReply::CapturedIntlUsage { prompt, cached, completion, reasoning } => {
            // Numeric projections of the archived CodeBuddy CLI 2.142.0 usage frames.
            let usage = json!({
                "prompt_tokens": prompt,
                "completion_tokens": completion,
                "total_tokens": prompt + completion,
                "completion_thinking_tokens": reasoning,
                "completion_tokens_details": {"cached_tokens": 0, "reasoning_tokens": reasoning},
                "prompt_tokens_details": {"cached_tokens": cached},
                "cached_tokens": 0,
                "cache_read_input_tokens": 0,
                "cache_creation_input_tokens": 0,
                "prompt_cache_hit_tokens": cached,
                "prompt_cache_miss_tokens": prompt - cached,
                "prompt_cache_write_tokens": 0
            });
            let tail = json!({"id": BUDDY_CHAT_ID, "model": "default-model", "choices": [], "usage": usage});
            sse_response(vec![
                chat_chunk_for_model("default-model", "answer", None),
                chat_chunk_for_model("default-model", "", Some("stop")),
                Bytes::from(format!("data: {tail}\n\n")),
                Bytes::from_static(b"data: [DONE]\n\n"),
            ])
        }
        CodeBuddyGenerationReply::UsageTailWithoutChoices => {
            let mut chunks = tool_chunks();
            chunks.pop();
            chunks.push(Bytes::from(format!(
                "data: {}\n\n",
                json!({"usage": {
                    "prompt_tokens": 10, "completion_tokens": 3, "total_tokens": 13,
                    "cache_read_tokens": 3, "cache_write_tokens": 2
                }})
            )));
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            sse_response(chunks)
        }
        CodeBuddyGenerationReply::WhitespaceFragments => sse_response(vec![
            chat_chunk("left", None),
            chat_chunk(" ", None),
            chat_chunk("right", Some("stop")),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::DuplicateDone => {
            let mut chunks = tool_chunks();
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            sse_response(chunks)
        }
        CodeBuddyGenerationReply::DataAfterDone => {
            let mut chunks = tool_chunks();
            chunks.push(Bytes::from_static(b"data: [DONE]\n\n"));
            chunks.push(chat_chunk("too-late", Some("stop")));
            sse_response(chunks)
        }
        CodeBuddyGenerationReply::DataAfterFinishReason => sse_response(vec![
            chat_chunk("finished", Some("stop")),
            chat_chunk("too-late", None),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::InvalidChoiceIndex => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":\"invalid\",\"delta\":{\"content\":\"misleading\"},\"finish_reason\":\"stop\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::DuplicateChoice => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"left\"},\"finish_reason\":null},{\"index\":0,\"delta\":{\"content\":\"right\"},\"finish_reason\":\"stop\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::InvalidToolIndex => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":null,\"id\":\"call-1\",\"type\":\"function\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::InvalidToolCallsShape => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":\"\"},\"finish_reason\":\"tool_calls\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::LegacyFunctionCall => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":0,\"delta\":{\"function_call\":{\"name\":\"lookup\",\"arguments\":\"{}\"}},\"finish_reason\":\"function_call\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::InvalidUsageShape => sse_response(vec![
            Bytes::from_static(
                b"data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"misleading\"},\"finish_reason\":\"stop\"}],\"usage\":-1}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::BusinessErrorWithChoices => sse_response(vec![
            Bytes::from_static(
                b"data: {\"code\":14003,\"msg\":\"too many requests\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"misleading\"},\"finish_reason\":\"stop\"}]}\n\n",
            ),
            Bytes::from_static(b"data: [DONE]\n\n"),
        ]),
        CodeBuddyGenerationReply::TruncatedBeforeDone => {
            sse_response(vec![chat_chunk("truncated", None)])
        }
        CodeBuddyGenerationReply::UsageTailBeforeDoneTruncated => {
            let mut chunks = vec![chat_chunk("before-tool", None)];
            chunks.extend(tool_chunks());
            sse_response(chunks)
        },
        CodeBuddyGenerationReply::StallBeforeDone => stalling_sse_response(
            chat_chunk("cancel-before-done", None),
            Arc::clone(&state.upstream_body_dropped),
        ),
        CodeBuddyGenerationReply::StallAfterDone => {
            let mut first = chat_chunk("cancel-after-done", None).to_vec();
            first.extend_from_slice(b"data: [DONE]\n\n");
            stalling_sse_response(Bytes::from(first), Arc::clone(&state.upstream_body_dropped))
        }
        CodeBuddyGenerationReply::StallAfterFinishReason => {
            let mut first = chat_chunk("cancel-after-finish", Some("stop")).to_vec();
            first.extend_from_slice(b"data: [DONE]\n\n");
            stalling_sse_response(Bytes::from(first), Arc::clone(&state.upstream_body_dropped))
        }
    }
}

async fn spawn_codebuddy_upstream(
    site: CodeBuddySite,
    replies: Vec<CodeBuddyGenerationReply>,
) -> (
    std::net::SocketAddr,
    CodeBuddyFixtureState,
    tokio::task::JoinHandle<()>,
) {
    let state = CodeBuddyFixtureState::new(site, replies);
    let app = axum::Router::new()
        .route(CODEBUDDY_CONFIG_PATH, get(codebuddy_config))
        .route(CODEBUDDY_ACCOUNTS_PATH, get(codebuddy_accounts))
        .route(CODEBUDDY_REFRESH_PATH, post(codebuddy_refresh))
        .route(CODEBUDDY_CHAT_PATH, post(codebuddy_generation))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (address, state, server)
}

fn codebuddy_test_state(name: &str) -> ServerState {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    crate::state::ServerStateInner::load(
        crate::cli::Cli {
            host: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            port: 0,
            config_dir: Some(
                std::env::temp_dir().join(format!("tokenswitch-client-codebuddy-{name}-{nanos}")),
            ),
            web_dist_dir: None,
            log_level: "warn".to_string(),
            command: None,
        },
        Arc::new(crate::logging::LogCapture::new(
            crate::logging::RING_BUFFER_CAPACITY,
        )),
    )
    .unwrap()
}

fn codebuddy_profile_id(app: AppKind) -> &'static str {
    match app {
        AppKind::Claude => "claude.codebuddy_oauth",
        AppKind::Codex => "codex.codebuddy_oauth",
        AppKind::Gemini => "gemini.codebuddy_oauth",
    }
}

fn codebuddy_stored_provider(name: &str, app: AppKind, account_id: &str) -> StoredProvider {
    let mut stored = StoredProvider {
        app,
        provider: Provider {
            id: format!("{name}-provider"),
            name: format!("CodeBuddy {name}"),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                auth_binding: Some(AuthBinding {
                    source: Some("account_store".to_string()),
                    auth_provider: Some("codebuddy_oauth".to_string()),
                    account_id: Some(account_id.to_string()),
                    auth_identity_generation: Some(1),
                }),
                provider_type: Some("codebuddy_oauth".to_string()),
                ..ProviderMeta::default()
            }),
            extra: Default::default(),
        },
        provider_type: ProviderType::CodeBuddyOAuth,
        provider_type_id: "codebuddy_oauth".to_string(),
        resource: Default::default(),
    };
    stored.resource.profile_id = Some(ProfileId::parse(codebuddy_profile_id(app)).unwrap());
    stored.resource.profile_schema_revision = Some(1);
    stored.resource.revision = 1;
    stored
}

async fn install_codebuddy_account(
    state: &ServerState,
    name: &str,
    site: CodeBuddySite,
    origin: &str,
) -> String {
    let account_id = format!("{name}-account");
    let account_id_for_state = account_id.clone();
    let origin = origin.trim_end_matches('/').to_string();
    state
        .mutate_accounts_immediate(move |accounts| {
            accounts.upsert(
                serde_json::from_value(json!({
                    "id": account_id_for_state,
                    "providerType": "codebuddy_oauth",
                    "accessToken": "initial-access",
                    "refreshToken": "initial-refresh",
                    "tokenType": "Bearer",
                    "expiresAt": i64::MAX / 2,
                    "profile": {
                        "site": site.as_str(),
                        "domain": site_domain(site),
                        "uid": "fixture-user",
                        "enterpriseId": "",
                        "name": "Fixture User",
                        "clientVersion": crate::domain::codebuddy::CODEBUDDY_CLIENT_VERSION,
                        "productPlatform": crate::domain::codebuddy::CODEBUDDY_PLATFORM
                    },
                    "raw": {
                        "observedAtMs": chrono::Utc::now().timestamp_millis(),
                        "codeBuddyRefreshReceipt": {
                            "site": site.as_str(),
                            "domain": site_domain(site),
                            "receivedAtMs": chrono::Utc::now().timestamp_millis()
                        },
                        "testCodeBuddyBaseUrl": origin
                    }
                }))
                .unwrap(),
            );
        })
        .await
        .unwrap();
    account_id
}

async fn install_codebuddy_provider(
    state: &ServerState,
    name: &str,
    app: AppKind,
    site: CodeBuddySite,
    origin: &str,
) -> (String, String) {
    install_buddy_provider(state, ProviderType::CodeBuddyOAuth, name, app, site, origin).await
}

async fn install_buddy_provider(
    state: &ServerState,
    product: ProviderType,
    name: &str,
    app: AppKind,
    site: CodeBuddySite,
    origin: &str,
) -> (String, String) {
    let account_id = install_codebuddy_account(state, name, site, origin).await;
    let mut stored = codebuddy_stored_provider(name, app, &account_id);
    if product == ProviderType::WorkBuddyOAuth {
        let id = account_id.clone();
        state
            .mutate_accounts_immediate(move |accounts| {
                let account = accounts
                    .accounts
                    .iter_mut()
                    .find(|account| account.id == id)
                    .unwrap();
                account.provider_type = product;
                account.profile.as_mut().unwrap()["productPlatform"] = json!(
                    crate::domain::codebuddy::buddy_product_policy(product, site)
                        .unwrap()
                        .auth_platform
                );
            })
            .await
            .unwrap();
        stored.provider_type = product;
        stored.provider_type_id = product.as_str().to_string();
        stored.resource.profile_id =
            Some(ProfileId::parse(format!("{}.workbuddy_oauth", app.as_str())).unwrap());
        let meta = stored.provider.meta.as_mut().unwrap();
        meta.provider_type = Some(product.as_str().to_string());
        meta.auth_binding.as_mut().unwrap().auth_provider = Some(product.as_str().to_string());
    }
    let provider_id = stored.provider.id.clone();
    let accounts = state.accounts_snapshot().await;
    let mut providers = ProviderStore {
        providers: vec![stored],
        ..ProviderStore::default()
    };
    providers.rebuild_runtime_index(&accounts).unwrap();
    state.replace_provider_store_for_test(providers).await;
    (provider_id, account_id)
}

async fn install_codebuddy_decoy(
    state: &ServerState,
    name: &str,
    app: AppKind,
    site: CodeBuddySite,
    origin: &str,
) {
    let account_id = install_codebuddy_account(state, name, site, origin).await;
    let stored = codebuddy_stored_provider(name, app, &account_id);
    let accounts = state.accounts_snapshot().await;
    let mut providers = state.providers.read().await.clone();
    providers.providers.push(stored);
    providers.rebuild_runtime_index(&accounts).unwrap();
    state.replace_provider_store_for_test(providers).await;
}

async fn install_codebuddy_share(
    state: &ServerState,
    share_id: &str,
    app: AppKind,
    provider_id: &str,
    owner: &str,
) {
    let product = state
        .providers_snapshot()
        .await
        .providers
        .iter()
        .find(|stored| stored.app == app && stored.provider.id == provider_id)
        .unwrap()
        .provider_type;
    let share_id = share_id.to_string();
    let provider_id = provider_id.to_string();
    let owner = owner.to_string();
    state
        .mutate_shares_immediate(move |shares| {
            shares.shares.push(
                serde_json::from_value(json!({
                    "id": share_id,
                    "app": app,
                    "providerId": provider_id,
                    "providerType": product.as_str(),
                    "ownerEmail": owner,
                    "enabled": true,
                    "status": "active",
                    "bindings": [{
                        "app": app,
                        "providerId": provider_id,
                        "providerType": product.as_str()
                    }],
                    "userGrants": {
                        owner.clone(): {"email": owner, "role": "owner", "active": true}
                    }
                }))
                .unwrap(),
            );
        })
        .await
        .unwrap();
}

fn codebuddy_headers(share_id: &str, user: &str, session: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(
        "x-tokenswitch-share-id",
        HeaderValue::from_str(share_id).unwrap(),
    );
    headers.insert(
        "x-tokenswitch-user-email",
        HeaderValue::from_str(user).unwrap(),
    );
    headers.insert(
        "x-tokenswitch-session-id",
        HeaderValue::from_str(session).unwrap(),
    );
    headers
}

fn surface_request(app: AppKind, stream_requested: bool) -> (ProxyRoute, Option<String>, Bytes) {
    match app {
        AppKind::Claude => (
            ProxyRoute::ClaudeMessages,
            None,
            Bytes::from(
                json!({
                    "model": "auto",
                    "system": "claude-system",
                    "max_tokens": 64,
                    "thinking": {"type": "enabled", "budget_tokens": 1024},
                    "tools": [{"name": "lookup", "description": "Lookup", "input_schema": {"type": "object", "properties": {"q": {"type": "string"}}}}],
                    "messages": [{"role": "user", "content": "claude-user"}],
                    "stream": stream_requested
                })
                .to_string(),
            ),
        ),
        AppKind::Codex => (
            ProxyRoute::CodexResponses,
            None,
            Bytes::from(
                json!({
                    "model": "auto",
                    "instructions": "codex-system",
                    "input": "codex-user",
                    "reasoning": {"effort": "high"},
                    "tools": [{"type": "function", "name": "lookup", "description": "Lookup", "parameters": {"type": "object", "properties": {"q": {"type": "string"}}}}],
                    "stream": stream_requested
                })
                .to_string(),
            ),
        ),
        AppKind::Gemini => (
            ProxyRoute::Gemini,
            Some(format!(
                "models/auto:{}",
                if stream_requested {
                    "streamGenerateContent"
                } else {
                    "generateContent"
                }
            )),
            Bytes::from(
                json!({
                    "systemInstruction": {"parts": [{"text": "gemini-system"}]},
                    "contents": [{"role": "user", "parts": [{"text": "gemini-user"}]}],
                    "tools": [{"functionDeclarations": [{"name": "lookup", "description": "Lookup", "parameters": {"type": "object", "properties": {"q": {"type": "string"}}}}]}]
                })
                .to_string(),
            ),
        ),
    }
}

async fn forward_codebuddy_surface(
    state: ServerState,
    app: AppKind,
    provider_id: String,
    share_id: &str,
    stream_requested: bool,
) -> Result<Response, ProxyError> {
    let (route, gemini_path, body) = surface_request(app, stream_requested);
    super::forward_for_test_surface(
        state,
        route,
        provider_id,
        gemini_path,
        codebuddy_headers(share_id, "owner@example.com", "fixture-session"),
        body,
    )
    .await
}

async fn collect(response: Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec()
}

fn codebuddy_response_payloads(body: &str, stream_requested: bool) -> Vec<Value> {
    if !stream_requested {
        return vec![serde_json::from_str(body).unwrap()];
    }
    body.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|payload| *payload != "[DONE]")
        .map(|payload| serde_json::from_str(payload).unwrap())
        .collect()
}

fn assert_codebuddy_cache_usage(
    app: AppKind,
    stream_requested: bool,
    body: &str,
    (prompt, completion): (u64, u64),
    reasoning: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
) {
    let payloads = codebuddy_response_payloads(body, stream_requested);
    match app {
        AppKind::Claude => {
            let usage = if stream_requested {
                payloads
                    .iter()
                    .find(|payload| {
                        payload.get("type").and_then(Value::as_str) == Some("message_delta")
                            && payload.get("usage").is_some()
                    })
                    .and_then(|payload| payload.get("usage"))
                    .unwrap()
            } else {
                payloads[0].get("usage").unwrap()
            };
            assert_eq!(
                usage["input_tokens"],
                prompt.saturating_sub(cache_read_tokens + cache_write_tokens),
                "{body}"
            );
            assert_eq!(usage["output_tokens"], completion);
            assert_eq!(usage["cache_read_input_tokens"], cache_read_tokens);
            assert_eq!(usage["cache_creation_input_tokens"], cache_write_tokens);
        }
        AppKind::Codex => {
            let usage = if stream_requested {
                payloads
                    .iter()
                    .find(|payload| {
                        matches!(
                            payload.get("type").and_then(Value::as_str),
                            Some("response.completed" | "response.incomplete")
                        )
                    })
                    .and_then(|payload| payload.pointer("/response/usage"))
                    .unwrap()
            } else {
                payloads[0].get("usage").unwrap()
            };
            assert_eq!(usage["input_tokens"], prompt);
            assert_eq!(usage["output_tokens"], completion);
            assert_eq!(usage["total_tokens"], prompt + completion);
            assert_eq!(
                usage["input_tokens_details"]["cached_tokens"],
                cache_read_tokens
            );
            assert_eq!(
                usage["input_tokens_details"]["cache_write_tokens"],
                cache_write_tokens
            );
        }
        AppKind::Gemini => {
            let usage = payloads
                .iter()
                .find_map(|payload| payload.get("usageMetadata"))
                .unwrap();
            assert_eq!(usage["promptTokenCount"], prompt);
            assert_eq!(
                usage["candidatesTokenCount"],
                completion - reasoning,
                "{body}"
            );
            assert_eq!(
                usage["thoughtsTokenCount"].as_u64().unwrap_or(0),
                reasoning,
                "{body}"
            );
            assert_eq!(usage["totalTokenCount"], prompt + completion);
            assert_eq!(usage["cachedContentTokenCount"], cache_read_tokens);
        }
    }
}

fn run_codebuddy_async_test<F>(future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    std::thread::Builder::new()
        .name("codebuddy-http-fixture".to_string())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(future);
        })
        .unwrap()
        .join()
        .unwrap();
}

fn assert_generation_observation(observation: &CodeBuddyRequestObservation, site: CodeBuddySite) {
    assert_eq!(observation.uri, CODEBUDDY_CHAT_PATH);
    assert_eq!(
        observation.headers.get("x-user-id").map(String::as_str),
        Some("fixture-user")
    );
    assert_eq!(
        observation.headers.get("x-domain").map(String::as_str),
        Some(site_domain(site))
    );
    assert_eq!(
        observation.headers.get("x-product").map(String::as_str),
        Some("SaaS")
    );
    assert_eq!(
        observation
            .headers
            .get("x-no-enterprise-id")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(
        observation.headers.get("user-agent").map(String::as_str),
        Some("CLI/2.142.0 CodeBuddy/2.142.0")
    );
    assert!(observation
        .headers
        .get("authorization")
        .is_some_and(|value| value.starts_with("Bearer ")));
    let request_id = observation.headers.get("x-request-id").unwrap();
    for header in [
        "x-conversation-id",
        "x-conversation-request-id",
        "x-conversation-message-id",
        "x-root-request-id",
    ] {
        assert_eq!(observation.headers.get(header), Some(request_id));
    }
    match site {
        CodeBuddySite::Intl => {
            assert!(!observation.headers.contains_key("origin"));
            assert!(!observation.headers.contains_key("referer"));
        }
        CodeBuddySite::Cn => {
            assert_eq!(
                observation.headers.get("origin").map(String::as_str),
                Some("https://www.codebuddy.cn")
            );
            assert_eq!(
                observation.headers.get("referer").map(String::as_str),
                Some("https://www.codebuddy.cn/")
            );
        }
    }
    assert_eq!(observation.body["model"], site_model(site));
    assert_eq!(observation.body["stream"], true);
    assert_eq!(observation.body["stream_options"]["include_usage"], true);
    assert_eq!(observation.body["messages"][0]["role"], "system");
    assert_eq!(observation.body["tools"][0]["function"]["name"], "lookup");
}

#[test]
fn buddy_auto_catalog_selection_reaches_four_surfaces_and_fails_closed_after_revocation() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                for route in [
                    ProxyRoute::ClaudeMessages,
                    ProxyRoute::CodexResponses,
                    ProxyRoute::CodexChatCompletions,
                ] {
                    for stream in [false, true] {
                        let (address, fixture, server) =
                            spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success])
                                .await;
                        let catalog = json!({"code":0,"data":{
                            "enterpriseId":"",
                            "models":[{"id":site_model(site)},
                                {"id":"glm-5.2","supportsToolCall":true,"supportsReasoning":true,"reasoning":{"defaultEffort":"high","supportedEfforts":["low","medium","high"]}},
                                {"id":"hy3","supportsToolCall":true,"supportsReasoning":true,"reasoning":{"defaultEffort":"high","supportedEfforts":["low","medium","high"]}},
                                {"id":"unreviewed-model","supportsToolCall":true}],
                            "agents":[{"name":"cli","models":["unreviewed-model","hy3","glm-5.2"]}]
                        }});
                        *fixture.catalog_override.lock().unwrap() = Some(catalog.clone());
                        let state = codebuddy_test_state("buddy-auto-cli-surfaces");
                        let (id, account_id) = install_buddy_provider(
                            &state,
                            product,
                            "auto-cli",
                            route.app(),
                            site,
                            &format!("http://{address}"),
                        )
                        .await;
                        let mut providers = state.providers_snapshot().await;
                        providers.providers[0].provider.settings_config["modelMapping"] =
                            json!({"mode":"passthrough"});
                        providers
                            .rebuild_runtime_index(&state.accounts_snapshot().await)
                            .unwrap();
                        let plan = providers.runtime_plan(route.app(), &id).unwrap();
                        state.replace_provider_store_for_test(providers).await;
                        install_codebuddy_share(
                            &state,
                            "auto-cli-share",
                            route.app(),
                            &id,
                            "owner@example.com",
                        )
                        .await;
                        let (_, path, body) = surface_request(route.app(), stream);
                        let body = if route == ProxyRoute::CodexChatCompletions {
                            Bytes::from(json!({"model":"auto","stream":stream,"messages":[{"role":"user","content":"hi"}]}).to_string())
                        } else {
                            body
                        };
                        let response = super::forward_for_test_surface(
                            state.clone(),
                            route,
                            id.clone(),
                            path.clone(),
                            codebuddy_headers("auto-cli-share", "owner@example.com", "auto-cli"),
                            body.clone(),
                        )
                        .await
                        .unwrap();
                        assert_eq!(
                            response.status(),
                            StatusCode::OK,
                            "{product:?}/{site:?}/{route:?}/{stream}"
                        );
                        assert_eq!(
                            response
                                .extensions()
                                .get::<crate::proxy::codebuddy_runtime::BuddyResolvedModel>()
                                .unwrap()
                                .0,
                            "hy3"
                        );
                        assert!(String::from_utf8_lossy(&collect(response).await).contains("ready"));
                        assert_eq!(fixture.generation_observations()[0].body["model"], "hy3");

                        // An explicit model outside the active channel is never substituted.
                        let mut explicit: Value = serde_json::from_slice(&body).unwrap();
                        explicit["model"] = json!(site_model(site));
                        let explicit_path = (route == ProxyRoute::Gemini).then(|| {
                            format!(
                                "models/{}:{}",
                                site_model(site),
                                if stream {
                                    "streamGenerateContent"
                                } else {
                                    "generateContent"
                                }
                            )
                        });
                        let denied = super::forward_for_test_surface(
                            state.clone(),
                            route,
                            id.clone(),
                            explicit_path,
                            codebuddy_headers("auto-cli-share", "owner@example.com", "auto-cli"),
                            Bytes::from(serde_json::to_vec(&explicit).unwrap()),
                        )
                        .await
                        .unwrap_err();
                        assert_eq!(denied.status, StatusCode::FORBIDDEN);
                        assert!(denied
                            .message
                            .starts_with(crate::domain::codebuddy::buddy_product_label(product)));
                        assert_eq!(fixture.count(&fixture.generation_requests), 1);

                        // A new authoritative empty catalog cannot revive the prior auto choice.
                        let prepared = state
                            .prepare_codebuddy_runtime(
                                route.app(),
                                &id,
                                plan.provider_revision,
                                &plan.runtime_fingerprint,
                                &account_id,
                                1,
                                std::time::Duration::from_secs(2),
                            )
                            .await
                            .unwrap();
                        let mut empty = catalog;
                        empty["data"]["agents"] = json!([]);
                        *fixture.catalog_override.lock().unwrap() = Some(empty);
                        state
                            .invalidate_codebuddy_runtime_scope(&prepared.scope)
                            .await;
                        let denied = super::forward_for_test_surface(
                            state.clone(),
                            route,
                            id,
                            path,
                            codebuddy_headers("auto-cli-share", "owner@example.com", "auto-cli"),
                            body,
                        )
                        .await
                        .unwrap_err();
                        assert_eq!(denied.status, StatusCode::BAD_REQUEST);
                        assert_eq!(fixture.count(&fixture.generation_requests), 1);
                        assert_eq!(fixture.count(&fixture.config_requests), 2);
                        assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                        assert_eq!(fixture.count(&fixture.account_requests), 0);
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn codebuddy_http_fixture_covers_both_sites_all_surfaces_and_response_modes() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for stream_requested in [false, true] {
                    for (cache_case, reply, cache_read_tokens, cache_write_tokens) in [
                        ("cache", CodeBuddyGenerationReply::Success, 3, 2),
                        (
                            "explicit-zero",
                            CodeBuddyGenerationReply::SuccessZeroCache,
                            0,
                            0,
                        ),
                    ] {
                        let name = format!(
                            "codebuddy-{}-{}-{}-{cache_case}",
                            site.as_str(),
                            app.as_str(),
                            if stream_requested { "stream" } else { "json" }
                        );
                        let (address, fixture, server) =
                            spawn_codebuddy_upstream(site, vec![reply]).await;
                        let state = codebuddy_test_state(&name);
                        let origin = format!("http://{address}");
                        let (provider_id, _) =
                            install_codebuddy_provider(&state, &name, app, site, &origin).await;
                        let share_id = format!("{name}-share");
                        install_codebuddy_share(
                            &state,
                            &share_id,
                            app,
                            &provider_id,
                            "owner@example.com",
                        )
                        .await;

                        let response = forward_codebuddy_surface(
                            state.clone(),
                            app,
                            provider_id,
                            &share_id,
                            stream_requested,
                        )
                        .await
                        .unwrap();
                        assert_eq!(response.status(), StatusCode::OK, "{name}");
                        let body = String::from_utf8(collect(response).await).unwrap();
                        assert!(body.contains("ready"), "{name}: {body}");
                        assert!(body.contains("lookup"), "{name}: {body}");
                        assert!(body.contains("think"), "{name}: {body}");
                        assert_codebuddy_cache_usage(
                            app,
                            stream_requested,
                            &body,
                            (10, 3),
                            0,
                            cache_read_tokens,
                            cache_write_tokens,
                        );
                        if stream_requested {
                            assert!(
                                body.contains("message_stop")
                                    || body.contains("response.completed")
                                    || body.contains("finishReason"),
                                "{name}: {body}"
                            );
                            let usage = state.usage_snapshot().await;
                            let log = usage.logs.last().expect("CodeBuddy stream usage log");
                            assert_eq!(log.stream_status.as_deref(), Some("completed"), "{name}");
                            assert_eq!(log.status_code, 200, "{name}");
                        }
                        assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                        assert_eq!(fixture.count(&fixture.config_requests), 1, "{name}");
                        assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                        let observations = fixture.generation_observations();
                        assert_eq!(observations.len(), 1, "{name}");
                        assert_generation_observation(&observations[0], site);
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn codebuddy_whitespace_fragments_reach_both_sites_and_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name =
                        format!("codebuddy-whitespace-{}-{app:?}-{streaming}", site.as_str());
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::WhitespaceFragments],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let response =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .unwrap();
                    assert_eq!(response.status(), StatusCode::OK, "{name}");
                    let body = String::from_utf8(collect(response).await).unwrap();
                    if streaming {
                        assert!(body.contains(":\" \""), "{name}: {body}");
                    } else {
                        assert!(body.contains("left right"), "{name}: {body}");
                    }
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_mixed_sse_line_endings_reach_all_surfaces_without_losing_usage() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for stream_requested in [false, true] {
                    let name = format!(
                        "codebuddy-mixed-lines-{}-{}-{}",
                        site.as_str(),
                        app.as_str(),
                        if stream_requested { "stream" } else { "json" }
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::MixedSseLineEndings],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let response = forward_codebuddy_surface(
                        state.clone(),
                        app,
                        provider_id,
                        &share_id,
                        stream_requested,
                    )
                    .await
                    .unwrap();
                    assert_eq!(response.status(), StatusCode::OK, "{name}");
                    let body = String::from_utf8(collect(response).await).unwrap();
                    assert!(body.contains("ready"), "{name}: {body}");
                    assert!(body.contains("lookup"), "{name}: {body}");
                    assert_codebuddy_cache_usage(app, stream_requested, &body, (10, 3), 0, 3, 2);
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_usage_tail_without_choices_reaches_both_sites_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-usage-no-choices-{}-{}-{streaming}",
                        site.as_str(),
                        app.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::UsageTailWithoutChoices],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let response =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .unwrap();
                    assert_eq!(response.status(), StatusCode::OK, "{name}");
                    let body = String::from_utf8(collect(response).await).unwrap();
                    assert!(body.contains("ready"), "{name}: {body}");
                    assert_codebuddy_cache_usage(app, streaming, &body, (10, 3), 0, 3, 2);
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_catalog_refetches_for_same_generation_credential_and_profile_changes() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for changed in ["credential", "profile"] {
                let name = format!("codebuddy-cache-{}-{changed}", site.as_str());
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success]).await;
                let state = codebuddy_test_state(&name);
                let origin = format!("http://{address}");
                let (provider_id, account_id) =
                    install_codebuddy_provider(&state, &name, AppKind::Codex, site, &origin).await;
                let share_id = format!("{name}-share");
                install_codebuddy_share(
                    &state,
                    &share_id,
                    AppKind::Codex,
                    &provider_id,
                    "owner@example.com",
                )
                .await;
                let first = forward_codebuddy_surface(
                    state.clone(),
                    AppKind::Codex,
                    provider_id.clone(),
                    &share_id,
                    false,
                )
                .await
                .unwrap();
                let _ = collect(first).await;
                assert_eq!(fixture.count(&fixture.config_requests), 1);
                let original_account = state.find_account_by_id(&account_id).await.unwrap();

                state
                    .mutate_accounts_immediate(|accounts| {
                        let account = accounts
                            .accounts
                            .iter_mut()
                            .find(|account| account.id == account_id)
                            .unwrap();
                        match changed {
                            "credential" => {
                                account.access_token = Some("same-generation-new-token".to_string())
                            }
                            "profile" => {
                                account.profile.as_mut().unwrap()["uid"] =
                                    json!("fixture-user-next")
                            }
                            _ => unreachable!(),
                        }
                    })
                    .await
                    .unwrap();
                let second = forward_codebuddy_surface(
                    state.clone(),
                    AppKind::Codex,
                    provider_id.clone(),
                    &share_id,
                    false,
                )
                .await
                .unwrap();
                let _ = collect(second).await;
                assert_eq!(fixture.count(&fixture.config_requests), 2, "{name}");
                assert_eq!(fixture.count(&fixture.generation_requests), 2, "{name}");
                let account = state.find_account_by_id(&account_id).await.unwrap();
                assert_eq!(
                    account.auth_identity_generation,
                    original_account.auth_identity_generation
                );
                assert_eq!(
                    account.token_refresh_generation,
                    original_account.token_refresh_generation
                );
                server.abort();
            }
        }
    });
}

#[test]
fn codebuddy_request_memory_rejects_all_surfaces_before_any_upstream_request() {
    run_codebuddy_async_test(async {
        for app in [AppKind::Claude, AppKind::Codex] {
            let name = format!("codebuddy-memory-pre-network-{}", app.as_str());
            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![CodeBuddyGenerationReply::Success],
            )
            .await;
            let (_, _, body) = surface_request(app, false);
            let mut state = codebuddy_test_state(&name);
            state = crate::state::ServerStateInner::configure_test_state(state, |state| {
                state.request_body_limits.memory_budget_bytes = body.len().saturating_add(1);
            });
            let (provider_id, _) = install_codebuddy_provider(
                &state,
                &name,
                app,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = format!("{name}-share");
            install_codebuddy_share(&state, &share_id, app, &provider_id, "owner@example.com")
                .await;

            let error = forward_codebuddy_surface(state, app, provider_id, &share_id, false)
                .await
                .unwrap_err();
            assert!(error.is_request_memory_exhausted(), "{app:?}: {error:?}");
            assert_eq!(error.error_code(), "tokenswitch_request_memory_exhausted");
            assert_eq!(fixture.count(&fixture.config_requests), 0, "{app:?}");
            assert_eq!(fixture.count(&fixture.generation_requests), 0, "{app:?}");
            server.abort();
        }
    });
}

#[test]
fn codebuddy_nonstream_content_reasoning_and_tool_aggregate_is_memory_bounded() {
    run_codebuddy_async_test(async {
        let name = "codebuddy-memory-nonstream-aggregate";
        let (address, fixture, server) = spawn_codebuddy_upstream(
            CodeBuddySite::Intl,
            vec![CodeBuddyGenerationReply::LargeAggregate],
        )
        .await;
        let mut state = codebuddy_test_state(name);
        state = crate::state::ServerStateInner::configure_test_state(state, |state| {
            state.request_body_limits.memory_budget_bytes = 192 * 1024;
        });
        let (provider_id, _) = install_codebuddy_provider(
            &state,
            name,
            AppKind::Claude,
            CodeBuddySite::Intl,
            &format!("http://{address}"),
        )
        .await;
        let share_id = format!("{name}-share");
        install_codebuddy_share(
            &state,
            &share_id,
            AppKind::Claude,
            &provider_id,
            "owner@example.com",
        )
        .await;

        let error = forward_codebuddy_surface(
            state.clone(),
            AppKind::Claude,
            provider_id,
            &share_id,
            false,
        )
        .await
        .unwrap_err();
        assert!(error.is_request_memory_exhausted(), "{error:?}");
        assert_eq!(fixture.count(&fixture.config_requests), 1);
        assert_eq!(fixture.count(&fixture.generation_requests), 1);
        let usage = state.usage.read().await.logs.last().cloned().unwrap();
        assert_eq!(usage.stream_status, None);
        assert_eq!(usage.failure_kind.as_deref(), Some("memory_capacity"));
        assert_eq!(usage.outcome, UsageOutcome::InternalError);
        server.abort();
    });
}

#[test]
fn codebuddy_stream_bridge_memory_exhaustion_emits_one_redacted_terminal() {
    run_codebuddy_async_test(async {
        for app in [AppKind::Claude, AppKind::Codex] {
            let name = format!("codebuddy-memory-stream-tools-{}", app.as_str());
            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![if app == AppKind::Claude {
                    CodeBuddyGenerationReply::LargeAggregate
                } else {
                    CodeBuddyGenerationReply::LargeToolStream
                }],
            )
            .await;
            let mut state = codebuddy_test_state(&name);
            state = crate::state::ServerStateInner::configure_test_state(state, |state| {
                state.request_body_limits.memory_budget_bytes = 128 * 1024;
            });
            let (provider_id, _) = install_codebuddy_provider(
                &state,
                &name,
                app,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = format!("{name}-share");
            install_codebuddy_share(&state, &share_id, app, &provider_id, "owner@example.com")
                .await;

            let response =
                forward_codebuddy_surface(state.clone(), app, provider_id, &share_id, true)
                    .await
                    .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{app:?}");
            let body = String::from_utf8(collect(response).await).unwrap();
            if app != AppKind::Gemini {
                assert_eq!(
                    body.matches("tokenswitch_request_memory_exhausted").count(),
                    1,
                    "{app:?}: {body}"
                );
            }
            match app {
                AppKind::Claude => assert_eq!(body.matches("event: error").count(), 1, "{body}"),
                AppKind::Codex => {
                    assert_eq!(body.matches("event: response.failed").count(), 1, "{body}")
                }
                AppKind::Gemini => super::assert_gemini_stream_error(
                    &body,
                    503,
                    "UNAVAILABLE",
                    "TOKENSWITCH_REQUEST_MEMORY_EXHAUSTED",
                ),
            }
            assert!(
                !body.contains("resident-memory budget exhausted for"),
                "{app:?}: {body}"
            );
            assert_eq!(fixture.count(&fixture.generation_requests), 1, "{app:?}");
            assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{app:?}");
            let usage = state.usage.read().await.logs.last().cloned().unwrap();
            assert_eq!(
                usage.stream_status.as_deref(),
                Some("memory_capacity"),
                "{app:?}"
            );
            assert_eq!(
                usage.failure_kind.as_deref(),
                Some("memory_capacity"),
                "{app:?}"
            );
            assert_eq!(usage.outcome, UsageOutcome::InternalError, "{app:?}");
            server.abort();
        }
    });
}

#[test]
fn codebuddy_memory_exhaustion_never_replays_or_refreshes_on_either_site() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            let name = format!("codebuddy-memory-auth-no-replay-{}", site.as_str());
            let (address, fixture, server) = spawn_codebuddy_upstream(
                site,
                vec![CodeBuddyGenerationReply::OversizedHttpUnauthorized],
            )
            .await;
            let mut state = codebuddy_test_state(&name);
            state = crate::state::ServerStateInner::configure_test_state(state, |state| {
                state.request_body_limits.memory_budget_bytes = 128 * 1024;
            });
            let (provider_id, _) = install_codebuddy_provider(
                &state,
                &name,
                AppKind::Codex,
                site,
                &format!("http://{address}"),
            )
            .await;
            let share_id = format!("{name}-share");
            install_codebuddy_share(
                &state,
                &share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;

            let error =
                forward_codebuddy_surface(state, AppKind::Codex, provider_id, &share_id, false)
                    .await
                    .unwrap_err();
            assert!(error.is_request_memory_exhausted(), "{site:?}: {error:?}");
            assert_eq!(fixture.count(&fixture.config_requests), 1, "{site:?}");
            assert_eq!(fixture.count(&fixture.generation_requests), 1, "{site:?}");
            assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{site:?}");
            server.abort();
        }
    });
}

#[test]
fn codebuddy_both_sites_keep_one_request_budget_across_401_recovery() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                let name = format!("codebuddy-memory-auth-recovery-{}", site.as_str());
                let (address, fixture, server) = spawn_codebuddy_upstream(
                    site,
                    vec![
                        CodeBuddyGenerationReply::HttpUnauthorized,
                        CodeBuddyGenerationReply::Success,
                    ],
                )
                .await;
                let mut state = codebuddy_test_state(&name);
                state = crate::state::ServerStateInner::configure_test_state(state, |state| {
                    state.request_body_limits.memory_budget_bytes = 512 * 1024;
                });
                let (provider_id, _) = install_buddy_provider(
                    &state,
                    product,
                    &name,
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                let share_id = format!("{name}-share");
                install_codebuddy_share(
                    &state,
                    &share_id,
                    AppKind::Codex,
                    &provider_id,
                    "owner@example.com",
                )
                .await;

                let response =
                    forward_codebuddy_surface(state, AppKind::Codex, provider_id, &share_id, false)
                        .await
                        .unwrap();
                let body = String::from_utf8(collect(response).await).unwrap();
                assert!(body.contains("ready"), "{site:?}: {body}");
                assert_eq!(fixture.count(&fixture.generation_requests), 2, "{site:?}");
                assert_eq!(fixture.count(&fixture.refresh_requests), 1, "{site:?}");
                server.abort();
            }
        }
    });
}

#[test]
fn codebuddy_nonstream_late_license_rejection_never_refreshes_or_uses_decoy() {
    run_codebuddy_async_test(async {
        let (address, fixture, server) = spawn_codebuddy_upstream(
            CodeBuddySite::Intl,
            vec![
                CodeBuddyGenerationReply::LateLicenseRejected,
                CodeBuddyGenerationReply::Success,
            ],
        )
        .await;
        let (decoy_address, decoy, decoy_server) =
            spawn_codebuddy_upstream(CodeBuddySite::Cn, vec![CodeBuddyGenerationReply::Success])
                .await;
        let state = codebuddy_test_state("codebuddy-late-license");
        let origin = format!("http://{address}");
        let (provider_id, account_id) = install_codebuddy_provider(
            &state,
            "codebuddy-late-license",
            AppKind::Codex,
            CodeBuddySite::Intl,
            &origin,
        )
        .await;
        install_codebuddy_decoy(
            &state,
            "codebuddy-decoy",
            AppKind::Codex,
            CodeBuddySite::Cn,
            &format!("http://{decoy_address}"),
        )
        .await;
        let share_id = "codebuddy-late-license-share";
        install_codebuddy_share(
            &state,
            share_id,
            AppKind::Codex,
            &provider_id,
            "owner@example.com",
        )
        .await;
        let initial_token_generation = state
            .find_account_by_id(&account_id)
            .await
            .unwrap()
            .token_refresh_generation;

        let error =
            forward_codebuddy_surface(state.clone(), AppKind::Codex, provider_id, share_id, false)
                .await
                .expect_err("license rejection must not be recovered");
        assert_eq!(error.status, StatusCode::UNAUTHORIZED);
        assert_eq!(fixture.count(&fixture.generation_requests), 1);
        assert_eq!(fixture.count(&fixture.refresh_requests), 0);
        assert_eq!(decoy.count(&decoy.generation_requests), 0);
        assert_eq!(decoy.count(&decoy.config_requests), 0);
        assert_eq!(decoy.count(&decoy.refresh_requests), 0);
        let account = state.find_account_by_id(&account_id).await.unwrap();
        assert_eq!(account.auth_identity_generation, 1);
        assert_eq!(account.token_refresh_generation, initial_token_generation);
        let observations = fixture.generation_observations();
        assert_eq!(observations.len(), 1);
        assert_eq!(
            observations[0]
                .headers
                .get("authorization")
                .map(String::as_str),
            Some("Bearer initial-access")
        );
        server.abort();
        decoy_server.abort();
    });
}

#[test]
fn codebuddy_rejects_duplicate_or_post_terminal_data_across_http_chunks() {
    run_codebuddy_async_test(async {
        for reply in [
            CodeBuddyGenerationReply::DuplicateDone,
            CodeBuddyGenerationReply::DataAfterDone,
            CodeBuddyGenerationReply::DataAfterFinishReason,
        ] {
            let name = format!("codebuddy-terminal-{reply:?}");
            let (address, fixture, server) =
                spawn_codebuddy_upstream(CodeBuddySite::Intl, vec![reply]).await;
            let state = codebuddy_test_state(&name);
            let (provider_id, _) = install_codebuddy_provider(
                &state,
                &name,
                AppKind::Codex,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = format!("{name}-share");
            install_codebuddy_share(
                &state,
                &share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let error =
                forward_codebuddy_surface(state, AppKind::Codex, provider_id, &share_id, false)
                    .await
                    .unwrap_err();
            assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
            assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
            assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
            server.abort();
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_business_error_with_choices_before_success() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for streaming in [false, true] {
                let name = format!("codebuddy-mixed-error-{}-{streaming}", site.as_str());
                let (address, fixture, server) = spawn_codebuddy_upstream(
                    site,
                    vec![CodeBuddyGenerationReply::BusinessErrorWithChoices],
                )
                .await;
                let state = codebuddy_test_state(&name);
                let (provider_id, _) = install_codebuddy_provider(
                    &state,
                    &name,
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                let share_id = format!("{name}-share");
                install_codebuddy_share(
                    &state,
                    &share_id,
                    AppKind::Codex,
                    &provider_id,
                    "owner@example.com",
                )
                .await;
                let error = forward_codebuddy_surface(
                    state,
                    AppKind::Codex,
                    provider_id,
                    &share_id,
                    streaming,
                )
                .await
                .expect_err("business error must win over choices and [DONE]");
                assert_eq!(error.status, StatusCode::TOO_MANY_REQUESTS, "{name}");
                assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                server.abort();
            }
        }
    });
}

#[test]
fn codebuddy_known_limit_code_on_http_401_never_refreshes_the_bound_account() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-http-401-limit-{}-{}-{streaming}",
                        site.as_str(),
                        app.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::HttpUnauthorizedWithLimitCode],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("known rate limit must not trigger auth recovery");
                    assert_eq!(error.status, StatusCode::TOO_MANY_REQUESTS, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_terminal_authorization_codes_on_http_401_never_refresh() {
    run_codebuddy_async_test(async {
        for code in [12_005, 11_212, 11_216, 12_153] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                for app in [AppKind::Claude, AppKind::Codex] {
                    for streaming in [false, true] {
                        let name = format!(
                            "codebuddy-http-401-terminal-{code}-{}-{}-{streaming}",
                            site.as_str(),
                            app.as_str()
                        );
                        let (address, fixture, server) = spawn_codebuddy_upstream(
                            site,
                            vec![CodeBuddyGenerationReply::HttpUnauthorizedWithTerminalCode(
                                code,
                            )],
                        )
                        .await;
                        let state = codebuddy_test_state(&name);
                        let (provider_id, _) = install_codebuddy_provider(
                            &state,
                            &name,
                            app,
                            site,
                            &format!("http://{address}"),
                        )
                        .await;
                        let share_id = format!("{name}-share");
                        install_codebuddy_share(
                            &state,
                            &share_id,
                            app,
                            &provider_id,
                            "owner@example.com",
                        )
                        .await;
                        let error = forward_codebuddy_surface(
                            state,
                            app,
                            provider_id,
                            &share_id,
                            streaming,
                        )
                        .await
                        .expect_err("terminal authorization code must not refresh");
                        assert_eq!(error.status, StatusCode::UNAUTHORIZED, "{name}");
                        assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                        assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_invalid_choice_index_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-choice-index-{}-{app:?}-{streaming}",
                        site.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::InvalidChoiceIndex],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("invalid choice index must fail before success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_duplicate_choice_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-duplicate-choice-{}-{app:?}-{streaming}",
                        site.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::DuplicateChoice],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("duplicate choice must fail before success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_invalid_tool_index_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name =
                        format!("codebuddy-tool-index-{}-{app:?}-{streaming}", site.as_str());
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::InvalidToolIndex],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("invalid tool index must fail before success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_invalid_tool_calls_shape_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name =
                        format!("codebuddy-tool-shape-{}-{app:?}-{streaming}", site.as_str());
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::InvalidToolCallsShape],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("invalid tool_calls shape must fail before success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_both_sites_reject_unhandled_legacy_function_call_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-legacy-call-{}-{app:?}-{streaming}",
                        site.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::LegacyFunctionCall],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;
                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("unsupported legacy function call must not become success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_stream_rejects_business_after_finish_reason_before_done_on_both_sites() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            let name = format!("codebuddy-post-finish-stream-{}", site.as_str());
            let (address, fixture, server) = spawn_codebuddy_upstream(
                site,
                vec![CodeBuddyGenerationReply::DataAfterFinishReason],
            )
            .await;
            let state = codebuddy_test_state(&name);
            let (provider_id, _) = install_codebuddy_provider(
                &state,
                &name,
                AppKind::Codex,
                site,
                &format!("http://{address}"),
            )
            .await;
            let share_id = format!("{name}-share");
            install_codebuddy_share(
                &state,
                &share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let response = forward_codebuddy_surface(
                state.clone(),
                AppKind::Codex,
                provider_id,
                &share_id,
                true,
            )
            .await
            .unwrap();
            let body = tokio::time::timeout(
                Duration::from_secs(1),
                axum::body::to_bytes(response.into_body(), 1024 * 1024),
            )
            .await
            .expect("CodeBuddy post-finish business must terminate with an error")
            .unwrap();
            let body = String::from_utf8(body.to_vec()).unwrap();
            assert!(body.contains("response.failed"), "{name}: {body}");
            assert!(!body.contains("response.completed"), "{name}: {body}");
            assert_eq!(fixture.count(&fixture.generation_requests), 1);
            assert_eq!(fixture.count(&fixture.refresh_requests), 0);
            server.abort();
        }
    });
}

#[test]
fn codebuddy_invalid_usage_shape_fails_both_sites_and_all_surfaces() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                for streaming in [false, true] {
                    let name = format!(
                        "codebuddy-invalid-usage-{}-{app:?}-{streaming}",
                        site.as_str()
                    );
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        site,
                        vec![CodeBuddyGenerationReply::InvalidUsageShape],
                    )
                    .await;
                    let state = codebuddy_test_state(&name);
                    let (provider_id, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share_id = format!("{name}-share");
                    install_codebuddy_share(
                        &state,
                        &share_id,
                        app,
                        &provider_id,
                        "owner@example.com",
                    )
                    .await;

                    let error =
                        forward_codebuddy_surface(state, app, provider_id, &share_id, streaming)
                            .await
                            .expect_err("invalid usage must fail before success");
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY, "{name}: {error:?}");
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_stream_never_refreshes_after_license_rejection_and_second_auth_is_terminal() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![CodeBuddyGenerationReply::LateLicenseRejected],
            )
            .await;
            let state = codebuddy_test_state("codebuddy-stream-postcommit-auth");
            let (provider_id, _) = install_buddy_provider(
                &state,
                product,
                "codebuddy-stream-postcommit-auth",
                AppKind::Codex,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = "codebuddy-stream-postcommit-auth-share";
            install_codebuddy_share(
                &state,
                share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let response =
                forward_codebuddy_surface(state, AppKind::Codex, provider_id, share_id, true)
                    .await
                    .unwrap();
            let body = String::from_utf8(collect(response).await).unwrap();
            assert!(body.contains("discard-me"), "{body}");
            assert!(!body.contains("response.completed"), "{body}");
            assert_eq!(fixture.count(&fixture.generation_requests), 1);
            assert_eq!(fixture.count(&fixture.refresh_requests), 0);
            server.abort();

            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![
                    CodeBuddyGenerationReply::HttpUnauthorized,
                    CodeBuddyGenerationReply::HttpUnauthorized,
                ],
            )
            .await;
            let state = codebuddy_test_state("codebuddy-second-auth");
            let (provider_id, _) = install_buddy_provider(
                &state,
                product,
                "codebuddy-second-auth",
                AppKind::Codex,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = "codebuddy-second-auth-share";
            install_codebuddy_share(
                &state,
                share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let error =
                forward_codebuddy_surface(state, AppKind::Codex, provider_id, share_id, false)
                    .await
                    .unwrap_err();
            assert_eq!(error.status, StatusCode::UNAUTHORIZED);
            assert_eq!(fixture.count(&fixture.generation_requests), 2);
            assert_eq!(fixture.count(&fixture.refresh_requests), 1);
            server.abort();
        }
    });
}

#[test]
fn codebuddy_truncation_before_done_is_never_reported_as_success() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![CodeBuddyGenerationReply::TruncatedBeforeDone],
            )
            .await;
            let state = codebuddy_test_state("codebuddy-truncated-nonstream");
            let (provider_id, _) = install_buddy_provider(
                &state,
                product,
                "codebuddy-truncated-nonstream",
                AppKind::Codex,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = "codebuddy-truncated-nonstream-share";
            install_codebuddy_share(
                &state,
                share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let error =
                forward_codebuddy_surface(state, AppKind::Codex, provider_id, share_id, false)
                    .await
                    .unwrap_err();
            assert_eq!(error.status, StatusCode::BAD_GATEWAY);
            assert!(error.message.contains("exactly one [DONE]"));
            assert_eq!(fixture.count(&fixture.generation_requests), 1);
            server.abort();

            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![CodeBuddyGenerationReply::TruncatedBeforeDone],
            )
            .await;
            let state = codebuddy_test_state("codebuddy-truncated-stream");
            let (provider_id, _) = install_buddy_provider(
                &state,
                product,
                "codebuddy-truncated-stream",
                AppKind::Codex,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = "codebuddy-truncated-stream-share";
            install_codebuddy_share(
                &state,
                share_id,
                AppKind::Codex,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let response = forward_codebuddy_surface(
                state.clone(),
                AppKind::Codex,
                provider_id,
                share_id,
                true,
            )
            .await
            .unwrap();
            let body = tokio::time::timeout(
                Duration::from_secs(1),
                axum::body::to_bytes(response.into_body(), 1024 * 1024),
            )
            .await
            .expect("a truncated CodeBuddy stream must terminate with an error frame")
            .unwrap();
            let body = String::from_utf8(body.to_vec()).unwrap();
            assert!(body.contains("truncated"), "{body}");
            assert!(body.contains("response.failed"), "{body}");
            assert!(!body.contains("response.completed"), "{body}");
            let usage = state.usage_snapshot().await;
            assert_eq!(
                usage
                    .logs
                    .last()
                    .and_then(|log| log.stream_status.as_deref()),
                Some("upstream_error")
            );
            assert_eq!(fixture.count(&fixture.generation_requests), 1);
            server.abort();

            let (address, fixture, server) = spawn_codebuddy_upstream(
                CodeBuddySite::Intl,
                vec![CodeBuddyGenerationReply::UsageTailBeforeDoneTruncated],
            )
            .await;
            let state = codebuddy_test_state("codebuddy-usage-tail-truncated-stream");
            let (provider_id, _) = install_buddy_provider(
                &state,
                product,
                "codebuddy-usage-tail-truncated-stream",
                AppKind::Claude,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            let share_id = "codebuddy-usage-tail-truncated-stream-share";
            install_codebuddy_share(
                &state,
                share_id,
                AppKind::Claude,
                &provider_id,
                "owner@example.com",
            )
            .await;
            let response = forward_codebuddy_surface(
                state.clone(),
                AppKind::Claude,
                provider_id,
                share_id,
                true,
            )
            .await
            .unwrap();
            let body = tokio::time::timeout(
                Duration::from_secs(1),
                axum::body::to_bytes(response.into_body(), 1024 * 1024),
            )
            .await
            .expect("a CodeBuddy usage tail without DONE must terminate with an error frame")
            .unwrap();
            let body = String::from_utf8(body.to_vec()).unwrap();
            assert!(body.contains("event: error"), "{body}");
            assert!(body.contains("exactly one [DONE]"), "{body}");
            assert!(!body.contains("event: message_delta"), "{body}");
            assert!(!body.contains("event: message_stop"), "{body}");
            let mut inspector = AnthropicSseInspector::default();
            inspector.push(body.as_bytes()).unwrap();
            assert!(matches!(
                inspector.terminal(),
                Some(AnthropicTerminal::Error(_))
            ));
            let usage = state.usage_snapshot().await;
            assert_eq!(
                usage
                    .logs
                    .last()
                    .and_then(|log| log.stream_status.as_deref()),
                Some("upstream_error")
            );
            assert_eq!(fixture.count(&fixture.generation_requests), 1);
            server.abort();
        }
    });
}

#[test]
fn codebuddy_downstream_cancel_releases_upstream_before_and_after_done_marker() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                for app in [AppKind::Claude, AppKind::Codex] {
                    for reply in [
                        CodeBuddyGenerationReply::StallBeforeDone,
                        CodeBuddyGenerationReply::StallAfterDone,
                        CodeBuddyGenerationReply::StallAfterFinishReason,
                    ] {
                        let name = format!(
                            "codebuddy-cancel-{}-{}-{reply:?}",
                            site.as_str(),
                            app.as_str()
                        );
                        let (address, fixture, server) =
                            spawn_codebuddy_upstream(site, vec![reply]).await;
                        let state = codebuddy_test_state(&name);
                        let (provider_id, account_id) = install_buddy_provider(
                            &state,
                            product,
                            &name,
                            app,
                            site,
                            &format!("http://{address}"),
                        )
                        .await;
                        let share_id = format!("{name}-share");
                        install_codebuddy_share(
                            &state,
                            &share_id,
                            app,
                            &provider_id,
                            "owner@example.com",
                        )
                        .await;
                        let response = forward_codebuddy_surface(
                            state.clone(),
                            app,
                            provider_id,
                            &share_id,
                            true,
                        )
                        .await
                        .unwrap();
                        let mut body = response.into_body().into_data_stream();
                        let first = tokio::time::timeout(Duration::from_secs(1), body.next())
                            .await
                            .expect("CodeBuddy must publish the first business frame")
                            .expect("CodeBuddy downstream body must remain open")
                            .unwrap();
                        assert!(!first.is_empty(), "{name}");
                        drop(body);

                        tokio::time::timeout(Duration::from_secs(1), async {
                        loop {
                            let released = fixture.upstream_body_dropped.load(Ordering::SeqCst)
                                && !state.share_in_flight.has_in_flight(&share_id)
                                && state
                                    .account_in_flight
                                    .snapshot()
                                    .current(product, &account_id)
                                    == 0;
                            let cancelled =
                                state.usage_snapshot().await.logs.last().is_some_and(|log| {
                                    log.stream_status.as_deref() == Some("client_cancelled")
                                        && log.outcome == UsageOutcome::Interrupted
                                        && log.usage_state == UsageState::Interrupted
                                });
                            if released && cancelled {
                                break;
                            }
                            tokio::task::yield_now().await;
                        }
                    })
                    .await
                    .expect(
                        "downstream cancellation must release CodeBuddy and record interruption",
                    );
                        assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                        assert_eq!(fixture.count(&fixture.refresh_requests), 0, "{name}");
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn codebuddy_final_terminal_chunk_commits_success_without_an_extra_downstream_poll() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                let name = format!(
                    "codebuddy-final-terminal-drop-{}-{}",
                    site.as_str(),
                    app.as_str()
                );
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success]).await;
                let state = codebuddy_test_state(&name);
                let (provider_id, account_id) = install_codebuddy_provider(
                    &state,
                    &name,
                    app,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                let share_id = format!("{name}-share");
                install_codebuddy_share(&state, &share_id, app, &provider_id, "owner@example.com")
                    .await;
                let response =
                    forward_codebuddy_surface(state.clone(), app, provider_id, &share_id, true)
                        .await
                        .unwrap();
                let terminal = match app {
                    AppKind::Claude => "message_stop",
                    AppKind::Codex => "response.completed",
                    AppKind::Gemini => unreachable!("Gemini finishReason precedes upstream EOF"),
                };
                let mut body = response.into_body().into_data_stream();
                tokio::time::timeout(Duration::from_secs(1), async {
                    loop {
                        let chunk = body
                            .next()
                            .await
                            .expect("CodeBuddy stream ended before terminal")
                            .unwrap();
                        if String::from_utf8_lossy(&chunk).contains(terminal) {
                            break;
                        }
                    }
                })
                .await
                .expect("CodeBuddy terminal chunk must arrive");
                drop(body);
                tokio::time::timeout(Duration::from_secs(1), async {
                    loop {
                        let done = state.usage_snapshot().await.logs.last().is_some_and(|log| {
                            log.stream_status.as_deref() == Some("completed")
                                && log.outcome == UsageOutcome::Success
                        });
                        if done
                            && !state.share_in_flight.has_in_flight(&share_id)
                            && state
                                .account_in_flight
                                .snapshot()
                                .current(ProviderType::CodeBuddyOAuth, &account_id)
                                == 0
                        {
                            break;
                        }
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .unwrap_or_else(|_| {
                    panic!("{name}: a delivered final terminal was not recorded as success")
                });
                assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                server.abort();
            }
        }
    });
}

#[test]
fn codebuddy_r4_discovery_capacity_rejection_is_local_and_sends_no_requests() {
    run_codebuddy_async_test(async {
        for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
            for app in [AppKind::Claude, AppKind::Codex] {
                let name = format!("codebuddy-r4-flight-{}-{}", site.as_str(), app.as_str());
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success]).await;
                let parent = crate::infra::resident_memory::ResidentMemoryBudget::new(Some(0));
                let mut state = codebuddy_test_state(&name);
                state = crate::state::ServerStateInner::configure_test_state(state, |state| {
                    state.codebuddy_runtime =
                        crate::proxy::codebuddy_runtime::CodeBuddyRuntimeCache::with_parent(
                            parent.clone(),
                        );
                });
                let (provider_id, account_id) = install_codebuddy_provider(
                    &state,
                    &name,
                    app,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                let share_id = format!("{name}-share");
                install_codebuddy_share(&state, &share_id, app, &provider_id, "owner@example.com")
                    .await;
                let error =
                    forward_codebuddy_surface(state.clone(), app, provider_id, &share_id, false)
                        .await
                        .unwrap_err();
                assert!(
                    error.is_request_memory_exhausted(),
                    "{site:?}/{app:?}: {error:?}"
                );
                assert_eq!(fixture.count(&fixture.config_requests), 0);
                assert_eq!(fixture.count(&fixture.generation_requests), 0);
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                assert_eq!(parent.snapshot().used_bytes, 0);
                assert!(!state.share_in_flight.has_in_flight(&share_id));
                assert_eq!(
                    state
                        .account_in_flight
                        .snapshot()
                        .current(ProviderType::CodeBuddyOAuth, &account_id),
                    0
                );
                let account = state
                    .find_account_for_provider(ProviderType::CodeBuddyOAuth, &account_id)
                    .await
                    .unwrap();
                assert!(!account.needs_relogin);
                let usage = state.usage_snapshot().await;
                let log = usage.logs.last().expect("capacity rejection records usage");
                assert_eq!(log.failure_kind.as_deref(), Some("memory_capacity"));
                assert_eq!(
                    capacity_shed_provider_outcome(),
                    ProviderOutcome::CapacityShed { status_code: 503 }
                );
                assert!(!CodeBuddyRuntimeError::MemoryCapacity.is_authentication_failure());
                server.abort();
            }
        }
    });
}

#[derive(Clone, Default)]
struct CodeBuddyCore03Samples(Arc<Mutex<Vec<metrics::Key>>>);
struct CodeBuddyCore03Histogram(CodeBuddyCore03Samples, metrics::Key);
impl metrics::HistogramFn for CodeBuddyCore03Histogram {
    fn record(&self, _: f64) {
        self.0 .0.lock().unwrap().push(self.1.clone());
    }
}
impl metrics::Recorder for CodeBuddyCore03Samples {
    fn describe_counter(
        &self,
        _: metrics::KeyName,
        _: Option<metrics::Unit>,
        _: metrics::SharedString,
    ) {
    }
    fn describe_gauge(
        &self,
        _: metrics::KeyName,
        _: Option<metrics::Unit>,
        _: metrics::SharedString,
    ) {
    }
    fn describe_histogram(
        &self,
        _: metrics::KeyName,
        _: Option<metrics::Unit>,
        _: metrics::SharedString,
    ) {
    }
    fn register_counter(&self, _: &metrics::Key, _: &metrics::Metadata<'_>) -> metrics::Counter {
        metrics::Counter::noop()
    }
    fn register_gauge(&self, _: &metrics::Key, _: &metrics::Metadata<'_>) -> metrics::Gauge {
        metrics::Gauge::noop()
    }
    fn register_histogram(
        &self,
        key: &metrics::Key,
        _: &metrics::Metadata<'_>,
    ) -> metrics::Histogram {
        metrics::Histogram::from_arc(Arc::new(CodeBuddyCore03Histogram(
            self.clone(),
            key.clone(),
        )))
    }
}

// Local timing fixtures retain the existing site, identity, terminal, and
// recovery checks; they do not stand in for either site's live receipt.
async fn codebuddy_core03_attempt(
    state: &ServerState,
    route: ProxyRoute,
    id: &str,
) -> ForwardAttemptContext {
    let accounts = state.accounts_snapshot().await;
    let providers = state.providers.read().await;
    let in_flight = state.account_in_flight.snapshot();
    let execution = select_test_provider(&providers, &accounts, route.app(), id, Some(&in_flight))
        .unwrap()
        .execution;
    ForwardAttemptContext {
        execution: Some(execution),
        provider_binding_pinned: true,
        ..Default::default()
    }
}

#[test]
fn codebuddy_core03_both_sites_four_surfaces_stream_and_nonstream() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                for route in [
                    ProxyRoute::ClaudeMessages,
                    ProxyRoute::CodexResponses,
                    ProxyRoute::CodexChatCompletions,
                ] {
                    for streaming in [false, true] {
                        let (address, fixture, server) =
                            spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success])
                                .await;
                        let state = codebuddy_test_state("core03-surfaces");
                        let (id, _) = install_buddy_provider(
                            &state,
                            product,
                            "core03",
                            route.app(),
                            site,
                            &format!("http://{address}"),
                        )
                        .await;
                        install_codebuddy_share(
                            &state,
                            "core03-share",
                            route.app(),
                            &id,
                            "owner@example.com",
                        )
                        .await;
                        let (_, path, mut body) = surface_request(route.app(), streaming);
                        if route == ProxyRoute::CodexChatCompletions {
                            body=Bytes::from(json!({"model":"auto","stream":streaming,"messages":[{"role":"user","content":"hi"}],"tools":[{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}]}).to_string());
                        }
                        let mut input: Value = serde_json::from_slice(&body).unwrap();
                        let schema_pointer = match route {
                            ProxyRoute::ClaudeMessages => {
                                input["max_tokens"] = json!(1234);
                                "/tools/0/input_schema"
                            }
                            ProxyRoute::CodexResponses => {
                                input["max_output_tokens"] = json!(1234);
                                "/tools/0/parameters"
                            }
                            ProxyRoute::CodexChatCompletions => {
                                input["max_completion_tokens"] = json!(1234);
                                "/tools/0/function/parameters"
                            }
                            ProxyRoute::Gemini => {
                                input["generationConfig"] = json!({"maxOutputTokens":1234});
                                "/tools/0/functionDeclarations/0/parameters"
                            }
                            _ => unreachable!("generation surface fixture"),
                        };
                        *input
                            .pointer_mut(schema_pointer)
                            .expect("fixture tool schema") = json!({
                            "type":"object", "properties":{"deny":false, "kind":{"enum":["a","b"]}},
                            "additionalProperties":false
                        });
                        body = Bytes::from(serde_json::to_vec(&input).unwrap());
                        let attempt = codebuddy_core03_attempt(&state, route, &id).await;
                        let slot = attempt.timing.clone();
                        let response = forward_with_attempt(
                            state,
                            route,
                            path,
                            codebuddy_headers("core03-share", "owner@example.com", "core03"),
                            body,
                            attempt,
                        )
                        .await
                        .unwrap();
                        assert_eq!(response.status(), StatusCode::OK);
                        let bytes = collect(response).await;
                        assert!(String::from_utf8_lossy(&bytes).contains("ready"));
                        let snapshot = slot.get().unwrap().request().snapshot();
                        assert_eq!(snapshot["providerType"], product.as_str());
                        assert_eq!(snapshot["result"], "complete", "{snapshot}");
                        for phase in [
                            "admission",
                            "send_started",
                            "headers",
                            "first_semantic",
                            "terminal",
                            "http_body_handoff",
                            "owner_released",
                        ] {
                            assert!(
                                snapshot["milestonesMs"][phase].is_number(),
                                "{phase}: {snapshot}"
                            );
                        }
                        assert!(snapshot["milestonesMs"]["downstream_write_completed"].is_null());
                        let observations = fixture.generation_observations();
                        let sent = &observations[0];
                        assert_eq!(
                            sent.body["max_tokens"], 1234,
                            "{product:?}/{site:?}/{route:?}"
                        );
                        assert!(sent.body.get("max_completion_tokens").is_none());
                        let schema = &sent.body["tools"][0]["function"]["parameters"];
                        assert_eq!(schema["properties"]["deny"], json!({"not":{}}));
                        assert_eq!(schema["properties"]["kind"]["type"], "string");
                        assert_eq!(schema["additionalProperties"], json!({"not":{}}));
                        assert_eq!(
                            sent.headers["user-agent"],
                            crate::domain::codebuddy::buddy_product_policy(product, site)
                                .unwrap()
                                .client_identity
                                .user_agent()
                        );
                        assert_eq!(fixture.count(&fixture.generation_requests), 1);
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn codebuddy_core03_sanitized_content_excludes_empty_fields_and_waits_for_eof() {
    let slot = TimingSlot::default();
    let timing = slot
        .begin_for_provider(ProviderType::CodeBuddyOAuth, "messages", Instant::now())
        .unwrap();
    let memory = RequestMemoryBudget::new(1024 * 1024);
    memory.set_timing(timing.clone());
    let mut decoder =
        super::super::codebuddy::CodeBuddySseDecoder::with_request_memory(Some(memory)).unwrap();
    decoder
        .push_classified(Bytes::from_static(b": heartbeat\n\n"))
        .unwrap();
    decoder.push_classified(chat_chunk("", None)).unwrap();
    decoder.push_classified(Bytes::from(format!("data: {}\n\n",json!({"id":"fixture","object":"chat.completion.chunk","choices":[],"usage":{"prompt_tokens":0,"completion_tokens":0,"total_tokens":0}})))).unwrap();
    assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_null());
    let content = chat_chunk("ready", None);
    decoder.push_classified(content.slice(..8)).unwrap();
    assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_null());
    decoder.push_classified(content.slice(8..)).unwrap();
    assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_number());
    decoder
        .push_classified(chat_chunk("", Some("length")))
        .unwrap();
    decoder
        .push_classified(Bytes::from_static(b"data: [DONE]\n\n"))
        .unwrap();
    assert!(timing.request().snapshot()["milestonesMs"]["terminal"].is_null());
    decoder.finish_classified().unwrap();
    timing.finish_delivery(true);
    assert_eq!(timing.request().snapshot()["result"], "incomplete");
}

#[test]
fn codebuddy_core03_both_sites_original_401_recovery_has_independent_attempts() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                let samples = CodeBuddyCore03Samples::default();
                let _recorder = metrics::set_default_local_recorder(&samples);
                let (address, fixture, server) = spawn_codebuddy_upstream(
                    site,
                    vec![
                        CodeBuddyGenerationReply::HttpUnauthorized,
                        CodeBuddyGenerationReply::Success,
                    ],
                )
                .await;
                let state = codebuddy_test_state("core03-retry");
                let (id, _) = install_codebuddy_provider(
                    &state,
                    "core03",
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "core03-share",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                let attempt =
                    codebuddy_core03_attempt(&state, ProxyRoute::CodexResponses, &id).await;
                let slot = attempt.timing.clone();
                let (_, path, body) = surface_request(AppKind::Codex, true);
                let response = forward_with_attempt(
                    state,
                    ProxyRoute::CodexResponses,
                    path,
                    codebuddy_headers("core03-share", "owner@example.com", "retry"),
                    body,
                    attempt,
                )
                .await
                .unwrap();
                collect(response).await;
                let snapshot = slot.get().unwrap().request().snapshot();
                assert_eq!(snapshot["result"], "complete");
                assert!(snapshot["waitsMs"]["retry"].as_f64().unwrap() > 0.0);
                let samples = samples.0.lock().unwrap();
                for (scope, result) in [
                    ("attempt", "retried"),
                    ("attempt", "complete"),
                    ("request", "complete"),
                ] {
                    assert_eq!(
                        samples
                            .iter()
                            .filter(|key| key.name() == "tokenswitch_forward_duration_seconds"
                                && [
                                    ("provider_type", "codebuddy_oauth"),
                                    ("scope", scope),
                                    ("result", result)
                                ]
                                .iter()
                                .all(|(name, value)| key
                                    .labels()
                                    .any(|label| label.key() == *name && label.value() == *value)))
                            .count(),
                        1
                    );
                }
                assert_eq!(fixture.count(&fixture.generation_requests), 2);
                assert_eq!(fixture.count(&fixture.refresh_requests), 1);
                server.abort();
            }
        });
}

#[test]
fn codebuddy_core03_headers_and_committed_cancel_or_truncation_keep_last_owner_and_no_replay() {
    run_codebuddy_async_test(async {
        for mode in 0..3 {
            let fixture = CodeBuddyFixtureState::new(CodeBuddySite::Intl, vec![]);
            let calls = Arc::new(AtomicUsize::new(0));
            let observed = calls.clone();
            let app = axum::Router::new()
                .route(CODEBUDDY_CONFIG_PATH, get(codebuddy_config))
                .route(CODEBUDDY_ACCOUNTS_PATH, get(codebuddy_accounts))
                .route(
                    CODEBUDDY_CHAT_PATH.split('?').next().unwrap(),
                    post(move || {
                        observed.fetch_add(1, Ordering::SeqCst);
                        async move {
                            if mode == 0 {
                                std::future::pending::<()>().await;
                            }
                            let chunks = async_stream::stream! {
                                yield Ok::<_,std::convert::Infallible>(chat_chunk("ready",None));
                                if mode==1 {std::future::pending::<()>().await;}
                            };
                            Response::builder()
                                .header(CONTENT_TYPE, "text/event-stream")
                                .body(Body::from_stream(chunks))
                                .unwrap()
                        }
                    }),
                )
                .with_state(fixture);
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            let state = codebuddy_test_state("core03-cancel");
            let (id, _) = install_codebuddy_provider(
                &state,
                "core03",
                AppKind::Claude,
                CodeBuddySite::Intl,
                &format!("http://{address}"),
            )
            .await;
            install_codebuddy_share(
                &state,
                "core03-share",
                AppKind::Claude,
                &id,
                "owner@example.com",
            )
            .await;
            let attempt = codebuddy_core03_attempt(&state, ProxyRoute::ClaudeMessages, &id).await;
            let slot = attempt.timing.clone();
            let (_, path, body) = surface_request(AppKind::Claude, true);
            let mut pending = Box::pin(forward_with_attempt(
                state,
                ProxyRoute::ClaudeMessages,
                path,
                codebuddy_headers("core03-share", "owner@example.com", "cancel"),
                body,
                attempt,
            ));
            if mode == 0 {
                assert!(
                    tokio::time::timeout(Duration::from_millis(100), pending.as_mut())
                        .await
                        .is_err()
                );
                let request = slot.get().unwrap().request();
                assert!(request.snapshot()["milestonesMs"]["send_started"].is_number());
                assert!(request.snapshot()["milestonesMs"]["headers"].is_null());
                drop(pending);
                assert_eq!(request.snapshot()["result"], "cancelled");
                assert!(request.snapshot()["milestonesMs"]["owner_released"].is_number());
            } else {
                let response = pending.await.unwrap();
                let request = slot.get().unwrap().request();
                let mut stream = response.into_body().into_data_stream();
                let retained = loop {
                    let frame = stream.next().await.unwrap().unwrap();
                    if String::from_utf8_lossy(&frame).contains("ready") {
                        break frame;
                    }
                };
                if mode == 2 {
                    while let Some(frame) = stream.next().await {
                        drop(frame);
                    }
                }
                drop(stream);
                assert_eq!(
                    request.snapshot()["result"],
                    if mode == 2 { "failed" } else { "cancelled" }
                );
                assert!(request.snapshot()["milestonesMs"]["owner_released"].is_null());
                drop(retained);
                assert!(request.snapshot()["milestonesMs"]["owner_released"].is_number());
            }
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            server.abort();
        }
    });
}

include!("codebuddy_image_tests.rs");

#[test]
fn buddy_claude_bash_required_command_is_checked_before_tool_delivery() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for streaming in [false, true] {
                for (valid, prefix) in [(true, false), (false, false), (false, true)] {
                    let (address, fixture, server) = spawn_codebuddy_upstream(
                        CodeBuddySite::Cn,
                        vec![CodeBuddyGenerationReply::BashArguments { valid, prefix }],
                    )
                    .await;
                    let state = codebuddy_test_state("buddy-bash-contract");
                    let (id, _) = install_buddy_provider(
                        &state,
                        product,
                        "bash-contract",
                        AppKind::Claude,
                        CodeBuddySite::Cn,
                        &format!("http://{address}"),
                    )
                    .await;
                    install_codebuddy_share(
                        &state,
                        "bash-share",
                        AppKind::Claude,
                        &id,
                        "owner@example.com",
                    )
                    .await;
                    let result = super::forward_for_test_surface(state.clone(), ProxyRoute::ClaudeMessages, id, None,
                        codebuddy_headers("bash-share", "owner@example.com", "bash-fixture"),
                        Bytes::from(json!({"model":"auto","max_tokens":2048,"stream":streaming,
                            "messages":[{"role":"user","content":"fixture"}],
                            "tools":[{"name":"Bash","input_schema":{"type":"object","properties":{"command":{"type":"string"}},"required":["command"]}}],
                            "tool_choice":{"type":"tool","name":"Bash"}
                        }).to_string())).await;
                    if valid {
                        let response = result.unwrap();
                        let body = String::from_utf8(collect(response).await).unwrap();
                        assert!(body.contains("command"), "{body}");
                        assert!(body.contains("printf fixture"), "{body}");
                        assert!(!body.contains("event: error"), "{body}");
                    } else if streaming && prefix {
                        let body = String::from_utf8(collect(result.unwrap()).await).unwrap();
                        assert!(body.contains("event: error"), "{body}");
                        assert!(!body.contains("tool_use"), "{body}");
                    } else {
                        let error = result.unwrap_err();
                        assert_eq!(error.status, StatusCode::BAD_GATEWAY);
                        assert!(
                            error.message.contains("missing_required_tool_argument"),
                            "{error:?}"
                        );
                    }
                    assert_eq!(fixture.count(&fixture.generation_requests), 1);
                    assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn codebuddy_intl_cli_cache_and_reasoning_match_captured_usage() {
    run_codebuddy_async_test(async {
        let site = CodeBuddySite::Intl;
        // Each request used www.codebuddy.ai, CLI/2.142.0 CodeBuddy/2.142.0 and default-model.
        for (sample, prompt, cached, completion, reasoning) in [
            ("0005", 22799, 3840, 4, 0),
            ("0010", 22824, 3840, 43, 25),
            ("0012", 22882, 22784, 49, 13),
        ] {
            for route in [
                ProxyRoute::ClaudeMessages,
                ProxyRoute::CodexResponses,
                ProxyRoute::CodexChatCompletions,
            ] {
                for stream in [false, true] {
                    let app = route.app();
                    let name = format!("buddy-usage-{sample}-{route:?}-{stream}");
                    let reply = CodeBuddyGenerationReply::CapturedIntlUsage {
                        prompt,
                        cached,
                        completion,
                        reasoning,
                    };
                    let (address, fixture, server) =
                        spawn_codebuddy_upstream(site, vec![reply]).await;
                    let state = codebuddy_test_state(&name);
                    let (provider, _) = install_codebuddy_provider(
                        &state,
                        &name,
                        app,
                        site,
                        &format!("http://{address}"),
                    )
                    .await;
                    let share = format!("{name}-share");
                    install_codebuddy_share(&state, &share, app, &provider, "owner@example.com")
                        .await;
                    let native = route == ProxyRoute::CodexChatCompletions;
                    let response = if native {
                        let body = json!({
                            "model": "default-model", "stream": stream,
                            "stream_options": {"include_usage": true},
                            "messages": [{"role": "user", "content": "hi"}]
                        });
                        super::forward_for_test_surface(
                            state.clone(),
                            route,
                            provider,
                            None,
                            codebuddy_headers(&share, "owner@example.com", "sample"),
                            Bytes::from(body.to_string()),
                        )
                        .await
                    } else {
                        forward_codebuddy_surface(state.clone(), app, provider, &share, stream)
                            .await
                    }
                    .unwrap();
                    assert_eq!(response.status(), StatusCode::OK, "{name}");
                    let bytes = String::from_utf8(collect(response).await).unwrap();
                    if native {
                        let payloads = codebuddy_response_payloads(&bytes, stream);
                        let usage = payloads
                            .iter()
                            .find_map(|p| p["usage"].as_object())
                            .unwrap();
                        assert_eq!(usage["prompt_tokens"], prompt);
                        assert_eq!(usage["prompt_tokens_details"]["cached_tokens"], cached);
                        assert_eq!(usage["completion_tokens"], completion);
                        assert_eq!(
                            usage["completion_tokens_details"]["reasoning_tokens"],
                            reasoning
                        );
                        assert_eq!(usage["total_tokens"], prompt + completion);
                    } else {
                        assert_codebuddy_cache_usage(
                            app,
                            stream,
                            &bytes,
                            (prompt, completion),
                            reasoning,
                            cached,
                            0,
                        );
                    }
                    let usage = state.usage_snapshot().await;
                    assert_eq!(usage.logs.len(), 1, "{name}");
                    let log = &usage.logs[0];
                    assert_eq!(
                        (
                            log.raw_input_tokens,
                            log.input_tokens,
                            log.cache_read_tokens,
                            log.output_tokens,
                            log.total_tokens
                        ),
                        (
                            Some(prompt),
                            Some(prompt - cached),
                            Some(cached),
                            Some(completion),
                            Some(prompt + completion)
                        ),
                        "{name}"
                    );
                    assert_eq!(fixture.count(&fixture.generation_requests), 1, "{name}");
                    server.abort();
                }
            }
        }
    });
}

#[test]
fn buddy_share_preserves_sparse_usage_and_rejects_unfinished_choices_on_all_surfaces() {
    run_codebuddy_async_test(async {
        for reply in [
            CodeBuddyGenerationReply::SparseUsage,
            CodeBuddyGenerationReply::MissingChoiceFinish,
            CodeBuddyGenerationReply::ErrorAfterStop { numeric: false },
            CodeBuddyGenerationReply::ErrorAfterStop { numeric: true },
        ] {
            for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
                for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                    for route in [
                        ProxyRoute::CodexChatCompletions,
                        ProxyRoute::ClaudeMessages,
                        ProxyRoute::CodexResponses,
                    ] {
                        for stream in [false, true] {
                            let name =
                                format!("buddy-{reply:?}-{product:?}-{site:?}-{route:?}-{stream}");
                            let (address, fixture, server) =
                                spawn_codebuddy_upstream(site, vec![reply]).await;
                            let state = codebuddy_test_state(&name);
                            let (id, _) = install_buddy_provider(
                                &state,
                                product,
                                &name,
                                route.app(),
                                site,
                                &format!("http://{address}"),
                            )
                            .await;
                            let share = format!("{name}-share");
                            install_codebuddy_share(
                                &state,
                                &share,
                                route.app(),
                                &id,
                                "owner@example.com",
                            )
                            .await;
                            let (_, path, mut body) = surface_request(route.app(), stream);
                            if route == ProxyRoute::CodexChatCompletions {
                                body = Bytes::from(json!({"model":site_model(site),"stream":stream,"stream_options":{"include_usage":true},"messages":[{"role":"user","content":"hello"}]}).to_string());
                            }
                            let result = super::forward_for_test_surface(
                                state.clone(),
                                route,
                                id,
                                path,
                                codebuddy_headers(&share, "owner@example.com", "buddy-terminal"),
                                body,
                            )
                            .await;
                            let complete = reply == CodeBuddyGenerationReply::SparseUsage;
                            let expected_status = match reply {
                                CodeBuddyGenerationReply::SparseUsage => StatusCode::OK,
                                CodeBuddyGenerationReply::ErrorAfterStop { numeric: true } => {
                                    StatusCode::FORBIDDEN
                                }
                                _ => StatusCode::BAD_GATEWAY,
                            };
                            if complete || stream {
                                let response = result.unwrap();
                                assert_eq!(response.status(), StatusCode::OK);
                                let wire = String::from_utf8(collect(response).await).unwrap();
                                assert!(wire.contains("buddy-prefix"), "{name}: {wire}");
                                let frames = codebuddy_response_payloads(&wire, stream);
                                if complete {
                                    let usage = |field: &str| {
                                        frames
                                            .iter()
                                            .rev()
                                            .filter_map(|v| {
                                                v.get("usage")
                                                    .or_else(|| v.pointer("/response/usage"))
                                            })
                                            .find_map(|u| u.pointer(field).and_then(Value::as_u64))
                                    };
                                    let (input, cache, output) = match route {
                                        ProxyRoute::CodexChatCompletions => (
                                            "/prompt_tokens",
                                            "/prompt_tokens_details/cached_tokens",
                                            "/completion_tokens",
                                        ),
                                        ProxyRoute::ClaudeMessages => (
                                            "/input_tokens",
                                            "/cache_read_input_tokens",
                                            "/output_tokens",
                                        ),
                                        _ => (
                                            "/input_tokens",
                                            "/input_tokens_details/cached_tokens",
                                            "/output_tokens",
                                        ),
                                    };
                                    assert_eq!(
                                        usage(input),
                                        Some(if route == ProxyRoute::ClaudeMessages {
                                            8
                                        } else {
                                            11
                                        }),
                                        "{name}: {wire}"
                                    );
                                    assert_eq!(usage(cache), Some(3));
                                    assert_eq!(usage(output), Some(7));
                                    if route == ProxyRoute::CodexResponses {
                                        assert_eq!(usage("/total_tokens"), Some(18));
                                    }
                                } else {
                                    assert_eq!(
                                        frames
                                            .iter()
                                            .filter(|v| v.get("error").is_some()
                                                || v["type"] == "response.failed")
                                            .count(),
                                        1,
                                        "{name}: {wire}"
                                    );
                                }
                            } else {
                                assert_eq!(result.unwrap_err().status, expected_status);
                            }
                            let usage = state.usage_snapshot().await;
                            assert_eq!(usage.logs.len(), 1, "{name}");
                            let log = usage.logs.last().unwrap();
                            assert_eq!(log.status_code, expected_status.as_u16(), "{name}");
                            if reply != CodeBuddyGenerationReply::MissingChoiceFinish {
                                assert_eq!(
                                    (log.input_tokens, log.cache_read_tokens, log.output_tokens),
                                    (Some(8), Some(3), Some(7))
                                );
                            }
                            assert_eq!(fixture.count(&fixture.generation_requests), 1);
                            server.abort();
                        }
                    }
                }
            }
        }
    });
}
