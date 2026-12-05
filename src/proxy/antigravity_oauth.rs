use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use bytes::Bytes;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::domain::providers::gemini_ingress::native_model_id;
use crate::infra::http::read_response_body_limited;

use super::adapters::{gemini_action, AdapterRequest, GeminiRouteAction};
use super::router::ProxyRoute;
use super::{join_url, ProxyError};

pub(crate) const MODELS_PATH: &str = "/v1internal:fetchAvailableModels";
const LOAD_PROJECT_PATH: &str = "/v1internal:loadCodeAssist";
const PROJECT_TTL: Duration = Duration::from_secs(300);
const MAX_PROJECT_CACHE_ENTRIES: usize = 256;
const MAX_CONTROL_RESPONSE: usize = 2 * 1024 * 1024;

type ProjectCache = BTreeMap<[u8; 32], (String, Instant)>;
static PROJECTS: OnceLock<Mutex<ProjectCache>> = OnceLock::new();

pub(super) fn route_action(
    route: ProxyRoute,
    path: Option<&str>,
    streaming: bool,
) -> Result<GeminiRouteAction, ProxyError> {
    match route {
        ProxyRoute::ClaudeMessages if streaming => Ok(GeminiRouteAction::StreamGenerateContent),
        ProxyRoute::ClaudeMessages => Ok(GeminiRouteAction::GenerateContent),
        ProxyRoute::ClaudeCountTokens => Ok(GeminiRouteAction::CountTokens),
        ProxyRoute::Gemini => match path.and_then(gemini_action) {
            Some("generateContent") => Ok(GeminiRouteAction::GenerateContent),
            Some("streamGenerateContent") => Ok(GeminiRouteAction::StreamGenerateContent),
            Some("countTokens") => Ok(GeminiRouteAction::CountTokens),
            _ => Err(ProxyError::bad_request(
                "unsupported Antigravity Gemini action",
            )),
        },
        _ => Err(ProxyError::bad_request("unsupported Antigravity API route")),
    }
}

pub(super) fn endpoint(origin: &str, action: GeminiRouteAction) -> String {
    let path = match action {
        GeminiRouteAction::GenerateContent => "/v1internal:generateContent",
        GeminiRouteAction::StreamGenerateContent => "/v1internal:streamGenerateContent?alt=sse",
        GeminiRouteAction::CountTokens => "/v1internal:countTokens",
    };
    join_url(origin, path)
}

pub(super) fn wrap_request(
    request: &mut AdapterRequest,
    project: Option<&str>,
) -> Result<(), ProxyError> {
    let model = request
        .actual_model
        .as_deref()
        .or(request.model.as_deref())
        .and_then(native_model_id)
        .ok_or_else(|| ProxyError::bad_request("Antigravity requires a model ID"))?;
    let mut inner = serde_json::from_slice::<Value>(&request.body)
        .map_err(|_| ProxyError::bad_request("Antigravity request must be a JSON object"))?;
    let object = inner
        .as_object_mut()
        .ok_or_else(|| ProxyError::bad_request("Antigravity request must be a JSON object"))?;
    for field in ["model", "project", "stream"] {
        object.remove(field);
    }
    let body = if request.is_gemini_count_tokens() {
        if let Some(nested) = object
            .remove("generateContentRequest")
            .or_else(|| object.remove("generate_content_request"))
        {
            inner = nested;
        }
        let object = inner.as_object_mut().ok_or_else(|| {
            ProxyError::bad_request("Antigravity token count request must be an object")
        })?;
        object.insert("model".into(), json!(format!("models/{model}")));
        object.remove("safetySettings");
        request.stream_requested = false;
        request.upstream_stream_requested = false;
        json!({ "request": inner })
    } else {
        let project = project.ok_or_else(|| {
            ProxyError::bad_gateway("Google did not provide an Antigravity project")
        })?;
        json!({
            "model": model,
            "project": project,
            "request": inner,
            "requestId": format!("agent-{:032x}", rand::random::<u128>()),
            "userAgent": "antigravity",
            "requestType": "agent",
        })
    };
    request.body = Bytes::from(
        serde_json::to_vec(&body)
            .map_err(|_| ProxyError::bad_request("could not encode Antigravity request"))?,
    );
    Ok(())
}

