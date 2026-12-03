use super::{
    normalize_quota_scope, optional_reset_ms, strict_i64, strict_non_negative, strict_number,
    strict_percentage, strict_positive, CodingPlanQuotaWindow, CodingPlanQuotaWindowKind as Kind,
};
use crate::domain::accounts::store::{
    quota_percent_from_tiers, Account, AccountQuota, AccountQuotaTier,
};
use crate::domain::sharing::quota_cycle::{QuotaTimeBasis, QuotaWindowObservation};
use anyhow::{bail, Context};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type Key = (Kind, Option<String>);
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    Count,
    Ratio,
    Percent,
}

pub(crate) struct Reading {
    pub window: CodingPlanQuotaWindow,
    source: String,
    metric: Metric,
}

pub(crate) struct KimiUsage {
    pub windows: BTreeMap<Key, Reading>,
    resets: BTreeMap<Key, BTreeSet<i64>>,
    invalid_resets: BTreeSet<Key>,
    warnings: Vec<String>,
    observed_at_ms: i64,
}

impl KimiUsage {
    pub fn parse(body: &Value, observed_at_ms: i64) -> Self {
        let mut parsed = Self {
            windows: BTreeMap::new(),
            resets: BTreeMap::new(),
            invalid_resets: BTreeSet::new(),
            warnings: Vec::new(),
            observed_at_ms,
        };
        if let Some(v) = body.get("usage") {
            parsed.read("usage", (Kind::Weekly, scope(v)), Metric::Count, v);
        }
        if let Some(limits) = body.get("limits").and_then(Value::as_array) {
            for (index, limit) in limits.iter().enumerate() {
                let detail = limit.get("detail").unwrap_or(limit);
                let mut key = duration_key(limit.get("window"), index);
                if let Some(scope) = scope(limit)
                    .or_else(|| scope(detail))
                    .or_else(|| limit.get("window").and_then(scope))
                {
                    key.1 = Some(match key.1 {
                        Some(duration) => format!("{duration} / {scope}"),
                        None => scope,
                    });
                }
                parsed.read(&format!("limits[{index}]"), key, Metric::Count, detail);
            }
        }
        for (field, alias, kind, scope_name) in [
            ("limit_5h", "limit5h", Kind::FiveHour, None),
            ("limit_7d", "limit7d", Kind::Weekly, None),
            (
                "limit_month_total",
                "limitMonthTotal",
                Kind::Monthly,
                Some("total"),
            ),
            (
                "limit_month_code",
                "limitMonthCode",
                Kind::Monthly,
                Some("code"),
            ),
        ] {
            for name in [field, alias] {
                if let Some(v) = body.get("usages").and_then(|usages| usages.get(name)) {
                    let key = (kind, scope_name.map(str::to_owned).or_else(|| scope(v)));
                    parsed.read(&format!("usages.{name}"), key, Metric::Ratio, v);
                }
            }
        }
        if let Some(object) = body.as_object() {
            for (field, v) in object {
                let key = match field.as_str() {
                    "five_hour" => (Kind::FiveHour, scope(v)),
                    "seven_day" => (Kind::Weekly, scope(v)),
                    _ => match field
                        .strip_prefix("seven_day_")
                        .and_then(|s| normalize_quota_scope(s).ok())
                    {
                        Some(s) => (Kind::Weekly, Some(s)),
                        None => continue,
                    },
                };
                parsed.read(field, key, Metric::Percent, v);
            }
        }

        for (key, reading) in &mut parsed.windows {
            reading.window.resets_at_ms = parsed
                .resets
                .get(key)
                .filter(|ends| ends.len() == 1 && !parsed.invalid_resets.contains(key))
                .and_then(|ends| ends.first().copied());
        }
        parsed
    }

