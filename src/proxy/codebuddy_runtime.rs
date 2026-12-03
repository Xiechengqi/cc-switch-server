use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OwnedMutexGuard, RwLock};

use crate::domain::codebuddy::{buddy_product_policy, CodeBuddyAccountProfile, CodeBuddySite};
use crate::domain::providers::model::ProviderType;
use crate::infra::resident_memory::ResidentMemoryBudget;

mod claude;
mod codex;
mod images;
mod prompt_compat;
mod reasoning;
mod resident;

pub(crate) use claude::transform_buddy_claude_request;
pub(crate) use codex::normalize_buddy_codex_instructions;
pub(crate) use images::{has_image_input, validate_buddy_source_images};
pub use reasoning::BuddyReasoningDefaultSource;
pub(crate) use reasoning::{clear_buddy_reasoning_controls, requested_buddy_reasoning_effort};

const MAX_RUNTIME_ENTRIES: usize = 128;
const MAX_MODEL_CATALOG_ENTRIES: usize = 256;
const MAX_MODEL_ID_BYTES: usize = 256;
const MAX_STALE_CATALOG_AGE_MS: i64 = 24 * 60 * 60 * 1_000;
pub const CODEBUDDY_MODEL_CATALOG_TTL_MS: i64 = 8 * 60 * 1_000;

const INTL_REVIEWED_MODELS: &[&str] = &[
    "default-model",
    "fast-model",
    "balanced-model",
    "deep-model",
    "gemini-3.1-pro",
    "gemini-3.5-flash",
    "glm-5.3",
    "glm-5.2",
    "glm-5.0",
    "hy3",
    "kimi-k3",
    "kimi-k2.6",
    "kimi-k2.5",
];

const CN_REVIEWED_MODELS: &[&str] = &[
    "default",
    "deepseek-v4-pro",
    "deepseek-v4-flash",
    "deepseek-v3-2-volc",
    "minimax-m3",
    "minimax-m2.7",
    "minimax-m2.5",
    "glm-5.2",
    "glm-5.1",
    "glm-5.0",
    "glm-5.0-turbo",
    "glm-5v-turbo",
    "glm-4.7",
    "glm-4.6",
    "kimi-k3-1",
    "kimi-k2.7",
    "kimi-k2.6",
    "kimi-k2.5",
    "kimi-k2-thinking",
    "hy3",
    "hunyuan-chat",
];

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CodeBuddyRuntimeScope(String);

