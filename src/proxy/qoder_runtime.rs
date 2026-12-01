use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OwnedMutexGuard, RwLock};

use crate::domain::qoder::{QoderCosySession, QoderCredentialRail, QoderSite};

mod canonical;
mod media;
mod parameters;
mod resident;
use crate::infra::resident_memory::{ResidentMemoryBudget, ResidentMemoryReservation};
pub(crate) use canonical::claude_to_chat;
#[cfg(test)]
mod enhancement_tests;
pub(crate) use media::validate_source_images;
pub(crate) use parameters::source_controls;
pub use resident::QoderResidentSession;
use resident::{QoderResidentCatalog, ResidentSessionEntry, RuntimeFlights};

const MAX_RUNTIME_ENTRIES: usize = 128;
const MAX_MODEL_CATALOG_ENTRIES: usize = 256;
const MAX_MODEL_KEY_BYTES: usize = 256;
const MAX_RESPONSE_ALIASES: usize = 1024;
const MAX_RESPONSE_ALIAS_BYTES: usize = 8 * 1024 * 1024;
const MAX_RESPONSE_ALIAS_ENTRY_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_ALIAS_ID_BYTES: usize = 512;
const RESPONSE_ALIAS_TTL_MS: i64 = 2 * 60 * 60 * 1000;
const SESSION_EXPIRY_BUFFER_MS: i64 = 5 * 60 * 1000;
pub const QODER_MODEL_CATALOG_TTL_MS: i64 = 60 * 60 * 1000;

const QODER_GLOBAL_MODEL_ALIASES: &[(&str, &str)] = &[
    ("claude-opus-4-6", "ultimate"),
    ("auto", "auto"),
    ("performance", "performance"),
    ("efficient", "efficient"),
    ("lite", "lite"),
    ("qwen3.8-max", "qmodel_38max"),
    ("qwen3.7-max", "qmodel_latest"),
    ("qwen3.7-plus", "qmodel"),
    ("kimi-k3", "kmodel_latest"),
    ("kimi-k2.7-code", "kmodel"),
    ("glm-5.3", "gmodel"),
    ("glm-5.2", "gm51model"),
    ("deepseek-v4-pro", "dmodel"),
    ("deepseek-v4-flash", "dfmodel"),
    ("minimax-m3", "mmodel"),
];

