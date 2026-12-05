mod agy_oauth {
    use super::*;
    use sha2::Digest;
    use tokenswitch_client::domain::accounts::agy;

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

    #[tokio::test]
    async fn signed_web_paste() {
        let state = test_state();
        let app = app_router(state.clone());
        let owner = setup_and_login(&app).await;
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

        let build_inputs = option_env!("TOKENSWITCH_BUNDLED_AGY_CLIENT_ID")
            .zip(option_env!("TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET"))
            .map(|(client_id, client_secret)| (client_id.trim(), client_secret.trim()))
            .filter(|(client_id, client_secret)| !client_id.is_empty() && !client_secret.is_empty());
        let Some((client_id, client_secret)) = build_inputs else {
            let response = client_invoke(
                &app,
                "auth_start_login",
                json!({"authProvider":"agy_oauth"}),
            )
            .await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            assert!(json_body(response)
                .await
                .to_string()
                .contains("This build lacks the Antigravity OAuth registration"));
            return;
        };
        let seen = Arc::new(Mutex::new(Vec::<BTreeMap<String, String>>::new()));
        let captured = seen.clone();
        let upstream = Router::new().route("/token", post(move |axum::Form(form): axum::Form<BTreeMap<String, String>>| {
            let seen = captured.clone();
            async move {
                let mut forms = seen.lock().unwrap();
                if forms.len() == 5 {
                    forms.push(form);
                    return (StatusCode::BAD_REQUEST, Json(json!({
                        "error":"invalid_grant", "error_description":"private-upstream-diagnostic",
                    })));
                }
                let result = match form.get("code").map(String::as_str) {
                    Some("4/missing-refresh") => json!({"access_token":"incomplete-access","expires_in":3600}),
                    Some(_) => json!({"access_token":"local-access","refresh_token":"local-refresh","expires_in":3600}),
                    None if form["refresh_token"] == "local-refresh" => json!({"access_token":"local-renewed","refresh_token":"rotated-refresh","expires_in":3600}),
                    None => json!({"access_token":"local-renewed","expires_in":3600}),
                };
                forms.push(form);
                (StatusCode::OK, Json(result))
            }
        })).route("/oauth2/v1/userinfo",get(|| async { Json(json!({"id":"stable-google-id","email":"user@example.org"})) }));
        let (proxy, tls, tunnel) = spawn_fixed_endpoint_tls_mock(upstream).await;
        install_fixed_endpoint_test_client(&state, proxy).await;
        for args in [
            json!({"authProvider":"antigravity_oauth"}),
            json!({"authProvider":"agy_oauth","oauthFlowMode":"localhost"}),
            json!({"authProvider":"agy_oauth","redirectUri":"http://127.0.0.1:41234/callback"}),
            json!({"authProvider":"agy_oauth","redirectUri":"https://client.example/callback"}),
        ] {
            assert!(client_invoke(&app, "auth_start_login", args)
                .await
                .status()
                .is_client_error());
        }
        let resp = client_invoke(
            &app,
            "auth_start_login",
            json!({"authProvider":"agy_oauth"}),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);
        let start = json_body(resp).await;
        assert_eq!(start["flow"], "web_paste");
        let url = url::Url::parse(start["verification_uri"].as_str().unwrap()).unwrap();
        let params: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(
            url.origin().ascii_serialization(),
            "https://accounts.google.com"
        );
        assert_eq!(params["client_id"], client_id);
        assert_eq!(params["redirect_uri"], agy::CALLBACK);
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["access_type"], "offline");
        assert_eq!(params["scope"].split_whitespace().count(), 7);
        assert!(!params.contains_key("client_secret"));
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
        let mut args = json!({"authProvider":"agy_oauth","sessionId": start["session_id"],"state": start["device_code"],"code":"https://antigravity.google/oauth-callback?code=test"});
        assert!(client_invoke(&app, "auth_submit_oauth_code", args.clone())
            .await
            .status()
            .is_client_error());
        args["code"] = json!("4/local-test-code");
        args["state"] = json!("unrelated-session");
        assert!(client_invoke(&app, "auth_submit_oauth_code", args.clone())
            .await
            .status()
            .is_client_error());
        assert!(seen.lock().unwrap().is_empty());
        let wrong_principal = app.clone().oneshot(json_request(Method::POST, "/api/accounts/login/finish",
            json!({"sessionId":start["session_id"], "state":start["device_code"], "code":"4/local-test-code", "executeTokenExchange": true}), Some(&owner))).await.unwrap();
        assert_eq!(wrong_principal.status(), StatusCode::FORBIDDEN);
        let args = json!({"authProvider":"agy_oauth", "deviceCode":start["device_code"], "code":"4/local-test-code"});

        let completed = client_invoke(&app, "auth_submit_oauth_code", args.clone()).await;
        let status = completed.status();
        let account = json_body(completed).await;
        assert_eq!(status, StatusCode::OK, "{account}");
        assert_eq!(account["email"], "user@example.org");
        assert_eq!(account["provider"], "agy_oauth");
        assert_eq!(account["requiresReauthorization"], false);
        assert!(!account.to_string().contains("local-refresh"));
        let replay = client_invoke(&app, "auth_submit_oauth_code", args).await;
        assert_eq!(json_body(replay).await["id"], account["id"]);

        let rebind = json_body(
            client_invoke(
                &app,
                "auth_start_login",
                json!({"authProvider":"agy_oauth"}),
            )
            .await,
        )
        .await;
        let incomplete = client_invoke(
            &app,
            "auth_submit_oauth_code",
            json!({
                "authProvider":"agy_oauth", "sessionId":rebind["session_id"],
                "state":rebind["device_code"], "code":"4/missing-refresh",
            }),
        )
        .await;
        assert_eq!(incomplete.status(), StatusCode::BAD_GATEWAY);
        assert!(json_body(incomplete)
            .await
            .to_string()
            .contains("agy_login_restart_required"));

        let account_id = account["id"].as_str().unwrap();
        assert_eq!(
            state
                .find_account_by_id(account_id)
                .await
                .unwrap()
                .access_token
                .as_deref(),
            Some("local-access")
        );
        let refresh_url = format!("/api/accounts/{account_id}/refresh");
        let config_dir = state.config_dir.clone();
        let accounts_file = tokenswitch_client::domain::accounts::store::accounts_path(&config_dir);
        let saved = std::fs::read_to_string(accounts_file).unwrap();
        assert!(!saved.contains("local-refresh"));
        tokenswitch_client::state::stop_client_tunnel(&state).await;
        let stopped = Arc::downgrade(&state);
        drop(app);
        drop(state);
        tokio::time::timeout(Duration::from_secs(5), async {
            while stopped.strong_count() != 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("old instance must release its data directory before restart");
        let restarted = load_test_state(Ipv4Addr::LOCALHOST.into(), config_dir);
        install_fixed_endpoint_test_client(&restarted, proxy).await;
        let app = app_router(restarted.clone());
        let owner = login_test_admin(&app).await;
        let plan_url = format!("/api/accounts/{account_id}/refresh-plan");
        let plan = json_body(
            app.clone()
                .oneshot(json_request(
                    Method::GET,
                    &plan_url,
                    Value::Null,
                    Some(&owner),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(
            plan["refreshRequest"]["body"]["client_secret"],
            "[REDACTED]"
        );
        assert_eq!(
            plan["refreshRequest"]["body"]["refresh_token"],
            "[REDACTED]"
        );
        for _ in 0..3 {
            let refresh = app
                .clone()
                .oneshot(json_request(
                    Method::POST,
                    &refresh_url,
                    Value::Null,
                    Some(&owner),
                ))
                .await
                .unwrap();
            let status = refresh.status();
            let body = json_body(refresh).await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        let revoked = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &refresh_url,
                Value::Null,
                Some(&owner),
            ))
            .await
            .unwrap();
        assert_eq!(revoked.status(), StatusCode::BAD_REQUEST);
        assert!(!json_body(revoked)
            .await
            .to_string()
            .contains("private-upstream-diagnostic"));
        let status = json_body(
            client_invoke(&app, "auth_get_status", json!({"authProvider":"agy_oauth"})).await,
        )
        .await;
        assert_eq!(status["authenticated"], false);
        assert_eq!(status["accounts"][0]["requiresReauthorization"], true);

        let forms = seen.lock().unwrap();
        assert_eq!(forms.len(), 6);
        assert_eq!(forms[0]["code"], "4/local-test-code");
        assert_eq!(forms[0]["redirect_uri"], agy::CALLBACK);
        assert_eq!(
            params["code_challenge"],
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(sha2::Sha256::digest(forms[0]["code_verifier"].as_bytes()))
        );
        for form in forms.iter() {
            assert_eq!(form["client_id"], client_id);
            assert!(
                form.get("client_secret").map(String::as_str) == Some(client_secret),
                "the same registration must sign every token request"
            );
        }
        assert_eq!(forms[2]["grant_type"], "refresh_token");
        assert_eq!(forms[2]["refresh_token"], "local-refresh");
        assert_eq!(forms[3]["refresh_token"], "rotated-refresh");
        assert_eq!(forms[4]["refresh_token"], "rotated-refresh");
        tls.abort();
        tunnel.abort();
    }

    #[tokio::test]
    async fn local_web_paste_requires_the_same_live_admin_session() {
        if agy::client_id().is_none() {
            return;
        }
        let state = test_state();
        let app = app_router(state.clone());
        setup_and_login(&app).await;
        let password_login = || {
            json_request(
                Method::POST,
                "/web-api/auth/password/login",
                json!({"password":"password123"}),
                None,
            )
        };
        let session = json_body(app.clone().oneshot(password_login()).await.unwrap()).await;
        let other = json_body(app.clone().oneshot(password_login()).await.unwrap()).await;
        let bearer = session["accessToken"].as_str().unwrap();
        let start = json_body(
            app.clone()
                .oneshot(json_request(
                    Method::POST,
                    "/web-api/invoke/auth_start_login",
                    json!({"authProvider":"agy_oauth"}),
                    Some(bearer),
                ))
                .await
                .unwrap(),
        )
        .await;
        let submit = |token| {
            json_request(
                Method::POST,
                "/web-api/invoke/auth_submit_oauth_code",
                json!({"authProvider":"agy_oauth", "sessionId":start["session_id"], "state":start["device_code"], "code":"4/local-test-code"}),
                Some(token),
            )
        };
        let wrong_session = app
            .clone()
            .oneshot(submit(other["accessToken"].as_str().unwrap()))
            .await
            .unwrap();
        assert_eq!(wrong_session.status(), StatusCode::FORBIDDEN);

        let rotated = json_body(
            app.clone()
                .oneshot(json_request(
                    Method::POST,
                    "/web-api/auth/password/refresh",
                    json!({"refreshToken":session["refreshToken"]}),
                    None,
                ))
                .await
                .unwrap(),
        )
        .await;
        let bearer = rotated["accessToken"].as_str().unwrap();
        let sent = Arc::new(tokio::sync::Notify::new());
        let resume = Arc::new(tokio::sync::Notify::new());
        let mock_sent = sent.clone();
        let mock_resume = resume.clone();
        let upstream = Router::new()
            .route("/token", post(move || async move {
                mock_sent.notify_one();
                mock_resume.notified().await;
                Json(json!({"access_token":"local-access","refresh_token":"local-refresh","expires_in":3600}))
            }))
            .route("/oauth2/v1/userinfo", get(|| async {Json(json!({"id":"local-google-id"}))}));
        let (proxy, tls, tunnel) = spawn_fixed_endpoint_tls_mock(upstream).await;
        install_fixed_endpoint_test_client(&state, proxy).await;
        let request = tokio::spawn(app.clone().oneshot(submit(bearer)));
        tokio::time::timeout(Duration::from_secs(5), sent.notified())
            .await
            .unwrap();
        let duplicate = app.clone().oneshot(submit(bearer)).await.unwrap();
        assert_eq!(duplicate.status(), StatusCode::CONFLICT);
        let logout = app
            .oneshot(json_request(
                Method::POST,
                "/web-api/auth/password/logout",
                Value::Null,
                Some(bearer),
            ))
            .await
            .unwrap();
        assert_eq!(logout.status(), StatusCode::OK);
        resume.notify_one();
        let finish = tokio::time::timeout(Duration::from_secs(5), request)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(finish.status(), StatusCode::FORBIDDEN);
        assert!(state
            .find_account_by_id("agy:local-google-id")
            .await
            .is_none());
        tls.abort();
        tunnel.abort();
    }
}
