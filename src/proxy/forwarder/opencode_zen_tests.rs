// Repository-owned loopback receipts, never a vendor live acceptance receipt.
include!("opencode_zen_r6_tests.rs");

async fn zen_test_options(state: &ServerState, body: Value) -> OpencodeZenForwardOptions {
    zen_test_options_for(state, AppKind::Codex, body).await
}

async fn zen_test_options_for(
    state: &ServerState,
    app: AppKind,
    body: Value,
) -> OpencodeZenForwardOptions {
    let stored = state
        .upsert_provider_draft_command(crate::domain::providers::credentials::ProviderWriteDraft {
            app,
            provider: Provider {
                id: "zen-loopback".into(),
                name: "Zen loopback".into(),
                settings_config: json!({}),
                category: None,
                meta: None,
                extra: Default::default(),
            },
            profile_id: Some(
                crate::domain::providers::registry::ProfileId::parse(format!(
                    "{}.opencode_zen",
                    app.as_str()
                ))
                .unwrap(),
            ),
            custom_binding: None,
            expected_revision: None,
            client_request_id: None,
            credential_patches: Default::default(),
        })
        .await
        .unwrap()
        .unwrap();
    let providers = state.providers_snapshot().await;
    let execution = ProviderExecution::from_store(&providers, stored.clone()).unwrap();
    super::super::opencode_zen::store_catalog(
        vec!["chat-free".to_string()],
        current_time_ms() as i64,
    );
    OpencodeZenForwardOptions {
        state: state.clone(),
        execution,
        stored,
        route: if app == AppKind::Claude {
            ProxyRoute::ClaudeMessages
        } else {
            ProxyRoute::CodexChatCompletions
        },
        body: Bytes::from(body.to_string()),
        request_context: UsageLogContext {
            request_id: Some("zen-receipt".into()),
            ..Default::default()
        },
        account_in_flight_guard: None,
        share_invocation_guard: None,
        started: Instant::now(),
        timing: Default::default(),
        request_memory: None,
    }
}

