#[derive(Clone)]
struct CopilotNativeProbe {
    endpoint: crate::domain::accounts::copilot::CopilotEndpoint,
    stream: bool,
    reject_first: bool,
    revoke_on_refresh: bool,
    reject_first_model: bool,
    capabilities: Arc<StdMutex<Value>>,
    billing: Arc<StdMutex<Value>>,
    usage: Arc<StdMutex<Value>>,
    usage_requests: Arc<AtomicUsize>,
    stream_fault: Arc<std::sync::Mutex<Option<&'static str>>>,
    stream_dropped: Arc<std::sync::atomic::AtomicBool>,
    model_requests: Arc<std::sync::atomic::AtomicUsize>,
    token_requests: Arc<std::sync::atomic::AtomicUsize>,
    requests: Arc<std::sync::atomic::AtomicUsize>,
    observations: Arc<std::sync::Mutex<Vec<(String, HeaderMap, Value)>>>,
}

fn copilot_native_response(endpoint: crate::domain::accounts::copilot::CopilotEndpoint) -> Value {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    match endpoint {
        CopilotEndpoint::Messages => json!({
            "id":"msg_native", "type":"message", "role":"assistant", "model":"opaque-model",
            "content":[{"type":"thinking","thinking":"thought","signature":"opaque-signature"},
                {"type":"text","text":"answer"},{"type":"tool_use","id":"call_native","name":"Read","input":{"path":"a"}}], "stop_reason":"tool_use", "stop_sequence":null,
            "usage":{"input_tokens":4,"output_tokens":2}
        }),
        CopilotEndpoint::Responses => json!({
            "id":"resp_native", "object":"response", "status":"completed", "model":"opaque-model",
            "output":[{"id":"rs_native","type":"reasoning","summary":[],"encrypted_content":"opaque-encrypted"},
                {"id":"msg_native","type":"message","role":"assistant","status":"completed",
                    "content":[{"type":"output_text","text":"answer","annotations":[]}]},
                {"type":"function_call","id":"fc_native","call_id":"call_native","name":"Read","arguments":"{\"path\":\"a\"}","status":"completed"}],
            "usage":{"input_tokens":4,"output_tokens":2,"total_tokens":6}
        }),
        CopilotEndpoint::Chat => {
            json!({"id":"chat_native","object":"chat.completion","model":"opaque-model",
            "choices":[{"index":0,"message":{"role":"assistant","content":"answer"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":4,"completion_tokens":2,"total_tokens":6}})
        }
    }
}

async fn spawn_copilot_native_upstream(
    endpoint: crate::domain::accounts::copilot::CopilotEndpoint,
    stream: bool,
    reject_first: bool,
    revoke_on_refresh: bool,
    reject_first_model: bool,
) -> (
    std::net::SocketAddr,
    CopilotNativeProbe,
    tokio::task::JoinHandle<()>,
) {
    async fn models(
        axum::extract::State(probe): axum::extract::State<CopilotNativeProbe>,
    ) -> Response {
        let n = probe
            .model_requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if probe.reject_first_model && n == 0 {
            return Response::builder()
                .status(401)
                .body(Body::from("expired catalog token"))
                .unwrap();
        }
        let denied =
            probe.revoke_on_refresh && probe.requests.load(std::sync::atomic::Ordering::SeqCst) > 0;
        axum::Json(
            json!({"data":[{"id":"opaque-model", "policy":{"state":if denied {"disabled"} else {"enabled"}},
            "billing":probe.billing.lock().unwrap().clone(),"supported_endpoints":[probe.endpoint.path()], "capabilities":probe.capabilities.lock().unwrap().clone()},
            {"id":"warmup-alternate","policy":{"state":"enabled"},"supported_endpoints":[probe.endpoint.path()]}]}),
        ).into_response()
    }
    async fn inference(
        axum::extract::State(probe): axum::extract::State<CopilotNativeProbe>,
        axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
        headers: HeaderMap,
        body: Bytes,
    ) -> Response {
        let n = probe
            .requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        probe.observations.lock().unwrap().push((
            uri.path().into(),
            headers,
            serde_json::from_slice(&body).unwrap(),
        ));
        if n == 0 && probe.reject_first {
            return Response::builder()
                .status(401)
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"error":{"message":"expired token"}}"#))
                .unwrap();
        }
        let output = copilot_native_response(probe.endpoint);
        if !probe.stream {
            return Response::builder()
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(output.to_string()))
                .unwrap();
        }
        use crate::domain::accounts::copilot::CopilotEndpoint;
        let mut frames: Vec<(&str, Value)> = match probe.endpoint {
            CopilotEndpoint::Responses => vec![
                (
                    "response.output_text.delta",
                    json!({"type":"response.output_text.delta","output_index":1,"content_index":0,"delta":"answer"}),
                ),
                (
                    "response.output_item.added",
                    json!({"type":"response.output_item.added","output_index":2,"item":{"id":"fc_native","type":"function_call","call_id":"call_native","name":"Read","arguments":"","status":"in_progress"}}),
                ),
                (
                    "response.function_call_arguments.delta",
                    json!({"type":"response.function_call_arguments.delta","item_id":"fc_native","output_index":2,"delta":"{\"path\":\"a\"}"}),
                ),
                (
                    "response.function_call_arguments.done",
                    json!({"type":"response.function_call_arguments.done","item_id":"fc_native","output_index":2,"arguments":"{\"path\":\"a\"}"}),
                ),
                (
                    "response.output_item.done",
                    json!({"type":"response.output_item.done","output_index":2,"item":output["output"][2]}),
                ),
                (
                    "response.completed",
                    json!({"type":"response.completed","response":output}),
                ),
            ],
            CopilotEndpoint::Messages => vec![
                (
                    "message_start",
                    json!({"type":"message_start","message":{"id":"msg_native","type":"message","role":"assistant","model":"opaque-model","content":[],"usage":{"input_tokens":4,"output_tokens":0}}}),
                ),
                (
                    "content_block_start",
                    json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
                ),
                (
                    "content_block_delta",
                    json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"thought"}}),
                ),
                (
                    "content_block_delta",
                    json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"opaque-signature"}}),
                ),
                (
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":0}),
                ),
                (
                    "content_block_start",
                    json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}),
                ),
                (
                    "content_block_delta",
                    json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"answer"}}),
                ),
                (
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":1}),
                ),
                (
                    "content_block_start",
                    json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"call_native","name":"Read","input":{}}}),
                ),
                (
                    "content_block_delta",
                    json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a\"}"}}),
                ),
                (
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":2}),
                ),
                (
                    "message_delta",
                    json!({"type":"message_delta","delta":{"stop_reason":"tool_use","stop_sequence":null},"usage":{"output_tokens":2}}),
                ),
                ("message_stop", json!({"type":"message_stop"})),
            ],
            CopilotEndpoint::Chat => {
                let content = json!({"id":"chat_native","model":"opaque-model","choices":[{"index":0,"delta":{"content":"answer"}}]});
                let finish = json!({"id":"chat_native","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":4,"completion_tokens":2,"total_tokens":6}});
                return (
                    [(CONTENT_TYPE, "text/event-stream")],
                    format!("data: {content}\n\ndata: {finish}\n\ndata: [DONE]\n\n"),
                )
                    .into_response();
            }
        };
        let fault = *probe.stream_fault.lock().unwrap();
        match fault {
            Some("changing_ids") if n == 0 => {
                frames.clear();
                let mut terminal = output.clone();
                let mut items = Vec::new();
                for (index, (kind, delta)) in [
                    ("message", "response.output_text.delta"),
                    ("reasoning", "response.reasoning_summary_text.delta"),
                    ("web_search_call", "response.web_search_call.searching"),
                    ("function_call", "response.function_call_arguments.delta"),
                    ("function_call", "response.function_call_arguments.delta"),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut item = json!({"type":kind,"id":format!("start-{index}")});
                    if kind == "function_call" {
                        item["call_id"] = json!(format!("tool-{index}"));
                        item["name"] = json!("lookup");
                        item["arguments"] = json!("{}");
                    }
                    frames.push(("response.output_item.added", json!({"type":"response.output_item.added","output_index":index,"item":item})));
                    items.push((item, delta));
                }
                terminal["output"] = json!([]);
                for (index, (mut item, delta)) in items.into_iter().enumerate().rev() {
                    frames.push((delta,json!({"type":delta,"item_id":"changed-delta","output_index":index,"delta":"x"})));
                    item["id"] = json!("changed-done");
                    frames.push(("response.output_item.done",json!({"type":"response.output_item.done","output_index":index,"item":item})));
                    item["id"] = json!("changed-final");
                    terminal["output"].as_array_mut().unwrap().insert(0, item);
                }
                frames.push((
                    "response.completed",
                    json!({"type":"response.completed","response":terminal}),
                ));
            }
            Some("truncated" | "pending") => {
                frames.retain(|(event, _)| {
                    !matches!(
                        *event,
                        "message_delta" | "message_stop" | "response.completed"
                    )
                });
            }
            Some("error") => {
                frames.truncate(1);
                frames.push(("error", json!({"type":"error","error":{"type":"api_error","message":"synthetic native failure"}})));
            }
            _ => {}
        }
        let chunks = async_stream::stream! {
            struct Dropped(Arc<std::sync::atomic::AtomicBool>);
            impl Drop for Dropped {
                fn drop(&mut self) {
                    self.0.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            let _guard = Dropped(probe.stream_dropped);
            for (event, data) in frames {
                yield Ok::<_, std::convert::Infallible>(Bytes::from(format!(
                    "event: {event}\ndata: {data}\n\n"
                )));
            }
            if fault == Some("pending") {
                std::future::pending::<()>().await;
            }
        };
        Response::builder()
            .header(CONTENT_TYPE, "text/event-stream")
            .body(Body::from_stream(chunks))
            .unwrap()
    }
    let probe = CopilotNativeProbe {
        endpoint,
        stream,
        reject_first,
        revoke_on_refresh,
        reject_first_model,
        capabilities: Default::default(),
        billing: Default::default(),
        usage: Default::default(),
        usage_requests: Default::default(),
        stream_fault: Default::default(),
        stream_dropped: Default::default(),
        model_requests: Default::default(),
        token_requests: Default::default(),
        requests: Default::default(),
        observations: Default::default(),
    };
    let app = axum::Router::new()
        .route("/models", axum::routing::get(models))
        .route(
            "/usage",
            axum::routing::get(
                |axum::extract::State(probe): axum::extract::State<CopilotNativeProbe>| async move {
                    probe.usage_requests.fetch_add(1, Ordering::SeqCst);
                    axum::Json(probe.usage.lock().unwrap().clone())
                },
            ),
        )
        .route(endpoint.path(), axum::routing::post(inference))
        .route(
            "/token",
            axum::routing::get(
                |axum::extract::State(probe): axum::extract::State<CopilotNativeProbe>| async move {
                    probe
                        .token_requests
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    axum::Json(json!({
                        "token":"copilot-refreshed-sub-token","expires_at":i64::MAX/2,
                        "endpoints":{"api":"https://api.githubcopilot.com"}
                    }))
                },
            ),
        )
        .with_state(probe.clone());
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (addr, probe, server)
}

