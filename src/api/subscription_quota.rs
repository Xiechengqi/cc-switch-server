use chrono::{TimeZone, Utc};
use serde_json::{json, Value};

use super::types::{
    account_quota_public_view, account_subscription_level_public_view,
    redact_account_public_diagnostic, AccountQuotaResponse,
};
use crate::domain::accounts::claude_quota::{
    project_account_quota_presentation, AccountQuotaTierHint,
};
use crate::domain::accounts::store::{Account, AccountQuota, AccountQuotaTier};
use crate::domain::accounts::subscription_expiry::{
    resolved_subscription_expiry, SubscriptionExpirySource,
};
use crate::domain::providers::cursor_account::{
    CursorAccountErrorKind, CursorAccountSectionState, CursorAccountSnapshot,
    CursorAccountSnapshotStatus,
};
use crate::domain::providers::model::ProviderType;

/// Convert stored account quota (0–1 utilization fractions) into the legacy
/// `SubscriptionQuota` shape expected by Provider card footers (0–100).
#[allow(dead_code)]
pub(in crate::api) fn subscription_quota_from_account(account: &Account, tool: &str) -> Value {
    let credential_status = account_credential_status(account);
    if account.quota.is_none()
        && resolved_subscription_expiry(account)
            .expires_at_ms
            .is_none()
    {
        return subscription_quota_not_found(tool);
    }
    subscription_quota_from_parts(account, tool, credential_status, account.quota.as_ref())
}

pub(in crate::api) fn subscription_quota_from_response(
    account: &Account,
    response: &AccountQuotaResponse,
    tool: &str,
) -> Value {
    let credential_status = account_credential_status(account);
    let quota = response.quota.as_ref().or(account.quota.as_ref());
    if quota.is_none()
        && resolved_subscription_expiry(account)
            .expires_at_ms
            .is_none()
    {
        return subscription_quota_not_found(tool);
    }
    subscription_quota_from_parts(account, tool, credential_status, quota)
}

pub(in crate::api) fn cached_oauth_quota_from_response(
    auth_provider: &str,
    account: &Account,
    response: &AccountQuotaResponse,
    provider_id: Option<&str>,
    app_type: Option<&str>,
    source: &str,
) -> Value {
    let tool = auth_provider;
    let quota = subscription_quota_from_response(account, response, tool);
    json!({
        "authProvider": auth_provider,
        "accountId": account.id,
        "authIdentityGeneration": account.auth_identity_generation,
        "providerId": provider_id,
        "providerName": Value::Null,
        "appType": app_type,
        "quota": quota,
        "refreshedAt": account
            .quota_refreshed_at
            .filter(|value| *value > 0),
        "nextRefreshAt": response.next_refresh_at,
        "source": source,
    })
}

pub(in crate::api) fn cached_cursor_account_quota(
    snapshot: &CursorAccountSnapshot,
    auth_provider: &str,
    provider_id: &str,
    app_type: &str,
) -> Value {
    let account = snapshot.account.data.as_ref();
    let quota = snapshot.quota.data.as_ref();
    let credential_status = match snapshot.account.state {
        CursorAccountSectionState::Available | CursorAccountSectionState::Stale => "valid",
        CursorAccountSectionState::Unavailable => "not_found",
        CursorAccountSectionState::Error
            if snapshot.account.error_kind == Some(CursorAccountErrorKind::Authentication) =>
        {
            "expired"
        }
        CursorAccountSectionState::Error => "parse_error",
    };
    let credential_message = account
        .and_then(|account| account.subscription_level.clone())
        .or_else(|| quota.and_then(|quota| quota.credential_message.clone()));
    let queried_at = snapshot
        .quota
        .observed_at_ms
        .or(snapshot.account.observed_at_ms)
        .filter(|value| *value > 0);
    let stale = snapshot.status == CursorAccountSnapshotStatus::Stale;
    let partial = matches!(
        snapshot.status,
        CursorAccountSnapshotStatus::Partial | CursorAccountSnapshotStatus::Stale
    );
    let warning = snapshot
        .quota
        .reason
        .as_ref()
        .or(snapshot.account.reason.as_ref())
        .cloned();
    let quota_value = json!({
        "tool": auth_provider,
        "credentialStatus": credential_status,
        "credentialMessage": credential_message,
        "subscription": credential_message.as_ref().map(|plan| json!({
            "planLabel": plan,
            "planSource": "cursor_dashboard_api",
            "planStale": stale,
            "planObservedAt": snapshot.account.observed_at_ms.or(snapshot.quota.observed_at_ms),
        })),
        "success": credential_status == "valid" && quota.is_some_and(|quota| quota.success),
        "quotaStatus": if partial { "partial" } else if quota.is_some() { "valid_numeric" } else { "unavailable" },
        "warningCodes": if stale || partial { vec![if stale { "stale_snapshot" } else { "partial_snapshot" }] } else { Vec::<&str>::new() },
        "warnings": warning.clone().into_iter().collect::<Vec<_>>(),
        "staleTierNames": if stale { quota.map(|quota| quota.tiers.iter().map(|tier| tier.name.clone()).collect::<Vec<_>>()).unwrap_or_default() } else { Vec::<String>::new() },
        "tiers": quota
            .map(|quota| quota.tiers.as_slice())
            .unwrap_or_default()
            .iter()
            .map(subscription_tier_from_account_tier)
            .collect::<Vec<_>>(),
        "unobservedTiers": [],
        "extraUsage": Value::Null,
        "bankedReset": Value::Null,
        "error": if quota.is_some() { Value::Null } else { warning.map(Value::String).unwrap_or(Value::Null) },
        "queriedAt": queried_at,
    });
    json!({
        "authProvider": auth_provider,
        "accountId": account.map(|account| account.account_id.as_str()).unwrap_or(provider_id),
        "authIdentityGeneration": snapshot.credential_generation,
        "providerId": provider_id,
        "providerName": Value::Null,
        "appType": app_type,
        "quota": quota_value,
        "refreshedAt": queried_at,
        "nextRefreshAt": Value::Null,
        "source": snapshot.source,
    })
}

