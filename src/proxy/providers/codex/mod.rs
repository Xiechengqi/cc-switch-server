use std::time::Duration;

pub(in crate::proxy) mod control;

use axum::http::{HeaderMap, StatusCode};
use rand::RngCore;
use serde_json::Value;

use crate::domain::providers::model::ProviderType;
use crate::state::ServerState;

use super::super::openai_capacity_shed::openai_payload_values;
use super::super::provider_ops::ProviderExecution;
use super::super::response_semantics::{SemanticFailure, RETRY_HINT_ENVELOPES};
use super::super::{bounded_upstream_rate_limit_until, ProxyError};

pub(crate) const MAX_CAPACITY_RETRIES: u32 = 2;

const CAPACITY_RETRY_FIRST_MIN_DELAY_MS: u64 = 500;
const CAPACITY_RETRY_FIRST_MAX_DELAY_MS: u64 = 1_000;
const CAPACITY_RETRY_NEXT_MIN_DELAY_MS: u64 = 1_000;
const CAPACITY_RETRY_NEXT_MAX_DELAY_MS: u64 = 2_000;
const DEFAULT_ACCOUNT_RATE_LIMIT_COOLDOWN_MS: i64 = 60_000;
const DEFAULT_SHARE_MODEL_COOLDOWN_MS: i64 = 5 * 60_000;

#[derive(Clone, Copy)]
enum LimitScope {
    UsageWindow,
    ExhaustedWindow,
    Turn,
    ModelCapacity,
    Billing,
    Unspecified { capacity_message: bool },
}

/// One observation supplies both the account write and the client-visible wait.
pub(in crate::proxy) struct RateLimit {
    observed_at_ms: i64,
    until_ms: i64,
    source: &'static str,
    scope: LimitScope,
}

impl RateLimit {
    pub(in crate::proxy) fn from_body(headers: &HeaderMap, body: &[u8], now: i64) -> Self {
        let values = openai_payload_values(body);
        let reset = values.iter().find_map(|v| window_reset_from_value(v, now));
        let retry = values
            .iter()
            .find_map(super::super::response_semantics::retry_after_ms_from_value);
        let codes = values.iter().flat_map(error_objects).flat_map(|error| {
            ["code", "type"]
                .into_iter()
                .filter_map(|key| error.get(key).and_then(Value::as_str))
        });
        Self::new(headers, now, reset, retry, codes, || {
            model_capacity_error(&String::from_utf8_lossy(body))
        })
    }

    pub(in crate::proxy) fn from_failure(headers: &HeaderMap, failure: &SemanticFailure) -> Self {
        let now = crate::infra::time::now_ms().min(i64::MAX as u128) as i64;
        Self::new(
            headers,
            now,
            failure.account_reset_at_ms,
            failure.retry_after_ms,
            std::iter::once(failure.code.as_str()),
            || model_capacity_error(&failure.message),
        )
    }

