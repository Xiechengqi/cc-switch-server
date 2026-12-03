use std::convert::Infallible;
use std::future::IntoFuture;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub mod web;

pub(in crate::api) mod accounts;
pub(in crate::api) mod backup;
pub(crate) mod control;
mod cursor_models;
pub(in crate::api) mod debug;
pub(crate) mod error;
pub(in crate::api) mod events;
pub(crate) mod invoke;
pub(in crate::api) mod logs;
mod market_workspace;
pub(in crate::api) mod models;
pub(in crate::api) mod provider_health_scheduler;
pub(in crate::api) mod providers;
mod request_audit;
pub(in crate::api) mod router;
pub(in crate::api) mod self_update;
pub(in crate::api) mod server_store;
pub(crate) mod session;
pub(in crate::api) mod settings;
pub(in crate::api) mod shares;
pub(in crate::api) mod subscription_quota;
pub(crate) mod terminal;
pub(in crate::api) mod types;
pub(in crate::api) mod usage;

pub(in crate::api) use accounts::*;
pub(in crate::api) use backup::*;
pub(crate) use control::{
    control_abort_client_subdomain_adoption, control_account_reset_details,
    control_apply_share_settings, control_client_log_tail,
    control_commit_client_subdomain_adoption, control_edit_value_usage,
    control_legacy_quota_credit, control_prepare_client_subdomain_adoption,
    control_prepare_quota_history, control_preview_account_reset,
    control_preview_share_capabilities, control_preview_value_quota,
    control_quota_conversion_receipt, control_refresh_share_usage, control_value_quota_breakdown,
    control_verify_share_account_recovery, share_router_health, share_router_model_health,
    share_router_model_health_batch, share_router_model_health_batch_v2, share_router_request_logs,
    share_router_runtime,
};
pub use control::{
    control_signature, control_signature_for_method, refresh_share_usage_items,
    ControlRefreshShareUsageItem,
};
pub(in crate::api) use debug::*;
pub use error::ApiError;
pub(crate) use error::{
    map_account_write_error, map_amazon_q_device_error, map_codebuddy_client_error,
    map_codex_active_account_selection_error, map_codex_device_error,
    map_codex_workspace_rebind_error, map_copilot_device_error, map_email_auth_error,
    map_grok_device_error, map_kimi_device_error, map_kiro_device_error, map_qoder_client_error,
    map_share_patch_error, map_subscription_binding_error, map_trae_client_error,
    map_web_auth_error, ErrorResponse, InferenceApiError, InferenceSurface,
};
pub(in crate::api) use events::*;
pub(in crate::api) use invoke::dispatch::web_invoke_compat;
pub(in crate::api) use invoke::handlers::*;
pub(in crate::api) use logs::*;
pub(in crate::api) use models::*;
pub(in crate::api) use providers::*;
pub(in crate::api) use router::*;
pub(in crate::api) use self_update::*;
pub(crate) use session::{
    bearer_token, generate_session_token, require_event_session, require_session,
    require_web_admin_session, resolve_web_admin_principal,
};
pub(in crate::api) use settings::*;
pub(in crate::api) use shares::*;
pub(in crate::api) use subscription_quota::*;
pub(in crate::api) use types::*;
pub(in crate::api) use usage::*;

use anyhow::Context;
use axum::body::{Body, Bytes};
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::DefaultBodyLimit;
use axum::extract::Path;
use axum::extract::Request;
use axum::extract::State;
use axum::extract::{Query, RawQuery};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post, put};
use axum::{Json, Router};
use futures_util::Stream;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::Digest;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use zeroize::Zeroizing;

use request_audit::{
    audit_inference_request, is_inference_path, new_transport_request_id, record_ingress_rejection,
};

use crate::api::web::assets as web_assets;
use crate::api::web::coverage::ProviderCoverage;
use crate::api::web::runtime::{self as web_runtime, WebRuntimeCommandSupport};
use crate::build_info::build_info;
use crate::clients::oauth::quota::{refresh_account_quota, QuotaRefreshResult};
use crate::clients::oauth::refresh::{
    execute_oauth_json_request, execute_oauth_token_request, provider_native_refresh_available,
    AccountRefreshFailure,
};

use crate::domain::accounts::cursor_import::{
    cursor_workos_user_id_from_access_token, import_from_local_cursor,
    upsert_input_from_cursor_local_import,
};
use crate::domain::accounts::login::{
    OAuthLoginError, OAuthLoginFinish, OAuthLoginFinishAttempt, OAuthLoginStart, OAuthLoginStatus,
    OAuthSessionPollState,
};
use crate::domain::accounts::managers::{
    manager_for, AccountManager, AccountRefreshFlightFailure, AccountRefreshFlightFailureDetails,
    AccountRefreshFlightStage,
};
use crate::domain::accounts::oauth::{
    build_cursor_profile_request, build_profile_request, build_refresh_request,
    oauth_provider_spec, token_expires_soon, upsert_input_from_login_response,
    upsert_input_from_verified_grok_login_response,
    upsert_input_from_verified_openai_login_response, OAuthAuthorizeFlow, OAuthHttpRequest,
};
use crate::domain::accounts::store::{Account, UpsertAccountInput};
use crate::domain::providers::model::{
    classify_provider_response, AppKind, Provider, ProviderType, ProviderTypeRequest,
    ProviderTypeResponse,
};
use crate::domain::providers::runtime::{RuntimeAuthRef, RuntimeConfigurationState};
use crate::domain::providers::store::{ProviderSortUpdate, ProviderStore, StoredProvider};
use crate::domain::settings::config::{
    ServerConfig, UpdateClientTunnelInput, UpdateRouterConfigInput,
};
use crate::domain::settings::ui_settings;
use crate::domain::sharing::shares::{
    Share, ShareBinding, ShareDeleteTombstone, ShareStore, UpsertShareInput,
};
use crate::proxy::adapters::ProviderAdapter;
use crate::proxy::{self, ProxyRoute};
use crate::state::{ServerEvent, ServerState, Session, ShareInFlightGuard};

pub const APPLY_SHARE_SETTINGS_PATH: &str = "/_ctl/apply_share_settings";
pub const REFRESH_SHARE_USAGE_PATH: &str = "/_ctl/refresh_share_usage";
pub const VERIFY_SHARE_ACCOUNT_RECOVERY_PATH: &str = "/_ctl/verify_share_account_recovery";
pub const PREPARE_CLIENT_SUBDOMAIN_ADOPTION_PATH: &str = "/_ctl/client-subdomain-adoption/prepare";
pub const COMMIT_CLIENT_SUBDOMAIN_ADOPTION_PATH: &str = "/_ctl/client-subdomain-adoption/commit";
pub const ABORT_CLIENT_SUBDOMAIN_ADOPTION_PATH: &str = "/_ctl/client-subdomain-adoption/abort";
pub const CLIENT_LOG_TAIL_PATH: &str = "/_ctl/logs/tail";
pub const PROCESS_SHUTDOWN_PATH: &str = "/_ctl/process/shutdown";
const HTTP_SHUTDOWN_DEADLINE: Duration = Duration::from_secs(40);
const MANAGED_REFRESH_SHUTDOWN_DEADLINE: Duration = Duration::from_secs(35);

pub async fn serve(state: ServerState) -> anyhow::Result<()> {
    state
        .market_workspace
        .seal_expired(chrono::Utc::now().timestamp())?;
    let config = state.config_snapshot().await;
    if !config.is_initialized() {
        crate::setup::log_setup_required_hints(&state);
    } else if !config.is_local_setup_complete() {
        tracing::warn!(
            reason_code = "router_configuration_required",
            "Local setup is complete; repair the Router configuration through the existing local console"
        );
    } else if !config.is_router_client_ready() {
        tracing::info!(
            installation_id = ?config.router.identity.as_ref().map(|identity| &identity.installation_id),
            subdomain = ?config.client.tunnel_subdomain,
            "Local setup is complete; Router registration and Client tunnel recovery continue in the background"
        );
    }

    let app = app_router(state.clone());

    let listener = tokio::net::TcpListener::bind(state.bind_addr)
        .await
        .with_context(|| format!("bind {}", state.bind_addr))?;

    crate::infra::startup::ready();
    let restoring = state.clone();
    tokio::spawn(async move {
        crate::state::restore_tunnels(restoring).await;
    });
    provider_health_scheduler::spawn_share_model_health_scheduler(state.clone());
    tracing::info!("tokenswitch-client listening on {}", state.bind_addr);
    let mut shutdown = state.subscribe_shutdown();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(state.clone()))
    .into_future();
    tokio::pin!(server);

    let completed = tokio::select! {
        result = &mut server => Some(result),
        changed = shutdown.changed() => {
            if changed.is_err() {
                tracing::warn!("server shutdown coordinator closed unexpectedly");
            }
            None
        }
    };

    if let Some(result) = completed {
        if state.is_shutting_down()
            && !state
                .drain_managed_account_refreshes(MANAGED_REFRESH_SHUTDOWN_DEADLINE)
                .await
        {
            tracing::error!(
                "managed OAuth refresh owners did not drain before the shutdown deadline"
            );
        }
        flush_kiro_prompt_cache().await;
        return result.context("serve http");
    }

    let (server_result, refreshes_drained) = tokio::join!(
        tokio::time::timeout(HTTP_SHUTDOWN_DEADLINE, &mut server),
        state.drain_managed_account_refreshes(MANAGED_REFRESH_SHUTDOWN_DEADLINE),
    );
    if !refreshes_drained {
        tracing::error!("managed OAuth refresh owners did not drain before the shutdown deadline");
    }
    flush_kiro_prompt_cache().await;
    match server_result {
        Ok(result) => result.context("serve http"),
        Err(_) => {
            tracing::error!(
                deadline_secs = HTTP_SHUTDOWN_DEADLINE.as_secs(),
                "HTTP connections did not drain before the shutdown deadline; forcing close"
            );
            Ok(())
        }
    }
}

async fn flush_kiro_prompt_cache() {
    if let Err(error) = tokio::task::spawn_blocking(crate::proxy::kiro::shutdown_prompt_cache).await
    {
        tracing::warn!(%error, "Kiro prompt-cache shutdown task panicked");
    }
}

async fn shutdown_signal(state: ServerState) {
    #[cfg(unix)]
    {
        let terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate());
        match terminate {
            Ok(mut terminate) => {
                let mut shutdown = state.subscribe_shutdown();
                tokio::select! {
                    _ = shutdown.wait_for(|stopping| *stopping) => {}
                    result = tokio::signal::ctrl_c() => {
                        if let Err(error) = result {
                            tracing::warn!(%error, "failed to listen for Ctrl-C");
                        }
                    }
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                tracing::warn!(%error, "failed to listen for SIGTERM");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }

    state.begin_shutdown();
    state.begin_managed_account_refresh_shutdown();
}

pub fn app_router(state: ServerState) -> Router {
    let mut app = Router::new()
        .route("/_ctl/market/status", post(market_workspace::control))
        .route("/_ctl/market/check", post(market_workspace::control))
        .route("/_ctl/market/command", post(market_workspace::control))
        .route("/_ctl/market/upgrade", post(market_workspace::control))
        .route("/_ctl/market/upgrade-status", post(market_workspace::control))
        .route("/_ctl/market/restart", post(market_workspace::control))
        .route("/_ctl/market/restart-status", post(market_workspace::control))
        .route(PROCESS_SHUTDOWN_PATH, post(self_update::control_process_shutdown))
        .route("/web-api/market/workspace", get(market_workspace::view))
        .route("/web-api/market/upgrade-policy", post(market_workspace::upgrade_policy))
        .route("/web-api/market/token", post(market_workspace::token))
        .route("/web-api/market/backups", get(market_workspace::backups).post(market_workspace::export))
        .route("/web-api/market/backups/:id/restore",post(market_workspace::restore))
        .route("/health", get(health))
        .route("/ready", get(readiness))
        .route("/metrics", get(prometheus_metrics))
        .route("/version", get(version))
        .route("/_share-router/health", get(share_router_health))
        .route(
            "/_share-router/request-logs",
            get(share_router_request_logs),
        )
        .route("/_share-router/share-runtime", get(share_router_runtime))
        .route(
            "/_share-router/model-health",
            post(share_router_model_health),
        )
        .route(
            "/_share-router/model-health/batch",
            post(share_router_model_health_batch),
        )
        .route(
            "/_share-router/model-health/batch-v2",
            post(share_router_model_health_batch_v2),
        )
        .route(
            APPLY_SHARE_SETTINGS_PATH,
            post(control_apply_share_settings),
        )
        .route(REFRESH_SHARE_USAGE_PATH, post(control_refresh_share_usage))
        .route("/_ctl/legacy_quota_credit",post(control_legacy_quota_credit))
        .route("/_ctl/value_quota_breakdown", post(control_value_quota_breakdown))
        .route("/_ctl/account_reset_details", post(control_account_reset_details))
        .route(
            "/_ctl/preview_account_reset",
            post(control_preview_account_reset),
        )
        .route("/_ctl/prepare_quota_history", post(control_prepare_quota_history))
        .route("/_ctl/quota_conversion_receipt",post(control_quota_conversion_receipt))
        .route(
            "/_ctl/preview_share_capabilities", post(control_preview_share_capabilities),
        )
        .route(
            "/_ctl/preview_value_quota",
            post(control_preview_value_quota),
        )
        .route("/_ctl/edit_value_usage", post(control_edit_value_usage))
        .route(
            VERIFY_SHARE_ACCOUNT_RECOVERY_PATH,
            post(control_verify_share_account_recovery),
        )
        .route(
            PREPARE_CLIENT_SUBDOMAIN_ADOPTION_PATH,
            post(control_prepare_client_subdomain_adoption),
        )
        .route(
            COMMIT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
            post(control_commit_client_subdomain_adoption),
        )
        .route(
            ABORT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
            post(control_abort_client_subdomain_adoption),
        )
        .route(CLIENT_LOG_TAIL_PATH, get(control_client_log_tail))
        .route("/api/setup/status", get(setup_status))
        .route("/api/setup/check-router", post(setup_check_router))
        .route(
            "/api/setup/suggest-subdomain",
            post(setup_suggest_subdomain),
        )
        .route("/api/setup/check-subdomain", post(setup_check_subdomain))
        .route("/api/setup/validate", post(setup_validate))
        .route("/api/setup/bootstrap", post(setup_bootstrap))
        .route("/api/setup", post(setup))
        .route("/api/auth/login", post(login))
        .route("/api/auth/password", put(change_password))
        .route(
            "/api/auth/email/request-code",
            post(request_email_login_code),
        )
        .route("/api/auth/email/verify-code", post(verify_email_login_code))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/api-token", post(rotate_api_token))
        .route("/api/admin/version", get(admin_version))
        .route("/api/admin/restart", post(admin_restart))
        .route("/api/admin/rollback", post(admin_rollback))
        .route("/api/admin/upgrade", post(admin_upgrade_start))
        .route("/api/admin/upgrade/stream", get(admin_upgrade_stream))
        .route("/api/admin/upgrade/status", get(admin_upgrade_status))
        .route("/api/admin/logs/tail", get(admin_logs_tail))
        .route("/api/events", get(events))
        .route("/api/backup", get(list_backups).post(create_backup))
        .route("/api/backups", get(list_backups).post(create_backup))
        .route("/api/backup/:id/restore", post(restore_backup))
        .route("/api/backups/:id/restore", post(restore_backup))
        .route("/api/config", get(config_snapshot))
        .route(
            "/api/provider-bundles",
            get(list_provider_bundles).post(create_provider_bundle),
        )
        .route(
            "/api/provider-bundles/order",
            put(update_provider_bundle_order),
        )
        .route(
            "/api/provider-bundles/validate-draft",
            post(validate_provider_bundle_draft),
        )
        .route(
            "/api/provider-bundles/:id",
            get(get_provider_bundle)
                .patch(update_provider_bundle)
                .delete(delete_provider_bundle),
        )
        .route(
            "/api/provider-bundles/:id/delete-preview",
            get(provider_bundle_delete_preview),
        )
        .route(
            "/api/provider-bundles/:id/rebind-custom",
            post(rebind_custom_provider_bundle),
        )
        .route(
            "/api/provider-bundles/:id/share-preflight",
            get(provider_bundle_share_preflight),
        )
        .route("/api/providers", get(list_providers).post(create_provider))
        .route(
            "/api/providers/:id",
            get(get_provider)
                .patch(update_provider)
                .delete(delete_provider),
        )
        .route("/api/providers/export", get(export_providers))
        .route("/api/providers/import", post(import_providers))
        .route(
            "/api/providers/account-bindings/migration",
            get(preview_provider_account_binding_migration)
                .post(apply_provider_account_binding_migration),
        )
        .route("/api/providers/health", get(provider_health))
        .route(
            "/api/providers/storage-migration",
            get(provider_storage_migration),
        )
        .route("/api/providers/test", post(test_providers))
        .route("/api/providers/:id/test", post(test_provider))
        .route(
            "/api/providers/:id/inference-test",
            post(test_provider_inference),
        )
        .route(
            "/api/providers/:id/coding-plan-quota",
            get(get_coding_plan_quota).post(refresh_coding_plan_quota),
        )
        .route(
            "/api/providers/:id/account-usage",
            get(get_provider_account_usage).post(refresh_provider_account_usage),
        )
        .route(
            "/api/providers/:id/cursor-account",
            get(get_cursor_account).post(refresh_cursor_account),
        )
        .route(
            "/api/providers/:id/fetch-models",
            post(fetch_provider_models),
        )
        .route(
            "/api/providers/:id/delete-preview",
            get(provider_delete_preview),
        )
        .route(
            "/api/providers/:id/adopt-profile",
            post(adopt_provider_profile),
        )
        .route(
            "/api/providers/:id/rebind-custom",
            post(rebind_custom_provider),
        )
        .route(
            "/api/providers/:id/clone-as-custom",
            post(clone_provider_as_custom),
        )
        .route(
            "/api/providers/from-preset",
            post(create_provider_from_preset),
        )
        .route("/api/provider-presets", get(provider_presets))
        .route("/api/provider-registry", get(provider_registry))
        .route("/api/provider-coverage", get(provider_coverage))
        .route("/api/provider-matrix", get(provider_matrix))
        .route("/api/provider-type", post(provider_type))
        .route("/api/accounts", get(list_accounts).post(upsert_account))
        .route(
            "/api/accounts/codex/active",
            post(select_active_codex_oauth_account),
        )
        .route("/api/accounts/capabilities", get(account_capabilities))
        .route(
            "/api/accounts/import-templates",
            get(account_import_templates),
        )
        .route(
            "/api/accounts/claude/credentials/import",
            post(import_claude_credentials),
        )
        .route(
            "/api/accounts/grok/auth-json/import",
            post(import_grok_auth_json),
        )
        .route(
            "/api/accounts/kiro/credentials/import",
            post(import_kiro_credentials_json),
        )
        .route(
            "/api/accounts/kiro/local/import",
            post(import_kiro_local_credentials),
        )
        .route(
            "/api/accounts/kiro/api-key/import",
            post(import_kiro_api_key),
        )
        .route(
            "/api/accounts/cursor/local/import",
            post(import_cursor_local_auth),
        )
        .route("/api/accounts/login/start", post(start_account_login))
        .route("/api/accounts/login/callback", get(account_login_callback))
        .route("/api/accounts/login/finish", post(finish_account_login))
        .route("/api/accounts/login/cancel", post(cancel_account_login))
        .route(
            "/web-api/oauth/claude-cli/callback",
            get(claude_cli_oauth_callback),
        )
        .route(
            "/api/accounts/copilot/device/start",
            post(start_copilot_device_login),
        )
        .route(
            "/api/accounts/copilot/device/poll",
            post(poll_copilot_device_login),
        )
        .route(
            "/api/accounts/kiro/device/start",
            post(start_kiro_device_login),
        )
        .route(
            "/api/accounts/kiro/device/poll",
            post(poll_kiro_device_login),
        )
        .route(
            "/api/accounts/amazon-q/device/start",
            post(start_amazon_q_device_login),
        )
        .route(
            "/api/accounts/amazon-q/device/poll",
            post(poll_amazon_q_device_login),
        )
        .route(
            "/api/accounts/codex/device/start",
            post(start_codex_device_login),
        )
        .route(
            "/api/accounts/codex/device/poll",
            post(poll_codex_device_login),
        )
        .route(
            "/api/accounts/codex/device/cancel",
            post(cancel_codex_device_login),
        )
        .route(
            "/api/accounts/grok/device/start",
            post(start_grok_device_login),
        )
        .route(
            "/api/accounts/grok/device/poll",
            post(poll_grok_device_login),
        )
        .route(
            "/api/accounts/grok/device/cancel",
            post(cancel_grok_device_login),
        )
        .route(
            "/api/accounts/kimi/device/start",
            post(start_kimi_device_login),
        )
        .route(
            "/api/accounts/kimi/device/poll",
            post(poll_kimi_device_login),
        )
        .route(
            "/api/accounts/kimi/device/cancel",
            post(cancel_kimi_device_login),
        )
        .route(
            "/api/accounts/qoder/device/start",
            post(start_qoder_device_login),
        )
        .route(
            "/api/accounts/qoder/device/poll",
            post(poll_qoder_device_login),
        )
        .route(
            "/api/accounts/qoder/device/cancel",
            post(cancel_qoder_device_login),
        )
        .route("/api/accounts/buddy/import", post(import_buddy_credentials))
        .route(
            "/api/accounts/codebuddy/login/start",
            post(start_codebuddy_login),
        )
        .route(
            "/api/accounts/workbuddy/login/start",
            post(start_workbuddy_login),
        )
        .route(
            "/api/accounts/codebuddy/login/poll",
            post(poll_codebuddy_login),
        )
        .route(
            "/api/accounts/workbuddy/login/poll",
            post(poll_workbuddy_login),
        )
        .route(
            "/api/accounts/codebuddy/login/cancel",
            post(cancel_codebuddy_login),
        )
        .route(
            "/api/accounts/workbuddy/login/cancel",
            post(cancel_workbuddy_login),
        )
        .route("/api/accounts/trae/login/start", post(start_trae_login))
        .route("/api/accounts/trae/login/status", post(trae_login_status))
        .route(
            "/api/accounts/trae/login/complete",
            post(complete_trae_login),
        )
        .route("/api/accounts/trae/login/cancel", post(cancel_trae_login))
        .route(
            "/authorize",
            get(trae_login_callback),
        )
        .route("/api/accounts/qoder/pat/import", post(import_qoder_pat))
        .route("/api/accounts/:id", delete(delete_account))
        .route(
            "/api/accounts/:id/delete-preview",
            get(account_delete_preview),
        )
        .route("/api/accounts/:id/refresh", post(refresh_account))
        .route("/api/accounts/:id/refresh-plan", get(account_refresh_plan))
        .route("/api/accounts/:id/quota", get(account_quota))
        .route("/api/accounts/:id/antigravity/access/reset", post(reset_antigravity_service))
        .route(
            "/api/accounts/:id/checkin",
            get(account_checkin)
                .put(set_account_checkin_policy)
                .post(run_account_checkin),
        )
        .route("/api/provider-limits", get(provider_limits))
        .route(
            "/api/providers/:id/limits",
            get(provider_limits_for_provider),
        )
        .route(
            "/api/usage/router-sync/retry",
            post(retry_usage_router_sync),
        )
        .route("/api/shares", get(list_shares).post(upsert_share))
        .route("/api/shares/reuse-candidates", get(share_reuse_candidates))
        .route("/api/shares/export", get(export_shares))
        .route("/api/shares/import", post(import_shares))
        .route("/api/shares/:id", delete(delete_share))
        .route("/api/shares/:id/connect-info", get(share_connect_info))
        .route("/api/shares/:id/subdomain", post(update_share_subdomain))
        .route("/api/shares/:id/binding", post(update_share_binding))
        .route("/api/shares/:id/bindings", post(add_share_binding))
        .route(
            "/api/shares/:id/bindings/remove",
            post(remove_share_binding),
        )
        .route("/api/shares/:id/pause", post(pause_share))
        .route("/api/shares/:id/resume", post(resume_share))
        .route("/api/shares/:id/tunnel/start", post(start_share_tunnel))
        .route("/api/shares/:id/tunnel/stop", post(stop_share_tunnel))
        .route("/api/shares/tunnels/restore", post(restore_share_tunnels))
        .route("/api/shares/:id/reset-usage", post(reset_share_usage))
        .route(
            "/api/shares/runtime-snapshot",
            post(refresh_share_snapshots),
        )
        .route(
            "/api/router/config",
            get(router_config).post(update_router_config),
        )
        .route(
            "/api/router/client-tunnel",
            get(client_tunnel_status).post(update_client_tunnel),
        )
        .route("/api/router/client-tunnel/claim", post(claim_client_tunnel))
        .route(
            "/api/router/client-tunnel/lease",
            post(issue_client_tunnel_lease),
        )
        .route("/api/router/client-tunnel/stop", post(stop_client_tunnel))
        .route(
            "/web-api/router/client-tunnel/subdomain-check",
            get(web_client_tunnel_subdomain_check),
        )
        .route("/api/router/tunnels", get(router_tunnels))
        .route("/api/router/heartbeat", post(router_heartbeat))
        .route("/api/router/status", get(router_status))
        .route("/api/router/diagnostics", get(router_diagnostics))
        .route("/api/router/register", post(router_register))
        .route(
            "/api/router/share-edits/pull",
            post(router_pull_share_edits),
        )
        .route("/api/proxy/capabilities", get(proxy_capabilities))
        .route(
            "/web-api/auth/email/request-code",
            post(request_email_login_code),
        )
        .route(
            "/web-api/auth/email/verify-code",
            post(web_verify_email_login_code),
        )
        .route("/web-api/auth/methods", get(web_auth_methods))
        .route("/web-api/auth/password/login", post(web_password_login))
        .route("/web-api/auth/password/setup", post(web_password_setup))
        .route("/web-api/auth/password/refresh", post(web_password_refresh))
        .route("/web-api/auth/password/logout", post(web_password_logout))
        .route("/web-api/auth/password/change", post(web_password_change))
        .route("/web-api/auth/password/set", post(web_password_set))
        .route("/web-api/auth/session/refresh", post(web_session_refresh))
        .route(
            "/web-api/oauth/openai-cli/callback",
            get(openai_cli_oauth_callback),
        )
        .route("/web-api/context", get(web_runtime_context))
        .route("/web-api/usage/overview", get(usage_overview))
        .route("/web-api/usage/trends", get(usage_trends))
        .route("/web-api/usage/facets", get(usage_facets))
        .route(
            "/web-api/usage/provider-bundles",
            get(usage_provider_bundles),
        )
        .route("/web-api/usage/models", get(usage_models))
        .route("/web-api/usage/shares", get(usage_shares))
        .route("/web-api/usage/requests/:id", get(usage_request_detail))
        .route("/web-api/usage/requests", get(usage_requests))
        .route("/web-api/invoke/*command", post(web_invoke_compat))
        .route(
            "/web-api/terminal/stream",
            get(crate::api::terminal::terminal_stream),
        )
        .route(
            "/web-api/terminal/input",
            post(crate::api::terminal::terminal_input),
        )
        .route(
            "/web-api/terminal/resize",
            post(crate::api::terminal::terminal_resize),
        )
        .route(
            "/web-api/terminal/session/end",
            post(crate::api::terminal::terminal_session_end),
        )
        .route("/web-api/events", get(events))
        .route("/web-api/debug/runtime", get(debug_runtime))
        .route("/web-api/debug/diagnostics", get(debug_diagnostics))
        .route("/web-api/debug/logs/tail", get(debug_logs_tail))
        .route("/web-api/debug/restart", post(debug_restart))
        .route(
            "/web-api/debug/operations/:operation_id",
            get(debug_restart_status),
        )
        .route("/web-api/debug/upgrade", post(debug_upgrade_start))
        .route("/web-api/debug/upgrade/status", get(debug_upgrade_status))
        .route("/web-api/debug/upgrade/stream", get(debug_upgrade_stream))
        .route(
            "/web-api/admin/upgrade/stream",
            get(crate::api::self_update::admin_upgrade_stream),
        )
        .route(
            "/web-api/admin/upgrade/status",
            get(crate::api::self_update::admin_upgrade_status),
        )
        .route(
            "/web-api/admin/logs/tail",
            get(crate::api::logs::admin_logs_tail),
        )
        .merge(inference_router(state.clone()))
        .layer(middleware::from_fn_with_state(state.clone(), market_workspace::authorize))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            verify_router_ingress,
        ))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http().make_span_with(|request: &Request| {
            // OAuth callbacks carry single-use codes in their query string.
            // Preserve request tracing without recording query credentials.
            tracing::debug_span!("request", method = %request.method(), uri = request.uri().path(), version = ?request.version())
        }))
        .with_state(state.clone());

    match state.web_dist_dir.as_ref() {
        Some(web_dist_dir) if web_dist_dir.is_dir() => {
            app = app.fallback_service(ServeDir::new(web_dist_dir));
        }
        Some(web_dist_dir) => {
            tracing::warn!(
                web_dist_dir = %web_dist_dir.display(),
                "configured web dist directory is missing; using embedded web assets"
            );
            app = app.fallback(embedded_web_asset);
        }
        None if web_assets::asset_count() > 0 => {
            app = app.fallback(embedded_web_asset);
        }
        None => {
            app = app.fallback(web_dist_missing);
        }
    }
    app
}