pub(in crate::api) fn subscription_tool_provider_type(tool: &str) -> Option<ProviderType> {
    match tool.trim().to_ascii_lowercase().as_str() {
        "claude" => Some(ProviderType::ClaudeOAuth),
        "codex" => Some(ProviderType::CodexOAuth),
        "gemini" => Some(ProviderType::GeminiCli),
        _ => None,
    }
}

#[allow(dead_code)]
pub(in crate::api) fn subscription_tool_label(provider_type: ProviderType) -> &'static str {
    match provider_type {
        ProviderType::ClaudeOAuth => "claude",
        ProviderType::CodexOAuth => "codex",
        ProviderType::GeminiCli => "gemini",
        ProviderType::GitHubCopilot => "github_copilot",
        ProviderType::AntigravityOAuth => "antigravity_oauth",
        ProviderType::CursorOAuth => "cursor_oauth",
        ProviderType::CursorApiKey => "cursor_apikey",
        ProviderType::KiroOAuth => "kiro_oauth",
        ProviderType::AmazonQOAuth => "amazon_q_oauth",
        ProviderType::GrokOAuth => "grok_oauth",
        _ => "unknown",
    }
}

pub(in crate::api) fn subscription_quota_not_found(tool: &str) -> Value {
    json!({
        "tool": tool,
        "credentialStatus": "not_found",
        "credentialMessage": Value::Null,
        "subscription": Value::Null,
        "success": false,
        "quotaStatus": Value::Null,
        "warningCodes": [],
        "warnings": [],
        "staleTierNames": [],
        "tiers": [],
        "unobservedTiers": [],
        "extraUsage": Value::Null,
        "bankedReset": Value::Null,
        "error": Value::Null,
        "queriedAt": Value::Null,
    })
}

fn subscription_quota_from_parts(
    account: &Account,
    tool: &str,
    credential_status: &str,
    quota: Option<&AccountQuota>,
) -> Value {
    if credential_status == "not_found" {
        return subscription_quota_not_found(tool);
    }

    let public_quota = account_quota_public_view(account, quota);
    let presentation = project_account_quota_presentation(
        account,
        public_quota.as_ref(),
        crate::infra::time::now_ms().min(i64::MAX as u128) as i64,
    );
    let quota = presentation.quota.as_ref();

    let queried_at = quota
        .and_then(|quota| quota.extra_usage.as_ref())
        .as_ref()
        .and_then(|extra| extra.get("queriedAt").and_then(Value::as_i64))
        .or(account.quota_refreshed_at)
        .filter(|value| *value > 0);

    let subscription = subscription_for_ui(account, quota);
    let quota_metadata = quota_metadata_for_ui(quota.and_then(|quota| quota.extra_usage.as_ref()));

    let credential_message = quota
        .and_then(|quota| quota.credential_message.clone())
        .or_else(|| account_subscription_level_public_view(account));

    let success = credential_status == "valid" && quota.is_some_and(|quota| quota.success);
    let queried_at = queried_at.or_else(|| {
        if !account.provider_type.is_buddy_oauth()
            && (success || quota.is_some_and(|quota| !quota.tiers.is_empty()))
        {
            Some(crate::infra::time::now_ms() as i64)
        } else {
            None
        }
    });
    let error = if success {
        Value::Null
    } else {
        account
            .last_refresh_error
            .as_deref()
            .map(|message| Value::String(redact_account_public_diagnostic(account, message)))
            .or_else(|| {
                quota
                    .and_then(|quota| quota.credential_message.as_ref())
                    .map(|message| Value::String(message.clone()))
            })
            .unwrap_or(Value::Null)
    };

    json!({
        "tool": tool,
        "credentialStatus": credential_status,
        "credentialMessage": credential_message,
        "subscription": subscription,
        "success": success,
        "quotaStatus": quota_metadata.get("quotaStatus").cloned().unwrap_or(Value::Null),
        "warningCodes": quota_metadata.get("warningCodes").cloned().unwrap_or_else(|| json!([])),
        "warnings": quota_metadata.get("warnings").cloned().unwrap_or_else(|| json!([])),
        "staleTierNames": quota_metadata.get("staleTierNames").cloned().unwrap_or_else(|| json!([])),
        "tiers": quota
            .map(|quota| quota.tiers.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|tier| {
                let mut projected = subscription_tier_from_account_tier(tier);
                if let Some(label) = crate::domain::accounts::buddy_quota::buddy_package_label(account, tier) {
                    projected["label"] = json!(label);
                }
                if let Some(at) = crate::domain::accounts::buddy_quota::buddy_package_expires_at_from_quota(account, quota, tier) {
                    projected["expiresAt"] = resets_at_for_ui(Some(at));
                }
                projected
            })
            .collect::<Vec<_>>(),
        "unobservedTiers": presentation
            .unobserved_tiers
            .iter()
            .map(subscription_tier_hint_from_account_tier_hint)
            .collect::<Vec<_>>(),
        "extraUsage": extra_usage_for_ui(quota.and_then(|quota| quota.extra_usage.as_ref())),
        "providerUsage": buddy_official_usage_for_ui(account, quota),
        "bankedReset": banked_reset_for_ui(quota.and_then(|quota| quota.extra_usage.as_ref())),
        "error": error,
        "queriedAt": queried_at,
    })
}