const QODER_CN_MODEL_ALIASES: &[(&str, &str)] = &[
    ("auto", "auto"),
    ("qwen3.8-max", "qmodel_38max"),
    ("qwen3.7-max", "qmodel_latest"),
    ("qwen3.7-plus", "qmodel"),
    ("qwen3.6-flash", "q36fmodel"),
    ("deepseek-v4-pro", "dmodel"),
    ("deepseek-v4-flash", "dfmodel"),
    ("glm-5.3", "gmodel"),
    ("glm-5.2", "gm51model"),
    ("kimi-k2.7-code", "kmodel"),
    ("minimax-m2.7", "mmodel"),
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QoderRuntimeScope(String);

impl QoderRuntimeScope {
    #[allow(clippy::too_many_arguments)]
    pub fn derive(
        app: &str,
        provider_id: &str,
        provider_revision: u64,
        runtime_fingerprint: &str,
        account_id: &str,
        site: QoderSite,
        credential_rail: QoderCredentialRail,
        auth_identity_generation: u64,
        token_refresh_generation: u64,
        account_incarnation: u64,
        request_identity_fingerprint: &str,
    ) -> Result<Self, String> {
        let values = [
            app.trim(),
            provider_id.trim(),
            runtime_fingerprint.trim(),
            account_id.trim(),
            request_identity_fingerprint.trim(),
        ];
        if values.iter().any(|value| value.is_empty()) {
            return Err("Qoder runtime scope contains an empty identity component".to_string());
        }
        Ok(Self(scoped_digest(
            b"tokenswitch-client:qoder-runtime:v2\0",
            [
                values[0],
                values[1],
                &provider_revision.to_string(),
                values[2],
                values[3],
                site.as_str(),
                credential_rail.as_str(),
                &auth_identity_generation.to_string(),
                &token_refresh_generation.to_string(),
                &account_incarnation.to_string(),
                values[4],
            ],
            "qoder-runtime-v2",
        )))
    }

    fn key(&self) -> &str {
        &self.0
    }
}

fn scoped_digest<const N: usize>(domain: &[u8], values: [&str; N], prefix: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    for value in values {
        hasher.update((value.len() as u64).to_be_bytes());
        hasher.update(value.as_bytes());
    }
    format!("{prefix}:{:x}", hasher.finalize())
}

#[derive(Clone)]
pub struct QoderCachedSession {
    pub session: Arc<QoderResidentSession>,
    pub gateway_base_url: String,
    pub expires_at_ms: Option<i64>,
    cached_at_ms: i64,
}

impl QoderCachedSession {
    pub fn new(
        session: QoderCosySession,
        gateway_base_url: String,
        expires_at_ms: Option<i64>,
        cached_at_ms: i64,
    ) -> Result<Self, String> {
        let gateway_base_url = gateway_base_url.trim().trim_end_matches('/').to_string();
        if gateway_base_url.is_empty() {
            return Err("Qoder session gateway URL is empty".to_string());
        }
        Ok(Self {
            session: Arc::new(QoderResidentSession::new(session)),
            gateway_base_url,
            expires_at_ms,
            cached_at_ms,
        })
    }

    fn is_fresh(&self, now_ms: i64) -> bool {
        self.expires_at_ms.is_none_or(|expires_at_ms| {
            expires_at_ms > now_ms.saturating_add(SESSION_EXPIRY_BUFFER_MS)
        })
    }
}

impl std::fmt::Debug for QoderCachedSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QoderCachedSession")
            .field("site", &self.session.site)
            .field("gateway_base_url", &self.gateway_base_url)
            .field("expires_at_ms", &self.expires_at_ms)
            .field("cached_at_ms", &self.cached_at_ms)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct QoderModelCatalog {
    data: Arc<QoderResidentCatalog>,
    pub fetched_at_ms: i64,
    expires_at_ms: i64,
}

impl std::ops::Deref for QoderModelCatalog {
    type Target = FetchedQoderModelCatalog;
    fn deref(&self) -> &Self::Target {
        &self.data.value
    }
}

impl PartialEq for QoderModelCatalog {
    fn eq(&self, other: &Self) -> bool {
        self.data.value == other.data.value
            && self.fetched_at_ms == other.fetched_at_ms
            && self.expires_at_ms == other.expires_at_ms
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QoderModelCapability {
    pub model_key: String,
    pub display_name: Option<String>,
    pub reasoning_efforts: Vec<String>,
    pub max_input_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub runtime_context_selectable: bool,
    pub input_modalities: Vec<String>,
    pub supports_tools: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QoderPublicModelCapability {
    pub id: String,
    pub route: QoderModelCapability,
}

#[derive(Debug, Clone)]
pub struct PreparedQoderRuntime {
    pub scope: QoderRuntimeScope,
    pub session: QoderCachedSession,
    pub catalog: QoderModelCatalog,
    pub credential_rail: QoderCredentialRail,
    pub account_id: String,
    pub auth_identity_generation: u64,
    pub token_refresh_generation: u64,
    pub account_incarnation: u64,
}

impl PreparedQoderRuntime {
    pub fn exact_model_config(&self, model_key: &str) -> Option<&Value> {
        self.catalog.exact_config(model_key)
    }

    pub fn retained_bytes(&self) -> usize {
        self.scope
            .0
            .capacity()
            .saturating_add(self.session.gateway_base_url.capacity())
            .saturating_add(self.session.session.unaccounted_bytes())
            .saturating_add(if self.catalog.data._memory.is_none() {
                self.catalog.retained_bytes()
            } else {
                0
            })
            .saturating_add(self.account_id.capacity())
    }
}

impl QoderModelCatalog {
    pub(crate) fn is_current(&self, now_ms: i64) -> bool {
        self.is_fresh(now_ms)
            && self
                .data
                .epoch
                .as_ref()
                .is_some_and(|epoch| epoch.is_current())
    }

    pub fn exact_config(&self, model_key: &str) -> Option<&Value> {
        self.raw_configs.get(model_key.trim())
    }

    pub fn public_models(&self, site: QoderSite) -> Vec<QoderPublicModelCapability> {
        let aliases = qoder_model_aliases(site);
        let mut output = Vec::new();
        for model_key in &self.enabled_models {
            let Some(capability) = self.capabilities.get(model_key) else {
                continue;
            };
            if resolve_qoder_model_key(site, model_key).ok().as_deref() != Some(model_key.as_str())
            {
                continue;
            }
            let public_ids = aliases
                .iter()
                .filter_map(|(alias, route)| (*route == model_key).then_some(*alias))
                .collect::<Vec<_>>();
            if public_ids.is_empty() {
                output.push(QoderPublicModelCapability {
                    id: model_key.clone(),
                    route: capability.clone(),
                });
            } else {
                output.extend(public_ids.into_iter().map(|id| QoderPublicModelCapability {
                    id: id.to_string(),
                    route: capability.clone(),
                }));
            }
        }
        output.sort_by(|left, right| left.id.cmp(&right.id));
        output.dedup_by(|left, right| left.id == right.id);
        output
    }

    fn is_fresh(&self, now_ms: i64) -> bool {
        self.expires_at_ms > now_ms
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
                let modalities = capability.input_modalities.iter().fold(
                    capability
                        .input_modalities
                        .capacity()
                        .saturating_mul(std::mem::size_of::<String>()),
                    |bytes, modality| bytes.saturating_add(modality.capacity()),
                );
                bytes
                    .saturating_add(std::mem::size_of::<(String, QoderModelCapability)>())
                    .saturating_add(std::mem::size_of::<usize>() * 3)
                    .saturating_add(key.capacity())
                    .saturating_add(capability.model_key.capacity())
                    .saturating_add(
                        capability
                            .display_name
                            .as_ref()
                            .map_or(0, |name| name.capacity()),
                    )
                    .saturating_add(reasoning)
                    .saturating_add(modalities)
            });
        enabled_models
            .saturating_add(raw_configs)
            .saturating_add(capabilities)
            .saturating_add(
                self.catalog_entries.iter().fold(
                    self.catalog_entries
                        .capacity()
                        .saturating_mul(std::mem::size_of::<QoderCatalogEntry>()),
                    |bytes, entry| {
                        bytes
                            .saturating_add(entry.model_key.capacity())
                            .saturating_add(entry.source.as_ref().map_or(0, String::capacity))
                    },
                ),
            )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchedQoderModelCatalog {
    pub enabled_models: Vec<String>,
    pub raw_configs: BTreeMap<String, Value>,
    pub capabilities: BTreeMap<String, QoderModelCapability>,
    pub catalog_entries: Vec<QoderCatalogEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QoderCatalogScene {
    Chat,
    App,
}

/// Discovery observations are deliberately separate from inference permission.
/// An enabled app row is not evidence for the reviewed COSY chat operation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QoderCatalogEntry {
    pub model_key: String,
    pub scene: QoderCatalogScene,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub enabled: bool,
    pub selected: bool,
    pub executable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QoderResponseContinuation {
    pub(crate) session_id: String,
    pub(crate) downstream_model: String,
    pub(crate) system_fingerprint: [u8; 32],
    pub(crate) tools_fingerprint: [u8; 32],
    pub(crate) tool_names: Vec<String>,
    pub(crate) pending_tool_calls: Vec<Value>,
}

impl QoderResponseContinuation {
    fn retained_bytes(&self) -> usize {
        self.session_id
            .capacity()
            .saturating_add(self.downstream_model.capacity())
            .saturating_add(self.system_fingerprint.len())
            .saturating_add(self.tools_fingerprint.len())
            .saturating_add(
                self.tool_names
                    .capacity()
                    .saturating_mul(std::mem::size_of::<String>()),
            )
            .saturating_add(self.tool_names.iter().map(String::capacity).sum::<usize>())
            .saturating_add(
                self.pending_tool_calls
                    .capacity()
                    .saturating_mul(std::mem::size_of::<Value>()),
            )
            .saturating_add(
                self.pending_tool_calls
                    .iter()
                    .map(super::request_memory::retained_json_bytes)
                    .sum::<usize>(),
            )
    }
}

#[derive(Debug, Clone)]
pub(crate) struct QoderContinuationInput {
    pub(crate) system_fingerprint: [u8; 32],
    pub(crate) tools_fingerprint: [u8; 32],
    pub(crate) tool_names: Vec<String>,
    pub(crate) explicit_system: bool,
    pub(crate) explicit_tools: bool,
}

pub(crate) fn qoder_continuation_input(body: &Value) -> Result<QoderContinuationInput, String> {
    let request = body
        .as_object()
        .ok_or_else(|| "Qoder canonical Chat request must be an object".to_string())?;
    let messages = request
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| "Qoder canonical Chat request must contain messages".to_string())?;
    let mut system_parts = Vec::new();
    for message in messages {
        let message = message
            .as_object()
            .ok_or_else(|| "Qoder Chat message must be an object".to_string())?;
        if matches!(
            message.get("role").and_then(Value::as_str),
            Some("system" | "developer")
        ) {
            let text = chat_content_text(message.get("content"))?;
            if !text.trim().is_empty() {
                system_parts.push(text);
            }
        }
    }
    let system = system_parts.join("\n\n");
    let tools = normalized_tools(request)?;
    let mut tool_names = tools
        .iter()
        .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<Vec<_>>();
    tool_names.sort();
    tool_names.dedup();
    let tools_json = serde_json::to_vec(&tools)
        .map_err(|error| format!("encode Qoder tools fingerprint: {error}"))?;
    Ok(QoderContinuationInput {
        system_fingerprint: scoped_fingerprint(
            b"tokenswitch-client:qoder-system:v1\0",
            system.as_bytes(),
        ),
        tools_fingerprint: scoped_fingerprint(b"tokenswitch-client:qoder-tools:v1\0", &tools_json),
        tool_names,
        explicit_system: !system.is_empty(),
        explicit_tools: request.contains_key("tools"),
    })
}

fn scoped_fingerprint(domain: &[u8], value: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
    hasher.finalize().into()
}

#[derive(Debug)]
pub(crate) struct QoderResponseAlias {
    scope: QoderRuntimeScope,
    continuation: QoderResponseContinuation,
    inserted_at_ms: i64,
    expires_at_ms: i64,
    _memory: ResidentMemoryReservation,
}

impl QoderResponseAlias {
    fn retained_bytes(&self) -> usize {
        Self::payload_bytes(&self.scope, &self.continuation)
    }

    fn payload_bytes(scope: &QoderRuntimeScope, continuation: &QoderResponseContinuation) -> usize {
        std::mem::size_of::<Self>()
            .saturating_add(scope.0.capacity())
            .saturating_add(continuation.retained_bytes())
            .saturating_add(128)
    }
}

impl std::ops::Deref for QoderResponseAlias {
    type Target = QoderResponseContinuation;
    fn deref(&self) -> &Self::Target {
        &self.continuation
    }
}

impl PartialEq for QoderResponseAlias {
    fn eq(&self, other: &Self) -> bool {
        self.scope == other.scope
            && self.continuation == other.continuation
            && self.inserted_at_ms == other.inserted_at_ms
            && self.expires_at_ms == other.expires_at_ms
    }
}

pub struct QoderRuntimeCache {
    sessions: RwLock<BTreeMap<QoderRuntimeScope, ResidentSessionEntry>>,
    session_flights: Mutex<RuntimeFlights>,
    catalogs: RwLock<BTreeMap<QoderRuntimeScope, QoderModelCatalog>>,
    catalog_flights: Mutex<RuntimeFlights>,
    response_aliases: RwLock<BTreeMap<String, Arc<QoderResponseAlias>>>,
    parent: ResidentMemoryBudget,
}

impl std::fmt::Debug for QoderRuntimeCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QoderRuntimeCache")
            .finish_non_exhaustive()
    }
}

fn response_alias_key(
    scope: &QoderRuntimeScope,
    share_id: &str,
    user_namespace: &str,
    model_key: &str,
    response_id: &str,
) -> Option<String> {
    let values = [share_id, user_namespace, model_key, response_id];
    if values.iter().any(|value| value.is_empty())
        || response_id.len() > MAX_RESPONSE_ALIAS_ID_BYTES
        || response_id.trim() != response_id
    {
        return None;
    }
    Some(scoped_digest(
        b"tokenswitch-client:qoder-response-alias:v1\0",
        [scope.key(), values[0], values[1], values[2], values[3]],
        "qoder-response",
    ))
}

pub fn parse_qoder_model_catalog(
    value: &Value,
    site: QoderSite,
) -> Result<FetchedQoderModelCatalog, String> {
    let mut scenes = Vec::with_capacity(2);
    for (name, scene) in [
        ("chat", QoderCatalogScene::Chat),
        ("app", QoderCatalogScene::App),
    ] {
        if let Some(entries) = value.get(name) {
            let entries = entries
                .as_array()
                .ok_or_else(|| format!("Qoder model catalog {name} must be an array"))?;
            scenes.push((scene, entries));
        }
    }
    if scenes.is_empty() {
        return Err("Qoder model catalog must contain a chat or app array".to_string());
    }
    if scenes
        .iter()
        .map(|(_, entries)| entries.len())
        .sum::<usize>()
        > MAX_MODEL_CATALOG_ENTRIES
    {
        return Err(format!(
            "Qoder model catalog exceeds {MAX_MODEL_CATALOG_ENTRIES} entries"
        ));
    }

    let mut raw_configs = BTreeMap::new();
    let mut enabled_models = Vec::new();
    let mut capabilities = BTreeMap::new();
    let mut catalog_entries = Vec::new();
    for (scene, entries) in scenes {
        let mut seen = BTreeSet::new();
        for (index, entry) in entries.iter().enumerate() {
            let object = entry
                .as_object()
                .ok_or_else(|| format!("Qoder model catalog entry {index} must be an object"))?;
            let raw_key = object
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Qoder model catalog entry {index} is missing a key"))?;
            let key = raw_key.trim();
            if key.is_empty() || key != raw_key {
                return Err(format!(
                    "Qoder model catalog entry {index} has an invalid key"
                ));
            }
            if key.len() > MAX_MODEL_KEY_BYTES {
                return Err("Qoder model key exceeds the size limit".to_string());
            }
            if !seen.insert(key) {
                return Err(format!(
                    "Qoder model catalog {scene:?} contains duplicate key {key:?}"
                ));
            }
            let enabled = match object.get("enable") {
                None => true,
                Some(Value::Bool(enabled)) => *enabled,
                Some(_) => {
                    return Err(format!(
                        "Qoder model catalog enable flag for {key:?} must be boolean"
                    ))
                }
            };
            // App metadata is an opaque discovery observation. Only chat config
            // participates in the reviewed parameter and generation contracts.
            if scene == QoderCatalogScene::Chat {
                parameters::validate_catalog(object)?;
            }
            let selected = !raw_configs.contains_key(key);
            let executable = selected && scene == QoderCatalogScene::Chat && enabled;
            catalog_entries.push(QoderCatalogEntry {
                model_key: key.to_string(),
                scene,
                source: object
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                enabled,
                selected,
                executable,
            });
            // Processing chat first preserves its entire configuration and deny;
            // app cannot replace that authority, even when it advertises enable.
            if selected {
                raw_configs.insert(key.to_string(), entry.clone());
            }
            if executable {
                enabled_models.push(key.to_string());
                capabilities.insert(key.to_string(), qoder_model_capability(site, key, object));
            }
        }
    }
    enabled_models.sort();
    enabled_models.dedup();
    Ok(FetchedQoderModelCatalog {
        enabled_models,
        raw_configs,
        capabilities,
        catalog_entries,
    })
}

pub fn resolve_qoder_model_key(site: QoderSite, requested: &str) -> Result<String, String> {
    let requested = requested
        .trim()
        .strip_prefix("qoder/")
        .unwrap_or(requested.trim())
        .trim();
    if requested.is_empty() {
        return Err("Qoder request model is empty".to_string());
    }
    let alias_lookup = requested.to_ascii_lowercase();
    let aliases = qoder_model_aliases(site);
    Ok(aliases
        .iter()
        .find_map(|(alias, key)| (*alias == alias_lookup.as_str()).then_some(*key))
        .unwrap_or(requested)
        .to_string())
}

fn qoder_model_aliases(site: QoderSite) -> &'static [(&'static str, &'static str)] {
    match site {
        QoderSite::Global => QODER_GLOBAL_MODEL_ALIASES,
        QoderSite::Cn => QODER_CN_MODEL_ALIASES,
    }
}

fn qoder_model_capability(
    site: QoderSite,
    model_key: &str,
    config: &Map<String, Value>,
) -> QoderModelCapability {
    let context = parameters::context_capability(site, model_key, config);
    QoderModelCapability {
        model_key: model_key.to_string(),
        display_name: config
            .get("display_name")
            .or_else(|| config.get("displayName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && value.len() <= MAX_MODEL_KEY_BYTES)
            .map(str::to_string),
        reasoning_efforts: qoder_reasoning_efforts(site, model_key),
        max_input_tokens: context.map(|context| context.max_input_tokens),
        max_output_tokens: config.get("max_output_tokens").and_then(Value::as_u64),
        runtime_context_selectable: context.is_some_and(|context| context.runtime_selectable),
        input_modalities: if config.get("is_vl").and_then(Value::as_bool) == Some(true) {
            vec!["text".to_string(), "image".to_string()]
        } else {
            vec!["text".to_string()]
        },
        supports_tools: true,
    }
}

pub fn derive_qoder_conversation_session_id(
    scope: &QoderRuntimeScope,
    share_id: &str,
    user_namespace: &str,
    downstream_session_id: &str,
    model_key: &str,
) -> Result<String, String> {
    let values = [
        share_id.trim(),
        user_namespace.trim(),
        downstream_session_id.trim(),
        model_key.trim(),
    ];
    if values.iter().any(|value| value.is_empty()) {
        return Err("Qoder conversation scope contains an empty component".to_string());
    }
    let digest = scoped_digest(
        b"tokenswitch-client:qoder-conversation:v1\0",
        [scope.key(), values[0], values[1], values[2], values[3]],
        "",
    );
    let hex = digest.trim_start_matches(':');
    Ok(format!(
        "{}-{}-4{}-a{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreparedQoderPayload {
    pub body: Value,
    pub request_id: String,
    pub session_id: String,
    pub model_key: String,
    /// Server-owned response constraints; never serialized into COSY JSON.
    pub(crate) output_contract: super::qoder::QoderOutputContract,
}

impl PreparedQoderPayload {
    pub fn retained_bytes(&self) -> usize {
        super::request_memory::retained_json_bytes(&self.body)
            .saturating_add(self.request_id.capacity())
            .saturating_add(self.session_id.capacity())
            .saturating_add(self.model_key.capacity())
            .saturating_add(self.output_contract.retained_bytes())
    }
}

pub fn build_qoder_payload(
    canonical_chat_request: &Value,
    exact_model_config: &Value,
    site: QoderSite,
    model_key: &str,
    session_id: &str,
    user_type: &str,
    now_ms: i64,
) -> Result<PreparedQoderPayload, String> {
    build_qoder_payload_with_continuation(
        canonical_chat_request,
        exact_model_config,
        site,
        model_key,
        session_id,
        user_type,
        now_ms,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_qoder_payload_with_continuation(
    canonical_chat_request: &Value,
    exact_model_config: &Value,
    site: QoderSite,
    model_key: &str,
    session_id: &str,
    user_type: &str,
    now_ms: i64,
    continuation: Option<&QoderResponseContinuation>,
    declared_history_names: Option<&BTreeSet<String>>,
) -> Result<PreparedQoderPayload, String> {
    let request = canonical_chat_request
        .as_object()
        .ok_or_else(|| "Qoder canonical Chat request must be an object".to_string())?;
    let model_key = model_key.trim();
    let session_id = session_id.trim();
    if model_key.is_empty() || session_id.is_empty() {
        return Err("Qoder model and session identifiers are required".to_string());
    }
    let mut model_config = exact_model_config
        .as_object()
        .cloned()
        .ok_or_else(|| "Qoder live model_config must be an object".to_string())?;
    let config_key = model_config
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if config_key != model_key {
        return Err(format!(
            "Qoder live model_config key {config_key:?} does not match requested key {model_key:?}"
        ));
    }

    parameters::validate_catalog(&model_config)?;
    media::validate_canonical(
        canonical_chat_request,
        model_config.get("is_vl").and_then(Value::as_bool) == Some(true),
    )?;
    let generation_parameters = parameters::generation_parameters(request)?;

    let declared_tools = declared_tools(request)?;
    let tools = tools_for_choice(request, declared_tools.to_vec())?;
    let mut allowed_names = tools
        .iter()
        .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<BTreeSet<_>>();
    // Omitted continuation declarations inherit only the previous identities.
    // Explicit none/empty declarations must never be expanded by history.
    if !request.contains_key("tools") && !request.contains_key("tool_choice") {
        if let Some(previous) = continuation {
            allowed_names.extend(previous.tool_names.iter().cloned());
        }
    }
    let choice = request.get("tool_choice");
    let require_tool = choice.and_then(Value::as_str) == Some("required")
        || choice
            .and_then(|value| value.get("type"))
            .and_then(Value::as_str)
            .is_some_and(|kind| matches!(kind, "required" | "function"));
    let output_contract = super::qoder::QoderOutputContract {
        allowed_names,
        require_tool,
        recover_text_tools: match request.get("qoder_text_tool_recovery") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err("Qoder qoder_text_tool_recovery must be boolean".into()),
        },
    };
    if output_contract.recover_text_tools && output_contract.allowed_names.is_empty() {
        return Err("Qoder text tool recovery requires explicit callable tools".into());
    }
    // Tool choice limits the next call, not the identity of completed history.
    // Unknown/retired declarations still follow the separate acceptance gate.
    let normalized_history = normalize_tool_history_with_continuation(
        request.get("messages"),
        declared_tools,
        continuation,
        declared_history_names,
    )?;
    let normalized_history = Value::Array(normalized_history);
    let (system, mut messages, last_user_text) =
        normalize_chat_messages(Some(&normalized_history))?;
    if generation_parameters["preserve_thinking"] == false {
        for message in &mut messages {
            if let Some(object) = message.as_object_mut() {
                for field in [
                    "reasoning_content",
                    "reasoning_content_signature",
                    "reasoning_item",
                ] {
                    object.remove(field);
                }
            }
        }
    }
    if !system.is_empty() {
        messages.insert(0, qoder_message("system", &system, None, None));
    }
    add_ephemeral_cache_control(&mut messages);
    let max_tokens = qoder_max_tokens(request, &model_config);
    let reasoning = qoder_reasoning_directive(request);
    if reasoning == ReasoningDirective::Disabled
        && thinking_capability(site, model_key) == ThinkingCapability::Unsupported
    {
        return Err("Qoder model has no audited reasoning-disable control; omit the control to use its default".into());
    }
    apply_reasoning_directive(site, model_key, reasoning, &mut model_config);
    let context_capability = parameters::select_context(
        request,
        &model_config,
        parameters::context_capability(site, model_key, &model_config),
    )?;
    if let Some(context) = context_capability {
        model_config.insert(
            "max_input_tokens".to_string(),
            Value::Number(context.max_input_tokens.into()),
        );
    }

    let request_id = crate::domain::qoder::random_qoder_uuid();
    let request_set_id = crate::domain::qoder::random_qoder_uuid();
    let business_id = crate::domain::qoder::random_qoder_uuid();
    let mut compact_model_config = Map::new();
    for field in [
        "key",
        "source",
        "is_reasoning",
        "reasoning_effort",
        "max_input_tokens",
    ] {
        if let Some(value) = model_config.get(field) {
            compact_model_config.insert(field.to_string(), value.clone());
        }
    }
    compact_model_config
        .entry("key".to_string())
        .or_insert_with(|| Value::String(model_key.to_string()));

    let display_prompt = truncate_chars(&last_user_text, 30);
    let effective_user_type = if user_type.trim().is_empty() {
        "personal_standard"
    } else {
        user_type.trim()
    };
    let mut body = json!({
        "request_id": request_id,
        "request_set_id": request_set_id,
        "chat_record_id": request_id,
        "stream": true,
        "chat_task": "FREE_INPUT",
        "image_urls": null,
        "is_reply": true,
        "is_retry": false,
        "session_id": session_id,
        "code_language": "",
        "source": 1,
        "version": "3",
        "chat_prompt": "",
        "parameters": generation_parameters,
        "aliyun_user_type": effective_user_type,
        "session_type": "qodercli",
        "agent_id": "agent_common",
        "task_id": "common",
        "chat_context": {
            "chatPrompt": "",
            "features": [],
            "imageUrls": null,
            "text": {"type": "text", "text": last_user_text},
            "extra": {
                "context": [],
                "modelConfig": compact_model_config,
                "originalContent": {"type": "text", "text": last_user_text}
            }
        },
        "model_config": model_config,
        "messages": messages,
        "tools": tools,
        "business": {
            "product": "cli",
            "version": site.profile().client_version,
            "type": "agent",
            "stage": "init",
            "id": business_id,
            "name": display_prompt,
            "begin_at": now_ms
        }
    });
    body["parameters"]["max_tokens"] = Value::Number(max_tokens.into());
    if context_capability.is_some_and(|context| context.runtime_selectable) {
        let max_input_tokens = context_capability
            .expect("runtime-selectable context is present")
            .max_input_tokens;
        body["parameters"]["context_length"] = Value::Number(max_input_tokens.into());
        body["chat_context"]["extra"]["ideModelConfigOverride"] = json!({
            "max_input_tokens": max_input_tokens
        });
    }
    Ok(PreparedQoderPayload {
        body,
        request_id,
        session_id: session_id.to_string(),
        model_key: model_key.to_string(),
        output_contract,
    })
}

fn normalize_tool_history(value: Option<&Value>, tools: &[Value]) -> Result<Vec<Value>, String> {
    normalize_tool_history_with_continuation(value, tools, None, None)
}

fn normalize_tool_history_with_continuation(
    value: Option<&Value>,
    tools: &[Value],
    continuation: Option<&QoderResponseContinuation>,
    declared_history_names: Option<&BTreeSet<String>>,
) -> Result<Vec<Value>, String> {
    let messages = value
        .and_then(Value::as_array)
        .ok_or_else(|| "Qoder canonical Chat request must contain messages".to_string())?;
    let mut defined_names = tools
        .iter()
        .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect::<HashSet<_>>();
    if let Some(continuation) = continuation {
        defined_names.extend(continuation.tool_names.iter().map(String::as_str));
    }
    if let Some(names) = declared_history_names {
        defined_names.extend(names.iter().map(String::as_str));
    }
    let mut used_ids = HashSet::new();
    let mut batch_source_ids = HashMap::<String, Vec<String>>::new();
    let mut current_batch = Vec::<String>::new();
    let mut consumed = HashSet::<String>::new();
    let mut pending_results = Vec::<(usize, Value)>::new();
    let mut output = Vec::with_capacity(messages.len());
    let mut pending_names = HashMap::<String, String>::new();
    let mut matched_pending = HashSet::<String>::new();
    if let Some(continuation) = continuation {
        for call in &continuation.pending_tool_calls {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| "Qoder continuation tool call has no exact ID".to_string())?;
            let name = call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(|| "Qoder continuation tool call has no name".to_string())?;
            if !defined_names.contains(name)
                || pending_names
                    .insert(id.to_string(), name.to_string())
                    .is_some()
            {
                return Err("Qoder continuation tool call identity is ambiguous".to_string());
            }
            used_ids.insert(id.to_string());
            current_batch.push(id.to_string());
            batch_source_ids.insert(id.to_string(), vec![id.to_string()]);
        }
    }

    fn flush_results(output: &mut Vec<Value>, pending: &mut Vec<(usize, Value)>) {
        pending.sort_by_key(|(order, _)| *order);
        output.extend(pending.drain(..).map(|(_, message)| message));
    }

    for (message_index, message) in messages.iter().enumerate() {
        let object = message
            .as_object()
            .ok_or_else(|| "Qoder Chat message must be an object".to_string())?;
        let role = object
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("user");
        if role == "assistant" {
            flush_results(&mut output, &mut pending_results);
            consumed.clear();
            current_batch.clear();
            batch_source_ids.clear();
            let mut normalized = object.clone();
            if let Some(calls) = object.get("tool_calls") {
                let calls = calls
                    .as_array()
                    .ok_or_else(|| "Qoder tool_calls must be an array".to_string())?;
                let mut retained = Vec::new();
                for (call_index, call) in calls.iter().enumerate() {
                    let call = call
                        .as_object()
                        .ok_or_else(|| "Qoder tool call must be an object".to_string())?;
                    let function = call.get("function").and_then(Value::as_object);
                    let name = function
                        .and_then(|function| function.get("name"))
                        .or_else(|| call.get("name"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .ok_or_else(|| "Qoder tool call function is missing name".to_string())?;
                    if !defined_names.contains(name) {
                        crate::metrics::record_qoder_compatibility("unknown_history_tool_dropped");
                        continue;
                    }
                    let source_id = call
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|id| !id.trim().is_empty())
                        .unwrap_or_default();
                    let mut id = source_id.to_string();
                    if id.is_empty() || used_ids.contains(&id) {
                        id = format!("qoder_call_{message_index}_{call_index}");
                        while used_ids.contains(&id) {
                            id.push_str("_retry");
                        }
                        crate::metrics::record_qoder_compatibility(if source_id.is_empty() {
                            "missing_tool_id_repaired"
                        } else {
                            "duplicate_tool_id_repaired"
                        });
                    }
                    used_ids.insert(id.clone());
                    if !source_id.is_empty() {
                        batch_source_ids
                            .entry(source_id.to_string())
                            .or_default()
                            .push(id.clone());
                    }
                    current_batch.push(id.clone());
                    let arguments = function
                        .and_then(|function| function.get("arguments"))
                        .or_else(|| call.get("arguments"));
                    let arguments = match arguments {
                        None | Some(Value::Null) => "{}".to_string(),
                        Some(Value::String(value)) if value.trim().is_empty() => "{}".to_string(),
                        Some(Value::String(value)) => value.clone(),
                        Some(value) => serde_json::to_string(value)
                            .map_err(|error| format!("encode Qoder tool arguments: {error}"))?,
                    };
                    let call_type = call
                        .get("type")
                        .and_then(Value::as_str)
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or("function");
                    retained.push(json!({
                        "id": id,
                        "type": call_type,
                        "function": {"name": name, "arguments": arguments}
                    }));
                }
                if retained.is_empty() {
                    normalized.remove("tool_calls");
                } else {
                    normalized.insert("tool_calls".to_string(), Value::Array(retained));
                }
            }
            output.push(Value::Object(normalized));
            continue;
        }
        if role == "tool" {
            let requested = object
                .get("tool_call_id")
                .and_then(Value::as_str)
                .filter(|id| !id.trim().is_empty())
                .unwrap_or_default();
            let normalized_id = if requested.is_empty() {
                let mut available = current_batch.iter().filter(|id| !consumed.contains(*id));
                let first = available.next().map(String::as_str).unwrap_or_default();
                if !first.is_empty() && available.next().is_some() {
                    return Err(
                        "Qoder tool result without tool_call_id is ambiguous for parallel calls"
                            .to_string(),
                    );
                }
                first
            } else {
                batch_source_ids
                    .get(requested)
                    .and_then(|ids| ids.iter().find(|id| !consumed.contains(*id)))
                    .map(String::as_str)
                    .or_else(|| {
                        current_batch
                            .iter()
                            .find(|id| id.as_str() == requested && !consumed.contains(*id))
                            .map(String::as_str)
                    })
                    .unwrap_or_default()
            };
            if normalized_id.is_empty() || consumed.contains(normalized_id) {
                if continuation.is_some() {
                    return Err("Qoder continuation tool result has no matching call".to_string());
                }
                crate::metrics::record_qoder_compatibility("orphan_tool_result_dropped");
                continue;
            }
            let Some(order) = current_batch.iter().position(|id| id == normalized_id) else {
                crate::metrics::record_qoder_compatibility("orphan_tool_result_dropped");
                continue;
            };
            consumed.insert(normalized_id.to_string());
            if pending_names.contains_key(normalized_id) {
                matched_pending.insert(normalized_id.to_string());
            }
            let mut normalized = object.clone();
            if let Some(name) = pending_names.get(normalized_id) {
                if normalized
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|declared| declared != name)
                {
                    return Err(
                        "Qoder continuation tool result name conflicts with its call".to_string(),
                    );
                }
                normalized.insert("name".to_string(), Value::String(name.clone()));
            }
            normalized.insert(
                "tool_call_id".to_string(),
                Value::String(normalized_id.to_string()),
            );
            pending_results.push((order, Value::Object(normalized)));
            continue;
        }
        flush_results(&mut output, &mut pending_results);
        current_batch.clear();
        consumed.clear();
        batch_source_ids.clear();
        output.push(message.clone());
    }
    flush_results(&mut output, &mut pending_results);
    if continuation.is_some() && pending_names.keys().any(|id| !matched_pending.contains(id)) {
        return Err("Qoder continuation is missing a pending tool result".to_string());
    }
    Ok(output)
}

fn normalize_chat_messages(value: Option<&Value>) -> Result<(String, Vec<Value>, String), String> {
    let messages = value
        .and_then(Value::as_array)
        .ok_or_else(|| "Qoder canonical Chat request must contain messages".to_string())?;
    let mut system_parts = Vec::new();
    let mut output = Vec::new();
    let mut last_user_text = String::new();
    for message in messages {
        let object = message
            .as_object()
            .ok_or_else(|| "Qoder Chat message must be an object".to_string())?;
        let role = object
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("user");
        let (text, image_parts) =
            chat_content_parts(object.get("content"), matches!(role, "user" | "tool"))?;
        match role {
            "system" | "developer" => {
                if !text.trim().is_empty() {
                    system_parts.push(text);
                }
            }
            "user" => {
                last_user_text = text.clone();
                let mut message = qoder_message("user", &text, None, None);
                if let Some(parts) = image_parts {
                    message["content"] = Value::Array(parts.clone());
                    message["contents"] = Value::Array(parts);
                }
                output.push(message);
            }
            "assistant" => {
                let tool_calls = normalized_tool_calls(object.get("tool_calls"))?;
                let mut message = qoder_message(
                    "assistant",
                    &text,
                    (!tool_calls.is_empty()).then_some(tool_calls),
                    None,
                );
                parameters::preserve_history_reasoning(object, &mut message)?;
                output.push(message);
            }
            "tool" => {
                let call_id = object
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| "Qoder tool message is missing tool_call_id".to_string())?;
                let mut message =
                    qoder_message("tool", empty_placeholder(&text), None, Some(call_id));
                if let Some(parts) = image_parts {
                    message["content"] = Value::Array(parts.clone());
                    message["contents"] = Value::Array(parts);
                }
                if let Some(name) = object
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    message
                        .as_object_mut()
                        .expect("Qoder message is an object")
                        .insert("name".to_string(), Value::String(name.to_string()));
                }
                output.push(message);
            }
            "function" => {
                let name = object
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| "Qoder legacy function result is missing name".to_string())?;
                let mut message = qoder_message("tool", empty_placeholder(&text), None, Some(name));
                message
                    .as_object_mut()
                    .expect("Qoder message is an object")
                    .insert("name".to_string(), Value::String(name.to_string()));
                output.push(message);
            }
            other => return Err(format!("unsupported Qoder Chat message role {other:?}")),
        }
    }
    Ok((system_parts.join("\n\n"), output, last_user_text))
}

fn chat_content_text(value: Option<&Value>) -> Result<String, String> {
    chat_content_parts(value, false).map(|(text, _)| text)
}

fn chat_content_parts(
    value: Option<&Value>,
    allow_images: bool,
) -> Result<(String, Option<Vec<Value>>), String> {
    match value.unwrap_or(&Value::Null) {
        Value::Null => Ok((String::new(), None)),
        Value::String(value) => Ok((value.clone(), None)),
        Value::Array(parts) => {
            let mut output = Vec::new();
            let mut contents = Vec::new();
            let mut has_images = false;
            for part in parts {
                let object = part
                    .as_object()
                    .ok_or_else(|| "Qoder Chat content part must be an object".to_string())?;
                let kind = object
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                match kind {
                    "text" | "input_text" | "output_text" => {
                        if let Some(text) = object.get("text").and_then(Value::as_str) {
                            output.push(text.to_string());
                            contents.push(json!({"type":"text", "text":text}));
                        } else {
                            return Err("Qoder text content part requires a string".into());
                        }
                    }
                    "image_url" if allow_images => {
                        has_images = true;
                        contents.push(part.clone());
                    }
                    "image" | "image_url" | "input_image" => return Err(
                        "Qoder images require a vision-enabled user/tool image_url content part"
                            .to_string(),
                    ),
                    other => {
                        return Err(format!(
                            "unsupported Qoder Chat content part type {other:?}"
                        ))
                    }
                }
            }
            Ok((output.join("\n"), has_images.then_some(contents)))
        }
        _ => Err("Qoder Chat content must be text, an array, or null".to_string()),
    }
}

fn qoder_message(
    role: &str,
    text: &str,
    tool_calls: Option<Vec<Value>>,
    tool_call_id: Option<&str>,
) -> Value {
    let content = if role == "user" { "" } else { text };
    let contents = if text.is_empty() {
        Vec::new()
    } else {
        vec![json!({"type": "text", "text": text})]
    };
    let mut message = json!({
        "role": role,
        "content": content,
        "contents": contents,
        "reasoning_content_signature": "",
        "response_meta": blank_response_meta()
    });
    let object = message.as_object_mut().expect("Qoder message is an object");
    if let Some(tool_calls) = tool_calls {
        object.insert("tool_calls".to_string(), Value::Array(tool_calls));
    }
    if let Some(call_id) = tool_call_id {
        object.insert(
            "tool_call_id".to_string(),
            Value::String(call_id.to_string()),
        );
        object.insert(
            "tool_call_call_id".to_string(),
            Value::String(call_id.to_string()),
        );
    }
    message
}

fn blank_response_meta() -> Value {
    json!({
        "id": "",
        "usage": {
            "prompt_tokens": 0,
            "completion_tokens": 0,
            "total_tokens": 0,
            "completion_tokens_details": {"reasoning_tokens": 0},
            "prompt_tokens_details": {"cached_tokens": 0}
        }
    })
}

fn normalized_tool_calls(value: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(calls) = value.and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut output = Vec::with_capacity(calls.len());
    for call in calls {
        let object = call
            .as_object()
            .ok_or_else(|| "Qoder tool call must be an object".to_string())?;
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "Qoder tool call is missing id".to_string())?;
        let function = object
            .get("function")
            .and_then(Value::as_object)
            .ok_or_else(|| "Qoder tool call is missing function".to_string())?;
        let name = function
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "Qoder tool call function is missing name".to_string())?;
        let arguments = match function.get("arguments") {
            None | Some(Value::Null) => "{}".to_string(),
            Some(Value::String(value)) if value.trim().is_empty() => "{}".to_string(),
            Some(Value::String(value)) => value.clone(),
            Some(value) => serde_json::to_string(value)
                .map_err(|error| format!("encode Qoder tool arguments: {error}"))?,
        };
        output.push(json!({
            "id": id,
            "type": object.get("type").and_then(Value::as_str).unwrap_or("function"),
            "function": {"name": name, "arguments": arguments}
        }));
    }
    Ok(output)
}

