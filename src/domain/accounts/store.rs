#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Context;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::domain::accounts::capability_evidence::{
    fresh_observation_state, has_fresh_supported_observation, record_observation_drafts,
    AccountCapabilityObservation, AccountCapabilityObservationDraft,
    AccountCapabilityObservationState, GROK_CODE_PLAN_CAPABILITY, MEDIA_ENTITLEMENT_DIMENSION,
};
use crate::domain::accounts::grok_subscription::canonical_grok_subscription_level;
use crate::domain::accounts::oauth::{
    invalid_grant_requires_immediate_relogin as oauth_invalid_grant_requires_immediate_relogin,
    oauth_provider_spec, OAuthErrorKind,
};
use crate::domain::accounts::subscription_expiry::{
    SubscriptionExpiryRule, SubscriptionExpiryRuleDraft,
};
use crate::domain::providers::model::ProviderType;

const ACCOUNTS_FILE_NAME: &str = "accounts.json";
const ENCRYPTED_V1_PREFIX: &str = "ccenc:v1:";
const ENCRYPTED_V2_PREFIX: &str = "ccenc:v2:";
static NEXT_ACCOUNT_INCARNATION: AtomicU64 = AtomicU64::new(1);

fn next_account_incarnation() -> u64 {
    NEXT_ACCOUNT_INCARNATION.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStore {
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) buddy_checkins: BTreeMap<String, super::checkin::AccountCheckin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_codex_oauth_account_id: Option<String>,
    // Stable across restarts for the SQLite-backed Kiro/Amazon Q local prompt
    // estimate, but replaced when an account is deleted and recreated.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) kiro_prompt_cache_owner_ids: BTreeMap<String, String>,
    // Durable protocol namespace; rotation preserves it, delete/recreate does not.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) claude_thread_owner_ids: BTreeMap<String, String>,
    // Pre-upgrade accounts keep their existing ledger key until an identity change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) codex_quota_owner_ids: BTreeMap<String, String>,
    // In-flight requests do not survive a process restart. This non-persistent
    // generation distinguishes delete/recreate with the same ID and credentials.
    #[serde(skip)]
    pub(crate) account_incarnations: BTreeMap<String, u64>,
}

fn uses_kiro_prompt_cache_owner(provider_type: ProviderType) -> bool {
    matches!(
        provider_type,
        ProviderType::KiroOAuth | ProviderType::AmazonQOAuth
    )
}

fn new_protocol_owner_id() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn legacy_kiro_prompt_cache_owner_id(account: &Account) -> String {
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:kiro-prompt-cache-legacy-owner:v1\0");
    for component in [account.provider_type.as_str(), account.id.as_str()] {
        digest.update((component.len() as u64).to_be_bytes());
        digest.update(component.as_bytes());
    }
    hex::encode(&digest.finalize()[..16])
}

fn valid_protocol_owner_id(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn claude_thread_credential_fingerprint(account: &Account) -> String {
    struct FingerprintWriter(Sha256);
    impl std::io::Write for FingerprintWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut digest = FingerprintWriter(Sha256::new());
    serde_json::to_writer(
        &mut digest,
        &(
            &account.access_token,
            &account.refresh_token,
            &account.id_token,
            &account.token_type,
            &account.api_key,
            &account.extra_headers,
            &account.profile,
            &account.email,
            account.expires_at,
        ),
    )
    .expect("serializable Claude credential tuple");
    hex::encode(digest.0.finalize())
}

fn claude_thread_owner_record(account: &Account, owner: &str) -> String {
    format!("{owner}:{}", claude_thread_credential_fingerprint(account))
}

fn legacy_claude_thread_owner_record(account: &Account) -> String {
    let digest = Sha256::digest(format!(
        "tokenswitch-client:claude-thread-owner:legacy:v1\0{}",
        account.id
    ));
    claude_thread_owner_record(account, &hex::encode(&digest[..16]))
}

fn new_claude_thread_owner_record(account: &Account) -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    claude_thread_owner_record(account, &hex::encode(bytes))
}

