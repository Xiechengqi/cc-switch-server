#[test]
fn buddy_codex_cli_preamble_tool_history_and_connection_probe_share_the_adapter() {
    use crate::domain::codebuddy::BUDDY_CODEX_CLI_PREAMBLE;
    use crate::domain::providers::runtime::build_provider_model_probe;

    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success]).await;
                let state = codebuddy_test_state("buddy-codex-preamble");
                let (id, _) = install_buddy_provider(
                    &state,
                    product,
                    "codex-preamble",
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "preamble-share",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                for stream in [false, true] {
                    let body = json!({
                        "model":"auto","stream":stream,
                        "instructions":format!("{BUDDY_CODEX_CLI_PREAMBLE}\n\n# AGENTS.md\nKeep project policy."),
                        "tools":[{"type":"function","name":"lookup","description":BUDDY_CODEX_CLI_PREAMBLE,
                            "parameters":{"type":"object","properties":{"q":{"type":"string"}}}}],
                        "input":[
                            {"role":"developer","content":"Developer policy: preserve me."},
                            {"role":"user","content":BUDDY_CODEX_CLI_PREAMBLE},
                            {"type":"function_call","call_id":"call-1","name":"lookup","arguments":json!({"q":BUDDY_CODEX_CLI_PREAMBLE}).to_string()},
                            {"type":"function_call_output","call_id":"call-1","output":BUDDY_CODEX_CLI_PREAMBLE},
                            {"role":"user","content":"Continue."}
                        ]
                    });
                    let response = super::forward_for_test_surface(
                        state.clone(),
                        ProxyRoute::CodexResponses,
                        id.clone(),
                        None,
                        codebuddy_headers(
                            "preamble-share",
                            "owner@example.com",
                            "preamble-session",
                        ),
                        Bytes::from(body.to_string()),
                    )
                    .await
                    .unwrap();
                    assert!(String::from_utf8_lossy(&collect(response).await).contains("ready"));
                    let observations = fixture.generation_observations();
                    let sent = &observations.last().unwrap().body;
                    assert_eq!(sent["messages"][0]["content"],
                        "You are a helpful coding assistant. You are expected to be precise, safe, and helpful.\n\n# AGENTS.md\nKeep project policy.");
                    assert_eq!(
                        sent["messages"][1]["content"],
                        "Developer policy: preserve me."
                    );
                    assert_eq!(sent["messages"][2]["content"], BUDDY_CODEX_CLI_PREAMBLE);
                    let args: Value = serde_json::from_str(
                        sent["messages"][3]["tool_calls"][0]["function"]["arguments"]
                            .as_str()
                            .unwrap(),
                    )
                    .unwrap();
                    assert_eq!(args["q"], BUDDY_CODEX_CLI_PREAMBLE);
                    assert_eq!(sent["messages"][4]["content"], BUDDY_CODEX_CLI_PREAMBLE);
                    assert_eq!(
                        sent["tools"][0]["function"]["description"],
                        BUDDY_CODEX_CLI_PREAMBLE
                    );
                    assert_eq!(sent["model"], site_model(site));

                    let probe = build_provider_model_probe(
                        AppKind::Codex,
                        product,
                        "auto",
                        "ping",
                        stream,
                        "probe-fingerprint",
                    );
                    let response = super::forward_for_test_surface(
                        state.clone(),
                        ProxyRoute::CodexResponses,
                        id.clone(),
                        None,
                        codebuddy_headers("preamble-share", "owner@example.com", "probe-session"),
                        Bytes::from(probe.body_json()),
                    )
                    .await
                    .unwrap();
                    collect(response).await;
                    let observations = fixture.generation_observations();
                    let sent = &observations.last().unwrap().body;
                    assert_eq!(sent["messages"][0]["content"],
                        "You are a helpful coding assistant. You are expected to be precise, safe, and helpful.");
                    assert_eq!(sent["max_tokens"], 1);
                }
                assert_eq!(fixture.count(&fixture.generation_requests), 4);
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                server.abort();
            }
        }
    });
}