pub(crate) async fn project(
    client: &reqwest::Client,
    origin: &str,
    bearer: &str,
    timeout: Duration,
) -> Result<String, ProxyError> {
    let key: [u8; 32] = Sha256::new()
        .chain_update(origin)
        .chain_update([0])
        .chain_update(bearer)
        .finalize()
        .into();
    let cache = PROJECTS.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(entries) = cache.lock() {
        if let Some((project, _)) = entries
            .get(&key)
            .filter(|(_, expires)| *expires > Instant::now())
        {
            return Ok(project.clone());
        }
    }
    let value = control_request(
        client,
        origin,
        LOAD_PROJECT_PATH,
        bearer,
        json!({ "metadata": { "ideType": "ANTIGRAVITY" } }),
        timeout,
    )
    .await?;
    let project = value
        .get("cloudaicompanionProject")
        .and_then(|project| {
            project
                .as_str()
                .or_else(|| project.get("id").and_then(Value::as_str))
        })
        .map(str::trim)
        .filter(|project| !project.is_empty() && *project != "default-cli-project")
        .ok_or_else(|| ProxyError {
            status: StatusCode::FORBIDDEN,
            message: "Google did not grant this account an Antigravity project".into(),
        })?
        .to_string();
    if let Ok(mut entries) = cache.lock() {
        let now = Instant::now();
        entries.retain(|_, (_, expires)| *expires > now);
        if entries.len() < MAX_PROJECT_CACHE_ENTRIES {
            entries.insert(key, (project.clone(), now + PROJECT_TTL));
        }
    }
    Ok(project)
}

pub(crate) async fn models(
    client: &reqwest::Client,
    origin: &str,
    bearer: &str,
    project: &str,
    timeout: Duration,
) -> Result<Vec<(String, Option<String>)>, ProxyError> {
    let catalog = control_request(
        client,
        origin,
        MODELS_PATH,
        bearer,
        json!({ "project": project }),
        timeout,
    )
    .await?;
    let rows = catalog
        .get("models")
        .and_then(Value::as_object)
        .ok_or_else(|| ProxyError::bad_gateway("invalid Antigravity model catalog"))?;
    Ok(rows
        .iter()
        .filter_map(|(id, descriptor)| {
            let id = native_model_id(id)?;
            if descriptor.get("isDeprecated").and_then(Value::as_bool) == Some(true)
                || descriptor.get("available").and_then(Value::as_bool) == Some(false)
            {
                return None;
            }
            let label = descriptor
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::to_string);
            Some((id.to_string(), label))
        })
        .collect())
}

async fn control_request(
    client: &reqwest::Client,
    origin: &str,
    path: &str,
    bearer: &str,
    body: Value,
    timeout: Duration,
) -> Result<Value, ProxyError> {
    let mut response = client
        .post(join_url(origin, path))
        .bearer_auth(bearer)
        .header(
            reqwest::header::USER_AGENT,
            concat!("tokenswitch-client/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(timeout)
        .json(&body)
        .send()
        .await
        .map_err(|error| ProxyError {
            status: if error.is_timeout() {
                StatusCode::GATEWAY_TIMEOUT
            } else {
                StatusCode::BAD_GATEWAY
            },
            message: "Antigravity control request failed".into(),
        })?;
    if !response.status().is_success() {
        return Err(upstream_error(response.status()));
    }
    let body = read_response_body_limited(&mut response, MAX_CONTROL_RESPONSE)
        .await
        .map_err(|_| ProxyError::bad_gateway("could not read Antigravity control response"))?;
    response_document(&body)
}

fn upstream_error(status: StatusCode) -> ProxyError {
    ProxyError {
        status: if status.is_client_error() || status.is_server_error() {
            status
        } else {
            StatusCode::BAD_GATEWAY
        },
        message: "Google rejected the Antigravity request".into(),
    }
}

fn response_document(body: &[u8]) -> Result<Value, ProxyError> {
    let mut value = serde_json::from_slice::<Value>(body)
        .map_err(|_| ProxyError::bad_gateway("invalid Antigravity response JSON"))?;
    let outer = value
        .as_object_mut()
        .ok_or_else(|| ProxyError::bad_gateway("Antigravity response must be an object"))?;
    let response = outer.get("response").and_then(Value::as_object);
    if let Some(error) = outer
        .get("error")
        .filter(|error| !error.is_null())
        .or_else(|| {
            response
                .and_then(|response| response.get("error"))
                .filter(|error| !error.is_null())
        })
    {
        let status = error
            .get("code")
            .and_then(Value::as_u64)
            .and_then(|code| u16::try_from(code).ok())
            .and_then(|code| StatusCode::from_u16(code).ok())
            .unwrap_or(StatusCode::BAD_GATEWAY);
        return Err(upstream_error(status));
    }
    if let Some(response) = outer.remove("response") {
        let Value::Object(mut response) = response else {
            return Err(ProxyError::bad_gateway(
                "invalid Antigravity response envelope",
            ));
        };
        for key in ["responseId", "modelVersion", "usageMetadata"] {
            if let Some(field) = outer.remove(key) {
                response.entry(key).or_insert(field);
            }
        }
        Ok(Value::Object(response))
    } else {
        Ok(value)
    }
}

pub(super) fn normalize_response(body: &[u8]) -> Result<Bytes, ProxyError> {
    let document = response_document(body)?;
    serde_json::to_vec(&document)
        .map(Bytes::from)
        .map_err(|_| ProxyError::bad_gateway("could not encode Antigravity response"))
}