#[tokio::test]
async fn copilot_native_stream_errors_and_truncation_never_become_success_or_replay() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for (endpoint, app, route) in [
        (
            CopilotEndpoint::Messages,
            AppKind::Claude,
            ProxyRoute::ClaudeMessages,
        ),
        (
            CopilotEndpoint::Responses,
            AppKind::Codex,
            ProxyRoute::CodexResponses,
        ),
    ] {
        for fault in ["truncated", "error"] {
            let (addr, probe, server) =
                spawn_copilot_native_upstream(endpoint, true, false, false, false).await;
            *probe.stream_fault.lock().unwrap() = Some(fault);
            let state = forwarder_test_state(&format!("copilot-native-{endpoint:?}-{fault}"));
            let (id, _) = install_copilot_test_provider(
                &state,
                "copilot-native-fault",
                app,
                format!("http://{addr}"),
                format!("http://{addr}/token"),
            )
            .await;
            let input = if endpoint == CopilotEndpoint::Messages {
                json!({"model":"opaque-model","stream":true,"max_tokens":64,"messages":[{"role":"user","content":"hello"}]})
            } else {
                json!({"model":"opaque-model","stream":true,"input":"hello"})
            };
            let result = forward_for_test_surface(
                state.clone(),
                route,
                id,
                None,
                HeaderMap::new(),
                Bytes::from(serde_json::to_vec(&input).unwrap()),
            )
            .await;
            match result {
                Err(error) => assert!(error.status.is_server_error(), "{error:?}"),
                Ok(response) => {
                    let status = response.status();
                    let body = collect_response_body(response).await;
                    let text = String::from_utf8_lossy(&body);
                    assert!(
                        !text.contains("event: response.completed"),
                        "failed stream became successful: {endpoint:?} {fault}: {text}"
                    );
                    assert!(
                        status.is_server_error()
                            || text.contains("error")
                            || text.contains("response.failed"),
                        "failure was not exposed: {endpoint:?} {fault}: {status}: {text}"
                    );
                }
            }
            assert!(state
                .usage_snapshot()
                .await
                .logs
                .iter()
                .all(|log| log.stream_status.as_deref() != Some("completed")));
            assert_eq!(probe.requests.load(std::sync::atomic::Ordering::SeqCst), 1);
            assert_eq!(
                probe
                    .token_requests
                    .load(std::sync::atomic::Ordering::SeqCst),
                0
            );
            server.abort();
        }
    }
}

