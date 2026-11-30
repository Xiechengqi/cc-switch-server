//! Durable Share USD-equivalent metering, independent of report retention.
//! Callers enter through ServerStateInner. Every admission is an IMMEDIATE
//! transaction; an upstream request must never start before this commit.
//!
//! This is a request-level SOFT cap: each attempt reserves a bounded risk
//! (input estimate + declared output ceiling), and every admitted attempt is
//! settled by an outcome class (exact, free, interrupted, unknown). Failures
//! are scoped to one (scope, window) and cleared by an owner reconcile.
use super::*;
use crate::domain::usage::value_pricing::{
    canonical_service_tier, unsigned_decimal, ExecutionModelPrice, PricingSnapshot, RiskEstimate,
    ValueQuota, ValueQuotaRejection, ValueQuotaRejectionKind, ValueTokens, MAX_OUTPUT_CEILING,
};
use std::sync::{Arc, Mutex, OnceLock};

pub(crate) mod breakdown;
pub(crate) mod conversion;
pub(crate) mod evidence;
pub(crate) mod legacy_credit;
mod reprice;
mod resource_tasks;
pub(crate) mod retention;
mod tariff;
pub(crate) use reprice::{reprice_due, reprice_page};
pub(crate) use resource_tasks::attach_task;
pub(crate) use tariff::{activate_due_tariff, model_coverage, schedule_tariff};

pub(crate) fn resource_tariff_ready(dir: &Path, scope: &Scope) -> anyhow::Result<bool> {
    let Some(revision) = active_revision(dir, scope)? else {
        return Ok(false);
    };
    let conn = open_database(&database_path(dir), true)?;
    Ok(
        cached_snapshot(&conn, &scope.router_url, &scope.installation_id, &revision)?
            .schema_version
            == 2,
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Scope {
    pub router_url: String,
    pub installation_id: String,
    pub share_id: String,
    pub email: String,
    /// Market USD metering belongs to one sold contract, not to the email's
    /// earlier/later rentals. Omitted keeps ordinary quota keys unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entitlement_id: Option<String>,
}
impl Scope {
    pub fn key(&self) -> anyhow::Result<String> {
        ensure!(
            !self.router_url.is_empty()
                && !self.installation_id.is_empty()
                && !self.share_id.is_empty(),
            "invalid value quota scope"
        );
        ensure!(
            !self.email.is_empty()
                && self.email.len() <= 320
                && self.email == self.email.trim().to_ascii_lowercase(),
            "invalid value quota identity"
        );
        ensure!(
            self.entitlement_id
                .as_ref()
                .is_none_or(|id| !id.is_empty() && id.len() <= 256),
            "invalid value quota entitlement"
        );
        Ok(serde_json::to_string(self)?)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Window {
    pub id: String,
    pub starts_at_ms: i64,
    pub ends_at_ms: Option<i64>,
    pub metered_from_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<crate::domain::sharing::quota_cycle::AccountQuotaCycle>,
}
impl Window {
    fn account_key(&self) -> anyhow::Result<Option<String>> {
        self.account
            .as_ref()
            .map(|c| {
                serde_json::to_string(&(&c.source_ref, c.source_epoch, &c.bucket_id))
                    .map_err(Into::into)
            })
            .transpose()
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            !self.id.is_empty() && self.starts_at_ms >= 0 && self.metered_from_ms >= 0,
            "invalid value quota window"
        );
        ensure!(
            self.ends_at_ms.is_none_or(|end| end > self.starts_at_ms),
            "invalid value quota window end"
        );
        Ok(())
    }
    fn metered_start_ms(&self) -> i64 {
        self.starts_at_ms.max(self.metered_from_ms)
    }
}
#[derive(Debug, Clone)]
pub(crate) struct Admission<'a> {
    pub enforce: bool,
    pub scope: &'a Scope,
    pub window: &'a Window,
    pub policy_epoch: &'a str,
    pub quota: &'a ValueQuota,
    pub pricing_revision: &'a str,
    pub request_id: &'a str,
    pub attempt_id: &'a str,
    pub effective_model: &'a str,
    pub effective_tier: &'a str,
    pub started_at_ms: i64,
    /// Bounded reservation input; the risk is priced from the frozen tariff.
    pub estimate: RiskEstimate,
    pub resource_plan: Option<crate::domain::usage::value_pricing::ResourcePlan>,
    pub attribution: Option<crate::domain::usage::quota_ledger::QuotaAttribution>,
    /// min(grant parallel limit, 4); counted over this scope's pending attempts.
    pub parallel_limit: u32,
}
/// Result of a successful admission. `reserved_picos` is the bounded risk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Admitted {
    pub reserved_picos: i128,
}

/// An additional one-time cap on a Trial-phase USD seat. The settled mirror
/// floors keep conservative settlements monotonic even if later evidence is
/// lower. Pending reservations are read atomically from the same ledger.
#[derive(Debug, Clone)]
pub(crate) struct MarketTrialBudget {
    pub scope_id: String,
    pub entitlement_id: String,
    pub allowance_micros: String,
    pub limit_micros: String,
    pub scope_used_picos: String,
    pub used_picos: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MarketTrialAttempt {
    request_id: String,
    attempt_id: String,
    entitlement_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settled_floor_picos: Option<String>,
}

fn trial_index_key(request_id: &str, attempt_id: &str) -> anyhow::Result<String> {
    Ok(format!(
        "value_trial_index:{}",
        serde_json::to_string(&(request_id, attempt_id))?
    ))
}

fn read_trial_attempt(
    conn: &Connection,
    request_id: &str,
    attempt_id: &str,
) -> anyhow::Result<Option<(String, MarketTrialAttempt)>> {
    let key: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [trial_index_key(request_id, attempt_id)?],
            |r| r.get(0),
        )
        .optional()?;
    let Some(key) = key else { return Ok(None) };
    let raw: String =
        conn.query_row("SELECT value FROM meta WHERE key=?1", [&key], |r| r.get(0))?;
    let marker: MarketTrialAttempt = serde_json::from_str(&raw)?;
    ensure!(
        marker.request_id == request_id && marker.attempt_id == attempt_id,
        "VALUE_QUOTA_TRIAL_IDENTITY_CONFLICT"
    );
    Ok(Some((key, marker)))
}

fn trial_attempt_prefix(scope: &Scope, trial: &MarketTrialBudget) -> anyhow::Result<String> {
    use sha2::{Digest, Sha256};
    let mut scope = scope.clone();
    scope.entitlement_id = None;
    let identity = serde_json::to_vec(&(scope, &trial.scope_id))?;
    Ok(format!(
        "value_trial_attempt:{}:",
        hex::encode(Sha256::digest(identity))
    ))
}

/// A primary-key prefix query, not a scan over all Share requests. Index
/// entries survive tariff compaction, and reference durable attempts whose
/// observed/conservative/pending values are always current.
fn trial_available_in_tx(
    tx: &Transaction<'_>,
    scope: &Scope,
    trial: &MarketTrialBudget,
) -> anyhow::Result<i128> {
    let mut scope_spent = 0i128;
    let mut scope_pending = 0i128;
    let mut spent = 0i128;
    let mut pending = 0i128;
    let pattern = format!("{}*", trial_attempt_prefix(scope, trial)?);
    let mut query = tx.prepare("SELECT m.value,a.scope,a.usage_picos,a.pending_risk_picos,a.metering_status
        FROM meta m LEFT JOIN value_quota_attempts a
          ON a.request_id=json_extract(m.value,'$.requestId') AND a.attempt_id=json_extract(m.value,'$.attemptId')
        WHERE m.key GLOB ?1")?;
    let rows = query.query_map([pattern], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (raw, stored_scope, used, risk, state) = row?;
        let marker: MarketTrialAttempt = serde_json::from_str(&raw)?;
        let attempt_scope: Scope =
            serde_json::from_str(&stored_scope.context("VALUE_QUOTA_TRIAL_ATTEMPT_MISSING")?)?;
        ensure!(
            attempt_scope.router_url == scope.router_url
                && attempt_scope.installation_id == scope.installation_id
                && attempt_scope.share_id == scope.share_id
                && attempt_scope.email == scope.email
                && attempt_scope.entitlement_id.as_deref() == Some(&marker.entitlement_id),
            "VALUE_QUOTA_USAGE_SCOPE_CONFLICT"
        );
        if state == "unavailable" {
            return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Blocked).into());
        }
        let used = unsigned_decimal(&used)?.max(unsigned_decimal(
            marker.settled_floor_picos.as_deref().unwrap_or("0"),
        )?);
        let risk = unsigned_decimal(&risk)?;
        scope_spent = scope_spent
            .checked_add(used)
            .context("value quota arithmetic overflow")?;
        scope_pending = scope_pending
            .checked_add(risk)
            .context("value quota arithmetic overflow")?;
        if marker.entitlement_id == trial.entitlement_id {
            spent = spent
                .checked_add(used)
                .context("value quota arithmetic overflow")?;
            pending = pending
                .checked_add(risk)
                .context("value quota arithmetic overflow")?;
        }
    }
    let mut remaining = i128::MAX;
    for (limit, spent, pending) in [
        (
            &trial.limit_micros,
            spent.max(unsigned_decimal(&trial.used_picos)?),
            pending,
        ),
        (
            &trial.allowance_micros,
            scope_spent.max(unsigned_decimal(&trial.scope_used_picos)?),
            scope_pending,
        ),
    ] {
        let limit = unsigned_decimal(limit)?
            .checked_mul(crate::domain::usage::value_pricing::PICOS_PER_MICRO)
            .context("value quota arithmetic overflow")?;
        if spent >= limit {
            return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Exhausted).into());
        }
        remaining = remaining.min(
            limit
                .checked_sub(spent)
                .and_then(|v| v.checked_sub(pending))
                .context("value quota arithmetic overflow")?,
        );
    }
    if remaining <= 0 {
        return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Busy).into());
    }
    Ok(remaining)
}
#[derive(Debug, Clone)]
pub(crate) enum ReviewedWindow {
    Balance {
        scope: Scope,
        window: Box<Window>,
        expected: QuotaStatus,
    },
    SourceScopes {
        window: Window,
        expected: Vec<Scope>,
    },
}

#[derive(Debug, thiserror::Error)]
#[error("QUOTA_CYCLE_CONFLICT: disputed USD metering changed")]
pub(crate) struct RedemptionUsageChanged;

impl ReviewedWindow {
    pub(super) fn verify(&self, connection: &Connection, dir: &Path) -> anyhow::Result<()> {
        let matches = match self {
            Self::Balance {
                scope,
                window,
                expected,
            } => {
                !restore_fence_blocks(dir, scope, window)?
                    && status_in_tx(connection, scope, window)? == *expected
            }
            Self::SourceScopes { window, expected } => {
                redemption_scopes_in(connection, window)? == *expected
            }
        };
        ensure!(matches, RedemptionUsageChanged);
        Ok(())
    }
}

/// The historical entitlement may have expired or changed units since the voucher.
/// Include only scopes with monetary attempts or gaps attributed to this source.
fn redemption_scopes_in(conn: &Connection, window: &Window) -> anyhow::Result<Vec<Scope>> {
    let mut query = conn.prepare(
        "SELECT DISTINCT f.scope FROM quota_metering_facts f
         WHERE f.account_key=?1 AND f.account_started_at_ms>=?2 AND f.account_started_at_ms<?3
           AND (EXISTS(SELECT 1 FROM value_quota_attempts a WHERE a.request_id=f.request_id AND a.attempt_id=f.attempt_id)
             OR EXISTS(SELECT 1 FROM value_quota_gaps g WHERE g.scope=f.scope AND g.request_id=f.request_id))
         ORDER BY f.scope",
    )?;
    let rows = query.query_map(
        params![
            window.account_key()?,
            window.starts_at_ms,
            window.ends_at_ms
        ],
        |row| row.get::<_, String>(0),
    )?;
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}

#[derive(Serialize)]
pub(crate) struct RedemptionScopeUsage {
    pub scope: Scope,
    pub disputed: Option<QuotaStatus>,
    pub selected: Option<QuotaStatus>,
}

pub(crate) fn redemption_usage(
    dir: &Path,
    window: &Window,
    selected: i64,
    required: Vec<Scope>,
) -> anyhow::Result<(Vec<ReviewedWindow>, Vec<RedemptionScopeUsage>)> {
    let mut conn = if is_committed(dir)? {
        Some(open_database(&database_path(dir), true)?)
    } else {
        None
    };
    let tx = conn.as_mut().map(Connection::transaction).transpose()?;
    let result = redemption_usage_in(tx.as_deref(), dir, window, selected, required)?;
    if let Some(tx) = tx {
        tx.commit()?;
    }
    Ok(result)
}

fn redemption_usage_in(
    conn: Option<&Connection>,
    dir: &Path,
    window: &Window,
    selected: i64,
    required: Vec<Scope>,
) -> anyhow::Result<(Vec<ReviewedWindow>, Vec<RedemptionScopeUsage>)> {
    let mut checks = Vec::new();
    let mut scopes = BTreeMap::new();
    if let Some(conn) = conn {
        let historical = redemption_scopes_in(conn, window)?;
        for scope in &historical {
            scopes.insert(scope.key()?, scope.clone());
        }
        checks.push(ReviewedWindow::SourceScopes {
            window: window.clone(),
            expected: historical,
        });
    }
    for scope in required {
        scopes.insert(scope.key()?, scope);
    }
    let mut rows = Vec::new();
    for scope in scopes.into_values() {
        let mut read = |window: &Window| {
            let conn = conn?;
            let mut status = status_in_tx(conn, &scope, window).ok()?;
            if restore_fence_blocks(dir, &scope, window).ok()? {
                status.metering_status = "blocked".into();
            }
            checks.push(ReviewedWindow::Balance {
                scope: scope.clone(),
                window: Box::new(window.clone()),
                expected: status.clone(),
            });
            Some(status)
        };
        let disputed = read(window);
        let selected_usage = if selected == window.starts_at_ms {
            disputed.clone()
        } else if Some(selected) == window.ends_at_ms {
            None // The selected half-open interval is empty.
        } else {
            let mut part = window.clone();
            part.starts_at_ms = selected;
            part.metered_from_ms = selected;
            if let Some(cycle) = &mut part.account {
                cycle.starts_at_ms = selected;
            }
            read(&part)
        };
        rows.push(RedemptionScopeUsage {
            scope,
            disputed,
            selected: selected_usage,
        });
    }
    Ok((checks, rows))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct QuotaStatus {
    pub observed_picos: String,
    pub manual_offset_picos: String,
    pub used_picos: String,
    pub pending_risk_picos: String,
    pub metering_status: String,
    pub usage_watermark: u64,
    pub usage_pricing_revisions_digest: String,
}
const DAY_MS: i64 = 86_400_000;
const RESTORE_FENCE: &str = "share-value-quota-restore-fence.json";
/// Pre-v2 global USD-only failure marker. It is no longer written or
/// enforced; an owner reconcile removes it.
const LEGACY_DEGRADED_META: &str = "value_quota_degraded_v1";
/// Block reason written when the Router acknowledged a higher watermark.
const ROUTER_AHEAD_REASON: &str = "router_watermark_ahead_of_authority";
/// An unchanged projection is re-sent at most this often; it stays below the
/// 60 +/- 6 s heartbeat so idle users sync on every heartbeat (the Router
/// treats projections older than 180 s as stale).
const PROJECTION_KEEPALIVE_MS: i64 = 45_000;
fn block_key(scope_key: &str, window_id: &str) -> String {
    format!("value_quota_blocked:{scope_key}:{window_id}")
}
fn legacy_scope_block_key(scope_key: &str) -> String {
    format!("value_quota_blocked:{scope_key}")
}
fn attempt_meta_key(request_id: &str, attempt_id: &str) -> anyhow::Result<String> {
    Ok(format!(
        "value_attempt:{}",
        serde_json::to_string(&(request_id, attempt_id))?
    ))
}
/// Admission-time reservation facts, kept in `meta` (no schema change) so
/// settlement can bound interrupted/unknown outcomes by the same ceiling.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AttemptMeta {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    evidence_only: bool,
    input_tokens: u64,
    output_tokens: u64,
    reserved_picos: String,
    #[serde(default)]
    frozen_tariff_sha256: Option<String>,
    #[serde(default)]
    exact_aliases: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resource_plan: Option<crate::domain::usage::value_pricing::ResourcePlan>,
    /// Revision the attempt was admitted with, kept when re-pricing moves
    /// `pricing_revision` so an admission replay stays idempotent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    admission_revision: Option<String>,
}
impl AttemptMeta {
    fn reserved(&self) -> i128 {
        unsigned_decimal(&self.reserved_picos).unwrap_or(0)
    }
}
/// Drops zero-quantity dimensions; the plan itself (and its v2 requirement,
/// which may come from a non-text body) is kept.
fn strip_zero_resources(
    plan: Option<crate::domain::usage::value_pricing::ResourcePlan>,
) -> Option<crate::domain::usage::value_pricing::ResourcePlan> {
    plan.map(|mut plan| {
        plan.quantities.retain(|_, quantity| *quantity > 0);
        plan
    })
}
/// Frozen tariff of an attempt admitted without a price. It is never a
/// zero-rate model: settlement recognises it and records an explicit `$0`
/// with its reason; re-pricing replaces it with the covering model price.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UnpricedTariff {
    unpriced_reason: String,
}
fn unpriced_marker(frozen: &str) -> Option<String> {
    serde_json::from_str::<UnpricedTariff>(frozen)
        .ok()
        .map(|marker| marker.unpriced_reason)
}
/// Unclamped price of the admission bound (input estimate + output ceiling
/// and planned resources): the outcome-unknown charge of a shadow attempt.
fn estimate_picos(
    model: &ExecutionModelPrice,
    tier: &str,
    estimate: &RiskEstimate,
    plan: Option<&crate::domain::usage::value_pricing::ResourcePlan>,
) -> anyhow::Result<i128> {
    let text = if plan.is_none_or(|p| p.text_tokens) {
        model
            .price_or_highest_tier(tier, &estimate.tokens())
            .or_else(|error| {
                if error == crate::domain::usage::value_pricing::ValueError::PriceUnavailable {
                    Ok(crate::domain::usage::value_pricing::PricedValue {
                        usage_picos: 0,
                        conservative_cache_ttl: true,
                    })
                } else {
                    Err(error)
                }
            })?
            .usage_picos
    } else {
        0
    };
    let resources = plan
        .map(|p| {
            crate::domain::usage::value_pricing::price_resources(
                &model.resources,
                &priced_quantities(&model.resources, &p.quantities),
            )
        })
        .transpose()?
        .unwrap_or(0);
    text.checked_add(resources)
        .context("value quota arithmetic overflow")
}
/// The exact aliases settlement needs for one attempt: the effective
/// model's own entry and every alias of the same canonical model. A snapshot
/// never chains aliases (targets are model keys, aliases are not), so
/// comparing a reported model with the effective one through this subset
/// gives exactly the full table's answer, at a few entries instead of the
/// whole catalogue per attempt.
pub(super) fn attempt_aliases(
    aliases: &BTreeMap<String, String>,
    model: &str,
) -> BTreeMap<String, String> {
    let canonical = aliases.get(model).map_or(model, String::as_str);
    aliases
        .iter()
        .filter(|(alias, key)| key.as_str() == canonical || alias.as_str() == model)
        .map(|(alias, key)| (alias.clone(), key.clone()))
        .collect()
}
/// Price of the admission input estimate alone (no output, no resources):
/// the charge of a first-party server failure that produced no output. An
/// unpriced attempt (or a resource-only plan) has no input to charge.
fn input_only_picos(frozen_tariff: &str, tier: &str, meta: Option<&AttemptMeta>) -> i128 {
    let Some(meta) = meta.filter(|meta| {
        meta.resource_plan
            .as_ref()
            .is_none_or(|plan| plan.text_tokens)
    }) else {
        return 0;
    };
    let Ok(model) = serde_json::from_str::<ExecutionModelPrice>(frozen_tariff) else {
        return 0;
    };
    model
        .price_or_highest_tier(
            tier,
            &ValueTokens {
                fresh_input: meta.input_tokens,
                ..Default::default()
            },
        )
        .map(|price| price.usage_picos)
        .unwrap_or(0)
}
fn no_output_picos(
    frozen_tariff: &str,
    tier: &str,
    meta: Option<&AttemptMeta>,
    floor: i128,
) -> i128 {
    let input = input_only_picos(frozen_tariff, tier, meta);
    // Non-enforcing Token/shadow attempts reserve nothing but still retain
    // the same input-only estimate for later unit conversion.
    let reserved = meta.map(AttemptMeta::reserved).unwrap_or(0);
    (if reserved > 0 {
        input.min(reserved)
    } else {
        input
    })
    .max(floor)
}
/// An admission bound exists: an outcome-unknown attempt has something to
/// charge once it is priced. Without one, zero usage is `usage_unobserved`.
fn has_estimate(meta: Option<&AttemptMeta>) -> bool {
    meta.is_some_and(|m| {
        m.input_tokens.saturating_add(m.output_tokens) > 0
            || m.resource_plan
                .as_ref()
                .is_some_and(|p| p.quantities.values().any(|n| *n > 0))
    })
}
fn observed_usage(o: &Observation<'_>) -> bool {
    o.tokens.is_some_and(|t| t != ValueTokens::default())
        || o.resources
            .as_ref()
            .is_some_and(|r| r.quantities.values().any(|n| *n > 0))
}
fn read_attempt_meta(
    conn: &Connection,
    request_id: &str,
    attempt_id: &str,
) -> anyhow::Result<Option<AttemptMeta>> {
    let row: Option<(i64,Option<String>)> = conn.query_row(
        "SELECT a.settlement_version,m.value FROM value_quota_attempts a LEFT JOIN meta m ON m.key=?3
         WHERE a.request_id=?1 AND a.attempt_id=?2",params![request_id,attempt_id,attempt_meta_key(request_id,attempt_id)?],
        |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    let Some((version, raw)) = row else {
        return Ok(None);
    };
    let meta = raw.as_deref().map(retention::decode_meta).transpose()?;
    ensure!(
        meta.as_ref().is_some_and(|m| m.evidence_only) == (version == 2),
        "VALUE_QUOTA_ATTEMPT_METADATA_CORRUPT"
    );
    Ok(meta)
}

/// SQLite busy/locked is a transient contention signal, not a quota fact.
pub(crate) fn is_storage_busy(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        matches!(
            cause.downcast_ref::<rusqlite::Error>(),
            Some(rusqlite::Error::SqliteFailure(failure, _))
                if matches!(
                    failure.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                )
        )
    })
}

