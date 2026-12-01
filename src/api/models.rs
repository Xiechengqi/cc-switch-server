use super::types::{GeminiModel, GeminiModelsResponse, OpenAiModel};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::domain::providers::model::{AppKind, ProviderType};
use crate::domain::providers::registry::profile_by_id;
use crate::domain::providers::store::StoredProvider;
use crate::proxy::ProxyError;
use crate::state::ServerState;

pub(in crate::api) async fn gemini_models_response(
    state: &ServerState,
    headers: &HeaderMap,
    path: &str,
) -> Result<Option<Response>, ProxyError> {
    let path = path.trim_matches('/');
    if path != "models" && !path.starts_with("models/") {
        return Ok(None);
    }
    let (provider_id, _share_guard) =
        super::validate_router_share_surface(state, headers, AppKind::Gemini).await?;
    let binding = state
        .providers
        .read()
        .await
        .providers
        .iter()
        .find(|p| p.app == AppKind::Gemini && p.provider.id == provider_id)
        .and_then(StoredProvider::gemini_ingress)
        .ok_or_else(|| ProxyError::bad_request("This Provider does not support the Gemini API"))?;
    let openai_models =
        super::proxy_models_for_selection(state, Some(AppKind::Gemini), Some(&provider_id))
            .await
            .map_err(|error| ProxyError {
                status: error.status,
                message: error.message,
            })?
            .0
            .data;
    let models = openai_models
        .into_iter()
        .map(|model| gemini_model_from_openai(model, binding.generation_methods()))
        .collect::<Vec<_>>();
    if path == "models" {
        return Ok(Some(Json(GeminiModelsResponse { models }).into_response()));
    }
    let requested = path.trim_start_matches("models/").trim();
    let requested_name = gemini_model_name(requested);
    let model = models
        .into_iter()
        .find(|model| model.name == requested_name || model.name == requested)
        .ok_or_else(|| ProxyError::not_found("Gemini model not found"))?;
    Ok(Some(Json(model).into_response()))
}

pub(in crate::api) fn gemini_model_from_openai(
    model: OpenAiModel,
    methods: &[&str],
) -> GeminiModel {
    let id = model.id.trim_start_matches("models/").to_string();
    GeminiModel {
        name: gemini_model_name(&id),
        version: "001".to_string(),
        display_name: id.clone(),
        description: format!("tokenswitch provider model {id}"),
        input_token_limit: model.context_window,
        output_token_limit: model.max_output_tokens,
        supported_generation_methods: methods.iter().map(|method| (*method).to_owned()).collect(),
    }
}

pub(in crate::api) fn gemini_model_name(model_id: &str) -> String {
    if model_id.starts_with("models/") {
        model_id.to_string()
    } else {
        format!("models/{model_id}")
    }
}

pub(in crate::api) fn openai_model_list(
    providers: &[StoredProvider],
    app: Option<AppKind>,
    provider_id: Option<&str>,
) -> Vec<OpenAiModel> {
    let mut models = BTreeMap::<String, OpenAiModel>::new();
    for provider in providers.iter().filter(|provider| {
        app.is_none_or(|app| provider.app == app)
            && provider_id.is_none_or(|id| provider.provider.id == id)
    }) {
        let owned_by = model_owner(provider);
        let coding_plan = provider
            .resource
            .profile_id
            .as_ref()
            .and_then(|profile_id| profile_by_id(profile_id.as_str()))
            .and_then(|profile| profile.coding_plan.as_ref());
        let mut provider_models = if let Some(contract) = coding_plan {
            contract
                .models
                .iter()
                .map(|model| model.id.clone())
                .collect()
        } else if provider.provider_type == ProviderType::CursorApiKey {
            // Cursor API-key entitlement is authoritative only after exact-scope
            // public model discovery; configured/static aliases must not
            // survive authentication or capability failures.
            Vec::new()
        } else if provider.app == AppKind::Claude
            && provider.provider_type == ProviderType::ClaudeOAuth
        {
            crate::clients::oauth::claude_models::CLAUDE_MODEL_IDS
                .iter()
                .map(|model| (*model).to_string())
                .collect()
        } else {
            provider_model_ids(provider)
        };
        if provider.app == AppKind::Codex && provider.provider_type == ProviderType::CodexOAuth {
            provider_models.extend(
                crate::proxy::codex_models::BUILTIN_CODEX_MODELS
                    .iter()
                    .map(|capability| capability.id.to_string()),
            );
            provider_models.extend(crate::proxy::codex_models::manifest_model_ids(provider));
        }
        if provider.provider_type == ProviderType::KiroOAuth {
            provider_models.extend(crate::proxy::kiro::supported_models());
        }
        if provider.provider_type == ProviderType::AmazonQOAuth {
            // Amazon Q entitlement is authoritative only after the bound
            // account's ListAvailableModels response has been validated.
            provider_models.clear();
        }
        if provider.provider_type == ProviderType::CursorOAuth {
            provider_models.extend(crate::proxy::cursor::model::cursor_supported_models());
        }
        for model_id in dedupe_non_empty(provider_models) {
            let capability = (provider.app == AppKind::Codex)
                .then(|| {
                    crate::proxy::codex_models::resolved_capability_for_model(provider, &model_id)
                })
                .flatten();
            let claude_capability = (provider.app == AppKind::Claude
                && provider.provider_type == ProviderType::ClaudeOAuth)
                .then(|| crate::domain::claude_models::claude_model_capability(&model_id))
                .flatten();
            let coding_plan_modalities = coding_plan
                .and_then(|contract| contract.models.iter().find(|model| model.id == model_id))
                .map(|model| {
                    model
                        .input_modalities
                        .iter()
                        .map(|modality| match modality {
                            crate::domain::providers::coding_plan::CodingPlanModality::Text => {
                                "text".to_string()
                            }
                            crate::domain::providers::coding_plan::CodingPlanModality::Image => {
                                "image".to_string()
                            }
                        })
                        .collect::<Vec<_>>()
                });
            let key = format!("{model_id}\u{0}{owned_by}");
            models.entry(key).or_insert(OpenAiModel {
                id: model_id,
                object: "model",
                owned_by: owned_by.clone(),
                reasoning_efforts: capability
                    .as_ref()
                    .and_then(|capability| capability.reasoning_efforts.clone())
                    .or_else(|| {
                        claude_capability.map(|capability| {
                            capability
                                .effort_levels
                                .iter()
                                .map(|effort| (*effort).to_string())
                                .collect()
                        })
                    })
                    .filter(|efforts: &Vec<String>| !efforts.is_empty()),
                input_modalities: coding_plan_modalities.or_else(|| {
                    capability
                        .as_ref()
                        .and_then(|capability| capability.input_modalities.clone())
                        .or_else(|| {
                            claude_capability.map(|capability| {
                                capability
                                    .input_modalities
                                    .iter()
                                    .map(|modality| (*modality).to_string())
                                    .collect()
                            })
                        })
                }),
                context_window: capability
                    .as_ref()
                    .and_then(|capability| capability.context_window)
                    .or_else(|| claude_capability.map(|capability| capability.context_window)),
                supports_tools: claude_capability.map(|_| true),
                max_output_tokens: None,
            });
        }
    }
    models.into_values().collect()
}

