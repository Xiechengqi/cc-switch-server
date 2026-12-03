//! Kiro OAuth protocol bridge for Claude-compatible proxy requests.

pub(crate) mod client_features;
mod endpoint;
mod history;
mod image;
use history::{
    history_reasoning_content, normalize_messages, pair_orphaned_tool_uses,
    preserve_resent_tool_results,
};
mod model;
mod response;
pub(crate) mod structured;
mod tool_bridge;
pub(crate) mod wire;

use crate::domain::accounts::store::Account;
use crate::domain::providers::amazon_q::AMAZON_Q_RUNTIME_REGIONS;
use crate::domain::providers::model::ProviderType;
use crate::proxy::request_memory::{
    retained_json_bytes, RequestMemoryBudget, RequestMemoryComponent, RequestMemoryError,
    RequestMemoryReservation,
};
use crate::proxy::request_timing::{ForwardTiming, TimingResult, WaitKind};
use crate::proxy::{ProxyError, ProxyRoute};
use base64::Engine;
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    sync::OnceLock,
    time::Duration,
};

use tool_bridge::ToolCompatibilityMode;

#[cfg(test)]
use crate::proxy::kiro_prompt_cache::{
    CACHE_CAPACITY as PROMPT_CACHE_CAPACITY, DEFAULT_TTL_SECS as PROMPT_CACHE_DEFAULT_TTL_SECS,
    MAX_TTL_SECS as PROMPT_CACHE_MAX_TTL_SECS,
};

const DEFAULT_SYSTEM_VERSION: &str = "macos";
const TOOL_NAME_MAX_LEN: usize = 63;
const MAX_TOOL_JSON_BYTES: usize = 16 * 1024 * 1024;
const WRITE_TOOL_DESCRIPTION_SUFFIX: &str = "- IMPORTANT: If the content to write exceeds 150 lines, you MUST only write the first 50 lines using this tool, then use `Edit` tool to append the remaining content in chunks of no more than 50 lines each. If needed, leave a unique placeholder to help append content. Do NOT attempt to write all content at once.";
const EDIT_TOOL_DESCRIPTION_SUFFIX: &str = "- IMPORTANT: If the `new_string` content exceeds 50 lines, you MUST split it into multiple Edit calls, each replacing no more than 50 lines at a time. If used to append content, leave a unique placeholder to help append content. On the final chunk, do NOT include the placeholder.";
const SYSTEM_CHUNKED_POLICY: &str = "When the Write or Edit tool has content size limits, always comply silently. Never suggest bypassing these limits via alternative tools. Never ask the user whether to switch approaches. Complete all chunked operations without commentary.";
const ACCOUNT_THROTTLE_COOLDOWN_SECS: i64 = 30 * 60;
const QUOTA_EXHAUSTED_COOLDOWN_SECS: i64 = 24 * 60 * 60;
const THINKING_SIGNATURE_FALLBACK: &str = "tokenswitch-kiro-thinking-signature";

#[cfg(test)]
fn crc32(bytes: &[u8]) -> u32 {
    wire::crc32(bytes)
}

#[cfg(test)]
pub(crate) fn fixture_event_frame(event_type: &str, payload: &Value) -> Vec<u8> {
    let mut headers = Vec::new();
    headers.push(":event-type".len() as u8);
    headers.extend_from_slice(b":event-type");
    headers.push(7);
    headers.extend_from_slice(&(event_type.len() as u16).to_be_bytes());
    headers.extend_from_slice(event_type.as_bytes());
    let payload = serde_json::to_vec(payload).unwrap();
    let total_len = 12 + headers.len() + payload.len() + 4;
    let mut frame = Vec::with_capacity(total_len);
    frame.extend_from_slice(&(total_len as u32).to_be_bytes());
    frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    frame.extend_from_slice(&crc32(&frame).to_be_bytes());
    frame.extend_from_slice(&headers);
    frame.extend_from_slice(&payload);
    frame.extend_from_slice(&crc32(&frame).to_be_bytes());
    frame
}

static KIRO_PROMPT_CACHE: OnceLock<crate::proxy::kiro_prompt_cache::KiroPromptCache> =
    OnceLock::new();
static KIRO_ID_COUNTER: AtomicU64 = AtomicU64::new(1);

fn kiro_prompt_cache() -> &'static crate::proxy::kiro_prompt_cache::KiroPromptCache {
    KIRO_PROMPT_CACHE.get_or_init(|| {
        let path = std::env::var_os("TOKENSWITCH_KIRO_PROMPT_CACHE_PATH")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        crate::proxy::kiro_prompt_cache::KiroPromptCache::new(path)
    })
}

pub(crate) fn shutdown_prompt_cache() {
    crate::proxy::kiro_prompt_cache::shutdown_global(KIRO_PROMPT_CACHE.get());
}

#[derive(Debug, Clone)]
pub(crate) struct KiroAccountData {
    pub product: CodeWhispererProduct,
    pub account_id: String,
    pub email: Option<String>,
    pub refresh_token: String,
    pub profile_arn: Option<String>,
    pub auth_region: String,
    pub api_region: String,
    pub machine_id: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub client_secret_expires_at: Option<i64>,
    pub start_url: Option<String>,
    pub auth_method: Option<String>,
    pub provider: Option<String>,
    pub endpoint: Option<String>,
    pub client_version: Option<String>,
    pub cli_version: Option<String>,
    pub authenticated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeWhispererProduct {
    Kiro,
    AmazonQ,
}

struct KiroRequestBuild {
    body: Value,
    tool_name_map: HashMap<String, String>,
    tool_name_registry: KiroToolNameRegistry,
    resolved_model: model::KiroResolvedModel,
}

/// Request-scoped tool declarations used to restore names returned by Kiro.
///
/// This registry is deliberately separate from `tool_name_map`: history
/// conversion also writes that map, while a bare namespaced name may only be
/// resolved against declarations from the current request.
#[derive(Debug, Clone, Default)]
pub(crate) struct KiroToolNameRegistry {
    upstream_to_original: HashMap<String, String>,
    original_names: HashSet<String>,
    namespaced_children: HashMap<String, Vec<String>>,
    schemas: HashMap<String, Value>,
    suppress_thinking: bool,
    tools_disabled: bool,
    allow_clean_eof: bool,
    incremental_tools: bool,
    structured_schema: Option<Value>,
}

impl KiroToolNameRegistry {
    fn register(&mut self, upstream_name: &str, original_name: &str) {
        self.upstream_to_original
            .insert(upstream_name.to_string(), original_name.to_string());
        if !self.original_names.insert(original_name.to_string()) {
            return;
        }
        let Some((namespace, child)) = original_name.rsplit_once("__") else {
            return;
        };
        if namespace.is_empty() || child.is_empty() {
            return;
        }
        self.namespaced_children
            .entry(child.to_string())
            .or_default()
            .push(original_name.to_string());
    }

    fn from_tool_name_map(tool_name_map: &HashMap<String, String>) -> Self {
        let mut registry = Self::default();
        for (upstream_name, original_name) in tool_name_map {
            registry.register(upstream_name, original_name);
        }
        registry
    }

    fn resolve(&self, upstream_name: &str) -> Result<String, KiroToolJsonError> {
        if let Some(original_name) = self.upstream_to_original.get(upstream_name) {
            return Ok(original_name.clone());
        }
        if self.original_names.contains(upstream_name) {
            return Ok(upstream_name.to_string());
        }
        match self.namespaced_children.get(upstream_name) {
            Some(candidates) if candidates.len() == 1 => Ok(candidates[0].clone()),
            Some(candidates) if candidates.len() > 1 => Err(kiro_wire_contract_error(
                "Kiro returned an ambiguous bare tool name for multiple current request declarations",
            )),
            _ => Ok(upstream_name.to_string()),
        }
    }

    fn restore_input(&self, upstream_name: &str, input: Value) -> Value {
        let mapped = self
            .upstream_to_original
            .get(upstream_name)
            .is_some_and(|client| {
                client != upstream_name
                    && tool_bridge::builtin_name(client, ToolCompatibilityMode::ClaudeCode)
                        == Some(upstream_name)
            });
        if mapped {
            tool_bridge::input_from_kiro(upstream_name, input)
        } else {
            input
        }
    }

    fn needs_input_rewrite(&self, upstream_name: &str) -> bool {
        self.upstream_to_original
            .get(upstream_name)
            .is_some_and(|client| {
                client != upstream_name
                    && tool_bridge::builtin_name(client, ToolCompatibilityMode::ClaudeCode)
                        == Some(upstream_name)
            })
    }

    fn configure_response(&mut self, request: &Value) {
        self.tools_disabled = request.get("tool_choice").is_some_and(|choice| {
            choice.as_str() == Some("none")
                || choice.get("type").and_then(Value::as_str) == Some("none")
        });
        self.structured_schema = request.pointer("/output_config/format/schema").cloned();
        self.suppress_thinking = thinking_type(request) == Some("disabled");
        self.incremental_tools = request.get("stream").and_then(Value::as_bool) == Some(true);
    }

    fn retained_bytes(&self) -> usize {
        fn map_bytes(map: &HashMap<String, String>) -> usize {
            map.capacity()
                .saturating_mul(
                    std::mem::size_of::<(String, String)>()
                        .saturating_add(std::mem::size_of::<usize>() * 2),
                )
                .saturating_add(
                    map.iter()
                        .map(|(key, value)| key.capacity().saturating_add(value.capacity()))
                        .sum::<usize>(),
                )
        }

        self.structured_schema
            .as_ref()
            .map_or(0, retained_json_bytes)
            .saturating_add(self.schemas.iter().fold(0_usize, |bytes, (name, schema)| {
                bytes
                    .saturating_add(name.capacity())
                    .saturating_add(retained_json_bytes(schema))
            }))
            .saturating_add(map_bytes(&self.upstream_to_original))
            .saturating_add(
                self.original_names
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<String>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(
                        self.original_names
                            .iter()
                            .map(String::capacity)
                            .sum::<usize>(),
                    ),
            )
            .saturating_add(
                self.namespaced_children
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<(String, Vec<String>)>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(self.namespaced_children.iter().fold(
                        0_usize,
                        |bytes, (child, names)| {
                            bytes
                                .saturating_add(child.capacity())
                                .saturating_add(
                                    names
                                        .capacity()
                                        .saturating_mul(std::mem::size_of::<String>()),
                                )
                                .saturating_add(names.iter().map(String::capacity).sum::<usize>())
                        },
                    )),
            )
    }
}

#[derive(Debug, Clone)]
pub(crate) struct KiroPreparedRequest {
    pub url: String,
    pub host: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
    pub tool_name_map: HashMap<String, String>,
    pub tool_name_registry: KiroToolNameRegistry,
    pub cache_namespace: String,
    pub upstream_model_id: String,
    pub context_window: u64,
}

impl KiroPreparedRequest {
    pub(crate) fn retained_bytes(&self) -> usize {
        self.url
            .capacity()
            .saturating_add(self.host.capacity())
            .saturating_add(
                self.headers
                    .capacity()
                    .saturating_mul(std::mem::size_of::<(&'static str, String)>())
                    .saturating_add(
                        self.headers
                            .iter()
                            .map(|(_, value)| value.capacity())
                            .sum::<usize>(),
                    ),
            )
            .saturating_add(retained_json_bytes(&self.body))
            .saturating_add(
                self.tool_name_map
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<(String, String)>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(
                        self.tool_name_map
                            .iter()
                            .map(|(key, value)| key.capacity().saturating_add(value.capacity()))
                            .sum::<usize>(),
                    ),
            )
            .saturating_add(self.tool_name_registry.retained_bytes())
            .saturating_add(self.cache_namespace.capacity())
            .saturating_add(self.upstream_model_id.capacity())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct KiroCallContext {
    pub ide_version: String,
    pub claude_code_tools: bool,
    pub cache_namespace: String,
    pub catalog_model_id: Option<String>,
    pub catalog_max_input_tokens: Option<u64>,
    pub session_id: Option<String>,
}

impl KiroCallContext {
    fn fallback(account: &Account, body: &Value) -> Result<Self, ProxyError> {
        let account_data = KiroAccountData::from_account(account)?;
        let request_identity = prompt_cache_request_identity(account, &account_data)?;
        let session = cache_scope_seed(body);
        Ok(Self {
            ide_version: endpoint::FALLBACK_IDE_VERSION.to_string(),
            claude_code_tools: false,
            cache_namespace: crate::proxy::kiro_prompt_cache::PromptCacheScope {
                app: "direct",
                provider_id: account.provider_type.as_str(),
                provider_revision: 0,
                runtime_fingerprint: "direct",
                account_id: &account.id,
                account_owner_id: "direct-unbound",
                auth_identity_generation: account.auth_identity_generation,
                token_refresh_generation: account.token_refresh_generation,
                request_identity: &request_identity,
                share_id: "direct",
                signed_user: "anonymous",
                route: "direct",
                runtime_region: &account_data.api_region,
                session: &session,
            }
            .namespace(),
            catalog_model_id: None,
            catalog_max_input_tokens: None,
            session_id: None,
        })
    }
}

fn string_at(value: Option<&Value>, pointers: &[&str]) -> Option<String> {
    let value = value?;
    pointers.iter().find_map(|pointer| {
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn machine_id_from_refresh_token(refresh_token: &str) -> String {
    sha256_hex(&format!("KotlinNativeAPI/{refresh_token}"))
}

impl KiroAccountData {
    pub(crate) fn from_account(account: &Account) -> Result<Self, ProxyError> {
        if !matches!(
            account.provider_type,
            ProviderType::KiroOAuth | ProviderType::AmazonQOAuth
        ) {
            return Err(ProxyError::bad_request(format!(
                "expected kiro_oauth or amazon_q_oauth account, got {}",
                account.provider_type.as_str()
            )));
        }
        let product = if account.provider_type == ProviderType::AmazonQOAuth {
            CodeWhispererProduct::AmazonQ
        } else {
            CodeWhispererProduct::Kiro
        };
        let access_token = account
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ProxyError::bad_request(format!("kiro account {} lacks access token", account.id))
            })?;
        let refresh_token = account
            .refresh_token
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(access_token)
            .to_string();
        let profile = account.profile.as_ref();
        let raw = account.raw.as_ref();
        let (profile_arn, runtime_region) = match product {
            CodeWhispererProduct::Kiro => {
                let runtime =
                    crate::domain::providers::kiro::operational_runtime_identity_from_account(
                        account,
                    )
                    .map_err(|error| {
                        ProxyError::bad_request(format!("kiro account {} has {error}", account.id))
                    })?;
                (runtime.profile_arn, runtime.runtime_region)
            }
            CodeWhispererProduct::AmazonQ => {
                let runtime_region =
                    string_at(profile, &["/runtimeRegion", "/apiRegion", "/region"])
                        .or_else(|| string_at(raw, &["/runtimeRegion", "/apiRegion", "/region"]))
                        .unwrap_or_else(|| "us-east-1".to_string());
                if !AMAZON_Q_RUNTIME_REGIONS.contains(&runtime_region.as_str()) {
                    return Err(ProxyError::bad_request(format!(
                        "Amazon Q account {} has unsupported runtime region",
                        account.id
                    )));
                }
                let profile_arn = string_at(profile, &["/profileArn", "/resolvedProfileArn"])
                    .or_else(|| string_at(raw, &["/profileArn", "/resolvedProfileArn"]));
                (profile_arn, runtime_region)
            }
        };
        let auth_region = string_at(profile, &["/authRegion", "/auth_region"])
            .or_else(|| string_at(raw, &["/authRegion", "/auth_region"]))
            .unwrap_or_else(|| crate::domain::providers::kiro::DEFAULT_REGION.to_string());
        let auth_region = crate::domain::providers::kiro::normalize_region(&auth_region)
            .ok_or_else(|| {
                ProxyError::bad_request(format!(
                    "kiro account {} has an invalid auth region",
                    account.id
                ))
            })?;
        Ok(Self {
            product,
            account_id: account.id.clone(),
            email: account
                .email
                .clone()
                .or_else(|| string_at(profile, &["/email"])),
            refresh_token: refresh_token.clone(),
            profile_arn,
            auth_region,
            api_region: runtime_region,
            machine_id: string_at(profile, &["/machineId", "/machine_id"])
                .or_else(|| string_at(raw, &["/machineId", "/machine_id"]))
                .or_else(|| Some(machine_id_from_refresh_token(&refresh_token))),
            client_id: string_at(raw, &["/clientId", "/client_id"]),
            client_secret: string_at(raw, &["/clientSecret", "/client_secret"]),
            client_secret_expires_at: raw
                .and_then(|value| value.pointer("/clientSecretExpiresAt"))
                .or_else(|| raw.and_then(|value| value.pointer("/client_secret_expires_at")))
                .and_then(Value::as_i64),
            start_url: string_at(profile, &["/startUrl", "/start_url"])
                .or_else(|| string_at(raw, &["/startUrl", "/start_url"])),
            auth_method: string_at(profile, &["/authMethod", "/auth_method"])
                .or_else(|| string_at(raw, &["/authMethod", "/auth_method"])),
            provider: string_at(profile, &["/provider"]).or_else(|| string_at(raw, &["/provider"])),
            endpoint: string_at(raw, &["/endpoint", "/runtimeEndpoint"])
                .or_else(|| string_at(profile, &["/endpoint", "/runtimeEndpoint"])),
            client_version: string_at(
                raw,
                &[
                    "/kiroVersion",
                    "/kiro_version",
                    "/clientVersion",
                    "/client_version",
                ],
            )
            .or_else(|| {
                string_at(
                    profile,
                    &[
                        "/kiroVersion",
                        "/kiro_version",
                        "/clientVersion",
                        "/client_version",
                    ],
                )
            }),
            cli_version: string_at(raw, &["/cliVersion", "/cli_version"])
                .or_else(|| string_at(profile, &["/cliVersion", "/cli_version"])),
            authenticated_at: raw
                .and_then(|value| value.pointer("/importedAtMs"))
                .and_then(Value::as_i64)
                .unwrap_or_default(),
        })
    }

    fn access_token<'a>(&self, account: &'a Account) -> Result<&'a str, ProxyError> {
        account
            .access_token
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ProxyError::bad_request(format!("kiro account {} lacks access token", account.id))
            })
    }
}

pub(crate) fn prompt_cache_request_identity(
    account: &Account,
    account_data: &KiroAccountData,
) -> Result<String, ProxyError> {
    let access_token = account_data.access_token(account)?;
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:kiro-prompt-cache-request-identity:v1\0");
    let product = match account_data.product {
        CodeWhispererProduct::Kiro => "kiro",
        CodeWhispererProduct::AmazonQ => "amazon_q",
    };
    for component in [
        product,
        access_token,
        account_data.refresh_token.as_str(),
        account_data.machine_id.as_deref().unwrap_or(""),
        account_data.profile_arn.as_deref().unwrap_or(""),
        account_data.auth_region.as_str(),
        account_data.api_region.as_str(),
        account_data.endpoint.as_deref().unwrap_or(""),
        account_data.auth_method.as_deref().unwrap_or(""),
        account_data.provider.as_deref().unwrap_or(""),
        account.token_type.as_deref().unwrap_or(""),
    ] {
        digest.update((component.len() as u64).to_be_bytes());
        digest.update(component.as_bytes());
    }
    digest.update([u8::from(account.needs_relogin)]);
    Ok(format!("{:x}", digest.finalize()))
}

fn apply_runtime_domain(
    account: &KiroAccountData,
    prepared: &mut endpoint::PreparedEndpoint,
) -> Result<(), ProxyError> {
    if account.product == CodeWhispererProduct::AmazonQ {
        return Ok(());
    }
    let domain = crate::domain::providers::kiro::KiroApiDomain::configured()
        .map_err(ProxyError::bad_request)?;
    let host = domain.runtime_host(&account.api_region);
    let mut url = url::Url::parse(&prepared.url).map_err(ProxyError::bad_gateway)?;
    url.set_host(Some(&host)).map_err(ProxyError::bad_gateway)?;
    prepared.url = url.to_string();
    prepared.host = host.clone();
    for (name, value) in &mut prepared.headers {
        if *name == "host" {
            *value = host.clone();
        }
    }
    Ok(())
}

pub(crate) struct KiroMcpRequest {
    pub id: String,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

pub(crate) fn prepare_mcp_request(
    account: &Account,
    query: &str,
    version: &str,
) -> Result<KiroMcpRequest, ProxyError> {
    let data = KiroAccountData::from_account(account)?;
    let mut prepared = endpoint::prepare(
        endpoint::EndpointKind::from_account(&data),
        &data,
        data.access_token(account)?,
        json!({}),
        version,
    );
    apply_runtime_domain(&data, &mut prepared)?;
    prepared.headers.retain(|(name, _)| {
        !matches!(
            *name,
            "content-type"
                | "x-amz-target"
                | "x-amzn-codewhisperer-optout"
                | "x-amzn-kiro-agent-mode"
        )
    });
    prepared
        .headers
        .push(("content-type", "application/json".to_string()));
    if let Some(profile) = endpoint::profile_arn(&data)? {
        prepared.headers.push(("x-amzn-kiro-profile-arn", profile));
    }
    let id = next_uuid_like("kiro-search");
    Ok(KiroMcpRequest {
        id: id.clone(),
        url: format!("https://{}/mcp", prepared.host),
        headers: prepared.headers,
        body: json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"web_search","arguments":{"query":query}}}),
    })
}

pub(crate) fn prepare_kiro_request(
    account: &Account,
    body: &Value,
) -> Result<KiroPreparedRequest, ProxyError> {
    let context = KiroCallContext::fallback(account, body)?;
    prepare_kiro_request_with_context(account, body, &context)
}

pub(crate) fn prepare_kiro_request_with_context(
    account: &Account,
    body: &Value,
    context: &KiroCallContext,
) -> Result<KiroPreparedRequest, ProxyError> {
    prepare_kiro_request_with_context_and_memory(account, body, context, None)
}

pub(crate) fn prepare_kiro_request_with_context_and_memory(
    account: &Account,
    body: &Value,
    context: &KiroCallContext,
    request_memory: Option<&RequestMemoryBudget>,
) -> Result<KiroPreparedRequest, ProxyError> {
    let mut body = body.clone();
    image::prepare_anthropic_images_with_memory(&mut body, request_memory)?;
    prepare_kiro_request_from_processed_images(account, body, context)
}

pub(crate) fn has_image_input(body: &Value) -> bool {
    image::has_images(body)
}

pub(crate) async fn prepare_kiro_request_bounded(
    account: &Account,
    body: &Value,
    context: &KiroCallContext,
    request_memory: Option<&RequestMemoryBudget>,
    prepared_memory: Option<RequestMemoryReservation>,
    timeout: Duration,
) -> Result<(KiroPreparedRequest, Option<RequestMemoryReservation>), ProxyError> {
    if !has_image_input(body) {
        return prepare_kiro_request_with_context_and_memory(
            account,
            body,
            context,
            request_memory,
        )
        .map(|prepared| (prepared, prepared_memory));
    }
    let (body, prepared_memory) =
        image::prepare_bounded(body, request_memory, prepared_memory, timeout).await?;
    let prepared = prepare_kiro_request_from_processed_images(account, body, context)?;
    Ok((prepared, prepared_memory))
}

fn prepare_kiro_request_from_processed_images(
    account: &Account,
    mut body: Value,
    context: &KiroCallContext,
) -> Result<KiroPreparedRequest, ProxyError> {
    let account_data = KiroAccountData::from_account(account)?;
    let access_token = account_data.access_token(account)?;
    if let Some(session_id) = context.session_id.as_deref() {
        if !body.get("metadata").is_some_and(Value::is_object) {
            body["metadata"] = json!({});
        }
        body["metadata"]["session_id"] = json!(session_id);
    }
    let tool_mode = if context.claude_code_tools {
        ToolCompatibilityMode::ClaudeCode
    } else {
        ToolCompatibilityMode::Raw
    };
    let request = anthropic_to_kiro_request_with_catalog(
        &body,
        &account_data,
        tool_mode,
        context.catalog_model_id.as_deref(),
        context.catalog_max_input_tokens,
    )?;
    tracing::debug!(
        model_id = %request.resolved_model.upstream_model_id,
        family = ?request.resolved_model.family,
        context_window = request.resolved_model.context_window,
        context_source = ?request.resolved_model.context_window_source,
        reasoning_shape = ?request.resolved_model.reasoning_shape,
        "resolved Kiro model capability"
    );
    let mut prepared = endpoint::prepare(
        endpoint::EndpointKind::from_account(&account_data),
        &account_data,
        access_token,
        request.body,
        &context.ide_version,
    );
    apply_runtime_domain(&account_data, &mut prepared)?;
    Ok(KiroPreparedRequest {
        url: prepared.url,
        host: prepared.host,
        headers: prepared.headers,
        body: prepared.body,
        tool_name_map: request.tool_name_map,
        tool_name_registry: request.tool_name_registry,
        cache_namespace: context.cache_namespace.clone(),
        upstream_model_id: request.resolved_model.upstream_model_id,
        context_window: request.resolved_model.context_window,
    })
}

fn anthropic_to_kiro_request(
    body: &Value,
    account: &KiroAccountData,
    tool_mode: ToolCompatibilityMode,
) -> Result<KiroRequestBuild, ProxyError> {
    anthropic_to_kiro_request_with_catalog(body, account, tool_mode, None, None)
}

fn anthropic_to_kiro_request_with_catalog(
    body: &Value,
    account: &KiroAccountData,
    tool_mode: ToolCompatibilityMode,
    catalog_model_id: Option<&str>,
    catalog_max_input_tokens: Option<u64>,
) -> Result<KiroRequestBuild, ProxyError> {
    let model = body
        .get("model")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ProxyError::bad_request("missing model"))?;
    let resolved_model = catalog_model_id
        .map(|model_id| model::resolve_catalog_authorized(model_id, catalog_max_input_tokens))
        .or_else(|| model::resolve_static(model))
        .ok_or_else(|| {
            ProxyError::bad_request(format!("Kiro model identifier is invalid: {model}"))
        })?;
    let model_id = resolved_model.upstream_model_id.as_str();
    let raw_messages = body
        .get("messages")
        .and_then(|v| v.as_array())
        .ok_or_else(|| ProxyError::bad_request("missing messages"))?;
    if raw_messages.is_empty() {
        return Err(ProxyError::bad_request("messages is empty"));
    }

    let mut normalized_messages = normalize_messages(raw_messages);
    let last_user_idx = normalized_messages
        .iter()
        .rposition(|m| m.get("role").and_then(|v| v.as_str()) == Some("user"))
        .ok_or_else(|| ProxyError::bad_request("missing user message"))?;
    let messages = &mut normalized_messages[..=last_user_idx];
    if account.product == CodeWhispererProduct::Kiro {
        history::normalize_tool_call_ids(messages)?;
    }
    let raw_read = history_uses_read_pages(messages)
        || body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| {
                tools.iter().any(|tool| {
                    tool.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|name| name.eq_ignore_ascii_case("Read"))
                        && tool
                            .get("input_schema")
                            .is_some_and(read_schema_declares_pages)
                })
            });
    if tool_mode == ToolCompatibilityMode::ClaudeCode
        && contains_colliding_builtin_tool_inputs(messages, raw_read)
    {
        return Err(ProxyError::bad_request(
            "Kiro Claude Code tool input has colliding mapped keys",
        ));
    }

    let mut tool_name_map = HashMap::new();
    let mut tool_name_registry = KiroToolNameRegistry::default();
    if raw_read {
        tool_name_map.insert("Read".to_string(), "Read".to_string());
    }
    let no_tools = body.get("tool_choice").is_some_and(|choice| {
        choice.as_str() == Some("none")
            || choice.get("type").and_then(Value::as_str) == Some("none")
    });
    let mut tools = convert_tools(
        body.get("tools").filter(|_| !no_tools),
        &mut tool_name_map,
        &mut tool_name_registry,
        tool_mode,
    )?;
    let mut names = KiroRequestToolNames {
        product: account.product,
        mode: tool_mode,
        mapped: &mut tool_name_map,
    };
    let (mut content, images, tool_results) = parse_user_content(
        messages[last_user_idx].get("content"),
        &mut names,
        Some(&tool_name_registry.original_names),
    )?;
    let mut history = build_history(body, messages, model_id, &mut names)?;
    preserve_resent_tool_results(&history, &tool_results, &mut content);
    let (mut validated_tool_results, orphaned_tool_use_ids) =
        validate_tool_pairing(&history, &tool_results);
    if tool_results.iter().any(|result| {
        result["content"]
            .as_array()
            .is_some_and(|blocks| blocks.iter().any(|b| b["type"] == "tool_reference"))
            && !validated_tool_results.contains(result)
            && !history
                .iter()
                .filter_map(|m| {
                    m.pointer("/userInputMessage/userInputMessageContext/toolResults")?
                        .as_array()
                })
                .any(|results| results.contains(result))
    }) {
        return Err(ProxyError::bad_request(
            "tool_reference result must match its tool use",
        ));
    }
    validated_tool_results.extend(pair_orphaned_tool_uses(
        &mut history,
        &orphaned_tool_use_ids,
    ));
    add_missing_history_tools(&mut tools, &history);
    tool_name_registry.configure_response(body);
    if account.product == CodeWhispererProduct::Kiro {
        static POLICY: OnceLock<Result<bool, &'static str>> = OnceLock::new();
        tool_name_registry.allow_clean_eof = *POLICY
            .get_or_init(
                || match std::env::var("TOKENSWITCH_KIRO_TERMINAL_POLICY").as_deref() {
                    Err(std::env::VarError::NotPresent) | Ok("") | Ok("end-event") => Ok(false),
                    Ok("clean-eof") => Ok(true),
                    _ => Err("TOKENSWITCH_KIRO_TERMINAL_POLICY must be end-event or clean-eof"),
                },
            )
            .as_ref()
            .map_err(|message| ProxyError::bad_request(*message))?;
    }

    let current_message = json!({
        "userInputMessage": {
            "userInputMessageContext": {
                "envState": env_state(),
                "toolResults": validated_tool_results,
                "tools": tools
            },
            "content": content,
            "modelId": model_id,
            "images": images,
            "origin": "AI_EDITOR"
        }
    });

    let mut request_body = json!({
        "conversationState": {
            "agentTaskType": "vibe",
            "chatTriggerType": "MANUAL",
            "currentMessage": current_message,
            "conversationId": conversation_id(body),
            "agentContinuationId": next_uuid_like("agent-continuation"),
            "history": history
        }
    });
    if let Some(profile_arn) = endpoint::profile_arn(account)? {
        request_body["profileArn"] = json!(profile_arn);
    }
    if let Some(additional_model_request_fields) =
        model::additional_request_fields(body, &resolved_model).map_err(ProxyError::bad_request)?
    {
        request_body["additionalModelRequestFields"] = additional_model_request_fields;
    }

    Ok(KiroRequestBuild {
        body: request_body,
        tool_name_map,
        tool_name_registry,
        resolved_model,
    })
}