fn inference_router(state: ServerState) -> Router<ServerState> {
    // 启动时定格的本地上限。它只是内存兜底：Router ingress 请求的真正策略闸门是
    // `verify_router_ingress` 里的 `min(本地上限, Router 声明上限)`。
    let limits = state.request_body_limits;
    Router::new()
        .route("/v1/models", get(proxy_models_or_manifest))
        .route("/models", get(proxy_models_or_manifest))
        .route(
            "/backend-api/codex/models",
            get(proxy_codex_models_manifest),
        )
        .route("/v1/messages", post(proxy_claude_messages))
        .route("/claude/v1/messages", post(proxy_claude_messages))
        .route("/v1/messages/count_tokens", post(proxy_claude_count_tokens))
        .route(
            "/claude/v1/messages/count_tokens",
            post(proxy_claude_count_tokens),
        )
        .route("/v1/chat/completions", post(proxy_codex_chat_completions))
        .route(
            "/v1/v1/chat/completions",
            post(proxy_codex_chat_completions),
        )
        .route("/chat/completions", post(proxy_codex_chat_completions))
        .route(
            "/codex/v1/chat/completions",
            post(proxy_codex_chat_completions),
        )
        .route(
            "/v1/responses",
            post(proxy_codex_responses).get(proxy_codex_responses_ws),
        )
        .route(
            "/v1/responses/compact",
            post(proxy_codex_responses_compact).get(proxy_codex_responses_ws),
        )
        .route(
            "/v1/v1/responses",
            post(proxy_codex_responses).get(proxy_codex_responses_ws),
        )
        .route(
            "/v1/v1/responses/compact",
            post(proxy_codex_responses_compact).get(proxy_codex_responses_ws),
        )
        .route(
            "/responses",
            post(proxy_codex_responses).get(proxy_codex_responses_ws),
        )
        .route(
            "/responses/compact",
            post(proxy_codex_responses_compact).get(proxy_codex_responses_ws),
        )
        .route(
            "/codex/v1/responses",
            post(proxy_codex_responses).get(proxy_codex_responses_ws),
        )
        .route(
            "/codex/v1/responses/compact",
            post(proxy_codex_responses_compact),
        )
        .route("/backend-api/codex/responses", post(proxy_codex_responses))
        .route(
            "/backend-api/codex/responses/compact",
            post(proxy_codex_responses_compact),
        )
        .route(
            "/v1/responses/input_tokens",
            post(proxy_responses_input_tokens),
        )
        .route(
            "/responses/input_tokens",
            post(proxy_responses_input_tokens),
        )
        .route("/alpha/search", post(proxy_codex_alpha_search))
        .route("/v1/alpha/search", post(proxy_codex_alpha_search))
        .route(
            "/backend-api/codex/alpha/search",
            post(proxy_codex_alpha_search),
        )
        .route(
            "/v1/images/files/:token",
            get(ephemeral_image_file).head(ephemeral_image_file),
        )
        .route(
            "/v1/images/generations",
            post(proxy_images_generations).layer(DefaultBodyLimit::max(limits.image_bytes)),
        )
        .route(
            "/images/generations",
            post(proxy_images_generations).layer(DefaultBodyLimit::max(limits.image_bytes)),
        )
        .route(
            "/v1/images/edits",
            post(proxy_images_edits).layer(DefaultBodyLimit::max(limits.image_bytes)),
        )
        .route(
            "/images/edits",
            post(proxy_images_edits).layer(DefaultBodyLimit::max(limits.image_bytes)),
        )
        .route(
            "/v1/videos/generations",
            post(proxy_grok_videos_generations).layer(DefaultBodyLimit::max(limits.media_bytes)),
        )
        .route(
            "/videos/generations",
            post(proxy_grok_videos_generations).layer(DefaultBodyLimit::max(limits.media_bytes)),
        )
        .route("/v1/videos/:request_id", get(proxy_grok_video_status))
        .route("/videos/:request_id", get(proxy_grok_video_status))
        .route("/v1/models/*path", post(proxy_gemini_model_action))
        .route("/v1beta/*path", any(proxy_gemini))
        .route("/gemini/v1/*path", any(proxy_gemini))
        .route("/gemini/v1beta/*path", any(proxy_gemini))
        // 兜底内存上限：覆盖所有上面未单独放宽的推理路由（`/v1/responses`、
        // `/v1/messages` 等）。路由级 layer 更靠内，因此图片/视频档仍然生效。
        .layer(DefaultBodyLimit::max(limits.default_bytes))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_router_share_ingress,
        ))
        .layer(middleware::from_fn_with_state(
            state,
            audit_inference_request,
        ))
}

async fn require_router_share_ingress(
    State(state): State<ServerState>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(context) = request
        .extensions()
        .get::<crate::clients::router::ingress::IngressContext>()
    {
        if context.share_id.is_none() {
            return ApiError::forbidden("inference requires a Router Share binding")
                .into_response();
        }
        return next.run(request).await;
    }
    let loopback = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback());
    let (_, grant, live) = state.market_workspace.access();
    if let Some(grant) = grant.filter(|_| {
        loopback
            && live
            && session::bearer_token(request.headers())
                .is_some_and(|v| state.market_workspace.token_matches(v))
    }) {
        let share = request.headers().get("x-workspace-share").cloned();
        if let Some(share) =
            share.filter(|h| h.to_str().is_ok_and(|v| !v.is_empty() && v.len() <= 512))
        {
            let known = state
                .shares
                .read()
                .await
                .get(share.to_str().unwrap_or_default())
                .is_some();
            if known {
                let headers = request.headers_mut();
                headers.remove(axum::http::header::AUTHORIZATION);
                headers.insert("x-tokenswitch-share-id", share);
                if let Ok(email) = grant.tenant_email.parse() {
                    headers.insert("x-tokenswitch-user-email", email);
                    return next.run(request).await;
                }
            }
        }
        return ApiError::forbidden("select a Share in this workspace").into_response();
    }
    ApiError::unauthorized("inference requires signed Router Share ingress").into_response()
}

async fn verify_router_ingress(
    State(state): State<ServerState>,
    mut request: Request,
    next: Next,
) -> Response {
    use crate::clients::router::ingress::{INGRESS_CONTEXT_HEADER, INGRESS_SIGNATURE_HEADER};

    let transport_request_id = new_transport_request_id();
    request
        .extensions_mut()
        .insert(transport_request_id.clone());
    let audit_method = request.method().clone();
    let audit_path = request.uri().path().to_string();
    let encoded = request
        .headers()
        .get(INGRESS_CONTEXT_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let signature = request
        .headers()
        .get(INGRESS_SIGNATURE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    // Router 声明的请求体上限。必须在下面的剥离循环之前读取。
    let router_declared = router_declared_body_limit(request.headers());
    for name in [
        INGRESS_CONTEXT_HEADER,
        INGRESS_SIGNATURE_HEADER,
        crate::clients::router::ingress::INGRESS_BODY_LIMIT_HEADER,
        "x-tokenswitch-share-id",
        "x-tokenswitch-share-subdomain",
        "x-tokenswitch-share-host",
        "x-tokenswitch-user-email",
        "x-tokenswitch-user-country",
        "x-tokenswitch-user-country-iso3",
        "x-tokenswitch-request-id",
        "x-tokenswitch-health-check",
        "x-tokenswitch-data-source",
        "x-tokenswitch-source",
        "x-tokenswitch-web-user-email",
        "x-tokenswitch-web-role",
        "x-tokenswitch-installation-id",
        "x-tokenswitch-client-tunnel-subdomain",
        "x-tokenswitch-client-tunnel-host",
    ] {
        request.headers_mut().remove(name);
    }

    let context = match (encoded, signature) {
        (None, None) => None,
        (Some(encoded), Some(signature)) => {
            let config = state.config.read().await;
            let Some(identity) = config.registered_router_identity() else {
                return audited_router_ingress_rejection(
                    &state,
                    &audit_method,
                    &audit_path,
                    &transport_request_id,
                    "router_identity_unavailable",
                    None,
                );
            };
            let Some(control_secret) = identity.control_secret.as_deref() else {
                return audited_router_ingress_rejection(
                    &state,
                    &audit_method,
                    &audit_path,
                    &transport_request_id,
                    "control_secret_unavailable",
                    None,
                );
            };
            let router_id = match crate::clients::router::client::tunnel_router_id(&config) {
                Ok(router_id) => router_id,
                Err(_) => {
                    return audited_router_ingress_rejection(
                        &state,
                        &audit_method,
                        &audit_path,
                        &transport_request_id,
                        "router_binding_invalid",
                        None,
                    )
                }
            };
            let now_ms = chrono::Utc::now().timestamp_millis();
            match crate::clients::router::ingress::verify_envelope(
                &encoded,
                &signature,
                control_secret,
                &router_id,
                &identity.installation_id,
                now_ms,
            ) {
                Ok(context) => Some(context),
                Err(error) => {
                    let timing = error.timing();
                    tracing::warn!(
                        error = %error,
                        ingress_error = error.code(),
                        ingress_age_ms = timing.map(|(issued_at_ms, now_ms)| now_ms.saturating_sub(issued_at_ms)),
                        "router ingress context rejected"
                    );
                    return audited_router_ingress_rejection(
                        &state,
                        &audit_method,
                        &audit_path,
                        &transport_request_id,
                        error.code(),
                        timing,
                    );
                }
            }
        }
        _ => {
            return audited_router_ingress_rejection(
                &state,
                &audit_method,
                &audit_path,
                &transport_request_id,
                "headers_incomplete",
                None,
            )
        }
    };

    let Some(context) = context else {
        let mut response = next.run(request).await;
        strip_internal_ingress_response_headers(&mut response);
        return response;
    };
    if context.signature_version == crate::clients::router::ingress::SIGNATURE_VERSION_V2 {
        let method = request.method().as_str().to_string();
        let path_and_query = request
            .uri()
            .path_and_query()
            .map(|target| target.as_str().to_string())
            .unwrap_or_else(|| "/".to_string());
        let body_limit = resolve_router_ingress_body_limit(
            &state.request_body_limits,
            request.uri().path(),
            router_declared,
        );
        let (parts, body) = request.into_parts();
        let body = match axum::body::to_bytes(body, body_limit).await {
            Ok(body) => body,
            Err(error) => {
                tracing::warn!(
                    body_limit,
                    router_declared = router_declared.unwrap_or(0),
                    error = %error,
                    "router ingress request body rejected"
                );
                record_ingress_rejection(
                    &state,
                    &audit_method,
                    &audit_path,
                    &transport_request_id,
                    "request_body_too_large",
                    StatusCode::PAYLOAD_TOO_LARGE,
                );
                return StatusCode::PAYLOAD_TOO_LARGE.into_response();
            }
        };
        let body_sha256 = crate::clients::router::ingress::body_sha256_hex(&body);
        if let Err(error) = crate::clients::router::ingress::verify_request_binding(
            &context,
            &method,
            &path_and_query,
            &body_sha256,
        ) {
            tracing::warn!(
                error = %error,
                ingress_error = error.code(),
                "router ingress request binding rejected"
            );
            return audited_router_ingress_rejection(
                &state,
                &audit_method,
                &audit_path,
                &transport_request_id,
                error.code(),
                None,
            );
        }
        request = Request::from_parts(parts, Body::from(body));
    }
    match state.accept_router_ingress_request(&context, chrono::Utc::now().timestamp_millis()) {
        crate::clients::router::ingress::IngressReplayDecision::Accepted => {}
        crate::clients::router::ingress::IngressReplayDecision::Replay => {
            return audited_router_ingress_rejection(
                &state,
                &audit_method,
                &audit_path,
                &transport_request_id,
                "replayed_request_id",
                None,
            );
        }
        crate::clients::router::ingress::IngressReplayDecision::Capacity => {
            return audited_router_ingress_rejection(
                &state,
                &audit_method,
                &audit_path,
                &transport_request_id,
                "replay_cache_capacity",
                None,
            );
        }
    }
    request.extensions_mut().insert(context.clone());
    let headers = request.headers_mut();
    for (name, value) in [
        ("x-tokenswitch-share-id", context.share_id.as_deref()),
        (
            "x-tokenswitch-share-subdomain",
            context.public_host.split('.').next(),
        ),
        (
            "x-tokenswitch-share-host",
            context
                .share_id
                .as_ref()
                .map(|_| context.public_host.as_str()),
        ),
        ("x-tokenswitch-user-email", context.user_email.as_deref()),
        (
            "x-tokenswitch-user-country",
            context.user_country.as_deref(),
        ),
        (
            "x-tokenswitch-request-id",
            Some(context.request_id.as_str()),
        ),
    ] {
        if let Some(value) = value.and_then(|value| value.parse().ok()) {
            headers.insert(name, value);
        }
    }
    if context.is_health_check {
        headers.insert("x-tokenswitch-health-check", HeaderValue::from_static("1"));
    }
    if context.share_id.is_none() {
        for (name, value) in [
            (
                "x-tokenswitch-web-user-email",
                context.user_email.as_deref(),
            ),
            ("x-tokenswitch-web-role", context.user_role.as_deref()),
            (
                "x-tokenswitch-installation-id",
                Some(context.installation_id.as_str()),
            ),
            (
                "x-tokenswitch-client-tunnel-subdomain",
                context.public_host.split('.').next(),
            ),
            (
                "x-tokenswitch-client-tunnel-host",
                Some(context.public_host.as_str()),
            ),
        ] {
            if let Some(value) = value.and_then(|value| value.parse().ok()) {
                headers.insert(name, value);
            }
        }
    }
    let mut response = next.run(request).await;
    strip_internal_ingress_response_headers(&mut response);
    response
}

fn audited_router_ingress_rejection(
    state: &ServerState,
    method: &Method,
    path: &str,
    transport_request_id: &request_audit::TransportRequestId,
    code: &'static str,
    timing: Option<(i64, i64)>,
) -> Response {
    if is_inference_path(path) {
        record_ingress_rejection(
            state,
            method,
            path,
            transport_request_id,
            code,
            StatusCode::UNAUTHORIZED,
        );
    }
    router_ingress_rejection(code, timing)
}

/// Router 未声明上限时的兜底档位。等于本特性上线前的硬编码值，
/// 因此旧版 Router 转发过来的请求行为完全不变。
fn legacy_router_ingress_body_limit(path: &str) -> usize {
    match path {
        "/v1/images/generations" | "/images/generations" | "/v1/images/edits" | "/images/edits" => {
            proxy::CODEX_IMAGES_REQUEST_BODY_LIMIT_BYTES
        }
        "/v1/videos/generations" | "/videos/generations" => proxy::MEDIA_REQUEST_BODY_LIMIT_BYTES,
        _ => proxy::LEGACY_REQUEST_BODY_LIMIT_BYTES,
    }
}

/// 解析 Router 声明的上限。缺失、空、非数字、为 0 都视为"未声明"。
///
/// 该头不参与 ingress 签名，但也无需参与：调用方永远取 `min(本地上限, 声明值)`，
/// 伪造只能把自己的上限压低。Router 侧还会剥离来自公网的同名头。
fn router_declared_body_limit(headers: &axum::http::HeaderMap) -> Option<usize> {
    headers
        .get(crate::clients::router::ingress::INGRESS_BODY_LIMIT_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .map(|value| usize::try_from(value).unwrap_or(usize::MAX))
}

/// 本次 ingress 请求的生效上限。
///
/// - Router 声明了 → `min(本地上限, 声明值)`。Router 调大后 Client 自动跟随，
///   卖家的本地上限仍是不可逾越的天花板。
/// - Router 未声明（旧版 Router）→ 沿用历史硬编码档位，行为不变。
fn resolve_router_ingress_body_limit(
    limits: &crate::domain::settings::config::RequestBodyLimits,
    path: &str,
    declared: Option<usize>,
) -> usize {
    match declared {
        Some(declared) => limits.for_path(path).min(declared),
        None => legacy_router_ingress_body_limit(path),
    }
}

fn router_ingress_rejection(code: &'static str, timing: Option<(i64, i64)>) -> Response {
    use crate::clients::router::ingress::{
        INTERNAL_INGRESS_AGE_MS_HEADER, INTERNAL_INGRESS_ERROR_HEADER,
        INTERNAL_INGRESS_SERVER_TIME_MS_HEADER,
    };

    let mut response = StatusCode::UNAUTHORIZED.into_response();
    response.headers_mut().insert(
        INTERNAL_INGRESS_ERROR_HEADER,
        HeaderValue::from_static(code),
    );
    if let Some((issued_at_ms, now_ms)) = timing {
        if let Ok(value) = HeaderValue::from_str(&now_ms.saturating_sub(issued_at_ms).to_string()) {
            response
                .headers_mut()
                .insert(INTERNAL_INGRESS_AGE_MS_HEADER, value);
        }
        if let Ok(value) = HeaderValue::from_str(&now_ms.to_string()) {
            response
                .headers_mut()
                .insert(INTERNAL_INGRESS_SERVER_TIME_MS_HEADER, value);
        }
    }
    response
}

fn strip_internal_ingress_response_headers(response: &mut Response) {
    use crate::clients::router::ingress::{
        INTERNAL_INGRESS_AGE_MS_HEADER, INTERNAL_INGRESS_ERROR_HEADER,
        INTERNAL_INGRESS_SERVER_TIME_MS_HEADER,
    };

    for name in [
        INTERNAL_INGRESS_ERROR_HEADER,
        INTERNAL_INGRESS_AGE_MS_HEADER,
        INTERNAL_INGRESS_SERVER_TIME_MS_HEADER,
    ] {
        response.headers_mut().remove(name);
    }
}

async fn embedded_web_asset(method: Method, uri: Uri) -> Response {
    if !matches!(method, Method::GET | Method::HEAD) {
        return web_dist_missing_response();
    }
    let Some(asset) = web_assets::asset_for_uri_path(uri.path()) else {
        return web_dist_missing_response();
    };

    let cache_control = if asset.path == "index.html" {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(Bytes::from_static(asset.bytes))
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, asset.content_type)
        .header(header::CACHE_CONTROL, cache_control)
        .body(body)
        .unwrap_or_else(|_| web_dist_missing_response())
}

fn web_dist_missing_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            ok: false,
            error: "web dist asset not found".to_string(),
            code: None,
            error_type: None,
            status: Some(StatusCode::NOT_FOUND.as_u16()),
            retryable: None,
            retry_after_seconds: None,
            details: None,
        }),
    )
        .into_response()
}

async fn health(State(state): State<ServerState>) -> Json<HealthResponse> {
    let degraded = state.credential_persistence_degraded();
    Json(HealthResponse {
        ok: true,
        status: if degraded { "degraded" } else { "healthy" },
        credential_persistence_degraded: degraded,
        config_dir: state.config_dir.display().to_string(),
        web_dist_dir: state
            .web_dist_dir
            .as_ref()
            .map(|path| path.display().to_string()),
        embedded_web_assets: web_assets::asset_count(),
        unix_ms: now_ms(),
    })
}

async fn readiness(State(state): State<ServerState>) -> Response {
    let mut reasons = Vec::new();
    if state.credential_persistence_degraded() {
        reasons.push("oauth_credential_persistence_degraded");
    }
    if state.quota_usage_is_degraded() {
        reasons.push("quota_usage_persistence_degraded");
    }
    let ready = reasons.is_empty();
    (
        if ready {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        Json(ReadinessResponse {
            process_id: std::process::id(),
            process_instance_id: state.process_instance_id.clone(),
            ok: ready,
            status: if ready { "ready" } else { "degraded" },
            reasons,
        }),
    )
        .into_response()
}

async fn prometheus_metrics() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        crate::metrics::render(),
    )
}

async fn version(State(state): State<ServerState>) -> Json<VersionResponse> {
    Json(VersionResponse {
        build: build_info(),
        process_id: std::process::id(),
        process_instance_id: state.process_instance_id.clone(),
    })
}

async fn provider_coverage(State(state): State<ServerState>) -> Json<ProviderCoverage> {
    Json(state.provider_coverage.clone())
}

async fn provider_matrix() -> Json<crate::domain::providers::matrix::ProviderMatrix> {
    Json(crate::domain::providers::matrix::provider_matrix())
}

async fn provider_type(Json(input): Json<ProviderTypeRequest>) -> Json<ProviderTypeResponse> {
    Json(classify_provider_response(input.app, &input.provider))
}

async fn proxy_capabilities() -> Json<ProxyCapabilitiesResponse> {
    Json(ProxyCapabilitiesResponse {
        ok: true,
        capabilities: proxy::capabilities(),
    })
}

async fn proxy_models(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(query): Query<ModelsQuery>,
) -> Result<Json<OpenAiModelsResponse>, InferenceApiError> {
    let app = query.app.unwrap_or(AppKind::Codex);
    let surface = inference_surface_for_app(app);
    let request_id = inference_request_id(&headers);
    let (provider_id, _share_guard) = validate_router_share_surface(&state, &headers, app)
        .await
        .map_err(|error| InferenceApiError::proxy(surface, request_id.clone(), error))?;
    ensure_models_expected_binding(
        query.expected_share_id.as_deref(),
        query.expected_provider_id.as_deref(),
        headers
            .get("x-tokenswitch-share-id")
            .and_then(|value| value.to_str().ok()),
        &provider_id,
    )
    .map_err(|error| InferenceApiError::proxy(surface, request_id.clone(), error))?;
    proxy_models_for_selection(&state, Some(app), Some(&provider_id))
        .await
        .map_err(|error| InferenceApiError::api(surface, request_id, error))
}

fn ensure_models_expected_binding(
    expected_share_id: Option<&str>,
    expected_provider_id: Option<&str>,
    signed_share_id: Option<&str>,
    selected_provider_id: &str,
) -> Result<(), proxy::ProxyError> {
    if expected_share_id.is_some_and(|expected| Some(expected) != signed_share_id)
        || expected_provider_id.is_some_and(|expected| expected != selected_provider_id)
    {
        return Err(proxy::ProxyError::conflict(
            "model catalog Share or Provider binding differs from the requested scope",
        ));
    }
    Ok(())
}

