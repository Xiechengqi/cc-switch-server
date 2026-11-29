// Local production-forwarder fixtures; no vendor acceptance is implied.
const KIMI_R7_ACCESS: &str = "e30.eyJ1c2VyX2lkIjoia2ltaS1yZXBsYXktdXNlciJ9.rotated";

fn kimi_r7_business_literal() -> Value {
    json!({"reasoning_effort":42,"thinking":{"type":"disabled"},"max_tokens":0})
}

async fn kimi_r7_profiles(state: &ServerState, label: &str, endpoint: &str) -> String {
    let (id, account_id) = install_kimi_replay_test_provider(state, label, endpoint.into()).await;
    let base = state.providers_snapshot().await.providers[0].clone();
    state
        .mutate_accounts_immediate(|accounts| {
            let account = accounts
                .accounts
                .iter_mut()
                .find(|a| a.id == account_id)
                .unwrap();
            account.raw = Some(json!({"testOAuthTokenUrl":format!("{endpoint}/token")}));
        })
        .await
        .unwrap();
    let mut providers = ProviderStore::default();
    for app in [AppKind::Claude, AppKind::Codex, AppKind::Gemini] {
        let mut stored = base.clone();
        stored.app = app;
        stored.resource.profile_id = Some(
            crate::domain::providers::registry::ProfileId::parse(format!(
                "{}.kimi_code",
                app.as_str()
            ))
            .unwrap(),
        );
        stored.provider.settings_config["modelMapping"] =
            json!({"mode":"single","upstreamModel":"k3"});
        providers.providers.push(stored);
    }
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(providers).await;
    id
}