type SnapshotKey = (String, String, String);
/// Parsed+validated snapshots keyed by (router, installation, revision).
/// The revision is the content hash and install refuses conflicting payloads,
/// so a cached entry can never disagree with a stored row of the same key.
fn snapshot_cache() -> &'static Mutex<std::collections::HashMap<SnapshotKey, Arc<PricingSnapshot>>>
{
    static CACHE: OnceLock<Mutex<std::collections::HashMap<SnapshotKey, Arc<PricingSnapshot>>>> =
        OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn remember_snapshot(key: SnapshotKey, snapshot: Arc<PricingSnapshot>) {
    let mut cache = snapshot_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.len() >= 32 {
        cache.clear();
    }
    cache.insert(key, snapshot);
}
fn cached_snapshot(
    conn: &Connection,
    router_url: &str,
    installation_id: &str,
    revision: &str,
) -> anyhow::Result<Arc<PricingSnapshot>> {
    let key = (
        router_url.to_owned(),
        installation_id.to_owned(),
        revision.to_owned(),
    );
    let hit = snapshot_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&key)
        .cloned();
    if let Some(hit) = hit {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM value_pricing_snapshots WHERE router_url=?1 AND installation_id=?2 AND revision=?3)",
            params![router_url, installation_id, revision],
            |r| r.get(0),
        )?;
        ensure!(exists, "VALUE_QUOTA_SNAPSHOT_UNAVAILABLE");
        return Ok(hit);
    }
    let json: String = conn
        .query_row(
            "SELECT payload_json FROM value_pricing_snapshots WHERE router_url=?1 AND installation_id=?2 AND revision=?3",
            params![router_url, installation_id, revision],
            |r| r.get(0),
        )
        .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
    let snapshot: PricingSnapshot = serde_json::from_str(&json)?;
    ensure!(
        snapshot.revision()? == revision,
        "VALUE_QUOTA_SNAPSHOT_CORRUPT"
    );
    let snapshot = Arc::new(snapshot);
    remember_snapshot(key, snapshot.clone());
    Ok(snapshot)
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreFence {
    schema_version: u16,
    scopes: BTreeMap<String, i64>,
}
fn read_restore_fence(dir: &Path) -> anyhow::Result<RestoreFence> {
    let path = dir.join(RESTORE_FENCE);
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(RestoreFence {
                schema_version: 1,
                ..Default::default()
            })
        }
        Err(e) => return Err(e.into()),
    };
    let fence: RestoreFence = serde_json::from_slice(&bytes)?;
    ensure!(
        fence.schema_version == 1 && fence.scopes.values().all(|at| *at >= 0),
        "VALUE_QUOTA_INVALID_RESTORE_FENCE"
    );
    Ok(fence)
}
pub(crate) fn write_restore_fence(dir: &Path) -> anyhow::Result<()> {
    let mut fence = read_restore_fence(dir)?;
    if !is_committed(dir)? {
        return Ok(());
    }
    let conn = open_database(&database_path(dir), true)?;
    let mut query = conn.prepare("SELECT scope FROM value_quota_coverage")?;
    for key in query.query_map([], |r| r.get::<_, String>(0))? {
        let value = fence.scopes.entry(key?).or_default();
        *value = (*value).max(now_ms());
    }
    crate::infra::storage::write_json_pretty(&dir.join(RESTORE_FENCE), &fence)
}
/// The fence stays authoritative until an owner reconcile (`set`) for the
/// scope clears it; the reconcile is the explicit "history verified" act.
fn clear_restore_fence(dir: &Path, scope_key: &str) -> anyhow::Result<bool> {
    let mut fence = read_restore_fence(dir)?;
    if fence.scopes.remove(scope_key).is_none() {
        return Ok(false);
    }
    crate::infra::storage::write_json_pretty(&dir.join(RESTORE_FENCE), &fence)?;
    Ok(true)
}
fn restore_fence_blocks(dir: &Path, scope: &Scope, window: &Window) -> anyhow::Result<bool> {
    Ok(read_restore_fence(dir)?
        .scopes
        .get(&scope.key()?)
        .is_some_and(|at| window.metered_start_ms() < *at))
}
#[cfg(test)]
fn ensure_restore_coverage(dir: &Path, scope: &Scope, window: &Window) -> anyhow::Result<()> {
    ensure!(
        !restore_fence_blocks(dir, scope, window)?,
        "VALUE_QUOTA_RESTORE_RECONCILIATION_REQUIRED"
    );
    Ok(())
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    amount: String,
    risk: String,
    states: BTreeMap<String, u64>,
    revisions: BTreeMap<String, u64>,
    watermark: u64,
}
impl Checkpoint {
    fn empty() -> Self {
        Self {
            amount: "0".into(),
            risk: "0".into(),
            ..Default::default()
        }
    }
    fn count(&self) -> anyhow::Result<u64> {
        self.states.values().try_fold(0u64, |sum, value| {
            sum.checked_add(*value)
                .context("VALUE_QUOTA_CHECKPOINT_CORRUPT")
        })
    }
    fn change(
        &mut self,
        amount: &str,
        risk: &str,
        state: &str,
        revision: Option<&str>,
        mark: u64,
        add: bool,
    ) -> anyhow::Result<()> {
        fn number(old: &str, change: &str, add: bool) -> anyhow::Result<String> {
            let (old, change) = (unsigned_decimal(old)?, unsigned_decimal(change)?);
            let result = if add {
                old.checked_add(change)
            } else {
                old.checked_sub(change)
            }
            .context("value checkpoint overflow")?;
            ensure!(result >= 0, "VALUE_QUOTA_CHECKPOINT_CORRUPT");
            Ok(result.to_string())
        }
        fn counter(map: &mut BTreeMap<String, u64>, key: &str, add: bool) -> anyhow::Result<()> {
            let old = map.get(key).copied().unwrap_or(0);
            let next = if add {
                old.checked_add(1)
            } else {
                old.checked_sub(1)
            }
            .context("VALUE_QUOTA_CHECKPOINT_CORRUPT")?;
            if next == 0 {
                map.remove(key);
            } else {
                map.insert(key.into(), next);
            }
            Ok(())
        }
        self.amount = number(&self.amount, amount, add)?;
        self.risk = number(&self.risk, risk, add)?;
        counter(&mut self.states, state, add)?;
        if let Some(revision) = revision {
            counter(&mut self.revisions, revision, add)?;
        }
        self.watermark = self.watermark.max(mark);
        Ok(())
    }
    fn merge(&mut self, other: &Self) -> anyhow::Result<()> {
        self.amount = unsigned_decimal(&self.amount)?
            .checked_add(unsigned_decimal(&other.amount)?)
            .context("value checkpoint overflow")?
            .to_string();
        self.risk = unsigned_decimal(&self.risk)?
            .checked_add(unsigned_decimal(&other.risk)?)
            .context("value checkpoint overflow")?
            .to_string();
        for (target, source) in [
            (&mut self.states, &other.states),
            (&mut self.revisions, &other.revisions),
        ] {
            for (key, value) in source {
                let old = target.get(key).copied().unwrap_or(0u64);
                target.insert(
                    key.clone(),
                    old.checked_add(*value)
                        .context("value checkpoint count overflow")?,
                );
            }
        }
        self.watermark = self.watermark.max(other.watermark);
        Ok(())
    }
    /// Unpriced and `usage_unobserved` attempts are ordinary observed /
    /// conservative rows (resolved $0 evidence), never a gap or pending.
    /// Window status is observed, conservative or pending. Legacy
    /// `unavailable` attempts and coverage gaps are reported as conservative:
    /// they never lock a window, an owner reconcile resolves them.
    fn metering(&self) -> &'static str {
        if self.states.contains_key("pending") {
            "pending"
        } else if ["conservative", "unavailable", "gap"]
            .iter()
            .any(|state| self.states.contains_key(*state))
        {
            "conservative"
        } else {
            "observed"
        }
    }
}
fn read_checkpoint(conn: &Connection, key: &str, day: i64) -> anyhow::Result<Checkpoint> {
    let row:Option<(String,String)>=conn.query_row("SELECT payload_json,payload_sha256 FROM value_quota_checkpoints WHERE scope=?1 AND day_start_ms=?2",params![key,day],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    match row {
        None => Ok(Checkpoint::empty()),
        Some((json, hash)) => {
            ensure!(
                sha256_hex(json.as_bytes()) == hash,
                "VALUE_QUOTA_CHECKPOINT_CORRUPT"
            );
            Ok(serde_json::from_str(&json)?)
        }
    }
}
fn write_checkpoint(
    tx: &Transaction<'_>,
    scope: &str,
    day: i64,
    checkpoint: &Checkpoint,
) -> anyhow::Result<()> {
    let json = serde_json::to_string(checkpoint)?;
    tx.execute("INSERT INTO value_quota_checkpoints VALUES(?1,?2,?3,?4) ON CONFLICT(scope,day_start_ms) DO UPDATE SET payload_json=excluded.payload_json,payload_sha256=excluded.payload_sha256",
        params![scope,day,json,sha256_hex(json.as_bytes())])?;
    Ok(())
}
struct Contribution<'a> {
    amount: &'a str,
    risk: &'a str,
    state: &'a str,
    revision: Option<&'a str>,
    watermark: u64,
}
fn update_checkpoint(
    tx: &Transaction<'_>,
    scope: &str,
    at: i64,
    old: Option<Contribution<'_>>,
    new: Option<Contribution<'_>>,
) -> anyhow::Result<()> {
    let day = at.div_euclid(DAY_MS) * DAY_MS;
    let mut checkpoint = read_checkpoint(tx, scope, day)?;
    if let Some(c) = old {
        checkpoint.change(c.amount, c.risk, c.state, c.revision, c.watermark, false)?;
    }
    if let Some(c) = new {
        checkpoint.change(c.amount, c.risk, c.state, c.revision, c.watermark, true)?;
    }
    write_checkpoint(tx, scope, day, &checkpoint)
}
/// Recompute every daily checkpoint of one scope from its attempt and gap
/// rows. Used by the owner reconcile to repair corrupt/missing checkpoints.
fn rebuild_checkpoints_in_tx(tx: &Transaction<'_>, scope: &str) -> anyhow::Result<usize> {
    let mut days: BTreeMap<i64, Checkpoint> = BTreeMap::new();
    {
        let mut attempts = tx.prepare(
            "SELECT started_at_ms,usage_picos,pending_risk_picos,metering_status,watermark,pricing_revision
             FROM value_quota_attempts WHERE scope=?1",
        )?;
        let rows = attempts.query_map([scope], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (at, amount, risk, state, mark, revision) = row?;
            days.entry(at.div_euclid(DAY_MS) * DAY_MS)
                .or_insert_with(Checkpoint::empty)
                .change(
                    &amount,
                    &risk,
                    &state,
                    Some(&revision),
                    u64::try_from(mark)?,
                    true,
                )?;
        }
        let mut gaps =
            tx.prepare("SELECT started_at_ms,watermark FROM value_quota_gaps WHERE scope=?1")?;
        let rows = gaps.query_map([scope], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (at, mark) = row?;
            days.entry(at.div_euclid(DAY_MS) * DAY_MS)
                .or_insert_with(Checkpoint::empty)
                .change("0", "0", "gap", None, u64::try_from(mark)?, true)?;
        }
    }
    tx.execute(
        "DELETE FROM value_quota_checkpoints WHERE scope=?1",
        [scope],
    )?;
    for (day, checkpoint) in &days {
        write_checkpoint(tx, scope, *day, checkpoint)?;
    }
    Ok(days.len())
}