pub(super) async fn validate_router_share_surface(
    state: &ServerState,
    headers: &HeaderMap,
    app: AppKind,
) -> Result<(String, ShareInFlightGuard), proxy::ProxyError> {
    let share_id = headers
        .get("x-tokenswitch-share-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            proxy::ProxyError::unauthorized("inference requires signed Router Share ingress")
        })?;
    let user_email = headers
        .get("x-tokenswitch-user-email")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let (_, guard) =
        proxy::validate_and_acquire_share_invocation(state, share_id, app, user_email).await?;
    let provider_id = state
        .shares
        .read()
        .await
        .get(share_id)
        .and_then(|share| share.bindings.iter().find(|binding| binding.app == app))
        .map(|binding| binding.provider_id.clone())
        .ok_or_else(|| proxy::ProxyError::conflict("Share binding changed during validation"))?;
    let provider_enabled = state.providers.read().await.providers.iter().any(|stored| {
        stored.app == app
            && stored.supports_client_app()
            && stored.provider.id == provider_id
            && crate::domain::providers::bundle::surface_enabled(&stored.provider)
    });
    if !provider_enabled {
        return Err(proxy::ProxyError::not_found(format!(
            "enabled Share provider not found: {provider_id}"
        )));
    }
    Ok((provider_id, guard))
}

fn inference_surface_for_app(app: AppKind) -> InferenceSurface {
    match app {
        AppKind::Claude => InferenceSurface::Anthropic,
        AppKind::Codex => InferenceSurface::OpenAi,
        AppKind::Gemini => InferenceSurface::Gemini,
    }
}

fn inference_request_id(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-tokenswitch-request-id")
        .or_else(|| headers.get("x-request-id"))
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

async fn proxy_models_for_selection(
    state: &ServerState,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Result<Json<OpenAiModelsResponse>, ApiError> {
    let providers = state.providers.read().await.clone();
    proxy_models_in_store(state, &providers, app, provider_id).await
}

async fn proxy_models_in_store(
    state: &ServerState,
    providers: &ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Result<Json<OpenAiModelsResponse>, ApiError> {
    if app == Some(AppKind::Gemini)
        && !providers.providers.iter().any(|stored| {
            stored.app == AppKind::Gemini
                && Some(stored.provider.id.as_str()) == provider_id
                && stored.supports_client_app()
                && crate::domain::providers::bundle::surface_enabled(&stored.provider)
        })
    {
        return Err(ApiError::bad_request(
            "This Provider does not support the Gemini API",
        ));
    }
    if let Some(provider) = providers.providers.iter().find(|p| {
        app == Some(p.app)
            && provider_id == Some(p.provider.id.as_str())
            && (matches!(
                p.provider_type,
                ProviderType::GitHubCopilot
                    | ProviderType::AntigravityOAuth
                    | ProviderType::AgyOAuth
            ) || p
                .gemini_ingress()
                .is_some_and(|binding| binding.driver_id == "http.gemini_native"))
    }) {
        return models::discovered_share_models(state, providers, provider)
            .await
            .map(Json);
    }
    // Discovery and generation share the same exact managed-account catalog.
    // Never expose configured aliases when entitlement could not be verified.
    if let Some(provider) = providers.providers.iter().find(|provider| {
        provider.provider_type.is_buddy_oauth()
            && app == Some(provider.app)
            && provider_id == Some(provider.provider.id.as_str())
    }) {
        let execution = proxy::provider_ops::ProviderExecution::from_store_for_operation(
            providers,
            provider.clone(),
        )
        .map_err(ApiError::proxy)?;
        let runtime = providers::bound_buddy_runtime(state, &execution, None).await?;
        return Ok(Json(models::buddy_share_models(&execution, &runtime)));
    }
    let mut data = openai_model_list(&providers.providers, app, provider_id);
    let claude_catalog = resolve_claude_catalog_provider(providers, app, provider_id)
        .map(|_| crate::clients::oauth::claude_models::static_claude_model_catalog());
    let kimi_catalog = append_kimi_models(state, providers, app, provider_id, &mut data).await;
    let trae_catalog = append_trae_models(state, providers, app, provider_id, &mut data).await?;
    let qoder_catalog = append_qoder_models(state, providers, app, provider_id, &mut data).await?;
    let cursor_catalog =
        append_cursor_api_key_models(state, providers, app, provider_id, &mut data).await;
    let kiro_provider = resolve_kiro_catalog_provider(providers, app, provider_id).cloned();
    let kiro_catalog = if let Some(provider) = kiro_provider.as_ref() {
        if let Some((account_id, expected_generation)) =
            kiro_catalog_managed_account_binding(providers, provider)
        {
            let plan = providers
                .runtime_plan(provider.app, &provider.provider.id)
                .expect("validated Kiro binding has a runtime plan");
            #[cfg(test)]
            let endpoint_override = plan
                .driver_options
                .get("testKiroModelsUrl")
                .and_then(Value::as_str)
                .map(str::to_string);
            #[cfg(not(test))]
            let endpoint_override: Option<String> = None;
            Some(
                state
                    .kiro_model_catalog(
                        provider.app,
                        &provider.provider.id,
                        plan.provider_revision,
                        &plan.runtime_fingerprint,
                        &account_id,
                        expected_generation,
                        endpoint_override.as_deref(),
                        std::time::Duration::from_secs(10),
                    )
                    .await,
            )
        } else {
            Some(
                crate::clients::oauth::kiro_runtime::unavailable_model_catalog(
                    "managed_account_binding_unavailable",
                ),
            )
        }
    } else {
        None
    };
    if let (Some(provider), Some(catalog)) = (kiro_provider.as_ref(), kiro_catalog.as_ref()) {
        // A live bound-account catalog replaces the static fallback for this exact Provider.
        data.clear();
        let owned_by = model_owner(provider);
        for descriptor in &catalog.descriptors {
            data.push(OpenAiModel {
                route_details: Default::default(),
                gemini_methods: None,
                id: descriptor.model_id.clone(),
                object: "model",
                owned_by: owned_by.clone(),
                reasoning_efforts: None,
                input_modalities: descriptor.supported_input_types.as_ref().map(|types| {
                    types
                        .iter()
                        .filter(|v| matches!(v.as_str(), "text" | "image"))
                        .cloned()
                        .collect()
                }),
                context_window: descriptor.max_input_tokens,
                supports_tools: None,
                max_output_tokens: descriptor.max_output_tokens,
            });
        }
        data.sort_by(|left, right| left.id.cmp(&right.id));
    }
    let amazon_q_provider = resolve_amazon_q_catalog_provider(providers, app, provider_id).cloned();
    let amazon_q_catalog = if let Some(provider) = amazon_q_provider.as_ref() {
        if let Some((account_id, expected_generation)) =
            amazon_q_catalog_managed_account_binding(providers, provider)
        {
            let plan = providers
                .runtime_plan(provider.app, &provider.provider.id)
                .expect("validated Amazon Q binding has a runtime plan");
            #[cfg(test)]
            let endpoint_override = plan
                .driver_options
                .get("testAmazonQModelsUrl")
                .and_then(Value::as_str)
                .map(str::to_string);
            #[cfg(not(test))]
            let endpoint_override: Option<String> = None;
            Some(
                state
                    .amazon_q_model_catalog(
                        provider.app,
                        &provider.provider.id,
                        plan.provider_revision,
                        &plan.runtime_fingerprint,
                        &account_id,
                        expected_generation,
                        endpoint_override.as_deref(),
                        std::time::Duration::from_secs(10),
                    )
                    .await,
            )
        } else {
            Some(
                crate::clients::oauth::amazon_q_runtime::unavailable_model_catalog(
                    "managed_account_binding_unavailable",
                ),
            )
        }
    } else {
        None
    };
    if let (Some(provider), Some(catalog)) = (amazon_q_provider.as_ref(), amazon_q_catalog.as_ref())
    {
        data.clear();
        let owned_by = model_owner(provider);
        for descriptor in &catalog.descriptors {
            if !data.iter().any(|model| model.id == descriptor.model_id) {
                data.push(OpenAiModel {
                    route_details: Default::default(),
                    gemini_methods: None,
                    id: descriptor.model_id.clone(),
                    object: "model",
                    owned_by: owned_by.clone(),
                    reasoning_efforts: None,
                    input_modalities: Some(if descriptor.supported_input_types.is_empty() {
                        vec!["text".to_string()]
                    } else {
                        descriptor.supported_input_types.clone()
                    }),
                    context_window: descriptor.max_input_tokens,
                    supports_tools: None,
                    max_output_tokens: descriptor.max_output_tokens,
                });
            }
        }
        data.sort_by(|left, right| left.id.cmp(&right.id));
    }
    let grok_provider = resolve_grok_catalog_provider(providers, app, provider_id).cloned();
    let grok_catalog = if let Some(provider) = grok_provider.as_ref() {
        let execution = proxy::provider_ops::ProviderExecution::from_store_for_operation(
            providers,
            provider.clone(),
        )
        .map_err(ApiError::proxy)?;
        let timeout = execution.request_timeout();
        Some(fetch_bound_grok_model_catalog(state, &execution, timeout).await?)
    } else {
        None
    };
    let opencode_zen_provider =
        resolve_opencode_zen_catalog_provider(providers, app, provider_id).cloned();
    let opencode_zen_catalog = if opencode_zen_provider.is_some() {
        let client = state.http_client().await;
        Some(
            crate::proxy::opencode_zen::refresh_model_catalog(&client, &state.config_dir, false)
                .await
                .map_err(|message| ApiError::new(StatusCode::BAD_GATEWAY, message))?,
        )
    } else {
        None
    };
    if let (Some(provider), Some(catalog)) = (
        opencode_zen_provider.as_ref(),
        opencode_zen_catalog.as_ref(),
    ) {
        data.clear();
        let owned_by = model_owner(provider);
        for model in catalog.models.iter().filter(|model| model.selectable) {
            data.push(OpenAiModel {
                route_details: Default::default(),
                gemini_methods: None,
                id: model.id.clone(),
                object: "model",
                owned_by: owned_by.clone(),
                reasoning_efforts: (!catalog.stale
                    && model.capabilities.reasoning == Some(true)
                    && !model.capabilities.reasoning_efforts.is_empty())
                .then(|| model.capabilities.reasoning_efforts.clone()),
                input_modalities: Some(vec!["text".to_string()]),
                context_window: model.context_window,
                supports_tools: Some(model.capabilities.tools != Some(false)),
                max_output_tokens: model.max_output_tokens,
            });
        }
        data.sort_by(|left, right| left.id.cmp(&right.id));
    }
    if let (Some(provider), Some(catalog)) = (grok_provider.as_ref(), grok_catalog.as_ref()) {
        // A successful bound-account response is authoritative, including an empty catalog.
        data.clear();
        let owned_by = model_owner(provider);
        for id in &catalog.models {
            if !data.iter().any(|model| model.id == *id) {
                data.push(OpenAiModel {
                    route_details: Default::default(),
                    gemini_methods: None,
                    id: id.clone(),
                    object: "model",
                    owned_by: owned_by.clone(),
                    reasoning_efforts: None,
                    input_modalities: None,
                    context_window: None,
                    supports_tools: None,
                    max_output_tokens: None,
                });
            }
        }
        data.sort_by(|left, right| left.id.cmp(&right.id));
    }
    let zen_connections = opencode_zen_provider
        .as_ref()
        .zip(opencode_zen_catalog.as_ref())
        .and_then(|(provider, catalog)| {
            let plan = providers.runtime_plan(provider.app, &provider.provider.id)?;
            Some((
                provider.app,
                catalog.cli_connections(provider.app, &plan.model_policy),
            ))
        });
    let (claude_code, codex_cli) = match zen_connections {
        Some((AppKind::Claude, connections)) => (Some(connections), None),
        Some((AppKind::Codex, connections)) => (None, Some(connections)),
        _ => (None, None),
    };
    Ok(Json(OpenAiModelsResponse {
        object: "list",
        data,
        claude_code,
        codex_cli,
        catalog_entries: qoder_catalog
            .as_ref()
            .map(|catalog| catalog.entries.clone()),
        source: opencode_zen_catalog
            .as_ref()
            .map(|catalog| catalog.source.to_string())
            .or_else(|| {
                grok_catalog
                    .as_ref()
                    .map(|catalog| catalog.source.to_string())
            })
            .or_else(|| trae_catalog.as_ref().map(|catalog| catalog.source.clone()))
            .or_else(|| {
                qoder_catalog
                    .as_ref()
                    .map(|_| QODER_CATALOG_SOURCE.to_string())
            })
            .or_else(|| {
                kimi_catalog
                    .as_ref()
                    .map(|catalog| catalog.source.to_string())
            })
            .or_else(|| {
                kiro_catalog
                    .as_ref()
                    .map(|catalog| catalog.source.to_string())
            })
            .or_else(|| {
                amazon_q_catalog
                    .as_ref()
                    .map(|catalog| catalog.source.to_string())
            })
            .or_else(|| {
                claude_catalog
                    .as_ref()
                    .map(|catalog| catalog.source.to_string())
            })
            .or_else(|| {
                cursor_catalog
                    .as_ref()
                    .map(|_| cursor_models::SDK_SOURCE.to_string())
            })
            .or_else(|| {
                providers
                    .providers
                    .iter()
                    .any(|provider| {
                        provider.provider_type == ProviderType::CursorOAuth
                            && app == Some(provider.app)
                            && provider_id == Some(provider.provider.id.as_str())
                    })
                    .then(|| cursor_models::LOCAL_SELECTORS.to_string())
            }),
        stale: opencode_zen_catalog
            .as_ref()
            .map(|catalog| catalog.stale)
            .or_else(|| grok_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| trae_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| qoder_catalog.as_ref().map(|_| false))
            .or_else(|| kimi_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| kiro_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| amazon_q_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| claude_catalog.as_ref().map(|catalog| catalog.stale))
            .or_else(|| cursor_catalog.as_ref().map(|catalog| catalog.stale)),
        fetched_at_ms: opencode_zen_catalog
            .as_ref()
            .map(|catalog| catalog.fetched_at_ms)
            .or_else(|| grok_catalog.and_then(|catalog| catalog.fetched_at_ms))
            .or_else(|| trae_catalog.as_ref().map(|catalog| catalog.fetched_at_ms))
            .or_else(|| qoder_catalog.as_ref().map(|catalog| catalog.fetched_at_ms))
            .or_else(|| {
                kimi_catalog.as_ref().and_then(|catalog| {
                    (catalog.fetched_at_ms > 0).then_some(catalog.fetched_at_ms)
                })
            })
            .or_else(|| kiro_catalog.and_then(|catalog| catalog.fetched_at_ms))
            .or_else(|| amazon_q_catalog.and_then(|catalog| catalog.fetched_at_ms))
            .or_else(|| claude_catalog.map(|catalog| catalog.fetched_at_ms))
            .or_else(|| cursor_catalog.map(|catalog| catalog.fetched_at_ms)),
    }))
}

#[derive(Debug, Clone)]
struct TraeCatalogUse {
    source: String,
    stale: bool,
    fetched_at_ms: i64,
}

async fn append_trae_models(
    state: &ServerState,
    providers: &ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
    data: &mut Vec<OpenAiModel>,
) -> Result<Option<TraeCatalogUse>, ApiError> {
    let Some(provider) = resolve_trae_catalog_provider(providers, app, provider_id) else {
        return Ok(None);
    };
    data.clear();
    let execution = proxy::provider_ops::ProviderExecution::from_store_for_operation(
        providers,
        provider.clone(),
    )
    .map_err(ApiError::proxy)?;
    let timeout_ms = execution.plan.transport_policy.timeout_ms.max(1);
    let fetched =
        crate::api::providers::fetch_provider_models_inner(state, &execution, Some(timeout_ms))
            .await?;
    let owner = model_owner(provider);
    for model in fetched.models {
        let reasoning_efforts = model
            .raw
            .pointer("/capabilities/reasoningEfforts")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|values| !values.is_empty());
        let caps = &model.raw["capabilities"];
        let positive = |key: &str| caps[key].as_u64().filter(|value| *value > 0);
        let max_mode = caps["maxMode"].as_bool() == Some(true);
        let upper = positive("contextWindowMax");
        let context_window = positive("contextWindow").or_else(|| upper.filter(|_| !max_mode));
        let mut modalities = vec!["text".to_owned()];
        if caps["channelAcceptsImages"] == true && caps["images"] == true {
            modalities.push("image".to_owned());
        }
        data.push(OpenAiModel {
            route_details: ModelRouteDetails {
                max_mode_context_window: upper.filter(|_| max_mode),
                ..Default::default()
            },
            gemini_methods: None,
            max_output_tokens: positive("maxOutputTokens"),
            id: model.id,
            object: "model",
            owned_by: owner.clone(),
            reasoning_efforts,
            input_modalities: Some(modalities),
            context_window,
            supports_tools: caps["tools"].as_bool(),
        });
    }
    data.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(Some(TraeCatalogUse {
        source: fetched
            .source
            .unwrap_or_else(|| "trae_live_model_catalog".to_string()),
        stale: fetched.stale.unwrap_or(false),
        fetched_at_ms: fetched.fetched_at_ms.unwrap_or_default(),
    }))
}

#[derive(Debug, Clone)]
struct QoderCatalogUse {
    fetched_at_ms: i64,
    entries: Vec<crate::proxy::qoder_runtime::QoderCatalogEntry>,
}

async fn append_qoder_models(
    state: &ServerState,
    providers: &ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
    data: &mut Vec<OpenAiModel>,
) -> Result<Option<QoderCatalogUse>, ApiError> {
    let Some(provider) = resolve_qoder_catalog_provider(providers, app, provider_id) else {
        return Ok(None);
    };
    data.clear();
    let execution = proxy::provider_ops::ProviderExecution::from_store_for_operation(
        providers,
        provider.clone(),
    )
    .map_err(ApiError::proxy)?;
    let runtime = bound_qoder_catalog(state, &execution, execution.request_timeout()).await?;

    let owner = model_owner(provider);
    data.extend(
        runtime
            .catalog
            .public_models(runtime.session.session.site)
            .into_iter()
            .map(|model| OpenAiModel {
                route_details: Default::default(),
                gemini_methods: None,
                id: model.id,
                object: "model",
                owned_by: owner.clone(),
                reasoning_efforts: (!model.route.reasoning_efforts.is_empty())
                    .then_some(model.route.reasoning_efforts),
                input_modalities: Some(model.route.input_modalities),
                context_window: model.route.max_input_tokens,
                supports_tools: Some(model.route.supports_tools),
                max_output_tokens: model.route.max_output_tokens,
            }),
    );
    data.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(Some(QoderCatalogUse {
        fetched_at_ms: runtime.catalog.fetched_at_ms,
        entries: runtime.catalog.catalog_entries.clone(),
    }))
}

const QODER_CATALOG_SOURCE: &str = "qoder_live_model_catalog";

async fn bound_qoder_catalog(
    state: &ServerState,
    execution: &proxy::provider_ops::ProviderExecution,
    timeout: Duration,
) -> Result<crate::proxy::qoder_runtime::PreparedQoderRuntime, ApiError> {
    let provider = &execution.stored;
    let invalid =
        || ApiError::conflict("Qoder model discovery requires one exact managed Account binding");
    let Some((ProviderType::QoderCosy, account_id, generation)) =
        execution.managed_account_identity_target()
    else {
        return Err(invalid());
    };
    if provider.provider_type != ProviderType::QoderCosy
        || !execution.driver_is("special.qoder_cosy")
        || execution.plan.configuration_state == RuntimeConfigurationState::NeedsAttention
        || account_id.trim().is_empty()
    {
        return Err(invalid());
    }
    let incarnation = state
        .accounts
        .read()
        .await
        .account_incarnation(account_id)
        .ok_or_else(invalid)?;
    let mut recovery_attempted = false;
    loop {
        match state
            .prepare_qoder_runtime(
                provider.app,
                &provider.provider.id,
                provider.resource.revision,
                &execution.plan.runtime_fingerprint,
                account_id,
                generation,
                timeout,
            )
            .await
        {
            Ok(runtime) if runtime.account_incarnation == incarnation => return Ok(runtime),
            Ok(_) => return Err(invalid()),
            Err(error) if error.is_authentication_failure() && !recovery_attempted => {
                recovery_attempted = true;
                let (account, _) = state
                    .find_account_for_provider_with_incarnation(ProviderType::QoderCosy, account_id)
                    .await
                    .filter(|(account, current)| {
                        *current == incarnation && account.auth_identity_generation == generation
                    })
                    .ok_or_else(invalid)?;
                let profile =
                    crate::domain::qoder::QoderAccountProfile::parse(account.profile.as_ref())
                        .map_err(ApiError::bad_request)?;
                if profile.credential_rail != crate::domain::qoder::QoderCredentialRail::PatJobToken
                {
                    state
                        .refresh_managed_account_now_for_generation(
                            ProviderType::QoderCosy,
                            account_id,
                            generation,
                        )
                        .await
                        .map_err(qoder_refresh_api_error)?;
                }
            }
            Err(error) => return Err(qoder_runtime_api_error(error)),
        }
    }
}

fn qoder_refresh_api_error(error: crate::state::ManagedAccountRefreshError) -> ApiError {
    match error {
        crate::state::ManagedAccountRefreshError::NotFound => {
            ApiError::not_found("Qoder managed Account not found")
        }
        crate::state::ManagedAccountRefreshError::IdentityChanged { .. }
        | crate::state::ManagedAccountRefreshError::Conflict { .. } => {
            ApiError::conflict("Qoder Account identity changed during model discovery")
        }
        crate::state::ManagedAccountRefreshError::InactiveCodexAccount => {
            ApiError::conflict("Qoder Account is not active")
        }
        crate::state::ManagedAccountRefreshError::CredentialPersistenceDegraded => {
            ApiError::service_unavailable_code(
                "qoder_credential_persistence_degraded",
                "Qoder credentials are waiting for durable persistence",
            )
        }
        crate::state::ManagedAccountRefreshError::Refresh { status_code, .. } => ApiError::new(
            StatusCode::from_u16(status_code).unwrap_or(StatusCode::BAD_GATEWAY),
            "Qoder same-account refresh failed during model discovery",
        ),
    }
}

fn qoder_runtime_api_error(error: crate::state::QoderRuntimeError) -> ApiError {
    match error {
        crate::state::QoderRuntimeError::NotFound => {
            ApiError::not_found("Qoder managed Account not found")
        }
        crate::state::QoderRuntimeError::IdentityChanged => {
            ApiError::conflict("Qoder Provider or Account identity changed during model discovery")
        }
        crate::state::QoderRuntimeError::MemoryCapacity => ApiError::service_unavailable_code(
            "tokenswitch_request_memory_exhausted",
            "Local process memory capacity is exhausted",
        ),
        crate::state::QoderRuntimeError::CredentialPersistenceDegraded => {
            ApiError::service_unavailable_code(
                "qoder_credential_persistence_degraded",
                "Qoder credentials are waiting for durable persistence",
            )
        }
        crate::state::QoderRuntimeError::InvalidAccount(message) => ApiError::bad_request(message),
        crate::state::QoderRuntimeError::Refresh(error) => qoder_refresh_api_error(error),
        crate::state::QoderRuntimeError::Upstream {
            status_code,
            retryable,
            ..
        } => {
            let status = StatusCode::from_u16(status_code).unwrap_or(StatusCode::BAD_GATEWAY);
            ApiError::new(
                if retryable && status != StatusCode::TOO_MANY_REQUESTS {
                    StatusCode::BAD_GATEWAY
                } else {
                    status
                },
                "Qoder live model discovery failed for the bound Account",
            )
        }
    }
}

async fn append_kimi_models(
    state: &ServerState,
    providers: &ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
    data: &mut Vec<OpenAiModel>,
) -> Option<crate::proxy::kimi_runtime::KimiModelCatalog> {
    let provider = resolve_kimi_catalog_provider(providers, app, provider_id)?;
    data.clear();
    let Some(plan) = providers.runtime_plan(provider.app, &provider.provider.id) else {
        return Some(crate::proxy::kimi_runtime::unavailable_catalog());
    };
    #[cfg(test)]
    let endpoint_override = provider
        .provider
        .settings_config
        .get("testKimiModelsUrl")
        .and_then(Value::as_str);
    let catalog = state
        .kimi_model_catalog(
            &plan,
            Duration::from_millis(plan.transport_policy.timeout_ms.max(1)),
            false,
            #[cfg(test)]
            endpoint_override,
        )
        .await;
    let owner = model_owner(provider);
    for (alias, row) in crate::proxy::kimi::catalog_aliases(&catalog.models, &plan.model_policy) {
        let raw = &row.raw;
        let k3 = row.id == crate::domain::kimi_cli::KIMI_K3_MODEL;
        let declared = raw
            .pointer("/think_efforts/valid_efforts")
            .or_else(|| raw.pointer("/reasoning/effort/valid"))
            .and_then(Value::as_array);
        let efforts = declared
            .filter(|_| {
                raw["supports_reasoning"] != false
                    && raw.pointer("/think_efforts/support") != Some(&Value::Bool(false))
            })
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| {
                        matches!(*s, "low" | "high" | "max")
                            || (!k3 && matches!(*s, "minimal" | "medium" | "xhigh"))
                    })
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            });
        let image = raw["supports_image_in"].as_bool();
        let modalities = raw
            .pointer("/modalities/input")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|s| *s == "text" || (*s == "image" && image != Some(false)))
                    .map(str::to_owned)
                    .collect()
            })
            .or_else(|| {
                image.map(|on| {
                    if on {
                        vec!["text".into(), "image".into()]
                    } else {
                        vec!["text".into()]
                    }
                })
            });
        data.push(OpenAiModel {
            route_details: ModelRouteDetails {
                upstream_default_reasoning_effort: raw
                    .pointer("/think_efforts/default_effort")
                    .or_else(|| raw.pointer("/reasoning/effort/default"))
                    .and_then(Value::as_str)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned),
                default_reasoning_effort: k3.then_some(crate::proxy::kimi::K3_DEFAULT_EFFORT),
                ..Default::default()
            },
            gemini_methods: None,
            id: alias.to_owned(),
            object: "model",
            owned_by: owner.clone(),
            reasoning_efforts: efforts,
            input_modalities: modalities,
            context_window: raw["context_length"]
                .as_u64()
                .filter(|n| *n > 0)
                .or_else(|| {
                    raw.pointer("/limit/context")
                        .and_then(Value::as_u64)
                        .filter(|n| *n > 0)
                }),
            supports_tools: raw["supports_tools"].as_bool(),
            max_output_tokens: None,
        });
    }
    data.sort_by(|left, right| left.id.cmp(&right.id));
    Some(catalog)
}