async fn kimi_r7_fixture(
    recover: bool,
) -> (
    String,
    Arc<StdMutex<Vec<(HeaderMap, Value)>>>,
    Arc<AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    let seen = Arc::new(StdMutex::new(Vec::new()));
    let tokens = Arc::new(AtomicUsize::new(0));
    let (captured, refreshed) = (seen.clone(), tokens.clone());
    let app = axum::Router::new().fallback(axum::routing::post(move |uri:axum::http::Uri, headers:HeaderMap, body:Bytes| {
        let (captured, refreshed) = (captured.clone(), refreshed.clone());
        async move {
            if uri.path()=="/token" {
                refreshed.fetch_add(1,Ordering::SeqCst);
                return axum::Json(json!({"access_token":KIMI_R7_ACCESS,"refresh_token":"kimi-r7-rotated","expires_in":3600,"token_type":"Bearer"})).into_response();
            }
            let body:Value=serde_json::from_slice(&body).unwrap();
            assert!(uri.path().ends_with("messages") || uri.path().ends_with("chat/completions"), "unexpected Kimi path: {uri}");
            captured.lock().unwrap().push((headers.clone(),body.clone()));
            if recover && headers.get("authorization").and_then(|v|v.to_str().ok())!=Some(concat!("Bearer ","e30.eyJ1c2VyX2lkIjoia2ltaS1yZXBsYXktdXNlciJ9.rotated")) {
                return (StatusCode::UNAUTHORIZED,axum::Json(json!({"error":{"message":"expired fixture token"}}))).into_response();
            }
            let streaming=body["stream"]==true;
            let messages=uri.path().ends_with("messages");
            let payload=if streaming {
                if messages { format!("{CLAUDE_TIMING_CONTENT}{CLAUDE_TIMING_TERMINAL}") }
                else { concat!(
                    "data: {\"id\":\"kimi_r7\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hello\"}}]}\n\n",
                    "data: {\"id\":\"kimi_r7\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
                    "data: [DONE]\n\n"
                ).into() }
            } else if messages {
                json!({"id":"kimi_r7","type":"message","role":"assistant","model":"k3","content":[{"type":"text","text":"hello"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}).to_string()
            } else {
                json!({"id":"kimi_r7","object":"chat.completion","model":"k3","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}).to_string()
            };
            Response::builder().header(CONTENT_TYPE,if streaming {"text/event-stream"} else {"application/json"}).body(Body::from(payload)).unwrap()
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, seen, tokens, server)
}

fn kimi_r7_input(route: ProxyRoute, streaming: bool, controls: &Value) -> (Option<String>, Bytes) {
    let (path, body) = r5_timing_input(route, "k3", streaming);
    let mut body: Value = serde_json::from_slice(&body).unwrap();
    for (key, value) in controls.as_object().unwrap() {
        body[key] = value.clone();
    }
    let schema = json!({"type":"object","properties":{"text":{"$ref":"#/$defs/Text"}},"$defs":{"Text":{"type":"string"}},"default":kimi_r7_business_literal()});
    body["tools"] = match route {
        ProxyRoute::ClaudeMessages => json!([{"name":"inspect","input_schema":schema}]),
        ProxyRoute::CodexResponses => {
            json!([{"type":"function","name":"inspect","parameters":schema}])
        }
        ProxyRoute::CodexChatCompletions => {
            json!([{"type":"function","function":{"name":"inspect","parameters":schema}}])
        }
        ProxyRoute::Gemini => {
            json!([{"functionDeclarations":[{"name":"inspect","parameters":schema}]}])
        }
        _ => unreachable!(),
    };
    (path, Bytes::from(body.to_string()))
}

async fn kimi_r7_invalid(cases: Vec<Value>) {
    let (endpoint, seen, tokens, server) = kimi_r7_fixture(false).await;
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::CodexResponses,
        ProxyRoute::Gemini,
    ] {
        for streaming in [false, true] {
            let label = format!("kimi-r7-invalid-{route:?}-{streaming}");
            let state = forwarder_test_state(&label);
            let id = kimi_r7_profiles(&state, &label, &endpoint).await;
            for controls in &cases {
                let (path, body) = kimi_r7_input(route, streaming, controls);
                let result = Box::pin(forward_for_test_surface(
                    state.clone(),
                    route,
                    id.clone(),
                    path,
                    HeaderMap::new(),
                    body,
                ))
                .await;
                let error = result.expect_err(&format!(
                    "accepted invalid source controls: {route:?} {controls}"
                ));
                assert_eq!(
                    error.status,
                    StatusCode::BAD_REQUEST,
                    "{route:?} {controls}: {error:?}"
                );
                assert!(
                    seen.lock().unwrap().is_empty(),
                    "invalid controls reached the network"
                );
                assert_eq!(tokens.load(Ordering::SeqCst), 0);
            }
        }
    }
    server.abort();
}

#[tokio::test]
async fn r7_kimi_conflicting_source_controls_fail_before_network() {
    kimi_r7_invalid(vec![
        json!({"thinking":{"type":"disabled"},"output_config":{"effort":"high"}}),
        json!({"reasoning_effort":"low","reasoning":{"effort":"high"}}),
        json!({"thinking":{"type":"disabled","effort":"max"}}),
        json!({"max_tokens":64,"max_completion_tokens":128}),
        json!({"max_output_tokens":128,"max_completion_tokens":256}),
    ])
    .await;
}

#[tokio::test]
async fn r7_kimi_malformed_source_controls_fail_before_network() {
    kimi_r7_invalid(vec![
        json!({"reasoning_effort":42}),
        json!({"reasoning":{"effort":[]}}),
        json!({"thinking":false}),
        json!({"output_config":[]}),
        json!({"reasoning":null}),
        json!({"thinking":{"type":17}}),
        json!({"thinking":{"effort":"unknown-private-label"}}),
        json!({"reasoning_effort":""}),
        json!({"max_output_tokens":0}),
        json!({"max_completion_tokens":"128"}),
    ])
    .await;
}

#[tokio::test]
async fn r7_kimi_exact_positive_budgets_are_not_approximated() {
    kimi_r7_invalid(vec![
        json!({"thinking":{"type":"enabled","budget_tokens":1024}}),
    ])
    .await;
}

async fn kimi_r7_valid(recover: bool, diagnostics: bool) {
    let (endpoint, seen, tokens, server) = kimi_r7_fixture(recover).await;
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::CodexResponses,
        ProxyRoute::Gemini,
    ] {
        for streaming in [false, true] {
            for (n,(controls,requested,effective)) in [
                (json!({}),None,Some("max")),
                (json!({"thinking":{"type":"disabled"}}),Some("none"),Some("none")),
                (json!({"reasoning_effort":"minimal"}),Some("minimal"),Some("low")),
                (json!({"reasoning":{"effort":"medium"}}),Some("medium"),Some("high")),
                (json!({"output_config":{"effort":"xhigh"}}),Some("xhigh"),Some("max")),
                (json!({"reasoning_effort":"high","thinking":{"type":"enabled"},"output_config":{"effort":"medium"}}),Some("high"),Some("high")),
                (json!({"thinking":{"budget_tokens":0}}),Some("none"),Some("none")),
                (json!({"max_tokens":64,"max_completion_tokens":64,"max_output_tokens":64,"reasoning_effort":"high"}),Some("high"),Some("high")),
            ].into_iter().enumerate() {
                let label=format!("kimi-r7-valid-{route:?}-{streaming}-{recover}-{diagnostics}-{n}");
                let state=forwarder_test_state(&label);
                let id=kimi_r7_profiles(&state,&label,&endpoint).await;
                let (path,body)=kimi_r7_input(route,streaming,&controls);
                let response=Box::pin(forward_for_test_surface(state.clone(),route,id,path,HeaderMap::new(),body)).await.unwrap();
                assert_eq!(response.status(),StatusCode::OK);
                assert!(String::from_utf8_lossy(&collect_response_body(response).await).contains("hello"));
                let observed=std::mem::take(&mut *seen.lock().unwrap());
                assert_eq!(observed.len(),if recover {2} else {1});
                for (headers,wire) in &observed {
                    assert_eq!(headers.get("x-msh-device-id").unwrap(),"kimi-replay-device");
                    assert_eq!(wire["thinking"]["type"],if effective==Some("none") {"disabled"} else {"enabled"},"{route:?} {controls}: {wire}");
                    let effort=if route.app()==AppKind::Claude {wire.pointer("/output_config/effort")} else {wire.pointer("/thinking/effort")};
                    assert_eq!(effort.and_then(Value::as_str),effective.filter(|v|*v!="none"),"{route:?} {controls}: {wire}");
                    assert!(wire.pointer("/thinking/budget_tokens").is_none(),"{route:?} {controls}: {wire}");
                    let default=if route.app()==AppKind::Claude {wire.pointer("/tools/0/input_schema/default")} else {wire.pointer("/tools/0/function/parameters/default")};
                    assert_eq!(default,Some(&kimi_r7_business_literal()),"business controls in schema changed: {wire}");
                }
                if diagnostics {
                    let usage=state.usage_snapshot().await;
                    let log=usage.logs.last().unwrap();
                    assert_eq!(log.requested_reasoning_effort.as_deref(),requested,"{route:?} {controls}");
                    assert_eq!(log.effective_reasoning_effort.as_deref(),effective,"{route:?} {controls}");
                    assert_eq!(log.attempt_count,if recover {2} else {1});
                }
            }
        }
    }
    assert_eq!(tokens.load(Ordering::SeqCst), if recover { 64 } else { 0 });
    server.abort();
}

#[tokio::test]
async fn r7_kimi_valid_controls_survive_all_source_bridges() {
    kimi_r7_valid(false, false).await;
}

#[tokio::test]
async fn r7_kimi_prepared_diagnostics_distinguish_request_from_effective() {
    kimi_r7_valid(false, true).await;
}

#[tokio::test]
async fn r7_kimi_same_account_recovery_keeps_controls_device_and_diagnostics() {
    kimi_r7_valid(true, true).await;
}

#[tokio::test]
async fn r7_kimi_gemini_native_control_aliases_and_dynamic_budget() {
    let (endpoint, seen, tokens, server) = kimi_r7_fixture(false).await;
    let route = ProxyRoute::Gemini;
    for streaming in [false, true] {
        let label = format!("kimi-r7-gemini-native-{streaming}");
        let state = forwarder_test_state(&label);
        let id = kimi_r7_profiles(&state, &label, &endpoint).await;
        for (controls, effort) in [
            (
                json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":-1},"maxOutputTokens":128}}),
                Some("max"),
            ),
            (
                json!({"generation_config":{"thinking_config":{"thinking_budget":0},"max_output_tokens":128}}),
                None,
            ),
            (
                json!({"generationConfig":{"thinkingConfig":{"thinkingLevel":"LOW"},"maxOutputTokens":128}}),
                Some("low"),
            ),
            (
                json!({"generationConfig":{"thinkingConfig":{"thinkingLevel":"MEDIUM"}},"generation_config":{"thinking_config":{"thinking_level":"high"},"max_output_tokens":128}}),
                Some("high"),
            ),
        ] {
            let (path, body) = kimi_r7_input(route, streaming, &controls);
            let response = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                path,
                HeaderMap::new(),
                body,
            ))
            .await
            .unwrap();
            assert!(
                String::from_utf8_lossy(&collect_response_body(response).await).contains("hello")
            );
            let observations = std::mem::take(&mut *seen.lock().unwrap());
            assert_eq!(observations.len(), 1);
            let wire = &observations[0].1;
            assert_eq!(
                wire["thinking"]["type"],
                if effort.is_some() {
                    "enabled"
                } else {
                    "disabled"
                }
            );
            assert_eq!(
                wire.pointer("/thinking/effort").and_then(Value::as_str),
                effort
            );
            assert_eq!(wire["max_completion_tokens"], 128);
        }
        for controls in [
            json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":1024}}}),
            json!({"generation_config":{"thinking_config":{"thinking_budget":-2}}}),
            json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":"0"}}}),
            json!({"generationConfig":{"thinkingConfig":{"thinkingBudget":0,"thinkingLevel":"HIGH"}}}),
            json!({"generationConfig":{"thinkingConfig":[]}}),
            json!({"generationConfig":false}),
            json!({"generationConfig":{"maxOutputTokens":128},"generation_config":{"max_output_tokens":256}}),
        ] {
            let (path, body) = kimi_r7_input(route, streaming, &controls);
            let error = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                path,
                HeaderMap::new(),
                body,
            ))
            .await
            .unwrap_err();
            assert_eq!(
                error.status,
                StatusCode::BAD_REQUEST,
                "{controls}: {error:?}"
            );
            assert!(seen.lock().unwrap().is_empty());
        }
    }
    assert_eq!(tokens.load(Ordering::SeqCst), 0);
    server.abort();
}

#[tokio::test]
async fn r7_kimi_non_k3_efforts_do_not_borrow_k3_alias_equivalence() {
    let (endpoint, seen, tokens, server) = kimi_r7_fixture(false).await;
    let state = forwarder_test_state("kimi-r7-non-k3-efforts");
    let id = kimi_r7_profiles(&state, "kimi-r7-non-k3-efforts", &endpoint).await;
    let mut providers = state.providers_snapshot().await;
    for stored in &mut providers.providers {
        stored.provider.settings_config["modelMapping"]["upstreamModel"] = json!("kimi-for-coding");
    }
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(providers).await;
    for route in [
        ProxyRoute::ClaudeMessages,
        ProxyRoute::CodexChatCompletions,
        ProxyRoute::CodexResponses,
        ProxyRoute::Gemini,
    ] {
        for streaming in [false, true] {
            let (path, body) = kimi_r7_input(
                route,
                streaming,
                &json!({"reasoning_effort":"high","output_config":{"effort":"medium"}}),
            );
            let error = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id.clone(),
                path,
                HeaderMap::new(),
                body,
            ))
            .await
            .unwrap_err();
            assert_eq!(error.status, StatusCode::BAD_REQUEST);
            assert!(seen.lock().unwrap().is_empty());
        }
    }
    assert_eq!(tokens.load(Ordering::SeqCst), 0);
    server.abort();
}