    fn read(&mut self, source: &str, key: Key, metric: Metric, value: &Value) {
        for field in [
            "reset_time",
            "resetTime",
            "ResetTime",
            "resets_at",
            "reset_at",
            "resetAt",
        ] {
            match optional_reset_ms(value.get(field), self.observed_at_ms) {
                Ok(Some(end)) => {
                    let ends = self.resets.entry(key.clone()).or_default();
                    if ends.insert(end) && ends.len() > 1 {
                        self.warn(source, "conflicting reset times");
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    self.invalid_resets.insert(key);
                    self.warn(source, "invalid reset time");
                    return;
                }
            }
        }
        let Ok((percent, used, limit)) = read_metric(metric, value) else {
            self.warn(source, "missing or invalid consumption");
            return;
        };
        let window = CodingPlanQuotaWindow {
            kind: key.0,
            scope: key.1.clone(),
            utilization: percent,
            resets_at_ms: None,
            used,
            limit,
            unit: Some(
                if metric == Metric::Count {
                    "requests"
                } else {
                    "percent"
                }
                .into(),
            ),
        };
        if let Some(prior) = self.windows.get_mut(&key) {
            // Some older plans return a placeholder zero ratio alongside authoritative counts.
            // Keep the counts. A ratio consistent with their rounding can supply extra precision.
            let earlier = prior.window.utilization;
            if metric == Metric::Ratio
                && prior.metric == Metric::Count
                && prior
                    .window
                    .limit
                    .is_some_and(|n| (earlier - percent).abs() <= 50.0 / n)
            {
                prior.window.utilization = percent;
            } else if metric == Metric::Count && prior.metric == Metric::Count && percent > earlier
            {
                // Historical detail-only buckets used the most constrained window.
                *prior = Reading {
                    window,
                    source: source.into(),
                    metric,
                };
            } else if (percent - earlier).abs() > 1e-9 {
                let earlier_source = prior.source.clone();
                self.warn(
                    source,
                    &format!("consumption differs from {earlier_source}"),
                );
            }
        } else {
            self.windows.insert(
                key,
                Reading {
                    window,
                    source: source.into(),
                    metric,
                },
            );
        }
    }

    fn warn(&mut self, source: &str, detail: &str) {
        if self.warnings.len() < 12 {
            self.warnings.push(format!("{source}: {detail}"));
        }
    }

    pub fn warning(&self) -> Option<String> {
        (!self.warnings.is_empty()).then(|| self.warnings.join(", "))
    }

    pub fn weekly_observation(&self) -> Option<QuotaWindowObservation> {
        let key = (Kind::Weekly, None);
        let ends = self.resets.get(&key)?;
        if ends.len() != 1 || self.invalid_resets.contains(&key) {
            return None;
        }
        let observation = QuotaWindowObservation {
            bucket_id: "shared_weekly".into(),
            starts_at_ms: None,
            ends_at_ms: *ends.first()?,
            duration_ms: Some(WEEK_MS),
            observed_at_ms: self.observed_at_ms,
            basis: QuotaTimeBasis::DerivedFromWindow,
        };
        observation.start().ok()?;
        Some(observation)
    }

    pub(crate) fn apply_to_account(self, quota: &mut AccountQuota) {
        let status = if self.windows.is_empty() {
            "unavailable"
        } else if self.warnings.is_empty() {
            "valid_numeric"
        } else {
            "partial"
        };
        if let Some(extra) = quota.extra_usage.as_mut() {
            extra["quotaStatus"] = json!(status);
            extra["warnings"] = json!(self.warnings);
        }
        quota.tiers = self.into_account_tiers();
    }

    pub fn into_account_tiers(self) -> Vec<AccountQuotaTier> {
        self.windows
            .into_values()
            .map(|reading| {
                let w = reading.window;
                let (id, label) = match w.kind {
                    Kind::FiveHour => ("five_hour", "Session (5h)"),
                    Kind::Daily => ("daily", "Daily (24h)"),
                    Kind::Weekly if w.scope.is_none() && reading.source == "usage" => {
                        ("weekly", "Weekly (7d)")
                    }
                    Kind::Weekly => ("seven_day", "Weekly (7d)"),
                    Kind::Monthly => ("monthly", "Monthly"),
                    Kind::Other => ("rate_limit", "Rate limit"),
                };
                let (name, label) = match &w.scope {
                    Some(scope) => (format!("{id}_{scope}"), format!("{label} ({scope})")),
                    None => (id.into(), label.into()),
                };
                AccountQuotaTier {
                    name,
                    label: Some(label),
                    scope: w.scope,
                    utilization: Some(w.utilization / 100.0),
                    used: w.used,
                    limit: w.limit,
                    unit: w.unit,
                    resets_at: w.resets_at_ms,
                    source: Some(reading.source),
                    ..Default::default()
                }
            })
            .collect()
    }
}

/// A pre-window-parser OAuth snapshot retains the receipt and its observation time.
pub(crate) fn repair_legacy_snapshot(account: &mut Account) {
    let Some(quota) = account.quota.as_mut().filter(|q| q.success) else {
        return;
    };
    let Some(extra) = &quota.extra_usage else {
        return;
    };
    let Some(at) = extra["queriedAt"].as_i64() else {
        return;
    };
    if account.quota_refreshed_at != Some(at)
        || extra["source"] != "coding_v1_usages"
        || extra.get("quotaStatus").is_some()
    {
        return;
    }
    let Some(raw) = extra.get("raw").filter(|v| v.is_object()) else {
        return;
    };
    let parsed = KimiUsage::parse(raw, at);
    if parsed.windows.is_empty() {
        return;
    }
    let previous_percent = quota_percent_from_tiers(&quota.tiers);
    parsed.apply_to_account(quota);
    if previous_percent == account.quota_percent {
        account.quota_percent = quota_percent_from_tiers(&quota.tiers);
    }
}

fn scope(value: &Value) -> Option<String> {
    ["scope", "model", "modelId", "model_id"]
        .iter()
        .filter_map(|key| value.get(*key))
        .find(|v| !v.is_null() && v.as_str() != Some(""))
        .map(|v| {
            v.as_str()
                .and_then(|s| normalize_quota_scope(s).ok())
                .unwrap_or_else(|| "scoped".into())
        })
}

fn duration_key(window: Option<&Value>, index: usize) -> Key {
    let Some(window) = window else {
        return (Kind::FiveHour, None);
    };
    let duration = window
        .get("duration")
        .and_then(|v| strict_i64(v).ok())
        .filter(|n| *n > 0);
    let unit = window
        .get("timeUnit")
        .or_else(|| window.get("time_unit"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let lower = unit.trim().to_ascii_lowercase();
    let unit = lower
        .strip_prefix("time_unit_")
        .unwrap_or(&lower)
        .trim_end_matches('s');
    if (duration, unit) == (Some(1), "month") {
        return (Kind::Monthly, None);
    }
    let seconds = match unit {
        "second" => Some(1),
        "minute" => Some(60),
        "hour" => Some(3600),
        "day" => Some(86400),
        "week" => Some(604800),
        _ => None,
    }
    .and_then(|factor| duration?.checked_mul(factor));
    match seconds {
        Some(18_000) => (Kind::FiveHour, None),
        Some(86_400) => (Kind::Daily, None),
        Some(604_800) => (Kind::Weekly, None),
        _ => {
            let label = match duration {
                Some(n) if !unit.is_empty() && unit.len() <= 32 => format!("{n} {unit}"),
                _ => window
                    .get("name")
                    .and_then(Value::as_str)
                    .and_then(|v| normalize_quota_scope(v).ok())
                    .unwrap_or_else(|| format!("window {}", index + 1)),
            };
            (Kind::Other, Some(label))
        }
    }
}

fn read_metric(metric: Metric, value: &Value) -> anyhow::Result<(f64, Option<f64>, Option<f64>)> {
    match metric {
        Metric::Count => {
            let amount = |lower: &str, upper: &str| value.get(lower).or_else(|| value.get(upper));
            let limit = strict_positive(amount("limit", "Limit").context("missing limit")?)?;
            let used = amount("used", "Used")
                .map(strict_non_negative)
                .transpose()?;
            let left = amount("remaining", "Remaining")
                .map(strict_non_negative)
                .transpose()?;
            let used = used
                .or_else(|| left.map(|n| limit - n))
                .context("missing consumption")?;
            if !(0.0..=limit).contains(&used)
                || left.is_some_and(|n| n > limit || (used + n - limit).abs() > limit * 1e-12)
            {
                bail!("inconsistent counts");
            }
            Ok((used / limit * 100.0, Some(used), Some(limit)))
        }
        Metric::Ratio => {
            let ratio = strict_number(
                value
                    .get("used_ratio")
                    .or_else(|| value.get("usedRatio"))
                    .context("missing ratio")?,
            )?;
            if !(0.0..=1.0).contains(&ratio) {
                bail!("invalid ratio");
            }
            Ok((ratio * 100.0, None, None))
        }
        Metric::Percent => {
            let percent =
                strict_percentage(value.get("utilization").context("missing utilization")?)?;
            Ok((percent, None, None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::providers::coding_plan::parse_kimi_quota;
    use crate::domain::sharing::quota_cycle_source::kimi_observation;
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn kimi_ratio_counts_and_duration_are_identical_on_both_credentials() {
        let end = NOW + 50_000;
        let body = json!({
            "usage":{"limit":"100","used":"12"},
            "limits":[
                {"window":{"duration":"300","timeUnit":"TIME_UNIT_MINUTE"},"detail":{"limit":100,"remaining":60}},
                {"window":{"duration":1,"timeUnit":"TIME_UNIT_DAY"},"detail":{"limit":100,"used":99}},
                {"window":{"duration":48,"timeUnit":"HOUR"},"detail":{"limit":50,"used":0}}
            ],
            "usages":{"limit5h":{"usedRatio":0.4012}, "limit_7d":{"used_ratio":0.12,"reset_time":end},
                      "limit_month_total":{"used_ratio":0.9},"limit_month_code":{"used_ratio":0.1}}
        });
        let key = parse_kimi_quota(&body, NOW).unwrap();
        let account = KimiUsage::parse(&body, NOW).into_account_tiers();
        assert_eq!(key.windows.len(), 6);
        assert_eq!(account.len(), key.windows.len());
        for (w, a) in key.windows.iter().zip(account) {
            assert_eq!(
                (w.used, w.limit, w.resets_at_ms),
                (a.used, a.limit, a.resets_at)
            );
            assert_eq!(a.utilization, Some(w.utilization / 100.0));
        }
        assert_eq!(key.windows[0].kind, Kind::FiveHour);
        assert!((key.windows[0].utilization - 40.12).abs() < 1e-9);
        assert_eq!(key.windows[0].used, Some(40.0));
        assert_eq!(
            (key.windows[1].kind, key.windows[1].utilization),
            (Kind::Daily, 99.0)
        );
        assert_eq!(key.windows[2].resets_at_ms, Some(end));
        assert_eq!(
            (key.windows[5].kind, key.windows[5].scope.as_deref()),
            (Kind::Other, Some("48 hour"))
        );
        assert_eq!(key.account_reset_window, kimi_observation(&body, NOW));
        assert_eq!(key.account_reset_window.unwrap().ends_at_ms, end);
    }

    #[test]
    fn kimi_week_requires_a_unique_current_unscoped_boundary() {
        let end = NOW + 1000;
        let nested = json!({"usages":{"limit_7d":{"used_ratio":0.75,"reset_time":end}}});
        assert_eq!(kimi_observation(&nested, NOW).unwrap().ends_at_ms, end);
        let mut conflicting = nested.clone();
        conflicting["usage"] = json!({"limit":"100","used":"12","resetTime":end+100_000});
        let view = parse_kimi_quota(&conflicting, NOW).unwrap();
        assert_eq!(view.windows[0].resets_at_ms, None);
        assert!(view.reason.unwrap().contains("usages.limit_7d"));
        assert!(view.account_reset_window.is_none());
        for body in [
            json!({"usages":{"limit_month_total":{"used_ratio":0.75,"reset_time":end}}}),
            json!({"seven_day_model":{"utilization":25,"resets_at":end}}),
            json!({"limits":[{"window":{"duration":7,"timeUnit":"DAY","model":"m"},"detail":{"limit":1,"used":0,"resetTime":end}}]}),
            json!({"usages":{"limit_7d":{"used_ratio":0.2,"reset_time":NOW}}}),
            json!({"usages":{"limit_7d":{"used_ratio":0.2,"reset_time":NOW+WEEK_MS+1}}}),
            conflicting,
        ] {
            assert!(kimi_observation(&body, NOW).is_none(), "{body}");
        }
    }
}
