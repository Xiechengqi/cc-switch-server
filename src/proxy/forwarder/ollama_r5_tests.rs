async fn install_ollama_r5_provider(state: &ServerState, app: AppKind, endpoint: &str) -> String {
    let mut stored = stored_provider(
        app,
        ProviderType::OllamaCloud,
        json!({"modelMapping":{"mode":"single","upstreamModel":"gpt-oss:20b"},"env": if app == AppKind::Claude {
            json!({"ANTHROPIC_AUTH_TOKEN":"ollama-synthetic-key","ANTHROPIC_BASE_URL":"https://ollama.com"})
        } else {
            json!({"OPENAI_API_KEY":"ollama-synthetic-key","OPENAI_BASE_URL":"https://ollama.com"})
        }}),
        None,
    );
    let id = stored.provider.id.clone();
    stored.resource.profile_id = Some(
        crate::domain::providers::registry::ProfileId::parse(format!(
            "{}.ollama_cloud",
            app.as_str()
        ))
        .unwrap(),
    );
    stored.resource.profile_schema_revision = Some(1);
    let mut providers = ProviderStore {
        providers: vec![stored],
        ..ProviderStore::default()
    };
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    let mut plan = providers.runtime_plan(app, &id).unwrap().as_ref().clone();
    plan.endpoint = endpoint.to_string();
    Arc::make_mut(&mut providers.runtime_index).insert_plan_for_test(plan);
    state.replace_provider_store_for_test(providers).await;
    id
}

fn ollama_r5_request(route: ProxyRoute, effort: Value) -> Value {
    match route {
        ProxyRoute::CodexResponses => {
            json!({"model":"gpt-oss:20b","input":"hello","reasoning":{"effort":effort},"stream":false})
        }
        ProxyRoute::CodexChatCompletions => {
            json!({"model":"gpt-oss:20b","messages":[{"role":"user","content":"hello"}],"reasoning_effort":effort,"stream":false})
        }
        _ => {
            json!({"model":"gpt-oss:20b","max_tokens":16,"messages":[{"role":"user","content":"hello"}],"output_config":{"effort":effort},"stream":false})
        }
    }
}

type OllamaR5ObservedRequests = Arc<std::sync::Mutex<Vec<(String, HeaderMap, Value)>>>;

async fn ollama_r5_probe() -> (
    String,
    OllamaR5ObservedRequests,
    tokio::task::JoinHandle<()>,
) {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = seen.clone();
    let app = axum::Router::new().fallback(move |uri: axum::http::Uri, headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
        let observed = observed.clone();
        async move {
            observed.lock().unwrap().push((uri.path().to_string(), headers, body));
            axum::Json(json!({"id":"ollama_fixture","object":"chat.completion","model":"gpt-oss:20b","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":7,"completion_tokens":3,"total_tokens":10}}))
        }
    });
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), seen, server)
}

#[tokio::test]
async fn ollama_r5_responses_ultra_is_normalized_in_actual_forwarder() {
    let (endpoint, seen, server) = ollama_r5_probe().await;
    let state = forwarder_test_state("ollama-r5-ultra");
    let id = install_ollama_r5_provider(&state, AppKind::Codex, &endpoint).await;
    let response = forward_for_test_surface(
        state,
        ProxyRoute::CodexResponses,
        id,
        None,
        HeaderMap::new(),
        Bytes::from(ollama_r5_request(ProxyRoute::CodexResponses, json!("ultra")).to_string()),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    collect_response_body(response).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "/v1/chat/completions");
    assert_eq!(seen[0].1["authorization"], "Bearer ollama-synthetic-key");
    assert_eq!(seen[0].2["reasoning_effort"], "max");
    assert_eq!(seen[0].2["model"], "gpt-oss:20b");
    server.abort();
}

