// Integration tests for the HTTP API contract.
// Extracted from src/api/mod.rs as part of R3.6/R3.7.

include!("api_contract/buddy_login_site.rs");
include!("api_contract/workbuddy_checkin.rs");
include!("api_contract/opencode_zen.rs");
include!("api_contract/grok_media_policy.rs");

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::Response;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use hmac::{Hmac, Mac};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::Sha256;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

use tokenswitch_client::api::*;
use tokenswitch_client::api::{
    control_signature, control_signature_for_method, refresh_share_usage_items,
};
use tokenswitch_client::cli::Cli;
use tokenswitch_client::clients::oauth::cursor::{
    CursorApiKeyVerifier, CursorPublicApiError, VerifiedCursorApiKey,
};
use tokenswitch_client::domain::accounts::store::{
    AccountQuota, AccountRefreshUpdate, UpsertAccountInput,
};
use tokenswitch_client::domain::health::{ProviderHealthObservation, ProviderHealthStatus};
use tokenswitch_client::domain::providers::model::{
    AppKind, AuthBinding, Provider, ProviderMeta, ProviderType,
};
use tokenswitch_client::domain::providers::registry::ProfileId;
use tokenswitch_client::domain::providers::store::ProviderResourceMetadata;
use tokenswitch_client::domain::sharing::router_contract::{
    ShareGrantManager, ShareManagedGrantAction, ShareManagedGrantOperation, ShareSettingsPatch,
};
use tokenswitch_client::domain::sharing::shares::{ShareBinding, UpsertShareInput};
use tokenswitch_client::domain::usage::store::{
    TokenUsage, UsageLog, UsageLogContext, UsageModelMetadata, UsageOutcome, UsageRecordKind,
};
use tokenswitch_client::state::{ServerState, ServerStateInner};

static TEST_INGRESS_REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static TEST_STATE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

// Public, test-only certificate material for the fixed Kiro production hostname.
const KIRO_TLS_TEST_CERT_DER_BASE64: &str = "MIIBwzCCAWmgAwIBAgIUM5mNJa+Y4w+TfYE0tby7+cwCgvkwCgYIKoZIzj0EAwIwJDEiMCAGA1UEAwwZcS51cy1lYXN0LTEuYW1hem9uYXdzLmNvbTAeFw0yNjA4MTAwNDI1MTJaFw0zNjA4MDcwNDI1MTJaMCQxIjAgBgNVBAMMGXEudXMtZWFzdC0xLmFtYXpvbmF3cy5jb20wWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAASDTVpLMmPpEjKM0NBdwzX3ijYr8sltBchwDbP2jCwiMT8vnz7i+ohH3fybHZkFTl0+V2+Ob5Elu/bz21OS6sIlo3kwdzAdBgNVHQ4EFgQUmTHPCLDJQWn1yVGAVnL0qYy/lEUwHwYDVR0jBBgwFoAUmTHPCLDJQWn1yVGAVnL0qYy/lEUwDwYDVR0TAQH/BAUwAwEB/zAkBgNVHREEHTAbghlxLnVzLWVhc3QtMS5hbWF6b25hd3MuY29tMAoGCCqGSM49BAMCA0gAMEUCIQCiWhmyUjuQKxGbK3gwPoYa2HFN0q9SNWDMwT/oDRg+DAIgesGfJzyaLQRvPfaW5KNQ+XN00MXVr2mtP/IHOeMGMk4=";
const KIRO_TLS_TEST_KEY_DER_BASE64: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgrcRVi07AUhExAsCfIkasfDt7UgmPKq1rF/RZVoVXENuhRANCAASDTVpLMmPpEjKM0NBdwzX3ijYr8sltBchwDbP2jCwiMT8vnz7i+ohH3fybHZkFTl0+V2+Ob5Elu/bz21OS6sIl";

async fn spawn_kiro_fixed_endpoint_tls_mock(
    router: Router,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    tokio::task::JoinHandle<()>,
) {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let tls_address = listener.local_addr().unwrap();
    let certificate = CertificateDer::from(
        BASE64_STANDARD
            .decode(KIRO_TLS_TEST_CERT_DER_BASE64)
            .unwrap(),
    );
    let private_key = PrivatePkcs8KeyDer::from(
        BASE64_STANDARD
            .decode(KIRO_TLS_TEST_KEY_DER_BASE64)
            .unwrap(),
    );
    let tls = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], PrivateKeyDer::Pkcs8(private_key))
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(tls));
    let tls_task = tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            let router = router.clone();
            tokio::spawn(async move {
                let Ok(socket) = acceptor.accept(socket).await else {
                    return;
                };
                let service = hyper::service::service_fn(
                    move |request: hyper::Request<hyper::body::Incoming>| {
                        let router = router.clone();
                        async move { router.oneshot(request.map(Body::new)).await }
                    },
                );
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(socket), service)
                    .await;
            });
        }
    });
    let proxy_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let proxy_address = proxy_listener.local_addr().unwrap();
    let proxy_task = tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = proxy_listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut request = Vec::with_capacity(1024);
                let header_end = loop {
                    if request.len() >= 16 * 1024 {
                        return;
                    }
                    let mut chunk = [0_u8; 1024];
                    let Ok(read) = client.read(&mut chunk).await else {
                        return;
                    };
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..read]);
                    if let Some(index) = request.windows(4).position(|window| window == b"\r\n\r\n")
                    {
                        break index + 4;
                    }
                };
                let Ok(headers) = std::str::from_utf8(&request[..header_end]) else {
                    return;
                };
                let authority = headers
                    .lines()
                    .next()
                    .and_then(|line| line.strip_prefix("CONNECT "))
                    .and_then(|line| line.strip_suffix(" HTTP/1.1"));
                if !matches!(
                    authority,
                    Some("q.us-east-1.amazonaws.com:443")
                        | Some("prod.download.desktop.kiro.dev:443")
                        | Some("api.githubcopilot.com:443")
                ) {
                    let _ = client
                        .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                        .await;
                    return;
                }
                let Ok(mut upstream) = tokio::net::TcpStream::connect(tls_address).await else {
                    return;
                };
                if client
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .is_err()
                {
                    return;
                }
                if request.len() > header_end
                    && upstream.write_all(&request[header_end..]).await.is_err()
                {
                    return;
                }
                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
            });
        }
    });
    (proxy_address, tls_task, proxy_task)
}

async fn install_kiro_fixed_endpoint_test_client(
    state: &ServerState,
    proxy_address: std::net::SocketAddr,
) {
    *state.http_client.write().await = reqwest::Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .proxy(reqwest::Proxy::all(format!("http://{proxy_address}")).unwrap())
        .build()
        .unwrap();
}

fn unique_test_ingress_request_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}",
        TEST_INGRESS_REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

#[derive(Debug)]
struct AcceptCursorApiKeyVerifier;

#[async_trait::async_trait]
impl CursorApiKeyVerifier for AcceptCursorApiKeyVerifier {
    async fn verify(
        &self,
        _client: &reqwest::Client,
        _api_key: &str,
    ) -> Result<VerifiedCursorApiKey, CursorPublicApiError> {
        Ok(VerifiedCursorApiKey {
            account_id: "cursor_apikey_contract_fixture".to_string(),
            principal_source: "user_id".to_string(),
            email: Some("fixture@example.com".to_string()),
            display_name: Some("Cursor Fixture".to_string()),
            credential_name: Some("Contract key".to_string()),
            subscription_level: Some("Cursor Pro".to_string()),
            quota: None,
            dashboard_errors: Vec::new(),
            profile: json!({"source": "api_contract_fixture"}),
        })
    }
}

struct StreamDropCounter(Arc<AtomicUsize>);

impl Drop for StreamDropCounter {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

async fn upsert_test_provider(state: &ServerState, app: AppKind, provider: Provider) {
    state
        .mutate_providers_immediate(move |providers| {
            providers.upsert(app, provider);
        })
        .await
        .unwrap();
}

async fn upsert_shared_test_provider(state: &ServerState, app: AppKind, provider: Provider) {
    let provider_id = provider.id.clone();
    upsert_test_provider(state, app, provider).await;
    configure_share_router_identity(state).await;
    let stored = state
        .providers_snapshot()
        .await
        .providers
        .into_iter()
        .find(|stored| stored.app == app && stored.provider.id == provider_id)
        .unwrap();
    let share_id = test_provider_share_id(app, &provider_id);
    state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input_for_app(
                    &share_id,
                    app,
                    &provider_id,
                    stored.provider_type,
                ))
                .unwrap();
        })
        .await
        .unwrap();
}

fn test_provider_share_id(app: AppKind, provider_id: &str) -> String {
    format!("test-{}-{provider_id}", app.as_str())
}

async fn provider_share_request(
    request: Request<Body>,
    app: AppKind,
    provider_id: &str,
    nonce: &str,
) -> Request<Body> {
    router_ingress_request(
        request,
        Some(&test_provider_share_id(app, provider_id)),
        nonce,
    )
    .await
}

async fn provider_share_json_request(
    method: Method,
    uri: &str,
    app: AppKind,
    provider_id: &str,
    nonce: &str,
    value: Value,
) -> Request<Body> {
    provider_share_request(
        json_request(method, uri, value, None),
        app,
        provider_id,
        nonce,
    )
    .await
}

async fn providers_snapshot(
    state: &ServerState,
) -> tokenswitch_client::domain::providers::store::ProviderStore {
    state.providers_snapshot().await
}

fn grok_provider_bundle_draft(bundle_id: &str, account_id: &str, client_request_id: &str) -> Value {
    let surface = |app: &str, profile_id: &str| {
        json!({
            "app": app,
            "enabled": true,
            "profileId": profile_id
        })
    };
    json!({
        "id": bundle_id,
        "familyId": "family.grok_oauth",
        "name": "Grok OAuth Bundle",
        "websiteUrl": "https://x.ai",
        "icon": "grok",
        "modelPolicy": "single",
        "upstreamModel": "grok-4.6",
        "testApp": "claude",
        "testModel": "grok-4.6",
        "managedAccount": {
            "accountId": account_id,
            "authIdentityGeneration": 1
        },
        "surfaces": [
            surface("claude", "claude.grok_oauth"),
            surface("codex", "codex.grok_oauth")
        ],
        "clientRequestId": client_request_id
    })
}

fn openai_oauth_provider_bundle_draft(
    bundle_id: &str,
    account_id: &str,
    client_request_id: &str,
) -> Value {
    json!({
        "id": bundle_id,
        "familyId": "family.openai_oauth",
        "name": "OpenAI OAuth",
        "modelPolicyScope": "per_app",
        "testApp": "codex",
        "testModel": "gpt-5.6-sol@low",
        "managedAccount": {
            "accountId": account_id,
            "authIdentityGeneration": 1
        },
        "surfaces": [
            {
                "app": "claude",
                "enabled": true,
                "profileId": "claude.openai_oauth",
                "modelPolicy": "single",
                "upstreamModel": "gpt-5.6-sol"
            },
            {
                "app": "codex",
                "enabled": true,
                "profileId": "codex.openai_oauth",
                "modelPolicy": "passthrough"
            }
        ],
        "clientRequestId": client_request_id
    })
}

fn nvidia_provider_bundle_draft(bundle_id: &str, client_request_id: &str) -> Value {
    let surface = |app: &str, profile_id: &str| {
        json!({
            "app": app,
            "enabled": true,
            "profileId": profile_id
        })
    };
    json!({
        "id": bundle_id,
        "familyId": "family.nvidia",
        "name": "NVIDIA Bundle",
        "modelPolicy": "single",
        "upstreamModel": "moonshotai/kimi-k2.5",
        "testApp": "claude",
        "testModel": "moonshotai/kimi-k2.5",
        "surfaces": [
            surface("claude", "claude.nvidia"),
            surface("codex", "codex.nvidia")
        ],
        "credentialPatches": {
            "/settingsConfig/apiKey": {
                "action": "replace",
                "value": "nvidia-test-key"
            }
        },
        "clientRequestId": client_request_id
    })
}

fn ordinary_gemini_provider_request(provider_id: &str, request_id: &str) -> Value {
    json!({
        "app": "gemini",
        "profileId": "gemini.google_api_key",
        "clientRequestId": request_id,
        "provider": {
            "id": provider_id,
            "name": "Gemini API Key",
            "settingsConfig": {}
        },
        "credentialPatches": {
            "/settingsConfig/apiKey": {
                "action": "replace",
                "value": "gemini-test-key"
            }
        }
    })
}

#[tokio::test]
async fn share_router_health_is_hidden_without_probe_header() {
    let state = test_state();
    configure_share_router_identity(&state).await;
    let app = app_router(state);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/_share-router/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/_share-router/health")
                .header("X-Share-Router-Probe", "1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = app
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/health",
            &["share-health"],
            "nonce-health",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["ok"].as_bool(), Some(true));
    assert_eq!(body["status"].as_str(), Some("healthy"));
}

#[tokio::test]
async fn share_router_request_logs_are_scoped_to_tunnel_share_header() {
    let state = test_state();
    configure_share_router_identity(&state).await;
    let base_created_at_ms = tokenswitch_client::infra::time::now_ms().saturating_sub(3_000);
    for share_id in ["share-a", "share-b"] {
        let provider_id = format!("provider-{share_id}");
        state
            .mutate_shares_immediate(|store| {
                store
                    .upsert(test_share_input(
                        share_id,
                        &provider_id,
                        ProviderType::Codex,
                    ))
                    .unwrap()
            })
            .await
            .unwrap();

        let mut log = UsageLog::new(
            AppKind::Codex,
            provider_id,
            "Provider Logs".to_string(),
            ProviderType::Codex,
            200,
            10,
            UsageModelMetadata {
                model: Some("gpt-5.5".to_string()),
                ..Default::default()
            },
            TokenUsage::default(),
        );
        log.apply_context(UsageLogContext {
            request_id: Some(format!("req_{share_id}-new")),
            share_id: Some(share_id.to_string()),
            data_source: Some("router_share".to_string()),
            ..Default::default()
        });
        log.created_at_ms = base_created_at_ms + if share_id == "share-a" { 2_000 } else { 3_000 };
        state.push_usage_log(log).await.unwrap();
    }
    let mut older_share_a = state
        .usage_snapshot()
        .await
        .logs
        .into_iter()
        .find(|log| log.share_id.as_deref() == Some("share-a"))
        .unwrap();
    let mut health_share_a = older_share_a.clone();
    health_share_a.request_id = "req_share-a-health".to_string();
    health_share_a.is_health_check = true;
    state.push_usage_log(health_share_a).await.unwrap();
    older_share_a.request_id = "req_share-a-old".to_string();
    older_share_a.created_at_ms = base_created_at_ms + 1_000;
    state.push_usage_log(older_share_a).await.unwrap();
    let app = app_router(state);

    let missing_header = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/request-logs",
            &[],
            "nonce-logs-missing-share",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(missing_header.status(), StatusCode::NOT_FOUND);

    let duplicated_header = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/request-logs",
            &["share-b", "share-a"],
            "nonce-logs-duplicate-share",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(duplicated_header.status(), StatusCode::NOT_FOUND);

    let mismatched_query = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/request-logs?shareId=share-b",
            &["share-a"],
            "nonce-logs-mismatched-share",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(mismatched_query.status(), StatusCode::NOT_FOUND);

    let scoped = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/request-logs",
            &["share-a"],
            "nonce-logs-scoped",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(scoped.status(), StatusCode::OK);
    let scoped = json_body(scoped).await;
    assert_eq!(scoped["shareId"], "share-a");
    assert_eq!(scoped["logs"].as_array().map(Vec::len), Some(2));
    assert_eq!(scoped["logs"][0]["shareId"], "share-a");
    assert_eq!(scoped["logs"][0]["requestId"], "req_share-a-new");
    assert_eq!(scoped["logs"][1]["requestId"], "req_share-a-old");
    assert_eq!(scoped["hasMore"], false);
    assert!(scoped["nextSequence"].as_u64().unwrap_or_default() > 0);

    let first_page = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/request-logs?limit=1",
            &["share-a"],
            "nonce-logs-page-one",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(first_page.status(), StatusCode::OK);
    let first_page = json_body(first_page).await;
    assert_eq!(first_page["logs"].as_array().map(Vec::len), Some(1));
    assert_eq!(first_page["logs"][0]["requestId"], "req_share-a-new");
    assert_eq!(first_page["hasMore"], true);
    let after_sequence = first_page["nextSequence"].as_u64().unwrap();

    let second_page = app
        .oneshot(share_router_request(
            Method::GET,
            &format!("/_share-router/request-logs?limit=1&afterSequence={after_sequence}"),
            &["share-a"],
            "nonce-logs-page-two",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(second_page.status(), StatusCode::OK);
    let second_page = json_body(second_page).await;
    assert_eq!(second_page["logs"].as_array().map(Vec::len), Some(1));
    assert_eq!(second_page["logs"][0]["requestId"], "req_share-a-old");
    assert_eq!(second_page["hasMore"], false);
}

#[tokio::test]
async fn share_router_runtime_reports_health_for_requested_share_binding() {
    let state = test_state();
    configure_share_router_identity(&state).await;
    for (provider_id, name) in [
        ("provider-other", "Other Provider"),
        ("provider-bound", "Bound Provider"),
    ] {
        upsert_test_provider(
            &state,
            AppKind::Codex,
            Provider {
                id: provider_id.to_string(),
                name: name.to_string(),
                settings_config: json!({
                    "env": {"OPENAI_API_KEY": "sk-test"},
                    "models": ["gpt-5.5"]
                }),
                category: None,
                meta: None,
                extra: Default::default(),
            },
        )
        .await;
    }
    state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-runtime-health",
                    "provider-bound",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let provider = providers_snapshot(&state)
        .await
        .providers
        .into_iter()
        .find(|provider| provider.provider.id == "provider-bound")
        .unwrap();
    let runtime_fingerprint = state
        .provider_runtime_plan(AppKind::Codex, "provider-bound")
        .await
        .unwrap()
        .health_fingerprint();
    let checked_at_ms = tokenswitch_client::infra::time::now_ms();
    for (checked_at_ms, source) in [
        (
            checked_at_ms.saturating_sub(
                tokenswitch_client::domain::health::PROVIDER_HEALTH_TRANSIENT_CONFIRM_AFTER_MS,
            ),
            "tokenswitch-scheduled",
        ),
        (checked_at_ms, "tokenswitch-scheduled-confirmation"),
    ] {
        state
            .record_provider_health_observation(ProviderHealthObservation {
                app: AppKind::Codex,
                provider_id: provider.provider.id.clone(),
                provider_revision: provider.resource.revision,
                runtime_fingerprint: runtime_fingerprint.clone(),
                status: ProviderHealthStatus::Unhealthy,
                checked_at_ms,
                source: source.to_string(),
                status_code: Some(599),
                latency_ms: Some(250),
                model: Some("gpt-5.5".to_string()),
                error_category: Some("timeout".to_string()),
                error_message: Some("upstream connection timed out".to_string()),
                transient_failure: true,
            })
            .await
            .unwrap();
    }

    let app = app_router(state.clone());
    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/share-runtime?shareId=share-runtime-health",
            &["share-runtime-health"],
            "nonce-runtime-health",
            Vec::new(),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["shareId"], "share-runtime-health");
    let results = body["modelHealth"]["codex"].as_array().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["providerId"], "provider-bound");
    assert_eq!(results[0]["providerName"], "Bound Provider");
    assert_eq!(results[0]["status"], "failed");
    assert_eq!(
        results[0]["checkedAt"],
        i64::try_from(checked_at_ms / 1000).unwrap()
    );
    assert_eq!(results[0]["source"], "tokenswitch-scheduled-confirmation");
    assert_eq!(results[0]["errorMessage"], "upstream connection timed out");
    assert!(body.get("manualModelHealth").is_none());
    assert_eq!(body["modelHealthDegradedThresholdMs"], 6000);

    let mut config = state.config_snapshot().await.provider_health_check;
    config.degraded_threshold_seconds = 15;
    state
        .set_provider_health_check_config(config)
        .await
        .unwrap();
    let plan = state
        .provider_runtime_plan(AppKind::Codex, "provider-bound")
        .await
        .unwrap();
    let model = plan.test_model.clone().unwrap();
    let mut manual = UsageLog::new(
        AppKind::Codex,
        "provider-bound".into(),
        "Bound Provider".into(),
        provider.provider_type,
        200,
        11321,
        UsageModelMetadata {
            model: Some(model.clone()),
            requested_model: Some(model.clone()),
            ..Default::default()
        },
        Default::default(),
    );
    manual.apply_context(UsageLogContext {
        share_id: Some("share-runtime-health".into()),
        data_source: Some("tokenswitch-manual".into()),
        is_health_check: true,
        error_message: Some("private@example.test fixture-secret".into()),
        ..Default::default()
    });
    manual.provider_health_fingerprint = Some(plan.health_fingerprint());
    manual.provider_health_result = Some(
        tokenswitch_client::domain::usage::store::UsageProviderHealthResult {
            status: "operational".into(),
            http_status: Some(200),
        },
    );
    let request_id = manual.request_id.clone();
    state.push_usage_log(manual).await.unwrap();
    let response = app
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/share-runtime?shareId=share-runtime-health",
            &["share-runtime-health"],
            "nonce-runtime-manual-health",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["modelHealthDegradedThresholdMs"], 15000);
    let observations = body["manualModelHealth"].as_array().unwrap();
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0]["observationId"], request_id);
    assert_eq!(observations[0]["providerId"], "provider-bound");
    assert_eq!(
        observations[0]["healthFingerprint"],
        plan.health_fingerprint()
    );
    assert_eq!(observations[0]["requestedModel"], model);
    assert_eq!(observations[0]["status"], "success");
    assert_eq!(observations[0]["latencyMs"], 11321);
    let public = serde_json::to_string(&observations).unwrap();
    assert!(!public.contains("private@example.test"));
    assert!(!public.contains("fixture-secret"));
}

#[tokio::test]
async fn share_router_model_health_stream_probe_persists_bound_provider_result() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let upstream_calls = calls.clone();
    let upstream = Router::new().route(
        "/v1/responses",
        post(move || {
            let calls = upstream_calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(75)).await;
                (
                    StatusCode::OK,
                    "event: response.completed\ndata: {\"type\":\"response.completed\"}\n\n",
                )
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    configure_share_router_identity(&state).await;
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "provider-health-probe".to_string(),
            name: "Health Probe Provider".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                },
                "models": ["gpt-5.5"],
                "testModel": "gpt-5.5"
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-health-probe",
                    "provider-health-probe",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let app = app_router(state.clone());
    let body = serde_json::to_vec(&json!({"appType": "codex"})).unwrap();
    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health",
            &["share-health-probe"],
            "nonce-model-health-probe",
            body,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(response["success"], true);
    assert_eq!(response["status"], "healthy");
    assert_eq!(response["statusCode"], 200);
    assert_eq!(response["modelUsed"], "gpt-5.5");
    assert_eq!(response["providerId"], "provider-health-probe");
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let usage = state.usage_snapshot().await;
    let log = usage
        .logs
        .iter()
        .find(|log| log.share_id.as_deref() == Some("share-health-probe"))
        .unwrap();
    assert!(log.is_health_check);
    assert!(log.is_streaming);
    assert_eq!(log.provider_id, "provider-health-probe");
    assert_eq!(log.data_source.as_deref(), Some("tokenswitch-router-probe"));
    assert!(log.provider_health_fingerprint.is_some());
    assert_eq!(log.stream_status.as_deref(), Some("completed"));
    assert_eq!(log.status_code, 200);
    assert!(log.error_message.is_none());

    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::GET,
            "/_share-router/share-runtime?shareId=share-health-probe",
            &["share-health-probe"],
            "nonce-runtime-after-health-probe",
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(
        response["modelHealth"]["codex"][0]["providerId"],
        "provider-health-probe"
    );
    assert_eq!(response["modelHealth"]["codex"][0]["status"], "success");

    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "provider-health-probe-2".to_string(),
            name: "Health Probe Provider 2".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                },
                "models": ["gpt-5.5"],
                "testModel": "gpt-5.5"
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-health-probe-2",
                    "provider-health-probe-2",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    let batch_body = serde_json::to_vec(&json!({
        "cycleId": "utc-1787529600",
        "targets": [
            {"shareId": "share-health-probe", "appType": "openai"},
            {"shareId": "share-health-probe-2", "appType": "codex"},
            {"shareId": "share-health-probe-stale", "appType": "openai"},
            {"shareId": "share-health-probe", "appType": "openai"}
        ]
    }))
    .unwrap();
    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health/batch",
            &["share-health-probe"],
            "nonce-model-health-batch",
            batch_body.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(response["cycleId"], "utc-1787529600");
    assert_eq!(response["results"].as_array().map(Vec::len), Some(2));
    assert!(response["results"]
        .as_array()
        .unwrap()
        .iter()
        .all(|result| result["appType"] == "openai" && result["status"] == "success"));
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health/batch",
            &["share-health-probe"],
            "nonce-model-health-batch-retry",
            batch_body.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    let v2_body = serde_json::to_vec(&json!({
        "contractVersion": 2,
        "cycleId": "utc-1787531400",
        "targets": [
            {"shareId": "share-health-probe", "appType": "openai"}
        ]
    }))
    .unwrap();
    let first = app.clone().oneshot(share_router_request(
        Method::POST,
        "/_share-router/model-health/batch-v2",
        &["share-health-probe"],
        "nonce-model-health-batch-v2",
        v2_body.clone(),
    ));
    let second = app.clone().oneshot(share_router_request(
        Method::POST,
        "/_share-router/model-health/batch-v2",
        &["share-health-probe"],
        "nonce-model-health-batch-v2-concurrent-retry",
        v2_body,
    ));
    let (first, second) = tokio::join!(first, second);
    let first = first.unwrap();
    let second = second.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(second.status(), StatusCode::OK);
    let response = json_body(first).await;
    let retried = json_body(second).await;
    let expected_v2_results = response["results"].clone();
    assert_eq!(retried["results"], expected_v2_results);
    let v2_results = expected_v2_results.as_array().unwrap();
    assert_eq!(v2_results.len(), 1);
    assert!(v2_results.iter().all(|result| {
        result["outcome"] == "success"
            && result["failureDomain"].is_null()
            && result["reasonCode"] == "probe_succeeded"
            && result["evidenceScope"] == "provider_runtime"
            && result["evidenceVersion"] == 2
            && result["observationId"]
                .as_str()
                .is_some_and(|value| value.len() == 64)
    }));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        4,
        "concurrent retries of one Router cycle must share one Provider probe"
    );

    state
        .mutate_providers_immediate(|providers| {
            let provider = providers
                .providers
                .iter_mut()
                .find(|provider| {
                    provider.app == AppKind::Codex
                        && provider.provider.id == "provider-health-probe"
                })
                .unwrap();
            provider.provider.settings_config["testModel"] = json!("gpt-5.6");
        })
        .await
        .unwrap();
    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health/batch",
            &["share-health-probe"],
            "nonce-model-health-batch-runtime-change",
            batch_body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert!(response["results"]
        .as_array()
        .unwrap()
        .iter()
        .any(|result| {
            result["shareId"] == "share-health-probe" && result["requestedModel"] == "gpt-5.6"
        }));
    assert_eq!(calls.load(Ordering::SeqCst), 5);

    state
        .mutate_providers_immediate(|providers| {
            let provider = providers
                .providers
                .iter_mut()
                .find(|provider| {
                    provider.app == AppKind::Codex
                        && provider.provider.id == "provider-health-probe"
                })
                .unwrap();
            provider.provider.extra.extend([
                ("bundleId".to_string(), json!("provider-health-probe")),
                ("familyId".to_string(), json!("family.grok_oauth")),
                ("surfaceEnabled".to_string(), json!(true)),
                ("modelPolicyScope".to_string(), json!("global")),
                ("testApp".to_string(), json!("claude")),
            ]);
            providers
                .bundle_order
                .push("provider-health-probe".to_string());
        })
        .await
        .unwrap();
    let body = serde_json::to_vec(&json!({"appType": "codex"})).unwrap();
    let response = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health",
            &["share-health-probe"],
            "nonce-model-health-wrong-bundle-app",
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(calls.load(Ordering::SeqCst), 6);

    state
        .mutate_shares_immediate(|shares| {
            shares
                .shares
                .iter_mut()
                .find(|share| share.id == "share-health-probe")
                .unwrap()
                .enabled_apps = Some(Default::default());
        })
        .await
        .unwrap();
    let body = serde_json::to_vec(&json!({"appType": "codex"})).unwrap();
    let response = app
        .oneshot(share_router_request(
            Method::POST,
            "/_share-router/model-health",
            &["share-health-probe"],
            "nonce-model-health-disabled-app",
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(calls.load(Ordering::SeqCst), 6);
}

#[tokio::test]
async fn control_apply_share_settings_rejects_replayed_nonce() {
    let state = test_state();
    let mut config = state.config_snapshot().await;
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-ctl".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("control-secret".to_string()),
        },
    );
    config.client.tunnel_subdomain = Some("client-alpha".to_string());
    state.replace_config(config).await.unwrap();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "p-ctl".to_string(),
            name: "Control Provider".to_string(),
            settings_config: json!({"env": {"OPENAI_API_KEY": "sk-test"}}),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    let share = state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input("share-ctl", "p-ctl", ProviderType::Codex))
                .unwrap()
        })
        .await
        .unwrap();
    let expected_subdomain = format!(
        "{}--client-alpha",
        share.tunnel_subdomain.as_deref().unwrap()
    );
    let app = app_router(state);
    let body = serde_json::to_vec(&json!({
        "shareId": share.id,
        "patch": {"description": "updated by control"}
    }))
    .unwrap();
    let timestamp_ms = now_ms() as i64;
    let signature = BASE64_STANDARD.encode(
        control_signature(
            APPLY_SHARE_SETTINGS_PATH,
            "control-secret",
            &body,
            timestamp_ms,
            "nonce-ctl",
        )
        .unwrap(),
    );

    let response = app
        .clone()
        .oneshot(control_request(
            APPLY_SHARE_SETTINGS_PATH,
            body.clone(),
            timestamp_ms,
            "nonce-ctl",
            &signature,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(response["share"]["subdomain"], expected_subdomain);

    let response = app
        .oneshot(control_request(
            APPLY_SHARE_SETTINGS_PATH,
            body,
            timestamp_ms,
            "nonce-ctl",
            &signature,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json_body(response).await;
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("replay control request"));
}

#[tokio::test]
async fn control_process_shutdown_requires_signature_and_is_idempotent() {
    use tokenswitch_client::self_update::shutdown::{
        read_latch, write_latch, LatchState, ShutdownActorRole, ShutdownRequest,
    };
    let state = test_state();
    let mut config = state.config_snapshot().await;
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-ctl".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();
    // The accepted path stops the host's service manager, so the test starts
    // from an existing latch and covers the retry and conflict replies.
    write_latch(
        &state.market_workspace.root,
        ShutdownRequest {
            request_id: "req_shutdown_0001".into(),
            actor_role: ShutdownActorRole::ClientOwner,
            actor_email: "owner@example.com".into(),
            reason: None,
        },
    )
    .unwrap();
    let app = app_router(state.clone());
    let signed = |request_id: &str, nonce: &str| {
        let body = serde_json::to_vec(&json!({
            "requestId": request_id,
            "actorRole": "client_owner",
            "actorEmail": "owner@example.com",
        }))
        .unwrap();
        let timestamp_ms = now_ms() as i64;
        let signature = BASE64_STANDARD.encode(
            control_signature(
                PROCESS_SHUTDOWN_PATH,
                "control-secret",
                &body,
                timestamp_ms,
                nonce,
            )
            .unwrap(),
        );
        control_request(PROCESS_SHUTDOWN_PATH, body, timestamp_ms, nonce, &signature)
    };

    let unsigned = control_request(
        PROCESS_SHUTDOWN_PATH,
        b"{}".to_vec(),
        now_ms() as i64,
        "n0",
        "AAAA",
    );
    let response = app.clone().oneshot(unsigned).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(signed("req_shutdown_0001", "nonce-shutdown-1"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["accepted"], true);
    assert_eq!(body["requestId"], "req_shutdown_0001");

    let response = app
        .oneshot(signed("req_shutdown_0002", "nonce-shutdown-2"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(matches!(
        read_latch(&state.market_workspace.root),
        LatchState::Present(latch) if latch.request_id == "req_shutdown_0001"
    ));
}

#[tokio::test]
async fn control_client_log_tail_requires_router_signature_and_collection_permission() {
    let state = test_state();
    let mut config = state.config_snapshot().await;
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-ctl".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();
    let app = app_router(state.clone());
    let path = format!("{CLIENT_LOG_TAIL_PATH}?lines=10");

    let unsigned = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(&path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);

    let enabled = app
        .clone()
        .oneshot(signed_control_get_request(
            &path,
            "inst-ctl",
            "control-secret",
            "nonce-log-enabled",
        ))
        .await
        .unwrap();
    assert_eq!(enabled.status(), StatusCode::OK);
    assert_eq!(
        enabled.headers()[axum::http::header::CACHE_CONTROL],
        "no-store"
    );
    let enabled = json_body(enabled).await;
    assert_eq!(enabled["ok"], true);
    assert!(enabled["lines"].as_u64().is_some_and(|lines| lines <= 10));
    assert!(enabled["content"].is_string());

    state
        .apply_ui_settings_patch_immediate(json!({
            "logConfig": {
                "enabled": true,
                "level": "info",
                "collectionEnabled": false
            }
        }))
        .await
        .unwrap();
    state.sync_log_config_from_ui_settings().await;
    let disabled = app
        .oneshot(signed_control_get_request(
            &path,
            "inst-ctl",
            "control-secret",
            "nonce-log-disabled",
        ))
        .await
        .unwrap();
    assert_eq!(disabled.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn control_apply_share_settings_accepts_router_share_market_managed_grant() {
    let state = test_state();
    let mut config = state.config_snapshot().await;
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-ctl".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("control-secret".to_string()),
        },
    );
    config.client.tunnel_subdomain = Some("client-alpha".to_string());
    state.replace_config(config).await.unwrap();
    let share = state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-managed-control",
                    "provider-managed-control",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    let body = serde_json::to_vec(&json!({
        "shareId": share.id,
        "patch": {
            "managedGrant": {
                "operationId": "router-share-market-operation-1",
                "entitlementId": "router-share-market-entitlement-1",
                "shareSequence": 1,
                "expectedConfigRevision": share.config_revision,
                "action": "upsert",
                "email": "renter@example.com",
                "policy": {
                    "parallelLimit": 2,
                    "tokenLimit": 1000,
                    "tokenPeriod": "day",
                    "allowedApps": ["claude", "codex", "gemini"],
                    "allowedOperations": []
                }
            }
        }
    }))
    .unwrap();
    let timestamp_ms = now_ms() as i64;
    let signature = BASE64_STANDARD.encode(
        control_signature(
            APPLY_SHARE_SETTINGS_PATH,
            "control-secret",
            &body,
            timestamp_ms,
            "nonce-managed-control",
        )
        .unwrap(),
    );

    let response = app_router(state.clone())
        .oneshot(control_request(
            APPLY_SHARE_SETTINGS_PATH,
            body,
            timestamp_ms,
            "nonce-managed-control",
            &signature,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(response["ok"], true);
    assert_eq!(
        response["share"]["userGrants"]["renter@example.com"]["manager"],
        "routerShareMarket"
    );
    assert_eq!(
        response["share"]["userGrants"]["renter@example.com"]["entitlementId"],
        "router-share-market-entitlement-1"
    );

    let grant = state
        .mutate_shares_immediate(|store| {
            store
                .get("share-managed-control")
                .and_then(|share| share.user_grants.get("renter@example.com"))
                .cloned()
        })
        .await
        .unwrap()
        .expect("persisted managed grant");
    assert!(grant.active);
    assert_eq!(grant.manager, ShareGrantManager::RouterShareMarket);
    assert_eq!(
        grant.entitlement_id.as_deref(),
        Some("router-share-market-entitlement-1")
    );
    assert_eq!(
        grant.policy.allowed_apps,
        [AppKind::Claude, AppKind::Codex, AppKind::Gemini]
    );
}

#[tokio::test]
async fn ordinary_share_settings_entrypoint_rejects_managed_grants() {
    let state = test_state();
    let share = state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-managed-boundary",
                    "provider-managed-boundary",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let error = state
        .apply_share_settings_patch_immediate(
            &share.id,
            ShareSettingsPatch {
                managed_grant: Some(ShareManagedGrantOperation {
                    operation_id: "forged-managed-operation".to_string(),
                    entitlement_id: "forged-entitlement".to_string(),
                    share_sequence: 1,
                    expected_config_revision: share.config_revision,
                    action: ShareManagedGrantAction::Revoke,
                    email: "renter@example.com".to_string(),
                    policy: None,
                    duration_seconds: None,
                    market_phase: None,
                    trial_token_limit: None,
                    trial_scope_id: None,
                    trial_token_allowance: None,
                    trial_value_allowance_usd_micros: None,
                    trial_value_limit_usd_micros: None,
                    termination: None,
                }),
                ..ShareSettingsPatch::default()
            },
        )
        .await
        .unwrap()
        .unwrap_err();
    assert!(error
        .to_string()
        .contains("reserved for Router Share Market"));
    let has_managed_grant = state
        .mutate_shares_immediate(|store| {
            store
                .get(&share.id)
                .unwrap()
                .user_grants
                .values()
                .any(|grant| grant.entitlement_id.is_some())
        })
        .await
        .unwrap();
    assert!(!has_managed_grant);
}

#[tokio::test]
async fn control_refresh_share_usage_reports_bound_account_snapshot() {
    let state = test_state();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "p-refresh".to_string(),
            name: "Refresh Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(tokenswitch_client::domain::providers::model::ProviderMeta {
                auth_binding: Some(tokenswitch_client::domain::providers::model::AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("cursor_oauth".to_string()),
                    account_id: Some("acct-cursor".to_string()),
                    auth_identity_generation: Some(1),
                }),
                provider_type: Some("cursor_oauth".to_string()),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(UpsertAccountInput {
                id: Some("acct-cursor".to_string()),
                provider_type: ProviderType::CursorOAuth,
                email: Some("cursor@example.com".to_string()),
                access_token: None,
                refresh_token: None,
                id_token: None,
                token_type: None,
                api_key: None,
                extra_headers: None,
                scopes: Vec::new(),
                profile: None,
                raw: Some(json!({
                    "billingOrQuotaSnapshot": {
                        "stripeStatus": {"membershipType": "pro_plus"},
                        "currentPeriodUsage": {
                            "billingCycleEnd": 1774000000000i64,
                            "planUsage": {
                                "limit": 2000.0,
                                "used": 500.0,
                                "totalPercentUsed": 25.0
                            }
                        }
                    }
                })),
                subscription_level: None,
                entitlement_status: None,
                quota_percent: None,
                quota: None,
                quota_refreshed_at: None,
                quota_next_refresh_at: None,
                expires_at: None,
                rate_limited_until: None,
                last_refresh_error: None,
            });
        })
        .await
        .unwrap();
    let share = {
        let mut input = test_share_input("share-refresh", "p-refresh", ProviderType::CursorOAuth);
        input.bindings = vec![ShareBinding {
            app: AppKind::Codex,
            provider_id: "p-refresh".to_string(),
            provider_type: ProviderType::CursorOAuth,
        }];
        input
    };
    let share = state
        .mutate_shares_immediate(|store| store.upsert(share))
        .await
        .unwrap()
        .unwrap();
    let providers = providers_snapshot(&state).await;

    let refreshed = refresh_share_usage_items(&state, &share, Some("codex"), &providers).await;

    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].account_id.as_deref(), Some("acct-cursor"));
    assert!(refreshed[0].refreshed);
    assert!(refreshed[0].error.is_none());
    let account = state
        .find_account_for_provider(ProviderType::CursorOAuth, "acct-cursor")
        .await
        .unwrap();
    assert_eq!(account.quota_percent, Some(25.0));
}

#[tokio::test]
async fn auth_routes_cover_password_api_token_and_email_paths() {
    let state = test_state();
    let app = app_router(state.clone());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let response = app
        .clone()
        .oneshot(json_request(Method::GET, "/api/config", json!(null), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "bad"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let token = json_body(response).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/auth/me",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/api-token",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let api_token = json_body(response).await["apiToken"]
        .as_str()
        .unwrap()
        .to_string();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "api_token", "apiToken": api_token}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "api_token", "apiToken": "bad"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "email", "email": "owner@example.com"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "email", "email": "OWNER@example.com", "code": "123456"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn inference_routes_only_accept_signed_router_share_ingress() {
    let state = test_state();
    configure_share_router_identity(&state).await;
    let app = app_router(state);
    for (method, path) in [
        (Method::POST, "/v1/messages"),
        (Method::POST, "/claude/v1/messages"),
        (Method::POST, "/v1/messages/count_tokens"),
        (Method::POST, "/claude/v1/messages/count_tokens"),
        (Method::GET, "/v1/models"),
        (Method::GET, "/models"),
        (Method::GET, "/backend-api/codex/models"),
        (Method::POST, "/v1/chat/completions"),
        (Method::POST, "/v1/v1/chat/completions"),
        (Method::POST, "/chat/completions"),
        (Method::POST, "/codex/v1/chat/completions"),
        (Method::POST, "/v1/responses"),
        (Method::GET, "/v1/responses"),
        (Method::POST, "/v1/responses/compact"),
        (Method::GET, "/v1/responses/compact"),
        (Method::POST, "/v1/v1/responses"),
        (Method::GET, "/v1/v1/responses"),
        (Method::POST, "/v1/v1/responses/compact"),
        (Method::GET, "/v1/v1/responses/compact"),
        (Method::POST, "/responses"),
        (Method::GET, "/responses"),
        (Method::POST, "/responses/compact"),
        (Method::GET, "/responses/compact"),
        (Method::POST, "/codex/v1/responses"),
        (Method::GET, "/codex/v1/responses"),
        (Method::POST, "/codex/v1/responses/compact"),
        (Method::POST, "/backend-api/codex/responses"),
        (Method::POST, "/backend-api/codex/responses/compact"),
        (Method::POST, "/v1/responses/input_tokens"),
        (Method::POST, "/responses/input_tokens"),
        (Method::POST, "/alpha/search"),
        (Method::POST, "/v1/alpha/search"),
        (Method::POST, "/backend-api/codex/alpha/search"),
        (Method::GET, "/v1/images/files/not-a-capability"),
        (Method::HEAD, "/v1/images/files/not-a-capability"),
        (Method::POST, "/v1/images/generations"),
        (Method::POST, "/images/generations"),
        (Method::POST, "/v1/images/edits"),
        (Method::POST, "/images/edits"),
        (Method::POST, "/v1/videos/generations"),
        (Method::POST, "/videos/generations"),
        (Method::GET, "/v1/videos/request-1"),
        (Method::GET, "/videos/request-1"),
        (Method::POST, "/v1beta/models/gemini-pro:generateContent"),
        (Method::POST, "/gemini/v1/models/gemini-pro:generateContent"),
        (
            Method::POST,
            "/gemini/v1beta/models/gemini-pro:generateContent",
        ),
    ] {
        for credential in [None, Some("wrong-token"), Some("admin-token")] {
            let mut builder = Request::builder()
                .method(method.clone())
                .uri(path)
                .header("content-type", "application/json");
            if let Some(credential) = credential {
                builder = builder.header("x-api-key", credential).header(
                    axum::http::header::AUTHORIZATION,
                    format!("Bearer {credential}"),
                );
            }
            let response = app
                .clone()
                .oneshot(builder.body(Body::from("{}")).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
    }

    let client_ingress = app
        .clone()
        .oneshot(
            router_ingress_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
                None,
                "router-client-inference",
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(client_ingress.status(), StatusCode::FORBIDDEN);

    let signed = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/v1/messages",
            &["share-router-only"],
            "router-only-inference",
            br#"{"model":"claude-sonnet-4","max_tokens":16,"messages":[]}"#.to_vec(),
        ))
        .await
        .unwrap();
    assert_ne!(signed.status(), StatusCode::UNAUTHORIZED);
    assert_ne!(signed.status(), StatusCode::FORBIDDEN);

    let removed_token_endpoint = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/inference-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(removed_token_endpoint.status(), StatusCode::NOT_FOUND);

    let removed_route_key = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/r/provider/v1/messages")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(removed_route_key.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn account_capabilities_expose_structured_login_flows_and_derived_legacy_flags() {
    let response = app_router(test_state())
        .oneshot(json_request(
            Method::GET,
            "/api/accounts/capabilities",
            json!(null),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let capabilities = body["capabilities"].as_array().unwrap();

    for capability in capabilities {
        let flows = capability["loginFlows"].as_array().unwrap();
        assert_eq!(
            capability["supportsStartLogin"].as_bool(),
            Some(!flows.is_empty()),
            "supportsStartLogin must be derived from loginFlows for {}",
            capability["providerType"]
        );
        assert_eq!(
            capability["supportsCallback"].as_bool(),
            Some(
                flows
                    .iter()
                    .any(|flow| flow["supportsCallback"].as_bool() == Some(true))
            ),
            "supportsCallback must be derived from loginFlows for {}",
            capability["providerType"]
        );
    }

    let capability_for = |provider_type: &str| {
        capabilities
            .iter()
            .find(|capability| capability["providerType"].as_str() == Some(provider_type))
            .unwrap_or_else(|| panic!("missing account capability for {provider_type}"))
    };
    let flow_kinds = |capability: &Value| {
        capability["loginFlows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|flow| flow["kind"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        flow_kinds(capability_for("claude_oauth")),
        ["browser_oauth", "cli_manual_callback"].map(str::to_string)
    );
    assert_eq!(
        flow_kinds(capability_for("codex_oauth")),
        ["browser_oauth", "device_code", "cli_manual_callback"].map(str::to_string)
    );
    let codex_device = capability_for("codex_oauth")["loginFlows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|flow| flow["kind"] == "device_code")
        .unwrap();
    assert_eq!(codex_device["supportsCallback"], false);
    assert_eq!(codex_device["supportsPoll"], true);
    assert_eq!(codex_device["supportsCancel"], true);
    assert_eq!(
        capability_for("codex_oauth")["manager"],
        "manual_token_store_with_native_refresh"
    );
    assert_eq!(capability_for("codex_oauth")["managerKind"], "native_oauth");
    assert_eq!(
        capability_for("deepseek_account")["manager"],
        "manual_token_store"
    );
    assert_eq!(
        capability_for("deepseek_account")["managerKind"],
        "import_only"
    );
}

#[tokio::test]
async fn grok_browser_login_ignores_a_caller_supplied_redirect_uri() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/start",
            json!({
                "providerType": "grok_oauth",
                "redirectUri": "https://attacker.example/callback"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await["login"].clone();
    assert_eq!(login["redirectUri"], "http://127.0.0.1:56121/callback");
    assert!(!login.to_string().contains("attacker.example"));
    let authorize_url = url::Url::parse(login["authorizeUrl"].as_str().unwrap()).unwrap();
    assert_eq!(
        authorize_url
            .query_pairs()
            .find(|(key, _)| key == "redirect_uri")
            .map(|(_, value)| value.into_owned())
            .as_deref(),
        Some("http://127.0.0.1:56121/callback")
    );
}

#[tokio::test]
async fn oauth_login_cancel_is_authenticated_idempotent_and_terminal() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/start",
            json!({
                "providerType": "claude_oauth",
                "redirectUri": "http://localhost:15721/api/accounts/login/callback"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await["login"].clone();
    let session_id = login["sessionId"].as_str().unwrap();
    let state = login["state"].as_str().unwrap();

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/accounts/login/cancel",
                json!({"sessionId": session_id, "state": state}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["login"]["status"], "cancelled");
    }

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/finish",
            json!({
                "sessionId": session_id,
                "state": state,
                "code": "unused-auth-code",
                "executeTokenExchange": true
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/cancel",
            json!({"state": "unknown-oauth-state"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_start_login",
            json!({"authProvider": "claude_oauth"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let device_code = json_body(response).await["device_code"]
        .as_str()
        .unwrap()
        .to_string();
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_cancel_login",
            json!({
                "authProvider": "cursor_oauth",
                "deviceCode": device_code
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_cancel_login",
            json!({
                "authProvider": "claude_oauth",
                "deviceCode": device_code
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["cancelled"], true);
}

#[tokio::test]
async fn oauth_error_callback_cancels_the_matching_login_session() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/start",
            json!({
                "providerType": "claude_oauth",
                "redirectUri": "http://localhost:15721/api/accounts/login/callback"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await["login"].clone();
    let session_id = login["sessionId"].as_str().unwrap();
    let oauth_state = login["state"].as_str().unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/api/accounts/login/callback?error=access_denied&state={oauth_state}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/finish",
            json!({
                "sessionId": session_id,
                "state": oauth_state,
                "code": "unused-auth-code",
                "executeTokenExchange": true
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn managed_auth_cancel_releases_copilot_and_kiro_device_flows() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let principal_id = "owner@example.com:admin";

    for (provider_type, auth_provider, device_code) in [
        (
            ProviderType::GitHubCopilot,
            "github_copilot",
            "copilot-cancel-contract",
        ),
        (
            ProviderType::KiroOAuth,
            "kiro_oauth",
            "kiro-cancel-contract",
        ),
    ] {
        let now = now_ms() as i64;
        state
            .bind_device_flow_principal(
                provider_type,
                device_code.to_string(),
                principal_id.to_string(),
                now.saturating_add(60_000),
                now,
            )
            .await;

        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/auth_cancel_login",
                json!({
                    "authProvider": auth_provider,
                    "deviceCode": device_code
                }),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["cancelled"], true);
        assert!(
            !state
                .device_flow_is_owned_by(provider_type, device_code, principal_id, now_ms() as i64,)
                .await
        );
    }
}

#[tokio::test]
async fn managed_auth_logout_preflights_all_accounts_before_deleting_any() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "logout-claude-unbound",
                ProviderType::ClaudeOAuth,
            ));
            accounts.upsert(test_account_input(
                "logout-claude-bound",
                ProviderType::ClaudeOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    configure_share_router_identity(&state).await;
    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "claude",
                "profileId": "claude.official_oauth",
                "clientRequestId": "logout-atomic-provider-create",
                "accountId": "logout-claude-bound"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_logout",
            json!({"authProvider": "claude_oauth"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_account_in_use"
    );

    let remaining = state.accounts_snapshot().await;
    for account_id in ["logout-claude-unbound", "logout-claude-bound"] {
        assert!(remaining
            .accounts
            .iter()
            .any(|account| account.id == account_id));
    }
}

#[tokio::test]
async fn managed_auth_logout_cancels_in_flight_exchange_and_deletes_accounts_together() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "logout-existing-claude-a",
                ProviderType::ClaudeOAuth,
            ));
            accounts.upsert(test_account_input(
                "logout-existing-claude-b",
                ProviderType::ClaudeOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/start",
            json!({
                "providerType": "claude_oauth",
                "redirectUri": "http://localhost:15721/api/accounts/login/callback"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await["login"].clone();
    let session_id = login["sessionId"].as_str().unwrap().to_string();
    let oauth_state = login["state"].as_str().unwrap().to_string();
    state
        .mutate_oauth_logins(|store| {
            store.finish_for_principal(
                Some(&session_id),
                Some(&oauth_state),
                Some("logout-race-auth-code"),
                true,
                "owner@example.com:admin",
                now_ms() as i64,
            )
        })
        .await
        .unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_logout",
            json!({"authProvider": "claude_oauth"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!state
        .accounts_snapshot()
        .await
        .accounts
        .iter()
        .any(|account| account.provider_type == ProviderType::ClaudeOAuth));
    let commit = state
        .mutate_oauth_logins(|store| {
            store.ensure_exchange_commit_allowed(
                &session_id,
                Some("owner@example.com:admin"),
                ProviderType::ClaudeOAuth,
                now_ms() as i64,
            )
        })
        .await;
    assert!(matches!(
        commit,
        Err(tokenswitch_client::domain::accounts::login::OAuthLoginError::Cancelled)
    ));
}

#[tokio::test]
async fn provider_specific_oauth_callback_rejects_mismatch_without_consuming_session() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/start",
            json!({
                "providerType": "claude_oauth",
                "redirectUri": "http://localhost:15721/web-api/oauth/claude-cli/callback"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await["login"].clone();
    let session_id = login["sessionId"].as_str().unwrap();
    let oauth_state = login["state"].as_str().unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/web-api/oauth/openai-cli/callback?state={oauth_state}&code=wrong-provider-code"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(html.contains("Codex OAuth failed"));
    assert!(html.contains("does not match this login session"));

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/login/finish",
            json!({
                "sessionId": session_id,
                "state": oauth_state,
                "code": "correct-provider-code",
                "executeTokenExchange": false
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await["login"]["status"],
        "token_request_previewed"
    );
}

#[tokio::test]
async fn non_loopback_bind_rejects_spoofed_loopback_host_for_manual_codex_login() {
    let state = test_state_with_host(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let mut request = json_request(
        Method::POST,
        "/api/accounts/login/start",
        json!({
            "providerType": "codex_oauth",
            "redirectUri": "http://localhost:1455/auth/callback"
        }),
        Some(&token),
    );
    request
        .headers_mut()
        .insert(axum::http::header::HOST, "127.0.0.1:54545".parse().unwrap());

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn remote_manual_codex_login_uses_fixed_localhost_redirect_and_https_gate() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let mut insecure = json_request(
        Method::POST,
        "/web-api/invoke/auth_start_login",
        json!({
            "authProvider": "codex_oauth",
            "oauthFlowMode": "cli_manual",
            "codexCallbackUrl": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    insecure
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    insecure
        .headers_mut()
        .insert("x-forwarded-proto", "http".parse().unwrap());
    let response = app.clone().oneshot(insecure).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut unconfigured_host = json_request(
        Method::POST,
        "/web-api/invoke/auth_start_login",
        json!({
            "authProvider": "codex_oauth",
            "oauthFlowMode": "cli_manual",
            "codexCallbackUrl": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    unconfigured_host
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    unconfigured_host
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    unconfigured_host
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let response = app.clone().oneshot(unconfigured_host).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut direct_insecure = json_request(
        Method::POST,
        "/api/accounts/login/start",
        json!({
            "providerType": "codex_oauth",
            "redirectUri": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    direct_insecure
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    direct_insecure
        .headers_mut()
        .insert("x-forwarded-proto", "http".parse().unwrap());
    let response = app.clone().oneshot(direct_insecure).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut loopback = json_request(
        Method::POST,
        "/api/accounts/login/start",
        json!({
            "providerType": "codex_oauth",
            "redirectUri": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    loopback
        .headers_mut()
        .insert(axum::http::header::HOST, "127.0.0.1:54545".parse().unwrap());
    let response = app.clone().oneshot(loopback).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let loopback_login = json_body(response).await["login"].clone();
    assert_eq!(
        loopback_login["redirectUri"],
        "http://localhost:1455/auth/callback"
    );
    assert!(!loopback_login.to_string().contains("attacker.example"));

    let mut config = state.config_snapshot().await;
    config.router.domain = Some("example".to_string());
    config.client.tunnel_subdomain = Some("client".to_string());
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-cli-oauth".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("cli-oauth-control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let mut unsigned_spoof = json_request(
        Method::POST,
        "/web-api/invoke/auth_start_login",
        json!({
            "authProvider": "codex_oauth",
            "oauthFlowMode": "cli_manual"
        }),
        Some(&token),
    );
    unsigned_spoof
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    unsigned_spoof
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    unsigned_spoof
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let response = app.clone().oneshot(unsigned_spoof).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut wrong_origin = json_request(
        Method::POST,
        "/web-api/invoke/auth_start_login",
        json!({
            "authProvider": "codex_oauth",
            "oauthFlowMode": "cli_manual"
        }),
        Some(&token),
    );
    wrong_origin
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    wrong_origin
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    wrong_origin
        .headers_mut()
        .insert("origin", "http://client.example".parse().unwrap());
    let wrong_origin = client_router_ingress_request(wrong_origin, "wrong-origin").await;
    let response = app.clone().oneshot(wrong_origin).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let mut direct_secure = json_request(
        Method::POST,
        "/api/accounts/login/start",
        json!({
            "providerType": "codex_oauth",
            "redirectUri": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    direct_secure
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    direct_secure
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    direct_secure
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let direct_secure = client_router_ingress_request(direct_secure, "direct-secure-start").await;
    let response = app.clone().oneshot(direct_secure).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let direct_login = json_body(response).await["login"].clone();
    let direct_session_id = direct_login["sessionId"].as_str().unwrap();
    let direct_oauth_state = direct_login["state"].as_str().unwrap();
    assert_eq!(
        direct_login["redirectUri"],
        "http://localhost:1455/auth/callback"
    );
    assert!(!direct_login.to_string().contains("attacker.example"));

    let mut direct_insecure_finish = json_request(
        Method::POST,
        "/api/accounts/login/finish",
        json!({
            "sessionId": direct_session_id,
            "state": direct_oauth_state,
            "code": "must-not-be-consumed",
            "executeTokenExchange": false
        }),
        Some(&token),
    );
    direct_insecure_finish
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    direct_insecure_finish
        .headers_mut()
        .insert("x-forwarded-proto", "http".parse().unwrap());
    direct_insecure_finish
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let direct_insecure_finish =
        client_router_ingress_request(direct_insecure_finish, "direct-insecure-finish").await;
    let response = app.clone().oneshot(direct_insecure_finish).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let poll_state = state
        .mutate_oauth_logins(|store| {
            store.poll_state_for_principal(
                Some(direct_session_id),
                Some(direct_oauth_state),
                "owner@example.com:owner",
                now_ms() as i64,
            )
        })
        .await
        .unwrap();
    assert_eq!(
        poll_state,
        tokenswitch_client::domain::accounts::login::OAuthSessionPollState::Pending
    );

    let mut direct_secure_finish = json_request(
        Method::POST,
        "/api/accounts/login/finish",
        json!({
            "sessionId": direct_session_id,
            "state": direct_oauth_state,
            "code": "secure-provider-code",
            "executeTokenExchange": false
        }),
        Some(&token),
    );
    direct_secure_finish
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    direct_secure_finish
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    direct_secure_finish
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let direct_secure_finish =
        client_router_ingress_request(direct_secure_finish, "direct-secure-finish").await;
    let response = app.clone().oneshot(direct_secure_finish).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json_body(response).await["login"]["status"],
        "token_request_previewed"
    );

    let mut secure = json_request(
        Method::POST,
        "/web-api/invoke/auth_start_login",
        json!({
            "authProvider": "codex_oauth",
            "oauthFlowMode": "cli_manual",
            "codexCallbackUrl": "https://attacker.example/callback"
        }),
        Some(&token),
    );
    secure
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    secure
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    secure
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let secure = client_router_ingress_request(secure, "secure").await;
    let response = app.clone().oneshot(secure).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await;
    assert_eq!(login["flow"], "cli_manual");
    assert!(login["device_code"]
        .as_str()
        .is_some_and(|value| value.starts_with("manual:")));
    assert!(login["session_id"].as_str().is_some());
    let authorize_url = url::Url::parse(login["verification_uri"].as_str().unwrap()).unwrap();
    let redirect_uri = authorize_url
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .map(|(_, value)| value.into_owned());
    assert_eq!(
        redirect_uri.as_deref(),
        Some("http://localhost:1455/auth/callback")
    );
    assert!(!login.to_string().contains("attacker.example"));

    let callback_url = format!(
        "http://localhost:1455/auth/callback?code=test-code&state={}",
        login["verification_uri"]
            .as_str()
            .and_then(|url| url::Url::parse(url).ok())
            .and_then(|url| {
                url.query_pairs()
                    .find(|(key, _)| key == "state")
                    .map(|(_, value)| value.into_owned())
            })
            .unwrap()
    );
    let mut unsigned_submit = json_request(
        Method::POST,
        "/web-api/invoke/auth_submit_oauth_code",
        json!({
            "authProvider": "codex_oauth",
            "sessionId": login["session_id"],
            "callbackUrl": callback_url
        }),
        Some(&token),
    );
    unsigned_submit
        .headers_mut()
        .insert("x-forwarded-host", "client.example".parse().unwrap());
    unsigned_submit
        .headers_mut()
        .insert("x-forwarded-proto", "https".parse().unwrap());
    unsigned_submit
        .headers_mut()
        .insert("origin", "https://client.example".parse().unwrap());
    let response = app.oneshot(unsigned_submit).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn provider_network_test_reports_redacted_upstream_4xx_body() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new().route(
        "/v1/responses",
        post(|| async {
            (
                StatusCode::UNAUTHORIZED,
                r#"{"error":"bad sk-abc1234567890 Bearer abc.def"}"#,
            )
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let token = json_body(response).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-network-test".to_string(),
            name: "Codex Network Test".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                },
                "testConfig": {
                    "model": "test-model"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/providers/codex-network-test/test?app=codex&network=true",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;

    assert_eq!(body["networkChecked"].as_bool(), Some(true));
    assert_eq!(body["networkStatusCode"].as_u64(), Some(401));
    let error = body["networkError"].as_str().unwrap();
    assert!(error.contains("[REDACTED]"));
    assert!(!error.contains("sk-abc"));
    assert!(!error.contains("Bearer abc"));
}

#[tokio::test]
async fn provider_network_test_covers_4xx_5xx_and_empty_bodies() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new()
        .route(
            "/v1/responses",
            post(|| async {
                (
                    StatusCode::FORBIDDEN,
                    r#"{"error":"forbidden sk-secret-1234567890"}"#,
                )
            }),
        )
        .route(
            "/v1/chat/completions",
            post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "") }),
        );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-provider-test".to_string(),
            name: "Codex Provider Test".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/providers/codex-provider-test/test?app=codex&network=true",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    let body = json_body(response).await;

    assert_eq!(body["networkStatusCode"].as_u64(), Some(403));
    let error = body["networkError"].as_str().unwrap();
    assert!(error.contains("[REDACTED]"));
    assert!(!error.contains("sk-secret"));
}

#[tokio::test]
async fn provider_network_test_timeout_is_configurable_and_redacted() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new().route(
        "/v1/responses",
        post(|| async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            (StatusCode::OK, "{}")
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-provider-timeout".to_string(),
            name: "Codex Provider Timeout".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/providers/codex-provider-timeout/test?app=codex&network=true&timeoutMs=25",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    let body = json_body(response).await;

    assert_eq!(body["networkChecked"].as_bool(), Some(true));
    assert_eq!(body["networkStatusCode"], serde_json::Value::Null);
    let error = body["networkError"].as_str().unwrap();
    assert!(!error.trim().is_empty());
    assert!(!error.contains("sk-local-secret"));
}

#[tokio::test]
async fn non_stream_proxy_preserves_upstream_error_status_body_and_usage() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new().route(
        "/v1/responses",
        post(|| async {
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(axum::http::header::CONTENT_TYPE, "text/plain")],
                "quota_exhausted",
            )
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    let app = app_router(state.clone());
    upsert_shared_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-proxy-error".to_string(),
            name: "Codex Proxy Error".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/responses",
                AppKind::Codex,
                "codex-proxy-error",
                "codex-proxy-error",
                json!({"model":"gpt-5.5","input":"ping","stream":false}),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let body = body_text(response).await;
    assert_eq!(body, "quota_exhausted");

    let usage = state.usage_snapshot().await;
    assert_eq!(usage.logs.len(), 1);
    assert_eq!(usage.logs[0].provider_id, "codex-proxy-error");
    assert_eq!(usage.logs[0].status_code, 429);
    assert!(!usage.logs[0].is_streaming);
}

#[tokio::test]
async fn copilot_managed_account_uses_cached_internal_token_and_endpoint() {
    let seen = Arc::new(AtomicUsize::new(0));
    let model_requests = Arc::new(AtomicUsize::new(0));
    let model_requests_for_route = model_requests.clone();
    let upstream = Router::new()
        .route(
            "/models",
            get(move |headers: HeaderMap| {
                let model_requests = model_requests_for_route.clone();
                async move {
                    assert_eq!(
                        headers.get("authorization").and_then(|value| value.to_str().ok()),
                        Some("Bearer cached-copilot-token")
                    );
                    model_requests.fetch_add(1, Ordering::SeqCst);
                    Json(json!({"data":[{"id":"gpt-5","supported_endpoints":["/chat/completions"]}]}))
                }
            }),
        )
        .route(
            "/chat/completions",
            post(
                |State(seen): State<Arc<AtomicUsize>>, headers: HeaderMap| async move {
                    assert_eq!(
                        headers.get("authorization").and_then(|v| v.to_str().ok()),
                        Some("Bearer cached-copilot-token")
                    );
                    seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "id": "chatcmpl-copilot",
                        "object": "chat.completion",
                        "choices": [{
                            "index": 0,
                            "message": {
                                "role": "assistant",
                                "content": "ok"
                            },
                            "finish_reason": "stop"
                        }],
                        "usage": {
                            "prompt_tokens": 3,
                            "completion_tokens": 2,
                            "total_tokens": 5
                        }
                    }))
                },
            ),
        )
        .with_state(seen.clone());
    let (proxy_addr, upstream_server, proxy_server) =
        spawn_kiro_fixed_endpoint_tls_mock(upstream).await;

    let state = committed_test_state();
    let app = app_router(state.clone());
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(UpsertAccountInput {
                id: Some("acct-copilot".to_string()),
                provider_type: ProviderType::GitHubCopilot,
                email: Some("octo@example.com".to_string()),
                access_token: Some("cached-copilot-token".to_string()),
                refresh_token: Some("github-token".to_string()),
                id_token: None,
                token_type: Some("Bearer".to_string()),
                api_key: None,
                extra_headers: None,
                scopes: Vec::new(),
                profile: Some(json!({"githubDomain": "github.com", "ghes": false})),
                raw: Some(json!({
                    "githubDomain": "github.com",
                    "githubToken": "github-token",
                    "copilotToken": {"token": "cached-copilot-token"},
                    "copilotApiBase": "https://api.githubcopilot.com"
                })),
                subscription_level: None,
                entitlement_status: None,
                quota: None,
                quota_percent: None,
                quota_refreshed_at: None,
                quota_next_refresh_at: None,
                expires_at: Some(4_102_444_800_000),
                rate_limited_until: None,
                last_refresh_error: None,
            });
        })
        .await
        .unwrap();
    upsert_shared_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "copilot-managed".to_string(),
            name: "Copilot Managed".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("github_copilot".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("github_copilot".to_string()),
                    account_id: Some("acct-copilot".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    install_kiro_fixed_endpoint_test_client(&state, proxy_addr).await;

    let response = app
        .clone()
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/chat/completions")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "gpt-5",
                            "messages": [{"role": "user", "content": "hello"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Codex,
                "copilot-managed",
                "copilot-managed-chat",
            )
            .await,
        )
        .await
        .unwrap();

    let status = response.status();
    let response_text = body_text(response).await;
    assert_eq!(status, StatusCode::OK, "{response_text:?}");
    let body: Value = serde_json::from_str(&response_text)
        .unwrap_or_else(|error| panic!("Copilot response is not JSON: {error}: {response_text:?}"));
    assert_eq!(
        body["choices"][0]["message"]["content"].as_str(),
        Some("ok")
    );
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    assert_eq!(model_requests.load(Ordering::SeqCst), 1);
    let denied = app
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/chat/completions")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "model":"not-in-this-accounts-catalog",
                            "messages":[{"role":"user","content":"hello"}]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
                AppKind::Codex,
                "copilot-managed",
                "copilot-managed-denied-model",
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(
        denied.status(),
        StatusCode::BAD_REQUEST,
        "{}",
        body_text(denied).await
    );
    assert_eq!(
        seen.load(Ordering::SeqCst),
        1,
        "an unauthorized model reached inference"
    );
    assert_eq!(
        model_requests.load(Ordering::SeqCst),
        1,
        "same-scope fresh catalog was not reused"
    );
    upstream_server.abort();
    proxy_server.abort();
}

#[tokio::test]
async fn claude_kiro_managed_account_bridges_non_stream_response() {
    let seen = Arc::new(AtomicUsize::new(0));
    let upstream = Router::new()
        .route(
            "/ListAvailableModels",
            get(|| async {
                Json(json!({
                    "models": [{
                        "modelId": "claude-sonnet-4.8",
                        "tokenLimits": {
                            "maxInputTokens": 200_000,
                            "maxOutputTokens": 8_192
                        }
                    }]
                }))
            }),
        )
        .route(
            "/generateAssistantResponse",
            post(
                |State(seen): State<Arc<AtomicUsize>>,
                 headers: HeaderMap,
                 axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(
                        headers.get_all("content-type").iter().count(),
                        1,
                        "Kiro IDE requests must contain one Content-Type header"
                    );
                    assert_eq!(
                        headers.get("content-type").and_then(|v| v.to_str().ok()),
                        Some("application/json")
                    );
                    assert_eq!(
                        headers.get("authorization").and_then(|v| v.to_str().ok()),
                        Some("Bearer kiro-access-token")
                    );
                    assert_eq!(
                        headers
                            .get("x-amzn-kiro-agent-mode")
                            .and_then(|v| v.to_str().ok()),
                        Some("vibe")
                    );
                    assert_eq!(
                        body.pointer("/profileArn").and_then(Value::as_str),
                        Some("arn:aws:codewhisperer:us-east-1:123456789012:profile/profile-id")
                    );
                    assert_eq!(
                        body.pointer("/conversationState/currentMessage/userInputMessage/modelId")
                            .and_then(Value::as_str),
                        Some("claude-sonnet-4.8")
                    );
                    let request_index = seen.fetch_add(1, Ordering::SeqCst);
                    let events = if request_index == 0 {
                        vec![(
                            "assistantResponseEvent",
                            json!({"content": "hello from kiro"}),
                        )]
                    } else {
                        vec![(
                            "toolUseEvent",
                            json!({
                                "toolUseId": "toolu_incomplete",
                                "name": "Read",
                                "input": "{\"file_path\":",
                                "stop": false
                            }),
                        )]
                    };
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/vnd.amazon.eventstream")
                        .body(Body::from(event_stream_bytes(events)))
                        .unwrap()
                },
            ),
        )
        .with_state(seen.clone());
    let (proxy_addr, upstream_server, proxy_server) =
        spawn_kiro_fixed_endpoint_tls_mock(upstream).await;

    let state = committed_test_state();
    let app = app_router(state.clone());
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(UpsertAccountInput {
                id: Some("acct-kiro".to_string()),
                provider_type: ProviderType::KiroOAuth,
                email: Some("kiro@example.com".to_string()),
                access_token: Some("kiro-access-token".to_string()),
                refresh_token: Some("kiro-refresh-token".to_string()),
                id_token: None,
                token_type: Some("Bearer".to_string()),
                api_key: None,
                extra_headers: None,
                scopes: Vec::new(),
                profile: Some(json!({
                    "profileArn": "arn:aws:codewhisperer:us-east-1:123456789012:profile/profile-id",
                    "authRegion": "us-east-1",
                    "apiRegion": "us-east-1",
                    "machineId": "machine-test",
                    "authMethod": "builder-id",
                    "provider": "BuilderId"
                })),
                raw: Some(json!({
                    "clientId": "client-id",
                    "clientSecret": "client-secret",
                    "clientSecretExpiresAt": 4_102_444_800_000_i64,
                    "importedAtMs": 1000
                })),
                subscription_level: Some("Kiro Pro".to_string()),
                entitlement_status: None,
                quota: None,
                quota_percent: None,
                quota_refreshed_at: None,
                quota_next_refresh_at: None,
                expires_at: Some(4_102_444_800_000),
                rate_limited_until: None,
                last_refresh_error: None,
            });
        })
        .await
        .unwrap();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "kiro-managed".to_string(),
            name: "Kiro Managed".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("kiro_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("kiro_oauth".to_string()),
                    account_id: Some("acct-kiro".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    install_kiro_fixed_endpoint_test_client(&state, proxy_addr).await;

    let response = app
        .clone()
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "claude-sonnet-4-8",
                            "max_tokens": 64,
                            "stream": false,
                            "messages": [{"role": "user", "content": "hello"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Claude,
                "kiro-managed",
                "kiro-managed-complete",
            )
            .await,
        )
        .await
        .unwrap();

    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["type"].as_str(), Some("message"));
    assert_eq!(body["content"][0]["text"].as_str(), Some("hello from kiro"));
    assert_eq!(body["stop_reason"].as_str(), Some("end_turn"));
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    let response = app
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "claude-sonnet-4-8",
                            "max_tokens": 64,
                            "stream": false,
                            "messages": [{"role": "user", "content": "incomplete tool"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Claude,
                "kiro-managed",
                "kiro-managed-incomplete-tool",
            )
            .await,
        )
        .await
        .unwrap();
    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(body["error"]["code"].as_str(), Some("TOOL_JSON_INCOMPLETE"));
    assert_eq!(
        body["error"]["type"].as_str(),
        Some("upstream_tool_json_error")
    );
    assert_eq!(body["error"]["details"]["retryable"].as_bool(), Some(false));
    assert_eq!(seen.load(Ordering::SeqCst), 2);

    let usage = state.usage_snapshot().await;
    let status_codes = usage
        .logs
        .iter()
        .filter(|log| log.provider_id == "kiro-managed")
        .map(|log| log.status_code)
        .collect::<Vec<_>>();
    assert_eq!(
        status_codes,
        vec![StatusCode::OK.as_u16(), StatusCode::BAD_GATEWAY.as_u16()]
    );
    upstream_server.abort();
    proxy_server.abort();
}

#[tokio::test]
async fn claude_kiro_managed_account_bridges_stream_response() {
    let seen = Arc::new(AtomicUsize::new(0));
    let upstream = Router::new()
        .route(
            "/ListAvailableModels",
            get(|| async {
                Json(json!({
                    "models": [{
                        "modelId": "claude-sonnet-4.8",
                        "tokenLimits": {
                            "maxInputTokens": 200_000,
                            "maxOutputTokens": 8_192
                        }
                    }]
                }))
            }),
        )
        .route(
            "/generateAssistantResponse",
            post(
                |State(seen): State<Arc<AtomicUsize>>, headers: HeaderMap| async move {
                    assert_eq!(
                        headers.get("authorization").and_then(|v| v.to_str().ok()),
                        Some("Bearer kiro-access-token")
                    );
                    seen.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/vnd.amazon.eventstream")
                        .body(Body::from(event_stream_bytes(vec![(
                            "assistantResponseEvent",
                            json!({"content": "hello streaming kiro"}),
                        )])))
                        .unwrap()
                },
            ),
        )
        .with_state(seen.clone());
    let (proxy_addr, upstream_server, proxy_server) =
        spawn_kiro_fixed_endpoint_tls_mock(upstream).await;

    let state = committed_test_state();
    let app = app_router(state.clone());
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(UpsertAccountInput {
                id: Some("acct-kiro-stream".to_string()),
                provider_type: ProviderType::KiroOAuth,
                email: Some("kiro@example.com".to_string()),
                access_token: Some("kiro-access-token".to_string()),
                refresh_token: Some("kiro-refresh-token".to_string()),
                id_token: None,
                token_type: Some("Bearer".to_string()),
                api_key: None,
                extra_headers: None,
                scopes: Vec::new(),
                profile: Some(json!({
                    "profileArn": "arn:aws:codewhisperer:us-east-1:123456789012:profile/profile-id",
                    "authRegion": "us-east-1",
                    "apiRegion": "us-east-1",
                    "machineId": "machine-test",
                    "authMethod": "builder-id",
                    "provider": "BuilderId"
                })),
                raw: Some(json!({
                    "clientId": "client-id",
                    "clientSecret": "client-secret",
                    "clientSecretExpiresAt": 4_102_444_800_000_i64,
                    "importedAtMs": 1000
                })),
                subscription_level: Some("Kiro Pro".to_string()),
                entitlement_status: None,
                quota: None,
                quota_percent: None,
                quota_refreshed_at: None,
                quota_next_refresh_at: None,
                expires_at: Some(4_102_444_800_000),
                rate_limited_until: None,
                last_refresh_error: None,
            });
        })
        .await
        .unwrap();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "kiro-managed-stream".to_string(),
            name: "Kiro Managed Stream".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("kiro_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("kiro_oauth".to_string()),
                    account_id: Some("acct-kiro-stream".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    install_kiro_fixed_endpoint_test_client(&state, proxy_addr).await;

    let response = app
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "claude-sonnet-4-8",
                            "max_tokens": 64,
                            "stream": true,
                            "messages": [{"role": "user", "content": "hello"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Claude,
                "kiro-managed-stream",
                "kiro-managed-stream",
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("event: message_start"));
    assert!(text.contains("event: content_block_delta"));
    assert!(text.contains("hello streaming kiro"));
    assert!(text.contains("event: message_stop"));
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    let usage = state.usage_snapshot().await;
    let log = usage
        .logs
        .iter()
        .find(|log| log.provider_id == "kiro-managed-stream")
        .unwrap();
    assert!(log.is_streaming);
    assert_eq!(log.stream_status.as_deref(), Some("completed"));
    upstream_server.abort();
    proxy_server.abort();
}

#[tokio::test]
async fn non_stream_proxy_timeout_records_bad_gateway() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new().route(
        "/v1/responses",
        post(|| async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            (StatusCode::OK, "{}")
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    let app = app_router(state.clone());
    upsert_shared_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-proxy-timeout".to_string(),
            name: "Codex Proxy Timeout".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret",
                    "UPSTREAM_TIMEOUT_MS": "25"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/responses",
                AppKind::Codex,
                "codex-proxy-timeout",
                "codex-proxy-timeout",
                json!({"model":"gpt-5.5","input":"ping","stream":false}),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let text = body_text(response).await;
    assert!(text.contains("proxy upstream request failed"));
}

#[tokio::test]
async fn claude_oauth_legacy_forward_and_typed_plan_share_the_contract() {
    type CapturedRequest = (String, HeaderMap, Value);

    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::<CapturedRequest>::new()));
    let message_captured = Arc::clone(&captured);
    let count_captured = Arc::clone(&captured);
    let upstream = Router::new()
        .route(
            "/v1/messages",
            post(
                move |uri: axum::http::Uri, headers: HeaderMap, body: Bytes| {
                    let captured = Arc::clone(&message_captured);
                    async move {
                        let body = serde_json::from_slice::<Value>(&body).unwrap();
                        captured.lock().unwrap().push((
                            uri.path_and_query().unwrap().as_str().to_string(),
                            headers,
                            body.clone(),
                        ));
                        if body["stream"].as_bool() == Some(true) {
                            Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/event-stream")
                                .body(Body::from(concat!(
                                    "event: message_start\n",
                                    "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-stream\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4-6\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n",
                                    "event: content_block_start\n",
                                    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                                    "event: content_block_delta\n",
                                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
                                    "event: content_block_stop\n",
                                    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                                    "event: message_delta\n",
                                    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":1}}\n\n",
                                    "event: message_stop\n",
                                    "data: {\"type\":\"message_stop\"}\n\n"
                                )))
                                .unwrap()
                        } else {
                            Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "application/json")
                                .body(Body::from(
                                    json!({
                                        "id": "msg-non-stream",
                                        "type": "message",
                                        "role": "assistant",
                                        "model": "claude-sonnet-4-6",
                                        "content": [{"type": "text", "text": "ok"}],
                                        "stop_reason": "end_turn",
                                        "usage": {"input_tokens": 2, "output_tokens": 1}
                                    })
                                    .to_string(),
                                ))
                                .unwrap()
                        }
                    }
                },
            ),
        )
        .route(
            "/v1/messages/count_tokens",
            post(
                move |uri: axum::http::Uri, headers: HeaderMap, body: Bytes| {
                    let captured = Arc::clone(&count_captured);
                    async move {
                        let body = serde_json::from_slice::<Value>(&body).unwrap();
                        captured.lock().unwrap().push((
                            uri.path_and_query().unwrap().as_str().to_string(),
                            headers,
                            body,
                        ));
                        Json(json!({"input_tokens": 7}))
                    }
                },
            ),
        );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            let mut typed =
                test_account_input("typed-claude-forward-account", ProviderType::ClaudeOAuth);
            typed.access_token = Some("typed-forward-access-token".to_string());
            accounts.upsert(typed);
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "claude",
                "profileId": "claude.official_oauth",
                "clientRequestId": "typed-claude-forward-create",
                "accountId": "typed-claude-forward-account"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await;
    let typed_provider_id = created["stored"]["provider"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    // The managed preset remains fixed to the official endpoint, so inspect its
    // prepared request without sending the account token to the local fixture.
    let network_test_uri = format!(
        "/api/providers/{typed_provider_id}/test?app=claude&network=false&stream=false&model=claude-sonnet-4-6%5B1m%5D%5B1M%5D"
    );
    let network_test = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            &network_test_uri,
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(network_test.status(), StatusCode::OK);
    let network_test = json_body(network_test).await;
    assert_eq!(network_test["ok"], true, "{network_test}");
    assert!(network_test["networkStatusCode"].is_null());
    assert_eq!(network_test["driverId"], "oauth.claude_messages");
    let network_header_names = network_test["headerNames"].as_array().unwrap();
    for expected in [
        "authorization",
        "anthropic-beta",
        "anthropic-version",
        "user-agent",
        "x-app",
    ] {
        assert!(network_header_names.iter().any(|name| name == expected));
    }

    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        legacy_claude_oauth_relay_test_provider(
            "legacy-claude-forward",
            &format!("http://{upstream_addr}"),
            "legacy-forward-access-token",
        ),
    )
    .await;

    for provider_id in ["legacy-claude-forward"] {
        for stream in [false, true] {
            let request = Request::builder()
                .method(Method::POST)
                .uri("/v1/messages")
                .header("content-type", "application/json")
                .header("anthropic-beta", "prompt-caching-2024-07-31")
                .header("anthropic-beta", "unknown-client-beta")
                .header("anthropic-dangerous-direct-browser-access", "true")
                .header("sec-fetch-mode", "cors");
            let response = app
                .clone()
                .oneshot(
                    provider_share_request(
                        request
                            .body(Body::from(
                                serde_json::to_vec(&json!({
                                    "model": "claude-sonnet-4-6[1m][1M]",
                                    "max_tokens": 16,
                                    "messages": [{"role": "user", "content": "ping"}],
                                    "stream": stream
                                }))
                                .unwrap(),
                            ))
                            .unwrap(),
                        AppKind::Claude,
                        provider_id,
                        if stream {
                            "legacy-claude-stream"
                        } else {
                            "legacy-claude-json"
                        },
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            if stream {
                assert!(body_text(response).await.contains("message_stop"));
            } else {
                assert_eq!(json_body(response).await["id"], "msg-non-stream");
            }
        }

        let response = app
            .clone()
            .oneshot(
                provider_share_request(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/v1/messages/count_tokens")
                        .header("content-type", "application/json")
                        .header("anthropic-beta", "prompt-caching-2024-07-31")
                        .body(Body::from(
                            serde_json::to_vec(&json!({
                                "model": "claude-sonnet-4-6[1m][1M]",
                                "max_tokens": 16,
                                "messages": [{"role": "user", "content": "count me"}],
                                "stream": true
                            }))
                            .unwrap(),
                        ))
                        .unwrap(),
                    AppKind::Claude,
                    provider_id,
                    "legacy-claude-count",
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["input_tokens"], 7);
    }

    let captured = captured.lock().unwrap();
    assert_eq!(captured.len(), 3);
    for (path_and_query, headers, body) in captured.iter() {
        assert_eq!(path_and_query.matches("beta=true").count(), 1);
        let authorization = headers
            .get_all(axum::http::header::AUTHORIZATION)
            .iter()
            .map(|value| value.to_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(authorization.len(), 1);
        assert_eq!(authorization[0], "Bearer legacy-forward-access-token");
        assert!(headers.get("x-api-key").is_none());
        assert!(headers
            .get("anthropic-beta")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                value.contains("context-1m") && !value.contains("unknown-client-beta")
            }));
        assert!(headers
            .get("anthropic-dangerous-direct-browser-access")
            .is_none());
        assert!(headers.get("sec-fetch-mode").is_none());
        assert_eq!(body["model"], "claude-sonnet-4-6");
        assert!(body["system"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("cch=") && !text.contains("cch=00000")));
        if path_and_query.starts_with("/v1/messages/count_tokens") {
            assert!(body.get("stream").is_none());
            assert!(body.get("max_tokens").is_none());
            assert!(headers
                .get("anthropic-beta")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.contains("token-counting")));
        }
    }
}

#[tokio::test]
async fn legacy_claude_oauth_missing_credential_fails_before_upstream() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream_requests = Arc::new(AtomicUsize::new(0));
    let upstream_requests_for_route = Arc::clone(&upstream_requests);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let upstream_requests = Arc::clone(&upstream_requests_for_route);
            async move {
                upstream_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({"id": "must-not-be-used"}))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        legacy_claude_managed_oauth_test_provider(
            "legacy-claude-missing-auth",
            &format!("http://{upstream_addr}"),
            None,
        ),
    )
    .await;
    let response = app_router(state)
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "claude-sonnet-4-6",
                            "max_tokens": 16,
                            "messages": [{"role": "user", "content": "ping"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Claude,
                "legacy-claude-missing-auth",
                "legacy-claude-missing-auth",
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = json_body(response).await;
    assert_eq!(body["error"]["code"], "tokenswitch_no_available_provider");
    assert!(body["error"]["message"]
        .as_str()
        .is_some_and(|error| error.contains("explicit account binding")));
    assert_eq!(upstream_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_count_tokens_uses_oauth_contract_without_generation_usage() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(None::<(HeaderMap, Value)>));
    let captured_for_handler = Arc::clone(&captured);
    let upstream = Router::new().route(
        "/v1/messages/count_tokens",
        post(move |headers: HeaderMap, body: Bytes| {
            let captured = Arc::clone(&captured_for_handler);
            async move {
                let body = serde_json::from_slice::<Value>(&body).unwrap();
                *captured.lock().unwrap() = Some((headers, body));
                if captured
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|(_, body)| body["model"] == "rate-limit-model")
                {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        Json(json!({"type": "error", "error": {"type": "rate_limit_error"}})),
                    )
                } else {
                    (StatusCode::OK, Json(json!({"input_tokens": 37})))
                }
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-count-oauth".to_string(),
            name: "Claude Official".to_string(),
            settings_config: json!({
                "env": {
                    "ANTHROPIC_BASE_URL": format!("http://{upstream_addr}"),
                    "ANTHROPIC_AUTH_TOKEN": "oauth-test-token"
                }
            }),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("claude_auth".to_string()),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;

    let response = app_router(state.clone())
        .oneshot(
            provider_share_request(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages/count_tokens")
                    .header("anthropic-beta", "prompt-caching-2024-07-31,unknown-beta")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "model": "claude-sonnet-4-6",
                            "max_tokens": 4096,
                            "temperature": 0.2,
                            "top_p": 0.9,
                            "stream": true,
                            "output_config": {"effort": "high"},
                            "anthropic_beta": ["effort-2025-11-24"],
                            "messages": [{"role": "user", "content": "count me"}]
                        }))
                        .unwrap(),
                    ))
                    .unwrap(),
                AppKind::Claude,
                "claude-count-oauth",
                "claude-count-success",
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["input_tokens"], 37);
    let (headers, body) = captured.lock().unwrap().take().unwrap();
    let beta = headers
        .get("anthropic-beta")
        .and_then(|value| value.to_str().ok())
        .unwrap();
    assert!(beta.contains("token-counting-2024-11-01"));
    assert!(beta.contains("prompt-caching-2024-07-31"));
    assert!(!beta.contains("unknown-beta"));
    assert!(!beta.contains("effort-2025-11-24"));
    for field in [
        "max_tokens",
        "temperature",
        "top_p",
        "stream",
        "output_config",
        "anthropic_beta",
    ] {
        assert!(body.get(field).is_none(), "unexpected field: {field}");
    }
    assert!(body["system"][0]["text"]
        .as_str()
        .is_some_and(|text| text.contains("cch=")));
    assert!(state
        .usage_snapshot()
        .await
        .logs
        .iter()
        .all(|log| log.provider_id != "claude-count-oauth"));

    let response = app_router(state.clone())
        .oneshot(provider_share_request(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/messages/count_tokens")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"model":"rate-limit-model","messages":[{"role":"user","content":"count me"}]}"#,
                ))
                .unwrap(),
            AppKind::Claude,
            "claude-count-oauth",
            "claude-count-rate-limit",
        )
        .await)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(state
        .usage_snapshot()
        .await
        .logs
        .iter()
        .all(|log| log.provider_id != "claude-count-oauth"));
}

#[tokio::test]
async fn anthropic_semantic_guard_rejects_invalid_documents_and_truncated_streams() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream = Router::new()
        .route(
            "/v1/messages",
            post(|body: Bytes| async move {
                let model = serde_json::from_slice::<Value>(&body)
                    .ok()
                    .and_then(|value| value["model"].as_str().map(str::to_string))
                    .unwrap_or_default();
                let (content_type, response_body) = match model.as_str() {
                    "invalid-json" => ("application/json", "not-json".to_string()),
                    "semantic-error" => (
                        "application/json",
                        json!({
                            "type": "error",
                            "error": {
                                "type": "overloaded_error",
                                "message": "semantic overload"
                            }
                        })
                        .to_string(),
                    ),
                    "empty-stream" => ("text/event-stream", String::new()),
                    "missing-model" => (
                        "application/json",
                        json!({
                            "id": "msg-missing-model", "type": "message", "role": "assistant",
                            "content": [], "usage": {"input_tokens": 1, "output_tokens": 0}
                        })
                        .to_string(),
                    ),
                    "missing-model-stream" => (
                        "text/event-stream",
                        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-missing-model\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"usage\":{\"input_tokens\":1,\"output_tokens\":0}}}\n\n".to_string(),
                    ),
                    "invalid-redacted-json" => (
                        "application/json",
                        json!({
                            "id": "msg-invalid-redacted", "type": "message", "role": "assistant",
                            "model": "invalid-redacted-json",
                            "content": [{"type": "redacted_thinking"}],
                            "usage": {"input_tokens": 1, "output_tokens": 1}
                        })
                        .to_string(),
                    ),
                    "truncated-stream" => (
                        "text/event-stream",
                        concat!(
                            "event: message_start\n",
                            "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-truncated\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"truncated-stream\",\"content\":[],\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n",
                            "event: content_block_start\n",
                            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                            "event: content_block_delta\n",
                            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"partial\"}}\n\n"
                        )
                        .to_string(),
                    ),
                    _ => (
                        "application/json",
                        json!({
                            "id": "msg-valid",
                            "type": "message",
                            "role": "assistant",
                            "model": "valid",
                            "content": [],
                            "usage": {"input_tokens": 1, "output_tokens": 0}
                        })
                        .to_string(),
                    ),
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", content_type)
                    .body(Body::from(response_body))
                    .unwrap()
            }),
        )
        .route(
            "/v1/messages/count_tokens",
            post(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap()
            }),
        );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider(
            "anthropic-semantic-guard",
            &format!("http://{upstream_addr}"),
        ),
    )
    .await;
    let app = app_router(state);

    for model in [
        "invalid-json",
        "empty-stream",
        "missing-model",
        "missing-model-stream",
        "invalid-redacted-json",
    ] {
        let response = app
            .clone()
            .oneshot(
                provider_share_json_request(
                    Method::POST,
                    "/v1/messages",
                    AppKind::Claude,
                    "anthropic-semantic-guard",
                    model,
                    json!({
                        "model": model,
                        "max_tokens": 16,
                        "messages": [{"role": "user", "content": "ping"}],
                        "stream": model == "empty-stream" || model == "missing-model-stream"
                    }),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY, "{model}");
    }

    let response = app
        .clone()
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "anthropic-semantic-guard",
                "anthropic-semantic-error",
                json!({
                    "model": "semantic-error",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 529);
    assert!(body_text(response).await.contains("semantic overload"));

    let response = app
        .clone()
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages/count_tokens",
                AppKind::Claude,
                "anthropic-semantic-guard",
                "anthropic-invalid-count",
                json!({
                    "model": "invalid-count",
                    "messages": [{"role": "user", "content": "ping"}]
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);

    let response = app
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "anthropic-semantic-guard",
                "anthropic-truncated-stream",
                json!({
                    "model": "truncated-stream",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("msg-truncated"));
    assert!(body.contains("tokenswitch_stream_error"));
    assert!(body.contains("event: error"));
    assert!(!body.contains("event: message_stop"));
}

#[tokio::test]
async fn claude_client_disconnect_cancels_upstream_without_provider_failure() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream_dropped = Arc::new(AtomicUsize::new(0));
    let upstream_dropped_for_route = Arc::clone(&upstream_dropped);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let dropped = Arc::clone(&upstream_dropped_for_route);
            async move {
                let stream = async_stream::stream! {
                    let _drop_counter = StreamDropCounter(dropped);
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(
                        b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-cancel\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n",
                    ));
                    futures_util::future::pending::<()>().await;
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(stream))
                    .unwrap()
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-client-cancel", &format!("http://{upstream_addr}")),
    )
    .await;
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-client-cancel",
                "claude-client-cancel",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    drop(response);

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let usage = state.usage_snapshot().await;
            let cancelled = usage.logs.iter().any(|log| {
                log.provider_id == "claude-client-cancel"
                    && log.stream_status.as_deref() == Some("client_cancelled")
            });
            if cancelled && upstream_dropped.load(Ordering::SeqCst) > 0 {
                assert!(usage
                    .provider_health
                    .get(AppKind::Claude, "claude-client-cancel")
                    .is_none());
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn claude_message_stop_finishes_without_waiting_for_upstream_eof() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream_dropped = Arc::new(AtomicUsize::new(0));
    let upstream_dropped_for_route = Arc::clone(&upstream_dropped);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let dropped = Arc::clone(&upstream_dropped_for_route);
            async move {
                let stream = async_stream::stream! {
                    let _drop_counter = StreamDropCounter(dropped);
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(concat!(
                        "event: message_start\n",
                        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-terminal\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n",
                        "event: content_block_start\n",
                        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                        "event: content_block_delta\n",
                        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"done\"}}\n\n",
                        "event: content_block_stop\n",
                        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                        "event: message_delta\n",
                        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":1}}\n\n",
                        "event: message_stop\n",
                        "data: {\"type\":\"message_stop\"}\n\n"
                    ).as_bytes()));
                    futures_util::future::pending::<()>().await;
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(stream))
                    .unwrap()
            }
        }),
    );
    let upstream_server = tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let provider_id = "claude-terminal-stop";
    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider(provider_id, &format!("http://{upstream_addr}")),
    )
    .await;
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                provider_id,
                "claude-terminal-stop",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = tokio::time::timeout(Duration::from_secs(2), body_text(response))
        .await
        .expect("downstream response must finish at message_stop");
    assert!(body.contains("msg-terminal"), "{body}");
    assert_eq!(body.matches("event: message_stop").count(), 1, "{body}");

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if upstream_dropped.load(Ordering::SeqCst) > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("upstream body must be dropped after message_stop");
    assert!(!state
        .share_in_flight
        .has_in_flight(&test_provider_share_id(AppKind::Claude, provider_id)));
    assert!(state.usage_snapshot().await.logs.iter().any(|log| {
        log.provider_id == provider_id && log.stream_status.as_deref() == Some("completed")
    }));
    upstream_server.abort();
}

#[tokio::test]
async fn claude_message_stop_is_accounted_before_downstream_drops_body() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let upstream_dropped = Arc::new(AtomicUsize::new(0));
    let upstream_dropped_for_route = Arc::clone(&upstream_dropped);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let dropped = Arc::clone(&upstream_dropped_for_route);
            async move {
                let stream = async_stream::stream! {
                    let _drop_counter = StreamDropCounter(dropped);
                    yield Ok::<Bytes, Infallible>(Bytes::from_static(concat!(
                        "event: message_start\n",
                        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-drop-after-terminal\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n",
                        "event: content_block_start\n",
                        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                        "event: content_block_delta\n",
                        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"done\"}}\n\n",
                        "event: content_block_stop\n",
                        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                        "event: message_delta\n",
                        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":1}}\n\n",
                        "event: message_stop\n",
                        "data: {\"type\":\"message_stop\"}\n\n"
                    ).as_bytes()));
                    futures_util::future::pending::<()>().await;
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(stream))
                    .unwrap()
            }
        }),
    );
    let upstream_server = tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let provider_id = "claude-terminal-drop";
    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider(provider_id, &format!("http://{upstream_addr}")),
    )
    .await;
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                provider_id,
                "claude-terminal-drop",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
        .await
        .expect("terminal chunk must be delivered")
        .expect("response body must contain a frame")
        .expect("terminal frame must be readable");
    let chunk = frame.into_data().expect("terminal frame must contain data");
    assert!(
        String::from_utf8_lossy(&chunk).contains("event: message_stop"),
        "{}",
        String::from_utf8_lossy(&chunk)
    );
    drop(body);

    let usage = state.usage_snapshot().await;
    let log = usage
        .logs
        .iter()
        .find(|log| log.provider_id == provider_id)
        .expect("terminal usage log");
    assert_eq!(log.stream_status.as_deref(), Some("completed"));
    assert_ne!(log.stream_status.as_deref(), Some("client_cancelled"));

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if upstream_dropped.load(Ordering::SeqCst) > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("upstream body must be dropped with the downstream body");
    assert!(!state
        .share_in_flight
        .has_in_flight(&test_provider_share_id(AppKind::Claude, provider_id)));
    upstream_server.abort();
}

#[tokio::test]
async fn claude_connect_failure_retries_only_the_pinned_provider() {
    let closed_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let closed_addr = closed_listener.local_addr().unwrap();
    drop(closed_listener);

    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                (
                    StatusCode::OK,
                    [
                        ("content-type", "application/json"),
                        ("x-request-id", "req-pinned-provider"),
                        ("anthropic-ratelimit-requests-remaining", "42"),
                        ("set-cookie", "must-not-pass=1"),
                    ],
                    json!({
                        "id": "msg-ok",
                        "type": "message",
                        "role": "assistant",
                        "model": "claude-sonnet-4",
                        "content": [{"type": "text", "text": "ok"}],
                        "stop_reason": "end_turn",
                        "usage": {"input_tokens": 2, "output_tokens": 1}
                    })
                    .to_string(),
                )
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    for (id, base_url) in [
        ("claude-dead", format!("http://{closed_addr}")),
        ("claude-live", format!("http://{upstream_addr}")),
    ] {
        upsert_shared_test_provider(
            &state,
            AppKind::Claude,
            Provider {
                id: id.to_string(),
                name: id.to_string(),
                settings_config: json!({
                    "env": {
                        "ANTHROPIC_BASE_URL": base_url,
                        "ANTHROPIC_API_KEY": "sk-local-secret"
                    }
                }),
                category: None,
                meta: None,
                extra: Default::default(),
            },
        )
        .await;
    }
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-dead",
                "claude-connect-failure",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_rate_limit_body_read_failure_is_not_replayed() {
    let broken_addr =
        spawn_broken_chunked_status_upstream("429 Too Many Requests", "application/json").await;
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let live_addr = listener.local_addr().unwrap();
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                (
                    StatusCode::OK,
                    [("content-type", "application/json")],
                    json!({
                        "id": "msg-after-429-read-error",
                        "type": "message",
                        "role": "assistant",
                        "model": "claude-sonnet-4",
                        "content": [{"type": "text", "text": "ok"}],
                        "stop_reason": "end_turn",
                        "usage": {"input_tokens": 2, "output_tokens": 1}
                    })
                    .to_string(),
                )
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    for (id, base_url) in [
        ("claude-broken-429", format!("http://{broken_addr}")),
        ("claude-live-after-429", format!("http://{live_addr}")),
    ] {
        upsert_shared_test_provider(
            &state,
            AppKind::Claude,
            Provider {
                id: id.to_string(),
                name: id.to_string(),
                settings_config: json!({
                    "env": {
                        "ANTHROPIC_BASE_URL": base_url,
                        "ANTHROPIC_API_KEY": "sk-local-secret"
                    }
                }),
                category: None,
                meta: None,
                extra: Default::default(),
            },
        )
        .await;
    }
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-broken-429",
                "claude-broken-429",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_http_429_is_returned_without_same_account_replay() {
    let limited_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let limited_addr = limited_listener.local_addr().unwrap();
    let limited_requests = Arc::new(AtomicUsize::new(0));
    let limited_requests_for_route = Arc::clone(&limited_requests);
    let limited_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let limited_requests = Arc::clone(&limited_requests_for_route);
            async move {
                limited_requests.fetch_add(1, Ordering::SeqCst);
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({
                        "type": "error",
                        "error": {"type": "rate_limit_error", "message": "slow down"}
                    })),
                )
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(limited_listener, limited_upstream)
            .await
            .unwrap();
    });

    let live_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let live_addr = live_listener.local_addr().unwrap();
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let live_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({
                    "id": "msg-after-http-429",
                    "type": "message",
                    "role": "assistant",
                    "model": "claude-sonnet-4",
                    "content": [{"type": "text", "text": "ok"}],
                    "stop_reason": "end_turn",
                    "usage": {"input_tokens": 2, "output_tokens": 1}
                }))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(live_listener, live_upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-limited", &format!("http://{limited_addr}")),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-after-limit", &format!("http://{live_addr}")),
    )
    .await;
    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-limited",
                "claude-http-429",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited_requests.load(Ordering::SeqCst), 1);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_http_529_is_returned_without_same_account_replay() {
    let overloaded_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let overloaded_addr = overloaded_listener.local_addr().unwrap();
    let overloaded_requests = Arc::new(AtomicUsize::new(0));
    let overloaded_requests_for_route = Arc::clone(&overloaded_requests);
    let overloaded_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let overloaded_requests = Arc::clone(&overloaded_requests_for_route);
            async move {
                overloaded_requests.fetch_add(1, Ordering::SeqCst);
                Response::builder()
                    .status(StatusCode::from_u16(529).unwrap())
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "type": "error",
                            "error": {"type": "overloaded_error", "message": "overloaded"}
                        })
                        .to_string(),
                    ))
                    .unwrap()
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(overloaded_listener, overloaded_upstream)
            .await
            .unwrap();
    });

    let live_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let live_addr = live_listener.local_addr().unwrap();
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let live_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({
                    "id": "msg-after-http-529",
                    "type": "message",
                    "role": "assistant",
                    "model": "claude-sonnet-4",
                    "content": [{"type": "text", "text": "ok"}],
                    "stop_reason": "end_turn",
                    "usage": {"input_tokens": 2, "output_tokens": 1}
                }))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(live_listener, live_upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-overloaded", &format!("http://{overloaded_addr}")),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-after-overload", &format!("http://{live_addr}")),
    )
    .await;
    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-overloaded",
                "claude-http-529",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::from_u16(529).unwrap());
    assert_eq!(overloaded_requests.load(Ordering::SeqCst), 1);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn explicit_claude_provider_never_fails_over() {
    let closed_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let closed_addr = closed_listener.local_addr().unwrap();

    let live_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let live_addr = live_listener.local_addr().unwrap();
    // Keep both listeners bound while choosing ports so the live service
    // cannot reuse the intended dead endpoint's address.
    drop(closed_listener);
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let live_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({"id": "must-not-be-used"}))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(live_listener, live_upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-explicit-dead", &format!("http://{closed_addr}")),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-explicit-live", &format!("http://{live_addr}")),
    )
    .await;

    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-explicit-dead",
                "claude-explicit-dead-request",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_share_never_fails_over() {
    let closed_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let closed_addr = closed_listener.local_addr().unwrap();

    let live_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let live_addr = live_listener.local_addr().unwrap();
    // Keep both listeners bound while choosing ports so the live service
    // cannot reuse the intended dead endpoint's address.
    drop(closed_listener);
    let live_requests = Arc::new(AtomicUsize::new(0));
    let live_requests_for_route = Arc::clone(&live_requests);
    let live_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let live_requests = Arc::clone(&live_requests_for_route);
            async move {
                live_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({"id": "must-not-be-used"}))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(live_listener, live_upstream).await.unwrap();
    });

    let state = committed_test_state();
    configure_share_router_identity(&state).await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-share-dead", &format!("http://{closed_addr}")),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-share-live", &format!("http://{live_addr}")),
    )
    .await;
    let mut share = test_share_input(
        "share-claude-pinned",
        "claude-share-dead",
        ProviderType::Claude,
    );
    share.app = AppKind::Claude;
    state
        .mutate_shares_immediate(|shares| shares.upsert(share).unwrap())
        .await
        .unwrap();

    let body = serde_json::to_vec(&json!({
        "model": "claude-sonnet-4",
        "max_tokens": 16,
        "messages": [{"role": "user", "content": "ping"}],
        "stream": false
    }))
    .unwrap();
    let response = app_router(state)
        .oneshot(share_router_request(
            Method::POST,
            "/v1/messages",
            &["share-claude-pinned"],
            "nonce-claude-share-pinned",
            body,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(live_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_oauth_body_retry_stays_on_original_provider() {
    let oauth_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let oauth_addr = oauth_listener.local_addr().unwrap();
    let oauth_requests = Arc::new(AtomicUsize::new(0));
    let oauth_requests_for_route = Arc::clone(&oauth_requests);
    let oauth_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let oauth_requests = Arc::clone(&oauth_requests_for_route);
            async move {
                let attempt = oauth_requests.fetch_add(1, Ordering::SeqCst);
                if attempt == 0 {
                    Response::builder()
                        .status(StatusCode::BAD_REQUEST)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "type": "error",
                                "error": {
                                    "type": "invalid_request_error",
                                    "message": "invalid thinking signature"
                                }
                            })
                            .to_string(),
                        ))
                        .unwrap()
                } else {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "id": "msg-body-retry-ok",
                                "type": "message",
                                "role": "assistant",
                                "model": "claude-sonnet-4",
                                "content": [{"type": "text", "text": "ok"}],
                                "stop_reason": "end_turn",
                                "usage": {"input_tokens": 2, "output_tokens": 1}
                            })
                            .to_string(),
                        ))
                        .unwrap()
                }
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(oauth_listener, oauth_upstream).await.unwrap();
    });

    let fallback_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let fallback_addr = fallback_listener.local_addr().unwrap();
    let fallback_requests = Arc::new(AtomicUsize::new(0));
    let fallback_requests_for_route = Arc::clone(&fallback_requests);
    let fallback_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let fallback_requests = Arc::clone(&fallback_requests_for_route);
            async move {
                fallback_requests.fetch_add(1, Ordering::SeqCst);
                Json(json!({"id": "must-not-be-used"}))
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(fallback_listener, fallback_upstream)
            .await
            .unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        legacy_claude_oauth_relay_test_provider(
            "claude-body-retry",
            &format!("http://{oauth_addr}"),
            "oauth-test-token",
        ),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider(
            "claude-body-retry-fallback",
            &format!("http://{fallback_addr}"),
        ),
    )
    .await;
    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-body-retry",
                "claude-body-retry",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": false
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["id"], "msg-body-retry-ok");
    assert_eq!(oauth_requests.load(Ordering::SeqCst), 2);
    assert_eq!(fallback_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn claude_split_first_error_event_is_not_replayed() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let upstream = Router::new()
        .route(
            "/v1/messages",
            post(|State(seen): State<Arc<AtomicUsize>>| async move {
                let attempt = seen.fetch_add(1, Ordering::SeqCst);
                let chunks: Vec<Result<Bytes, Infallible>> = if attempt == 0 {
                    vec![
                        Ok(Bytes::from_static(
                            b"event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_",
                        )),
                        Ok(Bytes::from_static(
                            b"error\",\"message\":\"retry me\"}}\n\n",
                        )),
                    ]
                } else {
                    vec![
                        Ok(Bytes::from_static(b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-ok\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n")),
                        Ok(Bytes::from_static(b"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"success\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n")),
                    ]
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from_stream(futures_util::stream::iter(chunks)))
                    .unwrap()
            }),
        )
        .with_state(seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-sse-retry".to_string(),
            name: "Claude SSE Retry".to_string(),
            settings_config: json!({
                "env": {
                    "ANTHROPIC_BASE_URL": format!("http://{upstream_addr}"),
                    "ANTHROPIC_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-sse-failover", &format!("http://{upstream_addr}")),
    )
    .await;
    let response = app_router(state.clone())
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-sse-retry",
                "claude-sse-error",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(!body.contains("success"));
    assert!(body.contains("retry me"));
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    let usage = state.usage_snapshot().await;
    assert_eq!(usage.logs.len(), 1);
    assert_eq!(usage.logs[0].provider_id, "claude-sse-retry");
}

#[tokio::test]
async fn claude_stream_failure_after_first_event_does_not_replay_on_next_provider() {
    let broken_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let broken_addr = broken_listener.local_addr().unwrap();
    let broken_requests = Arc::new(AtomicUsize::new(0));
    let broken_requests_for_task = Arc::clone(&broken_requests);
    tokio::spawn(async move {
        let (mut socket, _) = broken_listener.accept().await.unwrap();
        let mut buffer = [0_u8; 2048];
        let _ = socket.read(&mut buffer).await;
        broken_requests_for_task.fetch_add(1, Ordering::SeqCst);
        let first_event = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg-before-break\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\n";
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n{:X}\r\n{}\r\nZZ\r\n",
            first_event.len(),
            first_event
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        let _ = socket.shutdown().await;
    });

    let fallback_listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let fallback_addr = fallback_listener.local_addr().unwrap();
    let fallback_requests = Arc::new(AtomicUsize::new(0));
    let fallback_requests_for_route = Arc::clone(&fallback_requests);
    let fallback_upstream = Router::new().route(
        "/v1/messages",
        post(move || {
            let fallback_requests = Arc::clone(&fallback_requests_for_route);
            async move {
                fallback_requests.fetch_add(1, Ordering::SeqCst);
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from(
                        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"must-not-replay\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4\",\"content\":[],\"stop_reason\":null,\"stop_sequence\":null,\"usage\":{\"input_tokens\":2,\"output_tokens\":0}}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
                    ))
                    .unwrap()
            }
        }),
    );
    tokio::spawn(async move {
        axum::serve(fallback_listener, fallback_upstream)
            .await
            .unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider("claude-stream-break", &format!("http://{broken_addr}")),
    )
    .await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        claude_api_key_test_provider(
            "claude-stream-must-not-replay",
            &format!("http://{fallback_addr}"),
        ),
    )
    .await;
    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "claude-stream-break",
                "claude-stream-break",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("msg-before-break"));
    assert!(body.contains("upstream_stream_break"));
    assert!(body.contains("event: error"));
    assert!(!body.contains("event: message_stop"));
    assert!(!body.contains("must-not-replay"));
    assert_eq!(broken_requests.load(Ordering::SeqCst), 1);
    assert_eq!(fallback_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn native_claude_signature_error_does_not_run_oauth_body_retry() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let upstream = Router::new()
        .route(
            "/v1/messages",
            post(|State(seen): State<Arc<AtomicUsize>>| async move {
                seen.fetch_add(1, Ordering::SeqCst);
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .body(Body::from(
                        "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"invalid_request_error\",\"message\":\"invalid thinking signature\"}}\n\n",
                    ))
                    .unwrap()
            }),
        )
        .with_state(seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });

    let state = committed_test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "native-claude-signature-error".to_string(),
            name: "Native Claude Signature Error".to_string(),
            settings_config: json!({
                "env": {
                    "ANTHROPIC_BASE_URL": format!("http://{upstream_addr}"),
                    "ANTHROPIC_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app_router(state)
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/messages",
                AppKind::Claude,
                "native-claude-signature-error",
                "native-claude-signature-error",
                json!({
                    "model": "claude-sonnet-4",
                    "max_tokens": 16,
                    "messages": [{"role": "user", "content": "ping"}],
                    "stream": true
                }),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body_text(response)
        .await
        .contains("invalid thinking signature"));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn stream_proxy_marks_upstream_chunk_error() {
    let upstream_addr = spawn_broken_chunked_upstream().await;
    let state = committed_test_state();
    let app = app_router(state.clone());
    upsert_shared_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-stream-error".to_string(),
            name: "Codex Stream Error".to_string(),
            settings_config: json!({
                "env": {
                    "OPENAI_BASE_URL": format!("http://{upstream_addr}"),
                    "OPENAI_API_KEY": "sk-local-secret"
                }
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(
            provider_share_json_request(
                Method::POST,
                "/v1/responses",
                AppKind::Codex,
                "codex-stream-error",
                "codex-stream-error",
                json!({"model":"gpt-5.5","input":"ping","stream":true}),
            )
            .await,
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let body_text = String::from_utf8_lossy(&body);
    assert!(body_text.contains("response.failed"));
    assert!(body_text.contains("upstream_stream_break"));

    for _ in 0..20 {
        let usage = state.usage_snapshot().await;
        if usage
            .logs
            .iter()
            .any(|log| log.stream_status.as_deref() == Some("upstream_error"))
        {
            let log = usage
                .logs
                .iter()
                .find(|log| log.provider_id == "codex-stream-error")
                .unwrap();
            assert_eq!(log.status_code, 502);
            assert!(log.is_streaming);
            assert!(log.first_token_ms.is_some());
            return;
        }
        drop(usage);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    panic!("stream upstream_error usage log was not recorded");
}

#[test]
fn codex_oauth_schema_fixture_preserves_future_native_fields() {
    let mut store = tokenswitch_client::domain::accounts::store::AccountStore::default();
    let account = store.upsert(UpsertAccountInput {
        id: Some("acct-codex".to_string()),
        provider_type: ProviderType::CodexOAuth,
        email: Some("owner@example.com".to_string()),
        access_token: Some("access-token".to_string()),
        refresh_token: Some("refresh-token".to_string()),
        id_token: None,
        token_type: Some("Bearer".to_string()),
        api_key: None,
        extra_headers: None,
        scopes: vec!["openid".to_string(), "profile".to_string()],
        profile: Some(json!({"plan":"pro"})),
        raw: Some(json!({"source":"mock"})),
        subscription_level: Some("pro".to_string()),
        entitlement_status: None,
        quota_percent: Some(12.5),
        quota: Some(AccountQuota {
            success: true,
            credential_message: Some("ok".to_string()),
            tiers: vec![
                tokenswitch_client::domain::accounts::store::AccountQuotaTier {
                    name: "codex".to_string(),
                    label: None,
                    utilization: Some(0.125),
                    used: Some(125.0),
                    limit: Some(1000.0),
                    unit: Some("requests".to_string()),
                    resets_at: Some(123456),
                    ..Default::default()
                },
            ],
            extra_usage: None,
        }),
        quota_refreshed_at: Some(1000),
        quota_next_refresh_at: Some(2000),
        expires_at: Some(3000),
        rate_limited_until: None,
        last_refresh_error: None,
    });

    assert_eq!(account.provider_type, ProviderType::CodexOAuth);
    assert_eq!(account.refresh_token.as_deref(), Some("refresh-token"));
    assert_eq!(account.subscription_level.as_deref(), Some("pro"));
    assert_eq!(account.quota_percent, Some(12.5));
    assert_eq!(account.quota.unwrap().tiers[0].name, "codex");
}

#[test]
fn mock_codex_refresh_lock_allows_one_refresh_per_account() {
    #[derive(Default)]
    struct RefreshLocks(std::sync::Mutex<std::collections::HashSet<String>>);

    impl RefreshLocks {
        fn try_lock(&self, account_id: &str) -> bool {
            self.0.lock().unwrap().insert(account_id.to_string())
        }

        fn unlock(&self, account_id: &str) {
            self.0.lock().unwrap().remove(account_id);
        }
    }

    let locks = RefreshLocks::default();
    assert!(locks.try_lock("acct-codex"));
    assert!(!locks.try_lock("acct-codex"));
    assert!(locks.try_lock("acct-other"));
    locks.unlock("acct-codex");
    assert!(locks.try_lock("acct-codex"));

    let capability =
        tokenswitch_client::domain::accounts::managers::capability_for(ProviderType::CodexOAuth);
    assert_eq!(
        capability.support,
        tokenswitch_client::domain::accounts::managers::AccountManagerSupport::ManualTokenStore
    );
    assert!(capability.supports_refresh);
}

#[tokio::test]
async fn router_heartbeat_probes_router_before_marking_online() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/v1/shares/pending-edits",
            post(
                |State(seen): State<Arc<AtomicUsize>>, axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(body["installationId"].as_str(), Some("inst-heartbeat"));
                    assert_eq!(body["shareIds"].as_array().map(Vec::len), Some(0));
                    seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({"edits": []}))
                },
            ),
        )
        .with_state(seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-heartbeat".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/router/heartbeat",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();

    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["registered"].as_bool(), Some(true));
    assert!(body["lastError"].is_null());
    assert!(body["lastHeartbeatMs"].as_u64().is_some());
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    assert!(state
        .config_snapshot()
        .await
        .client
        .last_heartbeat_ms
        .is_some());
}

#[tokio::test]
async fn router_heartbeat_records_probe_failure_without_marking_online() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let router = Router::new().route(
        "/v1/shares/pending-edits",
        post(|| async { (StatusCode::SERVICE_UNAVAILABLE, "router down") }),
    );
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-heartbeat".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();
    state
        .mutate_shares_immediate(|shares| {
            shares.router_registered = true;
            shares.last_router_error = None;
        })
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/router/heartbeat",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = json_body(response).await;
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("router heartbeat probe failed"));

    let status = app
        .oneshot(json_request(
            Method::GET,
            "/api/router/status",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let body = json_body(status).await;
    assert_eq!(body["registered"].as_bool(), Some(false));
    assert!(body["lastError"]
        .as_str()
        .unwrap()
        .contains("router pending share edits failed"));
    assert!(body["lastHeartbeatMs"].is_null());
}

#[tokio::test]
async fn client_tunnel_status_queries_remote_tunnel_when_registered() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let router =
        Router::new()
            .route(
                "/v1/installations/client-tunnel",
                get(
                    |State(seen): State<Arc<AtomicUsize>>,
                     axum::extract::Query(query): axum::extract::Query<
                        BTreeMap<String, String>,
                    >| async move {
                        assert_eq!(
                            query.get("installationId").map(String::as_str),
                            Some("inst-tunnel")
                        );
                        assert!(query.contains_key("timestampMs"));
                        assert!(query.contains_key("nonce"));
                        assert!(query.contains_key("signature"));
                        seen.fetch_add(1, Ordering::SeqCst);
                        axum::Json(json!({
                            "tunnel": {
                                "ownerEmail": "owner@example.com",
                                "subdomain": "ownerabcde",
                                "enabled": true,
                                "tunnelUrl": "https://ownerabcde.example.test"
                            }
                        }))
                    },
                ),
            )
            .with_state(seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-tunnel".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/router/client-tunnel",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();

    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["remoteTunnel"]["enabled"].as_bool(), Some(true));
    assert_eq!(
        body["remoteTunnel"]["tunnelUrl"].as_str(),
        Some("https://ownerabcde.example.test")
    );
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn stop_client_tunnel_releases_remote_tunnel_without_blocking_local_stop() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let seen = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/v1/installations/client-tunnel",
            patch(
                |State(seen): State<Arc<AtomicUsize>>, axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(body["installationId"].as_str(), Some("inst-tunnel"));
                    assert_eq!(body["tunnel"]["ownerEmail"].as_str(), Some("owner@example.com"));
                    assert_eq!(body["tunnel"]["subdomain"].as_str(), Some("ownerabcde"));
                    assert_eq!(body["tunnel"]["enabled"].as_bool(), Some(false));
                    seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "tunnel": {
                            "ownerEmail": "owner@example.com",
                            "subdomain": "ownerabcde",
                            "enabled": false
                        }
                    }))
                },
            ),
        )
        .with_state(seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-tunnel".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    config.client.tunnel_status = Some("connected".to_string());
    state.replace_config(config).await.unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/router/client-tunnel/stop",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();

    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["tunnelStatus"].as_str(), Some("stopped"));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn automatic_router_reconcile_upserts_installation_shares_without_delete_all() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let batch_seen = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/v1/shares/batch-sync",
            post(
                |State(batch_seen): State<Arc<AtomicUsize>>,
                 axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(body["installationId"].as_str(), Some("inst-runtime"));
                    assert_eq!(body["ops"].as_array().map(Vec::len), Some(1));
                    assert_eq!(body["ops"][0]["kind"].as_str(), Some("upsert"));
                    assert_eq!(
                        body["ops"][0]["share"]["shareId"].as_str(),
                        Some("share-runtime")
                    );
                    assert_eq!(
                        body["ops"][0]["share"]["subdomain"].as_str(),
                        Some("runtime-sub--client-runtime")
                    );
                    batch_seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({"ok": true}))
                },
            ),
        )
        .with_state(batch_seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-runtime".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    config.client.tunnel_subdomain = Some("client-runtime".to_string());
    state.replace_config(config).await.unwrap();
    let mut share = test_share_input("share-runtime", "provider-runtime", ProviderType::Codex);
    share.tunnel_subdomain = Some("runtime-sub".to_string());
    state
        .mutate_shares_immediate(|store| {
            let _ = store.upsert(share);
        })
        .await
        .unwrap();

    let reconciled = tokenswitch_client::state::reconcile_all_shares_to_router(state)
        .await
        .unwrap();
    assert_eq!(reconciled, 1);
    assert_eq!(batch_seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn router_log_retry_syncs_canonical_uuid_request_ids() {
    const ROUTER_REQUEST_ID: &str = "550e8400-e29b-41d4-a716-446655440000";

    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let batch_seen = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/v1/share-request-logs/batch-sync",
            post(
                |State(batch_seen): State<Arc<AtomicUsize>>,
                 axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(body["installationId"], "inst-request-logs");
                    assert_eq!(body["logs"].as_array().map(Vec::len), Some(1));
                    assert_eq!(body["logs"][0]["requestId"], ROUTER_REQUEST_ID);
                    assert_eq!(body["logs"][0]["shareId"], "share-request-logs");
                    batch_seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "ok": true,
                        "acks": [{
                            "requestId": body["logs"][0]["requestId"],
                            "usageRevision": body["logs"][0]["usageRevision"],
                        }]
                    }))
                },
            ),
        )
        .with_state(batch_seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-request-logs".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();
    state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-request-logs",
                    "provider-request-logs",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let mut log = UsageLog::new(
        AppKind::Codex,
        "provider-request-logs".to_string(),
        "Provider Request Logs".to_string(),
        ProviderType::Codex,
        200,
        25,
        UsageModelMetadata {
            model: Some("gpt-5.5".to_string()),
            ..Default::default()
        },
        TokenUsage::default(),
    );
    log.apply_context(UsageLogContext {
        request_id: Some(ROUTER_REQUEST_ID.to_string()),
        share_id: Some("share-request-logs".to_string()),
        data_source: Some("router_share".to_string()),
        ..Default::default()
    });
    state.push_usage_log(log).await.unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/usage/router-sync/retry",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = json_body(response).await;
    assert_eq!(response["attempted"], 1);
    assert_eq!(response["synced"], 1);
    assert_eq!(response["failed"], 0);
    assert_eq!(batch_seen.load(Ordering::SeqCst), 1);

    let usage = state.usage_snapshot().await;
    let synced = usage
        .logs
        .iter()
        .find(|log| log.request_id == ROUTER_REQUEST_ID)
        .unwrap();
    assert!(synced.router_last_synced_at_ms.is_some());
    assert_eq!(synced.router_sync_attempt_count, 1);
}

#[tokio::test]
async fn provider_share_settings_are_saved_atomically() {
    let claim_count = Arc::new(AtomicUsize::new(0));
    let claim_started = Arc::new(tokio::sync::Notify::new());
    let claim_release = Arc::new(tokio::sync::Notify::new());
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let route_claim_count = claim_count.clone();
    let route_claim_started = claim_started.clone();
    let route_claim_release = claim_release.clone();
    let router = Router::new()
        .route(
            "/v1/shares/claim-subdomain",
            post(move || {
                let claim_count = route_claim_count.clone();
                let claim_started = route_claim_started.clone();
                let claim_release = route_claim_release.clone();
                async move {
                    if claim_count.fetch_add(1, Ordering::SeqCst) == 1 {
                        claim_started.notify_one();
                        claim_release.notified().await;
                    }
                    StatusCode::OK
                }
            }),
        )
        .route("/v1/shares/batch-sync", post(|| async { StatusCode::OK }))
        .route(
            "/v1/shares/runtime-refresh",
            post(|| async { StatusCode::OK }),
        );
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-provider-save".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let mut input = test_share_input("share-provider-save", "provider-save", ProviderType::Codex);
    input.tunnel_subdomain = Some("before-save".to_string());
    input.enabled = Some(false);
    input.status = Some("paused".to_string());
    let current = state
        .mutate_shares_immediate(|store| store.upsert(input).unwrap())
        .await
        .unwrap();
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_share",
            json!({
                "params": {
                    "shareId": "share-provider-save",
                    "expectedConfigRevision": current.config_revision,
                    "ownerEmail": "forged@example.com",
                    "subdomain": "after-save",
                    "description": "Provider-scoped share",
                    "freeAccess": false,
                    "tokenLimit": 123,
                    "parallelLimit": 4,
                    "expiresAt": "2030-01-01T00:00:00Z",
                    "userGrants": {
                        "friend@example.com": {
                            "email": "friend@example.com",
                            "role": "shareto",
                            "active": true,
                            "policy": {
                                "parallelLimit": 4,
                                "tokenLimit": 123,
                                "tokenPeriod": "lifetime"
                            }
                        }
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    let status = response.status();
    let saved = json_body(response).await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    assert_eq!(saved["ownerEmail"].as_str(), Some("owner@example.com"));
    assert_eq!(saved["tunnelSubdomain"].as_str(), Some("after-save"));
    assert_eq!(saved["description"].as_str(), Some("Provider-scoped share"));
    assert_eq!(saved["grantCapabilityPolicy"], true);
    assert!(saved.get("grantCapabilities").is_none());
    assert_eq!(
        saved["userGrants"]["friend@example.com"]["policy"]["allowedOperations"],
        json!([])
    );
    assert!(saved.get("forSale").is_none());
    assert_eq!(saved["freeAccess"].as_bool(), Some(false));
    assert_eq!(saved["tokenLimit"].as_u64(), Some(123));
    assert_eq!(saved["parallelLimit"].as_u64(), Some(4));
    assert!(saved.get("officialPricePercent").is_none());
    assert_eq!(saved["expiresAt"].as_i64(), Some(1_893_456_000_000));
    assert_eq!(
        saved["userGrants"]["friend@example.com"]["email"].as_str(),
        Some("friend@example.com")
    );
    assert!(saved.get("acl").is_none());
    assert_eq!(saved["bindings"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        saved["bindings"][0]["providerId"].as_str(),
        Some("provider-save")
    );
    let stored = state
        .mutate_shares(|store| store.get("share-provider-save").cloned())
        .await
        .unwrap();
    assert_eq!(stored.router_synced_revision, stored.config_revision);
    assert!(stored.router_last_sync_error.is_none());

    let saved_revision = saved["configRevision"].as_u64().unwrap();
    let retired = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_share",
            json!({
                "params": {
                    "shareId": "share-provider-save",
                    "expectedConfigRevision": saved_revision,
                    "subdomain": "after-save",
                    "description": "must not persist",
                    "freeAccess": false,
                    "runtimeSnapshot": {
                        "nested": [{"marketEmail": "retired@example.com"}]
                    },
                    "tokenLimit": 123,
                    "parallelLimit": 4,
                    "expiresAt": "2030-01-01T00:00:00Z",
                    "userGrants": {
                        "friend@example.com": {
                            "email": "friend@example.com",
                            "role": "shareto",
                            "active": true,
                            "policy": {
                                "parallelLimit": 4,
                                "tokenLimit": 123,
                                "tokenPeriod": "lifetime"
                            }
                        }
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    let retired_status = retired.status();
    let retired_body = json_body(retired).await;
    assert_eq!(retired_status, StatusCode::BAD_REQUEST);
    assert!(retired_body["error"].as_str().is_some_and(|message| {
        message.contains("retired Share field")
            && message.contains("runtimeSnapshot.nested[0].marketEmail")
    }));
    let unchanged = state
        .mutate_shares(|store| store.get("share-provider-save").cloned())
        .await
        .unwrap();
    assert_eq!(unchanged.config_revision, saved_revision);
    assert_eq!(
        unchanged.description.as_deref(),
        Some("Provider-scoped share")
    );

    let invoke_import = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/import_shares",
            json!({
                "shares": [{
                    "runtimeSnapshot": {
                        "nested": [{"marketEmail": "retired@example.com"}]
                    }
                }]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    let invoke_import_status = invoke_import.status();
    let invoke_import_body = json_body(invoke_import).await;
    assert_eq!(invoke_import_status, StatusCode::BAD_REQUEST);
    assert!(invoke_import_body["error"].as_str().is_some_and(|message| {
        message.contains("retired Share field")
            && message.contains("[0].runtimeSnapshot.nested[0].marketEmail")
    }));

    let pending_app = app.clone();
    let pending_token = token.clone();
    let pending_save = tokio::spawn(async move {
        pending_app
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/save_provider_share",
                json!({
                    "params": {
                        "shareId": "share-provider-save",
                        "expectedConfigRevision": saved_revision,
                        "subdomain": "stale-save",
                        "description": "stale editor",
                        "freeAccess": false,
                        "tokenLimit": -1,
                        "parallelLimit": -1,
                        "expiresAt": "2031-01-01T00:00:00Z",
                        "userGrants": {
                            "friend@example.com": {
                                "email": "friend@example.com",
                                "role": "shareto",
                                "active": true,
                                "policy": {"tokenPeriod": "lifetime"}
                            }
                        }
                    }
                }),
                Some(&pending_token),
            ))
            .await
            .unwrap()
    });
    claim_started.notified().await;
    state
        .try_mutate_shares_immediate(|store| {
            store.apply_settings_patch(
                "share-provider-save",
                tokenswitch_client::domain::sharing::router_contract::ShareSettingsPatch {
                    description: Some(Some("concurrent editor wins".to_string())),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap()
        .unwrap();
    claim_release.notify_one();

    let stale = pending_save.await.unwrap();
    let stale_status = stale.status();
    let stale_body = json_body(stale).await;
    assert_eq!(
        stale_status,
        StatusCode::CONFLICT,
        "response body: {stale_body}"
    );
    assert_eq!(stale_body["code"], "tokenswitch_share_revision_conflict");
    let stored = state
        .mutate_shares(|store| store.get("share-provider-save").cloned())
        .await
        .unwrap();
    assert_eq!(
        stored.description.as_deref(),
        Some("concurrent editor wins")
    );
    assert_eq!(stored.tunnel_subdomain.as_deref(), Some("after-save"));
    assert_eq!(stored.router_synced_revision, stored.config_revision);
    assert!(stored.router_last_sync_error.is_none());
}

#[tokio::test]
async fn share_subdomain_update_compensates_a_claim_lost_to_a_concurrent_edit() {
    let claim_started = Arc::new(tokio::sync::Notify::new());
    let claim_release = Arc::new(tokio::sync::Notify::new());
    let batch_sync_count = Arc::new(AtomicUsize::new(0));
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let route_claim_started = claim_started.clone();
    let route_claim_release = claim_release.clone();
    let route_batch_sync_count = batch_sync_count.clone();
    let router = Router::new()
        .route(
            "/v1/shares/claim-subdomain",
            post(move || {
                let claim_started = route_claim_started.clone();
                let claim_release = route_claim_release.clone();
                async move {
                    claim_started.notify_one();
                    claim_release.notified().await;
                    StatusCode::OK
                }
            }),
        )
        .route(
            "/v1/shares/batch-sync",
            post(move || {
                let batch_sync_count = route_batch_sync_count.clone();
                async move {
                    batch_sync_count.fetch_add(1, Ordering::SeqCst);
                    StatusCode::OK
                }
            }),
        );
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-subdomain-cas".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let mut input = test_share_input(
        "share-subdomain-cas",
        "provider-subdomain-cas",
        ProviderType::Codex,
    );
    input.tunnel_subdomain = Some("before-subdomain-cas".to_string());
    input.enabled = Some(false);
    input.status = Some("paused".to_string());
    let current = state
        .mutate_shares_immediate(|store| store.upsert(input).unwrap())
        .await
        .unwrap();

    let pending_app = app.clone();
    let pending_token = token.clone();
    let pending_update = tokio::spawn(async move {
        pending_app
            .oneshot(json_request(
                Method::POST,
                "/api/shares/share-subdomain-cas/subdomain",
                json!({
                    "subdomain": "claimed-but-stale",
                    "expectedConfigRevision": current.config_revision
                }),
                Some(&pending_token),
            ))
            .await
            .unwrap()
    });
    claim_started.notified().await;
    state
        .try_mutate_shares_immediate(|store| {
            store.apply_settings_patch(
                "share-subdomain-cas",
                tokenswitch_client::domain::sharing::router_contract::ShareSettingsPatch {
                    description: Some(Some("concurrent edit wins".to_string())),
                    ..Default::default()
                },
            )
        })
        .await
        .unwrap()
        .unwrap();
    claim_release.notify_one();

    let response = pending_update.await.unwrap();
    let status = response.status();
    let body = json_body(response).await;
    assert_eq!(status, StatusCode::CONFLICT, "response body: {body}");
    assert_eq!(body["code"], "tokenswitch_share_revision_conflict");
    let stored = state
        .mutate_shares(|store| store.get("share-subdomain-cas").cloned())
        .await
        .unwrap();
    assert_eq!(stored.description.as_deref(), Some("concurrent edit wins"));
    assert_eq!(
        stored.tunnel_subdomain.as_deref(),
        Some("before-subdomain-cas")
    );
    assert_eq!(batch_sync_count.load(Ordering::SeqCst), 1);
    assert_eq!(stored.router_synced_revision, stored.config_revision);
    assert!(stored.router_last_sync_error.is_none());
}

#[tokio::test]
async fn web_runtime_context_reports_setup_and_authenticated_admin() {
    let app = app_router(test_state());

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/context")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["mode"].as_str(), Some("client-login"));
    assert_eq!(body["status"].as_str(), Some("setup-required"));
    assert_eq!(body["uiAutomation"]["allowed"].as_bool(), Some(false));

    let token = setup_and_login(&app).await;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/context")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["mode"].as_str(), Some("client-login"));
    assert_eq!(body["status"].as_str(), Some("auth-required"));

    let response = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/context",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["mode"].as_str(), Some("local-admin"));
    assert_eq!(body["status"].as_str(), Some("authenticated"));
    assert_eq!(body["apps"].as_array().unwrap().len(), 3);
    assert!(body["commands"].as_array().unwrap().len() > 10);
    assert_eq!(body["runtime"]["enableWebTerminal"].as_bool(), Some(true));
}

#[tokio::test]
async fn web_terminal_routes_can_be_disabled_explicitly() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.enable_web_terminal = false;
    state.replace_config(config).await.unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/terminal/stream")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["code"].as_str(), Some("tokenswitch_feature_disabled"));

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/terminal/session/end",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn web_terminal_uses_authenticated_http_stream_and_controls() {
    let app = app_router(test_state());
    let token = setup_and_login(&app).await;

    let anonymous = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/terminal/stream")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    let before_attach = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/terminal/input",
            json!({ "d": "Cg==" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(before_attach.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(before_attach).await["code"].as_str(),
        Some("terminal_not_active")
    );

    let stream = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/terminal/stream")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stream.status(), StatusCode::OK);
    assert!(stream
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream")));

    let input = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/terminal/input",
            json!({ "d": "cHJpbnRmICd0ZXJtaW5hbC10cmFuc3BvcnQnCg==" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(input.status(), StatusCode::OK);

    let resize = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/terminal/resize",
            json!({ "c": 120, "r": 40 }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(resize.status(), StatusCode::OK);

    drop(stream);
    let ended = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/terminal/session/end",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(ended.status(), StatusCode::OK);
}

#[tokio::test]
async fn web_runtime_context_treats_invalid_token_as_auth_required() {
    let app = app_router(test_state());
    let _token = setup_and_login(&app).await;

    let response = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/context",
            Value::Null,
            Some("invalid-token"),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["mode"].as_str(), Some("client-login"));
    assert_eq!(body["status"].as_str(), Some("auth-required"));
}

#[tokio::test]
async fn web_invoke_complete_server_setup_works_without_session_before_setup() {
    let app = app_router(test_state());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/complete_server_setup",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/complete_server_setup",
            json!({
                "password": "password456",
                "ownerEmail": "other@example.com",
                "routerUrl": "http://127.0.0.1:10",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn setup_bootstrap_issues_session_token_without_prior_login() {
    let app = app_router(test_state());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup/bootstrap",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    let body = json_body(response).await;
    assert_eq!(body["ok"].as_bool(), Some(true));
    assert!(body["sessionToken"]
        .as_str()
        .is_some_and(|value| !value.is_empty()));
}

#[tokio::test]
async fn offline_setup_exposes_waiting_notification_without_persisting_plaintext_password() {
    let state = test_state();
    let config_dir = state.config_dir.clone();
    let app = app_router(state.clone());

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "setup-secret-9",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["ok"], true);
    assert_eq!(body["clientTunnelClaimStatus"], "skipped");
    assert_eq!(
        body["setupCompletionNotificationStatus"],
        "waiting_for_claim"
    );
    assert!(body["warnings"]
        .as_array()
        .is_some_and(|warnings| warnings.iter().any(|warning| warning
            .as_str()
            .is_some_and(|warning| warning.contains("authoritative Router client claim")))));

    let persisted = std::fs::read_to_string(config_dir.join("server.json")).unwrap();
    assert!(!persisted.contains("setup-secret-9"));
    let persisted: Value = serde_json::from_str(&persisted).unwrap();
    let notification = &persisted["setupCompletionNotification"];
    assert_eq!(notification["status"], "waiting_for_claim");
    assert_eq!(notification["passwordHint"], "s******9");
    let setup_id = notification["setupId"].as_str().unwrap();
    assert_eq!(setup_id.len(), 36);
    assert_eq!(setup_id.as_bytes()[14], b'4');
    assert!(matches!(setup_id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    assert_eq!(notification["attemptCount"], 0);
    assert!(notification["lastAttemptAtMs"].is_null());
    assert!(notification["nextAttemptAtMs"].is_null());
    assert!(state
        .config_snapshot()
        .await
        .verify_password("setup-secret-9"));
}

#[tokio::test]
async fn setup_completed_delivery_is_deferred_after_authoritative_setup() {
    async fn available() -> Json<Value> {
        Json(json!({"available": true}))
    }
    async fn register() -> Json<Value> {
        Json(json!({
            "installationId": "installation-setup-test",
            "controlSecret": "control-secret"
        }))
    }
    async fn bind_owner() -> Json<Value> {
        Json(json!({
            "ok": true,
            "ownerEmail": "owner@example.com",
            "ownerVerified": true,
            "alreadyBound": false
        }))
    }
    async fn owner() -> Json<Value> {
        Json(json!({
            "ok": true,
            "ownerEmail": "owner@example.com",
            "ownerVerified": true
        }))
    }
    async fn claimed() -> Json<Value> {
        Json(json!({"ok": true}))
    }
    async fn setup_completed(
        State(requests): State<Arc<AtomicUsize>>,
        axum::Json(request): axum::Json<Value>,
    ) -> (StatusCode, Json<Value>) {
        requests.fetch_add(1, Ordering::SeqCst);
        assert_eq!(request["setup"]["protocolVersion"], 1);
        assert_eq!(request["setup"]["passwordHint"], "s******9");
        assert!(request["setup"].get("passwordLength").is_none());
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"message": "mail queue temporarily unavailable"})),
        )
    }

    let requests = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route("/v1/client-tunnel/subdomain-availability", get(available))
        .route("/v1/installations/register", post(register))
        .route("/v1/installations/bind-owner-email", post(bind_owner))
        .route("/v1/installations/owner-email", get(owner))
        .route("/v1/installations/client-tunnel/claim", post(claimed))
        .route("/v1/installations/setup-completed", post(setup_completed))
        .with_state(requests.clone());
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let router_server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let state = test_state();
    let app = app_router(state.clone());

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "setup-secret-9",
                "ownerEmail": "owner@example.com",
                "routerUrl": format!("http://{router_addr}"),
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": false }
            }),
            None,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["clientTunnelClaimStatus"], "claimed");
    assert_eq!(
        body["setupCompletionNotificationStatus"],
        "waiting_for_claim"
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0);
    let config = state.config_snapshot().await;
    assert!(config.is_initialized());
    assert!(config.verify_password("setup-secret-9"));
    assert_eq!(
        config.client.tunnel_status.as_deref(),
        Some("claimed_remote")
    );
    let notification = config.setup_completion_notification.unwrap();
    assert_eq!(notification.status.as_str(), "waiting_for_claim");
    assert_eq!(notification.attempt_count, 0);
    assert!(notification.last_error.is_none());
    assert!(notification.last_attempt_at_ms.is_none());
    assert_eq!(notification.password_hint.as_deref(), Some("s******9"));
    router_server.abort();
}

#[tokio::test]
async fn setup_validate_is_dry_run_without_persisting_config() {
    let state = test_state();
    let app = app_router(state.clone());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup/validate",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["dryRun"].as_bool(), Some(true));
    assert!(body["setupCompletionNotificationStatus"].is_null());
    assert!(state
        .config_snapshot()
        .await
        .setup_completion_notification
        .is_none());

    let status = json_body(
        app.oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/setup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(status["needsSetup"].as_bool(), Some(true));
}

#[tokio::test]
async fn setup_rejects_repeat_initialization_with_code() {
    let app = app_router(test_state());
    let _ = setup_and_login(&app).await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "password456",
                "ownerEmail": "other@example.com",
                "routerUrl": "http://127.0.0.1:10"
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = json_body(response).await;
    assert_eq!(body["code"].as_str(), Some("setup_already_complete"));
}

#[tokio::test]
async fn web_invoke_email_auth_works_without_session_after_setup() {
    let app = app_router(test_state());

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/request_admin_email_login_code",
            json!({ "email": "owner@example.com" }),
            None,
        ))
        .await
        .unwrap();
    assert_ne!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json_body(response).await;
    assert_ne!(
        body["error"].as_str(),
        Some("missing or invalid bearer token")
    );
}

#[tokio::test]
async fn web_invoke_registry_returns_stable_errors() {
    let app = app_router(test_state());
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_build_info",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["processId"].as_u64(), Some(std::process::id() as u64));
    assert_eq!(body["processInstanceId"].as_str().map(str::len), Some(32));

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/apply_claude_plugin_config",
            json!({ "official": true }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/set_window_theme",
            json!({ "theme": "dark" }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = json_body(response).await;
    assert_eq!(body["code"].as_str(), Some("tokenswitch_feature_disabled"));
    assert_eq!(body["type"].as_str(), Some("feature_disabled"));

    for removed_command in ["switch_proxy_provider", "sync_current_providers_live"] {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/web-api/invoke/{removed_command}"),
                json!({}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
        let body = json_body(response).await;
        assert_eq!(
            body["code"].as_str(),
            Some("tokenswitch_web_invoke_unknown")
        );
        assert_eq!(body["type"].as_str(), Some("web_invoke_unknown"));
    }

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/not_a_legacy_command",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    let body = json_body(response).await;
    assert_eq!(
        body["code"].as_str(),
        Some("tokenswitch_web_invoke_unknown")
    );
    assert_eq!(body["type"].as_str(), Some("web_invoke_unknown"));
}

#[tokio::test]
async fn provider_settings_web_invoke_use_seconds_validate_and_persist() {
    let state = test_state();
    let config_dir = state.config_dir.clone();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let request_defaults = json_body(
        app.clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/get_provider_request_defaults",
                json!({}),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(request_defaults["requestTimeoutSeconds"], 300);
    assert_eq!(request_defaults["streamFirstByteTimeoutSeconds"], 120);
    assert_eq!(request_defaults["streamIdleTimeoutSeconds"], 300);
    assert!(request_defaults.get("timeoutMs").is_none());

    let health_defaults = json_body(
        app.clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/get_provider_health_check_config",
                json!({}),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(health_defaults["timeoutSeconds"], 45);
    assert_eq!(health_defaults["degradedThresholdSeconds"], 6);
    assert_eq!(health_defaults["testModels"]["codex"], "gpt-5.6-luna@low");
    assert!(health_defaults.get("degradedThresholdMs").is_none());

    let saved_request = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_request_defaults",
            json!({
                "defaults": {
                    "requestTimeoutSeconds": 90,
                    "streamFirstByteTimeoutSeconds": 30,
                    "streamIdleTimeoutSeconds": 75
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(saved_request.status(), StatusCode::OK);

    let saved_health = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_health_check_config",
            json!({
                "config": {
                    "timeoutSeconds": 20,
                    "maxRetries": 1,
                    "degradedThresholdSeconds": 4,
                    "testModels": {
                        "claude": "claude-test",
                        "codex": "gpt-5.6-luna@low",
                        "gemini": "gemini-test"
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(saved_health.status(), StatusCode::OK);

    let persisted: Value =
        serde_json::from_str(&std::fs::read_to_string(config_dir.join("server.json")).unwrap())
            .unwrap();
    assert_eq!(
        persisted["providerRequestDefaults"]["requestTimeoutSeconds"],
        90
    );
    assert_eq!(
        persisted["providerRequestDefaults"]["streamFirstByteTimeoutSeconds"],
        30
    );
    assert_eq!(
        persisted["providerHealthCheck"]["degradedThresholdSeconds"],
        4
    );
    assert_eq!(
        persisted["providerHealthCheck"]["testModels"]["codex"],
        "gpt-5.6-luna@low"
    );

    let invalid_request = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_request_defaults",
            json!({
                "defaults": {
                    "requestTimeoutSeconds": 0,
                    "streamFirstByteTimeoutSeconds": 30,
                    "streamIdleTimeoutSeconds": 75
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(invalid_request.status(), StatusCode::BAD_REQUEST);

    let invalid_health = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_health_check_config",
            json!({
                "config": {
                    "timeoutSeconds": 20,
                    "maxRetries": 1,
                    "degradedThresholdSeconds": 31,
                    "testModels": {
                        "claude": "claude-test",
                        "codex": "gpt-5.6-luna@low",
                        "gemini": "gemini-test"
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(invalid_health.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn web_usage_requests_uses_stable_filters_and_cursor_pagination() {
    let start_ms = tokenswitch_client::infra::time::now_ms().saturating_sub(10_000);
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let make_log = |request_id: &str, started_at_ms: u128| {
        let mut log = UsageLog::new(
            AppKind::Codex,
            "provider-1".to_string(),
            "Provider One".to_string(),
            ProviderType::Codex,
            200,
            321,
            UsageModelMetadata {
                model: Some("request-alias".to_string()),
                requested_model: Some("request-alias".to_string()),
                actual_model: Some("gpt-5.5".to_string()),
                actual_model_source: Some("response".to_string()),
            },
            TokenUsage {
                cache_creation_details: None,
                raw_input_tokens: Some(16),
                input_tokens: Some(11),
                output_tokens: Some(7),
                cache_read_tokens: Some(3),
                cache_creation_tokens: Some(2),
                total_tokens: Some(23),
                credit_usage: None,
            },
        );
        log.request_agent = Some("codex-cli".to_string());
        log.first_token_ms = Some(42);
        log.reported_model = Some("gpt-5.5-2026-09-01".to_string());
        log.reported_model_source = Some("sse.response.model".to_string());
        log.reported_model_mismatch = Some(false);
        log.reported_model_conflict = Some(true);
        log.apply_context(UsageLogContext {
            request_id: Some(request_id.to_string()),
            share_id: Some("share-1".to_string()),
            share_name: Some("Share One".to_string()),
            user_email: Some("reader@example.com".to_string()),
            data_source: Some("router_share".to_string()),
            started_at_ms: Some(started_at_ms),
            completed_at_ms: Some(started_at_ms.saturating_add(321)),
            end_to_end_duration_ms: Some(321),
            ..Default::default()
        });
        log
    };

    let old = make_log("req-old", start_ms);
    let new = make_log("req-new", start_ms.saturating_add(1_000));
    let mut wrong_share = make_log("req-wrong-share", start_ms.saturating_add(100));
    wrong_share.share_id = Some("share-2".to_string());
    let mut wrong_app = make_log("req-wrong-app", start_ms.saturating_add(200));
    wrong_app.app = AppKind::Claude;
    let mut wrong_bundle = make_log("req-wrong-bundle", start_ms.saturating_add(300));
    wrong_bundle.bundle_id = "provider-2".to_string();
    let mut wrong_model = make_log("req-wrong-model", start_ms.saturating_add(400));
    wrong_model.actual_model = Some("gpt-other".to_string());
    let mut wrong_outcome = make_log("req-wrong-outcome", start_ms.saturating_add(500));
    wrong_outcome.status_code = 429;
    wrong_outcome.outcome = UsageOutcome::RateLimited;
    let too_early = make_log("req-too-early", start_ms.saturating_sub(1));
    let at_exclusive_end = make_log("req-at-end", start_ms.saturating_add(2_000));

    for log in [
        too_early,
        at_exclusive_end,
        new,
        wrong_share,
        wrong_app,
        wrong_bundle,
        wrong_model,
        wrong_outcome,
        old,
    ] {
        state.push_usage_log(log).await.unwrap();
    }

    let query = format!(
        "/web-api/usage/requests?fromMs={start_ms}&toMs={}&app=codex&bundleId=provider-1&shareId=share-1&actualModel=gpt-5.5&outcome=success&limit=1",
        start_ms.saturating_add(2_000)
    );
    let first_page = app
        .clone()
        .oneshot(json_request(Method::GET, &query, json!({}), Some(&token)))
        .await
        .unwrap();
    let first_page_status = first_page.status();
    if first_page_status != StatusCode::OK {
        panic!(
            "unexpected Usage response {first_page_status}: {}",
            body_text(first_page).await
        );
    }
    let first_page = json_body(first_page).await;
    assert_eq!(first_page["meta"]["total"], 2);
    assert_eq!(first_page["meta"]["nextCursor"], "req-new");
    assert_eq!(first_page["data"].as_array().map(Vec::len), Some(1));
    let newest = &first_page["data"][0];
    assert_eq!(newest["requestId"], "req-new");
    assert_eq!(newest["app"], "codex");
    assert_eq!(newest["bundleId"], "provider-1");
    assert_eq!(newest["providerName"], "Provider One");
    assert_eq!(newest["endToEndDurationMs"], 321);
    assert_eq!(newest["firstTokenMs"], 42);
    assert_eq!(
        newest["startedAtMs"].as_u64(),
        Some(
            u64::try_from(start_ms.saturating_add(1_000)).expect("test timestamp must fit in u64"),
        )
    );
    assert_eq!(newest["inputTokens"], 11);
    assert_eq!(newest["rawInputTokens"], 16);
    assert_eq!(newest["totalTokens"], 23);
    assert_eq!(newest["shareId"], "share-1");
    assert_eq!(newest["userEmail"], "reader@example.com");
    assert_eq!(newest["reportedModel"], "gpt-5.5-2026-09-01");
    assert_eq!(newest["reportedModelSource"], "sse.response.model");
    assert_eq!(newest["reportedModelMismatch"], false);
    assert_eq!(newest["reportedModelConflict"], true);

    let detail = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/usage/requests/req-new",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(detail.status(), StatusCode::OK);
    let detail = json_body(detail).await;
    assert_eq!(detail["data"]["reportedModel"], "gpt-5.5-2026-09-01");
    assert_eq!(detail["data"]["reportedModelSource"], "sse.response.model");
    assert_eq!(detail["data"]["reportedModelMismatch"], false);
    assert_eq!(detail["data"]["reportedModelConflict"], true);

    let second_page = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            &format!("{query}&cursor=req-new"),
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(second_page.status(), StatusCode::OK);
    let second_page = json_body(second_page).await;
    assert_eq!(second_page["meta"]["total"], 2);
    assert_eq!(second_page["data"][0]["requestId"], "req-old");

    let invalid_cursor = app
        .oneshot(json_request(
            Method::GET,
            &format!("{query}&cursor=req-missing"),
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(invalid_cursor.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn web_usage_rest_contract_requires_session_and_valid_ranges() {
    let state = test_state();
    let app = app_router(state);
    for path in [
        "/web-api/usage/overview",
        "/web-api/usage/trends",
        "/web-api/usage/facets",
        "/web-api/usage/provider-bundles",
        "/web-api/usage/models",
        "/web-api/usage/shares",
        "/web-api/usage/requests",
        "/web-api/usage/requests/missing",
    ] {
        let response = app
            .clone()
            .oneshot(json_request(Method::GET, path, json!({}), None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }

    let token = setup_and_login(&app).await;
    for path in [
        "/web-api/usage/overview?fromMs=100&toMs=100",
        "/web-api/usage/overview?fromMs=0&toMs=2764800001",
        "/web-api/usage/trends?fromMs=100&toMs=200&windowMs=59999",
        "/web-api/usage/trends?fromMs=0&toMs=2764800000&windowMs=60000",
    ] {
        let response = app
            .clone()
            .oneshot(json_request(Method::GET, path, json!({}), Some(&token)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
    }

    let missing = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/usage/requests/missing",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_usage_rest_aggregates_bundles_surfaces_models_and_share_users() {
    let start_ms = (tokenswitch_client::infra::time::now_ms() / 60_000)
        .saturating_mul(60_000)
        .saturating_sub(120_000);
    let to_ms = start_ms.saturating_add(2_000);
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let make_log = |app_kind: AppKind,
                    provider_id: &str,
                    request_id: &str,
                    started_at_ms: u128,
                    record_kind: UsageRecordKind,
                    is_health_check: bool| {
        let mut log = UsageLog::new(
            app_kind,
            provider_id.to_string(),
            "Shared Bundle".to_string(),
            ProviderType::OpenRouter,
            200,
            250,
            UsageModelMetadata {
                model: Some("requested-alias".to_string()),
                requested_model: Some("requested-alias".to_string()),
                actual_model: Some("actual-upstream".to_string()),
                actual_model_source: Some("response".to_string()),
            },
            TokenUsage {
                cache_creation_details: None,
                raw_input_tokens: Some(16),
                input_tokens: Some(11),
                output_tokens: Some(7),
                cache_read_tokens: Some(3),
                cache_creation_tokens: Some(2),
                total_tokens: Some(23),
                credit_usage: None,
            },
        );
        log.bundle_id = "bundle-shared".to_string();
        log.family_id = Some("openrouter".to_string());
        log.supported_apps = vec![AppKind::Claude, AppKind::Codex];
        log.apply_context(UsageLogContext {
            request_id: Some(request_id.to_string()),
            record_kind,
            share_id: Some("share-one".to_string()),
            share_name: Some("Share One".to_string()),
            share_slug: Some("share-one-slug".to_string()),
            user_email: Some("Reader@Example.COM".to_string()),
            data_source: Some("router_share".to_string()),
            is_health_check,
            started_at_ms: Some(started_at_ms),
            completed_at_ms: Some(started_at_ms.saturating_add(250)),
            end_to_end_duration_ms: Some(250),
            upstream_duration_ms: Some(200),
            attempt_count: Some(2),
            ..Default::default()
        });
        log
    };

    for log in [
        make_log(
            AppKind::Claude,
            "surface-claude",
            "req-claude",
            start_ms,
            UsageRecordKind::UserInference,
            false,
        ),
        make_log(
            AppKind::Codex,
            "surface-codex",
            "req-codex",
            start_ms.saturating_add(100),
            UsageRecordKind::UserInference,
            false,
        ),
        make_log(
            AppKind::Claude,
            "surface-claude",
            "req-supplemental",
            start_ms.saturating_add(200),
            UsageRecordKind::InternalSupplemental,
            false,
        ),
        make_log(
            AppKind::Claude,
            "surface-claude",
            "req-health",
            start_ms.saturating_add(300),
            UsageRecordKind::HealthProbe,
            true,
        ),
        make_log(
            AppKind::Claude,
            "surface-claude",
            "req-exclusive-end",
            to_ms,
            UsageRecordKind::UserInference,
            false,
        ),
    ] {
        state.push_usage_log(log).await.unwrap();
    }

    let query = format!("fromMs={start_ms}&toMs={to_ms}");
    let get = |path: &str| {
        json_request(
            Method::GET,
            &format!("{path}?{query}"),
            json!({}),
            Some(&token),
        )
    };

    let overview = app
        .clone()
        .oneshot(get("/web-api/usage/overview"))
        .await
        .unwrap();
    let overview_status = overview.status();
    if overview_status != StatusCode::OK {
        panic!(
            "unexpected Usage response {overview_status}: {}",
            body_text(overview).await
        );
    }
    let overview = json_body(overview).await;
    assert_eq!(
        overview["meta"]["fromMs"].as_u64(),
        u64::try_from(start_ms).ok()
    );
    assert_eq!(overview["meta"]["toMs"].as_u64(), u64::try_from(to_ms).ok());
    assert_eq!(overview["data"]["metrics"]["requestCount"], 2);
    assert_eq!(overview["data"]["metrics"]["processedTokens"], 69);
    assert_eq!(overview["data"]["metrics"]["supplementalTokens"], 23);
    assert_eq!(
        overview["data"]["surfaces"].as_array().map(Vec::len),
        Some(2)
    );

    let facets = json_body(
        app.clone()
            .oneshot(get("/web-api/usage/facets"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(facets["data"]["bundles"][0]["bundleId"], "bundle-shared");
    assert_eq!(facets["data"]["bundles"][0]["requestCount"], 2);
    assert_eq!(
        facets["data"]["users"][0]["userEmail"],
        "reader@example.com"
    );
    assert_eq!(facets["data"]["models"].as_array().map(Vec::len), Some(2));

    let bundles = json_body(
        app.clone()
            .oneshot(get("/web-api/usage/provider-bundles"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(bundles["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(bundles["data"][0]["metrics"]["requestCount"], 2);
    assert_eq!(bundles["data"][0]["metrics"]["processedTokens"], 69);
    assert_eq!(
        bundles["data"][0]["surfaces"].as_array().map(Vec::len),
        Some(2)
    );

    let models = json_body(
        app.clone()
            .oneshot(get("/web-api/usage/models"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(models["data"].as_array().map(Vec::len), Some(2));
    assert!(models["data"]
        .as_array()
        .unwrap()
        .iter()
        .all(|model| model["actualModel"] == "actual-upstream"));

    let shares = json_body(
        app.clone()
            .oneshot(get("/web-api/usage/shares"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(shares["data"][0]["shareId"], "share-one");
    assert_eq!(shares["data"][0]["metrics"]["requestCount"], 2);
    assert_eq!(
        shares["data"][0]["users"][0]["userEmail"],
        "reader@example.com"
    );

    let trends = json_body(
        app.clone()
            .oneshot(json_request(
                Method::GET,
                &format!("/web-api/usage/trends?{query}&windowMs=60000"),
                json!({}),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(trends["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(trends["data"][0]["metrics"]["requestCount"], 2);
    assert_eq!(trends["data"][0]["metrics"]["processedTokens"], 69);

    let detail = json_body(
        app.clone()
            .oneshot(json_request(
                Method::GET,
                "/web-api/usage/requests/req-claude",
                json!({}),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(detail["data"]["requestId"], "req-claude");
    assert_eq!(detail["data"]["attemptCount"], 2);
    assert_eq!(detail["data"]["bundleId"], "bundle-shared");

    let health_detail = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/usage/requests/req-health",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(health_detail.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_invoke_get_providers_returns_legacy_record_shape() {
    let state = test_state();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-web".to_string(),
            name: "Codex Web".to_string(),
            settings_config: json!({"env": {"OPENAI_API_KEY": "sk-test"}}),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_providers",
            json!({"app": "codex"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["codex-web"]["name"].as_str(), Some("Codex Web"));
    assert_eq!(
        body["codex-web"]["settingsConfig"]["env"]["OPENAI_API_KEY"].as_str(),
        Some("__TOKENSWITCH_SECRET_KEEP__")
    );
    assert!(!serde_json::to_string(&body).unwrap().contains("sk-test"));

    let mut edited = body["codex-web"].clone();
    edited["name"] = json!("Codex Web Renamed");
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/update_provider",
            json!({"app": "codex", "provider": edited, "expectedRevision": 0}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let stored = providers_snapshot(&state).await;
    let stored = stored
        .providers
        .iter()
        .find(|stored| stored.provider.id == "codex-web")
        .unwrap();
    assert_eq!(stored.provider.name, "Codex Web Renamed");
    assert_eq!(
        stored.provider.settings_config["env"]["OPENAI_API_KEY"],
        json!("__TOKENSWITCH_SECRET_KEEP__")
    );
}

#[tokio::test]
async fn provider_registry_and_resource_views_publish_stable_identity() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let registry = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/provider-registry",
            Value::Null,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(registry.status(), StatusCode::OK);
    let registry = json_body(registry).await;
    assert_eq!(
        registry["registry"]["format"],
        "tokenswitch-provider-registry"
    );
    assert_eq!(registry["registry"]["schemaVersion"], 10);
    assert_eq!(
        registry["registry"]["optionSchemas"]
            .as_array()
            .map(Vec::len),
        Some(29)
    );
    assert_eq!(
        registry["registry"]["profiles"].as_array().unwrap().len(),
        93
    );
    assert!(registry["registry"]["families"]
        .as_array()
        .unwrap()
        .iter()
        .all(|family| family["familyId"] != "family.claude_bearer_relay"));
    assert!(registry["registry"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .all(|profile| profile["profileId"] != "claude.bearer_relay"));
    assert_eq!(
        registry["registry"]["customRecipes"],
        json!([{
            "recipeId": "claude.anthropic_bearer_relay",
            "label": "Anthropic Bearer Relay",
            "labelKey": "providerBundle.recipeAnthropicBearerRelay",
            "profileId": "claude.custom_http",
            "compatibilityProviderType": "claude_auth",
            "binding": {
                "upstreamProtocol": "anthropic_messages",
                "authScheme": "bearer"
            },
            "modelPolicy": "passthrough",
            "icon": "anthropic",
            "iconColor": "#D4915D"
        }])
    );
    let profiles = registry["registry"]["profiles"].as_array().unwrap();
    let official = profiles
        .iter()
        .find(|profile| profile["profileId"] == "codex.openai_api_key")
        .unwrap();
    assert_eq!(official["modelPolicy"], "passthrough");
    assert_eq!(
        official["allowedModelPolicies"],
        json!(["single", "passthrough"])
    );
    assert_eq!(official["defaultUpstreamModel"], "gpt-6.2-sol");
    let configurable = profiles
        .iter()
        .find(|profile| profile["profileId"] == "codex.openrouter")
        .unwrap();
    assert_eq!(configurable["modelPolicy"], "single");
    assert_eq!(
        configurable["allowedModelPolicies"],
        json!(["single", "passthrough"])
    );
    assert_eq!(configurable["defaultUpstreamModel"], "gpt-5.4");
    for profile_id in ["codex.trae_raw_chat", "codex.trae_raw_chat_intl"] {
        let profile = profiles
            .iter()
            .find(|profile| profile["profileId"] == profile_id)
            .unwrap();
        assert_eq!(profile["modelPolicy"], "passthrough");
        assert!(profile
            .get("defaultUpstreamModel")
            .is_none_or(Value::is_null));
    }

    let presets = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/provider-presets?app=codex",
            Value::Null,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(presets.status(), StatusCode::OK);
    let presets = json_body(presets).await;
    let presets = presets["presets"].as_array().unwrap();
    assert_eq!(presets.len(), 31);
    assert!(presets
        .iter()
        .all(|preset| preset["profileId"].as_str().is_some()));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.openai_api_key"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.custom_http"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.kimi_code"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.kiro_oauth"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.amazon_q_oauth"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.codebuddy_oauth"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.workbuddy_oauth"));
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.trae_solo"));
    for profile in ["codex.trae_raw_chat", "codex.trae_raw_chat_intl"] {
        assert!(presets.iter().any(|preset| preset["profileId"] == profile));
    }
    assert!(presets
        .iter()
        .any(|preset| preset["profileId"] == "codex.github_copilot"));

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "codex",
                "profileId": "codex.openai_api_key",
                "clientRequestId": "api-contract-create-openai-key",
                "credentialPatches": {
                    "/settingsConfig/apiKey": {
                        "action": "replace",
                        "value": "api-contract-openai-key"
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await;
    assert_eq!(created["stored"]["profileId"], "codex.openai_api_key");
    assert_eq!(created["stored"]["profileSchemaRevision"], 1);
    assert_eq!(created["stored"]["revision"], 1);
    assert_eq!(created["stored"]["identity"]["status"], "bound");

    let resources = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_provider_resources",
            json!({"app": "codex"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(resources.status(), StatusCode::OK);
    let resources = json_body(resources).await;
    assert_eq!(resources[0]["profileId"], "codex.openai_api_key");
    assert_eq!(resources[0]["revision"], 1);
    assert_eq!(resources[0]["runtime"]["driverId"], "http.openai_responses");
    assert_eq!(
        resources[0]["runtime"]["transportPolicy"]["timeoutMs"],
        300_000
    );
    assert!(!serde_json::to_string(&resources[0]["runtime"])
        .unwrap()
        .contains("api-contract-openai-key"));
}

#[tokio::test]
async fn coding_plan_quota_web_invoke_uses_the_exact_provider_contract() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;
    let secret = "api-contract-mimo-key";

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            json!({
                "id": "api-contract-mimo-token-plan",
                "familyId": "family.xiaomi_mimo_token_plan",
                "name": "MiMo Token Plan",
                "modelPolicyScope": "global",
                "modelPolicy": "passthrough",
                "testApp": "codex",
                "testModel": "mimo-v2.5-pro",
                "surfaces": [
                    {
                        "app": "claude",
                        "enabled": true,
                        "profileId": "claude.xiaomi_mimo_token_plan"
                    },
                    {
                        "app": "codex",
                        "enabled": true,
                        "profileId": "codex.xiaomi_mimo_token_plan"
                    }
                ],
                "clientRequestId": "api-contract-create-mimo-token-plan",
                "credentialPatches": {
                    "/settingsConfig/apiKey": {
                        "action": "replace",
                        "value": secret
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(
        created.status(),
        StatusCode::OK,
        "{}",
        body_text(created).await
    );
    let resources = json_body(
        app.clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/get_provider_resources",
                json!({"app": "codex"}),
                Some(&token),
            ))
            .await
            .unwrap(),
    )
    .await;
    let resource = resources
        .as_array()
        .and_then(|resources| {
            resources
                .iter()
                .find(|resource| resource["profileId"] == "codex.xiaomi_mimo_token_plan")
        })
        .expect("MiMo resource");
    let provider_id = resource["provider"]["id"]
        .as_str()
        .expect("MiMo provider id");
    assert_eq!(
        resource["runtime"]["codingPlan"]["quota"]["adapter"],
        "unavailable"
    );
    assert!(resource["runtime"]["runtimeFingerprint"].as_str().is_some());
    assert!(!serde_json::to_string(resource).unwrap().contains(secret));

    let invoke = |command: &str| {
        json_request(
            Method::POST,
            &format!("/web-api/invoke/{command}"),
            json!({"app": "codex", "providerId": provider_id}),
            Some(&token),
        )
    };
    for command in ["get_coding_plan_quota", "refresh_coding_plan_quota"] {
        let response = app.clone().oneshot(invoke(command)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let snapshot = json_body(response).await;
        assert_eq!(snapshot["providerKey"]["app"], "codex");
        assert_eq!(snapshot["providerKey"]["providerId"], provider_id);
        assert_eq!(snapshot["providerRevision"], resource["revision"]);
        assert_eq!(
            snapshot["runtimeFingerprint"],
            resource["runtime"]["runtimeFingerprint"]
        );
        assert_eq!(snapshot["profileId"], "codex.xiaomi_mimo_token_plan");
        assert_eq!(snapshot["source"], "contract");
        assert_eq!(snapshot["quota"]["state"], "unavailable");
        assert!(snapshot["quota"]["windows"].as_array().unwrap().is_empty());
        assert!(!serde_json::to_string(&snapshot).unwrap().contains(secret));
    }
}

#[tokio::test]
async fn ollama_account_usage_is_session_scoped_provider_owned_and_secret_free() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let secret = "api-contract-ollama\nsecret";
    let provider_id = "api-contract-ollama";

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            json!({
                "id": provider_id,
                "familyId": "family.ollama_cloud",
                "name": "Ollama API Key",
                "modelPolicyScope": "global",
                "modelPolicy": "single",
                "upstreamModel": "gpt-oss:120b-cloud",
                "testApp": "codex",
                "testModel": "gpt-oss:120b-cloud",
                "surfaces": [
                    {
                        "app": "claude",
                        "enabled": true,
                        "profileId": "claude.ollama_cloud"
                    },
                    {
                        "app": "codex",
                        "enabled": true,
                        "profileId": "codex.ollama_cloud"
                    }
                ],
                "clientRequestId": "api-contract-create-ollama",
                "credentialPatches": {
                    "/settingsConfig/apiKey": {
                        "action": "replace",
                        "value": secret
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(
        created.status(),
        StatusCode::OK,
        "{}",
        body_text(created).await
    );
    assert!(state
        .accounts_snapshot()
        .await
        .accounts
        .iter()
        .all(|account| account.provider_type != ProviderType::OllamaCloud));

    let path = format!("/api/providers/{provider_id}/account-usage?app=codex");
    let unauthorized = app
        .clone()
        .oneshot(json_request(Method::GET, &path, Value::Null, None))
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(Method::GET, &path, Value::Null, Some(&token)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["cache-control"],
        "private, no-store, max-age=0"
    );
    let body = json_body(response).await;
    let snapshot = &body["snapshot"];
    assert_eq!(snapshot["providerKey"]["app"], "codex");
    assert_eq!(snapshot["credentialSourceKey"]["app"], "codex");
    assert_eq!(snapshot["status"], "error");
    assert_eq!(snapshot["account"]["errorKind"], "authentication");
    assert_eq!(snapshot["usage"]["errorKind"], "authentication");
    assert!(!serde_json::to_string(snapshot).unwrap().contains(secret));

    for command in [
        "get_provider_account_usage",
        "refresh_provider_account_usage",
    ] {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/web-api/invoke/{command}"),
                json!({"app": "claude", "providerId": provider_id}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let snapshot = json_body(response).await;
        assert_eq!(snapshot["providerKey"]["app"], "claude");
        assert_eq!(snapshot["credentialSourceKey"]["app"], "codex");
        assert!(!serde_json::to_string(&snapshot).unwrap().contains(secret));
    }
}

#[tokio::test]
async fn openai_oauth_bundle_defaults_to_per_app_model_policies() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "bundle-openai-global-account",
                ProviderType::CodexOAuth,
            ));
            accounts.upsert(test_account_input(
                "bundle-openai-account",
                ProviderType::CodexOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let mut global = openai_oauth_provider_bundle_draft(
        "bundle-openai-global",
        "bundle-openai-global-account",
        "bundle-openai-global-request",
    );
    global["modelPolicyScope"] = json!("global");
    global["modelPolicy"] = json!("single");
    global["upstreamModel"] = json!("gpt-5.6-sol");
    global["surfaces"][0]
        .as_object_mut()
        .unwrap()
        .remove("modelPolicy");
    global["surfaces"][0]
        .as_object_mut()
        .unwrap()
        .remove("upstreamModel");
    global["surfaces"][1]
        .as_object_mut()
        .unwrap()
        .remove("modelPolicy");
    let created_global = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            global,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created_global.status(), StatusCode::OK);
    let global_bundle = json_body(created_global).await["bundle"].clone();
    assert_eq!(global_bundle["modelPolicyScope"], "global");
    assert_eq!(
        global_bundle["surfaces"]["claude"]["runtime"]["modelPolicy"],
        json!({"mode": "single", "upstreamModel": "gpt-5.6-sol"})
    );
    assert_eq!(
        global_bundle["surfaces"]["codex"]["runtime"]["modelPolicy"],
        json!({"mode": "single", "upstreamModel": "gpt-5.6-sol"})
    );

    let created = app
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            openai_oauth_provider_bundle_draft(
                "bundle-openai",
                "bundle-openai-account",
                "bundle-openai-create-request",
            ),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let bundle = json_body(created).await["bundle"].clone();
    assert_eq!(bundle["modelPolicyScope"], "per_app");
    assert_eq!(bundle["testApp"], "codex");
    assert_eq!(bundle["testModel"], "gpt-5.6-sol@low");
    assert_eq!(
        bundle["surfaces"]["claude"]["runtime"]["modelPolicy"],
        json!({"mode": "single", "upstreamModel": "gpt-5.6-sol"})
    );
    assert_eq!(
        bundle["surfaces"]["codex"]["runtime"]["modelPolicy"],
        json!({"mode": "passthrough"})
    );
}

#[tokio::test]
async fn provider_bundle_contract_is_atomic_idempotent_revisioned_and_shareable() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "bundle-grok-account",
                ProviderType::GrokOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let draft = grok_provider_bundle_draft(
        "bundle-grok",
        "bundle-grok-account",
        "bundle-grok-create-request",
    );

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            draft.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await["bundle"].clone();
    assert_eq!(created["revision"], 1);
    assert_eq!(created["supportedApps"], json!(["claude", "codex"]));
    assert_eq!(created["enabledApps"], created["supportedApps"]);
    // The legacy draft's manual Claude choice cannot override the automatic
    // Codex priority or carry its model override across interfaces.
    assert_eq!(created["testApp"], "codex");
    assert!(created["testModel"].is_null());
    assert_eq!(created["credentialConfigured"], true);
    assert_eq!(
        created["surfaces"].as_object().map(|value| value.len()),
        Some(2)
    );
    for provider_app in ["claude", "codex"] {
        assert_eq!(
            created["surfaces"][provider_app]["provider"]["id"],
            "bundle-grok"
        );
        assert!(created["surfaces"][provider_app]["provider"]["extra"]
            .get("routeKey")
            .is_none());
        assert_eq!(
            created["surfaces"][provider_app]["runtime"]["modelPolicy"],
            json!({"mode": "single", "upstreamModel": "grok-4.6"})
        );
        let defaults = state
            .config_snapshot()
            .await
            .provider_health_check
            .test_models;
        let app = match provider_app {
            "claude" => AppKind::Claude,
            "codex" => AppKind::Codex,
            _ => unreachable!(),
        };
        assert_eq!(
            created["surfaces"][provider_app]["runtime"]["testModel"],
            defaults.for_app(app)
        );
        assert!(
            !serde_json::to_string(&created["surfaces"][provider_app]["runtime"])
                .unwrap()
                .contains("access-token")
        );
    }

    let replay = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            draft.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::OK);
    assert_eq!(json_body(replay).await["bundle"]["revision"], 1);
    assert_eq!(providers_snapshot(&state).await.providers.len(), 2);

    let mut mismatched_replay = draft.clone();
    mismatched_replay["name"] = json!("Changed replay");
    let mismatch = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            mismatched_replay,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(mismatch.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(mismatch).await["code"],
        "tokenswitch_provider_idempotency_conflict"
    );

    let mut update = draft.clone();
    update.as_object_mut().unwrap().remove("clientRequestId");
    update["expectedRevision"] = json!(1);
    update["surfaces"][0]["settingsConfig"] = json!({"unexpected": true});
    let divergent = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-grok",
            update.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(divergent.status(), StatusCode::UNPROCESSABLE_ENTITY);
    update["surfaces"][0]
        .as_object_mut()
        .unwrap()
        .remove("settingsConfig");
    update["upstreamModel"] = json!("grok-4.3");
    let updated = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-grok",
            update.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(updated.status(), StatusCode::OK);
    assert_eq!(json_body(updated).await["bundle"]["revision"], 2);
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|provider| provider.resource.revision == 2));

    let stale = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-grok",
            update.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(stale).await["code"],
        "tokenswitch_provider_revision_conflict"
    );

    update["expectedRevision"] = json!(2);
    update["upstreamModel"] = json!("grok-4.20-multi-agent");
    let updated = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-grok",
            update,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(updated.status(), StatusCode::OK);
    assert_eq!(json_body(updated).await["bundle"]["revision"], 3);
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|provider| provider.resource.revision == 3));

    let claude_surface = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/bundle-grok?app=claude",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(claude_surface.status(), StatusCode::OK);
    let claude_surface = json_body(claude_surface).await;
    let single_surface_update = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/providers/bundle-grok?app=claude",
            json!({
                "provider": claude_surface["provider"],
                "expectedRevision": claude_surface["revision"]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(single_surface_update.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(single_surface_update).await["code"],
        "tokenswitch_provider_bundle_surface_managed"
    );

    let single_surface_delete = app
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            "/api/providers/bundle-grok?app=claude&expectedRevision=3",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(single_surface_delete.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(single_surface_delete).await["code"],
        "tokenswitch_provider_bundle_surface_managed"
    );
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|provider| provider.resource.revision == 3));

    let single_surface_delete_preview = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/bundle-grok/delete-preview?app=claude",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(single_surface_delete_preview.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(single_surface_delete_preview).await["code"],
        "tokenswitch_provider_bundle_surface_managed"
    );

    let mut detached_surface = claude_surface["provider"].clone();
    for field in [
        "bundleId",
        "familyId",
        "surfaceEnabled",
        "modelPolicyScope",
        "testApp",
    ] {
        detached_surface.as_object_mut().unwrap().remove(field);
    }
    for (provider, expected_code) in [
        (
            detached_surface,
            "tokenswitch_provider_management_id_conflict",
        ),
        (
            json!({
                "id": "partial-bundle-metadata",
                "name": "Partial Bundle metadata",
                "settingsConfig": {},
                "surfaceEnabled": true
            }),
            "tokenswitch_provider_bundle_surface_managed",
        ),
    ] {
        let blocked_import = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/providers/import",
                json!({
                    "mode": "preview",
                    "providers": [{"app": "claude", "provider": provider}]
                }),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(blocked_import.status(), StatusCode::CONFLICT);
        assert_eq!(json_body(blocked_import).await["code"], expected_code);
    }

    for (path, payload) in [
        (
            "/api/providers/bundle-grok/adopt-profile?app=claude",
            json!({
                "mode": "preview",
                "expectedRevision": 3,
                "profileId": "claude.grok_oauth"
            }),
        ),
        (
            "/api/providers/bundle-grok/rebind-custom?app=claude",
            json!({
                "mode": "preview",
                "expectedRevision": 3,
                "customBinding": {
                    "upstreamProtocol": "anthropic_messages",
                    "authScheme": "api_key"
                }
            }),
        ),
        (
            "/api/providers/bundle-grok/clone-as-custom?app=claude",
            json!({
                "mode": "preview",
                "expectedRevision": 3,
                "targetProviderId": "bundle-surface-clone",
                "targetName": "Bundle Surface clone",
                "customBinding": {
                    "upstreamProtocol": "anthropic_messages",
                    "authScheme": "api_key"
                },
                "clientRequestId": "bundle-surface-clone-request"
            }),
        ),
    ] {
        let blocked_action = app
            .clone()
            .oneshot(json_request(Method::POST, path, payload, Some(&token)))
            .await
            .unwrap();
        assert_eq!(blocked_action.status(), StatusCode::CONFLICT, "{path}");
        assert_eq!(
            json_body(blocked_action).await["code"],
            "tokenswitch_provider_bundle_surface_managed",
            "{path}"
        );
    }

    let migration = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/account-bindings/migration",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(migration.status(), StatusCode::OK);
    assert_eq!(json_body(migration).await["preview"]["items"], json!([]));
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|provider| provider.resource.revision == 3));

    let second_bundle = grok_provider_bundle_draft(
        "bundle-grok-other",
        "bundle-grok-account",
        "bundle-grok-other-request",
    );
    let second = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            second_bundle,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(
        providers_snapshot(&state).await.bundle_order,
        vec!["bundle-grok", "bundle-grok-other"]
    );
    let reordered = app
        .clone()
        .oneshot(json_request(
            Method::PUT,
            "/api/provider-bundles/order",
            json!({
                "updates": [
                    {"id": "bundle-grok-other", "sortIndex": 0},
                    {"id": "bundle-grok", "sortIndex": 1}
                ]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(reordered.status(), StatusCode::OK);
    assert_eq!(json_body(reordered).await["changed"], true);
    let listed = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/provider-bundles",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    assert_eq!(
        json_body(listed).await["bundles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|bundle| bundle["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["bundle-grok-other", "bundle-grok"]
    );
    let removed_second = app
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            "/api/provider-bundles/bundle-grok-other?expectedRevision=1",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(removed_second.status(), StatusCode::OK);
    assert_eq!(
        providers_snapshot(&state).await.bundle_order,
        vec!["bundle-grok"]
    );

    let mut share_input =
        test_share_input("share-bundle-grok", "bundle-grok", ProviderType::GrokOAuth);
    share_input.bindings = [AppKind::Claude, AppKind::Codex]
        .into_iter()
        .map(|provider_app| ShareBinding {
            app: provider_app,
            provider_id: "bundle-grok".to_string(),
            provider_type: ProviderType::GrokOAuth,
        })
        .collect();
    state
        .mutate_shares_immediate(|shares| shares.upsert(share_input).unwrap())
        .await
        .unwrap();
    let preview = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/provider-bundles/bundle-grok/delete-preview",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json_body(preview).await;
    assert_eq!(preview["preview"]["blocked"], true);
    assert_eq!(preview["preview"]["shareIds"], json!(["share-bundle-grok"]));

    let blocked_delete = app
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            "/api/provider-bundles/bundle-grok?expectedRevision=3",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(blocked_delete.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(blocked_delete).await["code"],
        "tokenswitch_provider_bundle_in_use"
    );

    state
        .mutate_shares_immediate(|shares| shares.delete("share-bundle-grok"))
        .await
        .unwrap();
    let deleted = app
        .oneshot(json_request(
            Method::DELETE,
            "/api/provider-bundles/bundle-grok?expectedRevision=3",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::OK);
    assert!(providers_snapshot(&state).await.providers.is_empty());
}

#[tokio::test]
async fn provider_and_bundle_ids_use_one_global_management_namespace() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let ordinary_first = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers",
            ordinary_gemini_provider_request(
                "namespace-ordinary-first",
                "namespace-ordinary-first-create",
            ),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(ordinary_first.status(), StatusCode::OK);

    let blocked_bundle = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            nvidia_provider_bundle_draft(
                "namespace-ordinary-first",
                "namespace-bundle-after-ordinary",
            ),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(blocked_bundle.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(blocked_bundle).await["code"],
        "tokenswitch_provider_management_id_conflict"
    );

    let bundle_first = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            nvidia_provider_bundle_draft("namespace-bundle-first", "namespace-bundle-first-create"),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(bundle_first.status(), StatusCode::OK);

    let blocked_ordinary = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers",
            ordinary_gemini_provider_request(
                "namespace-bundle-first",
                "namespace-ordinary-after-bundle",
            ),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(blocked_ordinary.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(blocked_ordinary).await["code"],
        "tokenswitch_provider_management_id_conflict"
    );

    let preview = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/provider-bundles/namespace-bundle-first/delete-preview",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    assert_eq!(json_body(preview).await["preview"]["revision"], 1);

    let deleted_ordinary = app
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            "/api/providers/namespace-ordinary-first?app=gemini&expectedRevision=1",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(deleted_ordinary.status(), StatusCode::OK);
    assert_eq!(
        providers_snapshot(&state)
            .await
            .providers
            .iter()
            .filter(|stored| stored.provider.id == "namespace-bundle-first")
            .count(),
        2
    );

    let deleted_bundle = app
        .oneshot(json_request(
            Method::DELETE,
            "/api/provider-bundles/namespace-bundle-first?expectedRevision=1",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(deleted_bundle.status(), StatusCode::OK);
    assert!(providers_snapshot(&state).await.providers.is_empty());
}

#[tokio::test]
async fn disabled_custom_bundle_surfaces_do_not_require_credentials_or_runtime_plans() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let draft = json!({
        "id": "bundle-custom-claude-only",
        "familyId": "family.custom_http",
        "name": "Claude-only Custom HTTP",
        "modelPolicy": "single",
        "upstreamModel": "claude-test",
        "testApp": "claude",
        "testModel": "claude-test",
        "surfaces": [
            {
                "app": "claude",
                "enabled": true,
                "profileId": "claude.custom_http",
                "endpoint": "https://claude.example/v1",
                "customBinding": {
                    "upstreamProtocol": "anthropic_messages",
                    "authScheme": "custom_header"
                },
                "driverOptions": {
                    "apiKeyField": "x-api-key"
                },
                "credentialPatches": {
                    "/settingsConfig/apiKey": {
                        "action": "replace",
                        "value": "claude-custom-secret"
                    }
                }
            },
            {
                "app": "codex",
                "enabled": false,
                "profileId": "codex.custom_http",
                "customBinding": {
                    "upstreamProtocol": "open_ai_responses",
                    "authScheme": "bearer"
                }
            },
            {
                "app": "gemini",
                "enabled": false,
                "profileId": "gemini.custom_http",
                "customBinding": {
                    "upstreamProtocol": "gemini_native",
                    "authScheme": "api_key"
                }
            }
        ],
        "clientRequestId": "bundle-custom-claude-only-create"
    });

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            draft,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let bundle = json_body(created).await["bundle"].clone();
    assert_eq!(bundle["enabledApps"], json!(["claude"]));
    assert_eq!(bundle["credentialConfigured"], true);
    assert_eq!(bundle["surfaces"]["claude"]["credentialConfigured"], true);
    assert_eq!(bundle["surfaces"]["codex"]["credentialConfigured"], false);
    assert_eq!(bundle["surfaces"]["gemini"]["credentialConfigured"], false);

    assert!(state
        .provider_runtime_plan(AppKind::Claude, "bundle-custom-claude-only")
        .await
        .is_some());
    assert!(state
        .provider_runtime_plan(AppKind::Codex, "bundle-custom-claude-only")
        .await
        .is_none());
    assert!(state
        .provider_runtime_plan(AppKind::Gemini, "bundle-custom-claude-only")
        .await
        .is_none());

    let status = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_proxy_status",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    let status = json_body(status).await;
    assert_eq!(status["active_targets"].as_array().map(Vec::len), Some(1));
    assert_eq!(status["active_targets"][0]["app_type"], "claude");
    assert_eq!(
        status["active_targets"][0]["provider_id"],
        "bundle-custom-claude-only"
    );
    assert!(status["active_targets"][0].get("route_key").is_none());

    let routing = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_proxy_takeover_status",
            json!({}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(routing.status(), StatusCode::OK);
    let routing = json_body(routing).await;
    assert_eq!(routing["claude"], true);
    assert_eq!(routing["claude_pending"], false);
    assert_eq!(routing["codex"], false);
    assert_eq!(routing["codex_pending"], true);
    assert_eq!(routing["gemini"], false);
    assert_eq!(routing["gemini_pending"], true);
}

#[tokio::test]
async fn custom_bundle_rebind_is_previewed_atomic_and_persistent() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let draft = custom_rebind_bundle_draft("custom-rebind");
    for attempt in 0..2 {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/provider-bundles",
                draft.clone(),
                Some(&token),
            ))
            .await
            .unwrap();
        let status = response.status();
        let body = json_body(response).await;
        assert_eq!(status, StatusCode::OK, "create attempt {attempt}: {body}");
        assert_eq!(body["bundle"]["revision"], 1);
    }
    for field in ["name", "credential"] {
        let mut replay = draft.clone();
        if field == "name" {
            replay["name"] = json!("Different request content");
        } else {
            replay["surfaces"][1]["credentialPatches"]["/settingsConfig/apiKey"]["value"] =
                json!("different-custom-secret");
        }
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/provider-bundles",
                replay,
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(
            json_body(response).await["code"],
            "tokenswitch_provider_idempotency_conflict"
        );
    }
    state
        .mutate_shares_immediate(|shares| {
            let mut input =
                test_share_input("custom-rebind-share", "custom-rebind", ProviderType::Codex);
            input.enabled = Some(false);
            input.user_grants = serde_json::from_value(json!({"friend@example.com": {
                "email":"friend@example.com", "revision":3,
                "policy":{"tokenLimit":10000,"parallelLimit":2},
                "usage":{"lifetime":{"tokensUsed":42,"requestsCount":2}}
            }}))
            .unwrap();
            shares.upsert(input).unwrap();
        })
        .await
        .unwrap();
    let share_before = state
        .mutate_shares(|shares| shares.get("custom-rebind-share").cloned().unwrap())
        .await;
    let mut changed = custom_rebind_bundle_update("custom-rebind");
    changed["surfaces"][0]["customBinding"]["authScheme"] = json!("api_key");
    changed["surfaces"][1]["customBinding"]["authScheme"] = json!("custom_header");
    changed["surfaces"][1]["driverOptions"] = json!({"apiKeyField":"x-vendor-key"});
    changed["surfaces"][1]["endpoint"] = json!("https://changed.example/v1");
    let ordinary = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/custom-rebind",
            changed.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(ordinary.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(ordinary).await["code"],
        "tokenswitch_provider_bundle_custom_binding_conflict"
    );
    let preview = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/custom-rebind/rebind-custom",
            json!({"mode":"preview","bundle":changed}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json_body(preview).await["preview"].clone();
    assert_eq!(preview["changes"].as_array().unwrap().len(), 2);
    assert_eq!(preview["shareIds"], json!(["custom-rebind-share"]));
    assert_eq!(
        preview["runtimes"]["claude"]["afterFingerprint"],
        Value::Null
    );
    assert_ne!(
        preview["runtimes"]["codex"]["beforeFingerprint"],
        preview["runtimes"]["codex"]["afterFingerprint"]
    );
    assert!(!preview.to_string().contains("original-custom-secret"));
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|p| p.resource.revision == 1));
    state
        .mutate_shares(|shares| {
            let share = shares
                .shares
                .iter_mut()
                .find(|share| share.id == "custom-rebind-share")
                .unwrap();
            share.tokens_used += 7;
            share.requests_count += 1;
        })
        .await;
    let applied = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/rebind_custom_provider_bundle",
            json!({"mode":"apply","bundle":changed,"previewToken":preview["previewToken"]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(applied.status(), StatusCode::OK);
    let applied = json_body(applied).await;
    assert_eq!(applied["bundle"]["revision"], 2);
    assert_eq!(
        applied["bundle"]["surfaces"]["codex"]["provider"]["meta"]["apiFormat"],
        "openai_chat"
    );
    assert_eq!(
        applied["bundle"]["surfaces"]["codex"]["provider"]["meta"]["apiKeyField"],
        "x-vendor-key"
    );
    let providers = providers_snapshot(&state).await;
    assert!(providers.providers.iter().all(|p| p.resource.revision == 2));
    let codex = providers
        .providers
        .iter()
        .find(|p| p.app == AppKind::Codex)
        .unwrap();
    assert_eq!(codex.resource.credential_generation, 1);
    let key = tokenswitch_client::domain::providers::registry::ProviderKey::new(
        AppKind::Codex,
        "custom-rebind",
    )
    .unwrap();
    assert_eq!(
        state
            .reveal_provider_credential_command(&key, "/settingsConfig/apiKey")
            .await
            .unwrap()
            .unwrap(),
        "original-custom-secret"
    );
    let share_after = state
        .mutate_shares(|shares| shares.get("custom-rebind-share").cloned().unwrap())
        .await;
    // Provider commits may refresh capacity projections; grants and usage stay intact.
    assert_eq!(
        serde_json::to_value(&share_before.user_grants).unwrap(),
        serde_json::to_value(&share_after.user_grants).unwrap()
    );
    assert_eq!(share_before.id, share_after.id);
    assert_eq!(share_after.tokens_used, share_before.tokens_used + 7);
    assert_eq!(share_after.requests_count, share_before.requests_count + 1);

    let mut rotated = changed.clone();
    rotated["expectedRevision"] = json!(2);
    rotated["surfaces"][1]["customBinding"]["authScheme"] = json!("bearer");
    rotated["surfaces"][1]["driverOptions"] = json!({});
    rotated["surfaces"][1]["extraHeaders"] = json!(["x-vendor-extra"]);
    rotated["surfaces"][1]["credentialPatches"] = json!({
        "/settingsConfig/apiKey":{"action":"replace","value":"rotated-custom-secret"},
        "/settingsConfig/extraHeaders/x-vendor-extra":{"action":"replace","value":"vendor-header-secret"}
    });
    let preview = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/custom-rebind/rebind-custom",
            json!({"mode":"preview","bundle":rotated}),
            Some(&token),
        ))
        .await
        .unwrap();
    let status = preview.status();
    let body = json_body(preview).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let preview = body["preview"].clone();
    for secret in ["rotated-custom-secret", "vendor-header-secret"] {
        assert!(!preview.to_string().contains(secret));
    }
    for attempt in 0..2 {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/provider-bundles/custom-rebind/rebind-custom",
                json!({"mode":"apply","bundle":rotated,"previewToken":preview["previewToken"]}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            if attempt == 0 {
                StatusCode::OK
            } else {
                StatusCode::CONFLICT
            }
        );
    }
    let providers = providers_snapshot(&state).await;
    assert!(providers.providers.iter().all(|p| p.resource.revision == 3));
    assert_eq!(
        providers
            .providers
            .iter()
            .find(|p| p.app == AppKind::Codex)
            .unwrap()
            .resource
            .credential_generation,
        2
    );
    let config_dir = state.config_dir.clone();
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
    .expect("old test instance must release its data directory before restarting");
    let reloaded = ServerStateInner::load(
        Cli {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            config_dir: Some(config_dir),
            web_dist_dir: None,
            log_level: "warn".to_string(),
            command: None,
        },
        Arc::new(tokenswitch_client::logging::LogCapture::new(
            tokenswitch_client::logging::RING_BUFFER_CAPACITY,
        )),
    )
    .unwrap();
    let plan = reloaded
        .provider_runtime_plan(AppKind::Codex, "custom-rebind")
        .await
        .unwrap();
    assert_eq!(plan.endpoint, "https://changed.example/v1");
    assert_eq!(
        plan.runtime_fingerprint,
        preview["runtimes"]["codex"]["afterFingerprint"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        reloaded
            .reveal_provider_credential_command(&key, "/settingsConfig/apiKey")
            .await
            .unwrap()
            .unwrap(),
        "rotated-custom-secret"
    );
    assert_eq!(
        reloaded
            .reveal_provider_credential_command(&key, "/settingsConfig/extraHeaders/x-vendor-extra")
            .await
            .unwrap()
            .unwrap(),
        "vendor-header-secret"
    );
}

fn custom_rebind_bundle_draft(id: &str) -> Value {
    json!({
        "id":id,"familyId":"family.custom_http","name":"Custom rebind","modelPolicy":"passthrough","testApp":"codex",
        "surfaces":[
            {"app":"claude","enabled":false,"profileId":"claude.custom_http","customBinding":{"upstreamProtocol":"anthropic_messages","authScheme":"bearer"}},
            {"app":"codex","enabled":true,"profileId":"codex.custom_http","endpoint":"https://original.example/v1","customBinding":{"upstreamProtocol":"open_ai_responses","authScheme":"bearer"},"credentialPatches":{"/settingsConfig/apiKey":{"action":"replace","value":"original-custom-secret"}}},
            {"app":"gemini","enabled":false,"profileId":"gemini.custom_http","customBinding":{"upstreamProtocol":"gemini_native","authScheme":"api_key"}}
        ],"clientRequestId":format!("{id}-create-request")
    })
}

fn custom_rebind_bundle_update(id: &str) -> Value {
    let mut draft = custom_rebind_bundle_draft(id);
    draft.as_object_mut().unwrap().remove("clientRequestId");
    draft["expectedRevision"] = json!(1);
    draft["surfaces"][1]["customBinding"]["upstreamProtocol"] = json!("open_ai_chat");
    draft["surfaces"][1]["credentialPatches"] = json!({"/settingsConfig/apiKey":{"action":"keep"}});
    draft
}

fn custom_shared_bundle_draft(id: &str) -> Value {
    let mut draft = custom_rebind_bundle_draft(id);
    draft["name"] = json!("Custom shared service");
    draft["surfaces"][0]["enabled"] = json!(true);
    draft["surfaces"][0]["endpoint"] = json!("https://custom-shared.invalid");
    draft["surfaces"][0]["credentialPatches"] =
        json!({"/settingsConfig/apiKey":{"action":"replace","value":"custom-shared-key"}});
    draft["surfaces"][1]["endpoint"] = json!("https://custom-shared.invalid/v1");
    draft["surfaces"][1]["credentialPatches"] = draft["surfaces"][0]["credentialPatches"].clone();
    draft
}

async fn custom_share_api(
    app: &Router,
    token: &str,
    method: Method,
    path: &str,
    input: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(json_request(method, path, input, Some(token)))
        .await
        .unwrap();
    (response.status(), json_body(response).await)
}

#[tokio::test]
async fn custom_bundle_draft_validation_is_authenticated_read_only_and_tunnel_compatible() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let draft = custom_shared_bundle_draft("draft-preflight");
    let file = state.config_dir.join("providers.json");
    let before = std::fs::read(&file).ok();
    let input = json!({"bundle":draft,"shareEnabled":true});
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/validate-draft",
            input.clone(),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/validate-draft",
            input.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let validated = json_body(response).await;
    assert_eq!(validated["requiresRebind"], false);
    assert_eq!(validated["sourceRevision"], 0);
    for app in ["claude", "codex"] {
        assert_eq!(
            validated["authentication"][app],
            json!({"location":"header","name":"authorization","prefix":"Bearer "})
        );
    }
    assert!(!validated.to_string().contains("custom-shared-key"));
    assert!(!validated.to_string().contains("fingerprint"));
    assert!(!validated.to_string().contains("cp_"));
    let (status, invoked) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/web-api/invoke/validate_provider_bundle_draft",
        input,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{invoked}");
    assert_eq!(validated, invoked);
    assert_eq!(before, std::fs::read(&file).ok());
    assert!(providers_snapshot(&state).await.providers.is_empty());

    // A preflight does not consume create idempotency keys or rotate credentials.
    let (status, saved) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles",
        draft.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["bundle"]["revision"], 1);
    // Revalidating an idempotent create reports the observed revision, not 0.
    let (status, replay) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles/validate-draft",
        json!({"bundle":draft,"shareEnabled":true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["sourceRevision"], 1);
}

#[tokio::test]
async fn custom_bundle_draft_validation_reports_unsaved_share_conflicts_without_writes() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let file = state.config_dir.join("providers.json");
    let before = std::fs::read(&file).ok();
    for (reason, field, value) in [
        ("auth_mismatch", "auth", json!("api_key")),
        (
            "endpoint_mismatch",
            "endpoint",
            json!("https://other-tenant.invalid/v1"),
        ),
        ("credential_mismatch", "key", json!("different-secret")),
        (
            "extra_headers_mismatch",
            "headers",
            json!("private-tenant-secret"),
        ),
    ] {
        let mut draft = custom_shared_bundle_draft("draft-conflicts");
        match field {
            "auth" => draft["surfaces"][1]["customBinding"]["authScheme"] = value,
            "endpoint" => draft["surfaces"][1]["endpoint"] = value,
            "headers" => {
                draft["surfaces"][1]["extraHeaders"] = json!(["x-tenant"]);
                draft["surfaces"][1]["credentialPatches"]
                    ["/settingsConfig/extraHeaders/x-tenant"] =
                    json!({"action":"replace","value":value});
            }
            _ => {
                draft["surfaces"][1]["credentialPatches"]["/settingsConfig/apiKey"]["value"] = value
            }
        }
        let (status, error) = custom_share_api(
            &app,
            &token,
            Method::POST,
            "/api/provider-bundles/validate-draft",
            json!({"bundle":draft,"shareEnabled":true}),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(
            error["code"],
            "tokenswitch_share_credential_source_mismatch"
        );
        assert_eq!(error["details"]["reason"], reason);
        assert_eq!(error["details"]["firstApp"], "claude");
        assert_eq!(error["details"]["app"], "codex");
        if reason == "auth_mismatch" {
            assert_eq!(
                error["details"]["firstAuthentication"],
                json!({"location":"header","name":"authorization","prefix":"Bearer "}),
            );
            assert_eq!(
                error["details"]["authentication"],
                json!({"location":"header","name":"x-api-key","prefix":""}),
            );
        }
        assert!(!error.to_string().contains("different-secret"));
        assert!(!error.to_string().contains("custom-shared-key"));
        assert!(!error.to_string().contains("private-tenant-secret"));
        assert_eq!(before, std::fs::read(&file).ok());
    }
}

#[tokio::test]
async fn custom_bundle_draft_validation_fences_existing_shares_and_rebinds() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let id = "draft-shared";
    let mut draft = custom_shared_bundle_draft(id);
    let (status, saved) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles",
        draft.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, share) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/web-api/invoke/save_provider_bundle_share",
        custom_bundle_share_input(id),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{share}");
    let providers_file = state.config_dir.join("providers.json");
    let shares_file = state.config_dir.join("shares.json");
    let before_providers = std::fs::read(&providers_file).unwrap();
    let before_shares = std::fs::read(&shares_file).unwrap();
    draft.as_object_mut().unwrap().remove("clientRequestId");
    draft["expectedRevision"] = json!(1);
    for surface in draft["surfaces"].as_array_mut().unwrap().iter_mut().take(2) {
        surface["credentialPatches"] = json!({"/settingsConfig/apiKey":{"action":"keep"}});
    }
    draft["surfaces"][1]["customBinding"]["authScheme"] = json!("api_key");
    for path in [
        "/api/provider-bundles/validate-draft",
        "/web-api/invoke/validate_provider_bundle_draft",
    ] {
        // Turning sharing off in the form cannot bypass an existing reference.
        let (status, error) = custom_share_api(
            &app,
            &token,
            Method::POST,
            path,
            json!({"bundle":draft,"shareEnabled":false}),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{error}");
        assert_eq!(error["details"]["reason"], "auth_mismatch");
        assert_eq!(error["details"]["shareId"], share["id"]);
    }
    let (status, error) = custom_share_api(
        &app,
        &token,
        Method::POST,
        &format!("/api/provider-bundles/{id}/rebind-custom"),
        json!({"mode":"preview","bundle":draft}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["details"]["reason"], "auth_mismatch");
    assert_eq!(before_providers, std::fs::read(&providers_file).unwrap());
    assert_eq!(before_shares, std::fs::read(&shares_file).unwrap());

    draft["surfaces"][1]["customBinding"]["authScheme"] = json!("bearer");
    draft["surfaces"][1]["customBinding"]["upstreamProtocol"] = json!("open_ai_chat");
    let (status, validated) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles/validate-draft",
        json!({"bundle":draft,"shareEnabled":true}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{validated}");
    assert_eq!(validated["requiresRebind"], true);
    assert_eq!(validated["shareIds"], json!([share["id"]]));
    draft["expectedRevision"] = json!(0);
    let (status, error) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles/validate-draft",
        json!({"bundle":draft,"shareEnabled":true}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["code"], "tokenswitch_provider_revision_conflict");
    assert_eq!(before_providers, std::fs::read(&providers_file).unwrap());
    assert_eq!(before_shares, std::fs::read(&shares_file).unwrap());
}

fn custom_bundle_share_input(id: &str) -> Value {
    json!({"params":{
        "bundleId":id,"enabled":true,"subdomain":format!("{id}-url"),
        "description":"Custom share retained", "tokenLimit":500,"parallelLimit":3,
        "expiresAt":"2099-01-01T00:00:00Z",
        "userGrants":{"friend@example.com":{"email":"friend@example.com","role":"shareto","active":true,
            "policy":{"tokenLimit":120,"tokenPeriod":"day"}}}
    }})
}

#[tokio::test]
async fn custom_shared_bundle_routes_each_app_with_the_verified_key() {
    let calls = Arc::new(AtomicUsize::new(0));
    let claude_calls = Arc::clone(&calls);
    let codex_calls = Arc::clone(&calls);
    let upstream = Router::new()
        .route("/v1/messages", post(move |headers: HeaderMap| async move {
            assert_eq!(headers.get("authorization").unwrap(), "Bearer custom-shared-key");
            claude_calls.fetch_add(1, Ordering::SeqCst);
            Json(json!({"id":"msg-custom","type":"message","role":"assistant","model":"custom-model",
                "content":[{"type":"text","text":"Claude route"}],"stop_reason":"end_turn","stop_sequence":null,
                "usage":{"input_tokens":4,"output_tokens":2}}))
        }))
        .route("/v1/responses", post(move |headers: HeaderMap| async move {
            assert_eq!(headers.get("authorization").unwrap(), "Bearer custom-shared-key");
            codex_calls.fetch_add(1, Ordering::SeqCst);
            Json(json!({"id":"resp-custom","object":"response","created_at":1,"status":"completed","model":"custom-model",
                "output":[{"id":"msg-custom-codex","type":"message","role":"assistant","status":"completed",
                    "content":[{"type":"output_text","text":"Codex route","annotations":[]}]}],
                "usage":{"input_tokens":4,"output_tokens":2,"total_tokens":6}}))
        }));
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let upstream_task = tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    });
    let state = committed_test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let id = "custom-loopback";
    let mut draft = custom_shared_bundle_draft(id);
    draft["surfaces"][0]["endpoint"] = json!(format!("http://{address}"));
    draft["surfaces"][1]["endpoint"] = json!(format!("http://{address}/v1"));
    let (status, body) =
        custom_share_api(&app, &token, Method::POST, "/api/provider-bundles", draft).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/web-api/invoke/save_provider_bundle_share",
        custom_bundle_share_input(id),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let share_id = body["id"].as_str().unwrap();
    configure_share_router_identity(&state).await;
    for (path, input, expected) in [
        (
            "/v1/messages",
            json!({"model":"custom-model","max_tokens":100,"messages":[{"role":"user","content":"hello"}],"stream":false}),
            "Claude route",
        ),
        (
            "/v1/responses",
            json!({"model":"custom-model","input":"hello","stream":false}),
            "Codex route",
        ),
    ] {
        let request = router_ingress_request(
            json_request(Method::POST, path, input, None),
            Some(share_id),
            expected,
        )
        .await;
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let response = json_body(response).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert!(response.to_string().contains(expected));
    }
    let unsupported = router_ingress_request(
        json_request(
            Method::POST,
            "/v1beta/models/custom-model:generateContent",
            json!({"contents":[{"role":"user","parts":[{"text":"hello"}]}]}),
            None,
        ),
        Some(share_id),
        "disabled-gemini",
    )
    .await;
    assert!(!app
        .clone()
        .oneshot(unsupported)
        .await
        .unwrap()
        .status()
        .is_success());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    tokenswitch_client::state::stop_share_tunnel(&state, share_id).await;
    tokenswitch_client::state::stop_client_tunnel(&state).await;
    upstream_task.abort();
}

#[tokio::test]
async fn custom_shared_bundle_preflight_save_rotation_rebind_and_restart() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let id = "custom-sharing";
    let draft = custom_shared_bundle_draft(id);
    let (status, body) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/api/provider-bundles",
        draft.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let providers_file = state.config_dir.join("providers.json");
    let before = std::fs::read(&providers_file).unwrap();
    let unauthorized = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            &format!("/api/provider-bundles/{id}/share-preflight"),
            Value::Null,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
    let (status, preflight) = custom_share_api(
        &app,
        &token,
        Method::GET,
        &format!("/api/provider-bundles/{id}/share-preflight"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preflight}");
    assert_eq!(preflight["canShare"], true);
    assert_eq!(preflight["enabledApps"], json!(["claude", "codex"]));
    assert_eq!(preflight["bundleRevision"], 1);
    assert_eq!(preflight.as_object().unwrap().len(), 4);
    assert!(!preflight.to_string().contains("custom-shared-key"));
    assert_eq!(before, std::fs::read(&providers_file).unwrap());
    let (status, invoked) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/web-api/invoke/get_provider_bundle_share_preflight",
        json!({"bundleId":id}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preflight, invoked);
    let (status, missing) = custom_share_api(
        &app,
        &token,
        Method::GET,
        "/api/provider-bundles/missing/share-preflight",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");

    let (status, share) = custom_share_api(
        &app,
        &token,
        Method::POST,
        "/web-api/invoke/save_provider_bundle_share",
        custom_bundle_share_input(id),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{share}");
    let share_id = share["id"].as_str().unwrap().to_string();
    let original_pool = share["capacityPoolId"].clone();
    assert!(original_pool.as_str().unwrap().starts_with("cp_"));
    assert_eq!(share["bindings"].as_array().unwrap().len(), 3);
    state
        .mutate_shares_immediate(|store| {
            let share = store
                .shares
                .iter_mut()
                .find(|share| share.id == share_id)
                .unwrap();
            share.tokens_used = 37;
            share.requests_count = 3;
        })
        .await
        .unwrap();
    let before_share = state
        .mutate_shares(|store| store.get(&share_id).cloned().unwrap())
        .await;

    let mut update = draft.clone();
    update.as_object_mut().unwrap().remove("clientRequestId");
    update["expectedRevision"] = json!(1);
    update["surfaces"][0]["credentialPatches"] =
        json!({"/settingsConfig/apiKey":{"action":"keep"}});
    update["surfaces"][1]["credentialPatches"] =
        json!({"/settingsConfig/apiKey":{"action":"replace","value":"rotated-custom-shared-key"}});
    let bytes_before_rejection = std::fs::read(&providers_file).unwrap();
    let (status, rejected) = custom_share_api(
        &app,
        &token,
        Method::PATCH,
        &format!("/api/provider-bundles/{id}"),
        update.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{rejected}");
    assert_eq!(
        bytes_before_rejection,
        std::fs::read(&providers_file).unwrap()
    );
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|stored| stored.resource.revision == 1));

    update["surfaces"][0]["credentialPatches"] = update["surfaces"][1]["credentialPatches"].clone();
    let (status, updated) = custom_share_api(
        &app,
        &token,
        Method::PATCH,
        &format!("/api/provider-bundles/{id}"),
        update.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["bundle"]["revision"], 2);
    let after_rotation = state
        .mutate_shares(|store| store.get(&share_id).cloned().unwrap())
        .await;
    assert_ne!(json!(after_rotation.capacity_pool_id), original_pool);
    assert_eq!(after_rotation.tokens_used, 37);
    assert_eq!(after_rotation.requests_count, 3);
    assert_eq!(
        serde_json::to_value(&after_rotation.user_grants).unwrap(),
        serde_json::to_value(&before_share.user_grants).unwrap()
    );
    assert_eq!(
        after_rotation.tunnel_subdomain,
        before_share.tunnel_subdomain
    );
    assert_eq!(after_rotation.description, before_share.description);

    update["expectedRevision"] = json!(2);
    for surface in update["surfaces"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .take(2)
    {
        surface["credentialPatches"] = json!({"/settingsConfig/apiKey":{"action":"keep"}});
        surface["customBinding"]["authScheme"] = json!("api_key");
    }
    // Claude Bearer -> ApiKey also changes its compatibility ProviderType.
    // Explicit rebind must not silently replace the existing Share binding.
    let before_type_change = std::fs::read(&providers_file).unwrap();
    let shares_file = state.config_dir.join("shares.json");
    let shares_before_type_change = std::fs::read(&shares_file).unwrap();
    let (status, rejected) = custom_share_api(
        &app,
        &token,
        Method::POST,
        &format!("/api/provider-bundles/{id}/rebind-custom"),
        json!({"mode":"preview","bundle":update}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{rejected}");
    assert_eq!(
        rejected["code"],
        "tokenswitch_provider_account_binding_in_use"
    );
    assert_eq!(before_type_change, std::fs::read(&providers_file).unwrap());
    assert_eq!(
        shares_before_type_change,
        std::fs::read(&shares_file).unwrap()
    );

    // A same-identity protocol rebind remains supported while sharing. Protocol
    // changes alone must not manufacture a new credential-source capacity pool.
    for surface in update["surfaces"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .take(2)
    {
        surface["customBinding"]["authScheme"] = json!("bearer");
    }
    update["surfaces"][1]["customBinding"]["upstreamProtocol"] = json!("open_ai_chat");
    let (status, preview) = custom_share_api(
        &app,
        &token,
        Method::POST,
        &format!("/api/provider-bundles/{id}/rebind-custom"),
        json!({"mode":"preview","bundle":update}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_ne!(
        preview["preview"]["runtimes"]["codex"]["beforeFingerprint"],
        preview["preview"]["runtimes"]["codex"]["afterFingerprint"]
    );
    let (status, rebound) = custom_share_api(
        &app,
        &token,
        Method::POST,
        &format!("/api/provider-bundles/{id}/rebind-custom"),
        json!({"mode":"apply","bundle":update,"previewToken":preview["preview"]["previewToken"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rebound}");
    let after_rebind = state
        .mutate_shares(|store| store.get(&share_id).cloned().unwrap())
        .await;
    assert_eq!(
        after_rebind.capacity_pool_id,
        after_rotation.capacity_pool_id
    );
    assert_eq!(after_rebind.tokens_used, 37);
    assert_eq!(after_rebind.requests_count, 3);
    assert_eq!(
        serde_json::to_value(&after_rebind.user_grants).unwrap(),
        serde_json::to_value(&before_share.user_grants).unwrap()
    );

    let config_dir = state.config_dir.clone();
    tokenswitch_client::state::stop_share_tunnel(&state, &share_id).await;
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
    .expect("old instance must release its data directory before restarting");
    let reloaded = ServerStateInner::load(
        Cli {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            config_dir: Some(config_dir),
            web_dist_dir: None,
            log_level: "warn".to_string(),
            command: None,
        },
        Arc::new(tokenswitch_client::logging::LogCapture::new(
            tokenswitch_client::logging::RING_BUFFER_CAPACITY,
        )),
    )
    .unwrap();
    assert!(
        reloaded
            .provider_bundle_share_preflight(id)
            .await
            .unwrap()
            .can_share
    );
    let reloaded_share = reloaded
        .mutate_shares(|store| store.get(&share_id).cloned().unwrap())
        .await;
    assert_eq!(
        reloaded_share.capacity_pool_id,
        after_rebind.capacity_pool_id
    );
    assert!(reloaded_share.enabled);
    assert!(reloaded_share.integrity_error.is_none());
    assert_eq!(reloaded_share.tokens_used, 37);
}

#[tokio::test]
async fn custom_shared_bundle_preflight_and_save_reject_mismatches_without_writes() {
    for (suffix, reason) in [
        ("keys", "credential_mismatch"),
        ("endpoint", "endpoint_mismatch"),
        ("auth", "auth_mismatch"),
        ("query", "source_unverifiable"),
    ] {
        let state = test_state();
        let app = app_router(state.clone());
        let token = setup_and_login(&app).await;
        let id = format!("custom-reject-{suffix}");
        let mut draft = custom_shared_bundle_draft(&id);
        match suffix {
            "keys" => {
                draft["surfaces"][1]["credentialPatches"]["/settingsConfig/apiKey"]["value"] =
                    json!("different-key")
            }
            "endpoint" => {
                draft["surfaces"][1]["endpoint"] =
                    json!("https://custom-shared.invalid/other-tenant/v1")
            }
            "auth" => draft["surfaces"][0]["customBinding"]["authScheme"] = json!("api_key"),
            _ => {
                draft["surfaces"][1]["endpoint"] =
                    json!("https://custom-shared.invalid/v1?tenant=other")
            }
        }
        let (status, body) =
            custom_share_api(&app, &token, Method::POST, "/api/provider-bundles", draft).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, preflight) = custom_share_api(
            &app,
            &token,
            Method::POST,
            "/web-api/invoke/get_provider_bundle_share_preflight",
            json!({"bundleId":id}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preflight["canShare"], false);
        assert_eq!(preflight["reason"], reason);
        for forbidden in [
            "different-key",
            "custom-shared-key",
            "capacityPoolId",
            "digest",
        ] {
            assert!(!preflight.to_string().contains(forbidden));
        }
        let before = std::fs::read(state.config_dir.join("providers.json")).unwrap();
        let (status, rejected) = custom_share_api(
            &app,
            &token,
            Method::POST,
            "/web-api/invoke/save_provider_bundle_share",
            custom_bundle_share_input(&id),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{rejected}");
        assert_eq!(
            before,
            std::fs::read(state.config_dir.join("providers.json")).unwrap()
        );
        assert!(state.mutate_shares(|store| store.shares.is_empty()).await);
        tokenswitch_client::state::stop_client_tunnel(&state).await;
    }
}

#[tokio::test]
async fn custom_bundle_rebind_fences_draft_share_and_provider_changes() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let id = "custom-rebind-fenced";
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            custom_rebind_bundle_draft(id),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let changed = custom_rebind_bundle_update(id);
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/rebind_custom_provider_bundle",
            json!({"mode":"preview","bundle":changed}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let preview = json_body(response).await["preview"].clone();
    let mut tampered = changed.clone();
    tampered["surfaces"][1]["credentialPatches"] =
        json!({"/settingsConfig/apiKey":{"action":"replace","value":"tampered-custom-secret"}});
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            &format!("/api/provider-bundles/{id}/rebind-custom"),
            json!({"mode":"apply","bundle":tampered,"previewToken":preview["previewToken"]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_provider_preview_conflict"
    );
    state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "new-custom-reference",
                    id,
                    ProviderType::Codex,
                ))
                .unwrap();
        })
        .await
        .unwrap();
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/rebind_custom_provider_bundle",
            json!({"mode":"apply","bundle":changed,"previewToken":preview["previewToken"]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_provider_preview_conflict"
    );
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|p| p.resource.revision == 1));
    let mut ordinary = changed.clone();
    ordinary["surfaces"][1]["customBinding"]["upstreamProtocol"] = json!("open_ai_responses");
    ordinary["name"] = json!("Concurrent update");
    let response = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            &format!("/api/provider-bundles/{id}"),
            ordinary,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/rebind_custom_provider_bundle",
            json!({"mode":"apply","bundle":changed,"previewToken":preview["previewToken"]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_provider_revision_conflict"
    );
}

#[tokio::test]
async fn custom_bundle_rebind_rejects_invalid_or_implicit_actions_without_writes() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let id = "custom-rebind-invalid";
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            custom_rebind_bundle_draft(id),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let changed = custom_rebind_bundle_update(id);
    for variant in [
        "noRevision",
        "createKey",
        "sameBinding",
        "missingCredential",
        "invalidDisabledApp",
    ] {
        let mut invalid = changed.clone();
        match variant {
            "noRevision" => {
                invalid.as_object_mut().unwrap().remove("expectedRevision");
            }
            "createKey" => invalid["clientRequestId"] = json!("not-an-update"),
            "sameBinding" => {
                invalid["surfaces"][1]["customBinding"]["upstreamProtocol"] =
                    json!("open_ai_responses")
            }
            "missingCredential" => {
                invalid["surfaces"][1]["credentialPatches"] =
                    json!({"/settingsConfig/apiKey":{"action":"clear"}})
            }
            _ => invalid["surfaces"][2]["customBinding"]["authScheme"] = json!("aws_sig_v4"),
        }
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/web-api/invoke/rebind_custom_provider_bundle",
                json!({"mode":"preview","bundle":invalid}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert!(response.status().is_client_error(), "{variant}");
        assert!(providers_snapshot(&state)
            .await
            .providers
            .iter()
            .all(|p| p.resource.revision == 1));
    }
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/different-id/rebind-custom",
            json!({"mode":"preview","bundle":changed}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = app.clone().oneshot(json_request(Method::POST, &format!("/api/providers/{id}/rebind-custom?app=codex"), json!({"mode":"preview","expectedRevision":1,"customBinding":{"upstreamProtocol":"open_ai_chat","authScheme":"bearer"}}), Some(&token))).await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_provider_bundle_surface_managed"
    );

    for path in [
        format!("/api/provider-bundles/{id}/rebind-custom"),
        "/web-api/invoke/rebind_custom_provider_bundle".to_string(),
    ] {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &path,
                json!({"mode":"preview","bundle":changed}),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &path,
                json!({"mode":"apply","bundle":changed}),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let mut fixed =
        nvidia_provider_bundle_draft("fixed-cannot-rebind", "fixed-cannot-rebind-request");
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            fixed.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    fixed.as_object_mut().unwrap().remove("clientRequestId");
    fixed["expectedRevision"] = json!(1);
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles/fixed-cannot-rebind/rebind-custom",
            json!({"mode":"preview","bundle":fixed}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .all(|p| p.resource.revision == 1));
}

#[tokio::test]
async fn retired_gemini_sibling_keeps_mixed_share_editable_and_other_apps_routable() {
    const ID: &str = "legacy-mixed-grok";
    const SHARE: &str = "legacy-mixed-share";
    let state = test_state();
    configure_share_router_identity(&state).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input("mixed-account", ProviderType::GrokOAuth));
        })
        .await
        .unwrap();
    let mut draft = grok_provider_bundle_draft(ID, "mixed-account", "mixed-create");
    let create = state
        .upsert_provider_bundle_command(serde_json::from_value(draft.clone()).unwrap())
        .await
        .unwrap()
        .unwrap();
    state
        .mutate_providers_immediate(|providers| {
            let old = providers
                .providers
                .iter()
                .find(|p| p.app == AppKind::Claude && p.provider.id == ID)
                .unwrap()
                .clone();
            let mut resource = old.resource;
            resource.profile_id = Some(ProfileId::parse("gemini.grok_oauth").unwrap());
            resource.create_request_id = Some("mixed-create:gemini".into());
            providers.upsert_with_resource(AppKind::Gemini, old.provider, resource);
        })
        .await
        .unwrap();
    state
        .mutate_shares_immediate(|shares| {
            let mut input =
                test_share_input_for_app(SHARE, AppKind::Gemini, ID, ProviderType::GrokOAuth);
            input.tunnel_subdomain = Some("legacymixed".into());
            input.bindings = [AppKind::Claude, AppKind::Codex, AppKind::Gemini]
                .into_iter()
                .map(|app| ShareBinding {
                    app,
                    provider_id: ID.into(),
                    provider_type: ProviderType::GrokOAuth,
                })
                .collect();
            shares.upsert(input).unwrap();
        })
        .await
        .unwrap();
    draft.as_object_mut().unwrap().remove("clientRequestId");
    draft["expectedRevision"] = json!(create.revision);
    draft["name"] = json!("Edited mixed bundle");
    let updated = state
        .upsert_provider_bundle_command(serde_json::from_value(draft).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.revision, create.revision + 1);
    let preflight = state.provider_bundle_share_preflight(ID).await.unwrap();
    assert!(preflight.can_share);
    assert_eq!(preflight.enabled_apps, [AppKind::Claude, AppKind::Codex]);
    let providers = state.providers_snapshot().await;
    let accounts = state.accounts_snapshot().await;
    state.mutate_shares(|shares| {
        tokenswitch_client::domain::sharing::subscription_identity::validate_share_subscription_binding(SHARE, &providers, &accounts, shares).unwrap();
        let descriptor = tokenswitch_client::domain::sharing::router_contract::descriptor_for_share(shares.get(SHARE).unwrap(), &providers);
        assert!(descriptor.support.claude && descriptor.support.codex && !descriptor.support.gemini);
        assert_ne!(descriptor.app_type, "gemini");
    }).await;
    for app in [AppKind::Claude, AppKind::Codex] {
        assert!(state.provider_runtime_plan(app, ID).await.is_some());
        let (_, lease) = state
            .validate_and_acquire_share_invocation(SHARE, app, Some("owner@example.com"), 1)
            .await
            .unwrap();
        drop(lease);
    }
    assert!(state
        .provider_runtime_plan(AppKind::Gemini, ID)
        .await
        .is_none());
    let app = app_router(state);
    let token = setup_and_login(&app).await;
    let connection = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            &format!("/api/shares/{SHARE}/connect-info"),
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(connection.status(), StatusCode::OK);
    let connection = json_body(connection).await;
    let snippets: Vec<_> = connection["snippets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["app"].as_str().unwrap())
        .collect();
    assert_eq!(snippets, ["claude", "codex"]);
    let req = router_ingress_request(
        Request::builder()
            .uri("/v1beta/models")
            .body(Body::empty())
            .unwrap(),
        Some(SHARE),
        "mixed-retired-list",
    )
    .await;
    assert!(app.oneshot(req).await.unwrap().status().is_client_error());
}

#[tokio::test]
async fn provider_bundle_share_save_is_atomic_and_server_derived() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "bundle-share-grok-account",
                ProviderType::GrokOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let draft = grok_provider_bundle_draft(
        "bundle-share-grok",
        "bundle-share-grok-account",
        "bundle-share-grok-create-request",
    );
    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/provider-bundles",
            draft.clone(),
            Some(&token),
        ))
        .await
        .unwrap();
    let created_status = created.status();
    let created_body = json_body(created).await;
    assert_eq!(
        created_status,
        StatusCode::OK,
        "response body: {created_body}"
    );

    let created_share = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_bundle_share",
            json!({
                "params": {
                    "bundleId": "bundle-share-grok",
                    "enabled": true,
                    "subdomain": "bundle-share-grok-url",
                    "description": "One Bundle Share",
                    "freeAccess": false,
                    "tokenLimit": 500,
                    "parallelLimit": 5,
                    "expiresAt": "2035-01-01T00:00:00Z",
                    "userGrants": {
                        "friend@example.com": {
                            "email": "friend@example.com",
                            "role": "shareto",
                            "active": true,
                            "policy": {
                                "parallelLimit": 2,
                                "tokenLimit": 120,
                                "tokenPeriod": "day"
                            }
                        }
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    let status = created_share.status();
    let created_share = json_body(created_share).await;
    assert_eq!(status, StatusCode::OK, "response body: {created_share}");
    assert_eq!(created_share["configRevision"], 1);
    assert!(created_share.get("acl").is_none());
    assert_eq!(created_share["bindings"].as_array().map(Vec::len), Some(2));
    assert!(created_share["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|binding| binding["providerId"] == "bundle-share-grok"));
    assert_eq!(
        created_share["userGrants"]["friend@example.com"]["policy"]["parallelLimit"],
        2
    );
    assert_eq!(
        created_share["userGrants"]["friend@example.com"]["policy"]["tokenPeriod"],
        "day"
    );
    let share_id = created_share["id"].as_str().unwrap().to_string();

    let mut disable_codex = draft.clone();
    disable_codex
        .as_object_mut()
        .unwrap()
        .remove("clientRequestId");
    disable_codex["expectedRevision"] = json!(1);
    disable_codex["surfaces"][1]["enabled"] = json!(false);
    let bundle_update = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-share-grok",
            disable_codex,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(bundle_update.status(), StatusCode::OK);

    let reconcile_payload = json!({
        "params": {
            "bundleId": "bundle-share-grok",
            "shareId": share_id,
            "expectedConfigRevision": 1,
            "enabled": false,
            "subdomain": "bundle-share-grok-url",
            "description": "Saved while paused",
            "freeAccess": true,
            "tokenLimit": 250,
            "parallelLimit": 3,
            "expiresAt": "2036-01-01T00:00:00Z",
            "userGrants": {
                "friend@example.com": {
                    "email": "friend@example.com",
                    "role": "shareto",
                    "active": true,
                    "policy": {
                        "parallelLimit": 1,
                        "tokenLimit": 75,
                        "tokenPeriod": "calendarMonth"
                    }
                }
            }
        }
    });
    let in_flight = state
        .share_in_flight
        .try_acquire(&share_id, None)
        .expect("test request should acquire the Share slot");
    // Disabling a Bundle surface updates enabledApps but preserves the two
    // stable bindings, so the policy save does not need the binding-mutation
    // lock and may complete while an already-routed request drains.
    let reconciled = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_bundle_share",
            reconcile_payload,
            Some(&token),
        ))
        .await
        .unwrap();
    drop(in_flight);
    let status = reconciled.status();
    let reconciled = json_body(reconciled).await;
    assert_eq!(status, StatusCode::OK, "response body: {reconciled}");
    assert_eq!(reconciled["configRevision"], 2);
    assert_eq!(reconciled["status"], "paused");
    assert_eq!(reconciled["bindings"].as_array().map(Vec::len), Some(2));
    assert_eq!(reconciled["bindings"][0]["app"], "claude");
    assert_eq!(reconciled["bindings"][1]["app"], "codex");
    assert_eq!(reconciled["enabledApps"], json!(["claude"]));
    assert_eq!(reconciled["description"], "Saved while paused");
    assert_eq!(reconciled["freeAccess"], true);
    assert_eq!(reconciled["tokenLimit"], 250);
    assert!(reconciled.get("acl").is_none());
    assert_eq!(
        reconciled["userGrants"]["friend@example.com"]["policy"]["tokenLimit"],
        75
    );
    assert_eq!(
        reconciled["userGrants"]["friend@example.com"]["policy"]["tokenPeriod"],
        "calendarMonth"
    );

    let mut enable_codex = draft;
    enable_codex
        .as_object_mut()
        .unwrap()
        .remove("clientRequestId");
    enable_codex["expectedRevision"] = json!(2);
    let bundle_update = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/provider-bundles/bundle-share-grok",
            enable_codex,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(bundle_update.status(), StatusCode::OK);

    let rejected = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_bundle_share",
            json!({
                "params": {
                    "bundleId": "bundle-share-grok",
                    "shareId": share_id,
                    "expectedConfigRevision": 2,
                    "enabled": false,
                    "subdomain": "INVALID SUBDOMAIN",
                    "description": "must not persist",
                    "tokenLimit": 1,
                    "parallelLimit": 1,
                    "expiresAt": "2037-01-01T00:00:00Z"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    let unchanged = state
        .mutate_shares(|shares| shares.get(&share_id).cloned())
        .await
        .unwrap();
    assert_eq!(unchanged.config_revision, 2);
    assert_eq!(unchanged.bindings.len(), 2);
    assert_eq!(unchanged.description.as_deref(), Some("Saved while paused"));

    let stale = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_bundle_share",
            json!({
                "params": {
                    "bundleId": "bundle-share-grok",
                    "shareId": share_id,
                    "expectedConfigRevision": 1,
                    "enabled": false,
                    "subdomain": "bundle-share-grok-url",
                    "description": "stale",
                    "tokenLimit": -1,
                    "parallelLimit": -1,
                    "expiresAt": "2038-01-01T00:00:00Z"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(stale).await["code"],
        "tokenswitch_share_revision_conflict"
    );
}

#[tokio::test]
async fn provider_credential_reveal_is_authenticated_and_slot_scoped() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let secret = "api-contract-visible-openai-key";

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "codex",
                "profileId": "codex.openai_api_key",
                "clientRequestId": "api-contract-visible-openai-key",
                "credentialPatches": {
                    "/settingsConfig/apiKey": {
                        "action": "replace",
                        "value": secret
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let provider_id = json_body(created).await["stored"]["provider"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let unauthenticated = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_provider_credential",
            json!({
                "app": "codex",
                "providerId": &provider_id,
                "slot": "/settingsConfig/apiKey"
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

    let revealed = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_provider_credential",
            json!({
                "app": "codex",
                "providerId": &provider_id,
                "slot": "/settingsConfig/apiKey"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(revealed.status(), StatusCode::OK);
    assert_eq!(json_body(revealed).await, json!(secret));

    let non_credential = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_provider_credential",
            json!({
                "app": "codex",
                "providerId": &provider_id,
                "slot": "/name"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(non_credential.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn every_create_allowed_provider_profile_has_a_working_creation_bridge() {
    use tokenswitch_client::domain::providers::registry::{
        provider_registry, CreationPolicy, CredentialPolicy,
    };

    let state = test_state_with_cursor_api_key_verifier();
    let mut managed_types = provider_registry()
        .profiles
        .iter()
        .filter_map(|profile| match &profile.credential_policy {
            CredentialPolicy::ManagedAccount {
                account_provider_type,
            } => Some(*account_provider_type),
            _ => None,
        })
        .collect::<Vec<_>>();
    managed_types.sort_by_key(|provider_type| provider_type.as_str());
    managed_types.dedup();
    state
        .mutate_accounts_immediate(move |accounts| {
            for provider_type in managed_types {
                accounts.upsert(test_account_input(
                    &format!("profile-account-{}", provider_type.as_str()),
                    provider_type,
                ));
            }
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    for profile in provider_registry()
        .profiles
        .iter()
        .filter(|profile| profile.creation_policy == CreationPolicy::CreateAllowed)
    {
        let request_id = format!(
            "profile-create-{}",
            profile.profile_id.as_str().replace('.', "-")
        );
        let account_id = match &profile.credential_policy {
            CredentialPolicy::ManagedAccount {
                account_provider_type,
            } => Some(format!(
                "profile-account-{}",
                account_provider_type.as_str()
            )),
            _ => None,
        };
        let custom_binding = match profile.app {
            AppKind::Claude => json!({
                "upstreamProtocol": "anthropic_messages",
                "authScheme": "api_key"
            }),
            AppKind::Codex => json!({
                "upstreamProtocol": "open_ai_responses",
                "authScheme": "api_key"
            }),
            AppKind::Gemini => json!({
                "upstreamProtocol": "gemini_native",
                "authScheme": "api_key"
            }),
        };
        let credential_patches = match &profile.credential_policy {
            CredentialPolicy::StaticSecret { .. } | CredentialPolicy::Custom => json!({
                "/settingsConfig/apiKey": {
                    "action": "replace",
                    "value": format!("fixture-secret-{}", profile.profile_id.as_str())
                }
            }),
            CredentialPolicy::Aws { .. } => json!({
                "/settingsConfig/env/AWS_ACCESS_KEY_ID": {
                    "action": "replace",
                    "value": "AKIAFIXTURE12345678"
                },
                "/settingsConfig/env/AWS_SECRET_ACCESS_KEY": {
                    "action": "replace",
                    "value": "fixture-secret-access-key"
                }
            }),
            _ => json!({}),
        };
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/providers/from-preset",
                json!({
                    "app": profile.app,
                    "profileId": profile.profile_id,
                    "clientRequestId": request_id,
                    "accountId": account_id,
                    "customBinding": matches!(
                        profile.driver_binding,
                        tokenswitch_client::domain::providers::registry::DriverBinding::Custom { .. }
                    ).then_some(custom_binding),
                    "credentialPatches": credential_patches,
                }),
                Some(&token),
            ))
            .await
            .unwrap();
        let status = response.status();
        let body = json_body(response).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "Profile {} could not be created: {body}",
            profile.profile_id
        );
        assert_eq!(body["stored"]["profileId"], profile.profile_id.as_str());
        assert_eq!(body["stored"]["app"], profile.app.as_str());
        if profile.compatibility_provider_type == Some(ProviderType::CursorApiKey) {
            let provider_id = body["stored"]["provider"]["id"].as_str().unwrap();
            let snapshot = state.providers_snapshot().await;
            let identity = snapshot
                .providers
                .iter()
                .find(|stored| stored.app == profile.app && stored.provider.id == provider_id)
                .and_then(|stored| stored.resource.cursor_verified_identity.as_ref())
                .expect("Cursor API-key Provider must persist verified identity");
            assert_eq!(identity.account_id, "cursor_apikey_contract_fixture");
            assert_eq!(identity.principal_source, "user_id");
            assert_eq!(identity.schema_version, 2);
            assert_eq!(identity.email.as_deref(), Some("fixture@example.com"));
            assert_eq!(identity.display_name.as_deref(), Some("Cursor Fixture"));
            assert_eq!(identity.credential_name.as_deref(), Some("Contract key"));
            assert_eq!(identity.subscription_level.as_deref(), Some("Cursor Pro"));

            let account_count = state.accounts_snapshot().await.accounts.len();
            let response = app
                .clone()
                .oneshot(json_request(
                    Method::GET,
                    &format!(
                        "/api/providers/{provider_id}/cursor-account?app={}",
                        profile.app.as_str()
                    ),
                    json!({}),
                    Some(&token),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let snapshot = json_body(response).await;
            assert_eq!(
                snapshot["snapshot"]["account"]["data"]["email"],
                "fixture@example.com"
            );

            let response = app
                .clone()
                .oneshot(json_request(
                    Method::POST,
                    "/web-api/invoke/refresh_oauth_quota",
                    json!({
                        "authProvider": "cursor_apikey",
                        "appType": profile.app.as_str(),
                        "providerId": provider_id,
                    }),
                    Some(&token),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let quota = json_body(response).await;
            assert_eq!(quota["accountId"], "cursor_apikey_contract_fixture");
            assert_eq!(quota["quota"]["credentialMessage"], "Cursor Pro");
            assert_eq!(
                state.accounts_snapshot().await.accounts.len(),
                account_count,
                "Cursor API-key presentation must not create a managed Account"
            );
        }
    }
}

#[tokio::test]
async fn provider_point_operations_use_app_scoped_provider_keys() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    for (provider_app, profile_id, name) in [
        ("claude", "claude.custom_http", "Claude duplicate"),
        ("codex", "codex.custom_http", "Codex duplicate"),
    ] {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                "/api/providers",
                json!({
                    "app": provider_app,
                    "profileId": profile_id,
                    "customBinding": {
                        "upstreamProtocol": if provider_app == "claude" {
                            "anthropic_messages"
                        } else {
                            "open_ai_responses"
                        },
                        "authScheme": "api_key"
                    },
                    "clientRequestId": format!("duplicate-key-create-{provider_app}"),
                    "provider": {
                        "id": "duplicate-id",
                        "name": name,
                        "settingsConfig": {},
                    },
                    "credentialPatches": {
                        "/settingsConfig/apiKey": {
                            "action": "replace",
                            "value": format!("duplicate-key-{provider_app}")
                        }
                    }
                }),
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    for (provider_app, expected_name) in
        [("claude", "Claude duplicate"), ("codex", "Codex duplicate")]
    {
        let response = app
            .clone()
            .oneshot(json_request(
                Method::GET,
                &format!("/api/providers/duplicate-id?app={provider_app}"),
                Value::Null,
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["provider"]["name"], expected_name);
    }

    let missing_app = app
        .oneshot(json_request(
            Method::GET,
            "/api/providers/duplicate-id",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(missing_app.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn external_web_provider_writes_require_matching_contract_version() {
    let state = test_state_with_external_web_dist();
    let app = app_router(state);
    let token = setup_and_login(&app).await;
    let provider = json!({
        "id": "contract-provider",
        "name": "Contract Provider",
        "settingsConfig": {},
    });

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/add_provider",
            json!({"app": "codex", "provider": provider.clone()}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = json_body(response).await;
    assert_eq!(
        body["code"].as_str(),
        Some("tokenswitch_provider_contract_mismatch")
    );

    let mut request = json_request(
        Method::POST,
        "/web-api/invoke/add_provider",
        json!({"app": "codex", "provider": provider}),
        Some(&token),
    );
    request.headers_mut().insert(
        "x-tokenswitch-provider-contract-version",
        axum::http::HeaderValue::from_static("2"),
    );
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn paginated_model_discovery_discards_the_old_catalog_after_key_rotation() {
    use axum::extract::Query;
    use tokio::sync::Notify;

    let second_page = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let upstream = Router::new().route(
        "/v1/models",
        get({
            let second_page = second_page.clone();
            let release = release.clone();
            move |headers: HeaderMap, Query(query): Query<BTreeMap<String, String>>| {
                let second_page = second_page.clone();
                let release = release.clone();
                async move {
                    let credential = headers["authorization"].to_str().unwrap();
                    let cursor = query.get("after").map(String::as_str);
                    let page = match (credential, cursor) {
                        ("Bearer fixture-old", None) => json!({
                            "data": [{"id": "old-first"}], "has_more": true, "last_id": "next"
                        }),
                        ("Bearer fixture-old", Some("next")) => {
                            second_page.notify_one();
                            release.notified().await;
                            json!({"data": [{"id": "old-second"}]})
                        }
                        ("Bearer fixture-new", None) => json!({"data": [{"id": "current"}]}),
                        _ => panic!("unexpected model discovery request"),
                    };
                    Json(page)
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });

    let app = app_router(committed_test_state());
    let token = setup_and_login(&app).await;
    let patch = |key: &str| json!({"/settingsConfig/apiKey": {"action": "replace", "value": key}});
    let (status, created) = custom_share_api(&app, &token, Method::POST, "/api/providers", json!({
        "app": "codex", "profileId": "codex.custom_http",
        "customBinding": {"upstreamProtocol": "open_ai_chat", "authScheme": "bearer"},
        "provider": {"id": "rotating", "name": "Custom", "settingsConfig": {"env": {"OPENAI_BASE_URL": endpoint}}},
        "credentialPatches": patch("fixture-old")
    })).await;
    assert_eq!(status, StatusCode::OK, "{created}");

    let path = "/api/providers/rotating/fetch-models";
    let input = json!({"app": "codex", "timeoutMs": 10000});
    let pending = tokio::spawn(app.clone().oneshot(json_request(
        Method::POST,
        path,
        input.clone(),
        Some(&token),
    )));
    tokio::time::timeout(Duration::from_secs(10), second_page.notified())
        .await
        .unwrap();
    let (status, updated) = custom_share_api(&app, &token, Method::PATCH, "/api/providers/rotating?app=codex", json!({
        "provider": created["stored"]["provider"], "expectedRevision": created["stored"]["revision"],
        "credentialPatches": patch("fixture-new")
    })).await;
    release.notify_one();
    assert_eq!(status, StatusCode::OK, "{updated}");
    let superseded = pending.await.unwrap().unwrap();
    assert_eq!(superseded.status(), StatusCode::CONFLICT);
    assert!(json_body(superseded).await.get("models").is_none());

    let (status, current) = custom_share_api(&app, &token, Method::POST, path, input).await;
    assert_eq!(status, StatusCode::OK, "{current}");
    assert_eq!(current["providerRevision"], updated["stored"]["revision"]);
    let rows = current["models"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], "current");
    server.abort();
}

#[tokio::test]
async fn provider_rest_resource_uses_redacted_views_and_shared_write_command() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers",
            json!({
                "app": "claude",
                "profileId": "claude.custom_http",
                "customBinding": {
                    "upstreamProtocol": "anthropic_messages",
                    "authScheme": "bearer"
                },
                "clientRequestId": "rest-provider-create-request",
                "provider": {
                    "id": "rest-provider",
                    "name": "REST Provider",
                    "settingsConfig": {
                        "env": {
                            "ANTHROPIC_BASE_URL": "https://example.com",
                            "ANTHROPIC_AUTH_TOKEN": "rest-secret",
                            "ANTHROPIC_MODEL": "claude-sonnet-4-5"
                        }
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert!(!serde_json::to_string(&body)
        .unwrap()
        .contains("rest-secret"));
    let mut provider = body["stored"]["provider"].clone();
    let revision = body["stored"]["revision"].as_u64().unwrap();
    provider["name"] = json!("REST Provider Renamed");

    let response = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/providers/rest-provider?app=claude",
            json!({"provider": provider.clone(), "expectedRevision": revision}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let stored = providers_snapshot(&state).await;
    let stored = stored
        .providers
        .iter()
        .find(|stored| stored.provider.id == "rest-provider")
        .unwrap();
    let delete_revision = stored.resource.revision;
    assert_eq!(stored.provider.name, "REST Provider Renamed");
    assert_eq!(
        stored.provider.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"],
        json!("__TOKENSWITCH_SECRET_KEEP__")
    );
    assert_eq!(stored.resource.credential_generation, 1);

    let stale = app
        .clone()
        .oneshot(json_request(
            Method::PATCH,
            "/api/providers/rest-provider?app=claude",
            json!({"provider": provider, "expectedRevision": revision}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(stale).await["code"],
        "tokenswitch_provider_revision_conflict"
    );

    let response = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/rest-provider?app=claude",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!serde_json::to_string(&json_body(response).await)
        .unwrap()
        .contains("rest-secret"));

    for uri in [
        "/api/providers?app=claude",
        "/api/providers/export?app=claude",
    ] {
        let response = app
            .clone()
            .oneshot(json_request(Method::GET, uri, Value::Null, Some(&token)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let serialized = serde_json::to_string(&json_body(response).await).unwrap();
        assert!(
            !serialized.contains("rest-secret"),
            "secret leaked from {uri}"
        );
    }

    let response = app
        .oneshot(json_request(
            Method::DELETE,
            &format!("/api/providers/rest-provider?app=claude&expectedRevision={delete_revision}"),
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(providers_snapshot(&state).await.providers.is_empty());
}

#[tokio::test]
async fn provider_delete_preview_blocks_referenced_provider_without_cascading_share() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let provider = Provider {
        id: "referenced-provider".to_string(),
        name: "Referenced Provider".to_string(),
        settings_config: json!({
            "env": {
                "OPENAI_BASE_URL": "https://api.openai.com/v1",
                "OPENAI_API_KEY": "secret"
            },
            "modelMapping": {"mode": "passthrough"}
        }),
        category: None,
        meta: None,
        extra: Default::default(),
    };
    let stored = state
        .upsert_provider_command(
            AppKind::Codex,
            provider,
            Some(
                tokenswitch_client::domain::providers::registry::ProfileId::parse(
                    "codex.openai_api_key",
                )
                .unwrap(),
            ),
            None,
            Some("referenced-provider-create".to_string()),
            Default::default(),
        )
        .await
        .unwrap()
        .unwrap();
    let share = state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "share-referencing-provider",
                    "referenced-provider",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let preview = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/referenced-provider/delete-preview?app=codex",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json_body(preview).await;
    assert_eq!(preview["preview"]["blocked"], true);
    assert_eq!(
        preview["preview"]["shareIds"],
        json!(["share-referencing-provider"])
    );

    let response = app
        .oneshot(json_request(
            Method::DELETE,
            &format!(
                "/api/providers/referenced-provider?app=codex&expectedRevision={}",
                stored.resource.revision
            ),
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_provider_in_use"
    );
    assert!(providers_snapshot(&state)
        .await
        .providers
        .iter()
        .any(|provider| provider.provider.id == "referenced-provider"));
    assert_eq!(
        state
            .mutate_shares(|shares| shares.get(&share.id).cloned())
            .await
            .unwrap()
            .id,
        share.id
    );
}

#[tokio::test]
async fn provider_identity_actions_and_account_binding_migration_are_previewed_and_atomic() {
    use tokenswitch_client::domain::providers::registry::{
        AuthScheme, CustomBindingInput, ProfileId, UpstreamProtocol,
    };
    use tokenswitch_client::domain::providers::store::ProviderResourceMetadata;

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let legacy = Provider {
        id: "legacy-openrouter".to_string(),
        name: "OpenRouter".to_string(),
        settings_config: json!({
            "env": {
                "OPENAI_BASE_URL": "https://openrouter.ai/api/v1",
                "OPENAI_API_KEY": "legacy-secret"
            },
            "modelMapping": {"mode": "single", "upstreamModel": "openai/gpt-test"}
        }),
        category: None,
        meta: Some(ProviderMeta {
            provider_type: Some("openrouter".to_string()),
            ..Default::default()
        }),
        extra: Default::default(),
    };
    let legacy = state
        .upsert_provider_command(AppKind::Codex, legacy, None, None, None, Default::default())
        .await
        .unwrap()
        .unwrap();

    let preview = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/legacy-openrouter/adopt-profile?app=codex",
            json!({
                "mode": "preview",
                "expectedRevision": legacy.resource.revision,
                "profileId": "codex.openrouter"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json_body(preview).await;
    assert_eq!(preview["preview"]["action"], "adopt_profile");
    assert_eq!(
        preview["preview"]["target"]["profileId"],
        "codex.openrouter"
    );
    assert!(preview["stored"].is_null());
    let adopt_token = preview["preview"]["previewToken"]
        .as_str()
        .unwrap()
        .to_string();

    let adopted = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/legacy-openrouter/adopt-profile?app=codex",
            json!({
                "mode": "apply",
                "expectedRevision": legacy.resource.revision,
                "profileId": "codex.openrouter",
                "previewToken": adopt_token
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(adopted.status(), StatusCode::OK);
    let adopted = json_body(adopted).await;
    let adopted_revision = adopted["stored"]["revision"].as_u64().unwrap();
    assert_eq!(adopted_revision, legacy.resource.revision + 1);

    let clone_preview = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/legacy-openrouter/clone-as-custom?app=codex",
            json!({
                "mode": "preview",
                "expectedRevision": adopted_revision,
                "targetProviderId": "custom-clone",
                "targetName": "Custom clone",
                "customBinding": {
                    "upstreamProtocol": "open_ai_responses",
                    "authScheme": "api_key"
                },
                "clientRequestId": "clone-as-custom-request"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(clone_preview.status(), StatusCode::OK);
    let clone_preview = json_body(clone_preview).await;
    let clone_token = clone_preview["preview"]["previewToken"]
        .as_str()
        .unwrap()
        .to_string();
    let cloned = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/legacy-openrouter/clone-as-custom?app=codex",
            json!({
                "mode": "apply",
                "expectedRevision": adopted_revision,
                "targetProviderId": "custom-clone",
                "targetName": "Custom clone",
                "customBinding": {
                    "upstreamProtocol": "open_ai_responses",
                    "authScheme": "api_key"
                },
                "clientRequestId": "clone-as-custom-request",
                "previewToken": clone_token
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(cloned.status(), StatusCode::OK);
    let cloned = json_body(cloned).await;
    assert_eq!(cloned["stored"]["profileId"], "codex.custom_http");
    let clone_revision = cloned["stored"]["revision"].as_u64().unwrap();

    let rebind_preview = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/custom-clone/rebind-custom?app=codex",
            json!({
                "mode": "preview",
                "expectedRevision": clone_revision,
                "customBinding": {
                    "upstreamProtocol": "open_ai_chat",
                    "authScheme": "api_key"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(rebind_preview.status(), StatusCode::OK);
    let rebind_preview = json_body(rebind_preview).await;
    assert_eq!(
        rebind_preview["preview"]["runtime"]["fingerprintChanged"],
        true
    );
    let rebind_token = rebind_preview["preview"]["previewToken"]
        .as_str()
        .unwrap()
        .to_string();
    let rebound = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/custom-clone/rebind-custom?app=codex",
            json!({
                "mode": "apply",
                "expectedRevision": clone_revision,
                "customBinding": {
                    "upstreamProtocol": "open_ai_chat",
                    "authScheme": "api_key"
                },
                "previewToken": rebind_token
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(rebound.status(), StatusCode::OK);

    state
        .mutate_accounts_immediate(|accounts| {
            accounts.accounts.push(
                serde_json::from_value(json!({
                    "id": "historical-codex-account",
                    "providerType": "codex_oauth"
                }))
                .unwrap(),
            );
        })
        .await
        .unwrap();
    state
        .mutate_providers_immediate(|providers| {
            providers.upsert_with_resource(
                AppKind::Codex,
                Provider {
                    id: "historical-managed".to_string(),
                    name: "OpenAI OAuth".to_string(),
                    settings_config: json!({}),
                    category: None,
                    meta: Some(ProviderMeta {
                        provider_type: Some("codex_oauth".to_string()),
                        ..Default::default()
                    }),
                    extra: Default::default(),
                },
                ProviderResourceMetadata {
                    profile_id: Some(ProfileId::parse("codex.openai_oauth").unwrap()),
                    profile_schema_revision: Some(1),
                    revision: 3,
                    ..Default::default()
                },
            );
        })
        .await
        .unwrap();

    let migration = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/providers/account-bindings/migration",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(migration.status(), StatusCode::OK);
    let migration = json_body(migration).await;
    assert_eq!(migration["preview"]["bindableCount"], 1);
    assert_eq!(migration["preview"]["items"][0]["status"], "bindable");
    let migration_token = migration["preview"]["previewToken"]
        .as_str()
        .unwrap()
        .to_string();
    let migrated = app
        .oneshot(json_request(
            Method::POST,
            "/api/providers/account-bindings/migration",
            json!({"previewToken": migration_token}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(migrated.status(), StatusCode::OK);
    assert_eq!(json_body(migrated).await["applied"], 1);

    let providers = providers_snapshot(&state).await;
    let source = providers
        .providers
        .iter()
        .find(|stored| stored.provider.id == "legacy-openrouter")
        .unwrap();
    assert_eq!(
        source.resource.profile_id.as_ref().unwrap().as_str(),
        "codex.openrouter"
    );
    let clone = providers
        .providers
        .iter()
        .find(|stored| stored.provider.id == "custom-clone")
        .unwrap();
    assert_eq!(
        clone.resource.custom_binding,
        Some(CustomBindingInput {
            upstream_protocol: UpstreamProtocol::OpenAiChat,
            auth_scheme: AuthScheme::ApiKey,
        })
    );
    let historical = providers
        .providers
        .iter()
        .find(|stored| stored.provider.id == "historical-managed")
        .unwrap();
    let binding = historical
        .provider
        .meta
        .as_ref()
        .and_then(|meta| meta.auth_binding.as_ref())
        .unwrap();
    assert_eq!(
        binding.account_id.as_deref(),
        Some("historical-codex-account")
    );
    assert_eq!(binding.auth_identity_generation, Some(1));
    assert_eq!(historical.resource.revision, 4);
}

#[tokio::test]
async fn codex_active_account_selection_is_exposed_and_enforced_by_provider_writes() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            for (account_id, workspace_id) in [
                ("api-codex-account-a", "api-workspace-a"),
                ("api-codex-account-b", "api-workspace-b"),
            ] {
                accounts.upsert(
                    serde_json::from_value(json!({
                        "id": account_id,
                        "providerType": "codex_oauth",
                        "accessToken": format!("{account_id}-token"),
                        "tokenType": "Bearer",
                        "profile": {
                            "verifiedOpenAiClaims": {
                                "subject": format!("{account_id}-subject"),
                                "chatgpt_account_id": workspace_id
                            },
                            "codexWorkspaceProvenance": {
                                "workspaceId": workspace_id,
                                "source": "test_fixture"
                            }
                        }
                    }))
                    .unwrap(),
                );
            }
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let accounts = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/accounts",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(accounts.status(), StatusCode::OK);
    let accounts = json_body(accounts).await;
    assert_eq!(accounts["codexOauth"]["status"], "needs_selection");
    assert_eq!(accounts["codexOauth"]["accountCount"], 2);
    assert!(accounts["codexOauth"].get("activeAccountId").is_none());

    let selected = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts/codex/active",
            json!({"accountId": "api-codex-account-b"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(selected.status(), StatusCode::OK);
    let selected = json_body(selected).await;
    assert_eq!(selected["account"]["id"], "api-codex-account-b");
    assert_eq!(selected["codexOauth"]["status"], "ready");
    assert_eq!(
        selected["codexOauth"]["activeAccountId"],
        "api-codex-account-b"
    );

    let inactive_provider = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "codex",
                "profileId": "codex.openai_oauth",
                "clientRequestId": "inactive-codex-provider-create",
                "accountId": "api-codex-account-a"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(inactive_provider.status(), StatusCode::OK);
    let providers = providers_snapshot(&state).await;
    let stored = providers
        .providers
        .iter()
        .find(|provider| provider.app == AppKind::Codex)
        .unwrap();
    assert_eq!(
        stored
            .provider
            .meta
            .as_ref()
            .and_then(|meta| meta.auth_binding.as_ref())
            .and_then(|binding| binding.account_id.as_deref()),
        Some("api-codex-account-a")
    );
    let accounts = app
        .oneshot(json_request(
            Method::GET,
            "/api/accounts",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(accounts.status(), StatusCode::OK);
    assert_eq!(
        json_body(accounts).await["codexOauth"]["activeAccountId"],
        "api-codex-account-b"
    );
}

#[tokio::test]
async fn codex_provider_control_commands_require_expected_revision() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    for (command, mut body) in [
        ("codex_referral_eligibility", json!({})),
        ("codex_referral_tracking", json!({})),
        (
            "codex_referral_send",
            json!({"emails": ["recipient@example.com"]}),
        ),
        ("codex_banked_reset_status", json!({})),
        (
            "codex_banked_reset_consume",
            json!({"creditId": "credit-a"}),
        ),
    ] {
        body["providerId"] = json!("missing-provider");
        let response = app
            .clone()
            .oneshot(json_request(
                Method::POST,
                &format!("/web-api/invoke/{command}"),
                body,
                Some(&token),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{command}");
        assert_eq!(
            json_body(response).await["error"],
            "expectedRevision is required",
            "{command}"
        );
    }
}

#[tokio::test]
async fn codex_banked_reset_rejects_inactive_accounts_and_replays_before_oauth_refresh() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "banked-reset-codex-a",
                ProviderType::CodexOAuth,
            ));
            let mut active = test_account_input("banked-reset-codex-b", ProviderType::CodexOAuth);
            active.profile = Some(json!({
                "verifiedOpenAiClaims": {"subject":"subject-b","chatgpt_account_id":"workspace-b"},
                "codexWorkspaceProvenance": {"workspaceId":"workspace-b","source":"test_fixture"}
            }));
            active.expires_at = Some(chrono::Utc::now().timestamp_millis() + 86_400_000);
            accounts.upsert(active);
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    // This contract counts account-operation I/O. Setup must not start an
    // unrelated Router tunnel using the same HTTP client after it returns.
    tokenswitch_client::setup::complete_setup(
        &state,
        serde_json::from_value(json!({
            "password":"password123", "ownerEmail":"owner@example.com",
            "routerUrl":"http://127.0.0.1:9", "clientTunnelSubdomain":"ownerabcde",
            "options":{"allowOffline":true}
        }))
        .unwrap(),
        tokenswitch_client::setup::SetupExecution {
            start_client_tunnel: false,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let login = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method":"password","password":"password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let token = json_body(login).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let proxy_url = format!("http://{}", listener.local_addr().unwrap());
    let outbound_requests = Arc::new(AtomicUsize::new(0));
    let observed_requests = Arc::clone(&outbound_requests);
    let request_lines = Arc::new(Mutex::new(Vec::new()));
    let observed_lines = Arc::clone(&request_lines);
    let proxy_task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            observed_requests.fetch_add(1, Ordering::SeqCst);
            let mut request = [0_u8; 2_048];
            let read = socket.read(&mut request).await.unwrap_or_default();
            observed_lines.lock().unwrap().push(
                String::from_utf8_lossy(&request[..read])
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_string(),
            );
            let _ = socket
                .write_all(
                    b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                )
                .await;
        }
    });
    *state.http_client.write().await = reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(proxy_url).unwrap())
        .build()
        .unwrap();

    let needs_selection = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/codex_banked_reset_consume",
            json!({"creditId": "credit-a"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(needs_selection.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(needs_selection).await["code"],
        "tokenswitch_codex_inactive_account"
    );

    state
        .mutate_accounts_immediate(|accounts| {
            accounts.select_active_codex_oauth_account("banked-reset-codex-b")
        })
        .await
        .unwrap()
        .unwrap();

    for uri in [
        "/web-api/invoke/codex_banked_reset_consume",
        "/api/accounts/banked-reset-codex-a/refresh",
    ] {
        let body = if uri.contains("banked_reset") {
            json!({
                "accountId": "banked-reset-codex-a",
                "creditId": "credit-a"
            })
        } else {
            Value::Null
        };
        let response = app
            .clone()
            .oneshot(json_request(Method::POST, uri, body, Some(&token)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT, "{uri}");
        assert_eq!(
            json_body(response).await["code"],
            "tokenswitch_codex_inactive_account",
            "{uri}"
        );
    }

    assert_eq!(
        outbound_requests.load(Ordering::SeqCst),
        0,
        "observed targets: {:?}",
        request_lines.lock().unwrap()
    );
    let consume = |body| {
        json_request(
            Method::POST,
            "/web-api/invoke/codex_banked_reset_consume",
            body,
            Some(&token),
        )
    };
    let first = app
        .clone()
        .oneshot(consume(json!({
            "creditId":"credit-b","operationId":"first-credit"
        })))
        .await
        .unwrap();
    let status = first.status();
    let receipt = json_body(first).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["operationStatus"], "unknown");
    let attempted = outbound_requests.load(Ordering::SeqCst);
    assert!(attempted > 0);
    state
        .mutate_accounts_immediate(|accounts| {
            accounts
                .accounts
                .iter_mut()
                .find(|a| a.id == "banked-reset-codex-b")
                .unwrap()
                .expires_at = Some(1);
        })
        .await
        .unwrap();
    // A named voucher also replays when an older client omits the operation id.
    let replay = app
        .oneshot(consume(json!({"creditId":"credit-b"})))
        .await
        .unwrap();
    assert_eq!(replay.status(), StatusCode::OK);
    let replay = json_body(replay).await;
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["operationId"], "first-credit");
    assert_eq!(replay["redeemRequestId"], receipt["redeemRequestId"]);
    assert_eq!(replay["operationStatus"], receipt["operationStatus"]);
    assert_eq!(outbound_requests.load(Ordering::SeqCst), attempted);
    proxy_task.abort();
}

#[tokio::test]
async fn models_routes_dispatch_codex_manifest_only_for_codex_client_requests() {
    let state = test_state();
    upsert_shared_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "models-dispatch-codex".to_string(),
            name: "Models Dispatch Codex".to_string(),
            settings_config: json!({
                "env": {"OPENAI_API_KEY": "sk-test"},
                "models": ["gpt-5.5"]
            }),
            category: None,
            meta: None,
            extra: Default::default(),
        },
    )
    .await;
    let app = app_router(state);

    for (index, path) in ["/v1/models", "/models"].into_iter().enumerate() {
        let response = app
            .clone()
            .oneshot(
                provider_share_request(
                    json_request(Method::GET, path, Value::Null, None),
                    AppKind::Codex,
                    "models-dispatch-codex",
                    &format!("models-list-{index}"),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(json_body(response).await["object"], "list", "{path}");
    }

    for (index, path) in [
        "/v1/models?client_version=0.144.1",
        "/models?client_version=0.144.1",
        "/backend-api/codex/models?client_version=0.144.1",
    ]
    .into_iter()
    .enumerate()
    {
        let response = app
            .clone()
            .oneshot(
                provider_share_request(
                    json_request(Method::GET, path, Value::Null, None),
                    AppKind::Codex,
                    "models-dispatch-codex",
                    &format!("models-manifest-{index}"),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
    }
}

#[tokio::test]
async fn account_delete_preview_blocks_bound_account() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "bound-claude-account",
                ProviderType::ClaudeOAuth,
            ));
        })
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/from-preset",
            json!({
                "app": "claude",
                "profileId": "claude.official_oauth",
                "clientRequestId": "bound-account-provider-create",
                "accountId": "bound-claude-account"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);

    let preview = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/accounts/bound-claude-account/delete-preview",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json_body(preview).await;
    assert_eq!(preview["preview"]["blocked"], true);
    assert_eq!(preview["preview"]["providerKeys"][0]["app"], "claude");

    let response = app
        .oneshot(json_request(
            Method::DELETE,
            "/api/accounts/bound-claude-account",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_account_in_use"
    );
    assert!(state
        .accounts_snapshot()
        .await
        .accounts
        .iter()
        .any(|account| account.id == "bound-claude-account"));
}

#[tokio::test]
async fn share_delete_returns_conflict_until_in_flight_request_finishes() {
    let state = test_state();
    let share = state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "share-in-flight-delete",
                    "provider-before-delete",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    let (_invocation, guard) = state
        .validate_and_acquire_share_invocation(
            &share.id,
            AppKind::Codex,
            Some("owner@example.com"),
            1,
        )
        .await
        .unwrap();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let blocked = app
        .clone()
        .oneshot(json_request(
            Method::DELETE,
            "/api/shares/share-in-flight-delete",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(blocked).await["code"],
        "tokenswitch_share_in_flight"
    );

    state
        .record_share_invocation_result(&share.id, Some("owner@example.com"), 41, 1)
        .await;
    drop(guard);
    let deleted = app
        .oneshot(json_request(
            Method::DELETE,
            "/api/shares/share-in-flight-delete",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::OK);
    assert_eq!(json_body(deleted).await["deleted"], true);

    let recreated = state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "share-in-flight-delete",
                    "provider-after-delete",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    assert_eq!(recreated.requests_count, 0);
    assert_eq!(recreated.tokens_used, 0);
}

#[tokio::test]
async fn provider_import_requires_preview_and_applies_atomically_without_secret_echo() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let provider = json!({
        "app": "claude",
        "provider": {
            "id": "import-provider",
            "name": "Imported Provider",
            "settingsConfig": {
                "env": {
                    "ANTHROPIC_BASE_URL": "https://example.com",
                    "ANTHROPIC_AUTH_TOKEN": "import-secret",
                    "ANTHROPIC_MODEL": "claude-sonnet-4-5"
                }
            }
        }
    });

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/import",
            json!({"mode": "preview", "providers": [provider.clone()]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let preview = json_body(response).await;
    assert_eq!(preview["imported"], 0);
    assert_eq!(preview["preview"]["createCount"], 1);
    assert_eq!(preview["preview"]["updateCount"], 0);
    assert!(providers_snapshot(&state).await.providers.is_empty());
    assert!(!serde_json::to_string(&preview)
        .unwrap()
        .contains("import-secret"));
    let preview_token = preview["preview"]["previewToken"]
        .as_str()
        .unwrap()
        .to_string();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/import",
            json!({
                "mode": "apply",
                "previewToken": preview_token,
                "providers": [provider.clone()]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let applied = json_body(response).await;
    assert_eq!(applied["imported"], 1);
    assert!(!serde_json::to_string(&applied)
        .unwrap()
        .contains("import-secret"));
    let stored = providers_snapshot(&state).await;
    assert_eq!(stored.providers.len(), 1);
    assert_eq!(
        stored.providers[0].provider.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"],
        json!("__TOKENSWITCH_SECRET_KEEP__")
    );
    assert_eq!(stored.providers[0].resource.credential_generation, 1);
    assert!(stored.storage_status().committed_credentials_encrypted);

    let stale = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/providers/import",
            json!({
                "mode": "apply",
                "previewToken": preview["preview"]["previewToken"],
                "providers": [provider]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(stale).await["code"],
        "tokenswitch_provider_import_conflict"
    );

    let duplicate = app
        .oneshot(json_request(
            Method::POST,
            "/api/providers/import",
            json!({
                "mode": "preview",
                "providers": [
                    {
                        "app": "codex",
                        "provider": {"id": "duplicate", "name": "First", "settingsConfig": {}}
                    },
                    {
                        "app": "codex",
                        "provider": {"id": "duplicate", "name": "Second", "settingsConfig": {}}
                    }
                ]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    assert_eq!(providers_snapshot(&state).await.providers.len(), 1);
}

#[tokio::test]
async fn admin_logs_tail_honors_api_management_gate() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let disabled = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/admin/logs/tail",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(disabled.status(), StatusCode::FORBIDDEN);

    let saved = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/set_api_management",
            json!({
                "config": {
                    "diagnosticsEnabled": true,
                    "logEnabled": true,
                    "restartEnabled": false,
                    "upgradeEnabled": false,
                    "logTailLines": 25
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);

    let enabled = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/admin/logs/tail?lines=5",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(enabled.status(), StatusCode::OK);
    let body = json_body(enabled).await;
    assert!(body["lines"].as_u64().is_some());
    assert!(body["lines"].as_u64().unwrap() <= 5);
    assert!(body["content"].is_string());
    assert!(body["path"].is_string());
    assert!(body["source"].is_string());
}

#[tokio::test]
async fn debug_api_uses_scoped_expiring_token_without_admin_session() {
    let state = test_state();
    let app = app_router(state);
    let admin_token = setup_and_login(&app).await;

    let configured = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/set_api_management",
            json!({
                "config": {
                    "diagnosticsEnabled": true,
                    "logEnabled": true,
                    "restartEnabled": false,
                    "upgradeEnabled": false,
                    "logTailLines": 10
                }
            }),
            Some(&admin_token),
        ))
        .await
        .unwrap();
    assert_eq!(configured.status(), StatusCode::OK);

    let generated = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/generate_debug_token",
            json!({ "ttlHours": 1 }),
            Some(&admin_token),
        ))
        .await
        .unwrap();
    assert_eq!(generated.status(), StatusCode::OK);
    let debug_token = json_body(generated).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let anonymous = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/debug/runtime",
            json!(null),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    let runtime = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/debug/runtime",
            json!(null),
            Some(&debug_token),
        ))
        .await
        .unwrap();
    assert_eq!(runtime.status(), StatusCode::OK);
    assert_eq!(
        json_body(runtime).await["processId"].as_u64(),
        Some(std::process::id() as u64)
    );

    let revoked = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/revoke_debug_token",
            json!({}),
            Some(&admin_token),
        ))
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::OK);

    let after_revoke = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/debug/runtime",
            json!(null),
            Some(&debug_token),
        ))
        .await
        .unwrap();
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn client_web_streams_require_authorization_headers() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let query_token = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            &format!("/web-api/events?token={token}"),
            json!(null),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(query_token.status(), StatusCode::UNAUTHORIZED);

    let authorized = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/web-api/events",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(authorized.status(), StatusCode::OK);

    let upgrade_status = app
        .oneshot(json_request(
            Method::GET,
            "/web-api/admin/upgrade/status?taskId=missing",
            json!(null),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(upgrade_status.status(), StatusCode::NOT_FOUND);
}

fn test_state() -> ServerState {
    test_state_with_host(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

fn unique_test_state_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let sequence = TEST_STATE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{sequence}", std::process::id())
}

fn test_state_with_cursor_api_key_verifier() -> ServerState {
    let suffix = unique_test_state_suffix();
    let config_dir =
        std::env::temp_dir().join(format!("tokenswitch-client-http-cursor-test-{suffix}"));
    let config = tokenswitch_client::domain::settings::config::ServerConfig::empty();
    config.save(&config_dir).unwrap();
    let log_capture = Arc::new(tokenswitch_client::logging::LogCapture::new(
        tokenswitch_client::logging::RING_BUFFER_CAPACITY,
    ));
    ServerStateInner::load_with_cursor_api_key_verifier(
        Cli {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            config_dir: Some(config_dir),
            web_dist_dir: None,
            log_level: "warn".to_string(),
            command: None,
        },
        log_capture,
        Arc::new(AcceptCursorApiKeyVerifier),
    )
    .unwrap()
}

fn test_state_with_host(host: IpAddr) -> ServerState {
    test_state_with_store_authority(host, false)
}

fn committed_test_state() -> ServerState {
    test_state_with_store_authority(IpAddr::V4(Ipv4Addr::LOCALHOST), true)
}

fn test_state_with_store_authority(host: IpAddr, committed: bool) -> ServerState {
    let suffix = unique_test_state_suffix();
    let config_dir = std::env::temp_dir().join(format!("tokenswitch-client-http-test-{suffix}"));
    let config = tokenswitch_client::domain::settings::config::ServerConfig::empty();
    config.save(&config_dir).unwrap();
    if committed {
        // New Shares use v13 and persist execution evidence, including text-only
        // attempts. Exercise the normal startup activation flow without changing
        // the process-wide fresh-install flag or older persistence fixtures.
        std::fs::write(
            config_dir.join("server-store-activation-request.json"),
            serde_json::to_vec(&json!({
                "status": "pending",
                "requestedAtMs": now_ms(),
                "requestedBy": "api-contract-fixture"
            }))
            .unwrap(),
        )
        .unwrap();
    }
    let state = load_test_state(host, config_dir);
    if committed {
        let marker: Value = serde_json::from_slice(
            &std::fs::read(state.config_dir.join("server-store-migration.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(marker["authority"], "committed");
    }
    state
}

fn load_test_state(host: IpAddr, config_dir: std::path::PathBuf) -> ServerState {
    ServerStateInner::load(
        Cli {
            host,
            port: 0,
            config_dir: Some(config_dir),
            web_dist_dir: None,
            log_level: "warn".to_string(),
            command: None,
        },
        Arc::new(tokenswitch_client::logging::LogCapture::new(
            tokenswitch_client::logging::RING_BUFFER_CAPACITY,
        )),
    )
    .unwrap()
}

fn test_state_with_external_web_dist() -> ServerState {
    let suffix = unique_test_state_suffix();
    let root = std::env::temp_dir().join(format!("tokenswitch-client-http-external-{suffix}"));
    let web_dist = root.join("web-dist");
    std::fs::create_dir_all(&web_dist).unwrap();
    let log_capture = Arc::new(tokenswitch_client::logging::LogCapture::new(
        tokenswitch_client::logging::RING_BUFFER_CAPACITY,
    ));
    ServerStateInner::load(
        Cli {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            config_dir: Some(root.join("config")),
            web_dist_dir: Some(web_dist),
            log_level: "warn".to_string(),
            command: None,
        },
        log_capture,
    )
    .unwrap()
}

async fn setup_and_login(app: &Router) -> String {
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/setup",
            json!({
                "password": "password123",
                "ownerEmail": "owner@example.com",
                "routerUrl": "http://127.0.0.1:9",
                "clientTunnelSubdomain": "ownerabcde",
                "options": { "allowOffline": true }
            }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    login_test_admin(app).await
}

async fn login_test_admin(app: &Router) -> String {
    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    json_body(response).await["token"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn managed_auth_manual_subscription_expiry_updates_account_and_share_metadata() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-claude-expiry",
                ProviderType::ClaudeOAuth,
            ));
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-expiry-provider".to_string(),
            name: "Claude Expiry Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("claude_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("claude_oauth".to_string()),
                    account_id: Some("acct-claude-expiry".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let mut share_input = test_share_input(
        "share-claude-expiry",
        "claude-expiry-provider",
        ProviderType::ClaudeOAuth,
    );
    share_input.app = AppKind::Claude;
    let share = state
        .mutate_shares_immediate(|shares| shares.upsert(share_input).unwrap())
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-expiry",
                "expiresAt": "2026-08-17T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert_eq!(
        account["subscriptionExpiry"]["capability"],
        "manual_required"
    );
    assert_eq!(account["subscriptionExpiry"]["source"], "manual");
    assert_eq!(
        account["subscriptionExpiry"]["manualExpiresAt"],
        "2026-08-17T00:00:00.000Z"
    );
    assert_eq!(
        account["subscriptionExpiry"]["effectiveExpiresAt"],
        "2026-08-17T00:00:00.000Z"
    );
    assert_eq!(account["subscriptionExpiry"]["kind"], "billing_period");
    let stored = state
        .find_account_by_id("acct-claude-expiry")
        .await
        .unwrap();
    assert_eq!(
        stored.manual_subscription_expires_at_ms,
        Some(1_786_924_800_000)
    );
    assert!(stored
        .manual_subscription_expiry_updated_at_ms
        .is_some_and(|value| value > 0));
    let updated_share = state
        .mutate_shares(|shares| shares.get("share-claude-expiry").cloned().unwrap())
        .await;
    assert!(updated_share.config_revision > share.config_revision);
    assert!(updated_share.router_synced_revision < updated_share.config_revision);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-expiry",
                "expiresAt": "2026-08-17T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let unchanged_revision = state
        .mutate_shares(|shares| shares.get("share-claude-expiry").unwrap().config_revision)
        .await;
    assert_eq!(unchanged_revision, updated_share.config_revision);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-expiry",
                "expiresAt": null
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert!(account["subscriptionExpiry"]["manualExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["effectiveExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["source"].is_null());

    let response = app_router(state.clone())
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-expiry",
                "expiresAt": "2020-01-01T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert_eq!(
        account["subscriptionExpiry"]["effectiveExpiresAt"],
        "2020-01-01T00:00:00.000Z"
    );
}

#[tokio::test]
async fn managed_auth_recurring_subscription_expiry_rule_is_validated_and_synced() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-claude-recurring",
                ProviderType::ClaudeOAuth,
            ));
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-recurring-provider".to_string(),
            name: "Claude Recurring Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("claude_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("claude_oauth".to_string()),
                    account_id: Some("acct-claude-recurring".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let mut share_input = test_share_input(
        "share-claude-recurring",
        "claude-recurring-provider",
        ProviderType::ClaudeOAuth,
    );
    share_input.app = AppKind::Claude;
    let initial_share = state
        .mutate_shares_immediate(|shares| shares.upsert(share_input).unwrap())
        .await
        .unwrap();
    let rule = json!({
        "cadence": "monthly",
        "month": null,
        "day": 10,
        "timeZone": "Asia/Shanghai"
    });

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_subscription_expiry_rule",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-recurring",
                "rule": rule.clone()
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert_eq!(account["subscriptionExpiry"]["source"], "recurring_rule");
    assert_eq!(
        account["subscriptionExpiry"]["kind"],
        "recurring_billing_period"
    );
    assert_eq!(account["subscriptionExpiry"]["rule"]["cadence"], "monthly");
    assert!(account["subscriptionExpiry"]["rule"]["month"].is_null());
    assert_eq!(account["subscriptionExpiry"]["rule"]["day"], 10);
    assert_eq!(
        account["subscriptionExpiry"]["rule"]["timeZone"],
        "Asia/Shanghai"
    );
    assert_eq!(
        account["subscriptionExpiry"]["ruleNextExpiresAt"],
        account["subscriptionExpiry"]["effectiveExpiresAt"]
    );
    assert!(account["subscriptionExpiry"]["automaticExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["legacyManualExpiresAt"].is_null());
    let stored = state
        .find_account_by_id("acct-claude-recurring")
        .await
        .unwrap();
    assert!(stored.manual_subscription_expiry_rule.is_some());
    assert!(stored.manual_subscription_expires_at_ms.is_none());
    let updated_share = state
        .mutate_shares(|shares| shares.get("share-claude-recurring").cloned().unwrap())
        .await;
    assert!(updated_share.config_revision > initial_share.config_revision);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_subscription_expiry_rule",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-recurring",
                "rule": rule
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let unchanged_revision = state
        .mutate_shares(|shares| {
            shares
                .get("share-claude-recurring")
                .unwrap()
                .config_revision
        })
        .await;
    assert_eq!(unchanged_revision, updated_share.config_revision);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_subscription_expiry_rule",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-recurring",
                "rule": {
                    "cadence": "monthly",
                    "month": 7,
                    "day": 10,
                    "timeZone": "Asia/Shanghai"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_subscription_expiry_rule",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-recurring",
                "rule": null
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert!(account["subscriptionExpiry"]["rule"].is_null());
    assert!(account["subscriptionExpiry"]["effectiveExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["source"].is_null());
}

#[tokio::test]
async fn managed_auth_grok_manual_subscription_expiry_is_available_as_fallback() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-grok-expiry",
                ProviderType::GrokOAuth,
            ));
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "grok-expiry-provider".to_string(),
            name: "Grok Expiry Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("grok_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("grok_oauth".to_string()),
                    account_id: Some("acct-grok-expiry".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let mut share_input = test_share_input(
        "share-grok-expiry",
        "grok-expiry-provider",
        ProviderType::GrokOAuth,
    );
    share_input.app = AppKind::Claude;
    let initial_share = state
        .mutate_shares_immediate(|shares| shares.upsert(share_input).unwrap())
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "grok_oauth",
                "accountId": "acct-grok-expiry",
                "expiresAt": "2026-08-14T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert_eq!(
        account["subscriptionExpiry"]["capability"],
        "automatic_or_manual"
    );
    assert_eq!(account["subscriptionExpiry"]["source"], "manual");
    assert_eq!(
        account["subscriptionExpiry"]["manualExpiresAt"],
        "2026-08-14T00:00:00.000Z"
    );
    assert_eq!(
        account["subscriptionExpiry"]["effectiveExpiresAt"],
        "2026-08-14T00:00:00.000Z"
    );
    assert_eq!(account["subscriptionExpiry"]["kind"], "billing_period");
    let updated_share = state
        .mutate_shares(|shares| shares.get("share-grok-expiry").cloned().unwrap())
        .await;
    assert!(updated_share.config_revision > initial_share.config_revision);
    assert!(updated_share.router_synced_revision < updated_share.config_revision);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "grok_oauth",
                "accountId": "acct-grok-expiry",
                "expiresAt": null
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert!(account["subscriptionExpiry"]["manualExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["effectiveExpiresAt"].is_null());
    assert!(account["subscriptionExpiry"]["source"].is_null());
    let cleared_share = state
        .mutate_shares(|shares| shares.get("share-grok-expiry").cloned().unwrap())
        .await;
    assert!(cleared_share.config_revision > updated_share.config_revision);
}

#[tokio::test]
async fn managed_auth_list_accounts_returns_sanitized_subscription_views() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            let mut input = test_account_input("acct-claude-sanitized", ProviderType::ClaudeOAuth);
            input.id_token = Some("id-token-secret".to_string());
            input.api_key = Some("api-key-secret".to_string());
            input.subscription_level = Some("Claude Max 20x".to_string());
            input.raw = Some(json!({"secret": "raw-secret"}));
            accounts.upsert(input);
        })
        .await
        .unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_list_accounts",
            json!({"authProvider": "claude_oauth"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let accounts = json_body(response).await;
    let account = &accounts.as_array().unwrap()[0];
    assert_eq!(account["id"], "acct-claude-sanitized");
    assert_eq!(account["subscriptionLevel"], "Claude Max 20x");
    assert_eq!(
        account["subscriptionExpiry"]["capability"],
        "manual_required"
    );
    for sensitive_key in [
        "accessToken",
        "refreshToken",
        "idToken",
        "apiKey",
        "raw",
        "profile",
        "extraHeaders",
    ] {
        assert!(
            account.get(sensitive_key).is_none(),
            "leaked {sensitive_key}"
        );
    }
    let body = account.to_string();
    for secret in [
        "access-token",
        "refresh-token",
        "id-token-secret",
        "api-key-secret",
        "raw-secret",
    ] {
        assert!(!body.contains(secret), "leaked secret value");
    }
}

#[tokio::test]
async fn account_control_api_returns_public_views_without_credentials() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            let mut input = test_account_input("acct-public-view", ProviderType::ClaudeOAuth);
            input.id_token = Some("id-token-canary".to_string());
            input.api_key = Some("api-key-canary".to_string());
            input.extra_headers = Some(BTreeMap::from([(
                "x-secret".to_string(),
                "header-canary".to_string(),
            )]));
            input.profile = Some(json!({"identity": "profile-canary"}));
            input.raw = Some(json!({"upstream": "raw-canary"}));
            input.last_refresh_error = Some("refresh-error-canary".to_string());
            accounts.upsert(input);
        })
        .await
        .unwrap();

    for uri in ["/api/accounts", "/api/accounts/acct-public-view/quota"] {
        let response = app
            .clone()
            .oneshot(json_request(Method::GET, uri, Value::Null, Some(&token)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = json_body(response).await;
        let account = if uri == "/api/accounts" {
            &body["accounts"][0]
        } else {
            &body["account"]
        };
        assert_eq!(account["id"], "acct-public-view");
        assert_eq!(account["hasAccessToken"], true);
        assert_eq!(account["hasRefreshToken"], true);
        assert_eq!(account["hasIdToken"], true);
        assert_eq!(account["hasApiKey"], true);
        assert_eq!(account["hasExtraHeaders"], true);
        assert_eq!(account["hasProfile"], true);
        assert_eq!(account["hasRaw"], true);
        assert_eq!(account["hasRefreshError"], true);
        for sensitive_key in [
            "accessToken",
            "refreshToken",
            "idToken",
            "apiKey",
            "extraHeaders",
            "profile",
            "raw",
            "lastRefreshError",
        ] {
            assert!(
                account.get(sensitive_key).is_none(),
                "leaked {sensitive_key}"
            );
        }
        let serialized = body.to_string();
        for canary in [
            "access-token",
            "refresh-token",
            "id-token-canary",
            "api-key-canary",
            "header-canary",
            "profile-canary",
            "raw-canary",
            "refresh-error-canary",
        ] {
            assert!(!serialized.contains(canary), "leaked {canary} from {uri}");
        }
    }

    let response = app
        .oneshot(json_request(
            Method::GET,
            "/api/accounts/acct-public-view/claude/credentials",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn deepseek_account_write_paths_reject_missing_access_token_without_mutation() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    let missing_create = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/accounts",
            json!({
                "id": "deepseek-missing-token",
                "providerType": "deepseek_account",
                "email": "missing@example.com"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(missing_create.status(), StatusCode::BAD_REQUEST);
    assert!(json_body(missing_create).await["error"]
        .as_str()
        .is_some_and(|message| message.contains("non-empty accessToken")));
    assert!(state.accounts_snapshot().await.accounts.is_empty());

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/deepseek_account_add",
            json!({
                "accessToken": "deepseek-shim-token",
                "email": "deepseek@example.com"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let account_id = json_body(created).await["id"]
        .as_str()
        .expect("deepseek shim account id")
        .to_string();

    let missing_update = app
        .oneshot(json_request(
            Method::POST,
            "/api/accounts",
            json!({
                "id": account_id,
                "providerType": "deepseek_account",
                "email": "changed@example.com"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(missing_update.status(), StatusCode::BAD_REQUEST);
    assert!(json_body(missing_update).await["error"]
        .as_str()
        .is_some_and(|message| message.contains("non-empty accessToken")));

    let accounts = state.accounts_snapshot().await;
    assert_eq!(accounts.accounts.len(), 1);
    assert_eq!(accounts.accounts[0].id, account_id);
    assert_eq!(
        accounts.accounts[0].access_token.as_deref(),
        Some("deepseek-shim-token")
    );
    assert_eq!(
        accounts.accounts[0].email.as_deref(),
        Some("deepseek@example.com")
    );
}

#[tokio::test]
async fn managed_oauth_quota_rejects_cross_provider_account_binding() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-codex-cross-binding",
                ProviderType::CodexOAuth,
            ));
        })
        .await
        .unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_cached_oauth_quota",
            json!({
                "authProvider": "grok_oauth",
                "accountId": "acct-codex-cross-binding"
            }),
            Some(&token),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert!(body["error"]
        .as_str()
        .is_some_and(|message| message.contains("account does not belong to grok_oauth")));
}

#[tokio::test]
async fn managed_oauth_quota_rejects_stale_auth_identity_generation() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-codex-stale-quota",
                ProviderType::CodexOAuth,
            ));
        })
        .await
        .unwrap();
    let generation = state
        .find_account_by_id("acct-codex-stale-quota")
        .await
        .unwrap()
        .auth_identity_generation;

    let stale = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_cached_oauth_quota",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-stale-quota",
                "authIdentityGeneration": generation.saturating_add(1)
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);

    let current = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_cached_oauth_quota",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-stale-quota",
                "authIdentityGeneration": generation
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(current.status(), StatusCode::OK);
    let current = json_body(current).await;
    assert_eq!(current["accountId"], "acct-codex-stale-quota");
    assert_eq!(current["authIdentityGeneration"], generation);
}

#[tokio::test]
async fn managed_oauth_manual_refresh_defaults_to_forcing_the_upstream_strategy() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let previous_refresh_at = now_ms() as i64 - 60_000;
    let cooldown_until = now_ms() as i64 + 600_000;
    state
        .mutate_accounts_immediate(|accounts| {
            let mut input =
                test_account_input("acct-cursor-manual-refresh", ProviderType::CursorOAuth);
            input.access_token = None;
            input.refresh_token = None;
            input.api_key = Some("legacy-import-fixture".to_string());
            input.raw = Some(json!({
                "billingOrQuotaSnapshot": {
                    "stripeStatus": {"membershipType": "pro_plus"},
                    "currentPeriodUsage": {
                        "billingCycleEnd": 1_800_000_000_000i64,
                        "planUsage": {
                            "limit": 2000.0,
                            "used": 500.0,
                            "totalPercentUsed": 25.0
                        }
                    }
                }
            }));
            input.quota = Some(AccountQuota::default());
            input.quota_refreshed_at = Some(previous_refresh_at);
            input.quota_next_refresh_at = Some(cooldown_until);
            accounts.upsert(input);
        })
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/refresh_oauth_quota",
            json!({
                "authProvider": "cursor_oauth",
                "accountId": "acct-cursor-manual-refresh",
                "force": false
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cached = json_body(response).await;
    assert_eq!(cached["refreshedAt"].as_i64(), Some(previous_refresh_at));

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/refresh_oauth_quota",
            json!({
                "authProvider": "cursor_oauth",
                "accountId": "acct-cursor-manual-refresh"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let refreshed = json_body(response).await;
    assert_eq!(refreshed["source"], "refresh");
    assert!(refreshed["refreshedAt"]
        .as_i64()
        .is_some_and(|value| value > previous_refresh_at));
    assert_eq!(refreshed["quota"]["credentialMessage"], "Cursor Pro+");
    assert_eq!(refreshed["quota"]["tiers"][0]["utilization"], 25.0);
}

#[tokio::test]
async fn managed_auth_manual_subscription_expiry_rejects_non_manual_accounts() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-codex-expiry",
                ProviderType::CodexOAuth,
            ));
            accounts.upsert(test_account_input(
                "acct-cursor-expiry",
                ProviderType::CursorOAuth,
            ));
        })
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-expiry",
                "expiresAt": "2026-08-17T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(json_body(response).await["error"]
        .as_str()
        .unwrap()
        .contains("not supported"));

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_manual_subscription_expiry",
            json!({
                "authProvider": "cursor_oauth",
                "accountId": "acct-cursor-expiry",
                "expiresAt": "2026-08-17T00:00:00Z"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(json_body(response).await["error"]
        .as_str()
        .unwrap()
        .contains("not supported"));
}

#[tokio::test]
async fn oauth_share_requires_an_explicit_provider_account_binding() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    upsert_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-unbound".to_string(),
            name: "claude-unbound".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("claude_oauth".to_string()),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "share-claude-unbound",
                "app": "claude",
                "providerId": "claude-unbound",
                "providerType": "claude_oauth",
                "enabled": false,
                "status": "paused"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(response).await["code"],
        "tokenswitch_share_binding_integrity_failed"
    );
    assert!(
        state
            .mutate_shares(|shares| shares.get("share-claude-unbound").is_none())
            .await
    );
}

#[tokio::test]
async fn managed_auth_account_removal_does_not_refresh_unbound_provider_shares() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-claude-removed",
                ProviderType::ClaudeOAuth,
            ));
            accounts
                .set_manual_subscription_expiry(
                    "acct-claude-removed",
                    Some(1_786_924_800_000),
                    1_700_000_000_000,
                )
                .unwrap();
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Claude,
        Provider {
            id: "claude-remove-default".to_string(),
            name: "claude-remove-default".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("claude_oauth".to_string()),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let mut share_input = test_share_input(
        "share-claude-remove-default",
        "claude-remove-default",
        ProviderType::ClaudeOAuth,
    );
    share_input.app = AppKind::Claude;
    state
        .mutate_shares_immediate(|shares| shares.upsert(share_input).unwrap())
        .await
        .unwrap();
    let revision_before = state
        .mutate_shares(|shares| {
            shares
                .get("share-claude-remove-default")
                .unwrap()
                .config_revision
        })
        .await;

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_remove_account",
            json!({
                "authProvider": "claude_oauth",
                "accountId": "acct-claude-removed"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(state
        .find_account_by_id("acct-claude-removed")
        .await
        .is_none());
    let revision_after = state
        .mutate_shares(|shares| {
            shares
                .get("share-claude-remove-default")
                .unwrap()
                .config_revision
        })
        .await;
    assert_eq!(revision_after, revision_before);
}

#[tokio::test]
async fn account_runtime_metadata_refreshes_share_only_when_effective_value_changes() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-codex-auto-expiry",
                ProviderType::CodexOAuth,
            ));
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-auto-expiry-provider".to_string(),
            name: "Codex Auto Expiry Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("codex_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("codex_oauth".to_string()),
                    account_id: Some("acct-codex-auto-expiry".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let share = state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "share-codex-auto-expiry",
                    "codex-auto-expiry-provider",
                    ProviderType::CodexOAuth,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    let before = state
        .find_account_by_id("acct-codex-auto-expiry")
        .await
        .unwrap();
    let after = state
        .mutate_accounts_immediate(|accounts| {
            accounts
                .mark_refresh_success(
                    "acct-codex-auto-expiry",
                    AccountRefreshUpdate {
                        quota: Some(AccountQuota {
                            success: true,
                            credential_message: None,
                            tiers: Vec::new(),
                            extra_usage: Some(json!({
                                "subscription": {
                                    "expiresAt": "2026-08-17T00:00:00Z"
                                }
                            })),
                        }),
                        ..Default::default()
                    },
                )
                .unwrap()
        })
        .await
        .unwrap();

    assert!(state
        .refresh_account_runtime_metadata_if_changed(&before, &after)
        .await
        .unwrap());
    let changed_revision = state
        .mutate_shares(|shares| {
            shares
                .get("share-codex-auto-expiry")
                .unwrap()
                .config_revision
        })
        .await;
    assert!(changed_revision > share.config_revision);

    assert!(!state
        .refresh_account_runtime_metadata_if_changed(&after, &after)
        .await
        .unwrap());
    let unchanged_revision = state
        .mutate_shares(|shares| {
            shares
                .get("share-codex-auto-expiry")
                .unwrap()
                .config_revision
        })
        .await;
    assert_eq!(unchanged_revision, changed_revision);
}

#[tokio::test]
async fn account_rate_limit_refreshes_share_once_per_block_transition() {
    let state = test_state();
    state
        .mutate_accounts_immediate(|accounts| {
            accounts.upsert(test_account_input(
                "acct-codex-rate-limit",
                ProviderType::CodexOAuth,
            ));
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-rate-limit-provider".to_string(),
            name: "Codex Rate Limit Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("codex_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("codex_oauth".to_string()),
                    account_id: Some("acct-codex-rate-limit".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let share = state
        .mutate_shares_immediate(|shares| {
            shares
                .upsert(test_share_input(
                    "share-codex-rate-limit",
                    "codex-rate-limit-provider",
                    ProviderType::CodexOAuth,
                ))
                .unwrap()
        })
        .await
        .unwrap();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .min(i64::MAX as u128) as i64;

    state
        .mark_account_rate_limited_until(
            "acct-codex-rate-limit",
            now_ms + 60_000,
            Some("first 429".to_string()),
        )
        .await
        .unwrap();
    let blocked_revision = state
        .mutate_shares(|shares| {
            shares
                .get("share-codex-rate-limit")
                .unwrap()
                .config_revision
        })
        .await;
    assert!(blocked_revision > share.config_revision);

    state
        .mark_account_rate_limited_until(
            "acct-codex-rate-limit",
            now_ms + 120_000,
            Some("concurrent 429".to_string()),
        )
        .await
        .unwrap();
    let repeated_revision = state
        .mutate_shares(|shares| {
            shares
                .get("share-codex-rate-limit")
                .unwrap()
                .config_revision
        })
        .await;
    assert_eq!(repeated_revision, blocked_revision);
}

#[tokio::test]
async fn unshared_codex_workspace_selection_repins_every_bound_provider() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            let mut input =
                test_account_input("acct-codex-workspace-unshared", ProviderType::CodexOAuth);
            input.profile = Some(json!({
                "verifiedOpenAiClaims": {
                    "subject": "codex-workspace-unshared-owner",
                    "chatgpt_account_id": "workspace-default"
                },
                "codexWorkspaceProvenance": {
                    "workspaceId": "workspace-team",
                    "source": "authenticated_discovery",
                    "verifiedAt": 123
                },
                "selectedChatgptAccountId": "workspace-default"
            }));
            accounts.upsert(input);
        })
        .await
        .unwrap();
    for provider_id in [
        "codex-workspace-unshared-primary",
        "codex-workspace-unshared-secondary",
    ] {
        let auth_identity_generation = if provider_id == "codex-workspace-unshared-secondary" {
            2
        } else {
            1
        };
        upsert_test_provider(
            &state,
            AppKind::Codex,
            Provider {
                id: provider_id.to_string(),
                name: provider_id.to_string(),
                settings_config: json!({}),
                category: None,
                meta: Some(ProviderMeta {
                    provider_type: Some("codex_oauth".to_string()),
                    auth_binding: Some(AuthBinding {
                        source: Some("managed_account".to_string()),
                        auth_provider: Some("codex_oauth".to_string()),
                        account_id: Some("acct-codex-workspace-unshared".to_string()),
                        auth_identity_generation: Some(auth_identity_generation),
                    }),
                    ..Default::default()
                }),
                extra: Default::default(),
            },
        )
        .await;
    }
    let before = providers_snapshot(&state).await;
    assert!(matches!(
        &state
            .provider_runtime_plan(AppKind::Codex, "codex-workspace-unshared-secondary")
            .await
            .unwrap()
            .auth_ref,
        tokenswitch_client::domain::providers::runtime::RuntimeAuthRef::Missing
    ));
    let before_revisions = before
        .providers
        .iter()
        .map(|provider| (provider.provider.id.clone(), provider.resource.revision))
        .collect::<BTreeMap<_, _>>();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_workspace",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-workspace-unshared",
                "workspaceId": "workspace-team"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let account = state
        .find_account_by_id("acct-codex-workspace-unshared")
        .await
        .unwrap();
    assert_eq!(account.auth_identity_generation, 2);
    assert_eq!(
        account
            .profile
            .as_ref()
            .and_then(|profile| profile["selectedChatgptAccountId"].as_str()),
        Some("workspace-team")
    );
    let providers = providers_snapshot(&state).await;
    for provider_id in [
        "codex-workspace-unshared-primary",
        "codex-workspace-unshared-secondary",
    ] {
        let provider = providers
            .providers
            .iter()
            .find(|provider| provider.provider.id == provider_id)
            .unwrap();
        assert_eq!(
            provider
                .provider
                .meta
                .as_ref()
                .and_then(|meta| meta.auth_binding.as_ref())
                .and_then(|binding| binding.auth_identity_generation),
            Some(2)
        );
        assert!(provider.resource.revision > before_revisions[provider_id]);
        let plan = state
            .provider_runtime_plan(AppKind::Codex, provider_id)
            .await
            .unwrap();
        assert!(matches!(
            &plan.auth_ref,
            tokenswitch_client::domain::providers::runtime::RuntimeAuthRef::ManagedAccount {
                account_id,
                expected_provider_type: ProviderType::CodexOAuth,
                auth_identity_generation: 2,
            } if account_id == "acct-codex-workspace-unshared"
        ));
    }
}

#[tokio::test]
async fn paused_share_codex_workspace_rebind_updates_identity_and_history() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_accounts_immediate(|accounts| {
            let mut input =
                test_account_input("acct-codex-workspace-expiry", ProviderType::CodexOAuth);
            input.profile = Some(json!({
                "verifiedOpenAiClaims": {
                    "subject": "codex-workspace-owner",
                    "chatgpt_account_id": "workspace-default"
                },
                "codexWorkspaceProvenance": {
                    "workspaceId": "workspace-team",
                    "source": "authenticated_discovery",
                    "verifiedAt": 123
                },
                "selectedChatgptAccountId": "workspace-default"
            }));
            input.quota = Some(AccountQuota {
                success: true,
                credential_message: None,
                tiers: Vec::new(),
                extra_usage: Some(json!({
                    "subscription": {
                        "expiresAt": "2026-08-17T00:00:00Z"
                    }
                })),
            });
            accounts.upsert(input);
        })
        .await
        .unwrap();
    upsert_test_provider(
        &state,
        AppKind::Codex,
        Provider {
            id: "codex-workspace-expiry-provider".to_string(),
            name: "Codex Workspace Expiry Provider".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some("codex_oauth".to_string()),
                auth_binding: Some(AuthBinding {
                    source: Some("managed_account".to_string()),
                    auth_provider: Some("codex_oauth".to_string()),
                    account_id: Some("acct-codex-workspace-expiry".to_string()),
                    auth_identity_generation: Some(1),
                }),
                ..Default::default()
            }),
            extra: Default::default(),
        },
    )
    .await;
    let share = state
        .mutate_shares_immediate(|shares| {
            let mut input = test_share_input(
                "share-codex-workspace-expiry",
                "codex-workspace-expiry-provider",
                ProviderType::CodexOAuth,
            );
            input.enabled = Some(false);
            input.status = Some("paused".to_string());
            shares.upsert(input).unwrap()
        })
        .await
        .unwrap();

    let ordinary = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_workspace",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-workspace-expiry",
                "workspaceId": "workspace-team"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(ordinary.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(ordinary).await["code"],
        "tokenswitch_codex_workspace_in_use"
    );
    assert_eq!(
        state
            .find_account_by_id("acct-codex-workspace-expiry")
            .await
            .unwrap()
            .auth_identity_generation,
        1
    );
    assert_eq!(
        state
            .mutate_shares(|shares| {
                shares
                    .get("share-codex-workspace-expiry")
                    .unwrap()
                    .config_revision
            })
            .await,
        share.config_revision
    );

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_set_workspace",
            json!({
                "authProvider": "codex_oauth",
                "accountId": "acct-codex-workspace-expiry",
                "workspaceId": "workspace-team",
                "shareId": "share-codex-workspace-expiry",
                "expectedConfigRevision": share.config_revision
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let account = json_body(response).await;
    assert!(account["subscriptionExpiry"]["effectiveExpiresAt"].is_null());
    let updated_share = state
        .mutate_shares(|shares| shares.get("share-codex-workspace-expiry").unwrap().clone())
        .await;
    assert!(updated_share.config_revision > share.config_revision);
    assert_eq!(updated_share.status, "paused");
    assert_eq!(
        updated_share
            .binding_history
            .last()
            .and_then(|item| item.change_kind.as_deref()),
        Some("subscription_identity")
    );
    let updated_account = state
        .find_account_by_id("acct-codex-workspace-expiry")
        .await
        .unwrap();
    assert_eq!(updated_account.auth_identity_generation, 2);
    let providers = providers_snapshot(&state).await;
    let provider = providers
        .providers
        .iter()
        .find(|provider| provider.provider.id == "codex-workspace-expiry-provider")
        .unwrap();
    assert_eq!(
        provider
            .provider
            .meta
            .as_ref()
            .and_then(|meta| meta.auth_binding.as_ref())
            .and_then(|binding| binding.auth_identity_generation),
        Some(2)
    );
}

#[tokio::test]
async fn share_reuse_is_explicit_and_shared_configuration_is_app_agnostic() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let router_server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .route("/v1/shares/batch-sync", post(|| async { StatusCode::OK }))
                .route(
                    "/v1/shares/runtime-refresh",
                    post(|| async { StatusCode::OK }),
                ),
        )
        .await
        .unwrap();
    });
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    configure_share_router_identity(&state).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    let identity = config.router.identity.as_mut().unwrap();
    identity.public_key = BASE64_STANDARD.encode([8_u8; 32]);
    identity.private_key = BASE64_STANDARD.encode([7_u8; 32]);
    state.replace_config(config).await.unwrap();
    state
        .mutate_providers_immediate(|providers| {
            for (provider_app, provider_id) in [
                (AppKind::Claude, "share-reuse-claude"),
                (AppKind::Codex, "share-reuse-codex-independent"),
                (AppKind::Codex, "share-reuse-codex-joined"),
            ] {
                let (provider, resource) =
                    openrouter_share_provider(provider_app, provider_id, "shared-openrouter-key");
                providers.upsert_with_resource(provider_app, provider, resource);
            }
        })
        .await
        .unwrap();

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "share-reuse-multi",
                "app": "claude",
                "providerId": "share-reuse-claude",
                "providerType": "openrouter",
                "bindings": [{
                    "app": "claude",
                    "providerId": "share-reuse-claude",
                    "providerType": "openrouter"
                }],
                "displayName": "Shared OpenRouter",
                "tunnelSubdomain": "sharereusemulti",
                "description": "created from Claude",
                "enabled": true,
                "status": "active",
                "autoStart": false,
                "tokenLimit": 123,
                "parallelLimit": 2
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await["share"].clone();
    let shared_capacity_pool_id = created["capacityPoolId"].as_str().unwrap().to_string();
    assert!(shared_capacity_pool_id.starts_with("cp_"));

    let independent = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "share-reuse-independent",
                "app": "codex",
                "providerId": "share-reuse-codex-independent",
                "providerType": "openrouter",
                "bindings": [{
                    "app": "codex",
                    "providerId": "share-reuse-codex-independent",
                    "providerType": "openrouter"
                }],
                "tunnelSubdomain": "sharereuseindependent",
                "enabled": false,
                "status": "paused"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(independent.status(), StatusCode::OK);
    let independent = json_body(independent).await["share"].clone();
    assert_eq!(
        independent["capacityPoolId"].as_str(),
        Some(shared_capacity_pool_id.as_str())
    );
    assert_ne!(independent["id"], created["id"]);

    state
        .mutate_providers_immediate(|providers| {
            let resource = providers
                .providers
                .iter()
                .find(|provider| {
                    provider.app == AppKind::Codex
                        && provider.provider.id == "share-reuse-codex-independent"
                })
                .unwrap()
                .resource
                .clone();
            let (provider, _) = openrouter_share_provider(
                AppKind::Codex,
                "share-reuse-codex-independent",
                "rotated-openrouter-key",
            );
            providers.upsert_with_resource(AppKind::Codex, provider, resource);
        })
        .await
        .unwrap();
    let rotated_independent = state
        .mutate_shares(|shares| shares.get("share-reuse-independent").unwrap().clone())
        .await;
    assert_ne!(
        rotated_independent.capacity_pool_id,
        shared_capacity_pool_id
    );

    let candidates = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/shares/reuse-candidates?app=codex&providerId=share-reuse-codex-joined",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(candidates.status(), StatusCode::OK);
    let candidates = json_body(candidates).await["candidates"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["shareId"], "share-reuse-multi");
    assert_eq!(candidates[0]["apps"], json!(["claude"]));

    let joined = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares/share-reuse-multi/bindings",
            json!({
                "app": "codex",
                "providerId": "share-reuse-codex-joined",
                "expectedConfigRevision": candidates[0]["configRevision"]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(joined.status(), StatusCode::OK);
    let joined = json_body(joined).await["share"].clone();
    assert_eq!(joined["capacityPoolId"], shared_capacity_pool_id);
    assert_eq!(joined["bindings"].as_array().unwrap().len(), 2);
    assert!(joined.get("appSettings").is_none());

    let mismatch = state
        .mutate_providers_immediate(|providers| {
            let resource = providers
                .providers
                .iter()
                .find(|provider| {
                    provider.app == AppKind::Codex
                        && provider.provider.id == "share-reuse-codex-joined"
                })
                .unwrap()
                .resource
                .clone();
            let (provider, _) = openrouter_share_provider(
                AppKind::Codex,
                "share-reuse-codex-joined",
                "different-openrouter-key",
            );
            providers.upsert_with_resource(AppKind::Codex, provider, resource);
        })
        .await
        .unwrap_err();
    assert!(
        mismatch
            .to_string()
            .contains("tokenswitch_share_credential_source_mismatch"),
        "{mismatch}"
    );

    let saved = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/save_provider_share",
            json!({
                "shareId": "share-reuse-multi",
                "expectedConfigRevision": joined["configRevision"],
                "subdomain": "sharereusemulti",
                "description": "edited from Codex",
                "freeAccess": true,
                "tokenLimit": 456,
                "parallelLimit": 3,
                "expiresAt": "2099-12-31T23:59:59Z",
                "userGrants": {
                    "friend@example.com": {
                        "email": "friend@example.com",
                        "role": "shareto",
                        "active": true,
                        "policy": {
                            "parallelLimit": 3,
                            "tokenLimit": 456,
                            "tokenPeriod": "lifetime"
                        }
                    }
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    let saved_status = saved.status();
    let saved = json_body(saved).await;
    assert_eq!(saved_status, StatusCode::OK, "{saved}");
    assert_eq!(saved["description"], "edited from Codex");
    assert_eq!(saved["tokenLimit"], 456);
    assert_eq!(saved["parallelLimit"], 3);
    assert_eq!(saved["freeAccess"], true);
    assert!(saved.get("officialPricePercent").is_none());
    assert!(saved.get("acl").is_none());
    assert!(saved["userGrants"]["friend@example.com"]["active"]
        .as_bool()
        .unwrap());
    assert!(saved.get("appSettings").is_none());
    assert!(saved.get("forSaleOfficialPricePercentByApp").is_none());

    let connect_info = app
        .clone()
        .oneshot(json_request(
            Method::GET,
            "/api/shares/share-reuse-multi/connect-info",
            Value::Null,
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(connect_info.status(), StatusCode::OK);
    let connect_info = json_body(connect_info).await;
    assert_eq!(
        connect_info["tunnelUrl"],
        "https://sharereusemulti--client-alpha.router.test"
    );
    assert!(connect_info.get("directUrl").is_none());
    assert_eq!(
        connect_info["snippets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|snippet| snippet["app"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["claude", "codex"]
    );

    let unbound = app
        .clone()
        .oneshot(share_router_request(
            Method::POST,
            "/v1beta/models/gemini-pro:generateContent",
            &["share-reuse-multi"],
            "nonce-share-reuse-unbound-gemini",
            serde_json::to_vec(&json!({
                "contents": [{"role": "user", "parts": [{"text": "ping"}]}]
            }))
            .unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(unbound.status(), StatusCode::NOT_FOUND);

    let removed = app
        .oneshot(json_request(
            Method::POST,
            "/api/shares/share-reuse-multi/bindings/remove",
            json!({
                "app": "codex",
                "providerId": "share-reuse-codex-joined",
                "expectedConfigRevision": saved["configRevision"]
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(removed.status(), StatusCode::OK);
    let removed = json_body(removed).await;
    assert_eq!(removed["deletedShare"], false);
    assert_eq!(removed["share"]["bindings"].as_array().unwrap().len(), 1);
    assert_eq!(removed["share"]["bindings"][0]["app"], "claude");
    router_server.abort();
}

#[tokio::test]
async fn oauth_share_write_contracts_allow_independent_urls_and_control_rebinding() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;

    state
        .mutate_accounts_immediate(|accounts| {
            for (account_id, subject, workspace_id) in [
                ("share-account-a", Some("shared-subject"), "workspace-one"),
                ("share-account-b", Some("shared-subject"), "workspace-one"),
                ("share-account-c", Some("distinct-subject"), "workspace-two"),
                ("share-account-unverified", None, "workspace-unverified"),
            ] {
                let mut input = test_account_input(account_id, ProviderType::CodexOAuth);
                let mut claims = json!({"chatgpt_account_id": workspace_id});
                if let Some(subject) = subject {
                    claims["subject"] = json!(subject);
                }
                input.profile = Some(json!({
                    "verifiedOpenAiClaims": claims,
                    "selectedChatgptAccountId": workspace_id
                }));
                accounts.upsert(input);
            }
        })
        .await
        .unwrap();

    for (provider_id, account_id) in [
        ("share-provider-a", "share-account-a"),
        ("share-provider-b", "share-account-b"),
        ("share-provider-d", "share-account-b"),
        ("share-provider-c", "share-account-c"),
        ("share-provider-unverified", "share-account-unverified"),
    ] {
        upsert_test_provider(
            &state,
            AppKind::Codex,
            Provider {
                id: provider_id.to_string(),
                name: provider_id.to_string(),
                settings_config: json!({}),
                category: None,
                meta: Some(ProviderMeta {
                    provider_type: Some("codex_oauth".to_string()),
                    auth_binding: Some(AuthBinding {
                        source: Some("managed_account".to_string()),
                        auth_provider: Some("codex_oauth".to_string()),
                        account_id: Some(account_id.to_string()),
                        auth_identity_generation: Some(1),
                    }),
                    ..Default::default()
                }),
                extra: Default::default(),
            },
        )
        .await;
    }

    let created = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "oauth-share-a",
                "app": "codex",
                "providerId": "share-provider-a",
                "providerType": "codex_oauth",
                "enabled": false,
                "status": "paused"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created = json_body(created).await["share"].clone();
    let original_revision = created["configRevision"].as_u64().unwrap();

    let duplicate = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "oauth-share-duplicate",
                "app": "codex",
                "providerId": "share-provider-b",
                "providerType": "codex_oauth",
                "enabled": false,
                "status": "paused"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::OK);

    let mut imported_duplicate = created.clone();
    imported_duplicate["id"] = json!("oauth-share-import-duplicate");
    imported_duplicate["providerId"] = json!("share-provider-d");
    imported_duplicate["bindings"][0]["providerId"] = json!("share-provider-d");
    imported_duplicate["tunnelSubdomain"] = json!("oauthimportduplicate");
    let duplicate_import = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares/import",
            json!({"shares": [imported_duplicate]}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(duplicate_import.status(), StatusCode::OK);
    assert_eq!(json_body(duplicate_import).await["imported"], 1);

    let unverified = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "oauth-share-unverified",
                "app": "codex",
                "providerId": "share-provider-unverified",
                "providerType": "codex_oauth",
                "enabled": false,
                "status": "paused"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(unverified.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json_body(unverified).await["code"],
        "tokenswitch_subscription_identity_unverified"
    );

    let ordinary_rebind = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares",
            json!({
                "id": "oauth-share-a",
                "app": "codex",
                "providerId": "share-provider-c",
                "providerType": "codex_oauth",
                "enabled": false,
                "status": "paused",
                "expectedConfigRevision": original_revision
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(ordinary_rebind.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(ordinary_rebind).await["code"],
        "tokenswitch_share_binding_immutable"
    );

    let rebound = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/shares/oauth-share-a/binding",
            json!({
                "providerId": "share-provider-c",
                "providerType": "codex_oauth",
                "expectedConfigRevision": original_revision
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(rebound.status(), StatusCode::OK);
    let rebound = json_body(rebound).await["share"].clone();
    assert_eq!(rebound["status"], "paused");
    assert_eq!(rebound["providerId"], "share-provider-c");
    assert_eq!(rebound["runtimeSnapshot"]["providerId"], "share-provider-c");
    assert_eq!(
        rebound["bindingHistory"]
            .as_array()
            .and_then(|history| history.last())
            .and_then(|entry| entry["changeKind"].as_str()),
        Some("provider_binding")
    );

    let stored_provider = providers_snapshot(&state)
        .await
        .providers
        .into_iter()
        .find(|provider| provider.provider.id == "share-provider-c")
        .unwrap();
    let mut provider = serde_json::to_value(&stored_provider.provider).unwrap();
    provider["meta"]["authBinding"]["accountId"] = json!("share-account-a");
    let provider_rebind = app
        .oneshot(json_request(
            Method::PATCH,
            "/api/providers/share-provider-c?app=codex",
            json!({
                "provider": provider,
                "expectedRevision": stored_provider.resource.revision
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(provider_rebind.status(), StatusCode::CONFLICT);
    assert_eq!(
        json_body(provider_rebind).await["code"],
        "tokenswitch_provider_account_binding_in_use"
    );
}

fn test_account_input(account_id: &str, provider_type: ProviderType) -> UpsertAccountInput {
    UpsertAccountInput {
        id: Some(account_id.to_string()),
        provider_type,
        email: Some(format!("{account_id}@example.com")),
        access_token: Some("access-token".to_string()),
        refresh_token: Some("refresh-token".to_string()),
        id_token: None,
        token_type: Some("Bearer".to_string()),
        api_key: None,
        extra_headers: None,
        scopes: Vec::new(),
        profile: None,
        raw: None,
        subscription_level: Some("Pro".to_string()),
        entitlement_status: None,
        quota_percent: None,
        quota: None,
        quota_refreshed_at: None,
        quota_next_refresh_at: None,
        expires_at: None,
        rate_limited_until: None,
        last_refresh_error: None,
    }
}

fn claude_api_key_test_provider(id: &str, base_url: &str) -> Provider {
    Provider {
        id: id.to_string(),
        name: id.to_string(),
        settings_config: json!({
            "env": {
                "ANTHROPIC_BASE_URL": base_url,
                "ANTHROPIC_API_KEY": "sk-local-secret"
            }
        }),
        category: None,
        meta: None,
        extra: Default::default(),
    }
}

fn openrouter_share_provider(
    app: AppKind,
    id: &str,
    api_key: &str,
) -> (Provider, ProviderResourceMetadata) {
    let settings_config = match app {
        AppKind::Claude => json!({"env": {"ANTHROPIC_AUTH_TOKEN": api_key}}),
        AppKind::Codex => json!({"env": {"OPENAI_API_KEY": api_key}}),
        AppKind::Gemini => json!({"env": {"GEMINI_API_KEY": api_key}}),
    };
    (
        Provider {
            id: id.to_string(),
            name: id.to_string(),
            settings_config,
            category: None,
            meta: None,
            extra: Default::default(),
        },
        ProviderResourceMetadata {
            profile_id: Some(ProfileId::parse(format!("{}.openrouter", app.as_str())).unwrap()),
            profile_schema_revision: Some(1),
            ..ProviderResourceMetadata::default()
        },
    )
}

fn legacy_claude_oauth_relay_test_provider(id: &str, base_url: &str, token: &str) -> Provider {
    Provider {
        id: id.to_string(),
        // This legacy name selects the official OAuth wire driver, while the
        // bearer-relay type keeps the fixture endpoint intentionally mutable.
        name: "Claude Official".to_string(),
        settings_config: json!({
            "env": {
                "ANTHROPIC_BASE_URL": base_url,
                "ANTHROPIC_AUTH_TOKEN": token
            }
        }),
        category: None,
        meta: Some(ProviderMeta {
            provider_type: Some("claude_auth".to_string()),
            ..Default::default()
        }),
        extra: Default::default(),
    }
}

fn legacy_claude_managed_oauth_test_provider(
    id: &str,
    base_url: &str,
    account_id: Option<&str>,
) -> Provider {
    Provider {
        id: id.to_string(),
        name: id.to_string(),
        settings_config: json!({
            "env": {"ANTHROPIC_BASE_URL": base_url}
        }),
        category: None,
        meta: Some(ProviderMeta {
            provider_type: Some("claude_oauth".to_string()),
            auth_binding: account_id.map(|account_id| AuthBinding {
                source: Some("account_store".to_string()),
                auth_provider: Some("claude_oauth".to_string()),
                account_id: Some(account_id.to_string()),
                auth_identity_generation: None,
            }),
            ..Default::default()
        }),
        extra: Default::default(),
    }
}

async fn spawn_broken_chunked_upstream() -> std::net::SocketAddr {
    spawn_broken_chunked_payload_upstream(
        "200 OK",
        "text/event-stream",
        concat!(
            "event: response.output_text.delta\n",
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"hello\"}\n\n"
        ),
    )
    .await
}

async fn spawn_broken_chunked_status_upstream(
    status: &'static str,
    content_type: &'static str,
) -> std::net::SocketAddr {
    spawn_broken_chunked_payload_upstream(status, content_type, "hello").await
}

async fn spawn_broken_chunked_payload_upstream(
    status: &'static str,
    content_type: &'static str,
    payload: &'static str,
) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = [0_u8; 2048];
        let _ = socket.read(&mut buffer).await;
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ntransfer-encoding: chunked\r\n\r\n{:X}\r\n{payload}\r\nZZ\r\n",
            payload.len()
        );
        socket.write_all(response.as_bytes()).await.unwrap();
        let _ = socket.shutdown().await;
    });
    addr
}

#[tokio::test]
async fn web_invoke_direct_owner_update_is_compatibility_noop_only() {
    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    state
        .mutate_shares_immediate(|store| {
            let _ = store.upsert(test_share_input(
                "share-owner-gate",
                "p-owner",
                ProviderType::Codex,
            ));
        })
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/update_share_owner_email",
            json!({
                "params": {
                    "shareId": "share-owner-gate",
                    "ownerEmail": "new-owner@example.com"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/update_share_owner_email",
            json!({
                "params": {
                    "shareId": "share-owner-gate",
                    "ownerEmail": "owner@example.com"
                }
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["ownerEmail"].as_str(), Some("owner@example.com"));
}

#[tokio::test]
async fn web_invoke_email_auth_owner_change_updates_config_and_shares() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let change_seen = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/v1/installations/change-owner-email",
            post(
                |State(change_seen): State<Arc<AtomicUsize>>,
                 headers: HeaderMap,
                 axum::Json(body): axum::Json<Value>| async move {
                    assert!(
                        headers.get(axum::http::header::AUTHORIZATION).is_none(),
                        "installation-signed owner change must not require bearer token"
                    );
                    assert_eq!(body["installationId"].as_str(), Some("inst-owner-change"));
                    assert_eq!(body["oldEmail"].as_str(), Some("owner@example.com"));
                    assert_eq!(body["newEmail"].as_str(), Some("new-owner@example.com"));
                    assert!(body["timestampMs"].is_number());
                    assert!(body["nonce"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty()));
                    assert!(body["signature"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty()));
                    change_seen.fetch_add(1, Ordering::SeqCst);
                    axum::Json(json!({
                        "ok": true,
                        "oldEmail": "owner@example.com",
                        "newEmail": "new-owner@example.com",
                        "updatedShares": 1
                    }))
                },
            ),
        )
        .with_state(change_seen.clone());
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-owner-change".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();
    state
        .mutate_shares_immediate(|store| {
            let _ = store.upsert(test_share_input(
                "share-owner-change",
                "p-owner",
                ProviderType::Codex,
            ));
        })
        .await
        .unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/email_auth_change_owner_email",
            json!({
                "currentEmail": "owner@example.com",
                "newEmail": "new-owner@example.com"
            }),
            Some(&token),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["authenticated"].as_bool(), Some(false));
    assert_eq!(body["email"].as_str(), Some("new-owner@example.com"));
    assert_eq!(change_seen.load(Ordering::SeqCst), 1);
    assert_eq!(
        state.config_snapshot().await.owner.email.as_deref(),
        Some("new-owner@example.com")
    );
    assert_eq!(
        state
            .mutate_shares(|store| {
                store
                    .shares
                    .iter()
                    .find(|share| share.id == "share-owner-change")
                    .and_then(|share| share.owner_email.clone())
            })
            .await
            .as_deref(),
        Some("new-owner@example.com")
    );
}

#[tokio::test]
async fn web_password_login_authenticates_invoke() {
    let app = app_router(test_state());
    let _ = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/auth/password/login",
            json!({ "password": "password123" }),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    let access_token = body["accessToken"].as_str().unwrap();

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/get_tool_versions",
            json!({ "tools": [] }),
            Some(access_token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn web_password_change_updates_login_password() {
    let app = app_router(test_state());
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/auth/password/change",
            json!({
                "currentPassword": "password123",
                "newPassword": "newpassword9"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "newpassword9"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/api/auth/login",
            json!({"method": "password", "password": "password123"}),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unsigned_router_identity_headers_do_not_authenticate_invoke() {
    let app = app_router(test_state());
    let _ = setup_and_login(&app).await;

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web-api/invoke/get_tool_versions")
                .header("content-type", "application/json")
                .header("x-tokenswitch-web-user-email", "owner@example.com")
                .header("x-tokenswitch-web-role", "owner")
                .body(Body::from(r#"{"tools":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

fn json_request(
    method: Method,
    uri: &str,
    value: serde_json::Value,
    bearer: Option<&str>,
) -> Request<Body> {
    let body = if value.is_null() {
        Body::empty()
    } else {
        Body::from(serde_json::to_vec(&value).unwrap())
    };
    let mut builder = Request::builder()
        .method(method.clone())
        .uri(uri)
        .header(axum::http::header::CONTENT_TYPE, "application/json");
    if let Some(token) = bearer {
        builder = builder.header(axum::http::header::AUTHORIZATION, format!("Bearer {token}"));
    }
    builder.body(body).unwrap()
}

fn control_request(
    path: &str,
    body: Vec<u8>,
    timestamp_ms: i64,
    nonce: &str,
    signature: &str,
) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(path)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .header("x-ctl-installation-id", "inst-ctl")
        .header("x-ctl-timestamp-ms", timestamp_ms.to_string())
        .header("x-ctl-nonce", nonce)
        .header("x-ctl-signature", signature)
        .body(Body::from(body))
        .unwrap()
}

fn signed_control_get_request(
    path: &str,
    installation_id: &str,
    control_secret: &str,
    nonce: &str,
) -> Request<Body> {
    let timestamp_ms = now_ms() as i64;
    let signature = BASE64_STANDARD.encode(
        control_signature_for_method(
            Method::GET.as_str(),
            path,
            control_secret,
            &[],
            timestamp_ms,
            nonce,
        )
        .unwrap(),
    );
    Request::builder()
        .method(Method::GET)
        .uri(path)
        .header("x-ctl-installation-id", installation_id)
        .header("x-ctl-timestamp-ms", timestamp_ms.to_string())
        .header("x-ctl-nonce", nonce)
        .header("x-ctl-signature", signature)
        .body(Body::empty())
        .unwrap()
}

async fn configure_share_router_identity(state: &ServerState) {
    let mut config = state.config_snapshot().await;
    config.router.domain = Some("router.test".to_string());
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-share-router".to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some("share-router-control-secret".to_string()),
        },
    );
    config.client.tunnel_subdomain = Some("client-alpha".to_string());
    state.replace_config(config).await.unwrap();
}

async fn router_ingress_request(
    request: Request<Body>,
    share_id: Option<&str>,
    nonce: &str,
) -> Request<Body> {
    let timestamp_ms = now_ms() as i64;
    let method = request.method().as_str().to_string();
    let path_and_query = request
        .uri()
        .path_and_query()
        .map(|target| target.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    let context = tokenswitch_client::clients::router::ingress::IngressContext {
        signature_version: tokenswitch_client::clients::router::ingress::SIGNATURE_VERSION_V2,
        protocol_epoch: tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH.to_string(),
        router_id: "router.test".to_string(),
        route_id: share_id
            .map(|share_id| format!("share:{share_id}"))
            .unwrap_or_else(|| "client:inst-share-router".to_string()),
        installation_id: "inst-share-router".to_string(),
        target_lane_id: "inst-share-router".to_string(),
        public_host: "test--client-alpha.router.test".to_string(),
        share_id: share_id.map(str::to_string),
        request_id: unique_test_ingress_request_id(&format!("request-{nonce}")),
        user_email: Some("owner@example.com".to_string()),
        user_role: share_id.is_none().then(|| "owner".to_string()),
        user_country: Some("JP".to_string()),
        is_health_check: false,
        method,
        path_and_query,
        body_sha256: tokenswitch_client::clients::router::ingress::body_sha256_hex(&body),
        issued_at_ms: timestamp_ms,
    };
    let encoded_context = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&context).unwrap());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"share-router-control-secret").unwrap();
    mac.update(b"tokenswitch-router-ingress-v2\n");
    mac.update(tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH.as_bytes());
    mac.update(b"\n");
    mac.update(encoded_context.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    let mut request = Request::from_parts(parts, Body::from(body));
    request.headers_mut().insert(
        tokenswitch_client::clients::router::ingress::INGRESS_CONTEXT_HEADER,
        encoded_context.parse().unwrap(),
    );
    request.headers_mut().insert(
        tokenswitch_client::clients::router::ingress::INGRESS_SIGNATURE_HEADER,
        signature.parse().unwrap(),
    );
    request
}

async fn client_router_ingress_request(request: Request<Body>, request_id: &str) -> Request<Body> {
    let timestamp_ms = now_ms() as i64;
    let method = request.method().as_str().to_string();
    let path_and_query = request
        .uri()
        .path_and_query()
        .map(|target| target.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    let context = tokenswitch_client::clients::router::ingress::IngressContext {
        signature_version: tokenswitch_client::clients::router::ingress::SIGNATURE_VERSION_V2,
        protocol_epoch: tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH.to_string(),
        router_id: "example".to_string(),
        route_id: "client:inst-cli-oauth".to_string(),
        installation_id: "inst-cli-oauth".to_string(),
        target_lane_id: "inst-cli-oauth".to_string(),
        public_host: "client.example".to_string(),
        share_id: None,
        request_id: unique_test_ingress_request_id(&format!("cli-oauth-{request_id}")),
        user_email: Some("owner@example.com".to_string()),
        user_role: Some("owner".to_string()),
        user_country: Some("JP".to_string()),
        is_health_check: false,
        method,
        path_and_query,
        body_sha256: tokenswitch_client::clients::router::ingress::body_sha256_hex(&body),
        issued_at_ms: timestamp_ms,
    };
    let encoded_context = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&context).unwrap());
    let mut mac = Hmac::<Sha256>::new_from_slice(b"cli-oauth-control-secret").unwrap();
    mac.update(b"tokenswitch-router-ingress-v2\n");
    mac.update(tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH.as_bytes());
    mac.update(b"\n");
    mac.update(encoded_context.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    let mut request = Request::from_parts(parts, Body::from(body));
    request.headers_mut().insert(
        tokenswitch_client::clients::router::ingress::INGRESS_CONTEXT_HEADER,
        encoded_context.parse().unwrap(),
    );
    request.headers_mut().insert(
        tokenswitch_client::clients::router::ingress::INGRESS_SIGNATURE_HEADER,
        signature.parse().unwrap(),
    );
    request
}

fn share_router_request(
    method: Method,
    uri: &str,
    share_ids: &[&str],
    nonce: &str,
    body: Vec<u8>,
) -> Request<Body> {
    let timestamp_ms = now_ms() as i64;
    let signature = BASE64_STANDARD.encode(
        control_signature_for_method(
            method.as_str(),
            uri,
            "share-router-control-secret",
            &body,
            timestamp_ms,
            nonce,
        )
        .unwrap(),
    );
    let mut builder = Request::builder()
        .method(method.clone())
        .uri(uri)
        .header("x-ctl-installation-id", "inst-share-router")
        .header("x-ctl-timestamp-ms", timestamp_ms.to_string())
        .header("x-ctl-nonce", nonce)
        .header("x-ctl-signature", signature);
    for share_id in share_ids {
        builder = builder.header("x-tokenswitch-share-id", *share_id);
    }
    if let [share_id] = share_ids {
        let context = tokenswitch_client::clients::router::ingress::IngressContext {
            signature_version: tokenswitch_client::clients::router::ingress::SIGNATURE_VERSION_V2,
            protocol_epoch: tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH
                .to_string(),
            router_id: "router.test".to_string(),
            route_id: format!("share:{share_id}"),
            installation_id: "inst-share-router".to_string(),
            target_lane_id: "inst-share-router".to_string(),
            public_host: format!("{share_id}--client-alpha.router.test"),
            share_id: Some((*share_id).to_string()),
            request_id: unique_test_ingress_request_id(&format!("request-{nonce}")),
            user_email: Some("owner@example.com".to_string()),
            user_role: None,
            user_country: Some("JP".to_string()),
            is_health_check: false,
            method: method.as_str().to_string(),
            path_and_query: uri.to_string(),
            body_sha256: tokenswitch_client::clients::router::ingress::body_sha256_hex(&body),
            issued_at_ms: timestamp_ms,
        };
        let encoded_context = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&context).unwrap());
        let mut mac = Hmac::<Sha256>::new_from_slice(b"share-router-control-secret").unwrap();
        mac.update(b"tokenswitch-router-ingress-v2\n");
        mac.update(tokenswitch_client::clients::router::ingress::PROTOCOL_EPOCH.as_bytes());
        mac.update(b"\n");
        mac.update(encoded_context.as_bytes());
        let ingress_signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        builder = builder
            .header(
                tokenswitch_client::clients::router::ingress::INGRESS_CONTEXT_HEADER,
                encoded_context,
            )
            .header(
                tokenswitch_client::clients::router::ingress::INGRESS_SIGNATURE_HEADER,
                ingress_signature,
            );
    }
    builder.body(Body::from(body)).unwrap()
}

fn test_share_input_for_app(
    id: &str,
    app: AppKind,
    provider_id: &str,
    provider_type: ProviderType,
) -> UpsertShareInput {
    UpsertShareInput {
        id: Some(id.to_string()),
        owner_email: Some("owner@example.com".to_string()),
        app,
        provider_id: provider_id.to_string(),
        provider_type,
        display_name: Some(id.to_string()),
        enabled: None,
        status: None,
        subscription_level: None,
        account_email: None,
        quota_percent: None,
        tunnel_subdomain: None,
        token_limit: None,
        parallel_limit: None,
        expires_at: None,
        free_access: None,
        auto_start: None,
        description: None,
        allow_personal_credits: None,
        auto_consume_banked_reset: None,
        banked_reset_expiry_lead_minutes: None,
        previous_response_cache_enabled: None,
        grok_media_policy: None,
        enabled_apps: None,
        bindings: Vec::new(),
        runtime_snapshot: None,
        user_grants: BTreeMap::new(),
    }
}

fn test_share_input(id: &str, provider_id: &str, provider_type: ProviderType) -> UpsertShareInput {
    test_share_input_for_app(id, AppKind::Codex, provider_id, provider_type)
}

fn event_stream_bytes(mut events: Vec<(&str, Value)>) -> Vec<u8> {
    if events
        .last()
        .is_none_or(|(event_type, _)| *event_type != "endEvent")
    {
        events.push(("endEvent", json!({})));
    }
    events
        .into_iter()
        .flat_map(|(event_type, payload)| event_frame(event_type, payload))
        .collect()
}

fn event_frame(event_type: &str, payload: Value) -> Vec<u8> {
    let mut headers = Vec::new();
    push_event_string_header(&mut headers, ":event-type", event_type);
    let payload = serde_json::to_vec(&payload).unwrap();
    let total_len = 12 + headers.len() + payload.len() + 4;
    let mut frame = Vec::with_capacity(total_len);
    frame.extend_from_slice(&(total_len as u32).to_be_bytes());
    frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    let prelude_crc = event_crc32(&frame[..8]);
    frame.extend_from_slice(&prelude_crc.to_be_bytes());
    frame.extend_from_slice(&headers);
    frame.extend_from_slice(&payload);
    let message_crc = event_crc32(&frame);
    frame.extend_from_slice(&message_crc.to_be_bytes());
    frame
}

fn event_crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_event_string_header(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
    out.push(7);
    out.extend_from_slice(&(value.len() as u16).to_be_bytes());
    out.extend_from_slice(value.as_bytes());
}

async fn json_body(response: Response) -> serde_json::Value {
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn body_text(response: Response) -> String {
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test]
async fn qoder_web_managed_auth_preserves_site_state_and_cancel_contract() {
    let state = test_state();
    let app = app_router(state);
    let token = setup_and_login(&app).await;

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_start_login",
            json!({
                "authProvider": "qoder_cosy",
                "oauthFlowMode": "device",
                "qoderSite": "cn"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let login = json_body(response).await;
    assert_eq!(login["provider"], "qoder_cosy");
    assert_eq!(login["flow"], "device");
    assert_eq!(login["site"], "cn");
    let device_code = login["device_code"].as_str().unwrap().to_string();
    let flow_state = login["state"].as_str().unwrap().to_string();
    assert!(!device_code.is_empty());
    assert!(!flow_state.is_empty());
    let verification_uri = url::Url::parse(login["verification_uri"].as_str().unwrap()).unwrap();
    assert_eq!(verification_uri.host_str(), Some("qoder.com.cn"));
    assert!(verification_uri
        .query_pairs()
        .any(|(key, value)| key == "nonce" && !value.is_empty()));
    assert!(verification_uri
        .query_pairs()
        .any(|(key, value)| key == "challenge" && !value.is_empty()));
    assert!(!verification_uri
        .query_pairs()
        .any(|(key, value)| key == "state" || value == flow_state));

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_poll_for_account",
            json!({
                "authProvider": "qoder_cosy",
                "deviceCode": device_code
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_poll_for_account",
            json!({
                "authProvider": "qoder_cosy",
                "deviceCode": device_code,
                "flowState": "wrong-state"
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_cancel_login",
            json!({
                "authProvider": "qoder_cosy",
                "deviceCode": device_code
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["cancelled"], true);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_poll_for_account",
            json!({
                "authProvider": "qoder_cosy",
                "deviceCode": device_code,
                "flowState": flow_state
            }),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .clone()
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/qoder_import_pat",
            json!({"personalToken": "invalid-token"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .oneshot(json_request(
            Method::POST,
            "/web-api/invoke/auth_get_status",
            json!({"authProvider": "qoder_cosy"}),
            Some(&token),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let status = json_body(response).await;
    assert_eq!(status["provider"], "qoder_cosy");
    assert_eq!(status["authenticated"], false);
    assert_eq!(status["accounts"], json!([]));
}

const REBASE_MINUTE_MS: i64 = 60_000;
const REBASE_DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn share_user_quota_log(share_id: &str, user_email: &str, tokens: u64) -> UsageLog {
    let mut log = UsageLog::new(
        AppKind::Codex,
        "provider-rebase".to_string(),
        "Rebase Provider".to_string(),
        ProviderType::Codex,
        200,
        10,
        UsageModelMetadata {
            model: Some("gpt-5.5".to_string()),
            requested_model: Some("gpt-5.5".to_string()),
            actual_model: Some("gpt-5.5".to_string()),
            actual_model_source: Some("response".to_string()),
        },
        TokenUsage {
            cache_creation_details: None,
            raw_input_tokens: Some(tokens),
            input_tokens: Some(tokens),
            output_tokens: Some(0),
            cache_read_tokens: Some(0),
            cache_creation_tokens: Some(0),
            total_tokens: Some(tokens),
            credit_usage: None,
        },
    );
    log.record_kind = UsageRecordKind::UserInference;
    log.outcome = UsageOutcome::Success;
    log.apply_context(UsageLogContext {
        share_id: Some(share_id.to_string()),
        user_email: Some(user_email.to_string()),
        data_source: Some("router_share".to_string()),
        ..Default::default()
    });
    log
}

fn rebase_save_params(
    share_id: &str,
    expected_config_revision: u64,
    anchor_at_ms: i64,
    grant_extra: Value,
    usage_edits: Option<Value>,
) -> Value {
    let mut grant = json!({
        "email": "friend@example.com",
        "role": "shareto",
        "active": true,
        "policy": {
            "parallelLimit": 4,
            "tokenLimit": 1_000_000,
            "tokenPeriod": "sevenDays",
            "tokenPeriodAnchorAtMs": anchor_at_ms
        }
    });
    if let (Some(target), Some(extra)) = (grant.as_object_mut(), grant_extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    let mut params = json!({
        "shareId": share_id,
        "expectedConfigRevision": expected_config_revision,
        "subdomain": "rebase-share",
        "description": "rebase share",
        "freeAccess": false,
        "tokenLimit": 5_000_000,
        "parallelLimit": 8,
        "expiresAt": "2030-01-01T00:00:00Z",
        "userGrants": {"friend@example.com": grant}
    });
    if let (Some(target), Some(edits)) = (params.as_object_mut(), usage_edits) {
        target.insert("userUsageEdits".to_string(), edits);
    }
    json!({ "params": params })
}

fn rebase_save_params_with_share_usage_edit(
    share_id: &str,
    expected_config_revision: u64,
    anchor_at_ms: i64,
    share_usage_edit: Value,
) -> Value {
    let mut body = rebase_save_params(
        share_id,
        expected_config_revision,
        anchor_at_ms,
        json!({}),
        None,
    );
    body["params"]
        .as_object_mut()
        .unwrap()
        .insert("shareUsageEdit".to_string(), share_usage_edit);
    body
}

/// Wire-level coverage for the operator-owned consumed-token rebase:
/// `userUsageEdits` is accepted only as an explicit `set`/`clear`, a
/// browser-supplied `usageRebase` is never trusted, later requests accumulate
/// on top of the operator baseline, and every rejection carries a stable code.
#[tokio::test]
async fn share_user_usage_rebase_round_trips_over_the_invoke_wire() {
    tokio::spawn(share_user_usage_rebase_round_trips_over_the_invoke_wire_inner())
        .await
        .unwrap();
}

async fn share_user_usage_rebase_round_trips_over_the_invoke_wire_inner() {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let router_addr = listener.local_addr().unwrap();
    let router = Router::new()
        .route(
            "/v1/shares/claim-subdomain",
            post(|| async { StatusCode::OK }),
        )
        .route("/v1/shares/batch-sync", post(|| async { StatusCode::OK }))
        .route(
            "/v1/shares/runtime-refresh",
            post(|| async { StatusCode::OK }),
        );
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let state = test_state();
    let app = app_router(state.clone());
    let token = setup_and_login(&app).await;
    let mut config = state.config_snapshot().await;
    config.router.url = Some(format!("http://{router_addr}"));
    config.router.identity = Some(
        tokenswitch_client::domain::settings::config::RouterIdentity {
            installation_id: "inst-usage-rebase".to_string(),
            public_key: BASE64_STANDARD.encode([8_u8; 32]),
            private_key: BASE64_STANDARD.encode([7_u8; 32]),
            control_secret: Some("control-secret".to_string()),
        },
    );
    state.replace_config(config).await.unwrap();

    let now_ms = tokenswitch_client::infra::time::now_ms() as i64;
    // Three days into the past, minute-aligned: a legitimate anchor for a
    // seven-day period whose current window is still open.
    let anchor_at_ms = ((now_ms - 3 * REBASE_DAY_MS) / REBASE_MINUTE_MS) * REBASE_MINUTE_MS;

    let created = state
        .mutate_shares_immediate(|store| {
            store
                .upsert(test_share_input(
                    "share-usage-rebase",
                    "provider-rebase",
                    ProviderType::Codex,
                ))
                .unwrap()
        })
        .await
        .unwrap();

    let save = |body: Value, token: String| {
        let app = app.clone();
        async move {
            let response = app
                .oneshot(json_request(
                    Method::POST,
                    "/web-api/invoke/save_provider_share",
                    body,
                    Some(&token),
                ))
                .await
                .unwrap();
            let status = response.status();
            (status, json_body(response).await)
        }
    };

    // 1. Establish the grant on a seven-day period anchored in the past.
    let (status, saved) = save(
        rebase_save_params(
            "share-usage-rebase",
            created.config_revision,
            anchor_at_ms,
            json!({}),
            None,
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    let grant = &saved["userGrants"]["friend@example.com"];
    assert_eq!(
        grant["policy"]["tokenPeriodAnchorAtMs"].as_i64(),
        Some(anchor_at_ms),
        "a past anchor is accepted verbatim"
    );
    assert!(
        grant.get("usageRebase").is_none(),
        "a fresh grant carries no operator baseline"
    );
    let grant_revision = grant["revision"].as_u64().unwrap();
    let mut config_revision = saved["configRevision"].as_u64().unwrap();

    // 2. Real traffic inside the current window.
    state
        .push_usage_log(share_user_quota_log(
            "share-usage-rebase",
            "friend@example.com",
            500,
        ))
        .await
        .unwrap();

    // 3. A target below the observed usage is refused with a stable code.
    let (status, body) = save(
        rebase_save_params(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({}),
            Some(json!({
                "friend@example.com": {
                    "action": "set",
                    "targetTokens": 100,
                    "expectedGrantRevision": grant_revision,
                    "period": "sevenDays",
                    "anchorAtMs": anchor_at_ms
                }
            })),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "response body: {body}");
    assert_eq!(
        body["code"],
        "tokenswitch_share_usage_target_below_observed"
    );

    // 4. A stale grant revision is refused with its own stable code.
    let (status, body) = save(
        rebase_save_params(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({}),
            Some(json!({
                "friend@example.com": {
                    "action": "set",
                    "targetTokens": 12_000,
                    "expectedGrantRevision": grant_revision + 7,
                    "period": "sevenDays",
                    "anchorAtMs": anchor_at_ms
                }
            })),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "response body: {body}");
    assert_eq!(
        body["code"],
        "tokenswitch_share_user_grant_revision_conflict"
    );

    // Neither rejection may leave a partial write behind.
    let untouched = state
        .mutate_shares(|store| store.get("share-usage-rebase").cloned())
        .await
        .unwrap();
    assert_eq!(untouched.config_revision, config_revision);
    assert!(untouched.user_grants["friend@example.com"]
        .usage_rebase
        .is_none());

    // 5. A valid rebase, submitted together with a forged `usageRebase` that
    //    the Server must ignore in favour of its own observation.
    let (status, saved) = save(
        rebase_save_params(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({
                "usageRebase": {
                    "period": "sevenDays",
                    "anchorAtMs": anchor_at_ms,
                    "targetTokens": 999_999,
                    "observedTokensAtRebase": 0,
                    "observedRequestsAtRebase": 0,
                    "usageWatermark": 0,
                    "appliedAtMs": 0,
                    "source": "manual"
                }
            }),
            Some(json!({
                "friend@example.com": {
                    "action": "set",
                    "targetTokens": 12_000,
                    "expectedGrantRevision": grant_revision,
                    "period": "sevenDays",
                    "anchorAtMs": anchor_at_ms
                }
            })),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    let grant = &saved["userGrants"]["friend@example.com"];
    let rebase = &grant["usageRebase"];
    assert_eq!(
        rebase["targetTokens"].as_u64(),
        Some(12_000),
        "the operator baseline wins over the browser-submitted value"
    );
    assert_eq!(rebase["observedTokensAtRebase"].as_u64(), Some(500));
    assert_eq!(rebase["observedRequestsAtRebase"].as_u64(), Some(1));
    assert_eq!(rebase["period"].as_str(), Some("sevenDays"));
    assert_eq!(rebase["anchorAtMs"].as_i64(), Some(anchor_at_ms));
    assert_eq!(rebase["windowStartsAtMs"].as_i64(), Some(anchor_at_ms));
    assert_eq!(
        rebase["windowEndsAtMs"].as_i64(),
        Some(anchor_at_ms + 7 * REBASE_DAY_MS)
    );
    assert!(rebase["appliedAtMs"]
        .as_i64()
        .is_some_and(|value| value > 0));
    assert_eq!(rebase["source"].as_str(), Some("manual"));
    assert_eq!(
        rebase["appliedBy"].as_str(),
        Some("owner@example.com"),
        "a manual baseline records the verified admin that applied it"
    );
    assert_eq!(
        grant["usage"]["anchored"]["tokensUsed"].as_u64(),
        Some(12_000),
        "the derived snapshot reports the operator baseline"
    );
    let quota = &grant["usageQuota"];
    assert_eq!(
        quota["effectiveTokensUsed"].as_u64(),
        Some(12_000),
        "the Server publishes what the limit is checked against"
    );
    assert_eq!(
        quota["observedTokensUsed"].as_u64(),
        Some(500),
        "the Server publishes the history floor so the client need not invert the rebase"
    );
    assert_eq!(quota["manualOffsetTokens"].as_i64(), Some(11_500));
    assert_eq!(quota["period"].as_str(), Some("sevenDays"));
    assert_eq!(quota["anchorAtMs"].as_i64(), Some(anchor_at_ms));
    assert_eq!(quota["windowStartsAtMs"].as_i64(), Some(anchor_at_ms));
    assert_eq!(
        quota["windowEndsAtMs"].as_i64(),
        Some(anchor_at_ms + 7 * REBASE_DAY_MS)
    );
    assert_eq!(quota["rebaseApplies"].as_bool(), Some(true));
    let rebased_grant_revision = grant["revision"].as_u64().unwrap();
    assert!(rebased_grant_revision > grant_revision);
    config_revision = saved["configRevision"].as_u64().unwrap();

    // 6. New traffic accumulates on top of the baseline, not from zero.
    state
        .push_usage_log(share_user_quota_log(
            "share-usage-rebase",
            "friend@example.com",
            300,
        ))
        .await
        .unwrap();
    state
        .record_share_invocation_result(
            "share-usage-rebase",
            Some("friend@example.com"),
            300,
            tokenswitch_client::infra::time::now_ms() as i64,
        )
        .await;
    let accumulated = state
        .mutate_shares(|store| store.get("share-usage-rebase").cloned())
        .await
        .unwrap();
    assert_eq!(
        accumulated.user_grants["friend@example.com"]
            .usage
            .anchored
            .as_ref()
            .map(|bucket| bucket.tokens_used),
        Some(12_300),
        "effective = target + (observed now - observed at rebase)"
    );

    // 7. Clearing drops the baseline and falls back to the raw observation.
    let (status, saved) = save(
        rebase_save_params(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({}),
            Some(json!({
                "friend@example.com": {
                    "action": "clear",
                    "expectedGrantRevision": rebased_grant_revision
                }
            })),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    let grant = &saved["userGrants"]["friend@example.com"];
    assert!(
        grant.get("usageRebase").is_none(),
        "clear removes the durable baseline"
    );
    assert_eq!(
        grant["usage"]["anchored"]["tokensUsed"].as_u64(),
        Some(800),
        "without a baseline the snapshot is exactly the observed usage"
    );
    config_revision = saved["configRevision"].as_u64().unwrap();

    // 8. The Share total counter is a separate layer: it has no window and is
    //    never rebuilt from history, so an operator correction is a direct set.
    let before = state
        .mutate_shares(|store| store.get("share-usage-rebase").cloned())
        .await
        .unwrap();
    assert!(
        before.tokens_used > 0,
        "the Share total accumulated from the recorded invocation"
    );
    let (status, saved) = save(
        rebase_save_params_with_share_usage_edit(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({"action": "set", "tokensUsed": 4_242}),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    assert_eq!(
        saved["tokensUsed"].as_u64(),
        Some(4_242),
        "the Share total counter takes the operator value verbatim"
    );
    config_revision = saved["configRevision"].as_u64().unwrap();

    // A `set` without a value is a client error, not a silent zeroing.
    let (status, body) = save(
        rebase_save_params_with_share_usage_edit(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({"action": "set"}),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "response body: {body}");
    assert_eq!(
        state
            .mutate_shares(|store| store.get("share-usage-rebase").cloned())
            .await
            .unwrap()
            .tokens_used,
        4_242,
        "a rejected edit leaves the counter untouched"
    );

    // `clear` is the zero shorthand.
    let (status, saved) = save(
        rebase_save_params_with_share_usage_edit(
            "share-usage-rebase",
            config_revision,
            anchor_at_ms,
            json!({"action": "clear"}),
        ),
        token.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "response body: {saved}");
    assert_eq!(saved["tokensUsed"].as_u64(), Some(0));
}
