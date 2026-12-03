// CORE-01 exercises real loopback forwarding, including drivers that bypass
// the generic HTTP path. Fixtures cannot prove vendor acceptance or latency.
async fn r5_timing_forward(
    state: ServerState,
    route: ProxyRoute,
    id: String,
    path: Option<String>,
    headers: HeaderMap,
    body: Bytes,
) -> (Response, TimingSlot) {
    let attempt = claude_timing_attempt(&state, route, &id).await;
    let timing = attempt.timing.clone();
    let response = forward_with_attempt(state, route, path, headers, body, attempt)
        .await
        .unwrap();
    (response, timing)
}

async fn r5_timing_assert_delivery(slot: &TimingSlot, label: &str, result: &str) {
    let timing = slot.get().expect("actual driver must initialize timing");
    tokio::time::timeout(Duration::from_secs(2), async {
        while timing.request().snapshot()["milestonesMs"]["owner_released"].is_null() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "last owner did not release: {}",
            timing.request().snapshot()
        )
    });
    let snapshot = timing.request().snapshot();
    assert_eq!(snapshot["providerType"], label, "{snapshot}");
    assert_eq!(snapshot["result"], result, "{snapshot}");
    let mut previous = 0.0;
    for phase in [
        "admission",
        "send_started",
        "headers",
        "first_semantic",
        "terminal",
    ] {
        let at = snapshot["milestonesMs"][phase]
            .as_f64()
            .unwrap_or_else(|| panic!("missing {phase}: {snapshot}"));
        assert!(at >= previous, "out-of-order {phase}: {snapshot}");
        previous = at;
    }
    assert!(
        snapshot["milestonesMs"]["http_body_handoff"].is_number(),
        "{snapshot}"
    );
    for phase in ["upstream_write_completed", "downstream_write_completed"] {
        assert!(
            snapshot["milestonesMs"][phase].is_null(),
            "HTTP handoff is not socket completion: {snapshot}"
        );
    }
}

fn r5_timing_input(route: ProxyRoute, model: &str, stream: bool) -> (Option<String>, Bytes) {
    let value = match route {
        ProxyRoute::ClaudeMessages => {
            json!({"model":model,"max_tokens":64,"stream":stream,"messages":[{"role":"user","content":"hello"}]})
        }
        ProxyRoute::CodexResponses => json!({"model":model,"stream":stream,"input":"hello"}),
        ProxyRoute::CodexChatCompletions => {
            json!({"model":model,"stream":stream,"messages":[{"role":"user","content":"hello"}]})
        }
        ProxyRoute::Gemini => json!({"contents":[{"role":"user","parts":[{"text":"hello"}]}]}),
        _ => unreachable!(),
    };
    let path = (route == ProxyRoute::Gemini).then(|| {
        format!(
            "models/{model}:{}",
            if stream {
                "streamGenerateContent"
            } else {
                "generateContent"
            }
        )
    });
    (path, Bytes::from(value.to_string()))
}

async fn r5_timing_protocol_fixture() -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    timing_protocol_fixture_with_ending(SseTestEnding::Lf).await
}

#[derive(Clone, Copy, Debug)]
enum SseTestEnding {
    Lf,
    CrLf,
    Cr,
    Mixed,
}

impl SseTestEnding {
    const ALL: [Self; 4] = [Self::Lf, Self::CrLf, Self::Cr, Self::Mixed];

    fn encode(self, text: String) -> String {
        match self {
            Self::Lf => text,
            Self::CrLf => text.replace('\n', "\r\n"),
            Self::Cr => text.replace('\n', "\r"),
            Self::Mixed => text.replace("\n\n", "\n\r\n"),
        }
    }
}

