mod agy_oauth {
    use super::*;
    use sha2::Digest;
    use tokenswitch_client::domain::accounts::oauth::{
        build_authorization_code_request, build_refresh_request, AGY_OAUTH_CLIENT_ID,
    };

    const REDIRECT: &str = "https://antigravity.google/oauth-callback";
    const EMAIL: &str = "google-account@example.org";

    struct TestEnv(&'static str, Option<std::ffi::OsString>);
    impl TestEnv {
        fn set(name: &'static str, value: &str) -> Self {
            let saved = std::env::var_os(name);
            std::env::set_var(name, value);
            Self(name, saved)
        }

        fn unset(name: &'static str) -> Self {
            let saved = std::env::var_os(name);
            std::env::remove_var(name);
            Self(name, saved)
        }
    }
    impl Drop for TestEnv {
        fn drop(&mut self) {
            if let Some(value) = &self.1 {
                std::env::set_var(self.0, value);
            } else {
                std::env::remove_var(self.0);
            }
        }
    }

    async fn client_invoke(app: &Router, command: &str, args: Value) -> Response {
        let mut request = json_request(
            Method::POST,
            &format!("/web-api/invoke/{command}"),
            args,
            None,
        );
        request
            .headers_mut()
            .insert("x-forwarded-host", "client.example".parse().unwrap());
        request
            .headers_mut()
            .insert("x-forwarded-proto", "https".parse().unwrap());
        request
            .headers_mut()
            .insert("origin", "https://client.example".parse().unwrap());
        app.clone()
            .oneshot(client_router_ingress_request(request, command).await)
            .await
            .unwrap()
    }

    async fn check_failed_exchange(app: &Router, code: &str) {
        let start =
            client_invoke(app, "auth_start_login", json!({"authProvider":"agy_oauth"})).await;
        let login = json_body(start).await;
        let args = json!({"authProvider":"agy_oauth", "sessionId":login["session_id"], "state":login["device_code"], "code":code});
        let rejected = client_invoke(app, "auth_submit_oauth_code", args.clone()).await;
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        assert!(!json_body(rejected).await.to_string().contains(code));
        let replay = client_invoke(app, "auth_submit_oauth_code", args).await;
        assert_eq!(replay.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn signed_client_pastes_google_code_imports_once_and_refreshes() {
        let _id = TestEnv::set("TOKENSWITCH_CLIENT_AGY_CLIENT_ID", "test-agy-client");
        let _secret = TestEnv::set("TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET", "test-client-secret");
        let state = test_state();
        let app = app_router(state.clone());
        let owner = setup_and_login(&app).await;
        for (mode, flow, redirect) in [
            (None, "web_paste", REDIRECT),
            (
                Some("localhost"),
                "browser",
                "http://127.0.0.1:41234/api/accounts/login/callback",
            ),
        ] {
            let mut request = json_request(
                Method::POST,
                "/web-api/invoke/auth_start_login",
                json!({"authProvider": "agy_oauth", "oauthFlowMode": mode}),
                Some(&owner),
            );
            request
                .headers_mut()
                .insert("host", "127.0.0.1:41234".parse().unwrap());
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let login = json_body(response).await;
            assert_eq!(login["flow"], flow);
            let url = url::Url::parse(login["verification_uri"].as_str().unwrap()).unwrap();
            let params: BTreeMap<_, _> = url.query_pairs().collect();
            assert_eq!(params["redirect_uri"], redirect);
            assert_eq!(params["client_id"], "test-agy-client");
            assert!(login.get("requires_agy_client_config").is_none());
        }
        let mut config = state.config_snapshot().await;
        config.router.domain = Some("example".into());
        config.client.tunnel_subdomain = Some("client".into());
        config.router.identity = Some(
            tokenswitch_client::domain::settings::config::RouterIdentity {
                installation_id: "inst-cli-oauth".into(),
                public_key: "public-key".into(),
                private_key: "private-key".into(),
                control_secret: Some("cli-oauth-control-secret".into()),
            },
        );
        state.replace_config(config).await.unwrap();
        let legacy_hub: UpsertAccountInput = serde_json::from_value(json!({
            "id": EMAIL, "email": EMAIL, "providerType": "antigravity_oauth", "refreshToken": "hub-only"
        })).unwrap();
        state
            .mutate_accounts_immediate(|store| store.upsert(legacy_hub))
            .await
            .unwrap();

        let forms = Arc::new(Mutex::new(Vec::<BTreeMap<String, String>>::new()));
        let captured = forms.clone();
        let upstream = Router::new()
            .route("/token", post(move |axum::Form(form): axum::Form<BTreeMap<String, String>>| {
                let captured = captured.clone();
                async move {
                    let response = match form.get("code").map(String::as_str) {
                        Some("4/denied") => (StatusCode::BAD_REQUEST, json!({"error":"invalid_grant","error_description":"4/denied"})),
                        Some("4/no-refresh") => (StatusCode::OK, json!({"access_token":"temporary-only","expires_in":3600})),
                        Some(_) => (StatusCode::OK, json!({"access_token":"test-access","refresh_token":"test-refresh","expires_in":3600})),
                        None => (StatusCode::OK, json!({"access_token":"test-renewed","expires_in":3600,"clientId":"response-field","clientSecret":"response-field"})),
                    };
                    captured.lock().unwrap().push(form);
                    (response.0, Json(response.1))
                }
            }))
            .route("/oauth2/v1/userinfo", get(|| async { Json(json!({"email":EMAIL})) }));
        let (proxy, tls_task, proxy_task) = spawn_fixed_endpoint_tls_mock(upstream).await;
        install_fixed_endpoint_test_client(&state, proxy).await;
        let _fresh_deployment = [
            "TOKENSWITCH_CLIENT_AGY_CLIENT_ID",
            "TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET",
            "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID",
            "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET",
            "TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET",
        ]
        .map(TestEnv::unset);
        let bundled = option_env!("TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET")
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let default = client_invoke(
            &app,
            "auth_start_login",
            json!({"authProvider":"agy_oauth"}),
        )
        .await;
        assert_eq!(default.status(), StatusCode::OK);
        let setup = json_body(default).await;
        let default_url = url::Url::parse(setup["verification_uri"].as_str().unwrap()).unwrap();
        let default_params: BTreeMap<_, _> = default_url.query_pairs().collect();
        assert_eq!(default_params["client_id"], AGY_OAUTH_CLIENT_ID);
        assert_eq!(default_params["redirect_uri"], REDIRECT);
        assert_eq!(setup["flow"], "web_paste");
        assert_eq!(default_params["code_challenge_method"], "S256");
        if let Some(secret) = bundled {
            assert!(setup.get("requires_agy_client_config").is_none());
            assert!(!setup.to_string().contains(secret));
        } else {
            assert_eq!(setup["requires_agy_client_config"], true);
            let missing = client_invoke(&app, "auth_submit_oauth_code", json!({
                "authProvider":"agy_oauth", "sessionId":setup["session_id"], "state":setup["device_code"], "code":"4/unconfigured"
            })).await;
            assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
        }
        assert!(forms.lock().unwrap().is_empty());

        let registration =
            json!({"clientId":"issued-web-client","clientSecret":"test-client-secret"});
        let mut finish_default = json!({
            "authProvider":"agy_oauth", "sessionId":setup["session_id"], "state":setup["device_code"],
            "code":"4/original-session", "agyOAuthClient":registration
        });
        let wrong_client =
            client_invoke(&app, "auth_submit_oauth_code", finish_default.clone()).await;
        assert_eq!(wrong_client.status(), StatusCode::BAD_REQUEST);
        finish_default["agyOAuthClient"] =
            json!({"clientId":AGY_OAUTH_CLIENT_ID,"clientSecret":"account-secret-fixture"});
        let mut insecure_finish = json_request(
            Method::POST,
            "/web-api/invoke/auth_submit_oauth_code",
            finish_default.clone(),
            None,
        );
        for (name, value) in [
            ("x-forwarded-host", "client.example"),
            ("x-forwarded-proto", "http"),
            ("origin", "http://client.example"),
        ] {
            insecure_finish
                .headers_mut()
                .insert(name, value.parse().unwrap());
        }
        let insecure_finish = app
            .clone()
            .oneshot(client_router_ingress_request(insecure_finish, "auth_submit_oauth_code").await)
            .await
            .unwrap();
        assert_eq!(insecure_finish.status(), StatusCode::FORBIDDEN);
        assert!(forms.lock().unwrap().is_empty());
        let mut insecure = json_request(
            Method::POST,
            "/web-api/invoke/auth_start_login",
            json!({"authProvider":"agy_oauth", "agyOAuthClient":registration}),
            None,
        );
        for (name, value) in [
            ("x-forwarded-host", "client.example"),
            ("x-forwarded-proto", "http"),
            ("origin", "http://client.example"),
        ] {
            insecure.headers_mut().insert(name, value.parse().unwrap());
        }
        let insecure = app
            .clone()
            .oneshot(client_router_ingress_request(insecure, "auth_start_login").await)
            .await
            .unwrap();
        assert_eq!(insecure.status(), StatusCode::FORBIDDEN);
        let wrong_mode = client_invoke(
            &app,
            "auth_start_login",
            json!({
                "authProvider":"agy_oauth","oauthFlowMode":"localhost","agyOAuthClient":registration
            }),
        )
        .await;
        assert_eq!(wrong_mode.status(), StatusCode::BAD_REQUEST);
        let start = client_invoke(
            &app,
            "auth_start_login",
            json!({"authProvider":"agy_oauth", "agyOAuthClient":registration}),
        )
        .await;
        assert_eq!(start.status(), StatusCode::OK);
        let login = json_body(start).await;
        assert_eq!(login["flow"], "web_paste");
        assert!(login.get("requires_agy_client_config").is_none());
        let url = url::Url::parse(login["verification_uri"].as_str().unwrap()).unwrap();
        let params: BTreeMap<_, _> = url.query_pairs().collect();
        assert_eq!(url.host_str(), Some("accounts.google.com"));
        assert_eq!(params["redirect_uri"], REDIRECT);
        assert_eq!(params["state"], login["device_code"].as_str().unwrap());
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["client_id"], "issued-web-client");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["access_type"], "offline");
        assert_eq!(params["prompt"], "consent");
        assert_eq!(params["scope"].split_whitespace().count(), 7);
        assert!(!login.to_string().contains("test-client-secret"));
        assert!(!login.to_string().contains("code_verifier"));

        let mut args = json!({"authProvider":"agy_oauth", "sessionId":login["session_id"],
            "state":login["device_code"], "code":"https://antigravity.google/oauth-callback?code=test"});
        let malformed = client_invoke(&app, "auth_submit_oauth_code", args.clone()).await;
        assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
        let callback = format!(
            "/api/accounts/login/callback?state={}&code=ignored",
            params["state"]
        );
        let public = app
            .clone()
            .oneshot(json_request(Method::GET, &callback, Value::Null, None))
            .await
            .unwrap();
        assert_eq!(public.status(), StatusCode::FORBIDDEN);
        assert!(forms.lock().unwrap().is_empty());
        args["code"] = json!(" 4/test-one-time-code ");
        let completed = client_invoke(&app, "auth_submit_oauth_code", args.clone()).await;
        assert_eq!(completed.status(), StatusCode::OK);
        let account = json_body(completed).await;
        assert_eq!(account["provider"], "agy_oauth");
        assert_eq!(account["email"], EMAIL);
        for private in [
            "test-access",
            "test-refresh",
            "test-one-time-code",
            "test-client-secret",
        ] {
            assert!(!account.to_string().contains(private));
        }
        let id = account["id"].as_str().unwrap();
        assert_ne!(id, EMAIL);
        let duplicate = client_invoke(&app, "auth_submit_oauth_code", args).await;
        assert_eq!(json_body(duplicate).await["id"], id);
        assert_eq!(forms.lock().unwrap().len(), 1);
        let refresh = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/api/accounts/{id}/refresh"),
                Value::Null,
                Some(&owner),
            ))
            .await
            .unwrap();
        assert_eq!(refresh.status(), StatusCode::OK);
        {
            let _same_hub_id = TestEnv::set(
                "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID",
                AGY_OAUTH_CLIENT_ID,
            );
            let _hub_secret = TestEnv::set(
                "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET",
                "deployment-hub-secret",
            );
            check_failed_exchange(&app, "4/denied").await;
            let _agy_secret = TestEnv::set(
                "TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET",
                "deployment-agy-secret",
            );
            check_failed_exchange(&app, "4/no-refresh").await;
        }
        let saved = state.find_account_by_id(id).await.unwrap();
        assert_eq!(saved.access_token.as_deref(), Some("test-renewed"));
        assert_eq!(saved.refresh_token.as_deref(), Some("test-refresh"));
        assert_eq!(saved.raw.as_ref().unwrap()["clientId"], "issued-web-client");
        assert_eq!(
            saved.raw.as_ref().unwrap()["clientSecret"],
            "test-client-secret"
        );
        let on_disk = std::fs::read_to_string(state.config_dir.join("accounts.json")).unwrap();
        assert!(!on_disk.contains("test-client-secret"));
        let reloaded = tokenswitch_client::domain::accounts::store::AccountStore::load_or_default(
            &state.config_dir,
        )
        .unwrap();
        let restored = reloaded.accounts.iter().find(|a| a.id == id).unwrap();
        assert_eq!(
            restored.raw.as_ref().unwrap()["clientSecret"],
            "test-client-secret"
        );
        assert_eq!(
            state
                .find_account_by_id(EMAIL)
                .await
                .unwrap()
                .refresh_token
                .as_deref(),
            Some("hub-only")
        );
        let requests = forms.lock().unwrap().clone();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0]["grant_type"], "authorization_code");
        assert_eq!(requests[0]["redirect_uri"], REDIRECT);
        assert_eq!(requests[0]["code"], "4/test-one-time-code");
        assert_eq!(requests[0]["client_secret"], "test-client-secret");
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(requests[0]["code_verifier"].as_bytes())),
            params["code_challenge"]
        );
        assert_eq!(requests[0]["client_id"], "issued-web-client");
        assert_eq!(requests[1]["client_id"], "issued-web-client");
        assert_eq!(requests[1]["client_secret"], "test-client-secret");
        assert_eq!(requests[2]["client_id"], AGY_OAUTH_CLIENT_ID);
        assert_eq!(requests[2]["client_secret"], "deployment-hub-secret");
        assert_eq!(requests[3]["client_id"], AGY_OAUTH_CLIENT_ID);
        assert_eq!(requests[3]["client_secret"], "deployment-agy-secret");
        assert_eq!(requests[1]["grant_type"], "refresh_token");
        assert_eq!(requests[1]["refresh_token"], "test-refresh");
        assert!(!requests[1].contains_key("scope"));

        if bundled.is_some() {
            // A configured session rejects attempts to substitute a secret at submission.
            let substituted =
                client_invoke(&app, "auth_submit_oauth_code", finish_default.clone()).await;
            assert_eq!(substituted.status(), StatusCode::BAD_REQUEST);
            finish_default
                .as_object_mut()
                .unwrap()
                .remove("agyOAuthClient");
        }
        let expected_secret = bundled.unwrap_or("account-secret-fixture");
        let completed = client_invoke(&app, "auth_submit_oauth_code", finish_default.clone()).await;
        assert_eq!(completed.status(), StatusCode::OK);
        let account = json_body(completed).await;
        assert!(!account.to_string().contains(expected_secret));
        let repeated = client_invoke(&app, "auth_submit_oauth_code", finish_default).await;
        assert_eq!(json_body(repeated).await["id"], account["id"]);
        let refresh = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/api/accounts/{}/refresh", account["id"].as_str().unwrap()),
                Value::Null,
                Some(&owner),
            ))
            .await
            .unwrap();
        assert_eq!(refresh.status(), StatusCode::OK);
        assert!(!json_body(refresh)
            .await
            .to_string()
            .contains(expected_secret));
        let requests = forms.lock().unwrap().clone();
        assert_eq!(requests.len(), 6);
        assert_eq!(requests[4]["code"], "4/original-session");
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(requests[4]["code_verifier"].as_bytes())),
            default_params["code_challenge"]
        );
        assert_eq!(requests[5]["grant_type"], "refresh_token");
        for request in &requests[4..] {
            assert_eq!(request["client_id"], AGY_OAUTH_CLIENT_ID);
            assert!(request["client_secret"] == expected_secret);
        }

        let reloaded = tokenswitch_client::domain::accounts::store::AccountStore::load_or_default(
            &state.config_dir,
        )
        .unwrap();
        let saved = reloaded.accounts.iter().find(|a| a.id == id).unwrap();
        let raw = saved.raw.as_ref().unwrap();
        assert_eq!(raw["clientId"], AGY_OAUTH_CLIENT_ID);
        if let Some(secret) = bundled {
            assert!(raw.get("clientSecret").is_none());
            assert!(!raw.to_string().contains(secret));
        }
        {
            let _other_hub_id =
                TestEnv::set("TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID", "different-hub");
            let _other_hub_secret = TestEnv::set(
                "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET",
                "other-hub-secret",
            );
            let exchange = || {
                build_authorization_code_request(
                    ProviderType::AgyOAuth,
                    "code",
                    REDIRECT,
                    Some("verifier"),
                    "state",
                )
            };
            match bundled {
                Some(secret) => assert!(exchange().unwrap().body["client_secret"] == secret),
                None => assert!(exchange().is_err()),
            }
            let _other_agy_id = TestEnv::set("TOKENSWITCH_CLIENT_AGY_CLIENT_ID", "different-agy");
            let custom = exchange().unwrap();
            assert_eq!(custom.body["client_id"], "different-agy");
            assert!(custom.body.get("client_secret").is_none());
            let _other_agy_secret =
                TestEnv::set("TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET", "other-agy-secret");
            let refresh = build_refresh_request(ProviderType::AgyOAuth, saved).unwrap();
            assert_eq!(refresh.body["client_id"], AGY_OAUTH_CLIENT_ID);
            assert!(refresh.body["client_secret"] == expected_secret);
        }

        // Code-only login with an explicitly selected Agy ID and the matching Hub registration.
        let _agy_id = TestEnv::set("TOKENSWITCH_CLIENT_AGY_CLIENT_ID", AGY_OAUTH_CLIENT_ID);
        let _hub_id = TestEnv::set(
            "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID",
            AGY_OAUTH_CLIENT_ID,
        );
        let _hub_secret = TestEnv::set(
            "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET",
            "deployment-hub-secret",
        );
        let start = client_invoke(
            &app,
            "auth_start_login",
            json!({"authProvider":"agy_oauth"}),
        )
        .await;
        assert_eq!(start.status(), StatusCode::OK);
        let login = json_body(start).await;
        assert!(login.get("requires_agy_client_config").is_none());
        assert!(!login.to_string().contains("deployment-hub-secret"));
        let completed = client_invoke(&app, "auth_submit_oauth_code", json!({
            "authProvider":"agy_oauth", "sessionId":login["session_id"], "state":login["device_code"], "code":"4/code-only"
        })).await;
        assert_eq!(completed.status(), StatusCode::OK);
        let account = json_body(completed).await;
        assert_eq!(account["id"], id);
        assert!(!account.to_string().contains("deployment-hub-secret"));
        let refresh = app
            .oneshot(json_request(
                Method::POST,
                &format!("/api/accounts/{id}/refresh"),
                Value::Null,
                Some(&owner),
            ))
            .await
            .unwrap();
        assert_eq!(refresh.status(), StatusCode::OK);
        let requests = forms.lock().unwrap();
        assert_eq!(requests.len(), 8);
        assert_eq!(requests[6]["code"], "4/code-only");
        assert_eq!(requests[7]["grant_type"], "refresh_token");
        for request in &requests[6..] {
            assert_eq!(request["client_id"], AGY_OAUTH_CLIENT_ID);
            assert_eq!(request["client_secret"], "deployment-hub-secret");
        }
        tls_task.abort();
        proxy_task.abort();
    }
}