#[derive(Debug, Clone, Copy)]
struct CursorCatalogUse {
    stale: bool,
    fetched_at_ms: i64,
}

async fn append_cursor_api_key_models(
    state: &ServerState,
    providers: &ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
    data: &mut Vec<OpenAiModel>,
) -> Option<CursorCatalogUse> {
    let mut used_catalog: Option<CursorCatalogUse> = None;
    for provider in providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::CursorApiKey
            && app.is_none_or(|app| provider.app == app)
            && provider_id.is_none_or(|id| provider.provider.id == id)
    }) {
        let execution = match proxy::provider_ops::ProviderExecution::from_store_for_operation(
            providers,
            provider.clone(),
        ) {
            Ok(execution) => execution,
            Err(error) => {
                tracing::warn!(provider_id = %provider.provider.id, status = %error.status, "Cursor SDK model discovery runtime unavailable");
                continue;
            }
        };
        let (catalog, stale) = match cursor_models::sdk_catalog(state, &execution, false).await {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!(provider_id = %provider.provider.id, status = %error.status, "Cursor SDK model discovery failed");
                continue;
            }
        };
        used_catalog = Some(match used_catalog {
            Some(existing) => CursorCatalogUse {
                stale: existing.stale || stale,
                fetched_at_ms: existing.fetched_at_ms.min(catalog.fetched_at_ms),
            },
            None => CursorCatalogUse {
                stale,
                fetched_at_ms: catalog.fetched_at_ms,
            },
        });
        let owner = model_owner(provider);
        let mut occupied = data
            .iter()
            .map(|model| model.id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        for model in catalog.models {
            for id in cursor_catalog_ids(&model, &mut occupied) {
                data.push(OpenAiModel {
                    route_details: Default::default(),
                    gemini_methods: None,
                    id,
                    object: "model",
                    owned_by: owner.clone(),
                    reasoning_efforts: None,
                    input_modalities: None,
                    context_window: None,
                    supports_tools: None,
                    max_output_tokens: None,
                });
            }
        }
    }
    data.sort_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.owned_by.cmp(&right.owned_by))
    });
    used_catalog
}

fn cursor_catalog_ids(
    model: &str,
    occupied: &mut std::collections::BTreeSet<String>,
) -> Vec<String> {
    let model = model.trim();
    if model.is_empty() {
        return Vec::new();
    }
    std::iter::once(model.to_string())
        .chain(crate::proxy::cursor::model::cursor_namespaced_model_ids(
            model,
        ))
        .filter(|id| occupied.insert(id.clone()))
        .collect()
}

fn cursor_provider_api_key(provider: &StoredProvider) -> Option<String> {
    provider
        .provider
        .settings_config
        .get("apiKey")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            [
                "CURSOR_API_KEY",
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_API_KEY",
                "OPENAI_API_KEY",
                "API_KEY",
            ]
            .iter()
            .find_map(|key| {
                provider
                    .provider
                    .settings_config
                    .pointer(&format!("/env/{key}"))
                    .or_else(|| provider.provider.settings_config.get(*key))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            })
        })
}

#[cfg(test)]
mod cursor_provider_api_key_tests {
    use super::*;
    use crate::domain::providers::model::{AuthBinding, ProviderMeta};
    use crate::domain::providers::store::ProviderResourceMetadata;

    #[test]
    fn model_catalog_scope_matches_signed_share_and_selected_provider() {
        assert!(ensure_models_expected_binding(
            Some("share-a"),
            Some("provider-a"),
            Some("share-a"),
            "provider-a",
        )
        .is_ok());
        for (share, provider) in [
            (Some("share-b"), "provider-a"),
            (Some("share-a"), "provider-b"),
            (None, "provider-a"),
        ] {
            assert!(ensure_models_expected_binding(
                Some("share-a"),
                Some("provider-a"),
                share,
                provider,
            )
            .is_err());
        }
        assert!(ensure_models_expected_binding(None, None, Some("share-a"), "provider-a").is_ok());
    }

    fn cursor_provider(settings_config: Value) -> StoredProvider {
        StoredProvider {
            app: AppKind::Codex,
            provider: Provider {
                id: "cursor-static".to_string(),
                name: "Cursor API Key".to_string(),
                settings_config,
                category: None,
                meta: Some(ProviderMeta {
                    provider_type: Some(ProviderType::CursorApiKey.as_str().to_string()),
                    auth_binding: Some(AuthBinding {
                        source: Some("account".to_string()),
                        auth_provider: Some(ProviderType::CursorApiKey.as_str().to_string()),
                        account_id: Some("stale-metadata-account".to_string()),
                        auth_identity_generation: Some(8),
                    }),
                    ..Default::default()
                }),
                extra: Default::default(),
            },
            provider_type: ProviderType::CursorApiKey,
            provider_type_id: ProviderType::CursorApiKey.as_str().to_string(),
            resource: ProviderResourceMetadata::default(),
        }
    }