    fn new<'a>(
        headers: &HeaderMap,
        now: i64,
        reset: Option<i64>,
        retry: Option<u64>,
        codes: impl Iterator<Item = &'a str>,
        capacity_message: impl FnOnce() -> bool,
    ) -> Self {
        let exhausted = exhausted_window_reset_at_ms(headers, now);
        let (until, source) = reset
            .map(|at| (at, "upstream_reset"))
            .or_else(|| exhausted.map(|at| (at, "exhausted_window")))
            .or_else(|| {
                super::super::response_semantics::retry_after_ms_from_headers(headers)
                    .or(retry)
                    .map(|ms| {
                        (
                            now.saturating_add(i64::try_from(ms).unwrap_or(i64::MAX)),
                            "upstream_retry_after",
                        )
                    })
            })
            .unwrap_or((
                now.saturating_add(DEFAULT_ACCOUNT_RATE_LIMIT_COOLDOWN_MS),
                "local_default",
            ));
        let mut usage = false;
        let mut turn = false;
        let mut capacity = false;
        let mut billing = false;
        for code in codes.filter_map(limit_code) {
            match code {
                "usage_limit_reached" => usage = true,
                "turn_rate_limit_exceeded" => turn = true,
                "model_at_capacity" | "model_is_at_capacity" => capacity = true,
                _ => billing = true,
            }
        }
        let scope = if usage {
            LimitScope::UsageWindow
        } else if exhausted.is_some() {
            LimitScope::ExhaustedWindow
        } else if capacity {
            LimitScope::ModelCapacity
        } else if turn {
            LimitScope::Turn
        } else if billing {
            LimitScope::Billing
        } else {
            LimitScope::Unspecified {
                capacity_message: capacity_message(),
            }
        };
        Self {
            observed_at_ms: now,
            until_ms: bounded_upstream_rate_limit_until(now, until),
            source,
            scope,
        }
    }

    pub(in crate::proxy) fn account_window(&self) -> bool {
        matches!(
            self.scope,
            LimitScope::UsageWindow | LimitScope::ExhaustedWindow
        )
    }

    pub(in crate::proxy) fn install_account_retry_after(&self, headers: &mut HeaderMap) {
        if self.account_window() {
            headers.insert(
                axum::http::header::RETRY_AFTER,
                self.retry_after_seconds().into(),
            );
        }
    }

    pub(in crate::proxy) fn retry_after_seconds(&self) -> u64 {
        (self.until_ms.saturating_sub(self.observed_at_ms) as u64)
            .div_ceil(1_000)
            .max(1)
    }

    pub(in crate::proxy) fn account_error(&self, message: &str) -> ProxyError {
        let message = if matches!(self.scope, LimitScope::UsageWindow) {
            format!(
                "{}usage_limit_reached: {message}",
                ProxyError::CODEX_LIMIT_PREFIX
            )
        } else {
            message.to_owned()
        };
        ProxyError::rate_limited(message, self.retry_after_seconds())
    }

    pub(in crate::proxy) async fn record(
        &mut self,
        state: &ServerState,
        execution: &ProviderExecution,
        share_id: Option<&str>,
        model: Option<&str>,
    ) {
        match self.scope {
            LimitScope::ModelCapacity | LimitScope::Turn => {
                let model_capacity = matches!(self.scope, LimitScope::ModelCapacity);
                if model_capacity {
                    if let (Some(share), Some(model)) = (share_id, model) {
                        state.mark_share_model_cooldown(
                            share,
                            &execution.plan.runtime_fingerprint,
                            model,
                            self.until_ms,
                            "model_capacity",
                            self.observed_at_ms,
                        );
                    }
                }
                crate::metrics::record_codex_rate_limit_scope(
                    if model_capacity {
                        "share_model"
                    } else {
                        "turn"
                    },
                    "transient_capacity",
                    self.source,
                    "other",
                );
                return;
            }
            LimitScope::Billing => return,
            _ => {}
        }
        let model_family = if model.is_some_and(|model| {
            model
                .trim()
                .to_ascii_lowercase()
                .replace('_', "-")
                .starts_with("gpt-6-astra")
        }) {
            "gpt_6_astra"
        } else {
            "other"
        };
        if let LimitScope::Unspecified { capacity_message } = self.scope {
            if let (Some(share), Some(model)) = (
                share_id.map(str::trim).filter(|s| !s.is_empty()),
                model.map(str::trim).filter(|s| !s.is_empty()),
            ) {
                let reason = if capacity_message {
                    "model_capacity"
                } else {
                    "rate_limited_model"
                };
                state.mark_share_model_cooldown(
                    share,
                    &execution.plan.runtime_fingerprint,
                    model,
                    self.observed_at_ms
                        .saturating_add(DEFAULT_SHARE_MODEL_COOLDOWN_MS),
                    reason,
                    self.observed_at_ms,
                );
                crate::metrics::record_codex_rate_limit_scope(
                    "share_model",
                    reason,
                    "no_account_quota_evidence",
                    model_family,
                );
                return;
            }
        }
        let Some((provider_type, account_id, generation)) =
            execution.managed_account_identity_target()
        else {
            return;
        };
        let (reason, evidence) = match self.scope {
            LimitScope::UsageWindow => ("usage_limit", "usage_limit_reached"),
            LimitScope::ExhaustedWindow => ("rate_limit", "exhausted_window"),
            _ => ("rate_limit", "transient_or_retry_after"),
        };
        crate::metrics::record_codex_rate_limit_scope("account", reason, evidence, model_family);
        let until = self.until_ms;
        let account = state
            .mark_account_rate_limited_until_if_current(
                account_id,
                provider_type,
                generation,
                until,
                Some(format!(
                    "upstream returned 429; account is rate limited until {until}"
                )),
            )
            .await;
        if let Some(later) = account
            .and_then(|a| a.rate_limited_until)
            .filter(|at| *at > until)
        {
            self.until_ms = bounded_upstream_rate_limit_until(self.observed_at_ms, later);
            self.source = "account_cooldown";
        }
    }
}