fn valid_claude_thread_owner_record(value: &str) -> bool {
    value.split_once(':').is_some_and(|(owner, fingerprint)| {
        valid_protocol_owner_id(owner)
            && fingerprint.len() == 64
            && fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexOAuthAccountSelectionStatus {
    Unconfigured,
    Ready,
    NeedsSelection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexOAuthAccountSelection {
    pub status: CodexOAuthAccountSelectionStatus,
    pub account_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub provider_type: ProviderType,
    #[serde(default = "initial_auth_identity_generation")]
    pub auth_identity_generation: u64,
    #[serde(default)]
    pub token_refresh_generation: u64,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_headers: BTreeMap<String, String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub profile: Option<Value>,
    #[serde(default)]
    pub raw: Option<Value>,
    #[serde(default)]
    pub subscription_level: Option<String>,
    #[serde(default)]
    pub entitlement_status: Option<String>,
    #[serde(default)]
    pub quota_percent: Option<f64>,
    #[serde(default)]
    pub quota: Option<AccountQuota>,
    #[serde(default)]
    pub quota_refreshed_at: Option<i64>,
    #[serde(default)]
    pub quota_next_refresh_at: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_subscription_expires_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_subscription_expiry_updated_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_subscription_expiry_rule: Option<SubscriptionExpiryRule>,
    #[serde(default)]
    pub rate_limited_until: Option<i64>,
    #[serde(default)]
    pub last_refresh_error: Option<String>,
    #[serde(default)]
    pub refresh_consecutive_failures: u32,
    #[serde(default)]
    pub needs_relogin: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capacity_pool_limits: BTreeMap<String, AccountCapacityPoolLimit>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quota_window_observations: BTreeMap<String, AccountQuotaWindowObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_passive_quota: Option<super::codex_quota::CodexPassiveQuota>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capability_observations: BTreeMap<String, AccountCapabilityObservation>,
    /// Explicit service retries fence responses from requests admitted before
    /// the administrator's reset. This is server-owned, not OAuth validity.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub antigravity_access_generations: BTreeMap<String, u64>,
}

pub const CLAUDE_FIVE_HOUR_QUOTA_TIER: &str = "five_hour";
pub const CLAUDE_SEVEN_DAY_QUOTA_TIER: &str = "seven_day";
pub const CLAUDE_FABLE_CAPACITY_POOL: &str = "claude_fable_7d_oi";
pub const CLAUDE_FABLE_QUOTA_TIER: &str = "seven_day_fable";
pub const CLAUDE_FABLE_RELATIVE_WEEKLY_CAPACITY: f64 = 0.5;
pub const CLAUDE_RATELIMIT_5H_SOURCE: &str = "anthropic_ratelimit_5h";
pub const CLAUDE_RATELIMIT_7D_SOURCE: &str = "anthropic_ratelimit_7d";
pub const CLAUDE_RATELIMIT_7D_OI_SOURCE: &str = "anthropic_ratelimit_7d_oi";
pub const CLAUDE_QUOTA_OBSERVATION_NO_RESET_TTL_MS: i64 = 60 * 60 * 1000;
pub const CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;
pub const CLAUDE_FIVE_HOUR_OBSERVATION_MAX_FUTURE_MS: i64 = 6 * 60 * 60 * 1000;
pub const CLAUDE_WEEKLY_OBSERVATION_MAX_FUTURE_MS: i64 = 8 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeFableEntitlementEvidence {
    SuccessfulFableRequest,
    FableOnlyRateLimit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountQuotaWindowObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utilization: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at_ms: Option<i64>,
    pub observed_at_ms: i64,
    pub auth_identity_generation: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fable_entitlement_evidence: Option<ClaudeFableEntitlementEvidence>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountQuotaWindowObservationDraft {
    pub tier_name: &'static str,
    pub utilization: Option<f64>,
    pub resets_at_ms: Option<i64>,
    pub observed_at_ms: i64,
    pub fable_entitlement_evidence: Option<ClaudeFableEntitlementEvidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountCapacityPoolLimit {
    pub until_ms: i64,
    pub observed_at_ms: i64,
    pub auth_identity_generation: u64,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utilization: Option<f64>,
    pub source: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountQuota {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub credential_message: Option<String>,
    #[serde(default)]
    pub tiers: Vec<AccountQuotaTier>,
    #[serde(default)]
    pub extra_usage: Option<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountQuotaTier {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub utilization: Option<f64>,
    #[serde(default)]
    pub used: Option<f64>,
    #[serde(default)]
    pub limit: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub resets_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity_pool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_weekly_capacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

pub(crate) fn quota_percent_from_tiers(tiers: &[AccountQuotaTier]) -> Option<f64> {
    tiers
        .iter()
        .filter(|tier| !tier.name.starts_with("review_"))
        .filter_map(|tier| tier.utilization)
        .filter(|value| value.is_finite())
        .map(|value| (value * 100.0).clamp(0.0, 10_000.0))
        .max_by(|left, right| left.total_cmp(right))
}

pub fn active_account_capacity_pool_limit<'a>(
    account: &'a Account,
    capacity_pool: &str,
    now_ms: i64,
) -> Option<&'a AccountCapacityPoolLimit> {
    account
        .capacity_pool_limits
        .get(capacity_pool)
        .filter(|limit| {
            limit.auth_identity_generation == account.auth_identity_generation
                && limit.until_ms > now_ms
        })
}

pub fn claude_quota_observation_source(tier_name: &str) -> Option<&'static str> {
    match tier_name {
        CLAUDE_FIVE_HOUR_QUOTA_TIER => Some(CLAUDE_RATELIMIT_5H_SOURCE),
        CLAUDE_SEVEN_DAY_QUOTA_TIER => Some(CLAUDE_RATELIMIT_7D_SOURCE),
        CLAUDE_FABLE_QUOTA_TIER => Some(CLAUDE_RATELIMIT_7D_OI_SOURCE),
        _ => None,
    }
}

pub fn account_quota_window_observation_expires_at_ms(
    observation: &AccountQuotaWindowObservation,
) -> i64 {
    observation.resets_at_ms.unwrap_or_else(|| {
        observation
            .observed_at_ms
            .saturating_add(CLAUDE_QUOTA_OBSERVATION_NO_RESET_TTL_MS)
    })
}

pub fn active_account_quota_window_observation<'a>(
    account: &'a Account,
    tier_name: &str,
    now_ms: i64,
) -> Option<&'a AccountQuotaWindowObservation> {
    let observation = account.quota_window_observations.get(tier_name)?;
    claude_quota_window_observation_is_active(
        tier_name,
        observation,
        account.auth_identity_generation,
        now_ms,
    )
    .then_some(observation)
}

fn claude_quota_window_observation_is_active(
    tier_name: &str,
    observation: &AccountQuotaWindowObservation,
    auth_identity_generation: u64,
    now_ms: i64,
) -> bool {
    let Some(expected_source) = claude_quota_observation_source(tier_name) else {
        return false;
    };
    let max_future_ms = match tier_name {
        CLAUDE_FIVE_HOUR_QUOTA_TIER => CLAUDE_FIVE_HOUR_OBSERVATION_MAX_FUTURE_MS,
        CLAUDE_SEVEN_DAY_QUOTA_TIER | CLAUDE_FABLE_QUOTA_TIER => {
            CLAUDE_WEEKLY_OBSERVATION_MAX_FUTURE_MS
        }
        _ => return false,
    };
    observation.auth_identity_generation == auth_identity_generation
        && observation.source == expected_source
        && observation.observed_at_ms > 0
        && observation.observed_at_ms
            <= now_ms.saturating_add(CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS)
        && observation
            .utilization
            .is_none_or(|value| value.is_finite() && (0.0..=1.0).contains(&value))
        && account_quota_window_observation_expires_at_ms(observation) > now_ms
        && observation.resets_at_ms.is_none_or(|reset| {
            reset > observation.observed_at_ms
                && reset
                    <= observation
                        .observed_at_ms
                        .saturating_add(max_future_ms)
                        .saturating_add(CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS)
        })
}

pub fn gemini_v1internal_project_id(account: &Account) -> Option<String> {
    account
        .profile
        .as_ref()
        .and_then(gemini_v1internal_project_id_from_value)
        .or_else(|| {
            account
                .raw
                .as_ref()
                .and_then(gemini_v1internal_project_id_from_value)
        })
        .or_else(|| {
            account
                .quota
                .as_ref()
                .and_then(|quota| quota.extra_usage.as_ref())
                .and_then(gemini_v1internal_project_id_from_value)
        })
}

pub fn gemini_v1internal_project_id_from_value(value: &Value) -> Option<String> {
    const POINTERS: &[&str] = &[
        "/projectId",
        "/project_id",
        "/project",
        "/cloudaicompanionProject",
        "/cloudaicompanion_project",
        "/loadCodeAssist/cloudaicompanionProject",
        "/loadCodeAssist/cloudaicompanion_project",
        "/profile/projectId",
        "/profile/project_id",
        "/profile/cloudaicompanionProject",
    ];
    POINTERS.iter().find_map(|pointer| {
        let candidate = value.pointer(pointer)?;
        let project_id = match candidate {
            Value::String(project_id) => Some(project_id.as_str()),
            Value::Object(object) => object
                .get("id")
                .or_else(|| object.get("projectId"))
                .or_else(|| object.get("project_id"))
                .and_then(Value::as_str),
            _ => None,
        }?;
        let project_id = project_id.trim();
        (!project_id.is_empty()).then(|| project_id.to_string())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountUsageBlockKind {
    RateLimited,
    QuotaExhausted,
}

impl AccountUsageBlockKind {
    pub fn availability(self) -> &'static str {
        match self {
            Self::RateLimited => "rate_limited",
            Self::QuotaExhausted => "quota_exhausted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountUsageBlock {
    pub kind: AccountUsageBlockKind,
    pub reason: &'static str,
    pub scope: &'static str,
    pub until_ms: i64,
}

const DEFAULT_QUOTA_EVIDENCE_TTL_MS: i64 = 60 * 60 * 1000;
const MIN_QUOTA_REFRESH_INTERVAL_MS: i64 = 5 * 60 * 1000;
const MAX_QUOTA_REFRESH_INTERVAL_MS: i64 = 6 * 60 * 60 * 1000;
const KIRO_AGENTIC_REQUESTS_QUOTA_TIER: &str = "kiro_agentic_requests";

pub fn active_account_usage_block(account: &Account, now_ms: i64) -> Option<AccountUsageBlock> {
    if let Some(until_ms) = account.rate_limited_until.filter(|until| *until > now_ms) {
        return Some(AccountUsageBlock {
            kind: AccountUsageBlockKind::RateLimited,
            reason: "upstream rate limit is active",
            scope: "account_rate_limit",
            until_ms,
        });
    }

    let quota = account.quota.as_ref()?;
    if !quota.success || account.last_refresh_error.is_some() {
        return None;
    }
    let evidence_deadline = quota_evidence_deadline(account, now_ms)?;
    let extra = quota.extra_usage.as_ref()?;
    let (reason, scope) = match account.provider_type {
        ProviderType::CodexOAuth
            if extra
                .pointer("/subscriptionEvidence/usageLimitReached")
                .and_then(Value::as_bool)
                == Some(true)
                || extra
                    .pointer("/subscriptionEvidence/usageAllowed")
                    .and_then(Value::as_bool)
                    == Some(false) =>
        {
            ("upstream reported the Codex usage limit", "codex_account")
        }
        ProviderType::GrokOAuth
            if extra
                .pointer("/spendingLimitReached")
                .and_then(Value::as_bool)
                == Some(true) =>
        {
            ("upstream reported the Grok spending limit", "grok_account")
        }
        ProviderType::KiroOAuth | ProviderType::AmazonQOAuth
            if extra.pointer("/overageEnabled").and_then(Value::as_bool) == Some(false)
                && quota
                    .tiers
                    .iter()
                    .any(kiro_inference_quota_tier_is_exhausted) =>
        {
            if account.provider_type == ProviderType::AmazonQOAuth {
                (
                    "upstream reported the Amazon Q usage limit",
                    "amazon_q_account",
                )
            } else {
                ("upstream reported the Kiro usage limit", "kiro_account")
            }
        }
        ProviderType::QoderCosy
            if extra
                .pointer("/qoderQuota/exhausted")
                .and_then(Value::as_bool)
                == Some(true) =>
        {
            ("upstream reported the Qoder credit limit", "qoder_account")
        }
        _ => return None,
    };
    let until_ms = quota
        .tiers
        .iter()
        .filter(|tier| match account.provider_type {
            ProviderType::KiroOAuth | ProviderType::AmazonQOAuth => {
                kiro_inference_quota_tier_is_exhausted(tier)
            }
            _ => quota_tier_is_exhausted(tier),
        })
        .filter_map(|tier| tier.resets_at)
        .filter(|reset| *reset > now_ms)
        .min()
        .map(|reset| reset.min(evidence_deadline))
        .unwrap_or(evidence_deadline);
    Some(AccountUsageBlock {
        kind: AccountUsageBlockKind::QuotaExhausted,
        reason,
        scope,
        until_ms,
    })
}

pub fn codex_personal_credits_available(account: &Account) -> bool {
    account.provider_type == ProviderType::CodexOAuth
        && account
            .quota
            .as_ref()
            .filter(|quota| quota.success && account.last_refresh_error.is_none())
            .and_then(|quota| quota.extra_usage.as_ref())
            .and_then(|extra| extra.pointer("/personalCredits/available"))
            .and_then(Value::as_bool)
            == Some(true)
}

pub fn active_account_usage_block_for_share(
    account: &Account,
    now_ms: i64,
    allow_personal_credits: bool,
) -> Option<AccountUsageBlock> {
    let block = active_account_usage_block(account, now_ms)?;
    if block.kind == AccountUsageBlockKind::QuotaExhausted
        && allow_personal_credits
        && codex_personal_credits_available(account)
    {
        return None;
    }
    Some(block)
}

fn quota_evidence_deadline(account: &Account, now_ms: i64) -> Option<i64> {
    let refreshed_at = account.quota_refreshed_at?;
    let deadline = account
        .quota_next_refresh_at
        .filter(|next| *next > refreshed_at)
        .map(|next| {
            let interval = next
                .saturating_sub(refreshed_at)
                .clamp(MIN_QUOTA_REFRESH_INTERVAL_MS, MAX_QUOTA_REFRESH_INTERVAL_MS);
            next.saturating_add(interval)
        })
        .unwrap_or_else(|| refreshed_at.saturating_add(DEFAULT_QUOTA_EVIDENCE_TTL_MS));
    (deadline > now_ms).then_some(deadline)
}

fn quota_tier_is_exhausted(tier: &AccountQuotaTier) -> bool {
    tier.utilization
        .filter(|value| value.is_finite())
        .is_some_and(|value| value >= 1.0)
}

fn kiro_inference_quota_tier_is_exhausted(tier: &AccountQuotaTier) -> bool {
    tier.name == KIRO_AGENTIC_REQUESTS_QUOTA_TIER && quota_tier_is_exhausted(tier)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertAccountInput {
    #[serde(default)]
    pub id: Option<String>,
    pub provider_type: ProviderType,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub extra_headers: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub profile: Option<Value>,
    #[serde(default)]
    pub raw: Option<Value>,
    #[serde(default)]
    pub subscription_level: Option<String>,
    #[serde(default)]
    pub entitlement_status: Option<String>,
    #[serde(default)]
    pub quota_percent: Option<f64>,
    #[serde(default)]
    pub quota: Option<AccountQuota>,
    #[serde(default)]
    pub quota_refreshed_at: Option<i64>,
    #[serde(default)]
    pub quota_next_refresh_at: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub rate_limited_until: Option<i64>,
    #[serde(default)]
    pub last_refresh_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRefreshUpdate {
    pub email: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub token_type: Option<String>,
    pub scopes: Option<Vec<String>>,
    pub profile: Option<Value>,
    pub raw: Option<Value>,
    pub subscription_level: Option<String>,
    #[serde(default)]
    pub clear_subscription_level: bool,
    pub entitlement_status: Option<String>,
    pub quota_percent: Option<f64>,
    pub quota: Option<AccountQuota>,
    pub quota_refreshed_at: Option<i64>,
    pub quota_next_refresh_at: Option<i64>,
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_rate_limited_until_if: Option<i64>,
    pub rate_limited_until: Option<i64>,
    pub last_refresh_error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_observations: Vec<AccountCapabilityObservationDraft>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexWorkspace {
    pub id: String,
    pub name: String,
}

const VERIFIED_OPENAI_CLAIMS_KEY: &str = "verifiedOpenAiClaims";
const VERIFIED_GROK_CLAIMS_KEY: &str = "verifiedGrokClaims";
const CODEX_WORKSPACE_PROVENANCE_KEY: &str = "codexWorkspaceProvenance";
const GROK_CAPABILITIES_KEY: &str = "grokCapabilities";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrokAccountCapability {
    Websocket,
    ImageGeneration,
    ImageEdit,
    VideoGeneration,
    Search,
}

impl GrokAccountCapability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Websocket => "websocket",
            Self::ImageGeneration => "image_generation",
            Self::ImageEdit => "image_edit",
            Self::VideoGeneration => "video_generation",
            Self::Search => "search",
        }
    }
}

pub fn grok_account_capability_enabled(
    account: &Account,
    capability: GrokAccountCapability,
) -> bool {
    if account.provider_type != ProviderType::GrokOAuth {
        return false;
    }
    if configured_grok_capabilities().contains(capability.as_str()) {
        return true;
    }
    let now_ms = crate::infra::time::now_ms().min(i64::MAX as u128) as i64;
    let endpoint_state = fresh_observation_state(
        account,
        GROK_CODE_PLAN_CAPABILITY,
        capability.as_str(),
        now_ms,
    );
    if endpoint_state == Some(AccountCapabilityObservationState::Unsupported) {
        return false;
    }
    if matches!(
        grok_account_media_entitlement_state(account),
        Some(AccountCapabilityObservationState::Unsupported)
    ) && matches!(
        capability,
        GrokAccountCapability::ImageGeneration
            | GrokAccountCapability::ImageEdit
            | GrokAccountCapability::VideoGeneration
    ) {
        return false;
    }
    endpoint_state == Some(AccountCapabilityObservationState::Supported)
        || (matches!(
            capability,
            GrokAccountCapability::ImageGeneration
                | GrokAccountCapability::ImageEdit
                | GrokAccountCapability::VideoGeneration
        ) && grok_account_media_entitlement_evidence_present(account))
}

pub fn grok_account_media_entitlement_evidence_present(account: &Account) -> bool {
    grok_account_media_entitlement_state(account)
        == Some(AccountCapabilityObservationState::Supported)
}

pub fn grok_account_media_entitlement_state(
    account: &Account,
) -> Option<AccountCapabilityObservationState> {
    if account.provider_type != ProviderType::GrokOAuth {
        return None;
    }
    let now_ms = crate::infra::time::now_ms().min(i64::MAX as u128) as i64;
    fresh_observation_state(
        account,
        GROK_CODE_PLAN_CAPABILITY,
        MEDIA_ENTITLEMENT_DIMENSION,
        now_ms,
    )
}

pub fn grok_account_capability_evidence_present(
    account: &Account,
    capability: GrokAccountCapability,
) -> bool {
    if account.provider_type != ProviderType::GrokOAuth {
        return false;
    }
    let now_ms = crate::infra::time::now_ms().min(i64::MAX as u128) as i64;
    has_fresh_supported_observation(
        account,
        GROK_CODE_PLAN_CAPABILITY,
        capability.as_str(),
        now_ms,
    )
}

fn configured_grok_capabilities() -> std::collections::BTreeSet<String> {
    parse_grok_capability_config(
        &std::env::var("TOKENSWITCH_GROK_OAUTH_CAPABILITIES").unwrap_or_default(),
    )
}

fn parse_grok_capability_config(raw: &str) -> std::collections::BTreeSet<String> {
    let known = [
        GrokAccountCapability::Websocket.as_str(),
        GrokAccountCapability::ImageGeneration.as_str(),
        GrokAccountCapability::ImageEdit.as_str(),
        GrokAccountCapability::VideoGeneration.as_str(),
        GrokAccountCapability::Search.as_str(),
    ];
    let requested = raw
        .split([',', ';', ' '])
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase())
        .collect::<std::collections::BTreeSet<_>>();
    if requested.contains("all") {
        return known.into_iter().map(str::to_string).collect();
    }
    known
        .into_iter()
        .filter(|capability| requested.contains(*capability))
        .map(str::to_string)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedCodexWorkspace {
    pub id: String,
    pub source: String,
}

pub fn set_verified_openai_claims(profile: &mut Option<Value>, claims: Option<Value>) {
    if !profile.as_ref().is_some_and(Value::is_object) {
        *profile = Some(Value::Object(Map::new()));
    }
    let object = profile
        .as_mut()
        .and_then(Value::as_object_mut)
        .expect("Codex profile was normalized to an object");
    object.remove(VERIFIED_OPENAI_CLAIMS_KEY);
    if let Some(claims) = claims {
        object.insert(VERIFIED_OPENAI_CLAIMS_KEY.to_string(), claims);
    }
}

pub fn set_verified_grok_claims(profile: &mut Option<Value>, claims: Option<Value>) {
    if !profile.as_ref().is_some_and(Value::is_object) {
        *profile = Some(Value::Object(Map::new()));
    }
    let object = profile
        .as_mut()
        .and_then(Value::as_object_mut)
        .expect("Grok profile was normalized to an object");
    object.remove(VERIFIED_GROK_CLAIMS_KEY);
    if let Some(claims) = claims {
        object.insert(VERIFIED_GROK_CLAIMS_KEY.to_string(), claims);
    }
}

pub fn clear_codex_workspace_provenance(profile: &mut Option<Value>) {
    if let Some(object) = profile.as_mut().and_then(Value::as_object_mut) {
        object.remove(CODEX_WORKSPACE_PROVENANCE_KEY);
    }
}

pub fn set_codex_workspace_provenance(
    profile: &mut Option<Value>,
    workspace_id: &str,
    source: &str,
    verified_at_ms: i64,
) {
    let workspace_id = workspace_id.trim();
    if workspace_id.is_empty() {
        return;
    }
    if !profile.as_ref().is_some_and(Value::is_object) {
        *profile = Some(Value::Object(Map::new()));
    }
    let object = profile
        .as_mut()
        .and_then(Value::as_object_mut)
        .expect("Codex profile was normalized to an object");
    object.insert(
        CODEX_WORKSPACE_PROVENANCE_KEY.to_string(),
        serde_json::json!({
            "workspaceId": workspace_id,
            "source": source,
            "verifiedAt": verified_at_ms,
        }),
    );
}

impl AccountStore {
    pub fn codex_oauth_selection(&self) -> CodexOAuthAccountSelection {
        let codex_accounts = self
            .accounts
            .iter()
            .filter(|account| account.provider_type == ProviderType::CodexOAuth)
            .collect::<Vec<_>>();
        let account_count = codex_accounts.len();
        let active_account_id = match codex_accounts.as_slice() {
            [] => None,
            [account] => Some(account.id.clone()),
            _ => self
                .active_codex_oauth_account_id
                .as_deref()
                .and_then(|selected| {
                    codex_accounts
                        .iter()
                        .find(|account| account.id == selected)
                        .map(|account| account.id.clone())
                }),
        };
        let status = match (account_count, active_account_id.is_some()) {
            (0, _) => CodexOAuthAccountSelectionStatus::Unconfigured,
            (_, true) => CodexOAuthAccountSelectionStatus::Ready,
            _ => CodexOAuthAccountSelectionStatus::NeedsSelection,
        };
        CodexOAuthAccountSelection {
            status,
            account_count,
            active_account_id,
        }
    }

    pub fn active_codex_oauth_account(&self) -> Option<&Account> {
        let selection = self.codex_oauth_selection();
        let account_id = selection.active_account_id.as_deref()?;
        self.find_for_provider(ProviderType::CodexOAuth, Some(account_id))
    }

    pub fn select_active_codex_oauth_account(
        &mut self,
        account_id: &str,
    ) -> Result<Account, String> {
        let account_id = account_id.trim();
        if account_id.is_empty() {
            return Err("Codex OAuth account id is required".to_string());
        }
        let account = self
            .find_for_provider(ProviderType::CodexOAuth, Some(account_id))
            .cloned()
            .ok_or_else(|| format!("Codex OAuth account not found: {account_id}"))?;
        self.active_codex_oauth_account_id = Some(account.id.clone());
        Ok(account)
    }

    pub fn load_or_default(config_dir: &Path) -> anyhow::Result<Self> {
        let path = accounts_path(config_dir);
        Self::load_from_path(config_dir, &path)
    }

    pub(crate) fn load_from_path(config_dir: &Path, path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(path)
            .with_context(|| format!("read accounts {}", path.display()))?;
        let mut value: Value = serde_json::from_str(&content)
            .with_context(|| format!("parse accounts {}", path.display()))?;
        if account_store_has_encrypted_fields(&value) {
            let root_key = load_accounts_key(config_dir)?;
            let account_key = crate::infra::credentials::derive_account_key(&root_key)?;
            decrypt_account_store_value(&mut value, &root_key, &account_key)
                .with_context(|| format!("decrypt accounts {}", path.display()))?;
        }
        let mut store: Self = serde_json::from_value(value)
            .with_context(|| format!("parse accounts {}", path.display()))?;
        store.account_incarnations = store
            .accounts
            .iter()
            .map(|account| (account.id.clone(), next_account_incarnation()))
            .collect();
        anyhow::ensure!(
            store
                .codex_quota_owner_ids
                .values()
                .all(|id| valid_protocol_owner_id(id)),
            "invalid Codex quota owner identifier"
        );
        store.codex_quota_owner_ids.retain(|id, _| {
            store
                .accounts
                .iter()
                .any(|a| a.id == *id && a.provider_type == ProviderType::CodexOAuth)
        });
        store.buddy_checkins.retain(|id, record| {
            super::checkin::valid_time(&record.time)
                && store
                    .accounts
                    .iter()
                    .any(|account| account.id == *id && record.matches(account))
        });
        store.kiro_prompt_cache_owner_ids.retain(|id, owner| {
            valid_protocol_owner_id(owner)
                && store.accounts.iter().any(|account| {
                    account.id == *id && uses_kiro_prompt_cache_owner(account.provider_type)
                })
        });
        store.claude_thread_owner_ids.retain(|id, owner| {
            valid_claude_thread_owner_record(owner)
                && store.accounts.iter().any(|account| {
                    account.id == *id && account.provider_type == ProviderType::ClaudeOAuth
                })
        });
        for account in &mut store.accounts {
            if account.provider_type == ProviderType::GitHubCopilot {
                super::copilot::quota::repair_legacy_snapshot(account);
            }
            if account.provider_type == ProviderType::KimiCode {
                crate::domain::providers::coding_plan::kimi::repair_legacy_snapshot(account);
            }
            if account.provider_type == ProviderType::AntigravityOAuth {
                super::antigravity_quota::repair_legacy_snapshot(account);
            }
            if account.provider_type == ProviderType::CodexOAuth {
                super::codex_quota::restore_active_session_percent(account);
            }
            if account.provider_type == ProviderType::ClaudeOAuth {
                super::claude_quota::repair_legacy_claude_usage(account);
                store
                    .claude_thread_owner_ids
                    .entry(account.id.clone())
                    .or_insert_with(|| legacy_claude_thread_owner_record(account));
            }
            if uses_kiro_prompt_cache_owner(account.provider_type) {
                store
                    .kiro_prompt_cache_owner_ids
                    .entry(account.id.clone())
                    .or_insert_with(|| legacy_kiro_prompt_cache_owner_id(account));
            }
        }
        Ok(store)
    }

    pub fn save(&self, config_dir: &Path) -> anyhow::Result<()> {
        let path = accounts_path(config_dir);
        self.save_to_path(config_dir, &path)
    }

    pub(crate) fn save_to_path(&self, config_dir: &Path, path: &Path) -> anyhow::Result<()> {
        fs::create_dir_all(config_dir)
            .with_context(|| format!("create config dir {}", config_dir.display()))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create accounts parent {}", parent.display()))?;
        }
        let root_key = load_or_create_accounts_key(config_dir)?;
        let account_key = crate::infra::credentials::derive_account_key(&root_key)?;
        let mut value = serde_json::to_value(self).context("serialize accounts")?;
        encrypt_account_store_value(&mut value, &account_key)
            .with_context(|| format!("encrypt accounts {}", path.display()))?;
        crate::infra::storage::write_json_pretty(path, &value)
            .with_context(|| format!("write accounts {}", path.display()))
    }

    pub fn upsert(&mut self, input: UpsertAccountInput) -> Account {
        let subscription_level =
            normalized_account_subscription_level(input.provider_type, input.subscription_level);
        let mut account = Account {
            id: input.id.unwrap_or_else(generate_account_id),
            provider_type: input.provider_type,
            auth_identity_generation: initial_auth_identity_generation(),
            token_refresh_generation: 0,
            email: input.email,
            access_token: input.access_token,
            refresh_token: input.refresh_token,
            id_token: input.id_token,
            token_type: input.token_type,
            api_key: input.api_key,
            extra_headers: input.extra_headers.clone().unwrap_or_default(),
            scopes: input.scopes,
            profile: input.profile,
            raw: input.raw,
            subscription_level,
            entitlement_status: input.entitlement_status,
            quota_percent: input.quota_percent,
            quota: input.quota,
            quota_refreshed_at: input.quota_refreshed_at,
            quota_next_refresh_at: input.quota_next_refresh_at,
            expires_at: input.expires_at,
            manual_subscription_expires_at_ms: None,
            manual_subscription_expiry_updated_at_ms: None,
            manual_subscription_expiry_rule: None,
            rate_limited_until: input.rate_limited_until,
            last_refresh_error: input.last_refresh_error,
            refresh_consecutive_failures: 0,
            needs_relogin: false,
            capacity_pool_limits: BTreeMap::new(),
            quota_window_observations: BTreeMap::new(),
            codex_passive_quota: None,
            capability_observations: BTreeMap::new(),
            antigravity_access_generations: BTreeMap::new(),
        };

        if let Some(existing) = self.accounts.iter_mut().find(|item| item.id == account.id) {
            self.account_incarnations
                .entry(account.id.clone())
                .or_insert_with(next_account_incarnation);
            let previous = existing.clone();
            if account.provider_type == ProviderType::ClaudeOAuth {
                if previous.provider_type == ProviderType::ClaudeOAuth
                    && claude_thread_credential_fingerprint(&previous)
                        == claude_thread_credential_fingerprint(&account)
                {
                    self.claude_thread_owner_ids
                        .entry(account.id.clone())
                        .or_insert_with(|| legacy_claude_thread_owner_record(&previous));
                } else {
                    self.claude_thread_owner_ids
                        .insert(account.id.clone(), new_claude_thread_owner_record(&account));
                }
            } else {
                self.claude_thread_owner_ids.remove(&account.id);
            }
            if uses_kiro_prompt_cache_owner(account.provider_type) {
                if account.provider_type == previous.provider_type {
                    self.kiro_prompt_cache_owner_ids
                        .entry(account.id.clone())
                        .or_insert_with(|| legacy_kiro_prompt_cache_owner_id(&previous));
                } else {
                    self.kiro_prompt_cache_owner_ids
                        .insert(account.id.clone(), new_protocol_owner_id());
                }
            } else {
                self.kiro_prompt_cache_owner_ids.remove(&account.id);
            }
            use crate::domain::accounts::subscription_expiry::{
                subscription_expiry_capability, supports_manual_expiry,
            };
            if supports_manual_expiry(subscription_expiry_capability(existing.provider_type))
                && supports_manual_expiry(subscription_expiry_capability(account.provider_type))
            {
                account.manual_subscription_expires_at_ms =
                    existing.manual_subscription_expires_at_ms;
                account.manual_subscription_expiry_updated_at_ms =
                    existing.manual_subscription_expiry_updated_at_ms;
                account.manual_subscription_expiry_rule =
                    existing.manual_subscription_expiry_rule.clone();
            }
            if input.extra_headers.is_none() {
                account.extra_headers = existing.extra_headers.clone();
            }
            if account.provider_type == existing.provider_type {
                account.capacity_pool_limits = existing.capacity_pool_limits.clone();
                account.quota_window_observations = existing.quota_window_observations.clone();
                account.codex_passive_quota = existing.codex_passive_quota.clone();
                account.capability_observations = existing.capability_observations.clone();
                account.antigravity_access_generations =
                    existing.antigravity_access_generations.clone();
            }
            if account.provider_type == ProviderType::CodexOAuth {
                if let Some(profile) = account.profile.as_mut() {
                    preserve_codex_profile_selection(existing.profile.as_ref(), profile);
                }
            } else if account.provider_type == ProviderType::GrokOAuth {
                if let Some(profile) = account.profile.as_mut() {
                    preserve_grok_profile_state(existing.profile.as_ref(), profile);
                }
            }
            advance_account_generations(&previous, &mut account, &mut self.codex_quota_owner_ids);
            *existing = account.clone();
        } else {
            initialize_account_generations(&mut account);
            if account.provider_type == ProviderType::CodexOAuth {
                self.codex_quota_owner_ids
                    .insert(account.id.clone(), new_protocol_owner_id());
            }
            self.account_incarnations
                .insert(account.id.clone(), next_account_incarnation());
            if account.provider_type == ProviderType::ClaudeOAuth {
                self.claude_thread_owner_ids
                    .insert(account.id.clone(), new_claude_thread_owner_record(&account));
            }
            if uses_kiro_prompt_cache_owner(account.provider_type) {
                self.kiro_prompt_cache_owner_ids
                    .insert(account.id.clone(), new_protocol_owner_id());
            }
            self.accounts.push(account.clone());
        }

        if self
            .buddy_checkins
            .get(&account.id)
            .is_some_and(|r| !r.matches(&account))
        {
            self.buddy_checkins.remove(&account.id);
        }
        if let Some(record) = self.buddy_checkins.get_mut(&account.id) {
            record.authentication_recovered();
        }
        account
    }

    pub fn set_manual_subscription_expiry(
        &mut self,
        account_id: &str,
        expires_at_ms: Option<i64>,
        updated_at_ms: i64,
    ) -> Result<Account, ManualSubscriptionExpiryError> {
        use crate::domain::accounts::subscription_expiry::{
            subscription_expiry_capability, supports_manual_expiry,
        };

        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)
            .ok_or_else(|| ManualSubscriptionExpiryError::NotFound(account_id.to_string()))?;
        if !supports_manual_expiry(subscription_expiry_capability(account.provider_type)) {
            return Err(ManualSubscriptionExpiryError::Unsupported(
                account.provider_type,
            ));
        }
        if expires_at_ms.is_some_and(|value| value <= 0) || updated_at_ms < 0 {
            return Err(ManualSubscriptionExpiryError::InvalidTimestamp);
        }

        account.manual_subscription_expires_at_ms = expires_at_ms;
        account.manual_subscription_expiry_updated_at_ms = Some(updated_at_ms);
        account.manual_subscription_expiry_rule = None;
        Ok(account.clone())
    }

    pub fn set_subscription_expiry_rule(
        &mut self,
        account_id: &str,
        draft: Option<SubscriptionExpiryRuleDraft>,
        updated_at_ms: i64,
    ) -> Result<Account, ManualSubscriptionExpiryError> {
        use crate::domain::accounts::subscription_expiry::{
            subscription_expiry_capability, supports_manual_expiry,
        };

        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)
            .ok_or_else(|| ManualSubscriptionExpiryError::NotFound(account_id.to_string()))?;
        if !supports_manual_expiry(subscription_expiry_capability(account.provider_type)) {
            return Err(ManualSubscriptionExpiryError::Unsupported(
                account.provider_type,
            ));
        }
        let rule = draft
            .map(|draft| draft.into_rule(updated_at_ms))
            .transpose()
            .map_err(|error| ManualSubscriptionExpiryError::InvalidRule(error.to_string()))?;

        account.manual_subscription_expiry_rule = rule;
        account.manual_subscription_expires_at_ms = None;
        account.manual_subscription_expiry_updated_at_ms = None;
        Ok(account.clone())
    }

    pub fn find_for_provider(
        &self,
        provider_type: ProviderType,
        account_id: Option<&str>,
    ) -> Option<&Account> {
        if let Some(account_id) = account_id {
            return self
                .accounts
                .iter()
                .find(|item| item.id == account_id && item.provider_type == provider_type);
        }

        self.accounts
            .iter()
            .find(|item| item.provider_type == provider_type)
    }

    pub fn codex_account_id_for_verified_subject(&self, subject: &str) -> Option<&str> {
        let subject = subject.trim();
        if subject.is_empty() {
            return None;
        }
        self.accounts
            .iter()
            .find(|account| {
                account.provider_type == ProviderType::CodexOAuth
                    && account
                        .profile
                        .as_ref()
                        .and_then(|profile| profile.pointer("/verifiedOpenAiClaims/subject"))
                        .and_then(Value::as_str)
                        .is_some_and(|candidate| candidate.trim() == subject)
            })
            .map(|account| account.id.as_str())
    }

    pub fn codebuddy_account_id_for_stable_identity(
        &self,
        site: crate::domain::codebuddy::CodeBuddySite,
        uid: &str,
        enterprise_id: &str,
    ) -> Option<&str> {
        self.buddy_account_id_for_stable_identity(
            ProviderType::CodeBuddyOAuth,
            site,
            uid,
            enterprise_id,
        )
    }

    pub fn buddy_account_id_for_stable_identity(
        &self,
        provider_type: ProviderType,
        site: crate::domain::codebuddy::CodeBuddySite,
        uid: &str,
        enterprise_id: &str,
    ) -> Option<&str> {
        let uid = uid.trim();
        let enterprise_id = enterprise_id.trim();
        if uid.is_empty() {
            return None;
        }
        self.accounts
            .iter()
            .find(|account| {
                if account.provider_type != provider_type {
                    return false;
                }
                crate::domain::codebuddy::CodeBuddyAccountProfile::parse_for(
                    account.provider_type,
                    account.profile.as_ref(),
                )
                .ok()
                .is_some_and(|profile| {
                    profile.site == site
                        && profile.uid.trim() == uid
                        && profile.enterprise_id.trim() == enterprise_id
                })
            })
            .map(|account| account.id.as_str())
    }

    pub fn refresh_token_owner(
        &self,
        provider_type: ProviderType,
        refresh_token: &str,
        except_account_id: Option<&str>,
    ) -> Option<&Account> {
        let fingerprint = refresh_token_fingerprint(refresh_token)?;
        self.accounts.iter().find(|account| {
            (account.provider_type == provider_type
                || (account.provider_type.is_buddy_oauth() && provider_type.is_buddy_oauth()))
                && except_account_id != Some(account.id.as_str())
                && account
                    .refresh_token
                    .as_deref()
                    .and_then(refresh_token_fingerprint)
                    .is_some_and(|candidate| candidate == fingerprint)
        })
    }

    pub fn select_codex_workspace(
        &mut self,
        account_id: &str,
        workspace_id: &str,
    ) -> Result<Account, String> {
        let account = self
            .accounts
            .iter_mut()
            .find(|account| {
                account.id == account_id && account.provider_type == ProviderType::CodexOAuth
            })
            .ok_or_else(|| "codex account not found".to_string())?;
        let previous = account.clone();
        let workspace_id = workspace_id.trim();
        let options = codex_workspace_options(account);
        let selected = options
            .iter()
            .find(|workspace| workspace.id == workspace_id)
            .ok_or_else(|| {
                "workspace is not present in verified OpenAI workspace evidence".to_string()
            })?;
        let selection_changed =
            effective_codex_workspace_id(account).as_deref() != Some(selected.id.as_str());
        let mut profile = account
            .profile
            .take()
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Map::new()));
        if let Some(object) = profile.as_object_mut() {
            object.insert(
                "selectedChatgptAccountId".to_string(),
                Value::String(selected.id.clone()),
            );
            object.insert(
                "selectedWorkspace".to_string(),
                serde_json::to_value(selected).unwrap_or(Value::Null),
            );
        }
        account.profile = Some(profile);
        if selection_changed {
            // Codex quota and reset-credit snapshots are scoped by
            // ChatGPT-Account-Id. Never carry a workspace A snapshot into
            // workspace B while the fresh details request is unavailable.
            account.subscription_level = None;
            account.entitlement_status = None;
            account.quota_percent = None;
            account.quota = None;
            account.quota_refreshed_at = None;
            account.quota_next_refresh_at = None;
            account.rate_limited_until = None;
            account.last_refresh_error = None;
            if let Some(raw) = account.raw.as_mut().and_then(Value::as_object_mut) {
                for key in [
                    "bankedReset",
                    "banked_reset",
                    "codexBankedReset",
                    "codex_banked_reset",
                    "rateLimitResetCredits",
                    "rate_limit_reset_credits",
                ] {
                    raw.remove(key);
                }
            }
        }
        advance_account_generations(&previous, account, &mut self.codex_quota_owner_ids);
        Ok(account.clone())
    }

    pub fn delete(&mut self, account_id: &str) -> bool {
        let before = self.accounts.len();
        self.accounts.retain(|item| item.id != account_id);
        let deleted = self.accounts.len() != before;
        if deleted {
            self.account_incarnations.remove(account_id);
            self.codex_quota_owner_ids.remove(account_id);
            self.claude_thread_owner_ids.remove(account_id);
            self.kiro_prompt_cache_owner_ids.remove(account_id);
            self.buddy_checkins.remove(account_id);
        }
        if deleted && self.active_codex_oauth_account_id.as_deref() == Some(account_id) {
            self.active_codex_oauth_account_id = None;
        }
        deleted
    }

    pub(crate) fn account_incarnation(&self, account_id: &str) -> Option<u64> {
        self.account_incarnations.get(account_id).copied()
    }

    pub(crate) fn claude_thread_owner_id(&self, account_id: &str) -> Option<&str> {
        let account = self.accounts.iter().find(|account| {
            account.id == account_id && account.provider_type == ProviderType::ClaudeOAuth
        })?;
        let (owner, fingerprint) = self
            .claude_thread_owner_ids
            .get(account_id)?
            .split_once(':')?;
        (fingerprint == claude_thread_credential_fingerprint(account)).then_some(owner)
    }

    pub(crate) fn kiro_prompt_cache_owner_id(&self, account_id: &str) -> Option<&str> {
        self.kiro_prompt_cache_owner_ids
            .get(account_id)
            .map(String::as_str)
    }

    pub fn refresh_status(&mut self, account_id: &str, now_ms: i64) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        let previous = account.clone();
        if account
            .expires_at
            .is_some_and(|expires_at| expires_at <= now_ms)
        {
            account.access_token = None;
            account.last_refresh_error = Some(
                if oauth_provider_spec(account.provider_type)
                    .is_some_and(|spec| spec.server_native_refresh_enabled())
                {
                    "access token expired; refreshToken is required for server-native refresh"
                } else {
                    "access token expired; provider refresh flow is not enabled"
                }
                .to_string(),
            );
        }
        advance_account_generations(&previous, account, &mut self.codex_quota_owner_ids);
        Some(account.clone())
    }

    pub fn mark_refresh_success(
        &mut self,
        account_id: &str,
        update: AccountRefreshUpdate,
    ) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        let previous = account.clone();
        if let Some(value) = update.email {
            account.email = Some(value);
        }
        if let Some(value) = update.access_token {
            account.access_token = Some(value);
        }
        if let Some(value) = update.refresh_token {
            account.refresh_token = Some(value);
        }
        if let Some(value) = update.id_token {
            account.id_token = Some(value);
        }
        if let Some(value) = update.token_type {
            account.token_type = Some(value);
        }
        if let Some(value) = update.scopes {
            account.scopes = value;
        }
        if let Some(mut value) = update.profile {
            match account.provider_type {
                ProviderType::CodexOAuth => {
                    preserve_codex_profile_state(account.profile.as_ref(), &mut value)
                }
                ProviderType::GrokOAuth => {
                    preserve_grok_profile_state(account.profile.as_ref(), &mut value)
                }
                _ => {}
            }
            account.profile = Some(value);
        }
        if let Some(value) = update.raw {
            account.raw = Some(value);
        }
        if update.clear_subscription_level {
            account.subscription_level = None;
        }
        if let Some(value) =
            normalized_account_subscription_level(account.provider_type, update.subscription_level)
        {
            account.subscription_level = Some(value);
        }
        if let Some(value) = update.entitlement_status {
            account.entitlement_status = Some(value);
        }
        let qoder_quota_snapshot =
            account.provider_type == ProviderType::QoderCosy && update.quota.is_some();
        if qoder_quota_snapshot
            || (matches!(
                account.provider_type,
                ProviderType::ClaudeOAuth
                    | ProviderType::GitHubCopilot
                    | ProviderType::AntigravityOAuth
            ) && update.quota.as_ref().is_some_and(|quota| quota.success))
            || update.quota_percent.is_some()
        {
            account.quota_percent = update.quota_percent;
        }
        if let Some(value) = update.quota {
            account.quota = Some(value);
        }
        if let Some(value) = update.quota_refreshed_at {
            account.quota_refreshed_at = Some(value);
        }
        if let Some(value) = update.quota_next_refresh_at {
            account.quota_next_refresh_at = Some(value);
        }
        if let Some(value) = update.expires_at {
            account.expires_at = Some(value);
        }
        if update
            .clear_rate_limited_until_if
            .is_some_and(|expected| account.rate_limited_until == Some(expected))
        {
            account.rate_limited_until = None;
        }
        if let Some(value) = update.rate_limited_until {
            account.rate_limited_until = Some(if qoder_quota_snapshot {
                account.rate_limited_until.unwrap_or(value).max(value)
            } else {
                value
            });
        }
        account.last_refresh_error = update.last_refresh_error;
        advance_account_generations(&previous, account, &mut self.codex_quota_owner_ids);
        record_observation_drafts(account, update.capability_observations);
        let account = account.clone();
        if account.provider_type == ProviderType::ClaudeOAuth {
            let previous_record = self
                .claude_thread_owner_ids
                .get(account_id)
                .cloned()
                .unwrap_or_else(|| legacy_claude_thread_owner_record(&previous));
            let record = if let Some((owner, _)) =
                previous_record.split_once(':').filter(|(_, fingerprint)| {
                    *fingerprint == claude_thread_credential_fingerprint(&previous)
                }) {
                claude_thread_owner_record(&account, owner)
            } else {
                new_claude_thread_owner_record(&account)
            };
            self.claude_thread_owner_ids
                .insert(account_id.to_string(), record);
        }
        if self
            .buddy_checkins
            .get(account_id)
            .is_some_and(|r| !r.matches(&account))
        {
            self.buddy_checkins.remove(account_id);
        }
        Some(account)
    }

    pub fn mark_rate_limited_until(
        &mut self,
        account_id: &str,
        rate_limited_until: i64,
    ) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        let extends_cooldown = account
            .rate_limited_until
            .is_none_or(|current| rate_limited_until >= current);
        if extends_cooldown {
            account.rate_limited_until = Some(rate_limited_until);
        }
        Some(account.clone())
    }

    pub fn mark_capacity_pool_limit(
        &mut self,
        account_id: &str,
        capacity_pool: &str,
        limit: AccountCapacityPoolLimit,
    ) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        if limit.auth_identity_generation != account.auth_identity_generation {
            return None;
        }
        let should_replace =
            account
                .capacity_pool_limits
                .get(capacity_pool)
                .is_none_or(|current| {
                    current.auth_identity_generation != limit.auth_identity_generation
                        || limit.observed_at_ms > current.observed_at_ms
                        || (limit.observed_at_ms == current.observed_at_ms
                            && limit.until_ms >= current.until_ms)
                });
        if should_replace {
            account
                .capacity_pool_limits
                .insert(capacity_pool.to_string(), limit);
        }
        Some(account.clone())
    }

    pub fn record_quota_window_observations(
        &mut self,
        account_id: &str,
        provider_type: ProviderType,
        auth_identity_generation: u64,
        observations: impl IntoIterator<Item = AccountQuotaWindowObservationDraft>,
        now_ms: i64,
    ) -> Option<(Account, bool)> {
        if provider_type != ProviderType::ClaudeOAuth {
            return None;
        }
        let account = self.accounts.iter_mut().find(|account| {
            account.id == account_id
                && account.provider_type == provider_type
                && account.auth_identity_generation == auth_identity_generation
        })?;

        let previous_len = account.quota_window_observations.len();
        account
            .quota_window_observations
            .retain(|tier_name, observation| {
                claude_quota_window_observation_is_active(
                    tier_name,
                    observation,
                    auth_identity_generation,
                    now_ms,
                )
            });
        let mut changed = account.quota_window_observations.len() != previous_len;

        for draft in observations {
            let Some(source) = claude_quota_observation_source(draft.tier_name) else {
                continue;
            };
            if draft.observed_at_ms <= 0
                || draft.observed_at_ms
                    > now_ms.saturating_add(CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS)
                || draft
                    .utilization
                    .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
            {
                continue;
            }
            let max_future_ms = match draft.tier_name {
                CLAUDE_FIVE_HOUR_QUOTA_TIER => CLAUDE_FIVE_HOUR_OBSERVATION_MAX_FUTURE_MS,
                CLAUDE_SEVEN_DAY_QUOTA_TIER | CLAUDE_FABLE_QUOTA_TIER => {
                    CLAUDE_WEEKLY_OBSERVATION_MAX_FUTURE_MS
                }
                _ => continue,
            };
            let resets_at_ms = draft.resets_at_ms.filter(|reset| {
                *reset > now_ms.max(draft.observed_at_ms)
                    && *reset
                        <= draft
                            .observed_at_ms
                            .saturating_add(max_future_ms)
                            .saturating_add(CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS)
            });
            if draft.utilization.is_none() && resets_at_ms.is_none() {
                continue;
            }

            let current = account
                .quota_window_observations
                .get(draft.tier_name)
                .cloned();
            if current
                .as_ref()
                .is_some_and(|current| draft.observed_at_ms < current.observed_at_ms)
            {
                continue;
            }
            let retained_reset = resets_at_ms.or_else(|| {
                current
                    .as_ref()
                    .and_then(|current| current.resets_at_ms)
                    .filter(|reset| *reset > now_ms)
            });
            let same_window = current
                .as_ref()
                .is_some_and(|current| current.resets_at_ms == retained_reset);
            let utilization = draft.utilization.or_else(|| {
                same_window
                    .then(|| current.as_ref().and_then(|current| current.utilization))
                    .flatten()
            });
            let fable_entitlement_evidence = draft.fable_entitlement_evidence.or_else(|| {
                same_window
                    .then(|| {
                        current
                            .as_ref()
                            .and_then(|current| current.fable_entitlement_evidence)
                    })
                    .flatten()
            });
            let observation = AccountQuotaWindowObservation {
                utilization,
                resets_at_ms: retained_reset,
                observed_at_ms: draft.observed_at_ms,
                auth_identity_generation,
                source: source.to_string(),
                fable_entitlement_evidence,
            };
            let semantic_match = current.as_ref().is_some_and(|current| {
                current.utilization == observation.utilization
                    && current.resets_at_ms == observation.resets_at_ms
                    && current.auth_identity_generation == observation.auth_identity_generation
                    && current.source == observation.source
                    && current.fable_entitlement_evidence == observation.fable_entitlement_evidence
            });
            let renew_without_reset = semantic_match
                && observation.resets_at_ms.is_none()
                && current.as_ref().is_some_and(|current| {
                    draft.observed_at_ms.saturating_sub(current.observed_at_ms)
                        >= CLAUDE_QUOTA_OBSERVATION_NO_RESET_TTL_MS / 2
                });
            if semantic_match && !renew_without_reset {
                continue;
            }
            account
                .quota_window_observations
                .insert(draft.tier_name.to_string(), observation);
            changed = true;
        }

        Some((account.clone(), changed))
    }

    pub fn update_entitlement_snapshot(
        &mut self,
        account_id: &str,
        subscription_level: Option<String>,
        entitlement_status: Option<String>,
        updated_at_ms: i64,
    ) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        let subscription_level =
            normalized_account_subscription_level(account.provider_type, subscription_level);
        if let Some(value) = subscription_level.as_ref() {
            account.subscription_level = Some(value.clone());
        }
        if let Some(value) = entitlement_status.as_ref() {
            account.entitlement_status = Some(value.clone());
        }
        if subscription_level.is_some() || entitlement_status.is_some() {
            let mut profile = account
                .profile
                .take()
                .filter(Value::is_object)
                .unwrap_or_else(|| Value::Object(Map::new()));
            if let Some(object) = profile.as_object_mut() {
                if let Some(value) = subscription_level {
                    object.insert("tier".to_string(), Value::String(value.clone()));
                    object.insert("subscriptionTier".to_string(), Value::String(value));
                }
                if let Some(value) = entitlement_status {
                    object.insert(
                        "entitlementStatus".to_string(),
                        Value::String(value.clone()),
                    );
                    object.insert("entitlement_status".to_string(), Value::String(value));
                }
                object.insert(
                    "entitlementUpdatedAtMs".to_string(),
                    Value::Number(updated_at_ms.into()),
                );
            }
            account.profile = Some(profile);
        }
        Some(account.clone())
    }

    pub fn record_grok_capability_evidence(
        &mut self,
        account_id: &str,
        capability: GrokAccountCapability,
        source: &str,
        observed_at_ms: i64,
    ) -> bool {
        self.record_grok_capability_observation(
            account_id,
            capability,
            AccountCapabilityObservationState::Supported,
            source,
            None,
            observed_at_ms,
        )
    }

    pub fn record_grok_capability_observation(
        &mut self,
        account_id: &str,
        capability: GrokAccountCapability,
        state: AccountCapabilityObservationState,
        source: &str,
        reason: Option<&str>,
        observed_at_ms: i64,
    ) -> bool {
        let Some(account) = self.accounts.iter_mut().find(|account| {
            account.id == account_id && account.provider_type == ProviderType::GrokOAuth
        }) else {
            return false;
        };
        record_observation_drafts(
            account,
            [AccountCapabilityObservationDraft::grok_feature(
                capability.as_str(),
                state,
                source,
                reason,
                observed_at_ms,
            )],
        ) > 0
    }

    pub fn record_account_capability_observations(
        &mut self,
        account_id: &str,
        drafts: impl IntoIterator<Item = AccountCapabilityObservationDraft>,
    ) -> bool {
        let Some(account) = self
            .accounts
            .iter_mut()
            .find(|account| account.id == account_id)
        else {
            return false;
        };
        record_observation_drafts(account, drafts) > 0
    }

    pub fn mark_refresh_failure(&mut self, account_id: &str, error: String) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        account.last_refresh_error = Some(error);
        Some(account.clone())
    }

    pub fn mark_native_refresh_success(
        &mut self,
        account_id: &str,
        update: AccountRefreshUpdate,
    ) -> Option<Account> {
        self.mark_refresh_success(account_id, update)?;
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        account.refresh_consecutive_failures = 0;
        account.needs_relogin = false;
        let account = account.clone();
        if let Some(record) = self.buddy_checkins.get_mut(account_id) {
            record.authentication_recovered();
        }
        Some(account)
    }

    pub fn mark_native_refresh_failure(
        &mut self,
        account_id: &str,
        error: String,
        kind: OAuthErrorKind,
    ) -> Option<Account> {
        let immediate_relogin = kind == OAuthErrorKind::InvalidGrant
            && invalid_grant_requires_immediate_relogin(&error);
        self.mark_native_refresh_failure_with_relogin_hint(
            account_id,
            error,
            kind,
            immediate_relogin,
        )
    }

    pub fn mark_native_refresh_failure_with_relogin_hint(
        &mut self,
        account_id: &str,
        error: String,
        kind: OAuthErrorKind,
        immediate_relogin: bool,
    ) -> Option<Account> {
        self.mark_native_refresh_failure_with_threshold(
            account_id,
            error,
            kind,
            native_refresh_failure_threshold(),
            immediate_relogin,
        )
    }

    fn mark_native_refresh_failure_with_threshold(
        &mut self,
        account_id: &str,
        error: String,
        kind: OAuthErrorKind,
        threshold: u32,
        immediate_relogin: bool,
    ) -> Option<Account> {
        let account = self
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)?;
        account.last_refresh_error = Some(error);
        if kind == OAuthErrorKind::InvalidGrant {
            account.refresh_consecutive_failures =
                account.refresh_consecutive_failures.saturating_add(1);
        }
        if immediate_relogin
            || (kind == OAuthErrorKind::InvalidGrant
                && account.refresh_consecutive_failures >= threshold.max(1))
        {
            account.needs_relogin = true;
        }
        Some(account.clone())
    }
}