fn normalized_tools(request: &Map<String, Value>) -> Result<Vec<Value>, String> {
    tools_for_choice(request, declared_tools(request)?.to_vec())
}

fn declared_tools(request: &Map<String, Value>) -> Result<&[Value], String> {
    if request
        .get("tools")
        .is_some_and(|tools| !tools.is_null() && !tools.is_array())
    {
        return Err("Qoder tools must be an array or null".into());
    }
    let tools = request
        .get("tools")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if tools.len() > 128 {
        return Err("Qoder tools exceed the 128 declaration limit".into());
    }
    let mut names = BTreeSet::new();
    for tool in tools {
        let function = tool
            .get("function")
            .and_then(Value::as_object)
            .ok_or_else(|| "Qoder tool must contain a function object".to_string())?;
        if function
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            return Err("Qoder tool function is missing name".to_string());
        }
        let name = function["name"].as_str().expect("validated tool name");
        if name.trim() != name
            || !names.insert(name)
            || tool.get("type").is_some_and(|kind| kind != "function")
        {
            return Err("Qoder tools require unique exact names and function type".into());
        }
    }
    Ok(tools)
}

fn tools_for_choice(
    request: &Map<String, Value>,
    mut tools: Vec<Value>,
) -> Result<Vec<Value>, String> {
    let choice = match request.get("tool_choice") {
        None | Some(Value::Null) => None,
        Some(Value::String(mode)) => Some((mode.as_str(), None)),
        Some(Value::Object(object)) => {
            let mode = object
                .get("type")
                .and_then(Value::as_str)
                .ok_or_else(|| "Qoder tool_choice requires a type".to_string())?;
            let name = object
                .get("function")
                .and_then(Value::as_object)
                .and_then(|function| function.get("name"))
                .or_else(|| object.get("name"))
                .and_then(Value::as_str);
            Some((mode, name))
        }
        Some(_) => return Err("Qoder tool_choice must be a string or object".to_string()),
    };
    if choice.is_some_and(|(mode, _)| mode == "none") {
        return Ok(Vec::new());
    }
    match choice {
        None | Some(("auto", _)) => Ok(tools),
        Some(("required", _)) if !tools.is_empty() => Ok(tools),
        Some(("required", _)) => Err("Qoder required tool_choice has no tools".to_string()),
        Some(("function", name)) => {
            let name = name
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| "Qoder function tool_choice requires a name".to_string())?;
            tools.retain(|tool| {
                tool.pointer("/function/name").and_then(Value::as_str) == Some(name)
            });
            if tools.is_empty() {
                return Err("Qoder tool_choice references an undeclared tool".to_string());
            }
            Ok(tools)
        }
        Some(_) => Err("Qoder tool_choice type is unsupported".to_string()),
    }
}