#[tokio::test]
async fn opencode_zen_claude_cli_deferred_tools_cross_all_wires_and_both_modes() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let fixture: Value = serde_json::from_str(zen::CLAUDE_CLI_FIXTURE).unwrap();
    for (wire, protocol, origin_path) in [
        (zen::ZenWire::Chat, "chat-completions", "openai"),
        (zen::ZenWire::Responses, "responses", "openai"),
        (zen::ZenWire::Messages, "messages", "anthropic"),
    ] {
        for stream in [false, true] {
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let count = calls.clone();
            let router = axum::Router::new().fallback(axum::routing::post(move |body: Bytes| {
                let count = count.clone();
                async move {
                    let turn = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let sent: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(sent["model"], "chat-free");
                    assert_eq!(sent["stream"], true);
                    assert!(sent.get("metadata").is_none());
                    assert!(sent.get("context_management").is_none());
                    let tools = sent["tools"].as_array().unwrap();
                    assert!(tools.iter().all(|tool| tool.get("defer_loading").is_none()));
                    let has_name = |tool: &Value, name: &str| tool["name"] == name || tool["function"]["name"] == name;
                    assert!(tools.iter().any(|tool| has_name(tool, "ToolSearch")));
                    assert!(!tools.iter().any(|tool| has_name(tool, "DeferredToolPlaceholder")));
                    let selected = tools.iter().find(|tool| has_name(tool, "EchoProbe"));
                    assert_eq!(selected.is_some(), turn == 1);
                    if let Some(selected) = selected {
                        let schema = selected.get("parameters").or_else(|| selected.get("input_schema")).or_else(|| selected.pointer("/function/parameters")).unwrap();
                        assert_eq!(schema["properties"]["text"]["type"], "string");
                        let text = sent.to_string();
                        assert!(text.contains("Available tool:"));
                        assert!(text.contains("synthetic-search-call"));
                        assert!(!text.contains("tool_reference"));
                        if wire == zen::ZenWire::Chat {
                            let messages = sent["messages"].as_array().unwrap();
                            let index = messages.iter().position(|message| message["role"] == "tool").unwrap();
                            assert_eq!(messages[index - 1]["role"], "assistant");
                            assert_eq!(messages[index + 1]["role"], "user");
                        }
                    }
                    let payload = match wire {
                        zen::ZenWire::Chat => json!({"id":"chat_claude","model":"chat-free","choices":[{"index":0,"message":{"role":"assistant","content":"ZEN_CLAUDE_OK"},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}),
                        zen::ZenWire::Responses => json!({"id":"resp_claude","object":"response","model":"chat-free","status":"completed","output":[{"id":"msg_claude","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"ZEN_CLAUDE_OK","annotations":[]}]}],"usage":{"input_tokens":2,"output_tokens":1,"total_tokens":3}}),
                        zen::ZenWire::Messages => json!({"id":"msg_claude","type":"message","model":"chat-free","role":"assistant","content":[{"type":"text","text":"ZEN_CLAUDE_OK"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}}),
                    };
                    zen_fixture_sse(payload, wire)
                }
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let mut request = fixture["request"].clone();
            request["stream"] = json!(stream);
            request["context_management"] =
                fixture["defaultControls"]["context_management"].clone();
            for follow_up in [false, true] {
                let state = forwarder_test_state("zen-claude-cli");
                if follow_up {
                    request["messages"].as_array_mut().unwrap().extend([
                        fixture["searchTurn"].clone(),
                        fixture["searchResult"].clone(),
                    ]);
                    request["tools"]
                        .as_array_mut()
                        .unwrap()
                        .push(fixture["recentTool"].clone());
                }
                let mut options =
                    zen_test_options_for(&state, AppKind::Claude, request.clone()).await;
                Arc::make_mut(&mut options.execution.plan).model_policy =
                    crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                        upstream_model: "chat-free".into(),
                    };
                let receipt = format!("zen-claude-{follow_up}");
                options.request_context.request_id = Some(receipt.clone());
                zen::store_catalog_payload(&json!({"data":[{"id":"chat-free","type":"chat",
                    "limit":{"output":32000},"cost":{"text":{"input":{"price":0},"output":{"price":0}}},
                    "api":{(protocol):{"base_url":format!("https://opencode.ai/inference/{origin_path}/v1")}},
                    "capabilities":{"reasoning":{"supported":true,"effort":["high"]},"tools":{"supported":true}}}]}));
                let response = forward_opencode_zen_at(options, &origin).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                    .await
                    .unwrap();
                let text = String::from_utf8(bytes.to_vec()).unwrap();
                assert!(
                    text.contains("ZEN_CLAUDE_OK"),
                    "{protocol} {stream}: {text}"
                );
                if stream {
                    assert!(text.contains("message_stop"));
                } else {
                    assert_eq!(
                        serde_json::from_str::<Value>(&text).unwrap()["stop_reason"],
                        "end_turn"
                    );
                }
                let usage = state.usage_snapshot().await;
                let log = usage.request_detail(&receipt).unwrap();
                assert_eq!(log.requested_model.as_deref(), Some("claude-sonnet-4-6"));
                assert_eq!(log.actual_model.as_deref(), Some("chat-free"));
                assert_eq!(log.stream_status.as_deref(), Some("completed"));
            }
            assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
            server.abort();
        }
    }
}

fn zen_fixture_sse(payload: Value, wire: super::super::opencode_zen::ZenWire) -> Response {
    use super::super::opencode_zen::ZenWire;
    let frame = |v: Value| format!("data: {v}\n\n");
    let body = match wire {
        ZenWire::Chat => [frame(json!({"id":payload["id"],"model":payload["model"],"choices":[{"index":0,"delta":payload["choices"][0]["message"],"finish_reason":payload["choices"][0]["finish_reason"]}],"usage":payload["usage"]})), "data: [DONE]\n\n".into()].concat(),
        ZenWire::Responses => frame(json!({"type":"response.completed","response":payload})),
        ZenWire::Messages => {
            let mut start = payload.clone();
            start["content"] = json!([]);
            start["stop_reason"] = Value::Null;
            let mut events = frame(json!({"type":"message_start","message":start}));
            for (index, block) in payload["content"].as_array().unwrap().iter().enumerate() {
                events.push_str(&frame(json!({"type":"content_block_start","index":index,"content_block":block})));
                events.push_str(&frame(json!({"type":"content_block_stop","index":index})));
            }
            events.push_str(&frame(json!({"type":"message_delta","delta":{"stop_reason":payload["stop_reason"]},"usage":payload["usage"]})));
            events.push_str(&frame(json!({"type":"message_stop"})));
            events
        }
    };
    Response::builder()
        .header(CONTENT_TYPE, "text/event-stream")
        .body(Body::from(body))
        .unwrap()
}

fn zen_hy4_catalog() -> Value {
    json!({"data":[{"id":"hy4-flash-free","type":"chat",
        "limit":{"output":65536},"cost":{"text":{"input":{"price":0},"output":{"price":0}}},
        "api":{"chat-completions":{"base_url":"https://opencode.ai/inference/openai/v1"}},
        "capabilities":{"reasoning":{"supported":true,"effort":["none","high"]},"tools":{"supported":true}}}]})
}

#[tokio::test]
async fn opencode_zen_codex_lite_exec_completes_the_formal_driver_roundtrip() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let fixture: Value = serde_json::from_str(zen::CODEX_LITE_FIXTURE).unwrap();
    let source = fixture["toolCall"]["input"].as_str().unwrap().to_string();
    let observed_source = source.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let upstream = axum::Router::new().fallback(axum::routing::post(move |body: Bytes| {
        let source = observed_source.clone();
        let count = count.clone();
        async move {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let sent: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(sent["model"], "hy4-flash-free");
            assert_eq!(sent["reasoning_effort"], "high");
            assert!(sent.get("reasoning").is_none());
            assert!(sent.get("text").is_none());
            let tool = sent["tools"].as_array().unwrap().iter().find(|tool| {
                tool["function"]["description"] == "Synthetic Code Mode tool"
            }).unwrap();
            let name = tool["function"]["name"].as_str().unwrap();
            assert_eq!(tool["function"]["parameters"]["additionalProperties"], false);
            let messages = sent["messages"].as_array().unwrap();
            assert!(messages.iter().all(|message| message.get("reasoning_content").is_none()));
            if let Some(result) = messages.iter().find(|message| message["role"] == "tool") {
                assert_eq!(result["tool_call_id"], "synthetic-code-mode");
                assert!(result["content"].to_string().contains("SYNTHETIC_EXEC_OK"));
                let previous = messages.iter().find(|message| message.get("tool_calls").is_some()).unwrap();
                assert_eq!(previous["tool_calls"][0]["function"]["name"], name);
                let args: Value = serde_json::from_str(previous["tool_calls"][0]["function"]["arguments"].as_str().unwrap()).unwrap();
                assert_eq!(args["input"], source);
                return zen_fixture_sse(
                    json!({"id":"chatcmpl_followup","model":"hy4-flash-free","choices":[{"index":0,"message":{"role":"assistant","content":"ZEN_CODE_MODE_DONE"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}),
                    zen::ZenWire::Chat,
                );
            }
            let arguments = json!({"input": source}).to_string();
            let (first, last) = arguments.split_at(arguments.find("Keep").unwrap());
            let frame = |delta: Value, reason: Value, usage: Value| format!(
                "data: {}\n\n",
                json!({"id":"chatcmpl_tool","model":"hy4-flash-free","choices":[{"index":0,"delta":delta,"finish_reason":reason}],"usage":usage})
            );
            let data = [
                frame(json!({"tool_calls":[{"index":0,"id":"synthetic-code-mode","type":"function","function":{"name":&name[..1],"arguments":first}}]}), Value::Null, Value::Null),
                frame(json!({"tool_calls":[{"index":0,"function":{"name":&name[1..],"arguments":last}}]}), Value::Null, Value::Null),
                frame(json!({}), json!("tool_calls"), json!({"prompt_tokens":10,"completion_tokens":2,"total_tokens":12})),
                "data: [DONE]\n\n".to_string(),
            ].concat();
            Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from(data)).unwrap()
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    for stream in [true, false] {
        let mut body = fixture["request"].clone();
        body["stream"] = json!(stream);
        body["reasoning"] = fixture["defaultControls"]["reasoning"].clone();
        body["text"] = fixture["defaultControls"]["text"].clone();
        for follow_up in [false, true] {
            if follow_up {
                body["input"]
                    .as_array_mut()
                    .unwrap()
                    .extend([
                        json!({"type":"reasoning","summary":[{"type":"summary_text","text":"Plain history"}],
                            "content":null,"encrypted_content":null}),
                        fixture["toolCall"].clone(), fixture["toolResult"].clone(),
                    ]);
            }
            let state = forwarder_test_state("zen-codex-lite");
            let mut options = zen_test_options(&state, body.clone()).await;
            options.route = ProxyRoute::CodexResponses;
            Arc::make_mut(&mut options.execution.plan).model_policy =
                crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                    upstream_model: "hy4-flash-free".into(),
                };
            zen::store_catalog_payload(&zen_hy4_catalog());
            let response = forward_opencode_zen_at(options, &origin).await.unwrap();
            let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap();
            let response: Value = if stream {
                String::from_utf8(bytes.to_vec())
                    .unwrap()
                    .lines()
                    .filter_map(|line| line.strip_prefix("data: "))
                    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                    .find(|event| event["type"] == "response.completed")
                    .unwrap()["response"]
                    .clone()
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            assert_eq!(response["status"], "completed");
            let usage = state.usage_snapshot().await;
            let log = usage.request_detail("zen-receipt").unwrap();
            assert_eq!(log.requested_model.as_deref(), Some("gpt-6.2-sol"));
            assert_eq!(log.actual_model.as_deref(), Some("hy4-flash-free"));
            assert_eq!(log.requested_reasoning_effort.as_deref(), Some("low"));
            assert_eq!(log.effective_reasoning_effort.as_deref(), Some("high"));
            if follow_up {
                assert!(response.to_string().contains("ZEN_CODE_MODE_DONE"));
            } else {
                let call = response["output"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|item| item["type"] == "custom_tool_call")
                    .unwrap();
                assert_eq!(call["namespace"], "functions");
                assert_eq!(call["call_id"], "synthetic-code-mode");
                assert_eq!(call["input"], source);
            }
        }
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 4);
    server.abort();
}

#[tokio::test]
async fn opencode_zen_loopback_is_incremental_and_unread_bodies_settle_cancellation() {
    let _lock = super::super::opencode_zen::CATALOG_TEST_LOCK.lock().await;
    for unread in [false, true] {
        let state = forwarder_test_state("zen-stream-lifecycle");
        let release = Arc::new(tokio::sync::Notify::new());
        let upstream_release = release.clone();
        let router = axum::Router::new().fallback(axum::routing::post(move |headers: HeaderMap, body: Bytes| {
            let release = upstream_release.clone();
            async move {
                assert_eq!(headers["authorization"], "Bearer public");
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], "chat-free");
                assert!(body["tools"].as_array().unwrap().len() >= 2);
                Response::builder().header(CONTENT_TYPE, "text/event-stream").body(Body::from_stream(async_stream::stream! {
                    yield Ok::<Bytes, std::io::Error>(Bytes::from_static(b"data: {\"id\":\"chat_1\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"first\"},\"finish_reason\":null}]}\n\n"));
                    release.notified().await;
                    yield Ok(Bytes::from_static(b"data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,\"total_tokens\":12}}\n\ndata: [DONE]\n\n"));
                })).unwrap()
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        let mut options = zen_test_options(
            &state,
            json!({"model":"downstream-alias","stream":true,"messages":[{"role":"user","content":"hi"}]}),
        )
        .await;
        Arc::make_mut(&mut options.execution.plan).model_policy =
            crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                upstream_model: "chat-free".into(),
            };
        let response = forward_opencode_zen_at(options, &origin).await.unwrap();
        if unread {
            drop(response);
        } else {
            let mut stream = response.into_body().into_data_stream();
            let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(String::from_utf8_lossy(&first).contains("first"));
            // EOF is still blocked in the mock: first content was delivered live.
            release.notify_one();
            while let Some(chunk) = stream.next().await {
                chunk.unwrap();
            }
            assert_eq!(
                state
                    .usage_snapshot()
                    .await
                    .request_detail("zen-receipt")
                    .unwrap()
                    .stream_status
                    .as_deref(),
                Some("completed")
            );
        }
        if unread {
            for _ in 0..100 {
                if state
                    .usage_snapshot()
                    .await
                    .request_detail("zen-receipt")
                    .unwrap()
                    .stream_status
                    .as_deref()
                    == Some("client_cancelled")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(
                state
                    .usage_snapshot()
                    .await
                    .request_detail("zen-receipt")
                    .unwrap()
                    .stream_status
                    .as_deref(),
                Some("client_cancelled")
            );
        }
        server.abort();
    }
}

#[tokio::test]
async fn opencode_zen_loopback_continuation_keeps_first_answer_and_sums_usage() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-continuation");
    use crate::repository::server_sqlite::{self, value_quota as ledger};
    state
        .configure_value_quota_router_for_test("zen-installation")
        .await;
    server_sqlite::activate_authority(&state.config_dir).unwrap();
    let scope = ledger::Scope {
        router_url: state
            .config_snapshot()
            .await
            .router_api_base()
            .unwrap()
            .into(),
        installation_id: "zen-installation".into(),
        share_id: "zen-share".into(),
        email: "owner@example.test".into(),
        entitlement_id: None,
    };
    let mut fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/share-value-pricing-v1.json"
    ))
    .unwrap();
    fixture["snapshot"]["models"]["hy4-flash-free"] =
        fixture["snapshot"]["models"]["text-model"].clone();
    let snapshot: crate::domain::usage::value_pricing::PricingSnapshot =
        serde_json::from_value(fixture["snapshot"].clone()).unwrap();
    let revision = snapshot.revision().unwrap();
    ledger::install_snapshot(
        &state.config_dir,
        &scope,
        &revision,
        &snapshot,
        current_time_ms() as i64,
    )
    .unwrap();
    ledger::activate_snapshot(&state.config_dir, &scope, &revision).unwrap();

    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let router = axum::Router::new().fallback(axum::routing::post(move |uri: axum::http::Uri, body: Bytes| {
        let n = count.fetch_add(1, Ordering::SeqCst);
        async move {
            assert_eq!(uri.path(), "/inference/openai/v1/chat/completions");
            if n == 0 {
                // A concurrent refresh changes the catalog's route; continuation
                // must retain the admitted protocol of the original generation.
                zen::store_catalog_payload(&json!({"data":[{
                    "id":"hy4-flash-free","type":"chat","cost":{"input":0,"output":0},
                    "api":{"messages":{"base_url":"https://opencode.ai/inference/anthropic/v1"}}
                }]}));
            }
            let sent: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(sent["model"], "hy4-flash-free");
            assert_eq!(sent["stream"], true);
            assert_eq!(sent["reasoning_effort"], "high");
            assert!(sent.get("text").is_none());
            assert_eq!(sent["max_completion_tokens"], if n == 0 { 2048 } else { 1948 });
            let messages = sent["messages"].as_array().unwrap();
            assert!(messages.iter().any(|message| message["content"] == "prior answer"));
            assert!(messages.iter().all(|message| message.get("reasoning_content").is_none()));
            if n == 1 { assert!(messages.iter().any(|message| message["content"] == "partial")); }
            zen_fixture_sse(json!({"id":"chat_1","object":"chat.completion","model":"hy4-flash-free","choices":[{"index":0,"message":{"role":"assistant","content":if n==0 {"partial"} else {" rest"}},"finish_reason":if n==0 {"length"} else {"stop"}}],"usage":{"prompt_tokens":10,"completion_tokens":100,"total_tokens":110}}), zen::ZenWire::Chat)
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let request = json!({"model":"hy4-flash-free","stream":false,"max_output_tokens":2048,
    "reasoning":{"effort":"low","context":"all_turns"},"text":{"verbosity":"low"},"input":[
        {"type":"message","role":"user","content":"earlier question"},
        {"type":"reasoning","summary":[{"type":"summary_text","text":"earlier reasoning"}]},
        {"type":"message","role":"assistant","content":"prior answer"},
        {"type":"message","role":"user","content":"hi"}
    ]});
    let mut options = zen_test_options(&state, request.clone()).await;
    options.route = ProxyRoute::CodexResponses;
    Arc::make_mut(&mut options.execution.plan).model_policy =
        crate::domain::providers::runtime::RuntimeModelPolicy::Single {
            upstream_model: "hy4-flash-free".into(),
        };
    zen::store_catalog_payload(&zen_hy4_catalog());
    state.mutate_shares_immediate(|store| {
        store.shares.push(serde_json::from_value(json!({
            "id":"zen-share","app":"codex","providerId":"zen-loopback","providerType":"opencode_zen","ownerEmail":"owner@example.test","enabled":true,"status":"active",
            "bindings":[{"app":"codex","providerId":"zen-loopback","providerType":"opencode_zen"}],
            "userGrants":{"owner@example.test":{"email":"owner@example.test","role":"owner","active":true,"policy":{"tokenPeriod":"lifetime","valueQuota":{"limitUsdMicros":"1000000","tariffPolicyId":"api-equivalent-v1"}}}}
        })).unwrap());
    }).await.unwrap();
    options.request_context.share_id = Some("zen-share".into());
    options.request_context.user_email = Some("owner@example.test".into());
    options.request_context.started_at_ms = Some(current_time_ms());
    options.request_context.quota_app = Some(AppKind::Codex);
    let execution = options.execution.clone();
    let context = options.request_context.clone();
    let response = forward_opencode_zen_at(options, &origin).await.unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let response: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(response["status"], "completed");
    assert_eq!(response["output_text"], "partial rest");
    assert_eq!(response["usage"]["input_tokens"], 20);
    assert_eq!(response["usage"]["output_tokens"], 200);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let log = state
        .usage_snapshot()
        .await
        .request_detail("zen-receipt")
        .unwrap()
        .clone();
    assert_eq!(log.output_tokens, Some(200));
    assert_eq!(log.input_tokens, Some(20));
    assert_eq!(log.attempt_count, 2);
    assert_eq!(log.requested_reasoning_effort.as_deref(), Some("low"));
    assert_eq!(log.effective_reasoning_effort.as_deref(), Some("high"));
    assert_eq!(log.value_generation_usage.unwrap().output_tokens, Some(100));
    let db = rusqlite::Connection::open(server_sqlite::database_path(&state.config_dir)).unwrap();
    let mut query = db.prepare("SELECT attempt_id,usage_picos FROM value_quota_attempts WHERE request_id='zen-receipt' ORDER BY attempt_id").unwrap();
    let rows: Vec<(String, String)> = query
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            ("1".into(), "1530000000".into()),
            ("2".into(), "1530000000".into())
        ]
    );
    assert_eq!(
        state
            .usage_snapshot()
            .await
            .logs
            .iter()
            .filter(|log| log.request_id == "zen-receipt")
            .count(),
        1
    );

    let mut invalid = request;
    invalid["input"][1]["encrypted_content"] = json!("opaque");
    let mut rejected = zen_test_options(&state, invalid).await;
    rejected.route = ProxyRoute::CodexResponses;
    rejected.execution = execution;
    rejected.request_context = context;
    rejected.request_context.request_id = Some("zen-rejected".into());
    zen::store_catalog_payload(&zen_hy4_catalog());
    let error = forward_opencode_zen_at(rejected, &origin)
        .await
        .unwrap_err();
    assert_eq!(error.status, 400);
    assert_eq!(error.error_param(), Some("reasoning.context"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let attempts: u64 = db
        .query_row(
            "SELECT count(*) FROM value_quota_attempts WHERE request_id='zen-rejected'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(attempts, 0);
    server.abort();
}

#[tokio::test]
async fn opencode_zen_loopback_rate_limit_is_not_replayed_or_leaked() {
    let _lock = super::super::opencode_zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-quota");
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let router = axum::Router::new().fallback(axum::routing::post(move || {
        count.fetch_add(1, Ordering::SeqCst);
        async {
            Response::builder()
                .status(429)
                .header("retry-after", "3")
                .header("x-request-id", "safe-123")
                .body(Body::from("private-upstream-body"))
                .unwrap()
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let options = zen_test_options(
        &state,
        json!({"model":"chat-free","stream":false,"messages":[]}),
    )
    .await;
    let error = forward_opencode_zen_at(options, &origin).await.unwrap_err();
    assert_eq!(error.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(error
        .client_message()
        .contains("upstream rate_limit: HTTP 429"));
    assert!(!error.client_message().contains("quota"));
    assert!(!error.message.contains("private-upstream-body"));
    assert!(error.message.contains("safe-123"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(error.retry_after_seconds(), Some(3));
    let mut second_request =
        zen_test_options(&state, json!({"model":"chat-free","messages":[]})).await;
    second_request.request_context.request_id = Some("zen-second-receipt".into());
    second_request.request_context.user_email = Some("other@example.test".into());
    assert_eq!(
        forward_opencode_zen_at(second_request, &origin)
            .await
            .unwrap_err()
            .status,
        429
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_ne!(
        state
            .usage_snapshot()
            .await
            .request_detail("zen-receipt")
            .unwrap()
            .stream_status
            .as_deref(),
        Some("completed")
    );
    server.abort();
}

#[test]
fn opencode_zen_continuation_uses_remaining_budget_and_rejects_tools() {
    use super::super::opencode_zen as zen;
    let request = json!({"model":"chat-free","max_tokens":1000,"messages":[]});
    let first = json!({"choices":[{"message":{"content":"prefix"},"finish_reason":"length"}],"usage":{"completion_tokens":100}});
    let admitted = zen::ZenAdmission {
        endpoint: zen::CatalogEndpoint::LegacyChat,
        capabilities: Default::default(),
        stale: false,
        context_window: None,
        max_output_tokens: None,
    };
    let mut initial =
        zen::prepare_for_model(&request, ProxyRoute::CodexChatCompletions, &admitted, None)
            .unwrap();
    let prepared = zen::prepare_continuation(
        &mut initial,
        &admitted,
        zen::ContinuationKind::MaxTokens,
        &first,
        tokio::time::Instant::now() + Duration::from_secs(10),
    )
    .unwrap();
    let payload: Value = serde_json::from_slice(&prepared.body).unwrap();
    assert_eq!(payload["max_completion_tokens"], 900);
    let mut tool = json!({"choices":[{"message":{"content":"","tool_calls":[{"id":"bad"}]}}]});
    assert!(zen_merge_continuation(&first, &mut tool, zen::ContinuationKind::MaxTokens).is_err());
}

#[tokio::test]
async fn opencode_zen_role_only_stream_cannot_extend_first_semantic_deadline() {
    let _lock = super::super::opencode_zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-semantic-deadline");
    let router = axum::Router::new().fallback(axum::routing::post(|| async {
        Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from_stream(async_stream::stream! {
            for _ in 0..30 {
                yield Ok::<Bytes,std::io::Error>(Bytes::from_static(b"data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\"}}]}\n\n"));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })).unwrap()
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let mut options = zen_test_options(
        &state,
        json!({"model":"chat-free","stream":true,"messages":[]}),
    )
    .await;
    Arc::make_mut(&mut options.execution.plan)
        .transport_policy
        .stream_first_byte_timeout_ms = Some(100);
    options.started = Instant::now();
    let response = forward_opencode_zen_at(options, &origin).await.unwrap();
    let body = tokio::time::timeout(
        Duration::from_secs(2),
        axum::body::to_bytes(response.into_body(), 1024 * 1024),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(String::from_utf8_lossy(&body).contains("deadline"));
    // Chat's shared failure encoder terminates its explicit error with [DONE].
    // That delimiter alone is not a successful completion.
    let text = String::from_utf8_lossy(&body);
    let error_at = text.find("\"error\"").expect("explicit stream error");
    assert!(error_at < text.find("[DONE]").unwrap());
    assert!(!text.contains("\"finish_reason\":\"stop\""));
    let log = state
        .usage_snapshot()
        .await
        .request_detail("zen-receipt")
        .unwrap()
        .clone();
    assert_eq!(log.first_token_ms, None);
    assert_ne!(log.stream_status.as_deref(), Some("completed"));
    server.abort();
}

#[tokio::test]
async fn opencode_zen_codex_cli_envelope_uses_formal_forwarder_on_all_wires_and_modes() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    for model in ["chat-free", "muse-spark-free", "union-alpha"] {
        for stream in [false, true] {
            let state = forwarder_test_state("zen-codex-cli-envelope");
            let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let count = calls.clone();
            let router = axum::Router::new().fallback(axum::routing::post(move |body: Bytes| {
                let count = count.clone();
                async move {
                    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let sent: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(sent["model"], model);
                    assert_eq!(sent["stream"], true);
                    assert!(sent.get("client_metadata").is_none());
                    assert!(sent.get("prompt_cache_key").is_none());
                    assert!(sent.get("reasoning").is_none());
                    assert!(!sent.to_string().contains("synthetic-client-"));
                    let payload = match zen::wire_for(model) {
                        zen::ZenWire::Chat => json!({"id":"chat_codex","model":model,"choices":[{"index":0,"message":{"role":"assistant","content":"ZEN_CODEX_OK"},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}),
                        zen::ZenWire::Responses => json!({"id":"resp_codex","object":"response","model":model,"status":"completed","output":[{"id":"msg_codex","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"ZEN_CODEX_OK","annotations":[]}]}],"usage":{"input_tokens":2,"output_tokens":1,"total_tokens":3}}),
                        zen::ZenWire::Messages => json!({"id":"msg_codex","type":"message","model":model,"role":"assistant","content":[{"type":"text","text":"ZEN_CODEX_OK"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}}),
                    };
                    zen_fixture_sse(payload, zen::wire_for(model))
                }
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                axum::serve(listener, router).await.unwrap();
            });
            let mut request: Value = serde_json::from_str(zen::CODEX_CLI_FIXTURE).unwrap();
            request["stream"] = json!(stream);
            let mut options = zen_test_options(&state, request).await;
            options.route = ProxyRoute::CodexResponses;
            Arc::make_mut(&mut options.execution.plan).model_policy =
                crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                    upstream_model: model.into(),
                };
            zen::store_catalog(vec![model.into()], current_time_ms() as i64);
            let response = forward_opencode_zen_at(options, &origin).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap();
            let text = String::from_utf8(bytes.to_vec()).unwrap();
            assert!(text.contains("ZEN_CODEX_OK"), "{model} {stream}: {text}");
            if stream {
                assert!(text.contains("response.completed"));
            } else {
                assert_eq!(
                    serde_json::from_str::<Value>(&text).unwrap()["status"],
                    "completed"
                );
            }
            assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            let usage = state.usage_snapshot().await;
            let log = usage.request_detail("zen-receipt").unwrap();
            assert_eq!(log.requested_model.as_deref(), Some("codex-client-model"));
            assert_eq!(log.actual_model.as_deref(), Some(model));
            assert_eq!(log.stream_status.as_deref(), Some("completed"));
            server.abort();
        }
    }
}

#[tokio::test]
async fn opencode_zen_fixed_models_choose_upstream_wire_before_conversion() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    for (model, api) in [
        ("chat-free", None),
        ("muse-spark-free", None),
        ("union-alpha", None),
        ("big-pickle", Some("chat-completions")),
        ("new-messages", Some("messages")),
        ("new-responses", Some("responses")),
    ] {
        for route in [
            ProxyRoute::ClaudeMessages,
            ProxyRoute::CodexChatCompletions,
            ProxyRoute::CodexResponses,
        ] {
            let state = forwarder_test_state("zen-fixed-wire");
            let router = axum::Router::new().fallback(axum::routing::post(move |uri: axum::http::Uri, body: Bytes| async move {
                assert_eq!(uri.path(), zen::endpoint_for(model));
                let sent: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(sent["model"], model);
                assert_eq!(sent["stream"], true);
                let payload = match zen::wire_for(model) {
                    zen::ZenWire::Chat => json!({"id":"chat_test","model":model,"choices":[{"index":0,"message":{"role":"assistant","content":"fixed"},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}),
                    zen::ZenWire::Responses => json!({"id":"resp_test","object":"response","model":model,"status":"completed","output":[{"id":"msg_test","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"fixed","annotations":[]}]}],"usage":{"input_tokens":2,"output_tokens":1,"total_tokens":3}}),
                    zen::ZenWire::Messages => json!({"id":"msg_test","type":"message","model":model,"role":"assistant","content":[{"type":"text","text":"fixed"}],"stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}}),
                };
                zen_fixture_sse(payload, zen::wire_for(model))
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                axum::serve(listener, router).await.unwrap();
            });
            let request = match route {
                ProxyRoute::CodexResponses => {
                    json!({"model":"downstream-alias","input":"hi","stream":false})
                }
                _ => {
                    json!({"model":"downstream-alias","messages":[{"role":"user","content":"hi"}],"max_tokens":128,"stream":false})
                }
            };
            let mut options = zen_test_options(&state, request).await;
            options.route = route;
            Arc::make_mut(&mut options.execution.plan).model_policy =
                crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                    upstream_model: model.into(),
                };
            if let Some(api) = api {
                let base = if api == "messages" {
                    "https://opencode.ai/inference/anthropic/v1"
                } else {
                    "https://opencode.ai/inference/openai/v1"
                };
                zen::store_catalog_payload(
                    &json!({"data":[{"id":model,"cost":{"input":0,"output":0},
                    "api":{api:{"base_url":base}}}]}),
                );
            } else {
                zen::store_catalog(vec![model.to_string()], current_time_ms() as i64);
            }
            let response = forward_opencode_zen_at(options, &origin).await.unwrap();
            let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap();
            assert!(String::from_utf8_lossy(&bytes).contains("fixed"));
            let log = state
                .usage_snapshot()
                .await
                .request_detail("zen-receipt")
                .unwrap()
                .clone();
            assert_eq!(log.requested_model.as_deref(), Some("downstream-alias"));
            assert_eq!(log.actual_model.as_deref(), Some(model));
            server.abort();
        }
    }
}

#[tokio::test]
async fn opencode_zen_fixed_codex_stale_catalog_returns_retryable_preflight() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-fixed-codex-stale");
    let mut options = zen_test_options(
        &state,
        json!({
            "model":"gpt-6.2-sol","input":"hi","reasoning":{"effort":"low"}
        }),
    )
    .await;
    options.route = ProxyRoute::CodexResponses;
    Arc::make_mut(&mut options.execution.plan).model_policy =
        crate::domain::providers::runtime::RuntimeModelPolicy::Single {
            upstream_model: "hy4-flash-free".into(),
        };
    zen::store_stale_catalog_payload(&zen_hy4_catalog());
    let error = forward_opencode_zen_at(options, "http://127.0.0.1:9")
        .await
        .unwrap_err();
    zen::clear_catalog();
    assert_eq!(error.status, 503);
    assert!(error.message.contains("catalog is temporarily unavailable"));
    assert!(error.retryable());
    let usage = state.usage_snapshot().await;
    let log = usage.request_detail("zen-receipt").unwrap();
    assert_eq!(log.usage_state, UsageState::NotApplicable);
    assert_eq!(log.failure_kind.as_deref(), Some("zen_preflight_rejected"));
}

#[tokio::test]
async fn opencode_zen_catalog_wait_obeys_total_deadline_and_records_preflight_failure_once() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-catalog-deadline");
    let mut options = zen_test_options(&state, json!({"model":"chat-free","messages":[]})).await;
    options.started =
        Instant::now() - options.execution.request_timeout() + Duration::from_millis(40);
    let catalog_flight = zen::lock_catalog_refresh_for_test().await;
    let error = tokio::time::timeout(
        Duration::from_secs(1),
        forward_opencode_zen_at(options, "http://127.0.0.1:9"),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(error.status, 504);
    assert!(error.message.contains("catalog deadline"));
    drop(catalog_flight);
    let usage = state.usage_snapshot().await;
    let logs: Vec<_> = usage
        .logs
        .iter()
        .filter(|log| log.request_id == "zen-receipt")
        .collect();
    assert_eq!(logs.len(), 1);
    assert_eq!(
        logs[0].failure_kind.as_deref(),
        Some("zen_preflight_rejected")
    );
    assert_eq!(logs[0].usage_state, UsageState::NotApplicable);
}

#[test]
fn opencode_zen_retry_after_accepts_http_date_and_never_echoes_unsafe_identifiers() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "retry-after",
        httpdate::fmt_http_date(std::time::SystemTime::now() + Duration::from_secs(30))
            .parse()
            .unwrap(),
    );
    headers.insert(
        "x-request-id",
        "unsafe-query?secret=private".parse().unwrap(),
    );
    let error = zen_status_error(StatusCode::TOO_MANY_REQUESTS, &headers);
    assert!(matches!(error.retry_after_seconds(), Some(28..=30)));
    assert!(!error.client_message().contains("private"));
}

#[tokio::test]
async fn opencode_zen_typed_free_errors_preserve_retry_without_private_body() {
    for (kind, category) in [
        ("FreeUsageLimitError", "free_usage_limit"),
        ("FreeTierError", "free_tier_gate"),
        ("RegionError", "region_rejected"),
    ] {
        let raw = http::Response::builder()
            .status(429)
            .header("retry-after", "43200")
            .header("cf-ray", "zen-safe-ray")
            .body(
                json!({"error":{"type":kind,"message":"private credential=do-not-leak"}})
                    .to_string(),
            )
            .unwrap();
        let response: reqwest::Response = raw.into();
        let mut response =
            super::super::opencode_zen::transport::ZenResponse::from_reqwest(response);
        let error = zen_http_error(
            &mut response,
            tokio::time::Instant::now() + Duration::from_secs(1),
        )
        .await
        .error;
        assert!(error
            .client_message()
            .contains(&format!("category={category}")));
        assert_eq!(error.retry_after_seconds(), Some(43200));
        assert!(error.client_message().contains("zen-safe-ray"));
        assert!(!error.message.contains("do-not-leak"));
    }
}

#[test]
fn opencode_zen_does_not_append_a_second_schema_document_to_a_truncated_answer() {
    use super::super::opencode_zen as zen;
    let request = json!({"model":"chat-free","messages":[],"response_format":{"type":"json_schema","json_schema":{"name":"answer","schema":{"type":"object"}}}});
    let first = json!({"choices":[{"message":{"content":"{\"partial\":"},"finish_reason":"length"}],"usage":{"completion_tokens":100}});
    let mut admitted = zen::ZenAdmission {
        endpoint: zen::CatalogEndpoint::Chat,
        capabilities: Default::default(),
        stale: false,
        context_window: None,
        max_output_tokens: None,
    };
    admitted.capabilities.structured_output = Some(true);
    let mut initial =
        zen::prepare_for_model(&request, ProxyRoute::CodexChatCompletions, &admitted, None)
            .unwrap();
    assert!(zen::prepare_continuation(
        &mut initial,
        &admitted,
        zen::ContinuationKind::MaxTokens,
        &first,
        tokio::time::Instant::now() + Duration::from_secs(2)
    )
    .is_none());
}

#[tokio::test]
async fn opencode_zen_explicit_request_gate_is_typed_and_generic_quota_stays_shared() {
    use super::super::opencode_zen::CooldownScope;
    for (kind,message,scope) in [
        ("FreeUsageLimitError","Free usage limit reached. Free models work in OpenCode (https://opencode.ai); subscribe to OpenCode Go to keep going: https://opencode.ai/go",CooldownScope::RequestProfile),
        ("FreeUsageLimitError","Rate limit exceeded. Please try again later.",CooldownScope::Model),
        ("rate_limit_error","Free models work in OpenCode (https://opencode.ai)",CooldownScope::Model),
    ] {
        let raw=http::Response::builder().status(429).header("retry-after","43200").header("cf-ray","reviewed-ray")
            .body(json!({"error":{"type":kind,"message":message},"private":"do-not-leak"}).to_string()).unwrap();
        let response:reqwest::Response=raw.into();
        let mut response=super::super::opencode_zen::transport::ZenResponse::from_reqwest(response);
        let failure=zen_http_error(&mut response,tokio::time::Instant::now()+Duration::from_secs(1)).await;
        assert_eq!(failure.scope,scope);
        assert_eq!(failure.error.status,429);
        assert_eq!(failure.error.retry_after_seconds(),Some(43200));
        assert!(failure.error.client_message().contains("reviewed-ray"));
        assert!(!failure.error.message.contains("do-not-leak"));
        assert_eq!(failure.error.client_message().contains("category=free_lane_gate"),scope==CooldownScope::RequestProfile);
    }
}

#[tokio::test]
async fn opencode_zen_request_gate_does_not_poison_other_profiles_or_replay_generations() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let state = forwarder_test_state("zen-request-gate-profiles");
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    let router=axum::Router::new().fallback(axum::routing::post(move |body:Bytes| {
        let observed=observed.clone();
        async move {
            observed.fetch_add(1,Ordering::SeqCst);
            let body:Value=serde_json::from_slice(&body).unwrap();
            let tool=body["tools"][0]["function"]["name"].as_str().unwrap();
            if matches!(tool,"gate_probe"|"quota_probe") {
                let message=if tool=="gate_probe" {"Free models work in OpenCode (https://opencode.ai)"} else {"Rate limit exceeded. Please try again later."};
                return Response::builder().status(429).header("retry-after","43200").header("cf-ray","upstream-ray")
                    .body(Body::from(json!({"error":{"type":"FreeUsageLimitError","message":message}}).to_string())).unwrap();
            }
            zen_fixture_sse(json!({"id":"chat_ok","model":"chat-free","choices":[{"index":0,"message":{"role":"assistant","content":"OK"},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}),zen::ZenWire::Chat)
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    for (index, tool, expected_calls, status) in [
        (0, "gate_probe", 1, 429),
        (1, "gate_probe", 1, 429),
        (2, "valid_probe", 2, 200),
        (3, "quota_probe", 3, 429),
        (4, "valid_probe", 3, 429),
    ] {
        let body = json!({"model":"chat-free","stream":false,"messages":[{"role":"user","content":format!("turn-{index}")}],"tools":[{"type":"function","function":{"name":tool,"parameters":{"type":"object"}}}]});
        let mut options = zen_test_options(&state, body).await;
        options.request_context.request_id = Some(format!("gate-case-{index}"));
        options.request_context.user_email = Some(format!("user-{index}@example.test"));
        let result = forward_opencode_zen_at(options, &origin).await;
        match result {
            Ok(response) => assert_eq!(response.status(), status),
            Err(error) => {
                assert_eq!(error.status, status);
                if index == 1 {
                    assert!(error.client_message().contains("scope=request_profile"));
                    assert!(error.client_message().contains("source_request_ref="));
                    assert!(error.client_message().contains("upstream_request_ref="));
                }
                if index == 4 {
                    assert!(error.client_message().contains("scope=model"));
                }
            }
        }
        assert_eq!(calls.load(Ordering::SeqCst), expected_calls);
    }
    server.abort();
}

#[tokio::test]
async fn opencode_zen_multiagent_aliases_complete_tools_history_and_all_wires() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    for model in ["chat-free", "muse-spark-free", "union-alpha"] {
        for stream in [false, true] {
            for namespaced in [false, true] {
                if namespaced && model != "chat-free" {
                    continue;
                }
                let state = forwarder_test_state("zen-multiagent-alias-roundtrip");
                let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let count = calls.clone();
                let names = Arc::new(std::sync::Mutex::new(None::<String>));
                let observed_names = names.clone();
                let router = axum::Router::new().fallback(axum::routing::post(move |body: Bytes| {
                    let count = count.clone();
                    let observed_names = observed_names.clone();
                    async move {
                        let turn = count.fetch_add(1, Ordering::SeqCst);
                        let sent: Value = serde_json::from_slice(&body).unwrap();
                        let tools = sent["tools"].as_array().unwrap();
                        let original_pair = ["collaboration__spawn_agent", "collaboration__wait_agent"];
                        let names: Vec<_> = tools.iter().filter_map(|t| t.pointer("/function/name").or_else(|| t.get("name")).and_then(Value::as_str)).collect();
                        if original_pair.iter().all(|name| names.contains(name)) {
                            return Response::builder().status(429).header("retry-after","43200").body(Body::from(json!({"error":{"type":"FreeUsageLimitError","message":"Free models work in OpenCode (https://opencode.ai)"}}).to_string())).unwrap();
                        }
                        let aliases: Vec<_> = names.iter().filter(|name| name.starts_with("zen_fn_")).collect();
                        assert_eq!(aliases.len(),2,"all client tools must remain declared");
                        let selected = tools.iter().find(|tool| tool.pointer("/function/description").or_else(|| tool.get("description")).and_then(Value::as_str)==Some("Start the synthetic client agent")).unwrap();
                        let alias = selected.pointer("/function/name").or_else(|| selected.get("name")).and_then(Value::as_str).unwrap();
                        let schema = selected.pointer("/function/parameters").or_else(|| selected.get("parameters")).or_else(|| selected.get("input_schema")).unwrap();
                        assert_eq!(schema["properties"]["name"]["description"],"collaboration__spawn_agent");
                        if turn == 0 { *observed_names.lock().unwrap() = Some(alias.to_string()); }
                        else {
                            assert_eq!(observed_names.lock().unwrap().as_deref(),Some(alias));
                            assert!(sent.to_string().contains("synthetic-agent-result"));
                            assert!(sent.to_string().contains("call_agent_keep"));
                            match zen::wire_for(model) {
                                zen::ZenWire::Chat => {
                                    let messages=sent["messages"].as_array().unwrap();
                                    let call=messages.iter().find_map(|m| m.pointer("/tool_calls/0/function/name")).unwrap();
                                    assert_eq!(call,alias);
                                    let result=messages.iter().find(|m| m["role"]=="tool").unwrap();
                                    assert_eq!(result["tool_call_id"],"call_agent_keep");
                                }
                                zen::ZenWire::Responses => {
                                    let call=sent["input"].as_array().unwrap().iter().find(|item| item["type"]=="function_call").unwrap();
                                    assert_eq!(call["name"],alias);
                                }
                                zen::ZenWire::Messages => {
                                    let call=sent["messages"].as_array().unwrap().iter().flat_map(|m| m["content"].as_array().into_iter().flatten()).find(|part| part["type"]=="tool_use").unwrap();
                                    assert_eq!(call["name"],alias);
                                }
                            }
                        }
                        let wire=zen::wire_for(model);
                        let payload=match wire {
                            zen::ZenWire::Chat => json!({"id":"chat_agent","model":model,"choices":[{"index":0,"message":if turn==0 {json!({"role":"assistant","content":null,"tool_calls":[{"index":0,"id":"call_agent_keep","type":"function","function":{"name":alias,"arguments":"{\"name\":\"collaboration__spawn_agent\"}"}}]})}else{json!({"role":"assistant","content":"ZEN_MULTIAGENT_OK"})},"finish_reason":if turn==0 {"tool_calls"} else {"stop"}}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}),
                            zen::ZenWire::Responses => json!({"id":"resp_agent","object":"response","model":model,"status":"completed","output":if turn==0 {json!([{"id":"fc_agent","type":"function_call","status":"completed","call_id":"call_agent_keep","name":alias,"arguments":"{\"name\":\"collaboration__spawn_agent\"}"}])}else{json!([{"id":"msg_agent","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"ZEN_MULTIAGENT_OK","annotations":[]}]}])},"usage":{"input_tokens":2,"output_tokens":1,"total_tokens":3}}),
                            zen::ZenWire::Messages => json!({"id":"msg_agent","type":"message","role":"assistant","model":model,"content":if turn==0 {json!([{"type":"tool_use","id":"call_agent_keep","name":alias,"input":{"name":"collaboration__spawn_agent"}}])}else{json!([{"type":"text","text":"ZEN_MULTIAGENT_OK"}])},"stop_reason":if turn==0 {"tool_use"}else{"end_turn"},"usage":{"input_tokens":2,"output_tokens":1}}),
                        };
                        zen_fixture_sse(payload,wire)
                    }
                }));
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let origin = format!("http://{}", listener.local_addr().unwrap());
                let server =
                    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
                let spawn = if namespaced {
                    "spawn_agent"
                } else {
                    "collaboration__spawn_agent"
                };
                let wait = if namespaced {
                    "wait_agent"
                } else {
                    "collaboration__wait_agent"
                };
                let declarations = json!([
                    {"type":"function","name":spawn,"description":"Start the synthetic client agent","parameters":{"type":"object","properties":{"name":{"type":"string","description":"collaboration__spawn_agent"}},"required":["name"]}},
                    {"type":"function","name":wait,"parameters":{"type":"object","properties":{}}}
                ]);
                let tools = if namespaced {
                    json!([{"type":"namespace","name":"collaboration","tools":declarations}])
                } else {
                    declarations
                };
                let mut request = json!({"model":model,"stream":stream,"input":[{"role":"user","content":"Use the declared synthetic agent tool."}],"tools":tools,"tool_choice":"auto"});
                for turn in 0..2 {
                    let mut options = zen_test_options(&state, request.clone()).await;
                    options.route = ProxyRoute::CodexResponses;
                    options.request_context.request_id = Some(format!("zen-agent-{turn}"));
                    zen::store_catalog(vec![model.into()], current_time_ms() as i64);
                    let response = forward_opencode_zen_at(options, &origin).await.unwrap();
                    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let text = String::from_utf8(bytes.to_vec()).unwrap();
                    assert!(!text.contains("zen_fn_"), "wire alias leaked: {text}");
                    let document: Value = if stream {
                        text.lines()
                            .filter_map(|line| line.strip_prefix("data: "))
                            .filter_map(|data| serde_json::from_str::<Value>(data).ok())
                            .find(|event| event["type"] == "response.completed")
                            .unwrap()["response"]
                            .clone()
                    } else {
                        serde_json::from_str(&text).unwrap()
                    };
                    if turn == 0 {
                        let call = document["output"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|item| item["type"] == "function_call")
                            .unwrap();
                        assert_eq!(call["name"], spawn);
                        assert_eq!(call["call_id"], "call_agent_keep");
                        if namespaced {
                            assert_eq!(call["namespace"], "collaboration");
                        }
                        assert_eq!(
                            serde_json::from_str::<Value>(call["arguments"].as_str().unwrap())
                                .unwrap(),
                            json!({"name":"collaboration__spawn_agent"})
                        );
                        let mut history = call.clone();
                        history.as_object_mut().unwrap().remove("id");
                        request["input"].as_array_mut().unwrap().extend([history,json!({"type":"function_call_output","call_id":"call_agent_keep","output":"synthetic-agent-result"})]);
                    } else {
                        assert!(text.contains("ZEN_MULTIAGENT_OK"));
                    }
                }
                assert_eq!(calls.load(Ordering::SeqCst), 2);
                server.abort();
            }
        }
    }
}

#[tokio::test]
async fn zen_messages_context_length_and_pause_match_client_ledger_and_timing() {
    use super::super::opencode_zen as zen;
    let _lock = zen::CATALOG_TEST_LOCK.lock().await;
    let model = "union-alpha";
    for reason in [
        "end_turn",
        "max_tokens",
        "model_context_window_exceeded",
        "pause_turn",
    ] {
        for stream in [true, false] {
            let label = format!("zen-{reason}-{stream}");
            let state = forwarder_test_state(&label);
            let calls = Arc::new(AtomicUsize::new(0));
            let counter = calls.clone();
            let router=axum::Router::new().fallback(axum::routing::post(move |axum::Json(sent):axum::Json<Value>|{
                counter.fetch_add(1,Ordering::SeqCst);
                assert_eq!(sent["model"],model);
                async move {
                    let payload=json!({"id":"msg_fixture","type":"message","model":model,"role":"assistant","content":[{"type":"text","text":"prefix-r9"}],"stop_reason":reason,"usage":{"input_tokens":7,"output_tokens":3}});
                    if sent["stream"]==true {zen_fixture_sse(payload,zen::ZenWire::Messages)}else{axum::Json(payload).into_response()}
                }
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let mut request: Value = serde_json::from_str(zen::CODEX_CLI_FIXTURE).unwrap();
            request["stream"] = json!(stream);
            let mut options = zen_test_options(&state, request).await;
            options.route = ProxyRoute::CodexResponses;
            Arc::make_mut(&mut options.execution.plan).model_policy =
                crate::domain::providers::runtime::RuntimeModelPolicy::Single {
                    upstream_model: model.into(),
                };
            zen::store_catalog(vec![model.into()], current_time_ms() as i64);
            let timing = options.timing.clone();
            timing.begin_for_provider(ProviderType::OpenCodeZen, "responses", Instant::now());
            let response = Box::pin(forward_opencode_zen_at(options, &origin))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = collect_response_body(timing.response(response)).await;
            let value = if stream {
                let events = r8_sse_payloads(&bytes);
                events
                    .iter()
                    .rev()
                    .find_map(|event| event.get("response"))
                    .unwrap()
                    .clone()
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            let status = if reason == "end_turn" {
                "completed"
            } else {
                "incomplete"
            };
            assert_eq!(value["status"], status, "{label}");
            if reason == "pause_turn" {
                assert!(value["incomplete_details"].is_null());
            }
            if matches!(reason, "max_tokens" | "model_context_window_exceeded") {
                assert_eq!(value["incomplete_details"]["reason"], "max_output_tokens");
            }
            let usage = state.usage_snapshot().await;
            assert_eq!(usage.logs.len(), 1, "{label}");
            assert_eq!(
                usage.logs[0].stream_status.as_deref(),
                Some(status),
                "{label}"
            );
            assert_eq!(
                (usage.logs[0].input_tokens, usage.logs[0].output_tokens),
                (Some(7), Some(3)),
                "{label}"
            );
            let snapshot = timing.get().unwrap().request().snapshot();
            assert_eq!(
                snapshot["result"],
                if reason == "end_turn" {
                    "complete"
                } else {
                    "incomplete"
                },
                "{label} {snapshot}"
            );

            assert_eq!(
                calls.load(Ordering::SeqCst),
                1,
                "{label} after draining the client"
            );
            server.abort();
        }
    }
}