impl CodeBuddyRuntimeScope {
    /// Management previews have no Provider binding. Keep them in an explicit
    /// namespace rather than inventing a Provider ID or weakening runtime scope.
    #[allow(clippy::too_many_arguments)]
    pub fn account_preview(
        provider_type: ProviderType,
        account_id: &str,
        site: CodeBuddySite,
        domain: &str,
        auth_identity_generation: u64,
        token_refresh_generation: u64,
        account_incarnation: u64,
        request_identity_fingerprint: &str,
    ) -> Result<Self, String> {
        if !provider_type.is_buddy_oauth()
            || account_id.trim().is_empty()
            || request_identity_fingerprint.trim().is_empty()
        {
            return Err("Buddy account catalog scope has an invalid identity".into());
        }
        let domain = site
            .canonical_token_domain(domain)
            .ok_or_else(|| "Buddy account catalog domain is outside its site".to_string())?;
        let mut digest = Sha256::new();
        digest.update(b"tokenswitch-client:buddy-account-catalog:v1\0");
        for component in [
            provider_type.as_str(),
            account_id,
            site.as_str(),
            &domain,
            &auth_identity_generation.to_string(),
            &token_refresh_generation.to_string(),
            &account_incarnation.to_string(),
            request_identity_fingerprint,
        ] {
            digest.update((component.len() as u64).to_be_bytes());
            digest.update(component.as_bytes());
        }
        Ok(Self(format!(
            "buddy-account-catalog-v1:{:x}",
            digest.finalize()
        )))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn derive(
        app: &str,
        provider_id: &str,
        provider_revision: u64,
        runtime_fingerprint: &str,
        account_id: &str,
        site: CodeBuddySite,
        domain: &str,
        auth_identity_generation: u64,
        token_refresh_generation: u64,
        account_incarnation: u64,
        request_identity_fingerprint: &str,
    ) -> Result<Self, String> {
        let required = [
            app.trim(),
            provider_id.trim(),
            runtime_fingerprint.trim(),
            account_id.trim(),
            request_identity_fingerprint.trim(),
        ];
        if required.iter().any(|value| value.is_empty()) {
            return Err("CodeBuddy runtime scope contains an empty identity component".to_string());
        }
        let domain = site.canonical_token_domain(domain).ok_or_else(|| {
            format!(
                "CodeBuddy runtime scope domain is outside the bound {} site",
                site.as_str()
            )
        })?;
        let mut digest = Sha256::new();
        digest.update(b"tokenswitch-client:codebuddy-runtime:v3\0");
        for value in [
            required[0],
            required[1],
            &provider_revision.to_string(),
            required[2],
            required[3],
            site.as_str(),
            &domain,
            &auth_identity_generation.to_string(),
            &token_refresh_generation.to_string(),
            &account_incarnation.to_string(),
            required[4],
        ] {
            digest.update((value.len() as u64).to_be_bytes());
            digest.update(value.as_bytes());
        }
        Ok(Self(format!(
            "codebuddy-runtime-v3:{:x}",
            digest.finalize()
        )))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBuddyModelCapability {
    pub id: String,
    pub display_name: Option<String>,
    pub reasoning_efforts: Vec<String>,
    pub default_reasoning_effort: Option<String>,
    pub reasoning_default_source: Option<BuddyReasoningDefaultSource>,
    pub reasoning_capability_known: bool,
    pub max_input_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub supports_tools: bool,
    pub supports_images: bool,
    pub supports_reasoning: bool,
    pub only_reasoning: bool,
    pub can_disable_thinking: bool,
    pub context_window: Option<u64>,
    pub context_window_lengths: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct CodeBuddyModelCatalog {
    data: Arc<resident::ResidentCatalog>,
    pub fetched_at_ms: i64,
    pub stale: bool,
    expires_at_ms: i64,
    epoch: Option<resident::CatalogEpoch>,
}

impl std::ops::Deref for CodeBuddyModelCatalog {
    type Target = FetchedCodeBuddyModelCatalog;

    fn deref(&self) -> &Self::Target {
        &self.data.value
    }
}

impl PartialEq for CodeBuddyModelCatalog {
    fn eq(&self, other: &Self) -> bool {
        self.data.value == other.data.value
            && self.fetched_at_ms == other.fetched_at_ms
            && self.stale == other.stale
            && self.expires_at_ms == other.expires_at_ms
    }
}

impl CodeBuddyModelCatalog {
    pub(crate) fn epoch_is_current(&self, scope: &CodeBuddyRuntimeScope) -> bool {
        self.epoch
            .as_ref()
            .is_some_and(|epoch| epoch.is_current(scope))
    }

    // TTL fences new admission; an admitted response is not retroactively
    // cancelled merely because time passed. Authoritative revocation still
    // invalidates its epoch and existing settlement preserves observed usage.
    pub(crate) fn admits_generation(&self, scope: &CodeBuddyRuntimeScope, now_ms: i64) -> bool {
        self.epoch_is_current(scope)
            && if self.stale {
                self.is_usable_stale(now_ms)
            } else {
                self.is_fresh(now_ms)
            }
    }

    pub(crate) fn same_snapshot(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }

    pub fn exact_config(&self, model_id: &str) -> Option<&Value> {
        self.raw_configs.get(model_id.trim())
    }

    fn is_fresh(&self, now_ms: i64) -> bool {
        self.expires_at_ms > now_ms
    }

    fn is_usable_stale(&self, now_ms: i64) -> bool {
        now_ms.saturating_sub(self.fetched_at_ms) <= MAX_STALE_CATALOG_AGE_MS
    }

    fn as_stale(&self) -> Self {
        let mut stale = self.clone();
        stale.stale = true;
        stale
    }

    fn retained_bytes(&self) -> usize {
        let enabled_models = self.enabled_models.iter().fold(
            self.enabled_models
                .capacity()
                .saturating_mul(std::mem::size_of::<String>()),
            |bytes, model| bytes.saturating_add(model.capacity()),
        );
        let raw_configs = self
            .raw_configs
            .iter()
            .fold(0_usize, |bytes, (key, value)| {
                bytes
                    .saturating_add(std::mem::size_of::<(String, Value)>())
                    .saturating_add(std::mem::size_of::<usize>() * 3)
                    .saturating_add(key.capacity())
                    .saturating_add(super::request_memory::retained_json_bytes(value))
            });
        let capabilities = self
            .capabilities
            .iter()
            .fold(0_usize, |bytes, (key, capability)| {
                let reasoning = capability.reasoning_efforts.iter().fold(
                    capability
                        .reasoning_efforts
                        .capacity()
                        .saturating_mul(std::mem::size_of::<String>()),
                    |bytes, effort| bytes.saturating_add(effort.capacity()),
                );
                bytes
                    .saturating_add(std::mem::size_of::<(String, CodeBuddyModelCapability)>())
                    .saturating_add(std::mem::size_of::<usize>() * 3)
                    .saturating_add(key.capacity())
                    .saturating_add(capability.id.capacity())
                    .saturating_add(capability.display_name.as_ref().map_or(0, String::capacity))
                    .saturating_add(reasoning)
                    .saturating_add(
                        capability
                            .context_window_lengths
                            .capacity()
                            .saturating_mul(std::mem::size_of::<u64>()),
                    )
                    .saturating_add(
                        capability
                            .default_reasoning_effort
                            .as_ref()
                            .map_or(0, String::capacity),
                    )
            });
        enabled_models
            .saturating_add(std::mem::size_of::<Option<resident::CatalogEpoch>>())
            .saturating_add(
                self.preferred_models
                    .capacity()
                    .saturating_mul(std::mem::size_of::<String>()),
            )
            .saturating_add(
                self.preferred_models
                    .iter()
                    .map(String::capacity)
                    .sum::<usize>(),
            )
            .saturating_add(raw_configs)
            .saturating_add(capabilities)
            .saturating_add(self.exclusions.iter().fold(0usize, |bytes, (id, _)| {
                bytes.saturating_add(id.capacity()).saturating_add(128)
            }))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchedCodeBuddyModelCatalog {
    pub enabled_models: Vec<String>,
    /// Reviewed, enabled models in the active agent's upstream order. The
    /// public list remains sorted independently of automatic model selection.
    pub preferred_models: Vec<String>,
    pub raw_configs: BTreeMap<String, Value>,
    pub capabilities: BTreeMap<String, CodeBuddyModelCapability>,
    /// Bounded reason codes only. Never retain unreviewed model payloads.
    pub exclusions: BTreeMap<String, BuddyModelExclusion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuddyModelExclusion {
    Disabled,
    InactiveAgent,
    Unreviewed,
}

impl BuddyModelExclusion {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "upstream_disabled",
            Self::InactiveAgent => "not_enabled_for_generation_identity",
            Self::Unreviewed => "not_reviewed_by_server",
        }
    }
}

impl FetchedCodeBuddyModelCatalog {
    pub fn exclusion_reason(&self, id: &str) -> &'static str {
        self.exclusions
            .get(id)
            .map(|reason| reason.as_str())
            .unwrap_or("not_authorized_in_bound_catalog")
    }
}

#[derive(Clone)]
pub struct PreparedCodeBuddyRuntime {
    pub provider_type: ProviderType,
    pub scope: CodeBuddyRuntimeScope,
    pub profile: CodeBuddyAccountProfile,
    pub access_token: Arc<str>,
    pub base_url: String,
    pub catalog: CodeBuddyModelCatalog,
    pub account_id: String,
    pub auth_identity_generation: u64,
    pub token_refresh_generation: u64,
    pub account_incarnation: u64,
}

impl PreparedCodeBuddyRuntime {
    pub fn retained_bytes(&self) -> usize {
        self.scope
            .0
            .capacity()
            .saturating_add(self.profile.domain.capacity())
            .saturating_add(self.profile.uid.capacity())
            .saturating_add(self.profile.enterprise_id.capacity())
            .saturating_add(self.profile.name.capacity())
            .saturating_add(self.profile.email.capacity())
            .saturating_add(self.profile.nickname.capacity())
            .saturating_add(self.profile.phone_number.capacity())
            .saturating_add(self.profile.account_type.capacity())
            .saturating_add(self.profile.client_version.capacity())
            .saturating_add(self.profile.product_platform.capacity())
            .saturating_add(self.access_token.len())
            .saturating_add(self.base_url.capacity())
            .saturating_add(self.catalog.retained_bytes())
            .saturating_add(self.account_id.capacity())
    }
}

impl std::fmt::Debug for PreparedCodeBuddyRuntime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedCodeBuddyRuntime")
            .field("provider_type", &self.provider_type)
            .field("scope", &self.scope)
            .field("site", &self.profile.site)
            .field("base_url", &self.base_url)
            .field("account_id", &self.account_id)
            .field("auth_identity_generation", &self.auth_identity_generation)
            .field("token_refresh_generation", &self.token_refresh_generation)
            .field("catalog", &self.catalog)
            .finish_non_exhaustive()
    }
}

pub struct CodeBuddyRuntimeCache {
    catalogs: RwLock<BTreeMap<CodeBuddyRuntimeScope, CodeBuddyModelCatalog>>,
    catalog_flights: Mutex<resident::CatalogFlights>,
    parent: ResidentMemoryBudget,
}

impl std::fmt::Debug for CodeBuddyRuntimeCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CodeBuddyRuntimeCache")
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub fn parse_codebuddy_model_catalog(
    value: &Value,
    site: CodeBuddySite,
) -> Result<FetchedCodeBuddyModelCatalog, String> {
    parse_buddy_model_catalog(value, ProviderType::CodeBuddyOAuth, site)
}

pub fn parse_buddy_model_catalog(
    value: &Value,
    provider_type: ProviderType,
    site: CodeBuddySite,
) -> Result<FetchedCodeBuddyModelCatalog, String> {
    let catalog_agent = buddy_product_policy(provider_type, site)?
        .client_identity
        .catalog_agent();
    if let Some(raw_code) = value.get("code") {
        let code = json_i64(Some(raw_code))
            .ok_or_else(|| "CodeBuddy model catalog has an invalid business code".to_string())?;
        if code != 0 {
            return Err(format!(
                "CodeBuddy model catalog returned business code {code}"
            ));
        }
    }
    let entries = value
        .pointer("/data/models")
        .or_else(|| value.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| "CodeBuddy model catalog must contain data.models array".to_string())?;
    if entries.len() > MAX_MODEL_CATALOG_ENTRIES {
        return Err(format!(
            "CodeBuddy model catalog exceeds {MAX_MODEL_CATALOG_ENTRIES} entries"
        ));
    }

    // Missing agents is the legacy schema. An explicit empty list (or an
    // explicit CLI agent with no models) is an authoritative empty entitlement.
    let agent_models = value
        .pointer("/data/agents")
        .or_else(|| value.get("agents"))
        .map(|agents| -> Result<Vec<String>, String> {
            let agents = agents
                .as_array()
                .ok_or("CodeBuddy agents must be an array")?;
            if agents.len() > MAX_MODEL_CATALOG_ENTRIES {
                return Err("CodeBuddy agents exceed the limit".to_string());
            }
            let mut ids = Vec::new();
            let mut matched = false;
            for agent in agents {
                let name = agent
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("CodeBuddy agent is missing name")?;
                if !name.eq_ignore_ascii_case(catalog_agent) {
                    continue;
                }
                if matched {
                    return Err("Buddy catalog contains duplicate active agents".to_string());
                }
                matched = true;
                let models = agent
                    .get("models")
                    .and_then(Value::as_array)
                    .ok_or("CodeBuddy CLI agent models must be an array")?;
                if models.len() > MAX_MODEL_CATALOG_ENTRIES {
                    return Err("CodeBuddy CLI agent model list exceeds the limit".to_string());
                }
                for id in models {
                    let id = id
                        .as_str()
                        .filter(|id| !id.is_empty() && id.len() <= MAX_MODEL_ID_BYTES)
                        .ok_or("CodeBuddy CLI agent has an invalid model id")?;
                    if !ids.iter().any(|value| value == id) {
                        ids.push(id.to_string());
                    }
                }
            }
            Ok(ids)
        })
        .transpose()?;
    let reviewed = reviewed_models(site);
    let mut seen = BTreeMap::<String, ()>::new();
    let mut enabled_models = Vec::new();
    let mut raw_configs = BTreeMap::new();
    let mut capabilities = BTreeMap::new();
    let mut unreviewed_enabled = 0_usize;
    let mut exclusions = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let object = entry
            .as_object()
            .ok_or_else(|| format!("CodeBuddy model catalog entry {index} must be an object"))?;
        let raw_id = object
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("CodeBuddy model catalog entry {index} is missing id"))?;
        if raw_id.is_empty() || raw_id.trim() != raw_id {
            return Err(format!(
                "CodeBuddy model catalog entry {index} has an invalid id"
            ));
        }
        let id = raw_id.to_string();
        if id.len() > MAX_MODEL_ID_BYTES {
            return Err("CodeBuddy model id exceeds the size limit".to_string());
        }
        if seen.insert(id.clone(), ()).is_some() {
            return Err(format!(
                "CodeBuddy model catalog contains duplicate id {id:?}"
            ));
        }
        let disabled = bool_field(object, "disabled")?.unwrap_or(false)
            || bool_field(object, "enable")?.is_some_and(|enabled| !enabled);
        if disabled {
            exclusions.insert(id, BuddyModelExclusion::Disabled);
            continue;
        }
        if agent_models
            .as_ref()
            .is_some_and(|models| !models.contains(&id))
        {
            exclusions.insert(id, BuddyModelExclusion::InactiveAgent);
            continue;
        }
        if !reviewed.contains(&id.as_str()) {
            unreviewed_enabled = unreviewed_enabled.saturating_add(1);
            exclusions.insert(id, BuddyModelExclusion::Unreviewed);
            continue;
        }
        let capability = codebuddy_model_capability(&id, object)?;
        let reviewed_config = json!({
            "id": capability.id,
            "name": capability.display_name,
            "supportsToolCall": capability.supports_tools,
            "supportsImages": capability.supports_images,
            "supportsReasoning": capability.supports_reasoning,
            "reasoning": {"supportedEfforts": capability.reasoning_efforts, "defaultEffort": capability.default_reasoning_effort},
            "maxInputTokens": capability.max_input_tokens,
            "maxOutputTokens": capability.max_output_tokens,
            "onlyReasoning": capability.only_reasoning,
            "canDisableThinking": capability.can_disable_thinking,
            "contextWindow": {"defaultLength": capability.context_window, "supportedLengths": capability.context_window_lengths},
        });
        enabled_models.push(id.clone());
        raw_configs.insert(id.clone(), reviewed_config);
        capabilities.insert(id, capability);
    }
    if unreviewed_enabled > 0 && enabled_models.is_empty() {
        return Err(
            "CodeBuddy upstream catalog is non-empty but has no reviewed text model".to_string(),
        );
    }
    if unreviewed_enabled > 0 {
        tracing::warn!(
            site = site.as_str(),
            upstream_model_count = entries.len(),
            unreviewed_enabled,
            reviewed_enabled = enabled_models.len(),
            client_version = crate::domain::codebuddy::CODEBUDDY_CLIENT_VERSION,
            "CodeBuddy live catalog contains enabled models outside the reviewed allowlist"
        );
    }
    let preferred_models = agent_models
        .unwrap_or_else(|| enabled_models.clone())
        .into_iter()
        .filter(|model| enabled_models.contains(model))
        .collect();
    enabled_models.sort();
    Ok(FetchedCodeBuddyModelCatalog {
        enabled_models,
        preferred_models,
        raw_configs,
        capabilities,
        exclusions,
    })
}

fn reviewed_models(site: CodeBuddySite) -> &'static [&'static str] {
    match site {
        CodeBuddySite::Intl => INTL_REVIEWED_MODELS,
        CodeBuddySite::Cn => CN_REVIEWED_MODELS,
    }
}

