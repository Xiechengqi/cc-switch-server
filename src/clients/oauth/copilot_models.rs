use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::infra::resident_memory::{ResidentMemoryBudget, ResidentMemoryReservation};
use reqwest::StatusCode;
use serde_json::Value;
use tokio::sync::RwLock;

mod resident;

use super::copilot_device::{
    COPILOT_API_VERSION, COPILOT_EDITOR_VERSION, COPILOT_PLUGIN_VERSION, COPILOT_USER_AGENT,
};

pub const MODEL_CACHE_TTL_MS: i64 = 5 * 60 * 1000;
pub const STALE_MODEL_CACHE_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_MODEL_CACHE_ENTRIES: usize = 32;
const MAX_MODEL_RESPONSE_BODY_BYTES: usize = 2 * 1024 * 1024;

// Compatibility evidence only. Live account discovery remains authoritative.
pub const PUBLIC_STATIC_MODEL_IDS: &[&str] = &[
    "claude-fable-5",
    "claude-haiku-4.5",
    "claude-opus-4.5",
    "claude-opus-4.7",
    "claude-opus-4.8",
    "claude-opus-4.8-fast",
    "claude-opus-5",
    "claude-sonnet-4.5",
    "claude-sonnet-4.6",
    "claude-sonnet-5",
    "gemini-3.1-pro-preview",
    "gemini-3.5-flash",
    "gpt-4-0125-preview",
    "gpt-4o-2024-11-20",
    "gpt-4o-mini",
    "gpt-5-mini",
    "gpt-5.3-codex",
    "gpt-5.4",
    "gpt-5.4-mini",
    "gpt-5.5",
    "gpt-5.6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "kimi-k2.7-code",
    "mai-code-1-flash",
    "oswe-vscode-prime",
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CopilotModelCatalogKey {
    pub account_id: String,
    pub auth_identity_generation: u64,
    pub account_token_refresh_generation: u64,
    pub copilot_token_generation: u64,
    pub github_domain: String,
    pub api_origin: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopilotModelDescriptor {
    pub model_id: String,
    pub display_name: Option<String>,
    pub vendor: Option<String>,
    pub model_picker_enabled: Option<bool>,
    pub policy_state: Option<String>,
    pub preview: Option<bool>,
    pub model_type: Option<String>,
    pub supported_endpoints: Vec<String>,
    pub restricted_to: Vec<String>,
    pub max_context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub max_non_streaming_output_tokens: Option<u64>,
    pub supports_tools: Option<bool>,
    pub supports_vision: Option<bool>,
    pub supports_reasoning: Option<bool>,
    pub reasoning_efforts: Option<Vec<String>>,
}

impl CopilotModelDescriptor {
    pub fn allows_tier(&self, tier: Option<&str>) -> bool {
        self.restricted_to.is_empty()
            || tier.is_none_or(|tier| self.restricted_to.iter().any(|allowed| allowed == tier))
    }
}

#[derive(Debug)]
pub struct CopilotModelCatalogData {
    pub models: Vec<String>,
    pub descriptors: Vec<CopilotModelDescriptor>,
    pub api_origin: Option<String>,
    pub github_domain: Option<String>,
    _memory: Option<ResidentMemoryReservation>,
    _payload_memory: Option<ResidentMemoryReservation>,
}

impl PartialEq for CopilotModelCatalogData {
    fn eq(&self, other: &Self) -> bool {
        self.models == other.models
            && self.descriptors == other.descriptors
            && self.api_origin == other.api_origin
            && self.github_domain == other.github_domain
    }
}
impl Eq for CopilotModelCatalogData {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopilotModelCatalog {
    pub account_tier: Option<&'static str>,
    data: Arc<CopilotModelCatalogData>,
    pub source: &'static str,
    pub stale: bool,
    pub fetched_at_ms: Option<i64>,
}

impl std::ops::Deref for CopilotModelCatalog {
    type Target = CopilotModelCatalogData;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

#[derive(Debug)]
pub struct CopilotModelCatalogCache {
    catalogs: RwLock<BTreeMap<CopilotModelCatalogKey, CopilotModelCatalog>>,
    flights: crate::infra::resident_flights::ResidentFlights<CopilotModelCatalogKey>,
    parent: ResidentMemoryBudget,
}

#[derive(Debug, Clone)]
pub struct CopilotModelFetchError {
    pub capacity_rejected: bool,
    pub status: Option<StatusCode>,
    pub message: String,
}

impl std::fmt::Display for CopilotModelFetchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CopilotModelFetchError {}

impl CopilotModelFetchError {
    fn capacity() -> Self {
        crate::metrics::record_resident_retention_refused("copilot_catalog_fetch");
        Self {
            capacity_rejected: true,
            status: Some(StatusCode::SERVICE_UNAVAILABLE),
            message: "Copilot model discovery capacity is exhausted".into(),
        }
    }
    pub fn is_transient(&self) -> bool {
        !self.capacity_rejected
            && self.status.is_none_or(|status| {
                status == StatusCode::REQUEST_TIMEOUT
                    || status == StatusCode::TOO_MANY_REQUESTS
                    || status.is_server_error()
            })
    }
}

#[derive(Debug)]
pub struct FetchedCopilotModels {
    descriptors: Vec<CopilotModelDescriptor>,
    _memory: Option<ResidentMemoryReservation>,
}

impl std::ops::Deref for FetchedCopilotModels {
    type Target = [CopilotModelDescriptor];
    fn deref(&self) -> &Self::Target {
        &self.descriptors
    }
}

pub async fn fetch_copilot_models(
    http: &reqwest::Client,
    url: &str,
    copilot_token: &str,
    timeout: Duration,
) -> Result<FetchedCopilotModels, CopilotModelFetchError> {
    fetch_copilot_models_with_parent(
        http,
        url,
        copilot_token,
        timeout,
        crate::infra::resident_memory::process_resident_memory(),
    )
    .await
}

async fn fetch_copilot_models_with_parent(
    http: &reqwest::Client,
    url: &str,
    copilot_token: &str,
    timeout: Duration,
    parent: ResidentMemoryBudget,
) -> Result<FetchedCopilotModels, CopilotModelFetchError> {
    let memory = crate::infra::resident_flights::CatalogFetchMemory::new(
        parent,
        MAX_MODEL_RESPONSE_BODY_BYTES,
    )
    .ok_or_else(CopilotModelFetchError::capacity)?;
    let mut response = http
        .get(url)
        .bearer_auth(copilot_token)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("copilot-integration-id", "vscode-chat")
        .header("editor-version", COPILOT_EDITOR_VERSION)
        .header("editor-plugin-version", COPILOT_PLUGIN_VERSION)
        .header("user-agent", COPILOT_USER_AGENT)
        .header("openai-intent", "conversation-panel")
        .header("x-github-api-version", COPILOT_API_VERSION)
        .header("x-vscode-user-agent-library-version", "electron-fetch")
        .header("x-initiator", "user")
        .timeout(timeout)
        .send()
        .await
        .map_err(|error| CopilotModelFetchError {
            capacity_rejected: false,
            status: None,
            message: format!("Copilot model request failed: {error}"),
        })?;
    let status = response.status();
    let body = crate::infra::http::read_response_body_limited(
        &mut response,
        MAX_MODEL_RESPONSE_BODY_BYTES,
    )
    .await
    .map_err(|error| CopilotModelFetchError {
        capacity_rejected: false,
        status: Some(status),
        message: format!("Copilot model response could not be read: {error}"),
    })?;
    if !status.is_success() {
        return Err(CopilotModelFetchError {
            capacity_rejected: false,
            status: Some(status),
            message: format!("Copilot model request returned HTTP {status}"),
        });
    }
    let _parsing = memory
        .parsing(body.len())
        .ok_or_else(CopilotModelFetchError::capacity)?;
    let payload =
        serde_json::from_slice::<Value>(&body).map_err(|error| CopilotModelFetchError {
            capacity_rejected: false,
            status: Some(status),
            message: format!("Copilot model response is not valid JSON: {error}"),
        })?;
    if !payload.get("data").is_some_and(Value::is_array)
        && !payload.get("models").is_some_and(Value::is_array)
    {
        return Err(CopilotModelFetchError {
            capacity_rejected: false,
            status: Some(status),
            message: "Copilot model response does not contain a data/models array".to_string(),
        });
    }
    let descriptors = parse_copilot_models(&payload);
    let retained = memory
        .payload(
            resident::descriptors_bytes(&descriptors)
                .saturating_add(std::mem::size_of::<FetchedCopilotModels>()),
        )
        .ok_or_else(CopilotModelFetchError::capacity)?;
    Ok(FetchedCopilotModels {
        descriptors,
        _memory: Some(retained),
    })
}

pub fn parse_copilot_models(payload: &Value) -> Vec<CopilotModelDescriptor> {
    let items = payload
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| payload.get("models").and_then(Value::as_array));
    // Duplicate rows are not independent permissions. A denied or conflicting
    // row must never be hidden by sorting/filtering an enabled row first.
    let mut models: BTreeMap<String, Option<CopilotModelDescriptor>> = BTreeMap::new();
    for item in items.into_iter().flatten() {
        let Some(id) = model_identifier(item) else {
            continue;
        };
        let descriptor = parse_copilot_model_descriptor(item);
        models
            .entry(id)
            .and_modify(|previous| {
                if let (Some(current), Some(candidate)) = (previous.as_ref(), descriptor.as_ref()) {
                    if copilot_legacy_descriptor(candidate) {
                        return;
                    }
                    if copilot_legacy_descriptor(current) {
                        *previous = descriptor.clone();
                        return;
                    }
                }
                if previous.as_ref() != descriptor.as_ref() {
                    *previous = None;
                }
            })
            .or_insert(descriptor);
    }
    models.into_values().flatten().collect()
}

// A metadata-free duplicate adds no endpoint/policy permission. Preserve an
// explicit descriptor over it, but never hide a denied or conflicting row.
fn copilot_legacy_descriptor(descriptor: &CopilotModelDescriptor) -> bool {
    descriptor.restricted_to.is_empty()
        && descriptor.supported_endpoints.is_empty()
        && descriptor.policy_state.is_none()
        && descriptor.model_picker_enabled.is_none()
        && descriptor.model_type.is_none()
        && descriptor.supports_tools.is_none()
        && descriptor.supports_vision.is_none()
        && descriptor.supports_reasoning.is_none()
        && descriptor.reasoning_efforts.is_none()
        && descriptor.max_context_window_tokens.is_none()
        && descriptor.max_output_tokens.is_none()
        && descriptor.max_non_streaming_output_tokens.is_none()
}

fn parse_copilot_model_descriptor(item: &Value) -> Option<CopilotModelDescriptor> {
    let model_id = model_identifier(item)?;
    let capabilities = item.get("capabilities").filter(|value| value.is_object());
    let model_picker_enabled = item.get("model_picker_enabled").and_then(Value::as_bool);
    if model_picker_enabled == Some(false) {
        return None;
    }
    let policy_state = item
        .pointer("/policy/state")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|state| !state.is_empty())
        .map(str::to_string);
    if policy_state.as_deref().is_some_and(|state| {
        !state.eq_ignore_ascii_case("enabled") && !state.eq_ignore_ascii_case("preview")
    }) {
        return None;
    }
    let model_type = capabilities
        .and_then(|value| value.get("type"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if model_type
        .as_deref()
        .is_some_and(|value| !value.eq_ignore_ascii_case("chat"))
    {
        return None;
    }
    let restricted_to = match item.pointer("/billing/restricted_to") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(tiers)) => {
            let mut result = Vec::with_capacity(tiers.len());
            for tier in tiers {
                let tier = tier.as_str()?.trim();
                if tier.is_empty() {
                    return None;
                }
                result.push(tier.to_ascii_lowercase());
            }
            result.sort_unstable();
            result.dedup();
            result
        }
        _ => return None,
    };
    let endpoint_metadata = item
        .get("supported_endpoints")
        .or_else(|| capabilities.and_then(|value| value.get("supported_endpoints")));
    let supported_endpoints = string_array(endpoint_metadata);
    if let Some(metadata) = endpoint_metadata {
        // Only an omitted field is the reviewed legacy Chat contract. An
        // explicit empty/invalid declaration cannot grant a protocol instead.
        if !metadata.is_array()
            || supported_endpoints.is_empty()
            || crate::domain::accounts::copilot::CopilotEndpoint::select(
                &supported_endpoints,
                crate::domain::accounts::copilot::CopilotEndpoint::Chat,
            )
            .is_err()
        {
            return None;
        }
    }
    if model_type.is_none() && supported_endpoints.is_empty() {
        let normalized = model_id.to_ascii_lowercase();
        if normalized.contains("embedding") || normalized == "gpt-41-copilot" {
            return None;
        }
    }
    let preview = item
        .get("preview")
        .or_else(|| item.get("is_preview"))
        .and_then(Value::as_bool)
        .or_else(|| {
            policy_state
                .as_deref()
                .map(|state| state.eq_ignore_ascii_case("preview"))
        });
    let reasoning_efforts = item
        .pointer("/capabilities/supports/reasoning_effort")
        .and_then(Value::as_array)
        .map(|levels| {
            let mut levels = levels
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|level| !level.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            levels.sort_unstable();
            levels.dedup();
            levels
        });
    Some(CopilotModelDescriptor {
        display_name: first_non_empty_string(item, &["name", "display_name", "label"])
            .filter(|name| name != &model_id),
        vendor: first_non_empty_string(item, &["vendor", "owned_by", "provider"]),
        model_picker_enabled,
        policy_state,
        preview,
        model_type,
        supported_endpoints,
        restricted_to,
        max_context_window_tokens: first_u64(
            item,
            &[
                "/capabilities/limits/max_context_window_tokens",
                "/capabilities/limits/max_context_tokens",
            ],
        ),
        max_output_tokens: first_u64(
            item,
            &[
                "/capabilities/limits/max_output_tokens",
                "/capabilities/limits/max_completion_tokens",
            ],
        ),
        max_non_streaming_output_tokens: item
            .pointer("/capabilities/limits/max_non_streaming_output_tokens")
            .and_then(Value::as_u64)
            .filter(|limit| *limit > 0),
        supports_tools: first_bool(
            item,
            &[
                "/capabilities/supports/tool_calls",
                "/capabilities/supports/tools",
                "/capabilities/supports_tools",
            ],
        ),
        supports_vision: first_bool(
            item,
            &[
                "/capabilities/supports/vision",
                "/capabilities/supports/image_input",
                "/capabilities/supports_vision",
            ],
        ),
        supports_reasoning: first_bool(
            item,
            &[
                "/capabilities/supports/reasoning_effort",
                "/capabilities/supports/reasoning",
                "/capabilities/supports/thinking",
                "/capabilities/supports_reasoning",
            ],
        )
        .or_else(|| reasoning_efforts.as_ref().map(|levels| !levels.is_empty())),
        reasoning_efforts,
        model_id,
    })
}

fn model_identifier(value: &Value) -> Option<String> {
    for name in ["id", "model", "name"] {
        if let Some(raw) = value.get(name) {
            return raw
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
        }
    }
    None
}

fn first_non_empty_string(value: &Value, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        value
            .get(*name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    let mut values = value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

fn first_u64(value: &Value, pointers: &[&str]) -> Option<u64> {
    pointers.iter().find_map(|pointer| {
        value.pointer(pointer).and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_i64().and_then(|value| u64::try_from(value).ok()))
        })
    })
}

fn first_bool(value: &Value, pointers: &[&str]) -> Option<bool> {
    pointers
        .iter()
        .find_map(|pointer| value.pointer(pointer).and_then(Value::as_bool))
}

pub fn public_static_catalog() -> CopilotModelCatalog {
    let descriptors = PUBLIC_STATIC_MODEL_IDS
        .iter()
        .map(|model| CopilotModelDescriptor {
            model_id: (*model).to_string(),
            display_name: None,
            vendor: Some("github".to_string()),
            model_picker_enabled: None,
            policy_state: None,
            preview: None,
            model_type: Some("chat".to_string()),
            supported_endpoints: Vec::new(),
            restricted_to: Vec::new(),
            max_context_window_tokens: None,
            max_output_tokens: None,
            max_non_streaming_output_tokens: None,
            supports_tools: None,
            supports_vision: None,
            supports_reasoning: None,
            reasoning_efforts: None,
        })
        .collect::<Vec<_>>();
    CopilotModelCatalog {
        account_tier: None,
        data: Arc::new(CopilotModelCatalogData {
            models: descriptors
                .iter()
                .map(|descriptor| descriptor.model_id.clone())
                .collect(),
            descriptors,
            api_origin: None,
            github_domain: Some("github.com".to_string()),
            _memory: None,
            _payload_memory: None,
        }),
        source: "copilot_public_static_compatibility",
        stale: true,
        fetched_at_ms: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn copilot_billing_restrictions_survive_legacy_duplicates_and_reject_conflicts() {
        let row = json!({"id":"model","billing":{"restricted_to":["business","pro_plus"]}});
        let legacy = json!({"id":"model"});
        for rows in [json!([row, legacy]), json!([legacy, row])] {
            let models = parse_copilot_models(&json!({"data":rows}));
            assert_eq!(models.len(), 1);
            for (tier, allowed) in [
                (None, true),
                (Some("pro"), false),
                (Some("edu"), false),
                (Some("pro_plus"), true),
                (Some("business"), true),
            ] {
                assert_eq!(models[0].allows_tier(tier), allowed);
            }
        }
        for other in [json!(["pro"]), json!("business"), json!([false])] {
            assert!(parse_copilot_models(
                &json!({"data":[row,{"id":"model","billing":{"restricted_to":other}}]})
            )
            .is_empty());
        }
    }

    #[test]
    fn parser_accepts_public_and_enterprise_shapes_and_deduplicates() {
        let public = parse_copilot_models(&json!({
            "data": [
                {"id": "claude-sonnet-5"},
                {"id": " claude-sonnet-5 "},
                {"model": "gpt-enterprise"},
                {"id": ""},
                {"name": "ignored-when-id-is-empty", "id": ""}
            ]
        }));
        assert_eq!(
            public
                .iter()
                .map(|descriptor| descriptor.model_id.as_str())
                .collect::<Vec<_>>(),
            ["claude-sonnet-5", "gpt-enterprise"]
        );
        let enterprise = parse_copilot_models(&json!({"models": [{"name": "ghe-model"}]}));
        assert_eq!(enterprise[0].model_id, "ghe-model");
    }

    #[test]
    fn parser_is_capability_and_policy_driven_and_preserves_safe_metadata() {
        let models = parse_copilot_models(&json!({
            "data": [
                {
                    "id": "gpt-entitled",
                    "name": "GPT Entitled",
                    "vendor": "openai",
                    "model_picker_enabled": true,
                    "preview": true,
                    "policy": {"state": "enabled"},
                    "supported_endpoints": ["/responses", "/chat/completions", "/responses"],
                    "capabilities": {
                        "type": "chat",
                        "limits": {
                            "max_context_window_tokens": 128000,
                            "max_output_tokens": 16384,
                            "max_non_streaming_output_tokens": 2048
                        },
                        "supports": {"tool_calls": true, "vision": false, "reasoning": true}
                    }
                },
                {"id": "disabled-picker", "model_picker_enabled": false, "capabilities": {"type": "chat"}},
                {"id": "disabled-policy", "policy": {"state": "disabled"}, "capabilities": {"type": "chat"}},
                {"id": "embedding", "capabilities": {"type": "embeddings"}},
                {"id": "completion-only", "supported_endpoints": ["/completions"]}
            ]
        }));
        assert_eq!(models.len(), 1);
        let model = &models[0];
        assert_eq!(model.model_id, "gpt-entitled");
        assert_eq!(model.display_name.as_deref(), Some("GPT Entitled"));
        assert_eq!(model.vendor.as_deref(), Some("openai"));
        assert_eq!(model.policy_state.as_deref(), Some("enabled"));
        assert_eq!(model.preview, Some(true));
        assert_eq!(
            model.supported_endpoints,
            ["/chat/completions", "/responses"]
        );
        assert_eq!(model.max_context_window_tokens, Some(128_000));
        assert_eq!(model.max_output_tokens, Some(16_384));
        assert_eq!(model.supports_tools, Some(true));
        assert_eq!(model.supports_vision, Some(false));
        assert_eq!(model.max_non_streaming_output_tokens, Some(2048));
        assert_eq!(model.supports_reasoning, Some(true));
    }

    #[test]
    fn copilot_catalog_explicit_empty_or_malformed_endpoints_never_enable_legacy_chat() {
        for endpoints in [
            json!([]),
            Value::Null,
            json!("/responses"),
            json!([""]),
            json!([false]),
            json!(["/unreviewed"]),
        ] {
            let rows = vec![
                json!({"id":"legacy"}),
                json!({"id":"explicit","supported_endpoints":endpoints}),
                json!({"id":"nested","capabilities":{"supported_endpoints":endpoints}}),
                json!({"id":"duplicate","supported_endpoints":["/responses"]}),
                json!({"id":"duplicate","supported_endpoints":endpoints}),
            ];
            for items in [rows.clone(), rows.into_iter().rev().collect()] {
                let parsed = parse_copilot_models(&json!({"data":items}));
                assert_eq!(
                    parsed
                        .iter()
                        .map(|row| row.model_id.as_str())
                        .collect::<Vec<_>>(),
                    ["legacy"],
                    "an explicit unsupported endpoint declaration became legacy Chat: {endpoints}"
                );
            }
        }
    }

    #[test]
    fn copilot_catalog_does_not_union_conflicting_or_denied_duplicate_permissions() {
        for reversed in [false, true] {
            let mut items = vec![
                json!({"id":"denied","supported_endpoints":["/responses"]}),
                json!({"id":"denied","policy":{"state":"disabled"},"supported_endpoints":["/responses"]}),
                json!({"id":"conflict","supported_endpoints":["/responses"]}),
                json!({"id":"conflict","supported_endpoints":["/v1/messages"]}),
                json!({"id":"unsafe","supported_endpoints":["https://untrusted.example/responses"]}),
                json!({"id":"valid","supported_endpoints":["/responses"]}),
            ];
            if reversed {
                items.reverse();
            }
            let parsed = parse_copilot_models(&json!({"data":items}));
            assert_eq!(
                parsed
                    .iter()
                    .map(|d| d.model_id.as_str())
                    .collect::<Vec<_>>(),
                ["valid"]
            );
        }
    }

    #[tokio::test]
    async fn model_request_uses_short_lived_bearer_and_official_identity_headers() {
        use axum::http::HeaderMap;
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/models",
            get(|headers: HeaderMap| async move {
                assert_eq!(
                    headers
                        .get("authorization")
                        .and_then(|value| value.to_str().ok()),
                    Some("Bearer short-lived-copilot-token")
                );
                assert_eq!(
                    headers
                        .get("editor-version")
                        .and_then(|value| value.to_str().ok()),
                    Some(COPILOT_EDITOR_VERSION)
                );
                assert_eq!(
                    headers
                        .get("editor-plugin-version")
                        .and_then(|value| value.to_str().ok()),
                    Some(COPILOT_PLUGIN_VERSION)
                );
                assert_eq!(
                    headers
                        .get("copilot-integration-id")
                        .and_then(|value| value.to_str().ok()),
                    Some("vscode-chat")
                );
                axum::Json(json!({
                    "data": [
                        {"id": "model-b"},
                        {"id": "model-a"},
                        {"id": "model-b"}
                    ]
                }))
            }),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let models = fetch_copilot_models(
            &reqwest::Client::new(),
            &format!("http://{address}/models"),
            "short-lived-copilot-token",
            Duration::from_secs(2),
        )
        .await
        .unwrap();
        assert_eq!(
            models
                .iter()
                .map(|descriptor| descriptor.model_id.as_str())
                .collect::<Vec<_>>(),
            ["model-a", "model-b"]
        );
        server.abort();
    }

    #[tokio::test]
    async fn successful_empty_catalog_is_authoritative_and_bad_shape_is_rejected() {
        use axum::routing::get;
        use axum::Router;

        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new()
            .route("/empty", get(|| async { axum::Json(json!({"data": []})) }))
            .route("/bad", get(|| async { axum::Json(json!({"items": []})) }));
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::new();
        let empty = fetch_copilot_models(
            &http,
            &format!("http://{address}/empty"),
            "token",
            Duration::from_secs(2),
        )
        .await
        .unwrap();
        assert!(empty.is_empty());
        let bad = fetch_copilot_models(
            &http,
            &format!("http://{address}/bad"),
            "token",
            Duration::from_secs(2),
        )
        .await
        .unwrap_err();
        assert!(!bad.is_transient());
        server.abort();
    }

    #[test]
    fn only_network_timeout_rate_limit_and_server_errors_are_transient() {
        for status in [
            None,
            Some(StatusCode::REQUEST_TIMEOUT),
            Some(StatusCode::TOO_MANY_REQUESTS),
            Some(StatusCode::BAD_GATEWAY),
        ] {
            assert!(CopilotModelFetchError {
                capacity_rejected: false,
                status,
                message: "transient".to_string()
            }
            .is_transient());
        }
        for status in [
            StatusCode::UNAUTHORIZED,
            StatusCode::FORBIDDEN,
            StatusCode::BAD_REQUEST,
            StatusCode::OK,
        ] {
            assert!(!CopilotModelFetchError {
                capacity_rejected: false,
                status: Some(status),
                message: "terminal".to_string()
            }
            .is_transient());
        }
    }

    #[tokio::test]
    async fn cache_is_scoped_by_every_credential_and_origin_dimension() {
        let cache = CopilotModelCatalogCache::default();
        let key = CopilotModelCatalogKey {
            account_id: "account-a".to_string(),
            auth_identity_generation: 1,
            account_token_refresh_generation: 1,
            copilot_token_generation: 2,
            github_domain: "github.com".to_string(),
            api_origin: "https://api.githubcopilot.com".to_string(),
        };
        cache
            .insert(
                key.clone(),
                parse_copilot_models(&json!({"data": [{"id": "model-a"}]})),
                1_000,
            )
            .await
            .unwrap();
        assert_eq!(cache.fresh(&key, 1_001).await.unwrap().models, ["model-a"]);

        for changed in [
            CopilotModelCatalogKey {
                account_id: "account-b".to_string(),
                ..key.clone()
            },
            CopilotModelCatalogKey {
                auth_identity_generation: 2,
                ..key.clone()
            },
            CopilotModelCatalogKey {
                account_token_refresh_generation: 2,
                ..key.clone()
            },
            CopilotModelCatalogKey {
                copilot_token_generation: 3,
                ..key.clone()
            },
            CopilotModelCatalogKey {
                github_domain: "ghe.example.com".to_string(),
                ..key.clone()
            },
            CopilotModelCatalogKey {
                api_origin: "https://api.business.githubcopilot.com".to_string(),
                ..key.clone()
            },
        ] {
            assert!(cache.fresh(&changed, 1_001).await.is_none());
            assert!(cache.stale(&changed, 1_001).await.is_none());
        }
    }
}

#[cfg(test)]
mod r5_resident_regression_tests {
    use super::*;
    include!("copilot_models/r5_resident_tests.rs");
}
