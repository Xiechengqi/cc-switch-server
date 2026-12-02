async fn claude_effort_share(share_id: &str, url: String) -> ServerState {
    let state = forwarder_test_state(share_id);
    let provider = install_claude_oauth_forwarder_test_provider(&state, share_id, url).await;
    install_antigravity_test_share(
        &state,
        share_id,
        AppKind::Claude,
        ProviderType::ClaudeOAuth,
        &provider,
    )
    .await;
    state
}

async fn assert_claude_share_effort(
    state: &ServerState,
    share_id: &str,
    request_id: &str,
    body: &Value,
    requested: Option<&str>,
    effective: Option<&str>,
) -> u32 {
    let mut headers = antigravity_share_headers(share_id);
    headers.extend(claude_r5_native_headers());
    headers.insert(
        "x-tokenswitch-request-id",
        HeaderValue::from_str(request_id).unwrap(),
    );
    let raw = serde_json::to_vec(body).unwrap();
    let raw = if body["stream"] == true {
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        gzip_bytes(&raw)
    } else {
        raw
    };
    let response = forward(
        state.clone(),
        ProxyRoute::ClaudeMessages,
        None,
        headers,
        Bytes::from(raw),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{request_id}");
    let bytes = collect_response_body(response).await;
    if body["stream"] == true {
        assert!(claude_r5_events(&bytes)
            .iter()
            .any(|event| event["type"] == "message_stop"));
    } else {
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["type"],
            "message"
        );
    }

    let log = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(log) = state
                .usage_snapshot()
                .await
                .logs
                .into_iter()
                .find(|log| log.request_id == request_id && log.completed_at_ms > 0)
            {
                break log;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("terminal Claude Share log");
    assert_eq!(log.outcome, UsageOutcome::Success, "{request_id}");
    assert_eq!(
        log.requested_reasoning_effort.as_deref(),
        requested,
        "{request_id}"
    );
    assert_eq!(
        log.effective_reasoning_effort.as_deref(),
        effective,
        "{request_id}"
    );
    let export = serde_json::to_value(
        crate::state::share_request_log_entry(state, &log)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        export.get("requestedReasoningEffort"),
        requested.map(Value::from).as_ref(),
        "{request_id}"
    );
    assert_eq!(
        export.get("effectiveReasoningEffort"),
        effective.map(Value::from).as_ref(),
        "{request_id}"
    );
    log.attempt_count
}

#[tokio::test]
async fn claude_share_effort_matches_messages_and_export_in_json_and_sse() {
    let (url, observed, server) =
        claude_r5_probe(claude_r5_fixture()["nativeResponse"].clone(), false).await;
    let share_id = "claude-effort-messages";
    let state = claude_effort_share(share_id, url).await;
    for streaming in [false, true] {
        for (case, controls, expected) in [
            (
                "low",
                json!({"output_config":{"effort":"low"}}),
                Some("low"),
            ),
            (
                "medium",
                json!({"output_config":{"effort":"medium"}}),
                Some("medium"),
            ),
            (
                "high",
                json!({"output_config":{"effort":"high"}}),
                Some("high"),
            ),
            (
                "budget",
                json!({"thinking":{"type":"enabled","budget_tokens":2048}}),
                None,
            ),
            ("default", json!({}), None),
        ] {
            let mut body = json!({
                "model":"claude-sonnet-4-6", "metadata":{"session_id":"effort-test"}, "stream":streaming,
                "max_tokens":4096, "messages":[{"role":"user","content":"hello"}]
            });
            body.as_object_mut()
                .unwrap()
                .extend(controls.as_object().unwrap().clone());
            let id = format!("effort-{case}-{streaming}");
            assert_eq!(
                assert_claude_share_effort(&state, share_id, &id, &body, expected, expected).await,
                1
            );
            let mut observed = observed.lock().unwrap();
            assert_eq!(observed.len(), 1);
            let (_, wire) = observed.pop().unwrap();
            assert_eq!(wire.get("output_config"), body.get("output_config"));
            assert_eq!(wire.get("thinking"), body.get("thinking"));
        }
    }
    server.abort();
}

#[tokio::test]
async fn claude_share_effort_uses_requested_and_mapped_model_capabilities() {
    let (url, observed, server) =
        claude_r5_probe(claude_r5_fixture()["nativeResponse"].clone(), false).await;
    let share_id = "claude-effort-mapping";
    let state = claude_effort_share(share_id, url).await;
    let mut providers = state.providers_snapshot().await;
    providers.providers[0].provider.settings_config["modelMapping"] =
        json!({"mode":"single","upstreamModel":"claude-sonnet-5"});
    providers
        .rebuild_runtime_index(&state.accounts_snapshot().await)
        .unwrap();
    state.replace_provider_store_for_test(providers).await;
    for streaming in [false, true] {
        for top_level in [Some("low"), None] {
            let mut body = json!({
                "model":"claude-fable-5-2", "stream":streaming, "max_tokens":64,
                "messages":[{"role":"user","content":"hello"},
                    {"role":"system","content":[],"output_config":{"effort":"high"}},
                    {"role":"user","content":"continue"}]
            });
            if let Some(level) = top_level {
                body["output_config"] = json!({"effort":level});
            }
            let id = format!("effort-mapped-{streaming}-{}", top_level.unwrap_or("unset"));
            assert_claude_share_effort(&state, share_id, &id, &body, Some("high"), top_level).await;
            let mut observed = observed.lock().unwrap();
            assert_eq!(observed.len(), 1);
            let (_, wire) = observed.pop().unwrap();
            assert_eq!(wire["model"], "claude-sonnet-5");
            assert_eq!(wire.get("output_config"), body.get("output_config"));
            assert_eq!(
                wire["messages"][1]["output_config"],
                body["messages"][1]["output_config"]
            );
        }
    }
    server.abort();
}

#[tokio::test]
async fn claude_share_effort_recomputed_after_signature_repair() {
    let attempts = Arc::new(StdMutex::new(Vec::new()));
    let capture = attempts.clone();
    let reply = claude_r5_fixture()["nativeResponse"].clone();
    let handler = move |axum::Json(body): axum::Json<Value>| {
        let capture = capture.clone();
        let reply = reply.clone();
        async move {
            let streaming = body["stream"] == true;
            let invalid_signature = body
                .pointer("/messages/2/content/0/signature")
                .and_then(Value::as_str)
                == Some("test-signature");
            capture.lock().unwrap().push(body);
            if invalid_signature {
                let error = json!({"type":"error","error":{"type":"invalid_request_error","message":"invalid signature"}});
                if streaming {
                    return (
                        [(CONTENT_TYPE, "text/event-stream")],
                        format!("event: error\ndata: {error}\n\n"),
                    )
                        .into_response();
                }
                return (StatusCode::BAD_REQUEST, axum::Json(error)).into_response();
            }
            if streaming {
                ([(CONTENT_TYPE, "text/event-stream")], claude_r5_sse(&reply)).into_response()
            } else {
                axum::Json(reply).into_response()
            }
        }
    };
    let app = axum::Router::new().route("/v1/messages", axum::routing::post(handler));
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let share_id = "claude-effort-retry";
    let state = claude_effort_share(share_id, url).await;
    for streaming in [false, true] {
        let body = json!({
            "model":"claude-fable-5-2", "metadata":{"session_id":"effort-retry"}, "max_tokens":64, "stream":streaming,
            "thinking":{"type":"between_tools"}, "output_config":{"effort":"low"},
            "messages":[{"role":"user","content":"first"},
                {"role":"system","content":[],"output_config":{"effort":"high"}},
                {"role":"assistant","content":[{"type":"thinking","thinking":"past","signature":"test-signature"}]},
                {"role":"user","content":"next"}]
        });
        let id = format!("effort-retry-{streaming}");
        assert_eq!(
            assert_claude_share_effort(&state, share_id, &id, &body, Some("low"), Some("high"))
                .await,
            2
        );
        let mut attempts = attempts.lock().unwrap();
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0]["thinking"]["type"], "between_tools");
        assert!(attempts[1].get("thinking").is_none());
        for wire in attempts.drain(..) {
            assert_eq!(wire["output_config"]["effort"], "low");
            assert_eq!(wire["messages"][1]["output_config"]["effort"], "high");
        }
    }
    server.abort();
}