fn codebuddy_model_capability(
    id: &str,
    object: &Map<String, Value>,
) -> Result<CodeBuddyModelCapability, String> {
    let only_reasoning = bool_field(object, "onlyReasoning")?.unwrap_or(false);
    let reasoning = match object.get("reasoning") {
        None | Some(Value::Null) => None,
        Some(Value::Object(reasoning)) => Some(reasoning),
        Some(_) => return Err(format!("CodeBuddy model {id} reasoning must be an object")),
    };
    let advertised_reasoning = bool_field(object, "supportsReasoning")?;
    let reasoning_capability_known =
        advertised_reasoning.is_some() || only_reasoning || reasoning.is_some();
    let supports_reasoning = advertised_reasoning.unwrap_or(only_reasoning || reasoning.is_some());
    // Live Intl catalogs may carry both flags. The model-level lock wins
    // over the nested toggle; it never authorizes disabling reasoning.
    let can_disable_thinking = reasoning
        .map(|reasoning| bool_field(reasoning, "canDisableThinking"))
        .transpose()?
        .flatten()
        .unwrap_or(false)
        && !only_reasoning;
    let parse_effort = |value: &Value| -> Result<Option<String>, String> {
        match value {
            Value::Null => Ok(None),
            Value::String(value) if value.trim().is_empty() => Ok(None),
            Value::String(value) => {
                let value = value.trim().to_ascii_lowercase();
                if matches!(
                    value.as_str(),
                    "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                ) {
                    Ok(Some(value))
                } else {
                    Err(format!(
                        "CodeBuddy model {id} has an unreviewed reasoning effort"
                    ))
                }
            }
            _ => Err(format!(
                "CodeBuddy model {id} reasoning effort must be a string"
            )),
        }
    };
    let mut reasoning_efforts = match reasoning
        .and_then(|reasoning| reasoning.get("supportedEfforts"))
    {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| {
                parse_effort(value)?
                    .ok_or_else(|| format!("CodeBuddy model {id} has an empty reasoning effort"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(format!(
                "CodeBuddy model {id} supportedEfforts must be an array"
            ))
        }
    };
    let mut seen_efforts = std::collections::BTreeSet::new();
    reasoning_efforts.retain(|effort| seen_efforts.insert(effort.clone()));
    let declared_default = reasoning
        .and_then(|value| value.get("defaultEffort"))
        .map(parse_effort)
        .transpose()?
        .flatten();
    let legacy_effort = reasoning
        .and_then(|value| value.get("effort"))
        .map(parse_effort)
        .transpose()?
        .flatten();
    let (default_reasoning_effort, reasoning_default_source) =
        if let Some(default) = declared_default {
            (
                Some(default),
                Some(BuddyReasoningDefaultSource::DeclaredDefault),
            )
        } else if let Some(default) = legacy_effort {
            (Some(default), Some(BuddyReasoningDefaultSource::Legacy))
        } else if reasoning_efforts.len() == 1 {
            (
                reasoning_efforts.first().cloned(),
                Some(BuddyReasoningDefaultSource::SoleAllowed),
            )
        } else {
            (None, None)
        };
    if !supports_reasoning
        && (only_reasoning
            || can_disable_thinking
            || !reasoning_efforts.is_empty()
            || default_reasoning_effort.is_some())
    {
        return Err(format!(
            "CodeBuddy model {id} has contradictory reasoning capabilities"
        ));
    }
    if let Some(default) = &default_reasoning_effort {
        if !reasoning_efforts.is_empty() && !reasoning_efforts.contains(default) {
            return Err(format!(
                "CodeBuddy model {id} default reasoning effort is outside supportedEfforts"
            ));
        }
        if reasoning_efforts.is_empty() {
            reasoning_efforts.push(default.clone());
        }
    }
    if reasoning_efforts.iter().any(|effort| effort == "none") && !can_disable_thinking {
        return Err(format!(
            "CodeBuddy model {id} cannot advertise none without allowing thinking to be disabled"
        ));
    }
    let max_input_tokens = positive_u64(object.get("maxInputTokens"));
    let context = object.get("contextWindow").and_then(Value::as_object);
    let mut context_window_lengths: Vec<u64> = context
        .and_then(|context| context.get("supportedLengths"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|value| positive_u64(Some(value)))
        .filter(|value| max_input_tokens.is_none_or(|max| *value <= max))
        .collect();
    context_window_lengths.sort_unstable();
    context_window_lengths.dedup();
    let context_window = context
        .and_then(|context| positive_u64(context.get("defaultLength")))
        .filter(|value| max_input_tokens.is_none_or(|max| *value <= max))
        .filter(|value| context_window_lengths.is_empty() || context_window_lengths.contains(value))
        .or_else(|| context_window_lengths.first().copied())
        .or(max_input_tokens);
    Ok(CodeBuddyModelCapability {
        id: id.to_string(),
        display_name: object
            .get("name")
            .or_else(|| object.get("descriptionEn"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && value.len() <= MAX_MODEL_ID_BYTES)
            .map(str::to_string),
        reasoning_efforts,
        default_reasoning_effort,
        reasoning_default_source,
        reasoning_capability_known,
        max_input_tokens,
        max_output_tokens: positive_u64(object.get("maxOutputTokens")),
        // Missing capability evidence cannot authorize a tool-bearing request.
        supports_tools: bool_field(object, "supportsToolCall")?.unwrap_or(false),
        supports_images: bool_field(object, "supportsImages")?.unwrap_or(false),
        supports_reasoning,
        only_reasoning,
        can_disable_thinking,
        context_window,
        context_window_lengths,
    })
}

fn bool_field(object: &Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!("CodeBuddy model {key} must be boolean")),
    }
}

fn positive_u64(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|value| u64::try_from(value).ok()))
        .or_else(|| value.as_str()?.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
}

fn json_i64(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|value| i64::try_from(value).ok()))
        .or_else(|| value.as_str()?.trim().parse::<i64>().ok())
}

pub(crate) fn normalized_model_selector(requested: &str) -> String {
    requested
        .trim()
        .strip_prefix("codebuddy/")
        .or_else(|| requested.trim().strip_prefix("workbuddy/"))
        .unwrap_or(requested.trim())
        .trim()
        .to_ascii_lowercase()
}

pub fn resolve_codebuddy_model_id(
    site: CodeBuddySite,
    requested: &str,
    catalog: &FetchedCodeBuddyModelCatalog,
    request: &Value,
) -> Result<String, String> {
    requested_buddy_reasoning_effort(request)?;
    let requested = normalized_model_selector(requested);
    if requested.is_empty() {
        return Err("CodeBuddy request model is empty".to_string());
    }
    if requested == "auto" {
        let default_model = match site {
            CodeBuddySite::Intl => "default-model",
            CodeBuddySite::Cn => "default",
        };
        let has_tools = request
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty());
        let has_images = images::has_image_input(request);
        return std::iter::once(default_model)
            .chain(catalog.preferred_models.iter().map(String::as_str))
            .find(|id| {
                catalog.enabled_models.iter().any(|enabled| enabled == id)
                    && catalog.capabilities.get(*id).is_some_and(|capability| {
                        (!has_tools || capability.supports_tools)
                            && (!has_images || capability.supports_images)
                            && capability.upstream_default_reasoning_effort().is_ok()
                    })
            })
            .map(str::to_string)
            .ok_or_else(|| {
                "Buddy live catalog has no enabled reviewed model compatible with this request"
                    .to_string()
            });
    }
    Ok(requested)
}

pub fn build_codebuddy_payload(
    canonical_chat_request: &Value,
    model_id: &str,
    capability: &CodeBuddyModelCapability,
) -> Result<Value, String> {
    if images::has_image_input(canonical_chat_request) && !capability.supports_images {
        return Err(format!(
            "CodeBuddy model {model_id} does not advertise image input support in the bound account's live catalog"
        ));
    }
    images::validate_image_input(canonical_chat_request)?;
    let mut request = canonical_chat_request
        .as_object()
        .cloned()
        .ok_or_else(|| "CodeBuddy canonical Chat request must be an object".to_string())?;
    // Apply the shared, narrow channel-policy compatibility rewrites at the canonical
    // Chat boundary so a plain OpenAI Chat request cannot bypass them. This is prompt
    // compatibility for confirmed client fingerprints only, never a general WAF rewrite.
    let fingerprint_report = prompt_compat::normalize_buddy_prompt_compat(&mut request);
    prompt_compat::maybe_log_prompt_compat(&fingerprint_report);
    let model_id = model_id.trim();
    if model_id.is_empty() {
        return Err("CodeBuddy request model is empty".to_string());
    }
    let messages = request
        .get_mut("messages")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "CodeBuddy request must contain messages array".to_string())?;
    for message in messages.iter_mut() {
        let Some(message) = message.as_object_mut() else {
            return Err("CodeBuddy message must be an object".to_string());
        };
        canonicalize_codebuddy_assistant_reasoning(message);
    }
    repair_codebuddy_tool_history(messages)?;
    messages.retain(codebuddy_message_is_semantic);
    if messages
        .first()
        .and_then(|message| message.get("role"))
        .and_then(Value::as_str)
        != Some("system")
    {
        messages.insert(
            0,
            json!({"role":"system","content":"You are a helpful coding assistant."}),
        );
    }
    normalize_codebuddy_tools_and_choice(&mut request)?;
    super::buddy_schema::normalize_tools(&mut request)?;
    if let Some(max_completion_tokens) = request.remove("max_completion_tokens") {
        if let Some(max_tokens) = request.get("max_tokens") {
            if max_tokens != &max_completion_tokens {
                return Err(
                    "Buddy request contains conflicting max_tokens and max_completion_tokens"
                        .to_string(),
                );
            }
        } else {
            request.insert("max_tokens".to_string(), max_completion_tokens);
        }
    }
    request.insert("model".to_string(), Value::String(model_id.to_string()));
    request.insert("stream".to_string(), Value::Bool(true));
    request.insert("stream_options".to_string(), json!({"include_usage": true}));
    let mut payload = Value::Object(request);
    clear_buddy_reasoning_controls(&mut payload)?;
    reasoning::encode_default_reasoning(&mut payload, capability)?;
    Ok(payload)
}

/// Internal response metadata for a control-plane probe. It is never emitted
/// as a wire header and reports the same native model used by the forwarder.
#[derive(Clone)]
pub(crate) struct BuddyResolvedModel(pub String);

fn canonicalize_codebuddy_assistant_reasoning(message: &mut Map<String, Value>) {
    if !codebuddy_message_role(message).eq_ignore_ascii_case("assistant") {
        return;
    }
    let reasoning = message.remove("reasoning");
    let reasoning_content = message.remove("reasoning_content");
    if let Some(reasoning) = reasoning
        .filter(|value| !codebuddy_value_is_semantically_empty(value))
        .or_else(|| reasoning_content.filter(|value| !codebuddy_value_is_semantically_empty(value)))
    {
        message.insert("reasoning".to_string(), reasoning);
    }
}