pub(in crate::proxy) fn transient_capacity_code(code: &str) -> Option<&'static str> {
    [
        "turn_rate_limit_exceeded",
        "model_at_capacity",
        "model_is_at_capacity",
    ]
    .into_iter()
    .find(|known| code.trim().eq_ignore_ascii_case(known))
}

pub(in crate::proxy) fn limit_code(code: &str) -> Option<&'static str> {
    transient_capacity_code(code)
        .or_else(|| billing_code(code))
        .or_else(|| {
            code.trim()
                .eq_ignore_ascii_case("usage_limit_reached")
                .then_some("usage_limit_reached")
        })
}

pub(in crate::proxy) fn billing_code(code: &str) -> Option<&'static str> {
    ["insufficient_quota", "credit_balance_exhausted"]
        .into_iter()
        .find(|known| code.trim().eq_ignore_ascii_case(known))
}

pub(crate) fn semantic_rate_limit_error(
    failure: &SemanticFailure,
    limit: &RateLimit,
) -> ProxyError {
    if let Some(code) = billing_code(&failure.code) {
        return ProxyError::codex_billing_exhausted(code, &failure.message);
    }
    let message = if failure.message.trim().is_empty() {
        "OpenAI Codex upstream is rate limited".to_string()
    } else {
        failure.message.trim().to_string()
    };
    let message = match limit_code(&failure.code) {
        Some(code) => format!("{}{code}: {message}", ProxyError::CODEX_LIMIT_PREFIX),
        None => message,
    };
    ProxyError::rate_limited(message, limit.retry_after_seconds())
}

pub(in crate::proxy) fn websocket_limit_hint(payload: &[u8], limit: &RateLimit) -> Option<String> {
    if matches!(limit.scope, LimitScope::Billing) {
        return None;
    }
    let mut value: Value = serde_json::from_slice(payload).ok()?;
    let envelope = [
        "/response/error",
        "/response/status_details/error",
        "/error",
        "/status_details/error",
        "/body/error",
    ]
    .into_iter()
    .find(|path| {
        value
            .pointer(path)
            .is_some_and(|error| error.as_object().is_some_and(|fields| !fields.is_empty()))
    })
    .or_else(|| (value["type"] == "error" && value["code"].is_string()).then_some(""))?;
    let seconds = limit.retry_after_seconds();
    let error = value.pointer_mut(envelope)?.as_object_mut()?;
    if limit.account_window() {
        error.insert("retry_after".into(), Value::from(seconds));
        error.insert("retry_after_source".into(), Value::from(limit.source));
        for path in RETRY_HINT_ENVELOPES {
            let Some(reported) = value.pointer_mut(path).and_then(Value::as_object_mut) else {
                continue;
            };
            for (field, delay) in [
                ("retry_after", seconds),
                ("retry_after_ms", seconds * 1_000),
            ] {
                if let Some(hint) = reported.get_mut(field) {
                    *hint = Value::from(delay);
                }
            }
            if let Some(headers) = reported.get_mut("headers").and_then(Value::as_object_mut) {
                for (name, hint) in headers {
                    if name.eq_ignore_ascii_case("retry-after") {
                        *hint = Value::from(seconds.to_string());
                    } else if name.eq_ignore_ascii_case("retry-after-ms") {
                        *hint = Value::from((seconds * 1_000).to_string());
                    }
                }
            }
        }
    } else {
        error
            .entry("retry_after")
            .or_insert_with(|| Value::from(seconds));
        error
            .entry("retry_after_source")
            .or_insert_with(|| Value::from(limit.source));
    }
    serde_json::to_string(&value).ok()
}

pub(crate) fn capacity_shed_proxy_error(failure: &SemanticFailure) -> ProxyError {
    ProxyError::upstream_capacity_shed(
        (failure.retry_after_ms.unwrap_or(1000).saturating_add(999) / 1000).max(1),
    )
}

pub(crate) fn capacity_retry_delay_with_hint(
    remaining_ms: u128,
    attempted: u32,
    hint_ms: Option<u64>,
) -> Option<Duration> {
    let hint_ms = hint_ms.unwrap_or(0);
    if u128::from(hint_ms) >= remaining_ms {
        return None;
    }
    Some(capacity_retry_delay(remaining_ms, attempted).max(Duration::from_millis(hint_ms)))
}