pub(crate) fn install_snapshot(
    config_dir: &Path,
    scope: &Scope,
    revision: &str,
    snapshot: &PricingSnapshot,
    now: i64,
) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    install_in_tx(&tx, scope, revision, snapshot, now)?;
    tx.commit()?;
    Ok(())
}
#[cfg(test)]
pub(crate) fn activate_snapshot(
    config_dir: &Path,
    scope: &Scope,
    revision: &str,
) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    let conn = open_database(&database_path(config_dir), false)?;
    let exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM value_pricing_snapshots WHERE router_url=?1 AND installation_id=?2 AND revision=?3)",
        params![scope.router_url,scope.installation_id,revision],|r|r.get(0))?;
    ensure!(exists, "VALUE_QUOTA_SNAPSHOT_UNAVAILABLE");
    conn.execute("INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![format!("value_tariff:{}:{}",scope.router_url,scope.installation_id),revision])?;
    Ok(())
}
/// The acknowledged active revision only (no payload parse); used for the
/// `knownRevision` fetch contract and cheap readiness checks.
pub(crate) fn active_revision(config_dir: &Path, scope: &Scope) -> anyhow::Result<Option<String>> {
    activate_due_tariff(config_dir, scope, crate::infra::time::now_ms() as i64)
}
fn pending_tariff_key(scope: &Scope) -> String {
    format!(
        "value_tariff_pending:{}:{}",
        scope.router_url, scope.installation_id
    )
}
/// A validated, stored and Router-acknowledged revision whose
/// `effectiveFrom` has not passed yet. The independent local timer and
/// admission transaction activate it when due, even without a heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingTariff {
    pub revision: String,
    pub effective_from_ms: i64,
}
pub(crate) fn pending_tariff(
    config_dir: &Path,
    scope: &Scope,
) -> anyhow::Result<Option<PendingTariff>> {
    assert_committed(config_dir)?;
    let conn = open_database(&database_path(config_dir), true)?;
    tariff::read_pending(&conn, scope)
}
/// Whether this (router, installation) stored `revision` locally.
pub(crate) fn snapshot_installed(
    config_dir: &Path,
    scope: &Scope,
    revision: &str,
) -> anyhow::Result<bool> {
    assert_committed(config_dir)?;
    let conn = open_database(&database_path(config_dir), true)?;
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM value_pricing_snapshots WHERE router_url=?1 AND installation_id=?2 AND revision=?3)",
        params![scope.router_url, scope.installation_id, revision],
        |r| r.get(0),
    )?)
}
fn install_in_tx(
    tx: &Transaction<'_>,
    scope: &Scope,
    revision: &str,
    snapshot: &PricingSnapshot,
    now: i64,
) -> anyhow::Result<()> {
    scope.key()?;
    ensure!(
        snapshot.revision()?.as_str() == revision,
        "pricing snapshot hash mismatch"
    );
    let payload = serde_json::to_string(snapshot)?;
    let previous: Option<String> = tx.query_row(
        "SELECT payload_json FROM value_pricing_snapshots WHERE router_url=?1 AND installation_id=?2 AND revision=?3",
        params![scope.router_url, scope.installation_id, revision], |r| r.get(0)).optional()?;
    ensure!(
        previous.as_ref().is_none_or(|p| p == &payload),
        "immutable pricing revision conflict"
    );
    tx.execute("INSERT OR IGNORE INTO value_pricing_snapshots(router_url,installation_id,revision,payload_json,installed_at_ms) VALUES(?1,?2,?3,?4,?5)",
        params![scope.router_url,scope.installation_id,revision,payload,now])?;
    remember_snapshot(
        (
            scope.router_url.clone(),
            scope.installation_id.clone(),
            revision.to_owned(),
        ),
        Arc::new(snapshot.clone()),
    );
    Ok(())
}
fn next_watermark(tx: &Transaction<'_>) -> anyhow::Result<i64> {
    let raw: String = tx.query_row(
        "SELECT value FROM meta WHERE key='value_quota_watermark_v1'",
        [],
        |r| r.get(0),
    )?;
    let next = raw
        .parse::<i64>()?
        .checked_add(1)
        .context("value quota watermark overflow")?;
    tx.execute(
        "UPDATE meta SET value=?1 WHERE key='value_quota_watermark_v1'",
        [next.to_string()],
    )?;
    Ok(next)
}
pub(crate) fn begin_coverage(config_dir: &Path, scope: &Scope, now: i64) -> anyhow::Result<i64> {
    assert_committed(config_dir)?;
    let connection = open_database(&database_path(config_dir), false)?;
    ensure!(now >= 0, "invalid coverage timestamp");
    connection.execute(
        "INSERT OR IGNORE INTO value_quota_coverage(scope,collected_from_ms) VALUES(?1,?2)",
        params![scope.key()?, now],
    )?;
    Ok(connection.query_row(
        "SELECT collected_from_ms FROM value_quota_coverage WHERE scope=?1",
        [scope.key()?],
        |r| r.get(0),
    )?)
}
/// Coverage that starts at `from_ms` (inserted, or lowered to it). Used only
/// when the Server proved the user has no recorded Share request since
/// `from_ms`, so the empty ledger is the exact history of that span.
pub(crate) fn cover_from(config_dir: &Path, scope: &Scope, from_ms: i64) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    ensure!(from_ms >= 0, "invalid coverage timestamp");
    let connection = open_database(&database_path(config_dir), false)?;
    connection.execute(
        "INSERT INTO value_quota_coverage(scope,collected_from_ms) VALUES(?1,?2)
         ON CONFLICT(scope) DO UPDATE SET collected_from_ms=min(collected_from_ms,excluded.collected_from_ms)",
        params![scope.key()?, from_ms],
    )?;
    Ok(())
}
fn projection_digest(
    status: &crate::domain::usage::value_pricing::ValueQuotaStatus,
) -> anyhow::Result<String> {
    let mut status = status.clone();
    status.synced_at_ms = 0;
    Ok(sha256_hex(&serde_json::to_vec(&status)?))
}
pub(crate) fn value_sync_cursor(dir: &Path, scope: &Scope) -> anyhow::Result<String> {
    let conn = open_database(&database_path(dir), true)?;
    Ok(conn
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [format!(
                "value_sync_cursor:{}:{}",
                scope.router_url, scope.installation_id
            )],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default())
}
pub(crate) fn set_value_sync_cursor(dir: &Path, scope: &Scope, id: &str) -> anyhow::Result<()> {
    let conn = open_database(&database_path(dir), false)?;
    conn.execute(
        "INSERT INTO meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![
            format!(
                "value_sync_cursor:{}:{}",
                scope.router_url, scope.installation_id
            ),
            id
        ],
    )?;
    Ok(())
}
pub(crate) fn projection_needs_sync(
    dir: &Path,
    scope: &Scope,
    status: &crate::domain::usage::value_pricing::ValueQuotaStatus,
    now: i64,
) -> anyhow::Result<bool> {
    let conn = open_database(&database_path(dir), true)?;
    let previous: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [format!("value_projection_ack:{}", scope.key()?)],
            |r| r.get(0),
        )
        .optional()?;
    let Some(previous) = previous else {
        return Ok(true);
    };
    let previous: serde_json::Value = serde_json::from_str(&previous)?;
    Ok(
        previous.get("digest").and_then(|v| v.as_str())
            != Some(projection_digest(status)?.as_str())
            || previous
                .get("at")
                .and_then(|v| v.as_i64())
                .is_none_or(|at| now.saturating_sub(at) >= PROJECTION_KEEPALIVE_MS),
    )
}
pub(crate) fn ack_projection(
    dir: &Path,
    scope: &Scope,
    status: &crate::domain::usage::value_pricing::ValueQuotaStatus,
    ack: u64,
    now: i64,
) -> anyhow::Result<()> {
    let mut conn = open_database(&database_path(dir), false)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let blocked = ack_in_tx(&tx, scope, status, ack, now)?;
    tx.commit()?;
    ensure!(!blocked, "VALUE_QUOTA_RESTORE_RECONCILIATION_REQUIRED");
    Ok(())
}
/// A Router ACK ahead of local authority means local history was lost
/// (e.g. an old backup). Only that (scope, window) is blocked; later windows
/// and other users keep running, and an owner reconcile clears it.
fn ack_in_tx(
    tx: &Transaction<'_>,
    scope: &Scope,
    status: &crate::domain::usage::value_pricing::ValueQuotaStatus,
    ack: u64,
    now: i64,
) -> anyhow::Result<bool> {
    if ack > status.usage_watermark {
        let window = Window {
            account: None,
            id: status.window_id.clone(),
            starts_at_ms: status.window_starts_at_ms,
            ends_at_ms: status.resets_at_ms,
            metered_from_ms: status.metered_from_ms,
        };
        if status_in_tx(tx, scope, &window)?.usage_watermark < ack {
            // Keep the highest Router watermark in the block record: the
            // reconcile (`set`) must move local authority past it, or the
            // next heartbeat would block the window again.
            let key = block_key(&scope.key()?, &window.id);
            let router_watermark = blocked_router_watermark(tx, &key)?.unwrap_or(0).max(ack);
            tx.execute(
                "INSERT INTO meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![
                    key,
                    serde_json::json!({
                        "reason": ROUTER_AHEAD_REASON,
                        "routerWatermark": router_watermark,
                    })
                    .to_string()
                ],
            )?;
            return Ok(true);
        }
        return Ok(false);
    }
    ensure!(ack == status.usage_watermark, "VALUE_QUOTA_ACK_MISMATCH");
    let value = serde_json::json!({"digest":projection_digest(status)?,"at":now});
    tx.execute(
        "INSERT INTO meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![
            format!("value_projection_ack:{}", scope.key()?),
            value.to_string()
        ],
    )?;
    Ok(false)
}
/// Router watermark recorded by a "Router ACK ahead of authority" block
/// (`None` for other block reasons or legacy plain-string records).
fn blocked_router_watermark(connection: &Connection, block: &str) -> anyhow::Result<Option<u64>> {
    let raw: Option<String> = connection
        .query_row("SELECT value FROM meta WHERE key=?1", [block], |r| r.get(0))
        .optional()?;
    Ok(raw
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.get("routerWatermark").and_then(|mark| mark.as_u64())))
}
/// Raises the global watermark counter so the next `next_watermark` value is
/// strictly above `floor`.
fn raise_watermark_floor(tx: &Transaction<'_>, floor: u64) -> anyhow::Result<()> {
    let floor = i64::try_from(floor).context("value quota watermark overflow")?;
    let raw: String = tx.query_row(
        "SELECT value FROM meta WHERE key='value_quota_watermark_v1'",
        [],
        |r| r.get(0),
    )?;
    if raw.parse::<i64>()? < floor {
        tx.execute(
            "UPDATE meta SET value=?1 WHERE key='value_quota_watermark_v1'",
            [floor.to_string()],
        )?;
    }
    Ok(())
}
fn window_blocked(connection: &Connection, key: &str, window_id: &str) -> anyhow::Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM meta WHERE key IN (?1,?2))",
        params![block_key(key, window_id), legacy_scope_block_key(key)],
        |r| r.get(0),
    )?)
}
fn status_in_tx(
    connection: &Connection,
    scope: &Scope,
    window: &Window,
) -> anyhow::Result<QuotaStatus> {
    status_with_coverage_in(connection, scope, window, true)
}
fn status_with_coverage_in(
    connection: &Connection,
    scope: &Scope,
    window: &Window,
    require_coverage: bool,
) -> anyhow::Result<QuotaStatus> {
    window.validate()?;
    let key = scope.key()?;
    let blocked = window_blocked(connection, &key, &window.id)?;
    let coverage: Option<i64> = connection
        .query_row(
            "SELECT collected_from_ms FROM value_quota_coverage WHERE scope=?1",
            [&key],
            |r| r.get(0),
        )
        .optional()?;
    ensure!(
        !require_coverage || coverage.is_some_and(|at| at <= window.metered_start_ms()),
        "VALUE_QUOTA_COVERAGE_INCOMPLETE"
    );
    let from = window.metered_start_ms();
    let aggregate = if window.account.is_some() {
        evidence::account_aggregate(connection, scope, window)?
    } else {
        let full_from = from
            .checked_add(DAY_MS - 1)
            .context("invalid value window")?
            .div_euclid(DAY_MS)
            * DAY_MS;
        let full_until = window.ends_at_ms.unwrap_or(i64::MAX).div_euclid(DAY_MS) * DAY_MS;
        let mut aggregate = Checkpoint::empty();
        // One indexed range read (not one query per day); every payload is
        // still verified against its digest before it is merged.
        let mut buckets=connection.prepare("SELECT payload_json,payload_sha256 FROM value_quota_checkpoints WHERE scope=?1 AND day_start_ms>=?2 AND day_start_ms<?3")?;
        for row in buckets.query_map(params![key, full_from, full_until], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (json, hash) = row?;
            ensure!(
                sha256_hex(json.as_bytes()) == hash,
                "VALUE_QUOTA_CHECKPOINT_CORRUPT"
            );
            aggregate.merge(&serde_json::from_str(&json)?)?;
        }
        // Missing materialized evidence cannot masquerade as an empty window.
        let actual_count:i64=connection.query_row("SELECT
        (SELECT count(*) FROM value_quota_attempts WHERE scope=?1 AND started_at_ms>=?2 AND started_at_ms<?3)+
        (SELECT count(*) FROM value_quota_gaps WHERE scope=?1 AND started_at_ms>=?2 AND started_at_ms<?3)",params![key,full_from,full_until],|r|r.get(0))?;
        ensure!(
            u64::try_from(actual_count)? == aggregate.count()?,
            "VALUE_QUOTA_CHECKPOINT_CORRUPT"
        );
        let mut query = connection.prepare(
        "SELECT usage_picos,pending_risk_picos,metering_status,watermark,pricing_revision FROM value_quota_attempts
         WHERE scope=?1 AND started_at_ms>=?2 AND (?3 IS NULL OR started_at_ms<?3)
         AND NOT(started_at_ms>=?4 AND started_at_ms<?5)")?;
        let rows = query.query_map(
            params![key, from, window.ends_at_ms, full_from, full_until],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )?;
        for row in rows {
            let (amount, pending, state, mark, revision) = row?;
            aggregate.change(
                &amount,
                &pending,
                &state,
                Some(&revision),
                u64::try_from(mark)?,
                true,
            )?;
        }
        let gaps: (i64, i64) = connection.query_row(
            "SELECT count(*),COALESCE(MAX(watermark),0) FROM value_quota_gaps
         WHERE scope=?1 AND started_at_ms>=?2 AND (?3 IS NULL OR started_at_ms<?3)
         AND NOT(started_at_ms>=?4 AND started_at_ms<?5)",
            params![key, from, window.ends_at_ms, full_from, full_until],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if gaps.0 > 0 {
            aggregate
                .states
                .insert("gap".into(), u64::try_from(gaps.0)?);
            aggregate.watermark = aggregate.watermark.max(u64::try_from(gaps.1)?);
        }
        aggregate
    };
    let mut used = unsigned_decimal(&aggregate.amount)?;
    let mut watermark = aggregate.watermark;
    let last_adjustment:Option<(String,i64)>=connection.query_row(
        "SELECT payload_json,watermark FROM value_quota_adjustments WHERE scope=?1 AND window_id=?2 ORDER BY watermark DESC LIMIT 1",
        params![key,window.id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let observed = used;
    let mut offset = 0i128;
    if let Some((json, mark)) = last_adjustment {
        let payload: serde_json::Value = serde_json::from_str(&json)?;
        offset = unsigned_decimal(
            payload
                .get("offsetPicos")
                .and_then(|v| v.as_str())
                .context("invalid value adjustment")?,
        )?;
        used = used
            .checked_add(offset)
            .context("value adjusted quota overflow")?;
        watermark = watermark.max(u64::try_from(mark)?);
    }
    let conversion_mark:i64=connection.query_row("SELECT COALESCE(max(watermark),0) FROM quota_conversion_receipts WHERE scope=?1 AND window_id=?2",
        params![key,window.id],|r|r.get(0))?;
    watermark = watermark.max(u64::try_from(conversion_mark)?);
    // Policy epochs are deliberately absent from this query: editing a grant
    // or changing units cannot erase requests in the same real window.
    Ok(QuotaStatus {
        observed_picos: observed.to_string(),
        manual_offset_picos: offset.to_string(),
        used_picos: used.to_string(),
        pending_risk_picos: aggregate.risk.clone(),
        metering_status: if blocked
            || window.account.is_some() && aggregate.states.contains_key("gap")
        {
            "blocked".into()
        } else {
            aggregate.metering().into()
        },
        usage_watermark: watermark,
        usage_pricing_revisions_digest: sha256_hex(&serde_json::to_vec(
            &aggregate
                .revisions
                .keys()
                .collect::<std::collections::BTreeSet<_>>(),
        )?),
    })
}
/// Attempts of one window metered at $0 for a price-type reason
/// (`usage_unobserved` is empty, not unpriced). Models: distinct, sorted, <=20.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UnpricedSummary {
    pub requests: u64,
    pub tokens: u64,
    pub models: Vec<String>,
}
pub(super) fn unpriced_summary_in(
    conn: &Connection,
    scope: &Scope,
    w: &Window,
) -> anyhow::Result<UnpricedSummary> {
    let (key, from, account) = (scope.key()?, w.metered_start_ms(), w.account_key()?);
    let args = params![key, from, w.ends_at_ms, account];
    let clock = evidence::attempt_clock(w);
    let filter = format!(
        "FROM value_quota_attempts a LEFT JOIN quota_metering_facts f USING(request_id,attempt_id)
        WHERE a.scope=?1 AND a.unpriced_reason IS NOT NULL AND a.unpriced_reason!='usage_unobserved'
        AND {clock}>=?2 AND (?3 IS NULL OR {clock}<?3) AND (?4 IS NULL OR f.account_key=?4)"
    );
    let (requests, tokens): (i64, i64) = conn.query_row(
        &format!("SELECT count(*),COALESCE(sum(f.quota_tokens),0) {filter}"),
        args,
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut query = conn.prepare(&format!(
        "SELECT DISTINCT a.effective_model {filter} ORDER BY 1 LIMIT 20"
    ))?;
    let models = query
        .query_map(args, |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(UnpricedSummary {
        requests: u64::try_from(requests)?,
        tokens: u64::try_from(tokens)?,
        models,
    })
}
pub(crate) fn unpriced_summary(
    config_dir: &Path,
    scope: &Scope,
    window: &Window,
) -> anyhow::Result<UnpricedSummary> {
    assert_committed(config_dir)?;
    let conn = open_database(&database_path(config_dir), true)?;
    unpriced_summary_in(&conn, scope, window)
}
/// Read-only status. A restore fence or a scoped block reports `blocked`
/// instead of failing, so one user's recovery state never hides others.
pub(crate) fn status(
    config_dir: &Path,
    scope: &Scope,
    window: &Window,
) -> anyhow::Result<QuotaStatus> {
    assert_committed(config_dir)?;
    let fenced = restore_fence_blocks(config_dir, scope, window)?;
    // Checkpoint payloads, indexed identity counts and manual offsets must be
    // read from one SQLite snapshot. Autocommit SELECTs could otherwise see
    // different concurrent revisions and report a spurious corrupt ledger.
    let mut connection = open_database(&database_path(config_dir), true)?;
    let tx = connection.transaction()?;
    let mut status = status_in_tx(&tx, scope, window)?;
    tx.commit()?;
    if fenced {
        status.metering_status = "blocked".into();
    }
    Ok(status)
}
pub(crate) fn admit(config_dir: &Path, input: &Admission<'_>) -> anyhow::Result<Admitted> {
    admit_with_market_trial(config_dir, input, None)
}

pub(crate) fn admit_with_market_trial(
    config_dir: &Path,
    input: &Admission<'_>,
    trial: Option<&MarketTrialBudget>,
) -> anyhow::Result<Admitted> {
    assert_committed(config_dir)?;
    if input.enforce && restore_fence_blocks(config_dir, input.scope, input.window)? {
        return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Blocked).into());
    }
    let mut connection = open_database(&database_path(config_dir), false)?;
    let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    // Resolve and freeze the revision in the same transaction as reservation.
    // An idempotent replay must keep its already frozen revision after a price edit.
    let revision = tariff::admission_revision(&tx, input, crate::infra::time::now_ms() as i64)?;
    // The window is selected at admission time; a request (or retry) that
    // began before the window's metered start, e.g. in flight across a UTC
    // day boundary, is attributed to the window it is admitted into instead
    // of failing with a window conflict.
    let frozen = Admission {
        pricing_revision: &revision,
        started_at_ms: if input.window.account.is_none() {
            input.started_at_ms.max(input.window.metered_start_ms())
        } else {
            input.started_at_ms
        },
        ..input.clone()
    };
    evidence::record_admission(&tx, &frozen, true)?;
    let result = admit_with_trial_in_tx(&tx, &frozen, trial)?;
    tx.commit()?;
    Ok(result)
}
#[cfg(test)]
fn admit_in_tx(tx: &Transaction<'_>, a: &Admission<'_>) -> anyhow::Result<Admitted> {
    admit_with_trial_in_tx(tx, a, None)
}

fn admit_with_trial_in_tx(
    tx: &Transaction<'_>,
    a: &Admission<'_>,
    trial: Option<&MarketTrialBudget>,
) -> anyhow::Result<Admitted> {
    admit_versioned_in_tx(tx, a, trial, true)
}

fn admit_versioned_in_tx(
    tx: &Transaction<'_>,
    a: &Admission<'_>,
    trial: Option<&MarketTrialBudget>,
    evidence_only: bool,
) -> anyhow::Result<Admitted> {
    // Zero-quantity dimensions executed nothing: they never reach pricing,
    // the v2 policy check or the stored plan (live, shadow and history alike).
    let stripped;
    let a = match a.resource_plan.as_ref() {
        Some(plan) if plan.quantities.values().any(|quantity| *quantity == 0) => {
            stripped = Admission {
                resource_plan: strip_zero_resources(a.resource_plan.clone()),
                ..a.clone()
            };
            &stripped
        }
        _ => a,
    };
    a.window.validate()?;
    ensure!(
        !a.policy_epoch.is_empty() && !a.request_id.is_empty() && !a.attempt_id.is_empty(),
        "invalid admission identity"
    );
    ensure!(
        a.started_at_ms >= a.window.metered_start_ms()
            && a.window.ends_at_ms.is_none_or(|end| a.started_at_ms < end),
        "VALUE_QUOTA_WINDOW_CONFLICT"
    );
    let key = a.scope.key()?;
    if let Some(trial) = trial {
        ensure!(
            a.enforce
                && !trial.scope_id.is_empty()
                && a.scope.entitlement_id.as_deref() == Some(&trial.entitlement_id),
            "VALUE_QUOTA_TRIAL_IDENTITY_CONFLICT"
        );
    }
    struct PreviousAdmission {
        scope: String,
        pricing_revision: String,
        effective_model: String,
        effective_tier: String,
        window_id: String,
        started_at_ms: i64,
        quota_enforced: Option<bool>,
        policy_epoch: String,
    }
    let existing = tx
        .query_row(
            "SELECT scope,pricing_revision,effective_model,effective_tier,window_id,started_at_ms,quota_enforced,policy_epoch
             FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
            params![a.request_id, a.attempt_id],
            |row| {
                Ok(PreviousAdmission {
                    scope: row.get(0)?,
                    pricing_revision: row.get(1)?,
                    effective_model: row.get(2)?,
                    effective_tier: row.get(3)?,
                    window_id: row.get(4)?,
                    started_at_ms: row.get(5)?,
                    quota_enforced: row.get(6)?,
                    policy_epoch: row.get(7)?,
                })
            },
        )
        .optional()?;
    if let Some(old) = existing {
        // Re-pricing replaces the stored revision but records the one the
        // attempt was admitted with; a replay of that admission is the same
        // request, not a conflict.
        let admitted_revision = old.pricing_revision == a.pricing_revision
            || read_attempt_meta(tx, a.request_id, a.attempt_id)?
                .and_then(|meta| meta.admission_revision)
                .is_some_and(|revision| revision == a.pricing_revision);
        ensure!(
            old.quota_enforced
                .or_else(|| (old.policy_epoch == "evidence").then_some(false))
                .is_none_or(|mode| mode == a.enforce)
                && admitted_revision
                && old.scope == key
                && old.effective_model == a.effective_model
                && old.effective_tier == a.effective_tier
                && old.window_id == a.window.id
                && old.started_at_ms == a.started_at_ms,
            "VALUE_QUOTA_REQUEST_IDENTITY_CONFLICT"
        );
        if let Some(trial) = trial {
            let marker_key = format!(
                "{}{}",
                trial_attempt_prefix(a.scope, trial)?,
                serde_json::to_string(&(a.request_id, a.attempt_id))?
            );
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM meta WHERE key=?1)",
                [marker_key],
                |r| r.get(0),
            )?;
            ensure!(exists, "VALUE_QUOTA_TRIAL_IDENTITY_CONFLICT");
        }
        return Ok(Admitted {
            reserved_picos: read_attempt_meta(tx, a.request_id, a.attempt_id)?
                .map(|meta| meta.reserved())
                .unwrap_or(0),
        });
    }
    if a.enforce {
        let expired = {
            let mut q = tx.prepare("SELECT request_id,attempt_id FROM value_quota_attempts WHERE scope=?1 AND metering_status='pending' AND evidence_due_ms<=?2")?;
            let rows = q.query_map(params![key, now_ms()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (request, attempt) in expired {
            sweep_one_in_tx(tx, &request, &attempt, &mut SweepReport::default())?;
        }
    }
    let snapshot = cached_snapshot(
        tx,
        &a.scope.router_url,
        &a.scope.installation_id,
        a.pricing_revision,
    )?;
    // Owner-managed scopes meter a missing price as an explicit $0 attempt
    // carrying its reason; a later covering tariff re-prices it while its
    // window is open. Market contracts (entitlement scopes) bind money and
    // keep refusing before any upstream I/O.
    let unpriced = |reason: &'static str| -> anyhow::Result<&'static str> {
        let rejection = tariff::price_rejection(
            tx,
            a.scope,
            a.pricing_revision,
            a.effective_model,
            a.effective_tier,
            reason,
            a.resource_plan.as_ref(),
        );
        if a.scope.entitlement_id.is_none()
            && a.quota.unpriced_usage != crate::domain::usage::value_pricing::UnpricedUsage::Reject
        {
            Ok(rejection.reason_code)
        } else {
            Err(rejection.into())
        }
    };
    if a.resource_plan.as_ref().is_some_and(|p| p.requires_v2) {
        ensure!(
            a.quota.tariff_policy_id == crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY,
            "VALUE_QUOTA_RESOURCE_POLICY_REQUIRED"
        );
    }
    let mut unpriced_reason: Option<&'static str> = None;
    let model = match snapshot.model(a.effective_model) {
        Ok(model) => Some(model),
        Err(_) => {
            unpriced_reason = Some(unpriced(if a.effective_model.is_empty() {
                "model_unresolved"
            } else {
                "model_unpriced"
            })?);
            None
        }
    };
    if let Some(model) = model {
        if let Some(plan) = &a.resource_plan {
            if plan.requires_v2 {
                ensure!(
                    a.quota.tariff_policy_id
                        == crate::domain::usage::value_pricing::RESOURCE_TARIFF_POLICY,
                    "VALUE_QUOTA_RESOURCE_POLICY_REQUIRED"
                );
                if snapshot.schema_version != 2 {
                    // A v1 tariff cannot price a positive resource at all.
                    ensure!(
                        a.scope.entitlement_id.is_none()
                            && plan.quantities.values().any(|quantity| *quantity > 0),
                        "VALUE_QUOTA_RESOURCE_POLICY_REQUIRED"
                    );
                    unpriced_reason = Some(unpriced("resource_unpriced")?);
                }
            }
            if unpriced_reason.is_none()
                && crate::domain::usage::value_pricing::price_resources(
                    &model.resources,
                    &plan.quantities,
                )
                .is_err()
            {
                unpriced_reason = Some(unpriced("resource_unpriced")?);
            }
        }
        // An unknown or unsupported tier of an owner-managed grant is priced
        // conservatively at the model's highest tier; only a model without
        // any text tier is `tier_unpriced`. Market contracts still refuse.
        if unpriced_reason.is_none()
            && a.resource_plan.as_ref().is_none_or(|plan| plan.text_tokens)
            && !model.supports_tier(a.effective_tier)
            && (a.effective_tier == "ultrafast"
                || (a.enforce
                    && a.quota.unpriced_usage
                        == crate::domain::usage::value_pricing::UnpricedUsage::Reject)
                || a.scope.entitlement_id.is_some()
                || model.supported_tiers().next().is_none())
        {
            unpriced_reason = Some(unpriced("tier_unpriced")?);
        }
    }
    let reserved = if a.enforce {
        let current = status_in_tx(tx, a.scope, a.window)?;
        if current.metering_status == "blocked" {
            return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Blocked).into());
        }
        let spent = unsigned_decimal(&current.used_picos)?;
        let pending = unsigned_decimal(&current.pending_risk_picos)?;
        let limit = a.quota.limit_picos()?;
        if spent >= limit {
            return Err(ValueQuotaRejection {
                kind: ValueQuotaRejectionKind::Exhausted,
                resets_at_ms: a.window.ends_at_ms,
            }
            .into());
        }
        // Settled usage is below the limit; only in-flight reservations fill
        // it. That is temporary, so answer "busy" (retryable), never a
        // lock-out until the window resets.
        let mut available = limit
            .checked_sub(spent)
            .and_then(|v| v.checked_sub(pending))
            .context("value quota arithmetic overflow")?;
        if available <= 0 {
            return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Busy).into());
        }
        if let Some(trial) = trial {
            available = available.min(trial_available_in_tx(tx, a.scope, trial)?);
        }
        let in_flight: i64 = if a.window.account.is_some() {
            tx.query_row(
                "SELECT count(*) FROM quota_metering_facts f JOIN value_quota_attempts a USING(request_id,attempt_id)
                 WHERE f.scope=?1 AND f.account_key=?4 AND f.account_started_at_ms>=?2
                 AND (?3 IS NULL OR f.account_started_at_ms<?3) AND a.metering_status='pending'",
                params![key, a.window.metered_start_ms(), a.window.ends_at_ms, a.window.account_key()?],
                |r| r.get(0),
            )?
        } else {
            tx.query_row(
                "SELECT count(*) FROM value_quota_attempts WHERE scope=?1 AND metering_status='pending'
                 AND started_at_ms>=?2 AND (?3 IS NULL OR started_at_ms<?3)",
                params![key, a.window.metered_start_ms(), a.window.ends_at_ms],
                |r| r.get(0),
            )?
        };
        if u64::try_from(in_flight)? >= u64::from(a.parallel_limit.clamp(1, 4)) {
            return Err(ValueQuotaRejection::new(ValueQuotaRejectionKind::Busy).into());
        }
        // Bounded reservation: price(input estimate + output ceiling) at the
        // context tier implied by the estimate, never more than remains. An
        // A wholly unpriced attempt reserves nothing; known dimensions still reserve value.
        match model {
            Some(model) => {
                let text = if a.resource_plan.as_ref().is_none_or(|plan| plan.text_tokens)
                    && model.supported_tiers().next().is_some()
                {
                    model
                        .price_or_highest_tier(a.effective_tier, &a.estimate.tokens())
                        .map(|price| price.usage_picos)
                        .unwrap_or(available)
                } else {
                    0
                };
                let resources = a
                    .resource_plan
                    .as_ref()
                    .map(|plan| {
                        crate::domain::usage::value_pricing::price_resources(
                            &model.resources,
                            &priced_quantities(&model.resources, &plan.quantities),
                        )
                    })
                    .transpose()?
                    .unwrap_or(0);
                text.checked_add(resources)
                    .context("value quota arithmetic overflow")?
                    .clamp(0, available)
            }
            None => 0,
        }
    } else {
        0
    };
    let watermark = next_watermark(tx)?;
    let frozen = match (model, unpriced_reason) {
        (Some(model), _) => serde_json::to_string(model)?,
        (None, reason) => serde_json::to_string(&UnpricedTariff {
            unpriced_reason: reason.context("value quota tariff missing")?.into(),
        })?,
    };
    tx.execute(
        "INSERT INTO value_quota_attempts(request_id,attempt_id,scope,policy_epoch,window_id,started_at_ms,
         pricing_revision,effective_model,effective_tier,frozen_tariff_json,usage_revision,usage_picos,
         pending_risk_picos,metering_status,watermark,unpriced_reason,quota_enforced,settlement_version) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0,'0',?11,'pending',?12,?13,?14,?15)",
        params![a.request_id,a.attempt_id,key,a.policy_epoch,a.window.id,a.started_at_ms,a.pricing_revision,
            a.effective_model,a.effective_tier,frozen,reserved.to_string(),watermark,unpriced_reason,a.enforce,if evidence_only {2} else {1}])?;
    tx.execute(
        "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![
            attempt_meta_key(a.request_id, a.attempt_id)?,
            serde_json::to_string(&AttemptMeta {
                evidence_only,
                input_tokens: a.estimate.input_tokens,
                output_tokens: a.estimate.output_tokens,
                reserved_picos: match model {
                    _ if a.enforce => reserved,
                    Some(model) => estimate_picos(
                        model,
                        a.effective_tier,
                        &a.estimate,
                        a.resource_plan.as_ref(),
                    )?,
                    None => 0,
                }.to_string(),
                frozen_tariff_sha256: Some(sha256_hex(frozen.as_bytes())),
                exact_aliases: attempt_aliases(&snapshot.exact_aliases, a.effective_model),
                resource_plan: a.resource_plan.clone(),
                admission_revision: None,
            })?
        ],
    )?;
    if let Some(trial) = trial {
        let marker = MarketTrialAttempt {
            request_id: a.request_id.into(),
            attempt_id: a.attempt_id.into(),
            entitlement_id: trial.entitlement_id.clone(),
            settled_floor_picos: Some("0".into()),
        };
        let marker_key = format!(
            "{}{}",
            trial_attempt_prefix(a.scope, trial)?,
            serde_json::to_string(&(a.request_id, a.attempt_id))?
        );
        tx.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2)",
            params![marker_key, serde_json::to_string(&marker)?,],
        )?;
        tx.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2)",
            params![trial_index_key(a.request_id, a.attempt_id)?, marker_key],
        )?;
    }
    update_checkpoint(
        tx,
        &key,
        a.started_at_ms,
        None,
        Some(Contribution {
            amount: "0",
            risk: &reserved.to_string(),
            state: "pending",
            revision: Some(a.pricing_revision),
            watermark: u64::try_from(watermark)?,
        }),
    )?;
    // Legacy coverage gaps for the same request are superseded by the
    // admitted attempt in the same transaction.
    let gap: Option<(i64, i64)> = tx
        .query_row(
            "SELECT started_at_ms,watermark FROM value_quota_gaps WHERE scope=?1 AND request_id=?2",
            params![key, a.request_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((at, mark)) = gap {
        update_checkpoint(
            tx,
            &key,
            at,
            Some(Contribution {
                amount: "0",
                risk: "0",
                state: "gap",
                revision: None,
                watermark: u64::try_from(mark)?,
            }),
            None,
        )?;
        tx.execute(
            "DELETE FROM value_quota_gaps WHERE scope=?1 AND request_id=?2",
            params![key, a.request_id],
        )?;
    }
    Ok(Admitted {
        reserved_picos: reserved,
    })
}

/// How one usage observation settles an attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ObservedOutcome {
    /// Partial usage of a still-running attempt; risk stays reserved.
    InProgress,
    /// Complete single-attempt usage with matching model/tier evidence.
    Final,
    /// Complete usage priced exactly but with weaker evidence (multi-attempt,
    /// tier upgrade, merged cache TTL): `conservative`.
    FinalConservative,
    /// Explicit evidence of no execution, without billable usage: `$0`.
    Free,
    /// Complete first-party server failure with no usage/output: input-only.
    NoOutput,
    /// Interrupted stream. New attempts settle receipt-backed dimensions;
    /// v1 also charged admission and streamed-byte estimates.
    Interrupted,
    /// Outcome unknown. New attempts keep risk until the evidence deadline.
    Unknown,
}
impl ObservedOutcome {
    fn terminal(self) -> bool {
        self != Self::InProgress
    }
}
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Observation<'a> {
    pub request_id: &'a str,
    pub attempt_id: &'a str,
    pub scope: &'a Scope,
    pub usage_revision: u64,
    pub effective_model: &'a str,
    pub effective_tier: &'a str,
    pub reported_model: Option<&'a str>,
    /// Canonical tier observed for the request when it differs from the
    /// admitted tier; settlement charges the higher price conservatively.
    pub observed_tier: Option<&'a str>,
    pub tokens: Option<ValueTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<crate::domain::usage::value_pricing::ResourceUsage>,
    pub outcome: ObservedOutcome,
    /// Sweeper-produced observation: any later genuine terminal usage log may
    /// replace it even at the same revision.
    #[serde(skip)]
    pub synthetic: bool,
}
pub(crate) struct Adjustment<'a> {
    pub scope: &'a Scope,
    pub window: &'a Window,
    pub grant_revision: u64,
    pub edit: &'a crate::domain::usage::value_pricing::ValueUsageEdit,
}

/// Owned so the Share snapshot and opening balances can cross a blocking-task
/// boundary and commit in the same SQLite transaction.
#[derive(Clone)]
pub(crate) struct Initialization {
    pub scope: Scope,
    pub window: Window,
    pub grant_revision: u64,
    pub edit: crate::domain::usage::value_pricing::ValueUsageEdit,
}

pub(super) fn ensure_initializations_unfenced(
    config_dir: &Path,
    inputs: &[Initialization],
) -> anyhow::Result<()> {
    if !inputs.is_empty() {
        let fence = read_restore_fence(config_dir)?;
        for input in inputs {
            ensure!(
                !fence.scopes.contains_key(&input.scope.key()?),
                "VALUE_QUOTA_NOT_ACTIVE: restored history requires reconcile"
            );
        }
    }
    Ok(())
}

pub(super) fn initialize_in_tx(
    tx: &Transaction<'_>,
    inputs: &[Initialization],
    actor: &str,
    now: i64,
) -> anyhow::Result<()> {
    let applied_now = crate::infra::time::now_ms() as i64;
    for input in inputs {
        ensure!(
            input.window.starts_at_ms <= applied_now
                && input.window.ends_at_ms.is_none_or(|end| applied_now < end),
            "VALUE_QUOTA_REVISION_CONFLICT: initialization window expired; preview again"
        );
        ensure!(
            !initialization_history_exists_in(tx, &input.scope)?,
            "VALUE_QUOTA_TARGET_INVALID: usage initialization cannot replace history"
        );
        let current = status_in_tx(tx, &input.scope, &input.window)?;
        ensure!(
            current.metering_status != "blocked",
            "VALUE_QUOTA_NOT_ACTIVE: this window needs reconcile"
        );
    }
    let edits = inputs
        .iter()
        .map(|input| Adjustment {
            scope: &input.scope,
            window: &input.window,
            grant_revision: input.grant_revision,
            edit: &input.edit,
        })
        .collect::<Vec<_>>();
    apply_adjustments_in_tx(tx, &edits, actor, now, 0, &[])
}

fn initialization_history_exists_in(conn: &Connection, scope: &Scope) -> anyhow::Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM value_quota_attempts WHERE scope=?1)
         OR EXISTS(SELECT 1 FROM value_quota_adjustments WHERE scope=?1)
         OR EXISTS(SELECT 1 FROM value_quota_checkpoints WHERE scope=?1)
         OR EXISTS(SELECT 1 FROM value_quota_gaps WHERE scope=?1)
         OR EXISTS(SELECT 1 FROM quota_usage_entries WHERE share_id=?2 AND user_email=?3)
         OR EXISTS(SELECT 1 FROM usage_records WHERE share_id=?2
                   AND lower(json_extract(payload_json,'$.userEmail'))=?3)",
        params![scope.key()?, scope.share_id, scope.email],
        |row| row.get(0),
    )?)
}