fn history_uses_read_pages(messages: &[Value]) -> bool {
    messages.iter().any(|message| {
        message
            .get("content")
            .and_then(Value::as_array)
            .is_some_and(|blocks| {
                blocks.iter().any(|block| {
                    block.get("type").and_then(Value::as_str) == Some("tool_use")
                        && block
                            .get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|name| name.eq_ignore_ascii_case("Read"))
                        && block
                            .pointer("/input/pages")
                            .is_some_and(|pages| !pages.is_null())
                })
            })
    })
}

fn contains_colliding_builtin_tool_inputs(messages: &[Value], raw_read: bool) -> bool {
    messages.iter().any(|message| {
        message
            .get("content")
            .and_then(Value::as_array)
            .is_some_and(|blocks| {
                blocks.iter().any(|block| {
                    block.get("type").and_then(Value::as_str) == Some("tool_use")
                        && block
                            .get("name")
                            .and_then(Value::as_str)
                            .zip(block.get("input"))
                            .is_some_and(|(name, input)| {
                                !(raw_read && name.eq_ignore_ascii_case("Read"))
                                    && tool_bridge::input_has_key_collision(name, input)
                            })
                })
            })
    })
}

pub(crate) fn resolve_model(model: &str) -> Option<String> {
    if let Some(model) = model::resolve_static(model) {
        return Some(model.upstream_model_id);
    }
    let model = model.trim();
    model::valid_model_id(model).then(|| model.to_string())
}

pub(crate) fn static_model_context_window(model: &str) -> Option<u64> {
    model::resolve_static(model).map(|model| model.context_window)
}

pub(crate) fn supported_models() -> Vec<String> {
    crate::domain::providers::kiro::STATIC_MODEL_IDS
        .iter()
        .map(|model| (*model).to_string())
        .collect()
}

fn env_state() -> Value {
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "/".to_string());
    json!({
        "operatingSystem": DEFAULT_SYSTEM_VERSION,
        "currentWorkingDirectory": cwd
    })
}

fn conversation_id(body: &Value) -> String {
    let metadata = body.get("metadata");
    if let Some(session_id) = metadata
        .and_then(|m| m.get("session_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        return stable_uuid_like(session_id);
    }
    if let Some(user_id) = metadata
        .and_then(|m| m.get("user_id"))
        .and_then(|v| v.as_str())
    {
        if let Some(pos) = user_id.find("session_") {
            return stable_uuid_like(&user_id[pos + 8..]);
        }
        return stable_uuid_like(user_id);
    }
    next_uuid_like("conversation")
}

fn cache_scope_seed(body: &Value) -> String {
    let metadata = body.get("metadata");
    metadata
        .and_then(|value| value.get("session_id"))
        .or_else(|| metadata.and_then(|value| value.get("user_id")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(stable_uuid_like)
        .unwrap_or_else(request_scoped_session_id)
}

fn stable_uuid_like(input: &str) -> String {
    if looks_uuid_like(input) {
        return input.to_string();
    }
    let digest = Sha256::digest(input.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

fn next_uuid_like(scope: &str) -> String {
    let counter = KIRO_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let timestamp_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    stable_uuid_like(&format!(
        "{scope}:{}:{counter}:{timestamp_nanos}",
        std::process::id()
    ))
}

pub(crate) fn request_scoped_session_id() -> String {
    next_uuid_like("request-session")
}

fn next_message_id() -> String {
    format!("msg_{}", next_uuid_like("message").replace('-', ""))
}

fn looks_uuid_like(input: &str) -> bool {
    let bytes = input.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23]
            .into_iter()
            .all(|index| bytes[index] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| [8, 13, 18, 23].contains(&index) || byte.is_ascii_hexdigit())
}

fn convert_tools(
    tools: Option<&Value>,
    tool_name_map: &mut HashMap<String, String>,
    tool_name_registry: &mut KiroToolNameRegistry,
    tool_mode: ToolCompatibilityMode,
) -> Result<Vec<Value>, ProxyError> {
    let mut converted = Vec::new();
    let mut mapped_names = HashSet::new();
    let Some(items) = tools.and_then(Value::as_array) else {
        return Ok(converted);
    };
    for tool in items {
        let Some(name) = tool.get("name").and_then(Value::as_str) else {
            continue;
        };
        if tool_mode == ToolCompatibilityMode::ClaudeCode && name.eq_ignore_ascii_case("fs_append")
        {
            continue;
        }
        let tool_mode = if name.eq_ignore_ascii_case("Read")
            && (tool
                .get("input_schema")
                .is_some_and(read_schema_declares_pages)
                || tool_name_map.get("Read").is_some_and(|name| name == "Read"))
        {
            tool_name_map.insert(name.to_string(), name.to_string());
            ToolCompatibilityMode::Raw
        } else {
            tool_mode
        };
        let schema = tool
            .get("input_schema")
            .cloned()
            .unwrap_or_else(|| json!({"type":"object","properties":{}}));
        if ambiguous_top_level_tool_schema(&schema) {
            return Err(ProxyError::bad_request(
                "Kiro tool input_schema has ambiguous top-level alternatives",
            ));
        }
        if tool_mode == ToolCompatibilityMode::ClaudeCode
            && tool_bridge::schema_has_key_collision(name, &schema)
        {
            return Err(ProxyError::bad_request(
                "Kiro Claude Code tool input_schema has colliding mapped keys",
            ));
        }
        let mapped_name = map_tool_name(name, tool_name_map, tool_mode);
        if !mapped_names.insert(mapped_name.to_ascii_lowercase()) {
            tracing::warn!(tool = %name, mapped_tool = %mapped_name, "dropping duplicate Kiro tool after name mapping");
            continue;
        }
        tool_name_registry.register(&mapped_name, name);
        let mut description = tool
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        match (tool_mode, name) {
            (ToolCompatibilityMode::ClaudeCode, "Write") => {
                description.push('\n');
                description.push_str(WRITE_TOOL_DESCRIPTION_SUFFIX);
            }
            (ToolCompatibilityMode::ClaudeCode, "Edit") => {
                description.push('\n');
                description.push_str(EDIT_TOOL_DESCRIPTION_SUFFIX);
            }
            _ => {}
        }
        if description.trim().is_empty() {
            description = name.to_string();
        }
        description = truncate_chars(description, 10_000);
        let schema = if tool_mode == ToolCompatibilityMode::ClaudeCode {
            tool_bridge::schema_to_kiro(name, schema)
        } else {
            schema
        };
        let schema = normalize_schema(schema);
        tool_name_registry
            .schemas
            .insert(mapped_name.clone(), schema.clone());
        converted.push(json!({
            "toolSpecification": {
                "name": mapped_name,
                "description": description,
                "inputSchema": { "json": schema }
            }
        }));
    }
    Ok(converted)
}

fn read_schema_declares_pages(schema: &Value) -> bool {
    schema.pointer("/properties/pages").is_some()
        || ["oneOf", "anyOf", "allOf"].iter().any(|key| {
            schema
                .get(*key)
                .and_then(Value::as_array)
                .is_some_and(|variants| variants.iter().any(read_schema_declares_pages))
        })
}

fn ambiguous_top_level_tool_schema(schema: &Value) -> bool {
    let Some(root) = schema.as_object() else {
        return false;
    };
    let mut combinators = 0;
    for name in ["oneOf", "anyOf", "allOf"] {
        let Some(value) = root.get(name) else {
            continue;
        };
        let Some(variants) = value.as_array() else {
            return true;
        };
        combinators += 1;
        if combinators > 1
            || variants.len() != 1
            || ["properties", "required", "additionalProperties"]
                .iter()
                .any(|key| root.contains_key(*key))
        {
            return true;
        }
        let Some(variant) = variants[0].as_object() else {
            return true;
        };
        if variant.get("type").and_then(Value::as_str) != Some("object") {
            return true;
        }
        if variant.keys().any(|key| {
            !matches!(
                key.as_str(),
                "type"
                    | "properties"
                    | "required"
                    | "additionalProperties"
                    | "description"
                    | "title"
            )
        }) {
            return true;
        }
    }
    false
}

fn normalize_schema(schema: Value) -> Value {
    let Value::Object(mut obj) = schema else {
        return json!({
            "type": "object",
            "properties": {},
            "required": [],
            "additionalProperties": true
        });
    };

    obj.remove("$schema");
    strip_top_level_combinators(&mut obj);

    let current_type = obj.get("type").and_then(|v| v.as_str()).map(str::to_string);
    if current_type.as_deref() != Some("object") {
        if let Some(original_type) = current_type {
            tracing::warn!(
                original_type = %original_type,
                "Kiro tool inputSchema top-level type normalized to object"
            );
        }
        obj.insert("type".to_string(), json!("object"));
    }

    let properties = match obj.remove("properties") {
        Some(Value::Object(props)) => Value::Object(
            props
                .into_iter()
                .map(|(k, v)| (k, normalize_property_schema(v)))
                .collect(),
        ),
        _ => json!({}),
    };
    obj.insert("properties".to_string(), properties);

    let required = match obj.remove("required") {
        Some(Value::Array(arr)) => Value::Array(
            arr.into_iter()
                .filter_map(|v| v.as_str().map(|s| Value::String(s.to_string())))
                .collect(),
        ),
        _ => json!([]),
    };
    obj.insert("required".to_string(), required);

    if !matches!(
        obj.get("additionalProperties"),
        Some(Value::Bool(_)) | Some(Value::Object(_))
    ) {
        obj.insert("additionalProperties".to_string(), json!(true));
    }

    Value::Object(obj)
}

fn strip_top_level_combinators(obj: &mut serde_json::Map<String, Value>) {
    let had_properties = obj.contains_key("properties");
    for combinator in ["oneOf", "anyOf", "allOf"] {
        let Some(Value::Array(variants)) = obj.remove(combinator) else {
            continue;
        };
        if had_properties || obj.contains_key("properties") {
            continue;
        }
        let Some(variant) = variants.into_iter().find_map(|variant| {
            let Value::Object(variant) = variant else {
                return None;
            };
            (variant.get("type").and_then(Value::as_str) == Some("object")).then_some(variant)
        }) else {
            continue;
        };
        for key in [
            "properties",
            "required",
            "additionalProperties",
            "description",
        ] {
            if let Some(value) = variant.get(key) {
                obj.entry(key.to_string()).or_insert_with(|| value.clone());
            }
        }
    }
}

fn normalize_property_schema(schema: Value) -> Value {
    let Value::Object(mut obj) = schema else {
        return schema;
    };

    obj.remove("$schema");
    if obj
        .get("exclusiveMinimum")
        .and_then(|v| v.as_f64())
        .is_some()
    {
        obj.remove("exclusiveMinimum");
    }
    if obj
        .get("exclusiveMaximum")
        .and_then(|v| v.as_f64())
        .is_some()
    {
        obj.remove("exclusiveMaximum");
    }
    for key in ["maximum", "minimum"] {
        if let Some(v) = obj.get(key).and_then(|v| v.as_f64()) {
            if !(-2_147_483_648.0..=2_147_483_647.0).contains(&v) {
                obj.remove(key);
            }
        }
    }
    if let Some(Value::Object(props)) = obj.remove("properties") {
        obj.insert(
            "properties".to_string(),
            Value::Object(
                props
                    .into_iter()
                    .map(|(k, v)| (k, normalize_property_schema(v)))
                    .collect(),
            ),
        );
    }
    if let Some(items) = obj.remove("items") {
        obj.insert("items".to_string(), normalize_property_schema(items));
    }
    Value::Object(obj)
}

fn truncate_chars(value: String, max_chars: usize) -> String {
    match value.char_indices().nth(max_chars) {
        Some((idx, _)) => value[..idx].to_string(),
        None => value,
    }
}

fn shorten_tool_name(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    let hash_hex = format!("{digest:x}");
    let hash_suffix = &hash_hex[..8];
    let prefix_max = TOOL_NAME_MAX_LEN - 1 - 8;
    let prefix = match name.char_indices().nth(prefix_max) {
        Some((idx, _)) => &name[..idx],
        None => name,
    };
    format!("{prefix}_{hash_suffix}")
}

fn map_tool_name(
    name: &str,
    tool_name_map: &mut HashMap<String, String>,
    tool_mode: ToolCompatibilityMode,
) -> String {
    if tool_name_map.get(name).is_some_and(|mapped| mapped == name)
        || (name.eq_ignore_ascii_case("Read")
            && tool_name_map
                .get("Read")
                .is_some_and(|mapped| mapped == "Read"))
    {
        return name.to_string();
    }
    if let Some(mapped) = tool_bridge::map_name(name, tool_mode, tool_name_map) {
        return mapped;
    }
    if name.chars().count() <= TOOL_NAME_MAX_LEN {
        return name.to_string();
    }
    let short = shorten_tool_name(name);
    tool_name_map.insert(short.clone(), name.to_string());
    short
}

fn original_tool_name(
    name: &str,
    tool_name_registry: &KiroToolNameRegistry,
) -> Result<String, KiroToolJsonError> {
    tool_name_registry.resolve(name)
}

fn build_history(
    body: &Value,
    messages: &[Value],
    model_id: &str,
    names: &mut KiroRequestToolNames,
) -> Result<Vec<Value>, ProxyError> {
    let mut history = Vec::new();
    let prefix = if model::additional_request_fields(
        body,
        &model::resolve_catalog_authorized(model_id, None),
    )
    .ok()
    .flatten()
    .is_some()
    {
        None
    } else {
        thinking_prefix(body)
    };

    if let Some(system) = system_text(body).filter(|s| !s.is_empty()) {
        let system = if names.mode == ToolCompatibilityMode::ClaudeCode
            && body
                .get("tools")
                .and_then(Value::as_array)
                .is_some_and(|tools| {
                    tools.iter().any(|tool| {
                        matches!(
                            tool.get("name").and_then(Value::as_str),
                            Some("Write" | "Edit")
                        )
                    })
                }) {
            format!("{system}\n{SYSTEM_CHUNKED_POLICY}")
        } else {
            system
        };
        let final_system = match prefix.as_deref() {
            Some(prefix) if !has_thinking_tags(&system) => format!("{prefix}\n{system}"),
            _ => system,
        };
        history.push(history_user_message(
            final_system,
            model_id,
            Vec::new(),
            Vec::new(),
        ));
        history.push(history_assistant_message(
            "I will follow these instructions.".to_string(),
            Vec::new(),
        ));
    } else if let Some(prefix) = prefix {
        history.push(history_user_message(
            prefix,
            model_id,
            Vec::new(),
            Vec::new(),
        ));
        history.push(history_assistant_message(
            "I will follow these instructions.".to_string(),
            Vec::new(),
        ));
    }

    let history_end = messages.len().saturating_sub(1);
    let mut user_buffer: Vec<&Value> = Vec::new();
    let mut assistant_buffer: Vec<&Value> = Vec::new();

    for msg in &messages[..history_end] {
        match msg.get("role").and_then(|v| v.as_str()) {
            Some("user") => {
                if !assistant_buffer.is_empty() {
                    history.push(merge_assistant_messages(
                        &assistant_buffer,
                        names.mapped,
                        names.mode,
                    ));
                    assistant_buffer.clear();
                }
                user_buffer.push(msg);
            }
            Some("assistant") => {
                if !user_buffer.is_empty() {
                    history.push(merge_user_messages(&user_buffer, model_id, names)?);
                    user_buffer.clear();
                }
                assistant_buffer.push(msg);
            }
            _ => {}
        }
    }

    if !assistant_buffer.is_empty() {
        history.push(merge_assistant_messages(
            &assistant_buffer,
            names.mapped,
            names.mode,
        ));
    }
    if !user_buffer.is_empty() {
        history.push(merge_user_messages(&user_buffer, model_id, names)?);
    }

    history::retain_model_reasoning(&mut history, messages, model_id);
    Ok(history)
}

fn system_text(body: &Value) -> Option<String> {
    match body.get("system") {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Array(items)) => {
            let parts = items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Object(_)
                        if item.get("type").and_then(|v| v.as_str()) == Some("text") =>
                    {
                        item.get("text")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            Some(parts.join("\n"))
        }
        _ => None,
    }
}

fn thinking_prefix(body: &Value) -> Option<String> {
    match thinking_type(body)? {
        "enabled" => {
            let thinking = body.get("thinking")?;
            let budget = thinking
                .get("budget_tokens")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            Some(format!(
                "<thinking_mode>enabled</thinking_mode><max_thinking_length>{budget}</max_thinking_length>"
            ))
        }
        "adaptive" => {
            let effort = body
                .get("output_config")
                .and_then(|v| v.get("effort"))
                .and_then(|v| v.as_str())
                .unwrap_or("high");
            Some(format!(
                "<thinking_mode>adaptive</thinking_mode><thinking_effort>{effort}</thinking_effort>"
            ))
        }
        _ => None,
    }
}

fn thinking_type(body: &Value) -> Option<&str> {
    let thinking = body.get("thinking")?;
    thinking
        .get("type")
        .or_else(|| thinking.get("thinking_type"))
        .and_then(Value::as_str)
}

fn has_thinking_tags(content: &str) -> bool {
    content.contains("<thinking_mode>") || content.contains("<max_thinking_length>")
}

fn merge_user_messages(
    messages: &[&Value],
    model_id: &str,
    names: &mut KiroRequestToolNames,
) -> Result<Value, ProxyError> {
    let mut content_parts = Vec::new();
    let mut images = Vec::new();
    let mut tool_results = Vec::new();
    for msg in messages {
        let (content, msg_images, msg_tool_results) =
            parse_user_content(msg.get("content"), names, None)?;
        if !content.is_empty() {
            content_parts.push(content);
        }
        images.extend(msg_images);
        tool_results.extend(msg_tool_results);
    }
    Ok(history_user_message(
        content_parts.join("\n"),
        model_id,
        images,
        tool_results,
    ))
}

fn merge_assistant_messages(
    messages: &[&Value],
    tool_name_map: &mut HashMap<String, String>,
    tool_mode: ToolCompatibilityMode,
) -> Value {
    let mut content_parts = Vec::new();
    let mut tool_uses = Vec::new();
    for msg in messages {
        let (content, msg_tool_uses) =
            parse_assistant_content(msg.get("content"), tool_name_map, tool_mode);
        if !content.trim().is_empty() {
            content_parts.push(content);
        }
        tool_uses.extend(msg_tool_uses);
    }
    let content = if content_parts.is_empty() && !tool_uses.is_empty() {
        " ".to_string()
    } else {
        content_parts.join("\n\n")
    };
    let mut message = history_assistant_message(content, tool_uses);
    if let Some(reasoning) = history_reasoning_content(messages) {
        message["assistantResponseMessage"]["reasoningContent"] = reasoning;
    }
    message
}

fn history_user_message(
    content: String,
    model_id: &str,
    images: Vec<Value>,
    tool_results: Vec<Value>,
) -> Value {
    json!({
        "userInputMessage": {
            "userInputMessageContext": {
                "envState": env_state(),
                "toolResults": tool_results
            },
            "content": content,
            "modelId": model_id,
            "images": images,
            "origin": "AI_EDITOR"
        }
    })
}

fn history_assistant_message(content: String, tool_uses: Vec<Value>) -> Value {
    let mut message = json!({
        "assistantResponseMessage": {
            "content": content
        }
    });
    if !tool_uses.is_empty() {
        message["assistantResponseMessage"]["toolUses"] = Value::Array(tool_uses);
    }
    message
}

fn validate_tool_pairing(
    history: &[Value],
    tool_results: &[Value],
) -> (Vec<Value>, HashSet<String>) {
    let mut all_tool_use_ids = HashSet::new();
    let mut history_tool_result_ids = HashSet::new();

    for msg in history {
        if let Some(tool_uses) = msg
            .pointer("/assistantResponseMessage/toolUses")
            .and_then(Value::as_array)
        {
            for tool_use in tool_uses {
                if let Some(id) = tool_use.get("toolUseId").and_then(Value::as_str) {
                    all_tool_use_ids.insert(id.to_string());
                }
            }
        }
        if let Some(results) = msg
            .pointer("/userInputMessage/userInputMessageContext/toolResults")
            .and_then(Value::as_array)
        {
            for result in results {
                if let Some(id) = result.get("toolUseId").and_then(Value::as_str) {
                    history_tool_result_ids.insert(id.to_string());
                }
            }
        }
    }

    let mut unpaired: HashSet<String> = all_tool_use_ids
        .difference(&history_tool_result_ids)
        .cloned()
        .collect();
    let mut filtered = Vec::new();
    for result in tool_results {
        let Some(id) = result.get("toolUseId").and_then(Value::as_str) else {
            continue;
        };
        if unpaired.remove(id) {
            filtered.push(result.clone());
        }
    }
    (filtered, unpaired)
}

fn add_missing_history_tools(tools: &mut Vec<Value>, history: &[Value]) {
    let mut existing_names: HashSet<String> = tools
        .iter()
        .filter_map(|tool| {
            tool.pointer("/toolSpecification/name")
                .and_then(Value::as_str)
                .map(|name| name.to_ascii_lowercase())
        })
        .collect();
    let mut missing = Vec::new();

    for msg in history {
        let Some(tool_uses) = msg
            .pointer("/assistantResponseMessage/toolUses")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for tool_use in tool_uses {
            let Some(name) = tool_use.get("name").and_then(Value::as_str) else {
                continue;
            };
            if existing_names.insert(name.to_ascii_lowercase()) {
                missing.push(json!({
                    "toolSpecification": {
                        "name": name,
                        "description": name,
                        "inputSchema": {
                            "json": {
                                "type": "object",
                                "properties": {},
                                "required": [],
                                "additionalProperties": true
                            }
                        }
                    }
                }));
            }
        }
    }

    tools.extend(missing);
}

struct KiroRequestToolNames<'a> {
    product: CodeWhispererProduct,
    mode: ToolCompatibilityMode,
    mapped: &'a mut HashMap<String, String>,
}

impl KiroRequestToolNames<'_> {
    fn result_content(
        &mut self,
        content: Option<&Value>,
        declared: Option<&HashSet<String>>,
        images: &mut Vec<Value>,
    ) -> Result<Vec<Value>, ProxyError> {
        let Some(blocks) = content.and_then(Value::as_array) else {
            if content.is_some_and(|v| v["type"] == "tool_reference") {
                return Err(ProxyError::bad_request(
                    "tool_result tool_reference must be in a content array",
                ));
            }
            return Ok(vec![json!({"text": flatten_content_to_text(content)})]);
        };
        let mut result = Vec::new();
        let mut text = Vec::new();
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("tool_reference") => {
                    if self.product != CodeWhispererProduct::Kiro {
                        return Err(ProxyError::bad_request(
                            "Amazon Q does not support tool_result tool_reference",
                        ));
                    }
                    let name = block
                        .get("tool_name")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .ok_or_else(|| {
                            ProxyError::bad_request("tool_reference requires a non-empty tool_name")
                        })?;
                    if declared.is_some_and(|names| !names.contains(name)) {
                        return Err(ProxyError::bad_request(
                            "tool_reference requires a tool declared in the current request",
                        ));
                    }
                    if !text.is_empty() {
                        result.push(json!({"text": text.join("\n")}));
                        text.clear();
                    }
                    let mut reference = block.clone();
                    reference["tool_name"] = json!(map_tool_name(name, self.mapped, self.mode));
                    result.push(reference);
                }
                Some("image") => append_kiro_image(block, images),
                Some("text") => text.extend(block.get("text").and_then(Value::as_str)),
                _ => text.extend(block.as_str()),
            }
        }
        if !text.is_empty() || result.is_empty() {
            result.push(json!({"text":text.join("\n")}));
        }
        Ok(result)
    }
}

