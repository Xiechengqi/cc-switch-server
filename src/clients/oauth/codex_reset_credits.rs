use std::time::Duration;

use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use rand::RngCore;
use reqwest::header::{ACCEPT, AUTHORIZATION};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub(crate) const CHATGPT_RESET_CREDITS_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
pub(crate) const CHATGPT_RESET_CREDIT_CONSUME_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume";
const DETAILS_TIMEOUT: Duration = Duration::from_secs(5);
const ACTION_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RESET_CREDIT_RESPONSE_BODY_BYTES: usize = 1024 * 1024;
const MAX_RESET_CREDIT_ERROR_MESSAGE_CHARS: usize = 512;
const CODEX_BACKGROUND_BETA: &str = "codex-1";
const CODEX_BACKGROUND_LANGUAGE: &str = "zh-CN";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResetCreditDetailsError {
    Timeout,
    RequestFailed,
    ResponseTooLarge,
    UpstreamHttp(u16),
    InvalidJson,
    MissingFields,
}

impl ResetCreditDetailsError {
    pub(crate) fn code(&self) -> String {
        match self {
            Self::Timeout => "timeout".to_string(),
            Self::RequestFailed => "request_failed".to_string(),
            Self::ResponseTooLarge => "response_too_large".to_string(),
            Self::UpstreamHttp(status) => format!("upstream_http_{status}"),
            Self::InvalidJson => "invalid_json".to_string(),
            Self::MissingFields => "missing_fields".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedResetCreditDetails {
    pub(crate) explicit_count: Option<i64>,
    pub(crate) credit_list_present: bool,
    pub(crate) credits: Vec<Value>,
    can_derive_count: bool,
    details_complete: bool,
}

impl ParsedResetCreditDetails {
    fn has_signal(&self) -> bool {
        self.explicit_count.is_some() || self.credit_list_present
    }

    fn derived_available_count(&self) -> i64 {
        self.credits
            .iter()
            .filter(|credit| credit_status(credit) == "available")
            .count() as i64
    }
}

pub(crate) async fn fetch_reset_credit_details(
    http: &reqwest::Client,
    access_token: &str,
    workspace_id: Option<&str>,
    request_timeout: Duration,
) -> Result<ParsedResetCreditDetails, ResetCreditDetailsError> {
    fetch_reset_credit_details_from_url(
        http,
        CHATGPT_RESET_CREDITS_URL,
        access_token,
        workspace_id,
        request_timeout,
    )
    .await
}

async fn fetch_reset_credit_details_from_url(
    http: &reqwest::Client,
    url: &str,
    access_token: &str,
    workspace_id: Option<&str>,
    request_timeout: Duration,
) -> Result<ParsedResetCreditDetails, ResetCreditDetailsError> {
    let timeout = request_timeout.min(DETAILS_TIMEOUT);
    let mut response = codex_authenticated_get(http, url, access_token, workspace_id, timeout)
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                ResetCreditDetailsError::Timeout
            } else {
                ResetCreditDetailsError::RequestFailed
            }
        })?;
    if !response.status().is_success() {
        return Err(ResetCreditDetailsError::UpstreamHttp(
            response.status().as_u16(),
        ));
    }
    let body = crate::infra::http::read_response_body_limited(
        &mut response,
        MAX_RESET_CREDIT_RESPONSE_BODY_BYTES,
    )
    .await
    .map_err(reset_credit_details_body_error)?;
    let value =
        serde_json::from_slice::<Value>(&body).map_err(|_| ResetCreditDetailsError::InvalidJson)?;
    let parsed = parse_reset_credit_details(&value)?;
    parsed
        .has_signal()
        .then_some(parsed)
        .ok_or(ResetCreditDetailsError::MissingFields)
}