    #[test]
    fn cursor_catalog_keeps_non_conflicting_ids_and_namespaces_every_wire_model() {
        let mut occupied = ["cursor".to_string(), "shared-model".to_string()]
            .into_iter()
            .collect();

        let ids = cursor_catalog_ids("shared-model", &mut occupied);

        assert!(!ids.iter().any(|id| id == "shared-model"));
        assert!(ids.iter().any(|id| id == "cursor:shared-model"));
        assert!(ids.iter().any(|id| id == "cursor-agent:shared-model"));
        assert!(ids.iter().any(|id| id == "cursor-plan:shared-model"));
        assert!(ids.iter().any(|id| id == "cursor-ask:shared-model"));
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn stale_metadata_binding_does_not_supply_cursor_api_key() {
        let provider = cursor_provider(json!({}));

        assert_eq!(cursor_provider_api_key(&provider), None);
    }

    #[test]
    fn cursor_api_key_comes_from_provider_configuration() {
        let provider = cursor_provider(json!({
            "env": {"CURSOR_API_KEY": " provider-secret "}
        }));

        assert_eq!(
            cursor_provider_api_key(&provider).as_deref(),
            Some("provider-secret")
        );
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelsDispatchQuery {
    #[serde(default)]
    app: Option<AppKind>,
    #[serde(default, rename = "client_version")]
    client_version: Option<String>,
    #[serde(default)]
    expected_share_id: Option<String>,
    #[serde(default)]
    expected_provider_id: Option<String>,
}

async fn proxy_models_or_manifest(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(query): Query<ModelsDispatchQuery>,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    if query.app.is_none_or(|app| app == AppKind::Codex)
        && query
            .client_version
            .as_deref()
            .is_some_and(|version| !version.trim().is_empty())
    {
        return proxy::forward_codex_models_manifest(
            state,
            headers,
            query.client_version,
            query.expected_share_id,
            query.expected_provider_id,
        )
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error));
    }

    Ok(proxy_models(
        State(state),
        headers,
        Query(ModelsQuery {
            app: query.app,
            expected_share_id: query.expected_share_id,
            expected_provider_id: query.expected_provider_id,
        }),
    )
    .await?
    .into_response())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexModelsManifestQuery {
    #[serde(rename = "client_version")]
    client_version: Option<String>,
    expected_share_id: Option<String>,
    expected_provider_id: Option<String>,
}

async fn proxy_codex_models_manifest(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(query): Query<CodexModelsManifestQuery>,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_codex_models_manifest(
        state,
        headers,
        query.client_version,
        query.expected_share_id,
        query.expected_provider_id,
    )
    .await
    .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_codex_alpha_search(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_codex_alpha_search(state, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_responses_input_tokens(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    let (_provider_id, _share_guard) =
        validate_router_share_surface(&state, &headers, AppKind::Codex)
            .await
            .map_err(|error| {
                InferenceApiError::proxy(InferenceSurface::OpenAi, request_id.clone(), error)
            })?;
    responses_input_tokens_response(&headers, body, state.request_body_limits.default_bytes)
        .map_err(|error| InferenceApiError::api(InferenceSurface::OpenAi, request_id, error))
}

/// Estimates input tokens for `/v1/responses/input_tokens`.
///
/// `decoded_limit` is the default-lane cap from [`ServerState::request_body_limits`], so this
/// endpoint tracks the Router-driven ceiling instead of a private constant. Wire bytes were
/// already bounded by the ingress gate and the route's `DefaultBodyLimit`; this check only
/// backstops post-decompression growth.
fn responses_input_tokens_response(
    headers: &HeaderMap,
    body: Bytes,
    decoded_limit: usize,
) -> Result<Response, ApiError> {
    let body = crate::proxy::decode_request_body_for_proxy_with_limit(headers, body, decoded_limit)
        .map_err(ApiError::proxy)?;
    let request = serde_json::from_slice::<Value>(&body)
        .map_err(|error| ApiError::bad_request(format!("invalid token count JSON: {error}")))?;
    let input_tokens =
        crate::proxy::cursor::request_builder::estimate_responses_input_tokens(&request)
            .map_err(ApiError::bad_request)?;
    let mut response = Json(json!({
        "object": "response.input_tokens",
        "input_tokens": input_tokens,
        "estimated": true,
        "estimation_method": "cursor_canonical_prompt_characters"
    }))
    .into_response();
    response.headers_mut().insert(
        "x-tokenswitch-token-count",
        HeaderValue::from_static("estimated"),
    );
    Ok(response)
}

#[cfg(test)]
mod responses_input_token_tests {
    use std::io::Write;

    use flate2::write::GzEncoder;
    use flate2::Compression;

    use super::*;

    #[tokio::test]
    async fn compressed_input_token_request_is_bounded_after_decode() {
        let limit = 2 * 1024 * 1024;
        let oversized = json!({"input": "x".repeat(limit)}).to_string();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(oversized.as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::CONTENT_ENCODING,
            HeaderValue::from_static("gzip"),
        );

        let error =
            responses_input_tokens_response(&headers, Bytes::from(compressed), limit).unwrap_err();

        assert_eq!(error.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(error.message.contains("2097152 byte limit"));
    }

    #[tokio::test]
    async fn input_token_limit_follows_the_configured_default_lane() {
        let payload = json!({"input": "x".repeat(4 * 1024)}).to_string();
        let body = Bytes::from(payload);
        let headers = HeaderMap::new();

        // The legacy hardcoded ceiling was 2 MiB; a smaller configured lane must now bind.
        let error = responses_input_tokens_response(&headers, body.clone(), 1024).unwrap_err();
        assert_eq!(error.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(error.message.contains("1024 byte limit"));

        // ...and a larger configured lane must let the same body through.
        let response =
            responses_input_tokens_response(&headers, body, 8 * 1024 * 1024).expect("within limit");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    fn input_token_estimate_rejects_invalid_tool_schema() {
        let body = Bytes::from(
            json!({
                "input":"lookup",
                "tools":[{
                    "type":"function",
                    "name":"lookup",
                    "parameters":{"type":"object","properties":{"q":{"type":"wat"}}}
                }]
            })
            .to_string(),
        );
        let error =
            responses_input_tokens_response(&HeaderMap::new(), body, 1024 * 1024).unwrap_err();
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
        assert!(error.message.contains("invalid_tool_schema"));
    }
}

fn resolve_grok_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::GrokOAuth
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_kimi_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::KimiCode
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_qoder_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::QoderCosy
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_opencode_zen_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::OpenCodeZen
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_trae_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type.is_trae()
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_claude_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::ClaudeOAuth
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_kiro_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::KiroOAuth
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn resolve_amazon_q_catalog_provider<'a>(
    providers: &'a crate::domain::providers::store::ProviderStore,
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Option<&'a StoredProvider> {
    let provider_id = provider_id.map(str::trim).filter(|id| !id.is_empty())?;
    let mut matches = providers.providers.iter().filter(|provider| {
        provider.provider_type == ProviderType::AmazonQOAuth
            && provider.provider.id == provider_id
            && app.is_none_or(|app| provider.app == app)
    });
    let provider = matches.next()?;
    matches.next().is_none().then_some(provider)
}

fn kiro_catalog_managed_account_binding(
    providers: &crate::domain::providers::store::ProviderStore,
    provider: &StoredProvider,
) -> Option<(String, u64)> {
    let plan = providers.runtime_plan(provider.app, &provider.provider.id)?;
    if plan.provider_revision != provider.resource.revision
        || plan.configuration_state == RuntimeConfigurationState::NeedsAttention
        || plan.driver_id.as_str() != "special.kiro"
    {
        return None;
    }
    match &plan.auth_ref {
        RuntimeAuthRef::ManagedAccount {
            account_id,
            expected_provider_type: ProviderType::KiroOAuth,
            auth_identity_generation,
        } if !account_id.trim().is_empty() => Some((account_id.clone(), *auth_identity_generation)),
        _ => None,
    }
}

fn amazon_q_catalog_managed_account_binding(
    providers: &crate::domain::providers::store::ProviderStore,
    provider: &StoredProvider,
) -> Option<(String, u64)> {
    let plan = providers.runtime_plan(provider.app, &provider.provider.id)?;
    if plan.provider_revision != provider.resource.revision
        || plan.configuration_state == RuntimeConfigurationState::NeedsAttention
        || plan.driver_id.as_str() != "special.amazon_q"
    {
        return None;
    }
    match &plan.auth_ref {
        RuntimeAuthRef::ManagedAccount {
            account_id,
            expected_provider_type: ProviderType::AmazonQOAuth,
            auth_identity_generation,
        } if !account_id.trim().is_empty() => Some((account_id.clone(), *auth_identity_generation)),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod grok_catalog_provider_tests {
    use super::*;
    use crate::clients::oauth::cursor::{
        CursorApiKeyVerifier, CursorPublicApiError, VerifiedCursorApiKey,
    };
    use crate::domain::providers::credentials::CredentialPatch;
    use crate::domain::providers::model::{AuthBinding, Provider, ProviderMeta};
    use crate::domain::providers::registry::ProfileId;
    use crate::domain::providers::store::ProviderStore;
    use crate::domain::settings::config::RouterIdentity;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    use tower::ServiceExt;

    const TEST_ROUTER_DOMAIN: &str = "router.test";
    const TEST_INSTALLATION_ID: &str = "inst-api-tests";
    const TEST_CONTROL_SECRET: &str = "api-test-control-secret-0123456789";
    static TEST_INGRESS_REQUEST_SEQUENCE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(1);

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
                account_id: "cursor-catalog-fixture".to_string(),
                principal_source: "user_id".to_string(),
                email: Some("cursor-catalog@example.com".to_string()),
                display_name: Some("Cursor Catalog Fixture".to_string()),
                credential_name: Some("Fixture key".to_string()),
                subscription_level: Some("Cursor Pro".to_string()),
                quota: None,
                dashboard_errors: Vec::new(),
                profile: json!({"source": "cursor_catalog_fixture"}),
            })
        }
    }

    fn unique_test_ingress_request_id(prefix: &str) -> String {
        format!(
            "{prefix}-{}",
            TEST_INGRESS_REQUEST_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )
    }

    fn catalog_test_state(name: &str) -> ServerState {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        crate::state::ServerStateInner::load(
            crate::cli::Cli {
                host: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                port: 0,
                config_dir: Some(
                    std::env::temp_dir()
                        .join(format!("tokenswitch-client-model-catalog-{name}-{nanos}")),
                ),
                web_dist_dir: None,
                log_level: "warn".to_string(),
                command: None,
            },
            std::sync::Arc::new(crate::logging::LogCapture::new(
                crate::logging::RING_BUFFER_CAPACITY,
            )),
        )
        .unwrap()
    }

    fn cursor_catalog_test_state(name: &str) -> ServerState {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        crate::state::ServerStateInner::load_with_cursor_api_key_verifier(
            crate::cli::Cli {
                host: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                port: 0,
                config_dir: Some(
                    std::env::temp_dir()
                        .join(format!("tokenswitch-client-cursor-catalog-{name}-{nanos}")),
                ),
                web_dist_dir: None,
                log_level: "warn".to_string(),
                command: None,
            },
            std::sync::Arc::new(crate::logging::LogCapture::new(
                crate::logging::RING_BUFFER_CAPACITY,
            )),
            std::sync::Arc::new(AcceptCursorApiKeyVerifier),
        )
        .unwrap()
    }

    pub(super) async fn request_json(
        state: &ServerState,
        request: Request,
        expected: StatusCode,
    ) -> Value {
        let response = app_router(state.clone()).oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 128 * 1024)
            .await
            .unwrap();
        assert_eq!(status, expected, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    pub(super) async fn signed_catalog_get(
        state: &ServerState,
        share: &str,
        path: &str,
        expected: StatusCode,
    ) -> Value {
        let req = Request::builder().uri(path).body(Body::empty()).unwrap();
        let signed = router_ingress_request(req, "bound-catalog", Some(share)).await;
        request_json(state, signed, expected).await
    }

    pub(super) async fn admin_catalog(
        state: &ServerState,
        provider: &str,
        expected: StatusCode,
    ) -> Value {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/providers/{provider}/fetch-models"))
            .header("authorization", "Bearer catalog-admin")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"app":"codex","timeoutMs":3000}"#))
            .unwrap();
        request_json(state, request, expected).await
    }

    pub(super) async fn configure_test_router(state: &ServerState) {
        let mut config = state.config_snapshot().await;
        config.router.domain = Some(TEST_ROUTER_DOMAIN.to_string());
        config.router.identity = Some(RouterIdentity {
            installation_id: TEST_INSTALLATION_ID.to_string(),
            public_key: "public-key".to_string(),
            private_key: "private-key".to_string(),
            control_secret: Some(TEST_CONTROL_SECRET.to_string()),
        });
        state.replace_config(config).await.unwrap();
    }

    async fn configure_test_share(state: &ServerState, share_id: &str, app: AppKind) {
        configure_test_share_with_provider_type(state, share_id, app, ProviderType::GrokOAuth)
            .await;
    }

    async fn configure_test_share_with_provider_type(
        state: &ServerState,
        share_id: &str,
        app: AppKind,
        provider_type: ProviderType,
    ) {
        let provider_id = format!("{share_id}-provider");
        let provider_id_for_store = provider_id.clone();
        let provider_name = format!("{share_id} Provider");
        let managed_account_id = format!("{share_id}-account");
        if provider_type == ProviderType::ClaudeOAuth {
            let account_id = managed_account_id.clone();
            state
                .mutate_accounts_immediate(move |accounts| {
                    accounts.upsert(
                        serde_json::from_value(json!({
                            "id": account_id,
                            "providerType": "claude_oauth",
                            "accessToken": "test-access-token",
                            "expiresAt": i64::MAX / 2
                        }))
                        .unwrap(),
                    );
                })
                .await
                .unwrap();
        }
        let auth_binding = (provider_type == ProviderType::ClaudeOAuth).then(|| AuthBinding {
            source: Some("account_store".to_string()),
            auth_provider: Some(provider_type.as_str().to_string()),
            account_id: Some(managed_account_id),
            auth_identity_generation: Some(1),
        });
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    app,
                    Provider {
                        id: provider_id_for_store,
                        name: provider_name,
                        settings_config: json!({}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some(provider_type.as_str().to_string()),
                            auth_binding,
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                )
            })
            .await
            .unwrap();
        configure_test_share_binding(state, share_id, app, provider_id, provider_type).await;
    }

    pub(super) async fn configure_test_share_binding(
        state: &ServerState,
        share_id: &str,
        app: AppKind,
        provider_id: String,
        provider_type: ProviderType,
    ) {
        state
            .mutate_shares_immediate(|shares| {
                shares
                    .upsert(UpsertShareInput {
                        id: Some(share_id.to_string()),
                        owner_email: Some("owner@example.com".to_string()),
                        app,
                        provider_id: provider_id.clone(),
                        provider_type,
                        display_name: Some(share_id.to_string()),
                        enabled: Some(true),
                        status: Some("active".to_string()),
                        subscription_level: None,
                        account_email: None,
                        quota_percent: None,
                        tunnel_subdomain: Some(share_id.to_string()),
                        token_limit: None,
                        parallel_limit: None,
                        expires_at: None,
                        free_access: Some(false),
                        allow_personal_credits: None,
                        auto_consume_banked_reset: None,
                        banked_reset_expiry_lead_minutes: None,
                        previous_response_cache_enabled: None,
                        grok_media_policy: None,
                        auto_start: Some(true),
                        description: None,
                        enabled_apps: None,
                        bindings: vec![ShareBinding {
                            app,
                            provider_id,
                            provider_type,
                        }],
                        runtime_snapshot: None,
                        user_grants: Default::default(),
                    })
                    .unwrap()
            })
            .await
            .unwrap();
    }

    pub(super) async fn router_ingress_request(
        request: Request,
        request_id: &str,
        share_id: Option<&str>,
    ) -> Request {
        router_ingress_request_at(
            request,
            request_id,
            share_id,
            chrono::Utc::now().timestamp_millis(),
        )
        .await
    }

    async fn router_ingress_request_at(
        request: Request,
        request_id: &str,
        share_id: Option<&str>,
        issued_at_ms: i64,
    ) -> Request {
        router_ingress_request_with_version_at(
            request,
            &unique_test_ingress_request_id(request_id),
            share_id,
            crate::clients::router::ingress::SIGNATURE_VERSION_V2,
            issued_at_ms,
        )
        .await
    }

    async fn router_ingress_request_with_version_at(
        request: Request,
        request_id: &str,
        share_id: Option<&str>,
        signature_version: u8,
        issued_at_ms: i64,
    ) -> Request {
        signed_catalog_request(
            request,
            request_id,
            share_id,
            signature_version,
            issued_at_ms,
            "share--client.router.test",
            "owner@example.com",
        )
        .await
    }
    async fn signed_catalog_request(
        request: Request,
        request_id: &str,
        share_id: Option<&str>,
        signature_version: u8,
        issued_at_ms: i64,
        host: &str,
        email: &str,
    ) -> Request {
        let method = request.method().as_str().to_string();
        let path_and_query = request
            .uri()
            .path_and_query()
            .map(|target| target.as_str().to_string())
            .unwrap_or_else(|| "/".to_string());
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        let (method, path_and_query, body_sha256) =
            if signature_version == crate::clients::router::ingress::SIGNATURE_VERSION_V2 {
                (
                    method,
                    path_and_query,
                    crate::clients::router::ingress::body_sha256_hex(&body),
                )
            } else {
                (String::new(), String::new(), String::new())
            };
        let context = crate::clients::router::ingress::IngressContext {
            signature_version,
            protocol_epoch: crate::clients::router::ingress::PROTOCOL_EPOCH.to_string(),
            router_id: TEST_ROUTER_DOMAIN.to_string(),
            route_id: share_id
                .map(|share_id| format!("share:{share_id}"))
                .unwrap_or_else(|| format!("client:{TEST_INSTALLATION_ID}")),
            installation_id: TEST_INSTALLATION_ID.to_string(),
            target_lane_id: TEST_INSTALLATION_ID.to_string(),
            public_host: host.to_owned(),
            share_id: share_id.map(str::to_string),
            request_id: request_id.to_string(),
            user_email: Some(email.to_owned()),
            user_role: share_id.is_none().then(|| "owner".to_string()),
            user_country: Some("JP".to_string()),
            is_health_check: false,
            method,
            path_and_query,
            body_sha256,
            issued_at_ms,
        };
        let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&context).unwrap());
        let mut mac = Hmac::<Sha256>::new_from_slice(TEST_CONTROL_SECRET.as_bytes()).unwrap();
        mac.update(match signature_version {
            crate::clients::router::ingress::SIGNATURE_VERSION_V1 => {
                b"tokenswitch-router-ingress-v1\n"
            }
            crate::clients::router::ingress::SIGNATURE_VERSION_V2 => {
                b"tokenswitch-router-ingress-v2\n"
            }
            _ => panic!("unsupported test signature version"),
        });
        mac.update(crate::clients::router::ingress::PROTOCOL_EPOCH.as_bytes());
        mac.update(b"\n");
        mac.update(encoded.as_bytes());
        let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        let mut request = Request::from_parts(parts, Body::from(body));
        request.headers_mut().insert(
            crate::clients::router::ingress::INGRESS_CONTEXT_HEADER,
            encoded.parse().unwrap(),
        );
        request.headers_mut().insert(
            crate::clients::router::ingress::INGRESS_SIGNATURE_HEADER,
            signature.parse().unwrap(),
        );
        request
    }

    #[tokio::test]
    async fn market_workspace_roles_and_export_use_the_live_lease() {
        use crate::market_lease::{Command, Grant, Operation, Workspace};
        let physical = catalog_test_state("market-roles");
        let root = physical.config_dir.clone();
        configure_test_router(&physical).await;
        let owner = "owner@example.com";
        let tenant = "tenant@example.com";
        let alias = "rent-0123456789abcdef0123";
        let lease = "00000000-0000-4000-8000-000000000001";
        let mut config = physical.config_snapshot().await;
        config.owner.email = Some(owner.into());
        config.client.tunnel_subdomain = Some("seller-client".into());
        physical.replace_config(config).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        physical
            .market_workspace
            .apply(
                Command {
                    sequence: 1,
                    action: Operation::List {
                        owner_email: owner.into(),
                    },
                },
                owner,
                now,
                true,
            )
            .unwrap();
        physical
            .market_workspace
            .apply(
                Command {
                    sequence: 2,
                    action: Operation::Begin {
                        grant: Grant {
                            buyer_id: None,
                            lease_id: lease.into(),
                            alias: alias.into(),
                            tenant_email: tenant.into(),
                            expires_at: now + 3600,
                        },
                    },
                },
                owner,
                now,
                true,
            )
            .unwrap();
        drop(physical);
        let cli = crate::cli::Cli {
            host: std::net::Ipv4Addr::LOCALHOST.into(),
            port: 0,
            config_dir: Some(root.clone()),
            web_dist_dir: None,
            log_level: "warn".into(),
            command: None,
        };
        let state = crate::state::ServerStateInner::load(
            cli,
            std::sync::Arc::new(crate::logging::LogCapture::new(8)),
        )
        .unwrap();
        assert_ne!(state.config_dir, root);
        use super::session::{resolve_web_admin_principal, WebPrincipalSource};
        let mut sources = HeaderMap::new();
        state
            .push_session(crate::state::Session {
                token: "local-owner-session".into(),
            })
            .await;
        sources.insert(
            header::AUTHORIZATION,
            "Bearer local-owner-session".parse().unwrap(),
        );
        assert!(resolve_web_admin_principal(&state, &sources)
            .await
            .unwrap()
            .is_none());
        sources.insert("x-tokenswitch-web-user-email", owner.parse().unwrap());
        assert!(resolve_web_admin_principal(&state, &sources)
            .await
            .unwrap()
            .is_none());
        sources.insert("x-tokenswitch-web-user-email", tenant.parse().unwrap());
        assert!(resolve_web_admin_principal(&state, &sources)
            .await
            .unwrap()
            .is_none());
        sources.insert(
            "x-tokenswitch-client-tunnel-subdomain",
            alias.parse().unwrap(),
        );
        assert_eq!(
            resolve_web_admin_principal(&state, &sources)
                .await
                .unwrap()
                .unwrap()
                .source,
            WebPrincipalSource::LeaseTenant
        );
        let app = app_router(state.clone());
        for (method, path, who, label, expected) in [
            (
                "GET",
                "/web-api/market/workspace",
                tenant,
                alias,
                StatusCode::OK,
            ),
            (
                "POST",
                "/web-api/market/token",
                owner,
                "seller-client",
                StatusCode::FORBIDDEN,
            ),
            (
                "GET",
                "/web-api/market/workspace",
                owner,
                "seller-client",
                StatusCode::FORBIDDEN,
            ),
            (
                "GET",
                "/web-api/market/workspace",
                owner,
                alias,
                StatusCode::FORBIDDEN,
            ),
            ("GET", "/api/config", tenant, alias, StatusCode::FORBIDDEN),
            (
                "GET",
                "/web-api/terminal/stream",
                owner,
                "seller-client",
                StatusCode::FORBIDDEN,
            ),
            (
                "POST",
                "/web-api/auth/password/login",
                owner,
                "seller-client",
                StatusCode::FORBIDDEN,
            ),
            (
                "POST",
                "/api/accounts/kiro/local/import",
                tenant,
                alias,
                StatusCode::FORBIDDEN,
            ),
            (
                "GET",
                "/web-api/terminal/stream",
                tenant,
                alias,
                StatusCode::FORBIDDEN,
            ),
            (
                "POST",
                "/web-api/invoke/list_shares",
                owner,
                "seller-client",
                StatusCode::FORBIDDEN,
            ),
            ("GET", "/api/accounts", tenant, alias, StatusCode::OK),
            (
                "POST",
                "/web-api/market/token",
                tenant,
                alias,
                StatusCode::OK,
            ),
            (
                "POST",
                "/web-api/market/backups",
                tenant,
                alias,
                StatusCode::OK,
            ),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            let request = signed_catalog_request(
                request,
                &unique_test_ingress_request_id("workspace"),
                None,
                crate::clients::router::ingress::SIGNATURE_VERSION_V2,
                chrono::Utc::now().timestamp_millis(),
                &format!("{label}.router.test"),
                who,
            )
            .await;
            let response = app.clone().oneshot(request).await.unwrap();
            let code = response.status();
            let body = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
                .await
                .unwrap();
            assert_eq!(
                code,
                expected,
                "{method} {path}: {}",
                String::from_utf8_lossy(&body[..body.len().min(180)])
            );
            if path == "/web-api/market/backups" {
                let mut archive = zip::ZipArchive::new(std::io::Cursor::new(body)).unwrap();
                let manifest = archive
                    .file_names()
                    .find(|n| n.ends_with("/manifest.json"))
                    .unwrap()
                    .to_owned();
                let manifest: crate::infra::backup::BackupManifest =
                    serde_json::from_reader(archive.by_name(&manifest).unwrap()).unwrap();
                assert!(manifest
                    .files
                    .iter()
                    .all(|f| crate::market_lease::portable_name(&f.file_name)));
                state.restore_backup_command(manifest.id).await.unwrap();
                assert_eq!(
                    state.config_snapshot().await.share_owner_email(),
                    Some(tenant)
                );
            } else if path == "/web-api/market/workspace" && code == StatusCode::OK {
                let payload: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(payload["role"], "tenant");
                assert_eq!(payload["leaseId"], lease);
                assert!(payload.get("maintenance").is_none());
            }
        }
        let policy = crate::domain::settings::config::UpgradePolicyConfig {
            auto_upgrade_enabled: true,
            auto_upgrade_check_interval_minutes: 27,
            delegate_upgrade_to_router_owner: false,
        };
        let original =
            crate::domain::settings::config::ServerConfig::load_or_default(&root).unwrap();
        state.set_tenant_upgrade_policy(policy).await.unwrap();
        let persisted =
            crate::domain::settings::config::ServerConfig::load_or_default(&root).unwrap();
        assert_eq!(persisted.enable_web_terminal, original.enable_web_terminal);
        assert_eq!(
            persisted.upgrade_policy.auto_upgrade_check_interval_minutes,
            original.upgrade_policy.auto_upgrade_check_interval_minutes
        );
        assert_eq!(persisted.owner.email.as_deref(), Some(owner));
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/accounts")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            Workspace::open(root.clone()).unwrap().view().events.len(),
            0
        );
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn ingress_freshness_rejections_include_internal_diagnostics() {
        let state = catalog_test_state("ingress-freshness-diagnostics");
        configure_test_router(&state).await;
        let app = app_router(state);
        let now_ms = chrono::Utc::now().timestamp_millis();

        for (issued_at_ms, expected_code) in [
            (
                now_ms - crate::clients::router::ingress::DEFAULT_MAX_CONTEXT_AGE_MS - 1_000,
                "expired",
            ),
            (
                now_ms + crate::clients::router::ingress::DEFAULT_FUTURE_CLOCK_SKEW_MS + 1_000,
                "future_timestamp",
            ),
        ] {
            let response = app
                .clone()
                .oneshot(
                    router_ingress_request_at(
                        axum::http::Request::builder()
                            .uri("/web-api/auth/methods")
                            .body(Body::empty())
                            .unwrap(),
                        "freshness-rejection",
                        None,
                        issued_at_ms,
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(
                response
                    .headers()
                    .get(crate::clients::router::ingress::INTERNAL_INGRESS_ERROR_HEADER)
                    .and_then(|value| value.to_str().ok()),
                Some(expected_code)
            );
            assert!(response
                .headers()
                .contains_key(crate::clients::router::ingress::INTERNAL_INGRESS_AGE_MS_HEADER));
            assert!(response.headers().contains_key(
                crate::clients::router::ingress::INTERNAL_INGRESS_SERVER_TIME_MS_HEADER
            ));
            assert!(axum::body::to_bytes(response.into_body(), 1)
                .await
                .unwrap()
                .is_empty());
        }
    }

    #[tokio::test]
    async fn claude_oauth_models_route_uses_versioned_static_catalog() {
        let state = catalog_test_state("claude-oauth-static-models");
        configure_test_router(&state).await;
        configure_test_share_with_provider_type(
            &state,
            "share-claude-models",
            AppKind::Claude,
            ProviderType::ClaudeOAuth,
        )
        .await;
        let app = app_router(state);

        let response = app
            .oneshot(
                router_ingress_request(
                    Request::builder()
                        .method(Method::GET)
                        .uri("/v1/models?app=claude")
                        .body(Body::empty())
                        .unwrap(),
                    "claude-oauth-models",
                    Some("share-claude-models"),
                )
                .await,
            )
            .await
            .unwrap();

        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["object"], "list");
        assert_eq!(body["source"], "claude_code_wire_profile");
        assert_eq!(body["stale"], false);
        assert_eq!(
            body["fetchedAtMs"],
            crate::clients::oauth::claude_models::CLAUDE_MODEL_CATALOG_CAPTURED_AT_MS
        );
        let models = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|model| model["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        let mut expected = crate::clients::oauth::claude_models::CLAUDE_MODEL_IDS.to_vec();
        expected.sort_unstable();
        assert_eq!(models, expected);
        let opus = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|model| model["id"] == "claude-opus-5-5")
            .unwrap();
        assert_eq!(opus["contextWindow"], 1_000_000);
        assert_eq!(opus["inputModalities"], json!(["text", "image"]));
        assert_eq!(
            opus["reasoningEfforts"],
            json!(["low", "medium", "high", "xhigh", "max"])
        );
        assert_eq!(opus["supportsTools"], true);
    }

    #[tokio::test]
    async fn model_catalog_receipt_scope_checks_signed_share_before_selection() {
        let state = catalog_test_state("model-catalog-receipt-scope");
        configure_test_router(&state).await;
        configure_test_share_with_provider_type(
            &state,
            "share-catalog-scope",
            AppKind::Claude,
            ProviderType::ClaudeOAuth,
        )
        .await;
        let app = app_router(state);
        for (suffix, expected_status) in [
            (
                "expectedShareId=share-catalog-scope&expectedProviderId=share-catalog-scope-provider",
                StatusCode::OK,
            ),
            (
                "expectedShareId=other-share&expectedProviderId=share-catalog-scope-provider",
                StatusCode::CONFLICT,
            ),
            (
                "expectedShareId=share-catalog-scope&expectedProviderId=other-provider",
                StatusCode::CONFLICT,
            ),
        ] {
            let response = app
                .clone()
                .oneshot(
                    router_ingress_request(
                        Request::builder()
                            .method(Method::GET)
                            .uri(format!("/v1/models?app=claude&{suffix}"))
                            .body(Body::empty())
                            .unwrap(),
                        "catalog-receipt-scope",
                        Some("share-catalog-scope"),
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected_status, "{suffix}");
        }
    }

    #[tokio::test]
    async fn signed_share_cannot_discover_or_invoke_retired_gemini() {
        const SHARE: &str = "retired-gemini";
        let state = catalog_test_state(SHARE);
        configure_test_router(&state).await;
        configure_test_share_with_provider_type(
            &state,
            SHARE,
            AppKind::Gemini,
            ProviderType::GrokOAuth,
        )
        .await;
        assert!(state
            .provider_runtime_plan(AppKind::Gemini, "retired-gemini-provider")
            .await
            .is_none());
        let app = app_router(state);
        for (method, path) in [
            (Method::GET, "/v1beta/models"),
            (Method::GET, "/gemini/v1/models/demo"),
            (Method::GET, "/v1/models?app=gemini"),
            (Method::GET, "/v1/models?app=gemini&client_version=0.99.0"),
            (Method::POST, "/v1beta/models/demo:generateContent"),
            (
                Method::POST,
                "/gemini/v1beta/models/demo:streamGenerateContent",
            ),
            (Method::POST, "/v1/models/demo:countTokens"),
        ] {
            let req = router_ingress_request(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
                "retired-gemini-client",
                Some(SHARE),
            )
            .await;
            let response = app.clone().oneshot(req).await.unwrap();
            assert!(
                response.status().is_client_error(),
                "{path}: {}",
                response.status()
            );
        }
    }

    #[tokio::test]
    async fn claude_cursor_api_key_models_use_only_the_exact_encrypted_provider_scope() {
        const PROVIDER_ID: &str = "claude-cursor-api-key-catalog";
        const SHARE_ID: &str = "share-claude-cursor-catalog";
        const API_KEY: &str = "cursor-catalog-plaintext-secret";

        let state = cursor_catalog_test_state("claude-exact-scope");
        configure_test_router(&state).await;
        let stored = state
            .upsert_provider_command(
                AppKind::Claude,
                Provider {
                    id: PROVIDER_ID.to_string(),
                    name: "Claude Cursor API Key catalog".to_string(),
                    settings_config: json!({}),
                    category: None,
                    meta: Some(ProviderMeta {
                        provider_type: Some(ProviderType::CursorApiKey.as_str().to_string()),
                        ..Default::default()
                    }),
                    extra: Default::default(),
                },
                Some(ProfileId::parse("claude.cursor_api_key").unwrap()),
                None,
                Some("claude-cursor-api-key-catalog-create".to_string()),
                std::collections::BTreeMap::from([(
                    "/settingsConfig/apiKey".to_string(),
                    CredentialPatch::Replace {
                        value: API_KEY.to_string(),
                    },
                )]),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.provider_type, ProviderType::CursorApiKey);
        let committed = state.providers_snapshot().await;
        let committed_provider = committed
            .providers
            .iter()
            .find(|provider| provider.app == AppKind::Claude && provider.provider.id == PROVIDER_ID)
            .unwrap();
        assert_eq!(
            committed_provider.resource.revision,
            stored.resource.revision
        );
        assert_eq!(
            committed_provider.resource.credential_generation,
            stored.resource.credential_generation
        );
        assert_eq!(
            committed_provider.provider.settings_config["apiKey"],
            crate::domain::providers::credentials::SECRET_KEEP_SENTINEL
        );
        let persisted = std::fs::read_to_string(crate::domain::providers::store::providers_path(
            &state.config_dir,
        ))
        .unwrap();
        assert!(persisted.contains("s2-encrypted-typed-records"));
        assert!(!persisted.contains(API_KEY));

        let account_count_before = state.accounts_snapshot().await.accounts.len();
        let account_snapshot = state
            .cursor_account_snapshot(
                crate::domain::providers::registry::ProviderKey::new(AppKind::Claude, PROVIDER_ID)
                    .unwrap(),
                true,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            account_snapshot
                .account
                .data
                .as_ref()
                .and_then(|account| account.email.as_deref()),
            Some("cursor-catalog@example.com")
        );
        assert_eq!(
            account_snapshot
                .account
                .data
                .as_ref()
                .and_then(|account| account.subscription_level.as_deref()),
            Some("Cursor Pro")
        );
        assert_eq!(
            state.accounts_snapshot().await.accounts.len(),
            account_count_before,
            "Cursor API-key snapshots must remain Provider-owned"
        );

        configure_test_share_binding(
            &state,
            SHARE_ID,
            AppKind::Claude,
            PROVIDER_ID.to_string(),
            ProviderType::CursorApiKey,
        )
        .await;

        let runtime_plan = state
            .provider_runtime_plan(AppKind::Claude, PROVIDER_ID)
            .await
            .unwrap();
        assert_eq!(runtime_plan.driver_id.as_str(), "special.cursor");
        assert_ne!(
            runtime_plan.configuration_state,
            RuntimeConfigurationState::NeedsAttention,
            "{:?}",
            runtime_plan.warnings
        );
        assert!(matches!(
            runtime_plan.auth_ref,
            RuntimeAuthRef::StaticCredential {
                credential_generation,
                ..
            } if credential_generation == stored.resource.credential_generation
        ));
        let key_hash = hex::encode(sha2::Sha256::digest(API_KEY.as_bytes()));
        let exact_scope = crate::proxy::cursor::credential_cache::CursorModelCatalogScope::derive(
            AppKind::Claude.as_str(),
            PROVIDER_ID,
            stored.resource.revision,
            stored.resource.credential_generation,
            &runtime_plan.runtime_fingerprint,
            &key_hash,
        );
        let materialized = committed
            .materialize_provider_record(committed_provider)
            .unwrap();
        let materialized_api_key = cursor_provider_api_key(&materialized).unwrap();
        assert_eq!(materialized_api_key, API_KEY);
        let committed_scope =
            crate::proxy::cursor::credential_cache::CursorModelCatalogScope::derive(
                committed_provider.app.as_str(),
                &committed_provider.provider.id,
                committed_provider.resource.revision,
                committed_provider.resource.credential_generation,
                &runtime_plan.runtime_fingerprint,
                &hex::encode(sha2::Sha256::digest(materialized_api_key.as_bytes())),
            );
        assert_eq!(exact_scope, committed_scope);
        let distractor_scope =
            crate::proxy::cursor::credential_cache::CursorModelCatalogScope::derive(
                AppKind::Codex.as_str(),
                PROVIDER_ID,
                stored.resource.revision,
                stored.resource.credential_generation,
                &runtime_plan.runtime_fingerprint,
                &key_hash,
            );
        let now = crate::infra::time::now_ms() as i64;
        state
            .cursor_model_catalogs
            .insert(
                exact_scope.clone(),
                vec!["cursor-exact-model".to_string()],
                now,
                60_000,
            )
            .await;
        assert_eq!(
            state
                .cursor_model_catalogs
                .fresh(&exact_scope, now)
                .await
                .unwrap()
                .models,
            ["cursor-exact-model"]
        );
        state
            .cursor_model_catalogs
            .insert(
                distractor_scope,
                vec!["cursor-cross-scope-model".to_string()],
                now,
                60_000,
            )
            .await;

        let upstream_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let requests_for_proxy = std::sync::Arc::clone(&upstream_requests);
        let proxy_listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let proxy_address = proxy_listener.local_addr().unwrap();
        let proxy_server = tokio::spawn(async move {
            axum::serve(
                proxy_listener,
                Router::new().fallback(any(move || {
                    let requests = std::sync::Arc::clone(&requests_for_proxy);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        StatusCode::BAD_GATEWAY
                    }
                })),
            )
            .await
            .unwrap();
        });
        *state.http_client.write().await =
            crate::infra::http::test_outbound_client_builder_with_proxy(&format!(
                "http://{proxy_address}"
            ))
            .unwrap()
            .build()
            .unwrap();

        let app = app_router(state.clone());
        let response = app
            .clone()
            .oneshot(
                router_ingress_request(
                    Request::builder()
                        .method(Method::GET)
                        .uri("/v1/models?app=claude")
                        .body(Body::empty())
                        .unwrap(),
                    "claude-cursor-models",
                    Some(SHARE_ID),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 64 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        let names = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|model| model["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert!(names.contains(&"cursor-exact-model"));
        assert!(!names
            .iter()
            .any(|name| name.contains("cursor-cross-scope-model")));
        assert_eq!(
            upstream_requests.load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        state
            .cursor_model_catalogs
            .insert(exact_scope, Vec::new(), now.saturating_add(1), 60_000)
            .await;
        let response = app
            .oneshot(
                router_ingress_request(
                    Request::builder()
                        .method(Method::GET)
                        .uri("/v1/models?app=claude")
                        .body(Body::empty())
                        .unwrap(),
                    "claude-cursor-models-empty",
                    Some(SHARE_ID),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 64 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["data"], json!([]));
        assert_eq!(
            upstream_requests.load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        proxy_server.abort();
    }

    #[tokio::test]
    async fn cursor_api_key_catalog_does_not_publish_after_provider_credential_rotation() {
        const PROVIDER_ID: &str = "cursor-catalog-rotation";
        let state = cursor_catalog_test_state("cursor-catalog-rotation");
        let provider = || Provider {
            id: PROVIDER_ID.to_string(),
            name: "Cursor catalog rotation".to_string(),
            settings_config: json!({}),
            category: None,
            meta: Some(ProviderMeta {
                provider_type: Some(ProviderType::CursorApiKey.as_str().to_string()),
                ..Default::default()
            }),
            extra: Default::default(),
        };
        state
            .upsert_provider_command(
                AppKind::Claude,
                provider(),
                Some(ProfileId::parse("claude.cursor_api_key").unwrap()),
                None,
                Some("cursor-catalog-rotation-initial".to_string()),
                std::collections::BTreeMap::from([(
                    "/settingsConfig/apiKey".to_string(),
                    CredentialPatch::Replace {
                        value: "cursor-old-api-key".to_string(),
                    },
                )]),
            )
            .await
            .unwrap()
            .unwrap();
        let old = state.providers_snapshot().await;
        let stored = old
            .providers
            .iter()
            .find(|stored| stored.app == AppKind::Claude && stored.provider.id == PROVIDER_ID)
            .unwrap();
        let runtime = old.runtime_plan(AppKind::Claude, PROVIDER_ID).unwrap();
        let key_hash = hex::encode(sha2::Sha256::digest(b"cursor-old-api-key"));
        let old_scope = crate::proxy::cursor::credential_cache::CursorModelCatalogScope::derive(
            AppKind::Claude.as_str(),
            PROVIDER_ID,
            stored.resource.revision,
            stored.resource.credential_generation,
            &runtime.runtime_fingerprint,
            &key_hash,
        );
        state
            .cursor_model_catalogs
            .insert(
                old_scope,
                vec!["old-credential-model".to_string()],
                crate::infra::time::now_ms() as i64,
                60_000,
            )
            .await;
        state
            .upsert_provider_command(
                AppKind::Claude,
                provider(),
                Some(ProfileId::parse("claude.cursor_api_key").unwrap()),
                None,
                Some("cursor-catalog-rotation-new".to_string()),
                std::collections::BTreeMap::from([(
                    "/settingsConfig/apiKey".to_string(),
                    CredentialPatch::Replace {
                        value: "cursor-new-api-key".to_string(),
                    },
                )]),
            )
            .await
            .unwrap()
            .unwrap();
        let mut data = Vec::new();
        let used = append_cursor_api_key_models(
            &state,
            &old,
            Some(AppKind::Claude),
            Some(PROVIDER_ID),
            &mut data,
        )
        .await;
        assert!(used.is_none());
        assert!(data.is_empty());
    }

    #[tokio::test]
    async fn ingress_v2_rejects_request_binding_tampering_and_replay() {
        let state = catalog_test_state("ingress-v2-binding");
        configure_test_router(&state).await;
        let app = app_router(state);

        let mut method_tampered = router_ingress_request(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/auth/methods")
                .body(Body::empty())
                .unwrap(),
            "method-tamper",
            None,
        )
        .await;
        *method_tampered.method_mut() = Method::POST;

        let mut path_tampered = router_ingress_request(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/auth/methods?source=signed")
                .body(Body::empty())
                .unwrap(),
            "path-tamper",
            None,
        )
        .await;
        *path_tampered.uri_mut() = "/web-api/auth/methods?source=changed".parse().unwrap();

        let mut body_tampered = router_ingress_request(
            Request::builder()
                .method(Method::POST)
                .uri("/web-api/auth/methods")
                .body(Body::from("signed"))
                .unwrap(),
            "body-tamper",
            None,
        )
        .await;
        *body_tampered.body_mut() = Body::from("changed");

        for (request, expected_code) in [
            (method_tampered, "method_mismatch"),
            (path_tampered, "path_mismatch"),
            (body_tampered, "body_digest_mismatch"),
        ] {
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(
                response
                    .headers()
                    .get(crate::clients::router::ingress::INTERNAL_INGRESS_ERROR_HEADER)
                    .and_then(|value| value.to_str().ok()),
                Some(expected_code)
            );
        }

        let replay_request_id = "fixed-replay-request-id";
        let first = router_ingress_request_with_version_at(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/auth/methods")
                .body(Body::empty())
                .unwrap(),
            replay_request_id,
            None,
            crate::clients::router::ingress::SIGNATURE_VERSION_V2,
            chrono::Utc::now().timestamp_millis(),
        )
        .await;
        let second = router_ingress_request_with_version_at(
            Request::builder()
                .method(Method::GET)
                .uri("/web-api/auth/methods")
                .body(Body::empty())
                .unwrap(),
            replay_request_id,
            None,
            crate::clients::router::ingress::SIGNATURE_VERSION_V2,
            chrono::Utc::now().timestamp_millis(),
        )
        .await;

        let first = app.clone().oneshot(first).await.unwrap();
        assert_ne!(first.status(), StatusCode::UNAUTHORIZED);
        let replay = app.oneshot(second).await.unwrap();
        assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            replay
                .headers()
                .get(crate::clients::router::ingress::INTERNAL_INGRESS_ERROR_HEADER)
                .and_then(|value| value.to_str().ok()),
            Some("replayed_request_id")
        );
    }

    #[test]
    fn normal_ingress_responses_cannot_spoof_internal_diagnostics() {
        let mut response = StatusCode::UNAUTHORIZED.into_response();
        response.headers_mut().insert(
            crate::clients::router::ingress::INTERNAL_INGRESS_ERROR_HEADER,
            HeaderValue::from_static("expired"),
        );
        response.headers_mut().insert(
            crate::clients::router::ingress::INTERNAL_INGRESS_AGE_MS_HEADER,
            HeaderValue::from_static("31000"),
        );
        response
            .headers_mut()
            .insert("x-application-header", HeaderValue::from_static("kept"));

        strip_internal_ingress_response_headers(&mut response);

        assert!(response
            .headers()
            .get(crate::clients::router::ingress::INTERNAL_INGRESS_ERROR_HEADER)
            .is_none());
        assert_eq!(
            response.headers().get("x-application-header"),
            Some(&HeaderValue::from_static("kept"))
        );
    }

    fn grok_provider(id: &str) -> StoredProvider {
        StoredProvider {
            app: AppKind::Codex,
            provider: Provider {
                id: id.to_string(),
                name: id.to_string(),
                settings_config: json!({}),
                category: None,
                meta: None,
                extra: Default::default(),
            },
            provider_type: ProviderType::GrokOAuth,
            provider_type_id: ProviderType::GrokOAuth.as_str().to_string(),
            resource: Default::default(),
        }
    }

    #[test]
    fn untargeted_model_catalog_does_not_select_an_arbitrary_grok_account() {
        let providers = ProviderStore {
            providers: vec![grok_provider("grok-first"), grok_provider("grok-second")],
            ..Default::default()
        };

        assert!(resolve_grok_catalog_provider(&providers, None, None).is_none());
    }

    #[test]
    fn model_catalog_requires_an_explicit_route_or_share_binding() {
        let providers = ProviderStore {
            providers: vec![grok_provider("grok-first"), grok_provider("grok-current")],
            ..Default::default()
        };
        let explicit = resolve_grok_catalog_provider(&providers, None, Some("grok-first")).unwrap();
        assert_eq!(explicit.provider.id, "grok-first");

        assert!(resolve_grok_catalog_provider(&providers, Some(AppKind::Codex), None).is_none());
    }

    #[test]
    fn provider_id_without_app_must_identify_one_grok_provider() {
        let mut claude = grok_provider("shared-id");
        claude.app = AppKind::Claude;
        let providers = ProviderStore {
            providers: vec![grok_provider("shared-id"), claude],
            ..Default::default()
        };

        assert!(resolve_grok_catalog_provider(&providers, None, Some("shared-id")).is_none());
        assert_eq!(
            resolve_grok_catalog_provider(&providers, Some(AppKind::Codex), Some("shared-id"),)
                .unwrap()
                .app,
            AppKind::Codex,
        );
    }

    #[tokio::test]
    async fn media_routes_override_the_default_body_limit_but_remain_bounded() {
        let state = catalog_test_state("media-body-limit");
        configure_test_router(&state).await;
        let app = app_router(state);

        let above_default = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/images/edits")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![b' '; 2 * 1024 * 1024 + 1]))
                .unwrap(),
            "media-above-default",
            Some("share-media"),
        )
        .await;
        let accepted_by_extractor = app.clone().oneshot(above_default).await.unwrap();
        assert_ne!(
            accepted_by_extractor.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );

        let codex_envelope = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/images/edits")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![
                    b' ';
                    proxy::MEDIA_REQUEST_BODY_LIMIT_BYTES + 1
                ]))
                .unwrap(),
            "media-codex-envelope",
            Some("share-media"),
        )
        .await;
        let accepted_codex_envelope = app.clone().oneshot(codex_envelope).await.unwrap();
        assert_ne!(
            accepted_codex_envelope.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );

        let above_images_envelope = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/images/edits")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![
                    b' ';
                    proxy::CODEX_IMAGES_REQUEST_BODY_LIMIT_BYTES
                        + 1
                ]))
                .unwrap(),
            "media-above-images-envelope",
            Some("share-media"),
        )
        .await;
        let rejected = app.oneshot(above_images_envelope).await.unwrap();
        assert_eq!(rejected.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[test]
    fn router_declared_body_limit_ignores_absent_and_malformed_headers() {
        let name = axum::http::HeaderName::from_static(
            crate::clients::router::ingress::INGRESS_BODY_LIMIT_HEADER,
        );
        assert_eq!(router_declared_body_limit(&HeaderMap::new()), None);
        for raw in ["", "   ", "abc", "0", "-1", "1.5", "12mb"] {
            let mut headers = HeaderMap::new();
            headers.insert(name.clone(), raw.parse().unwrap());
            assert_eq!(router_declared_body_limit(&headers), None, "{raw:?}");
        }

        let mut headers = HeaderMap::new();
        headers.insert(name, " 10485760 ".parse().unwrap());
        assert_eq!(router_declared_body_limit(&headers), Some(10 * 1024 * 1024));
    }

    #[test]
    fn effective_ingress_body_limit_is_the_minimum_of_local_and_declared() {
        let limits = crate::domain::settings::config::RequestBodyLimits {
            default_bytes: 16 * 1024 * 1024,
            media_bytes: 64 * 1024 * 1024,
            image_bytes: 48 * 1024 * 1024,
            memory_budget_bytes: 256 * 1024 * 1024,
        };

        // Router 声明更低 → 跟随 Router。
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/responses", Some(4 * 1024 * 1024)),
            4 * 1024 * 1024
        );
        // Router 声明更高 → 被本地上限封顶，卖家仍握有天花板。
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/responses", Some(512 * 1024 * 1024)),
            16 * 1024 * 1024
        );
        // 按档位取本地上限。
        assert_eq!(
            resolve_router_ingress_body_limit(
                &limits,
                "/v1/videos/generations",
                Some(512 * 1024 * 1024)
            ),
            64 * 1024 * 1024
        );
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/images/edits", Some(512 * 1024 * 1024)),
            48 * 1024 * 1024
        );
        // 旧版 Router 未声明 → 历史硬编码档位，行为不变。
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/responses", None),
            proxy::LEGACY_REQUEST_BODY_LIMIT_BYTES
        );
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/videos/generations", None),
            proxy::MEDIA_REQUEST_BODY_LIMIT_BYTES
        );
        assert_eq!(
            resolve_router_ingress_body_limit(&limits, "/v1/images/generations", None),
            proxy::CODEX_IMAGES_REQUEST_BODY_LIMIT_BYTES
        );
    }

    #[tokio::test]
    async fn router_declared_body_limit_replaces_the_legacy_ingress_ceiling() {
        let state = catalog_test_state("declared-body-limit");
        configure_test_router(&state).await;
        let app = app_router(state);
        let declared = 4 * 1024 * 1024;
        let header_name = axum::http::HeaderName::from_static(
            crate::clients::router::ingress::INGRESS_BODY_LIMIT_HEADER,
        );

        // 声明值高于历史 2 MiB 兜底：本地默认档是 Router 的最大档位，
        // 因此 min() 落在声明值上，请求不再被 ingress 闸门拒绝。
        let mut within = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/responses")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![b' '; declared - 1]))
                .unwrap(),
            "declared-within",
            Some("share-declared"),
        )
        .await;
        within
            .headers_mut()
            .insert(header_name.clone(), declared.to_string().parse().unwrap());
        let accepted = app.clone().oneshot(within).await.unwrap();
        assert_ne!(accepted.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // 超过声明值 → 在占用 Share 并发之前就 413。
        let mut oversized = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/responses")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![b' '; declared + 1]))
                .unwrap(),
            "declared-oversized",
            Some("share-declared"),
        )
        .await;
        oversized
            .headers_mut()
            .insert(header_name, declared.to_string().parse().unwrap());
        let rejected = app.clone().oneshot(oversized).await.unwrap();
        assert_eq!(rejected.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // 同样大小、但 Router 未声明（旧版 Router）→ 沿用 2 MiB 兜底，仍然 413。
        let legacy = router_ingress_request(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/v1/responses")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(vec![
                    b' ';
                    proxy::LEGACY_REQUEST_BODY_LIMIT_BYTES + 1
                ]))
                .unwrap(),
            "declared-legacy",
            Some("share-declared"),
        )
        .await;
        let rejected_legacy = app.oneshot(legacy).await.unwrap();
        assert_eq!(rejected_legacy.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn ephemeral_image_capability_url_supports_get_head_and_rejects_invalid_tokens() {
        let state = catalog_test_state("ephemeral-image-download");
        configure_test_router(&state).await;
        configure_test_share(&state, "share-image", AppKind::Codex).await;
        let image = Bytes::from_static(b"\x89PNG\r\n\x1a\nfixture");
        let handle = state
            .store_image_capability(image.clone(), "image/png".to_string())
            .await
            .unwrap();
        let path = format!("/v1/images/files/{}", handle.token);
        let app = app_router(state);

        for method in [Method::GET, Method::HEAD] {
            let unsigned = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method(method.clone())
                        .uri(&path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);

            let client_ingress = app
                .clone()
                .oneshot(
                    router_ingress_request(
                        axum::http::Request::builder()
                            .method(method.clone())
                            .uri(&path)
                            .body(Body::empty())
                            .unwrap(),
                        &format!("image-client-{}", method.as_str().to_ascii_lowercase()),
                        None,
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(client_ingress.status(), StatusCode::FORBIDDEN);
        }

        let get_response = app
            .clone()
            .oneshot(
                router_ingress_request(
                    axum::http::Request::builder()
                        .method(Method::GET)
                        .uri(&path)
                        .body(Body::empty())
                        .unwrap(),
                    "image-get",
                    Some("share-image"),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(get_response.status(), StatusCode::OK);
        assert_eq!(get_response.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(
            get_response.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(get_response.headers()["x-content-type-options"], "nosniff");
        let body = axum::body::to_bytes(get_response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(body, image);

        let head_response = app
            .clone()
            .oneshot(
                router_ingress_request(
                    axum::http::Request::builder()
                        .method(Method::HEAD)
                        .uri(&path)
                        .body(Body::empty())
                        .unwrap(),
                    "image-head",
                    Some("share-image"),
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(head_response.status(), StatusCode::OK);
        assert_eq!(head_response.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(head_response.headers()[header::CONTENT_LENGTH], "15");
        assert_eq!(
            head_response.headers()[header::CACHE_CONTROL],
            "private, no-store, max-age=0"
        );
        assert_eq!(head_response.headers()["x-content-type-options"], "nosniff");
        assert!(axum::body::to_bytes(head_response.into_body(), 1024)
            .await
            .unwrap()
            .is_empty());

        for invalid_path in [
            "/v1/images/files/not-a-token".to_string(),
            format!("/v1/images/files/{}", "0".repeat(64)),
        ] {
            let response = app
                .clone()
                .oneshot(
                    router_ingress_request(
                        axum::http::Request::builder()
                            .method(Method::GET)
                            .uri(invalid_path)
                            .body(Body::empty())
                            .unwrap(),
                        "image-invalid",
                        Some("share-image"),
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }

    #[tokio::test]
    async fn inference_requires_signed_share_ingress_and_route_key_paths_are_gone() {
        let state = catalog_test_state("share-ingress-only");
        configure_test_router(&state).await;
        let app = app_router(state);

        let unsigned = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/messages")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);

        let client_ingress = app
            .clone()
            .oneshot(
                router_ingress_request(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/v1/messages")
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from("{}"))
                        .unwrap(),
                    "client-inference",
                    None,
                )
                .await,
            )
            .await
            .unwrap();
        assert_eq!(client_ingress.status(), StatusCode::FORBIDDEN);

        for (method, uri, body) in [
            (Method::GET, "/v1/models", Body::empty()),
            (Method::POST, "/v1/responses/input_tokens", Body::from("{}")),
            (Method::GET, "/v1beta/models", Body::empty()),
        ] {
            let response = app
                .clone()
                .oneshot(
                    router_ingress_request(
                        Request::builder()
                            .method(method)
                            .uri(uri)
                            .header(header::CONTENT_TYPE, "application/json")
                            .body(body)
                            .unwrap(),
                        &format!("missing-share-{uri}"),
                        Some("missing-share"),
                    )
                    .await,
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        }

        let legacy_route = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/r/provider/v1/messages")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(legacy_route.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn auxiliary_inference_routes_reject_disabled_share_surfaces() {
        let state = catalog_test_state("disabled-share-surface");
        configure_test_router(&state).await;
        configure_test_share(&state, "share-disabled", AppKind::Codex).await;
        // Inject historical drift through the test-only replacement hook. A
        // production Provider commit correctly rejects disabling the last
        // enabled binding of an active Share; this route still has to fail
        // closed if such an invalid snapshot is loaded or observed.
        let mut providers = state.providers_snapshot().await;
        let provider = providers
            .providers
            .iter_mut()
            .find(|stored| {
                stored.app == AppKind::Codex && stored.provider.id == "share-disabled-provider"
            })
            .unwrap();
        provider
            .provider
            .extra
            .insert("bundleId".to_string(), json!("share-disabled-provider"));
        provider
            .provider
            .extra
            .insert("familyId".to_string(), json!("family.grok_oauth"));
        provider
            .provider
            .extra
            .insert("surfaceEnabled".to_string(), json!(false));
        providers
            .bundle_order
            .push("share-disabled-provider".to_string());
        state.replace_provider_store_for_test(providers).await;
        let app = app_router(state);

        let response = app
            .oneshot(
                router_ingress_request(
                    Request::builder()
                        .method(Method::GET)
                        .uri("/v1/models")
                        .body(Body::empty())
                        .unwrap(),
                    "disabled-share-surface",
                    Some("share-disabled"),
                )
                .await,
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn model_catalog_stops_before_upstream_when_refresh_enters_degraded_mode() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({
                            "access_token": "rotated-model-access",
                            "refresh_token": "rotated-model-refresh",
                            "expires_in": 3_600
                        }))
                    }
                }),
            )
            .route(
                "/models",
                get(move || {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"data": [{"id": "must-not-be-requested"}]}))
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("refresh-degraded");
        let token_url = format!("http://{address}/token");
        state
            .mutate_accounts_immediate(move |accounts| {
                accounts.upsert(
                    serde_json::from_value(json!({
                        "id": "grok-degraded-model-account",
                        "providerType": "grok_oauth",
                        "accessToken": "expiring-model-access",
                        "refreshToken": "unique-degraded-model-refresh",
                        "expiresAt": 1,
                        "profile": {
                            "verifiedGrokClaims": {"subject": "grok-degraded-model-subject"}
                        },
                        "raw": {"testOAuthTokenUrl": token_url}
                    }))
                    .unwrap(),
                );
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: "grok-degraded-model-provider".to_string(),
                        name: "Grok degraded model provider".to_string(),
                        settings_config: json!({"testGrokModelsUrl": models_url}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("grok_oauth".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("grok_oauth".to_string()),
                                account_id: Some("grok-degraded-model-account".to_string()),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();
        state.inject_account_refresh_persist_failures(1);

        let error = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("grok-degraded-model-provider"),
        )
        .await
        .unwrap_err();

        assert_eq!(error.status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(state.credential_persistence_degraded());
        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        server.abort();
    }

    #[tokio::test]
    async fn model_catalog_stops_before_models_when_token_refresh_fails() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({"error": "invalid_grant"})),
                        )
                    }
                }),
            )
            .route(
                "/models",
                get(move || {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"data": [{"id": "must-not-be-requested"}]}))
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("refresh-rejected");
        let token_url = format!("http://{address}/token");
        state
            .mutate_accounts_immediate(move |accounts| {
                accounts.upsert(
                    serde_json::from_value(json!({
                        "id": "grok-refresh-rejected-account",
                        "providerType": "grok_oauth",
                        "accessToken": "stale-model-access",
                        "refreshToken": "rejected-model-refresh",
                        "expiresAt": 1,
                        "profile": {
                            "verifiedGrokClaims": {"subject": "grok-refresh-rejected-subject"}
                        },
                        "raw": {"testOAuthTokenUrl": token_url}
                    }))
                    .unwrap(),
                );
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: "grok-refresh-rejected-provider".to_string(),
                        name: "Grok refresh rejected provider".to_string(),
                        settings_config: json!({"testGrokModelsUrl": models_url}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("grok_oauth".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("grok_oauth".to_string()),
                                account_id: Some("grok-refresh-rejected-account".to_string()),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();

        let error = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("grok-refresh-rejected-provider"),
        )
        .await
        .unwrap_err();

        assert!(matches!(
            error.status,
            StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED
        ));
        assert!(!state.credential_persistence_degraded());
        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        server.abort();
    }

    #[tokio::test]
    async fn model_catalog_rejects_unbound_or_stale_binding_without_upstream_requests() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"access_token": "must-not-be-requested"}))
                    }
                }),
            )
            .route(
                "/models",
                get(move || {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"data": [{"id": "must-not-be-requested"}]}))
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("invalid-managed-binding");
        let token_url = format!("http://{address}/token");
        state
            .mutate_accounts_immediate(move |accounts| {
                accounts.upsert(
                    serde_json::from_value(json!({
                        "id": "grok-invalid-binding-account",
                        "providerType": "grok_oauth",
                        "accessToken": "expiring-invalid-binding-access",
                        "refreshToken": "invalid-binding-refresh",
                        "expiresAt": 1,
                        "profile": {
                            "verifiedGrokClaims": {"subject": "invalid-binding-subject"}
                        },
                        "raw": {"testOAuthTokenUrl": token_url}
                    }))
                    .unwrap(),
                );
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                for (id, auth_binding) in [
                    ("grok-unbound-model-provider", None),
                    (
                        "grok-stale-model-provider",
                        Some(AuthBinding {
                            source: Some("account_store".to_string()),
                            auth_provider: Some("grok_oauth".to_string()),
                            account_id: Some("grok-invalid-binding-account".to_string()),
                            auth_identity_generation: Some(2),
                        }),
                    ),
                ] {
                    providers.upsert(
                        AppKind::Codex,
                        Provider {
                            id: id.to_string(),
                            name: id.to_string(),
                            settings_config: json!({"testGrokModelsUrl": models_url}),
                            category: None,
                            meta: Some(ProviderMeta {
                                provider_type: Some("grok_oauth".to_string()),
                                auth_binding,
                                ..Default::default()
                            }),
                            extra: Default::default(),
                        },
                    );
                }
            })
            .await
            .unwrap();

        for provider_id in ["grok-unbound-model-provider", "grok-stale-model-provider"] {
            let error = proxy_models_for_selection(&state, Some(AppKind::Codex), Some(provider_id))
                .await
                .unwrap_err();
            assert!(matches!(
                error.status,
                StatusCode::BAD_REQUEST | StatusCode::CONFLICT
            ));
        }

        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        server.abort();
    }

    #[tokio::test]
    async fn model_catalog_uses_only_the_runtime_bound_account() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let observed_authorization = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let observed_for_route = std::sync::Arc::clone(&observed_authorization);
        let upstream = Router::new().route(
            "/models",
            get(move |headers: HeaderMap| {
                let observed = std::sync::Arc::clone(&observed_for_route);
                async move {
                    *observed.lock().unwrap() = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .to_string();
                    Json(json!({"data": [{"id": "grok-runtime-bound"}]}))
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("runtime-bound-account");
        state
            .mutate_accounts_immediate(|accounts| {
                for (id, access_token) in [
                    ("grok-model-distractor", "distractor-access"),
                    ("grok-model-bound", "runtime-bound-access"),
                ] {
                    accounts.upsert(
                        serde_json::from_value(json!({
                            "id": id,
                            "providerType": "grok_oauth",
                            "accessToken": access_token,
                            "expiresAt": i64::MAX / 2,
                            "profile": {
                                "verifiedGrokClaims": {"subject": format!("{id}-subject")}
                            }
                        }))
                        .unwrap(),
                    );
                }
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: "grok-runtime-bound-provider".to_string(),
                        name: "Grok runtime-bound provider".to_string(),
                        settings_config: json!({"testGrokModelsUrl": models_url}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("grok_oauth".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("grok_oauth".to_string()),
                                account_id: Some("grok-model-bound".to_string()),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();

        let response = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("grok-runtime-bound-provider"),
        )
        .await
        .unwrap()
        .0;

        assert_eq!(response.source.as_deref(), Some("upstream"));
        assert!(response
            .data
            .iter()
            .any(|model| model.id == "grok-runtime-bound"));
        assert_eq!(
            observed_authorization.lock().unwrap().as_str(),
            "Bearer runtime-bound-access"
        );
        server.abort();
    }

    #[tokio::test]
    async fn kiro_share_catalog_replaces_static_fallback_without_account_union() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let observed_authorization = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let observed_for_route = std::sync::Arc::clone(&observed_authorization);
        let upstream = Router::new().route(
            "/models",
            get(move |headers: HeaderMap| {
                let observed = std::sync::Arc::clone(&observed_for_route);
                async move {
                    *observed.lock().unwrap() = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .to_string();
                    Json(json!({"models": [{"modelId":"kiro-runtime-only","supportedInputTypes":["TEXT","IMAGE"],"tokenLimits":{"maxInputTokens":200000,"maxOutputTokens":64000}},{"modelId":"minimal"}]}))
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("kiro-runtime-bound-account");
        state
            .mutate_accounts_immediate(|accounts| {
                for (id, access_token) in [
                    ("kiro-model-distractor", "kiro-distractor-access"),
                    ("kiro-model-bound", "kiro-runtime-bound-access"),
                ] {
                    accounts.upsert(
                        serde_json::from_value(json!({
                            "id": id,
                            "providerType": "kiro_oauth",
                            "accessToken": access_token,
                            "expiresAt": i64::MAX / 2,
                            "profile": {
                                "profileArn": "arn:aws:codewhisperer:us-east-1:123456789012:profile/test",
                                "apiRegion": "us-east-1",
                                "machineId": id,
                                "authMethod": "social"
                            }
                        }))
                        .unwrap(),
                    );
                }
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: "kiro-runtime-bound-provider".to_string(),
                        name: "Kiro runtime-bound provider".to_string(),
                        settings_config: json!({"testKiroModelsUrl": models_url}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("kiro_oauth".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("kiro_oauth".to_string()),
                                account_id: Some("kiro-model-bound".to_string()),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();

        let response = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("kiro-runtime-bound-provider"),
        )
        .await
        .unwrap()
        .0;

        assert_eq!(
            response.source.as_deref(),
            Some("kiro_list_available_models")
        );
        assert_eq!(
            response
                .data
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>(),
            ["kiro-runtime-only", "minimal"]
        );
        assert_eq!(response.data[0].context_window, Some(200_000));
        assert_eq!(response.data[0].max_output_tokens, Some(64_000));
        assert_eq!(
            response.data[0].input_modalities.as_ref().unwrap(),
            &["image", "text"]
        );
        assert_eq!(response.data[1].context_window, None);
        assert_eq!(response.data[1].max_output_tokens, None);
        assert_eq!(response.data[1].input_modalities, None);
        assert_eq!(
            observed_authorization.lock().unwrap().as_str(),
            "Bearer kiro-runtime-bound-access"
        );
        server.abort();
    }

    #[tokio::test]
    async fn kiro_share_catalog_hides_static_models_while_idc_profile_is_unresolved() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new().route(
            "/models",
            get(move || {
                let requests = std::sync::Arc::clone(&requests_for_route);
                async move {
                    requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Json(json!({"models": [{"modelId": "must-not-be-requested"}]}))
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });

        let state = catalog_test_state("kiro-unresolved-idc-catalog");
        state
            .mutate_accounts_immediate(|accounts| {
                accounts.upsert(
                    serde_json::from_value(json!({
                        "id": "kiro-unresolved-idc-account",
                        "providerType": "kiro_oauth",
                        "accessToken": "rotated-but-unresolved-access",
                        "expiresAt": i64::MAX / 2,
                        "profile": {
                            "authMethod": "idc",
                            "authRegion": "eu-north-1",
                            "runtimeRegion": "eu-central-1",
                            "profileProvenance": "profile_resolution_required"
                        },
                        "raw": {
                            "authMethod": "idc",
                            "profileProvenance": "profile_resolution_required"
                        }
                    }))
                    .unwrap(),
                );
            })
            .await
            .unwrap();
        let models_url = format!("http://{address}/models");
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: "kiro-unresolved-idc-provider".to_string(),
                        name: "Kiro unresolved IdC provider".to_string(),
                        settings_config: json!({
                            "testKiroModelsUrl": models_url,
                            "models": ["configured-model-must-be-hidden"]
                        }),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("kiro_oauth".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("kiro_oauth".to_string()),
                                account_id: Some("kiro-unresolved-idc-account".to_string()),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();

        let response = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("kiro-unresolved-idc-provider"),
        )
        .await
        .unwrap()
        .0;

        assert!(response.data.is_empty());
        assert_eq!(response.source.as_deref(), Some("kiro_identity_unresolved"));
        assert_eq!(response.stale, Some(false));
        assert_eq!(response.fetched_at_ms, None);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        server.abort();
    }

    async fn configure_kimi_catalog_fixture(
        state: &ServerState,
        provider_id: &str,
        models_url: String,
        accounts: &[(&str, &str)],
        bound_account_id: &str,
        bound_refresh_token: Option<&str>,
        token_url: Option<String>,
    ) {
        let accounts = accounts
            .iter()
            .map(|(id, access_token)| ((*id).to_string(), (*access_token).to_string()))
            .collect::<Vec<_>>();
        let bound_account_id_for_store = bound_account_id.to_string();
        let bound_refresh_token = bound_refresh_token.map(str::to_string);
        state
            .mutate_accounts_immediate(move |store| {
                for (id, access_token) in accounts {
                    let is_bound = id == bound_account_id_for_store;
                    store.upsert(
                        serde_json::from_value(json!({
                            "id": id,
                            "providerType": "kimi_code",
                            "accessToken": access_token,
                            "refreshToken": is_bound.then(|| bound_refresh_token.clone()).flatten(),
                            "expiresAt": i64::MAX / 2,
                            "profile": {
                                "userId": "kimi-catalog-user",
                                "kimiDevice": {
                                    "deviceId": if is_bound { "bound-kimi-device" } else { "distractor-kimi-device" },
                                    "deviceName": "fixture",
                                    "deviceModel": "fixture-model",
                                    "osVersion": "fixture-os"
                                }
                            },
                            "raw": is_bound.then(|| token_url.as_ref().map(|url| json!({"testOAuthTokenUrl": url}))).flatten()
                        }))
                        .unwrap(),
                    );
                }
            })
            .await
            .unwrap();
        let provider_id_for_store = provider_id.to_string();
        let bound_account_id = bound_account_id.to_string();
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert_with_resource(
                    AppKind::Codex,
                    Provider {
                        id: provider_id_for_store.clone(),
                        name: "Kimi catalog fixture".to_string(),
                        settings_config: json!({
                            "testKimiModelsUrl": models_url,
                            "modelMapping":{"mode":"passthrough"},
                            "models": ["configured-model-must-not-survive"],
                            "modelCatalog": [{"id": "configured-catalog-must-not-survive"}]
                        }),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("kimi_code".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("kimi_code".to_string()),
                                account_id: Some(bound_account_id),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                    crate::domain::providers::store::ProviderResourceMetadata {
                        profile_id: Some(ProfileId::parse("codex.kimi_code").unwrap()),
                        profile_schema_revision: Some(1),
                        ..Default::default()
                    },
                );
            })
            .await
            .unwrap();
    }

    async fn seed_kimi_stale_catalog(
        state: &ServerState,
        provider_id: &str,
        account_id: &str,
        models: &[&str],
    ) -> crate::proxy::kimi_runtime::KimiModelCatalogScope {
        let (app, provider_revision, runtime_fingerprint) = {
            let providers = state.providers.read().await;
            let stored = providers
                .providers
                .iter()
                .find(|stored| stored.provider.id == provider_id)
                .unwrap();
            let plan = providers.runtime_plan(stored.app, provider_id).unwrap();
            (
                stored.app,
                stored.resource.revision,
                plan.runtime_fingerprint.clone(),
            )
        };
        let accounts = state.accounts_snapshot().await;
        let credential =
            crate::proxy::kimi_runtime::KimiCredentialScope::from_store(&accounts, account_id)
                .unwrap();
        let scope = crate::proxy::kimi_runtime::KimiModelCatalogScope::derive(
            app.as_str(),
            provider_id,
            provider_revision,
            &runtime_fingerprint,
            &credential,
        );
        let fetched_at_ms = (crate::infra::time::now_ms().min(i64::MAX as u128) as i64)
            .saturating_sub(crate::proxy::kimi_runtime::KIMI_MODEL_CATALOG_TTL_MS)
            .saturating_sub(1);
        state
            .kimi_model_catalogs
            .insert(
                scope.clone(),
                models.iter().map(|model| (*model).to_string()).collect(),
                fetched_at_ms,
            )
            .await;
        scope
    }

    fn qoder_test_site(
        rail: crate::domain::qoder::QoderCredentialRail,
    ) -> crate::domain::qoder::QoderSite {
        match rail {
            crate::domain::qoder::QoderCredentialRail::CnOauth => {
                crate::domain::qoder::QoderSite::Cn
            }
            _ => crate::domain::qoder::QoderSite::Global,
        }
    }

    async fn configure_qoder_catalog_fixture(
        state: &ServerState,
        provider_id: &str,
        origin: &str,
        rail: crate::domain::qoder::QoderCredentialRail,
        accounts: &[(&str, &str)],
        bound_account_id: &str,
    ) {
        let site = qoder_test_site(rail);
        let accounts = accounts
            .iter()
            .map(|(id, uid)| ((*id).to_string(), (*uid).to_string()))
            .collect::<Vec<_>>();
        let origin_for_store = origin.to_string();
        state
            .mutate_accounts_immediate(move |store| {
                for (index, (id, uid)) in accounts.into_iter().enumerate() {
                    let refresh_mode = match site {
                        crate::domain::qoder::QoderSite::Global => "cosy",
                        crate::domain::qoder::QoderSite::Cn => "qodercn20",
                    };
                    let machine_id = match site {
                        crate::domain::qoder::QoderSite::Global => {
                            format!("{:036x}", index + 1)
                        }
                        crate::domain::qoder::QoderSite::Cn => {
                            format!("00000000-0000-4000-8000-{:012x}", index + 1)
                        }
                    };
                    let pat = rail == crate::domain::qoder::QoderCredentialRail::PatJobToken;
                    store.upsert(
                        serde_json::from_value(json!({
                            "id": id,
                            "providerType": "qoder_cosy",
                            "accessToken": (!pat).then(|| format!("qoder-access-{uid}")),
                            "refreshToken": (!pat).then(|| format!("qoder-refresh-{uid}")),
                            "apiKey":pat.then(|| format!("pt-{uid}")),
                            "expiresAt": i64::MAX / 2,
                            "profile": {
                                "site": site.as_str(),
                                "credentialRail": rail.as_str(),
                                "refreshMode": refresh_mode,
                                "uid": uid,
                                "aid": format!("aid-{uid}"),
                                "name": "Qoder Catalog Fixture",
                                "userType": "personal_standard",
                                "machineId": machine_id,
                                "machineType": "5"
                            },
                            "raw": {
                                "qoderSecrets": {"machineToken": format!("machine-token-{uid}")},
                                "testQoderEndpoints": {
                                    "openapiBaseUrl": origin_for_store,
                                    "centerBaseUrl": origin_for_store,
                                    "gatewayBaseUrl": origin_for_store,
                                    "jobGatewayBaseUrl": origin_for_store
                                }
                            }
                        }))
                        .unwrap(),
                    );
                }
            })
            .await
            .unwrap();
        let provider_id = provider_id.to_string();
        let bound_account_id = bound_account_id.to_string();
        state
            .mutate_providers_immediate(move |providers| {
                providers.upsert(
                    AppKind::Codex,
                    Provider {
                        id: provider_id,
                        name: "Qoder catalog fixture".to_string(),
                        settings_config: json!({"models": ["configured-model-must-not-survive"]}),
                        category: None,
                        meta: Some(ProviderMeta {
                            provider_type: Some("qoder_cosy".to_string()),
                            auth_binding: Some(AuthBinding {
                                source: Some("account_store".to_string()),
                                auth_provider: Some("qoder_cosy".to_string()),
                                account_id: Some(bound_account_id),
                                auth_identity_generation: Some(1),
                            }),
                            ..Default::default()
                        }),
                        extra: Default::default(),
                    },
                );
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn kimi_catalog_uses_only_bound_account_and_filters_unreviewed_models() {
        verify_kimi_share_catalog_and_generation(true).await;
    }

    #[tokio::test]
    async fn kimi_share_shadow_authority_rejects_generation_before_upstream() {
        verify_kimi_share_catalog_and_generation(false).await;
    }

    async fn verify_kimi_share_catalog_and_generation(committed: bool) {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let observed = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, String)>::new()));
        let observed_for_route = std::sync::Arc::clone(&observed);
        let upstream = Router::new().route(
            "/models",
            get(move |headers: HeaderMap| {
                let observed = std::sync::Arc::clone(&observed_for_route);
                async move {
                    let mut observations = observed.lock().unwrap();
                    observations.push((
                        headers
                            .get(header::AUTHORIZATION)
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_string(),
                        headers
                            .get("x-msh-device-id")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_string(),
                    ));
                    if observations.len() > 1 {
                        return Json(json!({"data": []}));
                    }
                    Json(json!({
                        "data": [
                            {"id": "kimi-for-coding"},
                            {"id": "k3", "display_name": "Kimi K3", "protocol": "anthropic", "context_length":1048576,
                             "think_efforts":{"valid_efforts":["low","high","max","future"],"default_effort":"high"},"modalities":{"input":["text","image","video"]}},
                            {"id": "future-unreviewed-model"}
                        ]
                    }))
                }
            }),
        );
        let generations = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let captured = generations.clone();
        let upstream = upstream.route(
            "/coding/v1/chat/completions",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let captured = captured.clone();
                async move {
                    assert_eq!(
                        headers.get(header::AUTHORIZATION).unwrap(),
                        "Bearer bound-token"
                    );
                    assert_eq!(headers.get("x-msh-device-id").unwrap(), "bound-kimi-device");
                    captured
                        .lock()
                        .unwrap()
                        .push(body["model"].as_str().unwrap().to_owned());
                    (
                        StatusCode::FORBIDDEN,
                        Json(json!({"error":{"message":"model access withdrawn"}})),
                    )
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("kimi-bound-account");
        if committed {
            crate::repository::server_sqlite::activate_authority(&state.config_dir).unwrap();
        }
        assert_eq!(
            crate::repository::server_sqlite::is_committed(&state.config_dir).unwrap(),
            committed
        );
        configure_kimi_catalog_fixture(
            &state,
            "kimi-bound-provider",
            format!("http://{address}/models"),
            &[
                ("kimi-distractor", "distractor-token"),
                ("kimi-bound", "bound-token"),
            ],
            "kimi-bound",
            None,
            None,
        )
        .await;

        state
            .mutate_providers_immediate(move |providers| {
                let mut stored = providers
                    .providers
                    .iter()
                    .find(|p| p.provider.id == "kimi-bound-provider")
                    .unwrap()
                    .clone();
                stored.provider.settings_config["testRuntimeEndpoint"] =
                    json!(format!("http://{address}/coding/v1"));
                providers.upsert_with_resource(stored.app, stored.provider, stored.resource);
            })
            .await
            .unwrap();
        let plan = state
            .provider_runtime_plan(AppKind::Codex, "kimi-bound-provider")
            .await
            .unwrap();
        assert!(matches!(
            plan.model_policy,
            crate::domain::providers::runtime::RuntimeModelPolicy::Passthrough
        ));
        state
            .push_session(Session {
                token: "catalog-admin".into(),
            })
            .await;
        configure_test_router(&state).await;
        configure_test_share_binding(
            &state,
            "kimi-share",
            AppKind::Codex,
            "kimi-bound-provider".into(),
            ProviderType::KimiCode,
        )
        .await;
        let admin = admin_catalog(&state, "kimi-bound-provider", StatusCode::OK).await;
        assert_eq!(admin["source"], "coding_v1_models");
        assert_eq!(admin["stale"], false);
        assert_eq!(admin["models"].as_array().unwrap().len(), 2);
        assert_eq!(admin["models"][0]["id"], "k3");
        assert_eq!(admin["models"][0]["upstreamModel"], "k3");
        assert_eq!(admin["models"][0]["displayName"], "Kimi K3");
        assert_eq!(admin["models"][0]["raw"]["protocol"], "anthropic");
        let share_request = || {
            Request::builder()
                .uri("/v1/models?app=codex")
                .body(Body::empty())
                .unwrap()
        };
        let response = request_json(
            &state,
            router_ingress_request(share_request(), "kimi-catalog", Some("kimi-share")).await,
            StatusCode::OK,
        )
        .await;
        assert_eq!(response["fetchedAtMs"], admin["fetchedAtMs"]);
        assert_eq!(response["source"], "coding_v1_models");
        let public = response["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert!(public.contains(&"kimi-k3") && public.contains(&"sonnet"));
        let k3 = response["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "kimi-k3")
            .unwrap();
        assert_eq!(k3["contextWindow"], 1048576);
        assert_eq!(k3["upstreamDefaultReasoningEffort"], "high");
        assert_eq!(k3["defaultReasoningEffort"], "max");
        assert_eq!(k3["reasoningEfforts"], json!(["low", "high", "max"]));
        assert_eq!(k3["inputModalities"], json!(["text", "image"]));
        assert!(!public.contains(&"kimi-for-coding-highspeed"));
        assert!(!public
            .iter()
            .any(|id| id.contains("unreviewed") || id.contains("configured")));
        assert_eq!(
            observed.lock().unwrap().as_slice(),
            &[("Bearer bound-token".into(), "bound-kimi-device".into())]
        );
        let revoked = admin_catalog(&state, "kimi-bound-provider", StatusCode::OK).await;
        assert_eq!(revoked["models"], json!([]));
        assert_eq!(revoked["source"], "coding_v1_models");
        let share = request_json(
            &state,
            router_ingress_request(share_request(), "kimi-empty", Some("kimi-share")).await,
            StatusCode::OK,
        )
        .await;
        assert_eq!(share["data"], json!([]));
        assert_eq!(share["fetchedAtMs"], revoked["fetchedAtMs"]);
        assert_eq!(observed.lock().unwrap().len(), 2);
        let generation_status = if committed {
            StatusCode::FORBIDDEN
        } else {
            StatusCode::CONFLICT
        };
        for (model, status) in [
            ("future-unreviewed-model", StatusCode::BAD_REQUEST),
            ("kimi-k3", generation_status),
        ] {
            let body = json!({"model":model,"messages":[{"role":"user","content":"hello"}],"stream":false});
            let request = Request::builder()
                .method(Method::POST)
                .uri("/v1/chat/completions")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap();
            let signed =
                router_ingress_request(request, "kimi-after-catalog", Some("kimi-share")).await;
            let error = request_json(&state, signed, status).await;
            if status == StatusCode::CONFLICT {
                assert_eq!(error["error"]["code"], "CAPABILITY_UPGRADE_REQUIRED");
            }
        }
        let expected: &[&str] = if committed { &["k3"] } else { &[] };
        assert_eq!(generations.lock().unwrap().as_slice(), expected);
        assert_eq!(observed.lock().unwrap().len(), 2);
        server.abort();
    }

    #[tokio::test]
    async fn kimi_authoritative_empty_catalog_hides_every_static_alias() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let upstream = Router::new().route("/models", get(|| async { Json(json!({"data": []})) }));
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("kimi-empty-catalog");
        configure_kimi_catalog_fixture(
            &state,
            "kimi-empty-provider",
            format!("http://{address}/models"),
            &[("kimi-empty-account", "empty-token")],
            "kimi-empty-account",
            None,
            None,
        )
        .await;

        let response =
            proxy_models_for_selection(&state, Some(AppKind::Codex), Some("kimi-empty-provider"))
                .await
                .unwrap()
                .0;
        assert!(response.data.is_empty());
        assert_eq!(response.source.as_deref(), Some("coding_v1_models"));
        assert_eq!(response.stale, Some(false));
        let account = state
            .find_account_for_provider(ProviderType::KimiCode, "kimi-empty-account")
            .await
            .unwrap();
        let projection =
            crate::domain::accounts::capability_evidence::account_capability_projections(
                &account,
                crate::infra::time::now_ms() as i64,
            )
            .pop()
            .unwrap();
        assert_eq!(
            projection.dimensions
                [crate::domain::accounts::capability_evidence::MODEL_CATALOG_DIMENSION]
                .state,
            crate::domain::accounts::capability_evidence::AccountCapabilityState::Supported
        );
        assert_eq!(
            projection.dimensions
                [crate::domain::accounts::capability_evidence::MODEL_ENTITLEMENT_DIMENSION]
                .state,
            crate::domain::accounts::capability_evidence::AccountCapabilityState::Unsupported
        );
        server.abort();
    }

    #[tokio::test]
    async fn kimi_catalog_401_refreshes_and_replays_only_the_bound_account_once() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_authorizations = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_authorizations_for_route = std::sync::Arc::clone(&model_authorizations);
        let refreshed_access = "e30.eyJ1c2VyX2lkIjoia2ltaS1jYXRhbG9nLXVzZXIifQ.rotated";
        let refreshed_access_for_route = refreshed_access.to_string();
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    let access = refreshed_access_for_route.clone();
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({
                            "access_token": access,
                            "refresh_token": "rotated-kimi-refresh",
                            "expires_in": 3600,
                            "token_type": "Bearer"
                        }))
                    }
                }),
            )
            .route(
                "/models",
                get(move |headers: HeaderMap| {
                    let authorizations = std::sync::Arc::clone(&model_authorizations_for_route);
                    async move {
                        let authorization = headers
                            .get(header::AUTHORIZATION)
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_string();
                        authorizations.lock().unwrap().push(authorization.clone());
                        if authorization == "Bearer initial-kimi-token" {
                            (StatusCode::UNAUTHORIZED, Json(json!({"error": "expired"})))
                        } else {
                            (StatusCode::OK, Json(json!({"data": [{"id": "k3"}]})))
                        }
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("kimi-same-account-401");
        configure_kimi_catalog_fixture(
            &state,
            "kimi-401-provider",
            format!("http://{address}/models"),
            &[
                ("kimi-401-distractor", "distractor-kimi-token"),
                ("kimi-401-bound", "initial-kimi-token"),
            ],
            "kimi-401-bound",
            Some("initial-kimi-refresh"),
            Some(format!("http://{address}/token")),
        )
        .await;

        let response =
            proxy_models_for_selection(&state, Some(AppKind::Codex), Some("kimi-401-provider"))
                .await
                .unwrap()
                .0;
        assert_eq!(response.source.as_deref(), Some("coding_v1_models"));
        assert!(response.data.iter().any(|model| model.id == "k3"));
        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            model_authorizations.lock().unwrap().as_slice(),
            &[
                "Bearer initial-kimi-token".to_string(),
                format!("Bearer {refreshed_access}")
            ]
        );
        let account = state
            .find_account_for_provider(ProviderType::KimiCode, "kimi-401-bound")
            .await
            .unwrap();
        assert_eq!(account.token_refresh_generation, 2);
        assert_eq!(account.access_token.as_deref(), Some(refreshed_access));
        server.abort();
    }

    #[tokio::test]
    async fn kimi_catalog_transient_failure_uses_only_exact_scope_stale() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let requests_for_route = std::sync::Arc::clone(&requests);
        let upstream = Router::new().route(
            "/models",
            get(move || {
                let requests = std::sync::Arc::clone(&requests_for_route);
                async move {
                    requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        Json(json!({"error": "temporary"})),
                    )
                }
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let models_url = format!("http://{address}/models");

        let state_with_stale = catalog_test_state("kimi-exact-stale");
        configure_kimi_catalog_fixture(
            &state_with_stale,
            "kimi-exact-stale-provider",
            models_url.clone(),
            &[("kimi-exact-stale-account", "stale-token")],
            "kimi-exact-stale-account",
            None,
            None,
        )
        .await;
        seed_kimi_stale_catalog(
            &state_with_stale,
            "kimi-exact-stale-provider",
            "kimi-exact-stale-account",
            &["k3"],
        )
        .await;
        let cached = proxy_models_for_selection(
            &state_with_stale,
            Some(AppKind::Codex),
            Some("kimi-exact-stale-provider"),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(cached.source.as_deref(), Some("kimi_models_cache"));
        assert_eq!(cached.stale, Some(true));
        assert!(cached.data.iter().any(|model| model.id == "kimi-k3"));

        let state_without_stale = catalog_test_state("kimi-no-static-fallback");
        configure_kimi_catalog_fixture(
            &state_without_stale,
            "kimi-no-cache-provider",
            models_url,
            &[("kimi-no-cache-account", "no-cache-token")],
            "kimi-no-cache-account",
            None,
            None,
        )
        .await;
        let unavailable = proxy_models_for_selection(
            &state_without_stale,
            Some(AppKind::Codex),
            Some("kimi-no-cache-provider"),
        )
        .await
        .unwrap()
        .0;
        assert!(unavailable.data.is_empty());
        assert_eq!(
            unavailable.source.as_deref(),
            Some("kimi_models_unavailable")
        );
        assert_eq!(unavailable.stale, Some(false));
        assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 2);
        server.abort();
    }

    #[tokio::test]
    async fn kimi_catalog_protocol_drift_invalidates_stale_instead_of_authorizing_it() {
        for (fixture, payload) in [
            ("malformed", json!({"data": {"id": "k3"}})),
            ("missing-array", json!({"unexpected": []})),
            ("missing-id", json!({"data": [{}]})),
            (
                "unknown-only",
                json!({"data": [{"id": "future-unreviewed-model"}]}),
            ),
        ] {
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let upstream_payload = payload.clone();
            let upstream = Router::new().route(
                "/models",
                get(move || {
                    let payload = upstream_payload.clone();
                    async move { Json(payload) }
                }),
            );
            let server = tokio::spawn(async move {
                axum::serve(listener, upstream).await.unwrap();
            });
            let state = catalog_test_state(&format!("kimi-{fixture}-catalog"));
            let provider_id = format!("kimi-{fixture}-provider");
            let account_id = format!("kimi-{fixture}-account");
            configure_kimi_catalog_fixture(
                &state,
                &provider_id,
                format!("http://{address}/models"),
                &[(&account_id, "protocol-drift-token")],
                &account_id,
                None,
                None,
            )
            .await;
            let scope = seed_kimi_stale_catalog(&state, &provider_id, &account_id, &["k3"]).await;
            state
                .push_session(Session {
                    token: "catalog-admin".into(),
                })
                .await;
            admin_catalog(&state, &provider_id, StatusCode::BAD_GATEWAY).await;

            let response =
                proxy_models_for_selection(&state, Some(AppKind::Codex), Some(&provider_id))
                    .await
                    .unwrap()
                    .0;
            assert!(response.data.is_empty(), "fixture={fixture}");
            assert_eq!(
                response.source.as_deref(),
                Some("kimi_models_unavailable"),
                "fixture={fixture}"
            );
            assert_eq!(response.stale, Some(false), "fixture={fixture}");
            assert!(
                state
                    .kimi_model_catalogs
                    .stale(
                        &scope,
                        crate::infra::time::now_ms().min(i64::MAX as u128) as i64,
                    )
                    .await
                    .is_none(),
                "fixture={fixture}"
            );
            server.abort();
        }
    }

    #[tokio::test]
    async fn kimi_partial_catalog_preserves_only_the_previous_complete_receipt() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/models", listener.local_addr().unwrap());
        let router=Router::new().route("/models",get(||async{Json(json!({"data":[{"id":"kimi-for-coding"}],"has_more":true,"last_id":"kimi-for-coding"}))}));
        let upstream = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let state = catalog_test_state("kimi-partial");
        configure_kimi_catalog_fixture(
            &state,
            "partial",
            url,
            &[("bound", "fixture")],
            "bound",
            None,
            None,
        )
        .await;
        state
            .push_session(Session {
                token: "catalog-admin".into(),
            })
            .await;
        let err = admin_catalog(&state, "partial", StatusCode::BAD_GATEWAY).await;
        assert!(err.to_string().contains("incomplete Kimi model catalog"));
        let cold = proxy_models_for_selection(&state, Some(AppKind::Codex), Some("partial"))
            .await
            .unwrap()
            .0;
        assert_eq!(cold.source.as_deref(), Some("kimi_models_incomplete"));
        assert!(cold.data.is_empty() && cold.fetched_at_ms.is_none());
        seed_kimi_stale_catalog(&state, "partial", "bound", &["k3"]).await;
        let stale = proxy_models_for_selection(&state, Some(AppKind::Codex), Some("partial"))
            .await
            .unwrap()
            .0;
        assert_eq!(stale.source.as_deref(), Some("kimi_models_incomplete"));
        assert_eq!(stale.stale, Some(true));
        assert!(stale.data.iter().any(|row| row.id == "kimi-k3"));
        assert!(!stale.data.iter().any(|row| row.id == "kimi-for-coding"));
        upstream.abort();
    }

    #[tokio::test]
    async fn kimi_catalog_drops_late_receipts_after_account_or_device_changes() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        use tokio::sync::Notify;

        for (change, status) in [
            ("recreate", StatusCode::OK),
            ("rotate", StatusCode::SERVICE_UNAVAILABLE),
            ("device", StatusCode::UNAUTHORIZED),
        ] {
            let entered = Arc::new(Notify::new());
            let release = Arc::new(Notify::new());
            let requests = Arc::new(AtomicUsize::new(0));
            let token_requests = Arc::new(AtomicUsize::new(0));
            let (started, resume, count, refreshes) = (
                entered.clone(),
                release.clone(),
                requests.clone(),
                token_requests.clone(),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let routes = Router::new()
                .route(
                    "/models",
                    get(move || {
                        let (started, resume, count) =
                            (started.clone(), resume.clone(), count.clone());
                        async move {
                            if count.fetch_add(1, Ordering::SeqCst) == 0 {
                                started.notify_one();
                                resume.notified().await;
                                (status, Json(json!({"data": [{"id":"k3"}]})))
                            } else {
                                (
                                    StatusCode::OK,
                                    Json(json!({"data": ["kimi-for-coding-highspeed"]})),
                                )
                            }
                        }
                    }),
                )
                .route(
                    "/token",
                    post(move || {
                        refreshes.fetch_add(1, Ordering::SeqCst);
                        async { StatusCode::UNAUTHORIZED }
                    }),
                );
            let server = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
            let state = catalog_test_state(&format!("kimi-late-{change}"));
            configure_kimi_catalog_fixture(
                &state,
                "provider",
                format!("http://{address}/models"),
                &[("bound", "old-token")],
                "bound",
                Some("refresh"),
                Some(format!("http://{address}/token")),
            )
            .await;
            seed_kimi_stale_catalog(&state, "provider", "bound", &["k3"]).await;
            state
                .push_session(Session {
                    token: "catalog-admin".into(),
                })
                .await;
            let pending = {
                let state = state.clone();
                tokio::spawn(async move {
                    admin_catalog(&state, "provider", StatusCode::BAD_GATEWAY).await
                })
            };
            tokio::time::timeout(Duration::from_secs(3), entered.notified())
                .await
                .unwrap();
            state
                .mutate_accounts_immediate(|accounts| {
                    let old = accounts
                        .find_for_provider(ProviderType::KimiCode, Some("bound"))
                        .unwrap()
                        .clone();
                    let mut input = serde_json::to_value(&old).unwrap();
                    if change == "recreate" {
                        assert!(accounts.delete("bound"));
                        input["accessToken"] = json!("replacement-token");
                    } else if change == "rotate" {
                        input["accessToken"] = json!("rotated-token");
                    } else {
                        input["profile"]["kimiDevice"]["deviceId"] = json!("replacement-device");
                    }
                    let new = accounts.upsert(serde_json::from_value(input).unwrap());
                    assert_eq!(new.auth_identity_generation, old.auth_identity_generation);
                    if change == "recreate" {
                        assert_eq!(new.token_refresh_generation, old.token_refresh_generation);
                    }
                })
                .await
                .unwrap();
            release.notify_one();
            pending.await.unwrap();
            let account = state
                .find_account_for_provider(ProviderType::KimiCode, "bound")
                .await
                .unwrap();
            assert!(account.capability_observations.is_empty(), "{change}");
            let fresh = proxy_models_for_selection(&state, Some(AppKind::Codex), Some("provider"))
                .await
                .unwrap()
                .0;
            assert_eq!(
                fresh.source.as_deref(),
                Some("coding_v1_models"),
                "{change}"
            );
            assert_eq!(fresh.data.len(), 1);
            assert_eq!(fresh.data[0].id, "kimi-for-coding-highspeed");
            assert_eq!(requests.load(Ordering::SeqCst), 2);
            assert_eq!(token_requests.load(Ordering::SeqCst), 0);
            server.abort();
        }
    }

    #[tokio::test]
    async fn kimi_catalog_second_401_is_terminal_after_one_same_account_refresh() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({
                            "access_token": "e30.eyJ1c2VyX2lkIjoia2ltaS1jYXRhbG9nLXVzZXIifQ.still-rejected",
                            "refresh_token": "rotated-once",
                            "expires_in": 3600,
                            "token_type": "Bearer"
                        }))
                    }
                }),
            )
            .route(
                "/models",
                get(move || {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({"error": "still unauthorized"})),
                        )
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("kimi-second-401");
        configure_kimi_catalog_fixture(
            &state,
            "kimi-second-401-provider",
            format!("http://{address}/models"),
            &[("kimi-second-401-account", "initial-token")],
            "kimi-second-401-account",
            Some("initial-refresh"),
            Some(format!("http://{address}/token")),
        )
        .await;

        let response = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("kimi-second-401-provider"),
        )
        .await
        .unwrap()
        .0;
        assert!(response.data.is_empty());
        assert_eq!(response.source.as_deref(), Some("kimi_models_unavailable"));
        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 2);
        server.abort();
    }

    #[tokio::test]
    async fn kimi_initial_refresh_transient_can_only_use_pre_refresh_exact_scope_stale() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let token_requests_for_route = std::sync::Arc::clone(&token_requests);
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let upstream = Router::new()
            .route(
                "/token",
                post(move || {
                    let requests = std::sync::Arc::clone(&token_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(json!({"error": "temporary"})),
                        )
                    }
                }),
            )
            .route(
                "/models",
                get(move || {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"data": [{"id": "must-not-be-requested"}]}))
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("kimi-initial-refresh-stale");
        configure_kimi_catalog_fixture(
            &state,
            "kimi-initial-refresh-provider",
            format!("http://{address}/models"),
            &[("kimi-initial-refresh-account", "expired-token")],
            "kimi-initial-refresh-account",
            Some("refresh-token"),
            Some(format!("http://{address}/token")),
        )
        .await;
        seed_kimi_stale_catalog(
            &state,
            "kimi-initial-refresh-provider",
            "kimi-initial-refresh-account",
            &["k3"],
        )
        .await;
        let mut accounts = state.accounts_snapshot().await;
        accounts
            .accounts
            .iter_mut()
            .find(|account| account.id == "kimi-initial-refresh-account")
            .unwrap()
            .expires_at = Some(1);
        state.replace_account_store_for_test(accounts).await;

        let response = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("kimi-initial-refresh-provider"),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(response.source.as_deref(), Some("kimi_models_cache"));
        assert_eq!(response.stale, Some(true));
        assert!(response.data.iter().any(|model| model.id == "kimi-k3"));
        assert_eq!(token_requests.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 0);
        server.abort();
    }

    #[tokio::test]
    async fn qoder_catalog_is_bound_account_authoritative_and_projects_site_capabilities() {
        use crate::domain::qoder::QoderCredentialRail;
        for rail in [
            QoderCredentialRail::GlobalOauth,
            QoderCredentialRail::PatJobToken,
            QoderCredentialRail::CnOauth,
        ] {
            let site = qoder_test_site(rail);
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let observed_users = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let observed_users_for_route = std::sync::Arc::clone(&observed_users);
            let exchanges = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let exchange_count = exchanges.clone();
            let upstream = Router::new().route(
                crate::domain::qoder::QODER_MODEL_LIST_PATH,
                get(move |headers: HeaderMap| {
                    let observed_users = std::sync::Arc::clone(&observed_users_for_route);
                    async move {
                        observed_users.lock().unwrap().push(
                            headers
                                .get("cosy-user")
                                .and_then(|value| value.to_str().ok())
                                .unwrap_or_default()
                                .to_string(),
                        );
                        let catalog = json!({"chat": [
                            {"key":"gmodel","display_name":"GLM-5.3","enable":true},
                            {"key":"mmodel","display_name":"MiniMax","enable":true},
                            {"key":"future-route","display_name":"Future","enable":true},
                            {"key":"qmodel","display_name":"Hidden","enable":false}
                        ], "app":[
                            {"key":"qmodel","enable":true},
                            {"key":"gmodel","enable":false},
                            {"key":"Future-App-Route","enable":true}
                        ], "quest":[{"key":"must-not-discover","enable":true}]});
                        Json(json!({
                            "statusCodeValue": 200,
                            "body": catalog.to_string()
                        }))
                    }
                }),
            );
            let upstream = upstream.route(
                crate::domain::qoder::QODER_PAT_EXCHANGE_PATH,
                post(move |Json(body): Json<Value>| {
                    let count = exchange_count.clone();
                    async move {
                        assert_eq!(body["personal_token"], "pt-bound-user");
                        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({"access_token":"job-credential","expires_in":3600}))
                    }
                }),
            );
            let server = tokio::spawn(async move {
                axum::serve(listener, upstream).await.unwrap();
            });
            let suffix = rail.as_str();
            let state = catalog_test_state(&format!("qoder-{suffix}-catalog"));
            let provider_id = format!("qoder-{suffix}-provider");
            let bound_account_id = format!("qoder-{suffix}-bound");
            let distractor_account_id = format!("qoder-{suffix}-distractor");
            configure_qoder_catalog_fixture(
                &state,
                &provider_id,
                &format!("http://{address}"),
                rail,
                &[
                    (&distractor_account_id, "distractor-user"),
                    (&bound_account_id, "bound-user"),
                ],
                &bound_account_id,
            )
            .await;

            state
                .push_session(Session {
                    token: "catalog-admin".into(),
                })
                .await;
            let admin = admin_catalog(&state, &provider_id, StatusCode::OK).await;
            assert_eq!(admin["ok"], true);
            assert_eq!(admin["source"], QODER_CATALOG_SOURCE);
            assert_eq!(admin["stale"], false);
            let rows = admin["models"].as_array().unwrap();
            let admin_glm = rows.iter().find(|r| r["id"] == "glm-5.3").unwrap();
            assert_eq!(admin_glm["upstreamModel"], "gmodel");
            assert_eq!(
                admin_glm["raw"]["capabilities"]["reasoningEfforts"],
                json!(["none", "low", "high", "max"])
            );
            assert!(rows
                .iter()
                .any(|r| r["id"] == "future-route" && r["upstreamModel"] == "future-route"));
            assert!(!rows
                .iter()
                .any(|r| r["id"] == "Future-App-Route" || r["upstreamModel"] == "qmodel"));
            assert!(!admin.to_string().contains("machine-token"));
            let response =
                proxy_models_for_selection(&state, Some(AppKind::Codex), Some(&provider_id))
                    .await
                    .unwrap()
                    .0;
            assert_eq!(response.source.as_deref(), Some("qoder_live_model_catalog"));
            assert_eq!(response.stale, Some(false));
            assert_eq!(response.fetched_at_ms, admin["fetchedAtMs"].as_i64());
            assert_eq!(
                rows.iter()
                    .map(|row| row["id"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                response
                    .data
                    .iter()
                    .map(|row| row.id.as_str())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                exchanges.load(std::sync::atomic::Ordering::SeqCst),
                usize::from(rail == QoderCredentialRail::PatJobToken)
            );
            assert!(!response
                .data
                .iter()
                .any(|model| model.id.contains("configured-model") || model.id == "qwen3.7-plus"));
            let glm = response
                .data
                .iter()
                .find(|model| model.id == "glm-5.3")
                .unwrap();
            assert_eq!(
                glm.reasoning_efforts.as_deref(),
                Some(
                    ["none", "low", "high", "max"]
                        .map(str::to_string)
                        .as_slice()
                )
            );
            assert_eq!(glm.context_window, Some(1_000_000));
            assert_eq!(
                glm.input_modalities.as_deref(),
                Some(["text".to_string()].as_slice())
            );
            assert_eq!(glm.supports_tools, Some(true));
            let minimax_id = match site {
                crate::domain::qoder::QoderSite::Global => "minimax-m3",
                crate::domain::qoder::QoderSite::Cn => "minimax-m2.7",
            };
            let minimax = response
                .data
                .iter()
                .find(|model| model.id == minimax_id)
                .unwrap();
            assert_eq!(
                minimax.context_window,
                Some(match site {
                    crate::domain::qoder::QoderSite::Global => 1_000_000,
                    crate::domain::qoder::QoderSite::Cn => 200_000,
                })
            );
            let future = response
                .data
                .iter()
                .find(|model| model.id == "future-route")
                .unwrap();
            assert_eq!(future.reasoning_efforts, None);
            assert_eq!(future.context_window, None);
            assert!(!response
                .data
                .iter()
                .any(|model| model.id == "Future-App-Route"));
            let projected = serde_json::to_value(&response).unwrap();
            configure_test_router(&state).await;
            configure_test_share_binding(
                &state,
                "qoder-bound-share",
                AppKind::Codex,
                provider_id.clone(),
                ProviderType::QoderCosy,
            )
            .await;
            let request = Request::builder()
                .uri("/v1/models?app=codex")
                .body(Body::empty())
                .unwrap();
            let signed =
                router_ingress_request(request, "qoder-models", Some("qoder-bound-share")).await;
            assert_eq!(
                request_json(&state, signed, StatusCode::OK).await,
                projected
            );
            let entries = projected["catalogEntries"]
                .as_array()
                .expect("Qoder discovery must retain scene observations");
            assert_eq!(entries.len(), 7);
            assert!(entries
                .iter()
                .any(|entry| entry["modelKey"] == "Future-App-Route"
                    && entry["scene"] == "app"
                    && entry["enabled"] == true
                    && entry["executable"] == false
                    && entry["selected"] == true));
            assert!(entries
                .iter()
                .filter(|entry| entry["modelKey"] == "qmodel")
                .all(|entry| entry["executable"] == false));
            assert!(entries
                .iter()
                .filter(|entry| entry["scene"] == "app")
                .all(|entry| entry["executable"] == false));
            assert!(!entries
                .iter()
                .any(|entry| entry["modelKey"] == "must-not-discover"));
            assert_eq!(observed_users.lock().unwrap().as_slice(), ["bound-user"]);
            server.abort();
        }
    }

    #[tokio::test]
    async fn qoder_authoritative_empty_catalog_hides_static_models() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let upstream = Router::new().route(
            crate::domain::qoder::QODER_MODEL_LIST_PATH,
            get(|| async {
                Json(json!({
                    "statusCodeValue": 200,
                    "body": json!({"chat": []}).to_string()
                }))
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("qoder-empty-catalog");
        configure_qoder_catalog_fixture(
            &state,
            "qoder-empty-provider",
            &format!("http://{address}"),
            crate::domain::qoder::QoderCredentialRail::GlobalOauth,
            &[("qoder-empty-account", "empty-user")],
            "qoder-empty-account",
        )
        .await;

        state
            .push_session(Session {
                token: "catalog-admin".into(),
            })
            .await;
        let admin = admin_catalog(&state, "qoder-empty-provider", StatusCode::OK).await;
        assert_eq!(admin["models"], json!([]));
        assert_eq!(admin["source"], QODER_CATALOG_SOURCE);
        let response =
            proxy_models_for_selection(&state, Some(AppKind::Codex), Some("qoder-empty-provider"))
                .await
                .unwrap()
                .0;
        assert!(response.data.is_empty());
        assert_eq!(response.source.as_deref(), Some("qoder_live_model_catalog"));
        assert_eq!(response.stale, Some(false));
        server.abort();
    }

    #[tokio::test]
    async fn qoder_catalog_second_401_is_terminal_after_one_same_account_refresh() {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let model_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let refresh_requests = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed_users = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let model_requests_for_route = std::sync::Arc::clone(&model_requests);
        let refresh_requests_for_route = std::sync::Arc::clone(&refresh_requests);
        let observed_users_for_route = std::sync::Arc::clone(&observed_users);
        let upstream = Router::new()
            .route(
                crate::domain::qoder::QODER_MODEL_LIST_PATH,
                get(move |headers: HeaderMap| {
                    let requests = std::sync::Arc::clone(&model_requests_for_route);
                    let observed_users = std::sync::Arc::clone(&observed_users_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        observed_users.lock().unwrap().push(
                            headers
                                .get("cosy-user")
                                .and_then(|value| value.to_str().ok())
                                .unwrap_or_default()
                                .to_string(),
                        );
                        (StatusCode::UNAUTHORIZED, Json(json!({"error": "expired"})))
                    }
                }),
            )
            .route(
                "/api/v1/deviceToken/refresh",
                post(move || {
                    let requests = std::sync::Arc::clone(&refresh_requests_for_route);
                    async move {
                        requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Json(json!({
                            "device_token": "qoder-refreshed-access-bound-user",
                            "refresh_token": "qoder-refreshed-refresh-bound-user",
                            "expires_at": chrono::Utc::now().timestamp() + 3_600
                        }))
                    }
                }),
            )
            .route(
                "/api/v1/userinfo",
                get(|| async {
                    Json(json!({
                        "id": "bound-user",
                        "user_id": "bound-user",
                        "account_id": "aid-bound-user",
                        "name": "Qoder Catalog Fixture",
                        "user_type": "personal_standard"
                    }))
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, upstream).await.unwrap();
        });
        let state = catalog_test_state("qoder-second-401");
        configure_qoder_catalog_fixture(
            &state,
            "qoder-second-401-provider",
            &format!("http://{address}"),
            crate::domain::qoder::QoderCredentialRail::GlobalOauth,
            &[
                ("qoder-second-401-distractor", "distractor-user"),
                ("qoder-second-401-bound", "bound-user"),
            ],
            "qoder-second-401-bound",
        )
        .await;

        let error = proxy_models_for_selection(
            &state,
            Some(AppKind::Codex),
            Some("qoder-second-401-provider"),
        )
        .await
        .unwrap_err();
        assert_eq!(error.status, StatusCode::UNAUTHORIZED);
        assert_eq!(
            refresh_requests.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(model_requests.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(
            observed_users.lock().unwrap().as_slice(),
            ["bound-user", "bound-user"]
        );
        let accounts = state.accounts_snapshot().await;
        assert_eq!(
            accounts
                .accounts
                .iter()
                .find(|account| account.id == "qoder-second-401-bound")
                .unwrap()
                .token_refresh_generation,
            2
        );
        assert_eq!(
            accounts
                .accounts
                .iter()
                .find(|account| account.id == "qoder-second-401-distractor")
                .unwrap()
                .token_refresh_generation,
            1
        );
        server.abort();
    }
    include!("buddy_catalog_tests.rs");
    include!("gemini_bound_catalog_tests.rs");
    include!("zen_catalog_tests.rs");
    include!("client_recovery_tests.rs");
}

async fn web_runtime_context(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let config = state.config.read().await.clone();
    let contract = web_runtime::contract();
    if !config.is_setup_complete() {
        return Ok(Json(json!({
            "mode": "client-login",
            "appMode": "server",
            "platform": "server",
            "status": "setup-required",
            "permissions": ["setup"],
            "apps": ["claude", "codex", "gemini"],
            "providerContract": provider_contract_context(),
            "auth": {
                "authenticated": false,
                "setupRequired": true,
                "ownerEmail": config.owner.email,
                "methods": ["passwordSetup"]
            },
            "features": {
                "retained": contract.retained_features,
                "hidden": contract.hidden_features,
                "excluded": contract.excluded_features
            },
            "commands": contract.commands,
            "uiAutomation": {
                "allowed": contract.ui_automation_allowed
            }
        })));
    }

    let Some(principal) = resolve_web_admin_principal(&state, &headers).await? else {
        return Ok(Json(web_runtime_auth_required_payload(&config, contract)));
    };
    let (listed_owner, grant, _) = state.market_workspace.access();
    let tenant = principal.source == session::WebPrincipalSource::LeaseTenant;
    if state.market_workspace.management_locked() && !tenant {
        return Err(ApiError::forbidden("Client is rented"));
    }
    let leased_role = tenant.then_some("tenant");
    let commands: Vec<_> = contract
        .commands
        .iter()
        .filter(|cmd| !tenant || market_workspace::workspace_command(&cmd.name))
        .collect();
    Ok(Json(json!({
        "mode": "local-admin","workspaceRole":leased_role,
        "localOwner":principal.source == session::WebPrincipalSource::LocalOwner, "leaseId":grant.as_ref().map(|g|&g.lease_id),
        "marketListed": listed_owner.is_some(), "leaseExpiresAt":grant.as_ref().map(|g|g.expires_at),
        // Only the tenant sees whom the lease signs in; the owner never learns it here.
        "tenantEmail":grant.as_ref().filter(|_|tenant).map(|g|&g.tenant_email),
        "appMode": "server",
        "platform": "server",
        "status": "authenticated",
        "permissions": ["admin", "providers", "shares", "usage", "settings", "accounts"],
        "apps": ["claude", "codex", "gemini"],
        "providerContract": provider_contract_context(),
        "auth": {
            "authenticated": true,
            "setupRequired": false,
            "ownerEmail": config.share_owner_email(),
            "methods": if tenant { vec![] } else { web_runtime_auth_methods(&config) }
        },
        "router": {
            "url": config.router.url,
            "domain": config.router.domain,
            "clientSubdomain": config.share_client_subdomain(),
            "clientTunnelStatus": config.client.tunnel_status
        },
        "runtime": {
            "configDir": leased_role.is_none().then(||state.config_dir.display().to_string()),
            "webDistDir": state.web_dist_dir.as_ref().filter(|_|leased_role.is_none()).map(|path| path.display().to_string()),
            "embeddedWebAssets": web_assets::asset_count(),
            "enableWebTerminal": leased_role!=Some("tenant") && config.is_web_terminal_enabled()
        },
        "features": {
            "retained": contract.retained_features,
            "hidden": contract.hidden_features,
            "excluded": contract.excluded_features
        },
        "commands": commands,
        "uiAutomation": {
            "allowed": contract.ui_automation_allowed
        }
    })))
}

fn provider_contract_context() -> Value {
    json!({
        "version": web_runtime::PROVIDER_CONTRACT_VERSION,
        "minSupported": web_runtime::PROVIDER_CONTRACT_MIN_SUPPORTED,
        "maxSupported": web_runtime::PROVIDER_CONTRACT_MAX_SUPPORTED,
    })
}

async fn proxy_claude_messages(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward(state, ProxyRoute::ClaudeMessages, None, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::Anthropic, request_id, error))
}

async fn proxy_claude_count_tokens(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward(state, ProxyRoute::ClaudeCountTokens, None, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::Anthropic, request_id, error))
}

async fn proxy_codex_chat_completions(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward(state, ProxyRoute::CodexChatCompletions, None, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_codex_responses(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward(state, ProxyRoute::CodexResponses, None, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_codex_responses_compact(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward(
        state,
        ProxyRoute::CodexResponsesCompact,
        None,
        headers,
        body,
    )
    .await
    .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_codex_responses_ws(
    State(state): State<ServerState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_codex_responses_ws(state, headers, ws)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_images_generations(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_images_generations(state, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn ephemeral_image_file(
    State(state): State<ServerState>,
    Path(token): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    let (_provider_id, _share_guard) =
        validate_router_share_surface(&state, &headers, AppKind::Codex)
            .await
            .map_err(|error| {
                InferenceApiError::proxy(InferenceSurface::OpenAi, request_id.clone(), error)
            })?;
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let mode = if method == Method::HEAD {
        crate::image_store::ImageCapabilityRead::Head
    } else {
        crate::image_store::ImageCapabilityRead::Body
    };
    let image = match state.image_capability(token, mode).await {
        Ok(Some(image)) => image,
        Ok(None) => return Ok(StatusCode::NOT_FOUND.into_response()),
        Err(error) if error.is::<crate::image_store::ImageCapabilityCapacityError>() => {
            return Err(InferenceApiError::proxy(
                InferenceSurface::OpenAi,
                request_id,
                proxy::ProxyError::request_memory_exhausted(),
            ));
        }
        Err(error) => {
            tracing::error!(error = %error, "image capability read failed");
            return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(image.data)
    };
    let mut response = Response::new(body);
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        image
            .mime_type
            .parse()
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&image.byte_length.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store, max-age=0"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline"),
    );
    response.headers_mut().insert(
        header::HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("cross-origin"),
    );
    Ok(response)
}

async fn proxy_images_edits(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_images_edits(state, headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_grok_videos_generations(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    proxy::forward_grok_media(
        state,
        Method::POST,
        "/videos/generations".to_string(),
        headers,
        body,
    )
    .await
    .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, request_id, error))
}

async fn proxy_grok_video_status(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Path(request_id): Path<String>,
) -> Result<Response, InferenceApiError> {
    let ingress_request_id = inference_request_id(&headers);
    proxy::forward_grok_media(
        state,
        Method::GET,
        format!("/videos/{request_id}"),
        headers,
        Bytes::new(),
    )
    .await
    .map_err(|error| InferenceApiError::proxy(InferenceSurface::OpenAi, ingress_request_id, error))
}

async fn proxy_gemini_model_action(
    state: State<ServerState>,
    Path(path): Path<String>,
    query: RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    proxy_gemini(
        Method::POST,
        state,
        Path(format!("models/{path}")),
        query,
        headers,
        body,
    )
    .await
}

async fn proxy_gemini(
    method: Method,
    State(state): State<ServerState>,
    Path(mut path): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, InferenceApiError> {
    let request_id = inference_request_id(&headers);
    if method == Method::GET {
        if let Some(response) = gemini_models_response(&state, &headers, &path)
            .await
            .map_err(|error| {
                InferenceApiError::proxy(InferenceSurface::Gemini, request_id.clone(), error)
            })?
        {
            return Ok(response);
        }
    }
    if method != Method::POST {
        return Err(InferenceApiError::proxy(
            InferenceSurface::Gemini,
            request_id,
            proxy::ProxyError {
                status: StatusCode::METHOD_NOT_ALLOWED,
                message: "Gemini inference requires POST".into(),
            },
        ));
    }
    // Axum has decoded the path. Reject embedded delimiters before adding a wire query.
    if path.contains(['?', '#']) {
        return Err(InferenceApiError::proxy(
            InferenceSurface::Gemini,
            request_id,
            proxy::ProxyError {
                status: StatusCode::BAD_REQUEST,
                message: "invalid Gemini action path".into(),
            },
        ));
    }
    if path.ends_with(":streamGenerateContent")
        && query.as_deref().is_some_and(|s| {
            url::form_urlencoded::parse(s.as_bytes()).any(|(k, v)| k == "alt" && v == "sse")
        })
    {
        path.push_str("?alt=sse");
    }
    proxy::forward(state, ProxyRoute::Gemini, Some(path), headers, body)
        .await
        .map_err(|error| InferenceApiError::proxy(InferenceSurface::Gemini, request_id, error))
}

async fn web_dist_missing() -> impl IntoResponse {
    web_dist_missing_response()
}

pub fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn parse_app_kind(value: &str) -> Result<AppKind, ApiError> {
    parse_supported_app_kind(value).ok_or_else(|| ApiError::bad_request("invalid appType"))
}

pub(crate) fn parse_supported_app_kind(value: &str) -> Option<AppKind> {
    match value.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-desktop" => Some(AppKind::Claude),
        "codex" | "omo" | "omo_slim" => Some(AppKind::Codex),
        "gemini" => Some(AppKind::Gemini),
        "opencode" | "openclaw" | "hermes" => None,
        _ => None,
    }
}

fn web_arg_app_for_read(args: &Value) -> Result<Option<AppKind>, ApiError> {
    let app = web_arg_string_any(args, &["appType", "app", "app_type"])?;
    if parse_supported_app_kind(&app).is_none()
        && !matches!(
            app.trim().to_ascii_lowercase().as_str(),
            "opencode" | "openclaw" | "hermes"
        )
    {
        return Err(ApiError::bad_request("invalid appType"));
    }
    Ok(parse_supported_app_kind(&app))
}

fn web_arg_common_config_app_type(args: &Value) -> Result<&'static str, ApiError> {
    let app = web_arg_string_any(args, &["appType", "app", "app_type"])?;
    ui_settings::normalize_common_config_app_type(&app)
        .ok_or_else(|| ApiError::bad_request("invalid appType"))
}

fn default_account_login_redirect_uri(state: &ServerState) -> String {
    format!(
        "http://localhost:{}/api/accounts/login/callback",
        state.bind_addr.port()
    )
}

fn redact_oauth_login_finish(mut finish: OAuthLoginFinish) -> OAuthLoginFinish {
    if let Some(request) = finish.token_request.take() {
        finish.token_request = Some(redact_oauth_request(request));
    }
    finish
}

fn oauth_login_api_error(error: OAuthLoginError) -> ApiError {
    match error {
        OAuthLoginError::Unsupported(message) | OAuthLoginError::RequestShape(message) => {
            ApiError::not_implemented(message)
        }
        OAuthLoginError::PrincipalMismatch => ApiError::forbidden(error.to_string()),
        error @ (OAuthLoginError::MissingCode
        | OAuthLoginError::StateMismatch
        | OAuthLoginError::ProviderMismatch) => ApiError::bad_request(error),
        error @ (OAuthLoginError::Expired
        | OAuthLoginError::AlreadyConsumed
        | OAuthLoginError::Cancelled
        | OAuthLoginError::InvalidTransition) => ApiError::conflict(error.to_string()),
        OAuthLoginError::NotFound => ApiError::not_found(error.to_string()),
    }
}

fn fixtures_for_app(
    coverage: &ProviderCoverage,
    app: AppKind,
) -> Vec<crate::api::web::coverage::ProviderFixture> {
    match app {
        AppKind::Claude => coverage.fixtures.claude.clone(),
        AppKind::Codex => coverage.fixtures.codex.clone(),
        AppKind::Gemini => coverage.fixtures.gemini.clone(),
    }
}