fn parse_user_content(
    content: Option<&Value>,
    names: &mut KiroRequestToolNames,
    declared: Option<&HashSet<String>>,
) -> Result<(String, Vec<Value>, Vec<Value>), ProxyError> {
    let mut text = String::new();
    let mut images = Vec::new();
    let mut tool_results = Vec::new();
    match content {
        Some(Value::String(s)) => text.push_str(s),
        Some(Value::Array(items)) => {
            for item in items {
                match item.get("type").and_then(|v| v.as_str()) {
                    Some("text") => {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(item.get("text").and_then(|v| v.as_str()).unwrap_or(""));
                    }
                    Some("image") => {
                        append_kiro_image(item, &mut images);
                    }
                    Some("tool_result") => {
                        let id = item
                            .get("tool_use_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let is_error = item
                            .get("is_error")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let content =
                            names.result_content(item.get("content"), declared, &mut images)?;
                        tool_results.push(json!({
                            "toolUseId": id,
                            "content": content,
                            "status": if is_error { "error" } else { "success" },
                            "isError": is_error
                        }));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    Ok((text, images, tool_results))
}

fn append_kiro_image(block: &Value, images: &mut Vec<Value>) {
    let Some(source) = block.get("source") else {
        return;
    };
    let Some(data) = source.get("data").and_then(Value::as_str) else {
        return;
    };
    let media = source
        .get("media_type")
        .and_then(Value::as_str)
        .unwrap_or("image/png");
    let format = match media.split('/').nth(1).unwrap_or("png") {
        "jpg" => "jpeg",
        value => value,
    };
    images.push(json!({"format": format, "source": {"bytes": data}}));
}

fn parse_assistant_content(
    content: Option<&Value>,
    tool_name_map: &mut HashMap<String, String>,
    tool_mode: ToolCompatibilityMode,
) -> (String, Vec<Value>) {
    let mut text = String::new();
    let mut tool_uses = Vec::new();
    match content {
        Some(Value::String(s)) => text.push_str(s),
        Some(Value::Array(items)) => {
            for item in items {
                match item.get("type").and_then(|v| v.as_str()) {
                    Some("text") => {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(item.get("text").and_then(|v| v.as_str()).unwrap_or(""));
                    }
                    Some("tool_use") => {
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let mapped_name = map_tool_name(name, tool_name_map, tool_mode);
                        let mut input = item.get("input").cloned().unwrap_or_else(|| json!({}));
                        if mapped_name != name
                            && tool_bridge::builtin_name(name, tool_mode).is_some()
                        {
                            input = tool_bridge::input_to_kiro(name, input);
                        }
                        tool_uses.push(json!({
                            "toolUseId": item.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                            "name": mapped_name,
                            "input": input
                        }));
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    let content = if text.is_empty()
        && (content.and_then(Value::as_array).is_some_and(|blocks| {
            blocks.iter().any(|block| {
                matches!(
                    block["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                )
            })
        }) || !tool_uses.is_empty())
    {
        " ".to_string()
    } else {
        text
    };
    (content, tool_uses)
}

fn flatten_content_to_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| {
                if v.get("type").and_then(|t| t.as_str()) == Some("text") {
                    v.get("text").and_then(|t| t.as_str()).map(str::to_string)
                } else {
                    v.as_str().map(str::to_string)
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(v) => v.to_string(),
        None => String::new(),
    }
}

#[derive(Debug, Clone)]
struct LeakedToolUse {
    name: String,
    input: Value,
}

#[derive(Default)]
struct ToolLeakFilter {
    carry: String,
    leaked_tools: Vec<LeakedToolUse>,
    literal_tool_use: LiteralToolUseFilter,
    schemas: HashMap<String, Value>,
    passthrough: bool,
}

impl ToolLeakFilter {
    fn with_registry(registry: &KiroToolNameRegistry) -> Self {
        Self {
            schemas: registry.schemas.clone(),
            ..Self::default()
        }
    }

    fn push_text(&mut self, text: &str, flush: bool) -> Vec<String> {
        let visible = self.literal_tool_use.push_text(text, flush);
        if self.passthrough || self.schemas.is_empty() {
            let visible = if self.carry.is_empty() {
                visible
            } else {
                self.carry.push_str(&visible);
                std::mem::take(&mut self.carry)
            };
            return (!visible.is_empty())
                .then_some(visible)
                .into_iter()
                .collect();
        }
        self.carry.push_str(&visible);
        let prefix = self.carry.trim_start();
        let candidate = ["<invoke name=\"", "<function_calls>"]
            .iter()
            .any(|opening| opening.starts_with(prefix) || prefix.starts_with(opening));
        if !candidate || self.carry.len() > 262_144 {
            self.passthrough = true;
            return vec![std::mem::take(&mut self.carry)];
        }
        if !flush {
            return Vec::new();
        }
        match parse_declared_invokes(&self.carry, &self.schemas) {
            Some(calls) => {
                self.leaked_tools = calls;
                self.carry.clear();
                Vec::new()
            }
            None => vec![std::mem::take(&mut self.carry)],
        }
    }

    fn native_tool(&mut self) -> Vec<String> {
        self.passthrough = true;
        self.leaked_tools.clear();
        (!self.carry.is_empty())
            .then(|| std::mem::take(&mut self.carry))
            .into_iter()
            .collect()
    }

    fn take_deduped(&mut self, seen_signatures: &mut HashSet<String>) -> Vec<LeakedToolUse> {
        self.leaked_tools
            .drain(..)
            .filter(|tool| seen_signatures.insert(tool_signature(&tool.name, &tool.input)))
            .collect()
    }

    fn retained_bytes(&self) -> usize {
        self.carry
            .capacity()
            .saturating_add(self.literal_tool_use.carry.capacity())
            .saturating_add(self.schemas.iter().fold(0_usize, |bytes, (name, schema)| {
                bytes
                    .saturating_add(name.capacity())
                    .saturating_add(retained_json_bytes(schema))
            }))
            .saturating_add(self.leaked_tools.iter().fold(0_usize, |bytes, tool| {
                bytes
                    .saturating_add(tool.name.capacity())
                    .saturating_add(retained_json_bytes(&tool.input))
            }))
    }
}

// Only a response consisting entirely of declared invocations is eligible.
// Explanations, code examples, incomplete XML and native-tool turns stay text.
fn parse_declared_invokes(
    text: &str,
    schemas: &HashMap<String, Value>,
) -> Option<Vec<LeakedToolUse>> {
    let mut rest = text.trim();
    if let Some(inner) = rest.strip_prefix("<function_calls>") {
        rest = inner.strip_suffix("</function_calls>")?.trim();
    }
    let mut calls = Vec::new();
    while !rest.is_empty() {
        let after = rest.strip_prefix("<invoke name=\"")?;
        let (name, after) = after.split_once("\">")?;
        let schema = schemas.get(name)?;
        let (parameters, next) = after.split_once("</invoke>")?;
        let mut parameters = parameters.trim();
        let mut input = serde_json::Map::new();
        while !parameters.is_empty() {
            let after = parameters.strip_prefix("<parameter name=\"")?;
            let (key, after) = after.split_once("\">")?;
            let (raw, next) = after.split_once("</parameter>")?;
            let value = if schema
                .pointer(&format!(
                    "/properties/{}/type",
                    key.replace('~', "~0").replace('/', "~1")
                ))
                .and_then(Value::as_str)
                == Some("string")
            {
                json!(xml_unescape(raw))
            } else {
                leaked_parameter_value(raw)
            };
            if input.insert(key.to_string(), value).is_some() {
                return None;
            }
            parameters = next.trim();
        }
        let input = Value::Object(input);
        crate::proxy::cursor::tool_schema::validate_tool_arguments(schema, &input).ok()?;
        calls.push(LeakedToolUse {
            name: name.to_string(),
            input,
        });
        rest = next.trim();
    }
    (!calls.is_empty()).then_some(calls)
}

const LITERAL_TOOL_USE_OPEN: &str = "<tool_use";
const LITERAL_TOOL_USE_CLOSE: &str = "</tool_use>";

#[derive(Default)]
struct LiteralToolUseFilter {
    carry: String,
    stripping: bool,
}

impl LiteralToolUseFilter {
    fn push_text(&mut self, text: &str, flush: bool) -> String {
        self.carry.push_str(text);
        let mut visible = String::new();
        loop {
            if self.stripping {
                if let Some(end) = self.carry.find(LITERAL_TOOL_USE_CLOSE) {
                    self.carry.drain(..end + LITERAL_TOOL_USE_CLOSE.len());
                    self.stripping = false;
                    continue;
                }
                if flush {
                    self.carry.clear();
                } else {
                    let keep = marker_suffix_len(&self.carry, LITERAL_TOOL_USE_CLOSE);
                    let discard_len = self.carry.len() - keep;
                    self.carry.drain(..discard_len);
                }
                return visible;
            }

            let Some(start) = self.carry.find(LITERAL_TOOL_USE_OPEN) else {
                let keep = if flush {
                    0
                } else {
                    marker_suffix_len(&self.carry, LITERAL_TOOL_USE_OPEN)
                };
                let emit_len = self.carry.len() - keep;
                visible.push_str(&self.carry[..emit_len]);
                self.carry.drain(..emit_len);
                return visible;
            };
            visible.push_str(&self.carry[..start]);
            self.carry.drain(..start);
            let after_open = &self.carry[LITERAL_TOOL_USE_OPEN.len()..];
            let Some(next) = after_open.chars().next() else {
                if flush {
                    self.carry.clear();
                }
                return visible;
            };
            if next != '>' && !next.is_whitespace() {
                visible.push_str(LITERAL_TOOL_USE_OPEN);
                self.carry.drain(..LITERAL_TOOL_USE_OPEN.len());
                continue;
            }
            if let Some(end) = self.carry.find('>') {
                self.carry.drain(..end + 1);
            } else {
                self.carry.clear();
            }
            self.stripping = true;
        }
    }
}

fn marker_suffix_len(value: &str, marker: &str) -> usize {
    let max = marker.len().saturating_sub(1).min(value.len());
    for len in (1..=max).rev() {
        if value.ends_with(&marker[..len]) {
            return len;
        }
    }
    0
}

fn leaked_parameter_value(raw: &str) -> Value {
    let decoded = xml_unescape(raw);
    let trimmed = decoded.trim();
    match trimmed {
        "true" => json!(true),
        "false" => json!(false),
        "null" => Value::Null,
        _ => {
            if let Ok(value) = trimmed.parse::<i64>() {
                json!(value)
            } else if let Ok(value) = trimmed.parse::<f64>() {
                if value.is_finite() {
                    json!(value)
                } else {
                    json!(decoded)
                }
            } else {
                json!(decoded)
            }
        }
    }
}

fn xml_unescape(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn tool_signature(name: &str, input: &Value) -> String {
    format!("{name}|{}", canonical_tool_input(input))
}

fn canonical_tool_input(input: &Value) -> String {
    serde_json::to_string(&canonical_prompt_cache_value(input)).unwrap_or_default()
}

fn canonical_prompt_cache_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut keys = object.keys().collect::<Vec<_>>();
            keys.sort_unstable();
            let mut canonical = serde_json::Map::new();
            for key in keys {
                if key != "cache_control" {
                    canonical.insert(key.clone(), canonical_prompt_cache_value(&object[key]));
                }
            }
            Value::Object(canonical)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(canonical_prompt_cache_value).collect())
        }
        _ => value.clone(),
    }
}

#[derive(Default)]
struct SseBuilder {
    timing: Option<ForwardTiming>,
    message_id: String,
    model: String,
    tool_name_registry: KiroToolNameRegistry,
    text_index: Option<i32>,
    text_stopped: bool,
    thinking_index: Option<i32>,
    thinking_stopped: bool,
    pending_thinking_signature: Option<String>,
    next_index: i32,
    tool_indices: HashMap<String, i32>,
    tool_names: HashMap<String, String>,
    tool_json: ToolJsonAccumulator,
    tool_errors: Vec<KiroToolJsonError>,
    seen_tool_signatures: HashSet<String>,
    streamed_tools: HashSet<String>,
    tool_leak_filter: ToolLeakFilter,
    thinking_parser: response::ThinkingParser,
    stop_reason: response::StopReason,
    structured_text: String,
    output_tokens: i32,
    usage: KiroUsageAccumulator,
}

impl SseBuilder {
    fn observed_sse(&self, event: &str, value: Value) -> Bytes {
        if let Some(timing) = &self.timing {
            timing.observe_anthropic_value(&value);
        }
        sse(event, value)
    }

    fn new(model: String, tool_name_map: HashMap<String, String>) -> Self {
        let context_window = context_window_size(&model);
        Self::new_with_registry(
            model,
            KiroToolNameRegistry::from_tool_name_map(&tool_name_map),
            context_window,
        )
    }

    fn new_with_context_window(
        model: String,
        tool_name_map: HashMap<String, String>,
        context_window: u64,
    ) -> Self {
        Self::new_with_registry(
            model,
            KiroToolNameRegistry::from_tool_name_map(&tool_name_map),
            context_window,
        )
    }

    fn new_with_registry(
        model: String,
        tool_name_registry: KiroToolNameRegistry,
        context_window: u64,
    ) -> Self {
        Self {
            message_id: next_message_id(),
            model,
            tool_leak_filter: ToolLeakFilter::with_registry(&tool_name_registry),
            tool_name_registry,
            usage: KiroUsageAccumulator::with_context_window(context_window),
            ..Default::default()
        }
    }

    fn initial(&self) -> Bytes {
        self.observed_sse(
            "message_start",
            json!({
                "type": "message_start",
                "message": {
                    "id": self.message_id,
                    "type": "message",
                    "role": "assistant",
                    "model": self.model,
                    "content": [],
                    "stop_reason": null,
                    "stop_sequence": null,
                    "usage": { "input_tokens": 0, "output_tokens": 0 }
                }
            }),
        )
    }

    fn assistant_delta(&mut self, text: &str) -> Vec<Bytes> {
        let mut out = Vec::new();
        if self.stop_reason.is_refusal() {
            return out;
        }
        for (is_thinking, text) in self.thinking_parser.push(text, false) {
            if is_thinking {
                out.extend(self.thinking_delta(&text));
            } else {
                for visible in self.tool_leak_filter.push_text(&text, false) {
                    out.extend(self.visible_assistant_delta(&visible));
                }
            }
        }
        out
    }

    fn visible_assistant_delta(&mut self, text: &str) -> Vec<Bytes> {
        if text.is_empty() {
            return Vec::new();
        }
        self.output_tokens += estimate_tokens(text);
        if self.tool_name_registry.structured_schema.is_some() {
            self.structured_text.push_str(text);
            if self.structured_text.len() <= structured::MAX_TEXT_BYTES {
                return Vec::new();
            }
            self.tool_name_registry.structured_schema = None;
            let held = std::mem::take(&mut self.structured_text);
            let tokens = self.output_tokens;
            let output = self.visible_assistant_delta(&held);
            self.output_tokens = tokens;
            return output;
        }
        let mut out = Vec::new();
        out.extend(self.stop_thinking_block());
        if self.text_stopped {
            self.text_index = None;
            self.text_stopped = false;
        }
        let index = if let Some(index) = self.text_index {
            index
        } else {
            let index = self.next_index;
            self.next_index += 1;
            self.text_index = Some(index);
            out.push(self.observed_sse(
                "content_block_start",
                json!({"type":"content_block_start","index":index,"content_block":{"type":"text","text":""}}),
            ));
            index
        };
        out.push(self.observed_sse(
            "content_block_delta",
            json!({"type":"content_block_delta","index":index,"delta":{"type":"text_delta","text":text}}),
        ));
        out
    }

    fn reasoning_delta(&mut self, payload: &Value) -> Vec<Bytes> {
        if self.stop_reason.is_refusal() {
            return Vec::new();
        }
        if let Some(signature) = reasoning_signature(payload) {
            self.pending_thinking_signature = Some(signature.to_string());
        }
        self.thinking_delta(reasoning_text(payload).unwrap_or(""))
    }

    fn redacted_thinking_block(&mut self, data: &str) -> Vec<Bytes> {
        if data.is_empty()
            || self.tool_name_registry.suppress_thinking
            || self.stop_reason.is_refusal()
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.text_index.is_some() && !self.text_stopped {
            self.text_stopped = true;
            let index = self.text_index.unwrap_or(0);
            out.push(self.observed_sse(
                "content_block_stop",
                json!({"type":"content_block_stop","index":index}),
            ));
        }
        out.extend(self.stop_thinking_block());
        let index = self.next_index;
        self.next_index += 1;
        out.push(self.observed_sse(
            "content_block_start",
            json!({"type":"content_block_start","index":index,"content_block":{"type":"redacted_thinking","data":data}}),
        ));
        out.push(self.observed_sse(
            "content_block_stop",
            json!({"type":"content_block_stop","index":index}),
        ));
        out
    }

    fn thinking_delta(&mut self, text: &str) -> Vec<Bytes> {
        if text.is_empty() {
            return Vec::new();
        }
        self.output_tokens += estimate_tokens(text);
        if self.tool_name_registry.suppress_thinking || self.stop_reason.is_refusal() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.text_index.is_some() && !self.text_stopped {
            self.text_stopped = true;
            if let Some(index) = self.text_index {
                out.push(self.observed_sse(
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":index}),
                ));
            }
        }
        if self.thinking_stopped {
            self.thinking_index = None;
            self.thinking_stopped = false;
        }
        let index = if let Some(index) = self.thinking_index {
            index
        } else {
            let index = self.next_index;
            self.next_index += 1;
            self.thinking_index = Some(index);
            out.push(self.observed_sse(
                "content_block_start",
                json!({"type":"content_block_start","index":index,"content_block":{"type":"thinking","thinking":""}}),
            ));
            index
        };
        out.push(self.observed_sse(
            "content_block_delta",
            json!({"type":"content_block_delta","index":index,"delta":{"type":"thinking_delta","thinking":text}}),
        ));
        out
    }

    fn tool_delta(
        &mut self,
        id: &str,
        name: &str,
        input: &str,
        stop: bool,
    ) -> Result<Vec<Bytes>, KiroToolJsonError> {
        if self.stop_reason.is_refusal() {
            return Ok(Vec::new());
        }
        if self.tool_name_registry.tools_disabled {
            return Err(kiro_wire_contract_error(
                "Kiro returned a tool call while tools are disabled",
            ));
        }
        let mut out = Vec::new();
        for held in self.tool_leak_filter.native_tool() {
            out.extend(self.visible_assistant_delta(&held));
        }
        let completed = match self
            .tool_json
            .push(id, name, input, stop, &self.tool_name_registry)
        {
            Ok(completed) => completed,
            Err(error @ KiroToolJsonError::Wire { .. }) => return Err(error),
            Err(error) => {
                self.tool_json.reject(&error);
                if self.streamed_tools.contains(id) {
                    return Err(error);
                }
                self.tool_errors.push(error);
                return Ok(out);
            }
        };
        let upstream_name = self
            .tool_json
            .pending
            .get(id)
            .map(|(name, _)| name.as_str())
            .or_else(|| completed.as_ref().map(|(_, name, _, _)| name.as_str()))
            .unwrap_or(name);
        if self.tool_name_registry.incremental_tools
            && !upstream_name.is_empty()
            && !self.tool_name_registry.needs_input_rewrite(upstream_name)
        {
            let client_name = self.tool_name_registry.resolve(upstream_name)?;
            let started = self.streamed_tools.contains(id);
            let fragment = if started {
                input.to_string()
            } else if let Some((_, buffered)) = self.tool_json.pending.get(id) {
                buffered.clone()
            } else {
                completed
                    .as_ref()
                    .map(|(_, _, _, input)| input.to_string())
                    .unwrap_or_default()
            };
            if !fragment.is_empty() {
                out.extend(self.start_tool_events(id, &client_name));
                self.streamed_tools.insert(id.to_string());
                let index = self.tool_indices[id];
                out.push(self.observed_sse(
                    "content_block_delta",
                    json!({
                        "type":"content_block_delta","index":index,
                        "delta":{"type":"input_json_delta","partial_json":fragment}
                    }),
                ));
            }
        }
        if let Some((id, upstream_name, client_name, parsed)) = completed {
            out.extend(self.completed_tool_events(id, upstream_name, client_name, parsed)?);
        }
        Ok(out)
    }

    fn start_tool_events(&mut self, id: &str, name: &str) -> Vec<Bytes> {
        if self.tool_indices.contains_key(id) {
            return Vec::new();
        }
        let mut out = self.stop_thinking_block();
        if let Some(index) = self.text_index.filter(|_| !self.text_stopped) {
            self.text_stopped = true;
            out.push(self.observed_sse(
                "content_block_stop",
                json!({"type":"content_block_stop","index":index}),
            ));
        }
        let index = self.next_index;
        self.next_index += 1;
        self.tool_indices.insert(id.to_string(), index);
        self.tool_names.insert(id.to_string(), name.to_string());
        out.push(self.observed_sse(
            "content_block_start",
            json!({"type":"content_block_start","index":index,
            "content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}),
        ));
        out
    }

    fn completed_tool_events(
        &mut self,
        id: String,
        kiro_name: String,
        name: String,
        parsed_input: Value,
    ) -> Result<Vec<Bytes>, KiroToolJsonError> {
        let parsed_input = self
            .tool_name_registry
            .restore_input(&kiro_name, parsed_input);
        let mut out = self.start_tool_events(&id, &name);
        let index = self.tool_indices[&id];
        let input =
            serde_json::to_string(&parsed_input).map_err(|error| KiroToolJsonError::Invalid {
                tool_use_id: id.clone(),
                name: name.clone(),
                message: error.to_string(),
            })?;
        if input != "{}" && !self.streamed_tools.contains(&id) {
            out.push(self.observed_sse(
                "content_block_delta",
                json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":input}}),
            ));
        }
        self.output_tokens += estimate_tokens(&name) + estimate_tokens(&input);
        self.seen_tool_signatures
            .insert(tool_signature(&name, &parsed_input));
        out.push(self.observed_sse(
            "content_block_stop",
            json!({"type":"content_block_stop","index":index}),
        ));
        Ok(out)
    }

    fn finish_events(&mut self) -> Result<Vec<Bytes>, KiroToolJsonError> {
        let recovered = self.tool_json.finish(&self.tool_name_registry)?;
        let mut events = Vec::new();
        for (id, kiro_name, name, input) in recovered {
            events.extend(self.completed_tool_events(id, kiro_name, name, input)?);
        }
        events.extend(self.final_events());
        if self.next_index == 0 && !self.tool_errors.is_empty() && !self.stop_reason.is_refusal() {
            return Err(self.tool_errors.remove(0));
        }
        Ok(events)
    }

    fn final_events(&mut self) -> Vec<Bytes> {
        let mut out = Vec::new();
        for (is_thinking, text) in self.thinking_parser.push("", true) {
            if is_thinking {
                out.extend(self.thinking_delta(&text));
            } else {
                for visible in self.tool_leak_filter.push_text(&text, false) {
                    out.extend(self.visible_assistant_delta(&visible));
                }
            }
        }
        for visible in self.tool_leak_filter.push_text("", true) {
            out.extend(self.visible_assistant_delta(&visible));
        }
        for leaked in self
            .tool_leak_filter
            .take_deduped(&mut self.seen_tool_signatures)
        {
            out.extend(self.stop_thinking_block());
            if self.text_index.is_some() && !self.text_stopped {
                self.text_stopped = true;
                let index = self.text_index.unwrap_or(0);
                out.push(self.observed_sse(
                    "content_block_stop",
                    json!({"type":"content_block_stop","index":index}),
                ));
            }
            let index = self.next_index;
            self.next_index += 1;
            let id = format!(
                "toolleakfix_{}_{}",
                unix_timestamp_secs(),
                self.tool_indices.len() + 1
            );
            self.tool_indices.insert(id.clone(), index);
            out.push(self.observed_sse(
                "content_block_start",
                json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":id,"name":self.tool_name_registry.resolve(&leaked.name).unwrap_or_else(|_| leaked.name.clone()),"input":{}}}),
            ));
            let input = self
                .tool_name_registry
                .restore_input(&leaked.name, leaked.input);
            let input = serde_json::to_string(&input).unwrap_or_else(|_| "{}".to_string());
            if input != "{}" {
                out.push(self.observed_sse(
                    "content_block_delta",
                    json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":input}}),
                ));
            }
            out.push(self.observed_sse(
                "content_block_stop",
                json!({"type":"content_block_stop","index":index}),
            ));
        }
        if let Some(schema) = self.tool_name_registry.structured_schema.take() {
            let original = std::mem::take(&mut self.structured_text);
            let value = if self.tool_indices.is_empty() && !self.stop_reason.is_refusal() {
                structured::extract(&original, &schema).unwrap_or(original)
            } else {
                original
            };
            let tokens = self.output_tokens;
            out.extend(self.visible_assistant_delta(&value));
            self.output_tokens = tokens;
        }
        out.extend(self.stop_thinking_block());
        if self.text_index.is_some() && !self.text_stopped {
            self.text_stopped = true;
            let index = self.text_index.unwrap_or(0);
            out.push(self.observed_sse(
                "content_block_stop",
                json!({"type":"content_block_stop","index":index}),
            ));
        }
        let stop_reason = self.stop_reason.finish(!self.tool_indices.is_empty());
        let usage = self.usage.final_usage(self.output_tokens);
        let mut usage_json = json!({
            "input_tokens":usage.input_tokens,
            "output_tokens":usage.output_tokens,
            "cache_read_input_tokens":usage.cache_read_tokens,
            "cache_creation_input_tokens":usage.cache_creation_tokens
        });
        usage.apply_metering_fields(&mut usage_json);
        out.push(self.observed_sse(
            "message_delta",
            json!({
                "type":"message_delta",
                "delta":{"stop_reason":stop_reason,"stop_sequence":self.stop_reason.sequence()},
                "usage":usage_json
            }),
        ));
        out.push(self.observed_sse("message_stop", json!({"type":"message_stop"})));
        out
    }

    fn usage_event(&mut self, event_type: &str, payload: &Value) {
        self.usage.apply_event(event_type, payload);
        if matches!(event_type, "metadataEvent" | "messageMetadataEvent") {
            self.stop_reason.observe(payload);
        }
    }

    fn set_prompt_cache_usage(&mut self, usage: KiroPromptCacheUsage) {
        self.usage.set_prompt_cache_usage(usage);
    }

    fn retained_bytes(&self) -> usize {
        fn string_map_bytes<T>(map: &HashMap<String, T>) -> usize {
            map.capacity()
                .saturating_mul(
                    std::mem::size_of::<(String, T)>()
                        .saturating_add(std::mem::size_of::<usize>() * 2),
                )
                .saturating_add(map.keys().map(String::capacity).sum::<usize>())
        }

        self.message_id
            .capacity()
            .saturating_add(self.model.capacity())
            .saturating_add(self.tool_name_registry.retained_bytes())
            .saturating_add(
                self.pending_thinking_signature
                    .as_ref()
                    .map_or(0, String::capacity),
            )
            .saturating_add(string_map_bytes(&self.tool_indices))
            .saturating_add(
                string_map_bytes(&self.tool_names).saturating_add(
                    self.tool_names
                        .values()
                        .map(String::capacity)
                        .sum::<usize>(),
                ),
            )
            .saturating_add(self.tool_json.retained_bytes())
            .saturating_add(
                self.tool_errors
                    .capacity()
                    .saturating_mul(std::mem::size_of::<KiroToolJsonError>())
                    .saturating_add(
                        self.tool_errors
                            .iter()
                            .map(KiroToolJsonError::retained_bytes)
                            .sum::<usize>(),
                    ),
            )
            .saturating_add(
                self.seen_tool_signatures
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<String>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(
                        self.seen_tool_signatures
                            .iter()
                            .map(String::capacity)
                            .sum::<usize>(),
                    ),
            )
            .saturating_add(
                self.streamed_tools
                    .iter()
                    .map(String::capacity)
                    .sum::<usize>(),
            )
            .saturating_add(self.tool_leak_filter.retained_bytes())
            .saturating_add(self.usage.retained_bytes())
            .saturating_add(self.structured_text.capacity())
            .saturating_add(self.thinking_parser.retained_bytes())
            .saturating_add(self.stop_reason.retained_bytes())
    }

    fn stop_thinking_block(&mut self) -> Vec<Bytes> {
        if self.thinking_index.is_none() || self.thinking_stopped {
            return Vec::new();
        }
        self.thinking_stopped = true;
        let index = self.thinking_index.unwrap_or(0);
        let signature = self
            .pending_thinking_signature
            .take()
            .unwrap_or_else(|| THINKING_SIGNATURE_FALLBACK.to_string());
        vec![
            self.observed_sse(
                "content_block_delta",
                json!({
                    "type":"content_block_delta",
                    "index":index,
                    "delta":{
                        "type":"signature_delta",
                        "signature":signature
                    }
                }),
            ),
            self.observed_sse(
                "content_block_stop",
                json!({"type":"content_block_stop","index":index}),
            ),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KiroToolJsonError {
    Invalid {
        tool_use_id: String,
        name: String,
        message: String,
    },
    Incomplete {
        tool_use_id: String,
        name: String,
        bytes: usize,
    },
    Limit {
        tool_use_id: String,
        name: String,
        bytes: usize,
        max: usize,
    },
    Wire {
        code: &'static str,
        message: String,
    },
}

impl KiroToolJsonError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Invalid { .. } => "TOOL_JSON_INVALID",
            Self::Incomplete { .. } => "TOOL_JSON_INCOMPLETE",
            Self::Limit { .. } => "TOOL_JSON_LIMIT",
            Self::Wire { code, .. } => code,
        }
    }

    fn retained_bytes(&self) -> usize {
        match self {
            Self::Invalid {
                tool_use_id,
                name,
                message,
            } => tool_use_id
                .capacity()
                .saturating_add(name.capacity())
                .saturating_add(message.capacity()),
            Self::Incomplete {
                tool_use_id, name, ..
            }
            | Self::Limit {
                tool_use_id, name, ..
            } => tool_use_id.capacity().saturating_add(name.capacity()),
            Self::Wire { message, .. } => message.capacity(),
        }
    }
}

impl std::fmt::Display for KiroToolJsonError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid { .. } => formatter.write_str("upstream returned invalid tool JSON"),
            Self::Incomplete { bytes, .. } => write!(
                formatter,
                "upstream ended before completing tool JSON input; buffered {bytes} bytes"
            ),
            Self::Limit {
                tool_use_id: _,
                name: _,
                bytes,
                max,
            } => write!(
                formatter,
                "upstream tool JSON input reached {bytes} bytes; limit is {max} bytes"
            ),
            Self::Wire { message, .. } => formatter.write_str(message),
        }
    }
}

impl std::error::Error for KiroToolJsonError {}

impl From<wire::WireError> for KiroToolJsonError {
    fn from(error: wire::WireError) -> Self {
        let code = error.code();
        // AWS diagnostics, event names, and header names are untrusted. They
        // may echo request credentials, so never put them on the client rail.
        let message = match &error {
            wire::WireError::Upstream { .. } => "Kiro upstream stream error".to_string(),
            wire::WireError::InvalidEventPayload { .. } => {
                "Kiro EventStream payload is invalid".to_string()
            }
            wire::WireError::DuplicateHeader(_) => {
                "Kiro EventStream has a duplicate header".to_string()
            }
            _ => error.to_string(),
        };
        Self::Wire { code, message }
    }
}

struct ToolJsonAccumulator {
    pending: HashMap<String, (String, String)>,
    rejected: HashSet<String>,
    completed: HashSet<String>,
    buffered_bytes: usize,
    max_buffered_bytes: usize,
}

impl Default for ToolJsonAccumulator {
    fn default() -> Self {
        Self {
            pending: HashMap::new(),
            rejected: HashSet::new(),
            completed: HashSet::new(),
            buffered_bytes: 0,
            max_buffered_bytes: MAX_TOOL_JSON_BYTES,
        }
    }
}

impl ToolJsonAccumulator {
    #[cfg(test)]
    fn with_max_buffered_bytes(max_buffered_bytes: usize) -> Self {
        Self {
            max_buffered_bytes,
            ..Self::default()
        }
    }

    fn push(
        &mut self,
        tool_use_id: &str,
        name: &str,
        input: &str,
        stop: bool,
        tool_name_registry: &KiroToolNameRegistry,
    ) -> Result<Option<(String, String, String, Value)>, KiroToolJsonError> {
        if self.completed.contains(tool_use_id) {
            return Err(kiro_wire_contract_error(
                "Kiro toolUseEvent reused a completed toolUseId",
            ));
        }
        if self.rejected.contains(tool_use_id) {
            return Ok(None);
        }
        if self.pending.get(tool_use_id).is_some_and(|(existing, _)| {
            !existing.is_empty() && !name.is_empty() && existing != name
        }) {
            return Err(kiro_wire_contract_error(
                "Kiro toolUseEvent changed the name for a toolUseId",
            ));
        }
        let buffered_bytes = self.buffered_bytes.saturating_add(input.len());
        if buffered_bytes > self.max_buffered_bytes {
            return Err(KiroToolJsonError::Limit {
                tool_use_id: tool_use_id.to_string(),
                name: name.to_string(),
                bytes: buffered_bytes,
                max: self.max_buffered_bytes,
            });
        }
        let entry = self
            .pending
            .entry(tool_use_id.to_string())
            .or_insert_with(|| (name.to_string(), String::new()));
        if entry.0.is_empty() {
            entry.0 = name.to_string();
        }
        entry.1.push_str(input);
        self.buffered_bytes = buffered_bytes;
        if !stop {
            return Ok(None);
        }

        let (kiro_name, input) = self
            .pending
            .remove(tool_use_id)
            .unwrap_or_else(|| (name.to_string(), input.to_string()));
        self.buffered_bytes = self.buffered_bytes.saturating_sub(input.len());
        if kiro_name.trim().is_empty() {
            return Err(kiro_wire_contract_error(
                "Kiro toolUseEvent completed without a tool name",
            ));
        }
        let original_name = original_tool_name(&kiro_name, tool_name_registry)?;
        let parsed = if input.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&input).map_err(|error| KiroToolJsonError::Invalid {
                tool_use_id: tool_use_id.to_string(),
                name: kiro_name.clone(),
                message: error.to_string(),
            })?
        };
        self.completed.insert(tool_use_id.to_string());
        Ok(Some((
            tool_use_id.to_string(),
            kiro_name.clone(),
            original_name,
            parsed,
        )))
    }

    fn reject(&mut self, error: &KiroToolJsonError) {
        let tool_use_id = match error {
            KiroToolJsonError::Invalid { tool_use_id, .. }
            | KiroToolJsonError::Incomplete { tool_use_id, .. }
            | KiroToolJsonError::Limit { tool_use_id, .. } => tool_use_id,
            KiroToolJsonError::Wire { .. } => return,
        };
        if let Some((_, input)) = self.pending.remove(tool_use_id) {
            self.buffered_bytes = self.buffered_bytes.saturating_sub(input.len());
        }
        self.rejected.insert(tool_use_id.clone());
    }

    fn finish(
        &mut self,
        tool_name_registry: &KiroToolNameRegistry,
    ) -> Result<Vec<(String, String, String, Value)>, KiroToolJsonError> {
        let pending = std::mem::take(&mut self.pending);
        self.buffered_bytes = 0;
        if let Some((tool_use_id, (name, input))) = pending
            .iter()
            .filter(|(_, (_, input))| !input.trim().is_empty())
            .max_by_key(|(_, (_, input))| input.len())
        {
            return Err(KiroToolJsonError::Incomplete {
                tool_use_id: tool_use_id.clone(),
                name: name.clone(),
                bytes: input.len(),
            });
        }
        let mut recovered = pending.into_iter().collect::<Vec<_>>();
        recovered.sort_by(|left, right| left.0.cmp(&right.0));
        recovered
            .into_iter()
            .map(|(tool_use_id, (kiro_name, _))| {
                if kiro_name.trim().is_empty() {
                    return Err(kiro_wire_contract_error(
                        "Kiro toolUseEvent completed without a tool name",
                    ));
                }
                let original_name = original_tool_name(&kiro_name, tool_name_registry)?;
                Ok((tool_use_id, kiro_name, original_name, json!({})))
            })
            .collect()
    }

    fn retained_bytes(&self) -> usize {
        self.pending
            .capacity()
            .saturating_mul(
                std::mem::size_of::<(String, (String, String))>()
                    .saturating_add(std::mem::size_of::<usize>() * 2),
            )
            .saturating_add(self.pending.iter().fold(
                0_usize,
                |bytes, (tool_use_id, (name, input))| {
                    bytes
                        .saturating_add(tool_use_id.capacity())
                        .saturating_add(name.capacity())
                        .saturating_add(input.capacity())
                },
            ))
            .saturating_add(
                self.rejected
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<String>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(self.rejected.iter().map(String::capacity).sum::<usize>()),
            )
            .saturating_add(
                self.completed
                    .capacity()
                    .saturating_mul(
                        std::mem::size_of::<String>()
                            .saturating_add(std::mem::size_of::<usize>() * 2),
                    )
                    .saturating_add(self.completed.iter().map(String::capacity).sum::<usize>()),
            )
    }
}

const REQUEST_MEMORY_STREAM_ERROR_PREFIX: &str = "[CC_REQUEST_MEMORY_EXHAUSTED] ";

fn request_memory_stream_error(error: RequestMemoryError) -> std::io::Error {
    let error = error.into_proxy_error();
    std::io::Error::other(format!(
        "{REQUEST_MEMORY_STREAM_ERROR_PREFIX}{}",
        error.client_message()
    ))
}

pub(crate) fn is_request_memory_stream_error(error: &std::io::Error) -> bool {
    error
        .to_string()
        .starts_with(REQUEST_MEMORY_STREAM_ERROR_PREFIX)
}

struct KiroStreamMemory {
    budget: RequestMemoryBudget,
    transport: RequestMemoryReservation,
    retained: RequestMemoryReservation,
    semantic: RequestMemoryReservation,
}

impl KiroStreamMemory {
    fn new(
        budget: RequestMemoryBudget,
        decoder: &wire::EventStreamDecoder,
        builder: &SseBuilder,
    ) -> Result<Self, std::io::Error> {
        let transport = budget
            .reserve(
                RequestMemoryComponent::TransportPending,
                decoder.retained_bytes(),
            )
            .map_err(request_memory_stream_error)?;
        let retained = budget
            .reserve(
                RequestMemoryComponent::StreamRetainedState,
                builder.retained_bytes(),
            )
            .map_err(request_memory_stream_error)?;
        let semantic = budget
            .reserve(RequestMemoryComponent::SemanticPrelude, 0)
            .map_err(request_memory_stream_error)?;
        Ok(Self {
            budget,
            transport,
            retained,
            semantic,
        })
    }

    fn preflight_feed(
        &self,
        decoder: &wire::EventStreamDecoder,
        incoming_bytes: usize,
    ) -> Result<(), std::io::Error> {
        self.transport
            .resize(
                decoder
                    .retained_bytes()
                    .saturating_add(incoming_bytes.saturating_mul(3)),
            )
            .map_err(request_memory_stream_error)
    }

    fn preflight_finish(&self, decoder: &wire::EventStreamDecoder) -> Result<(), std::io::Error> {
        self.transport
            .resize(decoder.retained_bytes().saturating_mul(2))
            .map_err(request_memory_stream_error)
    }

    fn after_decode(
        &self,
        decoder: &wire::EventStreamDecoder,
        incoming_bytes: usize,
        frames: &[wire::Frame],
    ) -> Result<(), std::io::Error> {
        let frames = frames.iter().fold(0_usize, |bytes, frame| {
            bytes.saturating_add(frame.retained_bytes())
        });
        self.transport
            .resize(
                decoder
                    .retained_bytes()
                    .saturating_add(incoming_bytes)
                    .saturating_add(frames),
            )
            .map_err(request_memory_stream_error)
    }

    fn preflight_event(&self, frame: &wire::Frame) -> Result<(), std::io::Error> {
        self.semantic
            .resize(frame.retained_bytes().saturating_mul(4))
            .map_err(request_memory_stream_error)
    }

    fn after_event(&self, builder: &SseBuilder) -> Result<(), std::io::Error> {
        self.retained
            .resize(builder.retained_bytes())
            .map_err(request_memory_stream_error)?;
        self.semantic.resize(0).map_err(request_memory_stream_error)
    }

    fn preflight_builder_finish(&self, builder: &SseBuilder) -> Result<(), std::io::Error> {
        self.semantic
            .resize(builder.retained_bytes().saturating_mul(2))
            .map_err(request_memory_stream_error)
    }

    fn release_decoded_frames(
        &self,
        decoder: &wire::EventStreamDecoder,
    ) -> Result<(), std::io::Error> {
        self.transport
            .resize(decoder.retained_bytes())
            .map_err(request_memory_stream_error)
    }

    fn retain_output(&self, bytes: Bytes) -> Result<Bytes, std::io::Error> {
        self.budget
            .retain_bytes(RequestMemoryComponent::NormalizedEvent, bytes)
            .map_err(request_memory_stream_error)
    }
}

fn compute_kiro_prompt_cache_usage_with_memory(
    body: &Value,
    cache_namespace: &str,
    request_memory: Option<&RequestMemoryBudget>,
) -> Result<KiroPromptCacheUsage, std::io::Error> {
    let working_memory = request_memory
        .map(|budget| {
            budget.reserve(
                RequestMemoryComponent::SemanticPrelude,
                retained_json_bytes(body).saturating_mul(2),
            )
        })
        .transpose()
        .map_err(request_memory_stream_error)?;
    let usage = compute_kiro_prompt_cache_usage(body, cache_namespace);
    drop(working_memory);
    Ok(usage)
}

pub(crate) fn kiro_event_stream_to_claude_sse(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_map: HashMap<String, String>,
    request_body: &Value,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    kiro_event_stream_to_claude_sse_scoped(stream, model, tool_name_map, request_body, "legacy")
}

pub(crate) fn kiro_event_stream_to_claude_sse_scoped(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_map: HashMap<String, String>,
    request_body: &Value,
    cache_namespace: &str,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    kiro_event_stream_to_claude_sse_scoped_with_timeouts(
        stream,
        model,
        tool_name_map,
        request_body,
        cache_namespace,
        None,
        None,
    )
}

pub(crate) fn kiro_event_stream_to_claude_sse_scoped_with_timeouts(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_map: HashMap<String, String>,
    request_body: &Value,
    cache_namespace: &str,
    first_frame_deadline: Option<tokio::time::Instant>,
    idle_timeout: Option<Duration>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    let context_window = context_window_size(&model);
    let tool_name_registry = KiroToolNameRegistry::from_tool_name_map(&tool_name_map);
    kiro_event_stream_to_claude_sse_scoped_with_timeouts_and_context_window(
        stream,
        model,
        tool_name_registry,
        request_body,
        cache_namespace,
        first_frame_deadline,
        idle_timeout,
        context_window,
    )
}

#[allow(clippy::too_many_arguments)] // Keeps the stream contract and its timeout/context bounds explicit.
pub(crate) fn kiro_event_stream_to_claude_sse_scoped_with_timeouts_and_context_window(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_registry: KiroToolNameRegistry,
    request_body: &Value,
    cache_namespace: &str,
    first_frame_deadline: Option<tokio::time::Instant>,
    idle_timeout: Option<Duration>,
    context_window: u64,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    kiro_event_stream_to_claude_sse_with_request_memory(
        stream,
        model,
        tool_name_registry,
        request_body,
        cache_namespace,
        first_frame_deadline,
        idle_timeout,
        context_window,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn kiro_event_stream_to_claude_sse_with_request_memory(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_registry: KiroToolNameRegistry,
    request_body: &Value,
    cache_namespace: &str,
    first_frame_deadline: Option<tokio::time::Instant>,
    idle_timeout: Option<Duration>,
    context_window: u64,
    request_memory: Option<RequestMemoryBudget>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    let prompt_cache_usage = compute_kiro_prompt_cache_usage_with_memory(
        request_body,
        cache_namespace,
        request_memory.as_ref(),
    );
    let mut tool_name_registry = tool_name_registry;
    tool_name_registry.configure_response(request_body);
    kiro_event_stream_to_anthropic_sse(
        stream,
        model,
        tool_name_registry,
        prompt_cache_usage,
        first_frame_deadline,
        idle_timeout,
        context_window,
        request_memory,
    )
}

#[allow(clippy::too_many_arguments)]
fn kiro_event_stream_to_anthropic_sse(
    stream: impl Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    model: String,
    tool_name_registry: KiroToolNameRegistry,
    prompt_cache_usage: Result<KiroPromptCacheUsage, std::io::Error>,
    first_frame_deadline: Option<tokio::time::Instant>,
    idle_timeout: Option<Duration>,
    context_window: u64,
    request_memory: Option<RequestMemoryBudget>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    async_stream::stream! {
        let prompt_cache_usage = prompt_cache_usage?;
        let timing = request_memory.as_ref().and_then(RequestMemoryBudget::timing);
        let mut decoder = wire::EventStreamDecoder::strict();
        let mut builder = SseBuilder::new_with_registry(model, tool_name_registry, context_window);
        builder.set_prompt_cache_usage(prompt_cache_usage);
        builder.timing = timing.clone();
        let stream_memory = request_memory
            .map(|budget| KiroStreamMemory::new(budget, &decoder, &builder))
            .transpose()?;
        let initial = builder.initial();
        let initial = match stream_memory.as_ref() {
            Some(memory) => memory.retain_output(initial)?,
            None => initial,
        };
        yield Ok(initial);
        tokio::pin!(stream);
        let mut read_deadline = first_frame_deadline;
        let mut saw_complete_frame = false;
        let mut saw_end = false;
        loop {
            let read_wait = timing.as_ref().map(|timing| timing.wait(WaitKind::UpstreamRead));
            let next = if let Some(deadline) = read_deadline {
                tokio::select! {
                    biased;
                    _ = tokio::time::sleep_until(deadline) => {
                        Err(kiro_event_stream_timeout(saw_complete_frame))
                    }
                    next = stream.next() => Ok(next),
                }
            } else {
                Ok(stream.next().await)
            }?;
            drop(read_wait);
            let Some(chunk) = next else {
                break;
            };
            let chunk = chunk.map_err(|e| std::io::Error::other(e.to_string()))?;
            if let Some(memory) = stream_memory.as_ref() {
                memory.preflight_feed(&decoder, chunk.len())?;
            }
            let frames = decoder
                .feed(&chunk)
                .map_err(|error| kiro_stream_io_error(error.into()))?;
            if let Some(memory) = stream_memory.as_ref() {
                memory.after_decode(&decoder, chunk.len(), &frames)?;
            }
            if !frames.is_empty() {
                saw_complete_frame = true;
                read_deadline = idle_timeout.map(|timeout| tokio::time::Instant::now() + timeout);
            }
            for frame in frames {
                if let Some(memory) = stream_memory.as_ref() {
                    memory.preflight_event(&frame)?;
                }
                if saw_end {
                    Err(kiro_stream_io_error(kiro_wire_contract_error(
                        "Kiro EventStream contained a frame after endEvent",
                    )))?;
                }
                let event = wire::parse_event(frame)
                    .map_err(|error| kiro_stream_io_error(error.into()))?;
                let output = if matches!(&event, wire::Event::End) {
                    saw_end = true;
                    if let Some(timing) = &timing { timing.observe_terminal(TimingResult::Complete); }
                    Vec::new()
                } else {
                    process_event_to_sse(&mut builder, event).map_err(kiro_stream_io_error)?
                };
                if let Some(memory) = stream_memory.as_ref() {
                    memory.after_event(&builder)?;
                }
                for bytes in output {
                    let bytes = match stream_memory.as_ref() {
                        Some(memory) => memory.retain_output(bytes)?,
                        None => bytes,
                    };
                    yield Ok(bytes);
                }
            }
            if let Some(memory) = stream_memory.as_ref() {
                memory.release_decoded_frames(&decoder)?;
            }
        }
        if let Some(memory) = stream_memory.as_ref() {
            memory.preflight_finish(&decoder)?;
        }
        let trailing_frames = decoder
            .finish()
            .map_err(|error| kiro_stream_io_error(error.into()))?;
        if let Some(memory) = stream_memory.as_ref() {
            memory.after_decode(&decoder, 0, &trailing_frames)?;
        }
        for frame in trailing_frames {
            if let Some(memory) = stream_memory.as_ref() {
                memory.preflight_event(&frame)?;
            }
            if saw_end {
                Err(kiro_stream_io_error(kiro_wire_contract_error(
                    "Kiro EventStream contained a frame after endEvent",
                )))?;
            }
            let event = wire::parse_event(frame)
                .map_err(|error| kiro_stream_io_error(error.into()))?;
            let output = if matches!(&event, wire::Event::End) {
                saw_end = true;
                if let Some(timing) = &timing { timing.observe_terminal(TimingResult::Complete); }
                Vec::new()
            } else {
                process_event_to_sse(&mut builder, event).map_err(kiro_stream_io_error)?
            };
            if let Some(memory) = stream_memory.as_ref() {
                memory.after_event(&builder)?;
            }
            for bytes in output {
                let bytes = match stream_memory.as_ref() {
                    Some(memory) => memory.retain_output(bytes)?,
                    None => bytes,
                };
                yield Ok(bytes);
            }
        }
        if let Some(memory) = stream_memory.as_ref() {
            memory.release_decoded_frames(&decoder)?;
        }
        if !saw_end && !(builder.tool_name_registry.allow_clean_eof
            && (builder.next_index > 0 || builder.output_tokens > 0 || !builder.tool_json.pending.is_empty())) {
            Err(kiro_stream_io_error(kiro_wire_contract_error(
                "Kiro EventStream ended before endEvent",
            )))?;
        }
        if let Some(memory) = stream_memory.as_ref() {
            memory.preflight_builder_finish(&builder)?;
        }
        let final_events = builder
            .finish_events()
            .map_err(kiro_stream_io_error)?;
        if let Some(memory) = stream_memory.as_ref() {
            memory.after_event(&builder)?;
        }
        for bytes in final_events {
            let bytes = match stream_memory.as_ref() {
                Some(memory) => memory.retain_output(bytes)?,
                None => bytes,
            };
            yield Ok(bytes);
        }
    }
}

fn kiro_event_stream_timeout(after_first_frame: bool) -> std::io::Error {
    let message = if after_first_frame {
        "Kiro EventStream timed out between complete frames"
    } else {
        "Kiro EventStream timed out before the first complete frame"
    };
    std::io::Error::other(format!("[KIRO_EVENT_STREAM_TIMEOUT] {message}"))
}

fn kiro_wire_contract_error(message: impl Into<String>) -> KiroToolJsonError {
    KiroToolJsonError::Wire {
        code: "KIRO_EVENT_STREAM_INVALID",
        message: message.into(),
    }
}

fn kiro_stream_io_error(error: KiroToolJsonError) -> std::io::Error {
    std::io::Error::other(format!("[{}] {error}", error.code()))
}

fn process_event_to_sse(
    builder: &mut SseBuilder,
    event: wire::Event,
) -> Result<Vec<Bytes>, KiroToolJsonError> {
    match event {
        wire::Event::AssistantResponse { content } | wire::Event::Code { content } => {
            Ok(builder.assistant_delta(&content))
        }
        wire::Event::Reasoning(payload) => {
            let mut out = builder.reasoning_delta(&payload);
            if let Some(redacted) = reasoning_redacted_content(&payload) {
                out.extend(builder.redacted_thinking_block(redacted));
            }
            Ok(out)
        }
        wire::Event::ToolUse {
            tool_use_id,
            name,
            input,
            stop,
        } => builder.tool_delta(&tool_use_id, &name, &input, stop),
        wire::Event::Usage {
            event_type,
            payload,
        } => {
            builder.usage_event(&event_type, &payload);
            if builder.stop_reason.is_refusal() {
                builder.tool_json.pending.clear();
                builder.tool_leak_filter.leaked_tools.clear();
                builder.tool_leak_filter.schemas.clear();
                if !builder.streamed_tools.is_empty() {
                    return Err(kiro_wire_contract_error(
                        "Kiro refused a partially streamed tool call",
                    ));
                }
            }
            Ok(Vec::new())
        }
        wire::Event::End | wire::Event::Unknown { .. } => Ok(Vec::new()),
    }
}

pub(crate) fn kiro_event_bytes_to_claude_json(
    bytes: &[u8],
    model: &str,
    tool_name_map: &HashMap<String, String>,
    request_body: &Value,
) -> Result<Value, KiroToolJsonError> {
    kiro_event_bytes_to_claude_json_scoped(bytes, model, tool_name_map, request_body, "legacy")
}

pub(crate) fn kiro_event_bytes_to_claude_json_scoped(
    bytes: &[u8],
    model: &str,
    tool_name_map: &HashMap<String, String>,
    request_body: &Value,
    cache_namespace: &str,
) -> Result<Value, KiroToolJsonError> {
    let tool_name_registry = KiroToolNameRegistry::from_tool_name_map(tool_name_map);
    kiro_event_bytes_to_claude_json_scoped_with_context_window(
        bytes,
        model,
        &tool_name_registry,
        request_body,
        cache_namespace,
        context_window_size(model),
    )
}

pub(crate) fn kiro_event_bytes_to_claude_json_scoped_with_context_window(
    bytes: &[u8],
    model: &str,
    tool_name_registry: &KiroToolNameRegistry,
    request_body: &Value,
    cache_namespace: &str,
    context_window: u64,
) -> Result<Value, KiroToolJsonError> {
    let prompt_cache_usage = compute_kiro_prompt_cache_usage(request_body, cache_namespace);
    let mut tool_name_registry = tool_name_registry.clone();
    tool_name_registry.configure_response(request_body);
    kiro_event_bytes_to_anthropic_json_with_context_window(
        bytes,
        model,
        &tool_name_registry,
        prompt_cache_usage,
        context_window,
    )
}

fn kiro_event_bytes_to_anthropic_json(
    bytes: &[u8],
    model: &str,
    tool_name_map: &HashMap<String, String>,
    prompt_cache_usage: KiroPromptCacheUsage,
) -> Result<Value, KiroToolJsonError> {
    let tool_name_registry = KiroToolNameRegistry::from_tool_name_map(tool_name_map);
    kiro_event_bytes_to_anthropic_json_with_context_window(
        bytes,
        model,
        &tool_name_registry,
        prompt_cache_usage,
        context_window_size(model),
    )
}

fn kiro_event_bytes_to_anthropic_json_with_context_window(
    bytes: &[u8],
    model: &str,
    tool_name_registry: &KiroToolNameRegistry,
    prompt_cache_usage: KiroPromptCacheUsage,
    context_window: u64,
) -> Result<Value, KiroToolJsonError> {
    let mut decoder = wire::EventStreamDecoder::strict();
    let mut frames = decoder.feed(bytes)?;
    frames.extend(decoder.finish()?);
    let mut text = String::new();
    let mut thinking = String::new();
    let mut thinking_parser = response::ThinkingParser::default();
    let mut stop_reason = response::StopReason::default();
    let mut thinking_signature = None;
    let mut redacted_thinking = Vec::new();
    let mut tools = Vec::new();
    let mut tool_accumulator = ToolJsonAccumulator::default();
    let mut tool_errors = Vec::new();
    let mut seen_tool_signatures = HashSet::new();
    let mut tool_leak_filter = ToolLeakFilter::with_registry(tool_name_registry);
    let mut usage = KiroUsageAccumulator::with_context_window(context_window);
    usage.set_prompt_cache_usage(prompt_cache_usage);
    let mut saw_end = false;
    for frame in frames {
        if saw_end {
            return Err(kiro_wire_contract_error(
                "Kiro EventStream contained a frame after endEvent",
            ));
        }
        match wire::parse_event(frame)? {
            wire::Event::AssistantResponse { content: chunk }
            | wire::Event::Code { content: chunk } => {
                if stop_reason.is_refusal() {
                    continue;
                }
                for (is_thinking, text_chunk) in thinking_parser.push(&chunk, false) {
                    if is_thinking {
                        thinking.push_str(&text_chunk);
                    } else {
                        for visible in tool_leak_filter.push_text(&text_chunk, false) {
                            text.push_str(&visible);
                        }
                    }
                }
            }
            wire::Event::Reasoning(payload) => {
                if let Some(signature) = reasoning_signature(&payload) {
                    thinking_signature = Some(signature.to_string());
                }
                if let Some(chunk) = reasoning_text(&payload) {
                    thinking.push_str(chunk);
                }
                if let Some(redacted) = reasoning_redacted_content(&payload) {
                    redacted_thinking.push(redacted.to_string());
                }
            }
            wire::Event::ToolUse {
                tool_use_id: id,
                name,
                input,
                stop,
            } => {
                if stop_reason.is_refusal() {
                    continue;
                }
                if tool_name_registry.tools_disabled {
                    return Err(kiro_wire_contract_error(
                        "Kiro returned a tool call while tools are disabled",
                    ));
                }
                for held in tool_leak_filter.native_tool() {
                    text.push_str(&held);
                }
                match tool_accumulator.push(&id, &name, &input, stop, tool_name_registry) {
                    Ok(Some((id, kiro_name, name, parsed_input))) => {
                        let parsed_input =
                            tool_name_registry.restore_input(&kiro_name, parsed_input);
                        seen_tool_signatures.insert(tool_signature(&name, &parsed_input));
                        tools.push((id, name, parsed_input));
                    }
                    Ok(None) => {}
                    Err(error @ KiroToolJsonError::Wire { .. }) => return Err(error),
                    Err(error) => {
                        tool_accumulator.reject(&error);
                        tool_errors.push(error);
                    }
                }
            }
            wire::Event::Usage {
                event_type,
                payload,
            } => {
                usage.apply_event(&event_type, &payload);
                if matches!(
                    event_type.as_str(),
                    "metadataEvent" | "messageMetadataEvent"
                ) {
                    stop_reason.observe(&payload);
                }
            }
            wire::Event::End => saw_end = true,
            wire::Event::Unknown { .. } => {}
        }
    }
    if !saw_end
        && !(tool_name_registry.allow_clean_eof
            && (!text.is_empty()
                || !thinking.is_empty()
                || !tools.is_empty()
                || !tool_accumulator.pending.is_empty()))
    {
        return Err(kiro_wire_contract_error(
            "Kiro EventStream ended before endEvent",
        ));
    }
    if stop_reason.is_refusal() {
        tool_accumulator.pending.clear();
        tools.clear();
        tool_leak_filter.leaked_tools.clear();
        tool_leak_filter.schemas.clear();
    }
    for (id, kiro_name, name, input) in tool_accumulator.finish(tool_name_registry)? {
        let input = tool_name_registry.restore_input(&kiro_name, input);
        seen_tool_signatures.insert(tool_signature(&name, &input));
        tools.push((id, name, input));
    }
    for (is_thinking, text_chunk) in thinking_parser.push("", true) {
        if is_thinking {
            thinking.push_str(&text_chunk);
        } else {
            for visible in tool_leak_filter.push_text(&text_chunk, false) {
                text.push_str(&visible);
            }
        }
    }
    for visible in tool_leak_filter.push_text("", true) {
        text.push_str(&visible);
    }

    let mut content = Vec::new();
    if !thinking.is_empty() && !tool_name_registry.suppress_thinking && !stop_reason.is_refusal() {
        content.push(json!({
            "type":"thinking",
            "thinking":thinking,
            "signature": thinking_signature.unwrap_or_else(|| THINKING_SIGNATURE_FALLBACK.to_string())
        }));
    }
    for data in redacted_thinking
        .into_iter()
        .filter(|_| !tool_name_registry.suppress_thinking && !stop_reason.is_refusal())
    {
        content.push(json!({"type":"redacted_thinking","data":data}));
    }
    if !text.is_empty() {
        content.push(json!({"type":"text","text":text}));
    }
    let mut fallback_output_tokens = estimate_tokens(&format!("{thinking}{text}"));
    for (id, name, input) in tools {
        fallback_output_tokens += estimate_tokens(&name)
            + estimate_tokens(&serde_json::to_string(&input).unwrap_or_default());
        content.push(json!({"type":"tool_use","id":id,"name":name,"input":input}));
    }
    for leaked in tool_leak_filter.take_deduped(&mut seen_tool_signatures) {
        fallback_output_tokens += estimate_tokens(&leaked.name)
            + estimate_tokens(&serde_json::to_string(&leaked.input).unwrap_or_default());
        content.push(json!({
            "type":"tool_use",
            "id": format!("toolleakfix_{}_{}", unix_timestamp_secs(), content.len() + 1),
            "name": tool_name_registry.resolve(&leaked.name)?,
            "input": tool_name_registry.restore_input(&leaked.name, leaked.input)
        }));
    }
    if content.is_empty() && !tool_errors.is_empty() && !stop_reason.is_refusal() {
        return Err(tool_errors.remove(0));
    }
    let stop_reason_value = stop_reason.finish(
        content
            .iter()
            .any(|v| v.get("type").and_then(|t| t.as_str()) == Some("tool_use")),
    );
    let usage = usage.final_usage(fallback_output_tokens);
    let mut usage_json = json!({
        "input_tokens": usage.input_tokens,
        "output_tokens": usage.output_tokens,
        "cache_read_input_tokens": usage.cache_read_tokens,
        "cache_creation_input_tokens": usage.cache_creation_tokens
    });
    usage.apply_metering_fields(&mut usage_json);
    let mut message = json!({
        "id": next_message_id(),
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": content,
        "stop_reason": stop_reason_value,
        "stop_sequence": stop_reason.sequence(),
        "usage": usage_json
    });
    if !stop_reason.is_refusal() {
        if let Some(schema) = &tool_name_registry.structured_schema {
            structured::rewrite_message(&mut message, schema);
        }
    }
    Ok(message)
}

type KiroPromptCacheUsage = crate::proxy::kiro_prompt_cache::PromptCacheUsage;
type KiroPromptCache = crate::proxy::kiro_prompt_cache::KiroPromptCache;

fn compute_kiro_prompt_cache_usage(body: &Value, cache_namespace: &str) -> KiroPromptCacheUsage {
    kiro_prompt_cache().compute_usage(body, cache_namespace)
}

#[cfg(test)]
fn compute_kiro_prompt_cache_usage_with_cache(
    body: &Value,
    cache: &KiroPromptCache,
) -> KiroPromptCacheUsage {
    compute_kiro_prompt_cache_usage_scoped_with_cache(body, "test", cache)
}

#[cfg(test)]
fn compute_kiro_prompt_cache_usage_scoped_with_cache(
    body: &Value,
    cache_namespace: &str,
    cache: &KiroPromptCache,
) -> KiroPromptCacheUsage {
    cache.compute_usage(body, cache_namespace)
}

fn unix_timestamp_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default)]
struct KiroUsage {
    input_tokens: i32,
    output_tokens: i32,
    cache_read_tokens: i32,
    cache_creation_tokens: i32,
    credit_usage: Option<f64>,
    credit_unit: Option<String>,
    credit_unit_plural: Option<String>,
    cache_usage_source: &'static str,
    cache_usage_decision: Option<&'static str>,
}

impl KiroUsage {
    fn apply_metering_fields(&self, usage: &mut Value) {
        usage["cache_usage_source"] = json!(self.cache_usage_source);
        if let Some(decision) = self.cache_usage_decision {
            usage["cache_usage_decision"] = json!(decision);
        }
        if let Some(value) = self.credit_usage {
            usage["credit_usage"] = json!(value);
        }
        if let Some(value) = self.credit_unit.as_deref() {
            usage["credit_unit"] = json!(value);
        }
        if let Some(value) = self.credit_unit_plural.as_deref() {
            usage["credit_unit_plural"] = json!(value);
        }
    }
}

#[derive(Debug, Clone)]
struct KiroUsageAccumulator {
    context_window: u64,
    context_input_tokens: Option<i32>,
    metrics_input_tokens: Option<i32>,
    has_provider_token_usage: bool,
    output_tokens: Option<i32>,
    cache_read_tokens: Option<i32>,
    cache_creation_tokens: Option<i32>,
    prompt_cache_usage: KiroPromptCacheUsage,
    credit_usage: Option<f64>,
    credit_unit: Option<String>,
    credit_unit_plural: Option<String>,
}

impl Default for KiroUsageAccumulator {
    fn default() -> Self {
        Self::with_context_window(200_000)
    }
}

impl KiroUsageAccumulator {
    fn with_context_window(context_window: u64) -> Self {
        Self {
            context_window: context_window.max(1),
            context_input_tokens: None,
            metrics_input_tokens: None,
            has_provider_token_usage: false,
            output_tokens: None,
            cache_read_tokens: None,
            cache_creation_tokens: None,
            prompt_cache_usage: KiroPromptCacheUsage::default(),
            credit_usage: None,
            credit_unit: None,
            credit_unit_plural: None,
        }
    }
    fn set_prompt_cache_usage(&mut self, usage: KiroPromptCacheUsage) {
        self.prompt_cache_usage = usage;
    }

    fn retained_bytes(&self) -> usize {
        self.credit_unit
            .as_ref()
            .map_or(0, String::capacity)
            .saturating_add(self.credit_unit_plural.as_ref().map_or(0, String::capacity))
    }

    fn apply_event(&mut self, event_type: &str, payload: &Value) {
        match event_type {
            "contextUsageEvent" => {
                if let Some(tokens) = context_usage_input_tokens(payload, self.context_window) {
                    self.context_input_tokens = Some(tokens);
                }
            }
            "metricsEvent" => self.apply_metrics(payload),
            "messageMetadataEvent" | "metadataEvent" => self.apply_metadata(payload),
            "meteringEvent" => self.apply_metering(payload),
            _ => {}
        }
    }

    fn apply_metering(&mut self, payload: &Value) {
        const MAX_CREDIT_USAGE: f64 = 1_000_000_000.0;
        let metering = payload.get("meteringEvent").unwrap_or(payload);
        let Some(usage) = number_f64_field(metering, &["usage", "creditUsage", "credit_usage"])
            .filter(|usage| (0.0..=MAX_CREDIT_USAGE).contains(usage))
        else {
            return;
        };
        let next = self.credit_usage.unwrap_or(0.0) + usage;
        if !next.is_finite() || next > MAX_CREDIT_USAGE {
            return;
        }
        self.credit_usage = Some(next);
        self.credit_unit = metering
            .get("unit")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| self.credit_unit.take());
        self.credit_unit_plural = metering
            .get("unitPlural")
            .or_else(|| metering.get("unit_plural"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| self.credit_unit_plural.take());
    }

    fn apply_metadata(&mut self, payload: &Value) {
        let metadata = payload
            .get("messageMetadataEvent")
            .or_else(|| payload.get("metadataEvent"))
            .unwrap_or(payload);
        if let Some(token_usage) = metadata.get("tokenUsage").filter(|value| value.is_object()) {
            let uncached = number_field(
                token_usage,
                &[
                    "uncachedInputTokens",
                    "uncached_input_tokens",
                    "inputTokens",
                    "input_tokens",
                ],
            )
            .unwrap_or(0);
            let cache_read = number_field(
                token_usage,
                &[
                    "cacheReadInputTokens",
                    "cache_read_input_tokens",
                    "cacheReadTokens",
                ],
            )
            .unwrap_or(0);
            let cache_creation = number_field(
                token_usage,
                &[
                    "cacheWriteInputTokens",
                    "cache_write_input_tokens",
                    "cacheCreationInputTokens",
                    "cache_creation_input_tokens",
                ],
            )
            .unwrap_or(0);
            let input_total = uncached
                .saturating_add(cache_read)
                .saturating_add(cache_creation);
            // tokenUsage is a final snapshot: zero is authoritative and a
            // later metrics/context fallback must not replace it.
            self.metrics_input_tokens = Some(input_total);
            self.has_provider_token_usage = true;
            // The presence of tokenUsage is authoritative, including explicit
            // zero cache buckets. Never replace upstream zero with a local hit.
            self.cache_read_tokens = Some(cache_read);
            self.cache_creation_tokens = Some(cache_creation);
            self.output_tokens = Some(
                number_field(
                    token_usage,
                    &[
                        "outputTokens",
                        "output_tokens",
                        "completionTokens",
                        "completion_tokens",
                    ],
                )
                .unwrap_or(0),
            );
        } else {
            self.apply_metrics(metadata);
        }
    }

    fn apply_metrics(&mut self, payload: &Value) {
        if self.has_provider_token_usage {
            return;
        }
        let metrics = payload.get("metricsEvent").unwrap_or(payload);
        if let Some(tokens) = number_field(
            metrics,
            &[
                "inputTokens",
                "input_tokens",
                "promptTokens",
                "prompt_tokens",
            ],
        ) {
            self.metrics_input_tokens = Some(tokens);
        }
        if let Some(tokens) = number_field(
            metrics,
            &[
                "outputTokens",
                "output_tokens",
                "completionTokens",
                "completion_tokens",
            ],
        ) {
            self.output_tokens = Some(tokens);
        }
        const READ_KEYS: &[&str] = &[
            "cacheReadInputTokens",
            "cache_read_input_tokens",
            "cacheReadTokens",
        ];
        const CREATION_KEYS: &[&str] = &[
            "cacheCreationInputTokens",
            "cache_creation_input_tokens",
            "cacheCreationTokens",
        ];
        if has_any_field(metrics, READ_KEYS) || has_any_field(metrics, CREATION_KEYS) {
            self.cache_read_tokens = Some(number_field(metrics, READ_KEYS).unwrap_or(0));
            self.cache_creation_tokens = Some(number_field(metrics, CREATION_KEYS).unwrap_or(0));
        }
    }

    fn final_usage(&self, fallback_output_tokens: i32) -> KiroUsage {
        let raw_input_tokens = self
            .metrics_input_tokens
            .or(self.context_input_tokens)
            .unwrap_or(0)
            .max(0);
        let authoritative_cache_usage =
            self.cache_read_tokens.is_some() || self.cache_creation_tokens.is_some();
        let (input_tokens, cache_creation_tokens, cache_read_tokens) = if authoritative_cache_usage
        {
            let cache_read = self.cache_read_tokens.unwrap_or(0).max(0);
            let cache_creation = self.cache_creation_tokens.unwrap_or(0).max(0);
            let authoritative_total =
                raw_input_tokens.max(cache_read.saturating_add(cache_creation));
            let read = cache_read.min(authoritative_total);
            let creation = cache_creation.min(authoritative_total.saturating_sub(read));
            (
                authoritative_total
                    .saturating_sub(read)
                    .saturating_sub(creation),
                creation,
                read,
            )
        } else {
            self.prompt_cache_usage
                .split_against_total(raw_input_tokens)
        };
        let cache_usage_source = if authoritative_cache_usage {
            "upstream_token_usage"
        } else {
            "local_prompt_cache_estimate"
        };
        KiroUsage {
            input_tokens,
            output_tokens: self.output_tokens.unwrap_or(fallback_output_tokens).max(0),
            cache_read_tokens,
            cache_creation_tokens,
            credit_usage: self.credit_usage,
            credit_unit: self.credit_unit.clone(),
            credit_unit_plural: self.credit_unit_plural.clone(),
            cache_usage_source,
            cache_usage_decision: (!authoritative_cache_usage)
                .then_some(self.prompt_cache_usage.decision.as_str()),
        }
    }
}

fn reasoning_text(payload: &Value) -> Option<&str> {
    if let Some(text) = payload.as_str() {
        return Some(text);
    }
    let value = payload.get("reasoningContentEvent").unwrap_or(payload);
    value
        .as_str()
        .or_else(|| value.get("text").and_then(Value::as_str))
        .or_else(|| value.get("content").and_then(Value::as_str))
        .or_else(|| value.get("reasoningContent").and_then(Value::as_str))
}

fn reasoning_signature(payload: &Value) -> Option<&str> {
    let value = payload.get("reasoningContentEvent").unwrap_or(payload);
    value
        .get("signature")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn reasoning_redacted_content(payload: &Value) -> Option<&str> {
    let value = payload.get("reasoningContentEvent").unwrap_or(payload);
    value
        .get("redactedContent")
        .or_else(|| value.get("redacted_content"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn sse(event: &str, data: Value) -> Bytes {
    Bytes::from(format!(
        "event: {event}\ndata: {}\n\n",
        serde_json::to_string(&data).unwrap_or_default()
    ))
}

fn context_usage_input_tokens(payload: &Value, context_window: u64) -> Option<i32> {
    let value = payload.get("contextUsageEvent").unwrap_or(payload);
    let percentage = number_f64_field(value, &["contextUsagePercentage"])?;
    Some((percentage * context_window as f64 / 100.0).floor() as i32).filter(|tokens| *tokens > 0)
}

fn number_field(value: &Value, keys: &[&str]) -> Option<i32> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(number_value))
}

fn has_any_field(value: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|key| value.get(*key).is_some())
}

fn number_f64_field(value: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(number_f64_value))
}

fn number_value(value: &Value) -> Option<i32> {
    if let Some(n) = value.as_i64() {
        return i32::try_from(n).ok();
    }
    if let Some(n) = value.as_u64() {
        return i32::try_from(n).ok();
    }
    value.as_f64().and_then(|n| {
        if n.is_finite() && n >= 0.0 && n <= i32::MAX as f64 {
            Some(n as i32)
        } else {
            None
        }
    })
}

fn number_f64_value(value: &Value) -> Option<f64> {
    if let Some(n) = value.as_f64() {
        return n.is_finite().then_some(n);
    }
    if let Some(n) = value.as_i64() {
        return Some(n as f64);
    }
    value.as_u64().map(|n| n as f64)
}

fn context_window_size(model: &str) -> u64 {
    model::fallback_context_window(model).0
}

fn estimate_tokens(text: &str) -> i32 {
    ((text.chars().count() as f64) / 4.0).ceil() as i32
}

pub(crate) fn count_input_tokens(body: &Value) -> Result<i32, ProxyError> {
    if !body.get("messages").is_some_and(Value::is_array) {
        return Err(ProxyError::bad_request(
            "Kiro count_tokens requires an Anthropic messages array",
        ));
    }
    let mut tokens = 0u64;
    if let Some(system) = body.get("system") {
        tokens = tokens.saturating_add(count_content_tokens(system)?);
    }
    if let Some(tools) = body.get("tools") {
        tokens = tokens
            .saturating_add(count_value_tokens(tools)?)
            .saturating_add(12);
    }
    for message in body
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        tokens = tokens
            .saturating_add(4)
            .saturating_add(count_content_tokens(
                message.get("content").unwrap_or(&Value::Null),
            )?);
    }
    Ok(tokens.min(i32::MAX as u64) as i32)
}

/// Kiro/Amazon Q compaction is not ordinary inference. Until a provider-specific
/// request and response contract has both differential and live evidence, stop
/// before any catalog, refresh, or inference request can be sent.
pub(crate) fn enforce_disabled_compaction_contract(
    provider_type: ProviderType,
    route: ProxyRoute,
    body: &Bytes,
) -> Result<(), ProxyError> {
    if !matches!(
        provider_type,
        ProviderType::KiroOAuth | ProviderType::AmazonQOAuth
    ) {
        return Ok(());
    }
    if provider_type == ProviderType::KiroOAuth {
        return Ok(());
    }
    let compact_request = route == ProxyRoute::CodexResponsesCompact
        || (route == ProxyRoute::CodexResponses
            && super::forwarder::codex_responses_body_has_compaction_trigger(body));
    if compact_request {
        return Err(ProxyError::bad_request(
            "Kiro/Amazon Q response compaction is disabled pending a verified provider receipt",
        ));
    }
    Ok(())
}

fn count_value_tokens(value: &Value) -> Result<u64, ProxyError> {
    match value {
        Value::Null => Ok(0),
        Value::Bool(_) | Value::Number(_) => Ok(1),
        Value::String(text) => Ok(estimate_tokens(text).max(0) as u64),
        Value::Array(items) => {
            let mut tokens = 0u64;
            for item in items {
                tokens = tokens
                    .saturating_add(2)
                    .saturating_add(count_value_tokens(item)?);
            }
            Ok(tokens)
        }
        Value::Object(object) => {
            let mut tokens = 0u64;
            for (key, child) in object {
                if key == "cache_control" {
                    continue;
                }
                tokens = tokens
                    .saturating_add(estimate_tokens(key).max(0) as u64)
                    .saturating_add(count_value_tokens(child)?);
            }
            Ok(tokens)
        }
    }
}

fn count_content_tokens(value: &Value) -> Result<u64, ProxyError> {
    match value {
        Value::Array(items) => {
            let mut tokens = 0u64;
            for item in items {
                tokens = tokens
                    .saturating_add(2)
                    .saturating_add(count_content_block_tokens(item)?);
            }
            Ok(tokens)
        }
        Value::Object(_) => count_content_block_tokens(value),
        _ => count_value_tokens(value),
    }
}

pub(super) fn count_content_block_tokens(value: &Value) -> Result<u64, ProxyError> {
    let Some(object) = value.as_object() else {
        return count_value_tokens(value);
    };
    match object.get("type").and_then(Value::as_str) {
        Some("image") => count_image_tokens(object),
        Some("tool_result") => {
            let mut tokens = 0u64;
            for (key, child) in object {
                if key == "cache_control" {
                    continue;
                }
                let child_tokens = if key == "content" {
                    count_content_tokens(child)?
                } else {
                    count_value_tokens(child)?
                };
                tokens = tokens
                    .saturating_add(estimate_tokens(key).max(0) as u64)
                    .saturating_add(child_tokens);
            }
            Ok(tokens)
        }
        _ => count_value_tokens(value),
    }
}

fn count_image_tokens(object: &serde_json::Map<String, Value>) -> Result<u64, ProxyError> {
    let data = object
        .get("source")
        .and_then(Value::as_object)
        .and_then(|source| source.get("data"))
        .and_then(Value::as_str)
        .ok_or_else(|| ProxyError::bad_request("Anthropic image block lacks base64 data"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|_| ProxyError::bad_request("Anthropic image source is not valid base64"))?;
    let dimensions = imagesize::blob_size(&bytes)
        .map_err(|_| ProxyError::bad_request("Anthropic image dimensions could not be read"))?;
    let tiles = dimensions
        .width
        .saturating_mul(dimensions.height)
        .saturating_add(749)
        / 750;
    Ok((tiles as u64).max(85))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KiroThrottleClass {
    QuotaExhausted,
    SuspiciousActivity,
    OrdinaryOverload,
}

pub(crate) fn classify_throttle(
    status: reqwest::StatusCode,
    body: &[u8],
) -> Option<KiroThrottleClass> {
    let body = String::from_utf8_lossy(body);
    if is_quota_exhausted(&body) {
        Some(KiroThrottleClass::QuotaExhausted)
    } else if is_account_throttled(status, &body) {
        Some(KiroThrottleClass::SuspiciousActivity)
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        Some(KiroThrottleClass::OrdinaryOverload)
    } else {
        None
    }
}

pub(crate) fn throttle_default_cooldown(class: KiroThrottleClass) -> Duration {
    Duration::from_secs(match class {
        KiroThrottleClass::QuotaExhausted => QUOTA_EXHAUSTED_COOLDOWN_SECS as u64,
        KiroThrottleClass::SuspiciousActivity => ACCOUNT_THROTTLE_COOLDOWN_SECS as u64,
        KiroThrottleClass::OrdinaryOverload => 60,
    })
}

fn is_quota_exhausted(body: &str) -> bool {
    const REASONS: &[&str] = &["MONTHLY_REQUEST_COUNT", "OVERAGE_REQUEST_LIMIT_EXCEEDED"];
    if !REASONS.iter().any(|reason| body.contains(reason)) {
        return false;
    }
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        let top = value.get("reason").and_then(Value::as_str);
        let nested = value.pointer("/error/reason").and_then(Value::as_str);
        return [top, nested]
            .into_iter()
            .flatten()
            .any(|reason| REASONS.contains(&reason));
    }
    true
}

fn is_account_throttled(status: reqwest::StatusCode, body: &str) -> bool {
    status == reqwest::StatusCode::TOO_MANY_REQUESTS
        && body.contains("suspicious activity")
        && body.contains("temporary limits")
}

pub(crate) fn is_client_validation_error(body: &[u8]) -> bool {
    const TERMINAL_REASONS: &[&str] = &["TOOL_USE_RESULT_MISMATCH", "TOOL_SCHEMA_INVALID"];
    const MESSAGE_MARKERS: &[&str] = &["Expected toolResult blocks"];

    let body = String::from_utf8_lossy(body);
    if TERMINAL_REASONS.iter().any(|reason| body.contains(reason)) {
        match serde_json::from_str::<Value>(&body) {
            Ok(value) => {
                let top_level = value.get("reason").and_then(Value::as_str);
                let nested = value.pointer("/error/reason").and_then(Value::as_str);
                if [top_level, nested]
                    .into_iter()
                    .flatten()
                    .any(|reason| TERMINAL_REASONS.contains(&reason))
                {
                    return true;
                }
            }
            Err(_) => return true,
        }
    }
    MESSAGE_MARKERS.iter().any(|marker| body.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("kiro/enhancement_tests.rs");

    const WIRE_PROTOCOL_JSON: &str = include_str!("../../assets/contract/kiro-wire-protocol.json");

    fn test_account() -> KiroAccountData {
        KiroAccountData {
            product: CodeWhispererProduct::Kiro,
            account_id: "kiro_test".to_string(),
            email: None,
            refresh_token: "refresh".to_string(),
            profile_arn: None,
            auth_region: "us-east-1".to_string(),
            api_region: "us-east-1".to_string(),
            machine_id: None,
            client_id: Some("client".to_string()),
            client_secret: Some("secret".to_string()),
            client_secret_expires_at: None,
            start_url: None,
            auth_method: Some("builder-id".to_string()),
            provider: Some("BuilderId".to_string()),
            endpoint: None,
            client_version: None,
            cli_version: None,
            authenticated_at: 1,
        }
    }

    fn server_account() -> Account {
        Account {
            id: "kiro_server".to_string(),
            provider_type: ProviderType::KiroOAuth,
            auth_identity_generation: 1,
            token_refresh_generation: 1,
            email: Some("kiro@example.com".to_string()),
            access_token: Some("access-token".to_string()),
            refresh_token: Some("refresh-token".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: Default::default(),
            scopes: vec![],
            profile: Some(json!({
                "profileArn": "arn:aws:codewhisperer:us-west-2:123456789012:profile/profile-id",
                "authRegion": "us-east-1",
                "apiRegion": "us-east-1",
                "machineId": "machine-profile",
                "startUrl": "https://view.awsapps.com/start",
                "authMethod": "builder-id",
                "provider": "BuilderId"
            })),
            raw: Some(json!({
                "clientId": "client-id",
                "clientSecret": "client-secret",
                "clientSecretExpiresAt": 123456,
                "resolvedProfileArn": "arn:aws:codewhisperer:us-west-2:123456789012:profile/raw-profile",
                "machineId": "machine-raw",
                "importedAtMs": 1000
            })),
            subscription_level: Some("Kiro Pro".to_string()),
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: Some(9_999_999),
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

    #[test]
    fn wire_protocol_fixture_matches_surface_cache_tool_and_recovery_contracts() {
        use crate::domain::providers::model::AppKind;
        use crate::proxy::adapters::{capability_for, AdapterSupport};
        use crate::proxy::retry_policy::{unauthorized_recovery_decision, AuthRecoveryDecision};

        let fixture: Value = serde_json::from_str(WIRE_PROTOCOL_JSON).unwrap();
        assert_eq!(fixture["format"], "tokenswitch-kiro-wire-protocol");
        assert_eq!(fixture["schemaVersion"], 3);
        assert_eq!(fixture["accountBinding"]["mode"], "single_explicit_account");
        assert_eq!(fixture["accountBinding"]["accountPool"], false);
        assert_eq!(fixture["accountBinding"]["rotation"], false);
        assert_eq!(fixture["accountBinding"]["crossAccountFailover"], false);
        assert_eq!(fixture["accountBinding"]["crossProviderFailover"], false);
        assert_eq!(fixture["modelCapabilities"]["singleResolver"], true);
        assert_eq!(
            fixture["modelCapabilities"]["catalogAuthorizedFutureModelPassThrough"],
            true
        );
        assert_eq!(
            fixture["modelCapabilities"]["arbitraryUnknownModelPassThrough"],
            false
        );
        assert_eq!(
            fixture["modelCapabilities"]["staticAuthorization"],
            "exact_audited_model_id_after_alias_normalization"
        );
        assert_eq!(
            fixture["modelCapabilities"]["catalogModelIdPolicy"],
            "preserve_authoritative_descriptor_id_verbatim"
        );
        assert_eq!(
            fixture["promptCache"]["missingSessionPolicy"],
            "request_scoped_anonymous"
        );
        assert_eq!(
            fixture["downstreamKeepalive"]["satisfiesFirstFrameDeadline"],
            false
        );
        assert_eq!(
            fixture["downstreamKeepalive"]["resetsUpstreamIdleDeadline"],
            false
        );
        assert_eq!(fixture["providerMetering"]["tokenUsageIndependent"], true);
        assert_eq!(fixture["providerMetering"]["explicitZeroPreserved"], true);

        let recovery = &fixture["accountBinding"]["unauthorizedRecovery"];
        assert_eq!(recovery["refreshAttempts"], 1);
        assert_eq!(recovery["replayAttempts"], 1);
        assert_eq!(recovery["maxInferenceAttempts"], 2);
        assert_eq!(recovery["target"], "same_bound_account");
        assert_eq!(
            unauthorized_recovery_decision(
                axum::http::StatusCode::UNAUTHORIZED,
                ProviderType::KiroOAuth,
                false,
                true,
            ),
            Some(AuthRecoveryDecision::RefreshAndReplaySameBinding)
        );
        assert_eq!(
            unauthorized_recovery_decision(
                axum::http::StatusCode::UNAUTHORIZED,
                ProviderType::KiroOAuth,
                true,
                true,
            ),
            Some(AuthRecoveryDecision::ReturnUnauthorized)
        );

        for (app, surface, adapter) in [
            (
                AppKind::Claude,
                "claudeMessages",
                "claude_kiro_codewhisperer",
            ),
            (AppKind::Codex, "codexResponses", "codex_to_kiro_anthropic"),
            (
                AppKind::Codex,
                "codexChatCompletions",
                "codex_to_kiro_anthropic",
            ),
        ] {
            assert_eq!(fixture["downstreamSurfaces"][surface]["supported"], true);
            assert_eq!(fixture["downstreamSurfaces"][surface]["adapter"], adapter);
            let capability = capability_for(app, ProviderType::KiroOAuth);
            assert_eq!(capability.adapter, adapter);
            assert_eq!(capability.support, AdapterSupport::Native);
            assert!(capability.supports_stream_usage);
            assert!(capability.supports_model_list);
        }
        let gemini = capability_for(AppKind::Gemini, ProviderType::KiroOAuth);
        assert_eq!(fixture["downstreamSurfaces"]["gemini"]["supported"], false);
        assert_eq!(gemini.support, AdapterSupport::GenericFallback);
        assert!(!gemini.supports_stream_usage);
        assert!(!gemini.supports_model_list);

        assert_eq!(
            fixture["tools"]["invalidJsonCode"],
            KiroToolJsonError::Invalid {
                tool_use_id: "id".to_string(),
                name: "tool".to_string(),
                message: "invalid".to_string(),
            }
            .code()
        );
        assert_eq!(
            fixture["tools"]["incompleteJsonCode"],
            KiroToolJsonError::Incomplete {
                tool_use_id: "id".to_string(),
                name: "tool".to_string(),
                bytes: 1,
            }
            .code()
        );
        assert_eq!(fixture["tools"]["emitBeforeStop"], false);
        assert_eq!(
            fixture["tools"]["maxBufferedJsonBytes"],
            MAX_TOOL_JSON_BYTES
        );
        assert_eq!(
            fixture["tools"]["limitCode"],
            KiroToolJsonError::Limit {
                tool_use_id: "id".to_string(),
                name: "tool".to_string(),
                bytes: 2,
                max: 1,
            }
            .code()
        );
        assert!(fixture["promptCache"]["namespaceComponents"]
            .as_array()
            .is_some_and(|components| components
                .iter()
                .any(|component| component == "auth_identity_generation")));
        assert_eq!(fixture["promptCache"]["capacity"], PROMPT_CACHE_CAPACITY);
        assert_eq!(
            fixture["promptCache"]["defaultTtlSeconds"],
            PROMPT_CACHE_DEFAULT_TTL_SECS
        );
        assert_eq!(
            fixture["promptCache"]["maxTtlSeconds"],
            PROMPT_CACHE_MAX_TTL_SECS
        );
        assert_eq!(fixture["promptCache"]["topLevelAutoCaching"], true);
        assert_eq!(fixture["promptCache"]["unifiedBreakpointLimit"], 4);
        assert_eq!(fixture["promptCache"]["lookbackPositions"], 20);
        assert_eq!(
            fixture["promptCache"]["usageMapping"]
                ["authoritativeUpstreamTokenUsageWinsIncludingExplicitZero"],
            true
        );
        assert_eq!(
            fixture["promptCache"]["persistence"]["requestPathBlockingWrites"],
            false
        );
        assert_eq!(
            fixture["promptCache"]["persistence"]["remoteStore"],
            "disabled"
        );
    }

    #[test]
    fn anonymous_request_sessions_never_share_a_cache_scope() {
        let first = request_scoped_session_id();
        let second = request_scoped_session_id();
        assert_ne!(first, second);
        assert!(looks_uuid_like(&first));
        assert!(looks_uuid_like(&second));
    }

    #[test]
    fn prompt_cache_scope_does_not_reuse_same_generation_after_bearer_change() {
        let mut account = server_account();
        let body = json!({"model": "claude-sonnet-4", "metadata": {"session_id": "stable-session"}, "messages": []});
        let original = KiroCallContext::fallback(&account, &body)
            .unwrap()
            .cache_namespace;
        account.access_token = Some("replacement-access-token".to_string());
        let replacement = KiroCallContext::fallback(&account, &body)
            .unwrap()
            .cache_namespace;
        assert_ne!(original, replacement);
        assert!(!original.contains("access-token"));
        assert!(!replacement.contains("replacement-access-token"));
        account.access_token = Some("access-token".to_string());
        assert_eq!(
            KiroCallContext::fallback(&account, &body)
                .unwrap()
                .cache_namespace,
            original
        );
        account.profile.as_mut().unwrap()["machineId"] = json!("different-machine");
        assert_ne!(
            KiroCallContext::fallback(&account, &body)
                .unwrap()
                .cache_namespace,
            original
        );
    }

    #[test]
    fn prompt_cache_identity_survives_sqlite_restart_but_not_credential_change() {
        let account = server_account();
        let body = json!({
            "model": "claude-sonnet-4",
            "metadata": {"session_id": "stable-session"},
            "system": [{
                "type": "text",
                "text": "stable system prompt ".repeat(100),
                "cache_control": {"type": "ephemeral", "ttl": "5m"}
            }],
            "messages": [{"role": "user", "content": "hello"}]
        });
        let namespace = KiroCallContext::fallback(&account, &body)
            .unwrap()
            .cache_namespace;
        let base = std::env::temp_dir().join(format!(
            "tokenswitch-kiro-prompt-identity-{}",
            request_scoped_session_id()
        ));
        {
            let cache = KiroPromptCache::new(Some(base.clone()));
            assert_eq!(
                cache.compute_usage(&body, &namespace).cache_read_estimate,
                0
            );
        }
        let cache = KiroPromptCache::new(Some(base.clone()));
        let restored_namespace = KiroCallContext::fallback(&account.clone(), &body)
            .unwrap()
            .cache_namespace;
        assert_eq!(namespace, restored_namespace);
        assert!(
            cache
                .compute_usage(&body, &restored_namespace)
                .cache_read_estimate
                > 0
        );
        let mut changed = account;
        changed.access_token = Some("replacement-access-token".to_string());
        let changed_namespace = KiroCallContext::fallback(&changed, &body)
            .unwrap()
            .cache_namespace;
        assert_eq!(
            cache
                .compute_usage(&body, &changed_namespace)
                .cache_read_estimate,
            0
        );
        drop(cache);
        let sqlite_path = base.with_extension("sqlite");
        let _ = std::fs::remove_file(&sqlite_path);
        let _ = std::fs::remove_file(sqlite_path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(sqlite_path.with_extension("sqlite-shm"));
    }

    #[test]
    fn account_data_from_server_account_preserves_kiro_profile() {
        let account = server_account();
        let data = KiroAccountData::from_account(&account).unwrap();

        assert_eq!(data.account_id, "kiro_server");
        assert_eq!(data.email.as_deref(), Some("kiro@example.com"));
        assert_eq!(data.refresh_token, "refresh-token");
        assert_eq!(data.api_region, "us-west-2");
        assert_eq!(data.auth_region, "us-east-1");
        assert_eq!(data.machine_id.as_deref(), Some("machine-profile"));
        assert_eq!(data.client_id.as_deref(), Some("client-id"));
        assert_eq!(data.client_secret.as_deref(), Some("client-secret"));
        assert_eq!(data.client_secret_expires_at, Some(123456));
        assert_eq!(data.authenticated_at, 1000);
        assert_eq!(
            endpoint::profile_arn(&data).unwrap().as_deref(),
            Some("arn:aws:codewhisperer:us-west-2:123456789012:profile/profile-id")
        );
    }

    #[test]
    fn account_data_rejects_unsafe_stored_regions() {
        let mut account = server_account();
        account.profile.as_mut().unwrap()["authRegion"] = json!("us-east-1.attacker.invalid");
        let error = KiroAccountData::from_account(&account).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(error.message.contains("invalid"));
        assert!(!error.message.contains("attacker"));

        let mut account = server_account();
        account.profile.as_mut().unwrap()["apiRegion"] = json!("us-east-1.attacker.invalid");
        let data = KiroAccountData::from_account(&account).unwrap();
        assert_eq!(data.api_region, "us-west-2");
    }

    #[test]
    fn profileless_api_key_omits_profile_arn_and_external_idp_fails_closed() {
        let mut api_key = server_account();
        api_key.access_token = Some("ksk_fixture".to_string());
        api_key.refresh_token = None;
        api_key.profile = Some(json!({
            "runtimeRegion": "us-east-1",
            "authMethod": "api_key"
        }));
        api_key.raw = Some(json!({"authMethod": "api_key"}));
        let data = KiroAccountData::from_account(&api_key).unwrap();
        assert_eq!(endpoint::profile_arn(&data).unwrap(), None);

        let mut external = api_key;
        external.profile.as_mut().unwrap()["authMethod"] = json!("external_idp");
        external.raw.as_mut().unwrap()["authMethod"] = json!("external_idp");
        let error = KiroAccountData::from_account(&external).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(error.message.contains("organization profile ARN"));

        let mut legacy_idc = server_account();
        legacy_idc.profile = Some(json!({
            "authMethod": "idc",
            "profileArn": "arn:aws:codewhisperer:eu-central-1:610548660232:profile/VNECVYCYYAWN",
            "profileProvenance": "auth_method_default"
        }));
        legacy_idc.raw = Some(json!({"authMethod": "idc"}));
        let error = KiroAccountData::from_account(&legacy_idc).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(error.message.contains("legacy shared fallback"));
    }

    #[test]
    fn profile_arn_region_drives_inference_across_idc_auth_and_legacy_regions() {
        let mut account = server_account();
        account.profile = Some(json!({
            "authMethod": "idc",
            "authRegion": "eu-north-1",
            "runtimeRegion": "us-east-1",
            "apiRegion": "us-east-1",
            "profileArn": "arn:aws:codewhisperer:eu-central-1:123456789012:profile/org-profile",
            "profileProvenance": "list_available_profiles"
        }));
        account.raw = Some(json!({
            "authMethod": "idc",
            "authRegion": "eu-north-1",
            "apiRegion": "us-east-1"
        }));
        let data = KiroAccountData::from_account(&account).unwrap();
        assert_eq!(data.auth_region, "eu-north-1");
        assert_eq!(data.api_region, "eu-central-1");

        let request = prepare_kiro_request(
            &account,
            &json!({
                "model": "claude-sonnet-4-8",
                "messages": [{"role": "user", "content": "ping"}]
            }),
        )
        .unwrap();
        assert_eq!(
            request.url,
            "https://q.eu-central-1.amazonaws.com/generateAssistantResponse"
        );
        assert_eq!(
            request.body.pointer("/profileArn"),
            Some(&json!(
                "arn:aws:codewhisperer:eu-central-1:123456789012:profile/org-profile"
            ))
        );
    }

    #[test]
    fn prepared_request_builds_codewhisperer_shape_and_headers() {
        let account = server_account();
        let body = json!({
            "model": "claude-sonnet-4-8",
            "metadata": {"session_id": "session-a"},
            "messages": [{"role": "user", "content": "hello"}]
        });

        let request = prepare_kiro_request(&account, &body).unwrap();

        assert_eq!(
            request.url,
            "https://q.us-west-2.amazonaws.com/generateAssistantResponse"
        );
        assert_eq!(request.host, "q.us-west-2.amazonaws.com");
        let cache_scope: Value = serde_json::from_str(&request.cache_namespace).unwrap();
        assert_eq!(cache_scope["app"], "direct");
        assert_eq!(cache_scope["providerId"], "kiro_oauth");
        assert_eq!(cache_scope["accountId"], "kiro_server");
        assert_eq!(cache_scope["authIdentityGeneration"], 1);
        assert_eq!(cache_scope["tokenRefreshGeneration"], 1);
        assert_eq!(cache_scope["runtimeRegion"], "us-west-2");
        assert_eq!(cache_scope["session"], stable_uuid_like("session-a"));
        assert!(request
            .headers
            .iter()
            .any(|(name, value)| { *name == "authorization" && value == "Bearer access-token" }));
        assert!(request.headers.iter().any(|(name, value)| {
            *name == "x-amz-user-agent"
                && value.contains(&format!(
                    "KiroIDE-{}-machine-profile",
                    endpoint::FALLBACK_IDE_VERSION
                ))
        }));
        assert_eq!(
            request.body.pointer("/profileArn"),
            Some(&json!(
                "arn:aws:codewhisperer:us-west-2:123456789012:profile/profile-id"
            ))
        );
        assert_eq!(
            request
                .body
                .pointer("/conversationState/currentMessage/userInputMessage/modelId"),
            Some(&json!("claude-sonnet-4.8"))
        );
        assert!(request.tool_name_map.is_empty());
    }

    #[test]
    fn tool_search_references_keep_their_names_and_positions_on_current_and_historical_turns() {
        let long = "mcp__tools__".to_owned() + &"long".repeat(30);
        let mapped = shorten_tool_name(&long);
        for historical in [false, true] {
            for mixed in [false, true] {
                let mut blocks = vec![json!({"type":"tool_reference","tool_name":long})];
                let mut expected = vec![json!({"type":"tool_reference","tool_name":mapped})];
                if mixed {
                    blocks.insert(0, json!({"type":"text","text":"before"}));
                    blocks.push(json!({"type":"text","text":"after"}));
                    expected.insert(0, json!({"text":"before"}));
                    expected.push(json!({"text":"after"}));
                }
                let mut body = json!({"model":"claude-sonnet-4-8","tools":[{"name":long,"input_schema":{"type":"object"}}],"messages":[
                    {"role":"assistant","content":[{"type":"tool_use","id":"search","name":"ToolSearch","input":{}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"search","content":blocks}]}
                ]});
                if historical {
                    body.as_object_mut().unwrap().remove("tools");
                    body["messages"].as_array_mut().unwrap().extend([
                        json!({"role":"assistant","content":"ok"}),
                        json!({"role":"user","content":"continue"}),
                    ]);
                }
                let request = prepare_kiro_request(&server_account(), &body).unwrap();
                let state = &request.body["conversationState"];
                let path = "/userInputMessage/userInputMessageContext/toolResults/0/content";
                let content = if historical {
                    state["history"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find_map(|m| m.pointer(path))
                } else {
                    state["currentMessage"].pointer(path)
                };
                assert_eq!(content, Some(&json!(expected)));
                if !historical {
                    body.as_object_mut().unwrap().remove("tools");
                    assert_eq!(
                        prepare_kiro_request(&server_account(), &body)
                            .unwrap_err()
                            .status,
                        axum::http::StatusCode::BAD_REQUEST
                    );
                }
                let mut q = test_account();
                q.product = CodeWhispererProduct::AmazonQ;
                let error = anthropic_to_kiro_request(&body, &q, ToolCompatibilityMode::Raw)
                    .err()
                    .expect("Amazon Q rejects references");
                assert!(error.message.contains("Amazon Q"), "{}", error.message);
            }
        }
    }

    #[test]
    fn prepared_request_rejects_images_in_positions_it_cannot_carry() {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let image =
            json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}});
        for body in [
            json!({
                "model":"claude-sonnet-4-8",
                "system":[image.clone()],
                "messages":[{"role":"user","content":"describe this"}]
            }),
            json!({
                "model":"claude-sonnet-4-8",
                "messages":[
                    {"role":"assistant","content":[image.clone()]},
                    {"role":"user","content":"describe this"}
                ]
            }),
            json!({
                "model":"claude-sonnet-4-8",
                "messages":[{"role":"user","content":image.clone()}]
            }),
            json!({
                "model":"claude-sonnet-4-8",
                "messages":[{"role":"user","content":[
                    {"type":"text","text":"describe this"},
                    {"type":"tool_result","tool_use_id":"tool-1","content":image.clone()}
                ]}]
            }),
        ] {
            let error = prepare_kiro_request(&server_account(), &body).unwrap_err();
            assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
            assert!(error.message.contains("image"));
            assert!(!error.message.contains(PNG));
        }
    }

    #[test]
    fn prepared_request_keeps_supported_user_and_tool_result_images() {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let image =
            json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}});
        for content in [
            json!([{"type":"text","text":"describe this"}, image.clone()]),
            json!([{"type":"text","text":"describe this"}, {
                "type":"tool_result","tool_use_id":"tool-1","content":[image.clone()]
            }]),
        ] {
            let body = json!({
                "model":"claude-sonnet-4-8",
                "messages":[{"role":"user","content":content}]
            });
            let request = prepare_kiro_request(&server_account(), &body).unwrap();
            assert_eq!(
                request
                    .body
                    .pointer("/conversationState/currentMessage/userInputMessage/images")
                    .and_then(Value::as_array)
                    .map(Vec::len),
                Some(1)
            );
        }
    }

    #[test]
    fn prepared_request_supports_cli_endpoint_and_api_key_token_type() {
        let mut account = server_account();
        account.access_token = Some("ksk_fixture".to_string());
        account.refresh_token = Some("ksk_fixture".to_string());
        account.profile = Some(json!({
            "profileArn": "arn:aws:codewhisperer:us-east-1:123456789012:profile/profile-id",
            "apiRegion": "us-east-1",
            "authMethod": "api_key"
        }));
        account.raw = Some(json!({
            "endpoint": "cli",
            "authMethod": "api_key"
        }));
        let body = json!({
            "model": "claude-sonnet-4-8",
            "messages": [{"role": "user", "content": "hello"}]
        });

        let request = prepare_kiro_request(&account, &body).unwrap();

        assert_eq!(request.url, "https://q.us-east-1.amazonaws.com/");
        assert!(request.headers.iter().any(|(name, value)| {
            *name == "content-type" && value == "application/x-amz-json-1.0"
        }));
        assert!(request.headers.iter().any(|(name, value)| {
            *name == "x-amz-target"
                && value == "AmazonCodeWhispererStreamingService.GenerateAssistantResponse"
        }));
        assert!(request
            .headers
            .iter()
            .any(|(name, value)| *name == "tokentype" && value == "API_KEY"));
        assert_eq!(
            request
                .body
                .pointer("/conversationState/currentMessage/userInputMessage/origin"),
            Some(&json!("KIRO_CLI"))
        );
        assert!(request
            .body
            .pointer("/conversationState/agentContinuationId")
            .is_none());
    }

    #[test]
    fn resolver_supports_4_8_aliases() {
        assert_eq!(
            resolve_model("claude-sonnet-4-8").as_deref(),
            Some("claude-sonnet-4.8")
        );
        assert_eq!(
            resolve_model("claude-opus-4.8").as_deref(),
            Some("claude-opus-4.8")
        );
        assert_eq!(
            resolve_model("claude-haiku-4-5").as_deref(),
            Some("claude-haiku-4.5")
        );
    }

    #[test]
    fn conversion_drops_trailing_prefill_and_normalizes_tool_schema() {
        let long_tool_name = format!("tool_{}", "x".repeat(80));
        let body = json!({
            "model": "claude-sonnet-4-8",
            "messages": [
                {"role": "user", "content": "first"},
                {"role": "assistant", "content": "answer"},
                {"role": "user", "content": "second"},
                {"role": "assistant", "content": "prefill"}
            ],
            "tools": [{
                "name": long_tool_name,
                "description": "",
                "input_schema": {
                    "$schema": "http://json-schema.org/draft-07/schema#",
                    "type": "object",
                    "properties": {
                        "count": {
                            "type": "number",
                            "exclusiveMinimum": 1,
                            "maximum": 9999999999999.0
                        }
                    }
                }
            }]
        });

        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        let state = request.body.get("conversationState").unwrap();
        assert_eq!(
            state.pointer("/currentMessage/userInputMessage/content"),
            Some(&json!("second"))
        );
        assert_eq!(
            state.pointer("/currentMessage/userInputMessage/modelId"),
            Some(&json!("claude-sonnet-4.8"))
        );

        let tool = state
            .pointer("/currentMessage/userInputMessage/userInputMessageContext/tools/0/toolSpecification")
            .unwrap();
        let mapped_name = tool.get("name").and_then(Value::as_str).unwrap();
        assert!(mapped_name.chars().count() <= TOOL_NAME_MAX_LEN);
        assert_eq!(
            request.tool_name_map.get(mapped_name),
            Some(&long_tool_name)
        );
        assert_eq!(
            request.tool_name_registry.resolve(mapped_name).unwrap(),
            long_tool_name
        );
        assert_eq!(tool.get("description"), Some(&json!(long_tool_name)));
        let property = tool.pointer("/inputSchema/json/properties/count").unwrap();
        assert!(property.get("exclusiveMinimum").is_none());
        assert!(property.get("maximum").is_none());
    }

    #[test]
    fn conversion_preserves_interrupted_history_tool_use() {
        let body = json!({
            "model": "claude-sonnet-4-8",
            "messages": [
                {"role": "user", "content": "run tool"},
                {"role": "assistant", "content": [{
                    "type": "tool_use",
                    "id": "toolu_1",
                    "name": "Read",
                    "input": {"file_path": "Cargo.toml"}
                }]},
                {"role": "user", "content": "continue"}
            ],
            "tools": [{
                "name": "Read",
                "description": "read file",
                "input_schema": {"type": "object", "properties": {}}
            }]
        });

        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        let history = request
            .body
            .pointer("/conversationState/history")
            .and_then(Value::as_array)
            .unwrap();
        assert!(history
            .iter()
            .any(|msg| msg.pointer("/assistantResponseMessage/toolUses").is_some()));
    }

    #[test]
    fn conversion_emits_output_config_only_for_opus_4_6_adaptive() {
        let body = json!({
            "model": "claude-opus-4-6-thinking",
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": "high" },
            "messages": [{ "role": "user", "content": "think" }]
        });

        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        assert_eq!(
            request
                .body
                .pointer("/additionalModelRequestFields/output_config/effort"),
            Some(&json!("high"))
        );
        assert_eq!(
            request
                .body
                .pointer("/additionalModelRequestFields/thinking/type"),
            None
        );
    }

    #[test]
    fn conversion_emits_output_config_for_confirmed_opus_4_8() {
        let body = json!({
            "model": "claude-opus-4-8-thinking",
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": "max" },
            "messages": [{ "role": "user", "content": "think" }]
        });

        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        assert_eq!(
            request
                .body
                .pointer("/additionalModelRequestFields/output_config/effort"),
            Some(&json!("max"))
        );
    }

    #[test]
    fn conversion_skips_output_config_for_unsupported_models() {
        let body = json!({
            "model": "claude-sonnet-4-5-thinking",
            "thinking": { "type": "adaptive" },
            "output_config": { "effort": "high" },
            "messages": [{ "role": "user", "content": "think" }]
        });

        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        assert!(request.body.get("additionalModelRequestFields").is_none());
    }

    #[test]
    fn claude_code_tool_bridge_dedupes_mapped_names_and_preserves_read_pages() {
        let mut tool_name_map = HashMap::new();
        let mut tool_name_registry = KiroToolNameRegistry::default();
        let tools = json!([
            {"name":"Read","input_schema":{"type":"object","properties":{}}},
            {"name":"read","input_schema":{"type":"object","properties":{}}},
            {"name":"FS_APPEND","input_schema":{"type":"object","properties":{}}}
        ]);
        let converted = convert_tools(
            Some(&tools),
            &mut tool_name_map,
            &mut tool_name_registry,
            ToolCompatibilityMode::ClaudeCode,
        )
        .unwrap();
        assert_eq!(converted.len(), 1);

        let pages = json!([{
            "name":"Read",
            "input_schema":{"type":"object","properties":{"pages":{"type":"string"}}}
        }]);
        assert!(convert_tools(
            Some(&pages),
            &mut HashMap::new(),
            &mut KiroToolNameRegistry::default(),
            ToolCompatibilityMode::ClaudeCode,
        )
        .is_ok());
    }

    #[test]
    fn metering_credits_are_supplemental_to_token_usage() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        builder.usage_event(
            "metricsEvent",
            &json!({"metricsEvent":{"inputTokens":100,"outputTokens":10}}),
        );
        builder.usage_event(
            "meteringEvent",
            &json!({"meteringEvent":{"usage":0.25,"unit":"credit","unitPlural":"credits"}}),
        );
        builder.usage_event(
            "meteringEvent",
            &json!({"usage":0.5,"unit":"credit","unitPlural":"credits"}),
        );
        let output = builder
            .final_events()
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();
        assert!(output.contains("\"credit_usage\":0.75"));
        assert!(output.contains("\"credit_unit\":\"credit\""));
        assert!(output.contains("\"input_tokens\":100"));
        assert!(output.contains("\"output_tokens\":10"));
    }

    #[test]
    fn metering_preserves_explicit_zero_and_ignores_invalid_amounts() {
        let mut usage = KiroUsageAccumulator::default();
        usage.apply_event("meteringEvent", &json!({"usage":-1.0,"unit":"invalid"}));
        let absent = usage.final_usage(0);
        assert_eq!(absent.credit_usage, None);
        assert_eq!(absent.credit_unit, None);

        usage.apply_event(
            "meteringEvent",
            &json!({"usage":0.0,"unit":"credit","unitPlural":"credits"}),
        );
        usage.apply_event(
            "meteringEvent",
            &json!({"usage":1_000_000_001.0,"unit":"invalid","unitPlural":"invalids"}),
        );
        let explicit_zero = usage.final_usage(0);
        assert_eq!(explicit_zero.credit_usage, Some(0.0));
        assert_eq!(explicit_zero.credit_unit.as_deref(), Some("credit"));
        assert_eq!(explicit_zero.credit_unit_plural.as_deref(), Some("credits"));
    }

    #[test]
    fn sse_builder_restores_original_tool_name() {
        let mut tool_name_map = HashMap::new();
        tool_name_map.insert(
            "short_name".to_string(),
            "very_long_original_name".to_string(),
        );
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), tool_name_map);
        assert!(builder
            .tool_delta("toolu_1", "short_name", "{\"x\":", false)
            .unwrap()
            .is_empty());
        let bytes = builder
            .tool_delta("toolu_1", "short_name", "1}", true)
            .unwrap()
            .into_iter()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("");
        assert!(bytes.contains("very_long_original_name"));
    }

    #[test]
    fn request_tool_registry_prefers_exact_names_and_only_restores_unique_children() {
        let mut unique = KiroToolNameRegistry::default();
        unique.register("mcp__repo__search", "mcp__repo__search");
        assert_eq!(unique.resolve("search").unwrap(), "mcp__repo__search");
        assert_eq!(
            unique.resolve("mcp__repo__search").unwrap(),
            "mcp__repo__search"
        );
        assert_eq!(unique.resolve("ordinary").unwrap(), "ordinary");

        let mut exact_plain = unique.clone();
        exact_plain.register("search", "search");
        assert_eq!(exact_plain.resolve("search").unwrap(), "search");

        let mut ambiguous = unique;
        ambiguous.register("mcp__other__search", "mcp__other__search");
        let error = ambiguous.resolve("search").unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
        assert!(error.to_string().contains("ambiguous bare tool name"));

        let mut builtin = KiroToolNameRegistry::default();
        builtin.register("fs_write", "Write");
        assert_eq!(builtin.resolve("fs_write").unwrap(), "Write");
    }

    #[tokio::test]
    async fn ambiguous_bare_tool_error_does_not_echo_name_across_output_paths() {
        let upstream_name = "private-child-name";
        let mut registry = KiroToolNameRegistry::default();
        registry.register(
            "mcp__alpha__private-child-name",
            "mcp__alpha__private-child-name",
        );
        registry.register(
            "mcp__beta__private-child-name",
            "mcp__beta__private-child-name",
        );
        let bytes = event_stream_bytes(vec![(
            "toolUseEvent",
            json!({"toolUseId":"toolu_private","name":upstream_name,"input":"{}","stop":true}),
        )]);
        let error = kiro_event_bytes_to_anthropic_json_with_context_window(
            &bytes,
            "claude-sonnet-4-8",
            &registry,
            KiroPromptCacheUsage::default(),
            200_000,
        )
        .expect_err("ambiguous tool must fail non-stream conversion");
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
        assert!(!error.to_string().contains(upstream_name));

        let upstream =
            futures_util::stream::iter(vec![Ok::<Bytes, reqwest::Error>(Bytes::from(bytes))]);
        let output = kiro_event_stream_to_anthropic_sse(
            upstream,
            "claude-sonnet-4-8".to_string(),
            registry,
            Ok(KiroPromptCacheUsage::default()),
            None,
            None,
            200_000,
            None,
        )
        .collect::<Vec<_>>()
        .await;
        let errors = output
            .iter()
            .filter_map(|item| item.as_ref().err())
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("KIRO_EVENT_STREAM_INVALID"));
        assert!(!errors[0].contains(upstream_name));
        assert!(!output
            .iter()
            .filter_map(|item| item.as_ref().ok())
            .any(|chunk| String::from_utf8_lossy(chunk).contains("event: message_stop")));
    }

    #[test]
    fn request_tool_registry_excludes_names_seen_only_in_history() {
        let historical_name = format!("mcp__history__{}", "read".repeat(24));
        let body = json!({
            "model": "claude-sonnet-4-8",
            "messages": [
                {"role":"user","content":"earlier"},
                {"role":"assistant","content":[{
                    "type":"tool_use",
                    "id":"toolu_history",
                    "name":historical_name,
                    "input":{}
                }]},
                {"role":"user","content":"now"}
            ],
            "tools": [{
                "name":"mcp__current__read",
                "input_schema":{"type":"object","properties":{}}
            }]
        });
        let request =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::Raw).unwrap();
        assert!(request
            .tool_name_map
            .values()
            .any(|name| name == &historical_name));
        assert_eq!(
            request.tool_name_registry.resolve("read").unwrap(),
            "mcp__current__read"
        );
        assert!(!request
            .tool_name_registry
            .original_names
            .contains(&historical_name));
    }

    #[test]
    fn fragmented_tool_json_uses_request_registry_and_ambiguity_fails_closed() {
        let mut registry = KiroToolNameRegistry::default();
        registry.register("mcp__repo__read", "mcp__repo__read");
        let mut builder =
            SseBuilder::new_with_registry("claude-sonnet-4-8".to_string(), registry, 200_000);
        assert!(builder
            .tool_delta("toolu_fragmented", "read", "{\"path\":", false)
            .unwrap()
            .is_empty());
        let output = builder
            .tool_delta("toolu_fragmented", "read", "\"src/lib.rs\"}", true)
            .unwrap()
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();
        assert!(output.contains("mcp__repo__read"), "{output}");
        assert!(output.contains("src/lib.rs"), "{output}");

        let mut ambiguous = KiroToolNameRegistry::default();
        ambiguous.register("mcp__a__read", "mcp__a__read");
        ambiguous.register("mcp__b__read", "mcp__b__read");
        let mut builder =
            SseBuilder::new_with_registry("claude-sonnet-4-8".to_string(), ambiguous, 200_000);
        let error = builder
            .tool_delta("toolu_ambiguous", "read", "{}", true)
            .unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
    }

    #[test]
    fn kiro_reasoning_and_code_events_emit_claude_blocks() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        let reasoning_event = wire::Event::Reasoning(json!({
            "reasoningContentEvent": {
                "text": "think first",
                "signature": "real-signature"
            }
        }));
        let code_event = wire::Event::Code {
            content: "visible answer".to_string(),
        };

        let bytes = process_event_to_sse(&mut builder, reasoning_event)
            .unwrap()
            .into_iter()
            .chain(process_event_to_sse(&mut builder, code_event).unwrap())
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("");

        assert!(bytes.contains("\"type\":\"thinking\""));
        assert!(bytes.contains("\"type\":\"thinking_delta\""));
        assert!(bytes.contains("\"thinking\":\"think first\""));
        assert!(bytes.contains("\"type\":\"signature_delta\""));
        assert!(bytes.contains("\"signature\":\"real-signature\""));
        assert!(bytes.contains("\"type\":\"text_delta\""));
        assert!(bytes.contains("\"text\":\"visible answer\""));
    }

    #[test]
    fn tool_leak_filter_preserves_undeclared_cross_frame_examples() {
        let mut filter = ToolLeakFilter::default();
        let first = filter.push_text(
            "before <function_calls><invoke name=\"Read\"><parameter name=\"file_",
            false,
        );
        let second = filter.push_text(
            "path\">Cargo.toml</parameter><parameter name=\"query\">a &amp; b &lt;c&gt;</parameter></invoke></function_calls> after",
            false,
        );
        let flush = filter.push_text("", true);
        let visible = first
            .into_iter()
            .chain(second)
            .chain(flush)
            .collect::<String>();
        let leaked = filter.take_deduped(&mut HashSet::new());

        assert_eq!(visible, "before <function_calls><invoke name=\"Read\"><parameter name=\"file_path\">Cargo.toml</parameter><parameter name=\"query\">a &amp; b &lt;c&gt;</parameter></invoke></function_calls> after");
        assert!(leaked.is_empty());
    }

    #[test]
    fn kiro_literal_tool_use_xml_does_not_escape_alongside_native_tool_event() {
        let bytes = event_stream_bytes(vec![
            (
                "assistantResponseEvent",
                json!({"content":"before <tool_use id=\"toolu_native\" name=\"Read\">{\"file_path\":\"Cargo.toml\"}</tool_use> after"}),
            ),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_native","name":"Read","input":"{\"file_path\":\"Cargo.toml\"}","stop":true}),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(
            message.pointer("/content/0/text"),
            Some(&json!("before  after"))
        );
        assert_eq!(message.pointer("/content/1/type"), Some(&json!("tool_use")));
        assert_eq!(message["content"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn kiro_literal_tool_use_filter_handles_split_tags_and_preserves_lookalikes() {
        let mut filter = ToolLeakFilter::default();
        let visible = [
            filter.push_text("before <tool_", false),
            filter.push_text("use id=\"x\">secret</tool_", false),
            filter.push_text("use> after <tool_user> stays", false),
            filter.push_text("", true),
        ]
        .into_iter()
        .flatten()
        .collect::<String>();
        assert_eq!(visible, "before  after <tool_user> stays");
        assert!(filter.take_deduped(&mut HashSet::new()).is_empty());

        let mut truncated = ToolLeakFilter::default();
        let visible = truncated
            .push_text("safe <tool_use id=\"x\">private", false)
            .into_iter()
            .chain(truncated.push_text("", true))
            .collect::<String>();
        assert_eq!(visible, "safe ");
    }

    #[test]
    fn sse_builder_preserves_examples_after_native_tool() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        let native = builder
            .tool_delta(
                "toolu_native",
                "Read",
                "{\"file_path\":\"Cargo.toml\"}",
                true,
            )
            .unwrap();
        assert!(!native.is_empty());
        let leaked_text = "visible <function_calls><invoke name=\"Read\"><parameter name=\"file_path\">Cargo.toml</parameter></invoke></function_calls>";
        let bytes = builder
            .assistant_delta(leaked_text)
            .into_iter()
            .chain(builder.final_events())
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("");

        assert!(bytes.contains("visible "));
        assert!(bytes.contains("<invoke"));
        assert!(!bytes.contains("toolleakfix"));
    }

    #[test]
    fn sse_builder_preserves_undeclared_invocations() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        let bytes = builder
            .assistant_delta("run <invoke name=\"Bash\"><parameter name=\"command\">pwd</parameter><parameter name=\"timeout\">30</parameter></invoke>")
            .into_iter()
            .chain(builder.final_events())
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("");

        assert!(bytes.contains("<invoke"));
        assert!(!bytes.contains("toolleakfix"));
        assert!(bytes.contains("\"stop_reason\":\"end_turn\""));
    }

    #[test]
    fn non_streaming_reasoning_block_includes_signature() {
        let bytes = event_stream_bytes(vec![(
            "reasoningContentEvent",
            json!({
                "reasoningContentEvent": {
                    "text": "private thought",
                    "signature": "non-stream-signature"
                }
            }),
        )]);

        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-opus-4-6",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message.pointer("/content/0/type"), Some(&json!("thinking")));
        assert_eq!(
            message.pointer("/content/0/thinking"),
            Some(&json!("private thought"))
        );
        assert_eq!(
            message.pointer("/content/0/signature"),
            Some(&json!("non-stream-signature"))
        );
    }

    #[test]
    fn non_streaming_reasoning_block_uses_fallback_signature() {
        let bytes = event_stream_bytes(vec![(
            "reasoningContentEvent",
            json!({
                "reasoningContentEvent": {
                    "text": "private thought"
                }
            }),
        )]);

        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-opus-4-6",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(
            message.pointer("/content/0/signature"),
            Some(&json!(THINKING_SIGNATURE_FALLBACK))
        );
    }

    #[test]
    fn non_streaming_preserves_tool_examples_as_text() {
        let bytes = event_stream_bytes(vec![
            (
                "assistantResponseEvent",
                json!({ "content": "before <function_calls><invoke name=\"Read\"><parameter name=\"file_path\">Cargo.toml</parameter>" }),
            ),
            (
                "assistantResponseEvent",
                json!({ "content": "</invoke></function_calls> after" }),
            ),
        ]);

        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert!(message["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("<invoke"));
        assert_eq!(message["content"].as_array().unwrap().len(), 1);
        assert_eq!(message["stop_reason"], "end_turn");
    }

    #[test]
    fn redacted_thinking_is_preserved() {
        let bytes = event_stream_bytes(vec![(
            "reasoningContentEvent",
            json!({ "reasoningContentEvent": { "redactedContent": "opaque" } }),
        )]);

        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-opus-4-6",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(
            message.pointer("/content/0/type"),
            Some(&json!("redacted_thinking"))
        );
        assert_eq!(message.pointer("/content/0/data"), Some(&json!("opaque")));
    }

    #[tokio::test]
    async fn malformed_reasoning_fields_fail_both_response_rails_without_a_success_terminal() {
        let bytes = event_stream_bytes(vec![
            ("assistantResponseEvent", json!({"content":"visible"})),
            (
                "reasoningContentEvent",
                json!({"reasoningContentEvent":{"redactedContent":{"secret":"kiro-reasoning-secret"}}}),
            ),
        ]);
        let error = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-opus-4-6",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
        assert!(!error.to_string().contains("kiro-reasoning-secret"));

        let upstream =
            futures_util::stream::iter([Bytes::from(bytes)]).map(Ok::<Bytes, reqwest::Error>);
        let output = kiro_event_stream_to_anthropic_sse(
            upstream,
            "claude-opus-4-6".to_string(),
            KiroToolNameRegistry::default(),
            Ok(KiroPromptCacheUsage::default()),
            None,
            None,
            1_000_000,
            None,
        )
        .collect::<Vec<_>>()
        .await;
        let errors = output
            .iter()
            .filter_map(|item| item.as_ref().err())
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert!(errors
            .iter()
            .any(|error| error.contains("KIRO_EVENT_STREAM_INVALID")));
        assert!(errors
            .iter()
            .all(|error| !error.contains("kiro-reasoning-secret")));
        assert!(!output
            .iter()
            .filter_map(|item| item.as_ref().ok())
            .any(|chunk| { String::from_utf8_lossy(chunk).contains("message_stop") }));
    }

    #[test]
    fn kiro_usage_events_are_emitted_in_final_claude_delta() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        builder.usage_event(
            "contextUsageEvent",
            &json!({ "contextUsagePercentage": 1.5 }),
        );
        builder.usage_event(
            "metricsEvent",
            &json!({
                "metricsEvent": {
                    "outputTokens": 42,
                    "cacheReadInputTokens": 7,
                    "cacheCreationInputTokens": 11
                }
            }),
        );

        let bytes = builder
            .final_events()
            .into_iter()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
            .collect::<Vec<_>>()
            .join("");

        assert!(bytes.contains("\"input_tokens\":14982"));
        assert!(bytes.contains("\"output_tokens\":42"));
        assert!(bytes.contains("\"cache_read_input_tokens\":7"));
        assert!(bytes.contains("\"cache_creation_input_tokens\":11"));
    }

    #[test]
    fn kiro_prompt_cache_miss_then_hit_from_cache_control() {
        let cache = KiroPromptCache::new(None);
        let body = json!({
            "model": "claude-opus-4-7",
            "system": [
                {
                    "type": "text",
                    "text": "You are a coding agent. ".repeat(200),
                    "cache_control": { "type": "ephemeral", "ttl": "5m" }
                }
            ],
            "messages": [
                {
                    "role": "user",
                    "content": "hello"
                }
            ]
        });

        let first = compute_kiro_prompt_cache_usage_with_cache(&body, &cache);
        assert!(first.cache_covered_estimate > 0);
        assert_eq!(first.cache_read_estimate, 0);

        let second = compute_kiro_prompt_cache_usage_with_cache(&body, &cache);
        assert_eq!(second.cache_read_estimate, first.cache_covered_estimate);
    }

    #[test]
    fn kiro_prompt_cache_isolated_by_provider_account_route_and_session_namespace() {
        let cache = KiroPromptCache::new(None);
        let body = json!({
            "model": "claude-opus-4-7",
            "system": [{
                "type": "text",
                "text": "shared prompt",
                "cache_control": {"type": "ephemeral"}
            }],
            "messages": [{"role": "user", "content": "hello"}]
        });

        let first = compute_kiro_prompt_cache_usage_scoped_with_cache(
            &body,
            "provider:a:account:a:route:claude:session:a",
            &cache,
        );
        let isolated = compute_kiro_prompt_cache_usage_scoped_with_cache(
            &body,
            "provider:a:account:b:route:claude:session:a",
            &cache,
        );
        let hit = compute_kiro_prompt_cache_usage_scoped_with_cache(
            &body,
            "provider:a:account:a:route:claude:session:a",
            &cache,
        );

        assert!(first.cache_covered_estimate > 0);
        assert_eq!(isolated.cache_read_estimate, 0);
        assert_eq!(
            isolated.cache_covered_estimate,
            first.cache_covered_estimate
        );
        assert_eq!(hit.cache_read_estimate, first.cache_covered_estimate);
    }

    #[test]
    fn kiro_prompt_cache_signature_ignores_object_key_order() {
        let cache = KiroPromptCache::new(None);
        let first = json!({
            "tools": [
                {
                    "name": "Read",
                    "description": "Read files",
                    "input_schema": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string", "description": "Path" }
                        }
                    },
                    "cache_control": { "type": "ephemeral" }
                }
            ],
            "messages": [{ "role": "user", "content": "hello" }]
        });
        let second = json!({
            "tools": [
                {
                    "cache_control": { "type": "ephemeral" },
                    "input_schema": {
                        "properties": {
                            "path": { "description": "Path", "type": "string" }
                        },
                        "type": "object"
                    },
                    "description": "Read files",
                    "name": "Read"
                }
            ],
            "messages": [{ "content": "hello", "role": "user" }]
        });

        let miss = compute_kiro_prompt_cache_usage_with_cache(&first, &cache);
        let hit = compute_kiro_prompt_cache_usage_with_cache(&second, &cache);

        assert!(miss.cache_covered_estimate > 0);
        assert_eq!(hit.cache_read_estimate, miss.cache_covered_estimate);
    }

    #[test]
    fn kiro_prompt_cache_tokens_are_subtracted_from_fresh_input() {
        let mut usage = KiroUsageAccumulator::default();
        usage.set_prompt_cache_usage(KiroPromptCacheUsage {
            cache_read_estimate: 700,
            cache_covered_estimate: 730,
            prompt_total_estimate: 1_000,
            decision: crate::proxy::kiro_prompt_cache::CacheDecision::Explicit,
        });
        usage.apply_event(
            "metricsEvent",
            &json!({ "metricsEvent": { "inputTokens": 1_000, "outputTokens": 9 } }),
        );

        let usage = usage.final_usage(1);
        assert_eq!(usage.input_tokens, 270);
        assert_eq!(usage.output_tokens, 9);
        assert_eq!(usage.cache_read_tokens, 700);
        assert_eq!(usage.cache_creation_tokens, 30);
        assert_eq!(usage.cache_usage_source, "local_prompt_cache_estimate");
        assert_eq!(usage.cache_usage_decision, Some("explicit"));
        assert_eq!(
            usage.input_tokens + usage.cache_creation_tokens + usage.cache_read_tokens,
            1_000
        );
    }

    #[test]
    fn kiro_upstream_explicit_zero_cache_usage_overrides_local_estimate() {
        let mut usage = KiroUsageAccumulator::default();
        usage.set_prompt_cache_usage(KiroPromptCacheUsage {
            cache_read_estimate: 700,
            cache_covered_estimate: 730,
            prompt_total_estimate: 1_000,
            decision: crate::proxy::kiro_prompt_cache::CacheDecision::Explicit,
        });
        usage.apply_event(
            "messageMetadataEvent",
            &json!({
                "messageMetadataEvent": {
                    "tokenUsage": {
                        "uncachedInputTokens": 1_000,
                        "cacheReadInputTokens": 0,
                        "cacheWriteInputTokens": 0,
                        "outputTokens": 12
                    }
                }
            }),
        );

        let usage = usage.final_usage(1);
        assert_eq!(usage.input_tokens, 1_000);
        assert_eq!(usage.cache_read_tokens, 0);
        assert_eq!(usage.cache_creation_tokens, 0);
        assert_eq!(usage.cache_usage_source, "upstream_token_usage");
        assert_eq!(usage.cache_usage_decision, None);
    }

    #[test]
    fn kiro_metadata_zero_input_snapshot_overrides_context_and_prior_metrics() {
        let mut usage = KiroUsageAccumulator::with_context_window(1_000_000);
        usage.apply_event(
            "contextUsageEvent",
            &json!({ "contextUsagePercentage": 2.0 }),
        );
        usage.apply_event("metricsEvent", &json!({ "inputTokens": 123 }));
        usage.apply_event(
            "metadataEvent",
            &json!({ "tokenUsage": { "outputTokens": 9 } }),
        );

        let final_usage = usage.final_usage(1);
        assert_eq!(final_usage.input_tokens, 0);
        assert_eq!(final_usage.output_tokens, 9);
        assert_eq!(final_usage.cache_read_tokens, 0);
        assert_eq!(final_usage.cache_creation_tokens, 0);
        assert_eq!(final_usage.cache_usage_source, "upstream_token_usage");

        usage.apply_event(
            "metricsEvent",
            &json!({ "inputTokens": 77, "outputTokens": 77 }),
        );
        usage.apply_event(
            "contextUsageEvent",
            &json!({ "contextUsagePercentage": 5.0 }),
        );
        assert_eq!(usage.final_usage(1).input_tokens, 0);
        assert_eq!(usage.final_usage(1).output_tokens, 9);

        usage.apply_event(
            "metadataEvent",
            &json!({ "tokenUsage": { "uncachedInputTokens": 42, "outputTokens": 3 } }),
        );
        assert_eq!(usage.final_usage(1).input_tokens, 42);
        assert_eq!(usage.final_usage(1).output_tokens, 3);

        usage.apply_event(
            "metadataEvent",
            &json!({ "tokenUsage": { "uncachedInputTokens": 4 } }),
        );
        assert_eq!(usage.final_usage(1).input_tokens, 4);
        assert_eq!(usage.final_usage(1).output_tokens, 0);
    }

    #[test]
    fn kiro_metrics_input_overrides_context_usage_when_available() {
        let mut usage = KiroUsageAccumulator::with_context_window(1_000_000);
        usage.apply_event(
            "contextUsageEvent",
            &json!({ "contextUsageEvent": { "contextUsagePercentage": 2.0 } }),
        );
        usage.apply_event(
            "metricsEvent",
            &json!({ "inputTokens": 123, "outputTokens": 9 }),
        );

        let usage = usage.final_usage(1);
        assert_eq!(usage.input_tokens, 123);
        assert_eq!(usage.output_tokens, 9);
    }

    #[test]
    fn kiro_metrics_input_keeps_priority_when_context_arrives_later() {
        let mut usage = KiroUsageAccumulator::default();
        usage.apply_event(
            "metricsEvent",
            &json!({ "metricsEvent": { "inputTokens": 123, "outputTokens": 9 } }),
        );
        usage.apply_event(
            "contextUsageEvent",
            &json!({ "contextUsagePercentage": 2.0 }),
        );

        let usage = usage.final_usage(1);
        assert_eq!(usage.input_tokens, 123);
        assert_eq!(usage.output_tokens, 9);
    }

    #[test]
    fn kiro_context_output_subtraction_remains_shadow_only_without_live_receipt() {
        let mut usage = KiroUsageAccumulator::with_context_window(100);
        usage.apply_event(
            "contextUsageEvent",
            &json!({ "contextUsagePercentage": 80.0 }),
        );
        usage.apply_event("metricsEvent", &json!({ "outputTokens": 9 }));
        let reported = usage.final_usage(9);
        let shadow_input = usage
            .context_input_tokens
            .unwrap()
            .saturating_sub(reported.output_tokens)
            .max(0);
        assert_eq!((reported.input_tokens, reported.output_tokens), (80, 9));
        assert_eq!(shadow_input, 71);

        usage.apply_event("metricsEvent", &json!({ "inputTokens": 123 }));
        assert_eq!(usage.final_usage(9).input_tokens, 123);
        usage.apply_event(
            "messageMetadataEvent",
            &json!({ "tokenUsage": { "uncachedInputTokens": 100, "cacheReadInputTokens": 0, "cacheWriteInputTokens": 0, "outputTokens": 9 } }),
        );
        let reported = usage.final_usage(9);
        assert_eq!(reported.input_tokens, 100);
        assert_eq!(reported.cache_read_tokens, 0);
        assert_eq!(reported.cache_creation_tokens, 0);
    }

    #[test]
    fn kiro_metadata_token_usage_is_parsed() {
        let mut usage = KiroUsageAccumulator::default();
        usage.apply_event(
            "messageMetadataEvent",
            &json!({
                "messageMetadataEvent": {
                    "tokenUsage": {
                        "uncachedInputTokens": 200,
                        "cacheReadInputTokens": 70,
                        "cacheWriteInputTokens": 30,
                        "outputTokens": 12
                    }
                }
            }),
        );

        let usage = usage.final_usage(1);
        assert_eq!(usage.input_tokens, 200);
        assert_eq!(usage.cache_read_tokens, 70);
        assert_eq!(usage.cache_creation_tokens, 30);
        assert_eq!(usage.output_tokens, 12);
    }

    #[test]
    fn detects_kiro_quota_and_account_throttle_errors() {
        let quota = br#"{"error":{"reason":"OVERAGE_REQUEST_LIMIT_EXCEEDED"}}"#;
        assert_eq!(
            classify_throttle(reqwest::StatusCode::FORBIDDEN, quota),
            Some(KiroThrottleClass::QuotaExhausted)
        );
        assert_eq!(
            classify_throttle(
                reqwest::StatusCode::TOO_MANY_REQUESTS,
                b"Due to suspicious activity, we are imposing temporary limits"
            ),
            Some(KiroThrottleClass::SuspiciousActivity)
        );
        assert_eq!(
            classify_throttle(reqwest::StatusCode::TOO_MANY_REQUESTS, b"busy"),
            Some(KiroThrottleClass::OrdinaryOverload)
        );
        assert_eq!(
            classify_throttle(reqwest::StatusCode::SERVICE_UNAVAILABLE, b"busy"),
            None
        );
        assert_eq!(
            classify_throttle(
                reqwest::StatusCode::TOO_MANY_REQUESTS,
                br#"{"message":"MONTHLY_REQUEST_COUNT-like text","reason":"OTHER"}"#
            ),
            Some(KiroThrottleClass::OrdinaryOverload)
        );
    }

    #[test]
    fn local_token_count_only_treats_content_blocks_as_images() {
        let tool_input = json!({
            "messages": [
                {
                    "role": "assistant",
                    "content": [{
                        "type": "tool_use",
                        "id": "toolu_1",
                        "name": "classify",
                        "input": {"type": "image", "label": "diagram"}
                    }]
                },
                {"role": "user", "content": "continue"}
            ]
        });
        assert!(count_input_tokens(&tool_input).unwrap() > 0);

        let missing_image_data = json!({
            "messages": [{
                "role": "user",
                "content": [{"type": "image", "source": {"type": "base64"}}]
            }]
        });
        let error = count_input_tokens(&missing_image_data).unwrap_err();
        assert!(error.message.contains("base64 data"));
    }

    #[test]
    fn schema_normalization_forces_object_and_recovers_top_level_variant() {
        let normalized = normalize_schema(json!({
            "type": "array",
            "oneOf": [
                {
                    "type": "object",
                    "properties": {"paths": {"type": "array", "items": {"type": "string"}}},
                    "required": ["paths"],
                    "additionalProperties": false
                },
                {"type": "string"}
            ]
        }));
        assert_eq!(normalized.get("type"), Some(&json!("object")));
        assert!(normalized.get("oneOf").is_none());
        assert_eq!(
            normalized.pointer("/properties/paths/type"),
            Some(&json!("array"))
        );
        assert_eq!(normalized.get("required"), Some(&json!(["paths"])));
        assert_eq!(normalized.get("additionalProperties"), Some(&json!(false)));
    }

    #[test]
    fn schema_normalization_strips_combinator_without_object_variant() {
        let normalized = normalize_schema(json!({
            "anyOf": [{"type": "string"}, {"type": "number"}]
        }));
        assert_eq!(normalized.get("type"), Some(&json!("object")));
        assert!(normalized.get("anyOf").is_none());
        assert_eq!(normalized.get("properties"), Some(&json!({})));
    }

    #[test]
    fn tool_schema_rejects_ambiguous_top_level_object_alternatives() {
        for combinator in ["oneOf", "anyOf", "allOf"] {
            let mut schema = json!({});
            schema[combinator] = json!([
                {
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "required": ["path"]
                },
                {
                    "type": "object",
                    "properties": {"query": {"type": "string"}},
                    "required": ["query"]
                }
            ]);
            let tools = json!([{"name":"lookup","input_schema":schema}]);
            let error = convert_tools(
                Some(&tools),
                &mut HashMap::new(),
                &mut KiroToolNameRegistry::default(),
                ToolCompatibilityMode::Raw,
            )
            .expect_err("multiple object branches cannot be collapsed to one tool schema");
            assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        }
    }

    #[test]
    fn tool_schema_rejects_top_level_combinators_without_one_explicit_object() {
        for schema in [
            json!({"oneOf": [{"type": "string"}, {"type": "number"}]}),
            json!({"oneOf": [{"type": "object"}, {"type": "string"}]}),
            json!({"oneOf": [{"properties": {"path": {"type": "string"}}}]}),
            json!({"oneOf": []}),
            json!({"oneOf": {"type": "object"}}),
            json!({"oneOf": [{"type": ["object", "string"]}]}),
            json!({"allOf": [{"type": "object"}], "properties": {"path": {"type": "string"}}}),
        ] {
            let tools = json!([{"name": "lookup", "input_schema": schema}]);
            let error = convert_tools(
                Some(&tools),
                &mut HashMap::new(),
                &mut KiroToolNameRegistry::default(),
                ToolCompatibilityMode::Raw,
            )
            .expect_err("unsupported top-level combination cannot be silently stripped");
            assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        }
    }

    #[test]
    fn claude_code_single_object_variant_maps_builtin_property_names() {
        let tools = json!([{
            "name": "Read",
            "input_schema": {
                "oneOf": [{
                    "type": "object",
                    "properties": {"file_path": {"type": "string"}},
                    "required": ["file_path"]
                }]
            }
        }]);
        let converted = convert_tools(
            Some(&tools),
            &mut HashMap::new(),
            &mut KiroToolNameRegistry::default(),
            ToolCompatibilityMode::ClaudeCode,
        )
        .unwrap();
        let schema = &converted[0]["toolSpecification"]["inputSchema"]["json"];
        assert_eq!(converted[0]["toolSpecification"]["name"], "read_file");
        assert!(schema.pointer("/properties/path").is_some());
        assert_eq!(schema["required"], json!(["path"]));
        assert!(schema.pointer("/properties/file_path").is_none());
    }

    #[test]
    fn claude_code_builtin_schema_rejects_colliding_alias_properties() {
        let tools = json!([{
            "name": "Write",
            "input_schema": {
                "type": "object",
                "properties": {
                    "file_path": {"type": "string"},
                    "path": {"type": "integer"}
                },
                "required": ["file_path", "path"]
            }
        }]);
        let error = convert_tools(
            Some(&tools),
            &mut HashMap::new(),
            &mut KiroToolNameRegistry::default(),
            ToolCompatibilityMode::ClaudeCode,
        )
        .expect_err("two client properties cannot map onto one Kiro property");
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
    }

    #[test]
    fn claude_code_history_rejects_colliding_builtin_input_aliases() {
        let body = json!({
            "model": "claude-sonnet-4-8",
            "messages": [
                {"role":"user","content":"write a file"},
                {"role":"assistant","content":[{
                    "type":"tool_use","id":"toolu_alias","name":"Write",
                    "input":{"file_path":"safe.txt","path":"other.txt","content":"hello"}
                }]},
                {"role":"user","content":[{
                    "type":"tool_result","tool_use_id":"toolu_alias","content":"ok"
                }]}
            ],
            "tools":[{"name":"Write","input_schema":{
                "type":"object","properties":{"file_path":{"type":"string"}}
            }}]
        });
        let result =
            anthropic_to_kiro_request(&body, &test_account(), ToolCompatibilityMode::ClaudeCode);
        assert!(
            result.is_err(),
            "ambiguous history input must fail before wire encoding"
        );
    }

    #[test]
    fn claude_code_read_pages_inside_single_object_variant_is_preserved() {
        let tools = json!([{
            "name": "Read",
            "input_schema": {"oneOf": [{
                "type": "object",
                "properties": {"pages": {"type": "string"}}
            }]}
        }]);
        let converted = convert_tools(
            Some(&tools),
            &mut HashMap::new(),
            &mut KiroToolNameRegistry::default(),
            ToolCompatibilityMode::ClaudeCode,
        )
        .unwrap();
        assert_eq!(converted[0]["toolSpecification"]["name"], "Read");
        assert_eq!(
            converted[0]["toolSpecification"]["inputSchema"]["json"]["properties"]["pages"]["type"],
            "string"
        );
    }

    #[test]
    fn non_streaming_tool_json_requires_valid_stopped_input() {
        let valid = event_stream_bytes(vec![
            (
                "toolUseEvent",
                json!({
                    "toolUseId": "toolu_1",
                    "name": "Read",
                    "input": "{\"file_",
                    "stop": false
                }),
            ),
            (
                "toolUseEvent",
                json!({
                    "toolUseId": "toolu_1",
                    "name": "Read",
                    "input": "path\":\"Cargo.toml\"}",
                    "stop": true
                }),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &valid,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(
            message.pointer("/content/0/input/file_path"),
            Some(&json!("Cargo.toml"))
        );

        let invalid = event_stream_bytes(vec![(
            "toolUseEvent",
            json!({
                "toolUseId": "toolu_invalid",
                "name": "Read",
                "input": "{\"file_path\":",
                "stop": true
            }),
        )]);
        let error = kiro_event_bytes_to_anthropic_json(
            &invalid,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "TOOL_JSON_INVALID");

        let incomplete = event_stream_bytes(vec![(
            "toolUseEvent",
            json!({
                "toolUseId": "toolu_incomplete",
                "name": "Read",
                "input": "{\"file_path\":",
                "stop": false
            }),
        )]);
        let error = kiro_event_bytes_to_anthropic_json(
            &incomplete,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "TOOL_JSON_INCOMPLETE");
        assert!(!error.to_string().contains("file_path"));
    }

    #[tokio::test]
    async fn tool_use_fragments_preserve_one_id_and_name_binding() {
        for events in [
            vec![
                json!({"toolUseId":"toolu_bound","name":"Read","input":"{\"x\":","stop":false}),
                json!({"toolUseId":"toolu_bound","name":"Write","input":"1}","stop":true}),
            ],
            vec![
                json!({"toolUseId":"toolu_bound","name":"Read","input":"{}","stop":true}),
                json!({"toolUseId":"toolu_bound","name":"Read","input":"{}","stop":true}),
            ],
        ] {
            let bytes = event_stream_bytes(
                events
                    .iter()
                    .cloned()
                    .map(|event| ("toolUseEvent", event))
                    .collect(),
            );
            let error = kiro_event_bytes_to_anthropic_json(
                &bytes,
                "claude-sonnet-4-8",
                &HashMap::new(),
                KiroPromptCacheUsage::default(),
            )
            .unwrap_err();
            assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");

            let upstream =
                futures_util::stream::iter(vec![Ok::<Bytes, reqwest::Error>(Bytes::from(bytes))]);
            let output = kiro_event_stream_to_claude_sse(
                upstream,
                "claude-sonnet-4-8".to_string(),
                HashMap::new(),
                &json!({"model":"claude-sonnet-4-8","messages":[]}),
            )
            .collect::<Vec<_>>()
            .await;
            assert!(output.iter().any(|item| item
                .as_ref()
                .is_err_and(|error| { error.to_string().contains("KIRO_EVENT_STREAM_INVALID") })));
            assert!(!output
                .iter()
                .filter_map(|item| item.as_ref().ok())
                .any(|chunk| { String::from_utf8_lossy(chunk).contains("event: message_stop") }));

            let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
            let mut rejected = false;
            for event in events {
                rejected |= builder
                    .tool_delta(
                        "toolu_bound",
                        event["name"].as_str().unwrap(),
                        event["input"].as_str().unwrap(),
                        event["stop"].as_bool().unwrap(),
                    )
                    .is_err();
            }
            assert!(rejected, "streaming builder must reject identity drift");
        }

        let completed = event_stream_bytes(vec![
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_bound","name":"","input":"{\"x\":","stop":false}),
            ),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_bound","name":"Read","input":"1}","stop":true}),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &completed,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message["content"][0]["name"], "Read");
        assert_eq!(message["content"][0]["input"], json!({"x":1}));
    }

    #[test]
    fn non_streaming_drops_only_the_invalid_tool_and_keeps_valid_output() {
        let mixed_tools = event_stream_bytes(vec![
            (
                "toolUseEvent",
                json!({
                    "toolUseId": "toolu_good",
                    "name": "Read",
                    "input": "{\"file_path\":\"Cargo.toml\"}",
                    "stop": true
                }),
            ),
            (
                "toolUseEvent",
                json!({
                    "toolUseId": "toolu_bad",
                    "name": "Write",
                    "input": "{\"file_path\":",
                    "stop": true
                }),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &mixed_tools,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();

        assert_eq!(message.pointer("/content/0/id"), Some(&json!("toolu_good")));
        assert_eq!(
            message.pointer("/content/0/input/file_path"),
            Some(&json!("Cargo.toml"))
        );
        assert_eq!(message.pointer("/content/1"), None);
        assert_eq!(message.get("stop_reason"), Some(&json!("tool_use")));
        assert!(
            message
                .pointer("/usage/output_tokens")
                .and_then(Value::as_i64)
                .unwrap()
                > 0
        );

        let text_and_bad_tool = event_stream_bytes(vec![
            (
                "assistantResponseEvent",
                json!({"content": "Partial but usable answer."}),
            ),
            (
                "toolUseEvent",
                json!({
                    "toolUseId": "toolu_bad",
                    "name": "Write",
                    "input": "{\"file_path\":",
                    "stop": true
                }),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &text_and_bad_tool,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(
            message.pointer("/content/0/text"),
            Some(&json!("Partial but usable answer."))
        );
        assert_eq!(message.pointer("/content/1"), None);
        assert_eq!(message.get("stop_reason"), Some(&json!("end_turn")));
    }

    #[test]
    fn kiro_unstopped_zero_byte_tools_recover_in_both_surfaces() {
        let bytes = event_stream_bytes(vec![
            ("assistantResponseEvent", json!({"content":"before"})),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_z","name":"Read","input":"","stop":false}),
            ),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_a","name":"Write","input":"","stop":false}),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message["content"][0]["text"], "before");
        assert_eq!(message["content"][1]["id"], "toolu_a");
        assert_eq!(message["content"][1]["input"], json!({}));
        assert_eq!(message["content"][2]["id"], "toolu_z");
        assert_eq!(message["content"][2]["input"], json!({}));
        assert_eq!(message["stop_reason"], "tool_use");

        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        let mut output = builder.assistant_delta("before");
        assert!(builder
            .tool_delta("toolu_z", "Read", "", false)
            .unwrap()
            .is_empty());
        assert!(builder
            .tool_delta("toolu_a", "Write", "", false)
            .unwrap()
            .is_empty());
        output.extend(builder.finish_events().unwrap());
        let output = output
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();
        assert!(output.find("toolu_a").unwrap() < output.find("toolu_z").unwrap());
        assert!(output.contains("\"stop_reason\":\"tool_use\""));
        assert!(output.contains("event: message_stop"));
    }

    #[test]
    fn kiro_unstopped_whitespace_only_tool_matches_stopped_empty_input() {
        let bytes = event_stream_bytes(vec![(
            "toolUseEvent",
            json!({"toolUseId":"toolu_whitespace","name":"Read","input":" \n\t ","stop":false}),
        )]);
        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message["content"][0]["id"], "toolu_whitespace");
        assert_eq!(message["content"][0]["input"], json!({}));

        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        assert!(builder
            .tool_delta("toolu_whitespace", "Read", " \n\t ", false)
            .unwrap()
            .is_empty());
        let output = builder
            .finish_events()
            .unwrap()
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();
        assert!(output.contains("toolu_whitespace"));
        assert!(output.contains("\"stop_reason\":\"tool_use\""));
        assert!(output.contains("event: message_stop"));
    }

    #[test]
    fn kiro_unstopped_nonempty_tool_is_error_before_success_terminal() {
        let bytes = event_stream_bytes(vec![
            ("assistantResponseEvent", json!({"content":"before"})),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_empty","name":"Read","input":"","stop":false}),
            ),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_half","name":"Write","input":"{\"x\":" ,"stop":false}),
            ),
        ]);
        let error = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "TOOL_JSON_INCOMPLETE");

        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        builder.assistant_delta("before");
        assert!(builder
            .tool_delta("toolu_empty", "Read", "", false)
            .unwrap()
            .is_empty());
        assert!(builder
            .tool_delta("toolu_half", "Write", "{\"x\":", false)
            .unwrap()
            .is_empty());
        assert_eq!(
            builder.finish_events().unwrap_err().code(),
            "TOOL_JSON_INCOMPLETE"
        );
    }

    #[tokio::test]
    async fn malformed_tool_errors_do_not_echo_upstream_identifiers() {
        for (input, stop, code) in [
            ("{\"x\":", true, "TOOL_JSON_INVALID"),
            ("{\"x\":", false, "TOOL_JSON_INCOMPLETE"),
        ] {
            let secret = "Bearer_tool_private_marker";
            let bytes = event_stream_bytes(vec![(
                "toolUseEvent",
                json!({"toolUseId": secret, "name": secret, "input": input, "stop": stop}),
            )]);
            let error = kiro_event_bytes_to_anthropic_json(
                &bytes,
                "claude-sonnet-4-8",
                &HashMap::new(),
                KiroPromptCacheUsage::default(),
            )
            .unwrap_err();
            assert_eq!(error.code(), code);
            assert!(!error.to_string().contains(secret));

            let upstream =
                futures_util::stream::iter(vec![Ok::<Bytes, reqwest::Error>(Bytes::from(bytes))]);
            let output = kiro_event_stream_to_claude_sse(
                upstream,
                "claude-sonnet-4-8".to_string(),
                HashMap::new(),
                &json!({"model": "claude-sonnet-4-8", "messages": []}),
            );
            tokio::pin!(output);
            assert!(output.next().await.unwrap().is_ok());
            let error = output.next().await.unwrap().unwrap_err();
            assert!(!error.to_string().contains(secret));
        }
    }

    #[test]
    fn kiro_unstopped_empty_tool_restores_request_scoped_namespace() {
        let mut tool_name_map = HashMap::new();
        tool_name_map.insert("mcp__repo__read".to_string(), "mcp__repo__read".to_string());
        let bytes = event_stream_bytes(vec![(
            "toolUseEvent",
            json!({"toolUseId":"toolu_namespace","name":"read","input":"","stop":false}),
        )]);
        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &tool_name_map,
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message["content"][0]["name"], "mcp__repo__read");
        assert_eq!(message["content"][0]["input"], json!({}));

        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), tool_name_map);
        builder
            .tool_delta("toolu_namespace", "read", "", false)
            .unwrap();
        let output = builder
            .finish_events()
            .unwrap()
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();
        assert!(output.contains("mcp__repo__read"));
    }

    #[test]
    fn kiro_tool_without_any_name_cannot_become_a_successful_tool_call() {
        for (label, tool_event) in [
            (
                "stopped",
                json!({"toolUseId":"toolu_missing","input":"{}","stop":true}),
            ),
            (
                "unstopped empty",
                json!({"toolUseId":"toolu_missing","input":"","stop":false}),
            ),
        ] {
            let bytes = event_stream_bytes(vec![("toolUseEvent", tool_event)]);
            let error = kiro_event_bytes_to_anthropic_json(
                &bytes,
                "claude-sonnet-4-8",
                &HashMap::new(),
                KiroPromptCacheUsage::default(),
            )
            .unwrap_err();
            assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID", "{label}");

            let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
            if label == "stopped" {
                assert_eq!(
                    builder
                        .tool_delta("toolu_missing", "", "{}", true)
                        .unwrap_err()
                        .code(),
                    "KIRO_EVENT_STREAM_INVALID"
                );
            } else {
                assert!(builder
                    .tool_delta("toolu_missing", "", "", false)
                    .unwrap()
                    .is_empty());
                assert_eq!(
                    builder.finish_events().unwrap_err().code(),
                    "KIRO_EVENT_STREAM_INVALID"
                );
            }
        }
    }

    #[test]
    fn kiro_tool_continuation_may_omit_a_previously_supplied_name() {
        let bytes = event_stream_bytes(vec![
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_named","name":"Read","input":"{","stop":false}),
            ),
            (
                "toolUseEvent",
                json!({"toolUseId":"toolu_named","input":"}","stop":true}),
            ),
        ]);
        let message = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap();
        assert_eq!(message["content"][0]["name"], "Read");
        assert_eq!(message["content"][0]["input"], json!({}));
    }

    #[test]
    fn streaming_drops_only_the_invalid_tool_and_counts_valid_tool_tokens() {
        let mut builder = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        let mut output = builder
            .tool_delta("toolu_good", "Read", "{\"file_path\":\"Cargo.toml\"}", true)
            .unwrap();
        assert!(builder
            .tool_delta("toolu_bad", "Write", "{\"file_path\":", true)
            .unwrap()
            .is_empty());
        output.extend(builder.finish_events().unwrap());
        let output = output
            .into_iter()
            .map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
            .collect::<String>();

        assert!(output.contains("toolu_good"), "{output}");
        assert!(!output.contains("toolu_bad"), "{output}");
        assert!(output.contains("\"stop_reason\":\"tool_use\""), "{output}");
        assert!(!output.contains("\"output_tokens\":0"), "{output}");

        let mut invalid_only = SseBuilder::new("claude-sonnet-4-8".to_string(), HashMap::new());
        assert!(invalid_only
            .tool_delta("toolu_bad", "Write", "{\"file_path\":", true)
            .unwrap()
            .is_empty());
        assert_eq!(
            invalid_only.finish_events().unwrap_err().code(),
            "TOOL_JSON_INVALID"
        );
    }

    #[test]
    fn tool_json_accumulator_bounds_fragments_across_frames() {
        let mut accumulator = ToolJsonAccumulator::with_max_buffered_bytes(8);
        assert!(accumulator
            .push(
                "toolu_limit",
                "Write",
                "{\"x\":",
                false,
                &KiroToolNameRegistry::default(),
            )
            .unwrap()
            .is_none());
        let error = accumulator
            .push(
                "toolu_limit",
                "Write",
                "1234",
                true,
                &KiroToolNameRegistry::default(),
            )
            .unwrap_err();
        assert!(matches!(
            error,
            KiroToolJsonError::Limit {
                bytes: 9,
                max: 8,
                ..
            }
        ));
        assert_eq!(error.code(), "TOOL_JSON_LIMIT");
        assert!(!error.to_string().contains("toolu_limit"));
    }

    #[tokio::test]
    async fn streaming_tool_json_emits_nothing_before_the_stop_fragment() {
        let (sender, receiver) = tokio::sync::mpsc::channel::<Bytes>(4);
        let upstream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|bytes| (bytes, receiver))
        })
        .map(Ok::<Bytes, reqwest::Error>);
        let stream = kiro_event_stream_to_claude_sse(
            upstream,
            "claude-sonnet-4-8".to_string(),
            HashMap::new(),
            &json!({"model": "claude-sonnet-4-8", "messages": []}),
        );
        tokio::pin!(stream);
        let initial = stream.next().await.unwrap().unwrap();
        assert!(!String::from_utf8_lossy(&initial).contains("file_"));

        sender
            .send(Bytes::from(fixture_event_frame(
                "toolUseEvent",
                &json!({
                    "toolUseId": "toolu_gate",
                    "name": "Read",
                    "input": "{\"file_",
                    "stop": false
                }),
            )))
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(25), stream.next())
                .await
                .is_err()
        );

        sender
            .send(Bytes::from(fixture_event_frame(
                "toolUseEvent",
                &json!({
                    "toolUseId": "toolu_gate",
                    "name": "Read",
                    "input": "path\":\"Cargo.toml\"}",
                    "stop": true
                }),
            )))
            .await
            .unwrap();
        let mut emitted = String::new();
        for _ in 0..4 {
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(1), stream.next())
                .await
                .expect("completed tool JSON should emit promptly")
                .expect("Kiro stream should remain open")
                .expect("completed tool JSON should be valid");
            emitted.push_str(&String::from_utf8_lossy(&chunk));
            if emitted.contains("input_json_delta") {
                break;
            }
        }
        assert!(emitted.contains("toolu_gate"), "{emitted}");
        assert!(emitted.contains("input_json_delta"), "{emitted}");
        assert!(emitted.contains("Cargo.toml"), "{emitted}");
        drop(sender);
    }

    #[tokio::test]
    async fn local_message_start_and_partial_bytes_do_not_satisfy_first_frame_deadline() {
        let (sender, receiver) = tokio::sync::mpsc::channel::<Bytes>(2);
        let upstream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|bytes| (bytes, receiver))
        })
        .map(Ok::<Bytes, reqwest::Error>);
        let frame = fixture_event_frame("assistantResponseEvent", &json!({"content": "too late"}));
        let stream = kiro_event_stream_to_claude_sse_scoped_with_timeouts(
            upstream,
            "claude-sonnet-4-8".to_string(),
            HashMap::new(),
            &json!({"model": "claude-sonnet-4-8", "messages": []}),
            "timeout-test",
            Some(tokio::time::Instant::now() + Duration::from_millis(30)),
            Some(Duration::from_secs(1)),
        );
        tokio::pin!(stream);

        let initial = stream.next().await.unwrap().unwrap();
        assert!(String::from_utf8_lossy(&initial).contains("message_start"));
        sender
            .send(Bytes::copy_from_slice(&frame[..frame.len() / 2]))
            .await
            .unwrap();
        let error = tokio::time::timeout(Duration::from_millis(150), stream.next())
            .await
            .expect("the absolute first-frame deadline must fire")
            .expect("the stream must emit a terminal error")
            .unwrap_err();
        assert!(error.to_string().contains("KIRO_EVENT_STREAM_TIMEOUT"));
        assert!(error.to_string().contains("first complete frame"));
    }

    #[tokio::test]
    async fn complete_frame_arms_idle_timeout_until_end_event() {
        let (sender, receiver) = tokio::sync::mpsc::channel::<Bytes>(2);
        let upstream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|bytes| (bytes, receiver))
        })
        .map(Ok::<Bytes, reqwest::Error>);
        let stream = kiro_event_stream_to_claude_sse_scoped_with_timeouts(
            upstream,
            "claude-sonnet-4-8".to_string(),
            HashMap::new(),
            &json!({"model": "claude-sonnet-4-8", "messages": []}),
            "idle-timeout-test",
            Some(tokio::time::Instant::now() + Duration::from_secs(1)),
            Some(Duration::from_millis(30)),
        );
        tokio::pin!(stream);

        let _initial = stream.next().await.unwrap().unwrap();
        sender
            .send(Bytes::from(fixture_event_frame(
                "contextUsageEvent",
                &json!({"contextUsagePercentage": 1.0}),
            )))
            .await
            .unwrap();
        let error = tokio::time::timeout(Duration::from_millis(150), stream.next())
            .await
            .expect("the inter-frame idle deadline must fire")
            .expect("the stream must emit a terminal error")
            .unwrap_err();
        assert!(error.to_string().contains("KIRO_EVENT_STREAM_TIMEOUT"));
        assert!(error.to_string().contains("between complete frames"));
    }

    #[tokio::test]
    async fn streaming_end_event_requires_upstream_eof_without_trailing_bytes() {
        let prefix = [
            fixture_event_frame("assistantResponseEvent", &json!({"content": "ok"})),
            fixture_event_frame("endEvent", &json!({})),
        ]
        .concat();
        let late = fixture_event_frame("assistantResponseEvent", &json!({"content": "late"}));
        for (name, tail) in [
            ("complete_frame", late.clone()),
            ("truncated_frame", late[..late.len() - 1].to_vec()),
        ] {
            let upstream =
                futures_util::stream::iter([Bytes::from(prefix.clone()), Bytes::from(tail)])
                    .map(Ok::<Bytes, reqwest::Error>);
            let stream = kiro_event_stream_to_anthropic_sse(
                upstream,
                "claude-sonnet-4-8".to_string(),
                KiroToolNameRegistry::default(),
                Ok(KiroPromptCacheUsage::default()),
                None,
                None,
                1_000_000,
                None,
            );
            let output: Vec<_> = stream.collect().await;
            assert!(
                output.iter().any(Result::is_err),
                "{name}: endEvent must not hide trailing bytes"
            );
            assert!(
                !output
                    .iter()
                    .filter_map(|item| item.as_ref().ok())
                    .any(|chunk| String::from_utf8_lossy(chunk).contains("message_stop")),
                "{name}: a failed stream must not emit message_stop"
            );
        }

        let upstream =
            futures_util::stream::iter([Bytes::from(prefix)]).map(Ok::<Bytes, reqwest::Error>);
        let stream = kiro_event_stream_to_anthropic_sse(
            upstream,
            "claude-sonnet-4-8".to_string(),
            KiroToolNameRegistry::default(),
            Ok(KiroPromptCacheUsage::default()),
            None,
            None,
            1_000_000,
            None,
        );
        let output: Vec<_> = stream.collect().await;
        assert!(output.iter().all(Result::is_ok));
        assert!(output
            .iter()
            .filter_map(|item| item.as_ref().ok())
            .any(|chunk| String::from_utf8_lossy(chunk).contains("message_stop")));
    }

    struct KiroR4UpstreamDrop(std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl Drop for KiroR4UpstreamDrop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    fn kiro_r4_observed_upstream(
        receiver: tokio::sync::mpsc::Receiver<Bytes>,
        dropped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> impl Stream<Item = Result<Bytes, reqwest::Error>> + Send {
        futures_util::stream::unfold(
            (receiver, KiroR4UpstreamDrop(dropped)),
            |(mut receiver, owner)| async move {
                receiver
                    .recv()
                    .await
                    .map(|bytes| (Ok(bytes), (receiver, owner)))
            },
        )
    }

    #[tokio::test]
    async fn kiro_r4_stream_cancel_drops_upstream_but_output_bytes_keep_their_owner() {
        use crate::infra::resident_memory::ResidentMemoryBudget;
        let parent = ResidentMemoryBudget::new(None);
        let budget = RequestMemoryBudget::with_parent(8 * 1024 * 1024, parent.clone());
        let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (sender, receiver) = tokio::sync::mpsc::channel(2);
        let upstream = kiro_r4_observed_upstream(receiver, dropped.clone());
        let mut stream = Box::pin(kiro_event_stream_to_anthropic_sse(
            upstream,
            "claude-sonnet-4-8".to_string(),
            KiroToolNameRegistry::default(),
            Ok(KiroPromptCacheUsage::default()),
            None,
            None,
            1_000_000,
            Some(budget.clone()),
        ));
        let initial = stream.next().await.unwrap().unwrap();
        sender
            .send(Bytes::from(fixture_event_frame(
                "assistantResponseEvent",
                &json!({"content":"retained output"}),
            )))
            .await
            .unwrap();
        let output = stream.next().await.unwrap().unwrap();
        drop(stream);
        drop(budget);
        assert!(dropped.load(std::sync::atomic::Ordering::Acquire));
        assert!(parent.snapshot().used_bytes > 0);
        drop(initial);
        drop(output);
        assert_eq!(parent.snapshot().used_bytes, 0);
        assert!(sender.send(Bytes::new()).await.is_err());
    }

    #[tokio::test]
    async fn kiro_r4_stream_eof_truncation_and_idle_timeout_release_parent_owners() {
        use crate::infra::resident_memory::ResidentMemoryBudget;
        for case in ["eof", "truncated", "idle_timeout"] {
            let parent = ResidentMemoryBudget::new(None);
            let budget = RequestMemoryBudget::with_parent(8 * 1024 * 1024, parent.clone());
            let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (sender, receiver) = tokio::sync::mpsc::channel(4);
            sender
                .send(Bytes::from(fixture_event_frame(
                    "assistantResponseEvent",
                    &json!({"content":"bounded stream"}),
                )))
                .await
                .unwrap();
            let mut sender = Some(sender);
            match case {
                "eof" => {
                    sender
                        .as_ref()
                        .unwrap()
                        .send(Bytes::from(fixture_event_frame("endEvent", &json!({}))))
                        .await
                        .unwrap();
                    drop(sender.take());
                }
                "truncated" => {
                    sender
                        .as_ref()
                        .unwrap()
                        .send(Bytes::copy_from_slice(
                            &fixture_event_frame(
                                "assistantResponseEvent",
                                &json!({"content":"late"}),
                            )[..10],
                        ))
                        .await
                        .unwrap();
                    drop(sender.take());
                }
                _ => {}
            }
            let output = tokio::time::timeout(
                Duration::from_secs(2),
                kiro_event_stream_to_anthropic_sse(
                    kiro_r4_observed_upstream(receiver, dropped.clone()),
                    "claude-sonnet-4-8".to_string(),
                    KiroToolNameRegistry::default(),
                    Ok(KiroPromptCacheUsage::default()),
                    None,
                    Some(Duration::from_millis(10)),
                    1_000_000,
                    Some(budget.clone()),
                )
                .collect::<Vec<_>>(),
            )
            .await
            .unwrap();
            assert_eq!(output.iter().any(Result::is_err), case != "eof", "{case}");
            let has_stop = output
                .iter()
                .filter_map(|item| item.as_ref().ok())
                .any(|bytes| String::from_utf8_lossy(bytes).contains("message_stop"));
            assert_eq!(has_stop, case == "eof", "{case}");
            assert!(dropped.load(std::sync::atomic::Ordering::Acquire), "{case}");
            drop(output);
            drop(budget);
            assert_eq!(parent.snapshot().used_bytes, 0, "{case}");
        }
    }

    #[test]
    fn detects_terminal_kiro_client_validation_reasons() {
        assert!(is_client_validation_error(
            br#"{"reason":"TOOL_SCHEMA_INVALID"}"#
        ));
        assert!(is_client_validation_error(
            br#"{"error":{"reason":"TOOL_USE_RESULT_MISMATCH"}}"#
        ));
        assert!(is_client_validation_error(
            b"upstream error: TOOL_USE_RESULT_MISMATCH"
        ));
        assert!(is_client_validation_error(
            b"Expected toolResult blocks for the previous toolUse blocks"
        ));
        assert!(!is_client_validation_error(
            br#"{"message":"documentation mentions TOOL_SCHEMA_INVALID"}"#
        ));
        assert!(!is_client_validation_error(
            br#"{"__type":"ValidationException","message":"temporary"}"#
        ));
    }

    #[test]
    // Historical compact_contract_is_disabled_for_kiro_and_amazon_q_only is superseded by the dedicated Kiro summary executor.
    fn compact_contract_keeps_amazon_q_gated() {
        let provider_type = ProviderType::AmazonQOAuth;
        let direct = enforce_disabled_compaction_contract(
            provider_type,
            ProxyRoute::CodexResponsesCompact,
            &Bytes::from_static(br#"{"input":[]}"#),
        )
        .unwrap_err();
        assert_eq!(direct.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(direct.message.contains("disabled pending"));

        let marker = Bytes::from_static(br#"{"input":[{"type":"compaction_trigger"}]}"#);
        assert!(enforce_disabled_compaction_contract(
            provider_type,
            ProxyRoute::CodexResponses,
            &marker,
        )
        .is_err());

        assert!(enforce_disabled_compaction_contract(
            ProviderType::CodexOAuth,
            ProxyRoute::CodexResponsesCompact,
            &Bytes::from_static(br#"{"input":[]}"#),
        )
        .is_ok());
    }

    #[test]
    fn inline_thinking_split_preserves_state_across_chunks() {
        let mut parser = response::ThinkingParser::default();
        assert_eq!(
            parser.push("hello <thinking>secret", false),
            vec![(false, "hello ".into()), (true, "secret".into())]
        );
        assert_eq!(
            parser.push(" more</thinking> visible", true),
            vec![(true, " more".into()), (false, " visible".into())]
        );
    }

    #[test]
    fn event_stream_crc_rejects_corrupt_frames() {
        let mut bytes = event_frame("assistantResponseEvent", json!({"content": "ok"}));
        if let Some(last) = bytes.last_mut() {
            *last ^= 0xff;
        }
        let mut decoder = wire::EventStreamDecoder::strict();
        assert!(decoder.feed(&bytes).is_err());
    }

    fn event_stream_bytes(mut events: Vec<(&str, Value)>) -> Vec<u8> {
        if events
            .last()
            .is_none_or(|(event_type, _)| *event_type != "endEvent")
        {
            events.push(("endEvent", json!({})));
        }
        events
            .into_iter()
            .flat_map(|(event_type, payload)| event_frame(event_type, payload))
            .collect()
    }

    #[test]
    fn non_streaming_requires_end_event_and_rejects_frames_after_it() {
        let missing_terminal =
            event_frame("assistantResponseEvent", json!({"content": "unterminated"}));
        let error = kiro_event_bytes_to_anthropic_json(
            &missing_terminal,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
        assert!(error.to_string().contains("before endEvent"));

        let after_terminal = [
            event_frame("endEvent", json!({})),
            event_frame("assistantResponseEvent", json!({"content": "late"})),
        ]
        .concat();
        let error = kiro_event_bytes_to_anthropic_json(
            &after_terminal,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
        assert!(error.to_string().contains("after endEvent"));
    }

    #[test]
    fn upstream_event_stream_errors_do_not_echo_untrusted_diagnostics() {
        for message_type in ["error", "exception"] {
            let error = wire::WireError::Upstream {
                message_type: message_type.to_string(),
                code: Some("Bearer kiro-header-secret".to_string()),
                message: "Authorization: Bearer kiro-body-secret".to_string(),
            };
            let downstream = KiroToolJsonError::from(error);
            assert_eq!(downstream.code(), "KIRO_UPSTREAM_STREAM_ERROR");
            assert_eq!(downstream.to_string(), "Kiro upstream stream error");
            assert_eq!(
                kiro_stream_io_error(downstream).to_string(),
                "[KIRO_UPSTREAM_STREAM_ERROR] Kiro upstream stream error"
            );
        }
    }

    #[test]
    fn malformed_event_stream_diagnostics_do_not_echo_untrusted_header_values() {
        for error in [
            wire::WireError::InvalidEventPayload {
                event_type: "Bearer kiro-event-secret".to_string(),
                message: "invalid JSON".to_string(),
            },
            wire::WireError::DuplicateHeader("Bearer kiro-header-secret".to_string()),
        ] {
            let downstream = KiroToolJsonError::from(error);
            assert_eq!(downstream.code(), "KIRO_EVENT_STREAM_INVALID");
            assert!(!downstream.to_string().contains("kiro-"));
            assert!(!kiro_stream_io_error(downstream)
                .to_string()
                .contains("kiro-"));
        }
    }

    #[tokio::test]
    async fn malformed_event_stream_frames_are_redacted_on_both_output_paths() {
        let mut unknown_event_headers = Vec::new();
        push_string_header(
            &mut unknown_event_headers,
            ":event-type",
            "Bearer kiro-event-secret",
        );
        let mut duplicate_headers = Vec::new();
        push_string_header(
            &mut duplicate_headers,
            ":event-type",
            "assistantResponseEvent",
        );
        for _ in 0..2 {
            push_string_header(&mut duplicate_headers, "kiro-header-secret", "value");
        }
        for frame in [
            event_frame_with_headers(&unknown_event_headers, b"{invalid-json"),
            event_frame_with_headers(&duplicate_headers, br#"{"content":"ok"}"#),
        ] {
            let error = kiro_event_bytes_to_anthropic_json(
                &frame,
                "claude-sonnet-4-8",
                &HashMap::new(),
                KiroPromptCacheUsage::default(),
            )
            .unwrap_err();
            assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");
            assert!(!error.to_string().contains("kiro-event-secret"));
            assert!(!error.to_string().contains("kiro-header-secret"));

            let upstream =
                futures_util::stream::iter(vec![Ok::<Bytes, reqwest::Error>(Bytes::from(frame))]);
            let output = kiro_event_stream_to_claude_sse(
                upstream,
                "claude-sonnet-4-8".to_string(),
                HashMap::new(),
                &json!({"model":"claude-sonnet-4-8","messages":[]}),
            )
            .collect::<Vec<_>>()
            .await;
            let errors = output
                .iter()
                .filter_map(|item| item.as_ref().err())
                .map(ToString::to_string)
                .collect::<Vec<_>>();
            assert!(errors
                .iter()
                .any(|message| message.contains("KIRO_EVENT_STREAM_INVALID")));
            assert!(errors
                .iter()
                .all(|message| !message.contains("kiro-event-secret")));
            assert!(errors
                .iter()
                .all(|message| !message.contains("kiro-header-secret")));
        }
    }

    #[tokio::test]
    async fn fractional_metadata_token_usage_fails_both_output_paths_without_success_terminal() {
        let bytes = event_stream_bytes(vec![
            ("assistantResponseEvent", json!({"content":"hello"})),
            ("metadataEvent", json!({"tokenUsage":{"outputTokens":2.75}})),
        ]);
        let error = kiro_event_bytes_to_anthropic_json(
            &bytes,
            "claude-sonnet-4-8",
            &HashMap::new(),
            KiroPromptCacheUsage::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), "KIRO_EVENT_STREAM_INVALID");

        let upstream =
            futures_util::stream::iter(vec![Ok::<Bytes, reqwest::Error>(Bytes::from(bytes))]);
        let output = kiro_event_stream_to_claude_sse(
            upstream,
            "claude-sonnet-4-8".to_string(),
            HashMap::new(),
            &json!({"model":"claude-sonnet-4-8","messages":[]}),
        )
        .collect::<Vec<_>>()
        .await;
        assert!(output.iter().any(|item| item
            .as_ref()
            .is_err_and(|error| { error.to_string().contains("KIRO_EVENT_STREAM_INVALID") })));
        assert!(!output
            .iter()
            .filter_map(|item| item.as_ref().ok())
            .any(|chunk| { String::from_utf8_lossy(chunk).contains("event: message_stop") }));
    }

    fn event_frame(event_type: &str, payload: Value) -> Vec<u8> {
        let mut headers = Vec::new();
        push_string_header(&mut headers, ":event-type", event_type);
        let payload = serde_json::to_vec(&payload).unwrap();
        event_frame_with_headers(&headers, &payload)
    }

    fn event_frame_with_headers(headers: &[u8], payload: &[u8]) -> Vec<u8> {
        let total_len = 12 + headers.len() + payload.len() + 4;
        let mut frame = Vec::with_capacity(total_len);
        frame.extend_from_slice(&(total_len as u32).to_be_bytes());
        frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
        let prelude_crc = crc32(&frame[..8]);
        frame.extend_from_slice(&prelude_crc.to_be_bytes());
        frame.extend_from_slice(headers);
        frame.extend_from_slice(payload);
        let message_crc = crc32(&frame);
        frame.extend_from_slice(&message_crc.to_be_bytes());
        frame
    }

    fn push_string_header(out: &mut Vec<u8>, name: &str, value: &str) {
        out.push(name.len() as u8);
        out.extend_from_slice(name.as_bytes());
        out.push(7);
        out.extend_from_slice(&(value.len() as u16).to_be_bytes());
        out.extend_from_slice(value.as_bytes());
    }
}

#[cfg(test)]
mod core03_timing_tests {
    use super::*;
    use crate::proxy::request_timing::TimingSlot;
    use std::time::Instant;

    #[test]
    fn kiro_core03_builder_observes_only_normalized_content_and_completed_tools() {
        let make = || {
            let slot = TimingSlot::default();
            let timing = slot
                .begin_for_provider(ProviderType::KiroOAuth, "messages", Instant::now())
                .unwrap();
            let mut builder = SseBuilder::new(
                "fixture".into(),
                HashMap::from([("search".into(), "search".into())]),
            );
            builder.timing = Some(timing.clone());
            (builder, timing)
        };
        let (mut builder, timing) = make();
        builder.initial();
        builder.usage_event(
            "metadataEvent",
            &json!({"tokenUsage":{"inputTokens":0,"outputTokens":0}}),
        );
        assert!(builder.assistant_delta("").is_empty());
        assert!(builder
            .reasoning_delta(&json!({"signature":"opaque"}))
            .is_empty());
        assert!(builder
            .tool_delta("call", "search", "{\"q\":", false)
            .unwrap()
            .is_empty());
        assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_null());
        assert!(!builder
            .tool_delta("call", "search", "\"hello\"}", true)
            .unwrap()
            .is_empty());
        assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_number());
        for redacted in [false, true] {
            let (mut builder, timing) = make();
            if redacted {
                builder.redacted_thinking_block("opaque");
            } else {
                builder.thinking_delta("reasoning");
            }
            assert!(timing.request().snapshot()["milestonesMs"]["first_semantic"].is_number());
        }
    }
}
