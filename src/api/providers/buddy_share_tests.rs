#[tokio::test]
async fn signed_buddy_catalog_and_generation_follow_the_same_product_site_and_policy() {
    use crate::api::grok_catalog_provider_tests::{
        configure_test_router, configure_test_share_binding, request_json, router_ingress_request,
        signed_catalog_get,
    };
    use crate::domain::codebuddy::CodeBuddySite;
    for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
        for (site, first, second) in [
            (CodeBuddySite::Cn, "hy3", "glm-5.2"),
            (CodeBuddySite::Intl, "default-model", "fast-model"),
        ] {
            let config = json!({"code":0,"data":{"models":[
                {"id":first,"supportsReasoning":false,"supportsImages":false,"supportsToolCall":false},
                {"id":second,"supportsReasoning":false,"supportsImages":true,"supportsToolCall":true}],
                "agents":[{"name":"cli","models":[first,second]}]}});
            let (origin, observed, upstream) =
                serve_buddy_provider_api_fixture(Some(config), first, true).await;
            let state = provider_api_test_state("buddy-share-policy");
            crate::repository::server_sqlite::activate_authority(&state.config_dir).unwrap();
            let ex =
                install_buddy_execution_for_site(&state, origin, AppKind::Codex, product, site)
                    .await;
            let dir = state.config_dir.clone();
            state
                .mutate_providers_immediate(move |p| p.promote_to_s2(&dir))
                .await
                .unwrap()
                .unwrap();
            configure_test_router(&state).await;
            configure_test_share_binding(
                &state,
                "buddy-share",
                AppKind::Codex,
                ex.stored.provider.id.clone(),
                product,
            )
            .await;
            for policy in [first, "passthrough", "auto", "revoked"] {
                let provider_id = ex.stored.provider.id.clone();
                state
                    .mutate_providers_immediate(move |store| {
                        let mut stored = store
                            .providers
                            .iter()
                            .find(|p| p.provider.id == provider_id)
                            .unwrap()
                            .clone();
                        let settings = &mut stored.provider.settings_config;
                        settings["modelMapping"] = if policy == "passthrough" {
                            json!({"mode": "passthrough"})
                        } else {
                            json!({"mode": "single", "upstreamModel": policy})
                        };
                        settings["modelCatalog"] = json!({"models": [
                            {"model": "local-alias", "upstreamModel": first},
                            {"model": "off", "upstreamModel": first, "enabled": false}
                        ]});
                        store.upsert_with_resource(stored.app, stored.provider, stored.resource);
                    })
                    .await
                    .unwrap();
                let list = signed_catalog_get(
                    &state,
                    "buddy-share",
                    "/v1/models?app=codex",
                    StatusCode::OK,
                )
                .await;
                let rows = list["data"].as_array().unwrap();
                let ids = rows
                    .iter()
                    .map(|r| r["id"].as_str().unwrap())
                    .collect::<std::collections::BTreeSet<_>>();
                let expected: std::collections::BTreeSet<_> = match policy {
                    "passthrough" => [first, second].into_iter().collect(),
                    "auto" => ["auto"].into_iter().collect(),
                    "revoked" => Default::default(),
                    _ => [first, "local-alias"].into_iter().collect(),
                };
                assert_eq!(ids, expected, "{product:?}/{site:?}/{policy}");
                if policy == "revoked" {
                    continue;
                }
                if policy == "auto" {
                    assert_eq!(rows[0]["selection"], "request_dependent");
                    assert!(rows[0].get("inputModalities").is_none());
                } else if policy == first {
                    assert!(rows.iter().all(|row| row["supportsTools"] == false));
                }
                let chat = |model: &str, content: Value| json!({"model":model,"messages":[{"role":"user","content":content}],"stream":false});
                let mut cases = Vec::new();
                if policy == "auto" {
                    let mut tools = chat("auto", json!("hi"));
                    tools["tools"] = json!([{"type":"function","function":{"name":"lookup","parameters":{"type":"object","properties":{}}}}]);
                    let image = json!([{"type":"image_url","image_url":{"url":"https://fixture.invalid/image.png"}}]);
                    cases.push((tools, second));
                    cases.push((chat("auto", image), second));
                    cases.push((chat("auto", json!("hi")), first));
                } else if policy == first {
                    cases.push((chat(second, json!("hi")), first));
                    cases.push((chat("local-alias", json!("hi")), first));
                } else {
                    cases.push((chat(second, json!("hi")), second));
                }
                for (body, expected_model) in cases {
                    let req = axum::extract::Request::builder()
                        .method("POST")
                        .uri("/v1/chat/completions")
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap();
                    let before = observed
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|r| r["path"] == crate::domain::codebuddy::CODEBUDDY_CHAT_PATH)
                        .count();
                    let req =
                        router_ingress_request(req, "buddy-model-policy", Some("buddy-share"))
                            .await;
                    let response = request_json(&state, req, StatusCode::OK).await;
                    assert_eq!(response["choices"][0]["finish_reason"], "stop");
                    let requests = observed.lock().unwrap();
                    let posts = requests
                        .iter()
                        .filter(|r| r["path"] == crate::domain::codebuddy::CODEBUDDY_CHAT_PATH)
                        .collect::<Vec<_>>();
                    assert_eq!(posts.len(), before + 1);
                    assert_eq!(posts.last().unwrap()["body"]["model"], expected_model);
                }
            }
            upstream.abort();
        }
    }
}
