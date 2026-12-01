//! Server-owned Share quota orchestration; no wallet or price-source access.
//!
//! USD-equivalent quotas are a request-level soft cap: prefer a small,
//! bounded overshoot and never falsely lock a user out. Only grants with an
//! active `policy.valueQuota` enforce USD; ordinary Token grants retain
//! independent evidence without reserving USD capacity or requiring a price.
use super::share_capability::ShareCapabilityRuntime;
use super::*;
use crate::domain::sharing::router_contract::{
    PendingValueQuota, ShareGrantManager, ShareTokenPeriod, ShareUserGrant, ShareUserPolicy,
};
use crate::domain::usage::value_pricing::{
    PricingManifest, RiskEstimate, ValueError, ValueMeteringBinding, ValueQuotaRejection,
    ValueQuotaRejectionKind, ValueQuotaStatus,
};
use crate::repository::server_sqlite::{self, value_quota as ledger};
use std::sync::atomic::{AtomicU8, Ordering as AtomicOrdering};

/// Error prefixes the admin API maps to typed 409/400 answers (never 500).
pub(crate) const VALUE_QUOTA_NOT_ACTIVE: &str = "VALUE_QUOTA_NOT_ACTIVE";
pub(crate) const VALUE_QUOTA_TARGET_INVALID: &str = "VALUE_QUOTA_TARGET_INVALID";
/// Preview check advertising that managed (Share Market) grants may carry a
/// USD-equivalent quota on this build.
pub(crate) const MARKET_SEAT_QUOTA_CHECK: &str = "market_seat_quota";
/// Preview check advertising that a Share Market one-time trial may be
/// budgeted in the seat's USD-equivalent unit (`trialValue*UsdMicros`).
pub(crate) const MARKET_TRIAL_VALUE_CHECK: &str = "market_trial_value";
/// Margin added to the longest provider request timeout before a pending
/// attempt counts as stuck (sweeper and `set` reconcile share it).
const STALE_ATTEMPT_MARGIN_MS: i64 = 5 * 60 * 1000;
mod conversion;
mod initialization;
mod tariff;
pub(crate) use initialization::{InitializedShareSnapshot, ValueUsageInitializationRequest};
fn scope(config: &ServerConfig, share_id: &str, email: &str) -> anyhow::Result<ledger::Scope> {
    let identity = config
        .registered_router_identity()
        .context("VALUE_QUOTA_ROUTER_BINDING_REQUIRED")?;
    Ok(ledger::Scope {
        router_url: config
            .router_api_base()
            .context("VALUE_QUOTA_ROUTER_BINDING_REQUIRED")?
            .into(),
        installation_id: identity.installation_id.clone(),
        share_id: share_id.into(),
        email: email.trim().to_ascii_lowercase(),
        entitlement_id: None,
    })
}

pub(super) fn grant_scope(
    config: &ServerConfig,
    share_id: &str,
    email: &str,
    grant: &ShareUserGrant,
) -> anyhow::Result<ledger::Scope> {
    let mut identity = scope(config, share_id, email)?;
    if grant.manager == ShareGrantManager::RouterShareMarket {
        identity.entitlement_id = Some(
            grant
                .entitlement_id
                .clone()
                .filter(|id| !id.is_empty())
                .context("VALUE_QUOTA_ENTITLEMENT_REQUIRED")?,
        );
    }
    Ok(identity)
}
/// Persisted window ids embed this label; it must stay byte-identical to the
/// historical `{:?}` rendering of the period.
fn period_label(period: ShareTokenPeriod) -> &'static str {
    match period {
        ShareTokenPeriod::Lifetime => "Lifetime",
        ShareTokenPeriod::Day => "Day",
        ShareTokenPeriod::Week => "Week",
        ShareTokenPeriod::SevenDays => "SevenDays",
        ShareTokenPeriod::CalendarMonth => "CalendarMonth",
        ShareTokenPeriod::ThirtyDays => "ThirtyDays",
        ShareTokenPeriod::AccountReset => "AccountReset",
    }
}
fn window(grant: &ShareUserGrant, now: i64) -> anyhow::Result<ledger::Window> {
    let binding = grant
        .value_metering
        .as_ref()
        .context("VALUE_QUOTA_BINDING_UNAVAILABLE")?;
    if grant.policy.token_period == ShareTokenPeriod::AccountReset {
        let cycle = grant
            .account_quota_cycle
            .as_ref()
            .context("VALUE_QUOTA_ACCOUNT_CYCLE_UNAVAILABLE")?;
        anyhow::ensure!(
            cycle.starts_at_ms <= now && cycle.ends_at_ms.is_some_and(|end| now < end),
            "VALUE_QUOTA_ACCOUNT_CYCLE_UNAVAILABLE"
        );
        return Ok(ledger::Window {
            account: Some(cycle.clone()),
            id: format!(
                "account:{}:{}:{}:{}",
                cycle.source_ref, cycle.source_epoch, cycle.bucket_id, cycle.cycle_id
            ),
            starts_at_ms: cycle.starts_at_ms,
            ends_at_ms: cycle.ends_at_ms,
            metered_from_ms: binding.value_metered_from_ms,
        });
    }
    let period = crate::domain::sharing::token_period::token_period_window(&grant.policy, now)
        .map_err(anyhow::Error::msg)?;
    Ok(ledger::Window {
        account: None,
        id: format!(
            "{}:{}:{}",
            period_label(grant.policy.token_period),
            period.starts_at_ms.unwrap_or(0),
            period.ends_at_ms.unwrap_or(0)
        ),
        starts_at_ms: period.starts_at_ms.unwrap_or(0),
        ends_at_ms: period.ends_at_ms,
        metered_from_ms: binding.value_metered_from_ms,
    })
}
/// Bindings that can carry traffic. A bound but disabled app (often a
/// Provider Bundle surface without credentials) serves no request, so it
/// neither proves nor blocks USD metering; every request still checks its
/// own runtime in the forwarder.
fn enabled_bindings(
    share: &Share,
) -> impl Iterator<Item = &crate::domain::sharing::shares::ShareBinding> {
    share
        .bindings
        .iter()
        .filter(|binding| crate::domain::sharing::shares::share_app_api_enabled(share, binding.app))
}
fn verified_text_bindings(share: &Share, providers: &ProviderStore) -> bool {
    enabled_bindings(share).next().is_some()
        && enabled_bindings(share).all(|binding| {
            providers
                .runtime_plan(binding.app, &binding.provider_id)
                .is_some_and(|plan| {
                    crate::domain::usage::value_pricing::supports_value_text_runtime(
                        plan.profile_id.as_str(),
                        plan.driver_id.as_str(),
                        plan.coding_plan.is_some(),
                    )
                })
        })
}
/// Shared by save and preview. Without shadow history:
/// - same USD window (only the limit changed): immediate, origin kept;
/// - lifetime / accountReset: immediate, metered from now (or the existing
///   active USD origin, so editing never resets consumption);
/// - natural periods: immediate from the window start when the Server proved
///   the user has no recorded Share request in the current window (nothing
///   to miss, so the window is exact), otherwise scheduled for the start of
///   the next window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activation {
    Immediate {
        metered_from_ms: i64,
        reason_code: &'static str,
        /// Coverage must start at the window start (proved-empty history).
        cover_window: bool,
    },
    NextWindow,
}
/// Current window start of a natural-period policy when `usage` proves that
/// this Share user has no recorded request (and no quota tokens) in
/// [window start, now]. A newly added grant has no history by definition.
/// Without a usage snapshot nothing can be proved.
fn proven_empty_window_start(
    usage: Option<&crate::domain::usage::store::UsageStore>,
    share_id: &str,
    email: &str,
    new_grant: bool,
    policy: &ShareUserPolicy,
    now: i64,
) -> Option<i64> {
    let start = crate::domain::sharing::token_period::token_period_window(policy, now)
        .ok()?
        .starts_at_ms
        .filter(|start| *start <= now)?;
    if new_grant {
        return Some(start);
    }
    let (tokens, requests) = usage?
        .try_share_user_quota_usage(share_id, email, start, now.saturating_add(1))
        .ok()?;
    (tokens == 0 && requests == 0).then_some(start)
}
fn activation_rule(
    old: Option<&ShareUserGrant>,
    policy: &ShareUserPolicy,
    now: i64,
    empty_window_start: Option<i64>,
) -> Activation {
    let prior_active = old
        .filter(|g| g.active && g.policy.value_quota.is_some())
        .and_then(|g| g.value_metering.as_ref().map(|b| (g, b)));
    if let Some((g, binding)) = prior_active {
        if g.policy.token_period == policy.token_period
            && g.policy.token_period_anchor_at_ms == policy.token_period_anchor_at_ms
        {
            return Activation::Immediate {
                metered_from_ms: binding.value_metered_from_ms,
                reason_code: "ready",
                cover_window: false,
            };
        }
    }
    if matches!(
        policy.token_period,
        ShareTokenPeriod::Lifetime | ShareTokenPeriod::AccountReset
    ) {
        return match prior_active {
            Some((_, binding)) => Activation::Immediate {
                metered_from_ms: binding.value_metered_from_ms,
                reason_code: "ready",
                cover_window: false,
            },
            None => Activation::Immediate {
                metered_from_ms: now,
                reason_code: "metered_from_now",
                cover_window: false,
            },
        };
    }
    match empty_window_start {
        Some(start) => Activation::Immediate {
            metered_from_ms: start,
            reason_code: "ready",
            cover_window: true,
        },
        None => Activation::NextWindow,
    }
}
fn status_reason_code(error: &anyhow::Error) -> &'static str {
    let message = error.to_string();
    if message.contains("SNAPSHOT") || message == "price_unavailable" {
        "pricing_unavailable"
    } else if message.contains("ROUTER") {
        "router_upgrade_required"
    } else {
        "storage_unavailable"
    }
}
fn value_status(
    dir: &std::path::Path,
    config: &ServerConfig,
    share_id: &str,
    email: &str,
    grant: &ShareUserGrant,
    now: i64,
    unpriced_fields: bool,
) -> anyhow::Result<ValueQuotaStatus> {
    let binding = grant
        .value_metering
        .as_ref()
        .context("VALUE_QUOTA_BINDING_UNAVAILABLE")?;
    let identity = grant_scope(config, share_id, email, grant)?;
    let w = window(grant, now)?;
    let revision =
        ledger::active_revision(dir, &identity)?.context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
    let status = ledger::status(dir, &identity, &w)?;
    // Only a Router that advertised `valueQuotaUnpricedV1` accepts these
    // fields; its older strict reader rejects unknown ones.
    let unpriced = unpriced_fields
        .then(|| ledger::unpriced_summary(dir, &identity, &w))
        .transpose()?;
    Ok(project_value_status(
        grant, binding, email, &w, revision, status, unpriced, now,
    ))
}
#[allow(clippy::too_many_arguments)]
fn project_value_status(
    grant: &ShareUserGrant,
    binding: &ValueMeteringBinding,
    email: &str,
    w: &ledger::Window,
    revision: String,
    status: ledger::QuotaStatus,
    unpriced: Option<ledger::UnpricedSummary>,
    now: i64,
) -> ValueQuotaStatus {
    ValueQuotaStatus {
        unpriced_requests: unpriced.as_ref().map(|u| u.requests),
        unpriced_tokens: unpriced.as_ref().map(|u| u.tokens),
        unpriced_models: unpriced.map(|u| u.models),
        email: email.into(),
        policy_epoch: binding.quota_policy_epoch.clone(),
        window_id: w.id.clone(),
        window_starts_at_ms: w.starts_at_ms,
        resets_at_ms: w.ends_at_ms,
        metered_from_ms: binding.value_metered_from_ms,
        active_pricing_revision: revision,
        usage_pricing_revisions_digest: status.usage_pricing_revisions_digest,
        usage_watermark: status.usage_watermark,
        limit_usd_micros: grant
            .policy
            .value_quota
            .as_ref()
            .map(|q| q.limit_usd_micros.clone()),
        used_picos: status.used_picos,
        observed_picos: status.observed_picos,
        manual_offset_picos: status.manual_offset_picos,
        pending_risk_picos: status.pending_risk_picos,
        metering_status: metering_status_for(grant, binding, status.metering_status, now),
        synced_at_ms: now,
    }
}
/// The real metering status of the current window whenever a USD policy is
/// enforced (even if another USD policy is pending, so corrections stay
/// possible); `scheduled` only while the enforced policy is not USD (or not
/// yet effective) and a USD policy waits. Pending details are reported in
/// their own fields, never through this status.
fn metering_status_for(
    grant: &ShareUserGrant,
    binding: &ValueMeteringBinding,
    window_status: String,
    now: i64,
) -> String {
    let enforced = grant.policy.value_quota.is_some() && now >= binding.effective_from_ms;
    if window_status == "blocked" || enforced {
        return window_status;
    }
    if grant.pending_value_quota.is_some() || grant.policy.value_quota.is_some() {
        return "scheduled".into();
    }
    window_status
}
/// Scope key -> currently open window of every active owner-managed grant
/// (Token grants included: their facts become USD evidence on conversion).
/// Market seats are absent, so their attempts are never re-priced.
fn reprice_windows(
    shares: &ShareStore,
    config: &ServerConfig,
    now: i64,
) -> BTreeMap<String, ledger::Window> {
    let mut windows = BTreeMap::new();
    for share in &shares.shares {
        for (email, grant) in &share.user_grants {
            if !grant.active || grant.manager == ShareGrantManager::RouterShareMarket {
                continue;
            }
            let mut bound = grant.clone();
            if bound.value_metering.is_none() {
                bound.value_metering = Some(ValueMeteringBinding {
                    quota_policy_epoch: "evidence".into(),
                    value_metered_from_ms: 0,
                    effective_from_ms: 0,
                    pricing_revision: String::new(),
                });
            }
            let (Ok(identity), Ok(w)) = (
                grant_scope(config, &share.id, email, grant),
                window(&bound, now),
            ) else {
                continue;
            };
            if let Ok(key) = identity.key() {
                windows.insert(key, w);
            }
        }
    }
    windows
}
fn metered_grant(grant: &ShareUserGrant) -> bool {
    grant.active
        && grant.value_metering.is_some()
        && (grant.policy.value_quota.is_some() || grant.pending_value_quota.is_some())
}

