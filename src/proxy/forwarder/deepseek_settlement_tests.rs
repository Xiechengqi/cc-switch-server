#[derive(Clone, Copy, Debug)]
enum DeepSeekFixtureEnd {
    Truncated,
    ExtraText,
    Citations,
    Hold,
}

fn deepseek_fixture_response(
    end: DeepSeekFixtureEnd,
    waiting: Arc<tokio::sync::Notify>,
) -> Response {
    let frames = async_stream::stream! {
        yield Ok::<_, std::io::Error>(Bytes::from_static(b"data: {\"p\":\"response/fragments\",\"v\":[{\"type\":\"RESPONSE\",\"content\":\"answer\"}]}\n"));
        match end {
            DeepSeekFixtureEnd::Truncated => {}
            DeepSeekFixtureEnd::Hold => {
                waiting.notify_one();
                std::future::pending::<()>().await;
            }
            DeepSeekFixtureEnd::Citations | DeepSeekFixtureEnd::ExtraText => {
                yield Ok(Bytes::from_static(b"data: {\"p\":\"response/status\",\"v\":\"FINISHED\"}\n"));
                if matches!(end, DeepSeekFixtureEnd::ExtraText) {
                    yield Ok(Bytes::from_static(b"data: {\"p\":\"response/fragments\",\"v\":[{\"type\":\"RESPONSE\",\"content\":\"late\"}]}\n"));
                } else {
                    yield Ok(Bytes::from_static(b"data: {\"p\":\"response/search_results\",\"v\":[{\"cite_index\":1,\"url\":\"https://example.com/in-time\"}]}\n"));
                    yield Ok(Bytes::from_static(b"data: {\"p\":\"response/search_results\",\"v\":["));
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    yield Ok(Bytes::from_static(b"{\"cite_index\":1,\"url\":\"https://example.com/too-late\"}]}\n"));
                }
            }
        }
    };
    Response::builder()
        .header(CONTENT_TYPE, "text/event-stream")
        .body(Body::from_stream(frames))
        .unwrap()
}

async fn deepseek_settlement_request(
    end: DeepSeekFixtureEnd,
    stream: bool,
    tools: bool,
) -> (
    ServerState,
    DeepSeekSessionFixtureObservations,
    tokio::task::JoinHandle<()>,
    tokio::task::JoinHandle<Result<Response, ProxyError>>,
) {
    let name = format!("deepseek-settlement-{end:?}-{stream}-{tools}");
    let (address, observed, server) =
        spawn_deepseek_session_fixture(DeepSeekSessionFixtureMode::Generation(end)).await;
    let state = forwarder_test_state(&name);
    let (id, _) =
        install_deepseek_forwarder_test_provider(&state, &name, format!("http://{address}")).await;
    install_antigravity_test_share(
        &state,
        &name,
        AppKind::Claude,
        ProviderType::DeepSeekAccount,
        &id,
    )
    .await;
    let mut request: Value = serde_json::from_slice(&deepseek_forwarder_request(stream)).unwrap();
    if tools {
        request["tools"] = json!([{"name":"read_file","input_schema":{"type":"object"}}]);
    }
    let forward = tokio::spawn(forward_for_test_surface(
        state.clone(),
        ProxyRoute::ClaudeMessages,
        id,
        None,
        deepseek_forwarder_headers(&name, "settlement"),
        Bytes::from(request.to_string()),
    ));
    (state, observed, server, forward)
}

