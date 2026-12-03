mod cursor_catalog {
    use super::*;
    use crate::api::grok_catalog_provider_tests::{
        admin_catalog, configure_test_router, configure_test_share_binding, request_json,
        router_ingress_request,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const RPC: &str = "/aiserver.v1.AiService/AvailableModels";
    const ACCOUNT: &str = "cursor-provider-test-account";
    const SHARE: &str = "cursor-discovery-share";

    async fn serve_catalog(routes: Router) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
        (origin, task)
    }

    async fn setup(state: &ServerState, rail: ProviderType, origin: &str) -> String {
        let execution =
            install_cursor_provider_test_execution(state, rail, true, Some(origin)).await;
        let id = execution.stored.provider.id.clone();
        configure_test_router(state).await;
        configure_test_share_binding(state, SHARE, AppKind::Codex, id.clone(), rail).await;
        state
            .push_session(crate::state::Session {
                token: "catalog-admin".into(),
            })
            .await;
        id
    }

    async fn share_catalog(state: &ServerState) -> Value {
        let request = Request::builder()
            .uri("/v1/models?app=codex")
            .body(Body::empty())
            .unwrap();
        let signed = router_ingress_request(request, "cursor-models", Some(SHARE)).await;
        request_json(state, signed, StatusCode::OK).await
    }

    fn ids<'a>(response: &'a Value, field: &str) -> Vec<&'a str> {
        response[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect()
    }

    fn account_input(
        account: &str,
        bearer: &str,
    ) -> crate::domain::accounts::store::UpsertAccountInput {
        serde_json::from_value(json!({
            "id":account,"providerType":"cursor_oauth","email":"cursor-provider-test@example.com",
            "accessToken":bearer,"refreshToken":"cursor-provider-test-refresh","expiresAt":i64::MAX/2
        })).unwrap()
    }

    #[tokio::test]
    async fn cursor_oauth_admin_observes_only_the_bound_account_and_share_lists_local_selectors() {
        let primary_calls = Arc::new(AtomicUsize::new(0));
        let calls = primary_calls.clone();
        let routes = Router::new().route(RPC, post(move |headers: HeaderMap, body: String| {
            let calls = calls.clone();
            async move {
                assert_eq!(body, "{}");
                for (key, value) in [("content-type","application/json"), ("accept","application/json"), ("connect-protocol-version","1")] {
                    assert_eq!(headers[key], value);
                }
                assert!(headers.get("x-cursor-client-type").is_none());
                if headers["authorization"] == "Bearer secondary-token" {
                    return Json(json!({"availableModels":["secondary-only"]})).into_response();
                }
                assert_eq!(headers["authorization"], "Bearer primary-token");
                match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => Json(json!({"models":{"items":[{"name":"Exact-high-fast"},{"name":"off","disabled":true}]}})).into_response(),
                    1 => Json(json!({"models":[]})).into_response(),
                    2 => (StatusCode::UNAUTHORIZED, "private-text").into_response(),
                    3 => (StatusCode::FORBIDDEN, "private-text").into_response(),
                    4 => ([("content-type","application/proto")], vec![0u8,1]).into_response(),
                    5 => Json(json!({"unsupported":[]})).into_response(),
                    6 => Json(json!({"models":["bad"],"error":"private-text"})).into_response(),
                    _ => panic!("unexpected Cursor OAuth discovery request"),
                }
            }
        }));
        let (origin, server) = serve_catalog(routes).await;
        let state = provider_api_test_state("cursor-oauth-admin");
        let primary = setup(&state, ProviderType::CursorOAuth, &origin).await;
        let mut providers = state.providers_snapshot().await;
        let mut second = providers.providers[0].clone();
        second.provider.id = "cursor-second-provider".into();
        second
            .provider
            .meta
            .as_mut()
            .unwrap()
            .auth_binding
            .as_mut()
            .unwrap()
            .account_id = Some("second".into());
        state
            .mutate_accounts_immediate(|accounts| {
                accounts.upsert(account_input(ACCOUNT, "primary%3A%3Aprimary-token"));
                accounts.upsert(account_input("second", "second::secondary-token"));
            })
            .await
            .unwrap();
        // The fixture provides two independent committed runtime plans to the normal resolver.
        let secondary = second.provider.id.clone();
        providers.providers.push(second);
        providers
            .rebuild_runtime_index(&state.accounts_snapshot().await)
            .unwrap();
        state.replace_provider_store_for_test(providers).await;

        let listed = share_catalog(&state).await;
        assert_eq!(listed["source"], "cursor_local_selectors");
        assert!(listed.get("fetchedAtMs").is_none());
        assert!(ids(&listed, "data").contains(&"cursor"));
        assert_eq!(primary_calls.load(Ordering::SeqCst), 0);

        let first = admin_catalog(&state, &primary, StatusCode::OK).await;
        assert_eq!(first["ok"], true);
        assert_eq!(first["source"], "cursor_available_models");
        assert_eq!(first["stale"], false);
        assert!(first["fetchedAtMs"].as_i64().unwrap() > 0);
        assert_eq!(ids(&first, "models"), ["Exact-high-fast"]);
        assert_eq!(first["models"][0]["upstreamModel"], "Exact-high-fast");
        let other = admin_catalog(&state, &secondary, StatusCode::OK).await;
        assert_eq!(ids(&other, "models"), ["secondary-only"]);
        assert_eq!(listed, share_catalog(&state).await);
        assert!(!ids(&listed, "data").contains(&"Exact-high-fast"));

        let empty = admin_catalog(&state, &primary, StatusCode::OK).await;
        assert_eq!(empty["models"], json!([]));
        for status in [
            StatusCode::UNAUTHORIZED,
            StatusCode::FORBIDDEN,
            StatusCode::BAD_GATEWAY,
            StatusCode::BAD_GATEWAY,
            StatusCode::BAD_GATEWAY,
        ] {
            let error = admin_catalog(&state, &primary, status).await;
            assert!(error.get("models").is_none());
            assert!(!error.to_string().contains("private-text"));
        }
        assert_eq!(primary_calls.load(Ordering::SeqCst), 7);
        server.abort();
    }

    #[tokio::test]
    async fn cursor_oauth_catalog_discards_inflight_token_rotation_and_identical_account_recreation(
    ) {
        for recreate in [false, true] {
            let entered = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let routes = Router::new().route(
                RPC,
                post({
                    let entered = entered.clone();
                    let release = release.clone();
                    move || {
                        let entered = entered.clone();
                        let release = release.clone();
                        async move {
                            entered.notify_one();
                            release.notified().await;
                            Json(json!({"models":["old-credential-only"]}))
                        }
                    }
                }),
            );
            let (origin, server) = serve_catalog(routes).await;
            let state = provider_api_test_state("cursor-oauth-catalog-rotation");
            let provider = setup(&state, ProviderType::CursorOAuth, &origin).await;
            let inflight = tokio::spawn({
                let state = state.clone();
                async move { admin_catalog(&state, &provider, StatusCode::CONFLICT).await }
            });
            tokio::time::timeout(Duration::from_secs(3), entered.notified())
                .await
                .unwrap();
            state
                .mutate_accounts_immediate(move |accounts| {
                    let bearer = if recreate {
                        assert!(accounts.delete(ACCOUNT));
                        "cursor-provider-test-access"
                    } else {
                        "replacement-token"
                    };
                    accounts.upsert(account_input(ACCOUNT, bearer));
                })
                .await
                .unwrap();
            release.notify_one();
            assert!(!inflight
                .await
                .unwrap()
                .to_string()
                .contains("old-credential-only"));
            server.abort();
        }
    }

    #[tokio::test]
    async fn cursor_oauth_catalog_refreshes_a_bound_account_with_only_a_refresh_token() {
        let routes = Router::new()
            .route(
                "/exchange",
                post(|headers: HeaderMap| async move {
                    assert_eq!(
                        headers["authorization"],
                        "Bearer cursor-provider-test-refresh"
                    );
                    Json(json!({"accessToken":"fresh-bearer","expiresIn":3600}))
                }),
            )
            .route(
                RPC,
                post(|headers: HeaderMap| async move {
                    assert_eq!(headers["authorization"], "Bearer fresh-bearer");
                    Json(json!({"models":["after-refresh"]}))
                }),
            );
        let (origin, server) = serve_catalog(routes).await;
        let state = provider_api_test_state("cursor-oauth-discovery-refresh");
        let provider = setup(&state, ProviderType::CursorOAuth, &origin).await;
        state
            .mutate_accounts_immediate(move |accounts| {
                let account = accounts
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == ACCOUNT)
                    .unwrap();
                account.access_token = None;
                account.raw = Some(json!({"testOAuthTokenUrl":format!("{origin}/exchange")}));
            })
            .await
            .unwrap();
        let result = admin_catalog(&state, &provider, StatusCode::OK).await;
        assert_eq!(ids(&result, "models"), ["after-refresh"]);
        server.abort();
    }

    #[tokio::test]
    async fn saved_picker_checks_scope_and_returns_only_editor_fields() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let (origin, server) = serve_catalog(Router::new().route(
            "/v1/models",
            get(move || {
                let count = count.clone();
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    Json(json!({"models":[{"id":"Exact-fast","private":"hidden"}]}))
                }
            }),
        ))
        .await;
        let state = provider_api_test_state("cursor-saved-picker");
        let id = setup(&state, ProviderType::CursorApiKey, &origin).await;
        let plan = state
            .provider_runtime_plan(AppKind::Codex, &id)
            .await
            .unwrap();
        let scope = json!({"app":"codex","providerId":id,"providerRevision":plan.provider_revision,"runtimeFingerprint":plan.runtime_fingerprint});
        for (auth, args, status) in [
            (false, scope.clone(), StatusCode::UNAUTHORIZED),
            (
                true,
                {
                    let mut wrong = scope.clone();
                    wrong["runtimeFingerprint"] = json!("superseded-key");
                    wrong
                },
                StatusCode::CONFLICT,
            ),
            (true, scope.clone(), StatusCode::OK),
        ] {
            let mut req = Request::builder()
                .method(Method::POST)
                .uri("/web-api/invoke/fetch_saved_provider_models")
                .header("content-type", "application/json");
            if auth {
                req = req.header("authorization", "Bearer catalog-admin");
            }
            let result = request_json(
                &state,
                req.body(Body::from(args.to_string())).unwrap(),
                status,
            )
            .await;
            if status == StatusCode::OK {
                assert_eq!(result["scope"], scope);
                assert_eq!(
                    result["models"][0],
                    json!({"id":"Exact-fast","upstreamModel":"Exact-fast","displayName":null})
                );
            }
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        server.abort();
    }

    #[tokio::test]
    async fn cursor_sdk_admin_refresh_replaces_and_revokes_the_signed_share_catalog() {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let routes = Router::new().route(
            "/v1/models",
            get(move |headers: HeaderMap| {
                let count = count.clone();
                async move {
                    assert_eq!(
                        headers["authorization"],
                        "Bearer cursor-provider-test-api-key"
                    );
                    assert_eq!(headers["x-cursor-client-type"], "sdk");
                    assert!(headers.get("connect-protocol-version").is_none());
                    match count.fetch_add(1, Ordering::SeqCst) {
                        0 | 2 => Json(json!({"items":[{"id":"SDK-high-fast"}]})).into_response(),
                        1 => Json(json!({"models":[]})).into_response(),
                        3 => Response::builder()
                            .status(StatusCode::FORBIDDEN)
                            .body(Body::from_stream(futures_util::stream::pending::<
                                Result<bytes::Bytes, std::io::Error>,
                            >()))
                            .unwrap(),
                        4 => StatusCode::UNAUTHORIZED.into_response(),
                        _ => panic!("unexpected SDK key model discovery request"),
                    }
                }
            }),
        );
        let (origin, server) = serve_catalog(routes).await;
        let state = provider_api_test_state("cursor-sdk-admin");
        let provider = setup(&state, ProviderType::CursorApiKey, &origin).await;
        let first = admin_catalog(&state, &provider, StatusCode::OK).await;
        assert_eq!(ids(&first, "models"), ["SDK-high-fast"]);
        assert_eq!(first["source"], "cursor_public_api");
        let public = share_catalog(&state).await;
        assert_eq!(public["source"], first["source"]);
        assert_eq!(public["fetchedAtMs"], first["fetchedAtMs"]);
        assert_eq!(public["stale"], false);
        assert!(ids(&public, "data").contains(&"cursor-plan:SDK-high-fast"));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let empty = admin_catalog(&state, &provider, StatusCode::OK).await;
        assert_eq!(empty["models"], json!([]));
        assert_eq!(share_catalog(&state).await["data"], json!([]));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            admin_catalog(&state, &provider, StatusCode::OK).await["models"],
            first["models"]
        );
        admin_catalog(&state, &provider, StatusCode::FORBIDDEN).await;
        assert_eq!(share_catalog(&state).await["data"], json!([]));
        assert_eq!(calls.load(Ordering::SeqCst), 5);
        server.abort();
    }
}