async fn timing_protocol_fixture_with_ending(
    ending: SseTestEnding,
) -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app = axum::Router::new().fallback(axum::routing::post(move |uri: axum::http::Uri, axum::Json(body): axum::Json<Value>| {
        let calls = observed.clone();
        async move {
            calls.fetch_add(1, Ordering::SeqCst);
            if uri.path().ends_with("countTokens") { return axum::Json(json!({"totalTokens":0})).into_response(); }
            if uri.path().ends_with("count_tokens") { return axum::Json(json!({"input_tokens":0})).into_response(); }
            let streaming = body["stream"] == true || uri.path().contains("streamGenerateContent");
            let (json, sse) = if uri.path().ends_with("messages") {
                (json!({"id":"msg_timing","type":"message","role":"assistant","model":"fixture-model","content":[{"type":"text","text":"hello"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}),format!("{CLAUDE_TIMING_CONTENT}{CLAUDE_TIMING_TERMINAL}"))
            } else if uri.path().ends_with("responses") {
                let terminal = json!({"id":"resp_timing","object":"response","status":"completed","model":"fixture-model","output":[{"id":"msg_timing","type":"message","role":"assistant","content":[{"type":"output_text","text":"hello","annotations":[]}]}],"usage":{"input_tokens":1,"output_tokens":1,"total_tokens":2}});
                let sse = format!("data: {{\"type\":\"response.created\",\"response\":{{\"id\":\"resp_timing\",\"status\":\"in_progress\"}}}}\n\ndata: {{\"type\":\"response.output_text.delta\",\"delta\":\"hello\",\"output_index\":0,\"content_index\":0}}\n\ndata: {{\"type\":\"response.completed\",\"response\":{terminal}}}\n\n");
                (terminal, sse)
            } else if uri.path().contains("GenerateContent") || uri.path().contains("generateContent") {
                let terminal = json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"hello"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":1,"candidatesTokenCount":1,"totalTokenCount":2}});
                let wire = if uri.path().starts_with("/v1internal:") { json!({"response":terminal}) } else { terminal.clone() };
                (wire.clone(), format!("data: {wire}\n\n"))
            } else {
                assert!(uri.path().ends_with("chat/completions"), "unexpected protocol fixture path: {uri}");
                (json!({"id":"chat_timing","object":"chat.completion","model":"fixture-model","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}), concat!(
                    "data: {\"id\":\"chat_timing\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\"}}]}\n\n",
                    "data: {\"id\":\"chat_timing\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hello\"}}]}\n\n",
                    "data: {\"id\":\"chat_timing\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
                    "data: [DONE]\n\n"
                ).to_string())
            };
            Response::builder().header(CONTENT_TYPE, if streaming {"text/event-stream"} else {"application/json"})
                .body(Body::from(if streaming {ending.encode(sse)} else {json.to_string()})).unwrap()
        }
    }));
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, calls, server)
}

async fn install_static_timing_provider(
    state: &ServerState,
    kind: ProviderType,
    app: AppKind,
    profile: &str,
    endpoint: &str,
) -> String {
    let mut stored = stored_provider(
        app,
        kind,
        json!({"apiKey":"synthetic-key","env":{"ANTHROPIC_AUTH_TOKEN":"synthetic-key","ANTHROPIC_API_KEY":"synthetic-key","OPENAI_API_KEY":"synthetic-key","GEMINI_API_KEY":"synthetic-key"},"modelMapping":{"mode":if kind == ProviderType::Gemini { "passthrough" } else { "single" },"upstreamModel":"fixture-model"},"testRuntimeEndpoint":endpoint}),
        None,
    );
    stored.resource.profile_id =
        Some(crate::domain::providers::registry::ProfileId::parse(profile).unwrap());
    stored.resource.profile_schema_revision = Some(1);
    if kind == ProviderType::ClaudeAuth {
        stored.resource.custom_binding =
            Some(crate::domain::providers::registry::CustomBindingInput {
                upstream_protocol:
                    crate::domain::providers::registry::UpstreamProtocol::AnthropicMessages,
                auth_scheme: crate::domain::providers::registry::AuthScheme::Bearer,
            });
        stored.provider.settings_config["env"]["ANTHROPIC_BASE_URL"] = json!(endpoint);
        stored.provider.settings_config["modelMapping"]["mode"] = json!("passthrough");
    }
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
        .override_provider_runtime_endpoint_for_test(app, &id, endpoint.to_string())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn r5_timing_static_provider_types_observe_all_four_protocols_in_real_forwarding() {
    let (endpoint, calls, server) = r5_timing_protocol_fixture().await;
    let cases = [
        (
            ProviderType::Claude,
            AppKind::Claude,
            "claude.anthropic_api_key",
        ),
        (
            ProviderType::ClaudeAuth,
            AppKind::Claude,
            "claude.custom_http",
        ),
        (ProviderType::Codex, AppKind::Codex, "codex.openai_api_key"),
        (
            ProviderType::Gemini,
            AppKind::Gemini,
            "gemini.google_api_key",
        ),
        (ProviderType::Nvidia, AppKind::Claude, "claude.nvidia"),
        (ProviderType::Nvidia, AppKind::Codex, "codex.nvidia"),
        (
            ProviderType::DeepSeekApi,
            AppKind::Claude,
            "claude.deepseek_api",
        ),
        (
            ProviderType::DeepSeekApi,
            AppKind::Codex,
            "codex.deepseek_api",
        ),
        (
            ProviderType::OpenRouter,
            AppKind::Claude,
            "claude.openrouter",
        ),
        (ProviderType::OpenRouter, AppKind::Codex, "codex.openrouter"),
    ];
    let mut expected = 0;
    for (kind, app, profile) in cases {
        let state = forwarder_test_state(&format!("r5-timing-{profile}"));
        let id = install_static_timing_provider(&state, kind, app, profile, &endpoint).await;
        let routes: &[ProxyRoute] = match app {
            AppKind::Claude => &[ProxyRoute::ClaudeMessages],
            AppKind::Codex => &[ProxyRoute::CodexChatCompletions, ProxyRoute::CodexResponses],
            AppKind::Gemini => &[ProxyRoute::Gemini],
        };
        for &route in routes {
            for streaming in [false, true] {
                let (path, body) = r5_timing_input(route, "fixture-model", streaming);
                let (response, timing) = r5_timing_forward(
                    state.clone(),
                    route,
                    id.clone(),
                    path,
                    HeaderMap::new(),
                    body,
                )
                .await;
                assert_eq!(
                    response.status(),
                    StatusCode::OK,
                    "{profile} {route:?} {streaming}"
                );
                let bytes = collect_response_body(response).await;
                assert!(
                    String::from_utf8_lossy(&bytes).contains("hello"),
                    "{profile} {route:?} {streaming}"
                );
                drop(bytes);
                r5_timing_assert_delivery(&timing, kind.as_str(), "complete").await;
                expected += 1;
            }
        }
        if kind == ProviderType::Gemini
            || kind == ProviderType::Claude
            || kind == ProviderType::ClaudeAuth
        {
            let (route, path) = if kind == ProviderType::Gemini {
                (
                    ProxyRoute::Gemini,
                    Some("models/fixture-model:countTokens".into()),
                )
            } else {
                (ProxyRoute::ClaudeCountTokens, None)
            };
            let (_, body) = r5_timing_input(
                if kind == ProviderType::Gemini {
                    ProxyRoute::Gemini
                } else {
                    ProxyRoute::ClaudeMessages
                },
                "fixture-model",
                false,
            );
            let (response, timing) = r5_timing_forward(
                state.clone(),
                route,
                id.clone(),
                path,
                HeaderMap::new(),
                body,
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = collect_response_body(response).await;
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                value[if kind == ProviderType::Gemini {
                    "totalTokens"
                } else {
                    "input_tokens"
                }],
                0
            );
            drop(bytes);
            r5_timing_assert_delivery(&timing, kind.as_str(), "complete").await;
            expected += 1;
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), expected);
    server.abort();
}

#[tokio::test]
async fn r5_timing_kimi_and_agy_cover_all_declared_app_surfaces() {
    let (endpoint, calls, server) = r5_timing_protocol_fixture().await;
    let mut expected = 0;
    for kind in [ProviderType::KimiCode, ProviderType::AgyOAuth] {
        let state = forwarder_test_state(&format!("r5-timing-{}", kind.as_str()));
        let id = if kind == ProviderType::KimiCode {
            install_kimi_replay_test_provider(&state, "r5-timing-kimi", endpoint.clone())
                .await
                .0
        } else {
            install_gemini_v1internal_test_provider(
                &state,
                "r5-timing",
                endpoint.clone(),
                "http://127.0.0.1:9/token".into(),
                true,
            )
            .await
            .0
        };
        let base = state.providers.read().await.providers[0].clone();
        let apps: &[AppKind] = if kind == ProviderType::KimiCode {
            &[AppKind::Claude, AppKind::Codex]
        } else {
            &[AppKind::Claude, AppKind::Gemini]
        };
        let profiles: Vec<_> = apps
            .iter()
            .map(|&app| {
                let mut stored = base.clone();
                stored.app = app;
                stored.resource.profile_id = Some(
                    crate::domain::providers::registry::ProfileId::parse(format!(
                        "{}.{}",
                        app.as_str(),
                        if kind == ProviderType::KimiCode {
                            "kimi_code"
                        } else {
                            "antigravity_cli"
                        }
                    ))
                    .unwrap(),
                );
                stored
            })
            .collect();
        let mut providers = ProviderStore {
            providers: profiles,
            ..Default::default()
        };
        providers
            .rebuild_runtime_index(&state.accounts_snapshot().await)
            .unwrap();
        state.replace_provider_store_for_test(providers).await;
        for &app in apps {
            state
                .override_provider_runtime_endpoint_for_test(app, &id, endpoint.clone())
                .await
                .unwrap();
            let routes: &[ProxyRoute] = match app {
                AppKind::Claude => &[ProxyRoute::ClaudeMessages],
                AppKind::Codex => &[ProxyRoute::CodexChatCompletions, ProxyRoute::CodexResponses],
                AppKind::Gemini => &[ProxyRoute::Gemini],
            };
            for &route in routes {
                for streaming in [false, true] {
                    let (path, body) = r5_timing_input(
                        route,
                        if kind == ProviderType::KimiCode {
                            "kimi-for-coding"
                        } else {
                            "gemini-2.5-pro"
                        },
                        streaming,
                    );
                    let (response, timing) = r5_timing_forward(
                        state.clone(),
                        route,
                        id.clone(),
                        path,
                        HeaderMap::new(),
                        body,
                    )
                    .await;
                    assert_eq!(
                        response.status(),
                        StatusCode::OK,
                        "{} {route:?} {streaming}",
                        kind.as_str()
                    );
                    drop(collect_response_body(response).await);
                    r5_timing_assert_delivery(&timing, kind.as_str(), "complete").await;
                    expected += 1;
                }
            }
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), expected);
    server.abort();
}

async fn r5_timing_install_trae(
    state: &ServerState,
    kind: ProviderType,
    app: AppKind,
    endpoint: &str,
) -> String {
    let endpoint = endpoint.to_string();
    state.mutate_accounts_immediate(move |accounts| {
        accounts.upsert(serde_json::from_value(json!({"id":"r5-trae-account","providerType":kind.as_str(),"authIdentityGeneration":1,"tokenRefreshGeneration":1,"accessToken":"synthetic-access","refreshToken":"synthetic-refresh","tokenType":crate::domain::trae::TraeProtocol::for_provider(kind).unwrap().token_type(),"expiresAt":i64::MAX/2,"profile":{"uid":"fixture-uid","enterpriseId":"","machineId":"fixture-machine","deviceId":"fixture-device"},"raw":{"testTraeAgentOrigin":endpoint,"testTraeOAuthOrigin":endpoint,"testTraeBillingOrigin":"http://127.0.0.1:9"}})).unwrap());
    }).await.unwrap();
    let mut stored = stored_provider(
        app,
        kind,
        json!({"modelMapping":{"mode":"passthrough"}}),
        Some("r5-trae-account"),
    );
    let id = stored.provider.id.clone();
    stored.resource.profile_id = Some(
        crate::domain::providers::registry::ProfileId::parse(format!(
            "{}.{}",
            app.as_str(),
            kind.as_str()
        ))
        .unwrap(),
    );
    stored.resource.profile_schema_revision = Some(1);
    stored.resource.revision = 1;
    let mut providers = ProviderStore {
        providers: vec![stored],
        ..Default::default()
    };
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(providers).await;
    id
}

#[tokio::test]
async fn r5_timing_trae_three_rails_cover_four_routes_without_counting_queue_frames() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let app=axum::Router::new().fallback(axum::routing::post(move |uri:axum::http::Uri| {
        let calls=observed.clone();async move {
            if uri.path()==crate::domain::trae::TRAE_MODEL_DETAIL_PATH {
                return axum::Json(json!({"config_info_list":[{"config_name":"DeepSeek-V4-Pro-Official","display_config":{"display_name":"DeepSeek V4 Pro"}}]})).into_response();
            }
            if uri.path()=="/api/ide/v1/model_list" { return axum::Json(json!({"model_configs":[{"model_name":"DeepSeek-V4-Pro-Official"}]})).into_response(); }
            calls.fetch_add(1,Ordering::SeqCst);
            ([(CONTENT_TYPE,"text/event-stream")],"event: progress_notice\ndata: \"Processing_InQueue\"\n\nevent: output\ndata: {\"response\":\"hello\"}\n\nevent: token_usage\ndata: {\"prompt_tokens\":1,\"completion_tokens\":1}\n\nevent: done\ndata: {\"finish_reason\":\"stop\"}\n\n").into_response()
        }
    }));
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    for kind in [
        ProviderType::TraeSolo,
        ProviderType::TraeRaw,
        ProviderType::TraeIntl,
    ] {
        for route in [
            ProxyRoute::ClaudeMessages,
            ProxyRoute::CodexResponses,
            ProxyRoute::CodexChatCompletions,
        ] {
            let state = forwarder_test_state(&format!("r5-timing-{}-{route:?}", kind.as_str()));
            let id = r5_timing_install_trae(&state, kind, route.app(), &endpoint).await;
            for streaming in [false, true] {
                let (path, body) = r5_timing_input(route, "DeepSeek-V4-Pro-Official", streaming);
                let (response, timing) = r5_timing_forward(
                    state.clone(),
                    route,
                    id.clone(),
                    path,
                    HeaderMap::new(),
                    body,
                )
                .await;
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = collect_response_body(response).await;
                assert!(String::from_utf8_lossy(&bytes).contains("hello"));
                drop(bytes);
                r5_timing_assert_delivery(&timing, kind.as_str(), "complete").await;
            }
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), 18);
    server.abort();
}

#[tokio::test]
async fn r5_timing_deepseek_completion_observes_json_and_sse_with_existing_pow_and_scope() {
    for streaming in [false, true] {
        let (address, observed, server) =
            spawn_deepseek_session_fixture(DeepSeekSessionFixtureMode::RebuildCachedSession).await;
        let state = forwarder_test_state(&format!("r5-timing-deepseek-{streaming}"));
        let (id, _) = install_deepseek_forwarder_test_provider(
            &state,
            "r5-timing",
            format!("http://{address}"),
        )
        .await;
        let share = "r5-timing-deepseek-share";
        install_antigravity_test_share(
            &state,
            share,
            AppKind::Claude,
            ProviderType::DeepSeekAccount,
            &id,
        )
        .await;
        for repaired in [false, true] {
            let (response, timing) = r5_timing_forward(
                state.clone(),
                ProxyRoute::ClaudeMessages,
                id.clone(),
                None,
                deepseek_forwarder_headers(share, "r5-timing-client-session"),
                deepseek_forwarder_request(streaming),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            drop(collect_response_body(response).await);
            r5_timing_assert_delivery(&timing, "deepseek_account", "complete").await;
            let current = timing.get().unwrap();
            let request = current.request().snapshot();
            let attempt = current.attempt_snapshot();
            if repaired {
                assert!(request["waitsMs"]["retry"].as_f64().unwrap() > 0.0);
                // The request includes the rejected completion's headers;
                // the final attempt contains only the replacement completion.
                assert!(
                    request["waitsMs"]["headers"].as_f64().unwrap()
                        > attempt["waitsMs"]["headers"].as_f64().unwrap(),
                    "request={request} attempt={attempt}"
                );
            } else {
                assert_eq!(request["waitsMs"]["retry"], 0.0);
            }
        }
        assert_eq!(observed.session_requests.load(Ordering::SeqCst), 2);
        assert_eq!(observed.pow_requests.load(Ordering::SeqCst), 3);
        assert_eq!(observed.completion_requests.load(Ordering::SeqCst), 3);
        server.abort();
    }
}

#[tokio::test]
async fn r5_timing_kimi_real_header_cancellation_and_http_failure_release_owners() {
    for cancel in [false, true] {
        let ready = Arc::new(tokio::sync::Notify::new());
        let observed = ready.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let observed_calls = calls.clone();
        let app = axum::Router::new().fallback(axum::routing::post(move || {
            let ready = observed.clone();
            let calls = observed_calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                ready.notify_one();
                if cancel {
                    std::future::pending::<()>().await;
                }
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    axum::Json(
                        json!({"error":{"type":"server_error","message":"synthetic failure"}}),
                    ),
                )
            }
        }));
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let state = forwarder_test_state(&format!("r5-timing-kimi-failure-{cancel}"));
        let (id, _) =
            install_kimi_replay_test_provider(&state, "r5-timing-failure", endpoint).await;
        let attempt = claude_timing_attempt(&state, ProxyRoute::ClaudeMessages, &id).await;
        let slot = attempt.timing.clone();
        let task = tokio::spawn(forward_with_attempt(
            state,
            ProxyRoute::ClaudeMessages,
            None,
            HeaderMap::new(),
            kimi_seed_request(false),
            attempt,
        ));
        tokio::time::timeout(Duration::from_secs(2), ready.notified())
            .await
            .unwrap();
        if cancel {
            task.abort();
            assert!(task.await.unwrap_err().is_cancelled());
        } else {
            match task.await.unwrap() {
                Ok(response) => {
                    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
                    drop(collect_response_body(response).await);
                }
                Err(error) => assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR),
            }
        }
        let timing = slot.get().unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while timing.request().snapshot()["milestonesMs"]["owner_released"].is_null() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let snapshot = timing.request().snapshot();
        assert_eq!(snapshot["providerType"], "kimi_code");
        assert_eq!(
            snapshot["result"],
            if cancel { "cancelled" } else { "failed" }
        );
        assert!(snapshot["milestonesMs"]["first_semantic"].is_null());
        if cancel {
            assert!(snapshot["milestonesMs"]["headers"].is_null());
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}

#[test]
fn r5_resource_runtime_capacity_is_503_and_never_authentication_recovery() {
    let error = TraeRuntimeError::Capacity;
    assert!(!error.is_authentication_failure());
    assert_eq!(
        trae_runtime_error_to_proxy_error(error).status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        deepseek_upstream_error_to_proxy_error(DeepSeekUpstreamError::RuntimeCapacity).status,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn r5_timing_agy_native_count_tokens_is_semantic_without_discovery() {
    let (address, _, loads, server) = spawn_gemini_count_tokens_upstream(0, false).await;
    let state = forwarder_test_state("r5-timing-gemini-cli-count");
    let (id, _) = install_gemini_v1internal_test_provider(
        &state,
        "r5-timing-count",
        format!("http://{address}"),
        "http://127.0.0.1:9/token".into(),
        false,
    )
    .await;
    let (response, timing) = r5_timing_forward(
        state,
        ProxyRoute::Gemini,
        id,
        Some("models/gemini-2.5-pro:countTokens".into()),
        HeaderMap::new(),
        Bytes::from_static(br#"{"contents":[{"role":"user","parts":[{"text":"hello"}]}]}"#),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    drop(collect_response_body(response).await);
    r5_timing_assert_delivery(&timing, "agy_oauth", "complete").await;
    assert_eq!(loads.load(Ordering::SeqCst), 0);
    server.abort();
}

#[tokio::test]
async fn r5_timing_copilot_native_chat_endpoint_covers_four_downstream_routes() {
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::CodexResponses,
    ] {
        for streaming in [false, true] {
            let fixture = if streaming {
                CopilotInferenceFixture::StreamTool
            } else {
                CopilotInferenceFixture::NonStreamTool
            };
            let (address, probe, server) = spawn_copilot_upstream(fixture, 0).await;
            let state =
                forwarder_test_state(&format!("r5-timing-copilot-chat-{route:?}-{streaming}"));
            let (id, _) = install_copilot_test_provider(
                &state,
                "r5-timing-copilot-chat",
                route.app(),
                format!("http://{address}"),
                format!("http://{address}/token"),
            )
            .await;
            let (path, bytes) = r5_timing_input(route, "gpt-5.5", streaming);
            let mut input: Value = serde_json::from_slice(&bytes).unwrap();
            input["tools"] = match route {
                ProxyRoute::ClaudeMessages => {
                    json!([{"name":"lookup_weather","input_schema":{"type":"object","properties":{"city":{"type":"string"}}}}])
                }
                ProxyRoute::CodexResponses => {
                    json!([{"type":"function","name":"lookup_weather","parameters":{"type":"object","properties":{"city":{"type":"string"}}}}])
                }
                ProxyRoute::Gemini => {
                    json!([{"functionDeclarations":[{"name":"lookup_weather","parameters":{"type":"object","properties":{"city":{"type":"string"}}}}]}])
                }
                _ => {
                    json!([{"type":"function","function":{"name":"lookup_weather","parameters":{"type":"object","properties":{"city":{"type":"string"}}}}}])
                }
            };
            let (response, timing) = r5_timing_forward(
                state,
                route,
                id,
                path,
                HeaderMap::new(),
                Bytes::from(input.to_string()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            let output = collect_response_body(response).await;
            let text = String::from_utf8_lossy(&output);
            assert!(
                text.contains("lookup_weather"),
                "{route:?} {streaming}: {text}"
            );
            assert!(
                !text.contains("\"error\":"),
                "{route:?} {streaming}: {text}"
            );
            drop(output);
            r5_timing_assert_delivery(&timing, "github_copilot", "complete").await;
            assert_eq!(probe.inference_requests.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}

#[tokio::test]
async fn r5_timing_web_local_count_has_semantic_delivery_and_no_upstream_send() {
    for driver in ["grok", "perplexity"] {
        let state = forwarder_test_state(&format!("r5-timing-web-count-{driver}"));
        let execution = install_web_session_forwarder_test_provider(
            &state,
            AppKind::Claude,
            driver,
            "http://127.0.0.1:9".into(),
            1,
        )
        .await;
        let (response, slot) = r5_timing_forward(
            state,
            ProxyRoute::ClaudeCountTokens,
            execution.stored.provider.id.clone(),
            None,
            HeaderMap::new(),
            Bytes::from_static(
                br#"{"model":"client-alias","messages":[{"role":"user","content":"hello"}]}"#,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        drop(collect_response_body(response).await);
        let timing = slot.get().unwrap();
        let snapshot = timing.request().snapshot();
        assert_eq!(
            snapshot["providerType"],
            if driver == "grok" {
                "grok_web_session"
            } else {
                "perplexity_web_session"
            }
        );
        assert_eq!(snapshot["result"], "complete");
        for phase in [
            "admission",
            "first_semantic",
            "terminal",
            "http_body_handoff",
            "owner_released",
        ] {
            assert!(snapshot["milestonesMs"][phase].is_number(), "{snapshot}");
        }
        for phase in [
            "send_started",
            "headers",
            "upstream_write_completed",
            "downstream_write_completed",
        ] {
            assert!(snapshot["milestonesMs"][phase].is_null(), "{snapshot}");
        }
    }
}

#[tokio::test]
async fn copilot_chat_tool_ids_and_late_usage_reach_messages_and_gemini() {
    for route in [ProxyRoute::ClaudeMessages] {
        for truncated in [false, true] {
            let (address, probe, server) =
                spawn_copilot_upstream(CopilotInferenceFixture::ParallelTools { truncated }, 0)
                    .await;
            let state = forwarder_test_state(&format!("copilot-parallel-{route:?}-{truncated}"));
            let (id, _) = install_copilot_test_provider(
                &state,
                "copilot-parallel",
                route.app(),
                format!("http://{address}"),
                format!("http://{address}/token"),
            )
            .await;
            let (path, bytes) = r5_timing_input(route, "gpt-5.5", true);
            let mut input: Value = serde_json::from_slice(&bytes).unwrap();
            input["tools"] = if route == ProxyRoute::ClaudeMessages {
                json!([{"name":"lookup","input_schema":{"type":"object"}}])
            } else {
                json!([{"functionDeclarations":[{"name":"lookup","parameters":{"type":"object"}}]}])
            };
            let (response, _) = r5_timing_forward(
                state.clone(),
                route,
                id,
                path,
                HeaderMap::new(),
                Bytes::from(input.to_string()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK);
            let events = r8_sse_payloads(&collect_response_body(response).await);
            assert!(
                events.iter().all(|event| event.get("error").is_none()),
                "{events:?}"
            );
            let mut calls = Vec::new();
            if route == ProxyRoute::ClaudeMessages {
                for block in events
                    .iter()
                    .filter(|event| event["content_block"]["type"] == "tool_use")
                {
                    let fragments: String = events
                        .iter()
                        .filter(|e| e["index"] == block["index"])
                        .filter_map(|e| e["delta"]["partial_json"].as_str())
                        .collect();
                    calls.push((
                        block["content_block"]["id"].clone(),
                        serde_json::from_str::<Value>(&fragments).unwrap(),
                    ));
                }
                let terminal: Vec<_> = events
                    .iter()
                    .filter(|e| e["type"] == "message_delta")
                    .collect();
                assert_eq!(terminal.len(), 1);
                assert_eq!(
                    terminal[0]["delta"]["stop_reason"],
                    if truncated { "max_tokens" } else { "tool_use" }
                );
                assert_eq!(terminal[0]["usage"]["output_tokens"], 3);
                assert_eq!(events.last().unwrap()["type"], "message_stop");
            } else {
                for part in events
                    .iter()
                    .filter_map(|e| e.pointer("/candidates/0/content/parts")?.as_array())
                    .flatten()
                {
                    if let Some(call) = part.get("functionCall") {
                        calls.push((call["id"].clone(), call["args"].clone()));
                    }
                }
                let terminal: Vec<_> = events
                    .iter()
                    .filter(|e| e.pointer("/candidates/0/finishReason").is_some())
                    .collect();
                assert_eq!(terminal.len(), 1);
                assert_eq!(
                    terminal[0]["candidates"][0]["finishReason"],
                    if truncated { "MAX_TOKENS" } else { "STOP" }
                );
                assert_eq!(terminal[0]["usageMetadata"]["candidatesTokenCount"], 3);
            }
            let expected = if truncated {
                vec![]
            } else {
                vec![
                    (json!("call_a"), json!({"v":1})),
                    (json!("call_b"), json!({"v":2})),
                ]
            };
            assert_eq!(calls, expected, "{route:?}");
            assert_eq!(probe.inference_requests.load(Ordering::SeqCst), 1);
            let usage = state.usage_snapshot().await;
            assert_eq!(usage.logs.last().unwrap().output_tokens, Some(3));
            server.abort();
        }
    }
}

#[tokio::test]
async fn copilot_catalog_chat_terminal_and_tool_names_reach_each_bridge() {
    use ChatToolCase::*;
    for route in [ProxyRoute::ClaudeMessages, ProxyRoute::CodexResponses] {
        for case in [Split, Conflict, Missing, AfterStop, ChangedId] {
            let (address, probe, server) =
                spawn_copilot_upstream(CopilotInferenceFixture::ChatContract(case), 0).await;
            let label = format!("copilot-catalog-{route:?}-{case:?}");
            let state = forwarder_test_state(&label);
            let (id, _) = install_copilot_test_provider(
                &state,
                &label,
                route.app(),
                format!("http://{address}"),
                format!("http://{address}/token"),
            )
            .await;
            let (path, body) = r5_timing_input(route, "gpt-5.5", true);
            let mut input: Value = serde_json::from_slice(&body).unwrap();
            input["tools"] = chat_contract_tools(route);
            let response = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id,
                path,
                HeaderMap::new(),
                Bytes::from(input.to_string()),
            ))
            .await
            .unwrap();
            assert_chat_contract(&state, response, route, case).await;
            assert_eq!(probe.inference_requests.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}

#[tokio::test]
async fn public_gemini_observes_generation_outcomes_and_keeps_native_reasons() {
    for reason in [
        "STOP",
        "MAX_TOKENS",
        "SAFETY",
        "LANGUAGE",
        "IMAGE_RECITATION",
        "IMAGE_PROHIBITED_CONTENT",
        "MODEL_ARMOR",
        "IMAGE_OTHER",
        "MALFORMED_FUNCTION_CALL",
        "TOO_MANY_TOOL_CALLS",
        "MISSING_THOUGHT_SIGNATURE",
        "NO_IMAGE",
        "no_finish",
        "unfinished_candidate",
        "prompt_refusal",
        "count_tokens",
    ] {
        let test_empty = matches!(
            reason,
            "SAFETY"
                | "LANGUAGE"
                | "IMAGE_RECITATION"
                | "IMAGE_PROHIBITED_CONTENT"
                | "MODEL_ARMOR"
                | "IMAGE_OTHER"
        );
        for &has_text in if test_empty {
            &[true, false][..]
        } else {
            &[true][..]
        } {
            for stream in [false, true] {
                if stream && reason == "count_tokens" {
                    continue;
                }
                let label = format!("key-{reason}-{has_text}-{stream}");
                let state = forwarder_test_state(&label);
                let calls = Arc::new(AtomicUsize::new(0));
                let count = calls.clone();
                let router=axum::Router::new().fallback(axum::routing::post(move |uri:axum::http::Uri| {
                let path=uri.path().to_owned();
                let calls=count.clone();
                async move {
                    calls.fetch_add(1,Ordering::SeqCst);
                    assert!(!path.contains("v1internal"));
                    let mut value=json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"already visible"}]}}],"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":3,"totalTokenCount":10}});
                    if !has_text {
                        value["candidates"][0]["content"]["parts"]=json!([]);
                    }
                    match reason {
                        "no_finish" => (),
                        "unfinished_candidate" => {
                            value["candidates"][0]["finishReason"]=json!("STOP");
                            value["candidates"].as_array_mut().unwrap().push(json!({"index":1,"content":{"parts":[{"text":"partial"}]}}));
                        }
                        "prompt_refusal" => { value.as_object_mut().unwrap().remove("candidates"); value["promptFeedback"]=json!({"blockReason":"SAFETY"}); }
                        "count_tokens" => {assert!(path.ends_with(":countTokens"));value=json!({"totalTokens":7});}
                        _ => value["candidates"][0]["finishReason"]=json!(reason),
                    }
                    if stream {
                        Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from(format!("data: {value}\n\n"))).unwrap()
                    } else { axum::Json(value).into_response() }
                }
            }));
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let endpoint = format!("http://{}", listener.local_addr().unwrap());
                let srv = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
                let id = install_public_gemini_fixture(&state, endpoint).await;
                let (mut path, body) = r5_timing_input(ProxyRoute::Gemini, "fixture-model", stream);
                if reason == "count_tokens" {
                    path = Some("models/fixture-model:countTokens".to_owned());
                }
                let result = Box::pin(forward_for_test_surface(
                    state.clone(),
                    ProxyRoute::Gemini,
                    id,
                    path,
                    HeaderMap::new(),
                    body,
                ))
                .await;
                let resp = result.unwrap();
                let missing = matches!(reason, "no_finish" | "unfinished_candidate")
                    || (!has_text && reason == "IMAGE_OTHER");
                let failed = matches!(
                    reason,
                    "MALFORMED_FUNCTION_CALL"
                        | "TOO_MANY_TOOL_CALLS"
                        | "MISSING_THOUGHT_SIGNATURE"
                        | "NO_IMAGE"
                );
                assert_eq!(
                    resp.status(),
                    if failed || (missing && !stream) {
                        StatusCode::BAD_GATEWAY
                    } else {
                        StatusCode::OK
                    },
                    "{label}"
                );
                let bytes = collect_response_body(resp).await;
                let body = String::from_utf8_lossy(&bytes);
                if failed || test_empty || matches!(reason, "STOP" | "MAX_TOKENS") {
                    assert!(body.contains(reason), "{label} {body}");
                }
                if missing && stream {
                    assert_eq!(body.contains("already visible"), has_text, "{label}");
                    assert_eq!(
                        body.matches(r#""status":"UNAVAILABLE""#).count(),
                        1,
                        "{body}"
                    );
                }
                if test_empty && !missing {
                    assert!(!body.contains("UNAVAILABLE"), "{label} {body}");
                }
                if reason == "count_tokens" {
                    assert_eq!(
                        serde_json::from_slice::<Value>(&bytes).unwrap()["totalTokens"],
                        7
                    );
                } else {
                    let usage = state.usage_snapshot().await;
                    assert_eq!(usage.logs.len(), 1, "{label}");
                    let log = &usage.logs[0];
                    assert_eq!(
                        log.status_code,
                        if failed || missing { 502 } else { 200 },
                        "{label}"
                    );
                    assert_eq!(log.total_tokens, Some(10), "{label}");
                    assert_eq!(
                        log.stream_status.as_deref(),
                        Some(if missing && stream {
                            "transform_error"
                        } else if failed || missing {
                            "provider_failed"
                        } else if reason == "MAX_TOKENS" {
                            "incomplete"
                        } else {
                            "completed"
                        }),
                        "{label}"
                    );
                }
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                srv.abort();
            }
        }
    }
}

async fn install_public_gemini_fixture(state: &ServerState, endpoint: String) -> String {
    install_native_gemini_fixture(state, endpoint, false).await
}

async fn install_native_gemini_fixture(
    state: &ServerState,
    endpoint: String,
    custom: bool,
) -> String {
    let app = AppKind::Gemini;
    let mut stored = stored_provider(
        app,
        ProviderType::Gemini,
        json!({"apiKey":"synthetic-google","env":{"GEMINI_API_KEY":"synthetic-google"},"modelMapping":{"mode":"passthrough"},"testRuntimeEndpoint":endpoint}),
        None,
    );
    stored.resource.profile_id = Some(
        crate::domain::providers::registry::ProfileId::parse(if custom {
            "gemini.custom_http"
        } else {
            "gemini.google_api_key"
        })
        .unwrap(),
    );
    if custom {
        stored.resource.custom_binding = Some(
            serde_json::from_value(
                json!({"upstreamProtocol":"gemini_native","authScheme":"api_key"}),
            )
            .unwrap(),
        );
    }
    stored.resource.profile_schema_revision = Some(1);
    let id = stored.provider.id.clone();
    let mut ps = ProviderStore {
        providers: vec![stored],
        ..Default::default()
    };
    ps.rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(ps).await;
    state
        .override_provider_runtime_endpoint_for_test(app, &id, endpoint)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn public_gemini_delivers_prefix_before_abnormal_finish_or_missing_terminal() {
    for (reason, prefix_ending, late_lf) in [
        (Some("NO_IMAGE"), "\n\n", ""),
        (None, "\n\n", ""),
        (Some("NO_IMAGE"), "\n\r", "\n"),
        (None, "\r\n\r", ""),
    ] {
        let release = Arc::new(tokio::sync::Notify::new());
        let gate = release.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let router=axum::Router::new().fallback(axum::routing::post(move || {
            count.fetch_add(1,Ordering::SeqCst);
            let gate=gate.clone();
            async move {
                let body=async_stream::stream! {
                    let prefix=json!({"candidates":[{"index":0,"content":{"parts":[{"text":"read-first"}]}}],"usageMetadata":{"promptTokenCount":7}});
                    yield Ok::<Bytes,std::io::Error>(Bytes::from(format!("data: {prefix}{prefix_ending}")));
                    gate.notified().await;
                    let mut end=json!({"usageMetadata":{"candidatesTokenCount":3,"totalTokenCount":10}});
                    if let Some(reason)=reason {end["candidates"]=json!([{"index":0,"finishReason":reason}]);}
                    yield Ok(Bytes::from(format!("{late_lf}data: {end}\n\n")));
                };
                Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from_stream(body)).unwrap()
            }
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let state = forwarder_test_state("public-key-gated");
        let id = install_public_gemini_fixture(&state, origin).await;
        let (path, input) = r5_timing_input(ProxyRoute::Gemini, "fixture-model", true);
        let response = tokio::time::timeout(
            Duration::from_secs(5),
            Box::pin(forward_for_test_surface(
                state.clone(),
                ProxyRoute::Gemini,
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
        let prefix = tokio::time::timeout(Duration::from_secs(5), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(String::from_utf8_lossy(&prefix).contains("read-first"));
        release.notify_one();
        let mut tail = Vec::new();
        while let Some(bytes) = stream.next().await {
            tail.extend_from_slice(&bytes.unwrap());
        }
        let tail = String::from_utf8_lossy(&tail);
        assert_eq!(
            tail.matches(reason.unwrap_or("UNAVAILABLE")).count(),
            1,
            "{tail}"
        );
        let usage = state.usage_snapshot().await;
        assert_eq!(usage.logs.len(), 1);
        let log = &usage.logs[0];
        assert_eq!(
            (
                log.status_code,
                log.raw_input_tokens,
                log.output_tokens,
                log.total_tokens
            ),
            (502, Some(7), Some(3), Some(10))
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }
}

fn assert_line_ending_delivery(bytes: &[u8], route: ProxyRoute, streaming: bool, text: &str) {
    assert!(std::str::from_utf8(bytes).unwrap().contains(text));
    let values: Vec<Value> = if streaming {
        let mut decoder = crate::proxy::sse_transport::SseEventDecoder::new(1024 * 1024);
        let mut events = decoder.push(bytes).unwrap();
        events.extend(decoder.finish().unwrap());
        events
            .into_iter()
            .filter(|event| event.has_data && event.data != b"[DONE]")
            .map(|event| serde_json::from_slice(&event.data).unwrap())
            .collect()
    } else {
        vec![serde_json::from_slice(bytes).unwrap()]
    };
    let (pointer, reason) = match (route, streaming) {
        (ProxyRoute::ClaudeMessages, true) => ("/type", "message_stop"),
        (ProxyRoute::ClaudeMessages, false) => ("/stop_reason", "end_turn"),
        (ProxyRoute::CodexResponses, true) => ("/type", "response.completed"),
        (ProxyRoute::CodexChatCompletions, _) => ("/choices/0/finish_reason", "stop"),
        (ProxyRoute::Gemini, _) => ("/candidates/0/finishReason", "STOP"),
        _ => unreachable!(),
    };
    assert_eq!(
        values
            .iter()
            .filter(|v| v.pointer(pointer).and_then(Value::as_str) == Some(reason))
            .count(),
        1,
        "{route:?} {values:?}"
    );
}

async fn assert_line_ending_accounting(state: &ServerState, tokens: u64) {
    let usage = state.usage_snapshot().await;
    assert_eq!(usage.logs.len(), 1);
    assert_eq!(
        (usage.logs[0].status_code, usage.logs[0].total_tokens),
        (200, Some(tokens))
    );
    let shares = state.shares.read().await;
    let share = &shares.shares[0];
    assert_eq!((share.requests_count, share.tokens_used), (1, tokens));
}

#[tokio::test]
async fn sse_line_endings_preserve_static_provider_output_and_usage() {
    for ending in SseTestEnding::ALL {
        let (endpoint, calls, server) = timing_protocol_fixture_with_ending(ending).await;
        for (kind, profile, route) in [
            (
                ProviderType::Claude,
                "claude.anthropic_api_key",
                ProxyRoute::ClaudeMessages,
            ),
            (
                ProviderType::Codex,
                "codex.openai_api_key",
                ProxyRoute::CodexResponses,
            ),
            (
                ProviderType::Codex,
                "codex.openai_api_key",
                ProxyRoute::CodexChatCompletions,
            ),
            (
                ProviderType::Gemini,
                "gemini.google_api_key",
                ProxyRoute::Gemini,
            ),
            (
                ProviderType::Nvidia,
                "claude.nvidia",
                ProxyRoute::ClaudeMessages,
            ),
        ] {
            let app = route.app();
            let state =
                forwarder_test_state(&format!("static-lines-{ending:?}-{profile}-{route:?}"));
            let id = install_static_timing_provider(&state, kind, app, profile, &endpoint).await;
            install_antigravity_test_share(&state, "lines", app, kind, &id).await;
            let before = calls.load(Ordering::SeqCst);
            let (path, body) = r5_timing_input(route, "fixture-model", true);
            let response = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id,
                path,
                antigravity_share_headers("lines"),
                body,
            ))
            .await
            .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::OK,
                "{ending:?} {profile} {route:?}"
            );
            let bytes = collect_response_body(response).await;
            assert_line_ending_delivery(&bytes, route, true, "hello");
            if kind == ProviderType::Claude {
                assert_eq!(
                    bytes.as_slice(),
                    ending
                        .encode(format!("{CLAUDE_TIMING_CONTENT}{CLAUDE_TIMING_TERMINAL}"))
                        .as_bytes()
                );
            }
            assert_line_ending_accounting(&state, 2).await;
            assert_eq!(calls.load(Ordering::SeqCst) - before, 1);
        }
        server.abort();
    }
}

#[test]
fn sse_line_endings_preserve_split_utf8_multiline_data_and_raw_bytes() {
    for ending in SseTestEnding::ALL {
        let wire = ending
            .encode(": prelude\n\nevent: fixture\ndata: {\"text\":\ndata: \"你好\"}\n\n".into());
        let mut all = Vec::new();
        let mut buffer = Vec::new();
        let mut decoded = Vec::new();
        let mut inspect = |event: &str| {
            if let Some(payload) = sse_patch_payload(event) {
                decoded.push(serde_json::from_str::<Value>(&payload).unwrap());
            }
            event.to_owned()
        };
        for byte in wire.as_bytes().chunks(1) {
            all.extend_from_slice(&patch_sse_blocks(&mut buffer, byte, false, &mut inspect));
        }
        all.extend_from_slice(&patch_sse_blocks(&mut buffer, &[], true, inspect));
        assert_eq!(decoded, [json!({"text":"你好"})]);
        assert_eq!(all, wire.as_bytes());
        assert!(buffer.is_empty());
    }
}

#[tokio::test]
async fn gemini_finished_candidate_rejects_late_content_on_four_ingresses() {
    for (late, marker, legal) in [
        (
            json!({"candidates":[{"index":0,"content":{"parts":[{"text":"late-text"}]}}]}),
            "late-text",
            false,
        ),
        (
            json!({"candidates":[{"index":0,"finishReason":"MAX_TOKENS"}]}),
            "MAX_TOKENS",
            false,
        ),
        (
            json!({"candidates":[{"index":1,"content":{"parts":[{"text":"second-candidate"}]},"finishReason":"STOP"}]}),
            "second-candidate",
            true,
        ),
        (
            json!({"usageMetadata":{"promptTokenCount":11,"candidatesTokenCount":7}}),
            "usageMetadata",
            true,
        ),
        (
            json!({"candidates":[{"index":0,"citationMetadata":{"citationSources":[{"uri":"https://example.test/source"}]}}]}),
            "example.test/source",
            true,
        ),
    ] {
        for profile in ["key", "custom", "ide", "agy"] {
            let internal = matches!(profile, "ide" | "agy");
            let gate = Arc::new(tokio::sync::Notify::new());
            let release = gate.clone();
            let calls = Arc::new(AtomicUsize::new(0));
            let sent = calls.clone();
            let late = late.clone();
            let server = axum::Router::new().fallback(axum::routing::post(move || {
            sent.fetch_add(1,Ordering::SeqCst);
            let gate = gate.clone();
            let late = late.clone();
            async move {
                let envelope = move |v: Value| if internal { json!({"response":v}) } else { v };
                let wire = async_stream::stream! {
                    let first = envelope(json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":"delivered-prefix"}]},"finishReason":"STOP"}]}));
                    yield Ok::<Bytes,std::io::Error>(Bytes::from(format!("data: {first}\n\n")));
                    gate.notified().await;
                    let late = envelope(late);
                    yield Ok(Bytes::from(format!("data: {late}\n\n")));
                };
                Response::builder().header(CONTENT_TYPE, "text/event-stream").body(Body::from_stream(wire)).unwrap()
            }
        }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let task = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
            let state = forwarder_test_state(&format!("candidate-late-{profile}"));
            let (id, model) = if internal {
                let rail = if profile == "ide" {
                    ProviderType::AntigravityOAuth
                } else {
                    ProviderType::AgyOAuth
                };
                (
                    install_antigravity_r5_provider(&state, profile, AppKind::Gemini, rail, origin)
                        .await
                        .0,
                    "gemini-3.5-flash-medium",
                )
            } else {
                (
                    install_native_gemini_fixture(&state, origin, profile == "custom").await,
                    "fixture-model",
                )
            };
            let (path, input) = r5_timing_input(ProxyRoute::Gemini, model, true);
            let response = Box::pin(forward_for_test_surface(
                state.clone(),
                ProxyRoute::Gemini,
                id,
                path,
                HeaderMap::new(),
                input,
            ))
            .await
            .unwrap();
            let mut stream = response.into_body().into_data_stream();
            let first = tokio::time::timeout(Duration::from_secs(5), stream.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(
                String::from_utf8_lossy(&first).contains("delivered-prefix"),
                "{profile}"
            );
            release.notify_one();
            let mut tail = Vec::new();
            while let Some(chunk) = stream.next().await {
                tail.extend(chunk.unwrap());
            }
            let tail = String::from_utf8(tail).unwrap();
            let usage = state.usage_snapshot().await;
            let log = usage.logs.last().unwrap();
            assert_eq!(tail.contains(marker), legal, "{profile} {marker}: {tail}");
            if legal {
                assert_eq!(log.status_code, 200, "{profile} {tail}");
                if marker == "usageMetadata" {
                    assert_eq!(
                        (log.raw_input_tokens, log.output_tokens),
                        (Some(11), Some(7))
                    );
                }
            } else {
                super::assert_gemini_stream_error(
                    &tail,
                    502,
                    "UNAVAILABLE",
                    "TOKENSWITCH_STREAM_ERROR",
                );
                assert_eq!(log.status_code, 502, "{profile} {tail}");
            }
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            task.abort();
        }
    }
}

#[tokio::test]
async fn public_gemini_checkpoints_belong_to_one_candidate_and_resume_only_on_request() {
    for custom in [false, true] {
        for streaming in [false, true] {
            for (reason, token_index) in [
                ("STOP", None),
                ("MAX_TOKENS", Some(0)),
                ("CONTINUATION", Some(0)),
                ("CONTINUATION", None),
                ("CONTINUATION", Some(1)),
                ("cancel", Some(0)),
            ] {
                if reason == "cancel" && !streaming {
                    continue;
                }
                let label = format!("public-segment-{custom}-{streaming}-{reason}-{token_index:?}");
                let calls = Arc::new(AtomicUsize::new(0));
                let counted = calls.clone();
                let gate = Arc::new(tokio::sync::Notify::new());
                let release = gate.clone();
                let app = axum::Router::new().fallback(axum::routing::post(move |body: Bytes| {
                    let number = counted.fetch_add(1, Ordering::SeqCst);
                    let release = release.clone();
                    async move {
                        let input: Value = serde_json::from_slice(&body).unwrap();
                        if number > 0 {
                            assert_eq!(input["continuationToken"], "fixture-checkpoint");
                            let next = json!({"candidates":[{"index":0,"content":{"parts":[{"text":"segment-two"}]},"finishReason":"STOP"}]});
                            return if streaming {
                                ([(CONTENT_TYPE,"text/event-stream")],format!("data: {next}\n\n")).into_response()
                            } else { axum::Json(next).into_response() };
                        }
                        let mut first = json!({"index":0,"content":{"parts":[{"text":"segment-one"}]}});
                        if token_index == Some(0) { first["continuationToken"] = json!("fixture-checkpoint"); }
                        let mut candidates = vec![first];
                        if token_index == Some(1) {
                            candidates.push(json!({"index":1,"continuationToken":"other-checkpoint","finishReason":"STOP"}));
                        }
                        if streaming {
                            let prefix = json!({"candidates":candidates,"usageMetadata":{"promptTokenCount":11}});
                            let end = json!({"candidates":[{"index":0,"finishReason":reason}],"usageMetadata":{"candidatesTokenCount":3}});
                            let wire = async_stream::stream! {
                                yield Ok::<_,std::io::Error>(Bytes::from(format!("data: {prefix}\n\n")));
                                release.notified().await;
                                yield Ok(Bytes::from(format!("data: {end}\n\n")));
                            };
                            Response::builder().header(CONTENT_TYPE,"text/event-stream").body(Body::from_stream(wire)).unwrap()
                        } else {
                            candidates[0]["finishReason"] = json!(reason);
                            axum::Json(json!({"candidates":candidates,"usageMetadata":{"promptTokenCount":11,"candidatesTokenCount":3}})).into_response()
                        }
                    }
                }));
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let endpoint = format!("http://{}", listener.local_addr().unwrap());
                let server = tokio::spawn(async move {
                    axum::serve(listener, app).await.unwrap();
                });
                let state = forwarder_test_state(&label);
                let id = install_native_gemini_fixture(&state, endpoint, custom).await;
                let (path, input) = r5_timing_input(ProxyRoute::Gemini, "fixture-model", streaming);
                let resp = Box::pin(forward_for_test_surface(
                    state.clone(),
                    ProxyRoute::Gemini,
                    id.clone(),
                    path.clone(),
                    HeaderMap::new(),
                    input.clone(),
                ))
                .await
                .unwrap();
                let valid = reason != "CONTINUATION" || token_index == Some(0);
                assert_eq!(
                    resp.status().as_u16(),
                    if valid || streaming { 200 } else { 502 },
                    "{label}"
                );
                let bytes = if streaming {
                    let mut stream = resp.into_body().into_data_stream();
                    let prefix = tokio::time::timeout(Duration::from_secs(5), stream.next())
                        .await
                        .unwrap()
                        .unwrap()
                        .unwrap();
                    assert!(
                        String::from_utf8_lossy(&prefix).contains("segment-one"),
                        "{label}"
                    );
                    if reason == "cancel" {
                        drop(prefix);
                        drop(stream);
                        tokio::time::timeout(Duration::from_secs(2), async {
                            loop {
                                let usage = state.usage_snapshot().await;
                                if usage.logs.len() == 1
                                    && usage.logs[0].stream_status.as_deref()
                                        == Some("client_cancelled")
                                {
                                    break;
                                }
                                tokio::task::yield_now().await;
                            }
                        })
                        .await
                        .unwrap();
                        assert_eq!(calls.load(Ordering::SeqCst), 1);
                        server.abort();
                        continue;
                    }
                    gate.notify_one();
                    let mut wire = prefix.to_vec();
                    while let Some(chunk) = stream.next().await {
                        wire.extend(chunk.unwrap());
                    }
                    wire
                } else {
                    collect_response_body(resp).await.to_vec()
                };
                let output = std::str::from_utf8(&bytes).unwrap();
                if valid {
                    assert!(
                        output.contains(reason) && output.contains("segment-one"),
                        "{label} {output}"
                    );
                    assert_eq!(
                        output.contains("fixture-checkpoint"),
                        token_index == Some(0),
                        "{label}"
                    );
                } else if streaming {
                    super::assert_gemini_stream_error(
                        output,
                        502,
                        "UNAVAILABLE",
                        "TOKENSWITCH_STREAM_ERROR",
                    );
                }
                let usage = state.usage_snapshot().await;
                assert_eq!(usage.logs.len(), 1, "{label}");
                let log = &usage.logs[0];
                assert_eq!(
                    (log.status_code, log.raw_input_tokens, log.output_tokens),
                    (if valid { 200 } else { 502 }, Some(11), Some(3)),
                    "{label}"
                );
                if valid {
                    assert_eq!(
                        log.stream_status.as_deref(),
                        Some(if reason == "STOP" {
                            "completed"
                        } else {
                            "incomplete"
                        }),
                        "{label}"
                    );
                }
                assert_eq!(calls.load(Ordering::SeqCst), 1, "{label}");
                if reason == "CONTINUATION" && valid {
                    let mut next: Value = serde_json::from_slice(&input).unwrap();
                    next["continuationToken"] = json!("fixture-checkpoint");
                    let next = Box::pin(forward_for_test_surface(
                        state.clone(),
                        ProxyRoute::Gemini,
                        id,
                        path,
                        HeaderMap::new(),
                        Bytes::from(next.to_string()),
                    ))
                    .await
                    .unwrap();
                    assert_eq!(next.status(), StatusCode::OK);
                    assert!(String::from_utf8_lossy(&collect_response_body(next).await)
                        .contains("segment-two"));
                    assert_eq!(calls.load(Ordering::SeqCst), 2);
                }
                server.abort();
            }
        }
    }
}