pub(in crate::api) fn model_owner(provider: &StoredProvider) -> String {
    let name = provider.provider.name.trim();
    if name.is_empty() {
        provider.provider.id.clone()
    } else {
        name.to_string()
    }
}

pub(in crate::api) fn provider_model_ids(provider: &StoredProvider) -> Vec<String> {
    let settings = &provider.provider.settings_config;
    let mut models = Vec::new();
    push_model_catalog(
        settings
            .get("modelCatalog")
            .or_else(|| settings.get("model_catalog")),
        &mut models,
    );
    push_models_value(settings.get("models"), &mut models);
    push_model_mapping(
        settings
            .get("modelMapping")
            .or_else(|| settings.get("model_mapping")),
        &mut models,
    );
    for key in [
        "MODEL",
        "OPENAI_MODEL",
        "ANTHROPIC_MODEL",
        "CLAUDE_MODEL",
        "CODEX_MODEL",
        "GEMINI_MODEL",
    ] {
        if let Some(model) = settings_model_string(settings, key) {
            models.push(model);
        }
    }
    dedupe_non_empty(models)
}

pub(in crate::api) fn push_model_catalog(catalog: Option<&Value>, models: &mut Vec<String>) {
    let Some(catalog) = catalog else {
        return;
    };
    push_models_value(catalog.get("models"), models);
}

pub(in crate::api) fn push_models_value(value: Option<&Value>, models: &mut Vec<String>) {
    match value {
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(model) = model_id_from_value(item) {
                    models.push(model);
                }
            }
        }
        Some(value) => {
            if let Some(model) = model_id_from_value(value) {
                models.push(model);
            }
        }
        None => {}
    }
}

pub(in crate::api) fn push_model_mapping(mapping: Option<&Value>, models: &mut Vec<String>) {
    let Some(Value::Object(map)) = mapping else {
        return;
    };
    if let Some(model) = map
        .get("upstreamModel")
        .or_else(|| map.get("upstream_model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        models.push(model.to_string());
    }
    for (key, value) in map {
        if matches!(
            key.as_str(),
            "upstreamModel" | "upstream_model" | "rules" | "modelRules" | "model_rules"
        ) {
            continue;
        }
        if !key.trim().is_empty() {
            models.push(key.trim().to_string());
        }
        if let Some(model) = model_id_from_value(value) {
            models.push(model);
        }
    }
    for rules_key in ["rules", "modelRules", "model_rules"] {
        if let Some(Value::Array(rules)) = map.get(rules_key) {
            for rule in rules {
                if let Some(model) = string_field(
                    rule,
                    &["model", "requestModel", "request_model", "id", "name"],
                ) {
                    models.push(model);
                }
            }
        }
    }
}

pub(in crate::api) fn model_id_from_value(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(str::to_string)
        .or_else(|| string_field(value, &["id", "model", "name"]))
}

pub(in crate::api) fn string_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(in crate::api) fn settings_model_string(settings: &Value, key: &str) -> Option<String> {
    settings
        .pointer(&format!("/env/{key}"))
        .and_then(Value::as_str)
        .or_else(|| settings.get(key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(in crate::api) fn dedupe_non_empty(values: Vec<String>) -> Vec<String> {
    let mut deduped = BTreeMap::<String, ()>::new();
    for value in values {
        let value = value.trim();
        if !value.is_empty() {
            deduped.entry(value.to_string()).or_insert(());
        }
    }
    deduped.into_keys().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_model_response_wraps_openai_model_id() {
        let model = gemini_model_from_openai(
            OpenAiModel {
                id: "gemini-2.5-pro".to_string(),
                object: "model",
                owned_by: "gemini".to_string(),
                reasoning_efforts: None,
                input_modalities: None,
                context_window: None,
                supports_tools: None,
                max_output_tokens: None,
            },
            &["generateContent", "streamGenerateContent"],
        );

        assert_eq!(model.name, "models/gemini-2.5-pro");
        assert!(model
            .supported_generation_methods
            .contains(&"generateContent".to_string()));
        assert!(model
            .supported_generation_methods
            .contains(&"streamGenerateContent".to_string()));
        assert_eq!(
            gemini_model_name("models/gemini-2.5-pro"),
            "models/gemini-2.5-pro"
        );
    }
}