const WATERMARK_BATCH: usize = 64;
const LEGACY_WATERMARK_SENDS: usize = 16;
type WatermarkProjection = (
    String,
    String,
    ledger::Scope,
    crate::domain::usage::value_pricing::ValueQuotaStatus,
);
/// Bound serialized JSON as well as item count: model diagnostics can make
/// a 64-item body exceed the Router's 256 KiB control ingress limit.
pub(super) fn watermark_chunks(
    pending: &[WatermarkProjection],
) -> anyhow::Result<Vec<&[WatermarkProjection]>> {
    const PAYLOAD_BUDGET: usize = 192 * 1024;
    let mut chunks = Vec::new();
    let (mut start, mut bytes) = (0, 32);
    for (index, (id, _, _, status)) in pending.iter().enumerate() {
        let size =
            serde_json::to_vec(&serde_json::json!({"shareId":id,"status":status}))?.len() + 1;
        anyhow::ensure!(
            size + 32 <= PAYLOAD_BUDGET,
            "value watermark projection too large"
        );
        if index > start && (index - start >= WATERMARK_BATCH || bytes + size > PAYLOAD_BUDGET) {
            chunks.push(&pending[start..index]);
            start = index;
            bytes = 32;
        }
        bytes += size;
    }
    if start < pending.len() {
        chunks.push(&pending[start..]);
    }
    Ok(chunks)
}

const PHASE_NOT_SENT: u8 = 0;
const PHASE_SENT: u8 = 1;
const PHASE_UPSTREAM_ERROR: u8 = 2;
const PHASE_NO_OUTPUT: u8 = 3;

/// State-owned generation admission for Drivers whose control-plane setup
/// and generation retries are orchestrated inside ServerStateInner.
pub(crate) struct ValueGenerationAdmission<'a> {
    pub context: &'a mut UsageLogContext,
    pub attempt: &'a mut Option<ValueAttemptGuard>,
    pub model: &'a str,
    pub tier: Option<&'static str>,
    pub estimate: RiskEstimate,
    pub verified_surface: bool,
    pub resource_plan: Option<crate::domain::usage::value_pricing::ResourcePlan>,
    pub number: u32,
}
impl ValueGenerationAdmission<'_> {
    pub(crate) async fn begin(&mut self, state: &ServerState) -> anyhow::Result<()> {
        if let Some(previous) = self.attempt.take() {
            previous.settle_now().await;
        }
        self.number = self
            .number
            .checked_add(1)
            .context("monetary attempt identity exhausted")?;
        self.context.attempt_count = Some(self.number);
        *self.attempt = state
            .admit_share_value_request(
                self.context,
                self.model,
                self.tier,
                self.estimate,
                self.verified_surface,
                self.resource_plan.clone(),
            )
            .await?;
        Ok(())
    }
}

/// Terminal guard for one admitted USD attempt. Unless the attempt is settled
/// by its usage log first, dropping the guard (normal return, early `?`, or
/// a dropped request future) schedules an outcome settlement: never sent =>
/// $0, explicit authentication rejection or a declared first-party
/// rejection (400/403/404/413/422/429/529) => $0 unless usage is logged; a
/// first-party server failure or an unknown outcome follows the attempt's
/// frozen settlement rule. New attempts hold the unused reservation briefly
/// while waiting for attributable usage. Before a retry the forwarder calls
/// [`ValueAttemptGuard::settle_now`] instead, so the retry's admission never
/// races a still-pending row. Settlement is idempotent with usage-log
/// settlement.
pub(crate) struct ValueAttemptGuard {
    state: ServerState,
    request_id: String,
    attempt_id: String,
    phase: AtomicU8,
    enforced: bool,
}
impl ValueAttemptGuard {
    pub(crate) async fn handoff_task(
        mut self,
        task_id: String,
        expires_at_ms: i64,
    ) -> anyhow::Result<()> {
        let config_dir = self.state.config_dir.clone();
        let request = self.request_id.clone();
        let attempt = self.attempt_id.clone();
        let result = tokio::task::spawn_blocking(move || {
            ledger::attach_task(&config_dir, &request, &attempt, &task_id, expires_at_ms)
        })
        .await
        .context("async evidence task panicked")
        .and_then(|r| r);
        if let Err(error) = result {
            if self.enforced {
                return Err(error);
            }
            self.state.mark_quota_usage_degraded();
            tracing::error!(%error,"Token async request continues; quota conversion needs evidence recovery");
        }
        self.request_id.clear();
        Ok(())
    }
    pub(crate) async fn observe_tokens(
        &self,
        usage: crate::domain::usage::store::TokenUsage,
        estimated: bool,
    ) -> anyhow::Result<()> {
        let (Some(input), Some(output)) = (usage.input_tokens, usage.output_tokens) else {
            return Ok(());
        };
        let cache = usage.cache_creation_tokens.unwrap_or(0);
        let (five, hour, unknown) = match usage.cache_creation_details {
            Some(details) if details.five_minutes.checked_add(details.one_hour) == Some(cache) => {
                (details.five_minutes, details.one_hour, 0)
            }
            Some(_) => return Ok(()),
            None => (0, 0, cache),
        };
        let tokens = crate::domain::usage::value_pricing::ValueTokens {
            fresh_input: input,
            output,
            cache_read: usage.cache_read_tokens.unwrap_or(0),
            cache_write5m: five,
            cache_write1h: hour,
            cache_write_unknown: unknown,
        };
        if usage
            .raw_input_tokens
            .is_some_and(|raw| tokens.raw_input().ok() != Some(raw))
        {
            return Ok(());
        }
        let config_dir = self.state.config_dir.clone();
        let request = self.request_id.clone();
        let attempt = self.attempt_id.clone();
        let result = tokio::task::spawn_blocking(move || {
            ledger::observe_attempt_tokens(&config_dir, &request, &attempt, tokens, estimated)
        })
        .await
        .context("generation evidence task panicked")
        .and_then(|r| r);
        if result.as_ref().is_ok_and(|changed| *changed) {
            self.state.value_watermark_dirty.notify_one();
        }
        if let Err(error) = result {
            if self.enforced {
                return Err(error);
            }
            self.state.mark_quota_usage_degraded();
            tracing::error!(%error,"Token generation continues; quota conversion needs evidence recovery");
            return Ok(());
        }
        self.state
            .sync_market_trial_value(Some(&self.request_id), false)
            .await?;
        Ok(())
    }
    pub(crate) fn proves_no_usage(&self) -> bool {
        matches!(
            self.outcome(),
            ledger::AttemptOutcome::NotSent | ledger::AttemptOutcome::UpstreamError
        )
    }
    /// The request is about to be written upstream.
    pub(crate) fn mark_sent(&self) {
        self.phase.store(PHASE_SENT, AtomicOrdering::Release);
    }
    /// The connection failed before the request was written.
    pub(crate) fn mark_not_sent(&self) {
        self.phase.store(PHASE_NOT_SENT, AtomicOrdering::Release);
    }
    /// Authentication rejection keeps the existing no-execution contract.
    /// Other statuses require a fully read, validated first-party error body.
    pub(crate) fn mark_upstream_status(&self, status: u16) {
        if status == 401 {
            self.mark_upstream_error();
        }
    }
    pub(crate) fn mark_response_failure(&self, reason: &str) {
        match reason {
            "upstream_declared_rejection" => self.mark_upstream_error(),
            "upstream_error_no_output" => {
                self.phase.store(PHASE_NO_OUTPUT, AtomicOrdering::Release)
            }
            _ => {}
        }
    }
    /// Explicit upstream rejection proving generation did not execute.
    /// Missing output or a transport/error status alone does not prove this.
    pub(crate) fn mark_upstream_error(&self) {
        self.phase
            .store(PHASE_UPSTREAM_ERROR, AtomicOrdering::Release);
    }
    fn outcome(&self) -> ledger::AttemptOutcome {
        match self.phase.load(AtomicOrdering::Acquire) {
            PHASE_NOT_SENT => ledger::AttemptOutcome::NotSent,
            PHASE_UPSTREAM_ERROR => ledger::AttemptOutcome::UpstreamError,
            PHASE_NO_OUTPUT => ledger::AttemptOutcome::NoOutput,
            _ => ledger::AttemptOutcome::Unknown,
        }
    }
    /// Settles the attempt now (awaited) and disarms the drop hook. Used
    /// before a retry so the next attempt's admission sees this row settled
    /// (no stale concurrency slot or reservation). Returns whether the
    /// attempt has explicit evidence of no execution. The next admission
    /// accounts for both evidenced usage and outstanding risk.
    pub(crate) async fn settle_now(mut self) -> bool {
        let outcome = self.outcome();
        let request_id = std::mem::take(&mut self.request_id);
        let attempt_id = std::mem::take(&mut self.attempt_id);
        let state = self.state.clone();
        drop(self);
        state
            .settle_value_attempt_outcome(&request_id, &attempt_id, outcome)
            .await;
        matches!(
            outcome,
            ledger::AttemptOutcome::NotSent | ledger::AttemptOutcome::UpstreamError
        )
    }
}
impl Drop for ValueAttemptGuard {
    fn drop(&mut self) {
        if self.request_id.is_empty() {
            // Disarmed by `settle_now`.
            return;
        }
        let outcome = self.outcome();
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            tracing::warn!(request_id = %self.request_id, "USD attempt guard dropped outside a runtime; the sweeper will settle it");
            return;
        };
        let state = self.state.clone();
        let request_id = std::mem::take(&mut self.request_id);
        let attempt_id = std::mem::take(&mut self.attempt_id);
        handle.spawn(async move {
            state
                .settle_value_attempt_outcome(&request_id, &attempt_id, outcome)
                .await;
        });
    }
}
/// Deletes the pre-v2 `share-value-quota-degraded.json` marker. Nothing
/// writes it any more (settlement failures block one (scope, window)), and a
/// stale copy must not keep USD activation disabled forever.
pub(super) fn remove_legacy_degraded_marker(config_dir: &std::path::Path) {
    let path = config_dir.join("share-value-quota-degraded.json");
    match std::fs::remove_file(&path) {
        Ok(()) => tracing::info!(
            path = %path.display(),
            "removed the legacy USD metering degraded marker; failures are now scoped to one user window"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, path = %path.display(),
            "legacy USD metering degraded marker could not be removed; it is ignored"),
    }
}

/// (request, Share, email, entitlement) of every retained Trial receipt that counts toward
/// a USD trial budget, or only of `only` (a direct lookup, no scan).
fn market_trial_value_requests(
    store: &crate::domain::sharing::shares::ShareStore,
    only: Option<&str>,
) -> Vec<(String, String, String, String)> {
    use crate::domain::sharing::market_trials::{value_receipt, value_receipts};
    let mut requests = Vec::new();
    for share in &store.shares {
        let mut push = |id: &str| {
            if let Some(receipt) = value_receipt(share, id) {
                requests.push((
                    id.to_owned(),
                    share.id.clone(),
                    receipt.email.clone(),
                    receipt.entitlement_id.clone(),
                ));
            }
        };
        match only {
            Some(id) => push(id),
            None => value_receipts(share).for_each(push),
        }
    }
    requests
}

fn read_market_trial_value(
    config_dir: &std::path::Path,
    requests: &[(String, String, String, String)],
) -> anyhow::Result<BTreeMap<String, i128>> {
    let requests: Vec<_> = requests
        .iter()
        .map(
            |(request_id, share_id, email, entitlement_id)| ledger::SettledRequest {
                request_id,
                share_id,
                email,
                entitlement_id: Some(entitlement_id),
            },
        )
        .collect();
    ledger::settled_request_picos(config_dir, &requests)
}

/// Whether any receipt would grow; avoids a Share save when nothing did.
fn market_trial_value_grows(
    store: &crate::domain::sharing::shares::ShareStore,
    totals: &BTreeMap<String, i128>,
) -> bool {
    use crate::domain::sharing::market_trials::value_receipt;
    totals.iter().any(|(id, picos)| {
        store.shares.iter().any(|share| {
            value_receipt(share, id).is_some_and(|receipt| {
                crate::domain::usage::value_pricing::unsigned_decimal(&receipt.value_picos)
                    .map_or(true, |seen| *picos > seen)
            })
        })
    })
}

fn apply_market_trial_value(
    store: &mut crate::domain::sharing::shares::ShareStore,
    totals: &BTreeMap<String, i128>,
) -> anyhow::Result<bool> {
    let mut changed = false;
    for share in &mut store.shares {
        for (id, picos) in totals {
            changed |= crate::domain::sharing::market_trials::record_value(share, id, *picos)
                .map_err(anyhow::Error::msg)?;
        }
    }
    Ok(changed)
}

/// Startup pass (before the state is published): re-derives USD trial usage
/// from the durable value ledger so a crash between a ledger settlement and
/// the Share save that mirrors it cannot under-count a trial budget.
pub(super) fn reconcile_market_trial_value_on_load(
    config_dir: &std::path::Path,
    store: &mut crate::domain::sharing::shares::ShareStore,
) -> anyhow::Result<bool> {
    if !server_sqlite::is_committed(config_dir)? {
        return Ok(false);
    }
    let requests = market_trial_value_requests(store, None);
    if requests.is_empty() {
        return Ok(false);
    }
    let totals = read_market_trial_value(config_dir, &requests)?;
    apply_market_trial_value(store, &totals)
}
fn rejection_reason(error: &anyhow::Error) -> &'static str {
    if error.is::<crate::domain::usage::value_pricing::PriceRejection>() {
        return "price_unavailable";
    }
    match error.downcast_ref::<ValueQuotaRejection>().map(|r| r.kind) {
        Some(ValueQuotaRejectionKind::Exhausted) => "exhausted",
        Some(ValueQuotaRejectionKind::Busy) => "busy",
        _ if error.downcast_ref::<ValueError>() == Some(&ValueError::PriceUnavailable) => {
            "price_unavailable"
        }
        _ => "quota_unavailable",
    }
}

