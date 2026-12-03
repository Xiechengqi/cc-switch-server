use chrono::DateTime;
use serde_json::{json, Value};

use super::super::store::{quota_percent_from_tiers, Account, AccountQuota, AccountQuotaTier};

pub(crate) struct PremiumReceipt {
    pub tier: AccountQuotaTier,
    state: &'static str,
    shape: &'static str,
    plan: Option<&'static str>,
}

impl PremiumReceipt {
    pub(crate) fn parse(snapshot: &Value, now_ms: i64) -> Option<Self> {
        let plan = super::usage_tier(snapshot);
        let premium = [
            "/quota_snapshots/premium_interactions",
            "/quota_snapshots/premiumInteractions",
            "/quotaSnapshots/premiumInteractions",
            "/quotaSnapshots/premium_interactions",
            "/premium_interactions",
            "/premiumInteractions",
        ]
        .into_iter()
        .find_map(|path| snapshot.pointer(path).filter(|v| v.is_object()));
        let paid_reset = copilot_reset_date(
            snapshot,
            &[
                "quota_reset_date_utc",
                "quotaResetDateUtc",
                "quota_reset_date",
                "quotaResetDate",
                "resetAt",
            ],
        );
        let paid_tier = premium.and_then(|row| copilot_premium_tier(row, plan, paid_reset));
        let ((mut tier, premium_state), shape) = if let Some(tier) = paid_tier {
            (tier, "quota_snapshots")
        } else {
            let limit = number_at(
                snapshot,
                &[
                    "/monthly_quotas/premium_interactions",
                    "/monthlyQuotas/premiumInteractions",
                ],
            )
            .filter(|v| *v >= 0.0)?;
            let remaining = number_at(
                snapshot,
                &[
                    "/limited_user_quotas/premium_interactions",
                    "/limitedUserQuotas/premiumInteractions",
                ],
            )
            .filter(|v| *v >= 0.0);
            let reset = copilot_reset_date(
                snapshot,
                &[
                    "limited_user_reset_date",
                    "limitedUserResetDate",
                    "monthly_reset_date",
                    "monthlyResetDate",
                ],
            )
            .or(paid_reset);
            (
                copilot_finite_tier(Some(limit), remaining, None, None, reset),
                "monthly_quotas",
            )
        };
        // A past valid bucket date describes an expired window. Do not substitute a different month's end.
        tier.resets_at = tier.resets_at.filter(|end| *end > now_ms);
        Some(Self {
            tier,
            state: premium_state,
            shape,
            plan,
        })
    }

    fn apply(self, quota: &mut AccountQuota) {
        let extra = quota.extra_usage.get_or_insert_with(|| json!({}));
        extra["source"] = json!("copilot_internal_user");
        extra["shape"] = json!(self.shape);
        extra["resetAt"] = json!(self
            .tier
            .resets_at
            .and_then(DateTime::from_timestamp_millis)
            .map(|d| d.to_rfc3339()));
        extra["quotaStatus"] = json!(if self.tier.utilization.is_some() {
            "valid_numeric"
        } else {
            "valid_non_numeric"
        });
        extra["premiumState"] = json!(self.state);
        quota.credential_message = Some(super::plan_label(self.plan).to_owned());
        quota.tiers = vec![self.tier];
    }

    pub(crate) fn into_quota(self, snapshot: &Value, at: i64) -> AccountQuota {
        let mut quota = AccountQuota {
            success: true,
            extra_usage: Some(json!({"raw":snapshot,"queriedAt":at})),
            ..Default::default()
        };
        self.apply(&mut quota);
        quota
    }
}

/// Restore presentation from the original receipt without renewing its lifetime or changing its owner.
pub(crate) fn repair_legacy_snapshot(account: &mut Account) {
    let Some(quota) = account.quota.as_ref().filter(|q| q.success) else {
        return;
    };
    let Some(extra) = &quota.extra_usage else {
        return;
    };
    let Some(at) = extra["queriedAt"].as_i64() else {
        return;
    };
    if account.quota_refreshed_at != Some(at)
        || extra["source"] != "copilot_internal_user"
        || extra.get("premiumState").is_some()
    {
        return;
    }
    let domain = super::super::capability_evidence::copilot_github_domain(account);
    let Some(raw) = super::current_usage_snapshot(account, domain, at) else {
        return;
    };
    if Some(raw) != extra.get("raw")
        || account
            .raw
            .as_ref()
            .and_then(|v| v["quotaRefreshedAtMs"].as_i64())
            != Some(at)
    {
        return;
    }
    let Some(receipt) = PremiumReceipt::parse(raw, at) else {
        return;
    };
    let old_percent = quota_percent_from_tiers(&quota.tiers);
    let replace_label = account.subscription_level == quota.credential_message;
    let quota = account.quota.as_mut().unwrap();
    receipt.apply(quota);
    if replace_label {
        account
            .subscription_level
            .clone_from(&quota.credential_message);
    }
    if account.quota_percent == old_percent {
        account.quota_percent = quota_percent_from_tiers(&quota.tiers);
    }
}

