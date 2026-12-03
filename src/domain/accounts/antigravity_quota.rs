use std::collections::{BTreeMap, BTreeSet};

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{json, Value};

use super::capability_evidence::{
    observation_key, AccountCapabilityObservationDraft, AccountCapabilityObservationState,
    ANTIGRAVITY_CODE_PLAN_CAPABILITY, CLAUDE_QUOTA_FAMILY_DIMENSION, GEMINI_QUOTA_FAMILY_DIMENSION,
    MODEL_CAPACITY_DIMENSION,
};
use super::claude_quota::AccountQuotaTierHint;
use super::store::{quota_percent_from_tiers, Account, AccountQuota, AccountQuotaTier};

const SOURCE: &str = "retrieve_user_quota";

/// The IDE retrieveUserQuota endpoint reports capacity only with an explicit numeric fraction.
#[derive(Debug, Deserialize)]
pub(crate) struct IdeQuotaResponse {
    buckets: Option<Vec<Bucket>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    model_id: Option<String>,
    remaining_fraction: Option<Value>,
    reset_time: Option<String>,
}

impl Bucket {
    fn remaining(&self) -> Option<f64> {
        self.remaining_fraction
            .as_ref()?
            .as_f64()
            .filter(|value| (0.0..=1.0).contains(value))
    }
}

fn model_group(model: &str) -> &str {
    let name = model.strip_prefix("models/").unwrap_or(model);
    if name.starts_with("gemini") {
        if name.contains("flash-lite") {
            return "gemini_flash_lite";
        }
        if name.contains("flash") {
            return "gemini_flash";
        }
        if name.contains("pro") {
            return "gemini_pro";
        }
    }
    model
}

impl IdeQuotaResponse {
    fn named_buckets(&self) -> impl Iterator<Item = (&str, &Bucket)> {
        self.buckets.iter().flatten().filter_map(|bucket| {
            let model = bucket.model_id.as_deref()?.trim();
            (!model.is_empty()).then_some((model, bucket))
        })
    }

    pub fn has_models(&self) -> bool {
        self.named_buckets().next().is_some()
    }

    fn capacity(&self) -> (AccountCapabilityObservationState, Option<&'static str>) {
        let mut exhausted = false;
        let mut unknown = false;
        for (_, bucket) in self.named_buckets() {
            match bucket.remaining() {
                Some(value) if value > 0.0 => {
                    return (AccountCapabilityObservationState::Supported, None)
                }
                Some(_) => exhausted = true,
                None => unknown = true,
            }
        }
        if exhausted && !unknown {
            (
                AccountCapabilityObservationState::Unsupported,
                Some("all_explicit_model_buckets_exhausted"),
            )
        } else {
            (
                AccountCapabilityObservationState::Unknown,
                Some("quota_has_no_explicit_capacity"),
            )
        }
    }

    pub fn observations(&self, at: i64, expires: i64) -> Vec<AccountCapabilityObservationDraft> {
        let family = |dimension, prefix: &str| {
            let found = self.named_buckets().any(|(model, _)| {
                model
                    .trim_start_matches("models/")
                    .to_ascii_lowercase()
                    .starts_with(prefix)
            });
            AccountCapabilityObservationDraft::antigravity_feature(
                dimension,
                if found {
                    AccountCapabilityObservationState::Supported
                } else {
                    AccountCapabilityObservationState::Unknown
                },
                SOURCE,
                (!found).then_some("quota_has_no_explicit_family_bucket"),
                at,
                Some(expires),
            )
        };
        let (state, reason) = self.capacity();
        vec![
            family(GEMINI_QUOTA_FAMILY_DIMENSION, "gemini"),
            family(CLAUDE_QUOTA_FAMILY_DIMENSION, "claude"),
            AccountCapabilityObservationDraft::antigravity_feature(
                MODEL_CAPACITY_DIMENSION,
                state,
                SOURCE,
                reason,
                at,
                Some(expires),
            ),
        ]
    }