pub(crate) fn can_initialize_usage(config_dir: &Path, scope: &Scope) -> anyhow::Result<bool> {
    assert_committed(config_dir)?;
    if read_restore_fence(config_dir)?
        .scopes
        .contains_key(&scope.key()?)
    {
        return Ok(false);
    }
    let conn = open_database(&database_path(config_dir), false)?;
    Ok(!initialization_history_exists_in(&conn, scope)?)
}
/// Owner calibration. `set` is also the reconcile operation for its window:
/// it resolves stale pending attempts as outcome-unknown, rebuilds the
/// scope's checkpoints, clears the scope/window block, the legacy global
/// marker and the scope's restore fence, all audited in one record.
/// `stale_before_ms` is the sweeper's staleness bound (max provider request
/// timeout + margin): only pending attempts started before it are treated as
/// stuck; younger ones may still be live and keep their reservation.
pub(crate) fn apply_adjustments(
    config_dir: &Path,
    edits: &[Adjustment<'_>],
    actor: &str,
    now: i64,
    stale_before_ms: i64,
) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    let mut fenced = Vec::new();
    for a in edits {
        if a.edit.action == crate::domain::usage::value_pricing::ValueUsageEditAction::Set
            && read_restore_fence(config_dir)?
                .scopes
                .contains_key(&a.scope.key()?)
        {
            fenced.push(a.scope.key()?);
        }
    }
    let mut conn = open_database(&database_path(config_dir), false)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    apply_adjustments_in_tx(&tx, edits, actor, now, stale_before_ms, &fenced)?;
    tx.commit()?;
    // The audit record already notes the fence clear; the file write is
    // idempotent and repeated by a retried reconcile if it fails here.
    for key in fenced {
        clear_restore_fence(config_dir, &key)?;
    }
    Ok(())
}
fn apply_adjustments_in_tx(
    tx: &Transaction<'_>,
    edits: &[Adjustment<'_>],
    actor: &str,
    now: i64,
    stale_before_ms: i64,
    fenced: &[String],
) -> anyhow::Result<()> {
    use crate::domain::usage::value_pricing::ValueUsageEditAction;
    ensure!(
        !actor.is_empty() && !edits.is_empty() && edits.len() <= 500,
        "VALUE_QUOTA_TARGET_INVALID: invalid adjustment batch"
    );
    let mut scopes = std::collections::BTreeSet::new();
    for a in edits {
        let key = a.scope.key()?;
        ensure!(
            scopes.insert(key.clone()),
            "VALUE_QUOTA_TARGET_INVALID: duplicate adjustment scope"
        );
        let edit = a.edit;
        ensure!(
            !edit.operation_id.is_empty()
                && edit.operation_id.len() <= 128
                && !edit.reason.trim().is_empty()
                && edit.reason.len() <= 1000
                && edit.expected_grant_revision == a.grant_revision
                && edit.window_id == a.window.id,
            "VALUE_QUOTA_REVISION_CONFLICT"
        );
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT scope,payload_json FROM value_quota_adjustments WHERE operation_id=?1",
                [&edit.operation_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((old_scope, json)) = old {
            let json: serde_json::Value = serde_json::from_str(&json)?;
            ensure!(
                old_scope == key
                    && json.get("edit") == Some(&serde_json::to_value(edit)?)
                    && json.get("actor").and_then(|v| v.as_str()) == Some(actor),
                "VALUE_QUOTA_OPERATION_CONFLICT"
            );
            continue;
        }
        let mut reconcile = serde_json::Value::Null;
        if edit.action == ValueUsageEditAction::Set {
            let checkpoint_days = rebuild_checkpoints_in_tx(tx, &key)?;
            let resolved = resolve_window_pending_in_tx(tx, &key, a.window, stale_before_ms)?;
            // A Router ACK ahead of local authority blocked this window; the
            // adjustment written below must carry a watermark above the
            // Router's so the next projection sync is accepted, not
            // re-blocked.
            let router_watermark = [block_key(&key, &a.window.id), legacy_scope_block_key(&key)]
                .iter()
                .map(|block| blocked_router_watermark(tx, block))
                .collect::<anyhow::Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .max();
            if let Some(mark) = router_watermark {
                raise_watermark_floor(tx, mark)?;
            }
            let cleared = tx.execute(
                "DELETE FROM meta WHERE key IN (?1,?2,?3)",
                params![
                    block_key(&key, &a.window.id),
                    legacy_scope_block_key(&key),
                    LEGACY_DEGRADED_META
                ],
            )?;
            reconcile = serde_json::json!({"resolvedPendingAttempts":resolved,"rebuiltCheckpointDays":checkpoint_days,
                "clearedBlocks":cleared,"restoreFenceCleared":fenced.contains(&key),
                "routerWatermark":router_watermark});
        }
        // Any request moves the watermark, so an exact CAS would make owner
        // saves impossible under load. The idempotent operationId plus grant
        // revision/window checks guard the edit; the target is validated
        // against the observed usage at apply time.
        let current = status_in_tx(tx, a.scope, a.window)?;
        let observed = unsigned_decimal(&current.observed_picos)?;
        let (offset, target) = match edit.action {
            ValueUsageEditAction::Clear => {
                ensure!(
                    edit.target_picos.is_none(),
                    "VALUE_QUOTA_TARGET_INVALID: clear must not include targetPicos"
                );
                (0, None)
            }
            ValueUsageEditAction::Set => {
                let target = unsigned_decimal(
                    edit.target_picos
                        .as_deref()
                        .context("VALUE_QUOTA_TARGET_INVALID: targetPicos is required")?,
                )?;
                ensure!(
                    target >= observed
                        && target
                            <= crate::domain::usage::value_pricing::MAX_LIMIT_MICROS * 1_000_000,
                    "VALUE_QUOTA_TARGET_BELOW_OBSERVED_OR_OUT_OF_RANGE"
                );
                (target - observed, Some(target.to_string()))
            }
        };
        let watermark = next_watermark(tx)?;
        let payload = serde_json::json!({"edit":edit,"actor":actor,"offsetPicos":offset.to_string(),"observedPicos":current.observed_picos,
            "beforePicos":current.used_picos,"afterPicos":(observed+offset).to_string(),
            "observedWatermark":current.usage_watermark,"reconcile":reconcile});
        tx.execute("INSERT INTO value_quota_adjustments(operation_id,scope,window_id,payload_json,target_picos,observed_watermark,actor,reason,created_at_ms,watermark)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![edit.operation_id,key,a.window.id,payload.to_string(),target,
            i64::try_from(current.usage_watermark)?,actor,edit.reason,now,watermark])?;
    }
    Ok(())
}
/// Usage and the executable-quota revision commit together. A settlement
/// that cannot be applied rolls back only its USD savepoint (the usage/Token
/// evidence still commits) and blocks just the affected (scope, window)
/// until an owner reconcile; every other user keeps running.
pub(super) fn settle_usage_log_isolated(
    tx: &Transaction<'_>,
    log: &crate::domain::usage::store::UsageLog,
) -> anyhow::Result<bool> {
    tx.execute_batch("SAVEPOINT share_value_settlement")?;
    match settle_usage_log(tx, log) {
        Ok(()) => {
            tx.execute_batch("RELEASE share_value_settlement")?;
            Ok(false)
        }
        Err(error) => {
            tx.execute_batch("ROLLBACK TO share_value_settlement; RELEASE share_value_settlement")?;
            let targets = {
                let mut query = tx.prepare(
                    "SELECT DISTINCT scope,window_id FROM value_quota_attempts WHERE request_id=?1",
                )?;
                let target = if log.operation
                    == crate::domain::usage::store::InferenceOperation::VideoStatus
                {
                    log.parent_request_id.as_deref().unwrap_or(&log.request_id)
                } else {
                    &log.request_id
                };
                let rows = query.query_map([target], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for (scope, window) in &targets {
                tx.execute(
                    "INSERT INTO meta(key,value) VALUES(?1,'settlement_requires_reconcile') ON CONFLICT(key) DO NOTHING",
                    [block_key(scope, window)],
                )?;
            }
            tracing::error!(%error, request_id = %log.request_id, windows = targets.len(),
                "USD settlement isolated; usage evidence is kept and only this user's window awaits reconcile");
            Ok(false)
        }
    }
}
fn in_progress_log(log: &crate::domain::usage::store::UsageLog) -> bool {
    use crate::domain::usage::store::UsageState;
    matches!(
        log.media_status.as_deref(),
        Some("submitted" | "pending" | "in_progress" | "processing" | "running")
    ) || log.usage_state == UsageState::Pending
        || (log.is_streaming
            && matches!(log.stream_status.as_deref(), Some("pending" | "streaming")))
}
/// Lenient partial usage (an interrupted stream may lack output or input).
fn partial_tokens(
    log: &crate::domain::usage::store::UsageLog,
    meta: Option<&AttemptMeta>,
) -> ValueTokens {
    let cache = log.cache_creation_tokens.unwrap_or(0);
    let (cache_write5m, cache_write1h, cache_write_unknown) = match log.cache_creation_details {
        Some(d) if d.five_minutes.checked_add(d.one_hour) == Some(cache) => {
            (d.five_minutes, d.one_hour, 0)
        }
        _ => (0, 0, cache),
    };
    if meta.is_some_and(|m| m.evidence_only) {
        // Byte estimates and requested ceilings describe admission risk only.
        if log.usage_estimated {
            return ValueTokens::default();
        }
        let fresh = log.input_tokens.unwrap_or(0);
        let read = log.cache_read_tokens.unwrap_or(0);
        let consistent = log.raw_input_tokens.is_none_or(|raw| {
            fresh.checked_add(read).and_then(|n| n.checked_add(cache)) == Some(raw)
        });
        return ValueTokens {
            fresh_input: if consistent { fresh } else { 0 },
            output: log.output_tokens.unwrap_or(0),
            cache_read: if consistent { read } else { 0 },
            cache_write5m: if consistent { cache_write5m } else { 0 },
            cache_write1h: if consistent { cache_write1h } else { 0 },
            // An unknown TTL does not establish an exact cache-write rate.
            cache_write_unknown: 0,
        };
    }
    let ceiling = meta.map_or(MAX_OUTPUT_CEILING, |meta| meta.output_tokens.max(1));
    let streamed = log.value_streamed_text_bytes.unwrap_or(0).div_ceil(3);
    ValueTokens {
        fresh_input: log
            .input_tokens
            .or_else(|| meta.map(|meta| meta.input_tokens))
            .unwrap_or(0),
        output: log.output_tokens.unwrap_or(0).max(streamed).min(ceiling),
        cache_read: log.cache_read_tokens.unwrap_or(0),
        cache_write5m,
        cache_write1h,
        cache_write_unknown,
    }
}
/// Outcome classification of one usage log for one admitted attempt.
fn classify_log(
    log: &crate::domain::usage::store::UsageLog,
    model: &str,
    admitted_tier: &str,
    meta: Option<&AttemptMeta>,
    force_terminal: bool,
) -> (ObservedOutcome, Option<ValueTokens>, Option<&'static str>) {
    use crate::domain::usage::store::RequestKind;
    // A Zen continuation's public log sums both generations. Price only the
    // attempt selected by attempt_count; prior attempts retain their facts.
    let generation = log
        .value_generation_usage
        .filter(|_| log.provider_type == crate::domain::providers::model::ProviderType::OpenCodeZen)
        .map(|usage| {
            let mut generation = log.clone();
            generation.raw_input_tokens = usage.raw_input_tokens;
            generation.input_tokens = usage.input_tokens;
            generation.output_tokens = usage.output_tokens;
            generation.cache_read_tokens = usage.cache_read_tokens;
            generation.cache_creation_tokens = usage.cache_creation_tokens;
            generation.cache_creation_details = usage.cache_creation_details;
            generation.total_tokens = usage.total_tokens;
            generation.credit_usage = usage.credit_usage;
            generation.value_streamed_text_bytes = None;
            generation.value_resources = None;
            generation.value_generation_usage = None;
            generation
        });
    let log = generation.as_ref().unwrap_or(log);
    let actual = log.actual_model.as_deref().or(log.model.as_deref());
    let missing_workbuddy_model = log
        .profile_id
        .as_deref()
        .is_some_and(|p| p.ends_with(".workbuddy_oauth"))
        && log.reported_model.is_none();
    let evidence_ok = actual == Some(model)
        && !missing_workbuddy_model
        && !log.reported_model_mismatch.unwrap_or(false)
        && !log.reported_model_conflict.unwrap_or(false)
        && !log.reported_service_tier_conflict.unwrap_or(false)
        && log.usage_state != crate::domain::usage::store::UsageState::ParseError
        && (log.request_kind == RequestKind::Text
            || meta.and_then(|m| m.resource_plan.as_ref()).is_some())
        && !log.is_health_check;
    // Legacy attempts may settle local estimates. New attempts require an upstream count.
    let resource_only = meta
        .and_then(|meta| meta.resource_plan.as_ref())
        .is_some_and(|plan| !plan.text_tokens);
    let evidence_only = meta.is_some_and(|m| m.evidence_only);
    let tokens = if evidence_only && log.usage_estimated {
        None
    } else if resource_only {
        Some(ValueTokens::default())
    } else {
        tokens_for_log(log)
    };
    // Incomplete or inconsistent usage is not proof of a free error. In
    // particular an HTTP error may report input/cache without output usage.
    let has_usage = tokens.is_some_and(|t| t != ValueTokens::default())
        || log.processed_tokens() > 0
        || log.raw_input_tokens.unwrap_or(0) > 0
        || log.total_tokens.unwrap_or(0) > 0
        || log
            .value_resources
            .as_ref()
            .is_some_and(|usage| usage.quantities.values().any(|quantity| *quantity > 0))
        || log.image_count.unwrap_or(0) > 0
        || log.video_duration_seconds.unwrap_or(0) > 0;
    let uncertain_tokens =
        tokens.or_else(|| (!log.usage_estimated && has_usage).then(|| partial_tokens(log, meta)));
    let tier = canonical_service_tier(
        log.reported_service_tier
            .as_deref()
            .or(log.effective_service_tier.as_deref()),
    );
    let observed_tier = tier.filter(|tier| *tier != admitted_tier);
    if in_progress_log(log) && !force_terminal {
        return (
            ObservedOutcome::InProgress,
            if evidence_only {
                (evidence_ok && tier.is_some()).then(|| partial_tokens(log, meta))
            } else {
                tokens.filter(|_| evidence_ok)
            },
            observed_tier,
        );
    }
    let streamed = log.value_streamed_text_bytes.unwrap_or(0);
    let no_evidence = !has_usage
        && streamed == 0
        && log.failure_kind.as_deref() != Some("upstream_outcome_unknown");
    // Authentication rejections (any runtime) and declared first-party
    // rejections such as 429/529/400 execute nothing.
    if no_evidence
        && ((log.status_code == 401
            || log.failure_kind.as_deref() == Some("upstream_declared_rejection"))
            || matches!(
                log.failure_kind.as_deref(),
                Some("request_not_sent" | "upstream_auth_rejected")
            ))
    {
        return (ObservedOutcome::Free, None, None);
    }
    // The frozen settlement rule decides how to handle a failure without output.
    if no_evidence && log.failure_kind.as_deref() == Some("upstream_error_no_output") {
        return (ObservedOutcome::NoOutput, None, None);
    }
    if !evidence_ok
        || tier.is_none()
        || log.failure_kind.as_deref() == Some("upstream_outcome_unknown")
    {
        if evidence_only && evidence_ok && tier.is_some() && has_usage {
            return (
                ObservedOutcome::Interrupted,
                Some(partial_tokens(log, meta)),
                observed_tier,
            );
        }
        return (
            ObservedOutcome::Unknown,
            if evidence_only {
                None
            } else {
                uncertain_tokens
            },
            observed_tier,
        );
    }
    let completed = if log.is_streaming {
        log.stream_status.as_deref() == Some("completed")
    } else {
        !in_progress_log(log)
    };
    if completed && ((200..300).contains(&log.status_code) || has_usage) {
        if evidence_only {
            if let Some(plan) = meta
                .and_then(|m| m.resource_plan.as_ref())
                .filter(|p| !p.quantities.is_empty())
            {
                let receipt = resource_usage_for_log(log, meta, ObservedOutcome::Final);
                if plan.quantities.keys().any(|key| {
                    !receipt
                        .as_ref()
                        .is_some_and(|r| r.quantities.contains_key(key))
                }) {
                    return (
                        ObservedOutcome::Interrupted,
                        Some(partial_tokens(log, meta)),
                        observed_tier,
                    );
                }
            }
        }
        return match tokens {
            Some(tokens) if log.usage_estimated || observed_tier.is_some() => (
                ObservedOutcome::FinalConservative,
                Some(tokens),
                observed_tier,
            ),
            Some(tokens) => (ObservedOutcome::Final, Some(tokens), None),
            None if evidence_only => (
                ObservedOutcome::Interrupted,
                Some(partial_tokens(log, meta)),
                observed_tier,
            ),
            None => (ObservedOutcome::Unknown, uncertain_tokens, observed_tier),
        };
    }
    if log.is_streaming {
        return (
            ObservedOutcome::Interrupted,
            Some(partial_tokens(log, meta)),
            observed_tier,
        );
    }
    if evidence_only {
        return (
            ObservedOutcome::Interrupted,
            Some(partial_tokens(log, meta)),
            observed_tier,
        );
    }
    (ObservedOutcome::Unknown, uncertain_tokens, observed_tier)
}
/// The usage log of one request settles the admitted attempt it belongs to
/// (`attempt_id == attempt_count`) and nothing else.
pub(super) fn settle_usage_log(
    tx: &Transaction<'_>,
    log: &crate::domain::usage::store::UsageLog,
) -> anyhow::Result<()> {
    settle_log_in_tx(tx, log, false).map(|_| ())
}
fn settle_log_in_tx(
    tx: &Transaction<'_>,
    log: &crate::domain::usage::store::UsageLog,
    force_terminal: bool,
) -> anyhow::Result<bool> {
    if log.operation == crate::domain::usage::store::InferenceOperation::VideoStatus {
        return resource_tasks::observe_task_in_tx(tx, log);
    }
    let rows = {
        let mut q=tx.prepare("SELECT attempt_id,scope,effective_model,effective_tier,usage_revision FROM value_quota_attempts WHERE request_id=?1")?;
        let mapped = q.query_map([&log.request_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })?;
        mapped.collect::<rusqlite::Result<Vec<_>>>()?
    };
    // Only the attempt this log describes is settled. Any other admitted
    // attempt of the request (e.g. an earlier one that was sent) is left to
    // its terminal guard or the sweeper; a fallback here could settle a sent
    // attempt with this log's (possibly free) outcome.
    let wanted = log.attempt_count.max(1).to_string();
    let Some((attempt, scope, model, tier, old_revision)) =
        rows.iter().find(|row| row.0 == wanted).cloned()
    else {
        if !rows.is_empty() {
            tracing::debug!(request_id = %log.request_id, attempt = %wanted,
                "usage log matches no admitted USD attempt; left to the guard or sweeper");
        }
        return Ok(false);
    };
    let scope: Scope = serde_json::from_str(&scope)?;
    ensure!(
        log.share_id.as_deref() == Some(&scope.share_id)
            && log
                .user_email
                .as_deref()
                .is_some_and(|email| email.eq_ignore_ascii_case(&scope.email)),
        "VALUE_QUOTA_USAGE_SCOPE_CONFLICT"
    );
    let meta = read_attempt_meta(tx, &log.request_id, &attempt)?;
    let (outcome, tokens, observed_tier) =
        classify_log(log, &model, &tier, meta.as_ref(), force_terminal);
    // revision 0 is reserved for the pre-send admission marker.
    let mut usage_revision = log
        .usage_revision
        .checked_add(1)
        .context("value usage revision overflow")?;
    if force_terminal {
        usage_revision = usage_revision.max(u64::try_from(old_revision)?);
    }
    settle_in_tx(
        tx,
        &Observation {
            resources: if matches!(outcome, ObservedOutcome::Free | ObservedOutcome::NoOutput)
                || (meta.as_ref().is_some_and(|m| m.evidence_only) && tokens.is_none())
            {
                None
            } else {
                resource_usage_for_log(log, meta.as_ref(), outcome)
            },
            request_id: &log.request_id,
            attempt_id: &attempt,
            scope: &scope,
            usage_revision,
            effective_model: &model,
            effective_tier: &tier,
            reported_model: log.reported_model.as_deref(),
            observed_tier,
            tokens,
            outcome,
            synthetic: force_terminal,
        },
    )
}
fn resource_usage_for_log(
    log: &crate::domain::usage::store::UsageLog,
    meta: Option<&AttemptMeta>,
    outcome: ObservedOutcome,
) -> Option<crate::domain::usage::value_pricing::ResourceUsage> {
    use crate::domain::usage::value_pricing::{ResourceUsage, RESOURCE_ESTIMATE_VERSION};
    let meta = meta?;
    let plan = meta.resource_plan.as_ref()?;
    let partial = meta.evidence_only;
    if partial
        && (outcome == ObservedOutcome::Unknown
            || log.value_resources.as_ref().is_some_and(|r| r.estimated))
    {
        return None;
    }
    let mut quantities = BTreeMap::new();
    let evidence_estimated = log
        .value_resources
        .as_ref()
        .is_some_and(|usage| usage.estimated);
    let mut estimated = evidence_estimated;
    for (key, risk) in &plan.quantities {
        let base = key.split('/').next().unwrap_or(key);
        // A single base counter cannot prove counts at two qualified prices.
        let unique_base = !partial
            || plan
                .quantities
                .keys()
                .filter(|k| k.split('/').next() == Some(base))
                .count()
                == 1;
        let exact = log
            .value_resources
            .as_ref()
            .and_then(|usage| {
                usage.quantities.get(key).or_else(|| {
                    if unique_base {
                        usage.quantities.get(base)
                    } else {
                        None
                    }
                })
            })
            .copied()
            .or_else(|| {
                (unique_base && base == "image.output")
                    .then_some(log.image_count)
                    .flatten()
                    .map(u64::from)
            })
            .or_else(|| {
                (unique_base
                    && base == "video.output_millisecond"
                    && (!partial || log.parent_request_id.is_some()))
                .then_some(log.video_duration_seconds)
                .flatten()
                .map(|n| u64::from(n) * 1000)
            });
        // Partial/heuristic protocol counts are lower bounds, not proof that
        // fewer resources executed. Only trusted evidence may reduce the
        // versioned request bound; larger observed quantities always win.
        let quantity = match exact {
            None if partial => continue,
            Some(count) if evidence_estimated => count.max(*risk),
            Some(count) => count,
            None => *risk,
        };
        quantities.insert(key.clone(), quantity);
        estimated |= exact.is_none();
    }
    if let Some(evidence) = &log.value_resources {
        estimated |= evidence.estimated;
        for (key, value) in &evidence.quantities {
            let base = key.split('/').next();
            if *value > 0
                && !quantities
                    .keys()
                    .any(|planned| planned.split('/').next() == base)
                && (!partial
                    || !plan
                        .quantities
                        .keys()
                        .any(|planned| planned.split('/').next() == base))
            {
                quantities.insert(key.clone(), *value);
            }
        }
    }
    if quantities.is_empty() {
        return None;
    }
    Some(ResourceUsage {
        response_id: None,
        quantities,
        source: if estimated {
            "request.resource_bound"
        } else {
            "upstream.protocol"
        }
        .into(),
        estimated,
        version: RESOURCE_ESTIMATE_VERSION.into(),
    })
}

fn tokens_for_log(log: &crate::domain::usage::store::UsageLog) -> Option<ValueTokens> {
    let fresh_input = log.input_tokens?;
    let output = log.output_tokens?;
    let cache_read = log.cache_read_tokens.unwrap_or(0);
    let cache = log.cache_creation_tokens.unwrap_or(0);
    let (cache_write5m, cache_write1h, cache_write_unknown) = match log.cache_creation_details {
        Some(d) if d.five_minutes.checked_add(d.one_hour)? == cache => {
            (d.five_minutes, d.one_hour, 0)
        }
        Some(_) => return None,
        None => (0, 0, cache),
    };
    let tokens = ValueTokens {
        fresh_input,
        output,
        cache_read,
        cache_write5m,
        cache_write1h,
        cache_write_unknown,
    };
    if log
        .raw_input_tokens
        .is_some_and(|raw| tokens.raw_input().ok() != Some(raw))
    {
        return None;
    }
    Some(tokens)
}
type AttemptStateRow = (
    String,
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    String,
    String,
    i64,
    Option<i64>,
    String,
);
fn read_attempt_row(
    tx: &Connection,
    request_id: &str,
    attempt_id: &str,
) -> anyhow::Result<Option<AttemptStateRow>> {
    Ok(tx
        .query_row(
            "SELECT scope,effective_model,effective_tier,frozen_tariff_json,usage_revision,usage_picos,observation_sha256,
             pending_risk_picos,metering_status,started_at_ms,compacted_at_ms,pricing_revision
             FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
            params![request_id, attempt_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                ))
            },
        )
        .optional()?)
}
#[allow(clippy::too_many_arguments)]
fn write_settlement(
    tx: &Transaction<'_>,
    request_id: &str,
    attempt_id: &str,
    old: &AttemptStateRow,
    revision: i64,
    digest: &str,
    observation_json: &str,
    amount: i128,
    state: &str,
    risk: i128,
    unpriced: Option<&str>,
) -> anyhow::Result<()> {
    // Persist the trial high-water in this same transaction, before a crash
    // can separate ledger settlement from the entitlement mirror. A later
    // genuine lower settlement corrects the periodic meter, never reopens
    // one-time free allowance. The marker survives tariff compaction.
    if matches!(state, "observed" | "conservative") {
        if let Some((key, mut marker)) = read_trial_attempt(tx, request_id, attempt_id)? {
            let scope: Scope = serde_json::from_str(&old.0)?;
            ensure!(
                scope.entitlement_id.as_deref() == Some(&marker.entitlement_id),
                "VALUE_QUOTA_USAGE_SCOPE_CONFLICT"
            );
            let floor =
                unsigned_decimal(marker.settled_floor_picos.as_deref().unwrap_or("0"))?.max(amount);
            marker.settled_floor_picos = Some(floor.to_string());
            tx.execute(
                "UPDATE meta SET value=?2 WHERE key=?1",
                params![key, serde_json::to_string(&marker)?],
            )?;
        }
    }
    let watermark = next_watermark(tx)?;
    let (amount, risk) = (amount.to_string(), risk.to_string());
    tx.execute(
        "INSERT OR REPLACE INTO value_quota_revisions(request_id,attempt_id,usage_revision,observation_sha256,usage_picos,metering_status,watermark,observation_json)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![request_id,attempt_id,revision,digest,amount,state,watermark,observation_json])?;
    tx.execute(
        "UPDATE value_quota_attempts SET usage_revision=?3,usage_picos=?4,metering_status=?5,watermark=?6,
         observation_sha256=?7,pending_risk_picos=?8,unpriced_reason=?9
         WHERE request_id=?1 AND attempt_id=?2",
        params![request_id, attempt_id, revision, amount, state, watermark, digest, risk, unpriced],
    )?;
    update_checkpoint(
        tx,
        &old.0,
        old.9,
        Some(Contribution {
            amount: &old.5,
            risk: &old.7,
            state: &old.8,
            revision: Some(&old.11),
            watermark: 0,
        }),
        Some(Contribution {
            amount: &amount,
            risk: &risk,
            state,
            revision: Some(&old.11),
            watermark: u64::try_from(watermark)?,
        }),
    )?;
    if old.10.is_some() && matches!(state, "observed" | "conservative") {
        tx.execute("DELETE FROM value_quota_revisions WHERE request_id=?1 AND attempt_id=?2 AND usage_revision<?3",params![request_id,attempt_id,revision])?;
    }
    Ok(())
}
/// Keep the unconfirmed part of an interrupted request in the existing admission
/// risk/concurrency budget for one minute. Only attributable quantities enter usage.
const EVIDENCE_GRACE_MS: i64 = 60_000;

#[allow(clippy::too_many_arguments)]
fn settle_unconfirmed(
    tx: &Transaction<'_>,
    request: &str,
    attempt: &str,
    old: &AttemptStateRow,
    revision: i64,
    digest: &str,
    json: &str,
    verified_amount: i128,
    expired: bool,
    unpriced: Option<&str>,
) -> anyhow::Result<()> {
    let (due, enforced): (Option<i64>, Option<bool>) = tx.query_row(
        "SELECT evidence_due_ms,quota_enforced FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
        params![request, attempt], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let now = now_ms();
    let deadline = due.unwrap_or_else(|| now.saturating_add(EVIDENCE_GRACE_MS));
    let waiting = !expired && enforced == Some(true) && old.8 == "pending" && now < deadline;
    let previous = unsigned_decimal(&old.5)?;
    let amount = verified_amount.max(previous);
    let risk = if waiting {
        previous
            .checked_add(unsigned_decimal(&old.7)?)
            .context("value quota risk overflow")?
            .saturating_sub(amount)
            .max(0)
    } else {
        0
    };
    tx.execute(
        "UPDATE value_quota_attempts SET evidence_due_ms=?3 WHERE request_id=?1 AND attempt_id=?2",
        params![request, attempt, deadline],
    )?;
    write_settlement(
        tx,
        request,
        attempt,
        old,
        revision,
        digest,
        json,
        amount,
        if waiting { "pending" } else { "conservative" },
        risk,
        unpriced,
    )
}

fn settle_in_tx(tx: &Transaction<'_>, o: &Observation<'_>) -> anyhow::Result<bool> {
    let old =
        read_attempt_row(tx, o.request_id, o.attempt_id)?.context("VALUE_QUOTA_ATTEMPT_UNKNOWN")?;
    ensure!(
        old.0 == o.scope.key()? && old.1 == o.effective_model && old.2 == o.effective_tier,
        "VALUE_QUOTA_OBSERVATION_SCOPE_CONFLICT"
    );
    let revision = i64::try_from(o.usage_revision)?;
    let observation_json = serde_json::to_string(o)?;
    let digest = if o.synthetic {
        format!("synthetic:{}", sha256_hex(observation_json.as_bytes()))
    } else {
        sha256_hex(observation_json.as_bytes())
    };
    let meta = read_attempt_meta(tx, o.request_id, o.attempt_id)?;
    let evidence_only = meta.as_ref().is_some_and(|m| m.evidence_only);
    let was_unconfirmed = evidence_only && tx.query_row(
        "SELECT evidence_due_ms IS NOT NULL FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
        params![o.request_id,o.attempt_id], |row| row.get::<_,bool>(0))?;
    let incomplete = matches!(
        o.outcome,
        ObservedOutcome::Interrupted
            | ObservedOutcome::Unknown
            | ObservedOutcome::NoOutput
            | ObservedOutcome::InProgress
    );
    if evidence_only
        && incomplete
        && old.6.is_some()
        && ((matches!(old.8.as_str(), "observed" | "conservative") && !was_unconfirmed)
            || (o.outcome == ObservedOutcome::InProgress && was_unconfirmed))
    {
        return Ok(false);
    }
    let replaces_legacy = !evidence_only && old.8 == "conservative" && !incomplete && !o.synthetic
        && tx.query_row("SELECT EXISTS(SELECT 1 FROM value_quota_revisions WHERE request_id=?1 AND attempt_id=?2 AND usage_revision=?3
            AND json_extract(observation_json,'$.outcome') IN ('interrupted','noOutput','unknown'))",
            params![o.request_id,o.attempt_id,old.4],|r|r.get::<_,bool>(0))?;
    if revision < old.4 {
        return Ok(false);
    }
    if revision == old.4 {
        if let Some(previous) = old.6.as_deref() {
            if previous == digest {
                return Ok(false);
            }
            // Same revision, different evidence: a synthetic (outcome or
            // sweeper) settlement yields to genuine usage; a terminal
            // observation completes a pending one; otherwise first wins.
            let previous_synthetic = previous.starts_with("synthetic:");
            let replace = if o.synthetic {
                old.8 == "pending" || old.8 == "unavailable"
            } else {
                previous_synthetic
                    || (old.8 == "pending" && o.outcome.terminal())
                    || (was_unconfirmed && !incomplete)
                    || replaces_legacy
            };
            if !replace {
                tracing::debug!(request_id = %o.request_id, "same-revision USD observation ignored");
                return Ok(false);
            }
        }
    }
    let scope: Scope = serde_json::from_str(&old.0)?;
    // New attempts retain the minimal tariff and aliases independently of the
    // catalog/report retention. Old compacted rows still need their snapshot.
    if evidence_only
        && matches!(
            o.outcome,
            ObservedOutcome::NoOutput | ObservedOutcome::Unknown
        )
    {
        settle_unconfirmed(
            tx,
            o.request_id,
            o.attempt_id,
            &old,
            revision,
            &digest,
            &observation_json,
            0,
            o.synthetic,
            unpriced_marker(&old.3).as_deref(),
        )?;
        return Ok(true);
    }
    if let Some(reason) = unpriced_marker(&old.3) {
        if let Some(hash) = meta.as_ref().and_then(|m| m.frozen_tariff_sha256.as_ref()) {
            ensure!(
                *hash == sha256_hex(old.3.as_bytes()),
                "VALUE_QUOTA_FROZEN_TARIFF_CORRUPT"
            );
        }
        if evidence_only && o.outcome == ObservedOutcome::Interrupted {
            settle_unconfirmed(
                tx,
                o.request_id,
                o.attempt_id,
                &old,
                revision,
                &digest,
                &observation_json,
                0,
                o.synthetic,
                Some(&reason),
            )?;
            return Ok(true);
        }
        // Admitted without a price: every outcome is an explicit $0. A free
        // outcome owes nothing whatever the price; an attempt without any
        // usage evidence or admission bound has nothing to re-price later.
        // `$0` is the exact owner rule, not an estimate that may overstate
        // usage, so complete exact evidence stays `observed`; weaker
        // evidence keeps the same `conservative` state a priced row gets.
        let (state, unpriced) = match o.outcome {
            ObservedOutcome::InProgress => ("pending", Some(reason.as_str())),
            ObservedOutcome::Free => ("observed", None),
            _ if !observed_usage(o) && !has_estimate(meta.as_ref()) => (
                "conservative",
                Some(crate::domain::usage::value_pricing::USAGE_UNOBSERVED),
            ),
            ObservedOutcome::Final if o.observed_tier.is_none() => {
                ("observed", Some(reason.as_str()))
            }
            _ => ("conservative", Some(reason.as_str())),
        };
        if was_unconfirmed && !incomplete {
            tx.execute("UPDATE value_quota_attempts SET evidence_due_ms=NULL WHERE request_id=?1 AND attempt_id=?2",params![o.request_id,o.attempt_id])?;
        }
        if (was_unconfirmed || replaces_legacy) && !incomplete && !o.synthetic {
            record_receipt_correction(tx, o, &old, revision, 0, &digest)?;
        }
        write_settlement(
            tx,
            o.request_id,
            o.attempt_id,
            &old,
            revision,
            &digest,
            &observation_json,
            0,
            state,
            0,
            unpriced,
        )?;
        return Ok(true);
    }
    let (tariff, aliases) =
        if let Some(hash) = meta.as_ref().and_then(|m| m.frozen_tariff_sha256.as_ref()) {
            ensure!(
                *hash == sha256_hex(old.3.as_bytes()),
                "VALUE_QUOTA_FROZEN_TARIFF_CORRUPT"
            );
            (
                serde_json::from_str::<ExecutionModelPrice>(&old.3)?,
                meta.as_ref().unwrap().exact_aliases.clone(),
            )
        } else {
            let snapshot = cached_snapshot(tx, &scope.router_url, &scope.installation_id, &old.11)?;
            let tariff: ExecutionModelPrice = if old.3 == "null" && old.10.is_some() {
                snapshot.model(o.effective_model)?.clone()
            } else {
                serde_json::from_str(&old.3)?
            };
            ensure!(
                snapshot.model(o.effective_model)? == &tariff,
                "VALUE_QUOTA_FROZEN_TARIFF_CORRUPT"
            );
            (tariff, snapshot.exact_aliases.clone())
        };
    let canonical = |model: &str| {
        aliases
            .get(model)
            .cloned()
            .unwrap_or_else(|| model.to_owned())
    };
    let reported_matches = o
        .reported_model
        .is_none_or(|reported| canonical(reported) == canonical(o.effective_model));
    if replaces_legacy && revision == old.4 && !reported_matches {
        return Ok(false);
    }
    // `meta` was read (and parsed) once above for the whole settlement.
    let reserved = meta.as_ref().map(AttemptMeta::reserved).unwrap_or(0);
    let old_amount = unsigned_decimal(&old.5)?;
    let plan = meta.as_ref().and_then(|meta| meta.resource_plan.as_ref());
    if o.outcome == ObservedOutcome::NoOutput {
        let amount = no_output_picos(&old.3, &old.2, meta.as_ref(), old_amount);
        write_settlement(
            tx,
            o.request_id,
            o.attempt_id,
            &old,
            revision,
            &digest,
            &observation_json,
            amount,
            "conservative",
            0,
            None,
        )?;
        return Ok(true);
    }
    let proven_resources = o.resources.as_ref().filter(|usage| !usage.estimated);
    let resource_receipt_missing = plan.is_some_and(|plan| {
        plan.quantities
            .keys()
            .any(|key| !proven_resources.is_some_and(|usage| usage.quantities.contains_key(key)))
    });
    let partial_charge = |o: &Observation<'_>| -> anyhow::Result<i128> {
        if !reported_matches || o.tokens.is_none() {
            return Ok(0);
        }
        let resources = o.resources.as_ref().filter(|usage| !usage.estimated);
        let text = if plan.is_some_and(|plan| !plan.text_tokens) {
            0
        } else {
            tariff.partial_text_picos(
                o.observed_tier.unwrap_or(o.effective_tier),
                &o.tokens.unwrap_or_default(),
                plan,
                proven_resources,
            )?
        };
        let media = resources
            .map(|usage| {
                crate::domain::usage::value_pricing::price_resources(
                    &tariff.resources,
                    &usage.quantities,
                )
            })
            .transpose()?
            .unwrap_or(0);
        text.checked_add(media)
            .context("value quota arithmetic overflow")
    };
    let original = o;
    let priced_only;
    let mut resource_unpriced = false;
    let o = match &o.resources {
        Some(usage) => {
            usage.validate()?;
            match crate::domain::usage::value_pricing::price_resources(
                &tariff.resources,
                &usage.quantities,
            ) {
                Ok(_) => o,
                // A positive Market dimension discovered after send must not
                // disappear into the text reservation when its price is
                // missing. The isolated settlement caller retains the
                // risk/evidence and fences this window for reconciliation.
                Err(error)
                    if scope.entitlement_id.is_some()
                        || error != crate::domain::usage::value_pricing::ValueError::PriceUnavailable =>
                {
                    return Err(error.into())
                }
                // Owner-managed: the priced dimensions are still charged; the
                // unpriced ones count as $0 under an explicit reason until a
                // covering tariff re-prices the attempt.
                Err(_) => {
                    resource_unpriced = true;
                    let mut usage = usage.clone();
                    usage.quantities.retain(|key, _| {
                        tariff.resources.contains_key(key)
                            || key
                                .split('/')
                                .next()
                                .is_some_and(|base| tariff.resources.contains_key(base))
                    });
                    priced_only = Observation {
                        resources: Some(usage),
                        ..o.clone()
                    };
                    &priced_only
                }
            }
        }
        None => o,
    };
    let text_unpriced = plan.is_none_or(|plan| plan.text_tokens)
        && (tariff.supported_tiers().next().is_none()
            || (o.effective_tier == "ultrafast" && !tariff.supports_tier("ultrafast")));
    let price_at = |tier: &str| {
        let text = if plan.is_some_and(|plan| !plan.text_tokens) || text_unpriced {
            Some(crate::domain::usage::value_pricing::PricedValue {
                usage_picos: 0,
                conservative_cache_ttl: text_unpriced,
            })
        } else {
            o.tokens.as_ref().and_then(|tokens| {
                tariff
                    .price_text_with_resources(tier, tokens, o.resources.as_ref())
                    .ok()
            })
        }?;
        let resources = match &o.resources {
            Some(usage) => {
                usage.validate().ok()?;
                crate::domain::usage::value_pricing::price_resources(
                    &tariff.resources,
                    &usage.quantities,
                )
                .ok()?
            }
            None if plan.is_some_and(|plan| !plan.quantities.is_empty()) => return None,
            None => 0,
        };
        Some(crate::domain::usage::value_pricing::PricedValue {
            usage_picos: text.usage_picos.checked_add(resources)?,
            conservative_cache_ttl: text.conservative_cache_ttl
                || o.resources.as_ref().is_some_and(|usage| usage.estimated),
        })
    };
    // Owner-managed legacy tiers retain the conservative highest-tier rule.
    // Ultrafast always needs its own tariff and keeps an explicit unpriced reason.
    let text_tier = plan.is_none_or(|plan| plan.text_tokens);
    let tier_fallback = |tier: &str| {
        text_tier
            && tier != "ultrafast"
            && scope.entitlement_id.is_none()
            && !tariff.supports_tier(tier)
    };
    let price = |tier: &str| {
        if text_unpriced || !tier_fallback(tier) {
            return price_at(tier);
        }
        tariff
            .supported_tiers()
            .filter_map(&price_at)
            .max_by_key(|priced| priced.usage_picos)
            .map(|priced| crate::domain::usage::value_pricing::PricedValue {
                conservative_cache_ttl: true,
                ..priced
            })
    };
    let unknown = || {
        let priced = price(o.effective_tier)
            .map_or(0, |p| p.usage_picos)
            .max(o.observed_tier.and_then(price).map_or(0, |p| p.usage_picos));
        let floor = old_amount;
        (priced.max(reserved).max(floor), "conservative")
    };
    if evidence_only
        && (o.outcome == ObservedOutcome::Interrupted
            || (o.outcome != ObservedOutcome::Free
                && o.outcome != ObservedOutcome::InProgress
                && (!reported_matches
                    || resource_receipt_missing
                    || price(o.effective_tier).is_none())))
    {
        if !was_unconfirmed
            && old.6.is_some()
            && matches!(old.8.as_str(), "observed" | "conservative")
        {
            return Ok(false);
        }
        let amount = partial_charge(o)?;
        settle_unconfirmed(
            tx,
            o.request_id,
            o.attempt_id,
            &old,
            revision,
            &digest,
            &observation_json,
            amount,
            o.synthetic,
            if resource_unpriced {
                Some("resource_unpriced")
            } else if text_unpriced {
                Some("tier_unpriced")
            } else {
                None
            },
        )?;
        return Ok(true);
    }
    let (amount, state) = match o.outcome {
        ObservedOutcome::InProgress => (
            if evidence_only {
                old_amount.max(partial_charge(o)?)
            } else {
                price(o.effective_tier).map_or(old_amount, |p| p.usage_picos)
            },
            "pending",
        ),
        ObservedOutcome::Free => (0, "observed"),
        ObservedOutcome::Final
        | ObservedOutcome::FinalConservative
        | ObservedOutcome::Interrupted
            if reported_matches =>
        {
            match price(o.effective_tier) {
                Some(priced) => {
                    let mut amount = priced.usage_picos;
                    let mut conservative =
                        priced.conservative_cache_ttl || o.outcome != ObservedOutcome::Final;
                    if let Some(observed) = o.observed_tier.filter(|t| *t != o.effective_tier) {
                        if let Some(higher) = price(observed) {
                            amount = amount.max(higher.usage_picos);
                        }
                        conservative = true;
                    }
                    (
                        amount,
                        if conservative {
                            "conservative"
                        } else {
                            "observed"
                        },
                    )
                }
                None => unknown(),
            }
        }
        _ => unknown(),
    };
    let risk = if state == "pending" {
        unsigned_decimal(&old.7)?
            .checked_add(old_amount)
            .and_then(|v| v.checked_sub(amount))
            .context("value quota risk overflow")?
            .max(0)
    } else {
        0
    };
    // An outcome-unknown attempt with neither usage nor an admission bound is
    // an explicit $0 (`usage_unobserved`), not a missing price or a gap.
    let unpriced = if o.outcome == ObservedOutcome::Free {
        None
    } else if resource_unpriced {
        Some("resource_unpriced")
    } else if text_unpriced {
        Some("tier_unpriced")
    } else if state == "conservative" && amount == 0 && reserved == 0 && !observed_usage(original) {
        Some(crate::domain::usage::value_pricing::USAGE_UNOBSERVED)
    } else {
        None
    };
    if was_unconfirmed && !incomplete {
        tx.execute("UPDATE value_quota_attempts SET evidence_due_ms=NULL WHERE request_id=?1 AND attempt_id=?2",params![o.request_id,o.attempt_id])?;
    }
    if (was_unconfirmed || replaces_legacy) && !incomplete && !o.synthetic {
        record_receipt_correction(tx, o, &old, revision, amount, &digest)?;
    }
    write_settlement(
        tx,
        o.request_id,
        o.attempt_id,
        &old,
        revision,
        &digest,
        &observation_json,
        amount,
        state,
        risk,
        unpriced,
    )?;
    Ok(true)
}
fn record_receipt_correction(
    tx: &Transaction<'_>,
    o: &Observation<'_>,
    old: &AttemptStateRow,
    revision: i64,
    amount: i128,
    digest: &str,
) -> anyhow::Result<()> {
    tx.execute("INSERT INTO value_quota_receipt_corrections(request_id,attempt_id,old_digest,new_digest,before_picos,after_picos,from_revision,to_revision,recorded_at_ms)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT DO NOTHING",
        params![o.request_id,o.attempt_id,old.6,digest,old.5,amount.to_string(),old.4,revision,now_ms()])?;
    Ok(())
}

/// Outcome of an admitted attempt that produced no usage log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AttemptOutcome {
    /// Never written upstream (connect/DNS/TLS failure, early error, client
    /// gone before send): `$0`, observed.
    NotSent,
    /// Explicit authentication rejection (any runtime) or declared
    /// first-party rejection before any billable evidence.
    UpstreamError,
    /// First-party server failure before any output.
    NoOutput,
    /// Sent without a confirmed upstream outcome.
    Unknown,
}
/// Synthetic settlement of a still-unobserved (or, for the sweeper/reconcile,
/// still-pending) attempt. It writes the current revision with a
/// `synthetic:` digest so any genuine usage log at that or a later revision
/// wins; a second outcome for the same attempt is a no-op (never double
/// counts).
fn settle_outcome_in_tx(
    tx: &Transaction<'_>,
    request_id: &str,
    attempt_id: &str,
    outcome: AttemptOutcome,
    only_unobserved: bool,
) -> anyhow::Result<bool> {
    let Some(old) = read_attempt_row(tx, request_id, attempt_id)? else {
        return Ok(false);
    };
    if !matches!(old.8.as_str(), "pending" | "unavailable") {
        return Ok(false);
    }
    // A pending usage-log revision does not discharge the lifetime guard.
    // On body cancellation/EOF, close it now instead of holding capacity until
    // the sweeper. Existing partial evidence cannot become a synthetic zero.
    let outcome = if only_unobserved && (old.4 != 0 || old.6.is_some()) {
        AttemptOutcome::Unknown
    } else {
        outcome
    };
    let meta = read_attempt_meta(tx, request_id, attempt_id)?;
    if meta.as_ref().is_some_and(|m| m.evidence_only)
        && matches!(outcome, AttemptOutcome::Unknown | AttemptOutcome::NoOutput)
    {
        let due:Option<i64>=tx.query_row("SELECT evidence_due_ms FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",params![request_id,attempt_id],|r|r.get(0))?;
        if only_unobserved && due.is_some() {
            return Ok(false);
        }
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM value_async_tasks WHERE request_id=?1 AND attempt_id=?2 AND status='pending' AND expires_at_ms>?3)",
            params![request_id,attempt_id,now_ms()],|r|r.get::<_,bool>(0))? {return Ok(false);}
        let json = serde_json::json!({"requestId":request_id,"attemptId":attempt_id,"usageRevision":old.4,"outcome":outcome}).to_string();
        let digest = format!("synthetic:{}", sha256_hex(json.as_bytes()));
        if only_unobserved && old.6.as_deref() == Some(&digest) {
            return Ok(false);
        }
        if due.is_some() && !only_unobserved {
            let previous:String=tx.query_row("SELECT observation_json FROM value_quota_revisions WHERE request_id=?1 AND attempt_id=?2 AND usage_revision=?3",
                params![request_id,attempt_id,old.4],|r|r.get(0))?;
            settle_unconfirmed(
                tx,
                request_id,
                attempt_id,
                &old,
                old.4,
                old.6.as_deref().unwrap_or(&digest),
                &previous,
                0,
                true,
                unpriced_marker(&old.3).as_deref(),
            )?;
        } else {
            settle_unconfirmed(
                tx,
                request_id,
                attempt_id,
                &old,
                old.4,
                &digest,
                &json,
                0,
                !only_unobserved,
                unpriced_marker(&old.3).as_deref(),
            )?;
        }
        return Ok(true);
    }
    let reserved = meta.as_ref().map(AttemptMeta::reserved).unwrap_or(0);
    let floor = unsigned_decimal(&old.5)?;
    let (amount, state) = match outcome {
        AttemptOutcome::NotSent | AttemptOutcome::UpstreamError => (0, "observed"),
        AttemptOutcome::NoOutput => (
            no_output_picos(&old.3, &old.2, meta.as_ref(), floor),
            "conservative",
        ),
        AttemptOutcome::Unknown => (reserved.max(floor), "conservative"),
    };
    let observed = old.4 != 0 || has_estimate(meta.as_ref());
    let unpriced = match (outcome, unpriced_marker(&old.3)) {
        (AttemptOutcome::NotSent | AttemptOutcome::UpstreamError, _) => None,
        (AttemptOutcome::Unknown | AttemptOutcome::NoOutput, Some(reason)) if observed => {
            Some(reason)
        }
        (AttemptOutcome::Unknown | AttemptOutcome::NoOutput, _) if amount == 0 && !observed => {
            Some(crate::domain::usage::value_pricing::USAGE_UNOBSERVED.to_owned())
        }
        (AttemptOutcome::Unknown | AttemptOutcome::NoOutput, _) => None,
    };
    let observation_json = serde_json::json!({"requestId":request_id,"attemptId":attempt_id,
        "usageRevision":old.4,"outcome":outcome,"amountPicos":amount.to_string()})
    .to_string();
    let digest = format!("synthetic:{}", sha256_hex(observation_json.as_bytes()));
    write_settlement(
        tx,
        request_id,
        attempt_id,
        &old,
        old.4,
        &digest,
        &observation_json,
        amount,
        state,
        0,
        unpriced.as_deref(),
    )?;
    Ok(true)
}
/// Settles an admitted attempt that will not (or did not) produce a usage
/// log. Idempotent with normal settlement: an attempt already observed by a
/// usage log is left untouched, and a later usage log replaces this result.
pub(crate) fn settle_attempt_outcome(
    config_dir: &Path,
    request_id: &str,
    attempt_id: &str,
    outcome: AttemptOutcome,
) -> anyhow::Result<bool> {
    assert_committed(config_dir)?;
    let mut conn = open_database(&database_path(config_dir), false)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let settled = settle_attempt_outcome_in_tx(&tx, request_id, attempt_id, outcome)?;
    tx.commit()?;
    Ok(settled)
}