#[test]
fn buddy_channel_policy_errors_keep_product_label_and_never_refresh_or_replay() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                for reply in [
                    CodeBuddyGenerationReply::HttpUnauthorizedWithTerminalCode(11_128),
                    CodeBuddyGenerationReply::ChannelRejected,
                    CodeBuddyGenerationReply::LateChannelRejected,
                ] {
                    for stream in [false, true] {
                        let (address, fixture, server) =
                            spawn_codebuddy_upstream(site, vec![reply]).await;
                        let state = codebuddy_test_state("buddy-channel-rejected");
                        let (id, _) = install_buddy_provider(
                            &state,
                            product,
                            "channel-rejected",
                            AppKind::Codex,
                            site,
                            &format!("http://{address}"),
                        )
                        .await;
                        install_codebuddy_share(
                            &state,
                            "channel-share",
                            AppKind::Codex,
                            &id,
                            "owner@example.com",
                        )
                        .await;
                        let result = forward_codebuddy_surface(
                            state.clone(),
                            AppKind::Codex,
                            id,
                            "channel-share",
                            stream,
                        )
                        .await;
                        let message = if stream
                            && reply == CodeBuddyGenerationReply::LateChannelRejected
                        {
                            let body = String::from_utf8(collect(result.unwrap()).await).unwrap();
                            assert!(body.contains("response.failed"), "{body}");
                            assert!(!body.contains("response.completed"), "{body}");
                            body
                        } else {
                            let error = result.expect_err("11128 must remain a client rejection");
                            assert_eq!(error.status, StatusCode::BAD_REQUEST);
                            assert_eq!(error.retry_after_seconds(), None);
                            error.message
                        };
                        let product_label = crate::domain::codebuddy::buddy_product_label(product);
                        assert!(
                            message.contains(&format!("{product_label} upstream error 11128")),
                            "{message}"
                        );
                        assert!(message.contains("channel-policy rejection"), "{message}");
                        if product == ProviderType::WorkBuddyOAuth {
                            assert!(!message.contains("CodeBuddy upstream error"), "{message}");
                        }
                        assert_eq!(fixture.count(&fixture.generation_requests), 1);
                        assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                        let usage = state.usage_snapshot().await;
                        assert!(usage.logs.iter().all(|log| log.attempt_count == 1));
                        server.abort();
                    }
                }
            }
        }
    });
}

#[test]
fn buddy_custom_and_namespace_tools_survive_the_complete_responses_bridge() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::Success]).await;
                let state = codebuddy_test_state("buddy-tool-identities");
                let (id, _) = install_buddy_provider(
                    &state,
                    product,
                    "tool-identities",
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "tool-identities-share",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                for stream in [false, true] {
                    let input = json!({"model":"auto","stream":stream,
                        "tools":[{"type":"custom","name":"lookup"},
                            {"type":"namespace","name":"files","tools":[{"type":"function","name":"read","parameters":{"type":"object"}}]}],
                        "input":[{"role":"user","content":"Start"},
                            {"type":"custom_tool_call","call_id":"old-custom","name":"lookup","input":"pwd"},
                            {"type":"custom_tool_call_output","call_id":"old-custom","output":"/workspace"},
                            {"type":"function_call","call_id":"old-namespace","name":"read","namespace":"files","arguments":"{}"},
                            {"type":"function_call_output","call_id":"old-namespace","output":"file contents"},
                            {"role":"user","content":"Continue"}]});
                    let response = super::forward_for_test_surface(
                        state.clone(),
                        ProxyRoute::CodexResponses,
                        id.clone(),
                        None,
                        codebuddy_headers(
                            "tool-identities-share",
                            "owner@example.com",
                            "tool-identities-session",
                        ),
                        Bytes::from(input.to_string()),
                    )
                    .await
                    .unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    let output = String::from_utf8(collect(response).await).unwrap();
                    assert!(output.contains("custom_tool_call"), "{output}");
                    let observations = fixture.generation_observations();
                    let sent = &observations.last().unwrap().body;
                    let messages = sent["messages"].as_array().unwrap();
                    for (call_id, result) in [
                        ("old-custom", "/workspace"),
                        ("old-namespace", "file contents"),
                    ] {
                        assert!(messages
                            .iter()
                            .any(|message| message["tool_call_id"] == call_id
                                && message["content"] == result));
                        assert!(messages.iter().any(|message| message["tool_calls"]
                            .as_array()
                            .is_some_and(|calls| calls.iter().any(|call| call["id"] == call_id))));
                    }
                    assert_eq!(sent["tools"].as_array().unwrap().len(), 2);
                }
                assert_eq!(fixture.count(&fixture.generation_requests), 2);
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                server.abort();
            }
        }
    });
}