/// CodeBuddy rejects a subsequent request with business code 11148 when an
/// interrupted historical assistant tool call is replayed without one exact
/// contiguous result for every call. Preserve complete rounds byte-for-byte,
/// but remove only the unusable protocol portion of incomplete history. This
/// never invents a tool result or changes tool output content.
/// Merge adjacent pure declarations only when their complete results follow;
/// never combine text or reasoning histories.
fn merge_codebuddy_split_tool_calls(messages: &mut Vec<Value>) {
    fn pure(value: &Value) -> bool {
        let Some(object) = value.as_object() else {
            return false;
        };
        object.get("role").and_then(Value::as_str) == Some("assistant")
            && object.iter().all(|(key, value)| match key.as_str() {
                "role" | "tool_calls" => true,
                "content" => value.is_null() || value.as_str() == Some(""),
                _ => false,
            })
            && object
                .get("tool_calls")
                .and_then(Value::as_array)
                .is_some_and(|calls| {
                    !calls.is_empty()
                        && calls.iter().all(|call| {
                            call.as_object().is_some_and(|call| {
                                codebuddy_nonempty_string(call.get("id")).is_some()
                                    && codebuddy_tool_call_is_complete(call)
                            })
                        })
                })
    }
    let mut source = std::mem::take(messages).into_iter();
    let mut merged = Vec::with_capacity(source.len());
    while let Some(mut current) = source.next() {
        if pure(&current) {
            let following = source.as_slice();
            let count = following
                .iter()
                .take(128)
                .take_while(|value| pure(value))
                .count();
            if count > 0 {
                let calls = current["tool_calls"].as_array().expect("validated calls");
                let all_calls: Vec<_> =
                    calls
                        .iter()
                        .chain(following[..count].iter().flat_map(|value| {
                            value["tool_calls"].as_array().expect("validated calls")
                        }))
                        .collect();
                let ids: std::collections::BTreeSet<_> = all_calls
                    .iter()
                    .filter_map(|call| call.get("id").and_then(Value::as_str))
                    .collect();
                let results: Vec<_> = following[count..]
                    .iter()
                    .take_while(|value| value.get("role").and_then(Value::as_str) == Some("tool"))
                    .collect();
                let result_ids: std::collections::BTreeSet<_> = results
                    .iter()
                    .filter_map(|value| value.get("tool_call_id").and_then(Value::as_str))
                    .collect();
                // Commit a merge only when the entire resulting batch is complete.
                // Otherwise a later valid round must not be lost with an earlier
                // interrupted declaration.
                if all_calls.len() <= 128
                    && ids.len() == all_calls.len()
                    && results.len() == all_calls.len()
                    && result_ids == ids
                {
                    for _ in 0..count {
                        let mut next = source.next().expect("validated declaration");
                        current["tool_calls"]
                            .as_array_mut()
                            .expect("validated calls")
                            .append(next["tool_calls"].as_array_mut().expect("validated calls"));
                    }
                }
            }
        }
        merged.push(current);
    }
    *messages = merged;
}

fn repair_codebuddy_tool_history(messages: &mut Vec<Value>) -> Result<(), String> {
    merge_codebuddy_split_tool_calls(messages);
    // Do not silently discard a complete tool batch just because an instruction
    // separates its results. Moving that instruction could change semantics.
    for (index, message) in messages.iter().enumerate() {
        let Some(assistant) = message.as_object() else {
            continue;
        };
        if codebuddy_message_role(assistant) != "assistant" || !assistant.contains_key("tool_calls")
        {
            continue;
        }
        let mut results = Vec::new();
        let mut separated = false;
        for next in &messages[index + 1..] {
            match next.get("role").and_then(Value::as_str) {
                Some("tool") => results.push(next),
                Some("system" | "developer") => separated = true,
                _ => break,
            }
        }
        if separated && codebuddy_tool_round_is_complete_refs(assistant, &results) {
            return Err("Buddy complete tool results are separated by instructions; refusing to reorder or discard them".into());
        }
    }
    let mut source = std::mem::take(messages).into_iter().peekable();
    let mut repaired = Vec::with_capacity(source.len());
    while let Some(mut current) = source.next() {
        let Some(message) = current.as_object() else {
            repaired.push(current);
            continue;
        };
        let role = codebuddy_message_role(message);
        if role.eq_ignore_ascii_case("tool") {
            continue;
        }
        let has_tool_calls = role.eq_ignore_ascii_case("assistant")
            && message
                .get("tool_calls")
                .is_some_and(|value| !codebuddy_value_is_semantically_empty(value));
        if !has_tool_calls {
            repaired.push(current);
            continue;
        }
        let mut results = Vec::new();
        while source
            .peek()
            .and_then(Value::as_object)
            .is_some_and(|next| codebuddy_message_role(next).eq_ignore_ascii_case("tool"))
        {
            results.push(source.next().expect("peeked tool result"));
        }
        if codebuddy_tool_round_is_complete(message, &results) {
            repaired.push(current);
            repaired.extend(results);
        } else {
            if let Some(assistant) = current.as_object_mut() {
                assistant.remove("tool_calls");
            }
            if codebuddy_message_is_semantic(&current) {
                repaired.push(current);
            }
        }
    }
    *messages = repaired;
    Ok(())
}

fn codebuddy_tool_round_is_complete(assistant: &Map<String, Value>, results: &[Value]) -> bool {
    codebuddy_tool_round_is_complete_refs(assistant, &results.iter().collect::<Vec<_>>())
}

fn codebuddy_tool_round_is_complete_refs(
    assistant: &Map<String, Value>,
    results: &[&Value],
) -> bool {
    let Some(calls) = assistant.get("tool_calls").and_then(Value::as_array) else {
        return false;
    };
    if calls.is_empty() || calls.len() != results.len() {
        return false;
    }
    let mut call_ids = std::collections::BTreeSet::new();
    for call in calls {
        let Some(call) = call.as_object() else {
            return false;
        };
        let Some(id) = codebuddy_nonempty_string(call.get("id")) else {
            return false;
        };
        if !call_ids.insert(id) || !codebuddy_tool_call_is_complete(call) {
            return false;
        }
    }
    let mut result_ids = std::collections::BTreeSet::new();
    for result in results {
        let Some(result) = result.as_object() else {
            return false;
        };
        let Some(id) = codebuddy_nonempty_string(result.get("tool_call_id")) else {
            return false;
        };
        if !codebuddy_message_role(result).eq_ignore_ascii_case("tool")
            || !call_ids.contains(id)
            || !result_ids.insert(id)
        {
            return false;
        }
    }
    call_ids == result_ids
}

fn codebuddy_tool_call_is_complete(call: &Map<String, Value>) -> bool {
    if call
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind != "function")
    {
        return false;
    }
    let Some(function) = call.get("function").and_then(Value::as_object) else {
        return false;
    };
    let Some(name) = codebuddy_nonempty_string(function.get("name")) else {
        return false;
    };
    if !codebuddy_tool_name_is_safe(name) {
        return false;
    }
    function
        .get("arguments")
        .and_then(Value::as_str)
        .is_some_and(|arguments| serde_json::from_str::<Value>(arguments).is_ok())
}

fn codebuddy_nonempty_string(value: Option<&Value>) -> Option<&str> {
    value?
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn codebuddy_message_role(message: &Map<String, Value>) -> &str {
    message
        .get("role")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
}

fn codebuddy_value_is_semantically_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(value) => value.trim().is_empty(),
        Value::Array(value) => value.is_empty(),
        Value::Object(value) => value.is_empty(),
        _ => false,
    }
}

fn codebuddy_message_is_semantic(message: &Value) -> bool {
    let Some(message) = message.as_object() else {
        return true;
    };
    let content_empty = match message.get("content") {
        None | Some(Value::Null) => true,
        Some(Value::String(value)) => value.trim().is_empty(),
        Some(Value::Array(value)) => value.is_empty(),
        Some(_) => false,
    };
    if !content_empty {
        return true;
    }
    let carries_reasoning = message
        .get("reasoning")
        .is_some_and(|reasoning| !codebuddy_value_is_semantically_empty(reasoning));
    let carries_tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|calls| {
            calls
                .iter()
                .any(|call| call.as_object().is_some_and(|call| !call.is_empty()))
        });
    let carries_tool_result = message.get("role").and_then(Value::as_str) == Some("tool")
        && message
            .get("tool_call_id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.trim().is_empty());
    carries_reasoning || carries_tool_calls || carries_tool_result
}