fn buddy_official_usage_for_ui(account: &Account, quota: Option<&AccountQuota>) -> Value {
    let Some(summary) =
        crate::domain::accounts::buddy_quota::buddy_official_usage_summary_from_quota(
            account, quota,
        )
    else {
        return Value::Null;
    };
    let mut usage = serde_json::to_value(summary).expect("Buddy summary is serializable");
    // Preserve the existing admin-only detail view; Share descriptors use only the summary.
    if let Some(raw) = quota
        .and_then(|quota| quota.extra_usage.as_ref())
        .and_then(|extra| extra.get("codeBuddyOfficialUsage"))
    {
        for key in [
            "requests",
            "models",
            "detailTruncated",
            "reportedTotal",
            "fetchedCount",
            "error",
        ] {
            if let Some(value) = raw.get(key) {
                usage[key] = value.clone();
            }
        }
    }
    usage
}

fn subscription_for_ui(account: &Account, quota: Option<&AccountQuota>) -> Option<Value> {
    let existing = quota
        .and_then(|quota| quota.extra_usage.as_ref())
        .and_then(|extra| extra.get("subscription"))
        .cloned()
        .filter(|value| !value.is_null());
    let resolved = resolved_subscription_expiry(account);
    let Some(expires_at_ms) = resolved.expires_at_ms else {
        return existing;
    };
    let expires_at = Utc
        .timestamp_millis_opt(expires_at_ms)
        .single()
        .map(|value| value.to_rfc3339())?;
    let mut subscription = existing
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let object = subscription
        .as_object_mut()
        .expect("subscription was normalized to an object");
    object.insert("expiresAt".to_string(), Value::String(expires_at));
    object.insert(
        "expiryCapability".to_string(),
        serde_json::to_value(resolved.capability).unwrap_or(Value::Null),
    );
    if matches!(
        resolved.source,
        Some(SubscriptionExpirySource::RecurringRule | SubscriptionExpirySource::LegacyManual)
    ) {
        object.insert(
            "expiresSource".to_string(),
            Value::String(
                match resolved.source {
                    Some(SubscriptionExpirySource::RecurringRule) => "recurring_rule",
                    _ => "manual",
                }
                .to_string(),
            ),
        );
        object.insert(
            "expiresKind".to_string(),
            Value::String(
                match resolved.source {
                    Some(SubscriptionExpirySource::RecurringRule) => "recurring_billing_period",
                    _ => "billing_period",
                }
                .to_string(),
            ),
        );
        object.insert(
            "expiryAvailability".to_string(),
            Value::String("available".to_string()),
        );
    }
    if !object.contains_key("planLabel") {
        if let Some(plan_label) = account_subscription_level_public_view(account) {
            object.insert("planLabel".to_string(), Value::String(plan_label));
        }
    }
    Some(subscription)
}

fn subscription_tier_from_account_tier(tier: &AccountQuotaTier) -> Value {
    json!({
        "name": tier.name,
        "label": tier.label,
        "utilization": utilization_for_ui(tier.utilization),
        "resetsAt": resets_at_for_ui(tier.resets_at),
        "used": tier.used,
        "limit": tier.limit,
        "unit": tier.unit,
        "scope": tier.scope,
        "capacityPool": tier.capacity_pool,
        "modelFamily": tier.model_family,
        "relativeWeeklyCapacity": tier.relative_weekly_capacity,
        "source": tier.source,
    })
}

fn subscription_tier_hint_from_account_tier_hint(tier: &AccountQuotaTierHint) -> Value {
    json!({
        "name": tier.name,
        "label": tier.label,
        "scope": tier.scope,
        "capacityPool": tier.capacity_pool,
        "modelFamily": tier.model_family,
        "relativeWeeklyCapacity": tier.relative_weekly_capacity,
        "source": tier.source,
        "reason": tier.reason,
    })
}

fn quota_metadata_for_ui(extra_usage: Option<&Value>) -> Value {
    let Some(extra_usage) = extra_usage else {
        return json!({});
    };
    let mut metadata = serde_json::Map::new();
    for key in ["quotaStatus", "warningCodes", "warnings", "staleTierNames"] {
        if let Some(value) = extra_usage.get(key) {
            metadata.insert(key.to_string(), value.clone());
        }
    }
    Value::Object(metadata)
}

fn extra_usage_for_ui(extra_usage: Option<&Value>) -> Value {
    let Some(extra_usage) = extra_usage else {
        return Value::Null;
    };
    if let Some(extra) = extra_usage
        .get("extraUsage")
        .or_else(|| extra_usage.get("extra_usage"))
    {
        return extra.clone();
    }
    Value::Null
}