#[tokio::test]
async fn ollama_r5_unknown_effort_is_rejected_before_any_actual_upstream_send() {
    for route in [
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::ClaudeMessages,
    ] {
        let (endpoint, seen, server) = ollama_r5_probe().await;
        let state = forwarder_test_state(&format!("ollama-r5-invalid-{route:?}"));
        let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
        let result = forward_for_test_surface(
            state,
            route,
            id,
            None,
            HeaderMap::new(),
            Bytes::from(ollama_r5_request(route, json!("extreme")).to_string()),
        )
        .await;
        let error = match result {
            Err(error) => error,
            Ok(response) => {
                collect_response_body(response).await;
                panic!(
                    "{route:?}: invalid effort reached upstream; sends={}",
                    seen.lock().unwrap().len()
                );
            }
        };
        assert_eq!(
            error.status,
            StatusCode::BAD_REQUEST,
            "{route:?}: {error:?}"
        );
        assert!(error.client_message().contains("Ollama"), "{error:?}");
        assert!(seen.lock().unwrap().is_empty());
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_all_aliases_reach_the_exact_model_on_all_declared_routes() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../assets/contract/r5-ollama-cloud.json"
    ))
    .unwrap();
    let aliases = evidence["cases"][0]["inputToCanonical"]
        .as_object()
        .unwrap();
    for route in [
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::ClaudeMessages,
    ] {
        let (endpoint, seen, server) = ollama_r5_probe().await;
        let state = forwarder_test_state(&format!("ollama-r5-aliases-{route:?}"));
        let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
        for (alias, expected) in aliases {
            let request =
                ollama_r5_request(route, json!(format!(" {} ", alias.to_ascii_uppercase())));
            let response = forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                None,
                HeaderMap::new(),
                Bytes::from(request.to_string()),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{route:?} {alias}");
            collect_response_body(response).await;
            let seen = seen.lock().unwrap();
            let (_, headers, body) = seen.last().unwrap();
            assert_eq!(headers["authorization"], "Bearer ollama-synthetic-key");
            assert_eq!(
                &body["reasoning_effort"], expected,
                "{route:?} {alias}: {body}"
            );
            assert_eq!(body["model"], "gpt-oss:20b");
            assert!(body.get("reasoning").is_none());
        }
        assert_eq!(seen.lock().unwrap().len(), aliases.len());
        assert!(state.accounts_snapshot().await.accounts.is_empty());
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_invalid_types_containers_and_conflicts_have_zero_send_or_health_penalty() {
    for route in [
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::ClaudeMessages,
    ] {
        let (endpoint, seen, server) = ollama_r5_probe().await;
        let state = forwarder_test_state(&format!("ollama-r5-types-{route:?}"));
        let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
        let mut requests: Vec<Value> = [Value::Null, json!(true), json!(12), json!({}), json!([])]
            .into_iter()
            .map(|effort| ollama_r5_request(route, effort))
            .collect();
        let mut conflict = ollama_r5_request(route, json!("low"));
        if route == ProxyRoute::ClaudeMessages {
            conflict["thinking"] = json!({"effort":"high"});
        } else if route == ProxyRoute::CodexResponses {
            conflict["reasoning_effort"] = json!("high");
        } else {
            conflict["reasoning"] = json!({"effort":"high"});
        }
        requests.push(conflict);
        for value in [Value::Null, json!(false), json!(3), json!([])] {
            let mut request = ollama_r5_request(route, json!("low"));
            request[if route == ProxyRoute::ClaudeMessages {
                "output_config"
            } else {
                "reasoning"
            }] = value;
            requests.push(request);
        }
        for request in requests {
            let error = forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                None,
                HeaderMap::new(),
                Bytes::from(request.to_string()),
            )
            .await
            .unwrap_err();
            assert_eq!(
                error.status,
                StatusCode::BAD_REQUEST,
                "{route:?}: {error:?}"
            );
            assert!(error.client_message().contains("Ollama"), "{error:?}");
        }
        assert!(seen.lock().unwrap().is_empty());
        assert!(state
            .usage_snapshot()
            .await
            .provider_health
            .get(route.app(), &id)
            .is_none_or(|health| health.consecutive_failures == 0));
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_missing_empty_disabled_and_equivalent_controls_preserve_intent() {
    for route in [
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::ClaudeMessages,
    ] {
        let (endpoint, seen, server) = ollama_r5_probe().await;
        let state = forwarder_test_state(&format!("ollama-r5-default-{route:?}"));
        let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
        let empty = ollama_r5_request(route, json!("  "));
        let mut missing = empty.clone();
        missing
            .as_object_mut()
            .unwrap()
            .remove(if route == ProxyRoute::ClaudeMessages {
                "output_config"
            } else if route == ProxyRoute::CodexResponses {
                "reasoning"
            } else {
                "reasoning_effort"
            });
        let mut equivalent = ollama_r5_request(route, json!("xhigh"));
        if route == ProxyRoute::ClaudeMessages {
            equivalent["thinking"] = json!({"effort":"ultra"});
        } else if route == ProxyRoute::CodexResponses {
            equivalent["reasoning_effort"] = json!("ultra");
        } else {
            equivalent["reasoning"] = json!({"effort":"ultra","summary":"auto"});
        }
        let mut cases = vec![(missing, None), (empty, None), (equivalent, Some("max"))];
        if route == ProxyRoute::ClaudeMessages {
            let mut empty_thinking = ollama_r5_request(route, json!("  "));
            empty_thinking["thinking"] = json!({"effort":"  "});
            cases.push((empty_thinking, None));
            let mut disabled = ollama_r5_request(route, json!("none"));
            disabled.as_object_mut().unwrap().remove("output_config");
            disabled["thinking"] = json!({"type":"disabled"});
            cases.push((disabled, Some("none")));
        }
        for (request, expected) in cases {
            let response = forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                None,
                HeaderMap::new(),
                Bytes::from(request.to_string()),
            )
            .await
            .unwrap();
            collect_response_body(response).await;
            let seen = seen.lock().unwrap();
            let body = &seen.last().unwrap().2;
            assert_eq!(
                body.get("reasoning_effort").and_then(Value::as_str),
                expected,
                "{route:?}: {body}"
            );
            if let Some(nested) = body.pointer("/reasoning/effort") {
                assert_eq!(nested.as_str(), expected);
                assert_eq!(body.pointer("/reasoning/summary"), Some(&json!("auto")));
            }
        }
        server.abort();
    }
}
async fn ollama_r5_terminal_probe(
    finish: &'static str,
    truncated: bool,
) -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = axum::Router::new().fallback(move |axum::Json(body): axum::Json<Value>| {
        let observed = observed.clone();
        async move {
            observed.fetch_add(1, Ordering::SeqCst);
            let message = if finish == "tool_calls" {
                json!({"role":"assistant","content":null,"tool_calls":[{"id":"call_fixture","type":"function","function":{"name":"lookup","arguments":"{}"}}]})
            } else if matches!(finish,"error"|"network_error") {
                json!({"role":"assistant"})
            } else { json!({"role":"assistant","content":"hello"}) };
            let usage = json!({"prompt_tokens":7,"completion_tokens":3,"total_tokens":10,"prompt_tokens_details":{"cached_tokens":2}});
            if body["stream"] == true {
                let delta = if finish == "tool_calls" {
                    json!({"role":"assistant","tool_calls":[{"index":0,"id":"call_fixture","type":"function","function":{"name":"lookup","arguments":"{}"}}]})
                } else if matches!(finish,"error"|"network_error") {
                json!({"role":"assistant"})
            } else { json!({"role":"assistant","content":"hello"}) };
                let mut wire = format!("data: {}\n\n", json!({"id":"ollama_fixture","object":"chat.completion.chunk","model":"gpt-oss:20b","choices":[{"index":0,"delta":delta,"finish_reason":null}]}));
                if !truncated {
                    for frame in [json!({"id":"ollama_fixture","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":finish}]}), json!({"choices":[],"usage":usage})] {
                        wire.push_str(&format!("data: {frame}\n\n"));
                    }
                    wire.push_str("data: [DONE]\n\n");
                }
                Response::builder().header(CONTENT_TYPE, "text/event-stream").body(Body::from(wire)).unwrap()
            } else {
                axum::Json(json!({"id":"ollama_fixture","object":"chat.completion","model":"gpt-oss:20b","choices":[{"index":0,"message":message,"finish_reason":finish}],"usage":usage})).into_response()
            }
        }
    });
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), calls, server)
}