pub(crate) fn capacity_retry_allowed(
    attempted: u32,
    retry_allowed: bool,
    remaining_ms: u128,
) -> bool {
    attempted < MAX_CAPACITY_RETRIES
        && retry_allowed
        && remaining_ms >= capacity_retry_delay_bounds(attempted).0 as u128
}

pub(crate) fn capacity_retry_delay_bounds(attempted: u32) -> (u64, u64) {
    if attempted == 0 {
        (
            CAPACITY_RETRY_FIRST_MIN_DELAY_MS,
            CAPACITY_RETRY_FIRST_MAX_DELAY_MS,
        )
    } else {
        (
            CAPACITY_RETRY_NEXT_MIN_DELAY_MS,
            CAPACITY_RETRY_NEXT_MAX_DELAY_MS,
        )
    }
}

pub(crate) fn capacity_retry_delay(remaining_ms: u128, attempted: u32) -> Duration {
    let (min_delay_ms, max_delay_ms) = capacity_retry_delay_bounds(attempted);
    if remaining_ms < min_delay_ms as u128 {
        return Duration::from_millis(remaining_ms as u64);
    }
    let max_delay = max_delay_ms.min(remaining_ms as u64);
    let delay_ms = if max_delay <= min_delay_ms {
        max_delay
    } else {
        let span = max_delay - min_delay_ms;
        min_delay_ms + (rand::rngs::OsRng.next_u64() % (span + 1))
    };
    Duration::from_millis(delay_ms)
}

pub(crate) fn rate_limit_until(
    status: StatusCode,
    headers: &HeaderMap,
    body: &[u8],
    now_ms: i64,
) -> Option<i64> {
    if status != StatusCode::TOO_MANY_REQUESTS {
        return None;
    }
    Some(RateLimit::from_body(headers, body, now_ms).until_ms)
}

/// Compares the exact model sent upstream with the bounded model reported by
/// the response. A dated snapshot of the same base model is not treated as a
/// silent substitution. Missing values stay unknown rather than being guessed.
pub(crate) fn reported_model_mismatch(sent: Option<&str>, reported: &str) -> Option<bool> {
    let sent = sent.map(str::trim).filter(|value| !value.is_empty())?;
    let reported = reported.trim();
    if reported.is_empty() {
        return None;
    }
    let sent = sent.to_ascii_lowercase();
    let reported = reported.to_ascii_lowercase();
    Some(
        sent != reported
            && !codex_dated_model_alias(&sent, &reported)
            && !codex_dated_model_alias(&reported, &sent),
    )
}

fn codex_dated_model_alias(base: &str, dated: &str) -> bool {
    let Some(suffix) = dated
        .strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('-'))
    else {
        return false;
    };
    let bytes = suffix.as_bytes();
    (bytes.len() == 8 && bytes.iter().all(u8::is_ascii_digit))
        || (bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes[..4]
                .iter()
                .chain(&bytes[5..7])
                .chain(&bytes[8..])
                .all(u8::is_ascii_digit))
}

fn error_objects(value: &Value) -> impl Iterator<Item = &Value> {
    [
        "/error",
        "/body/error",
        "/response/error",
        "/response/status_details/error",
        "/status_details/error",
        "",
    ]
    .into_iter()
    .filter_map(|path| value.pointer(path))
}

fn model_capacity_error(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    text.contains("selected model is at capacity")
        || text.contains("model is at capacity. please try a different model")
}

pub(crate) fn record_quota_response_headers(
    state: &ServerState,
    execution: &ProviderExecution,
    headers: &HeaderMap,
) {
    if execution.stored.provider_type != ProviderType::CodexOAuth {
        return;
    }
    let Some((target, started_at_ms)) = &execution.codex_quota_target else {
        return;
    };
    let headers: serde_json::Map<_, _> = headers
        .iter()
        .filter_map(|(name, value)| {
            crate::domain::accounts::codex_quota::quota_header(name.as_str())
                .then(|| {
                    Some((
                        name.as_str().to_string(),
                        Value::String(value.to_str().ok()?.to_string()),
                    ))
                })
                .flatten()
        })
        .collect();
    let value = serde_json::json!({"type":"codex.response.metadata","headers":headers});
    if let Some(snapshot) = crate::domain::accounts::codex_quota::frame_snapshot(
        &value,
        crate::infra::time::now_ms().min(i64::MAX as u128) as i64,
    ) {
        state.observe_codex_quota(target, snapshot.with_request_start(*started_at_ms));
    }
}