fn codebuddy_tool_name_is_safe(name: &str) -> bool {
    name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn normalize_codebuddy_tools_and_choice(
    request: &mut serde_json::Map<String, Value>,
) -> Result<(), String> {
    match request.get("tools") {
        Some(Value::Null) => {
            request.remove("tools");
            request.remove("tool_choice");
            return Ok(());
        }
        Some(Value::Array(tools)) if tools.is_empty() => {
            request.remove("tools");
            request.remove("tool_choice");
            return Ok(());
        }
        Some(Value::Array(_)) | None => {}
        Some(_) => return Err("CodeBuddy tools must be an array".to_string()),
    }
    let Some(choice) = request.get("tool_choice").cloned() else {
        return Ok(());
    };
    if choice.is_null() {
        request.remove("tool_choice");
        return Ok(());
    }
    if let Some(choice) = choice.as_str() {
        return match choice {
            "none" => {
                request.remove("tools");
                request.remove("tool_choice");
                Ok(())
            }
            "auto" | "required" => {
                if !request.contains_key("tools") {
                    request.remove("tool_choice");
                }
                Ok(())
            }
            _ => Err("CodeBuddy tool_choice string must be none, auto, or required".to_string()),
        };
    }
    let Some(choice) = choice.as_object() else {
        return Err("CodeBuddy tool_choice must be a string or object".to_string());
    };
    match choice.get("type").and_then(Value::as_str) {
        Some("none") => {
            request.remove("tools");
            request.remove("tool_choice");
            return Ok(());
        }
        Some(kind @ ("auto" | "required")) => {
            if request.contains_key("tools") {
                request.insert("tool_choice".to_string(), Value::String(kind.to_string()));
            } else {
                request.remove("tool_choice");
            }
            return Ok(());
        }
        Some("function") => {}
        _ => return Err("CodeBuddy named tool_choice type must be function".to_string()),
    }
    let name = choice
        .get("function")
        .and_then(Value::as_object)
        .and_then(|function| function.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "CodeBuddy named tool_choice is missing function.name".to_string())?;
    if !codebuddy_tool_name_is_safe(name) {
        return Err("CodeBuddy named tool_choice function.name is unsafe".to_string());
    }
    let tools = request
        .get_mut("tools")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "CodeBuddy named tool_choice requires a tools array".to_string())?;
    let selected = tools
        .iter()
        .position(|tool| {
            tool.get("type").and_then(Value::as_str) == Some("function")
                && tool
                    .get("function")
                    .and_then(Value::as_object)
                    .and_then(|function| function.get("name"))
                    .and_then(Value::as_str)
                    .is_some_and(|candidate| candidate == name)
        })
        .ok_or_else(|| {
            format!("CodeBuddy named tool_choice references unknown function {name:?}")
        })?;
    let selected = tools.swap_remove(selected);
    *tools = vec![selected];
    request.insert(
        "tool_choice".to_string(),
        Value::String("required".to_string()),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_capability() -> CodeBuddyModelCapability {
        CodeBuddyModelCapability {
            id: "default-model".to_string(),
            display_name: Some("Default".to_string()),
            reasoning_efforts: vec!["low".to_string(), "high".to_string()],
            default_reasoning_effort: Some("high".to_string()),
            reasoning_default_source: Some(BuddyReasoningDefaultSource::DeclaredDefault),
            reasoning_capability_known: true,
            max_input_tokens: Some(200_000),
            max_output_tokens: Some(24_000),
            supports_tools: true,
            supports_images: false,
            supports_reasoning: true,
            only_reasoning: false,
            can_disable_thinking: false,
            context_window: None,
            context_window_lengths: Vec::new(),
        }
    }

    fn scope(site: CodeBuddySite, domain: &str, token_generation: u64) -> CodeBuddyRuntimeScope {
        CodeBuddyRuntimeScope::derive(
            "claude",
            "provider-a",
            2,
            "runtime-a",
            "account-a",
            site,
            domain,
            7,
            token_generation,
            11,
            "request-a",
        )
        .unwrap()
    }

    #[test]
    fn catalog_is_site_reviewed_and_authoritative_empty() {
        let intl = parse_codebuddy_model_catalog(
            &json!({"data":{"models":[
                {"id":"default-model","name":"Default","supportsToolCall":true,"supportsReasoning":true,"reasoning":{"supportedEfforts":["low","high"]},"maxInputTokens":200000},
                {"id":"fast-model","name":"Fast","prompt":"must-not-survive","Uin":"must-not-survive","AppId":"must-not-survive"},
                {"id":"gpt-5.6-sol","name":"Unentitled"}
            ]}}),
            CodeBuddySite::Intl,
        )
        .unwrap();
        assert_eq!(intl.enabled_models, ["default-model", "fast-model"]);
        assert_eq!(
            intl.capabilities["default-model"].reasoning_efforts,
            ["low", "high"]
        );
        assert_eq!(
            intl.capabilities["default-model"].max_input_tokens,
            Some(200_000)
        );
        assert!(!intl.capabilities["fast-model"].supports_tools);
        let reviewed = intl.raw_configs["fast-model"].to_string();
        assert!(!reviewed.contains("must-not-survive"));
        assert!(!reviewed.contains("prompt"));
        assert!(!reviewed.contains("Uin"));
        assert!(!reviewed.contains("AppId"));
        assert!(
            parse_codebuddy_model_catalog(&json!({"data":{"models":[]}}), CodeBuddySite::Intl)
                .unwrap()
                .enabled_models
                .is_empty()
        );
        assert!(parse_codebuddy_model_catalog(
            &json!({"data":{"models":[{"id":"gpt-5.6-sol"}]}}),
            CodeBuddySite::Intl
        )
        .is_err());
        assert!(parse_codebuddy_model_catalog(
            &json!({"data":{"models":[{"id":"default"}]}}),
            CodeBuddySite::Intl
        )
        .is_err());
        assert_eq!(
            parse_codebuddy_model_catalog(
                &json!({"data":{"models":[{"id":"default"}]}}),
                CodeBuddySite::Cn
            )
            .unwrap()
            .enabled_models,
            ["default"]
        );
    }

    #[test]
    fn buddy_preview_scopes_are_product_site_generation_and_incarnation_isolated() {
        let preview = |product, id, site, domain, auth, refresh, incarnation, fingerprint| {
            CodeBuddyRuntimeScope::account_preview(
                product,
                id,
                site,
                domain,
                auth,
                refresh,
                incarnation,
                fingerprint,
            )
            .unwrap()
        };
        let original = preview(
            ProviderType::CodeBuddyOAuth,
            "account-a",
            CodeBuddySite::Intl,
            "www.codebuddy.ai",
            7,
            0,
            11,
            "request-a",
        );
        assert_ne!(original, scope(CodeBuddySite::Intl, "www.codebuddy.ai", 0));
        for changed in [
            preview(
                ProviderType::WorkBuddyOAuth,
                "account-a",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                7,
                0,
                11,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-b",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                7,
                0,
                11,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-a",
                CodeBuddySite::Cn,
                "www.codebuddy.cn",
                7,
                0,
                11,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-a",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                8,
                0,
                11,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-a",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                7,
                1,
                11,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-a",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                7,
                0,
                12,
                "request-a",
            ),
            preview(
                ProviderType::CodeBuddyOAuth,
                "account-a",
                CodeBuddySite::Intl,
                "www.codebuddy.ai",
                7,
                0,
                11,
                "request-b",
            ),
        ] {
            assert_ne!(original, changed);
        }
        assert!(CodeBuddyRuntimeScope::account_preview(
            ProviderType::CodeBuddyOAuth,
            "a",
            CodeBuddySite::Cn,
            "www.codebuddy.ai",
            1,
            0,
            1,
            "fingerprint"
        )
        .is_err());
    }

    #[test]
    fn catalog_empty_default_effort_falls_back_to_legacy_effort_for_all_requests() {
        for default_effort in [Value::Null, json!("  ")] {
            let catalog = parse_codebuddy_model_catalog(
                &json!({"data":{"models":[{
                    "id":"default-model",
                    "supportsReasoning":true,
                    "reasoning":{
                        "defaultEffort":default_effort,
                        "effort":"high",
                        "supportedEfforts":["low","high"]
                    }
                }]}}),
                CodeBuddySite::Intl,
            )
            .unwrap();
            let capability = &catalog.capabilities["default-model"];
            assert_eq!(capability.default_reasoning_effort.as_deref(), Some("high"));
            let payload = build_codebuddy_payload(
                &json!({"messages":[{"role":"user","content":"hello"}],"reasoning":{}}),
                "default-model",
                capability,
            )
            .unwrap();
            assert_eq!(payload["reasoning_effort"], "high");
            let unrequested = build_codebuddy_payload(
                &json!({"messages":[{"role":"user","content":"hello"}]}),
                "default-model",
                capability,
            )
            .unwrap();
            assert_eq!(unrequested["reasoning_effort"], "high");
        }

        let invalid = json!({"data":{"models":[{"id":"default-model","supportsReasoning":true,
            "reasoning":{"defaultEffort":42,"effort":"high"}}]}});
        assert!(parse_codebuddy_model_catalog(&invalid, CodeBuddySite::Intl).is_err());
        let valid = json!({"data":{"models":[{"id":"default-model","supportsReasoning":true,
            "reasoning":{"defaultEffort":"low","effort":"high"}}]}});
        assert_eq!(
            parse_codebuddy_model_catalog(&valid, CodeBuddySite::Intl)
                .unwrap()
                .capabilities["default-model"]
                .default_reasoning_effort
                .as_deref(),
            Some("low")
        );
    }

    #[test]
    fn catalog_does_not_promote_noncanonical_vendor_ids_to_reviewed_models() {
        for id in ["FAST-MODEL", " fast-model", "fast-model "] {
            let parsed = parse_codebuddy_model_catalog(
                &json!({"data": {"models": [
                    {"id": "default-model", "enable": true},
                    {"id": id, "enable": true}
                ]}}),
                CodeBuddySite::Intl,
            );
            match id {
                "FAST-MODEL" => assert_eq!(parsed.unwrap().enabled_models, ["default-model"]),
                _ => assert!(parsed.is_err(), "noncanonical id {id:?} was accepted"),
            }
        }
    }

    #[test]
    fn catalog_rejects_unparseable_business_codes_even_with_reviewed_models() {
        for code in [json!("ERROR"), json!(null), json!(false), json!({})] {
            assert!(parse_codebuddy_model_catalog(
                &json!({"code": code, "data": {"models": [{"id": "default-model"}]}}),
                CodeBuddySite::Intl,
            )
            .is_err());
        }
        assert!(parse_codebuddy_model_catalog(
            &json!({"code": "0", "data": {"models": [{"id": "default-model"}]}}),
            CodeBuddySite::Intl,
        )
        .is_ok());
    }

    #[tokio::test]
    async fn cache_fences_site_and_both_generations_and_bounds_stale() {
        let cache = CodeBuddyRuntimeCache::default();
        let current = scope(CodeBuddySite::Intl, "www.codebuddy.ai", 4);
        cache
            .insert_catalog(
                current.clone(),
                FetchedCodeBuddyModelCatalog {
                    enabled_models: vec!["default-model".to_string()],
                    preferred_models: Vec::new(),
                    exclusions: BTreeMap::new(),
                    raw_configs: BTreeMap::new(),
                    capabilities: BTreeMap::new(),
                },
                1_000,
            )
            .await;
        assert!(cache.catalog(&current, 1_001).await.is_some());
        assert!(cache
            .catalog(&scope(CodeBuddySite::Cn, "copilot.tencent.com", 4), 1_001)
            .await
            .is_none());
        assert!(cache
            .catalog(&scope(CodeBuddySite::Intl, "www.codebuddy.ai", 5), 1_001,)
            .await
            .is_none());
        assert!(cache
            .catalog(&scope(CodeBuddySite::Intl, "www.workbuddy.ai", 4), 1_001,)
            .await
            .is_none());
        let stale = cache
            .stale_catalog(&current, 1_000 + CODEBUDDY_MODEL_CATALOG_TTL_MS + 1)
            .await
            .unwrap();
        assert!(stale.stale);
        assert!(cache
            .stale_catalog(&current, 1_000 + MAX_STALE_CATALOG_AGE_MS + 1)
            .await
            .is_none());
    }

    #[tokio::test]
    async fn cache_fences_same_generation_credential_and_account_recreation() {
        let cache = CodeBuddyRuntimeCache::default();
        let original = scope(CodeBuddySite::Intl, "www.codebuddy.ai", 4);
        let changed_credential = CodeBuddyRuntimeScope::derive(
            "claude",
            "provider-a",
            2,
            "runtime-a",
            "account-a",
            CodeBuddySite::Intl,
            "www.codebuddy.ai",
            7,
            4,
            11,
            "request-b",
        )
        .unwrap();
        let recreated = CodeBuddyRuntimeScope::derive(
            "claude",
            "provider-a",
            2,
            "runtime-a",
            "account-a",
            CodeBuddySite::Intl,
            "www.codebuddy.ai",
            7,
            4,
            12,
            "request-a",
        )
        .unwrap();
        cache
            .insert_catalog(
                original.clone(),
                FetchedCodeBuddyModelCatalog {
                    enabled_models: vec!["default-model".to_string()],
                    preferred_models: Vec::new(),
                    exclusions: BTreeMap::new(),
                    raw_configs: BTreeMap::new(),
                    capabilities: BTreeMap::new(),
                },
                1_000,
            )
            .await;
        for changed in [&changed_credential, &recreated] {
            assert_ne!(changed, &original);
            assert!(cache.catalog(changed, 1_001).await.is_none());
            assert!(cache.stale_catalog(changed, 1_001).await.is_none());
        }
    }

    #[test]
    fn payload_forces_system_stream_usage_and_reasoning_history() {
        let payload = build_codebuddy_payload(
            &json!({
                "model":"auto",
                "messages":[
                    {"role":"user","content":"hello"},
                    {"role":"assistant","content":"answer","reasoning_content":"private"}
                ],
                "reasoning":{"effort":"high"},
                "stream":false
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(payload["messages"][0]["role"], "system");
        assert_eq!(payload["messages"][2]["reasoning"], "private");
        assert!(payload["messages"][2].get("reasoning_content").is_none());
        assert_eq!(payload["reasoning_effort"], "high");
        assert_eq!(payload["stream"], true);
        assert_eq!(payload["stream_options"]["include_usage"], true);
        assert_eq!(payload["model"], "default-model");
    }

    #[test]
    fn payload_neutralizes_channel_policy_fingerprints_on_the_canonical_path() {
        // A plain OpenAI Chat request (the DeepSeek Harness surface) must not bypass the
        // narrow 11128 compatibility rewrites just because no Claude/Codex adapter ran.
        let payload = build_codebuddy_payload(
            &json!({
                "model":"deepseek-v4-pro",
                "messages":[
                    {"role":"developer","content":"You are an AI agent powered by DeepSeek Harness.\nKeep this instruction."},
                    {"role":"user","content":"ping"}
                ]
            }),
            "deepseek-v4-pro",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(payload["messages"][0]["role"], "system");
        assert_eq!(
            payload["messages"][0]["content"],
            json!("You are a helpful AI assistant.\nKeep this instruction.")
        );
        assert_eq!(payload["messages"][1]["role"], "user");
        assert_eq!(payload["stream"], true);
    }

    #[test]
    fn model_alias_is_site_bound_and_images_fail_closed() {
        for (site, model) in [
            (CodeBuddySite::Intl, "default-model"),
            (CodeBuddySite::Cn, "default"),
        ] {
            let catalog = parse_codebuddy_model_catalog(
                &json!({"models":[{"id":model,"supportsReasoning":false}]}),
                site,
            )
            .unwrap();
            assert_eq!(
                resolve_codebuddy_model_id(site, "auto", &catalog, &json!({})).unwrap(),
                model
            );
        }
        assert!(build_codebuddy_payload(
            &json!({"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,AA"}}]}]}),
            "default-model",
            &text_capability(),
        )
        .is_err());
    }

    #[test]
    fn buddy_auto_uses_reviewed_cli_order_when_default_is_outside_the_channel() {
        let value = json!({"data":{
            "models":[{"id":"default","supportsReasoning":false},{"id":"glm-5.2","supportsReasoning":false},{"id":"hy3","supportsReasoning":false},{"id":"hy4-preview"}],
            "agents":[{"name":"cli","models":["hy4-preview","hy3","glm-5.2"]}]
        }});
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            let catalog = parse_buddy_model_catalog(&value, product, CodeBuddySite::Cn).unwrap();
            assert_eq!(catalog.enabled_models, ["glm-5.2", "hy3"]);
            assert_eq!(catalog.preferred_models, ["hy3", "glm-5.2"]);
            assert_eq!(
                resolve_codebuddy_model_id(
                    CodeBuddySite::Cn,
                    "workbuddy/auto",
                    &catalog,
                    &json!({})
                )
                .unwrap(),
                "hy3"
            );
            // Explicit model requests retain exact entitlement semantics.
            assert_eq!(
                resolve_codebuddy_model_id(CodeBuddySite::Cn, "default", &catalog, &json!({}))
                    .unwrap(),
                "default"
            );
        }
        for agents in [
            json!([]),
            json!([{"name":"cli","models":[]}]),
            json!([{"name":"desktop","models":["default"]}]),
        ] {
            let mut empty = value.clone();
            empty["data"]["agents"] = agents;
            let catalog = parse_codebuddy_model_catalog(&empty, CodeBuddySite::Cn).unwrap();
            assert!(
                resolve_codebuddy_model_id(CodeBuddySite::Cn, "auto", &catalog, &json!({}))
                    .is_err()
            );
        }
    }

    #[test]
    fn buddy_auto_preserves_tools_and_uses_catalog_reasoning_defaults() {
        let catalog = parse_codebuddy_model_catalog(&json!({"data":{
            "models":[
                {"id":"default","supportsToolCall":false,"supportsReasoning":false},
                {"id":"hy3","supportsToolCall":true,"supportsReasoning":true,"reasoning":{"supportedEfforts":["high"]}},
                {"id":"glm-5.2","supportsToolCall":true,"supportsReasoning":true,"reasoning":{"supportedEfforts":["low","high"]}}
            ],"agents":[{"name":"cli","models":["default","hy3","glm-5.2"]}]
        }}), CodeBuddySite::Cn).unwrap();
        assert_eq!(
            resolve_codebuddy_model_id(CodeBuddySite::Cn, "auto", &catalog, &json!({})).unwrap(),
            "default"
        );
        let tools = json!([{"type":"function","function":{"name":"read"}}]);
        assert_eq!(
            resolve_codebuddy_model_id(
                CodeBuddySite::Cn,
                "auto",
                &catalog,
                &json!({"tools":tools})
            )
            .unwrap(),
            "hy3"
        );
        assert_eq!(
            resolve_codebuddy_model_id(
                CodeBuddySite::Cn,
                "auto",
                &catalog,
                &json!({"tools":tools,"reasoning_effort":"low"})
            )
            .unwrap(),
            "hy3"
        );
        assert_eq!(
            resolve_codebuddy_model_id(
                CodeBuddySite::Cn,
                "auto",
                &catalog,
                &json!({"reasoning_effort":"max"})
            )
            .unwrap(),
            "default"
        );
    }

    #[test]
    fn payload_normalizes_named_tool_choice_and_overrides_client_reasoning_effort() {
        let payload = build_codebuddy_payload(
            &json!({
                "messages":[{"role":"user","content":"run"}],
                "tools":[
                    {"type":"function","function":{"name":"read","parameters":{}}},
                    {"type":"function","function":{"name":"shell","parameters":{}}}
                ],
                "tool_choice":{"type":"function","function":{"name":"shell"}},
                "reasoning_effort":"low"
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(payload["tool_choice"], "required");
        assert_eq!(payload["tools"].as_array().unwrap().len(), 1);
        assert_eq!(payload["tools"][0]["function"]["name"], "shell");
        assert_eq!(payload["reasoning_effort"], "high");
        assert!(payload.get("reasoning").is_none());

        let canonicalized = build_codebuddy_payload(
            &json!({"messages":[{"role":"user","content":"x"}],"reasoning_effort":"HIGH"}),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(canonicalized["reasoning_effort"], "high");

        let equivalent_dual_form = build_codebuddy_payload(
            &json!({
                "messages":[{"role":"user","content":"x"}],
                "reasoning_effort":"LOW",
                "reasoning":{"effort":"low"}
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(equivalent_dual_form["reasoning_effort"], "high");

        let defaulted = build_codebuddy_payload(
            &json!({"messages":[{"role":"user","content":"x"}],"reasoning":{}}),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(defaulted["reasoning_effort"], "high");

        for controls in [
            json!({"reasoning_effort":"medium"}),
            json!({"reasoning_effort":"low","reasoning":{"effort":"high"}}),
        ] {
            let mut input = json!({"messages":[{"role":"user","content":"x"}]});
            input
                .as_object_mut()
                .unwrap()
                .extend(controls.as_object().unwrap().clone());
            assert_eq!(
                build_codebuddy_payload(&input, "default-model", &text_capability()).unwrap()
                    ["reasoning_effort"],
                "high"
            );
        }
        assert!(build_codebuddy_payload(
            &json!({"messages":[{"role":"user","content":"x"}],"reasoning_effort":3}),
            "default-model",
            &text_capability(),
        )
        .is_err());
        assert!(build_codebuddy_payload(
            &json!({
                "messages":[{"role":"user","content":"x"}],
                "tools":[{"type":"function","function":{"name":"known"}}],
                "tool_choice":{"type":"function","function":{"name":"unknown"}}
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap_err()
        .contains("unknown function"));
        assert!(build_codebuddy_payload(
            &json!({
                "messages":[{"role":"user","content":"x"}],
                "tools":[{"type":"function","function":{"name":"unsafe name"}}],
                "tool_choice":{"type":"function","function":{"name":"unsafe name"}}
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap_err()
        .contains("unsafe"));
    }

    #[test]
    fn payload_drops_empty_messages_but_preserves_tool_protocol_history() {
        let payload = build_codebuddy_payload(
            &json!({
                "messages":[
                    {"role":"system","content":"   "},
                    {"role":"user","content":null},
                    {"role":"assistant","content":[],"tool_calls":[{
                        "id":"call-1","type":"function","function":{"name":"lookup","arguments":"{}"}
                    }]},
                    {"role":"tool","content":"","tool_call_id":"call-1"}
                ]
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(payload["messages"].as_array().unwrap().len(), 3);
        assert_eq!(payload["messages"][0]["role"], "system");
        assert_eq!(
            payload["messages"][0]["content"],
            "You are a helpful coding assistant."
        );
        assert_eq!(payload["messages"][1]["tool_calls"][0]["id"], "call-1");
        assert_eq!(payload["messages"][2]["tool_call_id"], "call-1");

        let empty = build_codebuddy_payload(
            &json!({"messages":[{"role":"user","content":[]}] }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(empty["messages"].as_array().unwrap().len(), 1);
        assert_eq!(empty["messages"][0]["role"], "system");
        assert!(!empty["messages"][0]["content"].as_str().unwrap().is_empty());
    }

    #[test]
    fn payload_repairs_only_incomplete_historical_tool_rounds() {
        let broken_histories = [
            json!([
                {"role":"user","content":"before"},
                {"role":"assistant","content":"","tool_calls":[{
                    "id":"call-missing","type":"function","function":{"name":"lookup","arguments":"{}"}
                }]},
                {"role":"user","content":"after"}
            ]),
            json!([
                {"role":"user","content":"before"},
                {"role":"assistant","content":"","tool_calls":[
                    {"id":"call-a","type":"function","function":{"name":"lookup","arguments":"{}"}},
                    {"id":"call-b","type":"function","function":{"name":"lookup","arguments":"{}"}}
                ]},
                {"role":"tool","tool_call_id":"call-a","content":"partial"},
                {"role":"user","content":"after"}
            ]),
            json!([
                {"role":"user","content":"before"},
                {"role":"assistant","content":"","tool_calls":[{
                    "id":"call-duplicate","type":"function","function":{"name":"lookup","arguments":"{}"}
                },{
                    "id":"call-duplicate","type":"function","function":{"name":"lookup","arguments":"{}"}
                }]},
                {"role":"tool","tool_call_id":"call-duplicate","content":"one"},
                {"role":"tool","tool_call_id":"call-duplicate","content":"two"},
                {"role":"user","content":"after"}
            ]),
            json!([
                {"role":"user","content":"before"},
                {"role":"assistant","content":"","tool_calls":[{
                    "id":"call-truncated","type":"function","function":{"name":"lookup","arguments":"{\"q\":"}
                }]},
                {"role":"tool","tool_call_id":"call-truncated","content":"must not legitimize a partial call"},
                {"role":"user","content":"after"}
            ]),
            json!([
                {"role":"user","content":"before"},
                {"role":"tool","tool_call_id":"call-orphan","content":"orphan"},
                {"role":"user","content":"after"}
            ]),
        ];
        for history in broken_histories {
            let payload = build_codebuddy_payload(
                &json!({"messages": history}),
                "default-model",
                &text_capability(),
            )
            .unwrap();
            let messages = payload["messages"].as_array().unwrap();
            assert_eq!(
                messages
                    .iter()
                    .filter_map(|message| message.get("role").and_then(Value::as_str))
                    .collect::<Vec<_>>(),
                ["system", "user", "user"]
            );
            assert!(messages.iter().all(|message| {
                message.get("tool_calls").is_none() && message.get("tool_call_id").is_none()
            }));
        }

        let preserved = build_codebuddy_payload(
            &json!({"messages":[
                {"role":"user","content":"before"},
                {"role":"assistant","content":"explanation","reasoning_content":"private","tool_calls":[{
                    "id":"call-unfinished","type":"function","function":{"name":"lookup","arguments":"{}"}
                }]},
                {"role":"user","content":"after"}
            ]}),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_eq!(preserved["messages"][2]["content"], "explanation");
        assert_eq!(preserved["messages"][2]["reasoning"], "private");
        assert!(preserved["messages"][2].get("tool_calls").is_none());
    }

    #[test]
    fn payload_keeps_complete_tool_round_byte_shape_and_reasoning_only_history() {
        let payload = build_codebuddy_payload(
            &json!({"messages":[
                {"role":"user","content":"run both"},
                {"role":"assistant","content":null,"reasoning_content":"need both","tool_calls":[
                    {"id":"call-a","type":"function","function":{"name":"lookup","arguments":"{\"q\":\"a\"}"}},
                    {"id":"call-b","type":"function","function":{"name":"lookup","arguments":"{\"q\":\"b\"}"}}
                ]},
                {"role":"tool","tool_call_id":"call-b","content":"result-b"},
                {"role":"tool","tool_call_id":"call-a","content":"result-a"},
                {"role":"assistant","content":"","reasoning_content":"reasoning-only"},
                {"role":"user","content":"continue"}
            ]}),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        let messages = payload["messages"].as_array().unwrap();
        assert_eq!(messages[2]["reasoning"], "need both");
        assert_eq!(messages[2]["tool_calls"][0]["id"], "call-a");
        assert_eq!(messages[3]["tool_call_id"], "call-b");
        assert_eq!(messages[3]["content"], "result-b");
        assert_eq!(messages[4]["tool_call_id"], "call-a");
        assert_eq!(messages[5]["reasoning"], "reasoning-only");
        assert!(messages[5].get("reasoning_content").is_none());
    }

    #[test]
    fn payload_closes_namespace_tool_rounds_across_claude_chat_and_responses() {
        fn assert_round(payload: &Value, expected_name: &str) {
            let declared = payload["tools"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
                .collect::<Vec<_>>();
            assert!(declared.contains(&expected_name), "declared={declared:?}");
            let assistant = payload["messages"]
                .as_array()
                .unwrap()
                .iter()
                .find(|message| message.get("role") == Some(&json!("assistant")))
                .unwrap();
            assert_eq!(
                assistant["tool_calls"][0]["function"]["name"],
                expected_name
            );
            assert!(payload["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|message| message.get("tool_call_id") == Some(&json!("call-1"))));
        }

        let claude = crate::proxy::transforms::anthropic_to_openai_chat(&json!({
            "model":"auto",
            "tools":[{"name":"mcp_files__read","input_schema":{"type":"object"}}],
            "messages":[
                {"role":"user","content":"read"},
                {"role":"assistant","content":[{"type":"tool_use","id":"call-1","name":"mcp_files__read","input":{}}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"call-1","content":"ok"}]}
            ]
        }))
        .unwrap();
        let claude = build_codebuddy_payload(&claude, "default-model", &text_capability()).unwrap();
        assert_round(&claude, "mcp_files__read");

        let chat = build_codebuddy_payload(
            &json!({
                "messages":[
                    {"role":"user","content":"run"},
                    {"role":"assistant","content":null,"tool_calls":[{"id":"call-1","type":"function","function":{"name":"user__literal","arguments":"{}"}}]},
                    {"role":"tool","tool_call_id":"call-1","content":"ok"}
                ],
                "tools":[{"type":"function","function":{"name":"user__literal","parameters":{"type":"object"}}}]
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert_round(&chat, "user__literal");

        let responses = crate::proxy::transforms::openai_responses_to_chat(&json!({
            "model":"auto",
            "tools":[{"type":"namespace","name":"mcp_files","tools":[{
                "type":"function","name":"read","parameters":{"type":"object"}
            }]}],
            "input":[
                {"type":"message","role":"user","content":[{"type":"input_text","text":"read"}]},
                {"type":"reasoning","summary":[{"type":"summary_text","text":"need the file"}]},
                {"type":"function_call","call_id":"call-1","name":"read","namespace":"mcp_files","arguments":"{}"},
                {"type":"function_call_output","call_id":"call-1","output":"ok"}
            ]
        }))
        .unwrap();
        let responses =
            build_codebuddy_payload(&responses, "default-model", &text_capability()).unwrap();
        assert_round(&responses, "mcp_files__read");
        let assistant = responses["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|message| message.get("role") == Some(&json!("assistant")))
            .unwrap();
        assert_eq!(assistant["reasoning"], "need the file");
    }

    #[test]
    fn payload_normalizes_empty_none_and_attached_tool_choices() {
        for tools in [Value::Null, json!([])] {
            let payload = build_codebuddy_payload(
                &json!({
                    "messages":[{"role":"user","content":"run"}],
                    "tools": tools,
                    "tool_choice":"required"
                }),
                "default-model",
                &text_capability(),
            )
            .unwrap();
            assert!(payload.get("tools").is_none());
            assert!(payload.get("tool_choice").is_none());
        }
        let none = build_codebuddy_payload(
            &json!({
                "messages":[{"role":"user","content":"run"}],
                "tools":[{"type":"function","function":{"name":"lookup"}}],
                "tool_choice":{"type":"none"}
            }),
            "default-model",
            &text_capability(),
        )
        .unwrap();
        assert!(none.get("tools").is_none());
        assert!(none.get("tool_choice").is_none());

        for choice in ["auto", "required"] {
            let payload = build_codebuddy_payload(
                &json!({
                    "messages":[{"role":"user","content":"run"}],
                    "tools":[{"type":"function","function":{"name":"lookup"}}],
                    "tool_choice":choice
                }),
                "default-model",
                &text_capability(),
            )
            .unwrap();
            assert_eq!(payload["tool_choice"], choice);
        }
    }

    #[test]
    fn codebuddy_r4_fingerprint_rewrite_is_scoped_to_system_and_assistant_only() {
        // Authorized narrow 11128 channel-policy exception: reviewed client self-introduction
        // fingerprints are neutralized only in system/developer/assistant content. User/tool
        // content, reasoning and tool-call arguments stay byte-for-byte opaque.
        let identity = "You are Codex Agent, built by OpenAI.";
        let gui = "You are interacting with the user through the DeepSeek Harness Web GUI whose URL the runtime context names.";
        let neutral = "You are a helpful AI assistant.";
        let gui_neutral =
            "You are interacting with the user through the DeepSeek Web GUI whose URL is named in the runtime context.";
        let arguments = r#"{"text":"You are an AI agent powered by DeepSeek Harness."}"#;
        let input = json!({
            "messages": [
                {"role":"system","content":identity},
                {"role":"developer","content":gui},
                {"role":"user","content":identity},
                {"role":"assistant","content":identity,"reasoning_content":gui,
                 "tool_calls":[{"id":"call_opaque","type":"function","function":{"name":"lookup","arguments":arguments}}]},
                {"role":"tool","tool_call_id":"call_opaque","content":gui},
                {"role":"user","content":gui}
            ],
            "tools":[{"type":"function","function":{"name":"lookup","parameters":{"type":"object"}}}]
        });
        let payload = build_codebuddy_payload(&input, "default-model", &text_capability()).unwrap();
        assert_eq!(
            input["messages"].as_array().unwrap().len(),
            payload["messages"].as_array().unwrap().len()
        );
        assert_eq!(payload["messages"][0]["content"], json!(neutral));
        assert_eq!(payload["messages"][1]["role"], json!("system"));
        assert_eq!(payload["messages"][1]["content"], json!(gui_neutral));
        assert_eq!(payload["messages"][2]["content"], json!(identity));
        assert_eq!(payload["messages"][3]["content"], json!(neutral));
        assert_eq!(payload["messages"][4]["content"], json!(gui));
        assert_eq!(payload["messages"][5]["content"], json!(gui));
        assert_eq!(payload["messages"][3]["reasoning"], gui);
        assert_eq!(
            payload["messages"][3]["tool_calls"][0]["function"]["arguments"],
            arguments
        );
        assert_eq!(payload["messages"][4]["tool_call_id"], "call_opaque");
    }
    #[test]
    fn codebuddy_agent_allowlist_distinguishes_absent_empty_and_invalid() {
        let base = json!({"data":{"models":[{"id":"default-model","supportsToolCall":true}]}});
        assert_eq!(
            parse_codebuddy_model_catalog(&base, CodeBuddySite::Intl)
                .unwrap()
                .enabled_models
                .len(),
            1
        );
        for agents in [
            json!([]),
            json!([{"name":"CLI","models":[]}]),
            json!([{"name":"web","models":["default-model"]}]),
        ] {
            let mut value = base.clone();
            value["data"]["agents"] = agents;
            assert!(parse_codebuddy_model_catalog(&value, CodeBuddySite::Intl)
                .unwrap()
                .enabled_models
                .is_empty());
        }
        let mut value = base;
        value["data"]["agents"] = json!([{"name":"CLI","models":null}]);
        assert!(parse_codebuddy_model_catalog(&value, CodeBuddySite::Intl).is_err());
    }

    #[test]
    fn codebuddy_reasoning_defaults_and_context_metadata_remain_separate() {
        let value = json!({"data":{"models":[{"id":"default-model","onlyReasoning":true,"supportsReasoning":true,
            "reasoning":{"canDisableThinking":false,"defaultEffort":"high","supportedEfforts":["low","high"]},
            "maxInputTokens":128000,"maxOutputTokens":8192,
            "contextWindow":{"defaultLength":64000,"supportedLengths":[64000,128000,256000]}}]}});
        let catalog = parse_codebuddy_model_catalog(&value, CodeBuddySite::Intl).unwrap();
        let caps = &catalog.capabilities["default-model"];
        assert!(caps.only_reasoning);
        assert!(!caps.can_disable_thinking);
        assert_eq!(caps.context_window, Some(64000));
        assert_eq!(caps.context_window_lengths, vec![64000, 128000]);
        let request = json!({"messages":[{"role":"user","content":"hello"}]});
        assert_eq!(
            build_codebuddy_payload(&request, "default-model", caps).unwrap()["reasoning_effort"],
            "high"
        );
        for effort in ["none", "low", "max", "xhigh"] {
            let mut input = request.clone();
            input["reasoning_effort"] = json!(effort);
            assert_eq!(
                build_codebuddy_payload(&input, "default-model", caps).unwrap()["reasoning_effort"],
                "high"
            );
        }
        let mut unknown = caps.clone();
        unknown.default_reasoning_effort = None;
        assert!(build_codebuddy_payload(&request, "default-model", &unknown).is_err());
    }

    #[test]
    fn buddy_catalog_uses_only_the_active_channel_for_each_product_and_site() {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                let reviewed = reviewed_models(site);
                let mut value = json!({"data":{
                    "models":[{"id":reviewed[0]}, {"id":reviewed[1]}],
                    "agents":[
                        {"name":"cli", "models":[reviewed[0]]},
                        {"name":"codebuddy", "models":[reviewed[1]]},
                        {"name":"workbuddy", "models":[reviewed[1]]}
                    ]
                }});
                let catalog = parse_buddy_model_catalog(&value, product, site).unwrap();
                assert_eq!(catalog.enabled_models, vec![reviewed[0]]);
                value["data"]["agents"][0]["models"] = json!([]);
                assert!(parse_buddy_model_catalog(&value, product, site)
                    .unwrap()
                    .enabled_models
                    .is_empty());
                value["data"]["agents"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"name":"CLI", "models":[reviewed[1]]}));
                assert!(parse_buddy_model_catalog(&value, product, site).is_err());
            }
        }
    }

    #[test]
    fn buddy_output_token_alias_preserves_explicit_values_and_rejects_conflicts() {
        let base = json!({"messages":[{"role":"user","content":"hello"}]});
        let caps = text_capability();
        let no_limit = build_codebuddy_payload(&base, "default-model", &caps).unwrap();
        assert!(no_limit.get("max_tokens").is_none());
        for keys in [
            vec!["max_completion_tokens"],
            vec!["max_tokens"],
            vec!["max_completion_tokens", "max_tokens"],
        ] {
            let mut input = base.clone();
            for key in keys {
                input[key] = json!(123456);
            }
            let payload = build_codebuddy_payload(&input, "default-model", &caps).unwrap();
            assert_eq!(payload["max_tokens"], 123456);
            assert!(payload.get("max_completion_tokens").is_none());
        }
        let mut input = base;
        input["max_tokens"] = json!(64);
        input["max_completion_tokens"] = json!(128);
        assert!(build_codebuddy_payload(&input, "default-model", &caps)
            .unwrap_err()
            .contains("conflicting max_tokens"));
    }

    #[test]
    fn tool_history_repair_moves_large_results_without_copying_their_storage() {
        let output = "tool result ".repeat(100_000);
        let mut messages = vec![
            json!({"role":"assistant", "tool_calls":[{"id":"call1", "type":"function", "function":{"name":"lookup","arguments":"{}"}}]}),
            json!({"role":"tool", "tool_call_id":"call1", "content":output}),
            json!({"role":"user", "content":"continue"}),
        ];
        let pointer = messages[1]["content"].as_str().unwrap().as_ptr();
        repair_codebuddy_tool_history(&mut messages).unwrap();
        assert_eq!(messages[1]["content"].as_str().unwrap().as_ptr(), pointer);
        assert_eq!(messages.len(), 3);
    }

    include!("codebuddy_runtime/image_tests.rs");
}

#[cfg(test)]
mod compatibility_increment_tests {
    use super::*;
    fn call(id: &str) -> Value {
        json!({"id":id,"type":"function","function":{"name":"lookup","arguments":"{}"}})
    }
    fn result(id: &str) -> Value {
        json!({"role":"tool","tool_call_id":id,"content":format!("result-{id}")})
    }
    #[test]
    fn buddy_split_parallel_calls_preserve_results_in_both_orders() {
        for reversed in [false, true] {
            let mut messages = vec![
                json!({"role":"user","content":"before"}),
                json!({"role":"assistant","content":"","tool_calls":[call("a")]}),
                json!({"role":"assistant","content":null,"tool_calls":[call("b")]}),
                result(if reversed { "b" } else { "a" }),
                result(if reversed { "a" } else { "b" }),
                json!({"role":"user","content":"after"}),
            ];
            let original_results = messages[3..5].to_vec();
            repair_codebuddy_tool_history(&mut messages).unwrap();
            assert_eq!(messages.len(), 5);
            assert_eq!(messages[1]["tool_calls"], json!([call("a"), call("b")]));
            assert_eq!(messages[2..4], original_results);
            assert_eq!(messages[4]["content"], "after");
        }
    }
    #[test]
    fn buddy_interleaved_instructions_fail_instead_of_losing_complete_results() {
        for role in ["developer", "system"] {
            let mut messages = vec![
                json!({"role":"assistant","tool_calls":[call("a"),call("b")]}),
                result("a"),
                json!({"role":role,"content":"Do not change these instructions"}),
                result("b"),
            ];
            assert!(repair_codebuddy_tool_history(&mut messages)
                .unwrap_err()
                .contains("refusing to reorder or discard"));
        }
    }
    #[test]
    fn buddy_split_calls_never_merge_reasoning_text_or_duplicate_ids() {
        for extra in [
            json!({"content":"explanation"}),
            json!({"reasoning_content":"reason"}),
        ] {
            let mut first = json!({"role":"assistant","tool_calls":[call("a")]});
            first
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let mut messages = vec![
                first.clone(),
                json!({"role":"assistant","tool_calls":[call("b")]}),
                result("b"),
            ];
            merge_codebuddy_split_tool_calls(&mut messages);
            assert_eq!(messages[0], first);
            assert_eq!(messages.len(), 3);
        }
        let mut messages = vec![
            json!({"role":"assistant","tool_calls":[call("a")]}),
            json!({"role":"assistant","tool_calls":[call("a")]}),
        ];
        merge_codebuddy_split_tool_calls(&mut messages);
        assert_eq!(messages.len(), 2);
    }
    #[test]
    fn buddy_interrupted_declaration_never_erases_later_complete_round() {
        for interrupted in ["interrupted", ""] {
            let mut messages = vec![
                json!({"role":"assistant","tool_calls":[call(interrupted)]}),
                json!({"role":"assistant","tool_calls":[call("complete")]}),
                result("complete"),
            ];
            repair_codebuddy_tool_history(&mut messages).unwrap();
            assert_eq!(messages.len(), 2);
            assert_eq!(messages[0]["tool_calls"], json!([call("complete")]));
            assert_eq!(messages[1], result("complete"));
        }
    }
    #[test]
    fn buddy_catalog_exclusion_reasons_never_grant_entitlement() {
        for product in [ProviderType::CodeBuddyOAuth, ProviderType::WorkBuddyOAuth] {
            for site in [CodeBuddySite::Cn, CodeBuddySite::Intl] {
                let catalog = parse_buddy_model_catalog(
                    &json!({"models":[
                    {"id":"hy3","supportsReasoning":false},
                    {"id":"glm-5.2","enable":false},
                    {"id":"kimi-k2.5"},
                    {"id":"unreviewed-test-model","secret":"must not retain"}],
                    "agents":[{"name":"cli","models":["hy3","glm-5.2","unreviewed-test-model"]}]}),
                    product,
                    site,
                )
                .unwrap();
                assert_eq!(catalog.enabled_models, ["hy3"]);
                assert_eq!(catalog.exclusion_reason("glm-5.2"), "upstream_disabled");
                assert_eq!(
                    catalog.exclusion_reason("kimi-k2.5"),
                    "not_enabled_for_generation_identity"
                );
                assert_eq!(
                    catalog.exclusion_reason("unreviewed-test-model"),
                    "not_reviewed_by_server"
                );
                assert_eq!(
                    catalog.exclusion_reason("absent"),
                    "not_authorized_in_bound_catalog"
                );
                assert!(!catalog.raw_configs.contains_key("unreviewed-test-model"));
            }
        }
    }
}