async fn assert_deepseek_settlement(
    state: &ServerState,
    observed: &DeepSeekSessionFixtureObservations,
    streaming: bool,
    status: u16,
    terminal: &str,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        // Cancellation settles in Drop. The Share count is published after the request log.
        while state.shares.read().await.shares[0].requests_count == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("generation was not settled");
    let committed = state.usage_snapshot().await;
    assert_eq!(committed.logs.len(), 1);
    let expected = &committed.logs[0];
    assert_eq!(
        (expected.status_code, expected.stream_status.as_deref()),
        (status, Some(terminal))
    );
    // Reload what the forwarding path committed, including the journal and Share counters.
    state.reload_persistent_stores().await.unwrap();
    let stored_usage = state.usage_snapshot().await;
    let stored_shares = state.shares.read().await;
    assert_eq!(stored_usage.logs.len(), 1);
    let row = &stored_usage.logs[0];
    let share = &stored_shares.shares[0];
    assert_eq!(row.request_id, expected.request_id);
    assert_eq!(row.total_tokens, expected.total_tokens);
    assert_eq!(row.is_streaming, streaming);
    assert!(row.usage_estimated);
    assert_eq!(row.share_id.as_deref(), Some(share.id.as_str()));
    if status != 499 {
        assert!(row.input_tokens.unwrap_or(0) > 0);
        assert!(row.output_tokens.unwrap_or(0) > 0);
    }
    assert_eq!(
        (row.status_code, row.stream_status.as_deref()),
        (status, Some(terminal))
    );
    assert_eq!(
        (share.requests_count, share.tokens_used),
        (1, row.total_tokens.unwrap_or(0))
    );
    assert_eq!(
        observed
            .completion_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn deepseek_generation_settles_each_wire_result_once_with_share_usage() {
    for end in [
        DeepSeekFixtureEnd::Truncated,
        DeepSeekFixtureEnd::ExtraText,
        DeepSeekFixtureEnd::Citations,
    ] {
        for (stream, tools) in [(false, false), (true, false), (false, true), (true, true)] {
            let (state, observed, server, forward) =
                deepseek_settlement_request(end, stream, tools).await;
            let (status, body) = tokio::time::timeout(Duration::from_secs(3), async {
                match forward.await.unwrap() {
                    Ok(response) => (
                        response.status(),
                        axum::body::to_bytes(response.into_body(), 1024 * 1024)
                            .await
                            .ok(),
                    ),
                    Err(error) => (error.status, None),
                }
            })
            .await
            .expect("forwarding waited beyond the citation window");
            if matches!(end, DeepSeekFixtureEnd::Citations) {
                assert_eq!(status, StatusCode::OK);
                let body = String::from_utf8(body.unwrap().to_vec()).unwrap();
                assert!(body.contains("in-time"));
                assert!(!body.contains("too-late"));
                assert_deepseek_settlement(&state, &observed, stream, 200, "completed").await;
            } else {
                assert_eq!(
                    status,
                    if stream && !tools {
                        StatusCode::OK
                    } else {
                        StatusCode::BAD_GATEWAY
                    }
                );
                assert!(body.is_none());
                assert_deepseek_settlement(&state, &observed, stream, 502, "upstream_error").await;
            }
            server.abort();
        }
    }
}

#[tokio::test]
async fn deepseek_cancellation_during_read_or_aggregation_settles_the_same_request() {
    for (stream, tools) in [(true, false), (true, true), (false, false)] {
        let (state, observed, server, forward) =
            deepseek_settlement_request(DeepSeekFixtureEnd::Hold, stream, tools).await;
        tokio::time::timeout(Duration::from_secs(5), async {
            if stream && !tools {
                let mut body = forward
                    .await
                    .unwrap()
                    .unwrap()
                    .into_body()
                    .into_data_stream();
                while let Some(chunk) = body.next().await {
                    if String::from_utf8_lossy(&chunk.unwrap()).contains("answer") {
                        return;
                    }
                }
                panic!("stream closed before the generated text");
            } else {
                observed.body_waiting.notified().await;
                forward.abort();
                assert!(forward.await.unwrap_err().is_cancelled());
            }
        })
        .await
        .expect("fixture did not reach the open generation");
        assert_deepseek_settlement(&state, &observed, stream, 499, "client_cancelled").await;
        server.abort();
    }
}