fn banked_reset_for_ui(extra_usage: Option<&Value>) -> Value {
    extra_usage
        .and_then(|extra| {
            extra
                .get("bankedReset")
                .or_else(|| extra.get("codexBankedReset"))
        })
        .cloned()
        .unwrap_or(Value::Null)
}

fn account_credential_status(account: &Account) -> &'static str {
    if !account_has_credentials(account) {
        return "not_found";
    }
    // GitHub Copilot stores the expiry of its exchanged data-plane token in
    // `expiresAt`. The durable credential used for quota and a new exchange is
    // the GitHub OAuth token, so an expired sub-token is not an expired account.
    if account.provider_type == ProviderType::GitHubCopilot
        && copilot_has_github_credential(account)
    {
        return "valid";
    }
    let now_ms = crate::infra::time::now_ms() as i64;
    if account
        .expires_at
        .is_some_and(|expires_at| expires_at > 0 && expires_at <= now_ms)
    {
        return "expired";
    }
    "valid"
}

fn copilot_has_github_credential(account: &Account) -> bool {
    account
        .raw
        .as_ref()
        .and_then(|raw| {
            raw.get("githubToken")
                .or_else(|| raw.get("github_token"))
                .and_then(Value::as_str)
        })
        .or(account.refresh_token.as_deref())
        .or(account.api_key.as_deref())
        .is_some_and(|value| !value.trim().is_empty())
}

fn account_has_credentials(account: &Account) -> bool {
    account
        .access_token
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        || account
            .api_key
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        || account
            .refresh_token
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
}

pub(in crate::api) fn utilization_for_ui(value: Option<f64>) -> f64 {
    let Some(value) = value else {
        return 0.0;
    };
    if !value.is_finite() {
        return 0.0;
    }
    if value <= 1.0 {
        (value * 100.0).clamp(0.0, 100.0)
    } else {
        value.clamp(0.0, 100.0)
    }
}