fn number_at(value: &Value, paths: &[&str]) -> Option<f64> {
    paths.iter().find_map(|path| {
        let field = value.pointer(path)?;
        field
            .as_f64()
            .or_else(|| field.as_str()?.trim().parse().ok())
            .filter(|v| v.is_finite())
    })
}

fn copilot_reset_date(row: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| {
        let value = row.get(*key)?;
        if let Some(at) = value.as_str().map(str::trim).and_then(|text| {
            DateTime::parse_from_rfc3339(text)
                .ok()
                .map(|date| date.timestamp_millis())
                .or_else(|| {
                    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
                        .ok()?
                        .and_hms_opt(0, 0, 0)
                        .map(|date| date.and_utc().timestamp_millis())
                })
        }) {
            return Some(at);
        }
        let epoch = value
            .as_i64()
            .or_else(|| value.as_str()?.trim().parse::<i64>().ok())?;
        if epoch <= 0 {
            return None;
        }
        let ms = if epoch < 100_000_000_000 {
            epoch.checked_mul(1000)?
        } else {
            epoch
        };
        DateTime::from_timestamp_millis(ms).map(|date| date.timestamp_millis())
    })
}

fn copilot_premium_tier(
    row: &Value,
    plan: Option<&str>,
    top_reset: Option<i64>,
) -> Option<(AccountQuotaTier, &'static str)> {
    let reset = copilot_reset_date(row, &["quota_reset_at", "quotaResetAt"]).or(top_reset);
    if row.get("unlimited").and_then(Value::as_bool) == Some(true) {
        let organization = matches!(plan, Some("enterprise" | "business"));
        let has_quota = row
            .get("has_quota")
            .or_else(|| row.get("hasQuota"))
            .and_then(Value::as_bool);
        let (label, utilization, state) = match (organization, has_quota) {
            (true, Some(false)) => (
                "Organization pool exhausted",
                Some(1.0),
                "organization_exhausted",
            ),
            (true, Some(true)) => (
                "Organization pool available",
                None,
                "organization_available",
            ),
            _ => ("Unlimited", None, "unlimited"),
        };
        return Some((
            AccountQuotaTier {
                name: "premium".into(),
                label: Some(label.into()),
                utilization,
                resets_at: reset,
                unit: Some("premium_interactions".into()),
                scope: (organization && has_quota.is_some()).then(|| "organization".into()),
                ..Default::default()
            },
            state,
        ));
    }
    let number = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| number_at(row, &[*key]).filter(|v| *v >= 0.0))
    };
    let limit = number(&["/entitlement", "/total"]);
    let remaining = number(&["/quota_remaining", "/quotaRemaining", "/remaining"]);
    let used = number(&["/used"]);
    let percent_remaining =
        number(&["/percent_remaining", "/percentRemaining"]).filter(|p| *p <= 100.0);
    if limit.is_none() && remaining.is_none() && used.is_none() && percent_remaining.is_none() {
        return None;
    }
    Some(copilot_finite_tier(
        limit,
        remaining,
        used,
        percent_remaining,
        reset,
    ))
}

fn copilot_finite_tier(
    limit: Option<f64>,
    remaining: Option<f64>,
    used: Option<f64>,
    percent_remaining: Option<f64>,
    resets_at: Option<i64>,
) -> (AccountQuotaTier, &'static str) {
    let used = limit
        .zip(remaining)
        .map(|(limit, left)| (limit - left).max(0.0))
        .or_else(|| used.map(|value| limit.map_or(value, |limit| value.min(limit))));
    let utilization = match limit {
        Some(0.0) => None,
        _ => used
            .zip(limit)
            .map(|(used, limit)| used / limit)
            .or_else(|| percent_remaining.map(|left| (100.0 - left) / 100.0)),
    };
    let (label, state) = if limit == Some(0.0) {
        (Some("No premium allowance"), "no_allowance")
    } else if utilization.is_none() {
        (Some("Premium usage unknown"), "usage_unknown")
    } else {
        (None, "finite")
    };
    (
        AccountQuotaTier {
            name: "premium".into(),
            label: label.map(str::to_owned),
            utilization,
            used,
            limit,
            resets_at,
            unit: Some("premium_interactions".into()),
            ..Default::default()
        },
        state,
    )
}