pub(crate) fn record_quota_websocket_payload(
    state: &ServerState,
    execution: &ProviderExecution,
    body: &[u8],
) {
    if execution.stored.provider_type != ProviderType::CodexOAuth || body.len() > 64 * 1024 {
        return;
    }
    let Some((target, started_at_ms)) = &execution.codex_quota_target else {
        return;
    };
    // Parsing is temporary and bounded separately from the queued projection.
    let Some(_workspace) = crate::infra::resident_memory::process_resident_memory()
        .reserve(body.len().saturating_mul(32))
    else {
        crate::metrics::record_codex_quota_observer("capacity");
        return;
    };
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return;
    };
    if super::super::response_semantics::classify_value(&value)
        != super::super::response_semantics::SemanticObservation::Metadata
    {
        return;
    }
    if let Some(snapshot) = crate::domain::accounts::codex_quota::frame_snapshot(
        &value,
        crate::infra::time::now_ms().min(i64::MAX as u128) as i64,
    ) {
        state.observe_codex_quota(target, snapshot.with_request_start(*started_at_ms));
    }
}

pub(crate) fn exhausted_window_reset_at_ms(headers: &HeaderMap, now_ms: i64) -> Option<i64> {
    let mut exhausted = ["primary", "secondary"]
        .into_iter()
        .filter_map(|window| {
            let used = header_decimal(headers, &format!("x-codex-{window}-used-percent"))?;
            let window_minutes =
                header_decimal(headers, &format!("x-codex-{window}-window-minutes"))?;
            if used < 100.0 || window_minutes <= 0.0 {
                return None;
            }
            let reset_seconds =
                header_decimal(headers, &format!("x-codex-{window}-reset-after-seconds"))
                    .filter(|value| *value > 0.0);
            Some((window_minutes, reset_seconds))
        })
        .collect::<Vec<_>>();
    exhausted.sort_by(|left, right| left.0.total_cmp(&right.0));
    let (window_minutes, reset_seconds) = exhausted.pop()?;
    let fallback_ms = if window_minutes >= 1_440.0 {
        7 * 24 * 60 * 60 * 1_000
    } else if window_minutes >= 60.0 {
        5 * 60 * 60 * 1_000
    } else {
        DEFAULT_ACCOUNT_RATE_LIMIT_COOLDOWN_MS
    };
    let reset_ms = reset_seconds
        .map(|seconds| (seconds * 1_000.0).min(i64::MAX as f64) as i64)
        .unwrap_or(fallback_ms);
    Some(bounded_upstream_rate_limit_until(
        now_ms,
        now_ms.saturating_add(reset_ms),
    ))
}

fn header_decimal(headers: &HeaderMap, name: &str) -> Option<f64> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

pub(in crate::proxy) fn window_reset_from_value(value: &Value, now_ms: i64) -> Option<i64> {
    error_objects(value)
        .filter_map(|error| error.get("resets_at")?.as_i64())
        .map(|at| {
            if at < 10_000_000_000 {
                at.saturating_mul(1_000)
            } else {
                at
            }
        })
        .find(|at| *at > now_ms)
        .or_else(|| {
            error_objects(value)
                .filter_map(|error| error.get("resets_in_seconds")?.as_i64())
                .find(|seconds| *seconds > 0)
                .map(|seconds| now_ms.saturating_add(seconds.saturating_mul(1_000)))
        })
}

#[cfg(test)]
mod tests {
    use super::reported_model_mismatch;

    #[test]
    fn reported_model_mismatch_preserves_unknown_and_accepts_dated_aliases() {
        assert_eq!(reported_model_mismatch(None, "gpt-5.5"), None);
        assert_eq!(reported_model_mismatch(Some("gpt-5.5"), ""), None);
        assert_eq!(
            reported_model_mismatch(Some("gpt-5.5"), "GPT-5.5"),
            Some(false)
        );
        assert_eq!(
            reported_model_mismatch(Some("gpt-5.5"), "gpt-5.5-2026-09-01"),
            Some(false)
        );
        assert_eq!(
            reported_model_mismatch(Some("gpt-5.5-20260901"), "gpt-5.5"),
            Some(false)
        );
        assert_eq!(
            reported_model_mismatch(Some("gpt-5.5"), "gpt-5.4"),
            Some(true)
        );
    }
}