#[tokio::test]
async fn copilot_native_downstream_cancellation_releases_the_original_upstream() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for (endpoint, app, route) in [
        (
            CopilotEndpoint::Messages,
            AppKind::Claude,
            ProxyRoute::ClaudeMessages,
        ),
        (
            CopilotEndpoint::Responses,
            AppKind::Codex,
            ProxyRoute::CodexResponses,
        ),
    ] {
        let (addr, probe, server) =
            spawn_copilot_native_upstream(endpoint, true, false, false, false).await;
        *probe.stream_fault.lock().unwrap() = Some("pending");
        let state = forwarder_test_state(&format!("copilot-native-cancel-{endpoint:?}"));
        let (id, _) = install_copilot_test_provider(
            &state,
            "copilot-native-cancel",
            app,
            format!("http://{addr}"),
            format!("http://{addr}/token"),
        )
        .await;
        let input = if endpoint == CopilotEndpoint::Messages {
            json!({"model":"opaque-model","stream":true,"max_tokens":64,"messages":[{"role":"user","content":"hello"}]})
        } else {
            json!({"model":"opaque-model","stream":true,"input":"hello"})
        };
        let response = forward_for_test_surface(
            state.clone(),
            route,
            id,
            None,
            HeaderMap::new(),
            Bytes::from(serde_json::to_vec(&input).unwrap()),
        )
        .await
        .unwrap();
        let mut body = response.into_body().into_data_stream();
        assert!(tokio::time::timeout(Duration::from_secs(2), body.next())
            .await
            .unwrap()
            .unwrap()
            .is_ok());
        drop(body);
        tokio::time::timeout(Duration::from_secs(2), async {
            while !probe
                .stream_dropped
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("downstream cancellation must drop the same native upstream");
        assert_eq!(probe.requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            probe
                .token_requests
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        assert!(state
            .usage_snapshot()
            .await
            .logs
            .iter()
            .all(|log| log.stream_status.as_deref() != Some("completed")));
        server.abort();
    }
}

#[tokio::test]
async fn copilot_native_endpoints_preserve_messages_and_responses_without_chat_intermediate() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for (endpoint, app, route) in [
        (
            CopilotEndpoint::Messages,
            AppKind::Claude,
            ProxyRoute::ClaudeMessages,
        ),
        (
            CopilotEndpoint::Responses,
            AppKind::Codex,
            ProxyRoute::CodexResponses,
        ),
    ] {
        for stream in [false, true] {
            let (addr, probe, server) =
                spawn_copilot_native_upstream(endpoint, stream, false, false, false).await;
            let state = forwarder_test_state(&format!("copilot-native-{endpoint:?}-{stream}"));
            let (id, _) = install_copilot_test_provider(
                &state,
                "copilot-native",
                app,
                format!("http://{addr}"),
                format!("http://{addr}/token"),
            )
            .await;
            let input = match endpoint {
                CopilotEndpoint::Messages => {
                    json!({"model":"opaque-model","max_tokens":64,"stream":stream,
                    "messages":[{"role":"assistant","content":[{"type":"thinking","thinking":"previous","signature":"original-signature"},
                        {"type":"text","text":"previous answer"},{"type":"tool_use","id":"call_previous","name":"Read","input":{"path":"before"}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_previous","content":"previous result"},{"type":"text","text":"continue"}]}],
                    "tools":[{"name":"Read","input_schema":{"type":"object","properties":{"path":{"type":"string"}}}}]})
                }
                _ => {
                    json!({"model":"opaque-model","stream":stream,"previous_response_id":"resp_previous",
                    "input":[{"type":"reasoning","id":"rs_previous","encrypted_content":"original-encrypted","summary":[]},
                        {"type":"function_call","call_id":"call_previous","name":"Read","arguments":"{}"},
                        {"type":"function_call_output","call_id":"call_previous","output":"previous result"},
                        {"role":"user","content":"continue"}],
                    "tools":[{"type":"function","name":"Read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}]})
                }
            };
            let mut headers = HeaderMap::new();
            headers.insert(
                "anthropic-beta",
                HeaderValue::from_static("context-1m-2025-08-07"),
            );
            let response = forward_for_test_surface(
                state,
                route,
                id,
                None,
                headers,
                Bytes::from(serde_json::to_vec(&input).unwrap()),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = collect_response_body(response).await;
            if stream {
                let text = String::from_utf8(bytes.to_vec()).unwrap();
                assert!(text.contains("answer"));
                assert!(text.contains("call_native"));
                assert!(text.contains(if endpoint == CopilotEndpoint::Messages {
                    "opaque-signature"
                } else {
                    "opaque-encrypted"
                }));
                assert!(text.contains(if endpoint == CopilotEndpoint::Messages {
                    "message_stop"
                } else {
                    "response.completed"
                }));
            } else {
                let output: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(output, copilot_native_response(endpoint));
            }
            let observations = probe.observations.lock().unwrap();
            assert_eq!(observations.len(), 1);
            let (path, headers, body) = &observations[0];
            assert_eq!(path, endpoint.path());
            assert_eq!(headers["authorization"], "Bearer copilot-initial-sub-token");
            assert!(!format!("{headers:?}").contains("github-oauth-long-lived-secret"));
            if endpoint == CopilotEndpoint::Messages {
                assert_eq!(headers["anthropic-version"], "2023-06-01");
            }
            // Native opaque state must survive, including continuation tokens.
            // Stream usage options may be added, so compare the authoritative fields.
            assert_eq!(body["model"], input["model"]);
            assert_eq!(body["tools"], input["tools"]);
            if endpoint == CopilotEndpoint::Messages {
                assert_eq!(body["messages"], input["messages"]);
            } else {
                assert_eq!(body["input"], input["input"]);
                assert_eq!(body["previous_response_id"], input["previous_response_id"]);
            }
            server.abort();
        }
    }
}

#[tokio::test]
async fn copilot_native_refresh_rechecks_catalog_without_endpoint_trial_or_revoked_replay() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for revoked in [false, true] {
        let (addr, probe, server) =
            spawn_copilot_native_upstream(CopilotEndpoint::Responses, false, true, revoked, false)
                .await;
        let state = forwarder_test_state(&format!("copilot-native-refresh-{revoked}"));
        let (id, _) = install_copilot_test_provider(
            &state,
            "copilot-native-refresh",
            AppKind::Codex,
            format!("http://{addr}"),
            format!("http://{addr}/token"),
        )
        .await;
        let result = forward_for_test_surface(
            state,
            ProxyRoute::CodexResponses,
            id,
            None,
            HeaderMap::new(),
            Bytes::from_static(br#"{"model":"opaque-model","input":"hello","stream":false}"#),
        )
        .await;
        if revoked {
            assert!(result.is_err());
        } else {
            let response = result.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            collect_response_body(response).await;
        }
        let observations = probe.observations.lock().unwrap();
        assert_eq!(observations.len(), if revoked { 1 } else { 2 });
        assert!(observations.iter().all(|(path, _, _)| path == "/responses"));
        if !revoked {
            assert_eq!(
                observations[1].1["authorization"],
                "Bearer copilot-refreshed-sub-token"
            );
        }
        server.abort();
    }
}

#[tokio::test]
async fn copilot_discovery_and_inference_share_one_authentication_recovery_budget() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    let (addr, probe, server) =
        spawn_copilot_native_upstream(CopilotEndpoint::Responses, false, true, false, true).await;
    let state = forwarder_test_state("copilot-shared-auth-budget");
    let (id, _) = install_copilot_test_provider(
        &state,
        "copilot-shared-auth-budget",
        AppKind::Codex,
        format!("http://{addr}"),
        format!("http://{addr}/token"),
    )
    .await;
    let response = forward_for_test_surface(
        state,
        ProxyRoute::CodexResponses,
        id,
        None,
        HeaderMap::new(),
        Bytes::from_static(br#"{"model":"opaque-model","input":"hello","stream":false}"#),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    collect_response_body(response).await;
    assert_eq!(
        probe
            .token_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert_eq!(
        probe
            .model_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        2
    );
    assert_eq!(probe.requests.load(std::sync::atomic::Ordering::SeqCst), 1);
    server.abort();
}

#[tokio::test]
async fn copilot_native_endpoints_bridge_all_declared_downstream_routes_and_tool_lifecycles() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for endpoint in [CopilotEndpoint::Messages, CopilotEndpoint::Responses] {
        for (app, route) in [
            (AppKind::Claude, ProxyRoute::ClaudeMessages),
            (AppKind::Codex, ProxyRoute::CodexResponses),
            (AppKind::Codex, ProxyRoute::CodexChatCompletions),
        ] {
            for stream in [false, true] {
                let (addr, probe, server) =
                    spawn_copilot_native_upstream(endpoint, stream, false, false, false).await;
                let state = forwarder_test_state(&format!(
                    "copilot-native-matrix-{endpoint:?}-{route:?}-{stream}"
                ));
                let (id, _) = install_copilot_test_provider(
                    &state,
                    "copilot-native-matrix",
                    app,
                    format!("http://{addr}"),
                    format!("http://{addr}/token"),
                )
                .await;
                let input = match route {
                    ProxyRoute::ClaudeMessages => {
                        json!({"model":"opaque-model","max_tokens":64,"stream":stream,
                        "messages":[{"role":"user","content":"read a"}],
                        "tools":[{"name":"Read","input_schema":{"type":"object","properties":{"path":{"type":"string"}}}}]})
                    }
                    ProxyRoute::CodexResponses => {
                        json!({"model":"opaque-model","stream":stream,"input":"read a",
                        "tools":[{"type":"function","name":"Read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}]})
                    }
                    ProxyRoute::CodexChatCompletions => {
                        json!({"model":"opaque-model","stream":stream,"messages":[{"role":"user","content":"read a"}],
                        "tools":[{"type":"function","function":{"name":"Read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}}]})
                    }
                    _ => json!({"contents":[{"role":"user","parts":[{"text":"read a"}]}],
                        "tools":[{"functionDeclarations":[{"name":"Read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}]}]}),
                };
                let path = (route == ProxyRoute::Gemini).then(|| {
                    format!(
                        "models/opaque-model:{}",
                        if stream {
                            "streamGenerateContent"
                        } else {
                            "generateContent"
                        }
                    )
                });
                let (response, timing) = r5_timing_forward(
                    state,
                    route,
                    id,
                    path,
                    HeaderMap::new(),
                    Bytes::from(serde_json::to_vec(&input).unwrap()),
                )
                .await;
                assert_eq!(
                    response.status(),
                    StatusCode::OK,
                    "{endpoint:?} {route:?} stream={stream}"
                );
                let bytes = collect_response_body(response).await;
                let text = String::from_utf8(bytes.to_vec()).unwrap();
                assert!(
                    text.contains("Read"),
                    "missing native tool: {endpoint:?} {route:?} stream={stream}: {text}"
                );
                assert!(
                    !text.contains("\"error\":"),
                    "unexpected stream error: {text}"
                );
                if !stream {
                    let v: Value = serde_json::from_slice(&bytes).unwrap();
                    match route {
                        ProxyRoute::ClaudeMessages => assert_eq!(v["stop_reason"], "tool_use"),
                        ProxyRoute::CodexResponses => assert_eq!(v["status"], "completed"),
                        ProxyRoute::CodexChatCompletions => {
                            assert_eq!(v["choices"][0]["finish_reason"], "tool_calls")
                        }
                        _ => assert!(v["candidates"][0]["content"]["parts"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|p| p.get("functionCall").is_some())),
                    }
                }
                assert_eq!(probe.requests.load(std::sync::atomic::Ordering::SeqCst), 1);
                assert_eq!(probe.observations.lock().unwrap()[0].0, endpoint.path());
                drop(bytes);
                r5_timing_assert_delivery(&timing, "github_copilot", "complete").await;
                server.abort();
            }
        }
    }
}

#[tokio::test]
async fn copilot_catalog_limits_apply_to_each_final_protocol_before_generation() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for (endpoint, route) in [
        (CopilotEndpoint::Chat, ProxyRoute::CodexChatCompletions),
        (CopilotEndpoint::Responses, ProxyRoute::CodexResponses),
        (CopilotEndpoint::Messages, ProxyRoute::ClaudeMessages),
    ] {
        for (case, levels, effort, tool_support, request_tool, allowed) in [
            ("low", json!(["low"]), Some("low"), true, false, true),
            ("high", json!(["low"]), Some("high"), true, false, false),
            ("disabled", json!(false), Some("high"), true, false, false),
            ("omitted", json!(false), None, true, false, true),
            ("legacy", Value::Null, Some("high"), true, false, true),
            ("tools", Value::Null, None, true, true, true),
            ("no-tools", Value::Null, None, false, true, false),
        ] {
            let label = format!("copilot-final-{endpoint:?}-{case}");
            let mut descriptor = json!({"id":"opaque-model","capabilities":{"type":"chat","supports":{"tool_calls":tool_support}},"supported_endpoints":[endpoint.path()],"policy":{"state":"enabled"}});
            if !levels.is_null() {
                descriptor["capabilities"]["supports"]["reasoning_effort"] = levels;
            }
            let seen = Arc::new(StdMutex::new(Vec::<Value>::new()));
            let received = seen.clone();
            let router = axum::Router::new()
                .route(
                    "/models",
                    axum::routing::get(move || {
                        let descriptor = descriptor.clone();
                        async move { axum::Json(json!({"data":[descriptor]})) }
                    }),
                )
                .route(
                    endpoint.path(),
                    axum::routing::post(move |axum::Json(body): axum::Json<Value>| {
                        received.lock().unwrap().push(body);
                        async move { axum::Json(copilot_native_response(endpoint)) }
                    }),
                );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let state = forwarder_test_state(&label);
            let (id, _) = install_copilot_test_provider(
                &state,
                &label,
                route.app(),
                origin.clone(),
                format!("{origin}/token"),
            )
            .await;
            let (_, body) = r5_timing_input(route, "opaque-model", false);
            let mut input: Value = serde_json::from_slice(&body).unwrap();
            let ptr = match endpoint {
                CopilotEndpoint::Chat => {
                    if let Some(level) = effort {
                        input["reasoning_effort"] = json!(level);
                    }
                    "/reasoning_effort"
                }
                CopilotEndpoint::Responses => {
                    if let Some(level) = effort {
                        input["reasoning"] = json!({"effort":level});
                    }
                    "/reasoning/effort"
                }
                CopilotEndpoint::Messages => {
                    if let Some(level) = effort {
                        input["output_config"] = json!({"effort":level});
                    }
                    "/output_config/effort"
                }
            };
            if request_tool {
                input["tools"] = match endpoint {
                    CopilotEndpoint::Chat => {
                        json!([{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}])
                    }
                    CopilotEndpoint::Responses => {
                        json!([{"type":"function","name":"lookup","parameters":{"type":"object"}}])
                    }
                    CopilotEndpoint::Messages => {
                        json!([{"name":"lookup","input_schema":{"type":"object"}}])
                    }
                };
            }
            let result = Box::pin(forward_for_test_surface(
                state,
                route,
                id,
                None,
                HeaderMap::new(),
                Bytes::from(input.to_string()),
            ))
            .await;
            if allowed {
                let response = result.unwrap();
                assert_eq!(response.status(), StatusCode::OK, "{label}");
                collect_response_body(response).await;
                let bodies = seen.lock().unwrap();
                assert_eq!(bodies.len(), 1, "{label}");
                assert_eq!(
                    bodies[0].pointer(ptr).and_then(Value::as_str),
                    effort,
                    "{label}"
                );
                if request_tool {
                    assert_eq!(bodies[0]["tools"].as_array().unwrap().len(), 1);
                }
            } else {
                let error = result.unwrap_err();
                assert_eq!(
                    error.error_code(),
                    "tokenswitch_protocol_incompatible",
                    "{label} {error:?}"
                );
                assert!(error
                    .client_message()
                    .contains(if request_tool { "tools" } else { ptr }));
                assert!(seen.lock().unwrap().is_empty(), "{label}");
            }
            server.abort();
        }
    }
}

async fn copilot_send_with_catalog(
    name: &str,
    endpoint: crate::domain::accounts::copilot::CopilotEndpoint,
    route: ProxyRoute,
    capabilities: Value,
    body: Value,
    stream: bool,
) -> (Result<(), ProxyError>, Vec<Value>) {
    let (address, probe, server) =
        spawn_copilot_native_upstream(endpoint, stream, false, false, false).await;
    *probe.capabilities.lock().unwrap() = capabilities;
    let state = forwarder_test_state(name);
    let (id, _) = install_copilot_test_provider(
        &state,
        name,
        route.app(),
        format!("http://{address}"),
        format!("http://{address}/token"),
    )
    .await;
    let (path, _) = r5_timing_input(route, "opaque-model", stream);
    let result = Box::pin(forward_for_test_surface(
        state,
        route,
        id,
        path,
        HeaderMap::new(),
        Bytes::from(body.to_string()),
    ))
    .await;
    let outcome = match result {
        Ok(response) => {
            assert_eq!(response.status(), StatusCode::OK, "{name}");
            collect_response_body(response).await;
            Ok(())
        }
        Err(error) => Err(error),
    };
    let requests = probe
        .observations
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, body)| body.clone())
        .collect();
    server.abort();
    (outcome, requests)
}

#[tokio::test]
async fn copilot_vision_checks_input_parts_and_tool_receipts_on_the_selected_endpoint() {
    use crate::domain::accounts::copilot::CopilotEndpoint::*;
    let data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9U1Ne+AAAAAASUVORK5CYII=";
    for (endpoint, route) in [
        (Chat, ProxyRoute::CodexChatCompletions),
        (Responses, ProxyRoute::CodexResponses),
        (Messages, ProxyRoute::ClaudeMessages),
    ] {
        let image = match endpoint {
            Chat => {
                json!({"type":"image_url","image_url":{"url":format!("data:image/png;base64,{data}")}})
            }
            Responses => {
                json!({"type":"input_image","image_url":format!("data:image/png;base64,{data}")})
            }
            Messages => {
                json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":data}})
            }
        };
        for (case, vision, tool, has_image) in [
            ("denied", Some(false), false, true),
            ("allowed", Some(true), false, true),
            ("unknown", None, false, true),
            ("text", Some(false), false, false),
            ("tool-denied", Some(false), true, true),
            ("tool-allowed", Some(true), true, true),
        ] {
            let label = format!("copilot-vision-{endpoint:?}-{case}");
            let mut capabilities = json!({"type":"chat"});
            if let Some(vision) = vision {
                capabilities["supports"] = json!({"vision":vision});
            }
            let text = json!({"type":if endpoint==Responses {"input_text"} else {"text"},"text":"image and image_url are field names"});
            let part = if has_image { &image } else { &text };
            let (array, pointer) = match (endpoint, tool) {
                (Responses, true) => (
                    json!([{"type":"function_call","name":"lookup","call_id":"call_1","arguments":"{}"},
                    {"type":"function_call_output","call_id":"call_1","output":[part]}]),
                    "/input/1/output/0",
                ),
                (Chat, true) => (
                    json!([{"role":"assistant","tool_calls":[{"id":"call_1","type":"function","function":{"name":"lookup","arguments":"{}"}}]},
                    {"role":"tool","tool_call_id":"call_1","content":[part]}]),
                    "/messages/1/content/0",
                ),
                (Messages, true) => (
                    json!([{"role":"assistant","content":[{"type":"tool_use","id":"call_1","name":"lookup","input":{}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_1","content":[part]}]}]),
                    "/messages/1/content/0/content/0",
                ),
                (Responses, false) => (
                    json!([{"role":"user","content":[part]}]),
                    "/input/0/content/0",
                ),
                (_, false) => (
                    json!([{"role":"user","content":[part]}]),
                    "/messages/0/content/0",
                ),
            };
            let mut body = json!({"model":"opaque-model","stream":false});
            body[if endpoint == Responses {
                "input"
            } else {
                "messages"
            }] = array;
            if endpoint == Messages {
                body["max_tokens"] = json!(8);
            }
            if !has_image {
                let schema = json!({"type":"object","properties":{"content":{"type":"array","examples":[[image.clone()]]}}});
                body["tools"] = match endpoint {
                    Messages => json!([{"name":"image","input_schema":schema}]),
                    Responses => json!([{"name":"image","type":"function","parameters":schema}]),
                    Chat => {
                        json!([{"type":"function","function":{"name":"image","parameters":schema}}])
                    }
                };
            }
            let (outcome, wire) =
                copilot_send_with_catalog(&label, endpoint, route, capabilities, body, false).await;
            if has_image && vision == Some(false) {
                let error = outcome.unwrap_err();
                assert_eq!(
                    error.error_code(),
                    "tokenswitch_protocol_incompatible",
                    "{label}: {error:?}"
                );
                assert!(
                    error.client_message().contains(pointer),
                    "{label}: {error:?}"
                );
                assert!(wire.is_empty(), "{label}");
            } else {
                outcome.unwrap();
                assert_eq!(wire.len(), 1, "{label}");
                assert_eq!(wire[0].pointer(pointer), Some(part), "{label}");
            }
        }
    }
}

#[tokio::test]
async fn copilot_messages_non_streaming_limit_applies_to_final_budget_and_bridge_default() {
    use crate::domain::accounts::copilot::CopilotEndpoint::Messages;
    for (route, budget, limit, stream, expected) in [
        (ProxyRoute::ClaudeMessages, Some(7), Some(8), false, Some(7)),
        (ProxyRoute::ClaudeMessages, Some(8), Some(8), false, Some(8)),
        (ProxyRoute::ClaudeMessages, Some(9), Some(8), false, None),
        (ProxyRoute::ClaudeMessages, Some(9), Some(8), true, Some(9)),
        (ProxyRoute::ClaudeMessages, Some(9), None, false, Some(9)),
        (ProxyRoute::CodexResponses, None, Some(8), false, Some(8)),
        (
            ProxyRoute::CodexChatCompletions,
            None,
            Some(8),
            false,
            Some(8),
        ),
        (ProxyRoute::CodexResponses, Some(9), Some(8), false, None),
    ] {
        let name = format!("copilot-budget-{route:?}-{budget:?}-{limit:?}-{stream}");
        let mut caps = json!({"type":"chat","limits":{"max_output_tokens":32}});
        if let Some(limit) = limit {
            caps["limits"]["max_non_streaming_output_tokens"] = json!(limit);
        }
        let (_, raw) = r5_timing_input(route, "opaque-model", stream);
        let mut input: Value = serde_json::from_slice(&raw).unwrap();
        if let Some(n) = budget {
            match route {
                ProxyRoute::Gemini => input["generationConfig"] = json!({"maxOutputTokens":n}),
                ProxyRoute::CodexResponses => input["max_output_tokens"] = json!(n),
                _ => input["max_tokens"] = json!(n),
            }
        }
        let (outcome, wire) =
            copilot_send_with_catalog(&name, Messages, route, caps, input, stream).await;
        if let Some(expected) = expected {
            outcome.unwrap();
            assert_eq!(wire.len(), 1, "{name}");
            assert_eq!(wire[0]["max_tokens"], expected, "{name}");
            assert_eq!(
                wire[0]["stream"].as_bool().unwrap_or(false),
                stream,
                "{name}"
            );
        } else {
            let error = outcome.unwrap_err();
            assert_eq!(error.error_code(), "tokenswitch_protocol_incompatible");
            assert!(
                error.client_message().contains("(non-streaming limit 8)"),
                "{name}: {error:?}"
            );
            assert!(wire.is_empty(), "{name}");
        }
    }
}

#[tokio::test]
async fn copilot_catalog_output_limits_cover_every_native_endpoint_and_budget_alias() {
    use crate::domain::accounts::copilot::CopilotEndpoint::*;
    for (endpoint, route, field) in [
        (Messages, ProxyRoute::ClaudeMessages, "max_tokens"),
        (Chat, ProxyRoute::CodexChatCompletions, "max_tokens"),
        (
            Chat,
            ProxyRoute::CodexChatCompletions,
            "max_completion_tokens",
        ),
        (Responses, ProxyRoute::CodexResponses, "max_output_tokens"),
    ] {
        for stream in [false, true] {
            for requested in [7, 8, 9] {
                let caps = json!({"type":"chat","limits":{"max_output_tokens":8}});
                let (_, raw) = r5_timing_input(route, "opaque-model", stream);
                let mut input: Value = serde_json::from_slice(&raw).unwrap();
                input[field] = json!(requested);
                let name = format!("copilot-cap-{endpoint:?}-{field}-{stream}-{requested}");
                let (out, wire) =
                    copilot_send_with_catalog(&name, endpoint, route, caps, input, stream).await;
                if requested > 8 {
                    assert_eq!(out.unwrap_err().status, StatusCode::BAD_REQUEST, "{name}");
                    assert!(wire.is_empty(), "{name}");
                } else {
                    out.unwrap();
                    assert_eq!(wire.len(), 1, "{name}");
                    assert_eq!(wire[0][field], requested, "{name}");
                }
            }
        }
    }
}

#[tokio::test]
async fn copilot_catalog_messages_bridge_bounds_only_defaults_and_checks_explicit_source() {
    use crate::domain::accounts::copilot::CopilotEndpoint::Messages;
    for (route, general, special, stream, explicit, expected) in [
        (ProxyRoute::CodexResponses, 8, 12, false, None, Some(8)),
        (ProxyRoute::CodexResponses, 12, 8, false, None, Some(8)),
        (ProxyRoute::CodexResponses, 12, 8, true, None, Some(12)),
        (
            ProxyRoute::CodexChatCompletions,
            8,
            12,
            false,
            Some(9),
            None,
        ),
        (
            ProxyRoute::CodexChatCompletions,
            12,
            8,
            true,
            Some(9),
            Some(9),
        ),
        (ProxyRoute::CodexResponses, 0, 0, false, None, Some(8192)),
    ] {
        let name = format!("copilot-bridge-{route:?}-{general}-{special}-{stream}");
        let caps = json!({"type":"chat","limits":{"max_output_tokens":general,"max_non_streaming_output_tokens":special}});
        let (_, raw) = r5_timing_input(route, "opaque-model", stream);
        let mut input: Value = serde_json::from_slice(&raw).unwrap();
        if route == ProxyRoute::CodexResponses && general == 8 && explicit.is_none() {
            input["max_output_tokens"] = Value::Null;
        }
        if let Some(requested) = explicit {
            match route {
                ProxyRoute::Gemini => {
                    input["generation_config"] = json!({"max_output_tokens":requested})
                }
                ProxyRoute::CodexChatCompletions => {
                    input["max_completion_tokens"] = json!(requested);
                    // Some converters favor this alias. Both supplied bounds must fit.
                    input["max_tokens"] = json!(7);
                }
                _ => unreachable!(),
            }
        }
        let (out, wire) =
            copilot_send_with_catalog(&name, Messages, route, caps, input, stream).await;
        if let Some(expected) = expected {
            out.unwrap();
            assert_eq!(wire.len(), 1, "{name}");
            assert_eq!(wire[0]["max_tokens"], expected, "{name}");
        } else {
            assert_eq!(out.unwrap_err().status, StatusCode::BAD_REQUEST, "{name}");
            assert!(wire.is_empty(), "{name}");
        }
    }
}

#[tokio::test]
async fn copilot_warmup_changes_only_recognized_probes_on_legacy_and_typed_profiles() {
    use crate::domain::accounts::copilot::CopilotEndpoint::Messages;
    let ephemeral = json!([{"type":"text","text":"Hi","cache_control":{"type":"ephemeral"}}]);
    for typed in [false, true] {
        for (name, content, budget, enabled, beta, single, expected) in [
            (
                "ordinary",
                json!("Please explain the result"),
                64,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "one-ordinary",
                json!("Please explain the result"),
                1,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "dot",
                json!("."),
                1,
                true,
                true,
                false,
                Some("warmup-alternate"),
            ),
            (
                "ephemeral",
                ephemeral.clone(),
                1,
                true,
                true,
                false,
                Some("warmup-alternate"),
            ),
            (
                "plain-hi",
                json!("Hi"),
                1,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "dot-budget",
                json!("."),
                64,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "no-beta",
                json!("."),
                1,
                true,
                false,
                false,
                Some("opaque-model"),
            ),
            (
                "disabled",
                json!("."),
                1,
                false,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "fixed",
                json!("."),
                1,
                true,
                true,
                true,
                Some("opaque-model"),
            ),
            (
                "tools",
                json!("."),
                1,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            (
                "history",
                ephemeral.clone(),
                1,
                true,
                true,
                false,
                Some("opaque-model"),
            ),
            ("unavailable", json!("."), 1, true, true, false, None),
        ] {
            let (address, probe, server) =
                spawn_copilot_native_upstream(Messages, false, false, false, false).await;
            let label = format!("copilot-probe-{typed}-{name}");
            let state = forwarder_test_state(&label);
            let (id, _) = install_copilot_test_provider(
                &state,
                &label,
                AppKind::Claude,
                format!("http://{address}"),
                format!("http://{address}/token"),
            )
            .await;
            let mut providers = state.providers_snapshot().await;
            let provider = &mut providers.providers[0];
            if typed {
                provider.resource.profile_id = Some(
                    crate::domain::providers::registry::ProfileId::parse("claude.github_copilot")
                        .unwrap(),
                );
                provider.resource.profile_schema_revision = Some(1);
                provider.provider.settings_config["modelMapping"] = json!({"mode":"passthrough"});
            }
            if single {
                provider.provider.settings_config["modelMapping"] =
                    json!({"mode":"single","upstreamModel":"opaque-model"});
            }
            provider.provider.settings_config["copilotOptimizer"] = json!({"warmupDowngrade":enabled, "warmupModel":if expected.is_none() {"unavailable-model"} else {"warmup-alternate"}});
            providers
                .rebuild_runtime_index(&state.accounts_snapshot().await)
                .unwrap();
            state.replace_provider_store_for_test(providers).await;
            let mut headers = HeaderMap::new();
            if beta {
                headers.insert("anthropic-beta", HeaderValue::from_static("fixture"));
            }
            let mut input = json!({"model":"opaque-model","max_tokens":budget,"messages":[{"role":"user","content":content}]});
            if name == "tools" {
                input["tools"] = json!([{"name":"read","input_schema":{"type":"object"}}]);
            }
            if name == "history" {
                input["messages"]
                    .as_array_mut()
                    .unwrap()
                    .insert(0, json!({"role":"assistant","content":"earlier"}));
            }
            let out = Box::pin(forward_for_test_surface(
                state,
                ProxyRoute::ClaudeMessages,
                id,
                None,
                headers,
                Bytes::from(input.to_string()),
            ))
            .await;
            if let Some(expected) = expected {
                let response = out.unwrap();
                assert_eq!(response.status(), StatusCode::OK, "{label}");
                collect_response_body(response).await;
                let sent = probe.observations.lock().unwrap();
                assert_eq!(sent.len(), 1, "{label}");
                assert_eq!(sent[0].2["model"], expected, "{label}");
            } else {
                assert!(out.is_err(), "{label}");
                assert!(probe.observations.lock().unwrap().is_empty(), "{label}");
            }
            server.abort();
        }
    }
}

#[tokio::test]
async fn copilot_restricted_models_use_one_bound_entitlement_for_discovery_and_generation() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    for (plan, sku, allowed) in [
        ("individual", "", false),
        ("individual", "free_educational_quota", false),
        ("individual_pro", "", true),
        ("business", "", true),
        ("future_tier", "", true),
    ] {
        let (address, probe, server) =
            spawn_copilot_native_upstream(CopilotEndpoint::Messages, false, false, false, false)
                .await;
        *probe.billing.lock().unwrap() = json!({"restricted_to":["pro_plus","business"]});
        *probe.usage.lock().unwrap() = json!({"copilot_plan":plan, "access_type_sku":sku, "quota_snapshots":{"premium_interactions":{"entitlement":100,"remaining":80,"percent_remaining":80.0,"unlimited":false}}});
        if sku == "free_educational_quota" {
            probe
                .usage
                .lock()
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove("quota_snapshots");
        }
        let state = forwarder_test_state("copilot-billing");
        let (id, account_id) = install_copilot_test_provider(
            &state,
            "billing",
            AppKind::Claude,
            format!("http://{address}"),
            format!("http://{address}/token"),
        )
        .await;
        let usage_url = format!("http://{address}/usage");
        state
            .mutate_accounts_immediate(move |accounts| {
                accounts.accounts[0].raw.as_mut().unwrap()["testCopilotUsageUrl"] = json!(usage_url)
            })
            .await
            .unwrap();
        let generation = state
            .find_account_by_id(&account_id)
            .await
            .unwrap()
            .auth_identity_generation;
        let url = format!("http://{address}/models");
        let discover = || {
            state.copilot_model_catalog(&account_id, generation, Duration::from_secs(3), Some(&url))
        };
        let (one, two) = tokio::join!(discover(), discover());
        for catalog in [one.unwrap(), two.unwrap()] {
            assert_eq!(
                catalog
                    .descriptors
                    .iter()
                    .any(|m| m.model_id == "opaque-model"),
                allowed,
                "{plan} {sku}: {:?}",
                catalog.account_tier
            );
            assert!(catalog
                .descriptors
                .iter()
                .any(|m| m.model_id == "warmup-alternate"));
            assert_eq!(
                catalog.models.iter().any(|model| model == "opaque-model"),
                allowed
            );
            assert_eq!(catalog.account_tier.is_none(), plan == "future_tier");
        }
        let (path, body) = r5_timing_input(ProxyRoute::ClaudeMessages, "opaque-model", false);
        let result = Box::pin(forward_for_test_surface(
            state.clone(),
            ProxyRoute::ClaudeMessages,
            id,
            path,
            HeaderMap::new(),
            body,
        ))
        .await;
        if allowed {
            collect_response_body(result.unwrap()).await;
        } else {
            assert_eq!(result.unwrap_err().status, StatusCode::FORBIDDEN);
        }
        assert_eq!(probe.requests.load(Ordering::SeqCst), usize::from(allowed));
        assert_eq!(probe.usage_requests.load(Ordering::SeqCst), 1);
        if plan == "business" {
            let prepared = state
                .prepare_copilot_inference_plan(
                    &account_id,
                    generation,
                    "opaque-model",
                    CopilotEndpoint::Messages,
                    Duration::from_secs(3),
                    true,
                    Some(&url),
                )
                .await
                .unwrap();
            state
                .mutate_accounts_immediate(|accounts| {
                    accounts.accounts[0].raw.as_mut().unwrap()["copilotUsage"]["copilot_plan"] =
                        json!("individual")
                })
                .await
                .unwrap();
            assert!(state
                .ensure_copilot_inference_plan_current(&prepared)
                .await
                .is_err());
            assert_eq!(probe.requests.load(Ordering::SeqCst), 1);
        }
        server.abort();
    }
}

#[tokio::test]
async fn copilot_native_response_stream_keeps_item_ids_and_both_tool_results() {
    use crate::domain::accounts::copilot::CopilotEndpoint;
    let (addr, probe, server) =
        spawn_copilot_native_upstream(CopilotEndpoint::Responses, true, false, false, false).await;
    *probe.stream_fault.lock().unwrap() = Some("changing_ids");
    let state = forwarder_test_state("copilot-item-ids");
    let (id, _) = install_copilot_test_provider(
        &state,
        "copilot-items",
        AppKind::Codex,
        format!("http://{addr}"),
        format!("http://{addr}/token"),
    )
    .await;
    let mut request = json!({"model":"opaque-model","input":"hello","stream":true});
    for round in 0..2 {
        let response = forward_for_test_surface(
            state.clone(),
            ProxyRoute::CodexResponses,
            id.clone(),
            None,
            HeaderMap::new(),
            Bytes::from(request.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = collect_response_body(response).await;
        let events = std::str::from_utf8(&bytes)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str::<Value>(data).ok())
            .collect::<Vec<_>>();
        let terminal = events
            .iter()
            .find(|v| v["type"] == "response.completed")
            .unwrap();
        assert_eq!(terminal["response"]["id"], "resp_native");
        assert_eq!(terminal["response"]["usage"]["total_tokens"], 6);
        if round == 0 {
            for event in &events {
                if let Some(index) = event["output_index"].as_u64() {
                    let expected = format!("start-{index}");
                    assert_eq!(
                        event
                            .pointer("/item/id")
                            .or_else(|| event.get("item_id"))
                            .unwrap(),
                        &json!(expected)
                    );
                }
            }
            let output = terminal["response"]["output"].as_array().unwrap();
            assert_eq!(output.len(), 5);
            let mut input = Vec::new();
            for (index, item) in output.iter().enumerate() {
                assert_eq!(item["id"], format!("start-{index}"));
                if item["type"] == "function_call" {
                    assert_eq!(item["call_id"], format!("tool-{index}"));
                    input.push(json!({"type":"function_call_output","call_id":item["call_id"],"output":"ok"}));
                }
            }
            assert_eq!(input.len(), 2);
            request["input"] = json!(input);
            request["previous_response_id"] = terminal["response"]["id"].clone();
        }
        assert_eq!(probe.requests.load(Ordering::SeqCst), round + 1);
    }
    assert_eq!(
        probe.observations.lock().unwrap()[1].2["input"],
        request["input"]
    );
    assert!(state
        .usage_snapshot()
        .await
        .logs
        .iter()
        .all(|log| log.status_code == 200));
    server.abort();
}