const fn initial_auth_identity_generation() -> u64 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AccountAuthIdentitySnapshot {
    provider_type: ProviderType,
    principal: Option<AccountPrincipal>,
    kiro_evidence: Option<KiroIdentityEvidence>,
    codex_workspace_id: Option<String>,
    qoder_identity: Option<QoderIdentityEvidence>,
    codebuddy_identity: Option<CodeBuddyIdentityEvidence>,
    trae_identity: Option<TraeIdentityEvidence>,
    fallback_email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AccountPrincipal {
    kind: &'static str,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KiroIdentityEvidence {
    subject: Option<String>,
    user_id: Option<String>,
    upstream_account_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QoderIdentityEvidence {
    site: String,
    credential_rail: String,
    uid: String,
    aid: String,
    organization_id: String,
    machine_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CodeBuddyIdentityEvidence {
    site: String,
    uid: String,
    enterprise_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TraeIdentityEvidence {
    device_proof_key_fingerprint: Option<[u8; 32]>,
    uid: String,
    enterprise_id: String,
    machine_id: String,
    device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AccountTokenSnapshot {
    access_token: Option<String>,
    refresh_token: Option<String>,
    id_token: Option<String>,
    token_type: Option<String>,
    api_key: Option<String>,
    extra_headers: BTreeMap<String, String>,
    expires_at: Option<i64>,
    nested_secret_fingerprint: Option<[u8; 32]>,
}

impl AccountTokenSnapshot {
    fn has_material(&self) -> bool {
        self.access_token.is_some()
            || self.refresh_token.is_some()
            || self.id_token.is_some()
            || self.api_key.is_some()
            || !self.extra_headers.is_empty()
            || self.nested_secret_fingerprint.is_some()
    }
}

fn initialize_account_generations(account: &mut Account) {
    account.auth_identity_generation = initial_auth_identity_generation();
    account.token_refresh_generation = u64::from(account_token_snapshot(account).has_material());
}

fn advance_account_generations(
    previous: &Account,
    current: &mut Account,
    codex_quota_owners: &mut BTreeMap<String, String>,
) {
    let previous_identity = account_auth_identity_snapshot(previous);
    let current_identity = account_auth_identity_snapshot(current);
    let previous_token = account_token_snapshot(previous);
    let current_token = account_token_snapshot(current);

    current.auth_identity_generation = previous.auth_identity_generation.max(1);
    current.token_refresh_generation = previous.token_refresh_generation;
    if account_auth_identity_changed(&previous_identity, &current_identity) {
        current.auth_identity_generation = current.auth_identity_generation.saturating_add(1);
        if current.provider_type == ProviderType::CodexOAuth {
            codex_quota_owners.insert(current.id.clone(), new_protocol_owner_id());
        } else if previous.provider_type == ProviderType::CodexOAuth {
            codex_quota_owners.remove(&current.id);
        }
        current.capacity_pool_limits.clear();
        current.quota_window_observations.clear();
        current.codex_passive_quota = None;
    }
    if previous_token != current_token {
        current.token_refresh_generation = current.token_refresh_generation.saturating_add(1);
    }
}

fn account_auth_identity_snapshot(account: &Account) -> AccountAuthIdentitySnapshot {
    AccountAuthIdentitySnapshot {
        provider_type: account.provider_type,
        principal: strongest_account_principal(account),
        kiro_evidence: (account.provider_type == ProviderType::KiroOAuth)
            .then(|| kiro_identity_evidence(account))
            .flatten(),
        codex_workspace_id: (account.provider_type == ProviderType::CodexOAuth)
            .then(|| effective_codex_workspace_id(account))
            .flatten(),
        qoder_identity: (account.provider_type == ProviderType::QoderCosy)
            .then(|| qoder_identity_evidence(account))
            .flatten(),
        codebuddy_identity: account
            .provider_type
            .is_buddy_oauth()
            .then(|| codebuddy_identity_evidence(account))
            .flatten(),
        trae_identity: (account.provider_type.is_trae())
            .then(|| trae_identity_evidence(account))
            .flatten(),
        fallback_email: normalized_identity_email(account.email.as_deref()),
    }
}

fn account_auth_identity_changed(
    previous: &AccountAuthIdentitySnapshot,
    current: &AccountAuthIdentitySnapshot,
) -> bool {
    if previous.provider_type != current.provider_type {
        return true;
    }
    if previous.provider_type == ProviderType::CodexOAuth
        && previous.codex_workspace_id != current.codex_workspace_id
    {
        return true;
    }
    if previous.provider_type == ProviderType::KiroOAuth {
        return match (&previous.kiro_evidence, &current.kiro_evidence) {
            (Some(previous), Some(current)) => kiro_identity_evidence_replaced(previous, current),
            (None, None) => previous.fallback_email != current.fallback_email,
            (None, Some(_)) => matches!(
                (&previous.fallback_email, &current.fallback_email),
                (Some(previous), Some(current)) if previous != current
            ),
            (Some(_), None) => true,
        };
    }
    if previous.provider_type == ProviderType::QoderCosy {
        return match (&previous.qoder_identity, &current.qoder_identity) {
            (Some(previous), Some(current)) => previous != current,
            (None, None) => previous.fallback_email != current.fallback_email,
            (None, Some(_)) => matches!(
                (&previous.fallback_email, &current.fallback_email),
                (Some(previous), Some(current)) if previous != current
            ),
            (Some(_), None) => true,
        };
    }
    if previous.provider_type.is_buddy_oauth() {
        return managed_profile_identity_changed(
            &previous.codebuddy_identity,
            &current.codebuddy_identity,
            &previous.fallback_email,
            &current.fallback_email,
        );
    }
    if previous.provider_type.is_trae() {
        return managed_profile_identity_changed(
            &previous.trae_identity,
            &current.trae_identity,
            &previous.fallback_email,
            &current.fallback_email,
        );
    }
    match (&previous.principal, &current.principal) {
        (Some(previous), Some(current)) => previous != current,
        (None, None) => previous.fallback_email != current.fallback_email,
        (None, Some(_)) => matches!(
            (&previous.fallback_email, &current.fallback_email),
            (Some(previous), Some(current)) if previous != current
        ),
        (Some(_), None) => true,
    }
}

pub fn account_refresh_replaces_auth_identity(
    account: &Account,
    update: &AccountRefreshUpdate,
) -> bool {
    let previous = account_auth_identity_snapshot(account);
    let mut candidate_store = AccountStore {
        accounts: vec![account.clone()],
        ..AccountStore::default()
    };
    let candidate = candidate_store
        .mark_refresh_success(&account.id, update.clone())
        .expect("candidate refresh account exists");
    let candidate = account_auth_identity_snapshot(&candidate);

    if previous.provider_type != candidate.provider_type {
        return true;
    }
    if previous.provider_type == ProviderType::KiroOAuth {
        return match (&previous.kiro_evidence, &candidate.kiro_evidence) {
            (Some(previous), Some(candidate)) => {
                kiro_identity_evidence_replaced(previous, candidate)
            }
            (None, None) => {
                identity_component_replaced(&previous.fallback_email, &candidate.fallback_email)
            }
            (None, Some(_)) => false,
            (Some(_), None) => true,
        };
    }
    if previous.provider_type == ProviderType::QoderCosy {
        return match (&previous.qoder_identity, &candidate.qoder_identity) {
            (Some(previous), Some(candidate)) => previous != candidate,
            (None, None) => {
                identity_component_replaced(&previous.fallback_email, &candidate.fallback_email)
            }
            (None, Some(_)) => false,
            (Some(_), None) => true,
        };
    }
    if previous.provider_type.is_buddy_oauth() {
        return managed_refresh_profile_identity_replaced(
            &previous.codebuddy_identity,
            &candidate.codebuddy_identity,
            &previous.fallback_email,
            &candidate.fallback_email,
        );
    }
    if previous.provider_type.is_trae() {
        return managed_refresh_profile_identity_replaced(
            &previous.trae_identity,
            &candidate.trae_identity,
            &previous.fallback_email,
            &candidate.fallback_email,
        );
    }
    if identity_component_replaced(&previous.principal, &candidate.principal) {
        return true;
    }
    if previous.provider_type == ProviderType::CodexOAuth
        && identity_component_replaced(&previous.codex_workspace_id, &candidate.codex_workspace_id)
    {
        return true;
    }
    previous.principal.is_none()
        && candidate.principal.is_none()
        && identity_component_replaced(&previous.fallback_email, &candidate.fallback_email)
}

fn identity_component_replaced<T: PartialEq>(previous: &Option<T>, candidate: &Option<T>) -> bool {
    match (previous, candidate) {
        (Some(previous), Some(candidate)) => previous != candidate,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn managed_profile_identity_changed<T: PartialEq>(
    previous: &Option<T>,
    current: &Option<T>,
    previous_email: &Option<String>,
    current_email: &Option<String>,
) -> bool {
    match (previous, current) {
        (Some(previous), Some(current)) => previous != current,
        (None, None) => previous_email != current_email,
        (None, Some(_)) => matches!(
            (previous_email, current_email),
            (Some(previous), Some(current)) if previous != current
        ),
        (Some(_), None) => true,
    }
}

fn managed_refresh_profile_identity_replaced<T: PartialEq>(
    previous: &Option<T>,
    candidate: &Option<T>,
    previous_email: &Option<String>,
    candidate_email: &Option<String>,
) -> bool {
    match (previous, candidate) {
        (Some(previous), Some(candidate)) => previous != candidate,
        (None, None) => identity_component_replaced(previous_email, candidate_email),
        (None, Some(_)) => false,
        (Some(_), None) => true,
    }
}

fn strongest_account_principal(account: &Account) -> Option<AccountPrincipal> {
    if account.provider_type == ProviderType::CursorOAuth {
        if let Some(value) =
            crate::domain::accounts::cursor_import::cursor_subject_from_account(account)
        {
            return Some(AccountPrincipal {
                kind: "cursor_subject",
                value,
            });
        }
    }
    if account.provider_type == ProviderType::CodexOAuth {
        if let Some(value) = verified_openai_subject(account) {
            return Some(AccountPrincipal {
                kind: "openai_subject",
                value,
            });
        }
    }
    if account.provider_type == ProviderType::GrokOAuth {
        return verified_grok_subject(account).map(|value| AccountPrincipal {
            kind: "xai_subject",
            value,
        });
    }
    if account.provider_type == ProviderType::ClaudeOAuth {
        if let Some(value) = claude_account_uuid(account) {
            return Some(AccountPrincipal {
                kind: "claude_account_uuid",
                value,
            });
        }
    }
    if account.provider_type == ProviderType::KiroOAuth {
        return strongest_kiro_principal(account);
    }

    const PRINCIPAL_FIELDS: &[(&str, &[&str])] = &[
        ("subject", &["/sub"]),
        ("user_id", &["/userId", "/user_id"]),
        ("account_id", &["/accountId", "/account_id"]),
        ("profile_arn", &["/profileArn"]),
        ("login", &["/login"]),
        ("username", &["/username"]),
        (
            "organization_id",
            &[
                "/organizationId",
                "/organization_id",
                "/organizationUUID",
                "/organization_uuid",
                "/organization/uuid",
            ],
        ),
    ];
    for (kind, pointers) in PRINCIPAL_FIELDS {
        if let Some(value) = account_principal_value(account, pointers) {
            if account.provider_type == ProviderType::ClaudeOAuth
                && *kind == "account_id"
                && normalized_identity_email(account.email.as_deref())
                    .is_some_and(|email| email.eq_ignore_ascii_case(&value))
            {
                continue;
            }
            return Some(AccountPrincipal { kind, value });
        }
    }
    None
}

fn strongest_kiro_principal(account: &Account) -> Option<AccountPrincipal> {
    let evidence = kiro_identity_evidence(account)?;
    if let Some(value) = evidence.subject {
        return Some(AccountPrincipal {
            kind: "kiro_subject",
            value,
        });
    }
    if let Some(value) = evidence.user_id {
        return Some(AccountPrincipal {
            kind: "kiro_user_id",
            value,
        });
    }
    evidence.upstream_account_id.map(|value| AccountPrincipal {
        kind: "kiro_account_id",
        value,
    })
}

fn qoder_identity_evidence(account: &Account) -> Option<QoderIdentityEvidence> {
    let profile =
        crate::domain::qoder::QoderAccountProfile::parse(account.profile.as_ref()).ok()?;
    let [site, credential_rail, uid, aid, organization_id, machine_id] =
        profile.stable_identity_components();
    Some(QoderIdentityEvidence {
        site: site.to_string(),
        credential_rail: credential_rail.to_string(),
        uid: uid.to_string(),
        aid: aid.to_string(),
        organization_id: organization_id.to_string(),
        machine_id: machine_id.to_string(),
    })
}

fn codebuddy_identity_evidence(account: &Account) -> Option<CodeBuddyIdentityEvidence> {
    let profile = crate::domain::codebuddy::CodeBuddyAccountProfile::parse_for(
        account.provider_type,
        account.profile.as_ref(),
    )
    .ok()?;
    let [site, uid, enterprise_id] = profile.stable_identity_components();
    Some(CodeBuddyIdentityEvidence {
        site: site.to_string(),
        uid: uid.to_string(),
        enterprise_id: enterprise_id.to_string(),
    })
}

fn trae_identity_evidence(account: &Account) -> Option<TraeIdentityEvidence> {
    let profile = crate::domain::trae::TraeAccountProfile::parse(account.profile.as_ref()).ok()?;
    let [uid, enterprise_id, machine_id, device_id] = profile.stable_identity_components();
    Some(TraeIdentityEvidence {
        device_proof_key_fingerprint: account
            .raw
            .as_ref()
            .and_then(|raw| raw.get("devicePrivateKeyPem"))
            .and_then(Value::as_str)
            .map(|key| {
                use sha2::Digest;
                sha2::Sha256::digest(key.as_bytes()).into()
            }),
        uid: uid.to_string(),
        enterprise_id: enterprise_id.to_string(),
        machine_id: machine_id.to_string(),
        device_id: device_id.to_string(),
    })
}

fn kiro_identity_evidence(account: &Account) -> Option<KiroIdentityEvidence> {
    let evidence = KiroIdentityEvidence {
        subject: account_principal_value(account, &["/tokenResponse/sub", "/sub"]),
        user_id: account_principal_value(
            account,
            &[
                "/tokenResponse/userId",
                "/tokenResponse/user_id",
                "/userId",
                "/user_id",
            ],
        ),
        upstream_account_id: account_principal_value(
            account,
            &[
                "/tokenResponse/accountId",
                "/tokenResponse/account_id",
                "/upstreamAccountId",
                "/upstream_account_id",
            ],
        ),
    };
    (evidence.subject.is_some()
        || evidence.user_id.is_some()
        || evidence.upstream_account_id.is_some())
    .then_some(evidence)
}

fn kiro_identity_evidence_replaced(
    previous: &KiroIdentityEvidence,
    candidate: &KiroIdentityEvidence,
) -> bool {
    if let Some(subject) = previous.subject.as_ref() {
        return candidate.subject.as_ref() != Some(subject);
    }
    if let Some(user_id) = previous.user_id.as_ref() {
        return candidate.user_id.as_ref() != Some(user_id);
    }
    if let Some(account_id) = previous.upstream_account_id.as_ref() {
        return candidate.upstream_account_id.as_ref() != Some(account_id);
    }
    false
}

const CLAUDE_ACCOUNT_UUID_POINTERS: &[&str] = &[
    "/accountUUID",
    "/account_uuid",
    "/account/uuid",
    "/oauth_account/account_uuid",
    "/token/account/uuid",
    "/token/accountUUID",
    "/profile/accountUUID",
    "/profile/account_uuid",
    "/profileRaw/accountUUID",
    "/profileRaw/account_uuid",
    "/profileRaw/account/uuid",
    "/raw/account/uuid",
];

pub fn verified_openai_subject(account: &Account) -> Option<String> {
    (account.provider_type == ProviderType::CodexOAuth)
        .then(|| account_principal_value(account, &["/verifiedOpenAiClaims/subject"]))
        .flatten()
}

pub fn verified_grok_subject(account: &Account) -> Option<String> {
    (account.provider_type == ProviderType::GrokOAuth)
        .then(|| account_principal_value(account, &["/verifiedGrokClaims/subject"]))
        .flatten()
}

pub fn claude_account_uuid(account: &Account) -> Option<String> {
    (account.provider_type == ProviderType::ClaudeOAuth)
        .then(|| account_principal_value(account, CLAUDE_ACCOUNT_UUID_POINTERS))
        .flatten()
        .map(|value| value.to_ascii_lowercase())
}

fn account_principal_value(account: &Account, pointers: &[&str]) -> Option<String> {
    let sources = [account.profile.as_ref(), account.raw.as_ref()];
    pointers.iter().find_map(|pointer| {
        sources
            .iter()
            .filter_map(|source| *source)
            .find_map(|source| source.pointer(pointer).and_then(identity_marker_value))
    })
}

fn normalized_identity_email(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
}

fn identity_marker_value(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => Some(value.trim().to_string()).filter(|value| !value.is_empty()),
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

fn account_token_snapshot(account: &Account) -> AccountTokenSnapshot {
    AccountTokenSnapshot {
        access_token: normalized_secret(account.access_token.as_deref()),
        refresh_token: normalized_secret(account.refresh_token.as_deref()),
        id_token: normalized_secret(account.id_token.as_deref()),
        token_type: account
            .token_type
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase),
        api_key: normalized_secret(account.api_key.as_deref()),
        extra_headers: account
            .extra_headers
            .iter()
            .filter_map(|(name, value)| {
                let value = value.trim();
                (!value.is_empty()).then(|| (name.trim().to_ascii_lowercase(), value.to_string()))
            })
            .collect(),
        expires_at: account.expires_at,
        nested_secret_fingerprint: account.raw.as_ref().and_then(nested_secret_fingerprint),
    }
}

/// Returns true only while the credential state used to start an OAuth refresh is
/// still authoritative. The token values are compared in memory but are never
/// included in diagnostics.
pub fn native_refresh_snapshot_matches(current: &Account, expected: &Account) -> bool {
    current.id == expected.id
        && current.provider_type == expected.provider_type
        && current.auth_identity_generation == expected.auth_identity_generation
        && current.token_refresh_generation == expected.token_refresh_generation
        && account_token_snapshot(current) == account_token_snapshot(expected)
}

fn normalized_secret(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn nested_secret_fingerprint(value: &Value) -> Option<[u8; 32]> {
    let mut secrets = Vec::new();
    collect_nested_secrets(value, "", &mut secrets);
    if secrets.is_empty() {
        return None;
    }
    secrets.sort();
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-account-nested-secret-v1\0");
    for (path, secret) in secrets {
        digest.update(path.as_bytes());
        digest.update([0]);
        digest.update(secret.as_bytes());
        digest.update([0]);
    }
    Some(digest.finalize().into())
}

fn collect_nested_secrets(value: &Value, path: &str, secrets: &mut Vec<(String, String)>) {
    match value {
        Value::Object(object) => {
            let mut fields = object.iter().collect::<Vec<_>>();
            fields.sort_by(|left, right| left.0.cmp(right.0));
            for (field, value) in fields {
                let next_path = format!("{path}/{field}");
                if account_extra_headers_field(field) {
                    if let Some(headers) = value.as_object() {
                        for (name, value) in headers {
                            if let Some(secret) = value.as_str().and_then(|value| {
                                let value = value.trim();
                                (!value.is_empty()).then_some(value)
                            }) {
                                secrets.push((format!("{next_path}/{name}"), secret.to_string()));
                            }
                        }
                    }
                } else if account_secret_field(field) {
                    if let Some(secret) = value.as_str().and_then(|value| {
                        let value = value.trim();
                        (!value.is_empty()).then_some(value)
                    }) {
                        secrets.push((next_path, secret.to_string()));
                    } else {
                        collect_nested_secrets(value, &next_path, secrets);
                    }
                } else {
                    collect_nested_secrets(value, &next_path, secrets);
                }
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                collect_nested_secrets(value, &format!("{path}/{index}"), secrets);
            }
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualSubscriptionExpiryError {
    NotFound(String),
    Unsupported(ProviderType),
    InvalidTimestamp,
    InvalidRule(String),
}

impl std::fmt::Display for ManualSubscriptionExpiryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(account_id) => write!(formatter, "account not found: {account_id}"),
            Self::Unsupported(provider_type) => write!(
                formatter,
                "manual subscription expiry is not supported for {} accounts",
                provider_type.as_str()
            ),
            Self::InvalidTimestamp => {
                formatter.write_str("subscription expiry timestamp must be after the Unix epoch")
            }
            Self::InvalidRule(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ManualSubscriptionExpiryError {}

pub fn selected_codex_workspace_id(account: &Account) -> Option<String> {
    let selected = account
        .profile
        .as_ref()
        .and_then(|value| value.get("selectedChatgptAccountId"))
        .or_else(|| {
            account
                .raw
                .as_ref()
                .and_then(|value| value.get("selectedChatgptAccountId"))
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)?;
    codex_workspace_options(account)
        .iter()
        .any(|workspace| workspace.id == selected)
        .then_some(selected)
}

pub fn effective_codex_workspace_id(account: &Account) -> Option<String> {
    trusted_codex_workspace(account).map(|workspace| workspace.id)
}

pub fn trusted_codex_workspace(account: &Account) -> Option<TrustedCodexWorkspace> {
    selected_codex_workspace_id(account)
        .map(|id| TrustedCodexWorkspace {
            id,
            source: "user_selected".to_string(),
        })
        .or_else(|| {
            let default_id = account
                .profile
                .as_ref()
                .and_then(|profile| profile.get(VERIFIED_OPENAI_CLAIMS_KEY))
                .and_then(codex_account_id_from_value)?;
            codex_workspace_options(account)
                .iter()
                .any(|workspace| workspace.id == default_id)
                .then_some(TrustedCodexWorkspace {
                    id: default_id,
                    source: "verified_openai_token".to_string(),
                })
        })
        .or_else(|| {
            let provenance = account
                .profile
                .as_ref()?
                .get(CODEX_WORKSPACE_PROVENANCE_KEY)?;
            let id = provenance
                .get("workspaceId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())?
                .to_string();
            let source = provenance
                .get("source")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("authenticated_discovery")
                .to_string();
            Some(TrustedCodexWorkspace { id, source })
        })
}

pub fn codex_workspace_options(account: &Account) -> Vec<CodexWorkspace> {
    let mut workspaces = std::collections::BTreeMap::<String, String>::new();
    if let Some(provenance) = account
        .profile
        .as_ref()
        .and_then(|profile| profile.get(CODEX_WORKSPACE_PROVENANCE_KEY))
    {
        if let Some(id) = provenance
            .get("workspaceId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            workspaces.insert(id.to_string(), id.to_string());
        }
    }
    if let Some(value) = account
        .profile
        .as_ref()
        .and_then(|profile| profile.get(VERIFIED_OPENAI_CLAIMS_KEY))
    {
        if let Some(id) = codex_account_id_from_value(value) {
            workspaces.entry(id.clone()).or_insert(id);
        }
        // OpenAI `organizations` are API Platform organizations (`org-*`),
        // not values accepted by the ChatGPT-Account-Id header.
    }
    workspaces
        .into_iter()
        .map(|(id, name)| CodexWorkspace { id, name })
        .collect()
}

fn preserve_codex_profile_state(existing: Option<&Value>, incoming: &mut Value) {
    let (Some(existing), Some(incoming)) = (
        existing.and_then(Value::as_object),
        incoming.as_object_mut(),
    ) else {
        return;
    };
    for key in [
        VERIFIED_OPENAI_CLAIMS_KEY,
        CODEX_WORKSPACE_PROVENANCE_KEY,
        "selectedChatgptAccountId",
        "selectedWorkspace",
    ] {
        if !incoming.contains_key(key) {
            if let Some(value) = existing.get(key) {
                incoming.insert(key.to_string(), value.clone());
            }
        }
    }
}

fn preserve_grok_profile_state(existing: Option<&Value>, incoming: &mut Value) {
    let (Some(existing), Some(incoming)) = (
        existing.and_then(Value::as_object),
        incoming.as_object_mut(),
    ) else {
        return;
    };
    for key in [VERIFIED_GROK_CLAIMS_KEY, GROK_CAPABILITIES_KEY] {
        if !incoming.contains_key(key) {
            if let Some(value) = existing.get(key) {
                incoming.insert(key.to_string(), value.clone());
            }
        }
    }
}

fn preserve_codex_profile_selection(existing: Option<&Value>, incoming: &mut Value) {
    let (Some(existing), Some(incoming)) = (
        existing.and_then(Value::as_object),
        incoming.as_object_mut(),
    ) else {
        return;
    };
    for key in ["selectedChatgptAccountId", "selectedWorkspace"] {
        if !incoming.contains_key(key) {
            if let Some(value) = existing.get(key) {
                incoming.insert(key.to_string(), value.clone());
            }
        }
    }
}

fn codex_account_id_from_value(value: &Value) -> Option<String> {
    value
        .get("https://api.openai.com/auth")
        .and_then(|auth| auth.get("chatgpt_account_id"))
        .and_then(Value::as_str)
        .or_else(|| value.get("chatgpt_account_id").and_then(Value::as_str))
        .or_else(|| value.get("chatgptAccountId").and_then(Value::as_str))
        .or_else(|| {
            value
                .get("openai_auth")
                .and_then(|auth| auth.get("chatgpt_account_id"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            value
                .get("openaiAuth")
                .and_then(|auth| auth.get("chatgptAccountId"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn refresh_token_fingerprint(refresh_token: &str) -> Option<[u8; 32]> {
    let refresh_token = refresh_token.trim();
    if refresh_token.is_empty() {
        return None;
    }
    Some(Sha256::digest(refresh_token.as_bytes()).into())
}

pub(crate) fn invalid_grant_requires_immediate_relogin(message: &str) -> bool {
    oauth_invalid_grant_requires_immediate_relogin(message)
}

fn native_refresh_failure_threshold() -> u32 {
    std::env::var("TOKENSWITCH_REFRESH_FAILURES_BEFORE_RELOGIN")
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(20)
}

pub fn accounts_path(config_dir: &Path) -> std::path::PathBuf {
    config_dir.join(ACCOUNTS_FILE_NAME)
}

pub fn accounts_key_path(config_dir: &Path) -> std::path::PathBuf {
    crate::infra::credentials::root_key_path(config_dir)
}

fn load_or_create_accounts_key(config_dir: &Path) -> anyhow::Result<[u8; 32]> {
    Ok(crate::infra::credentials::load_or_create_root_key(config_dir)?.key)
}

fn load_accounts_key(config_dir: &Path) -> anyhow::Result<[u8; 32]> {
    crate::infra::credentials::load_root_key(config_dir)
        .map(|resolved| resolved.key)
        .with_context(|| {
            format!(
                "accounts encryption key is required to read encrypted accounts: {}",
                accounts_key_path(config_dir).display()
            )
        })
}

fn account_store_has_encrypted_fields(value: &Value) -> bool {
    value
        .get("accounts")
        .and_then(Value::as_array)
        .is_some_and(|accounts| accounts.iter().any(value_has_encrypted_secret))
}

fn value_has_encrypted_secret(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.iter().any(|(field, value)| {
            (account_secret_field(field) && value.as_str().is_some_and(encrypted_account_secret))
                || (account_extra_headers_field(field)
                    && extra_headers_have_encrypted_secret(value))
                || value_has_encrypted_secret(value)
        }),
        Value::Array(values) => values.iter().any(value_has_encrypted_secret),
        _ => false,
    }
}

fn extra_headers_have_encrypted_secret(value: &Value) -> bool {
    value.as_object().is_some_and(|headers| {
        headers
            .values()
            .any(|value| value.as_str().is_some_and(encrypted_account_secret))
    })
}

fn encrypt_account_store_value(value: &mut Value, key: &[u8; 32]) -> anyhow::Result<()> {
    transform_account_secret_fields(value, |plain, path, context| {
        encrypt_secret_v2(plain, key, path, context)
    })
}

fn decrypt_account_store_value(
    value: &mut Value,
    root_key: &[u8; 32],
    account_key: &[u8; 32],
) -> anyhow::Result<()> {
    transform_account_secret_fields(value, |ciphertext, path, context| {
        decrypt_secret(ciphertext, root_key, account_key, path, context)
    })
}

#[derive(Debug)]
struct AccountSecretContext {
    provider_type: String,
    account_id: String,
}

fn transform_account_secret_fields(
    value: &mut Value,
    transform: impl Fn(&str, &str, &AccountSecretContext) -> anyhow::Result<String>,
) -> anyhow::Result<()> {
    let Some(accounts) = value.get_mut("accounts").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for account in accounts {
        let context = AccountSecretContext {
            provider_type: account
                .get("providerType")
                .or_else(|| account.get("provider_type"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string(),
            account_id: account
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string(),
        };
        transform_secret_fields(account, "", &context, &transform)?;
    }
    Ok(())
}

fn transform_secret_fields(
    value: &mut Value,
    path: &str,
    context: &AccountSecretContext,
    transform: &impl Fn(&str, &str, &AccountSecretContext) -> anyhow::Result<String>,
) -> anyhow::Result<()> {
    match value {
        Value::Object(object) => {
            for (field, value) in object {
                let field_path = json_pointer_child(path, field);
                if account_extra_headers_field(field) {
                    transform_extra_header_values(value, &field_path, context, transform)?;
                } else if account_secret_field(field) {
                    if let Value::String(secret) = value {
                        if !secret.trim().is_empty() {
                            *secret = transform(secret, &field_path, context)?;
                        }
                    } else {
                        transform_secret_fields(value, &field_path, context, transform)?;
                    }
                } else {
                    transform_secret_fields(value, &field_path, context, transform)?;
                }
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter_mut().enumerate() {
                transform_secret_fields(
                    value,
                    &json_pointer_child(path, &index.to_string()),
                    context,
                    transform,
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn account_extra_headers_field(field: &str) -> bool {
    compact_account_field(field) == "extraheaders"
}

fn account_secret_field(field: &str) -> bool {
    let compact = compact_account_field(field);
    matches!(
        compact.as_str(),
        "token"
            | "key"
            | "secret"
            | "authorization"
            | "proxyauthorization"
            | "cookie"
            | "password"
            | "sessiontoken"
            | "githubtoken"
            | "copilottoken"
            | "devicecode"
            | "usercode"
            | "codeverifier"
            | "authorizationcode"
            | "clientassertion"
            | "machinetoken"
            | "securityoauthtoken"
            | "personaltoken"
    ) || [
        "accesstoken",
        "refreshtoken",
        "idtoken",
        "apikey",
        "clientsecret",
        "kiroapikey",
        "secretaccesskey",
        "privatekey",
        "privatekeypem",
        "signingkey",
    ]
    .iter()
    .any(|suffix| compact.ends_with(suffix))
}

fn compact_account_field(field: &str) -> String {
    field
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn transform_extra_header_values(
    value: &mut Value,
    path: &str,
    context: &AccountSecretContext,
    transform: &impl Fn(&str, &str, &AccountSecretContext) -> anyhow::Result<String>,
) -> anyhow::Result<()> {
    let Value::Object(headers) = value else {
        return Ok(());
    };
    for (name, value) in headers {
        let header_path = json_pointer_child(path, name);
        if let Value::String(secret) = value {
            if !secret.trim().is_empty() {
                *secret = transform(secret, &header_path, context)?;
            }
        } else {
            transform_secret_fields(value, &header_path, context, transform)?;
        }
    }
    Ok(())
}

fn encrypt_secret_v2(
    plain: &str,
    key: &[u8; 32],
    path: &str,
    context: &AccountSecretContext,
) -> anyhow::Result<String> {
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce);
    let aad = account_secret_aad(context, path)?;
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: plain.as_bytes(),
                aad: &aad,
            },
        )
        .map_err(|_| anyhow::anyhow!("encrypt account secret"))?;
    Ok(format!(
        "{ENCRYPTED_V2_PREFIX}{}.{}",
        URL_SAFE_NO_PAD.encode(nonce),
        URL_SAFE_NO_PAD.encode(ciphertext)
    ))
}

fn decrypt_secret(
    ciphertext: &str,
    root_key: &[u8; 32],
    account_key: &[u8; 32],
    path: &str,
    context: &AccountSecretContext,
) -> anyhow::Result<String> {
    if let Some(encoded) = ciphertext.strip_prefix(ENCRYPTED_V2_PREFIX) {
        let aad = account_secret_aad(context, path)?;
        return decrypt_secret_payload(encoded, account_key, Some(&aad));
    }
    let Some(encoded) = ciphertext.strip_prefix(ENCRYPTED_V1_PREFIX) else {
        return Ok(ciphertext.to_string());
    };
    decrypt_secret_payload(encoded, root_key, None)
}

fn decrypt_secret_payload(
    encoded: &str,
    key: &[u8; 32],
    aad: Option<&[u8]>,
) -> anyhow::Result<String> {
    let (nonce, body) = encoded
        .split_once('.')
        .ok_or_else(|| anyhow::anyhow!("invalid encrypted account secret"))?;
    let nonce = URL_SAFE_NO_PAD.decode(nonce).context("decode nonce")?;
    let body = URL_SAFE_NO_PAD.decode(body).context("decode ciphertext")?;
    let nonce: [u8; 24] = nonce
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid encrypted account secret nonce"))?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let plain = cipher
        .decrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: body.as_ref(),
                aad: aad.unwrap_or_default(),
            },
        )
        .map_err(|_| anyhow::anyhow!("decrypt account secret"))?;
    String::from_utf8(plain).context("account secret is not utf-8")
}

fn encrypted_account_secret(value: &str) -> bool {
    value.starts_with(ENCRYPTED_V1_PREFIX) || value.starts_with(ENCRYPTED_V2_PREFIX)
}

fn account_secret_aad(context: &AccountSecretContext, path: &str) -> anyhow::Result<Vec<u8>> {
    if context.provider_type.is_empty() || context.account_id.is_empty() || path.is_empty() {
        anyhow::bail!("encrypted account secret is missing identity or field path");
    }
    let mut aad = b"tokenswitch-client/account-secret/v2\0".to_vec();
    for component in [&context.provider_type, &context.account_id, path] {
        let length = u32::try_from(component.len())
            .map_err(|_| anyhow::anyhow!("account secret AAD component is too large"))?;
        aad.extend_from_slice(&length.to_be_bytes());
        aad.extend_from_slice(component.as_bytes());
    }
    Ok(aad)
}

fn json_pointer_child(parent: &str, segment: &str) -> String {
    let segment = segment.replace('~', "~0").replace('/', "~1");
    format!("{parent}/{segment}")
}

#[cfg(test)]
fn encrypt_secret_v1(plain: &str, key: &[u8; 32]) -> anyhow::Result<String> {
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let mut nonce = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce), plain.as_bytes())
        .map_err(|_| anyhow::anyhow!("encrypt legacy account secret"))?;
    Ok(format!(
        "{ENCRYPTED_V1_PREFIX}{}.{}",
        URL_SAFE_NO_PAD.encode(nonce),
        URL_SAFE_NO_PAD.encode(ciphertext)
    ))
}

fn normalized_account_subscription_level(
    provider_type: ProviderType,
    value: Option<String>,
) -> Option<String> {
    if provider_type == ProviderType::GrokOAuth {
        return value.as_deref().and_then(canonical_grok_subscription_level);
    }
    value
}

fn generate_account_id() -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    let suffix: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("acct-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture_input(provider_type: ProviderType) -> UpsertAccountInput {
        UpsertAccountInput {
            id: None,
            provider_type,
            email: None,
            access_token: None,
            refresh_token: None,
            id_token: None,
            token_type: None,
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: None,
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        }
    }

    #[test]
    fn account_incarnation_changes_on_same_id_recreate_but_not_token_refresh() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::AntigravityOAuth);
        input.id = Some("recreated-antigravity".to_string());
        input.access_token = Some("same-token".to_string());
        let initial = store.upsert(input.clone());
        let first = store.account_incarnation(&initial.id).unwrap();
        store.upsert(input.clone());
        assert_eq!(store.account_incarnation(&initial.id), Some(first));
        assert!(store.delete(&initial.id));
        assert_eq!(store.account_incarnation(&initial.id), None);
        let recreated = store.upsert(input);
        assert_eq!(
            recreated.auth_identity_generation,
            initial.auth_identity_generation
        );
        assert_eq!(
            recreated.token_refresh_generation,
            initial.token_refresh_generation
        );
        assert_ne!(store.account_incarnation(&recreated.id), Some(first));
        assert!(!serde_json::to_value(&store)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("accountIncarnations"));
    }

    #[test]
    fn kiro_prompt_cache_owner_survives_restart_but_rotates_on_recreate() {
        for provider_type in [ProviderType::KiroOAuth, ProviderType::AmazonQOAuth] {
            let config_dir = account_store_test_dir(provider_type.as_str());
            let mut store = AccountStore::default();
            let mut input = fixture_input(provider_type);
            input.id = Some(format!("{}-cache-owner", provider_type.as_str()));
            input.access_token = Some("same-token".into());
            let first = store.upsert(input.clone());
            let owner = store
                .kiro_prompt_cache_owner_id(&first.id)
                .unwrap()
                .to_string();
            store.upsert(input.clone());
            assert_eq!(
                store.kiro_prompt_cache_owner_id(&first.id),
                Some(owner.as_str())
            );
            store.save(&config_dir).unwrap();
            let mut restarted = AccountStore::load_or_default(&config_dir).unwrap();
            assert_eq!(
                restarted.kiro_prompt_cache_owner_id(&first.id),
                Some(owner.as_str())
            );

            assert!(restarted.delete(&first.id));
            let recreated = restarted.upsert(input);
            assert_eq!(
                recreated.auth_identity_generation,
                first.auth_identity_generation
            );
            assert_eq!(
                recreated.token_refresh_generation,
                first.token_refresh_generation
            );
            let next_owner = restarted
                .kiro_prompt_cache_owner_id(&recreated.id)
                .unwrap()
                .to_string();
            assert_ne!(next_owner, owner);
            restarted.save(&config_dir).unwrap();
            let reloaded = AccountStore::load_or_default(&config_dir).unwrap();
            assert_eq!(
                reloaded.kiro_prompt_cache_owner_id(&recreated.id),
                Some(next_owner.as_str())
            );
            std::fs::remove_dir_all(config_dir).unwrap();
        }
    }

    #[test]
    fn claude_thread_owner_survives_trusted_refresh_and_restart_not_direct_edits_or_recreate() {
        let dir = account_store_test_dir("claude-thread-owner");
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-thread-owner".into());
        input.access_token = Some("first-secret".into());
        let account = store.upsert(input.clone());
        let owner = store
            .claude_thread_owner_id(&account.id)
            .unwrap()
            .to_string();
        let updated = store
            .mark_refresh_success(
                &account.id,
                AccountRefreshUpdate {
                    access_token: Some("rotated-secret".into()),
                    ..AccountRefreshUpdate::default()
                },
            )
            .unwrap();
        assert!(updated.token_refresh_generation > account.token_refresh_generation);
        assert_eq!(
            store.claude_thread_owner_id(&account.id),
            Some(owner.as_str())
        );
        store.save(&dir).unwrap();
        let mut store = AccountStore::load_or_default(&dir).unwrap();
        assert_eq!(
            store.claude_thread_owner_id(&account.id),
            Some(owner.as_str())
        );
        store.accounts[0].access_token = Some("untrusted-same-generation-secret".into());
        assert!(store.claude_thread_owner_id(&account.id).is_none());
        assert!(store.delete(&account.id));
        store.upsert(input);
        assert_ne!(
            store.claude_thread_owner_id(&account.id),
            Some(owner.as_str())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_kiro_account_without_owner_has_stable_migration_identity() {
        let config_dir = account_store_test_dir("kiro-legacy-cache-owner");
        std::fs::create_dir_all(&config_dir).unwrap();
        let legacy = json!({"accounts":[{
            "id":"legacy-kiro-account", "providerType":"kiro_oauth"
        }]});
        std::fs::write(
            accounts_path(&config_dir),
            serde_json::to_vec_pretty(&legacy).unwrap(),
        )
        .unwrap();
        let first = AccountStore::load_or_default(&config_dir).unwrap();
        let owner = first
            .kiro_prompt_cache_owner_id("legacy-kiro-account")
            .unwrap()
            .to_string();
        let second = AccountStore::load_or_default(&config_dir).unwrap();
        assert_eq!(
            second.kiro_prompt_cache_owner_id("legacy-kiro-account"),
            Some(owner.as_str())
        );
        second.save(&config_dir).unwrap();
        let persisted = AccountStore::load_or_default(&config_dir).unwrap();
        assert_eq!(
            persisted.kiro_prompt_cache_owner_id("legacy-kiro-account"),
            Some(owner.as_str())
        );
        std::fs::remove_dir_all(config_dir).unwrap();
    }

    #[test]
    fn copilot_legacy_quota_reload_recomputes_a_matching_receipt_without_renewing_it() {
        let dir = account_store_test_dir("copilot-legacy-receipt");
        fs::create_dir_all(&dir).unwrap();
        let receipt = json!({"copilot_plan":"business","quota_snapshots":{"premium_interactions":{"entitlement":"1000","quota_remaining":"999.9"}}});
        let current = json!({"id":"seat","providerType":"github_copilot","authIdentityGeneration":2,"tokenRefreshGeneration":3,
            "subscriptionLevel":"GitHub Copilot","quotaPercent":100,"quotaRefreshedAt":1000,
            "raw":{"copilotUsage":receipt,"quotaRefreshedAtMs":1000,"copilotUsageScope":{"authIdentityGeneration":2,"tokenRefreshGeneration":3,"githubDomain":"github.com","validUntilMs":1200}},
            "quota":{"success":true,"credentialMessage":"GitHub Copilot","tiers":[{"name":"premium","utilization":1}],
            "extraUsage":{"source":"copilot_internal_user","queriedAt":1000,"raw":receipt}}});
        let mut old = current.clone();
        old["id"] = json!("old");
        old["tokenRefreshGeneration"] = json!(4);
        fs::write(
            accounts_path(&dir),
            serde_json::to_vec(&json!({"accounts":[current,old]})).unwrap(),
        )
        .unwrap();
        for _ in 0..2 {
            let store = AccountStore::load_or_default(&dir).unwrap();
            let parsed = &store.accounts[0];
            assert!((parsed.quota_percent.unwrap() - 0.01).abs() < 1e-9);
            assert_eq!(
                parsed.subscription_level.as_deref(),
                Some("Copilot Business")
            );
            assert_eq!(parsed.quota_refreshed_at, Some(1000));
            assert_eq!(
                parsed.raw.as_ref().unwrap()["copilotUsageScope"]["validUntilMs"],
                1200
            );
            assert_eq!(store.accounts[1].quota_percent, Some(100.0));
            store.save(&dir).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kimi_legacy_oauth_snapshot_reloads_using_its_recorded_windows() {
        let dir = account_store_test_dir("kimi-quota-windows");
        fs::create_dir_all(&dir).unwrap();
        let source = json!({"id":"kimi","providerType":"kimi_code","quotaPercent":100,"quotaRefreshedAt":1000,
            "quota":{"success":true,"tiers":[{"name":"five_hour","utilization":1}],
            "extraUsage":{"queriedAt":1000,"source":"coding_v1_usages","raw":{"five_hour":{"utilization":1},
            "usages":{"limit_7d":{"used_ratio":0.75}}}}}});
        let mut other = source.clone();
        other["id"] = json!("without-receipt");
        other["quota"]["extraUsage"]["raw"] = Value::Null;
        fs::write(
            accounts_path(&dir),
            serde_json::to_vec(&json!({"accounts":[source,other]})).unwrap(),
        )
        .unwrap();
        for _ in 0..2 {
            let store = AccountStore::load_or_default(&dir).unwrap();
            assert_eq!(store.accounts[0].quota_percent, Some(75.0));
            let quota = store.accounts[0].quota.as_ref().unwrap();
            assert_eq!(quota.tiers[0].utilization, Some(0.01));
            assert_eq!(quota.extra_usage.as_ref().unwrap()["queriedAt"], 1000);
            assert_eq!(store.accounts[1].quota_percent, Some(100.0));
            store.save(&dir).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn antigravity_ide_reload_repairs_only_the_matching_quota_and_capacity_observation() {
        let dir = account_store_test_dir("ide-quota-capacity");
        fs::create_dir_all(&dir).unwrap();
        let current = json!({"id":"ide","providerType":"antigravity_oauth","authIdentityGeneration":1,
            "quotaPercent":100,"quotaRefreshedAt":1000,"quota":{"success":true,"tiers":[{"name":"gemini_pro","utilization":1}],
            "extraUsage":{"queriedAt":1000,"retrieveUserQuota":{"buckets":[{"modelId":"gemini-pro","remainingFraction":-0.25}]}}},
            "capabilityObservations":{"antigravity_code_plan:model_capacity":{"capability":"antigravity_code_plan",
            "dimension":"model_capacity","source":"retrieve_user_quota","state":"unsupported",
            "observedAtMs":1000,"expiresAtMs":2000,"authIdentityGeneration":1}}});
        let mut newer = current.clone();
        newer["id"] = json!("newer");
        newer["capabilityObservations"]["antigravity_code_plan:model_capacity"]["observedAtMs"] =
            json!(1500);
        fs::write(
            accounts_path(&dir),
            serde_json::to_vec(&json!({"accounts":[current,newer]})).unwrap(),
        )
        .unwrap();
        for _ in 0..2 {
            let store = AccountStore::load_or_default(&dir).unwrap();
            for (account, expected_state) in store.accounts.iter().zip(["unknown", "unsupported"]) {
                assert_eq!(account.quota_percent, None);
                let tier = &account.quota.as_ref().unwrap().tiers[0];
                assert_eq!((&*tier.name, tier.utilization), ("gemini-pro", None));
                let evidence =
                    &account.capability_observations["antigravity_code_plan:model_capacity"];
                assert_eq!(
                    serde_json::to_value(evidence.state).unwrap(),
                    expected_state
                );
                assert_eq!(evidence.expires_at_ms, 2000);
            }
            store.save(&dir).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn codex_active_percent_restores_only_the_matching_wham_snapshot() {
        let dir = account_store_test_dir("codex-active-percent");
        fs::create_dir_all(&dir).unwrap();
        let current = json!({"id":"current","providerType":"codex_oauth","quotaPercent":10,
            "quotaRefreshedAt":1000,"quota":{"success":true,"tiers":[{"name":"five_hour","utilization":0.1}],
            "extraUsage":{"queriedAt":1000,"raw":{"rate_limit":{"primary_window":{
                "limit_window_seconds":18000,"used_percent":90,"reset_after_seconds":17940}}}}}});
        let mut older = current.clone();
        older["id"] = json!("older");
        older["quota"]["extraUsage"]["queriedAt"] = json!(900);
        let mut outside = current.clone();
        outside["id"] = json!("outside");
        outside["quota"]["extraUsage"]["raw"]["rate_limit"]["primary_window"]
            ["reset_after_seconds"] = json!(15_300);
        fs::write(
            accounts_path(&dir),
            serde_json::to_vec(&json!({"accounts":[current,older,outside]})).unwrap(),
        )
        .unwrap();
        for _ in 0..2 {
            let store = AccountStore::load_or_default(&dir).unwrap();
            assert_eq!(store.accounts[0].quota_percent, Some(90.0));
            assert_eq!(
                store.accounts[0].quota.as_ref().unwrap().tiers[0].utilization,
                Some(0.9)
            );
            assert_eq!(store.accounts[1].quota_percent, Some(10.0));
            assert_eq!(store.accounts[2].quota_percent, Some(10.0));
            store.save(&dir).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn claude_legacy_active_receipt_repairs_low_percent_once_on_reload() {
        let dir = account_store_test_dir("claude-active-percent");
        fs::create_dir_all(&dir).unwrap();
        let mut legacy = json!({"id":"with-raw","providerType":"claude_oauth","quotaPercent":100,
            "quotaRefreshedAt":1000,"quota":{"success":true,"tiers":[{"name":"five_hour","utilization":1}],
            "extraUsage":{"extraUsage":null,"queriedAt":1000,"raw":{"five_hour":{"utilization":1}}}}});
        let complete = legacy.clone();
        legacy["id"] = json!("without-raw");
        legacy["quota"]["extraUsage"]["raw"] = Value::Null;
        fs::write(
            accounts_path(&dir),
            serde_json::to_vec(&json!({"accounts":[complete,legacy]})).unwrap(),
        )
        .unwrap();
        for _ in 0..2 {
            let store = AccountStore::load_or_default(&dir).unwrap();
            assert_eq!(store.accounts[0].quota_percent, Some(1.0));
            assert_eq!(
                store.accounts[0].quota.as_ref().unwrap().tiers[0].utilization,
                Some(0.01)
            );
            assert_eq!(store.accounts[1].quota_percent, Some(100.0));
            assert_eq!(
                store.accounts[1].quota.as_ref().unwrap().tiers[0].utilization,
                Some(1.0)
            );
            store.save(&dir).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    fn quota_account(
        provider_type: ProviderType,
        now_ms: i64,
        extra_usage: Value,
        tiers: Vec<AccountQuotaTier>,
    ) -> Account {
        let mut input = fixture_input(provider_type);
        input.id = Some("quota-account".to_string());
        input.quota = Some(AccountQuota {
            success: true,
            credential_message: None,
            tiers,
            extra_usage: Some(extra_usage),
        });
        input.quota_percent = Some(100.0);
        input.quota_refreshed_at = Some(now_ms - 5 * 60 * 1000);
        input.quota_next_refresh_at = Some(now_ms + 25 * 60 * 1000);
        AccountStore::default().upsert(input)
    }

    #[test]
    fn gemini_v1internal_project_id_reads_profile_and_nested_raw_shapes() {
        let mut profile_input = fixture_input(ProviderType::GeminiCli);
        profile_input.profile = Some(json!({"projectId": " profile-project "}));
        let profile_account = AccountStore::default().upsert(profile_input);
        assert_eq!(
            gemini_v1internal_project_id(&profile_account).as_deref(),
            Some("profile-project")
        );

        let mut raw_input = fixture_input(ProviderType::AntigravityOAuth);
        raw_input.raw = Some(json!({"project": {"id": "raw-project"}}));
        let raw_account = AccountStore::default().upsert(raw_input);
        assert_eq!(
            gemini_v1internal_project_id(&raw_account).as_deref(),
            Some("raw-project")
        );
    }

    #[test]
    fn gemini_v1internal_project_id_reads_quota_and_rejects_blank_values() {
        let quota_account = quota_account(
            ProviderType::AgyOAuth,
            1_000_000_000,
            json!({
                "loadCodeAssist": {
                    "cloudaicompanionProject": {"projectId": "quota-project"}
                }
            }),
            Vec::new(),
        );
        assert_eq!(
            gemini_v1internal_project_id(&quota_account).as_deref(),
            Some("quota-project")
        );

        assert!(gemini_v1internal_project_id_from_value(&json!({
            "projectId": "   ",
            "project": {"id": ""}
        }))
        .is_none());
    }

    #[test]
    fn aggregate_quota_percent_does_not_create_a_usage_block() {
        let now_ms = 1_000_000_000;
        let account = quota_account(
            ProviderType::ClaudeOAuth,
            now_ms,
            json!({"raw": {}}),
            vec![AccountQuotaTier {
                name: "five_hour".to_string(),
                utilization: Some(1.0),
                resets_at: Some(now_ms + 60 * 60 * 1000),
                ..Default::default()
            }],
        );

        assert!(active_account_usage_block(&account, now_ms).is_none());
    }

    #[test]
    fn fresh_explicit_codex_limit_creates_a_bounded_usage_block() {
        let now_ms = 1_000_000_000;
        let account = quota_account(
            ProviderType::CodexOAuth,
            now_ms,
            json!({
                "subscriptionEvidence": {
                    "usageAllowed": false,
                    "usageLimitReached": true
                }
            }),
            vec![AccountQuotaTier {
                name: "seven_day".to_string(),
                utilization: Some(1.0),
                resets_at: Some(now_ms + 7 * 24 * 60 * 60 * 1000),
                ..Default::default()
            }],
        );

        let block = active_account_usage_block(&account, now_ms).expect("active block");
        assert_eq!(block.kind, AccountUsageBlockKind::QuotaExhausted);
        assert_eq!(block.scope, "codex_account");
        assert_eq!(block.until_ms, now_ms + 55 * 60 * 1000);
    }

    #[test]
    fn stale_or_failed_quota_evidence_does_not_block() {
        let now_ms = 1_000_000_000;
        let mut account = quota_account(
            ProviderType::GrokOAuth,
            now_ms,
            json!({"spendingLimitReached": true}),
            Vec::new(),
        );
        let stale_at = now_ms + 56 * 60 * 1000;
        assert!(active_account_usage_block(&account, stale_at).is_none());

        account.last_refresh_error = Some("quota refresh failed".to_string());
        assert!(active_account_usage_block(&account, now_ms).is_none());
    }

    #[test]
    fn active_rate_limit_uses_its_authoritative_expiry() {
        let now_ms = 1_000_000_000;
        let mut input = fixture_input(ProviderType::CursorApiKey);
        input.rate_limited_until = Some(now_ms + 90_000);
        let account = AccountStore::default().upsert(input);

        let block = active_account_usage_block(&account, now_ms).expect("active block");
        assert_eq!(block.kind, AccountUsageBlockKind::RateLimited);
        assert_eq!(block.until_ms, now_ms + 90_000);
        assert!(active_account_usage_block(&account, now_ms + 90_000).is_none());
    }

    #[test]
    fn repeated_rate_limit_markers_never_shorten_an_active_cooldown() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("rate-limited-account".to_string());
        store.upsert(input);

        store.mark_rate_limited_until("rate-limited-account", 1_000_000);
        let account = store
            .mark_rate_limited_until("rate-limited-account", 100_000)
            .expect("account");

        assert_eq!(account.rate_limited_until, Some(1_000_000));
        assert!(account.last_refresh_error.is_none());
    }

    #[test]
    fn capacity_pool_limits_follow_the_account_identity_generation() {
        let now_ms = 1_000_000;
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("fable-capacity-account".to_string());
        input.email = Some("first@example.com".to_string());
        input.subscription_level = Some("claude_max_20x".to_string());
        let account = store.upsert(input.clone());
        let generation = account.auth_identity_generation;
        store
            .mark_capacity_pool_limit(
                &account.id,
                CLAUDE_FABLE_CAPACITY_POOL,
                AccountCapacityPoolLimit {
                    until_ms: now_ms + 60_000,
                    observed_at_ms: now_ms,
                    auth_identity_generation: generation,
                    reason: "test".to_string(),
                    utilization: Some(1.0),
                    source: "test".to_string(),
                },
            )
            .unwrap();
        assert!(active_account_capacity_pool_limit(
            store
                .accounts
                .iter()
                .find(|item| item.id == account.id)
                .unwrap(),
            CLAUDE_FABLE_CAPACITY_POOL,
            now_ms,
        )
        .is_some());

        let same_identity = store.upsert(input.clone());
        assert_eq!(same_identity.auth_identity_generation, generation);
        assert!(active_account_capacity_pool_limit(
            &same_identity,
            CLAUDE_FABLE_CAPACITY_POOL,
            now_ms,
        )
        .is_some());

        input.email = Some("second@example.com".to_string());
        let replaced_identity = store.upsert(input);
        assert!(replaced_identity.auth_identity_generation > generation);
        assert!(replaced_identity.capacity_pool_limits.is_empty());
    }

    #[test]
    fn claude_quota_observations_merge_by_window_and_follow_identity_generation() {
        let now_ms = 1_000_000;
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-quota-observation".to_string());
        input.email = Some("first@example.com".to_string());
        input.access_token = Some("access-1".to_string());
        input.subscription_level = Some("claude_max_20x".to_string());
        let account = store.upsert(input.clone());
        let generation = account.auth_identity_generation;

        let (_, changed) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [
                    AccountQuotaWindowObservationDraft {
                        tier_name: CLAUDE_FIVE_HOUR_QUOTA_TIER,
                        utilization: Some(0.10),
                        resets_at_ms: Some(now_ms + 60_000),
                        observed_at_ms: now_ms,
                        fable_entitlement_evidence: None,
                    },
                    AccountQuotaWindowObservationDraft {
                        tier_name: CLAUDE_FABLE_QUOTA_TIER,
                        utilization: Some(0.40),
                        resets_at_ms: Some(now_ms + 120_000),
                        observed_at_ms: now_ms,
                        fable_entitlement_evidence: None,
                    },
                ],
                now_ms,
            )
            .unwrap();
        assert!(changed);

        let (same_timestamp_updated, changed) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [AccountQuotaWindowObservationDraft {
                    tier_name: CLAUDE_FABLE_QUOTA_TIER,
                    utilization: Some(0.40),
                    resets_at_ms: Some(now_ms + 120_000),
                    observed_at_ms: now_ms,
                    fable_entitlement_evidence: Some(
                        ClaudeFableEntitlementEvidence::SuccessfulFableRequest,
                    ),
                }],
                now_ms,
            )
            .unwrap();
        assert!(changed, "same-millisecond evidence must merge");
        assert_eq!(
            same_timestamp_updated.quota_window_observations[CLAUDE_FABLE_QUOTA_TIER]
                .fable_entitlement_evidence,
            Some(ClaudeFableEntitlementEvidence::SuccessfulFableRequest)
        );

        let (_, changed) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [AccountQuotaWindowObservationDraft {
                    tier_name: CLAUDE_FIVE_HOUR_QUOTA_TIER,
                    utilization: Some(0.05),
                    resets_at_ms: Some(now_ms + 60_000),
                    observed_at_ms: now_ms - 1,
                    fable_entitlement_evidence: None,
                }],
                now_ms,
            )
            .unwrap();
        assert!(
            !changed,
            "an older observation must not overwrite a newer one"
        );

        let (partially_updated, changed) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [AccountQuotaWindowObservationDraft {
                    tier_name: CLAUDE_FIVE_HOUR_QUOTA_TIER,
                    utilization: Some(0.20),
                    resets_at_ms: Some(now_ms + 60_000),
                    observed_at_ms: now_ms + 1,
                    fable_entitlement_evidence: None,
                }],
                now_ms + 1,
            )
            .unwrap();
        assert!(changed);
        assert_eq!(
            partially_updated.quota_window_observations[CLAUDE_FIVE_HOUR_QUOTA_TIER].utilization,
            Some(0.20)
        );
        assert_eq!(
            partially_updated.quota_window_observations[CLAUDE_FABLE_QUOTA_TIER].utilization,
            Some(0.40),
            "a partial response must preserve an unmentioned quota window"
        );

        let token_refreshed = store
            .mark_refresh_success(
                &account.id,
                AccountRefreshUpdate {
                    access_token: Some("access-2".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(token_refreshed.auth_identity_generation, generation);
        assert_eq!(token_refreshed.quota_window_observations.len(), 2);

        input.email = Some("second@example.com".to_string());
        input.access_token = Some("access-3".to_string());
        let replaced_identity = store.upsert(input);
        assert!(replaced_identity.auth_identity_generation > generation);
        assert!(replaced_identity.quota_window_observations.is_empty());
    }

    #[test]
    fn claude_quota_observation_lifetime_uses_reset_or_bounded_ttl() {
        let now_ms = 1_000_000;
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-quota-lifetime".to_string());
        let account = store.upsert(input);
        let generation = account.auth_identity_generation;
        let (account, _) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [
                    AccountQuotaWindowObservationDraft {
                        tier_name: CLAUDE_FIVE_HOUR_QUOTA_TIER,
                        utilization: Some(0.25),
                        resets_at_ms: Some(now_ms + 5_000),
                        observed_at_ms: now_ms,
                        fable_entitlement_evidence: None,
                    },
                    AccountQuotaWindowObservationDraft {
                        tier_name: CLAUDE_SEVEN_DAY_QUOTA_TIER,
                        utilization: Some(0.50),
                        resets_at_ms: None,
                        observed_at_ms: now_ms,
                        fable_entitlement_evidence: None,
                    },
                ],
                now_ms,
            )
            .unwrap();

        assert!(active_account_quota_window_observation(
            &account,
            CLAUDE_FIVE_HOUR_QUOTA_TIER,
            now_ms + 4_999,
        )
        .is_some());
        assert!(active_account_quota_window_observation(
            &account,
            CLAUDE_FIVE_HOUR_QUOTA_TIER,
            now_ms + 5_000,
        )
        .is_none());
        assert!(active_account_quota_window_observation(
            &account,
            CLAUDE_SEVEN_DAY_QUOTA_TIER,
            now_ms + CLAUDE_QUOTA_OBSERVATION_NO_RESET_TTL_MS - 1,
        )
        .is_some());
        assert!(active_account_quota_window_observation(
            &account,
            CLAUDE_SEVEN_DAY_QUOTA_TIER,
            now_ms + CLAUDE_QUOTA_OBSERVATION_NO_RESET_TTL_MS,
        )
        .is_none());

        let stored = store
            .accounts
            .iter_mut()
            .find(|stored| stored.id == account.id)
            .unwrap();
        stored.quota_window_observations.insert(
            CLAUDE_FABLE_QUOTA_TIER.to_string(),
            AccountQuotaWindowObservation {
                utilization: Some(0.40),
                resets_at_ms: Some(
                    now_ms
                        + CLAUDE_WEEKLY_OBSERVATION_MAX_FUTURE_MS
                        + CLAUDE_QUOTA_OBSERVATION_CLOCK_SKEW_MS
                        + 1,
                ),
                observed_at_ms: now_ms,
                auth_identity_generation: generation,
                source: CLAUDE_RATELIMIT_7D_OI_SOURCE.to_string(),
                fable_entitlement_evidence: None,
            },
        );
        assert!(
            active_account_quota_window_observation(stored, CLAUDE_FABLE_QUOTA_TIER, now_ms,)
                .is_none()
        );

        let (recovered, changed) = store
            .record_quota_window_observations(
                &account.id,
                ProviderType::ClaudeOAuth,
                generation,
                [AccountQuotaWindowObservationDraft {
                    tier_name: CLAUDE_FABLE_QUOTA_TIER,
                    utilization: Some(0.41),
                    resets_at_ms: Some(now_ms + 60_000),
                    observed_at_ms: now_ms + 1,
                    fable_entitlement_evidence: None,
                }],
                now_ms + 1,
            )
            .unwrap();
        assert!(changed);
        assert!(active_account_quota_window_observation(
            &recovered,
            CLAUDE_FABLE_QUOTA_TIER,
            now_ms + 1,
        )
        .is_some());
    }

    #[test]
    fn quota_refresh_only_clears_the_rate_limit_reset_it_observed() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::QoderCosy);
        input.id = Some("qoder-quota-cas".to_string());
        input.profile = Some(json!({
            "site": "global",
            "credentialRail": "global_oauth",
            "refreshMode": "cosy",
            "uid": "qoder-user",
            "machineId": "0123456789abcdef0123456789abcdef0123"
        }));
        input.raw = Some(json!({"qoderSecrets": {"machineToken": "machine-token"}}));
        input.access_token = Some("qoder-access".to_string());
        input.refresh_token = Some("qoder-refresh".to_string());
        input.rate_limited_until = Some(2_000);
        store.upsert(input);

        let cleared = store
            .mark_refresh_success(
                "qoder-quota-cas",
                AccountRefreshUpdate {
                    clear_rate_limited_until_if: Some(2_000),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(cleared.rate_limited_until.is_none());

        store.mark_rate_limited_until("qoder-quota-cas", 3_000);
        let preserved = store
            .mark_refresh_success(
                "qoder-quota-cas",
                AccountRefreshUpdate {
                    clear_rate_limited_until_if: Some(2_000),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(preserved.rate_limited_until, Some(3_000));

        let replaced = store
            .mark_refresh_success(
                "qoder-quota-cas",
                AccountRefreshUpdate {
                    clear_rate_limited_until_if: Some(3_000),
                    rate_limited_until: Some(4_000),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(replaced.rate_limited_until, Some(4_000));
    }

    #[test]
    fn fresh_qoder_exhaustion_blocks_until_the_quota_reset() {
        let now_ms = 1_000_000_000;
        let reset_at = now_ms + 30 * 60 * 1000;
        let account = quota_account(
            ProviderType::QoderCosy,
            now_ms,
            json!({"qoderQuota": {"exhausted": true}}),
            vec![AccountQuotaTier {
                name: "qoder_user".to_string(),
                utilization: Some(1.0),
                resets_at: Some(reset_at),
                ..Default::default()
            }],
        );

        let block = active_account_usage_block(&account, now_ms).unwrap();
        assert_eq!(block.kind, AccountUsageBlockKind::QuotaExhausted);
        assert_eq!(block.scope, "qoder_account");
        assert_eq!(block.until_ms, reset_at);
    }

    #[test]
    fn expired_rate_limit_does_not_hide_fresh_explicit_quota_exhaustion() {
        let now_ms = 1_000_000_000;
        let account = quota_account(
            ProviderType::CodexOAuth,
            now_ms,
            json!({
                "subscriptionEvidence": {
                    "usageAllowed": false,
                    "usageLimitReached": true
                }
            }),
            vec![AccountQuotaTier {
                name: "seven_day".to_string(),
                utilization: Some(1.0),
                resets_at: Some(now_ms + 7 * 24 * 60 * 60 * 1000),
                ..Default::default()
            }],
        );
        let mut store = AccountStore {
            accounts: vec![account],
            ..Default::default()
        };
        store.mark_rate_limited_until("quota-account", now_ms + 60_000);

        let account = store
            .accounts
            .iter()
            .find(|account| account.id == "quota-account")
            .expect("account");
        let block = active_account_usage_block(account, now_ms + 90_000).expect("quota block");
        assert_eq!(block.kind, AccountUsageBlockKind::QuotaExhausted);
        assert!(account.last_refresh_error.is_none());
    }

    #[test]
    fn personal_credits_only_override_codex_quota_for_opted_in_share() {
        let now_ms = 1_000_000_000;
        let account = quota_account(
            ProviderType::CodexOAuth,
            now_ms,
            json!({
                "subscriptionEvidence": {
                    "usageAllowed": false,
                    "usageLimitReached": true
                },
                "personalCredits": {
                    "available": true,
                    "balance": "0.01"
                }
            }),
            vec![AccountQuotaTier {
                name: "five_hour".to_string(),
                utilization: Some(1.0),
                resets_at: Some(now_ms + 60_000),
                ..Default::default()
            }],
        );

        assert!(active_account_usage_block(&account, now_ms).is_some());
        assert!(active_account_usage_block_for_share(&account, now_ms, false).is_some());
        assert!(active_account_usage_block_for_share(&account, now_ms, true).is_none());

        let mut rate_limited = account.clone();
        rate_limited.rate_limited_until = Some(now_ms + 60_000);
        assert_eq!(
            active_account_usage_block_for_share(&rate_limited, now_ms, true)
                .map(|block| block.kind),
            Some(AccountUsageBlockKind::RateLimited)
        );
    }

    #[test]
    fn kiro_exhaustion_only_blocks_when_overage_is_disabled() {
        let now_ms = 1_000_000_000;
        let tier = AccountQuotaTier {
            name: "kiro_agentic_requests".to_string(),
            utilization: Some(1.0),
            resets_at: Some(now_ms + 20 * 60 * 1000),
            ..Default::default()
        };
        let overage = quota_account(
            ProviderType::KiroOAuth,
            now_ms,
            json!({"overageEnabled": true}),
            vec![tier.clone()],
        );
        let capped = quota_account(
            ProviderType::KiroOAuth,
            now_ms,
            json!({"overageEnabled": false}),
            vec![tier],
        );

        assert!(active_account_usage_block(&overage, now_ms).is_none());
        assert!(active_account_usage_block(&capped, now_ms).is_some());
    }

    #[test]
    fn kiro_non_inference_resource_exhaustion_does_not_block_generation() {
        let now_ms = 1_000_000_000;
        let account = quota_account(
            ProviderType::KiroOAuth,
            now_ms,
            json!({"overageEnabled": false}),
            vec![
                AccountQuotaTier {
                    name: "kiro_code_review".to_string(),
                    utilization: Some(1.0),
                    resets_at: Some(now_ms + 60_000),
                    ..Default::default()
                },
                AccountQuotaTier {
                    name: KIRO_AGENTIC_REQUESTS_QUOTA_TIER.to_string(),
                    utilization: Some(0.5),
                    resets_at: Some(now_ms + 20 * 60 * 1000),
                    ..Default::default()
                },
            ],
        );

        assert!(active_account_usage_block(&account, now_ms).is_none());
    }

    #[test]
    fn kiro_block_expiry_uses_only_the_inference_resource_reset() {
        let now_ms = 1_000_000_000;
        let inference_reset = now_ms + 20 * 60 * 1000;
        let account = quota_account(
            ProviderType::KiroOAuth,
            now_ms,
            json!({"overageEnabled": false}),
            vec![
                AccountQuotaTier {
                    name: "kiro_code_review".to_string(),
                    utilization: Some(1.0),
                    resets_at: Some(now_ms + 60_000),
                    ..Default::default()
                },
                AccountQuotaTier {
                    name: KIRO_AGENTIC_REQUESTS_QUOTA_TIER.to_string(),
                    utilization: Some(1.0),
                    resets_at: Some(inference_reset),
                    ..Default::default()
                },
            ],
        );

        assert_eq!(
            active_account_usage_block(&account, now_ms).map(|block| block.until_ms),
            Some(inference_reset)
        );
    }

    #[test]
    fn upserts_and_finds_account_by_provider_type() {
        let mut store = AccountStore::default();
        let account = store.upsert(UpsertAccountInput {
            id: Some("a1".to_string()),
            provider_type: ProviderType::ClaudeOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some("token".to_string()),
            refresh_token: Some("refresh".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: vec!["openid".to_string()],
            profile: None,
            raw: None,
            subscription_level: Some("pro".to_string()),
            entitlement_status: None,
            quota: None,
            quota_percent: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });

        assert_eq!(account.id, "a1");
        assert_eq!(
            store
                .find_for_provider(ProviderType::ClaudeOAuth, None)
                .unwrap()
                .access_token
                .as_deref(),
            Some("token")
        );
        assert_eq!(account.refresh_token.as_deref(), Some("refresh"));
        assert_eq!(account.scopes, vec!["openid"]);
        assert!(store
            .find_for_provider(ProviderType::CodexOAuth, Some("a1"))
            .is_none());
    }

    #[test]
    fn capability_observations_default_preserve_and_drop_at_identity_boundaries() {
        let legacy: Account = serde_json::from_value(json!({
            "id": "legacy-gemini",
            "providerType": "gemini_cli"
        }))
        .unwrap();
        assert!(legacy.capability_observations.is_empty());

        let mut store = AccountStore::default();
        let mut initial = fixture_input(ProviderType::GeminiCli);
        initial.id = Some("gemini-evidence-account".to_string());
        initial.email = Some("before@example.com".to_string());
        initial.access_token = Some("access-before".to_string());
        let created = store.upsert(initial);
        let observed = store
            .mark_refresh_success(
                &created.id,
                AccountRefreshUpdate {
                    capability_observations: vec![
                        AccountCapabilityObservationDraft::gemini_project(true, 1_000, None),
                    ],
                    ..Default::default()
                },
            )
            .unwrap();
        let evidence_generation = observed
            .capability_observations
            .values()
            .next()
            .unwrap()
            .auth_identity_generation;

        let mut relogin = fixture_input(ProviderType::GeminiCli);
        relogin.id = Some(created.id.clone());
        relogin.email = Some("after@example.com".to_string());
        relogin.access_token = Some("access-after".to_string());
        let relogged = store.upsert(relogin);
        assert!(relogged.auth_identity_generation > evidence_generation);
        assert_eq!(
            relogged
                .capability_observations
                .values()
                .next()
                .unwrap()
                .auth_identity_generation,
            evidence_generation
        );

        let mut changed_provider = fixture_input(ProviderType::AntigravityOAuth);
        changed_provider.id = Some(created.id);
        changed_provider.access_token = Some("antigravity-access".to_string());
        let changed_provider = store.upsert(changed_provider);
        assert!(changed_provider.capability_observations.is_empty());
    }

    #[test]
    fn upsert_preserves_manual_subscription_expiry_without_exposing_import_fields() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-account".to_string());
        store.upsert(input);
        store
            .set_manual_subscription_expiry(
                "claude-account",
                Some(1_786_924_800_000),
                1_784_000_000_000,
            )
            .unwrap();
        let refreshed = store
            .mark_refresh_success(
                "claude-account",
                AccountRefreshUpdate {
                    access_token: Some("refreshed".to_string()),
                    quota: Some(AccountQuota {
                        success: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            refreshed.manual_subscription_expires_at_ms,
            Some(1_786_924_800_000)
        );

        let imported: UpsertAccountInput = serde_json::from_value(json!({
            "id": "claude-account",
            "providerType": "claude_oauth",
            "accessToken": "replacement",
            "manualSubscriptionExpiresAtMs": 1,
            "manualSubscriptionExpiryUpdatedAtMs": 2
        }))
        .unwrap();
        let updated = store.upsert(imported);

        assert_eq!(updated.access_token.as_deref(), Some("replacement"));
        assert_eq!(
            updated.manual_subscription_expires_at_ms,
            Some(1_786_924_800_000)
        );
        assert_eq!(
            updated.manual_subscription_expiry_updated_at_ms,
            Some(1_784_000_000_000)
        );

        let persisted = serde_json::to_value(&store).unwrap();
        assert_eq!(
            persisted.pointer("/accounts/0/manualSubscriptionExpiresAtMs"),
            Some(&json!(1_786_924_800_000_i64))
        );
        let reloaded: AccountStore = serde_json::from_value(persisted).unwrap();
        assert_eq!(
            reloaded.accounts[0].manual_subscription_expires_at_ms,
            Some(1_786_924_800_000)
        );
        assert_eq!(
            reloaded.accounts[0].manual_subscription_expiry_updated_at_ms,
            Some(1_784_000_000_000)
        );

        let mut changed_type = fixture_input(ProviderType::CodexOAuth);
        changed_type.id = Some("claude-account".to_string());
        let changed_type = store.upsert(changed_type);
        assert_eq!(changed_type.manual_subscription_expires_at_ms, None);
        assert_eq!(changed_type.manual_subscription_expiry_updated_at_ms, None);
    }

    #[test]
    fn refresh_can_explicitly_clear_a_stale_subscription_level() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-stale-plan".to_string());
        input.subscription_level = Some("Claude Max 20x".to_string());
        store.upsert(input);

        let refreshed = store
            .mark_refresh_success(
                "claude-stale-plan",
                AccountRefreshUpdate {
                    clear_subscription_level: true,
                    quota: Some(AccountQuota {
                        success: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
            .unwrap();

        assert!(refreshed.subscription_level.is_none());
    }

    #[test]
    fn old_account_json_defaults_manual_subscription_expiry_fields() {
        let store: AccountStore = serde_json::from_value(json!({
            "accounts": [{
                "id": "legacy",
                "providerType": "claude_oauth"
            }]
        }))
        .unwrap();

        assert_eq!(store.accounts[0].manual_subscription_expires_at_ms, None);
        assert_eq!(
            store.accounts[0].manual_subscription_expiry_updated_at_ms,
            None
        );
        assert_eq!(store.accounts[0].manual_subscription_expiry_rule, None);
        assert_eq!(store.accounts[0].auth_identity_generation, 1);
        assert_eq!(store.accounts[0].token_refresh_generation, 0);
    }

    #[test]
    fn account_generations_separate_identity_from_token_and_observation_updates() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::CodexOAuth);
        input.id = Some("generation-account".to_string());
        input.email = Some("owner@example.com".to_string());
        input.access_token = Some("access-1".to_string());
        input.refresh_token = Some("refresh-1".to_string());
        input.scopes = vec!["openid".to_string(), "profile".to_string()];
        input.profile = Some(json!({"sub": "principal-1", "plan": "free"}));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);
        assert_eq!(created.token_refresh_generation, 1);

        let refreshed = store
            .mark_refresh_success(
                "generation-account",
                AccountRefreshUpdate {
                    access_token: Some("access-2".to_string()),
                    refresh_token: Some("refresh-2".to_string()),
                    expires_at: Some(2_000),
                    quota_percent: Some(12.5),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(refreshed.auth_identity_generation, 1);
        assert_eq!(refreshed.token_refresh_generation, 2);

        let observed = store
            .update_entitlement_snapshot(
                "generation-account",
                Some("plus".to_string()),
                Some("active".to_string()),
                3_000,
            )
            .unwrap();
        assert_eq!(observed.auth_identity_generation, 1);
        assert_eq!(observed.token_refresh_generation, 2);

        let enriched = store
            .mark_refresh_success(
                "generation-account",
                AccountRefreshUpdate {
                    scopes: Some(vec!["openid".to_string(), "email".to_string()]),
                    email: Some("OWNER@EXAMPLE.COM".to_string()),
                    profile: Some(json!({
                        "sub": "principal-1",
                        "plan": "pro",
                        "displayName": "Owner"
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(enriched.auth_identity_generation, 1);
        assert_eq!(enriched.token_refresh_generation, 2);

        let changed_principal = store
            .mark_refresh_success(
                "generation-account",
                AccountRefreshUpdate {
                    profile: Some(json!({"sub": "principal-2", "plan": "pro"})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(changed_principal.auth_identity_generation, 2);
        assert_eq!(changed_principal.token_refresh_generation, 2);

        let persisted = serde_json::to_value(&store).unwrap();
        let reloaded: AccountStore = serde_json::from_value(persisted).unwrap();
        assert_eq!(reloaded.accounts[0].auth_identity_generation, 2);
        assert_eq!(reloaded.accounts[0].token_refresh_generation, 2);
    }

    #[test]
    fn qoder_identity_generation_fences_site_principal_organization_and_machine() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::QoderCosy);
        input.id = Some("qoder-generation-account".to_string());
        input.access_token = Some("security-token-1".to_string());
        input.refresh_token = Some("refresh-token-1".to_string());
        input.profile = Some(json!({
            "site": "global",
            "refreshMode": "cosy",
            "uid": "user-a",
            "aid": "account-a",
            "organizationId": "org-a",
            "machineId": "0123456789abcdef0123456789abcdef0123",
            "machineType": "type-a"
        }));
        input.raw = Some(json!({
            "qoderSecrets": {"machineToken": "machine-token-1"}
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);
        assert_eq!(created.token_refresh_generation, 1);

        let token_only = store
            .mark_refresh_success(
                "qoder-generation-account",
                AccountRefreshUpdate {
                    access_token: Some("security-token-2".to_string()),
                    refresh_token: Some("refresh-token-2".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(token_only.auth_identity_generation, 1);
        assert_eq!(token_only.token_refresh_generation, 2);

        for (expected_generation, profile) in [
            (
                2,
                json!({
                    "site": "global", "refreshMode": "cosy", "uid": "user-b",
                    "aid": "account-a", "organizationId": "org-a", "machineId": "0123456789abcdef0123456789abcdef0123"
                }),
            ),
            (
                3,
                json!({
                    "site": "global", "refreshMode": "cosy", "uid": "user-b",
                    "aid": "account-a", "organizationId": "org-b", "machineId": "0123456789abcdef0123456789abcdef0123"
                }),
            ),
            (
                4,
                json!({
                    "site": "global", "refreshMode": "cosy", "uid": "user-b",
                    "aid": "account-a", "organizationId": "org-b", "machineId": "1123456789abcdef0123456789abcdef0123"
                }),
            ),
        ] {
            let changed = store
                .mark_refresh_success(
                    "qoder-generation-account",
                    AccountRefreshUpdate {
                        profile: Some(profile),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(changed.auth_identity_generation, expected_generation);
        }

        let current = store.accounts[0].clone();
        let mut cn = current.clone();
        cn.profile = Some(json!({
            "site": "cn", "refreshMode": "qodercn20", "uid": "user-b",
            "aid": "account-a", "organizationId": "org-b", "machineId": "018f47ec-51d8-4c2a-9c2b-4f859709c9e7"
        }));
        assert!(account_auth_identity_changed(
            &account_auth_identity_snapshot(&current),
            &account_auth_identity_snapshot(&cn)
        ));
    }

    #[test]
    fn codex_identity_generation_includes_verified_subject_and_workspace() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::CodexOAuth);
        input.id = Some("codex-subject-account".to_string());
        input.profile = Some(json!({
            "accountId": "workspace-a",
            "verifiedOpenAiClaims": {
                "subject": "user-a",
                "chatgpt_account_id": "workspace-a"
            }
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);
        assert_eq!(
            store.codex_account_id_for_verified_subject(" user-a "),
            Some("codex-subject-account")
        );
        assert_eq!(store.codex_account_id_for_verified_subject("user-b"), None);

        let moved_workspace = store
            .mark_refresh_success(
                "codex-subject-account",
                AccountRefreshUpdate {
                    profile: Some(json!({
                        "accountId": "workspace-b",
                        "verifiedOpenAiClaims": {
                            "subject": "user-a",
                            "chatgpt_account_id": "workspace-b"
                        }
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(moved_workspace.auth_identity_generation, 2);

        let replaced_subject = store
            .mark_refresh_success(
                "codex-subject-account",
                AccountRefreshUpdate {
                    profile: Some(json!({
                        "accountId": "workspace-b",
                        "verifiedOpenAiClaims": {
                            "subject": "user-b",
                            "chatgpt_account_id": "workspace-b"
                        }
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(replaced_subject.auth_identity_generation, 3);
    }

    #[test]
    fn refresh_identity_replacement_detection_allows_enrichment_but_rejects_switches() {
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-refresh-identity".to_string());
        input.email = Some("owner@example.com".to_string());
        input.profile = Some(json!({
            "accountUUID": "claude-account-a",
            "plan": "max"
        }));
        let account = AccountStore::default().upsert(input);

        assert!(!account_refresh_replaces_auth_identity(
            &account,
            &AccountRefreshUpdate {
                profile: Some(json!({
                    "accountUUID": "CLAUDE-ACCOUNT-A",
                    "plan": "max-20x"
                })),
                ..Default::default()
            }
        ));
        assert!(account_refresh_replaces_auth_identity(
            &account,
            &AccountRefreshUpdate {
                profile: Some(json!({
                    "accountUUID": "claude-account-b",
                    "plan": "max"
                })),
                ..Default::default()
            }
        ));

        let mut unverified_input = fixture_input(ProviderType::ClaudeOAuth);
        unverified_input.id = Some("claude-refresh-enrichment".to_string());
        unverified_input.email = Some("owner@example.com".to_string());
        unverified_input.profile = Some(json!({"plan": "pro"}));
        let unverified = AccountStore::default().upsert(unverified_input);
        assert!(!account_refresh_replaces_auth_identity(
            &unverified,
            &AccountRefreshUpdate {
                profile: Some(json!({
                    "accountUUID": "claude-account-a",
                    "plan": "pro"
                })),
                ..Default::default()
            }
        ));

        let mut codex_input = fixture_input(ProviderType::CodexOAuth);
        codex_input.id = Some("codex-refresh-enrichment".to_string());
        codex_input.profile = Some(json!({
            "verifiedOpenAiClaims": {
                "chatgpt_account_id": "workspace-a",
                "organizations": [{"id": "workspace-a"}]
            },
            "selectedChatgptAccountId": "workspace-a"
        }));
        let codex = AccountStore::default().upsert(codex_input);
        let codex_enrichment = AccountRefreshUpdate {
            profile: Some(json!({
                "verifiedOpenAiClaims": {
                    "subject": "subject-a",
                    "chatgpt_account_id": "workspace-a",
                    "organizations": [{"id": "workspace-a"}]
                },
                "selectedChatgptAccountId": "workspace-a"
            })),
            ..Default::default()
        };
        assert!(!account_refresh_replaces_auth_identity(
            &codex,
            &codex_enrichment
        ));
        let enriched = AccountStore {
            accounts: vec![codex.clone()],
            ..Default::default()
        }
        .mark_refresh_success(&codex.id, codex_enrichment)
        .unwrap();
        assert_eq!(
            enriched.auth_identity_generation,
            codex.auth_identity_generation
        );
    }

    #[test]
    fn account_identity_uses_email_only_without_a_stable_principal() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("email-fallback-account".to_string());
        input.email = Some("Owner@Example.COM".to_string());
        input.profile = Some(json!({"plan": "pro"}));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let same_email = store
            .mark_refresh_success(
                "email-fallback-account",
                AccountRefreshUpdate {
                    email: Some(" owner@example.com ".to_string()),
                    profile: Some(json!({"plan": "max", "displayName": "Owner"})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(same_email.auth_identity_generation, 1);

        let different_email = store
            .mark_refresh_success(
                "email-fallback-account",
                AccountRefreshUpdate {
                    email: Some("other@example.com".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(different_email.auth_identity_generation, 2);
    }

    #[test]
    fn codebuddy_domain_is_a_mutable_site_scoped_routing_attribute() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::CodeBuddyOAuth);
        input.id = Some("codebuddy-domain-account".to_string());
        input.profile = Some(json!({
            "site": "intl",
            "domain": "www.codebuddy.ai",
            "uid": "codebuddy-user",
            "enterpriseId": ""
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);
        assert_eq!(
            store.codebuddy_account_id_for_stable_identity(
                crate::domain::codebuddy::CodeBuddySite::Intl,
                "codebuddy-user",
                ""
            ),
            Some("codebuddy-domain-account")
        );

        let enriched = store
            .mark_refresh_success(
                "codebuddy-domain-account",
                AccountRefreshUpdate {
                    profile: Some(json!({
                        "site": "intl",
                        "domain": "www.codebuddy.ai",
                        "uid": "codebuddy-user",
                        "enterpriseId": "",
                        "nickname": "Owner"
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(enriched.auth_identity_generation, 1);

        let domain_change = AccountRefreshUpdate {
            profile: Some(json!({
                "site": "intl",
                "domain": "www.workbuddy.ai",
                "uid": "codebuddy-user",
                "enterpriseId": ""
            })),
            ..Default::default()
        };
        assert!(!account_refresh_replaces_auth_identity(
            &enriched,
            &domain_change
        ));
        let replaced = store
            .mark_refresh_success("codebuddy-domain-account", domain_change)
            .unwrap();
        assert_eq!(replaced.auth_identity_generation, 1);
        assert_eq!(
            store.codebuddy_account_id_for_stable_identity(
                crate::domain::codebuddy::CodeBuddySite::Intl,
                "codebuddy-user",
                ""
            ),
            Some("codebuddy-domain-account")
        );
    }

    #[test]
    fn kiro_identity_ignores_local_account_id_and_profile_arns() {
        let profiles = [
            json!({"accountId": "kiro_local_refresh_hash"}),
            json!({
                "profileArn": "arn:aws:codewhisperer:us-west-2:123456789012:profile/unique-profile"
            }),
            json!({
                "profileArn": "arn:aws:codewhisperer:us-east-1:638616132270:profile/AAAACCCCXXXX"
            }),
            json!({
                "profileArn": "arn:aws:codewhisperer:us-east-1:699475941385:profile/EHGA3GRVQMUK"
            }),
            json!({
                "profileArn": "arn:aws:codewhisperer:eu-central-1:610548660232:profile/VNECVYCYYAWN"
            }),
        ];

        for (index, profile) in profiles.into_iter().enumerate() {
            let mut store = AccountStore::default();
            let account_id = format!("kiro-local-principal-{index}");
            let mut input = fixture_input(ProviderType::KiroOAuth);
            input.id = Some(account_id.clone());
            input.email = Some("owner@example.com".to_string());
            input.profile = Some(profile);
            let created = store.upsert(input);
            assert_eq!(created.auth_identity_generation, 1);

            let replaced = store
                .mark_refresh_success(
                    &account_id,
                    AccountRefreshUpdate {
                        email: Some("replacement@example.com".to_string()),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(replaced.auth_identity_generation, 2);
        }
    }

    #[test]
    fn kiro_identity_prefers_upstream_subject_over_local_markers() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("kiro-upstream-subject".to_string());
        input.email = Some("owner@example.com".to_string());
        input.profile = Some(json!({
            "accountId": "kiro_local_refresh_hash",
            "profileArn": "arn:aws:codewhisperer:us-east-1:699475941385:profile/EHGA3GRVQMUK"
        }));
        input.raw = Some(json!({
            "tokenResponse": {"sub": "kiro-subject-a"}
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let replacement = AccountRefreshUpdate {
            raw: Some(json!({
                "tokenResponse": {"sub": "kiro-subject-b"}
            })),
            ..Default::default()
        };
        assert!(account_refresh_replaces_auth_identity(
            &created,
            &replacement
        ));
        let replaced = store
            .mark_refresh_success("kiro-upstream-subject", replacement)
            .unwrap();
        assert_eq!(replaced.auth_identity_generation, 2);
    }

    #[test]
    fn kiro_subject_enrichment_does_not_replace_unique_profile_identity() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("kiro-subject-enrichment".to_string());
        input.email = Some("owner@example.com".to_string());
        input.profile = Some(json!({
            "accountId": "kiro_local_refresh_hash",
            "profileArn": "arn:aws:codewhisperer:us-west-2:123456789012:profile/unique-profile"
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let enrichment = AccountRefreshUpdate {
            email: Some("OWNER@EXAMPLE.COM".to_string()),
            raw: Some(json!({
                "tokenResponse": {"sub": "kiro-subject-a"}
            })),
            ..Default::default()
        };
        assert!(!account_refresh_replaces_auth_identity(
            &created,
            &enrichment
        ));
        let enriched = store
            .mark_refresh_success("kiro-subject-enrichment", enrichment)
            .unwrap();
        assert_eq!(enriched.auth_identity_generation, 1);

        assert!(account_refresh_replaces_auth_identity(
            &enriched,
            &AccountRefreshUpdate {
                raw: Some(json!({
                    "tokenResponse": {"sub": "kiro-subject-b"}
                })),
                ..Default::default()
            }
        ));
    }

    #[test]
    fn kiro_subject_promotion_preserves_matching_upstream_user_id() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("kiro-user-subject-promotion".to_string());
        input.raw = Some(json!({"userId": "kiro-user-123"}));
        let created = store.upsert(input);

        let promotion = AccountRefreshUpdate {
            raw: Some(json!({
                "userId": "kiro-user-123",
                "tokenResponse": {"sub": "kiro-subject-123"}
            })),
            ..Default::default()
        };
        assert!(!account_refresh_replaces_auth_identity(
            &created, &promotion
        ));

        let promoted = store
            .mark_refresh_success("kiro-user-subject-promotion", promotion)
            .unwrap();
        assert_eq!(promoted.auth_identity_generation, 1);
    }

    #[test]
    fn kiro_subject_promotion_preserves_matching_upstream_account_id() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("kiro-account-subject-promotion".to_string());
        input.raw = Some(json!({"upstreamAccountId": "kiro-account-123"}));
        let created = store.upsert(input);

        let promotion = AccountRefreshUpdate {
            raw: Some(json!({
                "upstreamAccountId": "kiro-account-123",
                "tokenResponse": {"sub": "kiro-subject-123"}
            })),
            ..Default::default()
        };
        assert!(!account_refresh_replaces_auth_identity(
            &created, &promotion
        ));

        let promoted = store
            .mark_refresh_success("kiro-account-subject-promotion", promotion)
            .unwrap();
        assert_eq!(promoted.auth_identity_generation, 1);
    }

    #[test]
    fn kiro_subject_promotion_rejects_conflicting_weaker_identity() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::KiroOAuth);
        input.id = Some("kiro-conflicting-subject-promotion".to_string());
        input.raw = Some(json!({"userId": "kiro-user-before"}));
        let created = store.upsert(input);

        let conflicting = AccountRefreshUpdate {
            raw: Some(json!({
                "userId": "kiro-user-after",
                "tokenResponse": {"sub": "kiro-subject-after"}
            })),
            ..Default::default()
        };
        assert!(account_refresh_replaces_auth_identity(
            &created,
            &conflicting
        ));

        let replaced = store
            .mark_refresh_success("kiro-conflicting-subject-promotion", conflicting)
            .unwrap();
        assert_eq!(replaced.auth_identity_generation, 2);
    }

    #[test]
    fn account_identity_is_stable_when_principal_moves_between_snapshots() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("principal-source-account".to_string());
        input.profile = Some(json!({"userId": "user-123"}));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let moved = store
            .mark_refresh_success(
                "principal-source-account",
                AccountRefreshUpdate {
                    profile: Some(json!({"plan": "pro"})),
                    raw: Some(json!({"user_id": "user-123"})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(moved.auth_identity_generation, 1);
    }

    #[test]
    fn claude_identity_prefers_account_uuid_and_detects_replacement() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-principal-account".to_string());
        input.email = Some("owner@example.com".to_string());
        input.profile = Some(json!({
            "accountId": "owner@example.com",
            "accountUUID": "claude-account-1"
        }));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let enriched = store
            .mark_refresh_success(
                "claude-principal-account",
                AccountRefreshUpdate {
                    email: Some("OWNER@EXAMPLE.COM".to_string()),
                    profile: Some(json!({
                        "accountId": "owner@example.com",
                        "accountUUID": "claude-account-1",
                        "plan": "max"
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(enriched.auth_identity_generation, 1);

        let replaced = store
            .mark_refresh_success(
                "claude-principal-account",
                AccountRefreshUpdate {
                    profile: Some(json!({
                        "accountId": "owner@example.com",
                        "accountUUID": "claude-account-2"
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(replaced.auth_identity_generation, 2);
    }

    #[test]
    fn claude_stable_principal_enrichment_does_not_stale_email_binding() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-bootstrap-account".to_string());
        input.email = Some("owner@example.com".to_string());
        input.profile = Some(json!({"plan": "pro"}));
        let created = store.upsert(input);
        assert_eq!(created.auth_identity_generation, 1);

        let bootstrapped = store
            .mark_refresh_success(
                "claude-bootstrap-account",
                AccountRefreshUpdate {
                    email: Some("owner@example.com".to_string()),
                    profile: Some(json!({
                        "accountUUID": "claude-account-1",
                        "plan": "pro"
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(bootstrapped.auth_identity_generation, 1);

        let replaced = store
            .mark_refresh_success(
                "claude-bootstrap-account",
                AccountRefreshUpdate {
                    raw: Some(json!({
                        "account": {"uuid": "claude-account-2"}
                    })),
                    profile: Some(json!({"plan": "pro"})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(replaced.auth_identity_generation, 2);
    }

    #[test]
    fn recurring_subscription_rule_replaces_legacy_value_and_survives_refresh() {
        use crate::domain::accounts::subscription_expiry::SubscriptionExpiryCadence;

        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::ClaudeOAuth);
        input.id = Some("claude-recurring".to_string());
        store.upsert(input);
        store
            .set_manual_subscription_expiry(
                "claude-recurring",
                Some(1_786_924_800_000),
                1_784_000_000_000,
            )
            .unwrap();

        let account = store
            .set_subscription_expiry_rule(
                "claude-recurring",
                Some(SubscriptionExpiryRuleDraft {
                    cadence: SubscriptionExpiryCadence::Monthly,
                    month: None,
                    day: 10,
                    time_zone: "Asia/Shanghai".to_string(),
                }),
                1_785_000_000_000,
            )
            .unwrap();
        assert_eq!(account.manual_subscription_expires_at_ms, None);
        assert_eq!(account.manual_subscription_expiry_updated_at_ms, None);
        assert_eq!(
            account
                .manual_subscription_expiry_rule
                .as_ref()
                .map(|rule| (rule.cadence, rule.day, rule.time_zone.as_str())),
            Some((SubscriptionExpiryCadence::Monthly, 10, "Asia/Shanghai"))
        );

        let mut refreshed = fixture_input(ProviderType::ClaudeOAuth);
        refreshed.id = Some("claude-recurring".to_string());
        refreshed.access_token = Some("refreshed-token".to_string());
        let account = store.upsert(refreshed);
        assert!(account.manual_subscription_expiry_rule.is_some());

        let persisted = serde_json::to_value(&store).unwrap();
        assert_eq!(
            persisted.pointer("/accounts/0/manualSubscriptionExpiryRule/cadence"),
            Some(&json!("monthly"))
        );
        let reloaded: AccountStore = serde_json::from_value(persisted).unwrap();
        assert_eq!(
            reloaded.accounts[0].manual_subscription_expiry_rule,
            account.manual_subscription_expiry_rule
        );

        let cleared = store
            .set_subscription_expiry_rule("claude-recurring", None, 1_786_000_000_000)
            .unwrap();
        assert_eq!(cleared.manual_subscription_expiry_rule, None);
        assert_eq!(cleared.manual_subscription_expires_at_ms, None);
    }

    #[test]
    fn recurring_subscription_rule_rejects_unsupported_accounts_and_invalid_shapes() {
        use crate::domain::accounts::subscription_expiry::SubscriptionExpiryCadence;

        let mut store = AccountStore::default();
        for provider_type in [ProviderType::ClaudeOAuth, ProviderType::CodexOAuth] {
            let mut input = fixture_input(provider_type);
            input.id = Some(provider_type.as_str().to_string());
            store.upsert(input);
        }
        let monthly_with_month = SubscriptionExpiryRuleDraft {
            cadence: SubscriptionExpiryCadence::Monthly,
            month: Some(7),
            day: 10,
            time_zone: "UTC".to_string(),
        };

        assert!(matches!(
            store.set_subscription_expiry_rule(
                ProviderType::ClaudeOAuth.as_str(),
                Some(monthly_with_month.clone()),
                1_000,
            ),
            Err(ManualSubscriptionExpiryError::InvalidRule(_))
        ));
        assert!(matches!(
            store.set_subscription_expiry_rule(
                ProviderType::CodexOAuth.as_str(),
                Some(monthly_with_month),
                1_000,
            ),
            Err(ManualSubscriptionExpiryError::Unsupported(
                ProviderType::CodexOAuth
            ))
        ));
    }

    #[test]
    fn grok_upsert_preserves_manual_subscription_expiry_fallback() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::GrokOAuth);
        input.id = Some("grok-account".to_string());
        store.upsert(input);
        store
            .set_manual_subscription_expiry(
                "grok-account",
                Some(1_787_097_600_000),
                1_784_000_000_000,
            )
            .unwrap();

        let mut refreshed = fixture_input(ProviderType::GrokOAuth);
        refreshed.id = Some("grok-account".to_string());
        refreshed.access_token = Some("refreshed-token".to_string());
        let account = store.upsert(refreshed);

        assert_eq!(account.access_token.as_deref(), Some("refreshed-token"));
        assert_eq!(
            account.manual_subscription_expires_at_ms,
            Some(1_787_097_600_000)
        );
        assert_eq!(
            account.manual_subscription_expiry_updated_at_ms,
            Some(1_784_000_000_000)
        );
    }

    #[test]
    fn manual_subscription_expiry_is_restricted_to_manual_capable_accounts() {
        let mut store = AccountStore::default();
        for provider_type in [
            ProviderType::ClaudeOAuth,
            ProviderType::GrokOAuth,
            ProviderType::CodexOAuth,
        ] {
            let mut input = fixture_input(provider_type);
            input.id = Some(provider_type.as_str().to_string());
            store.upsert(input);
        }

        let claude = store
            .set_manual_subscription_expiry(
                ProviderType::ClaudeOAuth.as_str(),
                Some(1_786_924_800_000),
                1_784_000_000_000,
            )
            .unwrap();
        assert_eq!(
            claude.manual_subscription_expires_at_ms,
            Some(1_786_924_800_000)
        );

        let grok = store
            .set_manual_subscription_expiry(
                ProviderType::GrokOAuth.as_str(),
                Some(1_787_097_600_000),
                1_784_000_000_000,
            )
            .unwrap();
        assert_eq!(
            grok.manual_subscription_expires_at_ms,
            Some(1_787_097_600_000)
        );

        assert!(matches!(
            store.set_manual_subscription_expiry(
                ProviderType::CodexOAuth.as_str(),
                Some(1_786_924_800_000),
                1_784_000_000_000,
            ),
            Err(ManualSubscriptionExpiryError::Unsupported(
                ProviderType::CodexOAuth
            ))
        ));
        assert!(matches!(
            store.set_manual_subscription_expiry("missing", None, 1_784_000_000_000),
            Err(ManualSubscriptionExpiryError::NotFound(account_id)) if account_id == "missing"
        ));
        assert!(matches!(
            store.set_manual_subscription_expiry(
                ProviderType::ClaudeOAuth.as_str(),
                Some(0),
                1_784_000_000_000,
            ),
            Err(ManualSubscriptionExpiryError::InvalidTimestamp)
        ));

        let cleared = store
            .set_manual_subscription_expiry(
                ProviderType::ClaudeOAuth.as_str(),
                None,
                1_785_000_000_000,
            )
            .unwrap();
        assert_eq!(cleared.manual_subscription_expires_at_ms, None);
        assert_eq!(
            cleared.manual_subscription_expiry_updated_at_ms,
            Some(1_785_000_000_000)
        );
    }

    #[test]
    fn long_tail_account_fixtures_preserve_profile_raw_subscription_and_quota_shape() {
        let mut store = AccountStore::default();
        let cases = [
            ProviderType::CursorApiKey,
            ProviderType::CursorOAuth,
            ProviderType::GitHubCopilot,
            ProviderType::KiroOAuth,
            ProviderType::DeepSeekAccount,
            ProviderType::AntigravityOAuth,
            ProviderType::AgyOAuth,
            ProviderType::OllamaCloud,
            ProviderType::AwsBedrock,
            ProviderType::Nvidia,
            ProviderType::DeepSeekApi,
        ];

        for provider_type in cases {
            let has_percent_quota = provider_type != ProviderType::OllamaCloud;
            let account = store.upsert(UpsertAccountInput {
                id: Some(format!("acct-{}", provider_type.as_str())),
                provider_type,
                email: Some("owner@example.com".to_string()),
                access_token: Some(format!("access-{}", provider_type.as_str())),
                refresh_token: Some(format!("refresh-{}", provider_type.as_str())),
                id_token: Some(format!("id-{}", provider_type.as_str())),
                token_type: Some("Bearer".to_string()),
                api_key: if matches!(
                    provider_type,
                    ProviderType::CursorApiKey
                        | ProviderType::OllamaCloud
                        | ProviderType::Nvidia
                        | ProviderType::DeepSeekApi
                        | ProviderType::AwsBedrock
                ) {
                    Some(format!("key-{}", provider_type.as_str()))
                } else {
                    None
                },
                extra_headers: None,
                scopes: vec!["profile".to_string(), provider_type.as_str().to_string()],
                profile: Some(json!({
                    "providerType": provider_type.as_str(),
                    "displayName": "Owner"
                })),
                raw: Some(json!({
                    "source": "fixture",
                    "nested": {"providerType": provider_type.as_str()}
                })),
                subscription_level: Some("pro".to_string()),
                entitlement_status: None,
                quota_percent: has_percent_quota.then_some(23.5),
                quota: has_percent_quota.then_some(AccountQuota {
                    success: true,
                    credential_message: Some("ok".to_string()),
                    tiers: vec![AccountQuotaTier {
                        name: provider_type.as_str().to_string(),
                        label: None,
                        utilization: Some(0.235),
                        used: Some(235.0),
                        limit: Some(1000.0),
                        unit: Some("requests".to_string()),
                        resets_at: Some(123456),
                        ..Default::default()
                    }],
                    extra_usage: Some(json!({"raw": true})),
                }),
                quota_refreshed_at: has_percent_quota.then_some(1000),
                quota_next_refresh_at: has_percent_quota.then_some(2000),
                expires_at: Some(3000),
                rate_limited_until: None,
                last_refresh_error: None,
            });

            assert_eq!(account.provider_type, provider_type);
            assert_eq!(
                account
                    .profile
                    .as_ref()
                    .and_then(|value| value.get("providerType")),
                Some(&json!(provider_type.as_str()))
            );
            assert_eq!(
                account
                    .raw
                    .as_ref()
                    .and_then(|value| value.pointer("/nested/providerType")),
                Some(&json!(provider_type.as_str()))
            );
            assert_eq!(account.subscription_level.as_deref(), Some("pro"));
            if provider_type == ProviderType::OllamaCloud {
                assert_eq!(account.quota_percent, None);
                assert!(account.quota.is_none());
                assert_ne!(account.quota_percent, Some(0.0));
            } else {
                assert_eq!(account.quota_percent, Some(23.5));
                assert_eq!(
                    account
                        .quota
                        .as_ref()
                        .and_then(|quota| quota.tiers.first())
                        .map(|tier| tier.name.as_str()),
                    Some(provider_type.as_str())
                );
            }
        }
    }

    #[test]
    fn records_refresh_success_and_failure_without_losing_profile_context() {
        let mut store = AccountStore::default();
        store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type: ProviderType::CodexOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some("old-token".to_string()),
            refresh_token: Some("old-refresh".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: vec!["openid".to_string()],
            profile: Some(json!({"plan": "plus"})),
            raw: Some(json!({"source": "fixture"})),
            subscription_level: Some("plus".to_string()),
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: Some(1000),
            rate_limited_until: None,
            last_refresh_error: Some("previous".to_string()),
        });

        let refreshed = store
            .mark_refresh_success(
                "acct-1",
                AccountRefreshUpdate {
                    access_token: Some("new-token".to_string()),
                    expires_at: Some(2000),
                    quota_percent: Some(12.0),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(refreshed.access_token.as_deref(), Some("new-token"));
        assert_eq!(refreshed.refresh_token.as_deref(), Some("old-refresh"));
        assert_eq!(
            refreshed
                .profile
                .as_ref()
                .and_then(|value| value.get("plan")),
            Some(&json!("plus"))
        );
        assert_eq!(refreshed.quota_percent, Some(12.0));
        assert!(refreshed.last_refresh_error.is_none());

        let failed = store
            .mark_refresh_failure("acct-1", "quota endpoint failed".to_string())
            .unwrap();
        assert_eq!(
            failed.last_refresh_error.as_deref(),
            Some("quota endpoint failed")
        );
        assert_eq!(failed.access_token.as_deref(), Some("new-token"));
    }

    #[test]
    fn codex_workspace_selection_rejects_openai_platform_organizations() {
        let mut store = AccountStore::default();
        store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type: ProviderType::CodexOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some("access".to_string()),
            refresh_token: Some("refresh".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: Some(json!({
                "chatgpt_account_id": "d07622d1-6efc-439e-b6ca-357788e472d5",
                "verifiedOpenAiClaims": {
                    "chatgpt_account_id": "d07622d1-6efc-439e-b6ca-357788e472d5",
                    "organizations": [
                        {"id": "org-7g10IS0HCyw57L2eUZEZmR8t", "name": "Personal"}
                    ]
                },
                "organizations": [
                    {"id": "org-7g10IS0HCyw57L2eUZEZmR8t", "name": "Personal"}
                ],
                "selectedChatgptAccountId": "org-7g10IS0HCyw57L2eUZEZmR8t"
            })),
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });

        let account = store
            .accounts
            .iter()
            .find(|account| account.id == "acct-1")
            .unwrap();
        assert_eq!(
            effective_codex_workspace_id(account).as_deref(),
            Some("d07622d1-6efc-439e-b6ca-357788e472d5")
        );

        let account = store
            .select_codex_workspace("acct-1", "d07622d1-6efc-439e-b6ca-357788e472d5")
            .unwrap();
        assert_eq!(
            selected_codex_workspace_id(&account).as_deref(),
            Some("d07622d1-6efc-439e-b6ca-357788e472d5")
        );
        assert_eq!(codex_workspace_options(&account).len(), 1);
        assert!(store
            .select_codex_workspace("acct-1", "org-7g10IS0HCyw57L2eUZEZmR8t")
            .is_err());
    }

    #[test]
    fn codex_effective_workspace_prefers_verified_default_over_sorted_options() {
        let mut store = AccountStore::default();
        let mut profile = Some(json!({}));
        set_codex_workspace_provenance(
            &mut profile,
            "workspace-a-team",
            "authenticated_discovery",
            123,
        );
        set_verified_openai_claims(
            &mut profile,
            Some(json!({"chatgpt_account_id": "workspace-z-default"})),
        );
        let account = store.upsert(UpsertAccountInput {
            id: Some("acct-effective-workspace".to_string()),
            provider_type: ProviderType::CodexOAuth,
            profile,
            ..fixture_input(ProviderType::CodexOAuth)
        });

        assert_eq!(
            codex_workspace_options(&account)
                .first()
                .map(|workspace| workspace.id.as_str()),
            Some("workspace-a-team")
        );
        assert_eq!(
            effective_codex_workspace_id(&account).as_deref(),
            Some("workspace-z-default")
        );
    }

    #[test]
    fn codex_authenticated_provenance_is_a_trusted_workspace_option() {
        let mut store = AccountStore::default();
        let mut profile = Some(json!({"chatgpt_account_id": "workspace-1"}));
        set_codex_workspace_provenance(&mut profile, "workspace-1", "authenticated_discovery", 123);
        let account = store.upsert(UpsertAccountInput {
            id: Some("acct-provenance".to_string()),
            provider_type: ProviderType::CodexOAuth,
            profile,
            ..fixture_input(ProviderType::CodexOAuth)
        });

        assert_eq!(codex_workspace_options(&account).len(), 1);
        assert_eq!(
            trusted_codex_workspace(&account),
            Some(TrustedCodexWorkspace {
                id: "workspace-1".to_string(),
                source: "authenticated_discovery".to_string(),
            })
        );
        assert_eq!(
            account
                .profile
                .as_ref()
                .and_then(|profile| profile.pointer("/codexWorkspaceProvenance/verifiedAt"))
                .and_then(Value::as_i64),
            Some(123)
        );
    }

    #[test]
    fn codex_verified_claims_take_precedence_and_provenance_can_be_scrubbed() {
        let mut profile = Some(json!({}));
        set_codex_workspace_provenance(
            &mut profile,
            "workspace-migrated",
            "authenticated_discovery",
            123,
        );
        set_verified_openai_claims(
            &mut profile,
            Some(json!({"chatgpt_account_id": "workspace-signed"})),
        );
        let mut account = AccountStore::default().upsert(UpsertAccountInput {
            id: Some("acct-provenance-priority".to_string()),
            provider_type: ProviderType::CodexOAuth,
            profile,
            ..fixture_input(ProviderType::CodexOAuth)
        });

        assert_eq!(
            trusted_codex_workspace(&account),
            Some(TrustedCodexWorkspace {
                id: "workspace-signed".to_string(),
                source: "verified_openai_token".to_string(),
            })
        );
        clear_codex_workspace_provenance(&mut account.profile);
        assert!(account
            .profile
            .as_ref()
            .and_then(|profile| profile.get("codexWorkspaceProvenance"))
            .is_none());
        assert_eq!(
            effective_codex_workspace_id(&account).as_deref(),
            Some("workspace-signed")
        );
    }

    #[test]
    fn codex_workspace_change_invalidates_workspace_scoped_quota_cache() {
        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::CodexOAuth);
        input.id = Some("acct-workspace-cache".to_string());
        let mut profile = Some(json!({
            "verifiedOpenAiClaims": {
                "chatgpt_account_id": "account-default"
            },
            "selectedChatgptAccountId": "account-default"
        }));
        set_codex_workspace_provenance(
            &mut profile,
            "account-team",
            "authenticated_discovery",
            123,
        );
        input.profile = profile;
        input.raw = Some(json!({
            "bankedReset": {"availableCount": 2},
            "rate_limit_reset_credits": {"available_count": 2},
            "unrelated": "preserved"
        }));
        input.subscription_level = Some("ChatGPT Plus".to_string());
        input.entitlement_status = Some("active".to_string());
        input.quota_percent = Some(50.0);
        input.quota = Some(AccountQuota {
            success: true,
            extra_usage: Some(json!({
                "bankedReset": {
                    "workspaceId": "account-default",
                    "availableCount": 2
                }
            })),
            ..Default::default()
        });
        input.quota_refreshed_at = Some(1_000);
        input.quota_next_refresh_at = Some(2_000);
        input.rate_limited_until = Some(3_000);
        input.last_refresh_error = Some("old workspace error".to_string());
        store.upsert(input);

        let account = store
            .select_codex_workspace("acct-workspace-cache", "account-team")
            .unwrap();

        assert_eq!(
            selected_codex_workspace_id(&account).as_deref(),
            Some("account-team")
        );
        assert!(account.subscription_level.is_none());
        assert!(account.entitlement_status.is_none());
        assert!(account.quota_percent.is_none());
        assert!(account.quota.is_none());
        assert!(account.quota_refreshed_at.is_none());
        assert!(account.quota_next_refresh_at.is_none());
        assert!(account.rate_limited_until.is_none());
        assert!(account.last_refresh_error.is_none());
        let raw = account.raw.as_ref().unwrap();
        assert!(raw.get("bankedReset").is_none());
        assert!(raw.get("rate_limit_reset_credits").is_none());
        assert_eq!(raw["unrelated"], "preserved");
    }

    #[test]
    fn codex_workspace_selection_ignores_unverified_profile_fields() {
        let mut store = AccountStore::default();
        let account = store.upsert(UpsertAccountInput {
            id: Some("acct-unverified".to_string()),
            provider_type: ProviderType::CodexOAuth,
            profile: Some(json!({
                "chatgpt_account_id": "attacker-account",
                "organizations": [{"id": "attacker-team"}]
            })),
            ..fixture_input(ProviderType::CodexOAuth)
        });
        assert!(codex_workspace_options(&account).is_empty());
        assert!(store
            .select_codex_workspace("acct-unverified", "attacker-team")
            .is_err());
    }

    #[test]
    fn codex_refresh_preserves_verified_workspace_state_without_new_id_token() {
        let mut store = AccountStore::default();
        let mut profile = Some(json!({"chatgpt_account_id": "account-default"}));
        set_codex_workspace_provenance(
            &mut profile,
            "account-team",
            "authenticated_discovery",
            123,
        );
        set_verified_openai_claims(
            &mut profile,
            Some(json!({"chatgpt_account_id": "account-default"})),
        );
        store.upsert(UpsertAccountInput {
            id: Some("acct-refresh".to_string()),
            provider_type: ProviderType::CodexOAuth,
            profile,
            ..fixture_input(ProviderType::CodexOAuth)
        });
        store
            .select_codex_workspace("acct-refresh", "account-team")
            .unwrap();

        let refreshed = store
            .mark_native_refresh_success(
                "acct-refresh",
                AccountRefreshUpdate {
                    access_token: Some("new-access".to_string()),
                    profile: Some(json!({"chatgpt_account_id": "account-default"})),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            selected_codex_workspace_id(&refreshed).as_deref(),
            Some("account-team")
        );
        assert_eq!(codex_workspace_options(&refreshed).len(), 2);
    }

    #[test]
    fn native_refresh_invalid_grants_require_relogin_after_threshold() {
        let mut store = AccountStore::default();
        store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type: ProviderType::ClaudeOAuth,
            email: None,
            access_token: None,
            refresh_token: Some("refresh".to_string()),
            id_token: None,
            token_type: None,
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: None,
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });

        let network_failure = store
            .mark_native_refresh_failure(
                "acct-1",
                "network unavailable".to_string(),
                OAuthErrorKind::Network,
            )
            .unwrap();
        assert_eq!(network_failure.refresh_consecutive_failures, 0);
        assert!(!network_failure.needs_relogin);

        let first = store
            .mark_native_refresh_failure_with_threshold(
                "acct-1",
                "invalid grant".to_string(),
                OAuthErrorKind::InvalidGrant,
                2,
                false,
            )
            .unwrap();
        assert_eq!(first.refresh_consecutive_failures, 1);
        assert!(!first.needs_relogin);

        let second = store
            .mark_native_refresh_failure_with_threshold(
                "acct-1",
                "invalid grant".to_string(),
                OAuthErrorKind::InvalidGrant,
                2,
                false,
            )
            .unwrap();
        assert_eq!(second.refresh_consecutive_failures, 2);
        assert!(second.needs_relogin);

        let replay_rejected = store
            .mark_native_refresh_failure_with_threshold(
                "acct-1",
                "OAuth refresh failed: [REDACTED]".to_string(),
                OAuthErrorKind::InvalidGrant,
                20,
                invalid_grant_requires_immediate_relogin("invalid_grant: refresh_token_reused"),
            )
            .unwrap();
        assert!(replay_rejected.needs_relogin);
        assert_eq!(
            replay_rejected.last_refresh_error.as_deref(),
            Some("OAuth refresh failed: [REDACTED]")
        );

        let recovered = store
            .mark_native_refresh_success(
                "acct-1",
                AccountRefreshUpdate {
                    access_token: Some("new-token".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(recovered.refresh_consecutive_failures, 0);
        assert!(!recovered.needs_relogin);
        assert!(recovered.last_refresh_error.is_none());
    }

    #[test]
    fn update_entitlement_snapshot_preserves_tier_and_entitlement_status() {
        let mut store = AccountStore::default();
        let inserted = store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type: ProviderType::GrokOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some("token".to_string()),
            refresh_token: Some("refresh".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: Some(json!({"source": "fixture"})),
            raw: None,
            subscription_level: Some("GrokPro".to_string()),
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });
        assert_eq!(inserted.subscription_level.as_deref(), Some("SuperGrok"));

        let account = store
            .update_entitlement_snapshot(
                "acct-1",
                Some("GrokPro".to_string()),
                Some("denied".to_string()),
                1_234,
            )
            .unwrap();

        assert_eq!(account.subscription_level.as_deref(), Some("SuperGrok"));
        assert_eq!(account.entitlement_status.as_deref(), Some("denied"));
        let profile = account.profile.as_ref().unwrap();
        assert_eq!(profile["subscriptionTier"], json!("SuperGrok"));
        assert_eq!(profile["entitlementStatus"], json!("denied"));
        assert_eq!(profile["entitlementUpdatedAtMs"], json!(1_234));
    }

    #[test]
    fn grok_capabilities_are_fail_closed_and_persist_only_supported_evidence() {
        assert!(parse_grok_capability_config("").is_empty());
        assert_eq!(
            parse_grok_capability_config("websocket, image_edit,unknown"),
            ["image_edit".to_string(), "websocket".to_string()]
                .into_iter()
                .collect()
        );
        assert_eq!(parse_grok_capability_config("all").len(), 5);

        let mut store = AccountStore::default();
        let mut input = fixture_input(ProviderType::GrokOAuth);
        input.id = Some("grok-capability-account".to_string());
        store.upsert(input);
        let now_ms = crate::infra::time::now_ms().min(i64::MAX as u128) as i64;
        assert!(!grok_account_capability_evidence_present(
            &store.accounts[0],
            GrokAccountCapability::Websocket
        ));

        assert!(store.record_grok_capability_evidence(
            "grok-capability-account",
            GrokAccountCapability::Websocket,
            "upstream_success",
            now_ms,
        ));
        assert!(store.record_grok_capability_evidence(
            "grok-capability-account",
            GrokAccountCapability::Websocket,
            "upstream_success",
            now_ms.saturating_add(1_000),
        ));
        let account = &store.accounts[0];
        assert!(grok_account_capability_evidence_present(
            account,
            GrokAccountCapability::Websocket
        ));
        assert_eq!(
            account
                .capability_observations
                .get("grok_code_plan:websocket")
                .map(|observation| observation.observed_at_ms),
            Some(now_ms.saturating_add(1_000))
        );
    }

    #[test]
    fn grok_relogin_for_the_same_verified_subject_preserves_capability_evidence() {
        let mut store = AccountStore::default();
        let mut initial = fixture_input(ProviderType::GrokOAuth);
        initial.id = Some("grok-relogin-account".to_string());
        initial.profile = Some(json!({
            "verifiedGrokClaims": {
                "subject": "grok-subject",
                "email": "before@example.com"
            }
        }));
        let initial = store.upsert(initial);
        assert!(store.record_grok_capability_evidence(
            &initial.id,
            GrokAccountCapability::Websocket,
            "upstream_success",
            crate::infra::time::now_ms().min(i64::MAX as u128) as i64,
        ));
        assert!(grok_account_capability_evidence_present(
            &store.accounts[0],
            GrokAccountCapability::Websocket
        ));

        let mut relogin = fixture_input(ProviderType::GrokOAuth);
        relogin.id = Some("grok-relogin-account".to_string());
        relogin.access_token = Some("new-login-access".to_string());
        relogin.profile = Some(json!({
            "verifiedGrokClaims": {
                "subject": "grok-subject",
                "email": "after@example.com"
            }
        }));
        let account = store.upsert(relogin);

        assert_eq!(account.access_token.as_deref(), Some("new-login-access"));
        assert_eq!(
            account
                .profile
                .as_ref()
                .and_then(|profile| profile.pointer("/verifiedGrokClaims/email"))
                .and_then(Value::as_str),
            Some("after@example.com")
        );
        assert!(grok_account_capability_evidence_present(
            &account,
            GrokAccountCapability::Websocket
        ));
        assert_eq!(account.capability_observations.len(), 1);
        assert_eq!(
            account.capability_observations["grok_code_plan:websocket"].auth_identity_generation,
            account.auth_identity_generation
        );
    }

    #[test]
    fn save_encrypts_account_secret_fields_and_load_decrypts_them() {
        let config_dir = std::env::temp_dir().join(format!(
            "tokenswitch-client-account-store-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&config_dir);
        fs::create_dir_all(&config_dir).expect("tempdir");

        let mut store = AccountStore::default();
        store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type: ProviderType::CodexOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some("access-secret".to_string()),
            refresh_token: Some("refresh-secret".to_string()),
            id_token: Some("id-secret".to_string()),
            token_type: Some("Bearer".to_string()),
            api_key: Some("api-secret".to_string()),
            extra_headers: None,
            scopes: Vec::new(),
            profile: None,
            raw: Some(serde_json::json!({
                "clientSecret": "kiro-client-secret",
                "tokenResponse": {
                    "access_token": "nested-snake-access-secret",
                    "refreshToken": "nested-refresh-secret",
                    "id_token": "nested-snake-id-secret"
                },
                "githubToken": "github-token-secret",
                "copilotToken": {"token": "copilot-token-secret"},
                "qoderSecrets": {"machineToken": "qoder-machine-token-secret"},
                "devicePrivateKeyPem": "trae-device-private-key-secret",
                "entry": {"key": "grok-key-secret"},
                "extra_headers": {"x-private": "extra-header-secret"}
            })),
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });

        store.save(&config_dir).expect("save");
        let content = fs::read_to_string(accounts_path(&config_dir)).expect("read accounts");
        assert!(!content.contains("access-secret"));
        assert!(!content.contains("refresh-secret"));
        assert!(!content.contains("kiro-client-secret"));
        assert!(!content.contains("nested-refresh-secret"));
        assert!(!content.contains("nested-snake-access-secret"));
        assert!(!content.contains("nested-snake-id-secret"));
        assert!(!content.contains("github-token-secret"));
        assert!(!content.contains("copilot-token-secret"));
        assert!(!content.contains("qoder-machine-token-secret"));
        assert!(!content.contains("trae-device-private-key-secret"));
        assert!(!content.contains("grok-key-secret"));
        assert!(!content.contains("extra-header-secret"));
        assert!(content.contains(ENCRYPTED_V2_PREFIX));
        assert!(!content.contains(ENCRYPTED_V1_PREFIX));
        assert!(accounts_key_path(&config_dir).exists());

        let loaded = AccountStore::load_or_default(&config_dir).expect("load");
        let account = loaded
            .find_for_provider(ProviderType::CodexOAuth, Some("acct-1"))
            .expect("account");
        assert_eq!(account.access_token.as_deref(), Some("access-secret"));
        assert_eq!(account.refresh_token.as_deref(), Some("refresh-secret"));
        assert_eq!(account.id_token.as_deref(), Some("id-secret"));
        assert_eq!(account.api_key.as_deref(), Some("api-secret"));
        assert_eq!(
            account.raw.as_ref().unwrap()["devicePrivateKeyPem"],
            "trae-device-private-key-secret"
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/clientSecret"))
                .and_then(Value::as_str),
            Some("kiro-client-secret")
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/tokenResponse/refreshToken"))
                .and_then(Value::as_str),
            Some("nested-refresh-secret")
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/tokenResponse/access_token"))
                .and_then(Value::as_str),
            Some("nested-snake-access-secret")
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/copilotToken/token"))
                .and_then(Value::as_str),
            Some("copilot-token-secret")
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/qoderSecrets/machineToken"))
                .and_then(Value::as_str),
            Some("qoder-machine-token-secret")
        );
        assert_eq!(
            account
                .raw
                .as_ref()
                .and_then(|value| value.pointer("/extra_headers/x-private"))
                .and_then(Value::as_str),
            Some("extra-header-secret")
        );

        let _ = fs::remove_dir_all(&config_dir);
    }

    #[test]
    fn loading_encrypted_accounts_requires_existing_key_without_creating_one() {
        let config_dir = std::env::temp_dir().join(format!(
            "tokenswitch-client-account-store-missing-key-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&config_dir);
        fs::create_dir_all(&config_dir).expect("tempdir");
        fs::write(
            accounts_path(&config_dir),
            r#"{"accounts":[{"id":"acct-1","providerType":"codex_oauth","accessToken":"ccenc:v1:nonce.body"}]}"#,
        )
        .expect("write accounts");

        let error = AccountStore::load_or_default(&config_dir).expect_err("missing key");
        assert!(error.to_string().contains("accounts encryption key"));
        assert!(!accounts_key_path(&config_dir).exists());

        let _ = fs::remove_dir_all(&config_dir);
    }

    #[test]
    fn legacy_v1_accounts_are_read_and_migrated_on_save() {
        let config_dir = account_store_test_dir("v1-migration");
        fs::create_dir_all(&config_dir).expect("tempdir");
        let root_key = load_or_create_accounts_key(&config_dir).expect("root key");
        let encrypted = encrypt_secret_v1("legacy-access-secret", &root_key).expect("encrypt v1");
        let value = json!({
            "accounts": [{
                "id": "legacy-account",
                "providerType": "grok_oauth",
                "accessToken": encrypted
            }]
        });
        fs::write(
            accounts_path(&config_dir),
            serde_json::to_vec_pretty(&value).unwrap(),
        )
        .unwrap();

        let store = AccountStore::load_or_default(&config_dir).expect("load v1");
        assert_eq!(
            store.accounts[0].access_token.as_deref(),
            Some("legacy-access-secret")
        );
        store.save(&config_dir).expect("migrate to v2");
        let persisted = fs::read_to_string(accounts_path(&config_dir)).unwrap();
        assert!(persisted.contains(ENCRYPTED_V2_PREFIX));
        assert!(!persisted.contains(ENCRYPTED_V1_PREFIX));

        fs::remove_dir_all(config_dir).unwrap();
    }

    #[test]
    fn v2_aad_rejects_cross_account_and_cross_field_ciphertext_swaps() {
        let config_dir = account_store_test_dir("v2-aad-swap");
        fs::create_dir_all(&config_dir).expect("tempdir");
        let mut store = AccountStore::default();
        for (id, access, refresh) in [
            ("account-a", "access-a", "refresh-a"),
            ("account-b", "access-b", "refresh-b"),
        ] {
            let mut input = fixture_input(ProviderType::GrokOAuth);
            input.id = Some(id.to_string());
            input.access_token = Some(access.to_string());
            input.refresh_token = Some(refresh.to_string());
            store.upsert(input);
        }
        store.save(&config_dir).expect("save v2");
        let original: Value = serde_json::from_slice(
            &fs::read(accounts_path(&config_dir)).expect("read encrypted accounts"),
        )
        .unwrap();

        let mut cross_account = original.clone();
        let account_a_access = cross_account
            .pointer("/accounts/0/accessToken")
            .cloned()
            .unwrap();
        let account_b_access = cross_account
            .pointer("/accounts/1/accessToken")
            .cloned()
            .unwrap();
        *cross_account
            .pointer_mut("/accounts/0/accessToken")
            .unwrap() = account_b_access;
        *cross_account
            .pointer_mut("/accounts/1/accessToken")
            .unwrap() = account_a_access;
        write_account_store_test_value(&config_dir, &cross_account);
        let error = AccountStore::load_or_default(&config_dir).expect_err("account swap");
        assert!(format!("{error:#}").contains("decrypt account secret"));

        let mut cross_field = original;
        let access = cross_field
            .pointer("/accounts/0/accessToken")
            .cloned()
            .unwrap();
        let refresh = cross_field
            .pointer("/accounts/0/refreshToken")
            .cloned()
            .unwrap();
        *cross_field.pointer_mut("/accounts/0/accessToken").unwrap() = refresh;
        *cross_field.pointer_mut("/accounts/0/refreshToken").unwrap() = access;
        write_account_store_test_value(&config_dir, &cross_field);
        let error = AccountStore::load_or_default(&config_dir).expect_err("field swap");
        assert!(format!("{error:#}").contains("decrypt account secret"));

        fs::remove_dir_all(config_dir).unwrap();
    }

    fn account_store_test_dir(name: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "tokenswitch-client-account-store-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn write_account_store_test_value(config_dir: &Path, value: &Value) {
        fs::write(
            accounts_path(config_dir),
            serde_json::to_vec_pretty(value).unwrap(),
        )
        .unwrap();
    }
}