#[tokio::test]
async fn ollama_r5_tool_and_length_terminals_preserve_official_usage_on_all_routes() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
    ] {
        for stream in [false, true] {
            for finish in ["tool_calls", "length"] {
                let (endpoint, calls, server) = ollama_r5_terminal_probe(finish, false).await;
                let state = forwarder_test_state(&format!(
                    "ollama-r5-terminal-{route:?}-{stream}-{finish}"
                ));
                let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
                let mut request = ollama_r5_request(route, json!("minimal"));
                request["stream"] = json!(stream);
                request["tools"] = match route {
                    ProxyRoute::ClaudeMessages => {
                        json!([{"name":"lookup","input_schema":{"type":"object"}}])
                    }
                    ProxyRoute::CodexResponses => {
                        json!([{"type":"function","name":"lookup","parameters":{"type":"object"}}])
                    }
                    _ => {
                        json!([{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}])
                    }
                };
                let (response, timing) = r5_timing_forward(
                    state.clone(),
                    route,
                    id,
                    None,
                    HeaderMap::new(),
                    Bytes::from(request.to_string()),
                )
                .await;
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = collect_response_body(response).await;
                let text = String::from_utf8(bytes.to_vec()).unwrap();
                assert!(
                    !text.contains("event: error"),
                    "{route:?} {finish} {stream}: {text}"
                );
                match route {
                    ProxyRoute::ClaudeMessages => assert!(
                        text.contains(if finish == "tool_calls" {
                            "\"stop_reason\":\"tool_use\""
                        } else {
                            "\"stop_reason\":\"max_tokens\""
                        }),
                        "{text}"
                    ),
                    ProxyRoute::CodexResponses => {
                        if stream {
                            assert!(
                                text.contains(if finish == "tool_calls" {
                                    "response.completed"
                                } else {
                                    "response.incomplete"
                                }),
                                "{text}"
                            );
                        } else {
                            let value: Value = serde_json::from_slice(&bytes).unwrap();
                            assert_eq!(
                                value["status"],
                                if finish == "tool_calls" {
                                    "completed"
                                } else {
                                    "incomplete"
                                }
                            );
                        }
                    }
                    _ => assert!(
                        text.contains(&format!("\"finish_reason\":\"{finish}\"")),
                        "{text}"
                    ),
                }
                if finish == "tool_calls" {
                    assert!(
                        text.contains("call_fixture") && text.contains("lookup"),
                        "{text}"
                    );
                }
                let usage = state.usage_snapshot().await;
                let log = usage.logs.last().unwrap();
                assert_eq!(log.raw_input_tokens, Some(7), "{route:?} {stream}: {log:?}");
                assert_eq!(log.input_tokens, Some(5));
                assert_eq!(log.output_tokens, Some(3));
                assert_eq!(log.cache_read_tokens, Some(2));
                assert_eq!(log.total_tokens, Some(10));
                assert!(!log.usage_estimated);
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                drop(bytes);
                r5_timing_assert_delivery(
                    &timing,
                    "ollama_cloud",
                    if finish == "length" {
                        "incomplete"
                    } else {
                        "complete"
                    },
                )
                .await;
                server.abort();
            }
        }
    }
}