    pub fn apply(&self, quota: &mut AccountQuota) {
        let mut measured = BTreeMap::new();
        let mut unknown = BTreeSet::new();
        for (model, bucket) in self.named_buckets() {
            let Some(remaining) = bucket.remaining() else {
                unknown.insert(model);
                continue;
            };
            let entry = measured
                .entry(model_group(model))
                .or_insert((remaining, bucket));
            if remaining < entry.0 {
                *entry = (remaining, bucket);
            }
        }
        let named = self.named_buckets().count();
        let partial = measured.is_empty()
            || !unknown.is_empty()
            || self
                .buckets
                .as_ref()
                .is_some_and(|items| named < items.len());
        let mut tiers: Vec<_> = measured
            .into_iter()
            .map(|(name, (remaining, bucket))| AccountQuotaTier {
                name: name.to_owned(),
                utilization: Some(1.0 - remaining),
                unit: Some("percent".into()),
                resets_at: bucket
                    .reset_time
                    .as_deref()
                    .and_then(|time| DateTime::parse_from_rfc3339(time.trim()).ok())
                    .map(|time| time.timestamp_millis()),
                source: Some(SOURCE.into()),
                ..Default::default()
            })
            .collect();
        tiers.sort_by_key(|tier| match tier.name.as_str() {
            "gemini_pro" => 0,
            "gemini_flash" => 1,
            "gemini_flash_lite" => 2,
            _ => 3,
        });
        tiers.extend(unknown.into_iter().map(|model| AccountQuotaTier {
            name: model.into(),
            scope: Some("model".into()),
            source: Some(SOURCE.into()),
            ..Default::default()
        }));
        quota.tiers = tiers;
        if let Some(extra) = quota.extra_usage.as_mut() {
            extra["quotaStatus"] = json!(if partial { "partial" } else { "valid_numeric" });
        }
    }
}

/// Web and Share numeric tiers require a number. Carry unmeasured models in their hint lists.
pub(super) fn project_hints(quota: &mut AccountQuota) -> Vec<AccountQuotaTierHint> {
    let mut hints = Vec::new();
    quota.tiers.retain(|tier| {
        if tier.utilization.is_some() || tier.source.as_deref() != Some(SOURCE) {
            return true;
        }
        hints.push(AccountQuotaTierHint {
            name: tier.name.clone(),
            label: tier.name.clone(),
            scope: "model".into(),
            capacity_pool: tier.name.clone(),
            model_family: None,
            relative_weekly_capacity: None,
            source: SOURCE.into(),
            reason: "missing_or_invalid_remaining_fraction".into(),
        });
        false
    });
    hints
}

pub(super) fn repair_legacy_snapshot(account: &mut Account) {
    let Some(quota) = account.quota.as_mut().filter(|quota| quota.success) else {
        return;
    };
    let Some(extra) = &quota.extra_usage else {
        return;
    };
    let Some(at) = extra.get("queriedAt").and_then(Value::as_i64) else {
        return;
    };
    if extra.get("quotaStatus").is_some() || account.quota_refreshed_at != Some(at) {
        return;
    }
    let Some(raw) = extra.get("retrieveUserQuota").filter(|v| v.is_object()) else {
        return;
    };
    let Ok(response) = IdeQuotaResponse::deserialize(raw) else {
        return;
    };
    let old_percent = quota_percent_from_tiers(&quota.tiers);
    response.apply(quota);
    if account.quota_percent == old_percent {
        account.quota_percent = quota_percent_from_tiers(&quota.tiers);
    }
    let key = observation_key(ANTIGRAVITY_CODE_PLAN_CAPABILITY, MODEL_CAPACITY_DIMENSION);
    if let Some(observation) = account.capability_observations.get_mut(&key).filter(|o| {
        o.source == SOURCE
            && o.observed_at_ms == at
            && o.auth_identity_generation == account.auth_identity_generation
    }) {
        let (state, reason) = response.capacity();
        observation.state = state;
        observation.reason = reason.map(str::to_owned);
    }
}