impl ServerStateInner {
    #[cfg(test)]
    pub(crate) async fn configure_value_quota_router_for_test(&self, installation_id: &str) {
        let mut config = self.config_snapshot().await;
        config.router.url = Some("http://127.0.0.1:9".into());
        let mut identity = client::generate_identity_without_installation();
        identity.installation_id = installation_id.into();
        config.router.identity = Some(identity);
        self.replace_config(config.clone()).await.unwrap();
        self.record_router_quota_capability(
            &config,
            client::RouterShareCapabilities {
                share_contract_version: 10,
                capabilities: vec!["usdEquivalentQuotaV1".into()],
            },
        )
        .await;
    }
    #[cfg(test)]
    pub(crate) async fn enable_value_market_trials_for_test(&self) {
        let config = self.config_snapshot().await;
        self.record_router_quota_capability(
            &config,
            client::RouterShareCapabilities {
                share_contract_version: 10,
                capabilities: vec!["usdEquivalentQuotaV1".into(), "marketTrialV1".into()],
            },
        )
        .await;
    }
    pub(super) async fn router_log_capabilities(&self) -> Option<NegotiatedShareCapabilities> {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .filter(|(base, id, at, _)| {
                at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
            .map(|(_, _, _, caps)| *caps)
    }
    /// Owner calibration. `set` doubles as the window reconcile: it resolves
    /// stale pending attempts, rebuilds checkpoints and clears the scoped
    /// block and restore fence (see `ledger::apply_adjustments`).
    pub async fn apply_share_value_usage_edits(
        &self,
        share_id: &str,
        expected_revision: u64,
        edits: BTreeMap<String, crate::domain::usage::value_pricing::ValueUsageEdit>,
        actor: &str,
    ) -> anyhow::Result<()> {
        let config = self.config_snapshot().await;
        let _workspace = self.codex_workspace_rebind_transactions.lock().await;
        self.recover_pending_codex_workspace_rebind_transaction("Value quota correction")?;
        let _quota = self.share_quota_mutations.lock().await;
        let _commit = self.shares_persistence.gate.lock().await;
        let share = self
            .shares
            .read()
            .await
            .get(share_id)
            .cloned()
            .context("Share not found")?;
        anyhow::ensure!(
            share.config_revision == expected_revision,
            "VALUE_QUOTA_REVISION_CONFLICT"
        );
        let now = now_ms_i64();
        let mut inputs = Vec::new();
        for (email, edit) in &edits {
            let email = email.trim().to_ascii_lowercase();
            let grant = share
                .user_grants
                .get(&email)
                .filter(|g| g.active && g.policy.value_quota.is_some())
                .with_context(|| {
                    format!("{VALUE_QUOTA_NOT_ACTIVE}: active USD-equivalent grant required for {email}")
                })?;
            anyhow::ensure!(
                grant.manager != ShareGrantManager::RouterShareMarket,
                "{VALUE_QUOTA_TARGET_INVALID}: Share Market managed users are read-only"
            );
            let w = window(grant, now).map_err(|error| {
                anyhow::anyhow!(
                    "{VALUE_QUOTA_NOT_ACTIVE}: the current USD-equivalent window is unavailable ({error})"
                )
            })?;
            inputs.push((
                scope(&config, share_id, &email)?,
                w,
                grant.revision,
                edit.clone(),
            ));
        }
        let stale_before = self.value_quota_stale_before_ms(now).await;
        let config_dir = self.config_dir.clone();
        let actor = actor.to_owned();
        tokio::task::spawn_blocking(move || {
            let batch = inputs
                .iter()
                .map(|(scope, window, revision, edit)| ledger::Adjustment {
                    scope,
                    window,
                    grant_revision: *revision,
                    edit,
                })
                .collect::<Vec<_>>();
            ledger::apply_adjustments(&config_dir, &batch, &actor, now, stale_before)
        })
        .await
        .context("value quota adjustment task panicked")??;
        self.router_share_sync_wakeup.notify_one();
        Ok(())
    }
    /// Attempts started before this are stuck rather than live: the later of
    /// process start and now - (longest provider request timeout + 5 min).
    /// Shared by the sweeper and the `set` reconcile.
    pub(crate) async fn value_quota_stale_before_ms(&self, now: i64) -> i64 {
        let max_timeout_ms = {
            let providers = self.providers.read().await;
            providers
                .providers
                .iter()
                .filter_map(|stored| providers.runtime_plan(stored.app, &stored.provider.id))
                .map(|plan| plan.transport_policy.timeout_ms)
                .max()
                .unwrap_or(0)
        };
        let process_started_ms =
            now.saturating_sub(i64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(0));
        now.saturating_sub(i64::try_from(max_timeout_ms).unwrap_or(i64::MAX / 2))
            .saturating_sub(STALE_ATTEMPT_MARGIN_MS)
            .max(process_started_ms)
    }
    pub async fn preview_share_value_quota(
        &self,
        share_id: &str,
        expected_revision: u64,
        mut policies: BTreeMap<String, ShareUserPolicy>,
    ) -> anyhow::Result<Value> {
        let share = self
            .shares
            .read()
            .await
            .get(share_id)
            .cloned()
            .context("Share not found")?;
        anyhow::ensure!(
            share.config_revision == expected_revision,
            "VALUE_QUOTA_REVISION_CONFLICT"
        );
        if share.grant_capabilities.is_some() {
            policies
                .values_mut()
                .for_each(crate::domain::sharing::shares::normalize_grant_quota_terms);
        }
        let providers = self.providers.read().await.clone();
        let config = self.config_snapshot().await;
        let router_negotiated = self.value_quota_router_negotiated().await;
        let conversion_negotiated = self.quota_conversion_router_negotiated().await;
        let resource_negotiated = self.resource_value_router_negotiated().await;
        let prepared_state = self
            .self_weak
            .upgrade()
            .context("Server state is no longer available")?;
        let owned_id = share_id.to_string();
        self.query_usage(move |usage| {
            let share_id = owned_id.as_str();
        let now = now_ms_i64();
        let tariff = scope(&config, share_id, "preview@local.invalid").and_then(|identity| {
            ledger::active_revision(&prepared_state.config_dir, &identity)?
                .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")
        });
        let authority = server_sqlite::read_marker(&prepared_state.config_dir)
            .ok()
            .flatten()
            .map(|marker| marker.authority);
        let storage = match authority {
            Some(server_sqlite::AuthorityState::Committed) => "committed",
            Some(server_sqlite::AuthorityState::Prepared) => "prepared",
            Some(server_sqlite::AuthorityState::ShadowVerified) => "shadow_verified",
            None => "unavailable",
        };
        let surfaces = enabled_bindings(&share)
            .map(|binding| {
                let plan = providers.runtime_plan(binding.app, &binding.provider_id);
                let ready = plan.as_ref().is_some_and(|plan| {
                    crate::domain::usage::value_pricing::supports_value_text_runtime(
                        plan.profile_id.as_str(),
                        plan.driver_id.as_str(),
                        plan.coding_plan.is_some(),
                    )
                });
                serde_json::json!({"code":"text_surface", "ready":ready,
                "app":binding.app, "providerId":binding.provider_id, "profileId":plan.as_ref().map(|p|p.profile_id.as_str()),
                "reasonCode":if ready {None} else {Some("runtime_unsupported")},
                "driverId":plan.as_ref().map(|p|p.driver_id.as_str())})
            })
            .collect::<Vec<_>>();
        let mut tariff_check =
            serde_json::json!({"code":"acknowledged_tariff", "ready":tariff.is_ok()});
        // Pricing sync needs both a committed ledger and a negotiated Router,
        // so a missing tariff names the check it is waiting on.
        if tariff.is_err() {
            if storage != "committed" {
                tariff_check["blockedBy"] = "sqlite_authority".into();
            } else if !router_negotiated {
                tariff_check["blockedBy"] = "router_protocol".into();
            }
        }
        let mut checks = vec![
            serde_json::json!({"code":"router_protocol", "ready":router_negotiated}),
            serde_json::json!({"code":"sqlite_authority", "ready":storage == "committed", "state":storage}),
            serde_json::json!({"code":"metering_storage", "ready":!prepared_state.quota_usage_degraded.load(std::sync::atomic::Ordering::Acquire)}),
            tariff_check,
        ];
        if surfaces.is_empty() {
            checks.push(serde_json::json!({"code":"text_surface", "ready":false}));
        }
        checks.extend(surfaces);
        checks.extend(prepared_state.value_model_coverage(&share, &providers, &config, now)?);
        // Build capability, not readiness: this Server can meter Router
        // Share Market seats sold with a USD-equivalent quota. Always ready,
        // so it never changes `capabilityReady`; a Router treats its absence
        // as "this Server cannot run USD seats".
        checks.push(serde_json::json!({"code":MARKET_SEAT_QUOTA_CHECK, "ready":true}));
        // Same kind of build capability: one-time Market trials of a USD seat
        // may carry a USD-equivalent budget. Always ready.
        checks.push(serde_json::json!({"code":MARKET_TRIAL_VALUE_CHECK, "ready":true}));
        checks.push(serde_json::json!({"code":"value_usage_initialization", "ready":true}));
        checks.push(serde_json::json!({"code":"quota_unit_conversion", "ready":true}));
        let resource_ready = resource_negotiated
            && scope(&config, share_id, "preview@local.invalid")
                .and_then(|identity| ledger::resource_tariff_ready(&prepared_state.config_dir, &identity))
                .unwrap_or(false);
        let requests_resources = policies.values().any(|policy| {
            policy.value_quota.as_ref().is_some_and(|quota| {
                quota.tariff_policy_id
                    == crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY
            })
        });
        if resource_ready || requests_resources {
            checks.push(
                serde_json::json!({"code":"resource_metering", "ready":resource_ready,
                "reasonCode": if resource_ready { "ready" } else { "resource_upgrade_required" }}),
            );
        }
        let capability_ready = checks.iter().all(|check| check["ready"] == true);
        let first_failed = checks
            .iter()
            .find(|check| check["ready"] != true)
            .and_then(|check| check["code"].as_str());
        let capability_code = match first_failed {
            Some("router_protocol") => "router_upgrade_required",
            Some("sqlite_authority" | "metering_storage") => "storage_unavailable",
            Some("acknowledged_tariff") => "pricing_unavailable",
            Some("model_price_coverage") => "pricing_unavailable",
            Some("resource_metering") => "resource_upgrade_required",
            Some(_) => "unverified_surface",
            None => "ready",
        };
        let invalid_row = |email: &str, reason: String| serde_json::json!({"email":email,"ready":false,"reason":reason,"reasonCode":"invalid_policy"});
        let token_conversion_only = !policies.is_empty()
            && policies.values().all(|p| p.value_quota.is_none())
            && checks
                .iter()
                .filter(|c| {
                    matches!(
                        c["code"].as_str(),
                        Some("router_protocol" | "sqlite_authority" | "metering_storage")
                    )
                })
                .all(|c| c["ready"] == true);
        if !capability_ready && !token_conversion_only {
            // Validate the proposed policies without opening the ledger.
            let rows = policies
                .iter()
                .filter_map(|(email, policy)| {
                    crate::domain::sharing::token_period::validate_user_policy(policy, now)
                        .err()
                        .map(|error| invalid_row(email, error.to_string()))
                })
                .collect::<Vec<_>>();
            return Ok(
                serde_json::json!({"shareId":share_id,"configRevision":share.config_revision,
                "ready":false,"capabilityReady":false,"checks":checks,"reason":"capability_unavailable",
                "reasonCode":capability_code,"invalidRows":rows,
                "activePricingRevision":tariff.as_ref().ok(),
                "meteredFromConfirmationRequired":true,"softLimit":true,"maximumParallel":4,"rows":[]}),
            );
        }
        // The same proof the save path uses (see `activation_rule`); the
        // usage read lock is held only for this computation.
        let (empty_windows, no_prior_usage): (
            BTreeMap<String, Option<i64>>,
            BTreeMap<String, bool>,
        ) = {
            let empty_windows = policies
                .iter()
                .filter(|(_, policy)| policy.value_quota.is_some())
                .map(|(email, policy)| {
                    let email = email.trim().to_ascii_lowercase();
                    let new_grant = !share.user_grants.contains_key(&email);
                    let start = proven_empty_window_start(
                        Some(usage),
                        share_id,
                        &email,
                        new_grant,
                        policy,
                        now,
                    );
                    (email, start)
                })
                .collect();
            let no_prior_usage = policies
                .keys()
                .filter(|email| {
                    !share
                        .user_grants
                        .contains_key(&email.trim().to_ascii_lowercase())
                })
                .map(|email| {
                    let email = email.trim().to_ascii_lowercase();
                    let empty = usage
                        .try_share_user_quota_usage(share_id, &email, 0, i64::MAX)
                        .is_ok_and(|value| value == (0, 0));
                    (email, empty)
                })
                .collect();
            (empty_windows, no_prior_usage)
        };
        let conversion_usage = usage;
        let mut rows = Vec::new();
        let mut first_blocker: Option<&'static str> = None;
        for (email, policy) in &policies {
            let email = email.trim().to_ascii_lowercase();
            if let Err(error) =
                crate::domain::sharing::token_period::validate_user_policy(policy, now)
            {
                first_blocker.get_or_insert("invalid_policy");
                rows.push(invalid_row(&email, error.to_string()));
                continue;
            }
            let previous = share.user_grants.get(&email);
            if previous
                .is_some_and(|g| g.active && g.manager == ShareGrantManager::RouterShareMarket)
            {
                first_blocker.get_or_insert("invalid_policy");
                rows.push(invalid_row(
                    &email,
                    "Share Market managed users are read-only".into(),
                ));
                continue;
            }
            if conversion::needed(previous, policy) {
                let row = prepared_state.conversion_preview_row(
                    &config,
                    &share,
                    &email,
                    policy,
                    conversion_usage,
                    now,
                    conversion_negotiated,
                )?;
                if row["ready"] != true {
                    first_blocker.get_or_insert("history_incomplete");
                }
                rows.push(row);
                continue;
            }
            let mut grant = previous.cloned().unwrap_or_default();
            grant.email = email.clone();
            grant.policy = policy.clone();
            if policy.value_quota.is_none() {
                rows.push(
                    serde_json::json!({"email":email,"effectiveFromMs":now,"ready":true,
                    "reason":null,"reasonCode":"ready"}),
                );
                continue;
            }
            let activation = activation_rule(
                previous,
                policy,
                now,
                empty_windows.get(&email).copied().flatten(),
            );
            let metered_from = match activation {
                Activation::Immediate {
                    metered_from_ms, ..
                } => metered_from_ms,
                Activation::NextWindow => now,
            };
            grant.value_metering = Some(ValueMeteringBinding {
                quota_policy_epoch: "preview-only".into(),
                value_metered_from_ms: metered_from,
                effective_from_ms: now,
                pricing_revision: tariff.as_ref().cloned().unwrap_or_default(),
            });
            let w = match window(&grant, now) {
                Ok(w) => w,
                Err(error) => {
                    first_blocker.get_or_insert("invalid_policy");
                    rows.push(invalid_row(&email, error.to_string()));
                    continue;
                }
            };
            let identity = scope(&config, share_id, &email)?;
            let (effective_from, mut code, reason) = match activation {
                Activation::Immediate { reason_code, .. } => (
                    now,
                    reason_code,
                    if reason_code == "metered_from_now" {
                        Some("USD-equivalent metering starts now; earlier Token usage is not converted")
                    } else {
                        None
                    },
                ),
                Activation::NextWindow => (
                    w.ends_at_ms.unwrap_or(now),
                    "scheduled_next_window",
                    Some("USD-equivalent metering starts at the beginning of the next window; the current policy stays enforced until then"),
                ),
            };
            let status = matches!(activation, Activation::Immediate { .. })
                .then(|| ledger::status(&prepared_state.config_dir, &identity, &w));
            if status
                .as_ref()
                .and_then(|s| s.as_ref().ok())
                .is_some_and(|s| s.metering_status == "blocked")
            {
                code = "blocked_needs_reconcile";
            }
            let row_ready = code != "blocked_needs_reconcile";
            if !row_ready {
                first_blocker.get_or_insert(code);
            }
            let used = status.as_ref().and_then(|s| s.as_ref().ok());
            let can_initialize = previous.is_none()
                && no_prior_usage.get(&email) == Some(&true)
                && matches!(activation, Activation::Immediate { .. })
                && ledger::can_initialize_usage(&prepared_state.config_dir, &identity).unwrap_or(false);
            rows.push(serde_json::json!({"email":email,"windowId":w.id,"windowStartsAtMs":w.starts_at_ms,"resetsAtMs":w.ends_at_ms,
                "canInitializeUsage":can_initialize,
                "meteredFromMs":metered_from,"effectiveFromMs":effective_from,"usedPicos":used.map(|s|s.used_picos.clone()),
                "usageWatermark":used.map(|s|s.usage_watermark),"ready":row_ready,
                "reason":if row_ready {reason} else {Some("This user's window is blocked; reconcile it with a usage set before enforcing")},
                "reasonCode":code}));
        }
        let ready = first_blocker.is_none();
        let top_code = first_blocker.unwrap_or_else(|| {
            rows.iter()
                .filter_map(|row| row["reasonCode"].as_str())
                .find(|code| *code != "ready")
                .and_then(|code| match code {
                    "scheduled_next_window" => Some("scheduled_next_window"),
                    "metered_from_now" => Some("metered_from_now"),
                    _ => None,
                })
                .unwrap_or("ready")
        });
        Ok(
            serde_json::json!({"shareId":share_id,"configRevision":share.config_revision,"ready":ready,
            "capabilityReady":capability_ready || token_conversion_only,"checks":checks,
            "reason":if ready {None} else {Some("Some policies are invalid or a user's window needs reconcile")},
            "reasonCode":top_code,
            "activePricingRevision":tariff.as_ref().ok(),"meteredFromConfirmationRequired":true,
            "softLimit":true,"maximumParallel":4,"rows":rows}),
        )
        }).await
    }
    pub async fn router_supports_value_quotas(&self) -> bool {
        if !server_sqlite::is_committed(&self.config_dir).unwrap_or(false) {
            static REPORTED: std::sync::Once = std::sync::Once::new();
            REPORTED.call_once(|| {
                tracing::info!(
                    "USD-equivalent Share quotas stay unavailable until the Server SQLite authority is committed; pricing and watermark sync are skipped (Settings -> Storage)"
                )
            });
            return false;
        }
        self.value_quota_router_negotiated().await
    }
    async fn value_quota_router_negotiated(&self) -> bool {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .is_some_and(|(base, id, at, supported)| {
                supported.value_quotas
                    && at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
    }
    /// The Router's strict `ValueQuotaStatus` reader accepts unpriced fields.
    pub(crate) async fn value_quota_unpriced_router_negotiated(&self) -> bool {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .is_some_and(|(base, id, at, supported)| {
                supported.unpriced_fields
                    && at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
    }
    /// The Router's strict `valueQuota` reader accepts `unpricedUsage`.
    pub(crate) async fn value_unpriced_policy_router_negotiated(&self) -> bool {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .is_some_and(|(base, id, at, supported)| {
                supported.unpriced_policy
                    && at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
    }
    /// The Router accepts batched watermark projections.
    pub(crate) async fn value_watermark_batch_router_negotiated(&self) -> bool {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .is_some_and(|(base, id, at, supported)| {
                supported.watermark_batch
                    && at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
    }
    pub(crate) async fn resource_value_router_negotiated(&self) -> bool {
        let config = self.config_snapshot().await;
        self.router_quota_capability
            .read()
            .await
            .as_ref()
            .is_some_and(|(base, id, at, supported)| {
                supported.resource_value_quotas
                    && at.elapsed() < Duration::from_secs(300)
                    && config.router_api_base() == Some(base.as_str())
                    && config
                        .registered_router_identity()
                        .is_some_and(|identity| identity.installation_id == *id)
            })
    }
    pub(crate) async fn share_uses_value_quota(&self, share_id: &str, email: Option<&str>) -> bool {
        self.shares
            .read()
            .await
            .get(share_id)
            .and_then(|s| email.and_then(|e| s.user_grants.get(&e.to_ascii_lowercase())))
            .is_some_and(|g| g.active && g.policy.value_quota.is_some())
    }
    /// Market seats bind money to the price: an unpriced model is refused
    /// before send. Owner-managed grants meter it as an explicit $0 attempt.
    pub(crate) async fn share_value_quota_requires_price(
        &self,
        share_id: Option<&str>,
        email: Option<&str>,
    ) -> bool {
        let (Some(share_id), Some(email)) = (share_id, email) else {
            return false;
        };
        self.shares
            .read()
            .await
            .get(share_id)
            .and_then(|s| s.user_grants.get(&email.to_ascii_lowercase()))
            .is_some_and(|g| g.active && g.manager == ShareGrantManager::RouterShareMarket)
    }
    /// Called before persisting a candidate. Browser-supplied bindings are
    /// discarded by ShareStore; policy changes cannot reset collection.
    #[cfg(test)]
    pub(super) async fn prepare_value_bindings_at(
        &self,
        candidate: &mut ShareStore,
        previous: &ShareStore,
        now: i64,
    ) -> anyhow::Result<()> {
        let config = self.config_snapshot().await;
        let capable = self.router_supports_value_quotas().await;
        let providers = self.providers.read().await.clone();
        let usage = self.usage.read().await.clone();
        self.prepare_value_bindings_with_context(
            candidate,
            previous,
            now,
            &config,
            capable,
            &providers,
            Some(&usage),
            &BTreeSet::new(),
        )
    }
    /// USD grants and converted Token grants retain their metering bindings.
    /// A user's own policy edit that cannot be prepared fails the save; any
    /// other grant error (e.g. a background commit activating a due policy)
    /// leaves that grant untouched and never aborts the whole ShareStore.
    /// `usage` (when available) lets a natural-period policy start now from
    /// a provably empty window; without it the policy is scheduled.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_value_bindings_with_context(
        &self,
        candidate: &mut ShareStore,
        previous: &ShareStore,
        now: i64,
        config: &ServerConfig,
        capable: bool,
        providers: &ProviderStore,
        usage: Option<&crate::domain::usage::store::UsageStore>,
        converted: &BTreeSet<(String, String)>,
    ) -> anyhow::Result<()> {
        for share in &mut candidate.shares {
            let verified_surface = verified_text_bindings(share, providers);
            let old_share = previous.get(&share.id);
            let needs_prices = share.user_grants.iter().any(|(email, g)| {
                g.active
                    && g.policy.value_quota.is_some()
                    && old_share
                        .and_then(|s| s.user_grants.get(email))
                        .is_none_or(|old| {
                            !old.active
                                || old.policy != g.policy
                                || old.entitlement_id != g.entitlement_id
                                || (g.manager == ShareGrantManager::RouterShareMarket
                                    && g.value_metering.is_none())
                        })
            });
            let price_checks = if needs_prices && capable && verified_surface {
                self.value_model_coverage(share, providers, config, now)?
            } else {
                Vec::new()
            };
            // Market seats require every configured model to be priced. For
            // owner-managed grants an unpriced model is `ready` (metered at an
            // explicit $0); only a missing acknowledged tariff still blocks.
            let require_prices = |market: bool| -> anyhow::Result<()> {
                if let Some(check) = price_checks.iter().find(|check| {
                    if market {
                        !tariff::market_price_ready(check)
                    } else {
                        check["ready"] != true
                    }
                }) {
                    anyhow::bail!(
                        "VALUE_QUOTA_PRICE_COVERAGE: {}",
                        serde_json::to_string(check)?
                    );
                }
                Ok(())
            };
            let mut changed = false;
            for (email, grant) in &mut share.user_grants {
                if grant.active
                    && grant.manager == ShareGrantManager::RouterShareMarket
                    && grant.policy.value_quota.is_some()
                {
                    let old = old_share.and_then(|s| s.user_grants.get(email));
                    let original = grant.clone();
                    // A managed operation re-inserts the grant without a
                    // binding; that (or a policy change) is the edit case
                    // and must fail the save, so the Router sees the
                    // operation fail and an active managed USD grant is never
                    // persisted unbound. A background save of an already
                    // bound grant never aborts the store.
                    let managed_edit = grant.value_metering.is_none()
                        || old.is_none_or(|g| {
                            !g.active
                                || g.policy != grant.policy
                                || g.entitlement_id != grant.entitlement_id
                        });
                    if managed_edit {
                        require_prices(true)?;
                    }
                    match self.prepare_managed_value_grant(
                        &share.id,
                        email,
                        grant,
                        old,
                        now,
                        config,
                        capable,
                        verified_surface,
                    ) {
                        Ok(grant_changed) => changed |= grant_changed,
                        Err(error) if managed_edit => return Err(error),
                        Err(error) => {
                            *grant = original;
                            tracing::warn!(%error, share_id = %share.id, "USD quota preparation skipped for one managed grant; its stored state is unchanged");
                        }
                    }
                    continue;
                }
                if !grant.active
                    || grant.manager == ShareGrantManager::RouterShareMarket
                    || (grant.policy.value_quota.is_none()
                        && grant.pending_value_quota.is_none()
                        && old_share
                            .and_then(|s| s.user_grants.get(email))
                            .is_none_or(|g| g.policy.value_quota.is_none()))
                {
                    continue;
                }
                let old = old_share.and_then(|s| s.user_grants.get(email));
                let original = grant.clone();
                let requested = grant.policy.clone();
                // Manually applying a pending policy is still an owner edit.
                // Background activation starts with the current policy unchanged.
                let user_edit = converted.contains(&(share.id.clone(), email.clone()))
                    || old.is_none_or(|g| !g.active || g.policy != requested);
                if user_edit && grant.policy.value_quota.is_some() {
                    require_prices(false)?;
                }
                match self.prepare_value_grant(
                    &share.id,
                    email,
                    grant,
                    old,
                    now,
                    config,
                    capable,
                    verified_surface,
                    usage,
                    converted.contains(&(share.id.clone(), email.clone())),
                    old_share.is_none(),
                ) {
                    Ok(grant_changed) => changed |= grant_changed,
                    Err(error) if user_edit => return Err(error),
                    Err(error) => {
                        *grant = original;
                        tracing::warn!(%error, share_id = %share.id, "USD quota preparation skipped for one grant; its stored state is unchanged");
                    }
                }
            }
            if changed && old_share.is_none_or(|old| share.config_revision <= old.config_revision) {
                share.config_revision = share.config_revision.saturating_add(1).max(1);
            }
        }
        Ok(())
    }
    /// Router Share Market seat with a USD-equivalent quota. Metering is per
    /// contract (entitlement): the first USD upsert of a contract starts a
    /// binding metered from now. The ledger scope includes entitlementId, so
    /// old requests cannot leak into a new contract even at the same millisecond.
    /// Later upserts of the same entitlement (trial -> paid, suspend/resume,
    /// app-scope or integrity re-upserts) reuse that binding; only a changed
    /// amount, period or anchor starts a new policy epoch. Never scheduled,
    /// never back-dated to the window start, never calibrated by hand.
    #[allow(clippy::too_many_arguments)]
    fn prepare_managed_value_grant(
        &self,
        share_id: &str,
        email: &str,
        grant: &mut ShareUserGrant,
        old: Option<&ShareUserGrant>,
        now: i64,
        config: &ServerConfig,
        capable: bool,
        verified_surface: bool,
    ) -> anyhow::Result<bool> {
        let original = grant.clone();
        grant.pending_value_quota = None;
        if original.value_metering.is_none() {
            anyhow::ensure!(verified_surface, "VALUE_QUOTA_UNSUPPORTED_PROVIDER_SURFACE");
            anyhow::ensure!(
                capable,
                "VALUE_QUOTA_ROUTER_UPGRADE_OR_COMMITTED_STORAGE_REQUIRED"
            );
            let identity = grant_scope(config, share_id, email, grant)?;
            ledger::active_revision(&self.config_dir, &identity)?
                .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
        }
        let same_contract = old.filter(|g| {
            g.manager == ShareGrantManager::RouterShareMarket
                && g.entitlement_id.is_some()
                && g.entitlement_id == grant.entitlement_id
                && g.policy.value_quota.is_some()
        });
        let reusable = same_contract.and_then(|g| g.value_metering.clone().map(|b| (g, b)));
        let policy_changed = old.is_none_or(|g| {
            !g.active || g.policy != grant.policy || g.entitlement_id != grant.entitlement_id
        });
        if !policy_changed {
            if grant.value_metering.is_some() {
                // Background save of an unchanged, already bound seat.
                return Ok(*grant != original);
            }
            if let Some((_, mut binding)) = reusable.clone() {
                // Re-upsert of the same contract and policy: keep the binding
                // and refresh the pricing revision when it can be read.
                if let Some(revision) = scope(config, share_id, email)
                    .and_then(|identity| ledger::active_revision(&self.config_dir, &identity))
                    .ok()
                    .flatten()
                {
                    binding.pricing_revision = revision;
                }
                grant.value_metering = Some(binding);
                return Ok(*grant != original);
            }
        }
        anyhow::ensure!(verified_surface, "VALUE_QUOTA_UNSUPPORTED_PROVIDER_SURFACE");
        anyhow::ensure!(
            capable,
            "VALUE_QUOTA_ROUTER_UPGRADE_OR_COMMITTED_STORAGE_REQUIRED"
        );
        let identity = grant_scope(config, share_id, email, grant)?;
        if grant.policy.value_quota.as_ref().is_some_and(|quota| {
            quota.tariff_policy_id == crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY
        }) {
            anyhow::ensure!(
                ledger::resource_tariff_ready(&self.config_dir, &identity)?,
                "VALUE_QUOTA_RESOURCE_UPGRADE_REQUIRED"
            );
        }
        let revision = ledger::active_revision(&self.config_dir, &identity)?
            .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
        let mut binding = match reusable {
            Some((previous, mut binding)) => {
                if previous.policy.value_quota != grant.policy.value_quota
                    || previous.policy.token_period != grant.policy.token_period
                    || previous.policy.token_period_anchor_at_ms
                        != grant.policy.token_period_anchor_at_ms
                {
                    binding.quota_policy_epoch = crate::domain::sharing::quota_cycle::opaque_id();
                }
                binding
            }
            None => {
                ledger::begin_coverage(&self.config_dir, &identity, now)?;
                ValueMeteringBinding {
                    quota_policy_epoch: crate::domain::sharing::quota_cycle::opaque_id(),
                    value_metered_from_ms: now,
                    effective_from_ms: now,
                    pricing_revision: revision.clone(),
                }
            }
        };
        binding.pricing_revision = revision;
        grant.value_metering = Some(binding);
        // Validate that the window exists for the stored policy.
        window(grant, now)?;
        Ok(*grant != original)
    }
    #[allow(clippy::too_many_arguments)]
    fn prepare_value_grant(
        &self,
        share_id: &str,
        email: &str,
        grant: &mut ShareUserGrant,
        old: Option<&ShareUserGrant>,
        now: i64,
        config: &ServerConfig,
        capable: bool,
        verified_surface: bool,
        usage: Option<&crate::domain::usage::store::UsageStore>,
        converted: bool,
        brand_new_share: bool,
    ) -> anyhow::Result<bool> {
        let original = grant.clone();
        if !brand_new_share && conversion::needed(old, &grant.policy) {
            anyhow::ensure!(converted, "QUOTA_CONVERSION_PREVIEW_REQUIRED");
            if grant.policy.value_quota.is_some() {
                anyhow::ensure!(
                    capable && verified_surface,
                    "VALUE_QUOTA_UNSUPPORTED_PROVIDER_SURFACE"
                );
            }
            window(grant, now)?;
            grant.pending_value_quota = None;
            return Ok(*grant != original);
        }
        let requested = grant.policy.clone();
        let mut policy_changed = old.is_none_or(|g| g.policy != grant.policy || !g.active);
        let mut activating = None;
        // Keep the previous policy enforced until the scheduled activation.
        if let Some(pending) = grant.pending_value_quota.clone() {
            let background = old.is_some_and(|g| {
                crate::domain::sharing::capabilities::same_quota_terms(&g.policy, &requested)
            });
            if now >= pending.effective_from_ms && (background || requested == pending.policy) {
                grant.policy = pending.policy.clone();
                grant.pending_value_quota = None;
                grant.revision = grant.revision.saturating_add(1);
                policy_changed = true;
                activating = Some(pending.effective_from_ms);
            } else if requested == pending.policy {
                grant.policy = old.map(|g| g.policy.clone()).unwrap_or_default();
                policy_changed = false;
            } else if !background {
                // The owner replaced the scheduled policy with a new one.
                grant.pending_value_quota = None;
            }
        }
        if grant.policy.value_quota.is_none() {
            if grant.value_metering.is_none() {
                grant.value_metering = old.and_then(|g| g.value_metering.clone());
            }
            return Ok(*grant != original);
        }
        if policy_changed && activating.is_none() {
            anyhow::ensure!(verified_surface, "VALUE_QUOTA_UNSUPPORTED_PROVIDER_SURFACE");
            anyhow::ensure!(
                capable,
                "VALUE_QUOTA_ROUTER_UPGRADE_OR_COMMITTED_STORAGE_REQUIRED"
            );
        }
        let stored = old.and_then(|g| g.value_metering.clone());
        if !policy_changed {
            if grant.value_metering.is_none() {
                grant.value_metering = stored.clone();
            }
            if grant.value_metering.is_some() {
                return Ok(*grant != original);
            }
        }
        let identity = scope(config, share_id, email)?;
        if grant.policy.value_quota.as_ref().is_some_and(|quota| {
            quota.tariff_policy_id == crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY
        }) {
            anyhow::ensure!(
                ledger::resource_tariff_ready(&self.config_dir, &identity)?,
                "VALUE_QUOTA_RESOURCE_UPGRADE_REQUIRED"
            );
        }
        let revision = ledger::active_revision(&self.config_dir, &identity)?
            .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
        let prior_active = old
            .filter(|g| g.active && g.policy.value_quota.is_some())
            .and_then(|g| g.value_metering.clone());
        let reuse = prior_active.clone().or_else(|| {
            (activating.is_some() || !policy_changed)
                .then(|| stored.clone())
                .flatten()
        });
        let mut binding = match reuse {
            Some(binding) => binding,
            None => {
                ledger::begin_coverage(&self.config_dir, &identity, now)?;
                ValueMeteringBinding {
                    quota_policy_epoch: crate::domain::sharing::quota_cycle::opaque_id(),
                    value_metered_from_ms: now,
                    effective_from_ms: now,
                    pricing_revision: revision.clone(),
                }
            }
        };
        if policy_changed {
            binding.quota_policy_epoch = crate::domain::sharing::quota_cycle::opaque_id();
        }
        binding.pricing_revision = revision;
        if let Some(effective_from) = activating {
            binding.effective_from_ms = effective_from.min(now);
            grant.value_metering = Some(binding);
        } else if policy_changed {
            let empty_window = proven_empty_window_start(
                usage,
                share_id,
                email,
                old.is_none(),
                &grant.policy,
                now,
            );
            match activation_rule(old, &grant.policy, now, empty_window) {
                Activation::Immediate {
                    metered_from_ms,
                    cover_window,
                    ..
                } => {
                    if cover_window {
                        ledger::cover_from(&self.config_dir, &identity, metered_from_ms)?;
                    }
                    binding.value_metered_from_ms = metered_from_ms;
                    binding.effective_from_ms = now;
                    grant.value_metering = Some(binding);
                    // Validate that the window exists (e.g. an account cycle).
                    window(grant, now)?;
                }
                Activation::NextWindow => {
                    grant.value_metering = Some(binding.clone());
                    let effective = window(grant, now)?
                        .ends_at_ms
                        .context("VALUE_QUOTA_HISTORY_INCOMPLETE")?;
                    grant.pending_value_quota = Some(PendingValueQuota {
                        policy: grant.policy.clone(),
                        effective_from_ms: effective,
                        retain_access: old.is_some_and(|g| g.active),
                    });
                    binding.effective_from_ms = prior_active
                        .as_ref()
                        .map_or(effective, |b| b.effective_from_ms);
                    grant.policy = old.map(|g| g.policy.clone()).unwrap_or_default();
                    grant.usage = old.map(|g| g.usage.clone()).unwrap_or_default();
                    grant.usage_rebase = old.and_then(|g| g.usage_rebase.clone());
                    grant.usage_quota = old.and_then(|g| g.usage_quota);
                    grant.value_metering = Some(binding);
                }
            }
        } else {
            grant.value_metering = Some(binding);
        }
        Ok(*grant != original)
    }
    pub(crate) async fn activate_due_value_policies(
        &self,
        share_id: &str,
        now: i64,
    ) -> anyhow::Result<()> {
        let due = self.shares.read().await.get(share_id).is_some_and(|share| {
            share.user_grants.values().any(|grant| {
                grant.active
                    && grant
                        .pending_value_quota
                        .as_ref()
                        .is_some_and(|pending| pending.effective_from_ms <= now)
            })
        });
        if due {
            self.mutate_shares_immediate(|_| {}).await?;
        }
        Ok(())
    }
    fn known_revision_unsupported(&self, base: &str) -> bool {
        self.value_pricing_known_revision_unsupported
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(base)
    }
    pub(super) fn forget_value_pricing_known_revision_fallback(&self, base: &str) {
        if self
            .value_pricing_known_revision_unsupported
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(base)
        {
            tracing::info!(router = %base, "Router advertises knownRevision pricing fetch; leaving the {{}} fallback");
        }
    }
    async fn post_value_pricing_fetch(
        &self,
        http: &reqwest::Client,
        identity: &crate::domain::settings::config::RouterIdentity,
        base: &str,
        known: Option<&str>,
    ) -> anyhow::Result<reqwest::Response> {
        let mut payload = match known {
            Some(revision) => serde_json::json!({"knownRevision":revision}),
            None => serde_json::json!({}),
        };
        if self.resource_value_router_negotiated().await {
            payload["supportedTariffPolicies"] =
                serde_json::json!(["api-equivalent-v1", "api-equivalent-v2"]);
        }
        let request =
            client::signed_canonical_request(identity, "share_value_pricing_fetch", payload)?;
        Ok(http
            .post(format!(
                "{}/v1/shares/value-pricing/fetch",
                base.trim_end_matches('/')
            ))
            .timeout(Duration::from_secs(20))
            .json(&request)
            .send()
            .await?)
    }
    /// Sends the signed pricing ACK (`{"revision","storageSchema":6}`) and
    /// checks the echoed revision.
    async fn send_value_pricing_ack(
        http: &reqwest::Client,
        identity: &crate::domain::settings::config::RouterIdentity,
        base: &str,
        revision: &str,
    ) -> anyhow::Result<()> {
        let ack = client::signed_canonical_request(
            identity,
            "share_value_pricing_ack",
            serde_json::json!({"revision":revision,"storageSchema":6}),
        )?;
        let response: serde_json::Value = http
            .post(format!(
                "{}/v1/shares/value-pricing/ack",
                base.trim_end_matches('/')
            ))
            .timeout(Duration::from_secs(20))
            .json(&ack)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        anyhow::ensure!(
            response.get("revision").and_then(Value::as_str) == Some(revision),
            "value pricing ACK mismatch"
        );
        Ok(())
    }
    /// Recovery for a Router 409 `value_pricing_ack_missing`: re-sends the
    /// normal signed ACK for every listed revision installed locally.
    /// Revisions this installation never stored are logged and left alone
    /// (their grants keep their binding). Returns the number re-acknowledged.
    pub(super) async fn reacknowledge_value_pricing(
        &self,
        http: &reqwest::Client,
        config: &ServerConfig,
        revisions: &[String],
    ) -> usize {
        let (Some(identity), Some(base)) = (
            config.registered_router_identity(),
            config.router_api_base(),
        ) else {
            return 0;
        };
        let Ok(pricing_scope) = scope(config, "pricing", "pricing@local.invalid") else {
            return 0;
        };
        let mut acknowledged = 0;
        // The Router lists distinct revisions; a bounded count keeps a
        // malformed answer from fanning out into many requests.
        for revision in revisions.iter().take(16) {
            match ledger::snapshot_installed(&self.config_dir, &pricing_scope, revision) {
                Ok(true) => {}
                Ok(false) => {
                    tracing::warn!(%revision, "Router reports a missing pricing ACK for a revision this Server never installed; the grant is left unchanged");
                    continue;
                }
                Err(error) => {
                    tracing::warn!(%error, %revision, "pricing ACK recovery could not read local snapshots");
                    continue;
                }
            }
            match Self::send_value_pricing_ack(http, identity, base, revision).await {
                Ok(()) => {
                    acknowledged += 1;
                    tracing::info!(%revision, "re-acknowledged value pricing revision after Router ACK loss");
                }
                Err(error) => {
                    tracing::warn!(%error, %revision, "value pricing re-ACK failed; descriptor sync will retry later")
                }
            }
        }
        acknowledged
    }
    /// Heartbeat pricing sync. The fetch names the newest installed revision
    /// (`{"knownRevision"}`; `{}` before any install or for a Router that
    /// rejects the key). `{"unchanged":true}` installs and writes nothing.
    /// A full response for an installed revision re-ACKs it (the Router may
    /// have restored its database). Future revisions are validated, stored
    /// and acknowledged on receipt and activated locally at `effectiveFrom`,
    /// independently of later heartbeats. Until then, or offline, execution
    /// uses the last locally acknowledged active snapshot.
    pub(super) async fn sync_share_value_pricing(
        &self,
        config: &ServerConfig,
    ) -> anyhow::Result<()> {
        if !self.router_supports_value_quotas().await {
            return Ok(());
        }
        let identity = config
            .registered_router_identity()
            .context("Router identity unavailable")?;
        let base = config.router_api_base().context("Router URL unavailable")?;
        let pricing_scope = scope(config, "pricing", "pricing@local.invalid")?;
        let active = ledger::active_revision(&self.config_dir, &pricing_scope)?;
        let pending = ledger::pending_tariff(&self.config_dir, &pricing_scope)?;
        let newest = pending
            .as_ref()
            .map(|pending| pending.revision.clone())
            .or_else(|| active.clone());
        let http = self.http_client().await;
        let mut known = newest
            .as_deref()
            .filter(|_| !self.known_revision_unsupported(base));
        let mut response = self
            .post_value_pricing_fetch(&http, identity, base, known)
            .await?;
        if known.is_some() && response.status() == reqwest::StatusCode::BAD_REQUEST {
            // A Router built before knownRevision rejects any non-empty
            // fetch payload. Remember that for this Router (in memory) and
            // retry with the original empty payload right away.
            self.value_pricing_known_revision_unsupported
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(base.to_owned());
            tracing::warn!(router = %base, "Router rejected knownRevision pricing fetch; using the empty fetch payload for this Router");
            known = None;
            response = self
                .post_value_pricing_fetch(&http, identity, base, None)
                .await?;
        }
        let mut response = response.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            anyhow::ensure!(
                bytes.len().saturating_add(chunk.len())
                    <= crate::domain::usage::value_pricing::MAX_SNAPSHOT_BYTES + 65536,
                "value pricing response too large"
            );
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes)?;
        if body.get("unchanged") == Some(&Value::Bool(true)) {
            anyhow::ensure!(
                known.is_some() && body.get("revision").and_then(Value::as_str) == known,
                "value pricing unchanged-revision mismatch"
            );
            return Ok(());
        }
        let manifest: Option<PricingManifest> = serde_json::from_value(body)?;
        let Some(manifest) = manifest else {
            return Ok(());
        };
        anyhow::ensure!(
            manifest.installation_id == identity.installation_id
                && manifest.snapshot.revision()? == manifest.revision,
            "value pricing binding/hash mismatch"
        );
        // A transient capability cache loss or Router rollback must not replace
        // an installed resource tariff with a text-only tariff.
        if manifest.snapshot.schema_version == 1
            && ledger::resource_tariff_ready(&self.config_dir, &pricing_scope)?
        {
            anyhow::bail!("VALUE_QUOTA_RESOURCE_ROUTER_UPGRADE_REQUIRED");
        }
        // Already active, or already installed+acknowledged and scheduled.
        if active.as_deref() == Some(manifest.revision.as_str())
            || pending
                .as_ref()
                .is_some_and(|pending| pending.revision == manifest.revision)
        {
            Self::send_value_pricing_ack(&http, identity, base, &manifest.revision).await?;
            // Router rollback to an older content revision can supersede a
            // different pending revision. Never activate the withdrawn one.
            if pending
                .as_ref()
                .is_some_and(|p| p.revision != manifest.revision)
            {
                ledger::schedule_tariff(
                    &self.config_dir,
                    &pricing_scope,
                    &ledger::PendingTariff {
                        revision: manifest.revision.clone(),
                        effective_from_ms: manifest.effective_from_ms,
                    },
                    now_ms_i64(),
                )?;
            }
            return Ok(());
        }
        let config_dir = self.config_dir.clone();
        let install_scope = pricing_scope.clone();
        let install_manifest = manifest.clone();
        tokio::task::spawn_blocking(move || {
            ledger::install_snapshot(
                &config_dir,
                &install_scope,
                &install_manifest.revision,
                &install_manifest.snapshot,
                now_ms_i64(),
            )
        })
        .await
        .context("value pricing install task panicked")??;
        Self::send_value_pricing_ack(&http, identity, base, &manifest.revision).await?;
        ledger::schedule_tariff(
            &self.config_dir,
            &pricing_scope,
            &ledger::PendingTariff {
                revision: manifest.revision.clone(),
                effective_from_ms: manifest.effective_from_ms,
            },
            now_ms_i64(),
        )?;
        // Admission always prices against the active revision; bindings do
        // not need rewriting, so no Share mutation happens here.
        Ok(())
    }
    /// Settles an admitted attempt that produced no usage log (see
    /// `ValueAttemptGuard`). A no-op when the usage log already settled it.
    pub(crate) async fn settle_value_attempt_outcome(
        &self,
        request_id: &str,
        attempt_id: &str,
        outcome: ledger::AttemptOutcome,
    ) {
        let config_dir = self.config_dir.clone();
        let (request, attempt) = (request_id.to_owned(), attempt_id.to_owned());
        let result = tokio::task::spawn_blocking(move || {
            ledger::settle_attempt_outcome(&config_dir, &request, &attempt, outcome)
        })
        .await;
        match result {
            Ok(Ok(true)) => {
                tracing::debug!(%request_id, ?outcome, "USD attempt settled without a usage log");
                self.value_watermark_dirty.notify_one();
                // Mirror terminal evidence to the one-time trial budget.
                if let Err(error) = self.sync_market_trial_value(Some(request_id), false).await {
                    tracing::error!(%error, %request_id, "USD trial usage could not be mirrored; Market admission is paused until restart re-derives it");
                    self.mark_quota_usage_degraded();
                }
            }
            Ok(Ok(false)) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error, %request_id, "USD attempt outcome settlement failed; the sweeper will retry")
            }
            Err(error) => tracing::warn!(%error, "USD attempt outcome task panicked"),
        }
    }
    /// Periodic/startup recovery for attempts left pending (see
    /// `ledger::sweep_stale_attempts`).
    pub(crate) async fn sweep_value_quota_attempts(&self, started_before_ms: i64) {
        if !server_sqlite::is_committed(&self.config_dir).unwrap_or(false) {
            return;
        }
        let config_dir = self.config_dir.clone();
        match tokio::task::spawn_blocking(move || {
            ledger::sweep_stale_attempts(&config_dir, started_before_ms)
        })
        .await
        {
            Ok(Ok(report))
                if report.from_usage_log + report.outcome_unknown + report.blocked > 0 =>
            {
                tracing::info!(
                    from_usage_log = report.from_usage_log,
                    outcome_unknown = report.outcome_unknown,
                    blocked_windows = report.blocked,
                    "settled stale USD-equivalent quota attempts"
                );
                self.value_watermark_dirty.notify_one();
            }
            Ok(Ok(_)) if started_before_ms == 0 => return,
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::warn!(%error, "USD quota sweeper failed; will retry"),
            Err(error) => tracing::warn!(%error, "USD quota sweeper task panicked"),
        }
        // Every run (including the startup one) re-derives USD trial usage,
        // which also covers settlements whose direct mirror failed.
        if let Err(error) = self.sync_market_trial_value(None, false).await {
            tracing::warn!(%error, "USD trial usage reconciliation failed; will retry");
        }
    }
    /// Folds settled USD-equivalent usage of Trial-phase requests from the
    /// value ledger into `trialValueUsedPicos` (`market_trials::record_value`).
    /// The ledger is the durable source and the entitlement counter a
    /// monotone mirror: the startup pass and every sweeper run re-derive it,
    /// so a crash between a ledger commit and this Share save is repaired
    /// before it can under-count, and replays at worst keep a higher amount.
    /// `in_workspace` is set by callers already holding the workspace gate.
    pub(crate) async fn sync_market_trial_value(
        &self,
        only: Option<&str>,
        in_workspace: bool,
    ) -> anyhow::Result<bool> {
        if !server_sqlite::is_committed(&self.config_dir)? {
            return Ok(false);
        }
        let requests = market_trial_value_requests(&*self.shares.read().await, only);
        if requests.is_empty() {
            return Ok(false);
        }
        let config_dir = self.config_dir.clone();
        let totals =
            tokio::task::spawn_blocking(move || read_market_trial_value(&config_dir, &requests))
                .await
                .context("USD trial usage read task panicked")??;
        if !market_trial_value_grows(&*self.shares.read().await, &totals) {
            return Ok(false);
        }
        let apply = |store: &mut crate::domain::sharing::shares::ShareStore| {
            apply_market_trial_value(store, &totals)
        };
        let changed = if in_workspace {
            self.try_mutate_shares_in_workspace_transaction(apply)
                .await??
        } else {
            self.try_mutate_shares_immediate(apply).await??
        };
        if changed {
            self.router_share_sync_wakeup.notify_one();
        }
        Ok(changed)
    }
    // Kept only for the existing text-contract fixtures. Production always
    // supplies the prepared resource plan through admit_share_value_request.
    #[cfg(test)]
    pub(crate) async fn admit_share_value_text(
        self: &Arc<Self>,
        context: &UsageLogContext,
        model: &str,
        tier: Option<&'static str>,
        estimate: RiskEstimate,
        verified: bool,
    ) -> anyhow::Result<Option<ValueAttemptGuard>> {
        self.admit_share_value_request(context, model, tier, estimate, verified, None)
            .await
    }
    /// Re-read current authorization and persist unit-independent admission
    /// under the short Share commit gate, before upstream generation I/O.
    pub(crate) async fn admit_share_value_request(
        self: &Arc<Self>,
        context: &UsageLogContext,
        effective_model: &str,
        effective_tier: Option<&'static str>,
        estimate: RiskEstimate,
        verified_surface: bool,
        mut resource_plan: Option<crate::domain::usage::value_pricing::ResourcePlan>,
    ) -> anyhow::Result<Option<ValueAttemptGuard>> {
        let Some(share_id) = &context.share_id else {
            return Ok(None);
        };
        if context.is_health_check && share_id.starts_with("test-share:") {
            return Ok(None);
        }
        let config = self.config_snapshot().await;
        let providers = self.providers.read().await;
        let accounts = self.accounts.read().await;
        // Serializes policy reads + durable admission with policy commits. The
        // gate is released before any upstream I/O or response body lifetime.
        let usage = self.usage.read().await;
        let _admission = self.shares_persistence.gate.lock().await;
        let grant_capabilities;
        {
            let shares = self.shares.read().await;
            let share = shares.get(share_id).context("VALUE_QUOTA_SHARE_REVOKED")?;
            grant_capabilities = share.grant_capabilities.is_some();
            let has_operation_policy = grant_capabilities || share.capability_policy.is_some();
            if let Some(plan) = &mut resource_plan {
                plan.policy_revision = has_operation_policy.then_some(share.config_revision);
                if !matches!(
                    context.operation,
                    crate::domain::usage::store::InferenceOperation::ImageEdit
                ) {
                    for op in
                        crate::domain::sharing::capability_intent::model_operations_for_request(
                            effective_model,
                            Some(plan),
                        )
                    {
                        if !plan.operations.contains(&op) {
                            plan.operations.push(op);
                        }
                        plan.quantities.entry(op.resource().into()).or_insert(1);
                        plan.requires_v2 = true;
                    }
                }
            }
            if has_operation_policy {
                if let Some(plan) = &mut resource_plan {
                    if plan.continuation {
                        let scope = crate::repository::server_sqlite::capability_context::scope(
                            &config, context,
                        )?;
                        let inherited =
                            crate::repository::server_sqlite::capability_context::previous(
                                &self.config_dir,
                                &scope,
                                plan.binding_fingerprint
                                    .as_deref()
                                    .context("CAPABILITY_STATE_CHANGED")?,
                                plan.previous_response_id
                                    .as_deref()
                                    .context("CAPABILITY_CONTEXT_REQUIRED")?,
                                now_ms_i64(),
                            )?;
                        // Only executable controls survive continuation. Prior
                        // understanding inputs are not a new audio/image debit.
                        let inherited_resources = inherited
                            .operations
                            .iter()
                            .map(|op| op.resource())
                            .collect::<std::collections::BTreeSet<_>>();
                        plan.operations.extend(inherited.operations);
                        plan.operations.sort();
                        plan.operations.dedup();
                        for (key, value) in inherited.quantities.into_iter().filter(|(key, _)| {
                            inherited_resources.contains(key.split('/').next().unwrap_or(key))
                        }) {
                            let count = plan.quantities.entry(key).or_default();
                            *count = (*count).max(value);
                        }
                        plan.requires_v2 |= !inherited_resources.is_empty();
                        plan.continuation = false;
                    }
                }
            }
            self.check_share_capabilities(
                share,
                context,
                effective_model,
                resource_plan.as_ref(),
                ShareCapabilityRuntime {
                    providers: &providers,
                    accounts: &accounts,
                },
                &config,
            )?;
            if let Some(plan) = resource_plan
                .as_ref()
                .filter(|_| has_operation_policy && !context.is_health_check)
            {
                crate::repository::server_sqlite::capability_context::admit(
                    &self.config_dir,
                    &crate::repository::server_sqlite::capability_context::scope(&config, context)?,
                    context
                        .request_id
                        .as_deref()
                        .context("CAPABILITY_STATE_CHANGED")?,
                    context.attempt_count.unwrap_or(1),
                    plan,
                    now_ms_i64(),
                )?;
            }
        }
        drop(accounts);
        drop(providers);
        if context.is_health_check {
            return Ok(None);
        }
        let Some(email) = &context.user_email else {
            return Ok(None);
        };
        let (free_access, grant, trial) = {
            let shares = self.shares.read().await;
            let share = shares.get(share_id).context("VALUE_QUOTA_SHARE_REVOKED")?;
            if !share.enabled
                || share.status != "active"
                || share.expires_at.is_some_and(|at| at <= now_ms_i64())
                || share
                    .token_limit
                    .is_some_and(|cap| share.tokens_used >= cap)
            {
                return Err(ValueQuotaRejection::new(
                    ValueQuotaRejectionKind::AuthorizationRevoked,
                )
                .into());
            }
            if context.quota_app.is_some_and(|app| {
                !crate::domain::sharing::shares::share_app_api_enabled(share, app)
            }) {
                return Err(ValueQuotaRejection::new(
                    ValueQuotaRejectionKind::AuthorizationRevoked,
                )
                .into());
            }
            let grant = share.user_grants.get(&email.to_ascii_lowercase()).cloned();
            if grant.as_ref().filter(|g| g.active).is_some_and(|g| {
                !g.policy.allowed_apps.is_empty()
                    && context
                        .quota_app
                        .is_none_or(|app| !g.policy.allowed_apps.contains(&app))
            }) {
                return Err(ValueQuotaRejection::new(
                    ValueQuotaRejectionKind::AuthorizationRevoked,
                )
                .into());
            }
            let mut trial = None;
            if let Some(grant) = grant.as_ref().filter(|g| {
                g.manager == ShareGrantManager::RouterShareMarket && g.policy.value_quota.is_some()
            }) {
                let id = grant
                    .entitlement_id
                    .as_deref()
                    .context("VALUE_QUOTA_ENTITLEMENT_REQUIRED")?;
                // Only a versioned (trial or paid) entitlement is admitted
                // through a market request receipt; see `market_trials::admit`
                // and the `has_market` gate before it. A free rental has no
                // phase, so it never gets a receipt; the grant checks around
                // this block (active, allowed apps, expiry) still fence it.
                if share.market_entitlements.contains_key(id)
                    && context
                        .request_id
                        .as_ref()
                        .and_then(|id| share.market_requests.get(id))
                        .is_none_or(|receipt| {
                            receipt.entitlement_id != id
                                || !receipt.email.eq_ignore_ascii_case(email)
                        })
                {
                    return Err(ValueQuotaRejection::new(
                        ValueQuotaRejectionKind::AuthorizationRevoked,
                    )
                    .into());
                }
                if let Some(state) = share.market_entitlements.get(id).filter(|e| {
                    e.phase == crate::domain::sharing::router_contract::ShareMarketPhase::Trial
                }) {
                    if let (Some(allowance), Some(limit)) = (
                        &state.trial_value_allowance_usd_micros,
                        &state.trial_value_limit_usd_micros,
                    ) {
                        let scope_used = share
                            .market_entitlements
                            .values()
                            .filter(|e| e.trial_scope_id == state.trial_scope_id)
                            .try_fold(0i128, |total, e| -> anyhow::Result<i128> {
                                total
                                    .checked_add(
                                        crate::domain::usage::value_pricing::unsigned_decimal(
                                            &e.trial_value_used_picos,
                                        )?,
                                    )
                                    .context("value quota arithmetic overflow")
                            })?;
                        trial = Some(ledger::MarketTrialBudget {
                            scope_id: state.trial_scope_id.clone(),
                            entitlement_id: id.into(),
                            allowance_micros: allowance.clone(),
                            limit_micros: limit.clone(),
                            scope_used_picos: scope_used.to_string(),
                            used_picos: state.trial_value_used_picos.clone(),
                        });
                    }
                }
            }
            (share.free_access, grant, trial)
        };
        let grant = if let Some(grant) = grant.filter(|grant| grant.active) {
            grant
        } else {
            // Free-access traffic does not acquire a revoked individual's
            // policy. Private Shares still reject a revocation that raced
            // the initial authorization check.
            if !free_access {
                return Err(ValueQuotaRejection::new(
                    ValueQuotaRejectionKind::AuthorizationRevoked,
                )
                .into());
            }
            ShareUserGrant {
                email: email.to_ascii_lowercase(),
                active: true,
                ..Default::default()
            }
        };
        let now = now_ms_i64();
        if grant.policy.expires_at.is_some_and(|at| at <= now) {
            return Err(
                ValueQuotaRejection::new(ValueQuotaRejectionKind::AuthorizationRevoked).into(),
            );
        }
        if let Some(limit) = grant.policy.token_limit {
            let view = crate::domain::sharing::shares::quota_view_from_history(
                &usage, share_id, email, &grant, now,
            )
            .map_err(anyhow::Error::msg)?;
            let used = view.effective_tokens_used.max(
                crate::domain::sharing::shares::effective_grant_tokens_for_policy(&grant, now),
            );
            if used >= limit {
                return Err(ValueQuotaRejection {
                    kind: ValueQuotaRejectionKind::Exhausted,
                    resets_at_ms: view.window_ends_at_ms,
                }
                .into());
            }
        }
        if let Some(limit) = grant
            .policy
            .token_limit
            .filter(|_| grant.quota_conversion_id.is_some())
        {
            let mut bound = grant.clone();
            if bound.value_metering.is_none() {
                bound.value_metering = Some(ValueMeteringBinding {
                    quota_policy_epoch: "evidence".into(),
                    value_metered_from_ms: 0,
                    effective_from_ms: 0,
                    pricing_revision: String::new(),
                });
            }
            let w = window(&bound, now)?;
            let identity = grant_scope(&config, share_id, email, &grant)?;
            // SQLite read on the blocking pool, never on the async runtime.
            let (pending, complete) = {
                let (dir, scope, window, request) = (
                    self.config_dir.clone(),
                    identity.clone(),
                    w.clone(),
                    context.request_id.clone(),
                );
                tokio::task::spawn_blocking(move || {
                    ledger::evidence::pending_tokens(&dir, &scope, &window, request.as_deref())
                })
                .await
                .context("Token evidence task panicked")??
            };
            let view = crate::domain::sharing::shares::quota_view_from_history(
                &usage, share_id, email, &grant, now,
            )
            .map_err(anyhow::Error::msg)?;
            if !complete {
                return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Blocked).into());
            }
            if view.effective_tokens_used.saturating_add(pending) >= limit {
                return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Busy).into());
            }
        }
        let enforce = grant.policy.value_quota.is_some();
        if !enforce
            && (!server_sqlite::is_committed(&self.config_dir).unwrap_or(false)
                || scope(&config, share_id, email).is_err())
        {
            return Ok(None);
        }
        let mut quota = grant.policy.value_quota.clone().unwrap_or_else(|| {
            crate::domain::usage::value_pricing::ValueQuota {
                unpriced_usage: Default::default(),
                limit_usd_micros: "1".into(),
                tariff_policy_id: if resource_plan.as_ref().is_some_and(|p| p.requires_v2) {
                    crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY
                } else {
                    crate::domain::usage::value_pricing::TARIFF_POLICY
                }
                .into(),
            }
        });
        if enforce && grant_capabilities && grant.manager != ShareGrantManager::RouterShareMarket {
            quota.unpriced_usage = crate::domain::usage::value_pricing::UnpricedUsage::Reject;
            if resource_plan.as_ref().is_some_and(|plan| plan.requires_v2) {
                quota.tariff_policy_id =
                    crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY.into();
            }
        }
        let result = async {
            let binding = if enforce {
                grant
                    .value_metering
                    .clone()
                    .context("VALUE_QUOTA_BINDING_UNAVAILABLE")?
            } else {
                // A legacy future USD binding must not suppress today's
                // independent Token facts or mark healthy storage degraded.
                ValueMeteringBinding {
                    quota_policy_epoch: "evidence".into(),
                    value_metered_from_ms: 0,
                    effective_from_ms: 0,
                    pricing_revision: String::new(),
                }
            };
            anyhow::ensure!(
                !enforce || verified_surface,
                "VALUE_QUOTA_UNVERIFIED_SURFACE"
            );
            // An owner-managed grant meters an unknown tier as `tier_unpriced`
            // ($0, re-priced later); a Market seat still refuses before send.
            let tier = effective_tier
                .or_else(|| {
                    (!enforce || grant.manager != ShareGrantManager::RouterShareMarket)
                        .then_some("unknown")
                })
                .ok_or_else(|| crate::domain::usage::value_pricing::PriceRejection {
                    reason_code: "tier_unknown",
                    model: crate::domain::usage::value_pricing::diagnostic_identity(
                        effective_model,
                    ),
                    tier: "unknown".into(),
                    resource_dimensions: Vec::new(),
                    active_pricing_revision: None,
                    pending_pricing_revision: None,
                    effective_from_ms: None,
                })?;
            let started = i64::try_from(
                context
                    .started_at_ms
                    .context("value quota start time missing")?,
            )?;
            anyhow::ensure!(
                now_ms_i64() >= binding.effective_from_ms,
                "VALUE_QUOTA_SCHEDULED"
            );
            let identity = grant_scope(&config, share_id, email, &grant)?;
            let mut bound_grant = grant.clone();
            bound_grant.value_metering = Some(binding.clone());
            let w = window(&bound_grant, now).or_else(|error| {
                if enforce {
                    Err(error)
                } else {
                    Ok(ledger::Window {
                        account: None,
                        id: "evidence".into(),
                        starts_at_ms: 0,
                        ends_at_ms: None,
                        metered_from_ms: 0,
                    })
                }
            })?;
            let request_id = context
                .request_id
                .clone()
                .context("value quota request identity missing")?;
            let attempt_id = context.attempt_count.unwrap_or(1).max(1).to_string();
            let parallel_limit = grant.policy.parallel_limit.unwrap_or(4).min(4);
            let config_dir = self.config_dir.clone();
            let model = effective_model.to_owned();
            let attribution = context.quota_attribution.clone();
            let (blocking_request, blocking_attempt) = (request_id.clone(), attempt_id.clone());
            tokio::task::spawn_blocking(move || {
                let revision = if enforce {
                    ledger::active_revision(&config_dir, &identity)?
                        .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?
                } else {
                    String::new()
                };
                let admission = ledger::Admission {
                    attribution,
                    resource_plan,
                    enforce,
                    scope: &identity,
                    window: &w,
                    policy_epoch: &binding.quota_policy_epoch,
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: &blocking_request,
                    attempt_id: &blocking_attempt,
                    effective_model: &model,
                    effective_tier: tier,
                    started_at_ms: started,
                    estimate,
                    parallel_limit,
                };
                if !enforce {
                    return ledger::evidence::admit_shadow(
                        &config_dir,
                        &admission,
                        verified_surface,
                    );
                }
                match trial.as_ref() {
                    Some(trial) => {
                        ledger::admit_with_market_trial(&config_dir, &admission, Some(trial))
                    }
                    None => ledger::admit(&config_dir, &admission),
                }
            })
            .await
            .context("value quota admission task panicked")??;
            Ok::<_, anyhow::Error>(ValueAttemptGuard {
                state: self.clone(),
                request_id,
                attempt_id,
                phase: AtomicU8::new(PHASE_NOT_SENT),
                enforced: enforce,
            })
        }
        .await
        .map_err(|error| {
            if ledger::is_storage_busy(&error) {
                ValueQuotaRejection::new(ValueQuotaRejectionKind::StorageBusy).into()
            } else {
                error
            }
        });
        if let Err(error) = &result {
            if !enforce {
                self.mark_quota_usage_degraded();
                tracing::error!(%error, share_id, "Token request metering evidence could not be persisted; conversions remain unavailable");
                return Ok(None);
            }
            metrics::counter!("share_value_quota_rejections_total","reason"=>rejection_reason(error))
                .increment(1);
        }
        result.map(Some)
    }
    /// One user's status error never fails the list: that row reports
    /// `meteringStatus: "unavailable"` with a machine `reasonCode`.
    pub(crate) async fn value_quota_statuses(&self, share_id: &str) -> anyhow::Result<Vec<Value>> {
        self.value_quota_rows(share_id, false).await
    }
    /// Rows returned after a usage edit. A row whose status cannot be read
    /// is `{"email","error":{"code"}}` instead of a degraded status, so a
    /// client merging the response never overwrites good data with it.
    pub(crate) async fn value_quota_edit_statuses(
        &self,
        share_id: &str,
    ) -> anyhow::Result<Vec<Value>> {
        self.value_quota_rows(share_id, true).await
    }
    async fn value_quota_rows(
        &self,
        share_id: &str,
        edit_response: bool,
    ) -> anyhow::Result<Vec<Value>> {
        let config = self.config_snapshot().await;
        let now = now_ms_i64();
        let share = self
            .shares
            .read()
            .await
            .get(share_id)
            .cloned()
            .context("Share not found")?;
        let unpriced_fields = self.value_quota_unpriced_router_negotiated().await;
        let mut result = Vec::new();
        for (email, grant) in share.user_grants.iter().filter(|(_, g)| metered_grant(g)) {
            let row = match value_status(
                &self.config_dir,
                &config,
                share_id,
                email,
                grant,
                now,
                unpriced_fields,
            ) {
                Ok(status) => {
                    let code = match status.metering_status.as_str() {
                        "blocked" => "blocked_needs_reconcile",
                        "scheduled" => "scheduled_next_window",
                        _ => "ready",
                    };
                    let mut row = serde_json::to_value(status)?;
                    row["reasonCode"] = Value::from(code);
                    if let Some(pending) = &grant.pending_value_quota {
                        row["pendingValueQuota"] = serde_json::json!({
                            "effectiveFromMs": pending.effective_from_ms,
                            "limitUsdMicros": pending.policy.value_quota.as_ref().map(|q| q.limit_usd_micros.clone()),
                        });
                    }
                    row
                }
                Err(error) if edit_response => {
                    tracing::debug!(%error, %share_id, "one USD quota status is unavailable after an edit");
                    serde_json::json!({"email":email,"error":{"code":status_reason_code(&error)}})
                }
                Err(error) => {
                    tracing::debug!(%error, %share_id, "one USD quota status is unavailable");
                    serde_json::json!({"email":email,"meteringStatus":"unavailable",
                        "reasonCode":status_reason_code(&error),"syncedAtMs":now})
                }
            };
            result.push(row);
        }
        Ok(result)
    }
    pub(crate) async fn review_legacy_quota_credit(
        &self,
        share_id: &str,
        email: &str,
        actor: String,
        digest: Option<String>,
        reason: Option<String>,
    ) -> anyhow::Result<Value> {
        let config = self.config_snapshot().await;
        let shares = self.shares.read().await;
        let grant = shares
            .get(share_id)
            .and_then(|share| share.user_grants.get(email))
            .filter(|g| g.active && g.policy.value_quota.is_some())
            .with_context(|| {
                format!(
                    "{VALUE_QUOTA_NOT_ACTIVE}: active USD-equivalent grant required for {email}"
                )
            })?;
        anyhow::ensure!(
            grant.manager != ShareGrantManager::RouterShareMarket,
            "{VALUE_QUOTA_TARGET_INVALID}: Share Market managed users are read-only"
        );
        let identity = grant_scope(&config, share_id, email, grant)?;
        let w = window(grant, now_ms_i64())?;
        let epoch = grant
            .value_metering
            .as_ref()
            .context("VALUE_QUOTA_BINDING_UNAVAILABLE")?
            .quota_policy_epoch
            .clone();
        let dir = self.config_dir.clone();
        anyhow::ensure!(
            digest.is_some() == reason.is_some() && !actor.trim().is_empty(),
            "{VALUE_QUOTA_TARGET_INVALID}: provide an actor and pair the reviewed digest with a reason"
        );
        let apply = digest.is_some();
        let receipt = tokio::task::spawn_blocking(move || {
            ledger::legacy_credit::review(
                &dir,
                &identity,
                &w,
                &epoch,
                &actor,
                digest.as_deref().zip(reason.as_deref()),
            )
        })
        .await
        .context("legacy credit review failed")??;
        drop(shares);
        if apply {
            self.value_watermark_dirty.notify_one();
        }
        Ok(receipt)
    }

    pub(crate) async fn value_quota_breakdown(
        &self,
        share_id: &str,
        email: &str,
    ) -> anyhow::Result<Value> {
        let config = self.config_snapshot().await;
        let grant = self
            .shares
            .read()
            .await
            .get(share_id)
            .and_then(|share| share.user_grants.get(email))
            .filter(|grant| grant.active && grant.policy.value_quota.is_some())
            .cloned()
            .with_context(|| {
                format!(
                    "{VALUE_QUOTA_NOT_ACTIVE}: active USD-equivalent grant required for {email}"
                )
            })?;
        let identity = grant_scope(&config, share_id, email, &grant)?;
        let dir = self.config_dir.clone();
        tokio::task::spawn_blocking(move || {
            let now = now_ms_i64();
            let w = window(&grant, now)?;
            let binding = grant
                .value_metering
                .as_ref()
                .context("VALUE_QUOTA_BINDING_UNAVAILABLE")?;
            ledger::active_revision(&dir, &identity)?;
            let data = ledger::breakdown::read(&dir, &identity, &w)?;
            let status = project_value_status(
                &grant,
                binding,
                &identity.email,
                &w,
                data.pricing_revision,
                data.status,
                Some(data.unpriced),
                now,
            );
            Ok(serde_json::json!({"scope":identity,"status":status,"rows":data.rows}))
        })
        .await
        .context("quota breakdown task failed")?
    }

    pub(crate) fn value_quota_diagnostics(&self, share_id: &str) -> anyhow::Result<Value> {
        ledger::diagnostics(&self.config_dir, share_id)
    }
    /// Pushes changed USD window projections to the Router. With the batch
    /// capability every changed grant goes out in signed batches of
    /// [`WATERMARK_BATCH`]; an older Router gets at most 16 single requests
    /// per run, rotating through the grants. All ledger reads and writes run
    /// on the blocking pool. `maintenance` (heartbeat only) also compacts
    /// terminal history and runs the daily retention pass.
    pub(super) async fn sync_share_value_watermarks(
        &self,
        config: &ServerConfig,
        maintenance: bool,
    ) -> anyhow::Result<()> {
        if !self.router_supports_value_quotas().await {
            return Ok(());
        }
        let Ok(_sync) = self.value_watermark_sync.try_lock() else {
            if !maintenance {
                self.value_watermark_dirty.notify_one();
            }
            return Ok(());
        };
        if maintenance {
            self.maintain_value_history(config).await;
        }
        let identity = config
            .registered_router_identity()
            .context("Router binding unavailable")?;
        let base = config.router_api_base().context("Router URL unavailable")?;
        let mut grants = self
            .shares
            .read()
            .await
            .shares
            .iter()
            .flat_map(|s| {
                s.user_grants
                    .iter()
                    .filter(|(_, g)| metered_grant(g))
                    .map(|(email, g)| ((s.id.clone(), email.clone()), g.clone()))
            })
            .collect::<Vec<_>>();
        if grants.is_empty() {
            return Ok(());
        }
        let batch = self.value_watermark_batch_router_negotiated().await;
        let unpriced_fields = self.value_quota_unpriced_router_negotiated().await;
        let sync_scope = scope(config, "sync", "sync@local.invalid")?;
        let (dir, projection_config) = (self.config_dir.clone(), config.clone());
        let cursor_scope = sync_scope.clone();
        let pending = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            grants.sort_by(|a, b| a.0.cmp(&b.0));
            {
                let last: Option<(String, String)> =
                    serde_json::from_str(&ledger::value_sync_cursor(&dir, &cursor_scope)?).ok();
                if let Some(position) =
                    last.and_then(|last| grants.iter().position(|(key, _)| key > &last))
                {
                    grants.rotate_left(position);
                }
            }
            let now = now_ms_i64();
            let mut pending = Vec::new();
            for ((id, email), grant) in grants {
                if !batch && pending.len() >= LEGACY_WATERMARK_SENDS {
                    break;
                }
                let status = match value_status(
                    &dir,
                    &projection_config,
                    &id,
                    &email,
                    &grant,
                    now,
                    unpriced_fields,
                ) {
                    Ok(status) => status,
                    Err(error) => {
                        tracing::debug!(%error,"one value quota projection is unavailable; continuing other users");
                        continue;
                    }
                };
                let identity_scope = grant_scope(&projection_config, &id, &status.email, &grant)?;
                match ledger::projection_needs_sync(&dir, &identity_scope, &status, now) {
                    Ok(true) => pending.push((id, email, identity_scope, status)),
                    Ok(false) => {}
                    Err(error) => {
                        tracing::warn!(%error,"value quota projection retry state unavailable")
                    }
                }
            }
            Ok(pending)
        })
        .await
        .context("value watermark projection task panicked")??;
        if pending.is_empty() {
            return Ok(());
        }
        let base = base.trim_end_matches('/');
        let mut acks = Vec::new();
        let mut cursor = None;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        if batch {
            for chunk in watermark_chunks(&pending)? {
                if tokio::time::Instant::now() >= deadline {
                    break;
                }
                cursor = chunk
                    .last()
                    .map(|(id, email, _, _)| (id.clone(), email.clone()));
                let items: Vec<Value> = chunk
                    .iter()
                    .map(|(id, _, _, status)| serde_json::json!({"shareId":id,"status":status}))
                    .collect();
                let request = client::signed_canonical_request(
                    identity,
                    "share_value_quota_watermarks",
                    serde_json::json!({"items":items}),
                )?;
                let response = self
                    .http_client()
                    .await
                    .post(format!("{base}/v1/shares/value-quota-watermarks"))
                    .timeout(deadline.saturating_duration_since(tokio::time::Instant::now()))
                    .json(&request)
                    .send()
                    .await;
                let results = match response {
                    Ok(response) if response.status().is_success() => {
                        response.json::<Value>().await.ok()
                    }
                    Ok(response) => {
                        tracing::debug!(status=%response.status(),"value watermark batch awaits descriptor synchronization");
                        None
                    }
                    Err(error) => {
                        tracing::debug!(%error,"value watermark batch will retry without blocking heartbeat");
                        None
                    }
                };
                let Some(results) = results else {
                    break;
                };
                let results = results
                    .get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for (id, email, identity_scope, status) in chunk {
                    let mut matching = results.iter().filter(|item| {
                        item.get("shareId").and_then(Value::as_str) == Some(id.as_str())
                            && item.get("email").and_then(Value::as_str)
                                == Some(status.email.as_str())
                    });
                    let unique = matching.next().filter(|_| matching.next().is_none());
                    let mark = unique
                        .filter(|item| {
                            item.get("shareId").and_then(Value::as_str) == Some(id.as_str())
                                && item.get("email").and_then(Value::as_str)
                                    == Some(status.email.as_str())
                        })
                        .and_then(|item| {
                            if item.get("ok").and_then(Value::as_bool) == Some(true) {
                                item.get("usageWatermark").and_then(Value::as_u64)
                            } else {
                                let reason =
                                    item.get("error").and_then(Value::as_str).unwrap_or("");
                                tracing::debug!(share_id = %id, %email, %reason,
                                    "value watermark item awaits descriptor synchronization");
                                None
                            }
                        });
                    if let Some(mark) = mark {
                        acks.push((identity_scope.clone(), status.clone(), mark));
                    }
                }
            }
        } else {
            for (id, email, identity_scope, status) in &pending {
                if tokio::time::Instant::now() >= deadline {
                    break;
                }
                cursor = Some((id.clone(), email.clone()));
                let request = client::signed_canonical_request(
                    identity,
                    "share_value_quota_watermark",
                    serde_json::json!({"shareId":id,"status":status}),
                )?;
                let response = self
                    .http_client()
                    .await
                    .post(format!("{base}/v1/shares/{id}/value-quota-watermarks"))
                    .timeout(
                        Duration::from_secs(3)
                            .min(deadline.saturating_duration_since(tokio::time::Instant::now())),
                    )
                    .json(&request)
                    .send()
                    .await;
                match response {
                    Ok(response) if response.status().is_success() => {
                        let ack = response.json::<Value>().await;
                        match ack
                            .as_ref()
                            .ok()
                            .and_then(|ack| ack.get("usageWatermark").and_then(Value::as_u64))
                        {
                            Some(mark) => acks.push((identity_scope.clone(), status.clone(), mark)),
                            None => tracing::warn!("invalid value watermark ACK; retaining retry"),
                        }
                    }
                    Ok(response) => {
                        tracing::debug!(status=%response.status(),"value watermark awaits descriptor synchronization")
                    }
                    Err(error) => {
                        tracing::debug!(%error,"value watermark will retry without blocking heartbeat")
                    }
                }
            }
        }
        if let Some(cursor) = cursor {
            let (dir, cursor) = (self.config_dir.clone(), serde_json::to_string(&cursor)?);
            tokio::task::spawn_blocking(move || {
                ledger::set_value_sync_cursor(&dir, &sync_scope, &cursor)
            })
            .await
            .context("value watermark cursor task panicked")??;
        }
        let needs_retry = acks.len() < pending.len();
        let dir = self.config_dir.clone();
        let committed = tokio::task::spawn_blocking(move || {
            let now = now_ms_i64();
            let mut committed = 0;
            for (identity_scope, status, mark) in acks {
                match ledger::ack_projection(&dir, &identity_scope, &status, mark, now) {
                    Ok(()) => committed += 1,
                    Err(error) => {
                        tracing::warn!(%error,"value watermark ACK could not be committed")
                    }
                }
            }
            committed
        })
        .await;
        if batch
            && (needs_retry
                || committed.as_ref().is_ok_and(|n| *n < pending.len())
                || committed.is_err())
        {
            self.value_watermark_dirty.notify_one();
        }
        committed.context("value watermark ACK task panicked")?;
        Ok(())
    }
    /// Terminal-history compaction plus the daily retention pass (archive of
    /// closed history, unreferenced tariff snapshots, alias trimming), on the
    /// blocking pool. Failures discard nothing and are retried next run.
    async fn maintain_value_history(&self, _config: &ServerConfig) {
        let now = now_ms_i64();
        let dir = self.config_dir.clone();
        let result = tokio::task::spawn_blocking(move || {
            ledger::compact_terminal_history(&dir, now)?;
            ledger::retention::maintain(&dir, now)
        })
        .await;
        match result {
            Ok(Ok(report)) if report != Default::default() => {
                tracing::info!(
                    archived_attempts = report.archived_attempts,
                    deleted_snapshots = report.deleted_snapshots,
                    trimmed_alias_rows = report.trimmed_alias_rows,
                    "USD ledger retention pass"
                )
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error,"value quota maintenance failed; no history is discarded")
            }
            Err(error) => tracing::warn!(%error, "value quota maintenance task panicked"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::usage::value_pricing::ValueQuota;

    const DAY: i64 = 86_400_000;

    fn usd_policy(period: ShareTokenPeriod) -> ShareUserPolicy {
        ShareUserPolicy {
            value_quota: Some(ValueQuota {
                unpriced_usage: Default::default(),
                limit_usd_micros: "1000000".into(),
                tariff_policy_id: "api-equivalent-v1".into(),
            }),
            token_period: period,
            ..Default::default()
        }
    }

    fn binding(effective_from_ms: i64) -> ValueMeteringBinding {
        ValueMeteringBinding {
            quota_policy_epoch: "epoch".into(),
            value_metered_from_ms: 0,
            effective_from_ms,
            pricing_revision: "rev".into(),
        }
    }

    #[test]
    fn natural_period_activation_is_immediate_only_for_a_proven_empty_window() {
        let now = 20 * DAY + 5_000;
        let policy = usd_policy(ShareTokenPeriod::Day);
        let token_grant = ShareUserGrant {
            email: "user@example.com".into(),
            active: true,
            ..Default::default()
        };
        // A brand-new grant trivially has no history in the window.
        let start =
            proven_empty_window_start(None, "share", "user@example.com", true, &policy, now);
        assert_eq!(start, Some(20 * DAY));
        assert_eq!(
            activation_rule(None, &policy, now, start),
            Activation::Immediate {
                metered_from_ms: 20 * DAY,
                reason_code: "ready",
                cover_window: true,
            }
        );
        // An existing grant without a usage snapshot proves nothing.
        assert_eq!(
            proven_empty_window_start(None, "share", "user@example.com", false, &policy, now),
            None
        );
        let empty = crate::domain::usage::store::UsageStore::default();
        let start = proven_empty_window_start(
            Some(&empty),
            "share",
            "user@example.com",
            false,
            &policy,
            now,
        );
        assert_eq!(start, Some(20 * DAY));
        assert!(matches!(
            activation_rule(Some(&token_grant), &policy, now, start),
            Activation::Immediate {
                metered_from_ms,
                cover_window: true,
                ..
            } if metered_from_ms == 20 * DAY
        ));
        assert_eq!(
            activation_rule(Some(&token_grant), &policy, now, None),
            Activation::NextWindow
        );
        // Lifetime keeps "metered from now" regardless of the proof.
        assert!(matches!(
            activation_rule(
                Some(&token_grant),
                &usd_policy(ShareTokenPeriod::Lifetime),
                now,
                Some(0)
            ),
            Activation::Immediate {
                reason_code: "metered_from_now",
                cover_window: false,
                ..
            }
        ));
    }

    #[test]
    fn metering_status_is_real_while_a_usd_policy_is_enforced() {
        let now = 10 * DAY;
        let mut grant = ShareUserGrant {
            active: true,
            policy: usd_policy(ShareTokenPeriod::Day),
            pending_value_quota: Some(PendingValueQuota {
                policy: usd_policy(ShareTokenPeriod::Week),
                effective_from_ms: 11 * DAY,
                retain_access: true,
            }),
            ..Default::default()
        };
        // Enforced USD + pending USD: the current window's real status.
        assert_eq!(
            metering_status_for(&grant, &binding(0), "pending".into(), now),
            "pending"
        );
        // Token enforced, USD pending: scheduled.
        grant.policy = ShareUserPolicy::default();
        assert_eq!(
            metering_status_for(&grant, &binding(11 * DAY), "observed".into(), now),
            "scheduled"
        );
        // A blocked window is always reported.
        assert_eq!(
            metering_status_for(&grant, &binding(11 * DAY), "blocked".into(), now),
            "blocked"
        );
    }

    #[test]
    fn legacy_degraded_marker_is_removed_at_startup() {
        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-value-degraded-{}",
            crate::domain::sharing::quota_cycle::opaque_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("share-value-quota-degraded.json");
        std::fs::write(&marker, br#"{"schemaVersion":1}"#).unwrap();
        remove_legacy_degraded_marker(&dir);
        assert!(!marker.exists());
        // Idempotent when absent.
        remove_legacy_degraded_marker(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