#[tokio::test]
async fn ollama_r5_model_unsupported_is_returned_once_without_effort_or_model_downgrade() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let app = axum::Router::new().fallback(move |axum::Json(body): axum::Json<Value>| {
            let observed = observed.clone();
            async move {
                observed.fetch_add(1, Ordering::SeqCst);
                assert_eq!(body["model"], "gpt-oss:20b");
                assert_eq!(body["reasoning_effort"], "max");
                (StatusCode::BAD_REQUEST, axum::Json(json!({"error":{"message":"fixture model does not support max","type":"invalid_request_error"}})))
            }
        });
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let state = forwarder_test_state(&format!("ollama-r5-unsupported-{route:?}"));
        let id =
            install_ollama_r5_provider(&state, route.app(), &format!("http://{address}")).await;
        let result = forward_for_test_surface(
            state,
            route,
            id,
            None,
            HeaderMap::new(),
            Bytes::from(ollama_r5_request(route, json!("ultra")).to_string()),
        )
        .await;
        match result {
            Ok(response) => {
                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
                collect_response_body(response).await;
            }
            Err(error) => assert_eq!(error.status, StatusCode::BAD_REQUEST, "{error:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_truncated_streams_fail_without_replay_on_all_routes() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
    ] {
        let (endpoint, calls, server) = ollama_r5_terminal_probe("length", true).await;
        let state = forwarder_test_state(&format!("ollama-r5-truncated-{route:?}"));
        let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
        let mut request = ollama_r5_request(route, json!("low"));
        request["stream"] = json!(true);
        let response = forward_for_test_surface(
            state.clone(),
            route,
            id,
            None,
            HeaderMap::new(),
            Bytes::from(request.to_string()),
        )
        .await
        .unwrap();
        let text = String::from_utf8(collect_response_body(response).await.to_vec()).unwrap();
        assert!(
            !text.contains("response.completed") && !text.contains("\"stop_reason\":\"end_turn\""),
            "{text}"
        );
        let usage = state.usage_snapshot().await;
        let log = usage.logs.last().unwrap();
        assert_ne!(
            log.stream_status.as_deref(),
            Some("completed"),
            "{route:?}: {log:?}"
        );
        assert!(log.status_code >= 400, "{log:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_client_cancel_drops_upstream_body_and_records_cancellation() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
    ] {
        let released = Arc::new(AtomicBool::new(false));
        let observed = released.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let requests = calls.clone();
        let app = axum::Router::new().fallback(move || {
            let observed = observed.clone();
            let requests = requests.clone();
            async move {
                requests.fetch_add(1, Ordering::SeqCst);
                struct Owner(Arc<AtomicBool>);
                impl Drop for Owner { fn drop(&mut self) { self.0.store(true, Ordering::SeqCst); } }
                let wire = async_stream::stream! {
                    let _owner = Owner(observed);
                    yield Ok::<_, std::convert::Infallible>(Bytes::from_static(b"data: {\"id\":\"ollama_fixture\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"hello\"},\"finish_reason\":null}]}\n\n"));
                    std::future::pending::<()>().await;
                };
                Response::builder().header(CONTENT_TYPE, "text/event-stream").body(Body::from_stream(wire)).unwrap()
            }
        });
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let state = forwarder_test_state(&format!("ollama-r5-cancel-{route:?}"));
        let id =
            install_ollama_r5_provider(&state, route.app(), &format!("http://{address}")).await;
        let mut request = ollama_r5_request(route, json!("low"));
        request["stream"] = json!(true);
        let response = forward_for_test_surface(
            state.clone(),
            route,
            id.clone(),
            None,
            HeaderMap::new(),
            Bytes::from(request.to_string()),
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
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let usage = state.usage_snapshot().await;
                if released.load(Ordering::SeqCst)
                    && usage
                        .logs
                        .last()
                        .is_some_and(|log| log.stream_status.as_deref() == Some("client_cancelled"))
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("cancelled request and upstream owner must finish");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(state
            .usage_snapshot()
            .await
            .provider_health
            .get(route.app(), &id)
            .is_none_or(|health| health.consecutive_failures == 0));
        server.abort();
    }
}

#[tokio::test]
async fn ollama_r5_done_without_finish_or_finish_without_done_is_not_success() {
    let finish = json!({"id":"ollama_fixture","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
    ] {
        for wire in [
            "data: [DONE]\n\n".to_string(),
            format!("data: {finish}\n\n"),
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"  \"}]}\n\ndata: [DONE]\n\n"
                .to_string(),
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":7}]}\n\ndata: [DONE]\n\n"
                .to_string(),
            format!("data: {finish}\n\ndata: [DONE]\n\ndata: [DONE]\n\n"),
            format!("data: {finish}\n\ndata: [DONE]\n\ndata: {{\"choices\":[]}}\n\n"),
        ] {
            let calls = Arc::new(AtomicUsize::new(0));
            let observed = calls.clone();
            let app = axum::Router::new().fallback(move || {
                let observed = observed.clone();
                let wire = wire.clone();
                async move {
                    observed.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .header(CONTENT_TYPE, "text/event-stream")
                        .body(Body::from(wire))
                        .unwrap()
                }
            });
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            let state = forwarder_test_state(&format!("ollama-r5-terminal-pair-{route:?}"));
            let id =
                install_ollama_r5_provider(&state, route.app(), &format!("http://{address}")).await;
            let mut request = ollama_r5_request(route, json!("low"));
            request["stream"] = json!(true);
            let response = forward_for_test_surface(
                state.clone(),
                route,
                id,
                None,
                HeaderMap::new(),
                Bytes::from(request.to_string()),
            )
            .await
            .unwrap();
            let text = String::from_utf8(collect_response_body(response).await.to_vec()).unwrap();
            assert!(
                !text.contains("event: response.completed")
                    && !text.contains("event: message_delta"),
                "{route:?}: {text}"
            );
            assert!(
                text.contains("tokenswitch_stream_error"),
                "{route:?}: {text}"
            );
            let usage = state.usage_snapshot().await;
            let log = usage.logs.last().unwrap();
            assert_ne!(
                log.stream_status.as_deref(),
                Some("completed"),
                "{route:?}: {log:?}"
            );
            assert!(log.status_code >= 400);
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}

fn chat_parallel_tool_reply(
    model: &str,
    stream: bool,
    with_text: bool,
    truncated: bool,
) -> Response {
    let tool = |id: &str, arguments: &str| {
        json!({
            "index": 0, "id": id, "type": "function",
            "function": {"name": "lookup", "arguments": arguments}
        })
    };
    let tools = if truncated {
        vec![tool("call_a", "{")]
    } else {
        vec![tool("call_a", r#"{"v":1}"#), tool("call_b", r#"{"v":2}"#)]
    };
    let finish = if truncated { "length" } else { "tool_calls" };
    let prefix = with_text.then_some("lead");
    if !stream {
        return axum::Json(json!({
            "id":"chatcmpl_r8", "model":model,
            "choices":[{"index":0,"message":{"role":"assistant","content":prefix,"tool_calls":tools},"finish_reason":finish}],
            "usage":{"prompt_tokens":8,"prompt_tokens_details":{"cached_tokens":2},"completion_tokens":3,"total_tokens":11}
        })).into_response();
    }
    let deltas = prefix
        .into_iter()
        .map(|text| json!({"content":text}))
        .chain(tools.into_iter().map(|tool| json!({"tool_calls":[tool]})));
    let mut wire = String::new();
    for (index, delta) in deltas.enumerate() {
        let mut chunk =
            json!({"id":"chatcmpl_r8","model":model,"choices":[{"index":0,"delta":delta}]});
        if index == 0 {
            chunk["usage"] = json!({"prompt_tokens":8,"prompt_tokens_details":{"cached_tokens":2}});
        }
        wire.push_str(&format!("data: {chunk}\n\n"));
    }
    let end = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}]});
    let tail = json!({"choices":[],"usage":{"completion_tokens":3,"total_tokens":11}});
    wire.push_str(&format!("data: {end}\n\ndata: {tail}\n\ndata: [DONE]\n\n"));
    ([(CONTENT_TYPE, "text/event-stream")], wire).into_response()
}

async fn ollama_r8_forward(route: ProxyRoute, stream: bool, truncated: bool) -> Vec<u8> {
    let sends = Arc::new(AtomicUsize::new(0));
    let count = sends.clone();
    let app = axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(move |axum::Json(request): axum::Json<Value>| {
            count.fetch_add(1, Ordering::SeqCst);
            async move {
                assert_eq!(request["model"], "gpt-oss:20b");
                chat_parallel_tool_reply(
                    "gpt-oss:20b",
                    request["stream"] == true,
                    route == ProxyRoute::ClaudeMessages,
                    truncated,
                )
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let state = forwarder_test_state(&format!("ollama-r8-{route:?}-{stream}-{truncated}"));
    let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
    let mut request = ollama_r5_request(route, json!("low"));
    request["stream"] = json!(stream);
    request["tools"] = if route == ProxyRoute::ClaudeMessages {
        json!([{"name":"lookup","input_schema":{"type":"object"}}])
    } else {
        json!([{"type":"function","name":"lookup","parameters":{"type":"object"}}])
    };
    let (response, _) = r5_timing_forward(
        state.clone(),
        route,
        id,
        None,
        HeaderMap::new(),
        Bytes::from(request.to_string()),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = collect_response_body(response).await;
    let usage = state.usage_snapshot().await;
    let log = usage.logs.last().unwrap();
    assert_eq!(
        (
            log.raw_input_tokens,
            log.cache_read_tokens,
            log.input_tokens,
            log.output_tokens,
            log.total_tokens
        ),
        (Some(8), Some(2), Some(6), Some(3), Some(11)),
        "{route:?} {stream}: {log:?}"
    );
    if stream {
        assert_eq!(
            log.stream_status.as_deref(),
            Some(if truncated { "incomplete" } else { "completed" })
        );
    }
    assert_eq!(sends.load(Ordering::SeqCst), 1);
    server.abort();
    bytes
}

fn r8_sse_payloads(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|data| *data != "[DONE]")
        .map(|data| serde_json::from_str(data).unwrap())
        .collect()
}

#[tokio::test]
async fn ollama_r8_responses_preserves_call_identity_and_partial_terminal() {
    for truncated in [false, true] {
        let events =
            r8_sse_payloads(&ollama_r8_forward(ProxyRoute::CodexResponses, true, truncated).await);
        let terminal = &events.last().unwrap()["response"];
        let added: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == "response.output_item.added")
            .collect();
        let done: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == "response.output_item.done")
            .collect();
        let arg_done = events
            .iter()
            .filter(|e| e["type"] == "response.function_call_arguments.done")
            .count();
        let plain: Value = serde_json::from_slice(
            &ollama_r8_forward(ProxyRoute::CodexResponses, false, truncated).await,
        )
        .unwrap();
        assert_eq!(plain["output"], terminal["output"]);
        assert_eq!(plain["status"], terminal["status"]);
        if truncated {
            assert_eq!(terminal["status"], "incomplete");
            assert_eq!(
                terminal["incomplete_details"]["reason"],
                "max_output_tokens"
            );
            assert_eq!(added.len(), 1);
            assert!(done.is_empty());
            assert_eq!(arg_done, 0);
            assert_eq!(terminal["output"][0]["status"], "incomplete");
            assert_eq!(terminal["output"][0]["arguments"], "{");
        } else {
            assert_eq!(terminal["status"], "completed");
            assert_eq!((added.len(), done.len(), arg_done), (2, 2, 2));
            for (i, (id, args)) in [("call_a", r#"{"v":1}"#), ("call_b", r#"{"v":2}"#)]
                .into_iter()
                .enumerate()
            {
                let item = &terminal["output"][i];
                assert_eq!(item["id"], format!("fc_{id}"));
                assert_eq!(item["call_id"], id);
                assert_eq!(item["arguments"], args);
                assert_eq!(added[i]["item"]["id"], item["id"]);
                assert_eq!(added[i]["output_index"], i);
                assert_eq!(done[i]["item"], *item);
                let deltas: String = events
                    .iter()
                    .filter(|e| {
                        e["type"] == "response.function_call_arguments.delta"
                            && e["item_id"] == item["id"]
                            && e["output_index"] == i
                    })
                    .map(|e| e["delta"].as_str().unwrap())
                    .collect();
                assert_eq!(deltas, args);
            }
        }
        assert_eq!(terminal["usage"]["input_tokens"], 8);
        assert_eq!(
            terminal["usage"]["input_tokens_details"]["cached_tokens"],
            2
        );
        assert_eq!(terminal["usage"]["output_tokens"], 3);
        assert_eq!(terminal["usage"]["total_tokens"], 11);
    }
}

#[tokio::test]
async fn ollama_r8_messages_reports_sparse_usage_before_its_only_terminal() {
    let events = r8_sse_payloads(&ollama_r8_forward(ProxyRoute::ClaudeMessages, true, false).await);
    let terminal: Vec<_> = events
        .iter()
        .filter(|e| e["type"] == "message_delta")
        .collect();
    assert_eq!(terminal.len(), 1);
    let usage = &terminal[0]["usage"];
    assert_eq!(
        (
            usage["input_tokens"].as_u64(),
            usage["cache_read_input_tokens"].as_u64(),
            usage["output_tokens"].as_u64()
        ),
        (Some(6), Some(2), Some(3))
    );
    assert_eq!(events.last().unwrap()["type"], "message_stop");
}

#[tokio::test]
async fn ollama_r8_messages_preserves_two_call_ids_and_suppresses_truncated_tools() {
    for truncated in [false, true] {
        let route = ProxyRoute::ClaudeMessages;
        let events = r8_sse_payloads(&ollama_r8_forward(route, true, truncated).await);
        let plain: Value =
            serde_json::from_slice(&ollama_r8_forward(route, false, truncated).await).unwrap();
        let expected_stop = if truncated { "max_tokens" } else { "tool_use" };
        assert_eq!(plain["stop_reason"], expected_stop);
        assert_eq!(plain["content"][0], json!({"type":"text","text":"lead"}));
        assert_eq!(
            events
                .iter()
                .filter(|e| e["delta"]["text"] == "lead")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e["delta"]["stop_reason"] == expected_stop)
                .count(),
            1
        );
        let opened: Vec<_> = events
            .iter()
            .filter(|e| e["content_block"]["type"] == "tool_use")
            .collect();
        let json_tools: Vec<_> = plain["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "tool_use")
            .collect();
        let expected = if truncated { 0 } else { 2 };
        assert_eq!(opened.len(), expected);
        assert_eq!(json_tools.len(), expected);
        for (i, (start, item)) in opened.into_iter().zip(json_tools).enumerate() {
            let id = ["call_a", "call_b"][i];
            let input = json!({"v":i+1});
            assert_eq!(start["content_block"]["id"], id);
            assert_eq!(item["id"], id);
            assert_eq!(item["input"], input);
            let args: String = events
                .iter()
                .filter(|e| e["index"] == start["index"])
                .filter_map(|e| e["delta"]["partial_json"].as_str())
                .collect();
            assert_eq!(serde_json::from_str::<Value>(&args).unwrap(), input);
        }
        assert_eq!(events.last().unwrap()["type"], "message_stop");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChatToolCase {
    Complete,
    Prefix,
    Split,
    Repeated,
    Missing,
    Conflict,
    AfterStop,
    ChangedId,
}

impl ChatToolCase {
    fn error_code(self) -> Option<&'static str> {
        match self {
            Self::Missing => Some("tool_identity_missing"),
            Self::Conflict => Some("tool_name_conflict"),
            Self::AfterStop => Some("chat_data_after_finish"),
            Self::ChangedId => Some("chat_response_id_changed"),
            _ => None,
        }
    }

    fn response(self, model: &str, fragmented: bool) -> Response {
        let chunk = |id: &str, delta: Value, finish: Option<&str>| json!({"id":id,"model":model,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        let tool = |name: Option<&str>, args: &str| json!({"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":name,"arguments":args}}]});
        let id = "chatcmpl_one";
        let mut events = vec![chunk(id, json!({"content":"prefix"}), None)];
        if self == Self::AfterStop {
            events.push(chunk(id, json!({}), Some("stop")));
        }
        let fragments: &[(Option<&str>, &str)] = match self {
            Self::Split => &[(Some("read"), "{"), (Some("_file"), r#""x":1}"#)],
            Self::Repeated => &[(Some("read_file"), "{"), (Some("read_file"), r#""x":1}"#)],
            Self::Conflict => &[(Some("read"), "{"), (Some("write"), r#""x":1}"#)],
            Self::Missing => &[(None, r#"{"x":1}"#)],
            Self::Prefix => &[(Some("read"), r#"{"x":1}"#)],
            _ => &[(Some("read_file"), r#"{"x":1}"#)],
        };
        for &(name, args) in fragments {
            events.push(chunk(id, tool(name, args), None));
        }
        if self != Self::AfterStop {
            let last_id = if self == Self::ChangedId {
                "chatcmpl_two"
            } else {
                id
            };
            events.push(chunk(last_id, json!({}), Some("tool_calls")));
        }
        events.push(json!({"choices":[],"usage":{"prompt_tokens":8,"prompt_tokens_details":{"cached_tokens":2},"completion_tokens":3,"total_tokens":11}}));
        let mut frames: Vec<String> = events
            .iter()
            .map(|event| format!("data: {event}\n\n"))
            .collect();
        frames.push("data: [DONE]\n\n".to_string());
        if !fragmented {
            return ([(CONTENT_TYPE, "text/event-stream")], frames.concat()).into_response();
        }
        let body = async_stream::stream! {
            for frame in frames {
                yield Ok::<_, std::convert::Infallible>(Bytes::from(frame));
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        };
        Response::builder()
            .header(CONTENT_TYPE, "text/event-stream")
            .body(Body::from_stream(body))
            .unwrap()
    }
}

fn chat_contract_tools(route: ProxyRoute) -> Value {
    let declarations = ["read", "read_file", "write"].map(|name| match route {
        ProxyRoute::ClaudeMessages => json!({"name":name,"input_schema":{"type":"object"}}),
        ProxyRoute::Gemini => json!({"name":name,"parameters":{"type":"object"}}),
        _ => json!({"type":"function","name":name,"parameters":{"type":"object"}}),
    });
    if route == ProxyRoute::Gemini {
        json!([{"functionDeclarations":declarations}])
    } else {
        json!(declarations)
    }
}

async fn assert_chat_contract(
    state: &ServerState,
    response: Response,
    route: ProxyRoute,
    case: ChatToolCase,
) {
    assert_eq!(response.status(), StatusCode::OK);
    let events = r8_sse_payloads(&collect_response_body(response).await);
    assert!(
        events.iter().any(|e| e["delta"] == "prefix"
            || e["delta"]["text"] == "prefix"
            || e.pointer("/candidates/0/content/parts/0/text") == Some(&json!("prefix"))),
        "{route:?} {case:?}: {events:?}"
    );
    let terminal = events.last().unwrap();
    let terminals = events
        .iter()
        .filter(|e| {
            e.get("error").is_some()
                || e.pointer("/candidates/0/finishReason").is_some()
                || matches!(
                    e["type"].as_str(),
                    Some(
                        "response.failed"
                            | "response.completed"
                            | "response.incomplete"
                            | "message_stop"
                    )
                )
        })
        .count();
    assert_eq!(terminals, 1, "{route:?} {case:?}: {events:?}");
    let usage = state.usage_snapshot().await;
    let log = usage.logs.last().unwrap();
    assert_eq!(
        (
            log.raw_input_tokens,
            log.cache_read_tokens,
            log.output_tokens,
            log.total_tokens
        ),
        (Some(8), Some(2), Some(3), Some(11)),
        "{route:?} {case:?}: {log:?}"
    );
    if let Some(code) = case.error_code() {
        assert_eq!(
            (log.status_code, log.stream_status.as_deref()),
            (502, Some("protocol_error")),
            "{log:?}"
        );
        assert!(!events
            .iter()
            .any(|e| e["type"] == "response.function_call_arguments.done"
                || e["content_block"]["type"] == "tool_use"
                || e.pointer("/candidates/0/content/parts/0/functionCall")
                    .is_some()));
        let error = match route {
            ProxyRoute::CodexResponses => {
                assert_eq!(terminal["response"]["id"], "resp_one");
                assert_eq!(terminal["response"]["usage"]["total_tokens"], 11);
                &terminal["response"]["error"]["code"]
            }
            ProxyRoute::Gemini => {
                assert_eq!(terminal["error"]["code"], 502);
                assert_eq!(
                    terminal["error"]["details"][0]["reason"],
                    code.to_ascii_uppercase()
                );
                return;
            }
            _ => &terminal["error"]["code"],
        };
        assert_eq!(error, code);
    } else {
        assert_eq!(
            (log.status_code, log.stream_status.as_deref()),
            (200, Some("completed"))
        );
        let name = if case == ChatToolCase::Prefix {
            "read"
        } else {
            "read_file"
        };
        match route {
            ProxyRoute::CodexResponses => {
                let item = &terminal["response"]["output"][1];
                assert_eq!(
                    (&item["name"], &item["call_id"]),
                    (&json!(name), &json!("call_a"))
                );
                assert_eq!(
                    serde_json::from_str::<Value>(item["arguments"].as_str().unwrap()).unwrap(),
                    json!({"x":1})
                );
                let added: Vec<_> = events
                    .iter()
                    .filter(|e| {
                        e["type"] == "response.output_item.added"
                            && e["item"]["type"] == "function_call"
                    })
                    .collect();
                assert_eq!(added.len(), 1);
                assert_eq!(added[0]["item"]["name"], name);
                assert_eq!(added[0]["item"]["id"], item["id"]);
                assert_eq!(terminal["response"]["usage"]["total_tokens"], 11);
            }
            ProxyRoute::ClaudeMessages => {
                let tools: Vec<_> = events
                    .iter()
                    .filter(|e| e["content_block"]["type"] == "tool_use")
                    .collect();
                assert_eq!(tools.len(), 1);
                assert_eq!(tools[0]["content_block"]["name"], name);
                assert_eq!(tools[0]["content_block"]["id"], "call_a");
                let args: String = events
                    .iter()
                    .filter(|e| e["index"] == tools[0]["index"])
                    .filter_map(|e| e["delta"]["partial_json"].as_str())
                    .collect();
                assert_eq!(
                    serde_json::from_str::<Value>(&args).unwrap(),
                    json!({"x":1})
                );
            }
            ProxyRoute::Gemini => {
                let calls: Vec<_> = events
                    .iter()
                    .filter_map(|e| e.pointer("/candidates/0/content/parts/0/functionCall"))
                    .collect();
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0], &json!({"id":"call_a","name":name,"args":{"x":1}}));
            }
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn ollama_chat_terminal_tool_names_and_usage_agree_across_chunk_boundaries() {
    use ChatToolCase::*;
    for case in [
        Complete, Prefix, Split, Repeated, Missing, Conflict, AfterStop, ChangedId,
    ] {
        for route in [ProxyRoute::CodexResponses, ProxyRoute::ClaudeMessages] {
            for fragmented in [false, true] {
                let sends = Arc::new(AtomicUsize::new(0));
                let counter = sends.clone();
                let app = axum::Router::new().route(
                    "/v1/chat/completions",
                    axum::routing::post(move || {
                        counter.fetch_add(1, Ordering::SeqCst);
                        async move { case.response("gpt-oss:20b", fragmented) }
                    }),
                );
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let endpoint = format!("http://{}", listener.local_addr().unwrap());
                let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
                let state =
                    forwarder_test_state(&format!("ollama-{case:?}-{route:?}-{fragmented}"));
                let id = install_ollama_r5_provider(&state, route.app(), &endpoint).await;
                let mut input = ollama_r5_request(route, json!("low"));
                input["stream"] = json!(true);
                input["tools"] = chat_contract_tools(route);
                let response = Box::pin(forward_for_test_surface(
                    state.clone(),
                    route,
                    id,
                    None,
                    HeaderMap::new(),
                    Bytes::from(input.to_string()),
                ))
                .await
                .unwrap();
                assert_chat_contract(&state, response, route, case).await;
                assert_eq!(sends.load(Ordering::SeqCst), 1);
                server.abort();
            }
        }
    }
}

async fn install_chat_terminal_provider(
    state: &ServerState,
    route: ProxyRoute,
    endpoint: &str,
) -> String {
    if route != ProxyRoute::Gemini {
        return install_ollama_r5_provider(state, route.app(), endpoint).await;
    }
    let app = AppKind::Gemini;
    let mut stored = stored_provider(
        app,
        ProviderType::Codex,
        json!({
            "env":{"OPENAI_API_KEY":"test-key"},"apiKey":"test-key",
            "modelMapping":{"mode":"single","upstreamModel":"fixture-model"}
        }),
        None,
    );
    stored.resource.profile_id =
        Some(crate::domain::providers::registry::ProfileId::parse("gemini.custom_http").unwrap());
    stored.resource.custom_binding = Some(
        serde_json::from_value(json!({"upstreamProtocol":"open_ai_chat","authScheme":"bearer"}))
            .unwrap(),
    );
    stored.resource.profile_schema_revision = Some(1);
    let id = stored.provider.id.clone();
    let mut providers = ProviderStore {
        providers: vec![stored],
        ..Default::default()
    };
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(providers).await;
    state
        .override_provider_runtime_endpoint_for_test(app, &id, endpoint.to_owned())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn chat_choice_finish_errors_and_controls_reach_four_client_surfaces() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::Gemini,
    ] {
        for reason in [
            "stop",
            "length",
            "content_filter",
            "future_reason",
            "error",
            "network_error",
        ] {
            for streaming in [false, true] {
                let label = format!("chat-choice-{route:?}-{reason}-{streaming}");
                let state = forwarder_test_state(&label);
                let (origin, calls, server) = ollama_r5_terminal_probe(reason, false).await;
                let id = install_chat_terminal_provider(&state, route, &origin).await;
                let (path, input) = r5_timing_input(route, "gpt-oss:20b", streaming);
                let response = Box::pin(forward_for_test_surface(
                    state.clone(),
                    route,
                    id,
                    path,
                    HeaderMap::new(),
                    input,
                ))
                .await
                .unwrap();
                let failed = matches!(reason, "error" | "network_error");
                assert_eq!(
                    response.status(),
                    if failed {
                        StatusCode::BAD_GATEWAY
                    } else {
                        StatusCode::OK
                    },
                    "{label}"
                );
                let bytes = collect_response_body(response).await;
                let body = String::from_utf8_lossy(&bytes);
                if failed {
                    match route {
                        ProxyRoute::CodexResponses => assert!(
                            body.contains(r#""status":"failed""#)
                                && !body.contains("response.completed"),
                            "{label} {body}"
                        ),
                        ProxyRoute::ClaudeMessages => assert!(
                            body.contains(r#""type":"error""#) && !body.contains("message_stop"),
                            "{label} {body}"
                        ),
                        ProxyRoute::Gemini => assert!(
                            body.contains("UNAVAILABLE")
                                && !body.contains(r#""finishReason":"STOP""#),
                            "{label} {body}"
                        ),
                        _ => assert!(
                            body.contains(&format!(r#""finish_reason":"{reason}""#)),
                            "{label} {body}"
                        ),
                    }
                }
                let usage = state.usage_snapshot().await;
                assert_eq!(usage.logs.len(), 1, "{label}");
                let log = &usage.logs[0];
                assert_eq!(log.total_tokens, Some(10), "{label}");
                if failed {
                    assert_eq!(log.status_code, 502, "{label}");
                    if streaming {
                        assert_eq!(
                            log.stream_status.as_deref(),
                            Some("provider_failed"),
                            "{label}"
                        );
                    }
                }
                assert_eq!(calls.load(Ordering::SeqCst), 1, "{label}");
                server.abort();
            }
        }
    }
}

#[tokio::test]
async fn chat_choice_errors_after_delivery_keep_one_terminal_and_late_usage() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexResponses,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::Gemini,
    ] {
        for reason in ["error", "network_error"] {
            let state = forwarder_test_state(&format!("chat-choice-delivered-{route:?}-{reason}"));
            let release = Arc::new(tokio::sync::Notify::new());
            let gate = release.clone();
            let calls = Arc::new(AtomicUsize::new(0));
            let count = calls.clone();
            let router = axum::Router::new().fallback(axum::routing::post(move || {
                count.fetch_add(1,Ordering::SeqCst);
                let gate = gate.clone();
                async move {
                    let stream = async_stream::stream! {
                        let text = json!({"choices":[{"index":0,"delta":{"content":"delivered-prefix"},"finish_reason":null}]});
                        yield Ok::<Bytes,std::io::Error>(Bytes::from(format!("data: {text}\n\n")));
                        gate.notified().await;
                        let end = json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]});
                        yield Ok(Bytes::from(format!("data: {end}\n\n")));
                        let usage = json!({"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":3,"total_tokens":10}});
                        yield Ok(Bytes::from(format!("data: {usage}\n\ndata: [DONE]\n\n")));
                    };
                    Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from_stream(stream)).unwrap()
                }
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let id = install_chat_terminal_provider(&state, route, &endpoint).await;
            let (path, input) = r5_timing_input(route, "gpt-oss:20b", true);
            let response = tokio::time::timeout(
                Duration::from_secs(5),
                Box::pin(forward_for_test_surface(
                    state.clone(),
                    route,
                    id,
                    path,
                    HeaderMap::new(),
                    input,
                )),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let mut stream = response.into_body().into_data_stream();
            tokio::time::timeout(Duration::from_secs(5), async {
                let mut prefix = Vec::new();
                while !String::from_utf8_lossy(&prefix).contains("delivered-prefix") {
                    prefix.extend_from_slice(&stream.next().await.unwrap().unwrap());
                }
            })
            .await
            .unwrap();
            release.notify_one();
            let mut tail = Vec::new();
            while let Some(bytes) = stream.next().await {
                tail.extend_from_slice(&bytes.unwrap());
            }
            let tail = String::from_utf8_lossy(&tail);
            let marker = match route {
                ProxyRoute::CodexResponses => r#""type":"response.failed""#.to_owned(),
                ProxyRoute::ClaudeMessages => r#""type":"error""#.to_owned(),
                ProxyRoute::Gemini => r#""status":"UNAVAILABLE""#.to_owned(),
                _ => format!(r#""finish_reason":"{reason}""#),
            };
            assert_eq!(tail.matches(&marker).count(), 1, "{route:?} {tail}");
            let usage = state.usage_snapshot().await;
            assert_eq!(usage.logs.len(), 1);
            assert_eq!(usage.logs[0].status_code, 502);
            assert_eq!(
                usage.logs[0].stream_status.as_deref(),
                Some("provider_failed")
            );
            assert_eq!(usage.logs[0].total_tokens, Some(10));
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}

#[tokio::test]
async fn ollama_chat_stops_publishing_finished_choices_and_keeps_usage_tails() {
    for route in [
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::CodexResponses,
        ProxyRoute::ClaudeMessages,
    ] {
        assert_chat_choice_tails(ProviderType::OllamaCloud, route).await;
    }
}

async fn assert_chat_choice_tails(product: ProviderType, route: ProxyRoute) {
    let chunk = |delta: Value, finish: Option<&str>| {
        let value = json!({"id":"chat-fixture","object":"chat.completion.chunk","choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        format!("data: {value}\n\n")
    };
    let stop = chunk(json!({}), Some("stop"));
    let done = "data: [DONE]\n\n";
    let cases = [
        ("stop", true, done.to_owned(), 200),
        ("missing-finish", false, done.to_owned(), 502),
        ("missing-done", true, String::new(), 502),
        ("late-text", true, format!("{}{done}", chunk(json!({"content":"LATE-TEXT"}),None)), 502),
        ("late-tool", true, format!("{}{done}", chunk(json!({"tool_calls":[{"index":0,"function":{"arguments":"LATE-ARGS"}}]}),None)), 502),
        ("conflict", true, format!("{}{done}",chunk(json!({}),Some("length"))), 502),
        ("usage", true, format!("data: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":7,\"completion_tokens\":3}}}}\n\n{done}"), 200),
    ];
    for (label, finish, tail, status) in cases {
        let mut prefix = chunk(json!({"content":"delivered-prefix"}), None);
        if finish {
            prefix.push_str(&stop);
        }
        let release = Arc::new(tokio::sync::Notify::new());
        let gate = release.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let router = axum::Router::new().fallback(axum::routing::post(move || {
            count.fetch_add(1, Ordering::SeqCst);
            let (gate, prefix, tail) = (gate.clone(), prefix.clone(), tail.clone());
            async move {
                let body = async_stream::stream! {
                    yield Ok::<_, std::io::Error>(Bytes::from(prefix));
                    gate.notified().await;
                    yield Ok(Bytes::from(tail));
                };
                Response::builder()
                    .header(CONTENT_TYPE, "text/event-stream")
                    .body(Body::from_stream(body))
                    .unwrap()
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let case = format!("{product:?}-{route:?}-{label}");
        let state = forwarder_test_state(&case);
        let (id, path, body) = match product {
            ProviderType::OllamaCloud => {
                let id = install_ollama_r5_provider(&state, route.app(), &origin).await;
                let mut input = ollama_r5_request(route, json!("low"));
                input["stream"] = json!(true);
                (id, None, Bytes::from(input.to_string()))
            }
            ProviderType::KimiCode => {
                let id = kimi_r7_profiles(&state, &case, &origin).await;
                let (path, body) = kimi_r7_input(route, true, &json!({}));
                (id, path, body)
            }
            _ => unreachable!(),
        };
        let response = tokio::time::timeout(
            Duration::from_secs(5),
            Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id,
                path,
                HeaderMap::new(),
                body,
            )),
        )
        .await
        .expect("upstream prefix held")
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let mut stream = response.into_body().into_data_stream();
        let mut wire = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !String::from_utf8_lossy(&wire).contains("delivered-prefix") {
                wire.extend(stream.next().await.expect("missing initial text").unwrap());
            }
        })
        .await
        .expect("prefix was not delivered before release");
        release.notify_one();
        while let Some(bytes) = stream.next().await {
            wire.extend(bytes.unwrap());
        }
        let wire = String::from_utf8(wire).unwrap();
        assert!(
            !wire.contains("LATE-TEXT") && !wire.contains("LATE-ARGS"),
            "{case}: {wire}"
        );
        let errors = wire
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line.strip_prefix("data: ")?).ok())
            .filter(|frame| frame.get("error").is_some() || frame["type"] == "response.failed")
            .count();
        assert_eq!(errors, usize::from(status == 502), "{case}: {wire}");
        let usage = state.usage_snapshot().await;
        assert_eq!(usage.logs.len(), 1);
        let log = &usage.logs[0];
        assert_eq!(log.status_code, status, "{case}: {wire}");
        if label == "usage" {
            assert_eq!((log.input_tokens, log.output_tokens), (Some(7), Some(3)));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}
