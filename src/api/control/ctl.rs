use super::*;
use crate::api::redact_account_public_diagnostic;
use crate::api::TestProviderQuery;
use crate::domain::accounts::store::Account;
use crate::domain::providers::runtime::{
    authoritative_managed_account, managed_account_binding_with_generation,
    managed_account_provider_type,
};
use serde_json::Value;
use std::collections::BTreeMap;

type HmacSha256 = Hmac<Sha256>;

const CONTROL_SIGNATURE_WINDOW_MS: i64 = 5 * 60 * 1000;

pub(crate) async fn control_account_reset_details(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/account_reset_details", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        expected_config_revision: u64,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .read_share_account_reset(&input.share_id, input.expected_config_revision, None)
        .await
        .map(Json)
        .map_err(ApiError::account_quota_preview)
}

pub(crate) async fn control_preview_account_reset(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/preview_account_reset", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        expected_config_revision: u64,
        #[serde(default)]
        policies: BTreeMap<String, crate::domain::sharing::router_contract::ShareUserPolicy>,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .preview_share_account_reset(
            &input.share_id,
            input.expected_config_revision,
            input.policies,
        )
        .await
        .map(Json)
        .map_err(ApiError::account_quota_preview)
}
pub(crate) async fn control_prepare_quota_history(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/prepare_quota_history", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        expected_config_revision: u64,
        emails: Vec<String>,
        #[serde(default)]
        restart: bool,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .prepare_share_quota_history(
            &input.share_id,
            input.expected_config_revision,
            input.emails,
            input.restart,
        )
        .await
        .map(Json)
        .map_err(ApiError::value_quota_preview)
}

pub(crate) async fn control_quota_conversion_receipt(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/quota_conversion_receipt", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        operation_id: String,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .share_quota_conversion_result(&input.share_id, &input.operation_id)
        .await
        .map(Json)
        .map_err(ApiError::value_quota_preview)
}

pub(crate) async fn control_preview_value_quota(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/preview_value_quota", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        expected_config_revision: u64,
        #[serde(default)]
        policies: BTreeMap<String, crate::domain::sharing::router_contract::ShareUserPolicy>,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .preview_share_value_quota(
            &input.share_id,
            input.expected_config_revision,
            input.policies,
        )
        .await
        .map(Json)
        .map_err(ApiError::value_quota_preview)
}
pub(crate) async fn control_edit_value_usage(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/edit_value_usage", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        expected_config_revision: u64,
        actor: String,
        edits: BTreeMap<String, crate::domain::usage::value_pricing::ValueUsageEdit>,
    }
    let input: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .apply_share_value_usage_edits(
            &input.share_id,
            input.expected_config_revision,
            input.edits,
            &input.actor,
        )
        .await
        .map_err(ApiError::value_usage_edit)?;
    Ok(Json(
        serde_json::json!({"ok":true,"items":state.value_quota_edit_statuses(&input.share_id).await.map_err(ApiError::value_quota)?}),
    ))
}