#[test]
fn buddy_namespaced_custom_tools_survive_the_complete_responses_bridge() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                let (address, fixture, server) =
                    spawn_codebuddy_upstream(site, vec![CodeBuddyGenerationReply::EchoCustomTool])
                        .await;
                let state = codebuddy_test_state("buddy-tool-identities");
                let (id, _) = install_buddy_provider(
                    &state,
                    product,
                    "tool-identities",
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "tool-identities-share",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                for stream in [false, true] {
                    let input = json!({"model":"auto","stream":stream,
                        "tools":[{"type":"namespace","name":"functions","tools":[{"type":"custom","name":"lookup"}]},
                            {"type":"namespace","name":"files","tools":[{"type":"function","name":"read","parameters":{"type":"object"}}]}],
                        "input":[{"role":"user","content":"Start"},
                            {"type":"custom_tool_call","call_id":"old-custom","namespace":"functions","name":"lookup","input":"pwd"},
                            {"type":"custom_tool_call_output","call_id":"old-custom","output":"/workspace"},
                            {"type":"function_call","call_id":"old-namespace","name":"read","namespace":"files","arguments":"{}"},
                            {"type":"function_call_output","call_id":"old-namespace","output":"file contents"},
                            {"role":"user","content":"Continue"}]});
                    let response = super::forward_for_test_surface(
                        state.clone(),
                        ProxyRoute::CodexResponses,
                        id.clone(),
                        None,
                        codebuddy_headers(
                            "tool-identities-share",
                            "owner@example.com",
                            "tool-identities-session",
                        ),
                        Bytes::from(input.to_string()),
                    )
                    .await
                    .unwrap();
                    assert_eq!(response.status(), StatusCode::OK);
                    let output = String::from_utf8(collect(response).await).unwrap();
                    assert!(output.contains("custom_tool_call"), "{output}");
                    assert!(output.contains("functions"), "{output}");
                    assert!(output.contains("pwd"), "{output}");
                    if stream {
                        assert!(
                            output.contains("response.custom_tool_call_input.delta"),
                            "{output}"
                        );
                        assert!(
                            output.contains("response.custom_tool_call_input.done"),
                            "{output}"
                        );
                    }
                    let observations = fixture.generation_observations();
                    let sent = &observations.last().unwrap().body;
                    let messages = sent["messages"].as_array().unwrap();
                    for (call_id, result) in [
                        ("old-custom", "/workspace"),
                        ("old-namespace", "file contents"),
                    ] {
                        assert!(messages
                            .iter()
                            .any(|message| message["tool_call_id"] == call_id
                                && message["content"] == result));
                        assert!(messages.iter().any(|message| message["tool_calls"]
                            .as_array()
                            .is_some_and(|calls| calls.iter().any(|call| call["id"] == call_id))));
                    }
                    assert_eq!(sent["tools"].as_array().unwrap().len(), 2);
                }
                assert_eq!(fixture.count(&fixture.generation_requests), 2);
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                server.abort();
            }
        }
    });
}

#[test]
fn r8_buddy_bound_responses_keeps_reused_index_calls_separate_through_wire_validation() {
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                use BuddyToolEnding::{ChangedResponseId, Complete, Length, PartialArguments};
                let replies = [
                    Complete,
                    Complete,
                    Length,
                    Length,
                    PartialArguments,
                    PartialArguments,
                    ChangedResponseId,
                ]
                .into_iter()
                .map(CodeBuddyGenerationReply::ParallelTools)
                .collect();
                let (address, fixture, server) = spawn_codebuddy_upstream(site, replies).await;
                let state = codebuddy_test_state("r8-buddy-calls");
                let (id, _) = install_buddy_provider(
                    &state,
                    product,
                    "r8-buddy-calls",
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "r8-calls-share",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                for truncated in [false, true] {
                    for stream in [false, true] {
                        let response = forward_codebuddy_surface(
                            state.clone(),
                            AppKind::Codex,
                            id.clone(),
                            "r8-calls-share",
                            stream,
                        )
                        .await
                        .unwrap();
                        assert_eq!(response.status(), StatusCode::OK);
                        let body = String::from_utf8(collect(response).await).unwrap();
                        let events = codebuddy_response_payloads(&body, stream);
                        let terminal = if stream {
                            &events.last().unwrap()["response"]
                        } else {
                            &events[0]
                        };
                        let expected = if truncated { "incomplete" } else { "completed" };
                        assert_eq!(
                            terminal["status"], expected,
                            "{product:?} {site:?} {stream}: {body}"
                        );
                        let calls: Vec<_> = terminal["output"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter(|item| item["type"] == "function_call")
                            .collect();
                        assert_eq!(calls.len(), 2);
                        for (item, (id, q)) in calls
                            .into_iter()
                            .zip([("call_a", "one"), ("call_b", "two")])
                        {
                            assert_eq!(item["id"], format!("fc_{id}"));
                            assert_eq!(item["call_id"], id);
                            assert_eq!(item["status"], expected);
                            assert_eq!(item["arguments"], json!({"q":q}).to_string());
                        }
                        if stream {
                            let completed = events
                                .iter()
                                .filter(|event| {
                                    event["type"] == "response.function_call_arguments.done"
                                })
                                .count();
                            assert_eq!(completed, if truncated { 0 } else { 2 });
                        }
                    }
                }
                for (stream, reason) in [
                    (false, "invalid_tool_json"),
                    (true, "invalid_tool_json"),
                    (false, "changed id across chunks"),
                ] {
                    let error = forward_codebuddy_surface(
                        state.clone(),
                        AppKind::Codex,
                        id.clone(),
                        "r8-calls-share",
                        stream,
                    )
                    .await
                    .unwrap_err();
                    assert_eq!(error.status, StatusCode::BAD_GATEWAY);
                    assert!(error.message.contains(reason), "{error:?}");
                }
                assert_eq!(fixture.count(&fixture.generation_requests), 7);
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                server.abort();
            }
        }
    });
}