pub(in crate::api) fn resets_at_for_ui(ms: Option<i64>) -> Value {
    match ms {
        Some(ms) if ms > 0 => Utc
            .timestamp_millis_opt(ms)
            .single()
            .map(|value| Value::String(value.to_rfc3339()))
            .unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::providers::model::ProviderType;

    fn sample_account(quota: AccountQuota) -> Account {
        Account {
            id: "acct-1".to_string(),
            provider_type: ProviderType::CodexOAuth,
            auth_identity_generation: 1,
            token_refresh_generation: 1,
            email: Some("user@example.com".to_string()),
            access_token: Some("token".to_string()),
            refresh_token: Some("refresh".to_string()),
            id_token: None,
            token_type: None,
            api_key: None,
            extra_headers: Default::default(),
            scopes: Vec::new(),
            profile: None,
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: Some(quota),
            quota_refreshed_at: Some(1_700_000_000_000),
            quota_next_refresh_at: None,
            expires_at: None,
            manual_subscription_expires_at_ms: None,
            manual_subscription_expiry_updated_at_ms: None,
            manual_subscription_expiry_rule: None,
            rate_limited_until: None,
            last_refresh_error: None,
            refresh_consecutive_failures: 0,
            needs_relogin: false,
            capacity_pool_limits: Default::default(),
            capability_observations: Default::default(),
            antigravity_access_generations: Default::default(),
            quota_window_observations: Default::default(),
            codex_passive_quota: None,
        }
    }

    fn claude_max_account(stale: bool, tiers: Vec<AccountQuotaTier>) -> Account {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("Claude Max 20x".to_string()),
            tiers,
            extra_usage: Some(json!({
                "subscription": {
                    "planType": "claude_max_20x",
                    "planLabel": "Claude Max 20x",
                    "planStale": stale
                },
                "subscriptionEvidence": {"conflict": false}
            })),
        });
        account.provider_type = ProviderType::ClaudeOAuth;
        account.subscription_level = Some("claude_max_20x".to_string());
        account
    }

    #[test]
    fn claude_active_one_percent_reaches_the_subscription_card() {
        let mut account = claude_max_account(false, vec![]);
        let quota = account.quota.as_mut().unwrap();
        quota.extra_usage.as_mut().unwrap()["raw"] = json!({"five_hour":{"utilization":1}});
        crate::domain::accounts::claude_quota::apply_claude_usage_windows(quota, true, 1000);
        let card = subscription_quota_from_account(&account, "claude_oauth");
        assert_eq!(card["tiers"][0]["utilization"], 1.0);
    }

    #[test]
    fn utilization_for_ui_scales_fractions_to_percent() {
        assert_eq!(utilization_for_ui(Some(0.42)), 42.0);
        assert_eq!(utilization_for_ui(Some(42.0)), 42.0);
        assert_eq!(utilization_for_ui(Some(1.0)), 100.0);
    }

    #[test]
    fn subscription_quota_maps_codex_tiers_for_provider_cards() {
        let account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("ChatGPT Plus".to_string()),
            tiers: vec![
                AccountQuotaTier {
                    name: "five_hour".to_string(),
                    utilization: Some(0.42),
                    resets_at: Some(1_700_000_000_000),
                    ..Default::default()
                },
                AccountQuotaTier {
                    name: "seven_day".to_string(),
                    utilization: Some(0.18),
                    resets_at: Some(1_700_086_400_000),
                    ..Default::default()
                },
            ],
            extra_usage: Some(json!({
                "queriedAt": 1_700_000_000_000i64,
                "subscription": {
                    "planType": "plus",
                    "planLabel": "ChatGPT Plus",
                    "expiresAt": "2026-08-01T00:00:00Z"
                },
                "bankedReset": {
                    "availableCount": 2,
                    "detailsAvailable": true,
                    "detailsStale": false,
                    "nextExpiresAt": "2026-07-10T00:00:00.000Z",
                    "credits": [{
                        "id": "credit-a",
                        "idAvailable": true,
                        "status": "available",
                        "expiresAt": "2026-07-10T00:00:00.000Z"
                    }]
                }
            })),
        });

        let quota = subscription_quota_from_account(&account, "codex_oauth");
        assert_eq!(quota["success"], true);
        assert_eq!(quota["credentialStatus"], "valid");
        assert_eq!(quota["tiers"][0]["utilization"], 42.0);
        assert_eq!(quota["tiers"][1]["utilization"], 18.0);
        assert!(quota["tiers"][0]["resetsAt"].is_string());
        assert_eq!(
            quota["subscription"]["planLabel"],
            Value::String("ChatGPT Plus".to_string())
        );
        assert_eq!(quota["bankedReset"]["availableCount"], 2);
        assert_eq!(quota["bankedReset"]["detailsAvailable"], true);
        assert_eq!(quota["bankedReset"]["credits"][0]["id"], "credit-a");
    }

    #[test]
    fn antigravity_ide_card_separates_partial_model_readings_from_numeric_tiers() {
        use crate::domain::accounts::antigravity_quota::IdeQuotaResponse;
        let mut account = sample_account(AccountQuota {
            success: true,
            extra_usage: Some(json!({})),
            ..Default::default()
        });
        account.provider_type = ProviderType::AntigravityOAuth;
        for valid in [false, true] {
            let mut buckets =
                vec![json!({"modelId":"gemini-pro-unknown", "resetTime":"2027-01-01T00:00:00Z"})];
            if valid {
                buckets.push(json!({"modelId":"gemini-pro-known","remainingFraction":0.25}));
            }
            let response: IdeQuotaResponse =
                serde_json::from_value(json!({"buckets":buckets})).unwrap();
            response.apply(account.quota.as_mut().unwrap());
            let card = subscription_quota_from_account(&account, "antigravity_oauth");
            assert_eq!(card["quotaStatus"], "partial");
            let tiers = card["tiers"].as_array().unwrap();
            assert_eq!(tiers.len(), usize::from(valid));
            if valid {
                assert_eq!(tiers[0]["utilization"], 75.0);
            }
            let hints = card["unobservedTiers"].as_array().unwrap();
            assert_eq!(hints.len(), 1);
            assert_eq!(hints[0]["name"], "gemini-pro-unknown");
            assert!(hints[0].get("utilization").is_none());
        }
    }

    #[test]
    fn subscription_quota_exposes_unobserved_fable_pool_without_zero_usage() {
        let account = claude_max_account(
            false,
            vec![AccountQuotaTier {
                name: "seven_day".to_string(),
                utilization: Some(0.24),
                ..Default::default()
            }],
        );

        let quota = subscription_quota_from_account(&account, "claude_oauth");

        assert_eq!(quota["tiers"].as_array().unwrap().len(), 1);
        assert!(quota["tiers"]
            .as_array()
            .unwrap()
            .iter()
            .all(|tier| tier["name"] != "seven_day_fable"));
        let hints = quota["unobservedTiers"].as_array().unwrap();
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0]["name"], "seven_day_fable");
        assert_eq!(hints[0]["label"], "Fable 7d");
        assert_eq!(hints[0]["scope"], "model_family");
        assert_eq!(hints[0]["capacityPool"], "claude_fable_7d_oi");
        assert_eq!(hints[0]["modelFamily"], "claude-fable-5");
        assert_eq!(hints[0]["relativeWeeklyCapacity"], 0.5);
        assert_eq!(hints[0]["source"], "claude_subscription_plan");
        assert_eq!(hints[0]["reason"], "awaiting_upstream_observation");
        assert!(!hints[0].as_object().unwrap().contains_key("utilization"));
    }

    #[test]
    fn subscription_quota_real_fable_tier_overrides_unobserved_hint() {
        let account = claude_max_account(
            false,
            vec![
                AccountQuotaTier {
                    name: "seven_day".to_string(),
                    utilization: Some(0.24),
                    ..Default::default()
                },
                AccountQuotaTier {
                    name: "seven_day_fable".to_string(),
                    utilization: Some(0.41),
                    scope: Some("model_family".to_string()),
                    capacity_pool: Some("claude_fable_7d_oi".to_string()),
                    ..Default::default()
                },
            ],
        );

        let quota = subscription_quota_from_account(&account, "claude_oauth");

        assert_eq!(quota["unobservedTiers"], json!([]));
        let fable = quota["tiers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tier| tier["name"] == "seven_day_fable")
            .unwrap();
        assert_eq!(fable["utilization"], 41.0);
    }

    #[test]
    fn subscription_quota_hides_unobserved_fable_pool_for_stale_plan() {
        let account = claude_max_account(
            true,
            vec![AccountQuotaTier {
                name: "seven_day".to_string(),
                utilization: Some(0.24),
                ..Default::default()
            }],
        );

        let quota = subscription_quota_from_account(&account, "claude_oauth");

        assert_eq!(quota["unobservedTiers"], json!([]));
    }

    #[test]
    fn subscription_quota_exposes_codebuddy_official_usage_in_a_dedicated_field() {
        let mut account = crate::domain::accounts::buddy_quota::test_buddy_account(
            ProviderType::CodeBuddyOAuth,
            crate::domain::codebuddy::CodeBuddySite::Cn,
        );
        account
            .quota
            .as_mut()
            .unwrap()
            .extra_usage
            .as_mut()
            .unwrap()["codeBuddyOfficialUsage"]["requests"] =
            json!([{"requestId":"safe-id","credit":1.25}]);
        let quota = subscription_quota_from_account(&account, "codebuddy_oauth");
        assert_eq!(quota["providerUsage"]["status"], "complete");
        assert_eq!(quota["providerUsage"]["usageToday"], 0.45);
        assert_eq!(quota["providerUsage"]["requestCount"], 132);
        assert_eq!(quota["providerUsage"]["scope"], "account");
        assert_eq!(quota["providerUsage"]["timezone"], "Asia/Shanghai");
        assert_eq!(
            quota["providerUsage"]["requests"][0]["requestId"],
            "safe-id"
        );
        assert_eq!(quota["extraUsage"], Value::Null);
    }

    #[test]
    fn buddy_subscription_response_projects_only_the_current_quota_snapshot() {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            let account = crate::domain::accounts::buddy_quota::test_buddy_account(
                product,
                crate::domain::codebuddy::CodeBuddySite::Cn,
            );
            let mut latest = account.quota.clone().unwrap();
            let extra = latest.extra_usage.as_mut().unwrap();
            extra["codeBuddyBilling"]["packages"][0]["expiresAt"] = json!(1893456000000i64);
            extra["codeBuddyOfficialUsage"]["usageToday"] = json!(0.75);
            let mut response = AccountQuotaResponse {
                ok: true,
                quota: Some(latest),
                account: None,
                refreshed: true,
                message: None,
                next_refresh_at: None,
            };
            let quota = subscription_quota_from_response(&account, &response, product.as_str());
            assert_eq!(quota["tiers"][0]["expiresAt"], "2030-01-01T00:00:00+00:00");
            assert_eq!(quota["providerUsage"]["usageToday"], 0.75);
            let mut unknown_time = account.clone();
            unknown_time.quota_refreshed_at = None;
            let unknown = subscription_quota_from_account(&unknown_time, product.as_str());
            assert!(unknown["queriedAt"].is_null());
            assert_eq!(unknown["providerUsage"]["collectedAt"], 1793704378549i64);
            response
                .quota
                .as_mut()
                .unwrap()
                .extra_usage
                .as_mut()
                .unwrap()["codeBuddyOfficialUsage"]["usage7Days"] = Value::Null;
            let unavailable =
                subscription_quota_from_response(&account, &response, product.as_str());
            assert_eq!(unavailable["providerUsage"]["status"], "unavailable");
            assert!(unavailable["providerUsage"]["usageToday"].is_null());
        }
    }

    #[test]
    fn subscription_quota_maps_grok_billing_resets_for_provider_cards() {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("SuperGrok".to_string()),
            tiers: vec![
                AccountQuotaTier {
                    name: "grok_weekly".to_string(),
                    utilization: Some(0.25),
                    resets_at: Some(1_786_924_800_000),
                    ..Default::default()
                },
                AccountQuotaTier {
                    name: "grok_monthly".to_string(),
                    utilization: Some(0.5),
                    resets_at: Some(1_789_603_200_000),
                    ..Default::default()
                },
            ],
            extra_usage: None,
        });
        account.provider_type = ProviderType::GrokOAuth;

        let quota = subscription_quota_from_account(&account, "grok_oauth");

        assert_eq!(quota["tiers"][0]["name"], "grok_weekly");
        assert_eq!(quota["tiers"][0]["resetsAt"], "2026-08-17T00:00:00+00:00");
        assert_eq!(quota["tiers"][1]["name"], "grok_monthly");
        assert_eq!(quota["tiers"][1]["resetsAt"], "2026-09-17T00:00:00+00:00");
        assert!(quota["bankedReset"].is_null());
    }

    #[test]
    fn cached_oauth_quota_wraps_subscription_quota_shape() {
        let account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("ChatGPT Plus".to_string()),
            tiers: vec![AccountQuotaTier {
                name: "five_hour".to_string(),
                utilization: Some(0.25),
                ..Default::default()
            }],
            extra_usage: None,
        });
        let response = AccountQuotaResponse {
            ok: true,
            quota: account.quota.clone(),
            account: Some((&account).into()),
            refreshed: false,
            message: None,
            next_refresh_at: Some(1_700_000_300_000),
        };

        let cached = cached_oauth_quota_from_response(
            "codex_oauth",
            &account,
            &response,
            None,
            Some("codex"),
            "server",
        );
        assert_eq!(cached["authProvider"], "codex_oauth");
        assert_eq!(
            cached["authIdentityGeneration"],
            account.auth_identity_generation
        );
        assert_eq!(cached["quota"]["tiers"][0]["utilization"], 25.0);
        assert_eq!(cached["nextRefreshAt"], json!(1_700_000_300_000i64));
    }

    #[test]
    fn copilot_expired_subtoken_is_valid_when_github_oauth_credential_exists() {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("Copilot Pro".to_string()),
            tiers: vec![AccountQuotaTier {
                name: "premium".to_string(),
                utilization: Some(0.25),
                ..Default::default()
            }],
            extra_usage: None,
        });
        account.provider_type = ProviderType::GitHubCopilot;
        account.access_token = Some("expired-copilot-subtoken".to_string());
        account.refresh_token = Some("github-oauth-token".to_string());
        account.expires_at = Some(1);
        account.raw = Some(json!({
            "githubToken": "github-oauth-token",
            "copilotToken": {"token": "expired-copilot-subtoken"}
        }));

        let quota = subscription_quota_from_account(&account, "github_copilot");
        assert_eq!(quota["credentialStatus"], "valid");
        assert_eq!(quota["success"], true);
    }

    #[test]
    fn copilot_expired_subtoken_without_github_credential_is_expired() {
        let mut account = sample_account(AccountQuota::default());
        account.provider_type = ProviderType::GitHubCopilot;
        account.access_token = Some("expired-copilot-subtoken".to_string());
        account.refresh_token = None;
        account.api_key = None;
        account.expires_at = Some(1);
        account.raw = Some(json!({
            "copilotToken": {"token": "expired-copilot-subtoken"}
        }));

        assert_eq!(account_credential_status(&account), "expired");
    }

    #[test]
    fn grok_quota_canonicalizes_cached_grokpro_for_provider_cards() {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("GrokPro".to_string()),
            tiers: vec![AccountQuotaTier {
                name: "grok_credits".to_string(),
                label: Some("Credits".to_string()),
                utilization: Some(0.75),
                used: Some(75.0),
                limit: Some(100.0),
                unit: Some("credits".to_string()),
                resets_at: None,
                ..Default::default()
            }],
            extra_usage: Some(json!({
                "queriedAt": 1_700_000_000_000i64,
                "quotaStatus": "valid_numeric",
                "warningCodes": [],
                "warnings": [],
                "staleTierNames": [],
                "subscription": {
                    "planType": "GrokPro",
                    "planLabel": "GrokPro",
                    "expiresAt": Value::Null,
                    "expiryCapability": "automatic",
                    "expiryAvailability": "upstream_not_provided"
                }
            })),
        });
        account.provider_type = ProviderType::GrokOAuth;
        account.subscription_level = Some("GrokPro".to_string());
        account.expires_at = Some(1_786_924_800_000);

        let quota = subscription_quota_from_account(&account, "grok_oauth");

        assert_eq!(quota["credentialMessage"], "SuperGrok");
        assert_eq!(quota["tiers"][0]["utilization"], 75.0);
        assert_eq!(quota["tiers"][0]["used"], 75.0);
        assert_eq!(quota["tiers"][0]["label"], "Credits");
        assert_eq!(quota["quotaStatus"], "valid_numeric");
        assert_eq!(quota["subscription"]["planType"], "SuperGrok");
        assert_eq!(quota["subscription"]["planLabel"], "SuperGrok");
        assert_eq!(
            quota["subscription"]["expiryAvailability"],
            "upstream_not_provided"
        );
        assert!(quota["subscription"]["expiresAt"].is_null());
    }

    #[test]
    fn codex_quota_preserves_expiry_probe_state_for_the_ui() {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("ChatGPT Pro 20x".to_string()),
            tiers: Vec::new(),
            extra_usage: Some(json!({
                "queriedAt": 1_700_000_000_000i64,
                "subscription": {
                    "planType": "pro",
                    "planLabel": "ChatGPT Pro 20x",
                    "expiresAt": Value::Null,
                    "expiryCapability": "automatic",
                    "expiryAvailability": "workspace_unverified",
                    "expiryStale": false
                },
                "warningCodes": ["codex_subscription_workspace_unverified"]
            })),
        });
        account.provider_type = ProviderType::CodexOAuth;
        account.subscription_level = Some("ChatGPT Pro 20x".to_string());

        let quota = subscription_quota_from_account(&account, "codex_oauth");

        assert_eq!(
            quota["subscription"]["expiryAvailability"],
            "workspace_unverified"
        );
        assert_eq!(
            quota["warningCodes"],
            json!(["codex_subscription_workspace_unverified"])
        );
        assert!(quota["subscription"]["expiresAt"].is_null());
    }

    #[test]
    fn manual_subscription_expiry_is_synthesized_without_mutating_quota_storage() {
        let mut account = sample_account(AccountQuota::default());
        account.provider_type = ProviderType::ClaudeOAuth;
        account.subscription_level = Some("Claude Pro".to_string());
        account.quota = None;
        account.quota_refreshed_at = None;
        account.manual_subscription_expires_at_ms = Some(1_786_924_800_000);
        account.manual_subscription_expiry_updated_at_ms = Some(1_784_000_000_000);
        account.last_refresh_error = Some("upstream quota unavailable".to_string());

        let quota = subscription_quota_from_account(&account, "claude_oauth");

        assert_eq!(quota["credentialStatus"], "valid");
        assert_eq!(quota["success"], false);
        assert_eq!(quota["credentialMessage"], "Claude Pro");
        assert_eq!(
            quota["subscription"]["expiresAt"],
            "2026-08-17T00:00:00+00:00"
        );
        assert_eq!(quota["subscription"]["expiresSource"], "manual");
        assert_eq!(quota["subscription"]["expiresKind"], "billing_period");
        assert_eq!(quota["error"], "upstream quota unavailable");
        assert!(quota["queriedAt"].is_null());
        assert!(account.quota.is_none());
    }

    #[test]
    fn recurring_subscription_expiry_is_synthesized_for_quota_ui() {
        use crate::domain::accounts::subscription_expiry::{
            SubscriptionExpiryCadence, SubscriptionExpiryRuleDraft,
        };

        let mut account = sample_account(AccountQuota::default());
        account.provider_type = ProviderType::ClaudeOAuth;
        account.quota = None;
        account.manual_subscription_expiry_rule = Some(
            SubscriptionExpiryRuleDraft {
                cadence: SubscriptionExpiryCadence::Monthly,
                month: None,
                day: 10,
                time_zone: "UTC".to_string(),
            }
            .into_rule(1_784_000_000_000)
            .unwrap(),
        );

        let quota = subscription_quota_from_account(&account, "claude_oauth");

        assert!(quota["subscription"]["expiresAt"].is_string());
        assert_eq!(quota["subscription"]["expiresSource"], "recurring_rule");
        assert_eq!(
            quota["subscription"]["expiresKind"],
            "recurring_billing_period"
        );
        assert_eq!(quota["subscription"]["expiryCapability"], "manual_required");
    }

    #[test]
    fn grok_manual_expiry_replaces_missing_upstream_expiry_for_ui() {
        let mut account = sample_account(AccountQuota {
            success: true,
            credential_message: Some("XPremium".to_string()),
            extra_usage: Some(json!({
                "subscription": {
                    "planType": "XPremium",
                    "planLabel": "XPremium",
                    "expiresAt": Value::Null,
                    "expiryCapability": "automatic_or_manual",
                    "expiryAvailability": "upstream_not_provided"
                }
            })),
            ..AccountQuota::default()
        });
        account.provider_type = ProviderType::GrokOAuth;
        account.subscription_level = Some("XPremium".to_string());
        account.manual_subscription_expires_at_ms = Some(1_786_924_800_000);

        let quota = subscription_quota_from_account(&account, "grok_oauth");

        assert_eq!(
            quota["subscription"]["expiresAt"],
            "2026-08-17T00:00:00+00:00"
        );
        assert_eq!(quota["subscription"]["expiresSource"], "manual");
        assert_eq!(quota["subscription"]["expiresKind"], "billing_period");
        assert_eq!(
            quota["subscription"]["expiryCapability"],
            "automatic_or_manual"
        );
        assert_eq!(quota["subscription"]["expiryAvailability"], "available");
        assert_eq!(
            account
                .quota
                .as_ref()
                .and_then(|quota| quota.extra_usage.as_ref())
                .and_then(|extra| extra.pointer("/subscription/expiresAt")),
            Some(&Value::Null)
        );
    }

    #[test]
    fn cursor_provider_snapshot_maps_without_creating_managed_account() {
        use crate::domain::providers::cursor_account::{
            CursorAccountSection, CursorAccountSnapshot, CursorAccountSnapshotSource,
            CursorAccountSnapshotStatus, CursorAccountView,
        };
        use crate::domain::providers::model::AppKind;
        use crate::domain::providers::registry::ProviderKey;

        let snapshot = CursorAccountSnapshot {
            provider_key: ProviderKey::new(AppKind::Codex, "cursor-key").unwrap(),
            provider_revision: 3,
            credential_generation: 2,
            source: CursorAccountSnapshotSource::Live,
            status: CursorAccountSnapshotStatus::Complete,
            account: CursorAccountSection::available(
                CursorAccountView {
                    account_id: "cursor-account".to_string(),
                    email: Some("owner@example.com".to_string()),
                    display_name: Some("Owner".to_string()),
                    credential_name: Some("SDK key".to_string()),
                    subscription_level: Some("Cursor Pro+".to_string()),
                },
                1_700_000_000_000,
            ),
            quota: CursorAccountSection::available(
                AccountQuota {
                    success: true,
                    credential_message: Some("Cursor Pro+".to_string()),
                    tiers: vec![AccountQuotaTier {
                        name: "cursor_credits".to_string(),
                        utilization: Some(0.25),
                        used: Some(5.0),
                        limit: Some(20.0),
                        unit: Some("USD".to_string()),
                        ..Default::default()
                    }],
                    extra_usage: None,
                },
                1_700_000_000_000,
            ),
        };

        let value = cached_cursor_account_quota(&snapshot, "cursor_apikey", "cursor-key", "codex");
        assert_eq!(value["accountId"], "cursor-account");
        assert_eq!(value["quota"]["credentialMessage"], "Cursor Pro+");
        assert_eq!(value["quota"]["tiers"][0]["utilization"], 25.0);
        assert_eq!(value["authIdentityGeneration"], 2);
    }
}