pub(crate) async fn control_prepare_client_subdomain_adoption(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlClientSubdomainAdoptionResponse>, ApiError> {
    verify_control_request(
        &state,
        PREPARE_CLIENT_SUBDOMAIN_ADOPTION_PATH,
        &headers,
        &body,
    )
    .await?;
    let input: ControlPrepareClientSubdomainAdoptionInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let adoption = state
        .prepare_client_subdomain_adoption(
            &input.takeover_id,
            &input.from_subdomain,
            &input.to_subdomain,
            input.activate_at_ms,
        )
        .await
        .map_err(|error| ApiError::conflict(error.to_string()))?;
    crate::state::schedule_client_subdomain_adoption(state, adoption.clone());
    Ok(Json(adoption.into()))
}

pub(crate) async fn control_commit_client_subdomain_adoption(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlClientSubdomainAdoptionResponse>, ApiError> {
    verify_control_request(
        &state,
        COMMIT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
        &headers,
        &body,
    )
    .await?;
    let input: ControlClientSubdomainAdoptionIdInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let (adoption, activated) = state
        .commit_client_subdomain_adoption(&input.takeover_id)
        .await
        .map_err(|error| ApiError::conflict(error.to_string()))?;
    if activated {
        crate::state::spawn_client_subdomain_adoption_reconnect(state, "subdomain_adoption_commit");
    }
    Ok(Json(adoption.into()))
}

pub(crate) async fn control_abort_client_subdomain_adoption(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlAbortClientSubdomainAdoptionResponse>, ApiError> {
    verify_control_request(
        &state,
        ABORT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
        &headers,
        &body,
    )
    .await?;
    let input: ControlClientSubdomainAdoptionIdInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let aborted = state
        .abort_client_subdomain_adoption(&input.takeover_id)
        .await
        .map_err(|error| ApiError::conflict(error.to_string()))?;
    Ok(Json(ControlAbortClientSubdomainAdoptionResponse {
        ok: true,
        takeover_id: input.takeover_id,
        aborted,
    }))
}

pub(crate) async fn control_apply_share_settings(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlApplyShareSettingsResponse>, ApiError> {
    verify_control_request(&state, APPLY_SHARE_SETTINGS_PATH, &headers, &body).await?;
    let input: ControlApplyShareSettingsInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    if let Some(requested_owner) = input.patch.owner_email.as_deref() {
        let configured_owner = state
            .config
            .read()
            .await
            .owner
            .email
            .clone()
            .ok_or_else(|| ApiError::conflict("client owner email is not configured"))?;
        if !configured_owner.eq_ignore_ascii_case(requested_owner.trim()) {
            return Err(ApiError::conflict(
                "share owner is managed by the client owner",
            ));
        }
    }
    // Control RPC is Router → Client only. Managed Share Market grants must be
    // applied here too; the ordinary dashboard patch helper rejects them.
    let edit_context = input.patch.edit_context.clone();
    let has_value_initializations = input.patch.user_value_usage_initializations.is_some()
        || input.patch.user_quota_conversions.is_some();
    let share = match state
        .apply_router_share_settings_patch_immediate(&input.share_id, input.patch)
        .await
        .map_err(|error| {
            if has_value_initializations {
                ApiError::value_usage_edit(error)
            } else {
                ApiError::internal(error)
            }
        })? {
        Ok(share) => share,
        Err(error) => match error {
            crate::domain::sharing::shares::SharePatchError::NotFound => {
                return Err(ApiError::not_found("share not found"));
            }
            crate::domain::sharing::shares::SharePatchError::BindingImmutable => {
                return Err(ApiError::conflict_code(
                    "tokenswitch_share_binding_immutable",
                    error.to_string(),
                ));
            }
            crate::domain::sharing::shares::SharePatchError::PolicyDivergent(message) => {
                return Err(ApiError::conflict_code(
                    "tokenswitch_share_policy_divergent",
                    message,
                ));
            }
            crate::domain::sharing::shares::SharePatchError::RevisionConflict {
                expected,
                current,
            } => {
                let current_share = match crate::state::authoritative_share_descriptor(
                    &state,
                    &input.share_id,
                )
                .await
                {
                    Ok(descriptor) => Some(descriptor),
                    Err(descriptor_error) => {
                        tracing::warn!(
                            share_id = %input.share_id,
                            error = %descriptor_error,
                            "failed to build authoritative Share descriptor for revision-conflict response"
                        );
                        None
                    }
                };
                let current = current_share
                    .as_ref()
                    .map(|share| share.config_revision)
                    .unwrap_or(current);
                return Err(ApiError::conflict_code(
                    "tokenswitch_share_revision_conflict",
                    format!(
                        "share settings expected config revision {expected}, current revision is {current}; reload the editor"
                    ),
                )
                .with_retryable(true)
                .with_details(serde_json::json!({
                    "currentConfigRevision": current,
                    "currentShare": current_share,
                })));
            }
            crate::domain::sharing::shares::SharePatchError::GrantRevisionConflict { .. }
            | crate::domain::sharing::shares::SharePatchError::UsageTargetBelowObserved {
                ..
            }
            | crate::domain::sharing::shares::SharePatchError::ManagedGrantReadOnly(_) => {
                return Err(ApiError::conflict_code(error.code(), error.to_string()));
            }
            crate::domain::sharing::shares::SharePatchError::QuotaCycleConflict { .. }
            | crate::domain::sharing::shares::SharePatchError::Invalid(_) => {
                return Err(crate::api::map_share_patch_error(error));
            }
        },
    };
    let descriptor = crate::state::authoritative_share_descriptor(&state, &share.id)
        .await
        .map_err(ApiError::internal)?;
    let conversion_config = state.config_snapshot().await;
    let conversion_receipts = if let Some(context) = &edit_context {
        crate::repository::server_sqlite::value_quota::conversion::receipts(
            &state.config_dir,
            &context.operation_id,
            &input.share_id,
            &conversion_config,
        )
        .map_err(ApiError::internal)?
    } else {
        Vec::new()
    };
    let value_statuses = if !conversion_receipts.is_empty() {
        state
            .value_quota_statuses(&input.share_id)
            .await
            .map_err(ApiError::value_quota)?
    } else {
        Vec::new()
    };
    Ok(Json(ControlApplyShareSettingsResponse {
        ok: true,
        share: descriptor,
        quota_conversions: conversion_receipts,
        value_quota_statuses: value_statuses,
        settings_receipt: match edit_context {
            Some(context) => state
                .shares
                .read()
                .await
                .applied_settings_operations
                .get(&context.operation_id)
                .cloned()
                .or(
                    crate::repository::server_sqlite::value_quota::conversion::settings_receipt(
                        &state.config_dir,
                        &context.operation_id,
                        &input.share_id,
                        &conversion_config,
                    )
                    .map_err(ApiError::internal)?,
                ),
            None => None,
        },
    }))
}

pub(crate) async fn control_refresh_share_usage(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlRefreshShareUsageResponse>, ApiError> {
    verify_control_request(&state, REFRESH_SHARE_USAGE_PATH, &headers, &body).await?;
    let input: ControlRefreshShareUsageInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let providers = state.providers.read().await.clone();
    let share = state
        .shares
        .read()
        .await
        .shares
        .iter()
        .find(|item| item.id == input.share_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("share not found"))?;
    let refreshed =
        refresh_share_usage_items(&state, &share, input.app.as_deref(), &providers).await;
    let accounts = state.accounts.read().await.clone();
    state
        .mutate_shares_with_usage(move |shares, usage| {
            shares.refresh_runtime_snapshots(&providers, Some(&accounts), usage);
        })
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(ControlRefreshShareUsageResponse {
        ok: true,
        refreshed,
    }))
}

pub(crate) async fn control_verify_share_account_recovery(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ControlVerifyShareAccountRecoveryResponse>, ApiError> {
    verify_control_request(&state, VERIFY_SHARE_ACCOUNT_RECOVERY_PATH, &headers, &body).await?;
    let input: ControlVerifyShareAccountRecoveryInput =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let app = parse_app_kind(input.app.trim())?;
    let share = state
        .shares
        .read()
        .await
        .shares
        .iter()
        .find(|share| share.id == input.share_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("share not found"))?;
    let provider_id = share
        .bindings
        .iter()
        .find(|binding| binding.app == app)
        .map(|binding| binding.provider_id.clone())
        .or_else(|| (share.app == app).then(|| share.provider_id.clone()))
        .ok_or_else(|| ApiError::conflict("share app binding not found"))?;
    if input.expected_provider_id.trim() != provider_id {
        return Ok(Json(ControlVerifyShareAccountRecoveryResponse::simple(
            "provider_changed",
            &provider_id,
        )));
    }
    let execution =
        crate::api::providers::resolve_provider_execution_by_key(&state, app, &provider_id).await?;
    let recovery =
        crate::api::providers::provider_rate_limit_recovery_snapshot(&state, &execution).await;
    let Some((account_id, _, _, previous_until)) = recovery.as_ref() else {
        return Ok(Json(ControlVerifyShareAccountRecoveryResponse::simple(
            "not_blocked",
            &provider_id,
        )));
    };
    let account_id = account_id.clone();
    let previous_until = *previous_until;
    let query = TestProviderQuery {
        app,
        network: Some(true),
        timeout_ms: Some(input.timeout_ms.unwrap_or(30_000).clamp(1_000, 30_000)),
        model: None,
        test_prompt: Some(PROVIDER_MODEL_PROBE_PROMPT.to_string()),
        stream: Some(false),
    };
    let response = crate::api::providers::test_provider_inner(&state, execution, &query).await?;
    let recovered = crate::api::providers::recover_provider_rate_limit_after_success(
        &state,
        recovery,
        query.network,
        &response,
    )
    .await;
    let current_until = state
        .find_account_by_id(&account_id)
        .await
        .and_then(|account| account.rate_limited_until);
    let outcome = if recovered {
        "recovered"
    } else if response.network_status_code == Some(429) {
        "still_rate_limited"
    } else if response.ok {
        "state_changed"
    } else {
        "upstream_failed"
    };
    tracing::info!(
        share_id = %input.share_id,
        app = app.as_str(),
        provider_id = %provider_id,
        previous_until,
        current_until,
        outcome,
        "Router requested Share account rate-limit recovery verification"
    );
    Ok(Json(ControlVerifyShareAccountRecoveryResponse {
        ok: recovered,
        outcome: outcome.to_string(),
        provider_id,
        previous_until: Some(previous_until),
        current_until,
        upstream_status: response.network_status_code,
        message: response.message,
        tested_at: now_ms().min(i64::MAX as u128) as i64,
    }))
}

const CONTROL_LOG_MAX_LINES: usize = 100;
const CONTROL_LOG_MAX_LINE_BYTES: usize = 16 * 1024;
const CONTROL_LOG_MAX_RESPONSE_BYTES: usize = 256 * 1024;

pub(crate) async fn control_client_log_tail(
    State(state): State<ServerState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<ControlClientLogTailQuery>,
) -> Result<Response, ApiError> {
    let path_and_query = uri
        .path_and_query()
        .map(|value| value.as_str())
        .unwrap_or(CLIENT_LOG_TAIL_PATH);
    verify_control_request_for_method(&state, "GET", path_and_query, &headers, &[]).await?;
    if !(1..=CONTROL_LOG_MAX_LINES).contains(&query.lines) {
        return Err(ApiError::bad_request(format!(
            "lines must be between 1 and {CONTROL_LOG_MAX_LINES}"
        )));
    }
    let tail = state
        .read_router_log_tail(query.lines)
        .await
        .map_err(|error| match error {
            crate::logging::LogTailAccessError::Disabled => {
                ApiError::forbidden("router log collection is disabled")
            }
        })?;
    let (content, lines, response_truncated) = bounded_control_log_content(&tail.content);
    let payload = fit_control_log_response(ControlClientLogTailResponse {
        ok: true,
        lines,
        truncated: tail.truncated || response_truncated,
        content,
    });
    let mut response = Json(payload).into_response();
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}

fn fit_control_log_response(
    mut response: ControlClientLogTailResponse,
) -> ControlClientLogTailResponse {
    while serde_json::to_vec(&response)
        .expect("serialize Client log response")
        .len()
        > CONTROL_LOG_MAX_RESPONSE_BYTES
    {
        response.truncated = true;
        response.content = response
            .content
            .split_once('\n')
            .map(|(_, remaining)| remaining.to_string())
            .unwrap_or_default();
        response.lines = response.content.lines().count();
    }
    response
}

fn bounded_control_log_content(content: &str) -> (String, usize, bool) {
    let mut truncated = false;
    let mut used_bytes = 0_usize;
    let mut lines = Vec::new();
    for raw_line in content.lines().rev().take(CONTROL_LOG_MAX_LINES) {
        let redacted = crate::logging::redact_sensitive_text(&raw_line.replace('\r', "\\r"));
        if redacted.len() > CONTROL_LOG_MAX_LINE_BYTES {
            truncated = true;
        }
        let line = bounded_utf8(&redacted, CONTROL_LOG_MAX_LINE_BYTES);
        let additional = line.len() + usize::from(!lines.is_empty());
        if used_bytes.saturating_add(additional) > CONTROL_LOG_MAX_RESPONSE_BYTES {
            truncated = true;
            break;
        }
        used_bytes += additional;
        lines.push(line);
    }
    if content.lines().count() > lines.len() {
        truncated = true;
    }
    lines.reverse();
    let line_count = lines.len();
    (lines.join("\n"), line_count, truncated)
}

fn bounded_utf8(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

pub(crate) async fn verify_control_request(
    state: &ServerState,
    path: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<(), ApiError> {
    verify_control_request_for_method(state, "POST", path, headers, body).await
}

pub(crate) async fn verify_control_request_for_method(
    state: &ServerState,
    method: &str,
    path: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<(), ApiError> {
    let installation_id = required_header(headers, "x-ctl-installation-id")?;
    let timestamp_raw = required_header(headers, "x-ctl-timestamp-ms")?;
    let nonce = required_header(headers, "x-ctl-nonce")?;
    let signature_raw = required_header(headers, "x-ctl-signature")?;
    let timestamp_ms = timestamp_raw
        .parse::<i64>()
        .map_err(|_| ApiError::unauthorized("bad control timestamp"))?;
    let now = now_ms() as i64;
    let delta = if now >= timestamp_ms {
        now - timestamp_ms
    } else {
        timestamp_ms - now
    };
    if delta > CONTROL_SIGNATURE_WINDOW_MS {
        return Err(ApiError::unauthorized("stale control request"));
    }
    if nonce.trim().is_empty() {
        return Err(ApiError::unauthorized("missing control nonce"));
    }

    let config = state.config.read().await;
    let identity = config
        .router
        .identity
        .as_ref()
        .ok_or_else(|| ApiError::unauthorized("router identity is not registered"))?;
    if identity.installation_id != installation_id {
        return Err(ApiError::unauthorized("control installation mismatch"));
    }
    let secret = identity
        .control_secret
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ApiError::unauthorized("router control secret is unavailable"))?;
    let provided = BASE64_STANDARD
        .decode(signature_raw)
        .map_err(|_| ApiError::unauthorized("bad control signature"))?;
    let expected = control_signature_for_method(method, path, secret, body, timestamp_ms, nonce)?;
    if !constant_time_eq(&provided, &expected) {
        return Err(ApiError::unauthorized("bad control signature"));
    }
    if !state
        .control_nonces
        .register(installation_id, nonce, now, CONTROL_SIGNATURE_WINDOW_MS)
    {
        return Err(ApiError::unauthorized("replay control request"));
    }
    Ok(())
}

pub(crate) fn required_header<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, ApiError> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::unauthorized(format!("missing {name}")))
}

pub fn control_signature(
    path: &str,
    secret: &str,
    body: &[u8],
    timestamp_ms: i64,
    nonce: &str,
) -> Result<Vec<u8>, ApiError> {
    control_signature_for_method("POST", path, secret, body, timestamp_ms, nonce)
}

pub fn control_signature_for_method(
    method: &str,
    path: &str,
    secret: &str,
    body: &[u8],
    timestamp_ms: i64,
    nonce: &str,
) -> Result<Vec<u8>, ApiError> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| ApiError::unauthorized("bad control secret"))?;
    mac.update(method.as_bytes());
    mac.update(b"\n");
    mac.update(path.as_bytes());
    mac.update(b"\n");
    mac.update(body);
    mac.update(b"\n");
    mac.update(timestamp_ms.to_string().as_bytes());
    mac.update(b"\n");
    mac.update(nonce.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

pub(crate) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right.iter())
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

// --- control usage helpers ---

pub async fn refresh_share_usage_items(
    state: &ServerState,
    share: &Share,
    app: Option<&str>,
    providers: &crate::domain::providers::store::ProviderStore,
) -> Vec<ControlRefreshShareUsageItem> {
    let requested_app = app
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase());
    let mut bindings = if share.bindings.is_empty() {
        vec![ShareBinding {
            app: share.app,
            provider_id: share.provider_id.clone(),
            provider_type: share.provider_type,
        }]
    } else {
        share.bindings.clone()
    };
    bindings.sort_by(|left, right| left.app.as_str().cmp(right.app.as_str()));
    let mut items = Vec::new();
    for binding in bindings.into_iter().filter(|binding| {
        requested_app
            .as_deref()
            .is_none_or(|app| binding.app.as_str() == app)
    }) {
        let provider = providers.providers.iter().find(|provider| {
            provider.app == binding.app && provider.provider.id == binding.provider_id
        });
        let Some(provider) = provider.cloned() else {
            items.push(ControlRefreshShareUsageItem {
                app: binding.app.as_str().to_string(),
                provider_id: Some(binding.provider_id),
                provider_name: None,
                auth_provider: None,
                account_id: None,
                refreshed: false,
                error: Some("provider not found".to_string()),
                message: None,
            });
            continue;
        };
        items.push(refresh_share_usage_item(state, binding.app, &provider).await);
    }
    items
}

fn control_managed_refresh_error_code(
    error: &crate::state::ManagedAccountRefreshError,
) -> &'static str {
    use crate::state::ManagedAccountRefreshError;

    match error {
        ManagedAccountRefreshError::Conflict { .. } => "account_refresh_in_progress",
        ManagedAccountRefreshError::InactiveCodexAccount => "codex_inactive_account",
        ManagedAccountRefreshError::IdentityChanged { .. } => "account_credentials_changed",
        ManagedAccountRefreshError::NotFound => "account_not_found",
        ManagedAccountRefreshError::CredentialPersistenceDegraded => {
            "credential_persistence_degraded"
        }
        ManagedAccountRefreshError::Refresh { status_code, .. } => match status_code {
            400 | 401 | 403 => "oauth_credentials_rejected",
            429 => "oauth_refresh_rate_limited",
            _ => "oauth_refresh_failed",
        },
    }
}

pub(crate) async fn refresh_share_usage_item(
    state: &ServerState,
    app: AppKind,
    provider: &StoredProvider,
) -> ControlRefreshShareUsageItem {
    let provider_id = provider.provider.id.clone();
    let provider_name = Some(provider.provider.name.clone());
    if let Some((_, reason)) = provider.provider_type.retirement() {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider: Some(provider.provider_type.as_str().to_string()),
            account_id: provider
                .provider
                .meta
                .as_ref()
                .and_then(|m| m.auth_binding.as_ref())
                .and_then(|b| b.account_id.clone()),
            refreshed: false,
            error: Some("provider_retired".to_owned()),
            message: Some(reason.to_owned()),
        };
    }
    let Some(account_provider_type) = managed_account_provider_type(provider) else {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider: None,
            account_id: None,
            refreshed: false,
            error: Some("provider_has_no_managed_account".to_string()),
            message: None,
        };
    };
    let Some((_, account_id, expected_generation)) =
        managed_account_binding_with_generation(provider)
    else {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider: Some(account_provider_type.as_str().to_string()),
            account_id: None,
            refreshed: false,
            error: Some("account_binding_required".to_string()),
            message: None,
        };
    };
    let mut account = {
        let accounts = state.accounts.read().await;
        authoritative_managed_account(provider, &accounts).cloned()
    };
    let auth_provider = Some(account_provider_type.as_str().to_string());
    let Some(mut active_account) = account.take() else {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id.to_string()),
            refreshed: false,
            error: Some("account_not_found".to_string()),
            message: None,
        };
    };
    let account_id = active_account.id.clone();
    let refresh_generation_before_lock = (
        active_account.auth_identity_generation,
        active_account.token_refresh_generation,
    );
    if let Err(error) = state
        .refresh_managed_account_if_needed_for_generation(
            active_account.provider_type,
            &active_account.id,
            expected_generation,
        )
        .await
    {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id),
            refreshed: false,
            error: Some(control_managed_refresh_error_code(&error).to_string()),
            message: None,
        };
    }
    let Some(mut _refresh_guard) = state
        .account_refresh_locks
        .try_lock(active_account.provider_type, &active_account.id)
    else {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id),
            refreshed: false,
            error: Some("account_refresh_in_progress".to_string()),
            message: None,
        };
    };
    let latest_account = state.find_account_by_id(&active_account.id).await;
    let Some(latest_account) = latest_account.filter(|account| {
        account.provider_type == account_provider_type
            && account.auth_identity_generation == expected_generation
    }) else {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id),
            refreshed: false,
            error: Some("account_not_found".to_string()),
            message: None,
        };
    };
    active_account = latest_account;
    let native_refresh_attempted = (
        active_account.auth_identity_generation,
        active_account.token_refresh_generation,
    ) != refresh_generation_before_lock;
    if state.credential_persistence_degraded() {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id),
            refreshed: false,
            error: Some("credential_persistence_degraded".to_string()),
            message: None,
        };
    }
    let account_before_refresh = active_account.clone();
    let now = now_ms() as i64;
    let interval_ms = state.oauth_quota_refresh_interval_ms().await;

    if state.credential_persistence_degraded() {
        return ControlRefreshShareUsageItem {
            app: app.as_str().to_string(),
            provider_id: Some(provider_id),
            provider_name,
            auth_provider,
            account_id: Some(account_id),
            refreshed: false,
            error: Some("credential_persistence_degraded".to_string()),
            message: None,
        };
    }
    let http_client = state.http_client().await;
    let timeout_ms = state.oauth_quota_refresh_timeout_ms().await;
    let mut quota_result = refresh_account_quota(
        &http_client,
        &active_account,
        now,
        true,
        interval_ms,
        timeout_ms,
    )
    .await;
    if !native_refresh_attempted
        && quota_result
            .as_ref()
            .is_err_and(|error| error.upstream_status == Some(StatusCode::UNAUTHORIZED.as_u16()))
        && !active_account.needs_relogin
        && provider_native_refresh_available(active_account.provider_type)
        && active_account
            .refresh_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    {
        _refresh_guard.release();
        if let Err(error) = state
            .refresh_managed_account_now_for_generation(
                active_account.provider_type,
                &active_account.id,
                expected_generation,
            )
            .await
        {
            return ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(account_id),
                refreshed: false,
                error: Some(control_managed_refresh_error_code(&error).to_string()),
                message: None,
            };
        }
        let Some(guard) = state
            .account_refresh_locks
            .try_lock(active_account.provider_type, &active_account.id)
        else {
            return ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(account_id),
                refreshed: false,
                error: Some("account_refresh_in_progress".to_string()),
                message: None,
            };
        };
        _refresh_guard = guard;
        let refreshed = state.find_account_by_id(&active_account.id).await;
        let Some(refreshed) = refreshed.filter(|account| {
            account.provider_type == account_provider_type
                && account.auth_identity_generation == expected_generation
        }) else {
            return ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(account_id),
                refreshed: false,
                error: Some("account_credentials_changed".to_string()),
                message: None,
            };
        };
        active_account = refreshed;
        quota_result = refresh_account_quota(
            &http_client,
            &active_account,
            now,
            true,
            interval_ms,
            timeout_ms,
        )
        .await;
    }
    match quota_result {
        Ok(QuotaRefreshResult::Updated { update, message }) => {
            let public_message = redact_account_public_diagnostic(&active_account, &message);
            let (updated, commit_error) =
                match commit_control_quota_update(state, &active_account, update).await {
                    Ok(account) => (Some(account), None),
                    Err(error) => (None, Some(error.to_string())),
                };
            if let Some(ref account) = updated {
                if let Err(error) = state
                    .refresh_account_runtime_metadata_if_changed(&account_before_refresh, account)
                    .await
                {
                    tracing::warn!(
                        account_id = %account.id,
                        %error,
                        "control quota refresh could not persist account runtime metadata change"
                    );
                }
                state.emit_oauth_quota_updated_event(account, true);
            }
            ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(
                    updated
                        .as_ref()
                        .map(|account| account.id.clone())
                        .unwrap_or(account_id),
                ),
                refreshed: updated.is_some(),
                error: commit_error,
                message: updated.map(|_| public_message),
            }
        }
        Ok(QuotaRefreshResult::SkippedCooldown { message, .. }) => {
            let public_error = redact_account_public_diagnostic(&active_account, &message);
            if let Err(error) = state
                .refresh_account_runtime_metadata_if_changed(
                    &account_before_refresh,
                    &active_account,
                )
                .await
            {
                tracing::warn!(
                    account_id = %active_account.id,
                    %error,
                    "control OAuth refresh Share descriptor sync remains pending"
                );
            }
            ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(account_id),
                refreshed: false,
                error: Some(public_error),
                message: None,
            }
        }
        Err(error) => {
            let public_error = redact_account_public_diagnostic(&active_account, &error.message);
            let updated = mark_quota_refresh_error(state, &active_account, &error).await;
            if let Some(updated) = updated {
                if let Err(sync_error) = state
                    .refresh_account_runtime_metadata_if_changed(&account_before_refresh, &updated)
                    .await
                {
                    tracing::warn!(
                        account_id = %active_account.id,
                        error = %sync_error,
                        "control quota refresh failure Share descriptor sync remains pending"
                    );
                }
            }
            ControlRefreshShareUsageItem {
                app: app.as_str().to_string(),
                provider_id: Some(provider_id),
                provider_name,
                auth_provider,
                account_id: Some(account_id),
                refreshed: false,
                error: Some(public_error),
                message: None,
            }
        }
    }
}