fn qoder_max_tokens(request: &Map<String, Value>, config: &Map<String, Value>) -> u64 {
    let configured = config
        .get("max_output_tokens")
        .and_then(positive_u64)
        .unwrap_or(32_768);
    ["max_completion_tokens", "max_tokens", "max_output_tokens"]
        .into_iter()
        .find_map(|field| request.get(field).and_then(positive_u64))
        .map(|requested| requested.min(configured))
        .unwrap_or(configured)
}

fn positive_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|value| u64::try_from(value).ok()))
        .filter(|value| *value > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReasoningDirective {
    Unspecified,
    Disabled,
    Enabled(&'static str),
}

fn qoder_reasoning_directive(request: &Map<String, Value>) -> ReasoningDirective {
    let raw = request
        .get("reasoning_effort")
        .or_else(|| {
            request
                .get("reasoning")
                .and_then(Value::as_object)
                .and_then(|reasoning| reasoning.get("effort"))
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase);
    match raw.as_deref() {
        None | Some("") => ReasoningDirective::Unspecified,
        Some("none" | "disabled" | "off") => ReasoningDirective::Disabled,
        Some("minimal" | "low") => ReasoningDirective::Enabled("low"),
        Some("medium") => ReasoningDirective::Enabled("medium"),
        Some("high") => ReasoningDirective::Enabled("high"),
        Some("xhigh" | "very_high" | "very-high" | "max") => ReasoningDirective::Enabled("max"),
        Some(_) => ReasoningDirective::Unspecified,
    }
}

pub(super) fn requested_effort_for_diagnostics(request: &Value) -> Option<&'static str> {
    match qoder_reasoning_directive(request.as_object()?) {
        ReasoningDirective::Unspecified => None,
        ReasoningDirective::Disabled => Some("none"),
        ReasoningDirective::Enabled(effort) => Some(effort),
    }
}

/// Read only the final prepared wire. An enabled toggle does not name an
/// effort, and unknown catalog strings must never become log labels.
pub(super) fn wire_effort_for_diagnostics(body: &Value) -> Option<&'static str> {
    match body
        .pointer("/model_config/is_reasoning")
        .and_then(Value::as_bool)
    {
        Some(false) => Some("none"),
        Some(true) => match body
            .pointer("/model_config/reasoning_effort")
            .and_then(Value::as_str)
        {
            Some("low") => Some("low"),
            Some("medium") => Some("medium"),
            Some("high") => Some("high"),
            Some("xhigh") => Some("xhigh"),
            Some("max") => Some("max"),
            _ => None,
        },
        None => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThinkingCapability {
    Unsupported,
    ToggleOnly,
    HighMax,
    LowHighMax,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QoderContextCapability {
    max_input_tokens: u64,
    runtime_selectable: bool,
}

fn thinking_capability(site: QoderSite, model_key: &str) -> ThinkingCapability {
    match model_key {
        "qmodel_38max" | "qmodel_latest" | "qmodel" => ThinkingCapability::ToggleOnly,
        "dmodel" | "dfmodel" | "gm51model" => ThinkingCapability::HighMax,
        "gmodel" => ThinkingCapability::LowHighMax,
        "q36fmodel" if site == QoderSite::Cn => ThinkingCapability::Unsupported,
        _ => ThinkingCapability::Unsupported,
    }
}

fn qoder_reasoning_efforts(site: QoderSite, model_key: &str) -> Vec<String> {
    let efforts: &[&str] = match thinking_capability(site, model_key) {
        ThinkingCapability::Unsupported => &[],
        ThinkingCapability::ToggleOnly => &["none", "high"],
        ThinkingCapability::HighMax => &["none", "high", "max"],
        ThinkingCapability::LowHighMax => &["none", "low", "high", "max"],
    };
    efforts.iter().map(|effort| (*effort).to_string()).collect()
}

fn qoder_context_capability(site: QoderSite, model_key: &str) -> Option<QoderContextCapability> {
    let capability = match (site, model_key) {
        (QoderSite::Global, "auto" | "efficient" | "lite") | (QoderSite::Cn, "auto") => {
            QoderContextCapability {
                max_input_tokens: 180_000,
                runtime_selectable: false,
            }
        }
        (QoderSite::Global, "kmodel") | (QoderSite::Cn, "kmodel") => QoderContextCapability {
            max_input_tokens: 256_000,
            runtime_selectable: true,
        },
        (QoderSite::Cn, "mmodel") => QoderContextCapability {
            max_input_tokens: 200_000,
            runtime_selectable: true,
        },
        (
            QoderSite::Global,
            "ultimate" | "performance" | "qmodel_38max" | "qmodel_latest" | "qmodel"
            | "kmodel_latest" | "gmodel" | "gm51model" | "dmodel" | "dfmodel" | "mmodel",
        )
        | (
            QoderSite::Cn,
            "qmodel_38max" | "qmodel_latest" | "qmodel" | "q36fmodel" | "dmodel" | "dfmodel"
            | "gmodel" | "gm51model",
        ) => QoderContextCapability {
            max_input_tokens: 1_000_000,
            runtime_selectable: true,
        },
        _ => return None,
    };
    Some(capability)
}

fn apply_reasoning_directive(
    site: QoderSite,
    model_key: &str,
    directive: ReasoningDirective,
    model_config: &mut Map<String, Value>,
) {
    let capability = thinking_capability(site, model_key);
    if capability == ThinkingCapability::Unsupported || directive == ReasoningDirective::Unspecified
    {
        return;
    }
    let enabled = !matches!(directive, ReasoningDirective::Disabled);
    model_config.insert("is_reasoning".to_string(), Value::Bool(enabled));
    if matches!(
        capability,
        ThinkingCapability::HighMax | ThinkingCapability::LowHighMax
    ) || !enabled
    {
        let effort = match directive {
            ReasoningDirective::Enabled(effort) => match capability {
                ThinkingCapability::HighMax => match effort {
                    "low" | "medium" => "high",
                    _ => "max",
                },
                ThinkingCapability::LowHighMax => match effort {
                    "low" => "low",
                    "medium" | "high" => "high",
                    _ => "max",
                },
                ThinkingCapability::Unsupported | ThinkingCapability::ToggleOnly => effort,
            },
            ReasoningDirective::Disabled => "none",
            ReasoningDirective::Unspecified => return,
        };
        model_config.insert(
            "reasoning_effort".to_string(),
            Value::String(effort.to_string()),
        );
    }
}

fn add_ephemeral_cache_control(messages: &mut [Value]) {
    for message in messages.iter_mut().rev() {
        let Some(contents) = message.get_mut("contents").and_then(Value::as_array_mut) else {
            continue;
        };
        for block in contents.iter_mut().rev() {
            if block.get("type").and_then(Value::as_str) != Some("text")
                || block
                    .get("text")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            {
                continue;
            }
            block
                .as_object_mut()
                .expect("Qoder content block is an object")
                .entry("cache_control".to_string())
                .or_insert_with(|| json!({"type": "ephemeral"}));
            return;
        }
    }
}

fn empty_placeholder(value: &str) -> &str {
    if value.is_empty() {
        "(empty)"
    } else {
        value
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let mut output = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        output.push_str("...");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::qoder::{
        qoder_decode, qoder_encode, sign_qoder_request, QoderIdentity, QoderMachineIdentity,
        QODER_GENERATION_PATH, QODER_GENERATION_SIGNATURE_PATH, QODER_MODEL_LIST_PATH,
        QODER_MODEL_LIST_SIGNATURE_PATH, QODER_QUOTA_PATH, QODER_QUOTA_SIGNATURE_PATH,
    };

    fn scope(
        token_generation: u64,
        site: QoderSite,
        rail: QoderCredentialRail,
    ) -> QoderRuntimeScope {
        QoderRuntimeScope::derive(
            "claude",
            "provider-a",
            3,
            "runtime-a",
            "account-a",
            site,
            rail,
            7,
            token_generation,
            11,
            "request-a",
        )
        .unwrap()
    }

    fn continuation(session_id: &str) -> QoderResponseContinuation {
        QoderResponseContinuation {
            session_id: session_id.to_string(),
            downstream_model: "auto".to_string(),
            system_fingerprint: [7; 32],
            tools_fingerprint: [8; 32],
            tool_names: vec!["lookup".to_string()],
            pending_tool_calls: vec![json!({
                "id": "call_1",
                "type": "function",
                "function": {"name": "lookup", "arguments": "{}"}
            })],
        }
    }

    #[tokio::test]
    async fn response_alias_is_exact_scoped_bounded_and_expiring() {
        let cache = QoderRuntimeCache::default();
        let bound = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let first = continuation("session-a");
        cache
            .insert_response_alias(
                bound.clone(),
                "share-a",
                "user-a",
                "auto",
                "resp_a",
                first.clone(),
                1_000,
            )
            .await
            .unwrap();
        assert_eq!(
            cache
                .response_continuation(&bound, "share-a", "user-a", "auto", "resp_a", 1_001)
                .await
                .map(|alias| alias.continuation.clone()),
            Some(first.clone())
        );
        for (scope, share, user, model, id) in [
            (bound.clone(), "share-b", "user-a", "auto", "resp_a"),
            (bound.clone(), "share-a", "user-b", "auto", "resp_a"),
            (bound.clone(), "share-a", "user-a", "other", "resp_a"),
            (bound.clone(), "share-a", "user-a", "auto", " resp_a"),
            (bound.clone(), "share-a", "user-a", "auto", "resp_a "),
            (
                scope(5, QoderSite::Global, QoderCredentialRail::GlobalOauth),
                "share-a",
                "user-a",
                "auto",
                "resp_a",
            ),
            (
                scope(4, QoderSite::Cn, QoderCredentialRail::CnOauth),
                "share-a",
                "user-a",
                "auto",
                "resp_a",
            ),
            (
                scope(4, QoderSite::Global, QoderCredentialRail::PatJobToken),
                "share-a",
                "user-a",
                "auto",
                "resp_a",
            ),
        ] {
            assert!(cache
                .response_continuation(&scope, share, user, model, id, 1_001)
                .await
                .is_none());
        }
        assert!(cache
            .insert_response_alias(
                bound.clone(),
                "share-a",
                "user-a",
                "auto",
                "resp_a",
                continuation("session-b"),
                1_002,
            )
            .await
            .is_err());
        assert!(cache
            .response_continuation(
                &bound,
                "share-a",
                "user-a",
                "auto",
                "resp_a",
                1_000 + RESPONSE_ALIAS_TTL_MS,
            )
            .await
            .is_none());

        let mut oversized = continuation("session-a");
        oversized.pending_tool_calls = vec![json!({"arguments": "x".repeat(65 * 1024)})];
        assert!(cache
            .insert_response_alias(
                bound,
                "share-a",
                "user-a",
                "auto",
                "resp_large",
                oversized,
                2_000,
            )
            .await
            .is_err());
    }

    #[tokio::test]
    async fn response_alias_evicts_oldest_and_invalidates_bound_scope() {
        let cache = QoderRuntimeCache::default();
        let bound = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        for index in 0..=MAX_RESPONSE_ALIASES {
            cache
                .insert_response_alias(
                    bound.clone(),
                    "share-a",
                    "user-a",
                    "auto",
                    &format!("resp_{index}"),
                    continuation("session-a"),
                    index as i64,
                )
                .await
                .unwrap();
        }
        assert!(cache
            .response_continuation(&bound, "share-a", "user-a", "auto", "resp_0", 1_025)
            .await
            .is_none());
        assert!(cache
            .response_continuation(&bound, "share-a", "user-a", "auto", "resp_1", 1_025)
            .await
            .is_some());
        cache.invalidate_scope(&bound).await;
        assert!(cache
            .response_continuation(&bound, "share-a", "user-a", "auto", "resp_1", 1_025)
            .await
            .is_none());
    }

    #[tokio::test]
    async fn response_alias_claim_allows_only_one_concurrent_continuation() {
        let cache = QoderRuntimeCache::default();
        let bound = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        cache
            .insert_response_alias(
                bound.clone(),
                "share-a",
                "user-a",
                "auto",
                "resp_once",
                continuation("session-a"),
                1_000,
            )
            .await
            .unwrap();
        let (first, second) = tokio::join!(
            cache.claim_response_continuation(
                &bound,
                "share-a",
                "user-a",
                "auto",
                "resp_once",
                1_001
            ),
            cache.claim_response_continuation(
                &bound,
                "share-a",
                "user-a",
                "auto",
                "resp_once",
                1_001
            )
        );
        assert_eq!(
            usize::from(first.is_some()) + usize::from(second.is_some()),
            1
        );
        assert!(cache
            .response_continuation(&bound, "share-a", "user-a", "auto", "resp_once", 1_001)
            .await
            .is_none());
    }

    fn session() -> QoderCosySession {
        QoderCosySession::new_with_key(
            QoderSite::Global,
            QoderIdentity {
                name: String::new(),
                aid: "aid-a".to_string(),
                uid: "uid-a".to_string(),
                organization_id: String::new(),
                organization_name: String::new(),
                user_type: "personal_standard".to_string(),
                security_oauth_token: "secret-job-token".to_string(),
                refresh_token: String::new(),
            },
            QoderMachineIdentity {
                machine_id: "0123456789abcdef0123456789abcdef0123".to_string(),
                machine_token: "machine-token-a".to_string(),
                machine_type: "5".to_string(),
            },
            b"0123456789abcdef",
        )
        .unwrap()
    }

    #[tokio::test]
    async fn cache_fences_site_rail_and_both_account_generations() {
        let cache = QoderRuntimeCache::default();
        let current = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let rotated = scope(5, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let pat = scope(4, QoderSite::Global, QoderCredentialRail::PatJobToken);
        let cn = scope(4, QoderSite::Cn, QoderCredentialRail::CnOauth);
        cache
            .insert_session(
                current.clone(),
                QoderCachedSession::new(
                    session(),
                    "https://api1.qoder.sh".to_string(),
                    Some(10_000_000),
                    1_000,
                )
                .unwrap(),
            )
            .await
            .unwrap();
        assert!(cache.session(&current, 2_000).await.is_some());
        assert!(cache.session(&rotated, 2_000).await.is_none());
        assert!(cache.session(&pat, 2_000).await.is_none());
        assert!(cache.session(&cn, 2_000).await.is_none());
    }

    #[tokio::test]
    async fn cache_fences_same_generation_credential_and_account_recreation() {
        let cache = QoderRuntimeCache::default();
        let original = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let changed_credential = QoderRuntimeScope::derive(
            "claude",
            "provider-a",
            3,
            "runtime-a",
            "account-a",
            QoderSite::Global,
            QoderCredentialRail::GlobalOauth,
            7,
            4,
            11,
            "request-b",
        )
        .unwrap();
        let recreated = QoderRuntimeScope::derive(
            "claude",
            "provider-a",
            3,
            "runtime-a",
            "account-a",
            QoderSite::Global,
            QoderCredentialRail::GlobalOauth,
            7,
            4,
            12,
            "request-a",
        )
        .unwrap();
        cache
            .insert_session(
                original.clone(),
                QoderCachedSession::new(
                    session(),
                    "https://api1.qoder.sh".to_string(),
                    None,
                    1_000,
                )
                .unwrap(),
            )
            .await
            .unwrap();
        cache
            .insert_catalog(
                original.clone(),
                FetchedQoderModelCatalog {
                    enabled_models: vec!["auto".to_string()],
                    raw_configs: BTreeMap::new(),
                    capabilities: BTreeMap::new(),
                    catalog_entries: Vec::new(),
                },
                1_000,
            )
            .await;
        for changed in [&changed_credential, &recreated] {
            assert_ne!(changed, &original);
            assert!(cache.session(changed, 2_000).await.is_none());
            assert!(cache.catalog(changed, 2_000).await.is_none());
        }
    }

    #[tokio::test]
    async fn authoritative_empty_catalog_is_cached() {
        let cache = QoderRuntimeCache::default();
        let scope = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        cache
            .insert_catalog(
                scope.clone(),
                FetchedQoderModelCatalog {
                    enabled_models: Vec::new(),
                    raw_configs: BTreeMap::new(),
                    capabilities: BTreeMap::new(),
                    catalog_entries: Vec::new(),
                },
                1_000,
            )
            .await;
        let catalog = cache.catalog(&scope, 1_001).await.unwrap();
        assert!(catalog.enabled_models.is_empty());
        assert!(catalog.raw_configs.is_empty());
    }

    #[test]
    fn qoder_catalog_scenes_preserve_source_and_never_grant_unverified_app_models() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../assets/contract/qoder-catalog-scenes.json"
        ))
        .unwrap();
        for site in [QoderSite::Global, QoderSite::Cn] {
            for case in fixture["cases"].as_array().unwrap() {
                let parsed = parse_qoder_model_catalog(&case["input"], site);
                if case["error"] == true {
                    assert!(
                        parsed.is_err(),
                        "{site:?}/{} accepted a malformed scene",
                        case["name"]
                    );
                    continue;
                }
                let parsed =
                    parsed.unwrap_or_else(|error| panic!("{site:?}/{}: {error}", case["name"]));
                assert_eq!(
                    serde_json::to_value(&parsed.raw_configs).unwrap(),
                    case["selectedConfigs"],
                    "{site:?}/{} lost scene selection or app discovery",
                    case["name"]
                );
                assert_eq!(
                    serde_json::to_value(&parsed.enabled_models).unwrap(),
                    case["enabledModels"],
                    "{site:?}/{} expanded inference permission",
                    case["name"]
                );
                assert_eq!(
                    serde_json::to_value(&parsed.catalog_entries).unwrap(),
                    case["catalogEntries"],
                    "{site:?}/{} lost original scene/enable/source observation",
                    case["name"]
                );
            }
        }
    }

    #[test]
    fn qoder_catalog_scenes_share_one_entry_budget() {
        let chat = (0..129)
            .map(|i| json!({"key":format!("chat-{i}")}))
            .collect::<Vec<_>>();
        let app = (0..128)
            .map(|i| json!({"key":format!("app-{i}")}))
            .collect::<Vec<_>>();
        assert!(
            parse_qoder_model_catalog(&json!({"chat":chat,"app":app}), QoderSite::Global).is_err()
        );
    }

    #[test]
    fn catalog_keeps_hidden_raw_config_but_only_exposes_enabled_models() {
        let catalog = parse_qoder_model_catalog(
            &json!({
                "chat": [
                    {"key": "auto", "display_name": "Auto", "enable": true},
                    {"key": "hidden", "display_name": "Hidden", "enable": false}
                ]
            }),
            QoderSite::Global,
        )
        .unwrap();
        assert_eq!(catalog.enabled_models, vec!["auto"]);
        assert!(catalog.raw_configs.contains_key("hidden"));
        assert_eq!(
            catalog.capabilities["auto"].display_name.as_deref(),
            Some("Auto")
        );
        assert_eq!(catalog.capabilities["auto"].max_input_tokens, Some(180_000));
        assert_eq!(catalog.capabilities["auto"].input_modalities, ["text"]);
        assert!(catalog.capabilities["auto"].supports_tools);
        assert_eq!(
            parse_qoder_model_catalog(&json!({"chat": []}), QoderSite::Global).unwrap(),
            FetchedQoderModelCatalog {
                enabled_models: Vec::new(),
                raw_configs: BTreeMap::new(),
                capabilities: BTreeMap::new(),
                catalog_entries: Vec::new()
            }
        );
        assert!(parse_qoder_model_catalog(&json!({"models": []}), QoderSite::Global).is_err());
        assert!(parse_qoder_model_catalog(&json!({"chat": [null]}), QoderSite::Global).is_err());
        assert!(parse_qoder_model_catalog(
            &json!({"chat": [{"key": "auto", "enable": "yes"}]}),
            QoderSite::Global
        )
        .is_err());
    }

    #[test]
    fn aliases_are_site_specific_and_unknown_keys_remain_exact() {
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Global, "qoder/claude-opus-4-6").unwrap(),
            "ultimate"
        );
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Cn, "qwen3.6-flash").unwrap(),
            "q36fmodel"
        );
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Global, "glm-5.3").unwrap(),
            "gmodel"
        );
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Cn, "qoder/GLM-5.3").unwrap(),
            "gmodel"
        );
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Global, "future-route").unwrap(),
            "future-route"
        );
        assert_eq!(
            resolve_qoder_model_key(QoderSite::Global, "Future-Route").unwrap(),
            "Future-Route"
        );
    }

    #[test]
    fn catalog_key_must_match_the_exact_model_config_key() {
        for key in [" leading", "trailing ", "\tindented"] {
            assert!(parse_qoder_model_catalog(
                &json!({"chat": [{"key": key, "enable": true}]}),
                QoderSite::Global,
            )
            .is_err());
        }
        let fetched = parse_qoder_model_catalog(
            &json!({"chat": [{"key": "Future-Route", "enable": true}]}),
            QoderSite::Global,
        )
        .unwrap();
        assert_eq!(fetched.enabled_models, ["Future-Route"]);
        assert!(fetched.raw_configs.contains_key("Future-Route"));
    }

    #[test]
    fn payload_hoists_control_roles_and_preserves_tools_ids_and_reasoning() {
        let request = json!({
            "model": "glm-5.2",
            "messages": [
                {"role": "system", "content": "system-a"},
                {"role": "developer", "content": [{"type":"text","text":"system-b"}]},
                {"role": "user", "content": "run"},
                {"role": "assistant", "content": null, "tool_calls": [{
                    "id": "call-a", "type": "function",
                    "function": {"name": "shell", "arguments": {"cmd":"pwd"}}
                }]},
                {"role": "tool", "tool_call_id": "call-a", "name": "shell", "content": "ok"}
            ],
            "tools": [{"type":"function","function":{"name":"shell","parameters":{"type":"object"}}}],
            "reasoning_effort": "high",
            "max_completion_tokens": 2000
        });
        let prepared = build_qoder_payload(
            &request,
            &json!({
                "key":"gm51model", "display_name":"GLM", "enable":true,
                "is_reasoning":false, "max_output_tokens":4096, "vendor":"preserved"
            }),
            QoderSite::Global,
            "gm51model",
            "session-a",
            "personal_standard",
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(prepared.body["messages"][0]["role"], "system");
        assert_eq!(
            prepared.body["messages"][0]["contents"][0]["text"],
            "system-a\n\nsystem-b"
        );
        assert_eq!(
            prepared.body["messages"][2]["tool_calls"][0]["id"],
            "call-a"
        );
        assert_eq!(prepared.body["messages"][3]["tool_call_call_id"], "call-a");
        assert_eq!(prepared.body["parameters"]["max_tokens"], 2000);
        assert_eq!(prepared.body["model_config"]["vendor"], "preserved");
        assert_eq!(prepared.body["model_config"]["is_reasoning"], true);
        assert_eq!(prepared.body["model_config"]["reasoning_effort"], "max");
        assert_eq!(prepared.body["model_config"]["max_input_tokens"], 1_000_000);
        assert_eq!(prepared.body["parameters"]["context_length"], 1_000_000);
        assert_eq!(
            prepared.body["chat_context"]["extra"]["ideModelConfigOverride"]["max_input_tokens"],
            1_000_000
        );
        assert_eq!(prepared.body["stream"], true);
    }

    #[test]
    fn forced_tool_choice_cannot_expose_other_tools_when_name_is_missing() {
        let request = json!({
            "model":"auto",
            "messages":[{"role":"user","content":"run"}],
            "tools":[
                {"type":"function","function":{"name":"read","parameters":{"type":"object"}}},
                {"type":"function","function":{"name":"write","parameters":{"type":"object"}}}
            ],
            "tool_choice":{"type":"function","function":{"name":"missing"}}
        });
        for site in [QoderSite::Global, QoderSite::Cn] {
            assert!(
                build_qoder_payload(
                    &request,
                    &json!({"key":"auto","enable":true}),
                    site,
                    "auto",
                    "session-a",
                    "personal_standard",
                    1_700_000_000_000,
                )
                .unwrap_err()
                .contains("undeclared"),
                "site={site:?}"
            );
        }
    }

    #[test]
    fn qoder_tool_choice_keeps_forced_and_automatic_modes_distinct() {
        let declared = json!([
            {"type":"function","function":{"name":"read"}},
            {"type":"function","function":{"name":"write"}}
        ]);
        let cases = [
            (json!("auto"), vec!["read", "write"]),
            (json!("required"), vec!["read", "write"]),
            (json!("none"), vec![]),
            (
                json!({"type":"function","function":{"name":"read"}}),
                vec!["read"],
            ),
            (json!({"type":"function","name":"write"}), vec!["write"]),
        ];
        for (choice, expected) in cases {
            let request = json!({"tools":declared,"tool_choice":choice});
            let tools = normalized_tools(request.as_object().unwrap()).unwrap();
            let names = tools
                .iter()
                .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
                .collect::<Vec<_>>();
            assert_eq!(names, expected);
        }
        for choice in [
            json!({"type":"function","function":{"name":" "}}),
            json!({"type":"function","function":{"name":42}}),
            json!({"type":"function"}),
            json!({"type":"unknown"}),
            json!(42),
        ] {
            let request = json!({"tools":declared,"tool_choice":choice});
            assert!(normalized_tools(request.as_object().unwrap()).is_err());
        }
        let no_tools = json!({"tool_choice":"required"});
        assert!(normalized_tools(no_tools.as_object().unwrap()).is_err());
    }

    #[test]
    fn qoder_r4_tool_choice_does_not_erase_declared_completed_history() {
        for site in [QoderSite::Global, QoderSite::Cn] {
            for choice in [
                json!("none"),
                json!({"type":"function","function":{"name":"write"}}),
            ] {
                let request = json!({
                    "messages":[
                        {"role":"user","content":"read"},
                        {"role":"assistant","tool_calls":[{"id":"read-old","type":"function","function":{"name":"read","arguments":"{\"path\":\"original\"}"}}]},
                        {"role":"tool","tool_call_id":"read-old","content":"original result"},
                        {"role":"user","content":"continue"}
                    ],
                    "tools":[
                        {"type":"function","function":{"name":"read","parameters":{"type":"object"}}},
                        {"type":"function","function":{"name":"write","parameters":{"type":"object"}}}
                    ],
                    "tool_choice":choice
                });
                let prepared = build_qoder_payload(
                    &request,
                    &json!({"key":"fixture-model","enable":true}),
                    site,
                    "fixture-model",
                    "fixture-session",
                    "personal_standard",
                    1_700_000_000_000,
                )
                .unwrap();
                let messages = prepared.body["messages"].as_array().unwrap();
                let call = messages
                    .iter()
                    .find_map(|message| {
                        message
                            .get("tool_calls")
                            .and_then(Value::as_array)
                            .and_then(|calls| calls.first())
                    })
                    .expect("tool_choice removed declared history");
                assert_eq!(call["function"]["name"], "read");
                assert_eq!(call["function"]["arguments"], r#"{"path":"original"}"#);
                assert!(messages
                    .iter()
                    .any(|message| message["tool_call_call_id"] == "read-old"
                        && message["contents"][0]["text"] == "original result"));
                let active = prepared.body["tools"].as_array().unwrap();
                if choice == "none" {
                    assert!(active.is_empty());
                } else {
                    assert_eq!(active.len(), 1);
                    assert_eq!(active[0]["function"]["name"], "write");
                }
            }
        }
    }

    #[test]
    fn qoder_r4_retired_history_final_payload_delta_remains_live_gated() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../assets/contract/qoder-r4-history-delta.json"
        ))
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let chat =
                super::super::transforms::openai_responses_to_chat(&case["responsesRequest"])
                    .unwrap();
            for site in [QoderSite::Global, QoderSite::Cn] {
                let prepared = build_qoder_payload(
                    &chat,
                    &json!({"key":"fixture-model","enable":true}),
                    site,
                    "fixture-model",
                    "fixture-session",
                    "personal_standard",
                    1_700_000_000_000,
                )
                .unwrap();
                let messages = prepared.body["messages"].as_array().unwrap();
                let projection = json!({
                    "toolNames":prepared.body["tools"].as_array().unwrap().iter().map(|tool| &tool["function"]["name"]).collect::<Vec<_>>(),
                    "historicalCallNames":messages.iter().flat_map(|message| message.get("tool_calls").and_then(Value::as_array).into_iter().flatten()).map(|call| &call["function"]["name"]).collect::<Vec<_>>(),
                    "toolResults":messages.iter().filter(|message| message["role"] == "tool").map(|message| &message["contents"]).collect::<Vec<_>>(),
                    "userText":messages.iter().filter(|message| message["role"] == "user").filter_map(|message| message["contents"][0]["text"].as_str()).collect::<Vec<_>>().join("\n")
                });
                assert_eq!(
                    projection, case["expectedPayloadProjection"],
                    "{} {site:?}",
                    case["id"]
                );
            }
        }
    }

    #[test]
    fn tool_history_repairs_missing_and_duplicate_ids_and_orders_parallel_results() {
        let tools = vec![json!({"type":"function","function":{"name":"shell"}})];
        let messages = json!([
            {"role":"assistant","tool_calls":[
                {"function":{"name":"shell","arguments":null}},
                {"id":"same","function":{"name":"shell","arguments":{"cmd":"two"}}},
                {"id":"same","function":{"name":"shell","arguments":""}}
            ]},
            {"role":"tool","tool_call_id":"same","content":"second"},
            {"role":"tool","tool_call_id":"same","content":"third"},
            {"role":"tool","tool_call_id":"qoder_call_0_0","content":"first"}
        ]);
        let normalized = normalize_tool_history(Some(&messages), &tools).unwrap();
        let calls = normalized[0]["tool_calls"].as_array().unwrap();
        assert_eq!(calls[0]["id"], "qoder_call_0_0");
        assert_eq!(calls[0]["function"]["arguments"], "{}");
        assert_eq!(calls[1]["id"], "same");
        assert_eq!(calls[1]["function"]["arguments"], r#"{"cmd":"two"}"#);
        assert_eq!(calls[2]["id"], "qoder_call_0_2");
        assert_eq!(calls[2]["function"]["arguments"], "{}");
        assert_eq!(normalized[1]["content"], "first");
        assert_eq!(normalized[2]["content"], "second");
        assert_eq!(normalized[3]["content"], "third");
        assert_eq!(normalized[3]["tool_call_id"], "qoder_call_0_2");
    }

    #[test]
    fn tool_history_filters_unknown_and_orphan_pairs_without_cross_batch_binding() {
        let tools = vec![json!({"type":"function","function":{"name":"known"}})];
        let messages = json!([
            {"role":"assistant","tool_calls":[
                {"id":"unknown-id","function":{"name":"unknown","arguments":"{}"}},
                {"id":"known-id","function":{"name":"known","arguments":"{}"}}
            ]},
            {"role":"tool","tool_call_id":"unknown-id","content":"secret-unknown"},
            {"role":"tool","tool_call_id":"known-id","content":"kept"},
            {"role":"user","content":"next"},
            {"role":"tool","tool_call_id":"known-id","content":"late-orphan"}
        ]);
        let normalized = normalize_tool_history(Some(&messages), &tools).unwrap();
        assert_eq!(normalized.len(), 3);
        assert_eq!(normalized[0]["tool_calls"].as_array().unwrap().len(), 1);
        assert_eq!(normalized[1]["content"], "kept");
        assert_eq!(normalized[2]["content"], "next");
        let encoded = serde_json::to_string(&normalized).unwrap();
        assert!(!encoded.contains("secret-unknown"));
        assert!(!encoded.contains("late-orphan"));
    }

    #[test]
    fn tool_history_only_inferrs_a_missing_result_id_when_unambiguous() {
        let tools = vec![json!({"type":"function","function":{"name":"known"}})];
        let one = json!([
            {"role":"assistant","tool_calls":[{"function":{"name":"known"}}]},
            {"role":"tool","content":"ok"}
        ]);
        let normalized = normalize_tool_history(Some(&one), &tools).unwrap();
        assert_eq!(normalized[1]["tool_call_id"], "qoder_call_0_0");

        let ambiguous = json!([
            {"role":"assistant","tool_calls":[
                {"function":{"name":"known"}}, {"function":{"name":"known"}}
            ]},
            {"role":"tool","content":"must-not-be-guessed"}
        ]);
        assert!(normalize_tool_history(Some(&ambiguous), &tools)
            .unwrap_err()
            .contains("ambiguous"));
    }

    #[test]
    fn glm_5_3_projects_client_effort_to_low_high_max() {
        for (requested, expected) in [
            ("minimal", "low"),
            ("low", "low"),
            ("medium", "high"),
            ("high", "high"),
            ("xhigh", "max"),
            ("max", "max"),
        ] {
            let prepared = build_qoder_payload(
                &json!({
                    "model": "glm-5.3",
                    "messages": [{"role": "user", "content": "run"}],
                    "reasoning_effort": requested
                }),
                &json!({
                    "key": "gmodel",
                    "display_name": "GLM-5.3",
                    "enable": true,
                    "is_reasoning": false,
                    "max_output_tokens": 131072
                }),
                QoderSite::Global,
                "gmodel",
                "session-a",
                "personal_standard",
                1_700_000_000_000,
            )
            .unwrap();
            assert_eq!(
                prepared.body["model_config"]["reasoning_effort"], expected,
                "requested={requested}"
            );
            assert_eq!(
                prepared.body["model_config"]["is_reasoning"], true,
                "requested={requested}"
            );
        }
    }

    #[test]
    fn site_model_capability_matrix_controls_effort_context_and_public_ids() {
        let global = parse_qoder_model_catalog(
            &json!({"chat": [
                {"key":"gmodel","display_name":"GLM-5.3","enable":true},
                {"key":"mmodel","display_name":"MiniMax-M3","enable":true},
                {"key":"future-route","display_name":"Future","enable":true}
            ]}),
            QoderSite::Global,
        )
        .unwrap();
        assert_eq!(
            global.capabilities["gmodel"].reasoning_efforts,
            ["none", "low", "high", "max"]
        );
        assert_eq!(
            global.capabilities["gmodel"].max_input_tokens,
            Some(1_000_000)
        );
        assert_eq!(
            global.capabilities["future-route"].reasoning_efforts,
            Vec::<String>::new()
        );
        assert_eq!(global.capabilities["future-route"].max_input_tokens, None);
        let cached = QoderModelCatalog {
            data: Arc::new(QoderResidentCatalog {
                value: global,
                _memory: None,
                epoch: None,
            }),
            fetched_at_ms: 1,
            expires_at_ms: 2,
        };
        let public = cached.public_models(QoderSite::Global);
        assert!(public
            .iter()
            .any(|model| model.id == "glm-5.3" && model.route.model_key == "gmodel"));
        assert!(public
            .iter()
            .any(|model| model.id == "minimax-m3" && model.route.model_key == "mmodel"));
        assert!(public
            .iter()
            .any(|model| model.id == "future-route" && model.route.max_input_tokens.is_none()));

        let cn = qoder_context_capability(QoderSite::Cn, "mmodel").unwrap();
        let global = qoder_context_capability(QoderSite::Global, "mmodel").unwrap();
        assert_eq!(cn.max_input_tokens, 200_000);
        assert_eq!(global.max_input_tokens, 1_000_000);
        assert!(cn.runtime_selectable && global.runtime_selectable);
    }

    #[test]
    fn public_catalog_never_advertises_a_raw_key_shadowed_by_an_alias() {
        for site in [QoderSite::Global, QoderSite::Cn] {
            for &(alias, route) in qoder_model_aliases(site) {
                if alias == route {
                    continue;
                }
                let fetched = parse_qoder_model_catalog(
                    &json!({"chat": [{"key": alias, "enable": true}]}),
                    site,
                )
                .unwrap();
                let catalog = QoderModelCatalog {
                    data: Arc::new(QoderResidentCatalog {
                        value: fetched,
                        _memory: None,
                        epoch: None,
                    }),
                    fetched_at_ms: 1,
                    expires_at_ms: 2,
                };
                assert!(
                    catalog
                        .public_models(site)
                        .iter()
                        .all(|model| model.id != alias),
                    "{site:?}/{alias} resolves to {route}, which is not enabled"
                );
            }
        }

        let fetched = parse_qoder_model_catalog(
            &json!({"chat": [
                {"key": "claude-opus-4-6", "enable": true},
                {"key": "ultimate", "enable": true}
            ]}),
            QoderSite::Global,
        )
        .unwrap();
        let catalog = QoderModelCatalog {
            data: Arc::new(QoderResidentCatalog {
                value: fetched,
                _memory: None,
                epoch: None,
            }),
            fetched_at_ms: 1,
            expires_at_ms: 2,
        };
        let public = catalog.public_models(QoderSite::Global);
        let advertised = public
            .iter()
            .find(|model| model.id == "claude-opus-4-6")
            .unwrap();
        assert_eq!(advertised.route.model_key, "ultimate");
    }

    #[test]
    fn fixed_context_routes_do_not_emit_runtime_context_override() {
        let prepared = build_qoder_payload(
            &json!({
                "model":"auto",
                "messages":[{"role":"user","content":"run"}],
                "reasoning_effort":"future-effort"
            }),
            &json!({"key":"auto","enable":true}),
            QoderSite::Cn,
            "auto",
            "session-a",
            "personal_standard",
            1_700_000_000_000,
        )
        .unwrap();
        assert_eq!(prepared.body["model_config"]["max_input_tokens"], 180_000);
        assert!(prepared.body["parameters"].get("context_length").is_none());
        assert!(prepared.body["chat_context"]["extra"]
            .get("ideModelConfigOverride")
            .is_none());
        assert!(prepared.body["model_config"]
            .get("reasoning_effort")
            .is_none());
    }

    #[test]
    fn payload_rejects_images_and_non_exact_model_config() {
        let image = json!({
            "messages": [{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,AA=="}}]}]
        });
        assert!(build_qoder_payload(
            &image,
            &json!({"key":"auto"}),
            QoderSite::Global,
            "auto",
            "session-a",
            "",
            1,
        )
        .unwrap_err()
        .contains("image input"));
        let text = json!({"messages":[{"role":"user","content":"hi"}]});
        assert!(build_qoder_payload(
            &text,
            &json!({"key":"other"}),
            QoderSite::Global,
            "auto",
            "session-a",
            "",
            1,
        )
        .is_err());
    }

    #[test]
    fn conversation_session_is_stable_and_scope_isolating() {
        let first = scope(4, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let rotated = scope(5, QoderSite::Global, QoderCredentialRail::GlobalOauth);
        let a = derive_qoder_conversation_session_id(&first, "share", "user", "session", "auto")
            .unwrap();
        let b = derive_qoder_conversation_session_id(&first, "share", "user", "session", "auto")
            .unwrap();
        let c = derive_qoder_conversation_session_id(&rotated, "share", "user", "session", "auto")
            .unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    fn qoder_oracle_fixture() -> Value {
        serde_json::from_str(include_str!("../../assets/contract/qoder-cli-oracle.json"))
            .expect("Qoder CLI oracle fixture must be valid JSON")
    }

    fn fixture_site(value: &str) -> QoderSite {
        match value {
            "global" => QoderSite::Global,
            "cn" => QoderSite::Cn,
            other => panic!("unexpected Qoder oracle site {other:?}"),
        }
    }

    fn assert_uuid_v4(value: &str, label: &str) {
        let bytes = value.as_bytes();
        assert_eq!(bytes.len(), 36, "{label} must be a UUID");
        for index in [8, 13, 18, 23] {
            assert_eq!(bytes[index], b'-', "{label} has an invalid UUID separator");
        }
        assert_eq!(bytes[14], b'4', "{label} must be UUID v4");
        assert!(
            matches!(bytes[19].to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b'),
            "{label} must use an RFC 4122 variant"
        );
        assert!(bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| { [8, 13, 18, 23].contains(&index) || byte.is_ascii_hexdigit() }));
    }

    fn session_for_site(site: QoderSite) -> QoderCosySession {
        let machine_id = match site {
            QoderSite::Global => "0123456789abcdef0123456789abcdef0123",
            QoderSite::Cn => "018f47ec-51d8-4c2a-9c2b-4f859709c9e7",
        };
        QoderCosySession::new_with_key(
            site,
            QoderIdentity {
                name: "Oracle User".to_string(),
                aid: "oracle-aid".to_string(),
                uid: "oracle-uid".to_string(),
                organization_id: "oracle-org".to_string(),
                organization_name: "Oracle Org".to_string(),
                user_type: "personal_standard".to_string(),
                security_oauth_token: "synthetic-access".to_string(),
                refresh_token: "synthetic-refresh".to_string(),
            },
            QoderMachineIdentity {
                machine_id: machine_id.to_string(),
                machine_token: "synthetic-machine".to_string(),
                machine_type: "5".to_string(),
            },
            b"0123456789abcdef",
        )
        .unwrap()
    }

    fn origin(value: &str) -> String {
        let parsed = url::Url::parse(value).unwrap();
        parsed.origin().ascii_serialization()
    }

    #[test]
    fn frozen_qoder_cli_oracle_matches_native_payload_headers_and_catalog() {
        let fixture = qoder_oracle_fixture();
        assert_eq!(fixture["schemaVersion"], 2);
        assert_eq!(fixture["providerType"], "qoder_cosy");
        assert_eq!(fixture["scope"], "single_bound_account_only");
        assert_eq!(fixture["liveState"], "live_pending");

        let case = &fixture["canonicalCase"];
        let request = &case["request"];
        let model_config = &case["modelConfig"];
        let model_key = case["modelKey"].as_str().unwrap();
        let session_id = case["sessionId"].as_str().unwrap();
        let user_type = case["userType"].as_str().unwrap();
        let now_ms = case["nowMs"].as_i64().unwrap();
        let projection = case["serverProjection"].as_object().unwrap();

        for site_name in case["siteCases"].as_array().unwrap() {
            let site = fixture_site(site_name.as_str().unwrap());
            let prepared = build_qoder_payload(
                request,
                model_config,
                site,
                model_key,
                session_id,
                user_type,
                now_ms,
            )
            .unwrap();
            for (pointer, expected) in projection {
                if expected.as_str() == Some("<absent>") {
                    assert!(
                        prepared.body.pointer(pointer).is_none(),
                        "{site:?} unexpectedly emitted {pointer}"
                    );
                } else {
                    assert_eq!(
                        prepared.body.pointer(pointer),
                        Some(expected),
                        "{site:?} projection drift at {pointer}"
                    );
                }
            }
            assert_eq!(prepared.body["business"]["begin_at"], now_ms);
            assert_eq!(prepared.body["chat_record_id"], prepared.body["request_id"]);
            assert_eq!(prepared.body["session_id"], session_id);
            for (pointer, kind) in case["randomFieldSchema"].as_object().unwrap() {
                match kind.as_str().unwrap() {
                    "uuid_v4" => assert_uuid_v4(
                        prepared.body.pointer(pointer).unwrap().as_str().unwrap(),
                        pointer,
                    ),
                    "same_as_request_id" => assert_eq!(
                        prepared.body.pointer(pointer),
                        prepared.body.pointer("/request_id"),
                        "{pointer} must remain tied to request_id"
                    ),
                    other => panic!("unknown Qoder oracle random field kind {other:?}"),
                }
            }
            let mut normalized = prepared.body.clone();
            for (pointer, placeholder) in [
                ("/request_id", "<request_id_uuid_v4>"),
                ("/request_set_id", "<request_set_id_uuid_v4>"),
                ("/chat_record_id", "<request_id_uuid_v4>"),
                ("/business/id", "<business_id_uuid_v4>"),
            ] {
                *normalized
                    .pointer_mut(pointer)
                    .unwrap_or_else(|| panic!("{site:?} is missing normalized field {pointer}")) =
                    Value::String(placeholder.to_string());
            }
            assert_eq!(
                normalized, case["normalizedServerBody"],
                "{site:?} full normalized Qoder payload drifted"
            );
        }

        for vector in fixture["encodingVectors"].as_array().unwrap() {
            let plain = vector["plainUtf8"].as_str().unwrap();
            let encoded = vector["encoded"].as_str().unwrap();
            assert_eq!(qoder_encode(plain.as_bytes()), encoded);
            assert_eq!(qoder_decode(encoded).unwrap(), plain.as_bytes());
        }
        let signature = &fixture["signatureVector"];
        assert_eq!(
            sign_qoder_request(
                signature["payloadBase64"].as_str().unwrap(),
                signature["cosyKey"].as_str().unwrap(),
                signature["unixSeconds"].as_str().unwrap(),
                signature["encodedBody"].as_str().unwrap(),
                signature["signaturePath"].as_str().unwrap(),
            ),
            signature["signatureMd5"].as_str().unwrap()
        );

        for rail in fixture["rails"].as_array().unwrap() {
            let site = fixture_site(rail["site"].as_str().unwrap());
            let profile = site.profile();
            let origins = rail["origins"].as_object().unwrap();
            assert_eq!(origins["device"], origin(profile.device_authorization_url));
            assert_eq!(origins["openapi"], origin(profile.openapi_base_url));
            assert_eq!(origins["generation"], origin(profile.gateway_base_url));
            assert_eq!(
                origins["jobGeneration"],
                origin(profile.job_gateway_base_url)
            );
            match profile.center_base_url {
                Some(center) => assert_eq!(origins["center"], origin(center)),
                None => assert!(origins.get("center").is_none()),
            }
            let login = &rail["login"];
            if rail["credentialRail"] == "pat_job_token" {
                assert_eq!(
                    login["patExchangePath"],
                    crate::domain::qoder::QODER_PAT_EXCHANGE_PATH
                );
                assert_eq!(login["persistentJobToken"], false);
            }
            assert_eq!(rail["wire"]["actualPath"], QODER_GENERATION_PATH);
            assert_eq!(
                rail["wire"]["signaturePath"],
                QODER_GENERATION_SIGNATURE_PATH
            );
            assert_eq!(rail["catalog"]["actualPath"], QODER_MODEL_LIST_PATH);
            assert_eq!(
                rail["catalog"]["signaturePath"],
                QODER_MODEL_LIST_SIGNATURE_PATH
            );
            assert_eq!(rail["quota"]["actualPath"], QODER_QUOTA_PATH);
            assert_eq!(rail["quota"]["signaturePath"], QODER_QUOTA_SIGNATURE_PATH);
            assert_eq!(rail["wire"]["clientVersion"], profile.client_version);
            assert_eq!(rail["wire"]["clientType"], profile.client_type);
            assert_eq!(rail["wire"]["dataPolicy"], profile.data_policy);

            let encoded = qoder_encode(br#"{"messages":[]}"#);
            let signing_time = chrono::Utc::now().timestamp();
            let headers = session_for_site(site)
                .signed_headers(
                    encoded.as_bytes(),
                    QODER_GENERATION_SIGNATURE_PATH,
                    signing_time,
                    "018f47ec-51d8-4c2a-9c2b-4f859709c9e7",
                    "x86_64_linux",
                    "127.0.0.1",
                )
                .unwrap()
                .into_iter()
                .collect::<BTreeMap<_, _>>();
            let required_headers = rail["wire"]["requiredHeaders"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| name.as_str().unwrap().to_string())
                .collect::<std::collections::BTreeSet<_>>();
            let actual_headers = headers
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(
                actual_headers, required_headers,
                "{} full signed-header set drifted",
                rail["id"]
            );
            for name in rail["wire"]["forbiddenHeaders"].as_array().unwrap() {
                assert!(
                    !headers.contains_key(name.as_str().unwrap()),
                    "{} emitted forbidden header {}",
                    rail["id"],
                    name
                );
            }
            let value = |name: &str| headers.get(name).map(String::as_str).unwrap();
            assert_eq!(value("accept"), "text/event-stream");
            assert_eq!(value("accept-encoding"), "identity");
            assert!(value("authorization").starts_with("Bearer COSY."));
            assert_eq!(value("cache-control"), "no-cache");
            assert_eq!(value("content-type"), "application/json");
            assert_eq!(value("cosy-bodyhash"), "facac0076db526320e15300687844aa2");
            assert_eq!(value("cosy-bodylength"), "20");
            assert_eq!(value("cosy-clienttype"), profile.client_type);
            assert_eq!(value("cosy-data-policy"), profile.data_policy);
            assert_eq!(value("cosy-date"), signing_time.to_string());
            assert!(!value("cosy-key").is_empty());
            assert_eq!(value("cosy-machineos"), "x86_64_linux");
            assert_eq!(value("cosy-organization-id"), "oracle-org");
            assert_eq!(value("cosy-sigpath"), QODER_GENERATION_SIGNATURE_PATH);
            assert_eq!(value("cosy-user"), "oracle-uid");
            assert_eq!(value("cosy-version"), profile.client_version);
            assert_eq!(value("login-version"), "v2");
            assert_eq!(
                value("x-request-id"),
                "018f47ec-51d8-4c2a-9c2b-4f859709c9e7"
            );
            match site {
                QoderSite::Global => {
                    assert_eq!(
                        value("cosy-machineid"),
                        "0123456789abcdef0123456789abcdef0123"
                    );
                    assert_eq!(
                        value("cosy-clientip"),
                        "0123456789abcdef0123456789abcdef0123"
                    );
                    assert_eq!(value("cosy-machinetoken"), "synthetic-machine");
                    assert_eq!(value("cosy-machinetype"), "5");
                    assert_eq!(value("cosy-organization-tags"), "Normal");
                    assert_eq!(value("cosy-scene"), "assistant");
                    assert_eq!(value("cosy-business-product"), "cli");
                    assert_eq!(value("cosy-business-type"), "agent");
                }
                QoderSite::Cn => {
                    assert_eq!(
                        value("cosy-machineid"),
                        "018f47ec-51d8-4c2a-9c2b-4f859709c9e7"
                    );
                    assert_eq!(value("cosy-clientip"), "127.0.0.1");
                    assert_eq!(value("cosy-machinecode"), "");
                    assert_eq!(value("cosy-machinetoken"), "");
                    assert_eq!(value("cosy-machinetype"), "");
                    assert_eq!(value("cosy-organization-tags"), "");
                }
            }
        }

        let catalog_case = &fixture["catalogCase"];
        let fetched = parse_qoder_model_catalog(
            &catalog_case["input"],
            fixture_site(catalog_case["site"].as_str().unwrap()),
        )
        .unwrap();
        assert_eq!(
            fetched.enabled_models,
            catalog_case["enabledModelKeys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        );
        assert!(fetched.raw_configs.contains_key("hidden"));
        let public = QoderModelCatalog {
            data: Arc::new(QoderResidentCatalog {
                value: fetched,
                _memory: None,
                epoch: None,
            }),
            fetched_at_ms: 1,
            expires_at_ms: 2,
        }
        .public_models(QoderSite::Global)
        .into_iter()
        .map(|model| model.id)
        .collect::<Vec<_>>();
        assert_eq!(
            public,
            catalog_case["publicModelIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            parse_qoder_model_catalog(&json!({"chat": []}), QoderSite::Global)
                .unwrap()
                .enabled_models
                .is_empty()
        );
    }
}