pub(crate) fn codex_authenticated_get(
    http: &reqwest::Client,
    url: &str,
    access_token: &str,
    workspace_id: Option<&str>,
    request_timeout: Duration,
) -> reqwest::RequestBuilder {
    let mut identity_headers = vec![("user-agent", crate::codex_identity::default_user_agent())];
    crate::codex_identity::finalize_headers(&mut identity_headers);
    let mut request = codex_background_headers(
        http.get(url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(ACCEPT, "application/json"),
    )
    .timeout(request_timeout);
    for (name, value) in identity_headers {
        request = request.header(name, value);
    }
    if let Some(workspace_id) = workspace_id {
        request = request.header("ChatGPT-Account-Id", workspace_id);
    }
    request
}

pub(crate) fn codex_authenticated_post(
    http: &reqwest::Client,
    url: &str,
    access_token: &str,
    workspace_id: Option<&str>,
    body: Value,
    request_timeout: Duration,
) -> reqwest::RequestBuilder {
    let mut identity_headers = vec![("user-agent", crate::codex_identity::default_user_agent())];
    crate::codex_identity::finalize_headers(&mut identity_headers);
    let mut request = codex_background_headers(
        http.post(url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(ACCEPT, "application/json")
            .header("content-type", "application/json"),
    )
    .json(&body)
    .timeout(request_timeout);
    for (name, value) in identity_headers {
        request = request.header(name, value);
    }
    if let Some(workspace_id) = workspace_id {
        request = request.header("ChatGPT-Account-Id", workspace_id);
    }
    request
}

fn codex_background_headers(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request
        .header("OpenAI-Beta", CODEX_BACKGROUND_BETA)
        .header("OAI-Language", CODEX_BACKGROUND_LANGUAGE)
        .header("X-OpenAI-Attach-Auth", "1")
        .header("X-OpenAI-Attach-Integrity-State", "1")
        .header("sec-fetch-site", "none")
        .header("sec-fetch-mode", "no-cors")
        .header("sec-fetch-dest", "empty")
        .header("priority", "u=4, i")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BankedResetActionError {
    Timeout,
    RequestFailed,
    ResponseTooLarge,
    UpstreamHttp(u16, String),
    InvalidJson,
}

impl BankedResetActionError {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Timeout => "upstream request timed out".to_string(),
            Self::RequestFailed => "upstream request failed".to_string(),
            Self::ResponseTooLarge => "upstream response body is too large".to_string(),
            Self::UpstreamHttp(status, body) => format!("upstream returned {status}: {body}"),
            Self::InvalidJson => "upstream returned invalid json".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ConsumeResetCreditResult {
    pub(crate) code: Option<String>,
    pub(crate) credit_id: String,
    pub(crate) redeem_request_id: String,
    pub(crate) windows_reset: Option<i64>,
    pub(crate) available_count: Option<i64>,
    pub(crate) remaining_credits: Vec<Value>,
    /// Evidence that the response itself explicitly named the shared weekly bucket.
    #[serde(default)]
    pub(crate) shared_weekly_confirmed: bool,
    #[serde(default, flatten)]
    pub(crate) evidence: ResetReceiptEvidence,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ResetReceiptEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflicting_scope: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconciliation: Option<Value>,
}

fn rejected_reset_code(code: &str) -> bool {
    matches!(
        code,
        "alreadyRedeemed"
            | "nothingToReset"
            | "noCredit"
            | "already_redeemed"
            | "nothing_to_reset"
            | "no_credit"
    )
}

impl ConsumeResetCreditResult {
    pub(crate) fn status(&self) -> crate::domain::sharing::quota_cycle::ResetCreditStatus {
        use crate::domain::sharing::quota_cycle::ResetCreditStatus::*;
        match self.code.as_deref() {
            _ if self.evidence.conflicting_scope => Unknown,
            Some(code) if rejected_reset_code(code) => Rejected,
            None | Some("reset")
                if self.shared_weekly_confirmed && self.windows_reset != Some(0) =>
            {
                Confirmed
            }
            Some("reset") if self.windows_reset == Some(1) => Confirmed,
            _ => Unknown,
        }
    }

    pub(crate) fn response(
        &self,
        operation_id: &str,
        status: crate::domain::sharing::quota_cycle::ResetCreditStatus,
        replayed: bool,
    ) -> Value {
        serde_json::json!({
            "operationId":operation_id, "operationStatus":status, "replayed":replayed,
            "code":self.code, "creditId":self.credit_id, "redeemRequestId":self.redeem_request_id,
            "windowsReset":self.windows_reset, "availableCount":self.available_count,
            "remainingCredits":self.remaining_credits, "sharedWeeklyConfirmed":self.shared_weekly_confirmed
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutoResetCreditCandidate {
    pub(crate) credit_id: String,
    pub(crate) expires_at_ms: i64,
}

pub(crate) fn generate_redeem_request_id() -> String {
    let mut bytes = [0_u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format_uuid(bytes)
}

pub(crate) fn stable_auto_reset_redeem_request_id(
    share_id: &str,
    runtime_fingerprint: &str,
    workspace_id: &str,
    credit_id: &str,
) -> String {
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:codex-auto-reset:v1\0");
    for value in [share_id, runtime_fingerprint, workspace_id, credit_id] {
        digest.update(value.trim().as_bytes());
        digest.update([0]);
    }
    let digest = digest.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format_uuid(bytes)
}

fn format_uuid(bytes: [u8; 16]) -> String {
    let hex = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

async fn request_upstream_json(
    request: reqwest::RequestBuilder,
    sensitive_values: &[&str],
) -> Result<Value, BankedResetActionError> {
    let mut response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            BankedResetActionError::Timeout
        } else {
            BankedResetActionError::RequestFailed
        }
    })?;
    let status = response.status();
    let body = crate::infra::http::read_response_body_limited(
        &mut response,
        MAX_RESET_CREDIT_RESPONSE_BODY_BYTES,
    )
    .await
    .map_err(banked_reset_action_body_error)?;
    if body.is_empty() {
        return if status.is_success() {
            Ok(Value::Object(Map::new()))
        } else {
            Err(BankedResetActionError::UpstreamHttp(
                status.as_u16(),
                status.canonical_reason().unwrap_or("error").to_string(),
            ))
        };
    }
    let value =
        serde_json::from_slice::<Value>(&body).map_err(|_| BankedResetActionError::InvalidJson)?;
    if status.is_success()
        || (matches!(status.as_u16(), 400 | 409 | 422)
            && value
                .get("code")
                .and_then(Value::as_str)
                .is_some_and(rejected_reset_code))
    {
        Ok(value)
    } else {
        let message = value
            .get("detail")
            .or_else(|| value.get("message"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| String::from_utf8_lossy(&body).trim().to_string());
        let message = sanitize_reset_credit_error_message(&message, sensitive_values);
        Err(BankedResetActionError::UpstreamHttp(
            status.as_u16(),
            if message.is_empty() {
                status.canonical_reason().unwrap_or("error").to_string()
            } else {
                message
            },
        ))
    }
}

fn reset_credit_details_body_error(
    error: crate::infra::http::BoundedResponseBodyError,
) -> ResetCreditDetailsError {
    match error {
        crate::infra::http::BoundedResponseBodyError::Request(error) if error.is_timeout() => {
            ResetCreditDetailsError::Timeout
        }
        crate::infra::http::BoundedResponseBodyError::Request(_) => {
            ResetCreditDetailsError::RequestFailed
        }
        crate::infra::http::BoundedResponseBodyError::TooLarge { .. } => {
            ResetCreditDetailsError::ResponseTooLarge
        }
    }
}

fn banked_reset_action_body_error(
    error: crate::infra::http::BoundedResponseBodyError,
) -> BankedResetActionError {
    match error {
        crate::infra::http::BoundedResponseBodyError::Request(error) if error.is_timeout() => {
            BankedResetActionError::Timeout
        }
        crate::infra::http::BoundedResponseBodyError::Request(_) => {
            BankedResetActionError::RequestFailed
        }
        crate::infra::http::BoundedResponseBodyError::TooLarge { .. } => {
            BankedResetActionError::ResponseTooLarge
        }
    }
}

fn sanitize_reset_credit_error_message(message: &str, sensitive_values: &[&str]) -> String {
    crate::logging::redact_sensitive_text_with_values(message, sensitive_values.iter().copied())
        .chars()
        .take(MAX_RESET_CREDIT_ERROR_MESSAGE_CHARS)
        .collect()
}

pub(crate) async fn consume_reset_credit_with_request_id(
    http: &reqwest::Client,
    access_token: &str,
    workspace_id: Option<&str>,
    credit_id: &str,
    redeem_request_id: &str,
    request_timeout: Duration,
) -> Result<ConsumeResetCreditResult, BankedResetActionError> {
    consume_reset_credit_from_url(
        http,
        CHATGPT_RESET_CREDIT_CONSUME_URL,
        access_token,
        workspace_id,
        credit_id,
        redeem_request_id,
        request_timeout,
    )
    .await
}

async fn consume_reset_credit_from_url(
    http: &reqwest::Client,
    url: &str,
    access_token: &str,
    workspace_id: Option<&str>,
    credit_id: &str,
    redeem_request_id: &str,
    request_timeout: Duration,
) -> Result<ConsumeResetCreditResult, BankedResetActionError> {
    let credit_id = credit_id.trim().to_string();
    let redeem_request_id = redeem_request_id.trim().to_string();
    let mut payload = Map::new();
    payload.insert(
        "redeem_request_id".to_string(),
        Value::String(redeem_request_id.clone()),
    );
    if !credit_id.is_empty() {
        payload.insert("credit_id".to_string(), Value::String(credit_id.clone()));
    }
    let timeout = request_timeout.min(ACTION_TIMEOUT);
    let request = codex_authenticated_post(
        http,
        url,
        access_token,
        workspace_id,
        Value::Object(payload),
        timeout,
    );
    let raw = request_upstream_json(request, &[access_token]).await?;
    let received_at_ms = crate::infra::time::now_ms() as i64;
    Ok(parse_consume_receipt(
        &raw,
        workspace_id,
        credit_id,
        redeem_request_id,
        received_at_ms,
    ))
}

fn parse_consume_receipt(
    raw: &Value,
    workspace_id: Option<&str>,
    credit_id: String,
    redeem_request_id: String,
    received_at_ms: i64,
) -> ConsumeResetCreditResult {
    let explicit_week = confirmed_shared_weekly_receipt(raw);
    let field = |a: &str, b: &str| raw.get(a).or_else(|| raw.get(b));
    let mismatch = |a: &str, b: &str, expected: Option<&str>| {
        field(a, b).is_some_and(|v| v.as_str().is_none() || v.as_str() != expected)
    };
    let effective_time = receipt_effective_time(
        field("effective_at_ms", "effectiveAtMs"),
        field("effective_at", "effectiveAt"),
    );
    let count = field("windows_reset", "windowsReset");
    let windows_reset = count.and_then(nonnegative_integer);
    let conflicting_alias = [
        ("reset_windows", "resetWindows"),
        ("workspace_id", "workspaceId"),
        ("windows_reset", "windowsReset"),
        ("redeem_request_id", "redeemRequestId"),
        ("credit_id", "creditId"),
        ("reset_type", "resetType"),
        ("limit_window_seconds", "limitWindowSeconds"),
        ("effective_at_ms", "effectiveAtMs"),
        ("effective_at", "effectiveAt"),
    ]
    .iter()
    .any(|(a, b)| raw.get(a).zip(raw.get(b)).is_some_and(|(a, b)| a != b));
    let conflicts = conflicting_alias
        || (field("reset_windows", "resetWindows").is_some() && !explicit_week)
        || mismatch("workspace_id", "workspaceId", workspace_id)
        || mismatch(
            "redeem_request_id",
            "redeemRequestId",
            Some(&redeem_request_id),
        )
        || (!credit_id.is_empty() && mismatch("credit_id", "creditId", Some(&credit_id)))
        || mismatch("reset_type", "resetType", Some("codex_rate_limits"))
        || mismatch("scope", "scope", Some("shared"))
        || field("limit_window_seconds", "limitWindowSeconds")
            .is_some_and(|v| v.as_i64() != Some(604_800))
        || (explicit_week && count.is_some() && windows_reset.is_none_or(|n| n <= 0))
        || effective_time.is_err();
    let available_count = raw
        .get("available_count")
        .or_else(|| raw.get("availableCount"))
        .and_then(nonnegative_integer);
    let remaining_credits = raw
        .get("credits")
        .or_else(|| raw.get("remainingCredits"))
        .or_else(|| raw.get("remaining_credits"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    ConsumeResetCreditResult {
        code: raw.get("code").and_then(Value::as_str).map(str::to_string),
        credit_id,
        redeem_request_id,
        windows_reset,
        available_count,
        remaining_credits,
        shared_weekly_confirmed: explicit_week,
        evidence: ResetReceiptEvidence {
            received_at_ms: Some(received_at_ms),
            effective_at_ms: effective_time.ok().flatten(),
            conflicting_scope: conflicts,
            reconciliation: None,
        },
    }
}

fn receipt_effective_time(
    milliseconds: Option<&Value>,
    timestamp: Option<&Value>,
) -> Result<Option<i64>, ()> {
    let exact = milliseconds
        .map(|value| metadata_timestamp_to_millis(value).ok_or(()))
        .transpose()?;
    let Some(raw) = timestamp else {
        return Ok(exact);
    };
    let parsed = timestamp_to_millis(raw).ok_or(())?;
    let Some(exact) = exact else {
        return Ok(Some(parsed));
    };
    if exact != parsed {
        // A seconds-only timestamp may omit the subsecond part of the exact field.
        let number = raw
            .as_i64()
            .or_else(|| raw.as_str()?.trim().parse::<i64>().ok());
        let seconds_only = match number {
            Some(value) => value.unsigned_abs() < 10_000_000_000,
            None => raw.as_str().is_some_and(|s| !s.contains(['.', ','])),
        };
        if !seconds_only || exact.div_euclid(1000) != parsed.div_euclid(1000) {
            return Err(());
        }
    }
    Ok(Some(exact))
}

fn confirmed_shared_weekly_receipt(raw: &Value) -> bool {
    // Do not infer a bucket from array position, a localized name, a numeric
    // windows_reset, or a usage percentage. Unknown receipt schemas reconcile.
    raw.get("reset_windows")
        .or_else(|| raw.get("resetWindows"))
        .and_then(Value::as_array)
        .is_some_and(|windows| {
            windows.iter().any(|window| {
                let seconds = window.get("limit_window_seconds");
                let camel_seconds = window.get("limitWindowSeconds");
                window.get("scope").and_then(Value::as_str) == Some("shared")
                    && seconds.zip(camel_seconds).is_none_or(|(a, b)| a == b)
                    && seconds.or(camel_seconds).and_then(Value::as_i64) == Some(604_800)
                    && window.get("reset").and_then(Value::as_bool) == Some(true)
            })
        })
}

pub(crate) fn select_auto_reset_credit(
    snapshot: &Value,
    workspace_id: &str,
    now_ms: i64,
    lead_minutes: u32,
) -> Option<AutoResetCreditCandidate> {
    if lead_minutes == 0
        || snapshot
            .get("workspaceId")
            .or_else(|| snapshot.get("workspace_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            != Some(workspace_id.trim())
        || snapshot.get("detailsAvailable").and_then(Value::as_bool) != Some(true)
        || snapshot.get("detailsStale").and_then(Value::as_bool) == Some(true)
        || snapshot
            .get("availableCount")
            .or_else(|| snapshot.get("available_count"))
            .and_then(nonnegative_integer)
            .is_some_and(|count| count == 0)
    {
        return None;
    }
    let deadline_ms = now_ms.saturating_add(i64::from(lead_minutes).saturating_mul(60_000));
    snapshot
        .get("credits")
        .and_then(Value::as_array)?
        .iter()
        .filter(|credit| credit_status(credit) == "available")
        .filter(|credit| {
            credit
                .get("resetType")
                .or_else(|| credit.get("reset_type"))
                .and_then(Value::as_str)
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("codex_rate_limits"))
        })
        .filter(|credit| credit.get("idAvailable").and_then(Value::as_bool) == Some(true))
        .filter_map(|credit| {
            let credit_id = credit.get("id")?.as_str()?.trim();
            if credit_id.is_empty() {
                return None;
            }
            let expires_at_ms = credit.get("expiresAt").and_then(timestamp_to_millis)?;
            (expires_at_ms > now_ms && expires_at_ms <= deadline_ms).then(|| {
                AutoResetCreditCandidate {
                    credit_id: credit_id.to_string(),
                    expires_at_ms,
                }
            })
        })
        .min_by(|left, right| {
            left.expires_at_ms
                .cmp(&right.expires_at_ms)
                .then_with(|| left.credit_id.cmp(&right.credit_id))
        })
}

pub(crate) fn parse_usage_available_count(usage: &Value) -> Option<i64> {
    let summary = usage
        .get("rate_limit_reset_credits")
        .or_else(|| usage.get("rateLimitResetCredits"))?;
    parse_reset_credit_details(summary)
        .ok()
        .and_then(|parsed| parsed.explicit_count)
}

pub(crate) fn parse_reset_credit_details(
    value: &Value,
) -> Result<ParsedResetCreditDetails, ResetCreditDetailsError> {
    let envelope =
        locate_reset_credit_envelope(value, 0).ok_or(ResetCreditDetailsError::MissingFields)?;
    let items = envelope.items.map(Vec::as_slice).unwrap_or_default();
    let normalized = items
        .iter()
        .enumerate()
        .map(|(index, value)| normalize_credit(value, index))
        .collect::<Vec<_>>();
    let details_complete = envelope.list_present
        && normalized
            .iter()
            .all(|credit| credit.as_ref().is_some_and(|credit| credit.complete));
    let credits = normalized
        .into_iter()
        .flatten()
        .map(|credit| credit.value)
        .collect::<Vec<_>>();
    let can_derive_count = details_complete
        && credits
            .iter()
            .all(|credit| credit_status(credit) != "unknown");
    Ok(ParsedResetCreditDetails {
        explicit_count: envelope.explicit_count,
        credit_list_present: envelope.list_present,
        credits,
        can_derive_count,
        details_complete,
    })
}

#[derive(Debug)]
struct LocatedEnvelope<'a> {
    explicit_count: Option<i64>,
    list_present: bool,
    items: Option<&'a Vec<Value>>,
}

fn locate_reset_credit_envelope(value: &Value, depth: usize) -> Option<LocatedEnvelope<'_>> {
    if depth > 3 {
        return None;
    }
    if let Some(items) = value.as_array() {
        return Some(LocatedEnvelope {
            explicit_count: None,
            list_present: true,
            items: Some(items),
        });
    }
    let object = value.as_object()?;
    let explicit_count = ["available_count", "availableCount", "available"]
        .into_iter()
        .find_map(|key| object.get(key).and_then(nonnegative_integer));

    for key in ["credits", "remainingCredits", "remaining_credits", "items"] {
        if let Some(items) = object.get(key).and_then(Value::as_array) {
            return Some(LocatedEnvelope {
                explicit_count,
                list_present: true,
                items: Some(items),
            });
        }
    }

    for key in ["rate_limit_reset_credits", "rateLimitResetCredits", "data"] {
        let Some(nested) = object.get(key) else {
            continue;
        };
        if nested.is_null() {
            continue;
        }
        if let Some(mut located) = locate_reset_credit_envelope(nested, depth + 1) {
            if explicit_count.is_some() {
                located.explicit_count = explicit_count;
            }
            return Some(located);
        }
    }

    (explicit_count.is_some()
        || ["credits", "remainingCredits", "remaining_credits", "items"]
            .iter()
            .any(|key| object.contains_key(*key)))
    .then_some(LocatedEnvelope {
        explicit_count,
        list_present: false,
        items: None,
    })
}

fn nonnegative_integer(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().filter(|value| *value >= 0),
        Value::String(value) => value.trim().parse::<i64>().ok().filter(|value| *value >= 0),
        _ => None,
    }
}

struct NormalizedCredit {
    value: Value,
    complete: bool,
}

fn normalize_credit(value: &Value, index: usize) -> Option<NormalizedCredit> {
    let object = value.as_object()?;
    let upstream_id = string_field(object, &["id", "credit_id", "creditId"]);
    let id_available = upstream_id.is_some();
    let id = upstream_id.unwrap_or_else(|| format!("credit-{}", index + 1));
    let raw_reset_type = string_field(object, &["reset_type", "resetType", "type"])
        .map(|value| value.to_ascii_lowercase());
    if raw_reset_type
        .as_deref()
        .is_some_and(|reset_type| !matches!(reset_type, "codex_rate_limits" | "unknown"))
    {
        return None;
    }
    let reset_type = raw_reset_type.as_deref().unwrap_or("unknown");
    let status = match string_field(object, &["status", "state"])
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "available" => "available",
        "redeeming" => "redeeming",
        "redeemed" | "used" | "consumed" | "expired" => "redeemed",
        _ => "unknown",
    };
    let (granted_at, granted_at_valid) =
        normalize_optional_timestamp_field(object, &["granted_at", "grantedAt", "created_at"]);
    let (expires_at, expires_at_valid) = normalize_optional_timestamp_field(
        object,
        &["expires_at", "expiresAt", "expire_at", "expireAt"],
    );
    let title = string_field(object, &["title"]);
    let description = string_field(object, &["description"]);
    Some(NormalizedCredit {
        value: json!({
            "id": id,
            "idAvailable": id_available,
            "resetType": reset_type,
            "status": status,
            "grantedAt": granted_at,
            "expiresAt": expires_at,
            "title": title,
            "description": description,
        }),
        // Unknown statuses cannot safely participate in an available-count
        // derivation, and malformed timestamps must not replace the last
        // complete per-credit deadline snapshot.
        complete: status != "unknown" && granted_at_valid && expires_at_valid,
    })
}

fn value_field<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| object.get(*key))
}

fn string_field(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        object
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn normalize_optional_timestamp_field(
    object: &Map<String, Value>,
    keys: &[&str],
) -> (Option<String>, bool) {
    let Some(value) = value_field(object, keys) else {
        return (None, true);
    };
    if value.is_null() {
        return (None, true);
    }
    let normalized = normalize_timestamp(value);
    let valid = normalized.is_some();
    (normalized, valid)
}

fn normalize_timestamp(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => number.as_i64().and_then(timestamp_number_to_rfc3339),
        Value::String(value) => {
            let value = value.trim();
            if value.is_empty() {
                return None;
            }
            if let Ok(number) = value.parse::<i64>() {
                return timestamp_number_to_rfc3339(number);
            }
            DateTime::parse_from_rfc3339(value).ok().map(|timestamp| {
                timestamp
                    .with_timezone(&Utc)
                    .to_rfc3339_opts(SecondsFormat::Millis, true)
            })
        }
        _ => None,
    }
}

fn timestamp_number_to_rfc3339(value: i64) -> Option<String> {
    let millis = if value.unsigned_abs() < 10_000_000_000 {
        value.checked_mul(1000)?
    } else {
        value
    };
    Utc.timestamp_millis_opt(millis)
        .single()
        .map(|timestamp| timestamp.to_rfc3339_opts(SecondsFormat::Millis, true))
}

pub(crate) fn merge_reset_credit_snapshot(
    usage_available_count: Option<i64>,
    details: Result<ParsedResetCreditDetails, ResetCreditDetailsError>,
    previous: Option<&Value>,
    workspace_id: Option<&str>,
    now_ms: i64,
) -> Value {
    let previous = previous.and_then(|value| previous_details(value, workspace_id));
    let mut details_error = None;
    let mut details_available = false;
    let mut details_stale = false;
    let mut details_source = "unavailable";
    let mut details_fetched_at = None;
    let mut credits = Vec::new();

    let (available_count, count_source) = match details {
        Ok(parsed) => {
            let count = parsed
                .explicit_count
                .map(|count| (Some(count), "details"))
                .or_else(|| {
                    parsed
                        .can_derive_count
                        .then(|| (Some(parsed.derived_available_count()), "details_derived"))
                })
                .unwrap_or_else(|| {
                    usage_available_count
                        .map(|count| (Some(count), "usage"))
                        .unwrap_or((None, "unknown"))
                });
            if parsed.credit_list_present && parsed.details_complete {
                credits = parsed.credits;
                details_available = true;
                details_source = "details";
                details_fetched_at = Some(now_ms);
            } else {
                details_error = Some(
                    if parsed.credit_list_present {
                        "partial_or_unknown_items"
                    } else {
                        "missing_credit_list"
                    }
                    .to_string(),
                );
                if let Some(previous) = previous.as_ref() {
                    credits = previous.credits.clone();
                    details_fetched_at = previous.details_fetched_at;
                    details_stale = previous.had_details;
                    details_source = if previous.had_details {
                        "cache"
                    } else {
                        "unavailable"
                    };
                }
            }
            count
        }
        Err(error) => {
            details_error = Some(error.code());
            if let Some(previous) = previous.as_ref() {
                credits = previous.credits.clone();
                details_fetched_at = previous.details_fetched_at;
                details_stale = previous.had_details;
                details_source = if previous.had_details {
                    "cache"
                } else {
                    "unavailable"
                };
            }
            usage_available_count
                .map(|count| (Some(count), "usage"))
                .unwrap_or((None, "unknown"))
        }
    };

    if available_count == Some(0) && !details_available {
        credits.retain(|credit| credit_status(credit) != "available");
    }

    let count_fetched_at = available_count.map(|_| now_ms);
    let next_expires_at = next_available_expiry(&credits);
    // Reaching this merge means the Codex account supports reset-credit probing.
    // Missing detail fields are represented as unknown, not as a disabled feature.
    let enabled = true;
    let source = if details_available {
        "upstream"
    } else if count_source == "usage" {
        "usage"
    } else if details_stale {
        "cache"
    } else {
        "unknown"
    };
    json!({
        "enabled": enabled,
        "workspaceId": workspace_id,
        "availableCount": available_count,
        "credits": credits,
        "nextExpiresAt": next_expires_at,
        "countSource": count_source,
        "detailsSource": details_source,
        "countFetchedAt": count_fetched_at,
        "detailsFetchedAt": details_fetched_at,
        "detailsAvailable": details_available,
        "detailsStale": details_stale,
        "detailsError": details_error,
        "source": source,
        "queriedAt": now_ms,
    })
}

#[derive(Debug)]
struct PreviousDetails {
    credits: Vec<Value>,
    details_fetched_at: Option<i64>,
    had_details: bool,
}

fn previous_details(value: &Value, workspace_id: Option<&str>) -> Option<PreviousDetails> {
    let previous_workspace = value
        .get("workspaceId")
        .or_else(|| value.get("workspace_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if previous_workspace != workspace_id {
        return None;
    }
    let parsed = parse_reset_credit_details(value).ok()?;
    if !parsed.details_complete {
        return None;
    }
    let details_fetched_at = value
        .get("detailsFetchedAt")
        .or_else(|| value.get("details_fetched_at"))
        .and_then(metadata_timestamp_to_millis);
    let had_details = parsed.credit_list_present
        && (details_fetched_at.is_some()
            || value
                .get("detailsAvailable")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            || value
                .get("detailsStale")
                .and_then(Value::as_bool)
                .unwrap_or(false));
    Some(PreviousDetails {
        credits: parsed.credits,
        details_fetched_at,
        had_details,
    })
}

fn timestamp_to_millis(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => {
            let value = number.as_i64()?;
            if value.unsigned_abs() < 10_000_000_000 {
                value.checked_mul(1000)
            } else {
                Some(value)
            }
        }
        Value::String(value) => {
            if let Ok(number) = value.trim().parse::<i64>() {
                return if number.unsigned_abs() < 10_000_000_000 {
                    number.checked_mul(1000)
                } else {
                    Some(number)
                };
            }
            DateTime::parse_from_rfc3339(value)
                .ok()
                .map(|timestamp| timestamp.timestamp_millis())
        }
        _ => None,
    }
}

fn metadata_timestamp_to_millis(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(value) => value.trim().parse::<i64>().ok().or_else(|| {
            DateTime::parse_from_rfc3339(value)
                .ok()
                .map(|timestamp| timestamp.timestamp_millis())
        }),
        _ => None,
    }
}

fn credit_status(credit: &Value) -> &str {
    credit
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
}

fn next_available_expiry(credits: &[Value]) -> Option<String> {
    credits
        .iter()
        .filter(|credit| credit_status(credit) == "available")
        .filter_map(|credit| {
            let value = credit.get("expiresAt")?;
            let millis = timestamp_to_millis(value)?;
            let text = normalize_timestamp(value)?;
            Some((millis, text))
        })
        .min_by_key(|(millis, _)| *millis)
        .map(|(_, text)| text)
}

pub(crate) fn normalize_imported_snapshot(source: &Value) -> Value {
    let parsed = parse_reset_credit_details(source).unwrap_or(ParsedResetCreditDetails {
        explicit_count: None,
        credit_list_present: false,
        credits: Vec::new(),
        can_derive_count: false,
        details_complete: false,
    });
    let available_count = parsed.explicit_count.or_else(|| {
        parsed
            .can_derive_count
            .then(|| parsed.derived_available_count())
    });
    let fetched_at = source
        .get("detailsFetchedAt")
        .or_else(|| source.get("queriedAt"))
        .and_then(metadata_timestamp_to_millis);
    let workspace_id = source
        .get("workspaceId")
        .or_else(|| source.get("workspace_id"))
        .and_then(Value::as_str);
    let next_expires_at = next_available_expiry(&parsed.credits);
    let details_error = (parsed.credit_list_present && !parsed.can_derive_count)
        .then_some("partial_or_unknown_items");
    json!({
        "enabled": available_count.is_some() || parsed.credit_list_present,
        "workspaceId": workspace_id,
        "availableCount": available_count,
        "credits": parsed.credits,
        "nextExpiresAt": next_expires_at,
        "countSource": if parsed.explicit_count.is_some() { "imported_snapshot" } else if parsed.can_derive_count { "imported_derived" } else { "unknown" },
        "detailsSource": "imported_snapshot",
        "countFetchedAt": fetched_at,
        "detailsFetchedAt": fetched_at,
        "detailsAvailable": false,
        "detailsStale": parsed.credit_list_present,
        "detailsError": details_error,
        "source": "imported_snapshot",
        "queriedAt": fetched_at,
    })
}

pub(crate) fn empty_snapshot(workspace_id: Option<&str>) -> Value {
    json!({
        "enabled": false,
        "workspaceId": workspace_id,
        "availableCount": Value::Null,
        "credits": [],
        "nextExpiresAt": Value::Null,
        "countSource": "unknown",
        "detailsSource": "unavailable",
        "countFetchedAt": Value::Null,
        "detailsFetchedAt": Value::Null,
        "detailsAvailable": false,
        "detailsStale": false,
        "detailsError": Value::Null,
        "source": "unknown",
        "queriedAt": Value::Null,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn serve_one_http_response(
        status: &str,
        body: &str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        serve_one_http_response_with_length(status, body, body.len()).await
    }

    async fn serve_one_http_response_with_length(
        status: &str,
        body: &str,
        content_length: usize,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let status = status.to_string();
        let body = body.to_string();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut chunk = [0_u8; 1024];
            loop {
                let read = socket.read(&mut chunk).await.unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                content_length
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        (format!("http://{address}/reset-credits"), task)
    }

    #[test]
    fn authenticated_requests_pair_identity_and_scope_workspace() {
        let request = codex_authenticated_get(
            &reqwest::Client::new(),
            "https://example.test/wham/usage",
            "secret-token",
            Some("workspace-a"),
            Duration::from_secs(10),
        )
        .build()
        .unwrap();
        let user_agent = request.headers()["user-agent"].to_str().unwrap();
        let originator = request.headers()["originator"].to_str().unwrap();

        assert_eq!(user_agent.split('/').next(), Some(originator));
        assert!(request.headers().contains_key("version"));
        assert_eq!(request.headers()["chatgpt-account-id"], "workspace-a");
        assert_eq!(request.headers()["openai-beta"], CODEX_BACKGROUND_BETA);
        assert_eq!(request.headers()["oai-language"], CODEX_BACKGROUND_LANGUAGE);
        assert_eq!(request.headers()["x-openai-attach-auth"], "1");
        assert_eq!(request.headers()["x-openai-attach-integrity-state"], "1");
        assert_eq!(request.headers()["sec-fetch-site"], "none");
        assert_eq!(request.headers()["sec-fetch-mode"], "no-cors");
        assert_eq!(request.headers()["sec-fetch-dest"], "empty");
        assert_eq!(request.headers()["priority"], "u=4, i");

        let post = codex_authenticated_post(
            &reqwest::Client::new(),
            "https://example.test/wham/rate-limit-reset-credits/consume",
            "secret-token",
            Some("workspace-a"),
            json!({"redeem_request_id": "request-a"}),
            Duration::from_secs(10),
        )
        .build()
        .unwrap();
        assert_eq!(post.headers()["openai-beta"], CODEX_BACKGROUND_BETA);
        assert_eq!(post.headers()["x-openai-attach-auth"], "1");
        assert_eq!(post.headers()["x-openai-attach-integrity-state"], "1");
        assert_eq!(post.headers()["chatgpt-account-id"], "workspace-a");
    }

    #[test]
    fn voucher_receipt_requires_correlated_success_and_compatible_scope() {
        use crate::domain::sharing::quota_cycle::ResetCreditStatus::*;
        let parse = |raw: Value| {
            parse_consume_receipt(&raw, Some("ws"), "credit".into(), "request".into(), 9_123)
        };
        for raw in [
            json!({}),
            json!({"windows_reset":1}),
            json!({"code":"reset"}),
            json!({"code":"reset","windowsReset":1,"resetWindows":[{"scope":"model"}]}),
            json!({"code":"reset","windows_reset":1,"workspaceId":"other"}),
            json!({"code":"reset","windows_reset":1,"redeemRequestId":"other"}),
            json!({"code":"reset","windows_reset":1,"resetType":"short"}),
            json!({"code":"reset","windows_reset":1,"effectiveAtMs":"invalid"}),
            json!({"code":"reset","windows_reset":1,"effectiveAtMs":6123,"effective_at":7}),
            json!({"code":"reset","windows_reset":1,"effectiveAtMs":"invalid","effective_at":6}),
            json!({"code":"reset","windows_reset":1,"effectiveAtMs":6123,"effective_at":"1970-01-01T00:00:06.120Z"}),
            json!({"code":"reset","windows_reset":0,"resetWindows":[{"scope":"shared","limitWindowSeconds":604800,"reset":true}]}),
            json!({"code":"reset","windows_reset":1,"resetWindows":[{"scope":"shared","limit_window_seconds":604800,"limitWindowSeconds":18000,"reset":true}]}),
            json!({"code":"reset","windows_reset":1,"windowsReset":0}),
            json!({"code":"no_credit","workspaceId":"other"}),
        ] {
            assert_eq!(parse(raw).status(), Unknown);
        }
        for time in [
            json!(6),
            json!("1970-01-01T00:00:06Z"),
            json!("1970-01-01T00:00:06.123Z"),
        ] {
            let receipt = parse(
                json!({"code":"reset","windows_reset":1,"effectiveAtMs":6123,"effective_at":time}),
            );
            assert_eq!(receipt.status(), Confirmed);
            assert_eq!(receipt.evidence.effective_at_ms, Some(6123));
        }
        for raw in [
            json!({"code":"reset","windows_reset":1}),
            json!({"resetWindows":[{"scope":"shared","limitWindowSeconds":604800,"reset":true}]}),
        ] {
            let receipt = parse(raw);
            assert_eq!(receipt.status(), Confirmed);
            assert_eq!(receipt.evidence.received_at_ms, Some(9_123));
        }
        assert_eq!(
            parse(json!({"code":"already_redeemed","windows_reset":1})).status(),
            Rejected
        );
        let old: ConsumeResetCreditResult = serde_json::from_value(json!({"code":"reset","windows_reset":1,
            "available_count":0,"credit_id":"","redeem_request_id":"request","remaining_credits":[],"shared_weekly_confirmed":false})).unwrap();
        assert_eq!(old.status(), Confirmed);
        assert!(old.evidence.received_at_ms.is_none());
    }

    #[test]
    fn stable_auto_reset_request_id_is_scoped_and_uuid_v8() {
        let first =
            stable_auto_reset_redeem_request_id("share-a", "runtime-a", "workspace-a", "credit-a");
        assert_eq!(
            first,
            stable_auto_reset_redeem_request_id("share-a", "runtime-a", "workspace-a", "credit-a",)
        );
        assert_ne!(
            first,
            stable_auto_reset_redeem_request_id("share-b", "runtime-a", "workspace-a", "credit-a",)
        );
        assert_eq!(first.len(), 36);
        assert_eq!(&first[14..15], "8");
        assert!(matches!(&first[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn auto_reset_candidate_requires_fresh_exact_workspace_details() {
        let now = 1_700_000_000_000_i64;
        let snapshot = json!({
            "workspaceId": "workspace-a",
            "availableCount": 3,
            "detailsAvailable": true,
            "detailsStale": false,
            "credits": [
                {
                    "id": "later",
                    "idAvailable": true,
                    "resetType": "codex_rate_limits",
                    "status": "available",
                    "expiresAt": now + 50 * 60_000
                },
                {
                    "id": "earlier",
                    "idAvailable": true,
                    "resetType": "codex_rate_limits",
                    "status": "available",
                    "expiresAt": now + 10 * 60_000
                },
                {
                    "id": "wrong-type",
                    "idAvailable": true,
                    "resetType": "other",
                    "status": "available",
                    "expiresAt": now + 5 * 60_000
                }
            ]
        });
        assert_eq!(
            select_auto_reset_credit(&snapshot, "workspace-a", now, 60),
            Some(AutoResetCreditCandidate {
                credit_id: "earlier".to_string(),
                expires_at_ms: now + 10 * 60_000,
            })
        );
        assert!(select_auto_reset_credit(&snapshot, "workspace-b", now, 60).is_none());
        assert!(select_auto_reset_credit(&snapshot, "workspace-a", now, 5).is_none());

        let mut stale = snapshot.clone();
        stale["detailsStale"] = Value::Bool(true);
        assert!(select_auto_reset_credit(&stale, "workspace-a", now, 60).is_none());
        let mut synthetic_id = snapshot;
        synthetic_id["credits"][1]["idAvailable"] = Value::Bool(false);
        assert_eq!(
            select_auto_reset_credit(&synthetic_id, "workspace-a", now, 60)
                .unwrap()
                .credit_id,
            "later"
        );
    }

    #[tokio::test]
    async fn consume_uses_caller_supplied_redeem_request_id() {
        let (url, request) = serve_one_http_response(
            "200 OK",
            r#"{"windows_reset":2,"available_count":0,"credits":[]}"#,
        )
        .await;
        let result = consume_reset_credit_from_url(
            &reqwest::Client::new(),
            &url,
            "secret-token",
            Some("workspace-a"),
            "credit-a",
            "12345678-1234-8123-8123-123456789abc",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        let request = request.await.unwrap();
        assert_eq!(
            result.redeem_request_id,
            "12345678-1234-8123-8123-123456789abc"
        );
        assert!(request.contains("12345678-1234-8123-8123-123456789abc"));
        assert!(request.contains("credit-a"));
    }

    #[tokio::test]
    async fn consume_without_credit_id_lets_upstream_select() {
        let (url, request) = serve_one_http_response(
            "200 OK",
            r#"{"code":"reset","windows_reset":1,"available_count":0}"#,
        )
        .await;
        let result = consume_reset_credit_from_url(
            &reqwest::Client::new(),
            &url,
            "secret-token",
            Some("workspace-a"),
            "  ",
            "12345678-1234-8123-8123-123456789abc",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        let request = request.await.unwrap();

        assert!(result.credit_id.is_empty());
        assert_eq!(result.code.as_deref(), Some("reset"));
        assert!(request.contains("12345678-1234-8123-8123-123456789abc"));
        assert!(!request.contains("credit_id"));
    }

    #[tokio::test]
    async fn details_fetch_uses_scoped_identity_headers_and_parses_success() {
        let (url, request_task) = serve_one_http_response(
            "200 OK",
            r#"{"available_count":1,"credits":[{"id":"credit-1","reset_type":"codex_rate_limits","status":"available","granted_at":"2026-07-01T00:00:00Z","expires_at":"2026-08-01T00:00:00Z"}]}"#,
        )
        .await;
        let details = fetch_reset_credit_details_from_url(
            &reqwest::Client::new(),
            &url,
            "test-token",
            Some("workspace-a"),
            Duration::from_secs(1),
        )
        .await
        .unwrap();
        let request = request_task.await.unwrap().to_ascii_lowercase();

        assert_eq!(details.explicit_count, Some(1));
        assert_eq!(details.credits.len(), 1);
        assert!(request.starts_with("get /reset-credits http/1.1\r\n"));
        assert!(request.contains("authorization: bearer test-token\r\n"));
        assert!(request.contains("chatgpt-account-id: workspace-a\r\n"));
        assert!(request.contains("originator: "));
        assert!(request.contains("version: "));
    }

    #[tokio::test]
    async fn details_fetch_reduces_upstream_errors_to_stable_codes() {
        let (url, request_task) = serve_one_http_response(
            "404 Not Found",
            r#"{"detail":"secret reflected body must not escape"}"#,
        )
        .await;
        let error = fetch_reset_credit_details_from_url(
            &reqwest::Client::new(),
            &url,
            "test-token",
            Some("workspace-a"),
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        let _ = request_task.await.unwrap();

        assert_eq!(error, ResetCreditDetailsError::UpstreamHttp(404));
        assert_eq!(error.code(), "upstream_http_404");
        assert!(!error.code().contains("secret"));
    }

    #[tokio::test]
    async fn reset_credit_response_body_limits_are_enforced() {
        let (details_url, details_task) = serve_one_http_response_with_length(
            "200 OK",
            "",
            MAX_RESET_CREDIT_RESPONSE_BODY_BYTES + 1,
        )
        .await;
        let details_error = fetch_reset_credit_details_from_url(
            &reqwest::Client::new(),
            &details_url,
            "test-token",
            Some("workspace-a"),
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        let _ = details_task.await.unwrap();

        let (action_url, action_task) = serve_one_http_response_with_length(
            "200 OK",
            "",
            MAX_RESET_CREDIT_RESPONSE_BODY_BYTES + 1,
        )
        .await;
        let action_error = request_upstream_json(
            codex_authenticated_post(
                &reqwest::Client::new(),
                &action_url,
                "test-token",
                Some("workspace-a"),
                json!({}),
                Duration::from_secs(1),
            ),
            &["test-token"],
        )
        .await
        .unwrap_err();
        let _ = action_task.await.unwrap();

        assert_eq!(details_error, ResetCreditDetailsError::ResponseTooLarge);
        assert_eq!(action_error, BankedResetActionError::ResponseTooLarge);
    }

    #[test]
    fn reset_credit_upstream_errors_are_redacted_and_bounded() {
        let message = format!("upstream echoed secret-token {}", "x".repeat(1_024));
        let sanitized = sanitize_reset_credit_error_message(&message, &["secret-token"]);

        assert!(!sanitized.contains("secret-token"));
        assert!(sanitized.contains("[REDACTED]"));
        assert_eq!(
            sanitized.chars().count(),
            MAX_RESET_CREDIT_ERROR_MESSAGE_CHARS
        );
    }

    #[test]
    fn parses_official_and_compatibility_shapes_without_losing_explicit_count() {
        let official = parse_reset_credit_details(&json!({
            "available_count": 5,
            "credits": [
                {
                    "id": "credit-1",
                    "reset_type": "codex_rate_limits",
                    "status": "available",
                    "granted_at": "2026-07-01T00:00:00Z",
                    "expires_at": "2026-08-01T00:00:00Z",
                    "title": "Full reset",
                    "description": "Ready"
                },
                {
                    "id": "credit-2",
                    "reset_type": "codex_rate_limits",
                    "status": "redeemed",
                    "granted_at": 1_783_209_600,
                    "expires_at": 1_785_888_000_000_i64
                }
            ]
        }))
        .unwrap();
        assert_eq!(official.explicit_count, Some(5));
        assert!(official.credit_list_present);
        assert_eq!(official.credits.len(), 2);
        assert_eq!(official.credits[0]["status"], "available");
        assert_eq!(official.credits[0]["grantedAt"], "2026-07-01T00:00:00.000Z");

        let compatibility = parse_reset_credit_details(&json!({
            "data": {
                "availableCount": "2",
                "items": [{
                    "creditId": "credit-camel",
                    "resetType": "codex_rate_limits",
                    "status": "redeeming",
                    "grantedAt": "1783209600",
                    "expiresAt": "1785888000000"
                }]
            }
        }))
        .unwrap();
        assert_eq!(compatibility.explicit_count, Some(2));
        assert_eq!(compatibility.credits[0]["status"], "redeeming");

        let array = parse_reset_credit_details(&json!([{
            "id": "array-credit",
            "status": "available"
        }]))
        .unwrap();
        assert!(array.credit_list_present);
        assert_eq!(array.explicit_count, None);

        let legacy = parse_reset_credit_details(&json!({
            "remaining_credits": [{"id": "legacy-credit", "status": "available"}]
        }))
        .unwrap();
        assert!(legacy.credit_list_present);
        assert_eq!(legacy.derived_available_count(), 1);
    }

    #[test]
    fn count_parser_preserves_zero_unknown_and_rejects_invalid_values() {
        assert_eq!(
            parse_usage_available_count(&json!({
                "rate_limit_reset_credits": {"available_count": 0}
            })),
            Some(0)
        );
        assert_eq!(parse_usage_available_count(&json!({})), None);
        for value in [json!(-1), json!(1.5), json!("-1"), json!("1.5")] {
            assert_eq!(
                parse_usage_available_count(&json!({
                    "rate_limit_reset_credits": {"available_count": value}
                })),
                None
            );
        }
        let empty = parse_reset_credit_details(&json!({"credits": []})).unwrap();
        assert_eq!(empty.derived_available_count(), 0);
        assert!(empty.credit_list_present);
        assert!(parse_reset_credit_details(&json!({})).is_err());

        let mixed_types = parse_reset_credit_details(&json!({
            "credits": [
                {"id": "codex", "reset_type": "codex_rate_limits", "status": "available"},
                {"id": "other", "reset_type": "another_product", "status": "available"},
                {"id": "legacy", "status": "unknown_new_status"}
            ]
        }))
        .unwrap();
        assert_eq!(mixed_types.credits.len(), 2);
        assert_eq!(mixed_types.derived_available_count(), 1);
        assert!(!mixed_types.can_derive_count);
        assert_eq!(mixed_types.credits[1]["resetType"], "unknown");
        assert_eq!(mixed_types.credits[1]["status"], "unknown");
    }

    #[test]
    fn malformed_or_unknown_items_do_not_turn_schema_drift_into_zero() {
        for payload in [
            json!({"credits": [null]}),
            json!({"credits": [{"id": "new", "status": "new_status"}]}),
        ] {
            let parsed = parse_reset_credit_details(&payload).unwrap();
            assert!(!parsed.can_derive_count);

            let fallback = merge_reset_credit_snapshot(
                Some(7),
                Ok(parsed.clone()),
                None,
                Some("workspace-a"),
                1_000,
            );
            assert_eq!(fallback["availableCount"], 7);
            assert_eq!(fallback["countSource"], "usage");
            assert_eq!(fallback["detailsAvailable"], false);
            assert_eq!(fallback["detailsStale"], false);
            assert!(fallback["credits"].as_array().unwrap().is_empty());
            assert_eq!(fallback["detailsError"], "partial_or_unknown_items");

            let unknown =
                merge_reset_credit_snapshot(None, Ok(parsed), None, Some("workspace-a"), 2_000);
            assert!(unknown["availableCount"].is_null());
            assert_eq!(unknown["countSource"], "unknown");
        }
    }

    #[test]
    fn merge_uses_documented_count_precedence_and_keeps_truncated_details() {
        let details = parse_reset_credit_details(&json!({
            "available_count": 5,
            "credits": [
                {"id": "one", "status": "available", "expires_at": "2026-08-02T00:00:00Z"},
                {"id": "two", "status": "available", "expires_at": "2026-08-01T00:00:00Z"}
            ]
        }))
        .unwrap();
        let merged =
            merge_reset_credit_snapshot(Some(9), Ok(details), None, Some("workspace-a"), 1000);
        assert_eq!(merged["availableCount"], 5);
        assert_eq!(merged["countSource"], "details");
        assert_eq!(merged["credits"].as_array().unwrap().len(), 2);
        assert_eq!(merged["nextExpiresAt"], "2026-08-01T00:00:00.000Z");

        let derived = merge_reset_credit_snapshot(
            Some(9),
            Ok(parse_reset_credit_details(&json!({"credits": []})).unwrap()),
            None,
            Some("workspace-a"),
            2000,
        );
        assert_eq!(derived["availableCount"], 0);
        assert_eq!(derived["countSource"], "details_derived");

        let unknown = merge_reset_credit_snapshot(
            None,
            Err(ResetCreditDetailsError::MissingFields),
            None,
            Some("workspace-a"),
            3000,
        );
        assert!(unknown["availableCount"].is_null());
        assert_eq!(unknown["countSource"], "unknown");
        assert_eq!(unknown["enabled"], true);
    }

    #[test]
    fn detail_failure_keeps_only_same_workspace_cache_and_zero_clears_available_rows() {
        let previous = merge_reset_credit_snapshot(
            Some(2),
            Ok(parse_reset_credit_details(&json!({
                "available_count": 2,
                "credits": [
                    {"id": "available", "status": "available", "expires_at": "2026-08-01T00:00:00Z"},
                    {"id": "redeemed", "status": "redeemed", "expires_at": "2026-07-01T00:00:00Z"}
                ]
            }))
            .unwrap()),
            None,
            Some("workspace-a"),
            1000,
        );

        let stale = merge_reset_credit_snapshot(
            Some(2),
            Err(ResetCreditDetailsError::UpstreamHttp(404)),
            Some(&previous),
            Some("workspace-a"),
            2000,
        );
        assert_eq!(stale["availableCount"], 2);
        assert_eq!(stale["detailsStale"], true);
        assert_eq!(stale["detailsAvailable"], false);
        assert_eq!(stale["detailsError"], "upstream_http_404");
        assert_eq!(stale["detailsFetchedAt"], 1000);
        assert_eq!(stale["credits"].as_array().unwrap().len(), 2);

        let cleared = merge_reset_credit_snapshot(
            Some(0),
            Err(ResetCreditDetailsError::Timeout),
            Some(&previous),
            Some("workspace-a"),
            3000,
        );
        assert_eq!(cleared["availableCount"], 0);
        assert_eq!(cleared["credits"].as_array().unwrap().len(), 1);
        assert_eq!(cleared["credits"][0]["status"], "redeemed");

        let other_workspace = merge_reset_credit_snapshot(
            Some(1),
            Err(ResetCreditDetailsError::Timeout),
            Some(&previous),
            Some("workspace-b"),
            4000,
        );
        assert!(other_workspace["credits"].as_array().unwrap().is_empty());
        assert_eq!(other_workspace["detailsStale"], false);
    }

    #[test]
    fn incomplete_details_preserve_last_complete_deadlines_as_stale() {
        let previous = merge_reset_credit_snapshot(
            Some(1),
            Ok(parse_reset_credit_details(&json!({
                "available_count": 1,
                "credits": [{
                    "id": "last-good",
                    "status": "available",
                    "granted_at": "2026-07-01T00:00:00Z",
                    "expires_at": "2026-08-01T00:00:00Z"
                }]
            }))
            .unwrap()),
            None,
            Some("workspace-a"),
            1_000,
        );

        for partial in [
            json!({"credits": [null]}),
            json!({"credits": [{"id": "unknown", "status": "new_status"}]}),
            json!({"credits": [{
                "id": "bad-time",
                "status": "available",
                "expires_at": "not-a-timestamp"
            }]}),
        ] {
            let merged = merge_reset_credit_snapshot(
                Some(1),
                Ok(parse_reset_credit_details(&partial).unwrap()),
                Some(&previous),
                Some("workspace-a"),
                2_000,
            );
            assert_eq!(merged["availableCount"], 1);
            assert_eq!(merged["countSource"], "usage");
            assert_eq!(merged["detailsAvailable"], false);
            assert_eq!(merged["detailsStale"], true);
            assert_eq!(merged["detailsSource"], "cache");
            assert_eq!(merged["detailsFetchedAt"], 1_000);
            assert_eq!(merged["credits"][0]["id"], "last-good");
            assert_eq!(
                merged["credits"][0]["expiresAt"],
                "2026-08-01T00:00:00.000Z"
            );
            assert_eq!(merged["detailsError"], "partial_or_unknown_items");
        }
    }

    #[test]
    fn snapshot_reads_do_not_forge_new_fetch_timestamps() {
        let imported = normalize_imported_snapshot(&json!({
            "availableCount": 1,
            "queriedAt": 1234,
            "credits": [{"id": "credit", "status": "available"}]
        }));
        assert_eq!(imported["countFetchedAt"], 1234);
        assert_eq!(imported["detailsFetchedAt"], 1234);
        assert_eq!(imported["queriedAt"], 1234);
    }
}