#[tokio::test]
async fn kimi_quota_unknown_preserves_persisted_reading_until_next_valid_observation() {
    let requests = Arc::new(AtomicUsize::new(0));
    let observed = requests.clone();
    let app = axum::Router::new().route(
        "/usages",
        axum::routing::get(move || {
            let index = observed.fetch_add(1, Ordering::SeqCst);
            async move {
                axum::Json(match index {
                    0 => json!({"usage":{"limit":100,"used":25}}),
                    1 => json!({"usages":{"limit_5h":{"used_ratio":0.4}}}),
                    2 => json!({"usage":{"limit":100}}),
                    3 => json!({"usage":{"limit":100,"used":42}}),
                    _ => panic!("unexpected Kimi quota request"),
                })
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let state = forwarder_test_state("kimi-quota-history");
    let (_, id) =
        install_kimi_replay_test_provider(&state, "kimi-quota-history", endpoint.clone()).await;
    state
        .mutate_accounts_immediate(|accounts| {
            let account = accounts.accounts.iter_mut().find(|a| a.id == id).unwrap();
            account.raw = Some(json!({"testKimiUsagesUrl":format!("{endpoint}/usages")}));
        })
        .await
        .unwrap();
    let provider = ProviderType::KimiCode;
    let generation = state
        .find_account_for_provider(provider, &id)
        .await
        .unwrap()
        .auth_identity_generation;
    let first = state
        .refresh_bound_account_quota_for_generation(provider, &id, generation, true)
        .await
        .unwrap();
    assert_eq!(first.quota_percent, Some(25.0));
    assert_eq!(first.quota.as_ref().unwrap().tiers.len(), 1);
    for _ in 0..2 {
        let next = state
            .refresh_bound_account_quota_for_generation(provider, &id, generation, true)
            .await
            .unwrap();
        assert_eq!(next.quota, first.quota);
        assert_eq!(next.quota_percent, first.quota_percent);
        assert_eq!(next.quota_refreshed_at, first.quota_refreshed_at);
    }
    let dir = state.config_dir.clone();
    drop(state);
    let state = crate::state::ServerStateInner::load(
        crate::cli::Cli {
            host: std::net::Ipv4Addr::LOCALHOST.into(),
            port: 0,
            config_dir: Some(dir),
            web_dist_dir: None,
            log_level: "warn".into(),
            command: None,
        },
        Arc::new(crate::logging::LogCapture::new(
            crate::logging::RING_BUFFER_CAPACITY,
        )),
    )
    .unwrap();
    let reopened = state
        .find_account_for_provider(provider, &id)
        .await
        .unwrap();
    assert_eq!(reopened.quota, first.quota);
    assert_eq!(reopened.quota_refreshed_at, first.quota_refreshed_at);
    let valid = state
        .refresh_bound_account_quota_for_generation(provider, &id, generation, true)
        .await
        .unwrap();
    assert_eq!(valid.quota_percent, Some(42.0));
    assert!(valid.quota_refreshed_at > first.quota_refreshed_at);
    assert!(state
        .commit_account_quota_refresh_update(&reopened, Default::default())
        .await
        .unwrap()
        .is_err());
    assert_eq!(requests.load(Ordering::SeqCst), 4);
    server.abort();
}

#[tokio::test]
async fn kimi_k3_chat_sends_equivalent_typed_and_untyped_tool_declarations() {
    let (endpoint, seen, refreshes, server) = kimi_r7_fixture(false).await;
    let state = forwarder_test_state("kimi-enum-wire");
    let id = kimi_r7_profiles(&state, "kimi-enum-wire", &endpoint).await;
    for explicit in [false, true] {
        let mut items = json!({"enum":["text","icon"]});
        if explicit {
            items["type"] = json!("string");
        }
        let body = json!({"model":"k3","messages":[{"role":"user","content":"hello"}],
        "tools":[{"type":"function","function":{"name":"inspect","parameters":{
            "type":"object","properties":{"kinds":{"type":"array","items":items}}
        }}}]});
        let response = forward_for_test_surface(
            state.clone(),
            ProxyRoute::CodexChatCompletions,
            id.clone(),
            None,
            HeaderMap::new(),
            Bytes::from(body.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(String::from_utf8(collect_response_body(response).await)
            .unwrap()
            .contains("hello"));
    }
    let sent = seen.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].1["tools"], sent[1].1["tools"]);
    assert_eq!(
        sent[0]
            .1
            .pointer("/tools/0/function/parameters/properties/kinds/items/type"),
        Some(&json!("string"))
    );
    assert_eq!(refreshes.load(Ordering::SeqCst), 0);
    server.abort();
}

#[tokio::test]
async fn kimi_k3_chat_metering_preserves_unknown_zero_and_authoritative_root() {
    let full = json!({"prompt_tokens":8,"prompt_tokens_details":{"cached_tokens":2},"completion_tokens":3,"total_tokens":11});
    let zero = json!({"prompt_tokens":0,"prompt_tokens_details":{"cached_tokens":0},"completion_tokens":0,"total_tokens":0});
    let input = json!({"prompt_tokens":8,"prompt_tokens_details":{"cached_tokens":2}});
    let output = json!({"completion_tokens":3,"total_tokens":11});
    let unknown = json!({"unrelated":1});
    let counted = [Some(8), Some(2), Some(3), Some(11)];
    for (case, tails, choice, counts) in [
        ("root", vec![&full], None, counted),
        ("duplicate", vec![&full], Some(&full), counted),
        ("conflict", vec![&full], Some(&zero), counted),
        ("explicit-zero", vec![&zero], Some(&full), [Some(0); 4]),
        ("absent", vec![], None, [None; 4]),
        ("choice-only", vec![], Some(&full), [None; 4]),
        ("unrecognized", vec![&unknown], None, [None; 4]),
        ("split-input-first", vec![&input, &output], None, counted),
        ("split-total-first", vec![&output, &input], None, counted),
        (
            "repeated",
            vec![&output, &output, &input, &input],
            None,
            counted,
        ),
    ] {
        for route in [
            ProxyRoute::CodexResponses,
            ProxyRoute::Gemini,
            ProxyRoute::CodexChatCompletions,
        ] {
            let first = json!({"id":"chatcmpl_kimi","model":"k3","choices":[{"index":0,"delta":{"content":"prefix"}}]});
            let mut finish = json!({"id":"chatcmpl_kimi","model":"k3","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]});
            if let Some(usage) = choice {
                finish["choices"][0]["usage"] = usage.clone();
            }
            let mut wire = format!("data: {first}\n\ndata: {finish}\n\n");
            for usage in &tails {
                let tail = json!({"choices":[],"usage":usage});
                wire.push_str(&format!("data: {tail}\n\n"));
            }
            wire.push_str("data: [DONE]\n\n");
            let sends = Arc::new(AtomicUsize::new(0));
            let counter = sends.clone();
            let upstream = axum::Router::new().fallback(axum::routing::post(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                let wire = wire.clone();
                async move { ([(CONTENT_TYPE, "text/event-stream")], wire) }
            }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}", listener.local_addr().unwrap());
            let server =
                tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
            let label = format!("kimi-k3-usage-{case}-{route:?}");
            let state = forwarder_test_state(&label);
            let id = kimi_r7_profiles(&state, &label, &endpoint).await;
            let (path, body) = kimi_r7_input(route, true, &json!({}));
            let response = Box::pin(forward_for_test_surface(
                state.clone(),
                route,
                id,
                path,
                HeaderMap::new(),
                body,
            ))
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let events = r8_sse_payloads(&collect_response_body(response).await);

            let final_usage = match route {
                ProxyRoute::CodexResponses => &events.last().unwrap()["response"]["usage"],
                ProxyRoute::Gemini => &events.last().unwrap()["usageMetadata"],
                _ => {
                    if let Some(usage) = choice {
                        assert!(events
                            .iter()
                            .any(|e| e.pointer("/choices/0/usage") == Some(usage)));
                    }
                    let native: Vec<_> = events
                        .iter()
                        .filter_map(|event| event.get("usage"))
                        .filter(|usage| !usage.is_null())
                        .collect();
                    assert_eq!(native, tails, "{label}");
                    &Value::Null
                }
            };
            let observed = match route {
                ProxyRoute::CodexResponses => [
                    "/input_tokens",
                    "/input_tokens_details/cached_tokens",
                    "/output_tokens",
                    "/total_tokens",
                ],
                ProxyRoute::Gemini => [
                    "/promptTokenCount",
                    "/cachedContentTokenCount",
                    "/candidatesTokenCount",
                    "/totalTokenCount",
                ],
                _ => [
                    "/prompt_tokens",
                    "/prompt_tokens_details/cached_tokens",
                    "/completion_tokens",
                    "/total_tokens",
                ],
            }
            .map(|path| final_usage.pointer(path).and_then(Value::as_u64));
            if route != ProxyRoute::CodexChatCompletions {
                assert_eq!(observed, counts, "{label}: {events:?}");
                let terminals = events
                    .iter()
                    .filter(|event| {
                        event["type"] == "response.completed"
                            || event.pointer("/candidates/0/finishReason").is_some()
                    })
                    .count();
                assert_eq!(terminals, 1, "{label}");
            }
            let usage = state.usage_snapshot().await;
            let log = usage.logs.last().unwrap();
            assert_eq!(
                [
                    log.raw_input_tokens,
                    log.cache_read_tokens,
                    log.output_tokens,
                    log.total_tokens
                ],
                counts,
                "{label}"
            );
            assert_eq!(sends.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}