#[test]
fn buddy_tool_name_fragments_agree_in_sse_and_json_for_each_product_and_site() {
    use BuddyToolFragments::*;
    run_codebuddy_async_test(async {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Intl, CodeBuddySite::Cn] {
                let cases = [
                    Complete,
                    Split,
                    Repeated,
                    MissingName,
                    Conflict,
                    CumulativeArguments,
                ];
                let replies = cases
                    .into_iter()
                    .flat_map(|case| [CodeBuddyGenerationReply::ToolFragments(case); 2])
                    .collect();
                let (address, fixture, server) = spawn_codebuddy_upstream(site, replies).await;
                let label = format!("buddy-names-{product:?}-{site:?}");
                let state = codebuddy_test_state(&label);
                let (id, _) = install_buddy_provider(
                    &state,
                    product,
                    &label,
                    AppKind::Codex,
                    site,
                    &format!("http://{address}"),
                )
                .await;
                install_codebuddy_share(
                    &state,
                    "buddy-names",
                    AppKind::Codex,
                    &id,
                    "owner@example.com",
                )
                .await;
                for case in cases {
                    for stream in [false, true] {
                        let sends = fixture.count(&fixture.generation_requests);
                        let (route, path, bytes) = surface_request(AppKind::Codex, stream);
                        let mut input: Value = serde_json::from_slice(&bytes).unwrap();
                        input["tools"]=json!(["look","lookup","write"].map(|name| json!({"type":"function","name":name,"parameters":{"type":"object"}})));
                        let response = super::forward_for_test_surface(
                            state.clone(),
                            route,
                            id.clone(),
                            path,
                            codebuddy_headers("buddy-names", "owner@example.com", "names-session"),
                            Bytes::from(input.to_string()),
                        )
                        .await;
                        let failure = match case {
                            MissingName => Some("missing_tool_identity"),
                            Conflict => Some("unknown_tool"),
                            CumulativeArguments => Some("invalid_tool_json"),
                            _ => None,
                        };
                        match response {
                            Err(error) => {
                                assert_eq!(error.status, StatusCode::BAD_GATEWAY);
                                assert!(
                                    error
                                        .message
                                        .contains(failure.expect("valid name rejected")),
                                    "{error}"
                                );
                            }
                            Ok(response) => {
                                let status = response.status();
                                let body = String::from_utf8(collect(response).await).unwrap();
                                let events = codebuddy_response_payloads(&body, stream);
                                let last = events.last().unwrap();
                                let terminal = last.get("response").unwrap_or(last);
                                if let Some(failure) = failure {
                                    assert!(
                                        stream && terminal["status"] == "failed",
                                        "{case:?} {body}"
                                    );
                                    assert!(body.contains(failure), "{case:?} {body}");
                                    assert_eq!(
                                        events
                                            .iter()
                                            .filter(|e| e["type"] == "response.failed")
                                            .count(),
                                        1
                                    );
                                    assert!(!events
                                        .iter()
                                        .any(|e| e["type"]
                                            == "response.function_call_arguments.done"));
                                } else {
                                    assert_eq!(status, StatusCode::OK, "{body}");
                                    assert_eq!(terminal["status"], "completed");
                                    let calls: Vec<_> = terminal["output"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .filter(|item| item["type"] == "function_call")
                                        .collect();
                                    assert_eq!(calls.len(), 1);
                                    assert_eq!(calls[0]["name"], "lookup");
                                    assert_eq!(calls[0]["call_id"], "call_a");
                                    assert_eq!(
                                        serde_json::from_str::<Value>(
                                            calls[0]["arguments"].as_str().unwrap()
                                        )
                                        .unwrap(),
                                        json!({"q":"one"})
                                    );
                                    if stream {
                                        let added: Vec<_> = events
                                            .iter()
                                            .filter(|e| {
                                                e["type"] == "response.output_item.added"
                                                    && e["item"]["type"] == "function_call"
                                            })
                                            .collect();
                                        assert_eq!(added.len(), 1);
                                        assert_eq!(added[0]["item"]["name"], "lookup");
                                        assert_eq!(added[0]["item"]["id"], calls[0]["id"]);
                                    }
                                }
                            }
                        }
                        assert_eq!(fixture.count(&fixture.generation_requests), sends + 1);
                    }
                }
                assert_eq!(fixture.count(&fixture.refresh_requests), 0);
                server.abort();
            }
        }
    });
}