fn settle_attempt_outcome_in_tx(
    tx: &Transaction<'_>,
    request_id: &str,
    attempt_id: &str,
    outcome: AttemptOutcome,
) -> anyhow::Result<bool> {
    evidence::outcome(tx, request_id, attempt_id, outcome)?;
    tx.execute_batch("SAVEPOINT optional_outcome_price")?;
    let settled = match settle_outcome_in_tx(tx, request_id, attempt_id, outcome, true) {
        Ok(settled) => {
            tx.execute_batch("RELEASE optional_outcome_price")?;
            settled
        }
        Err(error) => {
            tx.execute_batch("ROLLBACK TO optional_outcome_price; RELEASE optional_outcome_price")?;
            if let Some((scope, window)) = tx.query_row(
                "SELECT scope,window_id FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
                params![request_id, attempt_id],
                |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)),
            ).optional()? {
                tx.execute("INSERT INTO meta(key,value) VALUES(?1,'settlement_requires_reconcile') ON CONFLICT(key) DO NOTHING",[block_key(&scope,&window)])?;
            }
            tracing::warn!(%error,"generation outcome retained while monetary settlement awaits reconciliation");
            false
        }
    };
    Ok(settled)
}

/// A Driver may complete several generations inside one downstream request.
/// Observe each before its buffers are discarded, without creating another
/// user-invocation log or attributing the final generation to an earlier one.
pub(crate) fn observe_attempt_tokens(
    config_dir: &Path,
    request_id: &str,
    attempt_id: &str,
    tokens: ValueTokens,
    estimated: bool,
) -> anyhow::Result<bool> {
    assert_committed(config_dir)?;
    let mut conn = open_database(&database_path(config_dir), false)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    evidence::observe_tokens(&tx, request_id, attempt_id, tokens, estimated)?;
    let Some(old) = read_attempt_row(&tx, request_id, attempt_id)? else {
        tx.commit()?;
        return Ok(false);
    };
    let scope = serde_json::from_str(&old.0)?;
    let estimated_only = estimated
        && read_attempt_meta(&tx, request_id, attempt_id)?.is_some_and(|m| m.evidence_only);
    let mut observation = Observation {
        resources: None,
        request_id,
        attempt_id,
        scope: &scope,
        usage_revision: u64::try_from(old.4)?,
        effective_model: &old.1,
        effective_tier: &old.2,
        reported_model: None,
        observed_tier: None,
        tokens: (!estimated_only).then_some(tokens),
        outcome: if estimated_only {
            ObservedOutcome::Unknown
        } else if estimated {
            ObservedOutcome::FinalConservative
        } else {
            ObservedOutcome::Final
        },
        synthetic: false,
    };
    // Replayed generation callbacks must not consume revision numbers that a later log uses.
    if let Some(previous) = old.6.as_deref() {
        if previous == sha256_hex(&serde_json::to_vec(&observation)?) {
            tx.commit()?;
            return Ok(false);
        }
    }
    observation.usage_revision = observation
        .usage_revision
        .checked_add(1)
        .context("value usage revision overflow")?;
    tx.execute_batch("SAVEPOINT optional_attempt_price")?;
    let changed = settle_in_tx(&tx, &observation);
    let changed = match changed {
        Ok(changed) => {
            tx.execute_batch("RELEASE optional_attempt_price")?;
            changed
        }
        Err(error) => {
            tx.execute_batch("ROLLBACK TO optional_attempt_price; RELEASE optional_attempt_price")?;
            let window_id: String = tx.query_row(
                "SELECT window_id FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
                params![request_id, attempt_id],
                |r| r.get(0),
            )?;
            tx.execute("INSERT INTO meta(key,value) VALUES(?1,'settlement_requires_reconcile') ON CONFLICT(key) DO NOTHING",[block_key(&old.0,&window_id)])?;
            tracing::warn!(%error,"generation facts retained while monetary settlement awaits reconciliation");
            false
        }
    };
    tx.commit()?;
    Ok(changed)
}
/// One request whose settled USD-equivalent value a Share Market trial
/// budget reads: the attempt rows must belong to this Share, email and contract.
pub(crate) struct SettledRequest<'a> {
    pub request_id: &'a str,
    pub share_id: &'a str,
    pub email: &'a str,
    pub entitlement_id: Option<&'a str>,
}
/// Sum of `usage_picos` over a request's terminal (`observed` or
/// `conservative`) attempts. Pending/unavailable attempts are not yet
/// counted (like provisional streaming Tokens); the sweeper settles them
/// conservatively later. Requests without a terminal attempt are absent.
pub(crate) fn settled_request_picos(
    config_dir: &Path,
    requests: &[SettledRequest<'_>],
) -> anyhow::Result<BTreeMap<String, i128>> {
    assert_committed(config_dir)?;
    if requests.is_empty() {
        return Ok(BTreeMap::new());
    }
    settled_request_picos_in(&open_database(&database_path(config_dir), true)?, requests)
}
pub(super) fn settled_request_picos_in(
    conn: &Connection,
    requests: &[SettledRequest<'_>],
) -> anyhow::Result<BTreeMap<String, i128>> {
    let mut totals = BTreeMap::new();
    let mut query = conn.prepare(
        "SELECT scope,usage_picos,attempt_id FROM value_quota_attempts
         WHERE request_id=?1 AND metering_status IN ('observed','conservative')",
    )?;
    for request in requests {
        let rows = query
            .query_map([request.request_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut total: Option<i128> = None;
        for (scope, amount, attempt_id) in rows {
            let scope: Scope = serde_json::from_str(&scope)?;
            ensure!(
                scope.share_id == request.share_id
                    && scope.email.eq_ignore_ascii_case(request.email)
                    && scope.entitlement_id.as_deref() == request.entitlement_id,
                "VALUE_QUOTA_USAGE_SCOPE_CONFLICT"
            );
            let floor = read_trial_attempt(conn, request.request_id, &attempt_id)?
                .map(|(_, marker)| {
                    unsigned_decimal(marker.settled_floor_picos.as_deref().unwrap_or("0"))
                })
                .transpose()?
                .unwrap_or(0);
            total = Some(
                total
                    .unwrap_or(0)
                    .checked_add(unsigned_decimal(&amount)?.max(floor))
                    .context("value quota arithmetic overflow")?,
            );
        }
        if let Some(total) = total {
            totals.insert(request.request_id.to_owned(), total);
        }
    }
    Ok(totals)
}
fn resolve_window_pending_in_tx(
    tx: &Transaction<'_>,
    key: &str,
    window: &Window,
    started_before: i64,
) -> anyhow::Result<usize> {
    let rows = {
        let clock = evidence::attempt_clock(window);
        let mut query = tx.prepare(&format!(
            "SELECT a.request_id,a.attempt_id FROM value_quota_attempts a
             LEFT JOIN quota_metering_facts f USING(request_id,attempt_id) WHERE a.scope=?1
             AND a.metering_status IN ('pending','unavailable') AND {clock}>=?2
             AND (?3 IS NULL OR {clock}<?3)
             AND ((a.started_at_ms<?4 AND a.evidence_due_ms IS NULL) OR a.evidence_due_ms<=?6)
             AND NOT EXISTS(SELECT 1 FROM value_async_tasks t WHERE t.request_id=a.request_id AND t.attempt_id=a.attempt_id AND t.status='pending' AND t.expires_at_ms>?6)
             AND (?5 IS NULL OR f.account_key=?5 OR f.account_key IS NULL)"
        ))?;
        let rows = query.query_map(
            params![
                key,
                window.metered_start_ms(),
                window.ends_at_ms,
                started_before,
                window.account_key()?,
                now_ms()
            ],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut report = SweepReport::default();
    for (request, attempt) in rows {
        sweep_one_in_tx(tx, &request, &attempt, &mut report)?;
    }
    Ok(report.from_usage_log + report.outcome_unknown)
}
/// Candidates per sweeper run and per short write transaction.
const SWEEP_CANDIDATE_LIMIT: usize = 400;
const SWEEP_WRITE_BATCH: usize = 25;
/// Stale attempts, oldest `pending` first, then legacy `unavailable` rows
/// (legacy Token-shadow rows may be numerous; they hold no reservation and
/// are not counted by admission's concurrency check, which only counts
/// `pending` rows of the admitted scope's current window).
fn sweep_candidates(
    connection: &Connection,
    started_before_ms: i64,
    limit: usize,
) -> anyhow::Result<Vec<(String, String)>> {
    let mut due = connection.prepare("SELECT request_id,attempt_id FROM value_quota_attempts WHERE metering_status='pending' AND evidence_due_ms<=?1 AND NOT EXISTS(SELECT 1 FROM value_async_tasks t WHERE t.request_id=value_quota_attempts.request_id AND t.attempt_id=value_quota_attempts.attempt_id AND t.status='pending' AND t.expires_at_ms>?1) ORDER BY evidence_due_ms LIMIT ?2")?;
    let mut found = due
        .query_map(params![now_ms(), i64::try_from(limit)?], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if started_before_ms <= 0 {
        return Ok(found);
    }
    for state in ["pending", "unavailable"] {
        let remaining = limit.saturating_sub(found.len());
        if remaining == 0 {
            break;
        }
        let mut query = connection.prepare(
            "SELECT request_id,attempt_id FROM value_quota_attempts
             WHERE metering_status=?1 AND started_at_ms<?2 AND evidence_due_ms IS NULL
               AND NOT EXISTS(SELECT 1 FROM value_async_tasks t WHERE t.request_id=value_quota_attempts.request_id
                 AND t.attempt_id=value_quota_attempts.attempt_id AND t.status='pending' AND t.expires_at_ms>CAST(strftime('%s','now') AS INTEGER)*1000)
             ORDER BY started_at_ms LIMIT ?3",
        )?;
        let rows = query.query_map(
            params![state, started_before_ms, i64::try_from(remaining)?],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        found.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(found)
}
/// One stale attempt: classified from its persisted usage log when present
/// (an unfinished stream counts as interrupted), else outcome-unknown.
fn sweep_one_in_tx(
    tx: &Transaction<'_>,
    request: &str,
    attempt: &str,
    report: &mut SweepReport,
) -> anyhow::Result<()> {
    use crate::domain::usage::store::UsageLog;
    let still_stale: Option<bool> = tx
        .query_row(
            "SELECT metering_status IN ('pending','unavailable') AND (evidence_due_ms IS NULL OR evidence_due_ms<=?3)
             AND NOT EXISTS(SELECT 1 FROM value_async_tasks t
               WHERE t.request_id=value_quota_attempts.request_id AND t.attempt_id=value_quota_attempts.attempt_id
               AND t.status='pending' AND t.expires_at_ms>CAST(strftime('%s','now') AS INTEGER)*1000)
             FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
            params![request, attempt,now_ms()],
            |r| r.get(0),
        )
        .optional()?;
    if still_stale != Some(true) {
        // Settled concurrently between candidate selection and this batch.
        return Ok(());
    }
    let log: Option<UsageLog> = tx
        .query_row(
            "SELECT payload_json FROM usage_records WHERE request_id=?1",
            [request],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|json| serde_json::from_str(&json).ok());
    if let Some(log) = log.filter(|log| log.attempt_count.max(1).to_string() == attempt) {
        // A log that cannot be classified falls back to outcome-unknown.
        tx.execute_batch("SAVEPOINT value_sweep_log")?;
        match settle_log_in_tx(tx, &log, true) {
            Ok(_) => tx.execute_batch("RELEASE value_sweep_log")?,
            Err(error) => {
                tx.execute_batch("ROLLBACK TO value_sweep_log; RELEASE value_sweep_log")?;
                tracing::warn!(%error, request_id = %request, "stale USD attempt log could not be classified");
            }
        }
        let resolved: bool = tx.query_row(
            "SELECT metering_status NOT IN ('pending','unavailable') FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
            params![request, attempt],
            |r| r.get(0),
        )?;
        if resolved {
            report.from_usage_log += 1;
            return Ok(());
        }
    }
    if settle_outcome_in_tx(tx, request, attempt, AttemptOutcome::Unknown, false)? {
        report.outcome_unknown += 1;
    }
    Ok(())
}
/// Settles a batch, each attempt in its own savepoint. An attempt that
/// cannot be settled (e.g. a corrupt checkpoint) blocks only its own
/// (scope, window) for owner reconcile; the rest of the batch still commits.
fn sweep_batch_in_tx(
    tx: &Transaction<'_>,
    rows: &[(String, String)],
    report: &mut SweepReport,
) -> anyhow::Result<()> {
    for (request, attempt) in rows {
        tx.execute_batch("SAVEPOINT value_sweep")?;
        match sweep_one_in_tx(tx, request, attempt, report) {
            Ok(()) => tx.execute_batch("RELEASE value_sweep")?,
            Err(error) => {
                tx.execute_batch("ROLLBACK TO value_sweep; RELEASE value_sweep")?;
                let target: Option<(String, String)> = tx
                    .query_row(
                        "SELECT scope,window_id FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2",
                        params![request, attempt],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((scope, window)) = target {
                    tx.execute(
                        "INSERT INTO meta(key,value) VALUES(?1,'settlement_requires_reconcile') ON CONFLICT(key) DO NOTHING",
                        [block_key(&scope, &window)],
                    )?;
                }
                report.blocked += 1;
                tracing::warn!(%error, request_id = %request,
                    "stale USD attempt could not be settled; only its window awaits reconcile");
            }
        }
    }
    Ok(())
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SweepReport {
    pub from_usage_log: usize,
    pub outcome_unknown: usize,
    /// Attempts whose settlement failed; their window is blocked.
    pub blocked: usize,
}
/// Settles attempts left `pending` (or legacy `unavailable`) by a crash,
/// a lost usage write, or a stream that outlived every timeout. Attempts
/// started before `started_before_ms` (the later of process start and
/// now - (max request timeout + 5 min)) are selected in a read transaction
/// (WAL readers never block usage writes; the status scan is unindexed and
/// the schema is frozen), then settled in short IMMEDIATE write batches.
pub(crate) fn sweep_stale_attempts(
    config_dir: &Path,
    started_before_ms: i64,
) -> anyhow::Result<SweepReport> {
    assert_committed(config_dir)?;
    let candidates = {
        let mut reader = open_database(&database_path(config_dir), true)?;
        let tx = reader.transaction()?;
        let rows = sweep_candidates(&tx, started_before_ms, SWEEP_CANDIDATE_LIMIT)?;
        tx.commit()?;
        rows
    };
    let mut report = SweepReport::default();
    if candidates.is_empty() {
        return Ok(report);
    }
    let mut conn = open_database(&database_path(config_dir), false)?;
    for batch in candidates.chunks(SWEEP_WRITE_BATCH) {
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        sweep_batch_in_tx(&tx, batch, &mut report)?;
        tx.commit()?;
    }
    Ok(report)
}
/// Bounded maintenance never deletes attempt identities, pending risk, frozen
/// snapshot references, highest revisions, or the latest observation digest.
/// Older revisions are redundant once their exact replacement is committed.
pub(crate) fn compact_terminal_history(dir: &Path, now: i64) -> anyhow::Result<usize> {
    assert_committed(dir)?;
    let mut conn = open_database(&database_path(dir), false)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let last: Option<String> = tx
        .query_row(
            "SELECT value FROM meta WHERE key='value_compaction_at'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if last
        .and_then(|s| s.parse::<i64>().ok())
        .is_some_and(|at| now.saturating_sub(at) < 60_000)
    {
        return Ok(0);
    }
    let count = compact_in_tx(&tx, now.saturating_sub(30 * DAY_MS), now)?;
    tx.execute("INSERT INTO meta VALUES('value_compaction_at',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[now.to_string()])?;
    tx.commit()?;
    Ok(count)
}
fn compact_in_tx(tx: &Transaction<'_>, cutoff: i64, now: i64) -> anyhow::Result<usize> {
    let rows = {
        let mut q=tx.prepare("SELECT request_id,attempt_id,scope,started_at_ms FROM value_quota_attempts
        WHERE started_at_ms<?1 AND metering_status IN ('observed','conservative') AND compacted_at_ms IS NULL ORDER BY started_at_ms,request_id,attempt_id LIMIT 100")?;
        let rows = q.query_map([cutoff], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (request, attempt, key, at) in &rows {
        let checkpoint = read_checkpoint(tx, key, at.div_euclid(DAY_MS) * DAY_MS)?;
        ensure!(checkpoint.count()? > 0, "VALUE_QUOTA_CHECKPOINT_CORRUPT");
        tx.execute("DELETE FROM value_quota_revisions WHERE request_id=?1 AND attempt_id=?2 AND usage_revision<
            (SELECT usage_revision FROM value_quota_attempts WHERE request_id=?1 AND attempt_id=?2)",params![request,attempt])?;
        // Amount revisions may be compacted; pricing, aliases, resource plans
        // and bounds are the durable minimum needed by late observations.
        tx.execute("UPDATE value_quota_attempts SET compacted_at_ms=?3 WHERE request_id=?1 AND attempt_id=?2",params![request,attempt,now])?;
    }
    Ok(rows.len())
}
/// Diagnostics scan the share's rows via json_extract (unindexed); this is an
/// admin-only read and intentionally not on the request path.
pub(crate) fn diagnostics(dir: &Path, share_id: &str) -> anyhow::Result<serde_json::Value> {
    assert_committed(dir)?;
    let conn = open_database(&database_path(dir), true)?;
    let counts:(i64,i64,i64,Option<i64>)=conn.query_row("SELECT count(*),COALESCE(sum(metering_status='pending'),0),
        COALESCE(sum(metering_status='unavailable'),0),min(CASE WHEN metering_status IN ('pending','unavailable') THEN started_at_ms END)
        FROM value_quota_attempts WHERE json_extract(scope,'$.shareId')=?1",[share_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    let gaps: i64 = conn.query_row(
        "SELECT count(*) FROM value_quota_gaps WHERE json_extract(scope,'$.shareId')=?1",
        [share_id],
        |r| r.get(0),
    )?;
    let checkpoints: i64 = conn.query_row(
        "SELECT count(*) FROM value_quota_checkpoints WHERE json_extract(scope,'$.shareId')=?1",
        [share_id],
        |r| r.get(0),
    )?;
    let blocked: i64 = conn.query_row(
        "SELECT count(*) FROM meta WHERE key LIKE 'value_quota_blocked:%' AND instr(key,?1)>0",
        [format!("\"shareId\":{}", serde_json::to_string(share_id)?)],
        |r| r.get(0),
    )?;
    let pages: i64 = conn.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let page_size: i64 = conn.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    Ok(
        serde_json::json!({"attempts":counts.0,"pendingAttempts":counts.1,"unavailableAttempts":counts.2,
        "coverageGaps":gaps,"oldestUnresolvedAtMs":counts.3,"dailyCheckpoints":checkpoints,"blockedWindows":blocked,
        "databaseBytes":pages.saturating_mul(page_size),"capacityWarning":counts.0>=1_000_000 || pages.saturating_mul(page_size)>=4*1024*1024*1024i64,
        "retention":"attempt identities and latest revisions are never deleted; terminal duplicate tariffs and superseded revisions compact after 30 days"}),
    )
}
/// Read-only diagnostics; activation remains owned by normal tariff scheduling.
pub(crate) fn capability_snapshot(
    config_dir: &Path,
    scope: &Scope,
) -> anyhow::Result<Option<(String, PricingSnapshot)>> {
    assert_committed(config_dir)?;
    let conn = open_database(&database_path(config_dir), true)?;
    let revision: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [format!(
                "value_tariff:{}:{}",
                scope.router_url, scope.installation_id
            )],
            |r| r.get(0),
        )
        .optional()?;
    revision
        .map(|revision| {
            let snapshot =
                cached_snapshot(&conn, &scope.router_url, &scope.installation_id, &revision)?;
            Ok((revision, snapshot.as_ref().clone()))
        })
        .transpose()
}

fn priced_quantities(
    rates: &BTreeMap<String, String>,
    quantities: &BTreeMap<String, u64>,
) -> BTreeMap<String, u64> {
    quantities
        .iter()
        .filter(|(key, _)| {
            rates.contains_key(*key)
                || key
                    .split('/')
                    .next()
                    .is_some_and(|base| rates.contains_key(base))
        })
        .map(|(key, count)| (key.clone(), *count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("value_quota/tariff_tests.rs");
    include!("value_quota/resource_tests.rs");
    /// 2M tokens at $1/M = $2: larger than the $1 fixture limit, so the
    /// bounded reservation equals the remaining capacity.
    const ESTIMATE: RiskEstimate = RiskEstimate {
        input_tokens: 1_000_000,
        output_tokens: 1_000_000,
    };

    #[test]
    fn voucher_review_rechecks_only_disputed_usd_attempts_before_commit() {
        use crate::domain::sharing::quota_cycle::{opaque_id, AccountQuotaCycle, QuotaTimeBasis};
        use crate::domain::usage::quota_ledger::QuotaAttribution;
        let (mut db, scope, original, quota, revision) = setup();
        let dir = std::env::temp_dir().join(opaque_id());
        let window = Window {
            id: "redeem-review:request".into(),
            starts_at_ms: 100,
            ends_at_ms: Some(200),
            metered_from_ms: 100,
            account: Some(AccountQuotaCycle {
                stream_incarnation: "stream".into(),
                source_ref: "source".into(),
                source_epoch: 1,
                bucket_id: "shared_weekly".into(),
                cycle_id: "cycle".into(),
                cycle_sequence: 1,
                cycle_revision: 1,
                starts_at_ms: 100,
                ends_at_ms: Some(200),
                basis: QuotaTimeBasis::RedeemConfirmation,
                observed_at_ms: 200,
                event_id: "event".into(),
            }),
        };
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        for (id, at) in [("disputed", 199), ("outside", 200)] {
            let admission = Admission {
                scope: &scope,
                window: &original,
                quota: &quota,
                pricing_revision: &revision,
                policy_epoch: "epoch",
                request_id: id,
                attempt_id: "1",
                effective_model: "model",
                effective_tier: "standard",
                started_at_ms: at,
                estimate: RiskEstimate {
                    input_tokens: 10,
                    output_tokens: 10,
                },
                parallel_limit: 4,
                enforce: true,
                resource_plan: None,
                attribution: Some(QuotaAttribution {
                    source_ref: "source".into(),
                    source_epoch: 1,
                    bucket_id: "shared_weekly".into(),
                    started_at_ms: at,
                }),
            };
            evidence::record_admission(&tx, &admission, true).unwrap();
            admit_in_tx(&tx, &admission).unwrap();
        }
        let expected = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(expected.observed_picos, "0");
        assert_eq!(expected.pending_risk_picos, "20000000");
        // No current USD policy is supplied. The retired grant's actual in-flight
        // attempt still contributes to the historical user's review.
        let (checks, balances) =
            redemption_usage_in(Some(&tx), &dir, &window, 199, Vec::new()).unwrap();
        assert_eq!(balances.len(), 1);
        assert_eq!(balances[0].scope, scope);
        assert_eq!(balances[0].disputed.as_ref(), Some(&expected));
        assert_eq!(
            balances[0].selected.as_ref().unwrap().pending_risk_picos,
            "20000000"
        );
        settle_outcome_in_tx(&tx, "outside", "1", AttemptOutcome::Unknown, true).unwrap();
        for check in &checks {
            check.verify(&tx, &dir).unwrap();
        }
        settle_outcome_in_tx(&tx, "disputed", "1", AttemptOutcome::Unknown, true).unwrap();
        let waiting = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(waiting.observed_picos, "0");
        assert_eq!(waiting.pending_risk_picos, "20000000");
        let mut receipt = log_for(&scope, "disputed");
        receipt.input_tokens = Some(4);
        receipt.output_tokens = Some(5);
        settle_usage_log(&tx, &receipt).unwrap();
        let now = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(
            (now.observed_picos.as_str(), now.pending_risk_picos.as_str()),
            ("9000000", "0")
        );
        assert!(checks.iter().any(|c| c.verify(&tx, &dir).is_err()));
        let second = Scope {
            entitlement_id: Some("earlier-rental".into()),
            ..scope
        };
        let input = Admission {
            scope: &second,
            window: &original,
            quota: &quota,
            pricing_revision: &revision,
            policy_epoch: "epoch",
            request_id: "late",
            attempt_id: "1",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 150,
            estimate: RiskEstimate {
                input_tokens: 10,
                output_tokens: 10,
            },
            parallel_limit: 4,
            enforce: false,
            resource_plan: None,
            attribution: Some(QuotaAttribution {
                source_ref: "source".into(),
                source_epoch: 1,
                bucket_id: "shared_weekly".into(),
                started_at_ms: 150,
            }),
        };
        evidence::record_admission(&tx, &input, true).unwrap();
        admit_in_tx(&tx, &input).unwrap();
        let source_check = checks
            .iter()
            .find(|c| matches!(c, ReviewedWindow::SourceScopes { .. }))
            .unwrap();
        assert!(source_check
            .verify(&tx, &dir)
            .unwrap_err()
            .is::<RedemptionUsageChanged>());
    }

    #[test]
    fn opening_usd_usage_rechecks_window_expiry_after_waiting_for_the_database() {
        use crate::domain::usage::value_pricing::{ValueUsageEdit, ValueUsageEditAction};
        let (mut conn, scope, window, _, _) = setup();
        let edit = ValueUsageEdit {
            action: ValueUsageEditAction::Set,
            target_picos: Some("1".into()),
            expected_grant_revision: 1,
            window_id: window.id.clone(),
            expected_watermark: 0,
            operation_id: "expired-opening".into(),
            reason: "Opening usage".into(),
        };
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        let error = initialize_in_tx(
            &tx,
            &[Initialization {
                scope,
                window,
                grant_revision: 1,
                edit,
            }],
            "owner@example.test",
            1,
        )
        .unwrap_err();
        assert!(error.to_string().contains("REVISION_CONFLICT"), "{error}");
        assert_eq!(
            tx.query_row("SELECT count(*) FROM value_quota_adjustments", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
            0
        );
    }

    #[test]
    fn value_quota_reported_model_requires_the_same_identity_or_a_declared_exact_alias() {
        for reported in ["model", "declared-alias", "model-20261030", "other-model"] {
            let (mut conn, scope, window, quota, revision) = setup();
            let json: String = conn
                .query_row(
                    "SELECT payload_json FROM value_pricing_snapshots WHERE revision=?1",
                    [&revision],
                    |row| row.get(0),
                )
                .unwrap();
            let mut snapshot: PricingSnapshot = serde_json::from_str(&json).unwrap();
            snapshot
                .exact_aliases
                .insert("declared-alias".into(), "model".into());
            let revision = snapshot.revision().unwrap();
            let tx = conn.transaction().unwrap();
            install_in_tx(&tx, &scope, &revision, &snapshot, 0).unwrap();
            admit_in_tx(
                &tx,
                &Admission {
                    attribution: None,
                    resource_plan: None,
                    enforce: true,
                    scope: &scope,
                    window: &window,
                    policy_epoch: "epoch",
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: "reported-model",
                    attempt_id: "1",
                    effective_model: "model",
                    effective_tier: "standard",
                    started_at_ms: 1,
                    estimate: ESTIMATE,
                    parallel_limit: 4,
                },
            )
            .unwrap();
            settle_in_tx(
                &tx,
                &Observation {
                    resources: None,
                    request_id: "reported-model",
                    attempt_id: "1",
                    scope: &scope,
                    usage_revision: 1,
                    effective_model: "model",
                    effective_tier: "standard",
                    reported_model: Some(reported),
                    tokens: Some(ValueTokens {
                        fresh_input: 1,
                        ..Default::default()
                    }),
                    observed_tier: None,
                    outcome: ObservedOutcome::Final,
                    synthetic: false,
                },
            )
            .unwrap();
            let status = status_in_tx(&tx, &scope, &window).unwrap();
            let verified = matches!(reported, "model" | "declared-alias");
            assert_eq!(
                status.metering_status,
                if verified { "observed" } else { "pending" },
                "{reported}"
            );
            assert_eq!(
                status.pending_risk_picos,
                if verified { "0" } else { "1000000000000" },
                "{reported}"
            );
            assert_eq!(
                status.used_picos,
                if verified { "1000000" } else { "0" },
                "{reported}"
            );
        }
    }
    include!("value_quota/conversion_tests.rs");
    include!("value_quota/unpriced_tests.rs");
    include!("value_quota/retention_tests.rs");
    include!("value_quota/evidence_settlement_tests.rs");
    use crate::domain::usage::value_pricing::*;
    #[test]
    fn value_quota_durable_admission_is_atomic_across_connections_and_survives_reopen() {
        let (conn, scope, window, quota, revision) = setup();
        let dir = std::env::temp_dir().join(format!(
            "server-value-concurrency-{}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.sqlite3");
        conn.backup(rusqlite::DatabaseName::Main, &path, None)
            .unwrap();
        drop(conn);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut tasks = Vec::new();
        for i in 0..2 {
            let (path, scope, window, quota, revision, barrier) = (
                path.clone(),
                scope.clone(),
                window.clone(),
                quota.clone(),
                revision.clone(),
                barrier.clone(),
            );
            tasks.push(std::thread::spawn(move || {
                let mut conn = Connection::open(path).unwrap();
                conn.busy_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                barrier.wait();
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .unwrap();
                let request = format!("parallel-{i}");
                let result = admit_in_tx(
                    &tx,
                    &Admission {
                        attribution: None,
                        resource_plan: None,
                        enforce: true,
                        scope: &scope,
                        window: &window,
                        policy_epoch: "epoch",
                        quota: &quota,
                        pricing_revision: &revision,
                        request_id: &request,
                        attempt_id: "1",
                        effective_model: "model",
                        effective_tier: "standard",
                        started_at_ms: 1,
                        // 2,000 tokens at $1/M: a bounded reservation leaves
                        // room for a second concurrent request.
                        estimate: RiskEstimate {
                            input_tokens: 1_000,
                            output_tokens: 1_000,
                        },
                        parallel_limit: 4,
                    },
                );
                match result {
                    Ok(_) => {
                        tx.commit().unwrap();
                        true
                    }
                    Err(error) => panic!("bounded admission rejected: {error}"),
                }
            }));
        }
        assert_eq!(
            tasks
                .into_iter()
                .map(|task| task.join().unwrap())
                .filter(|ok| *ok)
                .count(),
            2
        );
        let reopened = Connection::open(&path).unwrap();
        assert_eq!(
            status_in_tx(&reopened, &scope, &window)
                .unwrap()
                .pending_risk_picos,
            "4000000000"
        );
        drop(reopened);
        // Independent restore evidence is outside the DB and cannot be undone
        // by replaying a backup. Only a complete later window is safe again.
        crate::infra::storage::write_json_pretty(
            &dir.join(RESTORE_FENCE),
            &RestoreFence {
                schema_version: 1,
                scopes: BTreeMap::from([(scope.key().unwrap(), 100)]),
            },
        )
        .unwrap();
        assert!(ensure_restore_coverage(&dir, &scope, &window).is_err());
        assert!(ensure_restore_coverage(
            &dir,
            &scope,
            &Window {
                starts_at_ms: DAY_MS,
                ends_at_ms: Some(2 * DAY_MS),
                ..window.clone()
            }
        )
        .is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn value_quota_checkpoints_cover_lifetime_and_partial_days_and_reject_corruption() {
        let (mut conn, scope, window, quota, revision) = setup();
        let lifetime = Window {
            id: "lifetime".into(),
            ends_at_ms: None,
            ..window.clone()
        };
        for (i, at) in [1, DAY_MS, 2 * DAY_MS + 2].into_iter().enumerate() {
            let tx = conn.transaction().unwrap();
            let request = format!("request-{i}");
            admit_in_tx(
                &tx,
                &Admission {
                    attribution: None,
                    resource_plan: None,
                    enforce: false,
                    scope: &scope,
                    window: &lifetime,
                    policy_epoch: "epoch",
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: &request,
                    attempt_id: "1",
                    effective_model: "model",
                    effective_tier: "standard",
                    started_at_ms: at,
                    estimate: ESTIMATE,
                    parallel_limit: 4,
                },
            )
            .unwrap();
            settle_in_tx(
                &tx,
                &Observation {
                    resources: None,
                    scope: &scope,
                    request_id: &request,
                    reported_model: None,
                    attempt_id: "1",
                    usage_revision: 1,
                    effective_model: "model",
                    effective_tier: "standard",
                    tokens: Some(ValueTokens {
                        fresh_input: 10,
                        ..Default::default()
                    }),
                    observed_tier: None,
                    outcome: ObservedOutcome::Final,
                    synthetic: false,
                },
            )
            .unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(
            status_in_tx(&conn, &scope, &lifetime).unwrap().used_picos,
            "30000000"
        );
        let partial = Window {
            account: None,
            id: "anchored".into(),
            starts_at_ms: 2,
            ends_at_ms: Some(2 * DAY_MS + 2),
            metered_from_ms: 0,
        };
        assert_eq!(
            status_in_tx(&conn, &scope, &partial).unwrap().used_picos,
            "10000000"
        );
        conn.execute(
            "UPDATE value_quota_checkpoints SET payload_json='{}' WHERE day_start_ms=0",
            [],
        )
        .unwrap();
        assert!(status_in_tx(&conn, &scope, &lifetime).is_err());
    }
    /// Deterministic capacity fixture, not a throughput/SLO assertion. Run
    /// explicitly; ordinary CI keeps the correctness fixtures small.
    #[test]
    #[ignore = "opt-in 100,000-attempt exact checkpoint read capacity check"]
    fn value_quota_capacity_100000_preserves_exact_amounts_and_uses_scope_index() {
        let (mut conn, scope, window, _, revision) = setup();
        let lifetime = Window {
            id: "lifetime".into(),
            ends_at_ms: None,
            ..window
        };
        let key = scope.key().unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute("WITH RECURSIVE n(v) AS (SELECT 1 UNION ALL SELECT v+1 FROM n WHERE v<100000)
            INSERT INTO value_quota_attempts(request_id,attempt_id,scope,policy_epoch,window_id,started_at_ms,pricing_revision,
            effective_model,effective_tier,frozen_tariff_json,usage_revision,usage_picos,pending_risk_picos,metering_status,watermark,compacted_at_ms)
            SELECT 'capacity-'||v,'1',?1,'epoch','lifetime',v*1000,?2,'model','standard','null',1,'1','0','observed',v,1 FROM n",params![key,revision]).unwrap();
        let days=tx.prepare("SELECT (started_at_ms/86400000)*86400000,count(*),max(watermark) FROM value_quota_attempts WHERE scope=?1 GROUP BY 1").unwrap()
            .query_map([&key],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,u64>(1)?,r.get::<_,u64>(2)?))).unwrap()
            .collect::<rusqlite::Result<Vec<_>>>().unwrap();
        for (day, count, watermark) in days {
            let checkpoint = Checkpoint {
                amount: count.to_string(),
                risk: "0".into(),
                states: BTreeMap::from([("observed".into(), count)]),
                revisions: BTreeMap::from([(revision.clone(), count)]),
                watermark,
            };
            let json = serde_json::to_string(&checkpoint).unwrap();
            tx.execute(
                "INSERT INTO value_quota_checkpoints VALUES(?1,?2,?3,?4)",
                params![key, day, json, sha256_hex(json.as_bytes())],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        let began = std::time::Instant::now();
        let status = status_in_tx(&conn, &scope, &lifetime).unwrap();
        eprintln!(
            "100,000 attempts / exact lifetime read: {:?}",
            began.elapsed()
        );
        assert_eq!(status.used_picos, "100000");
        assert_eq!(status.usage_watermark, 100000);
        let plan=conn.prepare("EXPLAIN QUERY PLAN SELECT count(*) FROM value_quota_attempts WHERE scope=?1 AND started_at_ms>=?2 AND started_at_ms<?3").unwrap()
            .query_map(params![key,0,i64::MAX],|r|r.get::<_,String>(3)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap().join(" ");
        assert!(plan.contains("INDEX"), "{plan}");
    }
    #[test]
    fn value_quota_compaction_keeps_deduplication_and_accepts_exact_late_revisions() {
        let (mut conn, scope, window, quota, revision) = setup();
        let a = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "compact",
            attempt_id: "1",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: ESTIMATE,
            parallel_limit: 4,
        };
        let tx = conn.transaction().unwrap();
        admit_in_tx(&tx, &a).unwrap();
        for usage_revision in 1..=3 {
            settle_in_tx(
                &tx,
                &Observation {
                    resources: None,
                    scope: &scope,
                    request_id: a.request_id,
                    reported_model: None,
                    attempt_id: "1",
                    usage_revision,
                    effective_model: "model",
                    effective_tier: "standard",
                    tokens: Some(ValueTokens {
                        fresh_input: usage_revision,
                        ..Default::default()
                    }),
                    observed_tier: None,
                    outcome: ObservedOutcome::Final,
                    synthetic: false,
                },
            )
            .unwrap();
        }
        let before = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(compact_in_tx(&tx, DAY_MS, 40 * DAY_MS).unwrap(), 1);
        assert_eq!(
            status_in_tx(&tx, &scope, &window).unwrap().used_picos,
            before.used_picos
        );
        assert_eq!(
            tx.query_row("SELECT count(*) FROM value_quota_revisions", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        admit_in_tx(&tx, &a).unwrap();
        let o = Observation {
            resources: None,
            scope: &scope,
            request_id: a.request_id,
            reported_model: None,
            attempt_id: "1",
            usage_revision: 4,
            effective_model: "model",
            effective_tier: "standard",
            tokens: Some(ValueTokens {
                fresh_input: 1,
                ..Default::default()
            }),
            observed_tier: None,
            outcome: ObservedOutcome::Final,
            synthetic: false,
        };
        settle_in_tx(&tx, &o).unwrap();
        settle_in_tx(&tx, &o).unwrap();
        assert_eq!(
            status_in_tx(&tx, &scope, &window).unwrap().used_picos,
            "1000000"
        );
        assert!(
            status_in_tx(&tx, &scope, &window).unwrap().usage_watermark > before.usage_watermark
        );
        tx.commit().unwrap();
    }
    #[test]
    fn value_quota_router_ahead_ack_freezes_restored_authority_instead_of_resetting_usage() {
        let (mut conn, scope, window, _, revision) = setup();
        let status = ValueQuotaStatus {
            email: scope.email.clone(),
            policy_epoch: "epoch".into(),
            window_id: window.id.clone(),
            window_starts_at_ms: 0,
            resets_at_ms: window.ends_at_ms,
            metered_from_ms: 0,
            active_pricing_revision: revision,
            usage_pricing_revisions_digest: "digest".into(),
            usage_watermark: 0,
            limit_usd_micros: Some("1000000".into()),
            used_picos: "0".into(),
            observed_picos: "0".into(),
            manual_offset_picos: "0".into(),
            pending_risk_picos: "0".into(),
            metering_status: "observed".into(),
            synced_at_ms: 1,
            unpriced_requests: None,
            unpriced_tokens: None,
            unpriced_models: None,
        };
        let tx = conn.transaction().unwrap();
        assert!(!ack_in_tx(&tx, &scope, &status, 0, 10).unwrap());
        assert!(ack_in_tx(&tx, &scope, &status, 1, 11).unwrap());
        tx.commit().unwrap();
        // Only this (scope, window) is blocked; the next window runs.
        assert_eq!(
            status_in_tx(&conn, &scope, &window)
                .unwrap()
                .metering_status,
            "blocked"
        );
        let next = Window {
            account: None,
            id: "day:1".into(),
            starts_at_ms: DAY_MS,
            ends_at_ms: Some(2 * DAY_MS),
            metered_from_ms: 0,
        };
        assert_eq!(
            status_in_tx(&conn, &scope, &next).unwrap().metering_status,
            "observed"
        );
        // The block remembers the Router's watermark; a later, higher ACK
        // raises it.
        let tx = conn.transaction().unwrap();
        assert!(ack_in_tx(&tx, &scope, &status, 5, 12).unwrap());
        assert_eq!(
            blocked_router_watermark(&tx, &block_key(&scope.key().unwrap(), &window.id)).unwrap(),
            Some(5)
        );
        // `set` reconciles past the Router: the adjustment watermark is
        // above the Router's, so the next projection is accepted instead of
        // re-blocking the (lifetime) window forever.
        let edit = ValueUsageEdit {
            action: ValueUsageEditAction::Set,
            target_picos: Some("0".into()),
            expected_grant_revision: 1,
            window_id: window.id.clone(),
            expected_watermark: 0,
            operation_id: "reconcile-router-ahead".into(),
            reason: "restored database reviewed".into(),
        };
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 1,
                edit: &edit,
            }],
            "owner",
            13,
            0,
            &[],
        )
        .unwrap();
        let reconciled = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(reconciled.metering_status, "observed");
        assert!(reconciled.usage_watermark > 5);
        let refreshed = ValueQuotaStatus {
            usage_watermark: reconciled.usage_watermark,
            ..status.clone()
        };
        assert!(!ack_in_tx(&tx, &scope, &refreshed, reconciled.usage_watermark, 14).unwrap());
        tx.commit().unwrap();
    }
    #[test]
    fn value_quota_streaming_revision_zero_and_final_revision_one_never_collide_or_release_early() {
        use crate::domain::providers::model::{AppKind, ProviderType};
        use crate::domain::usage::store::{
            TokenUsage, UsageLog, UsageLogContext, UsageModelMetadata,
        };
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        admit_in_tx(
            &tx,
            &Admission {
                attribution: None,
                resource_plan: None,
                enforce: true,
                scope: &scope,
                window: &window,
                policy_epoch: "epoch",
                quota: &quota,
                pricing_revision: &revision,
                request_id: "stream",
                attempt_id: "1",
                effective_model: "model",
                effective_tier: "standard",
                started_at_ms: 1,
                estimate: ESTIMATE,
                parallel_limit: 4,
            },
        )
        .unwrap();
        tx.commit().unwrap();
        let mut log = UsageLog::new(
            AppKind::Codex,
            "provider".into(),
            "Provider".into(),
            ProviderType::Codex,
            200,
            1,
            UsageModelMetadata {
                model: Some("model".into()),
                ..Default::default()
            },
            TokenUsage {
                input_tokens: Some(10),
                output_tokens: Some(1),
                ..Default::default()
            },
        );
        log.apply_context(UsageLogContext {
            request_id: Some("stream".into()),
            share_id: Some(scope.share_id.clone()),
            user_email: Some(scope.email.clone()),
            ..Default::default()
        });
        log.is_streaming = true;
        log.stream_status = Some("streaming".into());
        log.usage_revision = 0;
        let tx = conn.transaction().unwrap();
        settle_usage_log(&tx, &log).unwrap();
        tx.commit().unwrap();
        let state = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(state.used_picos, "11000000");
        assert_eq!(state.metering_status, "pending");
        assert_eq!(state.pending_risk_picos, "999989000000");
        log.stream_status = Some("completed".into());
        log.usage_revision = 1;
        let tx = conn.transaction().unwrap();
        settle_usage_log(&tx, &log).unwrap();
        settle_usage_log(&tx, &log).unwrap();
        tx.commit().unwrap();
        let state = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(state.metering_status, "observed");
        assert_eq!(state.pending_risk_picos, "0");
        log.usage_revision = 2;
        log.output_tokens = Some(0);
        let tx = conn.transaction().unwrap();
        settle_usage_log(&tx, &log).unwrap();
        tx.commit().unwrap();
        assert_eq!(
            status_in_tx(&conn, &scope, &window).unwrap().used_picos,
            "10000000"
        );
        // A broken USD checkpoint must not discard real usage/Token evidence
        // or leak partially applied monetary revisions out of its savepoint.
        conn.execute(
            "UPDATE value_quota_checkpoints SET payload_sha256='corrupt'",
            [],
        )
        .unwrap();
        log.usage_revision = 3;
        log.output_tokens = Some(2);
        let tx = conn.transaction().unwrap();
        super::super::upsert_usage_row(&tx, &log).unwrap();
        super::super::quota::upsert_log(&tx, &log).unwrap();
        assert!(!settle_usage_log_isolated(&tx, &log).unwrap());
        tx.commit().unwrap();
        let kept: (i64, String) = conn.query_row(
            "SELECT usage_revision,usage_picos FROM value_quota_attempts WHERE request_id='stream'",
            [], |r| Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(kept, (3, "10000000".into()));
        assert_eq!(
            conn.query_row(
                "SELECT usage_revision FROM usage_records WHERE request_id='stream'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            3
        );
        assert!(status_in_tx(&conn, &scope, &window).is_err());
        assert_eq!(
            conn.query_row(
                "SELECT value FROM meta WHERE key=?1",
                [block_key(&scope.key().unwrap(), &window.id)],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "settlement_requires_reconcile"
        );
        // The owner reconcile (`set`) rebuilds the scope's checkpoints and
        // clears only this window's block, in one audited transaction.
        let tx = conn.transaction().unwrap();
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 1,
                edit: &ValueUsageEdit {
                    action: ValueUsageEditAction::Set,
                    target_picos: Some("10000000".into()),
                    expected_grant_revision: 1,
                    window_id: window.id.clone(),
                    expected_watermark: 0,
                    operation_id: "reconcile-1".into(),
                    reason: "reviewed".into(),
                },
            }],
            "owner",
            10,
            0,
            &[],
        )
        .unwrap();
        tx.commit().unwrap();
        let state = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(state.metering_status, "observed");
        assert_eq!(state.used_picos, "10000000");
    }
    #[test]
    fn value_quota_manual_offsets_are_atomic_idempotent_and_never_delete_observed_usage() {
        let (mut conn, scope, window, _, _) = setup();
        let edit = ValueUsageEdit {
            action: ValueUsageEditAction::Set,
            target_picos: Some("123456789".into()),
            expected_grant_revision: 7,
            window_id: window.id.clone(),
            expected_watermark: 0,
            operation_id: "manual-1".into(),
            reason: "Reviewed adjustment".into(),
        };
        let tx = conn.transaction().unwrap();
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 7,
                edit: &edit,
            }],
            "owner",
            10,
            0,
            &[],
        )
        .unwrap();
        tx.commit().unwrap();
        let current = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(current.used_picos, "123456789");
        let tx = conn.transaction().unwrap();
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 7,
                edit: &edit,
            }],
            "owner",
            11,
            0,
            &[],
        )
        .unwrap();
        tx.commit().unwrap();
        assert_eq!(
            status_in_tx(&conn, &scope, &window)
                .unwrap()
                .usage_watermark,
            current.usage_watermark
        );
        let clear = ValueUsageEdit {
            action: ValueUsageEditAction::Clear,
            target_picos: None,
            expected_watermark: current.usage_watermark,
            operation_id: "manual-2".into(),
            ..edit.clone()
        };
        let other = Scope {
            email: "another@example.test".into(),
            ..scope.clone()
        };
        let tx = conn.transaction().unwrap();
        assert!(apply_adjustments_in_tx(
            &tx,
            &[
                Adjustment {
                    scope: &scope,
                    window: &window,
                    grant_revision: 7,
                    edit: &clear
                },
                Adjustment {
                    scope: &other,
                    window: &window,
                    grant_revision: 7,
                    edit: &edit
                }
            ],
            "owner",
            12,
            0,
            &[],
        )
        .is_err());
        drop(tx);
        assert_eq!(
            status_in_tx(&conn, &scope, &window).unwrap().used_picos,
            "123456789"
        );
        let tx = conn.transaction().unwrap();
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 7,
                edit: &clear,
            }],
            "owner",
            13,
            0,
            &[],
        )
        .unwrap();
        tx.commit().unwrap();
        assert_eq!(
            status_in_tx(&conn, &scope, &window).unwrap().used_picos,
            "0"
        );
    }
    #[test]
    fn value_quota_adjustments_cannot_lower_observed_consumption_or_panic_on_corrupt_counts() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        admit_in_tx(
            &tx,
            &Admission {
                attribution: None,
                resource_plan: None,
                enforce: true,
                scope: &scope,
                window: &window,
                policy_epoch: "epoch",
                quota: &quota,
                pricing_revision: &revision,
                request_id: "used",
                attempt_id: "1",
                effective_model: "model",
                effective_tier: "standard",
                started_at_ms: 1,
                estimate: ESTIMATE,
                parallel_limit: 4,
            },
        )
        .unwrap();
        settle_in_tx(
            &tx,
            &Observation {
                resources: None,
                request_id: "used",
                reported_model: None,
                attempt_id: "1",
                scope: &scope,
                usage_revision: 1,
                effective_model: "model",
                effective_tier: "standard",
                tokens: Some(ValueTokens {
                    fresh_input: 1,
                    ..Default::default()
                }),
                observed_tier: None,
                outcome: ObservedOutcome::Final,
                synthetic: false,
            },
        )
        .unwrap();
        tx.commit().unwrap();
        let before = status_in_tx(&conn, &scope, &window).unwrap();
        let edit = ValueUsageEdit {
            action: ValueUsageEditAction::Set,
            target_picos: Some("0".into()),
            expected_grant_revision: 1,
            window_id: window.id.clone(),
            expected_watermark: before.usage_watermark,
            operation_id: "cannot-erase".into(),
            reason: "reviewed".into(),
        };
        let tx = conn.transaction().unwrap();
        assert!(apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 1,
                edit: &edit
            }],
            "owner",
            2,
            0,
            &[],
        )
        .is_err());
        drop(tx);
        assert_eq!(
            status_in_tx(&conn, &scope, &window).unwrap().used_picos,
            before.used_picos
        );
        let checkpoint = Checkpoint {
            states: BTreeMap::from([("observed".into(), u64::MAX), ("gap".into(), 1)]),
            ..Checkpoint::empty()
        };
        assert!(checkpoint.count().is_err());
    }
    #[test]
    fn market_trial_reservations_share_one_atomic_budget_and_contracts_are_isolated() {
        let (mut conn, mut scope, window, quota, revision) = setup();
        scope.entitlement_id = Some("first".into());
        let trial = MarketTrialBudget {
            scope_id: "one-time".into(),
            entitlement_id: "first".into(),
            allowance_micros: "10".into(),
            limit_micros: "5".into(),
            scope_used_picos: "0".into(),
            used_picos: "0".into(),
        };
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO value_quota_coverage(scope,collected_from_ms) VALUES(?1,0)",
            [scope.key().unwrap()],
        )
        .unwrap();
        let admission = |request_id, scope| Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id,
            attempt_id: "1",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: RiskEstimate {
                input_tokens: 1,
                output_tokens: 2,
            },
            parallel_limit: 4,
        };
        assert_eq!(
            admit_with_trial_in_tx(&tx, &admission("one", &scope), Some(&trial))
                .unwrap()
                .reserved_picos,
            3_000_000
        );
        assert_eq!(
            admit_with_trial_in_tx(&tx, &admission("two", &scope), Some(&trial))
                .unwrap()
                .reserved_picos,
            2_000_000
        );
        let busy =
            admit_with_trial_in_tx(&tx, &admission("three", &scope), Some(&trial)).unwrap_err();
        assert_eq!(
            busy.downcast_ref::<ValueQuotaRejection>().unwrap().kind,
            ValueQuotaRejectionKind::Busy
        );
        // An identical replay does not allocate a second reservation.
        assert_eq!(
            admit_with_trial_in_tx(&tx, &admission("one", &scope), Some(&trial))
                .unwrap()
                .reserved_picos,
            3_000_000
        );
        for (id, count) in [("one", 3), ("two", 2)] {
            let mut log = log_for(&scope, id);
            log.input_tokens = Some(count);
            log.output_tokens = Some(0);
            settle_log_in_tx(&tx, &log, false).unwrap();
        }
        let exhausted =
            admit_with_trial_in_tx(&tx, &admission("three", &scope), Some(&trial)).unwrap_err();
        assert_eq!(
            exhausted
                .downcast_ref::<ValueQuotaRejection>()
                .unwrap()
                .kind,
            ValueQuotaRejectionKind::Exhausted
        );
        // Genuine evidence may lower the periodic meter after a conservative
        // result, but the durable trial floor must survive even if its Share
        // mirror had not been written when the process crashed.
        let old = read_attempt_row(&tx, "one", "1").unwrap().unwrap();
        write_settlement(
            &tx, "one", "1", &old, 1, "lower", "{}", 0, "observed", 0, None,
        )
        .unwrap();
        assert_eq!(
            status_in_tx(&tx, &scope, &window).unwrap().used_picos,
            "2000000"
        );
        assert!(admit_with_trial_in_tx(&tx, &admission("three", &scope), Some(&trial)).is_err());
        compact_in_tx(&tx, 2, 30 * DAY_MS).unwrap();
        let mirrored = settled_request_picos_in(
            &tx,
            &[SettledRequest {
                request_id: "one",
                share_id: "share",
                email: "user@example.com",
                entitlement_id: Some("first"),
            }],
        )
        .unwrap();
        assert_eq!(
            mirrored["one"], 3_000_000,
            "the trial floor survives compaction and mirror recovery"
        );
        // A new contract starts a fresh periodic meter, including at the
        // same millisecond, but still shares the original lifetime trial.
        let second_scope = Scope {
            entitlement_id: Some("second".into()),
            ..scope.clone()
        };
        let second_trial = MarketTrialBudget {
            entitlement_id: "second".into(),
            ..trial.clone()
        };
        tx.execute(
            "INSERT INTO value_quota_coverage(scope,collected_from_ms) VALUES(?1,0)",
            [second_scope.key().unwrap()],
        )
        .unwrap();
        assert_eq!(
            status_in_tx(&tx, &second_scope, &window)
                .unwrap()
                .used_picos,
            "0"
        );
        assert_eq!(
            admit_with_trial_in_tx(&tx, &admission("four", &second_scope), Some(&second_trial))
                .unwrap()
                .reserved_picos,
            3_000_000
        );
        assert_eq!(
            status_in_tx(&tx, &scope, &window).unwrap().used_picos,
            "2000000"
        );
        // A persisted monotonic floor cannot be reopened by lower evidence.
        let floored = MarketTrialBudget {
            scope_used_picos: "10000000".into(),
            ..second_trial.clone()
        };
        assert!(
            admit_with_trial_in_tx(&tx, &admission("five", &second_scope), Some(&floored)).is_err()
        );
        // Ordinary keys remain byte-for-byte compatible with old ledgers.
        let ordinary = Scope {
            entitlement_id: None,
            ..scope.clone()
        };
        assert!(!ordinary.key().unwrap().contains("entitlementId"));
        assert_eq!(
            status_in_tx(&tx, &ordinary, &window).unwrap().used_picos,
            "0"
        );
    }

    fn setup() -> (Connection, Scope, Window, ValueQuota, String) {
        let mut conn = Connection::open_in_memory().unwrap();
        schema::initialize_schema(&conn).unwrap();
        let scope = Scope {
            router_url: "https://router.test".into(),
            installation_id: "install".into(),
            share_id: "share".into(),
            email: "user@example.com".into(),
            entitlement_id: None,
        };
        let window = Window {
            account: None,
            id: "day:0".into(),
            starts_at_ms: 0,
            ends_at_ms: Some(86400000),
            metered_from_ms: 0,
        };
        let rates = ExecutionRates {
            input: Some("1000000".into()),
            output: Some("1000000".into()),
            cache_read: None,
            cache_write5m: None,
            cache_write1h: None,
            cache_write_policy: CacheWritePolicy::Unavailable,
        };
        let snapshot = PricingSnapshot {
            schema_version: 1,
            tariff_policy_id: TARIFF_POLICY.into(),
            currency: "USD".into(),
            exact_aliases: BTreeMap::new(),
            models: BTreeMap::from([(
                "model".into(),
                ExecutionModelPrice {
                    resources: Default::default(),
                    context_input_basis: ContextInputBasis::RawInput,
                    long_context_threshold: None,
                    long_context_inclusive: false,
                    rates: BTreeMap::from([("standard/base".into(), rates)]),
                },
            )]),
        };
        let revision = snapshot.revision().unwrap();
        let tx = conn.transaction().unwrap();
        install_in_tx(&tx, &scope, &revision, &snapshot, 0).unwrap();
        tx.commit().unwrap();
        conn.execute(
            "INSERT INTO value_quota_coverage VALUES(?1,0)",
            [scope.key().unwrap()],
        )
        .unwrap();
        let quota = ValueQuota {
            unpriced_usage: Default::default(),
            limit_usd_micros: "1000000".into(),
            tariff_policy_id: TARIFF_POLICY.into(),
        };
        (conn, scope, window, quota, revision)
    }
    #[test]
    fn durable_risk_and_revision_idempotency_survive_policy_changes() {
        let (mut conn, scope, window, quota, revision) = setup();
        let a = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch-a",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "r1",
            attempt_id: "0",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: ESTIMATE,
            parallel_limit: 4,
        };
        {
            let tx = conn.transaction().unwrap();
            admit_in_tx(&tx, &a).unwrap();
            tx.commit().unwrap();
        }
        {
            let tx = conn.transaction().unwrap();
            assert!(admit_in_tx(
                &tx,
                &Admission {
                    request_id: "r2",
                    policy_epoch: "epoch-b",
                    ..a.clone()
                }
            )
            .is_err());
        }
        let o = Observation {
            resources: None,
            request_id: "r1",
            reported_model: None,
            attempt_id: "0",
            scope: &scope,
            usage_revision: 1,
            effective_model: "model",
            effective_tier: "standard",
            tokens: Some(ValueTokens {
                fresh_input: 1_100_000,
                ..Default::default()
            }),
            observed_tier: None,
            outcome: ObservedOutcome::Final,
            synthetic: false,
        };
        {
            let tx = conn.transaction().unwrap();
            settle_in_tx(&tx, &o).unwrap();
            settle_in_tx(&tx, &o).unwrap();
            tx.commit().unwrap();
        }
        let view = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(view.used_picos, "1100000000000");
        assert_eq!(view.pending_risk_picos, "0");
        {
            // A retry after a policy edit is the same attempt identity.
            let tx = conn.transaction().unwrap();
            admit_in_tx(
                &tx,
                &Admission {
                    policy_epoch: "epoch-b",
                    ..a.clone()
                },
            )
            .unwrap();
            let exhausted = admit_in_tx(
                &tx,
                &Admission {
                    request_id: "r3",
                    ..a.clone()
                },
            )
            .unwrap_err();
            assert_eq!(
                exhausted.downcast_ref::<ValueQuotaRejection>(),
                Some(&ValueQuotaRejection {
                    kind: ValueQuotaRejectionKind::Exhausted,
                    resets_at_ms: window.ends_at_ms,
                })
            );
        }
        {
            let tx = conn.transaction().unwrap();
            assert!(admit_in_tx(
                &tx,
                &Admission {
                    request_id: "r2",
                    policy_epoch: "epoch-b",
                    ..a.clone()
                }
            )
            .is_err());
        }
        {
            let tx = conn.transaction().unwrap();
            settle_in_tx(
                &tx,
                &Observation {
                    resources: None,
                    usage_revision: 2,
                    tokens: Some(ValueTokens {
                        fresh_input: 10,
                        ..Default::default()
                    }),
                    ..o
                },
            )
            .unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(
            status_in_tx(&conn, &scope, &window).unwrap().used_picos,
            "10000000"
        );
    }
    #[test]
    fn legacy_missing_usage_keeps_the_original_charge_and_rejects_cross_scope_reuse() {
        let (mut conn, scope, window, quota, revision) = setup();
        let a = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "r1",
            attempt_id: "0",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: ESTIMATE,
            parallel_limit: 4,
        };
        let tx = conn.transaction().unwrap();
        admit_versioned_in_tx(&tx, &a, None, false).unwrap();
        settle_in_tx(
            &tx,
            &Observation {
                resources: None,
                request_id: "r1",
                reported_model: None,
                attempt_id: "0",
                scope: &scope,
                usage_revision: 1,
                effective_model: "model",
                effective_tier: "standard",
                tokens: None,
                observed_tier: None,
                outcome: ObservedOutcome::Unknown,
                synthetic: false,
            },
        )
        .unwrap();
        tx.commit().unwrap();
        let view = status_in_tx(&conn, &scope, &window).unwrap();
        assert_eq!(view.metering_status, "conservative");
        assert_eq!(view.pending_risk_picos, "0");
        assert_eq!(view.used_picos, "1000000000000");
        let other = Scope {
            email: "other@example.com".into(),
            ..scope.clone()
        };
        let tx = conn.transaction().unwrap();
        assert!(admit_in_tx(&tx, &Admission { scope: &other, ..a }).is_err());
    }
    #[test]
    fn report_cleanup_and_old_window_revisions_do_not_reset_current_usage() {
        let (mut conn, scope, window, quota, revision) = setup();
        let a = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "old",
            attempt_id: "0",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: ESTIMATE,
            parallel_limit: 4,
        };
        let tx = conn.transaction().unwrap();
        admit_in_tx(&tx, &a).unwrap();
        tx.commit().unwrap();
        conn.execute("DELETE FROM usage_records", []).unwrap();
        let next = Window {
            id: "day:1".into(),
            starts_at_ms: 86400000,
            ends_at_ms: Some(172800000),
            ..window.clone()
        };
        assert_eq!(status_in_tx(&conn, &scope, &next).unwrap().used_picos, "0");
        assert_ne!(
            status_in_tx(&conn, &scope, &window)
                .unwrap()
                .pending_risk_picos,
            "0"
        );
        conn.execute("UPDATE value_quota_coverage SET collected_from_ms=2", [])
            .unwrap();
        assert!(status_in_tx(&conn, &scope, &window).is_err());
    }

    #[test]
    fn value_quota_bounded_reservation_enforces_parallel_cap_with_a_distinct_busy_code() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        let base = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "p0",
            attempt_id: "1",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: ESTIMATE,
            parallel_limit: 2,
        };
        let estimate = RiskEstimate {
            input_tokens: 1_000,
            output_tokens: 1_000,
        };
        for id in ["p0", "p1"] {
            let admitted = admit_in_tx(
                &tx,
                &Admission {
                    request_id: id,
                    estimate,
                    ..base.clone()
                },
            )
            .unwrap();
            assert_eq!(admitted.reserved_picos, 2_000_000_000);
        }
        let busy = admit_in_tx(
            &tx,
            &Admission {
                request_id: "p2",
                estimate,
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(
            busy.downcast_ref::<ValueQuotaRejection>().unwrap().kind,
            ValueQuotaRejectionKind::Busy
        );
        // Reservations alone filling the limit is temporary: busy, not exhausted.
        assert!(settle_outcome_in_tx(&tx, "p1", "1", AttemptOutcome::NotSent, true).unwrap());
        admit_in_tx(
            &tx,
            &Admission {
                request_id: "big",
                parallel_limit: 4,
                ..base.clone()
            },
        )
        .unwrap();
        let full = admit_in_tx(
            &tx,
            &Admission {
                request_id: "p3",
                estimate,
                parallel_limit: 4,
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(
            full.downcast_ref::<ValueQuotaRejection>().unwrap().kind,
            ValueQuotaRejectionKind::Busy
        );
    }
    #[test]
    fn value_quota_outcomes_release_or_charge_once_and_yield_to_genuine_usage() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        let a = Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id: "not-sent",
            attempt_id: "1",
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: RiskEstimate {
                input_tokens: 10,
                output_tokens: 10,
            },
            parallel_limit: 4,
        };
        admit_in_tx(&tx, &a).unwrap();
        assert!(settle_outcome_in_tx(&tx, "not-sent", "1", AttemptOutcome::NotSent, true).unwrap());
        assert!(
            !settle_outcome_in_tx(&tx, "not-sent", "1", AttemptOutcome::Unknown, true).unwrap()
        );
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(
            (view.used_picos.as_str(), view.pending_risk_picos.as_str()),
            ("0", "0")
        );
        assert_eq!(view.metering_status, "observed");
        admit_in_tx(
            &tx,
            &Admission {
                request_id: "unknown",
                ..a.clone()
            },
        )
        .unwrap();
        assert!(settle_outcome_in_tx(&tx, "unknown", "1", AttemptOutcome::Unknown, true).unwrap());
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(view.used_picos, "0");
        assert_eq!(view.pending_risk_picos, "20000000");
        assert_eq!(view.metering_status, "pending");
        // A late genuine usage log replaces the synthetic charge exactly.
        assert!(settle_in_tx(
            &tx,
            &Observation {
                resources: None,
                request_id: "unknown",
                attempt_id: "1",
                scope: &scope,
                usage_revision: 1,
                effective_model: "model",
                effective_tier: "standard",
                reported_model: None,
                observed_tier: None,
                tokens: Some(ValueTokens {
                    fresh_input: 3,
                    output: 2,
                    ..Default::default()
                }),
                outcome: ObservedOutcome::Final,
                synthetic: false,
            },
        )
        .unwrap());
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(view.used_picos, "5000000");
        assert_eq!(view.metering_status, "observed");
    }
    fn log_for(scope: &Scope, request: &str) -> crate::domain::usage::store::UsageLog {
        use crate::domain::providers::model::{AppKind, ProviderType};
        use crate::domain::usage::store::{
            TokenUsage, UsageLog, UsageLogContext, UsageModelMetadata,
        };
        let mut log = UsageLog::new(
            AppKind::Claude,
            "provider".into(),
            "Provider".into(),
            ProviderType::Claude,
            200,
            1,
            UsageModelMetadata {
                model: Some("model".into()),
                ..Default::default()
            },
            TokenUsage::default(),
        );
        log.apply_context(UsageLogContext {
            request_id: Some(request.into()),
            share_id: Some(scope.share_id.clone()),
            user_email: Some(scope.email.clone()),
            ..Default::default()
        });
        log
    }
    #[test]
    fn value_quota_log_outcomes_classify_errors_interruptions_and_retries() {
        let (_, scope, _, _, _) = setup();
        let meta = AttemptMeta {
            evidence_only: false,
            frozen_tariff_sha256: None,
            exact_aliases: BTreeMap::new(),
            resource_plan: None,
            input_tokens: 100,
            output_tokens: 50,
            reserved_picos: "1".into(),
            admission_revision: None,
        };
        let mut error = log_for(&scope, "e");
        error.status_code = 529;
        assert_eq!(
            classify_log(&error, "model", "standard", Some(&meta), false).0,
            ObservedOutcome::Unknown
        );
        // A first-party API answers 429/529/400... before executing anything.
        error.profile_id = Some("claude.anthropic_api_key".into());
        error.failure_kind = Some("upstream_declared_rejection".into());
        assert_eq!(
            classify_log(&error, "model", "standard", Some(&meta), false).0,
            ObservedOutcome::Free
        );
        // A first-party server failure without output charges the input
        // estimate only, never the output ceiling.
        error.status_code = 503;
        error.failure_kind = Some("upstream_error_no_output".into());
        let (outcome, tokens, _) = classify_log(&error, "model", "standard", Some(&meta), false);
        assert_eq!(outcome, ObservedOutcome::NoOutput);
        assert!(tokens.is_none());
        // A relay cannot prove either: the outcome stays unknown.
        error.profile_id = Some("claude.openrouter".into());
        error.failure_kind = None;
        for status in [503, 529] {
            error.status_code = status;
            assert_eq!(
                classify_log(&error, "model", "standard", Some(&meta), false).0,
                ObservedOutcome::Unknown
            );
        }
        let mut cut = log_for(&scope, "i");
        cut.is_streaming = true;
        cut.stream_status = Some("client_cancelled".into());
        cut.input_tokens = Some(40);
        cut.value_streamed_text_bytes = Some(3_000);
        let (outcome, tokens, _) = classify_log(&cut, "model", "standard", Some(&meta), false);
        assert_eq!(outcome, ObservedOutcome::Interrupted);
        assert_eq!(
            tokens.map(|t| (t.fresh_input, t.output)),
            Some((40, 50)),
            "output estimate is capped by the request's output ceiling"
        );
        cut.input_tokens = None;
        cut.value_streamed_text_bytes = Some(30);
        let (_, tokens, _) = classify_log(&cut, "model", "standard", Some(&meta), false);
        assert_eq!(tokens.map(|t| (t.fresh_input, t.output)), Some((100, 10)));
        let mut retried = log_for(&scope, "r");
        retried.input_tokens = Some(1);
        retried.output_tokens = Some(1);
        retried.attempt_count = 2;
        retried.usage_state = crate::domain::usage::store::UsageState::Observed;
        assert_eq!(
            classify_log(&retried, "model", "standard", None, false).0,
            ObservedOutcome::Final
        );
        retried.attempt_count = 1;
        retried.actual_model = Some("other".into());
        assert_eq!(
            classify_log(&retried, "model", "standard", None, false).0,
            ObservedOutcome::Unknown
        );
        let mut pending = log_for(&scope, "p");
        pending.is_streaming = true;
        pending.stream_status = Some("pending".into());
        assert_eq!(
            classify_log(&pending, "model", "standard", Some(&meta), false).0,
            ObservedOutcome::InProgress
        );
        assert_eq!(
            classify_log(&pending, "model", "standard", Some(&meta), true).0,
            ObservedOutcome::Interrupted
        );
    }
    #[test]
    fn value_quota_sweeper_releases_orphans_and_settles_only_reported_dimensions() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        for request in ["orphan", "stream"] {
            admit_in_tx(
                &tx,
                &Admission {
                    attribution: None,
                    resource_plan: None,
                    enforce: true,
                    scope: &scope,
                    window: &window,
                    policy_epoch: "epoch",
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: request,
                    attempt_id: "1",
                    effective_model: "model",
                    effective_tier: "standard",
                    started_at_ms: 1,
                    estimate: RiskEstimate {
                        input_tokens: 10,
                        output_tokens: 10,
                    },
                    parallel_limit: 4,
                },
            )
            .unwrap();
        }
        let mut log = log_for(&scope, "stream");
        log.is_streaming = true;
        log.stream_status = Some("pending".into());
        log.input_tokens = Some(4);
        log.value_streamed_text_bytes = Some(9);
        super::super::upsert_usage_row(&tx, &log).unwrap();
        settle_usage_log(&tx, &log).unwrap();
        tx.commit().unwrap();
        // The sweeper entry point needs a committed authority directory;
        // exercise its per-attempt classification on the fixture connection.
        let tx = conn.transaction().unwrap();
        let mut from_log = 0;
        let mut unknown = 0;
        for request in ["orphan", "stream"] {
            let stored: Option<crate::domain::usage::store::UsageLog> = tx
                .query_row(
                    "SELECT payload_json FROM usage_records WHERE request_id=?1",
                    [request],
                    |r| r.get::<_, String>(0),
                )
                .optional()
                .unwrap()
                .and_then(|json| serde_json::from_str(&json).ok());
            match stored {
                Some(stored) => {
                    settle_log_in_tx(&tx, &stored, true).unwrap();
                    from_log += 1;
                }
                None => {
                    assert!(settle_outcome_in_tx(
                        &tx,
                        request,
                        "1",
                        AttemptOutcome::Unknown,
                        false
                    )
                    .unwrap());
                    unknown += 1;
                }
            }
        }
        assert_eq!((from_log, unknown), (1, 1));
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        // Only the four input tokens in the receipt are known.
        assert_eq!(view.used_picos, "4000000");
        assert_eq!(view.pending_risk_picos, "0");
        assert_eq!(view.metering_status, "conservative");
    }
    #[test]
    fn value_quota_settled_request_picos_sum_terminal_attempts_of_the_same_scope_only() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        let admission = |request_id, attempt_id| Admission {
            attribution: None,
            resource_plan: None,
            enforce: true,
            scope: &scope,
            window: &window,
            policy_epoch: "epoch",
            quota: &quota,
            pricing_revision: &revision,
            request_id,
            attempt_id,
            effective_model: "model",
            effective_tier: "standard",
            started_at_ms: 1,
            estimate: RiskEstimate {
                input_tokens: 10,
                output_tokens: 10,
            },
            parallel_limit: 4,
        };
        admit_in_tx(&tx, &admission("retried", "1")).unwrap();
        admit_in_tx(&tx, &admission("retried", "2")).unwrap();
        admit_in_tx(&tx, &admission("in-flight", "1")).unwrap();
        let request = |request_id| SettledRequest {
            request_id,
            share_id: "share",
            email: "USER@example.com",
            entitlement_id: None,
        };
        let read = |tx: &Transaction<'_>| {
            settled_request_picos_in(tx, &[request("retried"), request("in-flight")]).unwrap()
        };
        assert!(
            read(&tx).is_empty(),
            "pending attempts are not counted until settled"
        );
        for attempt in [1, 2] {
            let mut log = log_for(&scope, "retried");
            log.attempt_count = attempt;
            log.input_tokens = Some(10);
            log.output_tokens = Some(10);
            settle_log_in_tx(&tx, &log, false).unwrap();
            assert_eq!(
                read(&tx).get("retried"),
                Some(&(i128::from(attempt) * 20_000_000))
            );
        }
        assert!(
            settle_outcome_in_tx(&tx, "in-flight", "1", AttemptOutcome::NotSent, true).unwrap()
        );
        assert_eq!(
            read(&tx).get("in-flight"),
            Some(&0),
            "a free terminal attempt is a settled zero, not missing"
        );
        let foreign = SettledRequest {
            request_id: "retried",
            share_id: "another-share",
            email: "user@example.com",
            entitlement_id: None,
        };
        assert!(settled_request_picos_in(&tx, &[foreign]).is_err());
        let wrong_contract = SettledRequest {
            entitlement_id: Some("another-contract"),
            ..request("retried")
        };
        assert!(settled_request_picos_in(&tx, &[wrong_contract]).is_err());
    }
    #[test]
    fn value_quota_usage_log_settles_only_its_own_attempt() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        admit_in_tx(
            &tx,
            &Admission {
                attribution: None,
                resource_plan: None,
                enforce: true,
                scope: &scope,
                window: &window,
                policy_epoch: "epoch",
                quota: &quota,
                pricing_revision: &revision,
                request_id: "only-first",
                attempt_id: "1",
                effective_model: "model",
                effective_tier: "standard",
                started_at_ms: 1,
                estimate: RiskEstimate {
                    input_tokens: 10,
                    output_tokens: 10,
                },
                parallel_limit: 4,
            },
        )
        .unwrap();
        // A free (error) log of attempt 2 must not settle sent attempt 1.
        let mut log = log_for(&scope, "only-first");
        log.attempt_count = 2;
        log.status_code = 529;
        assert!(!settle_log_in_tx(&tx, &log, false).unwrap());
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(view.metering_status, "pending");
        assert_eq!(view.used_picos, "0");
        assert_eq!(view.pending_risk_picos, "20000000");
        tx.commit().unwrap();
    }
    #[test]
    fn value_quota_response_tier_and_unknown_proxy_errors_cannot_be_free_or_exact() {
        let (_, scope, _, _, _) = setup();
        let mut log = log_for(&scope, "tier-and-error");
        log.input_tokens = Some(10);
        log.output_tokens = Some(3);
        log.raw_input_tokens = Some(10);
        log.reported_service_tier = Some("priority".into());
        let (outcome, _, tier) = classify_log(&log, "model", "standard", None, false);
        assert_eq!(outcome, ObservedOutcome::FinalConservative);
        assert_eq!(tier, Some("priority"));
        log.reported_service_tier_conflict = Some(true);
        assert_eq!(
            classify_log(&log, "model", "standard", None, false).0,
            ObservedOutcome::Unknown
        );
        log.reported_service_tier_conflict = None;
        log.reported_service_tier = Some("unpriced-tier".into());
        assert_eq!(
            classify_log(&log, "model", "standard", None, false).0,
            ObservedOutcome::Unknown
        );
        log.status_code = 504;
        log.input_tokens = None;
        log.output_tokens = None;
        log.raw_input_tokens = None;
        log.reported_service_tier = None;
        log.failure_kind = Some("upstream_outcome_unknown".into());
        assert_eq!(
            classify_log(&log, "model", "standard", None, false).0,
            ObservedOutcome::Unknown
        );
        log.failure_kind = None;
        assert_eq!(
            classify_log(&log, "model", "standard", None, false).0,
            ObservedOutcome::Unknown
        );
        log.input_tokens = Some(10);
        let (outcome, tokens, _) = classify_log(&log, "model", "standard", None, false);
        assert_eq!(outcome, ObservedOutcome::Unknown);
        assert_eq!(tokens.unwrap().fresh_input, 10);
    }
    #[test]
    fn value_quota_reconcile_leaves_young_pending_attempts_reserved() {
        let (mut conn, scope, window, quota, revision) = setup();
        let tx = conn.transaction().unwrap();
        for (request, started) in [("stuck", 1), ("live", 50_000)] {
            admit_in_tx(
                &tx,
                &Admission {
                    attribution: None,
                    resource_plan: None,
                    enforce: true,
                    scope: &scope,
                    window: &window,
                    policy_epoch: "epoch",
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: request,
                    attempt_id: "1",
                    effective_model: "model",
                    effective_tier: "standard",
                    started_at_ms: started,
                    estimate: RiskEstimate {
                        input_tokens: 10,
                        output_tokens: 10,
                    },
                    parallel_limit: 4,
                },
            )
            .unwrap();
        }
        let edit = ValueUsageEdit {
            action: ValueUsageEditAction::Set,
            target_picos: Some("20000000".into()),
            expected_grant_revision: 1,
            window_id: window.id.clone(),
            expected_watermark: 0,
            operation_id: "reconcile-young".into(),
            reason: "reviewed".into(),
        };
        // Stale bound (max request timeout + margin) between the two starts.
        apply_adjustments_in_tx(
            &tx,
            &[Adjustment {
                scope: &scope,
                window: &window,
                grant_revision: 1,
                edit: &edit,
            }],
            "owner",
            60_000,
            10_000,
            &[],
        )
        .unwrap();
        let state = |request: &str| -> String {
            tx.query_row(
                "SELECT metering_status FROM value_quota_attempts WHERE request_id=?1",
                [request],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(state("stuck"), "conservative");
        assert_eq!(state("live"), "pending");
        let view = status_in_tx(&tx, &scope, &window).unwrap();
        assert_eq!(view.pending_risk_picos, "20000000");
        tx.commit().unwrap();
    }
    #[test]
    fn value_quota_sweeper_isolates_failing_rows_and_prefers_pending_over_legacy() {
        let (mut conn, scope, window, quota, revision) = setup();
        let next = Window {
            account: None,
            id: "day:1".into(),
            starts_at_ms: DAY_MS,
            ends_at_ms: Some(2 * DAY_MS),
            metered_from_ms: 0,
        };
        let tx = conn.transaction().unwrap();
        for (request, w, started) in [
            ("healthy", &window, 1),
            ("corrupt", &next, DAY_MS + 1),
            ("legacy", &window, 0),
        ] {
            admit_in_tx(
                &tx,
                &Admission {
                    attribution: None,
                    resource_plan: None,
                    enforce: true,
                    scope: &scope,
                    window: w,
                    policy_epoch: "epoch",
                    quota: &quota,
                    pricing_revision: &revision,
                    request_id: request,
                    attempt_id: "1",
                    effective_model: "model",
                    effective_tier: "standard",
                    started_at_ms: started,
                    estimate: RiskEstimate {
                        input_tokens: 10,
                        output_tokens: 10,
                    },
                    parallel_limit: 4,
                },
            )
            .unwrap();
        }
        // A legacy shadow row ('unavailable', no reservation).
        tx.execute(
            "UPDATE value_quota_attempts SET metering_status='unavailable' WHERE request_id='legacy'",
            [],
        )
        .unwrap();
        rebuild_checkpoints_in_tx(&tx, &scope.key().unwrap()).unwrap();
        tx.commit().unwrap();
        // Pending rows come first even though the legacy row is older.
        let candidates = sweep_candidates(&conn, 10 * DAY_MS, 2).unwrap();
        assert_eq!(
            candidates,
            vec![
                ("healthy".to_string(), "1".to_string()),
                ("corrupt".to_string(), "1".to_string())
            ]
        );
        // Corrupt only the second day's checkpoint.
        conn.execute(
            "UPDATE value_quota_checkpoints SET payload_sha256='bad' WHERE day_start_ms=?1",
            [DAY_MS],
        )
        .unwrap();
        let candidates = sweep_candidates(&conn, 10 * DAY_MS, 10).unwrap();
        assert_eq!(candidates.len(), 3);
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        let mut report = SweepReport::default();
        sweep_batch_in_tx(&tx, &candidates, &mut report).unwrap();
        tx.commit().unwrap();
        assert_eq!(report.outcome_unknown, 2);
        assert_eq!(report.blocked, 1);
        let state = |request: &str| -> String {
            conn.query_row(
                "SELECT metering_status FROM value_quota_attempts WHERE request_id=?1",
                [request],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(state("healthy"), "conservative");
        assert_eq!(state("legacy"), "conservative");
        assert_eq!(state("corrupt"), "pending");
        assert!(window_blocked(&conn, &scope.key().unwrap(), &next.id).unwrap());
        assert!(!window_blocked(&conn, &scope.key().unwrap(), &window.id).unwrap());
    }
}
