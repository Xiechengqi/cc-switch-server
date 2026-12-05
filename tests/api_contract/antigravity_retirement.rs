#[tokio::test]
async fn antigravity_upgrade_preserves_history_but_cannot_execute_or_rebind_credentials() {
    let initial = test_state();
    let app = app_router(initial.clone());
    let _ = setup_and_login(&app).await;
    configure_share_router_identity(&initial).await;
    let config_dir = initial.config_dir.clone();
    // A reachable upstream makes an accidental dispatch observable.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let kinds = [
        (ProviderType::AntigravityOAuth, "gemini.antigravity_oauth"),
        (ProviderType::AgyOAuth, "gemini.antigravity_cli"),
    ];
    for (kind, profile) in kinds {
        let id = kind.as_str();
        let mut input = test_account_input(id, kind);
        input.expires_at = Some(i64::MAX / 2);
        input.raw =
            Some(json!({"clientSecret":"retired-secret-fixture","projectId":"prior-project"}));
        initial
            .mutate_accounts_immediate(|accounts| {
                accounts.upsert(input);
            })
            .await
            .unwrap();
        let settings_config = json!({
            "baseUrl": origin,
            "env": {"GOOGLE_GEMINI_BASE_URL": origin},
            "modelCatalog": {"prior-model": {}}
        });
        let provider = Provider {
            id: id.into(),
            name: id.into(),
            category: None,
            settings_config,
            meta: Some(ProviderMeta {
                provider_type: Some(id.into()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".into()),
                    auth_provider: Some(id.into()),
                    account_id: Some(id.into()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        };
        initial
            .mutate_providers_immediate(move |providers| {
                providers.upsert_with_resource(
                    AppKind::Gemini,
                    provider,
                    ProviderResourceMetadata {
                        profile_id: Some(ProfileId::parse(profile).unwrap()),
                        profile_schema_revision: Some(1),
                        revision: 3,
                        ..Default::default()
                    },
                );
            })
            .await
            .unwrap();
        initial
            .mutate_shares_immediate(|shares| {
                let mut input = test_share_input_for_app(id, AppKind::Gemini, id, kind);
                input.enabled = Some(true);
                input.status = Some("active".into());
                input.bindings = vec![ShareBinding {
                    app: AppKind::Gemini,
                    provider_id: id.into(),
                    provider_type: kind,
                }];
                shares.upsert(input).unwrap();
                shares.apply_capacity_pool_ids(&BTreeMap::from([(
                    id.into(),
                    format!("prior-pool-{id}"),
                )]));
            })
            .await
            .unwrap();
        let mut log = share_user_quota_log(id, "owner@example.com", 17);
        log.app = AppKind::Gemini;
        log.provider_type = kind;
        log.provider_id = id.into();
        log.account_ref = Some(id.into());
        log.profile_id = Some(profile.into());
        initial.push_usage_log(log).await.unwrap();
    }
    let backup = initial
        .create_consistent_backup(Some("retirement upgrade fixture".into()))
        .await
        .unwrap();
    let accounts_file = tokenswitch_client::domain::accounts::store::accounts_path(&config_dir);
    let encrypted = std::fs::read_to_string(accounts_file).unwrap();
    assert!(!encrypted.contains("retired-secret-fixture"));
    assert!(!encrypted.contains("refresh-token"));
    tokenswitch_client::state::stop_client_tunnel(&initial).await;
    let stopped = Arc::downgrade(&initial);
    drop(app);
    drop(initial);
    tokio::time::timeout(Duration::from_secs(5), async {
        while stopped.strong_count() != 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("old instance must release its data directory before restart");
    let state = load_test_state(IpAddr::V4(Ipv4Addr::LOCALHOST), config_dir);
    let app = app_router(state.clone());
    let token = login_test_admin(&app).await;
    for (kind, profile) in kinds {
        let id = kind.as_str();
        let share = state
            .mutate_shares(|shares| shares.get(id).unwrap().clone())
            .await;
        assert_eq!(share.capacity_pool_id, format!("prior-pool-{id}"));
        assert_eq!(share.status, "active");
        assert!(share.integrity_error.is_none());
        let row = state
            .provider_views(Some(AppKind::Gemini))
            .await
            .into_iter()
            .find(|p| p.provider.id == id)
            .unwrap();
        assert_eq!(row.profile_id.unwrap().as_str(), profile);
        assert!(row.runtime.is_none());
        assert!(state
            .provider_runtime_plan(AppKind::Gemini, id)
            .await
            .is_none());
        let listed = app
            .clone()
            .oneshot(json_request(
                Method::GET,
                "/api/accounts",
                Value::Null,
                Some(&token),
            ))
            .await
            .unwrap();
        let listed = json_body(listed).await;
        assert!(listed["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id));
        assert!(!listed.to_string().contains("retired-secret-fixture"));
        let status = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/auth_get_status",
                json!({"authProvider":id}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(status.status(), StatusCode::OK);
        let status = json_body(status).await;
        assert_eq!(status["authenticated"], false);
        assert_eq!(status["accounts"][0]["id"], id);
        for (path, body) in [
            (
                "/api/accounts/login/start",
                json!({"providerType":id,"redirectUri":"http://127.0.0.1/legacy-callback"}),
            ),
            (
                "/api/accounts",
                json!({"providerType":id,"id":"unexpected","accessToken":"injected-token"}),
            ),
            (
                "/api/providers/from-preset",
                json!({"app":"gemini","profileId":profile,"accountId":id,"clientRequestId":"unexpected"}),
            ),
        ] {
            let resp = app
                .clone()
                .oneshot(json_request(Method::POST, path, body, Some(&token)))
                .await
                .unwrap();
            assert!(resp.status().is_client_error(), "{path} {}", resp.status());
        }
        for (method, suffix) in [
            (Method::POST, "refresh"),
            (Method::GET, "quota?refresh=true"),
        ] {
            let path = format!("/api/accounts/{id}/{suffix}");
            let resp = app
                .clone()
                .oneshot(json_request(method, &path, Value::Null, Some(&token)))
                .await
                .unwrap();
            assert!(resp.status().is_client_error(), "{path} {}", resp.status());
        }
        for (method, path) in [
            (Method::GET, "/v1beta/models"),
            (Method::POST, "/v1beta/models/prior-model:generateContent"),
            (
                Method::POST,
                "/v1beta/models/prior-model:streamGenerateContent",
            ),
            (Method::POST, "/v1beta/models/prior-model:countTokens"),
        ] {
            let req = json_request(
                method,
                path,
                json!({"contents":[{"parts":[{"text":"hello"}]}]}),
                None,
            );
            let req = router_ingress_request(req, Some(id), id).await;
            let resp = app.clone().oneshot(req).await.unwrap();
            let status = resp.status();
            let body = json_body(resp).await;
            assert_eq!(status, StatusCode::GONE, "{id} {path}: {body}");
        }
        let before = state.usage_snapshot().await;
        assert_eq!(before.logs.len(), 2);
        assert!(before
            .logs
            .iter()
            .any(|log| log.provider_type == kind && log.account_ref.as_deref() == Some(id)));
        let preview = state
            .provider_reference_preview(AppKind::Gemini, id)
            .await
            .unwrap();
        assert!(preview.blocked);
        let remove = app
            .clone()
            .oneshot(json_request(
                Method::DELETE,
                &format!("/api/accounts/{id}"),
                Value::Null,
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(remove.status(), StatusCode::CONFLICT);
        let revision = state
            .mutate_shares(|shares| shares.get(id).unwrap().config_revision)
            .await;
        let unbind = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/api/shares/{id}/bindings/remove"),
                json!({"app":"gemini","providerId":id,"expectedConfigRevision":revision}),
                Some(&token),
            ))
            .await
            .unwrap();
        let status = unbind.status();
        let body = json_body(unbind).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["deletedShare"], true);
        assert!(state
            .delete_provider_command(AppKind::Gemini, id.into(), preview.revision)
            .await
            .unwrap()
            .unwrap());
        let remove = app
            .clone()
            .oneshot(json_request(
                Method::DELETE,
                &format!("/api/accounts/{id}"),
                Value::Null,
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(remove.status(), StatusCode::OK);
        assert!(state.find_account_by_id(id).await.is_none());
    }
    state.restore_backup_command(backup.id).await.unwrap();
    for (kind, profile) in kinds {
        let id = kind.as_str();
        let account = state.find_account_by_id(id).await.unwrap();
        assert_eq!(account.refresh_token.as_deref(), Some("refresh-token"));
        assert_eq!(
            account.raw.unwrap()["clientSecret"],
            "retired-secret-fixture"
        );
        assert!(
            state
                .provider_reference_preview(AppKind::Gemini, id)
                .await
                .unwrap()
                .blocked
        );
        assert!(state
            .provider_runtime_plan(AppKind::Gemini, id)
            .await
            .is_none());
        assert!(state
            .usage_snapshot()
            .await
            .logs
            .iter()
            .any(|log| log.provider_type == kind
                && log.profile_id.as_deref() == Some(profile)
                && log.account_ref.as_deref() == Some(id)));
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}