pub(crate) async fn mark_quota_refresh_error(
    state: &ServerState,
    expected: &Account,
    error: &QuotaRefreshFailure,
) -> Option<Account> {
    let next_refresh_at = Some(error.next_refresh_at.unwrap_or_else(|| {
        (now_ms() as i64).saturating_add(crate::clients::oauth::quota::QUOTA_FAILURE_COOLDOWN_MS)
    }));
    let mut update = error.partial_update.as_deref().cloned().unwrap_or_default();
    update.quota_next_refresh_at = next_refresh_at;
    update.last_refresh_error = Some(error.message.clone());
    commit_control_quota_update(state, expected, update)
        .await
        .ok()
}

async fn commit_control_quota_update(
    state: &ServerState,
    expected: &Account,
    update: crate::domain::accounts::store::AccountRefreshUpdate,
) -> Result<Account, &'static str> {
    match state
        .commit_account_quota_refresh_update(expected, update)
        .await
    {
        Ok(Ok(account)) => Ok(account),
        Ok(Err(crate::state::AccountQuotaCommitSkip::NotFound)) => Err("account_not_found"),
        Ok(Err(crate::state::AccountQuotaCommitSkip::Stale(current))) => {
            tracing::info!(
                account_id = %current.id,
                provider_type = %current.provider_type.as_str(),
                "discarded control quota response for superseded account credentials"
            );
            Err("account_credentials_changed")
        }
        Err(error) => {
            tracing::warn!(
                account_id = %expected.id,
                provider_type = %expected.provider_type.as_str(),
                %error,
                "control quota response could not be persisted"
            );
            Err("account_update_failed")
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlApplyShareSettingsInput {
    share_id: String,
    patch: ShareSettingsPatch,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ControlPrepareClientSubdomainAdoptionInput {
    takeover_id: String,
    from_subdomain: String,
    to_subdomain: String,
    activate_at_ms: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ControlClientSubdomainAdoptionIdInput {
    takeover_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlClientSubdomainAdoptionResponse {
    ok: bool,
    takeover_id: String,
    from_subdomain: String,
    to_subdomain: String,
    status: crate::domain::settings::config::ClientSubdomainAdoptionStatus,
    activate_at_ms: i64,
    prepared_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    committed_at_ms: Option<i64>,
}

impl From<crate::domain::settings::config::ClientSubdomainAdoption>
    for ControlClientSubdomainAdoptionResponse
{
    fn from(value: crate::domain::settings::config::ClientSubdomainAdoption) -> Self {
        Self {
            ok: true,
            takeover_id: value.takeover_id,
            from_subdomain: value.from_subdomain,
            to_subdomain: value.to_subdomain,
            status: value.status,
            activate_at_ms: value.activate_at_ms,
            prepared_at_ms: value.prepared_at_ms,
            committed_at_ms: value.committed_at_ms,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlAbortClientSubdomainAdoptionResponse {
    ok: bool,
    takeover_id: String,
    aborted: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlApplyShareSettingsResponse {
    ok: bool,
    share: ShareDescriptor,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    quota_conversions: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    value_quota_statuses: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings_receipt: Option<crate::domain::sharing::router_contract::ShareSettingsReceipt>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlRefreshShareUsageInput {
    share_id: String,
    #[serde(default)]
    app: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlRefreshShareUsageItem {
    pub app: String,
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub auth_provider: Option<String>,
    pub account_id: Option<String>,
    pub refreshed: bool,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlRefreshShareUsageResponse {
    ok: bool,
    refreshed: Vec<ControlRefreshShareUsageItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ControlVerifyShareAccountRecoveryInput {
    share_id: String,
    app: String,
    expected_provider_id: String,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlVerifyShareAccountRecoveryResponse {
    ok: bool,
    outcome: String,
    provider_id: String,
    previous_until: Option<i64>,
    current_until: Option<i64>,
    upstream_status: Option<u16>,
    message: String,
    tested_at: i64,
}

impl ControlVerifyShareAccountRecoveryResponse {
    fn simple(outcome: &str, provider_id: &str) -> Self {
        Self {
            ok: outcome == "not_blocked",
            outcome: outcome.to_string(),
            provider_id: provider_id.to_string(),
            previous_until: None,
            current_until: None,
            upstream_status: None,
            message: outcome.replace('_', " "),
            tested_at: now_ms().min(i64::MAX as u128) as i64,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ControlClientLogTailQuery {
    lines: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlClientLogTailResponse {
    ok: bool,
    lines: usize,
    truncated: bool,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct QuotaBreakdownRequest {
    share_id: String,
    email: String,
}
pub(crate) async fn control_legacy_quota_credit(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/legacy_quota_credit", &headers, &body).await?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Input {
        share_id: String,
        email: String,
        actor: String,
        preview_digest: Option<String>,
        reason: Option<String>,
    }
    let req: Input = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .review_legacy_quota_credit(
            &req.share_id,
            &req.email,
            req.actor,
            req.preview_digest,
            req.reason,
        )
        .await
        .map(Json)
        .map_err(ApiError::value_usage_edit)
}
pub(crate) async fn control_value_quota_breakdown(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/value_quota_breakdown", &headers, &body).await?;
    let req: QuotaBreakdownRequest =
        serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    state
        .value_quota_breakdown(&req.share_id, &req.email)
        .await
        .map(Json)
        .map_err(ApiError::value_usage_edit)
}

pub(crate) async fn control_preview_share_capabilities(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    verify_control_request(&state, "/_ctl/preview_share_capabilities", &headers, &body).await?;
    let mut input: Value = serde_json::from_slice(&body).map_err(ApiError::bad_request)?;
    let share_id = input
        .get("shareId")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("shareId is required"))?
        .to_owned();
    input.as_object_mut().unwrap().remove("shareId");
    state
        .preview_share_permissions(&share_id, input)
        .await
        .map(Json)
        .map_err(ApiError::value_quota)
}

#[cfg(test)]
mod control_log_tests {
    use super::*;

    #[test]
    fn control_log_tail_redacts_secrets_and_keeps_latest_lines() {
        let oversized = "x".repeat(CONTROL_LOG_MAX_LINE_BYTES + 20);
        let content = format!("first\nauthorization: Bearer secret\n{oversized}\nlast");
        let (content, lines, truncated) = bounded_control_log_content(&content);
        assert_eq!(lines, 4);
        assert!(truncated);
        assert!(!content.contains("secret"));
        assert!(content.contains("Bearer [REDACTED]"));
        assert!(content.ends_with("last"));
        assert!(content.len() <= CONTROL_LOG_MAX_RESPONSE_BYTES);
    }

    #[test]
    fn control_log_response_limit_includes_json_escaping() {
        let quoted = "\"".repeat(CONTROL_LOG_MAX_LINE_BYTES);
        let content = (0..20)
            .map(|index| format!("{index}:{quoted}"))
            .chain(std::iter::once("latest".to_string()))
            .collect::<Vec<_>>()
            .join("\n");
        let (content, lines, truncated) = bounded_control_log_content(&content);
        let response = fit_control_log_response(ControlClientLogTailResponse {
            ok: true,
            lines,
            truncated,
            content,
        });

        assert!(serde_json::to_vec(&response).unwrap().len() <= CONTROL_LOG_MAX_RESPONSE_BYTES);
        assert!(response.truncated);
        assert!(response.content.ends_with("latest"));
        assert_eq!(response.lines, response.content.lines().count());
    }
}
