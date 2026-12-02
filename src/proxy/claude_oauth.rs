use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hasher;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::HeaderMap;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use bytes::Bytes;
use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use twox_hash::XxHash64;

#[cfg(test)]
use crate::domain::claude_cli::claude_billing_header_text;
use crate::domain::claude_cli::{
    claude_billing_header_text_for_prompt, claude_cch_seed, claude_cli_user_agent,
    claude_stainless_arch, claude_stainless_os, claude_stainless_package_version,
    claude_stainless_runtime, claude_stainless_runtime_version, CLAUDE_CODE_IDENTITY_TEXT,
};
use crate::domain::claude_models::{
    canonical_effort_name, claude_model_capability, ClaudeModelCapability,
};

use super::anthropic_cache_control::{
    has_extended_cache_ttl, normalize_anthropic_cache_control, reconcile_forced_tool_choice,
    strip_extended_cache_ttls,
};
use super::anthropic_dateline::{dateline_normalization_enabled, normalize_anthropic_dateline};
use super::claude_client_detection::{detect_claude_client, ClaudeClientClass};
use super::ProxyError;

const CLAUDE_CODE_BETA: &str = "claude-code-20250219";
const CLAUDE_OAUTH_BETA: &str = "oauth-2025-04-20";
const INTERLEAVED_THINKING_BETA: &str = "interleaved-thinking-2025-05-14";
const CONTEXT_MANAGEMENT_BETA: &str = "context-management-2025-06-27";
const CONTEXT_1M_BETA: &str = "context-1m-2025-08-07";
const EFFORT_BETA: &str = "effort-2025-11-24";
const EXTENDED_CACHE_TTL_BETA: &str = "extended-cache-ttl-2025-04-11";
const TOKEN_COUNTING_BETA: &str = "token-counting-2024-11-01";
const REDACT_THINKING_BETA: &str = "redact-thinking-2026-02-12";
const THINKING_DISPLAY_UPDATES_BETA: &str = "thinking-display-updates-2026-08-18";
const THINKING_TOKEN_COUNT_BETA: &str = "thinking-token-count-2026-05-13";
const PROMPT_CACHING_SCOPE_BETA: &str = "prompt-caching-scope-2026-01-05";
const MID_CONVERSATION_SYSTEM_BETA: &str = "mid-conversation-system-2026-04-07";
const PER_TURN_CONTROL_BETA: &str = "per-turn-control-2026-07-01";
const PER_TURN_TIMING_BETA: &str = "timing-2026-09-09";
const MID_CONVERSATION_TOOL_CHANGES_BETA: &str = "mid-conversation-tool-changes-2026-07-01";
const INLINE_TOOLS_BETA: &str = "inline-tools-2026-09-15";
const MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA: &str = "mid-conversation-system-clear-at-2026-08-21";
const DANGEROUS_TOOL_USE_BETA: &str = "dangerous-tool-use-2026-09-03";
const ADVISOR_TOOL_BETA: &str = "advisor-tool-2026-03-01";
const ADVANCED_TOOL_USE_BETA: &str = "advanced-tool-use-2025-11-20";
const SERVER_SIDE_FALLBACK_ARRAY_BETA: &str = "server-side-fallback-2026-06-01";
const SERVER_SIDE_FALLBACK_DEFAULT_BETA: &str = "server-side-fallback-2026-07-01";
const FALLBACK_CREDIT_BETA: &str = "fallback-credit-2026-06-01";
const STRUCTURED_OUTPUTS_BETA: &str = "structured-outputs-2025-12-15";
const FAST_MODE_BETA: &str = "fast-mode-2026-02-01";
const CACHE_DIAGNOSIS_BETA: &str = "cache-diagnosis-2026-04-07";
const THINKING_BINDING_CONTROLS_BETA: &str = "thinking-binding-controls-2026-08-01";
const THINKING_RESUMPTION_BETA: &str = "thinking-resumption-2026-07-17";
const PROMPT_CACHING_EVICT_BETA: &str = "prompt-caching-evict-2026-05-12";
const MESSAGE_THREADS_BETA: &str = "message-threads-2026-08-12";
const AFK_MODE_BETA: &str = "afk-mode-2026-01-31";
const MESSAGES_CLIENT_BETAS: &[&str] = &[
    "prompt-caching-2024-07-31",
    "token-efficient-tools-2025-02-19",
];
const COUNT_TOKENS_CLIENT_BETAS: &[&str] = MESSAGES_CLIENT_BETAS;
const BILLING_PREFIX: &str = "x-anthropic-billing-header:";
const CLAUDE_CACHE_TTL_ENV: &str = "TOKENSWITCH_CLAUDE_CACHE_TTL";
const CLAUDE_CCH_POLICY_ENV: &str = "TOKENSWITCH_CLAUDE_CCH_POLICY";
const CLAUDE_NATIVE_PASSTHROUGH_ENV: &str = "TOKENSWITCH_CLAUDE_NATIVE_PASSTHROUGH";
const CLAUDE_CACHE_REWRITE_ENV: &str = "TOKENSWITCH_CLAUDE_CACHE_REWRITE";
const CLAUDE_CUSTOM_TOOL_ALIAS_ENV: &str = "TOKENSWITCH_CLAUDE_CUSTOM_TOOL_ALIAS";
const CLAUDE_BETA_PROFILE_ENV: &str = "TOKENSWITCH_CLAUDE_BETA_PROFILE";
const CLAUDE_CODE_PROMPT_MATCH_THRESHOLD: f64 = 0.5;
const CLAUDE_CODE_TOOL_NAMES: &[&str] = &[
    "Read",
    "Write",
    "Edit",
    "Bash",
    "Grep",
    "Glob",
    "AskUserQuestion",
    "EnterPlanMode",
    "ExitPlanMode",
    "KillShell",
    "NotebookEdit",
    "Skill",
    "Task",
    "TaskOutput",
    "TodoWrite",
    "WebFetch",
    "WebSearch",
];

pub(crate) struct ClaudeForwardContract {
    pub headers: Vec<(&'static str, String)>,
    pub session_id: Option<String>,
    pub effective_reasoning_effort: Option<&'static str>,
    pub tool_name_map: BTreeMap<String, String>,
    pub thread_mode: Option<super::claude_thread_alias::ClaudeThreadMode>,
    pub thread_declared_betas: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClaudeBodyRetryStage {
    Thinking,
    SignatureSensitive,
    WebSearchHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaudeBetaOperation {
    Messages,
    CountTokens,
}

impl ClaudeBetaOperation {
    fn as_str(self) -> &'static str {
        match self {
            Self::Messages => "messages",
            Self::CountTokens => "count_tokens",
        }
    }

    fn client_betas(self) -> &'static [&'static str] {
        match self {
            Self::Messages => MESSAGES_CLIENT_BETAS,
            Self::CountTokens => COUNT_TOKENS_CLIENT_BETAS,
        }
    }
}

impl ClaudeBodyRetryStage {
    pub(crate) fn as_header_value(self) -> &'static str {
        match self {
            Self::Thinking => "thinking",
            Self::SignatureSensitive => "signature_sensitive",
            Self::WebSearchHistory => "web_search_history",
        }
    }
}

pub(crate) fn apply_forward_contract(
    url: &mut String,
    body: &mut Bytes,
    client_headers: &HeaderMap,
    identity_seed: &str,
    context_1m_requested: bool,
    retry_stage: Option<ClaudeBodyRetryStage>,
) -> Result<ClaudeForwardContract, ProxyError> {
    apply_forward_contract_inner(
        url,
        body,
        client_headers,
        identity_seed,
        context_1m_requested,
        retry_stage,
        false,
    )
}

pub(crate) fn apply_count_tokens_forward_contract(
    url: &mut String,
    body: &mut Bytes,
    client_headers: &HeaderMap,
    identity_seed: &str,
    context_1m_requested: bool,
) -> Result<ClaudeForwardContract, ProxyError> {
    apply_forward_contract_inner(
        url,
        body,
        client_headers,
        identity_seed,
        context_1m_requested,
        None,
        true,
    )
}

pub(crate) fn normalize_count_tokens_body(body: &mut Bytes) -> Result<(), ProxyError> {
    if body.is_empty() {
        return Ok(());
    }
    let mut value = serde_json::from_slice(body).map_err(|error| {
        ProxyError::bad_request(format!(
            "Claude count_tokens request body must be valid json: {error}"
        ))
    })?;
    let _ = take_internal_anthropic_betas(&mut value);
    remove_generation_fields_for_count_tokens(&mut value);
    *body = Bytes::from(serde_json::to_vec(&value).map_err(|error| {
        ProxyError::bad_request(format!(
            "Claude count_tokens request body encode failed: {error}"
        ))
    })?);
    Ok(())
}

fn apply_forward_contract_inner(
    url: &mut String,
    body: &mut Bytes,
    client_headers: &HeaderMap,
    identity_seed: &str,
    context_1m_requested: bool,
    retry_stage: Option<ClaudeBodyRetryStage>,
    is_count_tokens: bool,
) -> Result<ClaudeForwardContract, ProxyError> {
    let beta_operation = if is_count_tokens {
        ClaudeBetaOperation::CountTokens
    } else {
        ClaudeBetaOperation::Messages
    };
    *url = ensure_claude_oauth_beta_query(url);
    let mut session_id = validated_claude_session_id(client_headers, None)?;
    let mut body_shape = None;
    let mut internal_betas = Vec::new();
    let mut tool_name_map = BTreeMap::new();
    let mut thread_mode = None;
    let mut client_class = ClaudeClientClass::ThirdPartyAnthropic;
    if !body.is_empty() {
        let mut value: Value = serde_json::from_slice(body).map_err(|error| {
            ProxyError::bad_request(format!(
                "claude oauth request body must be valid json: {error}"
            ))
        })?;
        if !is_count_tokens
            && value
                .get("model")
                .and_then(Value::as_str)
                .and_then(claude_model_capability)
                .is_some_and(|capability| !capability.supports_forced_tool_choice())
            && value
                .pointer("/tool_choice/type")
                .and_then(Value::as_str)
                .is_some_and(|kind| matches!(kind, "any" | "tool"))
        {
            return Err(ProxyError::bad_request(
                "Selected Claude model does not support forced tool_choice; choose auto/none or a model supporting forced tools",
            ));
        }
        thread_mode = super::claude_thread_alias::thread_mode_from_value(&value)?;
        let billing_header = claude_billing_header_text_for_prompt(
            first_user_text_for_billing(&value).unwrap_or_default(),
        );
        client_class = detect_claude_client(client_headers, &value, is_count_tokens);
        if !feature_enabled(CLAUDE_NATIVE_PASSTHROUGH_ENV, true) {
            client_class = ClaudeClientClass::ThirdPartyAnthropic;
        }
        session_id = validated_claude_session_id(client_headers, Some(&value))?;
        // A native client may replay history from Kimi or another Provider.
        // Client identity is not proof that every thinking block is native.
        // Run for Messages and CountTokens before identity/cache rewrites and CCH.
        let removed = super::claude_compat::strip_unsigned_blank_thinking(&mut value)?;
        if removed > 0 {
            crate::metrics::record_claude_optional_rewrite("unsigned_blank_thinking");
            tracing::debug!(
                removed_blocks = removed,
                "removed unsigned blank Claude history placeholders"
            );
        }
        if !client_class.is_confirmed_native() {
            session_id = session_id.or_else(|| Some(synth_session_id(identity_seed, &value)));
            if let Some(session_id) = session_id.as_deref() {
                ensure_claude_metadata_user_id(&mut value, identity_seed, session_id);
            }
            value = normalize_claude_code_identity(value, &billing_header);
        }
        let tool_alias_seed = custom_tool_alias_enabled().then(|| {
            format!(
                "{identity_seed}\0{}",
                session_id.as_deref().unwrap_or("request-without-session")
            )
        });
        tool_name_map = normalize_claude_oauth_tool_names(&mut value, tool_alias_seed.as_deref())?;
        normalize_claude_oauth_tool_ids(&mut value);
        if tool_name_map
            .iter()
            .any(|(wire, original)| wire != &original.to_ascii_lowercase())
        {
            crate::metrics::record_claude_optional_rewrite("tool_alias");
        }
        if let Some(stage) = retry_stage {
            apply_body_retry_stage_unsigned(&mut value, stage);
        }
        if !client_class.is_confirmed_native() && dateline_normalization_enabled() {
            let hit_count = normalize_anthropic_dateline(&mut value).min(32);
            if hit_count > 0 {
                crate::metrics::record_claude_optional_rewrite("dateline");
                tracing::debug!(hit_count, "normalized bounded Claude dateline fingerprints");
            }
        }
        reconcile_forced_tool_choice(&mut value);
        if !client_class.is_confirmed_native() {
            normalize_claude_sampling(&mut value);
        }
        internal_betas = take_internal_anthropic_betas(&mut value);
        sanitize_claude_fallback_fields(
            &mut value,
            client_headers,
            &internal_betas,
            beta_operation,
            client_class,
        );
        if client_class.is_confirmed_native()
            && !native_extended_cache_ttl_allowed(
                client_headers,
                Some(&value),
                &internal_betas,
                beta_operation,
                client_class,
            )
        {
            strip_extended_cache_ttls(&mut value);
        }
        if is_count_tokens {
            remove_generation_fields_for_count_tokens(&mut value);
        }
        if feature_enabled(CLAUDE_CACHE_REWRITE_ENV, true) {
            normalize_anthropic_cache_control(
                &mut value,
                !client_class.is_confirmed_native() && !is_count_tokens,
            );
        }
        if client_class.is_confirmed_native()
            && !is_count_tokens
            && hoist_leading_text_system_messages(&mut value)
        {
            crate::metrics::record_claude_optional_rewrite("leading_system_hoist");
        }
        if !is_count_tokens {
            super::claude_compat::apply_preserved_thinking_binding(&mut value);
            super::claude_compat::validate_tool_schemas(&mut value)?;
            super::claude_compat::strip_orphaned_search_citations(&mut value, false);
        }
        value = finalize_claude_cch(value);
        *body = Bytes::from(serde_json::to_vec(&value).map_err(|error| {
            ProxyError::bad_request(format!("claude oauth request body encode failed: {error}"))
        })?);
        body_shape = Some(value);
    }
    let mut headers = claude_forward_headers(
        client_class,
        client_headers,
        session_id.as_deref(),
        identity_seed,
        body_shape.as_ref(),
        url,
    );
    headers.push((
        "anthropic-beta",
        build_anthropic_beta_value_for_class(
            client_headers,
            body_shape.as_ref(),
            &internal_betas,
            context_1m_requested,
            true,
            beta_operation,
            client_class,
        ),
    ));
    tracing::debug!(
        claude_client_class = client_class.as_str(),
        operation = beta_operation.as_str(),
        "applied Claude OAuth wire contract"
    );
    crate::metrics::record_claude_client_class(client_class.as_str(), beta_operation.as_str());
    Ok(ClaudeForwardContract {
        headers,
        session_id,
        effective_reasoning_effort: body_shape
            .as_ref()
            .filter(|_| !is_count_tokens)
            .and_then(reasoning_effort_for_diagnostics),
        tool_name_map,
        thread_declared_betas: if thread_mode.is_some() {
            requested_anthropic_betas(client_headers, &internal_betas)
                .into_iter()
                .filter(|beta| native_beta_allowed(beta, beta_operation))
                .collect()
        } else {
            Vec::new()
        },
        thread_mode,
    })
}

/// Native Claude Code requests may opt into mid-conversation system turns, but
/// Anthropic still rejects text-bearing system/developer messages before the
/// first real turn. Hoist only that leading text run. Empty directive messages
/// and all system messages after the first user/assistant turn keep their
/// existing position and semantics.
fn hoist_leading_text_system_messages(body: &mut Value) -> bool {
    let Some(messages) = body.get("messages").and_then(Value::as_array) else {
        return false;
    };

    let mut hoisted = Vec::new();
    let mut retained_leading = Vec::new();
    let mut run_end = 0;
    for message in messages {
        if !message
            .get("role")
            .and_then(Value::as_str)
            .is_some_and(|role| {
                role.eq_ignore_ascii_case("system") || role.eq_ignore_ascii_case("developer")
            })
        {
            break;
        }
        run_end += 1;
        let mut found_text = false;
        let mut remaining_blocks = Vec::new();
        match message.get("content") {
            Some(Value::String(text)) if !text.is_empty() => {
                hoisted.push(serde_json::json!({"type": "text", "text": text}));
                found_text = true;
            }
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    if block.get("type").and_then(Value::as_str) == Some("text")
                        && block
                            .get("text")
                            .and_then(Value::as_str)
                            .is_some_and(|text| !text.is_empty())
                    {
                        hoisted.push(block.clone());
                        found_text = true;
                    } else {
                        remaining_blocks.push(block.clone());
                    }
                }
            }
            _ => {}
        }
        if found_text
            && (!remaining_blocks.is_empty()
                || message.as_object().is_some_and(|object| {
                    object
                        .keys()
                        .any(|key| !matches!(key.as_str(), "role" | "content"))
                }))
        {
            let mut retained = message.clone();
            retained["content"] = Value::Array(remaining_blocks);
            retained_leading.push(retained);
        } else if !found_text {
            retained_leading.push(message.clone());
        }
    }
    if hoisted.is_empty() {
        return false;
    }

    let mut system = match body.get("system") {
        Some(Value::String(text)) if !text.is_empty() => {
            vec![serde_json::json!({"type": "text", "text": text})]
        }
        Some(Value::Array(blocks)) => blocks.clone(),
        _ => Vec::new(),
    };
    system.extend(hoisted);

    let mut next_messages = retained_leading;
    next_messages.extend(messages.iter().skip(run_end).cloned());
    let Some(object) = body.as_object_mut() else {
        return false;
    };
    object.insert("system".to_string(), Value::Array(system));
    object.insert("messages".to_string(), Value::Array(next_messages));
    true
}

fn normalize_claude_oauth_tool_names(
    body: &mut Value,
    custom_alias_seed: Option<&str>,
) -> Result<BTreeMap<String, String>, ProxyError> {
    let mut aliases = BTreeMap::new();
    let mut request_names = BTreeMap::new();
    let mut used_wire_names = std::collections::BTreeSet::new();
    if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
        if tools.len() > 128 {
            return Err(ProxyError::bad_request(
                "Claude custom tool alias map exceeds 128 declarations",
            ));
        }
        let mut declarations = Vec::with_capacity(tools.len());
        let mut declared_names = BTreeMap::new();
        for (index, tool) in tools.iter().enumerate() {
            let Some(original) = tool.get("name").and_then(Value::as_str).map(str::to_string)
            else {
                continue;
            };
            let lookup = original.to_ascii_lowercase();
            if declared_names
                .get(&lookup)
                .is_some_and(|existing| existing != &original)
            {
                return Err(ProxyError::bad_request(
                    "Claude tool names collide case-insensitively",
                ));
            }
            declared_names.insert(lookup.clone(), original.clone());
            let fixed_wire_name = if reserved_server_tool(tool) {
                Some(original.clone())
            } else if let Some(canonical) = CLAUDE_CODE_TOOL_NAMES
                .iter()
                .copied()
                .find(|canonical| canonical.eq_ignore_ascii_case(&original))
            {
                Some(canonical.to_string())
            } else if claude_tool_name_is_legal(&original) || custom_alias_seed.is_none() {
                Some(original.clone())
            } else {
                None
            };
            if let Some(wire_name) = fixed_wire_name.as_deref() {
                if !used_wire_names.insert(wire_name.to_ascii_lowercase()) {
                    return Err(ProxyError::bad_request(
                        "Claude tool names map to the same wire alias",
                    ));
                }
            }
            declarations.push((index, original, lookup, fixed_wire_name));
        }

        for (index, original, lookup, fixed_wire_name) in declarations {
            let alias_candidate = fixed_wire_name.is_none();
            let wire_name = fixed_wire_name.unwrap_or_else(|| {
                custom_tool_alias(
                    custom_alias_seed.expect("alias candidates require an enabled seed"),
                    &lookup,
                )
            });
            let wire_lookup = wire_name.to_ascii_lowercase();
            if alias_candidate && !used_wire_names.insert(wire_lookup.clone()) {
                return Err(ProxyError::bad_request(
                    "Claude tool names map to the same wire alias",
                ));
            }
            if aliases.contains_key(&wire_lookup) {
                return Err(ProxyError::bad_request(
                    "Claude tool names map to the same wire alias",
                ));
            }
            aliases.insert(wire_lookup, original.clone());
            request_names.insert(lookup, wire_name.clone());
            tools[index]["name"] = Value::String(wire_name);
        }
    }
    if let Some(tool_choice) = body.get_mut("tool_choice") {
        rewrite_claude_tool_name_field(tool_choice, "name", &request_names);
    }
    if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
        for message in messages {
            let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) else {
                continue;
            };
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("tool_use" | "server_tool_use") => {
                        rewrite_claude_tool_name_field(block, "name", &request_names);
                    }
                    Some("tool_reference") => {
                        rewrite_claude_tool_name_field(block, "tool_name", &request_names);
                    }
                    _ => {}
                }
                rewrite_claude_nested_tool_references(block, &request_names);
                rewrite_claude_tool_change_name(block, &request_names);
            }
        }
    }
    Ok(aliases)
}

fn normalize_claude_oauth_tool_ids(body: &mut Value) {
    fn id_field(block: &Value) -> Option<&'static str> {
        match block.get("type").and_then(Value::as_str) {
            Some("tool_use") => Some("id"),
            Some("tool_result") => Some("tool_use_id"),
            _ => None,
        }
    }

    fn portable(id: &str) -> bool {
        !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    }

    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };
    let mut used = HashSet::new();
    for block in messages
        .iter()
        .filter_map(|message| message.get("content").and_then(Value::as_array))
        .flatten()
    {
        if let Some(id) = id_field(block)
            .and_then(|field| block.get(field))
            .and_then(Value::as_str)
            .filter(|id| portable(id))
        {
            used.insert(id.to_string());
        }
    }

    let mut aliases = HashMap::new();
    for block in messages
        .iter_mut()
        .filter_map(|message| message.get_mut("content").and_then(Value::as_array_mut))
        .flatten()
    {
        let Some(field) = id_field(block) else {
            continue;
        };
        let Some(original) = block
            .get(field)
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && !portable(id))
        else {
            continue;
        };
        let alias = aliases.entry(original.to_string()).or_insert_with(|| {
            let mut hash = Sha256::new();
            hash.update(b"tokenswitch-claude-tool-id\0");
            hash.update(original.as_bytes());
            let base = format!("ctid_{}", URL_SAFE_NO_PAD.encode(hash.finalize()));
            let mut candidate = base.clone();
            let mut collision = 0_u32;
            while used.contains(&candidate) {
                collision = collision.saturating_add(1);
                candidate = format!("{base}_{collision}");
            }
            used.insert(candidate.clone());
            candidate
        });
        if let Some(object) = block.as_object_mut() {
            object.insert(field.to_string(), Value::String(alias.clone()));
        }
    }
}

fn custom_tool_alias_enabled() -> bool {
    feature_enabled(CLAUDE_CUSTOM_TOOL_ALIAS_ENV, true)
}

fn claude_tool_name_is_legal(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(crate) fn claude_tool_name_needs_prior_alias(name: &str) -> bool {
    !claude_tool_name_is_legal(name)
        || CLAUDE_CODE_TOOL_NAMES
            .iter()
            .copied()
            .find(|canonical| canonical.eq_ignore_ascii_case(name))
            .is_some_and(|canonical| canonical != name)
}

fn feature_enabled(name: &str, default: bool) -> bool {
    let Ok(value) = std::env::var(name) else {
        return default;
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "enabled" => true,
        "0" | "false" | "no" | "off" | "disabled" => false,
        _ => default,
    }
}

fn reserved_server_tool(tool: &Value) -> bool {
    let tool_type = tool.get("type").and_then(Value::as_str).unwrap_or("");
    !tool_type.is_empty()
        && tool_type != "custom"
        && !tool
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.starts_with("mcp__"))
}

fn custom_tool_alias(seed: &str, original_lookup: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:claude-tool-alias:v1\0");
    digest.update(seed.as_bytes());
    digest.update(b"\0");
    digest.update(original_lookup.as_bytes());
    digest.update(0_u16.to_le_bytes());
    format!("cc_tool_{}", hex::encode(&digest.finalize()[..8]))
}

fn rewrite_claude_tool_name_field(
    value: &mut Value,
    field: &str,
    request_names: &BTreeMap<String, String>,
) {
    let Some(name) = value.get(field).and_then(Value::as_str) else {
        return;
    };
    let Some(wire_name) = request_names.get(&name.to_ascii_lowercase()) else {
        return;
    };
    if let Some(object) = value.as_object_mut() {
        object.insert(field.to_string(), Value::String(wire_name.clone()));
    }
}

pub(crate) fn rewrite_claude_nested_tool_references(
    block: &mut Value,
    request_names: &BTreeMap<String, String>,
) {
    let references = match block.get("type").and_then(Value::as_str) {
        Some("tool_result") => block.get_mut("content").and_then(Value::as_array_mut),
        Some("tool_search_tool_result") => block
            .pointer_mut("/content/tool_references")
            .and_then(Value::as_array_mut),
        _ => None,
    };
    if let Some(references) = references {
        for reference in references {
            if reference.get("type").and_then(Value::as_str) == Some("tool_reference") {
                rewrite_claude_tool_name_field(reference, "tool_name", request_names);
            }
        }
    }
}

fn claude_tool_change_name_container_path(block: &Value) -> Option<&'static str> {
    let kind = block.get("type").and_then(Value::as_str)?;
    let tool_type = block.pointer("/tool/type").and_then(Value::as_str)?;
    match (kind, tool_type) {
        ("tool_addition" | "tool_removal", "tool_reference") => Some("/tool"),
        ("tool_addition", "tool_definition") => {
            let definition = block.pointer("/tool/definition")?;
            (!definition
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(claude_server_tool_type))
            .then_some("/tool/definition")
        }
        _ => None,
    }
}

pub(crate) fn claude_tool_change_alias_target(block: &Value) -> Option<&str> {
    block
        .pointer(claude_tool_change_name_container_path(block)?)?
        .get("name")
        .and_then(Value::as_str)
}

pub(crate) fn rewrite_claude_tool_change_name(
    block: &mut Value,
    request_names: &BTreeMap<String, String>,
) {
    let Some(path) = claude_tool_change_name_container_path(block) else {
        return;
    };
    if let Some(container) = block.pointer_mut(path) {
        rewrite_claude_tool_name_field(container, "name", request_names);
    }
}

pub(crate) fn claude_server_tool_type(tool_type: &str) -> bool {
    let tool_type = tool_type.trim().to_ascii_lowercase();
    [
        "advisor_",
        "agent_toolset_",
        "bash_",
        "code_execution_",
        "computer_",
        "memory_",
        "text_editor_",
        "tool_search_tool_",
        "web_fetch_",
        "web_search_",
    ]
    .iter()
    .any(|prefix| tool_type.starts_with(prefix))
}

pub(crate) fn restore_claude_tool_names_in_response_bytes(
    body: Bytes,
    aliases: &BTreeMap<String, String>,
) -> Bytes {
    if aliases.is_empty() {
        return body;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(&body) else {
        return body;
    };
    if !restore_claude_tool_names_in_value(&mut value, aliases) {
        return body;
    }
    serde_json::to_vec(&value).map(Bytes::from).unwrap_or(body)
}

fn restore_claude_tool_names_in_value(
    value: &mut Value,
    aliases: &BTreeMap<String, String>,
) -> bool {
    let Value::Object(object) = value else {
        if let Value::Array(items) = value {
            return items.iter_mut().fold(false, |changed, item| {
                restore_claude_tool_names_in_value(item, aliases) | changed
            });
        }
        return false;
    };

    let mut changed = false;
    if object
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| {
            matches!(
                kind,
                "tool_use"
                    | "server_tool_use"
                    | "function_call"
                    | "custom_tool_call"
                    | "mcp_tool_call"
            )
        })
    {
        changed |= restore_claude_tool_name_field(object, "name", aliases);
    }
    if object.get("type").and_then(Value::as_str) == Some("tool_reference") {
        changed |= restore_claude_tool_name_field(object, "tool_name", aliases);
    }
    for nested_key in ["function", "functionCall", "function_call"] {
        if let Some(nested) = object.get_mut(nested_key).and_then(Value::as_object_mut) {
            changed |= restore_claude_tool_name_field(nested, "name", aliases);
        }
    }
    for (key, child) in object.iter_mut() {
        // Tool arguments are caller/model data, not protocol structure. The
        // same alias-looking shape may legitimately occur inside that JSON and
        // must remain byte-semantically opaque to response name restoration.
        if matches!(key.as_str(), "input" | "arguments" | "args") {
            continue;
        }
        // Gemini function responses carry arbitrary tool output below this
        // boundary and never contain an assistant call name to restore.
        if matches!(key.as_str(), "functionResponse" | "function_response") {
            continue;
        }
        changed |= restore_claude_tool_names_in_value(child, aliases);
    }
    changed
}

fn restore_claude_tool_name_field(
    object: &mut serde_json::Map<String, Value>,
    field: &str,
    aliases: &BTreeMap<String, String>,
) -> bool {
    let Some(current) = object
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
    else {
        return false;
    };
    let Some(original) = resolve_claude_tool_name(current, aliases) else {
        return false;
    };
    if current == original {
        return false;
    }
    object.insert(field.to_string(), Value::String(original));
    true
}

fn resolve_claude_tool_name(current: &str, aliases: &BTreeMap<String, String>) -> Option<String> {
    let lookup = current.to_ascii_lowercase();
    if let Some(original) = aliases.get(&lookup) {
        return Some(original.clone());
    }
    let parts = lookup.split("__").collect::<Vec<_>>();
    if parts.first().copied() != Some("mcp") || parts.len() < 3 {
        return None;
    }

    let suffix = parts[2..].join("__");

    // A declared client tool wins over an MCP passthrough with the same
    // semantic suffix. This mirrors exact-alias precedence even when Claude
    // wraps or replaces the name with a virtual MCP server prefix.
    let mut client_matches = aliases.values().filter(|original| {
        let original_lookup = original.to_ascii_lowercase();
        !original_lookup.starts_with("mcp__") && original_lookup == suffix
    });
    if let Some(original) = client_matches.next() {
        if client_matches.next().is_none() {
            return Some(original.clone());
        }
        return None;
    }

    // Hybrid recovery 1: Claude prepended a virtual server to the caller's
    // complete MCP name: mcp__virtual__real_server__tool.
    if parts.len() >= 4 {
        let reprefixed = format!("mcp__{}", parts[2..].join("__"));
        if let Some(original) = aliases.get(&reprefixed) {
            if original.to_ascii_lowercase() == reprefixed {
                return Some(original.clone());
            }
        }
    }

    // Hybrid recovery 2: Claude replaced the real server with a virtual one.
    // Only a unique declared passthrough MCP tool may be recovered. Exact
    // client aliases above always win, and ambiguity remains fail closed.
    let mut matches = aliases.iter().filter_map(|(wire, original)| {
        let original_lookup = original.to_ascii_lowercase();
        if wire != &original_lookup || !original_lookup.starts_with("mcp__") {
            return None;
        }
        let (_, tool) = original_lookup.strip_prefix("mcp__")?.split_once("__")?;
        (tool == suffix).then(|| original.clone())
    });
    let matched = matches.next()?;
    matches.next().is_none().then_some(matched)
}

#[derive(Debug, Default)]
pub(crate) struct ClaudeToolNameStreamPatcher {
    aliases: BTreeMap<String, String>,
    buffer: Vec<u8>,
}

impl ClaudeToolNameStreamPatcher {
    pub(crate) fn new(aliases: BTreeMap<String, String>) -> Self {
        Self {
            aliases,
            buffer: Vec::new(),
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        let aliases = self.aliases.iter().fold(0usize, |bytes, (wire, original)| {
            bytes
                .saturating_add(std::mem::size_of::<String>() * 2)
                .saturating_add(std::mem::size_of::<usize>() * 3)
                .saturating_add(wire.capacity())
                .saturating_add(original.capacity())
        });
        aliases.saturating_add(self.buffer.capacity())
    }

    pub(crate) fn push(&mut self, chunk: Bytes) -> Bytes {
        if self.aliases.is_empty() {
            return chunk;
        }
        self.buffer.extend_from_slice(&chunk);
        self.drain(false)
    }

    pub(crate) fn finish(&mut self) -> Bytes {
        if self.aliases.is_empty() {
            return Bytes::new();
        }
        self.drain(true)
    }

    fn drain(&mut self, finish: bool) -> Bytes {
        let mut output = Vec::new();
        while let Some((event_end, delimiter_len)) = claude_sse_event_boundary(&self.buffer) {
            let event = self.buffer[..event_end].to_vec();
            let delimiter = self.buffer[event_end..event_end + delimiter_len].to_vec();
            self.buffer.drain(..event_end + delimiter_len);
            output.extend_from_slice(&rewrite_claude_sse_event(&event, &self.aliases));
            output.extend_from_slice(&delimiter);
        }
        if finish && !self.buffer.is_empty() {
            let event = std::mem::take(&mut self.buffer);
            output.extend_from_slice(&rewrite_claude_sse_event(&event, &self.aliases));
        }
        Bytes::from(output)
    }
}

fn claude_sse_event_boundary(buffer: &[u8]) -> Option<(usize, usize)> {
    super::anthropic_semantics::next_event_boundary(buffer)
}

fn rewrite_claude_sse_event(event: &[u8], aliases: &BTreeMap<String, String>) -> Vec<u8> {
    let Some((payload_start, payload_end)) = single_sse_data_payload_range(event) else {
        let Ok(mut value) = serde_json::from_slice::<Value>(event) else {
            return event.to_vec();
        };
        if !restore_claude_tool_names_in_value(&mut value, aliases) {
            return event.to_vec();
        }
        return serde_json::to_vec(&value).unwrap_or_else(|_| event.to_vec());
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&event[payload_start..payload_end]) else {
        return event.to_vec();
    };
    if !restore_claude_tool_names_in_value(&mut value, aliases) {
        return event.to_vec();
    }
    let Ok(payload) = serde_json::to_vec(&value) else {
        return event.to_vec();
    };
    let mut output = Vec::with_capacity(event.len() + payload.len());
    output.extend_from_slice(&event[..payload_start]);
    output.extend_from_slice(&payload);
    output.extend_from_slice(&event[payload_end..]);
    output
}

fn single_sse_data_payload_range(event: &[u8]) -> Option<(usize, usize)> {
    let mut cursor = 0;
    let mut found = None;
    while cursor < event.len() {
        let line_end = event[cursor..]
            .iter()
            .position(|byte| matches!(*byte, b'\r' | b'\n'))
            .map(|offset| cursor + offset)
            .unwrap_or(event.len());
        let line = &event[cursor..line_end];
        if let Some(payload) = line.strip_prefix(b"data:") {
            if found.is_some() {
                return None;
            }
            let leading_spaces = payload.iter().take_while(|byte| **byte == b' ').count();
            found = Some((cursor + b"data:".len() + leading_spaces, line_end));
        }
        cursor = if event.get(line_end..line_end + 2) == Some(b"\r\n") {
            line_end + 2
        } else {
            line_end.saturating_add(1)
        };
    }
    found
}

fn remove_generation_fields_for_count_tokens(body: &mut Value) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    for key in [
        "max_tokens",
        "temperature",
        "top_p",
        "top_k",
        "stream",
        "stop_sequences",
        "service_tier",
        "thinking",
        "output_config",
        "context_management",
        "tool_choice",
        "fallbacks",
        "fallback_credit_token",
        "thread",
        "safeguards",
        "diagnostics",
        "speed",
    ] {
        object.remove(key);
    }
}

fn claude_cli_headers(
    session_id: Option<&str>,
    identity_seed: &str,
    body: Option<&Value>,
) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("user-agent", claude_cli_user_agent()),
        ("x-app", "cli".to_string()),
        ("x-stainless-lang", "js".to_string()),
        (
            "x-stainless-package-version",
            claude_stainless_package_version().to_string(),
        ),
        ("x-stainless-os", claude_stainless_os(Some(identity_seed))),
        (
            "x-stainless-arch",
            claude_stainless_arch(Some(identity_seed)),
        ),
        ("x-stainless-runtime", claude_stainless_runtime()),
        (
            "x-stainless-runtime-version",
            claude_stainless_runtime_version(),
        ),
        ("x-stainless-retry-count", "0".to_string()),
        ("x-stainless-timeout", stainless_timeout_for_body(body)),
    ];
    if let Some(session_id) = session_id.filter(|value| !value.trim().is_empty()) {
        headers.push(("x-claude-code-session-id", session_id.to_string()));
    }
    headers
}

fn claude_forward_headers(
    client_class: ClaudeClientClass,
    client_headers: &HeaderMap,
    session_id: Option<&str>,
    identity_seed: &str,
    body: Option<&Value>,
    upstream_url: &str,
) -> Vec<(&'static str, String)> {
    let mut headers = claude_cli_headers(session_id, identity_seed, body);
    let incoming_request_id = client_headers
        .get("x-client-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 256);
    if is_first_party_anthropic_url(upstream_url) {
        headers.push((
            "x-client-request-id",
            if client_class.is_confirmed_native() {
                incoming_request_id
                    .map(str::to_string)
                    .unwrap_or_else(random_uuid_v4)
            } else {
                random_uuid_v4()
            },
        ));
    } else if client_class == ClaudeClientClass::NativeHelper {
        if let Some(request_id) = incoming_request_id {
            headers.push(("x-client-request-id", request_id.to_string()));
        }
    }
    if !client_class.is_confirmed_native() {
        return headers;
    }

    const PASSTHROUGH: &[&str] = &[
        "user-agent",
        "x-app",
        "x-stainless-lang",
        "x-stainless-package-version",
        "x-stainless-os",
        "x-stainless-arch",
        "x-stainless-runtime",
        "x-stainless-runtime-version",
        "x-stainless-retry-count",
        "x-stainless-timeout",
        "x-stainless-async",
    ];
    for &name in PASSTHROUGH {
        let Some(value) = client_headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        if let Some((_, existing)) = headers.iter_mut().find(|(header, _)| *header == name) {
            *existing = value.to_string();
        } else {
            headers.push((name, value.to_string()));
        }
    }
    headers
}

fn is_first_party_anthropic_url(value: &str) -> bool {
    url::Url::parse(value)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .is_some_and(|host| host.eq_ignore_ascii_case("api.anthropic.com"))
}

fn random_uuid_v4() -> String {
    let mut bytes = [0_u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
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

fn ensure_claude_oauth_beta_query(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        let (base, query) = split_endpoint_and_query(url);
        return match query {
            Some(query) if !query.is_empty() => format!("{base}?beta=true&{query}"),
            _ => format!("{base}?beta=true"),
        };
    };
    let retained = parsed
        .query_pairs()
        .filter(|(name, _)| name != "beta")
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    parsed.set_query(None);
    {
        let mut query = parsed.query_pairs_mut();
        query.append_pair("beta", "true");
        for (name, value) in retained {
            query.append_pair(&name, &value);
        }
    }
    parsed.to_string()
}

fn split_endpoint_and_query(url: &str) -> (&str, Option<&str>) {
    match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    }
}

fn sign_claude_oauth_messages_body(mut body: Value) -> Value {
    let Some(system) = body.get("system").and_then(|value| value.as_array()) else {
        return body;
    };
    let Some(first_block) = system.first() else {
        return body;
    };
    let Some(text) = first_block.get("text").and_then(|value| value.as_str()) else {
        return body;
    };
    if !text.starts_with(BILLING_PREFIX) {
        return body;
    }
    if !cch_signature_present(text) {
        return body;
    }

    let unsigned_text = replace_cch_value(text, "00000");
    body["system"][0]["text"] = Value::String(unsigned_text.clone());

    let mut normalized_body = body.clone();
    normalize_claude_cch_hash_value(&mut normalized_body);
    let Ok(unsigned_body) = serde_json::to_vec(&normalized_body) else {
        return body;
    };

    let mut hasher = XxHash64::with_seed(claude_cch_seed());
    hasher.write(&unsigned_body);
    let cch = format!("{:05x}", hasher.finish() & 0xFFFFF);
    let signed_text = replace_cch_value(&unsigned_text, &cch);
    body["system"][0]["text"] = Value::String(signed_text);
    body
}

fn finalize_claude_cch(mut body: Value) -> Value {
    remove_billing_cache_control(&mut body);
    if std::env::var(CLAUDE_CCH_POLICY_ENV)
        .ok()
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("disabled"))
    {
        if let Some(text) = body.pointer_mut("/system/0/text") {
            if let Some(value) = text.as_str().map(remove_cch_member) {
                *text = Value::String(value);
            }
        }
        return body;
    }
    ensure_cch_placeholder_in_billing(&mut body);
    sign_claude_oauth_messages_body(body)
}

fn remove_billing_cache_control(body: &mut Value) {
    let Some(block) = body.pointer_mut("/system/0") else {
        return;
    };
    let is_billing = block
        .get("text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.starts_with(BILLING_PREFIX));
    if is_billing {
        if let Some(object) = block.as_object_mut() {
            object.remove("cache_control");
        }
    }
}

fn remove_cch_member(text: &str) -> String {
    let Some(start) = text.find("cch=") else {
        return text.to_string();
    };
    let Some(relative_end) = text[start..].find(';') else {
        return text.to_string();
    };
    let mut remove_start = start;
    while remove_start > 0 && text.as_bytes()[remove_start - 1].is_ascii_whitespace() {
        remove_start -= 1;
    }
    let end = start + relative_end + 1;
    let mut output = String::with_capacity(text.len().saturating_sub(end - remove_start));
    output.push_str(&text[..remove_start]);
    output.push_str(&text[end..]);
    output
}

fn ensure_cch_placeholder_in_billing(body: &mut Value) {
    let Some(text) = body
        .pointer("/system/0/text")
        .and_then(Value::as_str)
        .filter(|text| text.starts_with(BILLING_PREFIX))
    else {
        return;
    };
    if cch_signature_present(text) {
        return;
    }
    let Some(entrypoint_start) = text.find("cc_entrypoint=") else {
        return;
    };
    let Some(relative_end) = text[entrypoint_start..].find(';') else {
        return;
    };
    let insert_at = entrypoint_start + relative_end + 1;
    let mut next = String::with_capacity(text.len() + " cch=00000;".len());
    next.push_str(&text[..insert_at]);
    next.push_str(" cch=00000;");
    next.push_str(&text[insert_at..]);
    body["system"][0]["text"] = Value::String(next);
}

fn normalize_claude_cch_hash_value(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_claude_cch_hash_value(item);
            }
        }
        Value::Object(object) => {
            for key in crate::domain::claude_cli::CLAUDE_WIRE_PROFILE.cch_excluded_keys {
                object.shift_remove(*key);
            }
            for (key, value) in object.iter_mut() {
                if key == "model" && value.is_string() {
                    *value = Value::String(String::new());
                } else {
                    normalize_claude_cch_hash_value(value);
                }
            }
        }
        _ => {}
    }
}

fn normalize_claude_code_identity(mut body: Value, billing_header: &str) -> Value {
    if replace_leading_billing_block(&mut body, billing_header) {
        ensure_claude_tools_array(&mut body);
        ensure_claude_defaults(&mut body);
        return body;
    }

    let is_claude_code_system = system_matches_claude_code_template(&body);
    let mut existing_system = if is_claude_code_system {
        None
    } else {
        body.as_object_mut()
            .and_then(|object| object.remove("system"))
    };

    if !body_model_supports_mid_conversation_system(&body) {
        if let Some(system) = existing_system.take() {
            migrate_system_to_messages(&mut body, system);
        }
    }

    let mut blocks = Vec::new();
    blocks.push(claude_billing_block(billing_header));
    if is_claude_code_system {
        if let Some(existing) = body
            .as_object_mut()
            .and_then(|object| object.remove("system"))
        {
            append_system_blocks(&mut blocks, existing);
        }
    } else {
        blocks.push(claude_identity_block());
        if let Some(system) = existing_system {
            append_system_blocks(&mut blocks, system);
        }
    }

    body["system"] = Value::Array(blocks);
    ensure_claude_tools_array(&mut body);
    ensure_claude_defaults(&mut body);
    body
}

fn replace_leading_billing_block(body: &mut Value, billing_header: &str) -> bool {
    let Some(block) = body.pointer_mut("/system/0") else {
        return false;
    };
    if !block
        .get("text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.starts_with(BILLING_PREFIX))
    {
        return false;
    }
    let Some(object) = block.as_object_mut() else {
        return false;
    };
    object.insert(
        "text".to_string(),
        Value::String(billing_header.to_string()),
    );
    object.remove("cache_control");
    true
}

fn ensure_claude_code_identity(body: Value) -> Value {
    let billing_header = claude_billing_header_text_for_prompt(
        first_user_text_for_billing(&body).unwrap_or_default(),
    );
    let mut body = normalize_claude_code_identity(body, &billing_header);
    normalize_claude_sampling(&mut body);
    finalize_claude_cch(body)
}

fn ensure_claude_oauth_billing_header_system(body: Value) -> Value {
    ensure_claude_code_identity(body)
}

fn apply_body_retry_stage(mut body: Value, stage: ClaudeBodyRetryStage) -> Value {
    apply_body_retry_stage_unsigned(&mut body, stage);
    finalize_claude_cch(body)
}

fn apply_body_retry_stage_unsigned(body: &mut Value, stage: ClaudeBodyRetryStage) {
    match stage {
        ClaudeBodyRetryStage::Thinking => {
            downgrade_thinking_blocks_for_retry(body);
        }
        ClaudeBodyRetryStage::SignatureSensitive => {
            downgrade_thinking_blocks_for_retry(body);
            downgrade_signature_sensitive_blocks_for_retry(body);
        }
        ClaudeBodyRetryStage::WebSearchHistory => {
            downgrade_thinking_blocks_for_retry(body);
            downgrade_signature_sensitive_blocks_for_retry(body);
            filter_web_search_history_blocks(body);
        }
    }
}

fn ensure_claude_tools_array(body: &mut Value) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    object
        .entry("tools".to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
}

fn ensure_claude_defaults(body: &mut Value) {
    let thinking_uses_context_management = body
        .pointer("/thinking/type")
        .and_then(Value::as_str)
        .is_some_and(|value| matches!(value, "enabled" | "adaptive"));
    let Some(object) = body.as_object_mut() else {
        return;
    };
    object
        .entry("max_tokens".to_string())
        .or_insert_with(|| serde_json::json!(128_000));
    if thinking_uses_context_management {
        object
            .entry("context_management".to_string())
            .or_insert_with(|| {
                serde_json::json!({
                    "edits": [{"type": "clear_thinking_20251015", "keep": "all"}]
                })
            });
    }
}

pub(crate) fn apply_responses_default_max_tokens(input: &mut Value) {
    // Explicit limits, including unsupported values, retain the shared
    // transform's existing handling. Only an omitted or null limit uses the
    // Claude OAuth model catalog before reasoning budgets are calculated.
    if ["max_output_tokens", "max_completion_tokens", "max_tokens"]
        .iter()
        .any(|key| input.get(*key).is_some_and(|value| !value.is_null()))
    {
        return;
    }
    let Some(capability) = input
        .get("model")
        .and_then(Value::as_str)
        .and_then(claude_model_capability)
    else {
        return;
    };
    let default = if capability.id.contains("fable") {
        capability.max_output_tokens.min(64_000)
    } else {
        capability.max_output_tokens
    };
    input["max_output_tokens"] = Value::from(default);
}

fn normalize_claude_sampling(body: &mut Value) {
    let thinking_active = body
        .pointer("/thinking/type")
        .and_then(Value::as_str)
        .is_some_and(|value| matches!(value, "enabled" | "adaptive" | "auto"));
    let Some(object) = body.as_object_mut() else {
        return;
    };
    if thinking_active {
        object.insert("temperature".to_string(), serde_json::json!(1));
        object.remove("top_p");
        object.remove("top_k");
    } else {
        object
            .entry("temperature".to_string())
            .or_insert_with(|| serde_json::json!(1));
    }
}

fn claude_cache_control() -> Value {
    claude_cache_control_for_ttl(std::env::var(CLAUDE_CACHE_TTL_ENV).ok().as_deref())
}

fn claude_cache_control_for_ttl(ttl: Option<&str>) -> Value {
    match ttl.map(str::trim) {
        Some("1h") => serde_json::json!({"type": "ephemeral", "ttl": "1h"}),
        _ => serde_json::json!({"type": "ephemeral"}),
    }
}

fn claude_billing_block(billing_header: &str) -> Value {
    serde_json::json!({
        "type": "text",
        "text": billing_header
    })
}

fn claude_identity_block() -> Value {
    serde_json::json!({
        "type": "text",
        "text": CLAUDE_CODE_IDENTITY_TEXT,
        "cache_control": claude_cache_control()
    })
}

fn migrate_system_to_messages(body: &mut Value, system: Value) {
    let Some(content) = system_to_user_message_content(system) else {
        return;
    };
    let message = serde_json::json!({
        "role": "user",
        "content": content
    });
    let Some(object) = body.as_object_mut() else {
        return;
    };
    match object.get_mut("messages") {
        Some(Value::Array(messages)) => messages.insert(0, message),
        _ => {
            object.insert("messages".to_string(), Value::Array(vec![message]));
        }
    }
}

fn system_to_user_message_content(system: Value) -> Option<Value> {
    match system {
        Value::String(text) if !text.trim().is_empty() => Some(Value::String(text)),
        Value::Array(blocks) if !blocks.is_empty() => Some(Value::Array(blocks)),
        Value::Object(object) if !object.is_empty() => {
            Some(Value::Array(vec![Value::Object(object)]))
        }
        _ => None,
    }
}

fn append_system_blocks(blocks: &mut Vec<Value>, system: Value) {
    match system {
        Value::String(text) if !text.trim().is_empty() => {
            let block = serde_json::json!({"type": "text", "text": text});
            push_system_block_deduping_billing(blocks, block);
        }
        Value::Array(existing) => {
            for block in existing {
                push_system_block_deduping_billing(blocks, block);
            }
        }
        Value::Object(object) if !object.is_empty() => {
            push_system_block_deduping_billing(blocks, Value::Object(object));
        }
        _ => {}
    }
}

fn push_system_block_deduping_billing(blocks: &mut Vec<Value>, block: Value) {
    if is_billing_block(&block) && blocks.iter().any(is_billing_block) {
        return;
    }
    blocks.push(block);
}

fn is_billing_block(block: &Value) -> bool {
    block
        .get("text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.starts_with(BILLING_PREFIX))
}

fn downgrade_thinking_blocks_for_retry(body: &mut Value) -> bool {
    let mut modified = false;
    if body
        .as_object_mut()
        .and_then(|object| object.remove("thinking"))
        .is_some()
    {
        modified = true;
    }
    modified
        | rewrite_message_content_blocks(body, |block| match block_type(block) {
            Some("thinking") => {
                let text = block
                    .get("thinking")
                    .or_else(|| block.get("text"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .unwrap_or("(thinking omitted)");
                Some(Some(text_block(text)))
            }
            Some("redacted_thinking") => Some(None),
            _ => None,
        })
}

fn downgrade_signature_sensitive_blocks_for_retry(body: &mut Value) -> bool {
    rewrite_message_content_blocks(body, |block| match block_type(block) {
        Some("tool_use") => Some(Some(text_block(&tool_use_retry_text(block)))),
        Some("tool_result") => Some(Some(text_block(&tool_result_retry_text(block)))),
        _ => {
            if block.get("signature").is_some() {
                let mut next = block.clone();
                if let Some(object) = next.as_object_mut() {
                    object.remove("signature");
                }
                Some(Some(next))
            } else {
                None
            }
        }
    })
}

pub(crate) fn filter_web_search_history_blocks(body: &mut Value) -> bool {
    let citations = super::claude_compat::strip_orphaned_search_citations(body, true);
    rewrite_message_content_blocks(body, |block| match block_type(block) {
        Some("server_tool_use") if is_web_search_server_tool_use(block) => Some(None),
        Some("web_search_tool_result") => Some(None),
        _ => None,
    }) || citations
}

pub(crate) fn body_contains_web_search_history_blocks(body: &[u8]) -> bool {
    body.windows(b"\"server_tool_use\"".len())
        .any(|window| window == b"\"server_tool_use\"")
        || body
            .windows(b"\"web_search_tool_result\"".len())
            .any(|window| window == b"\"web_search_tool_result\"")
}

fn rewrite_message_content_blocks(
    body: &mut Value,
    mut rewrite: impl FnMut(&Value) -> Option<Option<Value>>,
) -> bool {
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut modified = false;
    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        let mut next_content = Vec::with_capacity(content.len());
        let mut changed = false;
        for block in content.iter() {
            match rewrite(block) {
                Some(Some(next)) => {
                    next_content.push(next);
                    changed = true;
                }
                Some(None) => {
                    changed = true;
                }
                None => next_content.push(block.clone()),
            }
        }
        if changed {
            if next_content.is_empty() {
                let placeholder = if role == "assistant" {
                    "(assistant content removed)"
                } else {
                    "(content removed)"
                };
                next_content.push(text_block(placeholder));
            }
            *content = next_content;
            modified = true;
        }
    }
    modified
}

fn block_type(block: &Value) -> Option<&str> {
    block.get("type").and_then(Value::as_str)
}

fn text_block(text: &str) -> Value {
    serde_json::json!({"type": "text", "text": text})
}

fn tool_use_retry_text(block: &Value) -> String {
    let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
    let id = block.get("id").and_then(Value::as_str).unwrap_or("");
    let input = block.get("input").cloned().unwrap_or(Value::Null);
    if id.is_empty() {
        format!("(tool_use) name={name} input={input}")
    } else {
        format!("(tool_use) id={id} name={name} input={input}")
    }
}

fn tool_result_retry_text(block: &Value) -> String {
    let tool_use_id = block
        .get("tool_use_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let content = block.get("content").cloned().unwrap_or(Value::Null);
    if tool_use_id.is_empty() {
        format!("(tool_result) content={content}")
    } else {
        format!("(tool_result) tool_use_id={tool_use_id} content={content}")
    }
}

fn is_web_search_server_tool_use(block: &Value) -> bool {
    block
        .get("name")
        .or_else(|| block.get("tool_name"))
        .and_then(Value::as_str)
        .is_some_and(|name| name.contains("web_search"))
        || block
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| id.starts_with("srvtoolu_ws_"))
}

fn system_matches_claude_code_template(body: &Value) -> bool {
    let Some(text) = first_system_text(body) else {
        return false;
    };
    if text.starts_with(BILLING_PREFIX) || text.contains(CLAUDE_CODE_IDENTITY_TEXT) {
        return true;
    }
    dice_coefficient(&text, CLAUDE_CODE_IDENTITY_TEXT) >= CLAUDE_CODE_PROMPT_MATCH_THRESHOLD
}

fn first_system_text(body: &Value) -> Option<String> {
    match body.get("system")? {
        Value::String(text) => Some(text.clone()),
        Value::Array(blocks) => blocks
            .first()
            .and_then(|block| block.get("text"))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

fn dice_coefficient(left: &str, right: &str) -> f64 {
    let left = normalize_prompt_text(left);
    let right = normalize_prompt_text(right);
    if left == right {
        return 1.0;
    }
    let left_bigrams = bigram_counts(&left);
    let right_bigrams = bigram_counts(&right);
    if left_bigrams.is_empty() || right_bigrams.is_empty() {
        return 0.0;
    }
    let intersection = left_bigrams
        .iter()
        .map(|(bigram, left_count)| {
            right_bigrams
                .get(bigram)
                .map(|right_count| (*left_count).min(*right_count))
                .unwrap_or(0)
        })
        .sum::<usize>();
    (2.0 * intersection as f64) / ((left.len() - 1 + right.len() - 1) as f64)
}

fn normalize_prompt_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn bigram_counts(text: &str) -> HashMap<(char, char), usize> {
    let chars = text.chars().collect::<Vec<_>>();
    let mut counts = HashMap::new();
    for pair in chars.windows(2) {
        *counts.entry((pair[0], pair[1])).or_insert(0) += 1;
    }
    counts
}

fn build_anthropic_beta_value(
    headers: &HeaderMap,
    body: Option<&Value>,
    internal_betas: &[String],
    context_1m_requested: bool,
    is_claude_oauth: bool,
    operation: ClaudeBetaOperation,
) -> String {
    build_anthropic_beta_value_for_class(
        headers,
        body,
        internal_betas,
        context_1m_requested,
        is_claude_oauth,
        operation,
        ClaudeClientClass::ThirdPartyAnthropic,
    )
}

fn build_anthropic_beta_value_for_class(
    headers: &HeaderMap,
    body: Option<&Value>,
    internal_betas: &[String],
    context_1m_requested: bool,
    is_claude_oauth: bool,
    operation: ClaudeBetaOperation,
    client_class: ClaudeClientClass,
) -> String {
    if client_class.is_confirmed_native() {
        return native_passthrough_betas(
            headers,
            body,
            internal_betas,
            is_claude_oauth,
            operation,
            client_class,
        );
    }

    let requested = requested_anthropic_betas(headers, internal_betas);
    let requested_refs = requested.iter().map(String::as_str).collect::<Vec<_>>();
    let mut betas = vec![CLAUDE_CODE_BETA.to_string()];
    if !is_claude_oauth {
        for beta in requested_refs {
            push_beta(&mut betas, beta);
        }
        return betas.join(",");
    }
    if is_claude_oauth {
        betas.push(CLAUDE_OAUTH_BETA.to_string());
    }
    if is_claude_oauth && !current_beta_profile_enabled() {
        if operation == ClaudeBetaOperation::CountTokens {
            push_beta(&mut betas, TOKEN_COUNTING_BETA);
        }
        return betas.join(",");
    }
    if context_1m_requested {
        push_beta(&mut betas, CONTEXT_1M_BETA);
    }

    match operation {
        ClaudeBetaOperation::Messages => {
            push_beta(&mut betas, INTERLEAVED_THINKING_BETA);
            if !body.is_some_and(body_has_thinking_display) {
                push_beta(&mut betas, REDACT_THINKING_BETA);
            }
            push_beta(&mut betas, CONTEXT_MANAGEMENT_BETA);
            push_beta(&mut betas, PROMPT_CACHING_SCOPE_BETA);
            if requested
                .iter()
                .any(|beta| beta == MID_CONVERSATION_SYSTEM_BETA)
                && body.is_some_and(body_model_supports_mid_conversation_system)
            {
                push_beta(&mut betas, MID_CONVERSATION_SYSTEM_BETA);
            }
            if requested.iter().any(|beta| beta == PER_TURN_CONTROL_BETA)
                || body.is_some_and(body_model_supports_per_turn_effort)
            {
                push_beta(&mut betas, PER_TURN_CONTROL_BETA);
            }
            if requested.iter().any(|beta| beta == PER_TURN_TIMING_BETA)
                || body.is_some_and(body_has_supported_per_turn_timing)
            {
                push_beta(&mut betas, PER_TURN_TIMING_BETA);
            }
            if body.is_some_and(body_model_supports_mid_conversation_tool_changes) {
                push_beta(&mut betas, MID_CONVERSATION_TOOL_CHANGES_BETA);
            }
            if requested.iter().any(|beta| beta == INLINE_TOOLS_BETA)
                || body.is_some_and(body_has_inline_tool_addition)
            {
                push_beta(&mut betas, INLINE_TOOLS_BETA);
            }
            if body.is_some_and(body_has_advisor_tool) {
                push_beta(&mut betas, ADVISOR_TOOL_BETA);
            }
            push_beta(&mut betas, THINKING_TOKEN_COUNT_BETA);
            if body.is_some_and(body_has_advanced_tool_use) {
                push_beta(&mut betas, ADVANCED_TOOL_USE_BETA);
            }
            if requested
                .iter()
                .any(|beta| beta == MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA)
                || body.is_some_and(body_has_supported_mid_conversation_clear_at)
                || body.is_some_and(body_model_uses_progress_display)
            {
                push_beta(&mut betas, MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA);
            }
            push_beta(&mut betas, EFFORT_BETA);
            if requested.iter().any(|beta| beta == DANGEROUS_TOOL_USE_BETA)
                || body.is_some_and(body_has_safeguards)
            {
                push_beta(&mut betas, DANGEROUS_TOOL_USE_BETA);
            }
            if let Some(fallback_beta) = body.and_then(body_server_side_fallback_beta) {
                if requested.iter().any(|requested| requested == fallback_beta) {
                    push_beta(&mut betas, fallback_beta);
                }
            }
            if requested.iter().any(|beta| beta == FALLBACK_CREDIT_BETA)
                || body.is_some_and(body_has_fallback_credit)
                || (is_claude_oauth && body.is_some_and(body_has_fallbacks))
            {
                push_beta(&mut betas, FALLBACK_CREDIT_BETA);
            }
            if body.is_some_and(body_has_structured_output) {
                push_beta(&mut betas, STRUCTURED_OUTPUTS_BETA);
            }
            if requested
                .iter()
                .any(|beta| beta == THINKING_BINDING_CONTROLS_BETA)
                || body.is_some_and(body_has_thinking_block_binding)
                || body.is_some_and(|value| {
                    body_model_uses_progress_display(value)
                        && value.pointer("/thinking/type").and_then(Value::as_str)
                            == Some("adaptive")
                })
            {
                push_beta(&mut betas, THINKING_BINDING_CONTROLS_BETA);
            }
            if body.is_some_and(body_has_thinking_display_updates) {
                push_beta(&mut betas, THINKING_DISPLAY_UPDATES_BETA);
            }
            if requested
                .iter()
                .any(|beta| beta == THINKING_RESUMPTION_BETA)
            {
                push_beta(&mut betas, THINKING_RESUMPTION_BETA);
            }
            if body.is_some_and(body_has_fast_mode) {
                push_beta(&mut betas, FAST_MODE_BETA);
            }
            if requested.iter().any(|beta| beta == AFK_MODE_BETA) {
                push_beta(&mut betas, AFK_MODE_BETA);
            }
            if is_claude_oauth && current_beta_profile_enabled() {
                push_beta(&mut betas, EXTENDED_CACHE_TTL_BETA);
            }
            if requested
                .iter()
                .any(|beta| beta == PROMPT_CACHING_EVICT_BETA)
                || body.is_some_and(body_has_prompt_cache_evict)
            {
                push_beta(&mut betas, PROMPT_CACHING_EVICT_BETA);
            }
            if body.is_some_and(body_has_diagnostics) {
                push_beta(&mut betas, CACHE_DIAGNOSIS_BETA);
            }
            if body.is_some_and(|value| value.get("thread").is_some_and(Value::is_object)) {
                push_beta(&mut betas, MESSAGE_THREADS_BETA);
            }
            // The measured Haiku quota probe does not advertise CLI or thinking-token-count.
            if body.is_some_and(is_quota_probe) {
                betas.retain(|beta| {
                    beta != CLAUDE_CODE_BETA
                        && beta != THINKING_TOKEN_COUNT_BETA
                        && beta != EFFORT_BETA
                        && beta != EXTENDED_CACHE_TTL_BETA
                });
            }
        }
        ClaudeBetaOperation::CountTokens => {
            push_beta(&mut betas, INTERLEAVED_THINKING_BETA);
            push_beta(&mut betas, CONTEXT_MANAGEMENT_BETA);
            if body.is_some_and(body_has_advisor_tool) {
                push_beta(&mut betas, ADVISOR_TOOL_BETA);
            }
            push_beta(&mut betas, TOKEN_COUNTING_BETA);
        }
    }

    for beta in operation.client_betas() {
        if requested.iter().any(|requested| requested == beta) {
            push_beta(&mut betas, beta);
        }
    }
    let allowed = betas.iter().map(String::as_str).collect::<Vec<_>>();
    let dropped_count = requested
        .iter()
        .filter(|requested| !allowed.contains(&requested.as_str()))
        .count();
    if dropped_count > 0 {
        tracing::debug!(
            dropped_count,
            operation = operation.as_str(),
            "dropping unapproved anthropic-beta values for Claude OAuth"
        );
        for _ in 0..dropped_count {
            crate::metrics::record_claude_beta_decision(operation.as_str(), "dropped_unknown");
        }
    }
    betas.join(",")
}

fn requested_anthropic_betas(headers: &HeaderMap, internal_betas: &[String]) -> Vec<String> {
    headers
        .get_all("anthropic-beta")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .chain(internal_betas.iter().cloned())
        .collect()
}

fn current_beta_profile_enabled() -> bool {
    beta_profile_value_is_current(std::env::var(CLAUDE_BETA_PROFILE_ENV).ok().as_deref())
}

fn beta_profile_value_is_current(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return true;
    };
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "minimal" | "legacy" | "disabled" | "off"
    )
}

fn native_passthrough_betas(
    headers: &HeaderMap,
    body: Option<&Value>,
    internal_betas: &[String],
    is_claude_oauth: bool,
    operation: ClaudeBetaOperation,
    client_class: ClaudeClientClass,
) -> String {
    let mut betas = Vec::new();
    let extended_cache_ttl_allowed =
        native_extended_cache_ttl_allowed(headers, body, internal_betas, operation, client_class);
    for beta in requested_anthropic_betas(headers, internal_betas) {
        let shape_matches = match beta.as_str() {
            SERVER_SIDE_FALLBACK_ARRAY_BETA | SERVER_SIDE_FALLBACK_DEFAULT_BETA => body
                .and_then(body_server_side_fallback_beta)
                .is_some_and(|required| required == beta),
            ADVANCED_TOOL_USE_BETA => body.is_some_and(body_has_advanced_tool_use),
            MID_CONVERSATION_TOOL_CHANGES_BETA => {
                body.is_some_and(body_model_supports_mid_conversation_tool_changes)
            }
            THINKING_DISPLAY_UPDATES_BETA => body.is_some_and(body_has_thinking_display_updates),
            REDACT_THINKING_BETA => !body.is_some_and(body_has_thinking_display),
            _ => true,
        };
        let cache_shape_matches = beta != EXTENDED_CACHE_TTL_BETA || extended_cache_ttl_allowed;
        if native_beta_allowed(&beta, operation) && shape_matches && cache_shape_matches {
            push_beta(&mut betas, &beta);
        } else {
            crate::metrics::record_claude_beta_decision(operation.as_str(), "dropped_unknown");
        }
    }
    if is_claude_oauth && !betas.iter().any(|beta| beta == CLAUDE_OAUTH_BETA) {
        let insert_at = betas
            .iter()
            .position(|beta| beta == CLAUDE_CODE_BETA)
            .map_or(0, |index| index + 1);
        betas.insert(insert_at, CLAUDE_OAUTH_BETA.to_string());
    }
    if is_claude_oauth
        && operation == ClaudeBetaOperation::Messages
        && current_beta_profile_enabled()
        && extended_cache_ttl_allowed
    {
        push_beta(&mut betas, EXTENDED_CACHE_TTL_BETA);
    }
    if operation == ClaudeBetaOperation::Messages {
        if body.is_some_and(|value| value.get("thread").is_some_and(Value::is_object)) {
            push_beta(&mut betas, MESSAGE_THREADS_BETA);
        }
        if body.is_some_and(body_has_thinking_block_binding) {
            push_beta(&mut betas, THINKING_BINDING_CONTROLS_BETA);
        }
    }
    betas.join(",")
}

fn native_extended_cache_ttl_allowed(
    headers: &HeaderMap,
    body: Option<&Value>,
    internal_betas: &[String],
    operation: ClaudeBetaOperation,
    client_class: ClaudeClientClass,
) -> bool {
    if operation != ClaudeBetaOperation::Messages || client_class == ClaudeClientClass::NativeHelper
    {
        return false;
    }
    let Some(body) = body else {
        return true;
    };
    if is_claude_probe_or_title_helper(body) {
        return false;
    }
    if !is_claude_subagent_request(headers, body) {
        return true;
    }
    has_extended_cache_ttl(body)
        || requested_anthropic_betas(headers, internal_betas)
            .iter()
            .any(|beta| beta == EXTENDED_CACHE_TTL_BETA)
}

fn is_claude_subagent_request(headers: &HeaderMap, body: &Value) -> bool {
    for name in ["x-claude-code-agent-id", "x-claude-code-parent-agent-id"] {
        if headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| !value.trim().is_empty())
        {
            return true;
        }
    }
    let first_system_text = match body.get("system") {
        Some(Value::String(text)) => Some(text.as_str()),
        Some(Value::Array(blocks)) => blocks
            .first()
            .and_then(|block| block.get("text"))
            .and_then(Value::as_str),
        _ => None,
    };
    first_system_text.is_some_and(|text| text.contains("cc_is_subagent=true"))
}

fn is_claude_probe_or_title_helper(body: &Value) -> bool {
    if is_claude_probe_request(body) {
        return true;
    }
    let title_schema = body
        .pointer("/output_config/format/schema/properties")
        .and_then(Value::as_object)
        .is_some_and(|properties| properties.len() == 1 && properties.contains_key("title"));
    title_schema && body_has_title_helper_instruction(body)
}

fn is_claude_probe_request(body: &Value) -> bool {
    if body.get("max_tokens").and_then(Value::as_u64) != Some(1)
        || body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty())
    {
        return false;
    }
    let Some(messages) = body.get("messages").and_then(Value::as_array) else {
        return true;
    };
    if messages.is_empty() {
        return true;
    }
    if messages.len() != 1 || messages[0].get("role").and_then(Value::as_str) != Some("user") {
        return false;
    }
    match messages[0].get("content") {
        Some(Value::String(text)) => matches!(text.trim(), "quota" | "test" | "." | "probe"),
        Some(Value::Array(blocks)) => {
            let mut matched = false;
            let mut ordinary = 0;
            for block in blocks {
                let Some(text) = block.get("text").and_then(Value::as_str).map(str::trim) else {
                    continue;
                };
                if text.contains("<system-reminder>") {
                    continue;
                }
                ordinary += 1;
                matched |= matches!(text, "quota" | "test" | "." | "probe")
                    || (text == "Hi" && block.get("cache_control").is_some());
            }
            ordinary == 1 && matched
        }
        _ => false,
    }
}

fn body_has_title_helper_instruction(body: &Value) -> bool {
    fn matches(text: &str) -> bool {
        [
            "Return a short title",
            "naming a coding session",
            "Write the title in the predominant language",
        ]
        .iter()
        .any(|needle| text.contains(needle))
    }
    match body.get("system") {
        Some(Value::String(text)) if matches(text) => return true,
        Some(Value::Array(blocks))
            if blocks.iter().any(|block| {
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .is_some_and(matches)
            }) =>
        {
            return true;
        }
        _ => {}
    }
    body.get("messages")
        .and_then(Value::as_array)
        .is_some_and(|messages| {
            messages.iter().any(|message| {
                message.get("role").and_then(Value::as_str) == Some("system")
                    && match message.get("content") {
                        Some(Value::String(text)) => matches(text),
                        Some(Value::Array(blocks)) => blocks.iter().any(|block| {
                            block
                                .get("text")
                                .and_then(Value::as_str)
                                .is_some_and(matches)
                        }),
                        _ => false,
                    }
            })
        })
}

fn native_beta_allowed(beta: &str, operation: ClaudeBetaOperation) -> bool {
    if matches!(
        beta,
        CLAUDE_CODE_BETA
            | CLAUDE_OAUTH_BETA
            | INTERLEAVED_THINKING_BETA
            | CONTEXT_MANAGEMENT_BETA
            | CONTEXT_1M_BETA
    ) || operation.client_betas().contains(&beta)
    {
        return true;
    }
    match operation {
        ClaudeBetaOperation::Messages => matches!(
            beta,
            EFFORT_BETA
                | EXTENDED_CACHE_TTL_BETA
                | REDACT_THINKING_BETA
                | THINKING_DISPLAY_UPDATES_BETA
                | THINKING_TOKEN_COUNT_BETA
                | PROMPT_CACHING_SCOPE_BETA
                | MID_CONVERSATION_SYSTEM_BETA
                | PER_TURN_CONTROL_BETA
                | PER_TURN_TIMING_BETA
                | MID_CONVERSATION_TOOL_CHANGES_BETA
                | INLINE_TOOLS_BETA
                | MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA
                | DANGEROUS_TOOL_USE_BETA
                | ADVISOR_TOOL_BETA
                | ADVANCED_TOOL_USE_BETA
                | SERVER_SIDE_FALLBACK_ARRAY_BETA
                | SERVER_SIDE_FALLBACK_DEFAULT_BETA
                | FALLBACK_CREDIT_BETA
                | STRUCTURED_OUTPUTS_BETA
                | FAST_MODE_BETA
                | THINKING_BINDING_CONTROLS_BETA
                | THINKING_RESUMPTION_BETA
                | PROMPT_CACHING_EVICT_BETA
                | CACHE_DIAGNOSIS_BETA
                | MESSAGE_THREADS_BETA
                | AFK_MODE_BETA
        ),
        ClaudeBetaOperation::CountTokens => {
            matches!(beta, TOKEN_COUNTING_BETA | ADVISOR_TOOL_BETA)
        }
    }
}

fn take_internal_anthropic_betas(body: &mut Value) -> Vec<String> {
    let Some(object) = body.as_object_mut() else {
        return Vec::new();
    };
    let mut betas = Vec::new();
    for key in ["anthropic_beta", "betas"] {
        let Some(value) = object.remove(key) else {
            continue;
        };
        match value {
            Value::Array(items) => {
                betas.extend(items.into_iter().filter_map(|item| {
                    item.as_str()
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(str::to_string)
                }));
            }
            Value::String(value) => {
                betas.extend(
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(str::to_string),
                );
            }
            _ => {}
        }
    }
    betas
}

fn push_beta(betas: &mut Vec<String>, beta: &str) {
    if !betas.iter().any(|item| item == beta) {
        betas.push(beta.to_string());
    }
}

fn body_has_thinking(body: &Value) -> bool {
    body.pointer("/thinking/type")
        .and_then(Value::as_str)
        .is_some_and(|value| matches!(value, "enabled" | "adaptive" | "auto"))
}

fn body_has_effort(body: &Value) -> bool {
    body.pointer("/output_config/effort")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}

/// The named effort on this Messages payload. Token budgets and thinking modes
/// alone carry no named level.
pub(super) fn reasoning_effort_for_diagnostics(body: &Value) -> Option<&'static str> {
    fn named_effort(value: &Value) -> Option<&'static str> {
        value
            .get("output_config")?
            .get("effort")?
            .as_str()
            .and_then(canonical_effort_name)
    }

    let top_level = named_effort(body);
    if !body_model_supports_per_turn_effort(body)
        || matches!(
            body.pointer("/thinking/type").and_then(Value::as_str),
            Some("disabled" | "between_tools")
        )
    {
        return top_level;
    }
    body.get("messages")
        .and_then(Value::as_array)
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .filter(|message| message.get("role").and_then(Value::as_str) == Some("system"))
                .find_map(named_effort)
        })
        .or(top_level)
}

fn body_has_streaming_tools(body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool).unwrap_or(false)
        && body
            .get("tools")
            .and_then(Value::as_array)
            .is_some_and(|tools| !tools.is_empty())
}

fn body_has_computer_use_tool(body: &Value) -> bool {
    body.get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| {
            tools.iter().any(|tool| {
                tool.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|tool_type| tool_type.contains("computer"))
            })
        })
}

fn body_has_context_management(body: &Value) -> bool {
    body.get("context_management")
        .is_some_and(|value| !value.is_null())
}

fn body_has_thinking_display(body: &Value) -> bool {
    body.pointer("/thinking/display")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}

fn body_has_thinking_display_updates(body: &Value) -> bool {
    body.pointer("/thinking/display").and_then(Value::as_str) == Some("updates")
}

fn body_has_advanced_tool_use(body: &Value) -> bool {
    body.get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| {
            tools.iter().any(|tool| {
                matches!(
                    tool.get("type").and_then(Value::as_str),
                    Some("tool_search_tool_regex_20251119" | "tool_search_tool_bm25_20251119")
                ) || tool.get("defer_loading").and_then(Value::as_bool) == Some(true)
                    || tool
                        .pointer("/custom/defer_loading")
                        .and_then(Value::as_bool)
                        == Some(true)
            })
        })
}

fn body_has_advisor_tool(body: &Value) -> bool {
    body.get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| {
            tools
                .iter()
                .any(|tool| tool.get("type").and_then(Value::as_str) == Some("advisor_20260301"))
        })
}

fn body_model_supports_mid_conversation_system(body: &Value) -> bool {
    body_model_capability(body).is_some_and(|capability| capability.mid_conversation_system)
}

fn body_model_uses_progress_display(body: &Value) -> bool {
    body_model_capability(body).is_some_and(|capability| {
        matches!(
            capability.id,
            "claude-fable-5-2" | "claude-fable-5-1" | "claude-opus-5-5" | "claude-sonnet-5"
        )
    })
}

fn body_model_capability(body: &Value) -> Option<&'static ClaudeModelCapability> {
    body.get("model")
        .and_then(Value::as_str)
        .and_then(claude_model_capability)
}

fn body_model_supports_mid_conversation_tool_changes(body: &Value) -> bool {
    body_model_capability(body).is_some_and(|capability| capability.mid_conversation_tool_changes)
}

fn body_model_supports_per_turn_effort(body: &Value) -> bool {
    body_model_capability(body).is_some_and(|capability| capability.per_turn_effort)
}

fn body_has_supported_per_turn_timing(body: &Value) -> bool {
    body_model_capability(body).is_some_and(|capability| capability.per_turn_timing)
        && (body.pointer("/output_config/timing").is_some()
            || body
                .get("messages")
                .and_then(Value::as_array)
                .is_some_and(|messages| {
                    messages
                        .iter()
                        .any(|message| message.pointer("/output_config/timing").is_some())
                }))
}

fn body_has_inline_tool_addition(body: &Value) -> bool {
    body.get("messages")
        .and_then(Value::as_array)
        .is_some_and(|messages| {
            messages.iter().any(|message| {
                message
                    .get("content")
                    .and_then(Value::as_array)
                    .is_some_and(|blocks| {
                        blocks.iter().any(|block| {
                            block
                                .get("type")
                                .and_then(Value::as_str)
                                .is_some_and(|kind| kind.eq_ignore_ascii_case("tool_addition"))
                                && block.pointer("/tool/definition").is_some()
                        })
                    })
            })
        })
}

fn body_has_supported_mid_conversation_clear_at(body: &Value) -> bool {
    body_model_supports_mid_conversation_system(body)
        && body
            .get("messages")
            .and_then(Value::as_array)
            .is_some_and(|messages| {
                messages
                    .iter()
                    .any(|message| message.get("clear_at").is_some())
            })
}

fn body_has_safeguards(body: &Value) -> bool {
    body.get("safeguards").is_some()
}

fn body_has_thinking_block_binding(body: &Value) -> bool {
    body.pointer("/thinking/block_binding").is_some()
}

fn body_has_prompt_cache_evict(body: &Value) -> bool {
    fn contains(value: &Value) -> bool {
        match value {
            Value::Object(object) => {
                object.contains_key("evict_on_complete") || object.values().any(contains)
            }
            Value::Array(items) => items.iter().any(contains),
            _ => false,
        }
    }
    contains(body)
}

fn body_server_side_fallback_beta(body: &Value) -> Option<&'static str> {
    match body.get("fallbacks") {
        Some(Value::String(value)) if value == "default" => Some(SERVER_SIDE_FALLBACK_DEFAULT_BETA),
        Some(Value::Array(values))
            if !values.is_empty()
                && values
                    .iter()
                    .all(|value| value.as_str().is_some_and(|value| !value.trim().is_empty())) =>
        {
            Some(SERVER_SIDE_FALLBACK_ARRAY_BETA)
        }
        _ => None,
    }
}

fn sanitize_claude_fallback_fields(
    body: &mut Value,
    headers: &HeaderMap,
    internal_betas: &[String],
    operation: ClaudeBetaOperation,
    client_class: ClaudeClientClass,
) {
    let requested = requested_anthropic_betas(headers, internal_betas);
    let generation_beta_profile_enabled =
        client_class.is_confirmed_native() || current_beta_profile_enabled();
    let keep_fallbacks = operation == ClaudeBetaOperation::Messages
        && generation_beta_profile_enabled
        && body_server_side_fallback_beta(body)
            .is_some_and(|required| requested.iter().any(|requested| requested == required));
    let Some(object) = body.as_object_mut() else {
        return;
    };
    if object.contains_key("fallbacks") && !keep_fallbacks {
        object.remove("fallbacks");
        crate::metrics::record_claude_beta_decision(operation.as_str(), "fallback_stripped");
        tracing::debug!(
            operation = operation.as_str(),
            "stripped Claude fallback field without an exact approved beta/shape pair"
        );
    }
    let valid_fallback_credit = operation == ClaudeBetaOperation::Messages
        && generation_beta_profile_enabled
        && object
            .get("fallback_credit_token")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty());
    if object.contains_key("fallback_credit_token") && !valid_fallback_credit {
        object.remove("fallback_credit_token");
        crate::metrics::record_claude_beta_decision(operation.as_str(), "fallback_credit_stripped");
        tracing::debug!(
            operation = operation.as_str(),
            "stripped invalid Claude fallback credit field"
        );
    }
}

fn body_has_fallback_credit(body: &Value) -> bool {
    body.get("fallback_credit_token")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}

fn body_has_fallbacks(body: &Value) -> bool {
    body.get("fallbacks").is_some()
}

fn body_has_structured_output(body: &Value) -> bool {
    body.get("output_format").is_some_and(Value::is_object)
        || body
            .pointer("/output_config/format")
            .is_some_and(Value::is_object)
}

fn body_has_fast_mode(body: &Value) -> bool {
    body.get("speed")
        .and_then(Value::as_str)
        .is_some_and(|value| value.eq_ignore_ascii_case("fast"))
}

fn body_has_diagnostics(body: &Value) -> bool {
    body.get("diagnostics").is_some_and(Value::is_object)
}

fn stainless_timeout_for_body(body: Option<&Value>) -> String {
    if body
        .and_then(|body| body.get("stream"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        "600".to_string()
    } else {
        "60".to_string()
    }
}

fn ensure_claude_metadata_user_id(body: &mut Value, identity_seed: &str, session_id: &str) {
    let Some(object) = body.as_object_mut() else {
        return;
    };
    let metadata = object
        .entry("metadata")
        .or_insert_with(|| serde_json::json!({}));
    if !metadata.is_object() {
        return;
    }
    let Some(metadata) = metadata.as_object_mut() else {
        return;
    };
    if metadata
        .get("user_id")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
    {
        return;
    }
    let modern = serde_json::json!({"device_id":stable_hex(identity_seed, 64), "account_uuid":"", "session_id":session_id}).to_string();
    let user_id = if crate::domain::claude_identity::parse_metadata_identity(&modern).is_some() {
        modern
    } else {
        format!(
            "user_{}_account__session_{session_id}",
            stable_hex(identity_seed, 16)
        )
    };
    metadata.insert("user_id".to_string(), Value::String(user_id));
}

fn validated_claude_session_id(
    headers: &HeaderMap,
    body: Option<&Value>,
) -> Result<Option<String>, ProxyError> {
    let mut session: Option<String> = None;
    let mut observe = |value: &str| -> Result<(), ProxyError> {
        let value = value.trim();
        if !crate::domain::claude_identity::valid_session_identifier(value) {
            return Err(ProxyError::bad_request("Invalid Claude session identity"));
        }
        if session.as_deref().is_some_and(|previous| previous != value) {
            return Err(ProxyError::bad_request(
                "Claude header and metadata session identities conflict",
            ));
        }
        session = Some(value.to_string());
        Ok(())
    };
    for name in [
        "x-tokenswitch-session-id",
        "x-claude-code-session-id",
        "claude-code-session-id",
    ] {
        for value in headers.get_all(name) {
            observe(
                value
                    .to_str()
                    .map_err(|_| ProxyError::bad_request("Invalid Claude session header"))?,
            )?;
        }
    }
    if let Some(body) = body {
        if let Some(value) = body
            .pointer("/metadata/user_id")
            .and_then(Value::as_str)
            .and_then(parse_session_from_user_id)
        {
            observe(&value)?;
        }
        for pointer in ["/metadata/session_id", "/metadata/sessionId"] {
            if let Some(value) = body.pointer(pointer) {
                observe(value.as_str().ok_or_else(|| {
                    ProxyError::bad_request("Invalid Claude metadata session identity")
                })?)?;
            }
        }
    }
    Ok(session)
}

fn parse_session_from_user_id(user_id: &str) -> Option<String> {
    crate::domain::claude_identity::session_from_metadata_user_id(user_id)
}

fn is_quota_probe(body: &Value) -> bool {
    body.get("model").and_then(Value::as_str) == Some("claude-haiku-4-5-20251001")
        && body.get("max_tokens").and_then(Value::as_u64) == Some(1)
        && body
            .get("tools")
            .is_none_or(|tools| tools.as_array().is_some_and(Vec::is_empty))
        && body
            .get("messages")
            .and_then(Value::as_array)
            .is_some_and(|messages| {
                messages.len() == 1
                    && messages[0].get("role").and_then(Value::as_str) == Some("user")
                    && messages[0]
                        .get("content")
                        .and_then(Value::as_str)
                        .is_some_and(|text| matches!(text.trim(), "quota" | "test" | "." | "probe"))
            })
}

pub(crate) fn thread_beta_requirements(body: &[u8]) -> Result<Vec<&'static str>, ProxyError> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| ProxyError::bad_request("invalid Claude Thread payload"))?;
    let messages = value.get("messages").and_then(Value::as_array);
    let per_turn_effort = body_model_supports_per_turn_effort(&value)
        && messages.is_some_and(|messages| {
            messages
                .iter()
                .any(|message| message.pointer("/output_config/effort").is_some())
        });
    let tool_changes = body_model_supports_mid_conversation_tool_changes(&value)
        && messages.is_some_and(|messages| {
            messages.iter().any(|message| {
                message
                    .get("content")
                    .and_then(Value::as_array)
                    .is_some_and(|blocks| {
                        blocks.iter().any(|block| {
                            matches!(
                                block.get("type").and_then(Value::as_str),
                                Some("tool_addition" | "tool_removal")
                            )
                        })
                    })
            })
        });
    let mut required = vec![MESSAGE_THREADS_BETA];
    for (needed, beta) in [
        (body_has_effort(&value), EFFORT_BETA),
        (per_turn_effort, PER_TURN_CONTROL_BETA),
        (tool_changes, MID_CONVERSATION_TOOL_CHANGES_BETA),
        (body_has_context_management(&value), CONTEXT_MANAGEMENT_BETA),
        (body_has_fast_mode(&value), FAST_MODE_BETA),
        (body_has_advisor_tool(&value), ADVISOR_TOOL_BETA),
        (
            body_has_thinking_block_binding(&value),
            THINKING_BINDING_CONTROLS_BETA,
        ),
        (has_extended_cache_ttl(&value), EXTENDED_CACHE_TTL_BETA),
        (body_has_advanced_tool_use(&value), ADVANCED_TOOL_USE_BETA),
        (body_has_inline_tool_addition(&value), INLINE_TOOLS_BETA),
        (
            body_has_thinking_display_updates(&value),
            THINKING_DISPLAY_UPDATES_BETA,
        ),
        (
            body_has_supported_per_turn_timing(&value),
            PER_TURN_TIMING_BETA,
        ),
        (body_has_structured_output(&value), STRUCTURED_OUTPUTS_BETA),
        (
            body_has_supported_mid_conversation_clear_at(&value),
            MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA,
        ),
        (body_has_safeguards(&value), DANGEROUS_TOOL_USE_BETA),
        (
            body_has_prompt_cache_evict(&value),
            PROMPT_CACHING_EVICT_BETA,
        ),
        (body_has_diagnostics(&value), CACHE_DIAGNOSIS_BETA),
        (body_has_fallback_credit(&value), FALLBACK_CREDIT_BETA),
    ] {
        if needed {
            required.push(beta);
        }
    }
    if let Some(beta) = body_server_side_fallback_beta(&value) {
        required.push(beta);
    }
    Ok(required)
}

pub(crate) fn resign_thread_body(body: &mut Bytes) -> Result<(), ProxyError> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| ProxyError::bad_request("invalid Claude Thread body"))?;
    *body = Bytes::from(
        serde_json::to_vec(&finalize_claude_cch(value))
            .map_err(|_| ProxyError::bad_request("cannot sign Claude Thread body"))?,
    );
    Ok(())
}

fn synth_session_id(identity_seed: &str, body: &Value) -> String {
    if let Some(first_user_text) = first_user_text_for_session_seed(body) {
        return stable_uuid(&format!("{identity_seed}:first_user:{first_user_text}"));
    }
    let day_bucket = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() / 86_400)
        .unwrap_or_default();
    stable_uuid(&format!("{identity_seed}:{day_bucket}"))
}

fn first_user_text_for_billing(body: &Value) -> Option<&str> {
    body.get("messages")
        .and_then(Value::as_array)?
        .iter()
        .filter(|message| message.get("role").and_then(Value::as_str) == Some("user"))
        .find_map(|message| {
            let content = message.get("content")?;
            match content {
                Value::String(text) => (!text.is_empty()).then_some(text.as_str()),
                Value::Array(blocks) => blocks.iter().find_map(|block| {
                    (block.get("type").and_then(Value::as_str) == Some("text"))
                        .then(|| block.get("text").and_then(Value::as_str))
                        .flatten()
                        .filter(|text| !text.is_empty())
                }),
                _ => None,
            }
        })
}

fn first_user_text_for_session_seed(body: &Value) -> Option<String> {
    let messages = body.get("messages").and_then(Value::as_array)?;
    messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))
        .or_else(|| messages.first())
        .and_then(|message| message.get("content"))
        .and_then(content_text_for_seed)
}

fn content_text_for_seed(content: &Value) -> Option<String> {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| {
                block
                    .get("text")
                    .or_else(|| block.get("content"))
                    .and_then(Value::as_str)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    };
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let normalized = normalized.trim();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.chars().take(256).collect())
    }
}

fn stable_uuid(seed: &str) -> String {
    let digest = Sha256::digest(seed.as_bytes());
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

fn stable_hex(seed: &str, max_chars: usize) -> String {
    let digest = Sha256::digest(seed.as_bytes());
    let mut output = String::with_capacity(max_chars);
    for byte in digest {
        if output.len() >= max_chars {
            break;
        }
        output.push_str(&format!("{byte:02x}"));
    }
    output.truncate(max_chars);
    output
}

fn cch_signature_present(text: &str) -> bool {
    find_cch_range(text).is_some()
}

fn replace_cch_value(text: &str, replacement: &str) -> String {
    let Some((start, end)) = find_cch_range(text) else {
        return text.to_string();
    };
    let mut output = String::with_capacity(text.len() - (end - start) + replacement.len());
    output.push_str(&text[..start]);
    output.push_str("cch=");
    output.push_str(replacement);
    output.push(';');
    output.push_str(&text[end..]);
    output
}

fn find_cch_range(text: &str) -> Option<(usize, usize)> {
    static NEEDLE: OnceLock<&'static str> = OnceLock::new();
    let needle = NEEDLE.get_or_init(|| "cch=");
    let bytes = text.as_bytes();
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find(needle) {
        let start = search_from + rel;
        if start > 0 {
            let prev = bytes[start - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                search_from = start + 1;
                continue;
            }
        }
        let hex_start = start + needle.len();
        if hex_start + 6 > bytes.len() {
            return None;
        }
        let hex_part = &text[hex_start..hex_start + 5];
        if hex_part.chars().all(|c| c.is_ascii_hexdigit()) && bytes[hex_start + 5] == b';' {
            return Some((start, hex_start + 6));
        }
        search_from = start + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const WIRE_PROFILE_JSON: &str =
        include_str!("../../assets/contract/claude-oauth-wire-profile.json");

    #[test]
    fn claude_effort_diagnostics_select_only_explicit_named_controls() {
        let mut body = json!({
            "model":"claude-fable-5-2[1m]",
            "output_config":{"effort":"medium"},
            "messages":[
                {"role":"system","output_config":{"effort":"low"}},
                {"role":"system","output_config":{"effort":" XHIGH "}},
                {"role":"system","output_config":{"effort":"unknown"}},
                {"role":"system","output_config":{"effort":42}},
                {"role":"system","output_config":{"effort":" "}},
                {"role":"system","content":[{"output_config":{"effort":"max"}}]},
                {"role":"assistant","output_config":{"effort":"max"}},
                {"role":"user","output_config":{"effort":"high"}}
            ]
        });
        assert_eq!(reasoning_effort_for_diagnostics(&body), Some("xhigh"));
        for mode in ["disabled", "between_tools"] {
            body["thinking"] = json!({"type":mode});
            assert_eq!(reasoning_effort_for_diagnostics(&body), Some("medium"));
        }
        body["thinking"] = json!({"type":"adaptive"});
        for model in ["claude-sonnet-5", "unknown-model-high"] {
            body["model"] = json!(model);
            assert_eq!(reasoning_effort_for_diagnostics(&body), Some("medium"));
        }
        body["output_config"]["effort"] = json!(" MAX ");
        assert_eq!(reasoning_effort_for_diagnostics(&body), Some("max"));
        for invalid in [
            json!(null),
            json!(2048),
            json!(""),
            json!("auto"),
            json!("unknown"),
        ] {
            body["output_config"]["effort"] = invalid;
            assert_eq!(reasoning_effort_for_diagnostics(&body), None);
        }
    }

    #[test]
    fn thread_requirements_include_per_turn_effort_and_tool_changes_not_just_header_declarations() {
        let request = json!({
            "model":"claude-fable-5-2",
            "thread":{"type":"continue","previous_message_id":"msg_previous"},
            "messages":[
                {"role":"user","content":"next"},
                {"role":"system","output_config":{"effort":"xhigh"},"content":[
                    {"type":"tool_removal","tool":{"type":"tool_reference","name":"old_tool"}}
                ]}
            ]
        });
        let required = thread_beta_requirements(&serde_json::to_vec(&request).unwrap()).unwrap();
        assert!(required.contains(&MESSAGE_THREADS_BETA));
        assert!(required.contains(&PER_TURN_CONTROL_BETA));
        assert!(required.contains(&MID_CONVERSATION_TOOL_CHANGES_BETA));
        assert!(!required.contains(&MID_CONVERSATION_SYSTEM_BETA));
    }

    #[test]
    fn fable52_wire_golden_and_modern_session_are_consistent() {
        let identity=json!({"device_id":"f".repeat(64),"account_uuid":"","session_id":"11111111-2222-4333-8444-555555555555"}).to_string();
        let mut body=Bytes::from(serde_json::to_vec(&json!({"model":"claude-fable-5-2","max_tokens":1,"messages":[{"role":"user","content":"hello"}],"metadata":{"user_id":identity}})).unwrap());
        let mut headers = HeaderMap::new();
        headers.insert(
            "user-agent",
            "claude-cli/2.1.321 (external, cli)".parse().unwrap(),
        );
        headers.insert("x-app", "cli".parse().unwrap());
        headers.insert("anthropic-beta", CLAUDE_CODE_BETA.parse().unwrap());
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let result =
            apply_forward_contract(&mut url, &mut body, &headers, "scope", false, None).unwrap();
        assert_eq!(
            result.session_id.as_deref(),
            Some("11111111-2222-4333-8444-555555555555")
        );
        assert!(result
            .headers
            .iter()
            .any(|(key, value)| *key == "user-agent"
                && value == "claude-cli/2.1.321 (external, cli)"));
        headers.insert("x-claude-code-session-id", "different".parse().unwrap());
        assert!(
            apply_forward_contract(&mut url, &mut body, &headers, "scope", false, None).is_err()
        );
        let profile: Value = serde_json::from_str(WIRE_PROFILE_JSON).unwrap();
        let vector = profile["cch"]["goldenVectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["profile"] == "2.1.321-prompt-ping")
            .unwrap();
        let signed = sign_claude_oauth_messages_body(vector["syntheticBody"].clone());
        let expected = vector["signature"].as_str().unwrap();
        assert!(
            signed["system"][0]["text"]
                .as_str()
                .unwrap()
                .contains(&format!("cch={expected};")),
            "{}",
            signed["system"][0]["text"]
        );
    }

    #[test]
    fn fable52_beta_order_thread_shape_and_quota_probe_are_2321_specific() {
        let body = json!({"model":"claude-fable-5-2","thread":{"type":"create"},"thinking":{"type":"adaptive","display":"updates"},"safeguards":{"type":"dangerous_tool_use"},"tools":[{"type":"advisor_20260301","name":"advisor"}]});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        let flags = beta.split(',').collect::<Vec<_>>();
        assert!(
            flags.iter().position(|flag| *flag == ADVISOR_TOOL_BETA)
                < flags
                    .iter()
                    .position(|flag| *flag == THINKING_TOKEN_COUNT_BETA)
        );
        assert!(
            flags.iter().position(|flag| *flag == EFFORT_BETA)
                < flags
                    .iter()
                    .position(|flag| *flag == DANGEROUS_TOOL_USE_BETA)
        );
        assert!(flags.contains(&MESSAGE_THREADS_BETA));
        assert!(!flags.contains(&MID_CONVERSATION_SYSTEM_BETA));
        let probe = json!({"model":"claude-haiku-4-5-20251001","max_tokens":1,"messages":[{"role":"user","content":"quota"}]});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&probe),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert_eq!(beta,"oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,context-management-2025-06-27,prompt-caching-scope-2026-01-05");
    }

    #[test]
    fn fable52_captured_beta_shape_and_count_tokens_contract() {
        let body = json!({
            "model":"claude-fable-5-2", "max_tokens":128000, "stream":true,
            "messages":[{"role":"user","content":"say ok"},{"role":"system","content":[{"type":"tool_addition","tool":{"type":"tool_definition","definition":{"name":"Guide","input_schema":{"type":"object"}}}}]}],
            "tools":[{"type":"advisor_20260301","name":"advisor","defer_loading":true}],
            "thinking":{"type":"adaptive","display":"updates"},
            "safeguards":{"type":"dangerous_tool_use"}, "diagnostics":{}, "thread":{"type":"create"},
            "system":[{"type":"text","text":"prompt","cache_control":{"type":"ephemeral","ttl":"1h"}}]
        });
        let expected = "claude-code-20250219,oauth-2025-04-20,interleaved-thinking-2025-05-14,context-management-2025-06-27,prompt-caching-scope-2026-01-05,per-turn-control-2026-07-01,mid-conversation-tool-changes-2026-07-01,inline-tools-2026-09-15,advisor-tool-2026-03-01,thinking-token-count-2026-05-13,advanced-tool-use-2025-11-20,mid-conversation-system-clear-at-2026-08-21,effort-2025-11-24,dangerous-tool-use-2026-09-03,thinking-binding-controls-2026-08-01,thinking-display-updates-2026-08-18,extended-cache-ttl-2025-04-11,cache-diagnosis-2026-04-07,message-threads-2026-08-12";
        assert_eq!(
            build_anthropic_beta_value(
                &HeaderMap::new(),
                Some(&body),
                &[],
                false,
                true,
                ClaudeBetaOperation::Messages
            ),
            expected
        );
        let expected_native = expected.replace(
            ",extended-cache-ttl",
            ",afk-mode-2026-01-31,extended-cache-ttl",
        );
        let mut headers = HeaderMap::new();
        headers.insert("anthropic-beta", expected_native.parse().unwrap());
        assert_eq!(
            build_anthropic_beta_value_for_class(
                &headers,
                Some(&body),
                &[],
                false,
                true,
                ClaudeBetaOperation::Messages,
                ClaudeClientClass::NativeCli
            ),
            expected_native
        );
        let mut count_body = Bytes::from(body.to_string());
        let mut url = "https://api.anthropic.com/v1/messages/count_tokens".into();
        let contract = apply_count_tokens_forward_contract(
            &mut url,
            &mut count_body,
            &HeaderMap::new(),
            "fable52-count",
            false,
        )
        .unwrap();
        let count: Value = serde_json::from_slice(&count_body).unwrap();
        assert_eq!(count["model"], "claude-fable-5-2");
        for field in [
            "max_tokens",
            "stream",
            "thinking",
            "output_config",
            "safeguards",
            "thread",
        ] {
            assert!(count.get(field).is_none(), "generation-only {field}");
        }
        let beta = contract
            .headers
            .iter()
            .find(|(key, _)| *key == "anthropic-beta")
            .unwrap()
            .1
            .as_str();
        assert_eq!(beta,"claude-code-20250219,oauth-2025-04-20,interleaved-thinking-2025-05-14,context-management-2025-06-27,advisor-tool-2026-03-01,token-counting-2024-11-01");
        assert_eq!(count, sign_claude_oauth_messages_body(count.clone()));
    }

    #[test]
    fn fable52_oauth_conversion_preserves_system_blocks_through_final_wire_signing() {
        let input = json!({"model":"claude-fable-5-2","reasoning_effort":"xhigh","messages":[
            {"role":"system","content":[{"type":"text","text":"first instruction","cache_control":{"type":"ephemeral"}},{"type":"text","text":"second instruction"}]},
            {"role":"user","content":"hello"},{"role":"developer","content":"updated instruction"}
        ]});
        let converted = super::super::transforms::openai_chat_to_claude_oauth(&input).unwrap();
        let mut body = Bytes::from(converted.to_string());
        let mut url = "https://api.anthropic.com/v1/messages".into();
        apply_forward_contract(
            &mut url,
            &mut body,
            &HeaderMap::new(),
            "fable52-conversion",
            false,
            None,
        )
        .unwrap();
        let actual: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(actual["system"][2]["text"], "first instruction");
        assert!(actual["system"][2].get("cache_control").is_some());
        assert_eq!(actual["system"][3]["text"], "second instruction");
        assert_eq!(actual["messages"][0]["role"], "user");
        assert_eq!(actual["messages"][1]["role"], "system");
        assert_eq!(
            actual["messages"][1]["content"][0]["text"],
            "updated instruction"
        );
        assert_eq!(actual["output_config"]["effort"], "xhigh");
        assert_eq!(actual, sign_claude_oauth_messages_body(actual.clone()));
    }

    #[test]
    fn modern_metadata_rejects_conflicting_repeated_headers_and_outer_session_fields() {
        let session = "11111111-2222-4333-8444-555555555555";
        let identity =
            json!({"device_id":"f".repeat(64),"account_uuid":"","session_id":session}).to_string();
        let body =
            json!({"metadata":{"user_id":identity,"session_id":session,"sessionId":session}});
        let mut headers = HeaderMap::new();
        for name in [
            "x-tokenswitch-session-id",
            "x-claude-code-session-id",
            "claude-code-session-id",
        ] {
            headers.insert(name, session.parse().unwrap());
        }
        assert_eq!(
            validated_claude_session_id(&headers, Some(&body))
                .unwrap()
                .as_deref(),
            Some(session)
        );
        let mut conflict = body.clone();
        conflict["metadata"]["sessionId"] = json!("other");
        assert!(validated_claude_session_id(&headers, Some(&conflict)).is_err());
        headers.append("x-claude-code-session-id", "other".parse().unwrap());
        assert!(validated_claude_session_id(&headers, Some(&body)).is_err());
    }

    #[test]
    fn ensure_beta_query_appends_or_merges() {
        assert_eq!(
            ensure_claude_oauth_beta_query("https://api.anthropic.com/v1/messages"),
            "https://api.anthropic.com/v1/messages?beta=true"
        );
        assert_eq!(
            ensure_claude_oauth_beta_query(
                "https://api.anthropic.com/v1/messages?beta=true&foo=bar"
            ),
            "https://api.anthropic.com/v1/messages?beta=true&foo=bar"
        );
        assert_eq!(
            ensure_claude_oauth_beta_query("https://api.anthropic.com/v1/messages?foo=bar"),
            "https://api.anthropic.com/v1/messages?beta=true&foo=bar"
        );
        assert_eq!(
            ensure_claude_oauth_beta_query(
                "https://api.anthropic.com/v1/messages?beta=false&foo=bar&beta=true"
            ),
            "https://api.anthropic.com/v1/messages?beta=true&foo=bar"
        );
    }

    #[test]
    fn inject_billing_header_when_no_system() {
        let body = json!({"model": "claude-opus-4-7", "max_tokens": 16, "messages": []});
        let result = ensure_claude_oauth_billing_header_system(body);
        let system = result["system"].as_array().expect("system must be array");
        assert_eq!(system.len(), 2);
        assert!(system[0]["text"]
            .as_str()
            .unwrap_or("")
            .starts_with(BILLING_PREFIX));
        assert_eq!(
            system[1]["text"].as_str().unwrap_or(""),
            CLAUDE_CODE_IDENTITY_TEXT
        );
        assert!(system[0].get("cache_control").is_none());
        assert!(system[1].get("cache_control").is_some());
        assert_eq!(result["tools"], json!([]));
    }

    #[test]
    fn claude_defaults_fill_missing_wire_fields() {
        let result = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-sonnet-4-6",
            "messages": [],
            "thinking": {"type": "enabled"}
        }));

        assert_eq!(result["max_tokens"], json!(128_000));
        assert_eq!(result["temperature"], json!(1));
        assert_eq!(
            result["context_management"],
            json!({"edits": [{"type": "clear_thinking_20251015", "keep": "all"}]})
        );
    }

    #[test]
    fn claude_defaults_preserve_explicit_values_except_invalid_thinking_sampling() {
        let result = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 4096,
            "temperature": 0,
            "messages": [],
            "thinking": {"type": "adaptive"},
            "context_management": {"edits": []}
        }));

        assert_eq!(result["max_tokens"], json!(4096));
        assert_eq!(result["temperature"], json!(1));
        assert_eq!(result["context_management"], json!({"edits": []}));
    }

    #[test]
    fn claude_context_management_is_only_added_for_supported_thinking_modes() {
        let result = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-sonnet-4-6",
            "messages": [],
            "thinking": {"type": "disabled"}
        }));

        assert!(result.get("context_management").is_none());
    }

    #[test]
    fn claude_cache_ttl_defaults_to_wire_compatible_five_minutes() {
        assert_eq!(
            claude_cache_control_for_ttl(None),
            json!({"type": "ephemeral"})
        );
        assert_eq!(
            claude_cache_control_for_ttl(Some("5m")),
            json!({"type": "ephemeral"})
        );
        assert_eq!(
            claude_cache_control_for_ttl(Some("invalid")),
            json!({"type": "ephemeral"})
        );
        assert_eq!(
            claude_cache_control_for_ttl(Some("1h")),
            json!({"type": "ephemeral", "ttl": "1h"})
        );
    }

    #[test]
    fn native_leading_string_system_is_hoisted_without_moving_mid_conversation_system() {
        let mut body = json!({
            "system": "existing",
            "messages": [
                {"role": "system", "content": "leading"},
                {"role": "user", "content": "hello"},
                {"role": "system", "content": "keep in place"},
                {"role": "assistant", "content": "answer"}
            ]
        });

        assert!(hoist_leading_text_system_messages(&mut body));
        assert_eq!(
            body["system"],
            json!([
                {"type": "text", "text": "existing"},
                {"type": "text", "text": "leading"}
            ])
        );
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][1]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "keep in place");
    }

    #[test]
    fn native_leading_block_system_preserves_block_metadata_and_existing_blocks() {
        let mut body = json!({
            "system": [{"type": "text", "text": "existing", "cache_control": {"type": "ephemeral", "ttl": "1h"}}],
            "messages": [
                {"role": "developer", "content": [
                    {"type": "text", "text": "leading", "cache_control": {"type": "ephemeral", "ttl": "1h"}}
                ]},
                {"role": "user", "content": "hello"}
            ]
        });

        assert!(hoist_leading_text_system_messages(&mut body));
        assert_eq!(body["system"].as_array().unwrap().len(), 2);
        assert_eq!(body["system"][1]["text"], "leading");
        assert_eq!(body["system"][1]["cache_control"]["ttl"], "1h");
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn native_leading_directives_remain_while_text_is_hoisted() {
        let directive = json!({
            "role": "system",
            "content": [],
            "output_config": {"effort": "high"}
        });
        let mut body = json!({
            "messages": [
                directive.clone(),
                {"role": "system", "content": [{"type": "text", "text": "style"}]},
                {"role": "user", "content": "hello"}
            ]
        });

        assert!(hoist_leading_text_system_messages(&mut body));
        assert_eq!(body["system"], json!([{"type": "text", "text": "style"}]));
        assert_eq!(body["messages"][0], directive);
        assert_eq!(body["messages"][1]["role"], "user");
    }

    #[test]
    fn native_leading_mixed_system_preserves_effort_and_non_text_blocks() {
        let mut body = json!({
            "messages": [
                {"role": "system", "content": [
                    {"type": "text", "text": "style"},
                    {"type": "future_directive", "value": "keep"}
                ], "output_config": {"effort": "low"}},
                {"role": "user", "content": "hello"}
            ]
        });

        assert!(hoist_leading_text_system_messages(&mut body));
        assert_eq!(body["system"], json!([{"type": "text", "text": "style"}]));
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["output_config"]["effort"], "low");
        assert_eq!(
            body["messages"][0]["content"],
            json!([{"type": "future_directive", "value": "keep"}])
        );
        assert_eq!(body["messages"][1]["role"], "user");
    }

    #[test]
    fn native_user_first_system_hoist_is_a_value_identical_noop() {
        let mut body = json!({
            "system": [{"type": "text", "text": "existing"}],
            "messages": [
                {"role": "user", "content": "hello"},
                {"role": "system", "content": "mid"}
            ]
        });
        let original = body.clone();

        assert!(!hoist_leading_text_system_messages(&mut body));
        assert_eq!(body, original);
    }

    #[test]
    fn native_leading_system_hoist_runs_before_final_cch_signature() {
        let mut headers = HeaderMap::new();
        headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
        headers.insert(
            "user-agent",
            axum::http::HeaderValue::from_static("claude-cli/2.1.258 (external, cli, linux-x64)"),
        );
        headers.insert(
            "x-stainless-package-version",
            axum::http::HeaderValue::from_static("0.112.1"),
        );
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(CLAUDE_CODE_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","system":[{"type":"text","text":"x-anthropic-billing-header: cc_version=2.1.258.1e2; cc_entrypoint=cli; cch=00000;"}],"metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"system","content":[{"type":"text","text":"style","cache_control":{"type":"ephemeral","ttl":"1h"}}]},{"role":"user","content":"hi"}]}"#,
        );

        apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None).unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["system"][1]["text"], "style");
        assert_eq!(value["system"][1]["cache_control"]["ttl"], "1h");
        assert_eq!(value["messages"][0]["role"], "user");
        assert_eq!(sign_claude_oauth_messages_body(value.clone()), value);
    }

    #[test]
    fn native_forward_contract_keeps_mixed_leading_effort_directive() {
        let mut headers = HeaderMap::new();
        headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
        headers.insert(
            "user-agent",
            axum::http::HeaderValue::from_static("claude-cli/2.1.258 (external, cli, linux-x64)"),
        );
        headers.insert(
            "x-stainless-package-version",
            axum::http::HeaderValue::from_static("0.112.1"),
        );
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(CLAUDE_CODE_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"system","content":[{"type":"text","text":"style"}],"output_config":{"effort":"low"}},{"role":"user","content":"hi"}]}"#,
        );

        apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None).unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["system"][0]["text"], "style");
        assert_eq!(value["messages"][0]["role"], "system");
        assert_eq!(value["messages"][0]["content"], json!([]));
        assert_eq!(value["messages"][0]["output_config"]["effort"], "low");
        assert_eq!(value["messages"][1]["role"], "user");
        assert_eq!(sign_claude_oauth_messages_body(value.clone()), value);
    }

    #[test]
    fn claude_request_category_cache_matrix_preserves_only_supported_one_hour_requests() {
        const HELPER_BETA: &str = "oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,thinking-token-count-2026-05-13,context-management-2025-06-27,prompt-caching-scope-2026-01-05";
        struct Case {
            name: &'static str,
            beta: &'static str,
            subagent: bool,
            count_tokens: bool,
            body: Value,
            expect_extended_beta: bool,
            expect_one_hour_body: bool,
        }
        let native_metadata = json!({"user_id": "user_a_account__session_abc"});
        let cases = vec![
            Case {
                name: "main_non_stream_explicit_1h_header_beta",
                beta: "claude-code-20250219,extended-cache-ttl-2025-04-11",
                subagent: false,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "stream": false,
                    "metadata": native_metadata.clone(),
                    "messages": [{"role":"user","content":[{"type":"text","text":"hi","cache_control":{"type":"ephemeral","ttl":"1h"}}]}]
                }),
                expect_extended_beta: true,
                expect_one_hour_body: true,
            },
            Case {
                name: "main_stream_explicit_5m",
                beta: "claude-code-20250219",
                subagent: false,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "stream": true,
                    "metadata": native_metadata.clone(),
                    "messages": [{"role":"user","content":[{"type":"text","text":"hi","cache_control":{"type":"ephemeral","ttl":"5m"}}]}]
                }),
                expect_extended_beta: true,
                expect_one_hour_body: false,
            },
            Case {
                name: "subagent_stream_explicit_1h",
                beta: "claude-code-20250219,extended-cache-ttl-2025-04-11",
                subagent: true,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "stream": true,
                    "metadata": native_metadata.clone(),
                    "messages": [{"role":"user","content":[{"type":"text","text":"task","cache_control":{"type":"ephemeral","ttl":"1h"}}]}]
                }),
                expect_extended_beta: true,
                expect_one_hour_body: true,
            },
            Case {
                name: "subagent_non_stream_default_5m",
                beta: "claude-code-20250219",
                subagent: true,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "stream": false,
                    "metadata": native_metadata.clone(),
                    "messages": [{"role":"user","content":[{"type":"text","text":"task","cache_control":{"type":"ephemeral"}}]}]
                }),
                expect_extended_beta: false,
                expect_one_hour_body: false,
            },
            Case {
                name: "probe_strips_explicit_1h",
                beta: "claude-code-20250219,extended-cache-ttl-2025-04-11",
                subagent: false,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "max_tokens": 1,
                    "metadata": native_metadata.clone(),
                    "system": [{"type":"text","text":"probe","cache_control":{"type":"ephemeral","ttl":"1h"}}],
                    "messages": [{"role":"user","content":"probe"}]
                }),
                expect_extended_beta: false,
                expect_one_hour_body: false,
            },
            Case {
                name: "helper_strips_explicit_1h",
                beta: HELPER_BETA,
                subagent: false,
                count_tokens: false,
                body: json!({
                    "model": "claude-haiku-4-5-20251001", "max_tokens": 1024,
                    "metadata": native_metadata.clone(),
                    "system": [{"type":"text","text":"classify","cache_control":{"type":"ephemeral","ttl":"1h"}}],
                    "messages": [{"role":"user","content":"classify"}]
                }),
                expect_extended_beta: false,
                expect_one_hour_body: false,
            },
            Case {
                name: "count_tokens_strips_generation_only_1h",
                beta: "claude-code-20250219,extended-cache-ttl-2025-04-11",
                subagent: false,
                count_tokens: true,
                body: json!({
                    "model": "claude-sonnet-5",
                    "system": [{"type":"text","text":"count","cache_control":{"type":"ephemeral","ttl":"1h"}}],
                    "messages": [{"role":"user","content":"count"}]
                }),
                expect_extended_beta: false,
                expect_one_hour_body: false,
            },
            Case {
                name: "third_party_body_beta_stream",
                beta: "",
                subagent: false,
                count_tokens: false,
                body: json!({
                    "model": "claude-sonnet-5", "stream": true,
                    "betas": ["extended-cache-ttl-2025-04-11"],
                    "tools": [{"name":"lookup","input_schema":{"type":"object"},"cache_control":{"type":"ephemeral","ttl":"1h"}}],
                    "messages": [{"role":"user","content":"hi"}]
                }),
                expect_extended_beta: true,
                expect_one_hour_body: true,
            },
        ];

        for case in cases {
            let mut headers = HeaderMap::new();
            if !case.beta.is_empty() {
                headers.insert(
                    "anthropic-beta",
                    axum::http::HeaderValue::from_str(case.beta).unwrap(),
                );
            }
            if case.name != "third_party_body_beta_stream" {
                headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
                headers.insert(
                    "user-agent",
                    axum::http::HeaderValue::from_static(
                        "claude-cli/2.1.258 (external, cli, linux-x64)",
                    ),
                );
            }
            if case.subagent {
                headers.insert(
                    "x-claude-code-agent-id",
                    axum::http::HeaderValue::from_static("agent-sub-123"),
                );
            }
            let mut url = if case.count_tokens {
                "https://api.anthropic.com/v1/messages/count_tokens".to_string()
            } else {
                "https://api.anthropic.com/v1/messages".to_string()
            };
            let mut body = Bytes::from(serde_json::to_vec(&case.body).unwrap());
            let contract = if case.count_tokens {
                apply_count_tokens_forward_contract(
                    &mut url,
                    &mut body,
                    &headers,
                    "account-matrix",
                    false,
                )
            } else {
                apply_forward_contract(&mut url, &mut body, &headers, "account-matrix", false, None)
            }
            .unwrap_or_else(|error| panic!("{}: {}", case.name, error.message));
            let outbound: Value = serde_json::from_slice(&body).unwrap();
            let beta = contract
                .headers
                .iter()
                .find(|(name, _)| *name == "anthropic-beta")
                .map(|(_, value)| value.as_str())
                .unwrap_or_default();
            assert_eq!(
                beta.split(',').any(|item| item == EXTENDED_CACHE_TTL_BETA),
                case.expect_extended_beta,
                "{} beta={beta}",
                case.name
            );
            assert_eq!(
                has_extended_cache_ttl(&outbound),
                case.expect_one_hour_body,
                "{} body={outbound}",
                case.name
            );
            assert!(outbound.get("betas").is_none(), "{}", case.name);
        }
    }

    #[test]
    fn non_claude_code_string_system_moves_to_first_user_message() {
        let body = json!({"model": "x", "max_tokens": 1, "system": "Be helpful.", "messages": []});
        let result = ensure_claude_oauth_billing_header_system(body);
        let system = result["system"].as_array().expect("system must be array");
        assert_eq!(system.len(), 2);
        assert!(system[0]["text"]
            .as_str()
            .unwrap_or("")
            .starts_with(BILLING_PREFIX));
        assert_eq!(
            system[1]["text"].as_str().unwrap_or(""),
            CLAUDE_CODE_IDENTITY_TEXT
        );
        assert_eq!(
            result["messages"][0]["content"].as_str().unwrap_or(""),
            "Be helpful."
        );
    }

    #[test]
    fn third_party_caller_system_precedes_leading_user_run_and_single_terminal_user() {
        for messages in [
            json!([
                {"role":"user","content":"first"},
                {"role":"user","content":"second"},
                {"role":"assistant","content":"answer"}
            ]),
            json!([{"role":"user","content":"only turn"}]),
        ] {
            let body = json!({"model":"claude-sonnet-4-6","system":"Caller instruction","messages":messages.clone()});
            let result = normalize_claude_code_identity(body, "billing-test");
            assert_eq!(
                result
                    .pointer("/messages/0/content")
                    .and_then(Value::as_str),
                Some("Caller instruction")
            );
            assert_eq!(
                result["messages"].as_array().unwrap().len(),
                messages.as_array().unwrap().len() + 1
            );
            assert_eq!(result["messages"][1], messages[0]);
            assert_eq!(
                result.pointer("/system/1/text").and_then(Value::as_str),
                Some(CLAUDE_CODE_IDENTITY_TEXT)
            );
        }
    }

    #[test]
    fn billing_fingerprint_uses_original_user_text_before_system_migration() {
        let body = json!({
            "model": "x",
            "max_tokens": 1,
            "system": "This migrated system prompt must not become billing input.",
            "messages": [{"role": "user", "content": "abcdefghijklmnopqrstuvwxyz"}]
        });
        let result = ensure_claude_oauth_billing_header_system(body);
        let billing = result["system"][0]["text"].as_str().unwrap();

        assert!(billing.contains("cc_version=2.1.321.b8a;"));
        assert_eq!(
            result["messages"][0]["content"],
            json!("This migrated system prompt must not become billing input.")
        );
        assert!(result["system"][0].get("cache_control").is_none());
    }

    #[test]
    fn billing_text_extraction_skips_non_text_user_content() {
        let body = json!({
            "messages": [
                {"role": "assistant", "content": "ignore"},
                {"role": "user", "content": [{"type": "tool_result", "content": "ignore"}]},
                {"role": "user", "content": [{"type": "text", "text": "ping"}]}
            ]
        });
        assert_eq!(first_user_text_for_billing(&body), Some("ping"));
    }

    #[test]
    fn initial_turn_fingerprint_is_stable_across_later_history_and_retry_rewrites() {
        let first = json!({
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": "initial request", "cache_control": {"type": "ephemeral"}}]},
                {"role": "assistant", "content": [{"type": "text", "text": "first answer"}]},
                {"role": "user", "content": "follow-up A"}
            ]
        });
        let second = json!({
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": "initial request"}]},
                {"role": "assistant", "content": [
                    {"type": "thinking", "thinking": "later reasoning", "signature": "CAQS-opaque"},
                    {"type": "text", "text": "different answer"}
                ]},
                {"role": "user", "content": "follow-up B"}
            ]
        });

        let first_text = first_user_text_for_billing(&first).unwrap();
        let second_text = first_user_text_for_billing(&second).unwrap();
        assert_eq!(first_text, second_text);
        assert_eq!(
            claude_billing_header_text_for_prompt(first_text),
            claude_billing_header_text_for_prompt(second_text)
        );
        assert_eq!(
            synth_session_id("account-1", &first),
            synth_session_id("account-1", &second)
        );

        let retry = apply_body_retry_stage(second, ClaudeBodyRetryStage::Thinking);
        assert_eq!(first_user_text_for_billing(&retry), Some("initial request"));
        assert_ne!(
            synth_session_id(
                "account-1",
                &json!({"messages": [{"role": "user", "content": "another initial request"}]})
            ),
            synth_session_id("account-1", &first)
        );
    }

    #[test]
    fn claude_unsigned_blank_thinking_is_cleaned_before_signing_and_counting() {
        for native in [false, true] {
            for count_tokens in [false, true] {
                for display in [false, true] {
                    let mut headers = HeaderMap::new();
                    if native {
                        for (name, value) in [
                            ("x-app", "cli"),
                            ("user-agent", "claude-cli/2.1.329 (external, cli)"),
                            (
                                "anthropic-beta",
                                if display {
                                    "claude-code-20250219,thinking-display-updates-2026-08-18"
                                } else {
                                    "claude-code-20250219,redact-thinking-2026-02-12"
                                },
                            ),
                        ] {
                            headers.insert(name, value.parse().unwrap());
                        }
                    }
                    let mut input = json!({
                        "model":"claude-opus-5-5", "max_tokens":128,
                        "system":[{"type":"text","text":claude_billing_header_text()}],
                        "metadata":{"user_id":"user_test_account__session_history-repair"},
                        "thinking":{"type":"adaptive"},
                        "messages":[
                            {"role":"user","content":"ping"},
                            {"role":"assistant","content":[
                                {"type":"thinking","thinking":" \t\n\u{2003}","signature":""},
                                {"type":"thinking","thinking":"","signature":"CAQS-opaque-native"},
                                {"type":"redacted_thinking","data":"opaque-native-data"},
                                {"type":"tool_use","id":"toolu_history","name":"Read","input":{
                                    "nested":{"type":"thinking","thinking":" ","signature":""}
                                }}
                            ]},
                            {"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_history","content":"ok","cache_control":{"type":"ephemeral"}}]}
                        ]
                    });
                    if display {
                        input["thinking"]["display"] = json!("updates");
                    }
                    let mut expected = input["messages"].clone();
                    expected[1]["content"].as_array_mut().unwrap().remove(0);
                    let mut body = Bytes::from(input.to_string());
                    let mut url = "https://api.anthropic.com/v1/messages".to_string();
                    if count_tokens {
                        apply_count_tokens_forward_contract(
                            &mut url,
                            &mut body,
                            &headers,
                            "account-history",
                            false,
                        )
                        .unwrap();
                    } else {
                        apply_forward_contract(
                            &mut url,
                            &mut body,
                            &headers,
                            "account-history",
                            false,
                            None,
                        )
                        .unwrap();
                    }
                    let prepared: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(prepared["messages"], expected);
                    assert_eq!(sign_claude_oauth_messages_body(prepared.clone()), prepared);
                    if !count_tokens {
                        assert_eq!(prepared["thinking"]["type"], "adaptive");
                        assert_eq!(
                            prepared["thinking"].get("display"),
                            input["thinking"].get("display")
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn claude_unsigned_blank_thinking_cannot_erase_an_assistant_turn() {
        let input = json!({"model":"claude-opus-5-5","messages":[
            {"role":"user","content":"ping"},
            {"role":"assistant","output_config":{"effort":"low"},"content":[
                {"type":"thinking","thinking":" ","signature":""}
            ]},
            {"role":"user","content":"continue"}
        ]});
        for count_tokens in [false, true] {
            let mut body = Bytes::from(input.to_string());
            let original = body.clone();
            let mut url = "https://api.anthropic.com/v1/messages".to_string();
            let result = if count_tokens {
                apply_count_tokens_forward_contract(
                    &mut url,
                    &mut body,
                    &HeaderMap::new(),
                    "account-history",
                    false,
                )
            } else {
                apply_forward_contract(
                    &mut url,
                    &mut body,
                    &HeaderMap::new(),
                    "account-history",
                    false,
                    None,
                )
            };
            let error = result.err().expect("must reject an otherwise empty turn");
            assert_eq!(error.status, http::StatusCode::BAD_REQUEST);
            assert!(error.message.contains("messages.1.content"));
            assert_eq!(body, original);
        }
    }

    #[test]
    fn caqs_signatures_survive_initial_claude_oauth_preparation_byte_for_byte() {
        const CAQS_V4: &str = "CAQSwyAKEAgRGAI4AUIIdGhpbmtpbmcSDFt2zxT+tnYKOGXVWBoM";
        let signatures = [
            CAQS_V4,
            "CAQS/with+padding==and\"quotes\"and\\backslashes",
            "CAQS-unicode-中文-😀-\u{200b}",
        ];
        let thinking = signatures
            .iter()
            .map(|signature| {
                json!({
                    "type": "thinking",
                    "thinking": "reasoning step",
                    "signature": signature
                })
            })
            .collect::<Vec<_>>();
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from(
            serde_json::to_vec(&json!({
                "model": "claude-fable-5-1",
                "max_tokens": 4096,
                "thinking": {"type": "adaptive"},
                "messages": [
                    {"role": "user", "content": "run"},
                    {"role": "assistant", "content": thinking},
                    {"role": "user", "content": "continue"}
                ]
            }))
            .unwrap(),
        );

        apply_forward_contract(
            &mut url,
            &mut body,
            &HeaderMap::new(),
            "account-1",
            false,
            None,
        )
        .unwrap();
        let prepared: Value = serde_json::from_slice(&body).unwrap();
        let actual = prepared["messages"][1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| block["signature"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(actual, signatures);
    }

    #[test]
    fn haiku_non_cc_client_still_gets_full_mimicry() {
        let result = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-haiku-4-5-20251001",
            "system": "Be concise.",
            "messages": [{"role": "user", "content": "hello"}]
        }));

        let system = result["system"].as_array().unwrap();
        assert!(system[0]["text"]
            .as_str()
            .unwrap_or_default()
            .starts_with(BILLING_PREFIX));
        assert_eq!(system[1]["text"], json!(CLAUDE_CODE_IDENTITY_TEXT));
        assert_eq!(result["messages"][0]["content"], json!("Be concise."));
        assert_eq!(result["tools"], json!([]));
        assert_eq!(result["temperature"], json!(1));
    }

    #[test]
    fn thinking_sampling_is_normalized_without_affecting_non_thinking_requests() {
        let thinking = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-sonnet-4-6",
            "thinking": {"type": "adaptive"},
            "temperature": 0.2,
            "top_p": 0.9,
            "top_k": 40,
            "messages": []
        }));
        assert_eq!(thinking["temperature"], json!(1));
        assert!(thinking.get("top_p").is_none());
        assert!(thinking.get("top_k").is_none());

        let non_thinking = ensure_claude_oauth_billing_header_system(json!({
            "model": "claude-haiku-4-5",
            "temperature": 0.2,
            "top_p": 0.9,
            "messages": []
        }));
        assert_eq!(non_thinking["temperature"], json!(0.2));
        assert_eq!(non_thinking["top_p"], json!(0.9));
    }

    #[test]
    fn existing_billing_header_is_re_signed_without_adding_blocks() {
        let original_text =
            "x-anthropic-billing-header: cc_version=2.1; cch=abcde;\n\nYou are Claude Code.";
        let body = json!({
            "model": "x",
            "max_tokens": 1,
            "system": [{"type": "text", "text": original_text}],
            "messages": []
        });
        let result = ensure_claude_oauth_billing_header_system(body);
        let system = result["system"].as_array().expect("system must be array");
        assert_eq!(system.len(), 1);
        let text = system[0]["text"].as_str().unwrap_or("");
        assert!(text.starts_with(
            "x-anthropic-billing-header: cc_version=2.1.321.cf7; cc_entrypoint=cli; cch="
        ));
        assert!(!text.contains("cch=abcde;"));
        assert!(system[0].get("cache_control").is_none());
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_includes_oauth_marker() {
        let headers = HeaderMap::new();
        let beta = build_anthropic_beta_value(
            &headers,
            None,
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert_eq!(
            beta,
            "claude-code-20250219,oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,context-management-2025-06-27,prompt-caching-scope-2026-01-05,thinking-token-count-2026-05-13,effort-2025-11-24,extended-cache-ttl-2025-04-11"
        );
    }

    #[test]
    fn opus_5_5_betas_follow_the_2_1_321_wire_order_and_shape_gates() {
        let body = json!({
            "model": "claude-opus-5-5",
            "thinking": {"type": "adaptive", "display": "updates", "block_binding": "required"},
            "output_config": {"effort": "medium", "timing": {"enabled": true}},
            "messages": [{
                "role": "system",
                "clear_at": "next_turn",
                "content": [{"type": "tool_addition", "tool": {"definition": {"name": "late"}}}]
            }],
            "safeguards": {},
            "cache_control": {"evict_on_complete": true}
        });
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&body),
            &[
                THINKING_RESUMPTION_BETA.to_string(),
                MID_CONVERSATION_SYSTEM_BETA.to_string(),
            ],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        let betas = beta.split(',').collect::<Vec<_>>();
        let expected = [
            MID_CONVERSATION_SYSTEM_BETA,
            PER_TURN_CONTROL_BETA,
            PER_TURN_TIMING_BETA,
            MID_CONVERSATION_TOOL_CHANGES_BETA,
            INLINE_TOOLS_BETA,
            MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA,
            EFFORT_BETA,
            DANGEROUS_TOOL_USE_BETA,
            THINKING_BINDING_CONTROLS_BETA,
            THINKING_DISPLAY_UPDATES_BETA,
            THINKING_RESUMPTION_BETA,
            EXTENDED_CACHE_TTL_BETA,
            PROMPT_CACHING_EVICT_BETA,
        ];
        let positions = expected
            .iter()
            .map(|expected| {
                betas
                    .iter()
                    .position(|beta| beta == expected)
                    .unwrap_or_else(|| panic!("missing {expected} in {beta}"))
            })
            .collect::<Vec<_>>();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(!beta.contains(REDACT_THINKING_BETA));
        assert!(!beta.contains(FALLBACK_CREDIT_BETA));
    }

    #[test]
    fn timing_and_model_gated_betas_fail_closed_for_unknown_models() {
        let unknown = json!({
            "model": "claude-opus-next",
            "output_config": {"timing": {"enabled": true}}
        });
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&unknown),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        for gated in [
            MID_CONVERSATION_SYSTEM_BETA,
            MID_CONVERSATION_TOOL_CHANGES_BETA,
            PER_TURN_CONTROL_BETA,
            PER_TURN_TIMING_BETA,
        ] {
            assert!(!beta.contains(gated), "unexpected {gated}: {beta}");
        }

        let known_without_shape = json!({"model": "claude-opus-5-5"});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&known_without_shape),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(beta.contains(PER_TURN_CONTROL_BETA));
        assert!(!beta.contains(PER_TURN_TIMING_BETA));
    }

    #[test]
    fn fallback_credit_is_not_synthesized_for_ordinary_oauth_messages() {
        let ordinary = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&json!({"model": "claude-opus-5-5", "messages": []})),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(!ordinary.contains(FALLBACK_CREDIT_BETA));

        let with_token = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&json!({"fallback_credit_token": "opaque"})),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(with_token.contains(FALLBACK_CREDIT_BETA));
    }

    #[test]
    fn beta_profile_runtime_control_fails_to_current_and_rolls_back_to_minimal() {
        for value in [None, Some("current"), Some("unexpected")] {
            assert!(beta_profile_value_is_current(value), "{value:?}");
        }
        for value in ["minimal", "legacy", "disabled", "off", " MINIMAL "] {
            assert!(!beta_profile_value_is_current(Some(value)), "{value}");
        }
    }

    #[test]
    fn beta_policy_matches_the_wire_profile_asset() {
        fn strings(value: &Value) -> Vec<&str> {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item.as_str().unwrap())
                .collect()
        }

        let profile: Value = serde_json::from_str(WIRE_PROFILE_JSON).unwrap();
        let messages = &profile["betaMatrices"]["messages"];
        let count_tokens = &profile["betaMatrices"]["countTokens"];
        let maximal_messages_body = json!({
            "model": "claude-opus-5-5",
            "stream": true,
            "thinking": {"type": "adaptive", "display": "updates", "block_binding": "required"},
            "tools": [
                {"name": "deferred", "defer_loading": true},
                {"type": "advisor_20260301"}
            ],
            "messages": [{
                "role": "system",
                "clear_at": "next_turn",
                "output_config": {"timing": {"enabled": true}},
                "content": [{
                    "type": "tool_addition",
                    "tool": {"definition": {"name": "later"}}
                }]
            }],
            "fallbacks": "default",
            "context_management": {"edits": []},
            "output_config": {"effort": "high", "format": {"type": "json_schema"}},
            "safeguards": {},
            "cache_control": {"evict_on_complete": true},
            "speed": "fast",
            "diagnostics": {},
            "thread": {"type":"create"},
            "system": [{"cache_control": {"type": "ephemeral", "ttl": "1h"}}]
        });

        let message_betas = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&maximal_messages_body),
            &[
                SERVER_SIDE_FALLBACK_DEFAULT_BETA.to_string(),
                THINKING_RESUMPTION_BETA.to_string(),
                MID_CONVERSATION_SYSTEM_BETA.to_string(),
                AFK_MODE_BETA.to_string(),
            ],
            true,
            true,
            ClaudeBetaOperation::Messages,
        );
        let message_betas = message_betas.split(',').collect::<Vec<_>>();
        for beta in strings(&messages["always"])
            .into_iter()
            .filter(|beta| *beta != REDACT_THINKING_BETA)
            .chain(strings(&messages["shapeGated"]))
        {
            assert!(message_betas.contains(&beta), "missing message beta {beta}");
        }
        assert!(!message_betas.contains(&REDACT_THINKING_BETA));
        assert_eq!(
            strings(&messages["auditedClientCompatibility"]),
            MESSAGES_CLIENT_BETAS
        );
        assert_eq!(
            messages["shapeRules"]["thinkingDisplayUpdates"]["equals"],
            "updates"
        );
        assert_eq!(
            messages["shapeRules"]["thinkingDisplayUpdates"]["excludes"],
            REDACT_THINKING_BETA
        );
        assert_eq!(
            strings(&messages["shapeRules"]["advancedToolUse"]["toolTypes"]),
            [
                "tool_search_tool_regex_20251119",
                "tool_search_tool_bm25_20251119"
            ]
        );
        assert_eq!(
            strings(&messages["shapeRules"]["advancedToolUse"]["booleanPaths"]),
            ["defer_loading", "custom.defer_loading"]
        );
        assert_eq!(
            messages["shapeRules"]["advancedToolUse"]["ordinaryToolsEnable"],
            false
        );
        assert_eq!(
            messages["explicitShapePaired"]["fallbackArray"],
            SERVER_SIDE_FALLBACK_ARRAY_BETA
        );
        assert_eq!(
            messages["explicitShapePaired"]["fallbackDefault"],
            SERVER_SIDE_FALLBACK_DEFAULT_BETA
        );
        assert!(message_betas.contains(&SERVER_SIDE_FALLBACK_DEFAULT_BETA));
        let array_fallback = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&json!({"fallbacks": ["claude-opus-5"]})),
            &[SERVER_SIDE_FALLBACK_ARRAY_BETA.to_string()],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(array_fallback
            .split(',')
            .any(|beta| beta == SERVER_SIDE_FALLBACK_ARRAY_BETA));
        let count_token_betas = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&json!({"tools": [{"type": "advisor_20260301"}]})),
            &[],
            true,
            true,
            ClaudeBetaOperation::CountTokens,
        );
        let count_token_betas = count_token_betas.split(',').collect::<Vec<_>>();
        for beta in strings(&count_tokens["always"])
            .into_iter()
            .chain(strings(&count_tokens["shapeGated"]))
        {
            assert!(
                count_token_betas.contains(&beta),
                "missing count_tokens beta {beta}"
            );
        }
        assert_eq!(
            strings(&count_tokens["auditedClientCompatibility"]),
            COUNT_TOKENS_CLIENT_BETAS
        );
        assert_eq!(count_tokens["generationOnlyBetasAllowed"], false);

        let catalog = &profile["modelCatalog"];
        assert_eq!(
            catalog["capabilityPolicy"]["unknownModel"],
            "shape_only_no_model_beta"
        );
        let mut catalog_models = strings(&catalog["models"]);
        catalog_models.sort_unstable();
        let mut capability_models = catalog["capabilitiesByModel"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        capability_models.sort_unstable();
        assert_eq!(catalog_models, capability_models);
        for (model, capabilities) in catalog["capabilitiesByModel"].as_object().unwrap() {
            let body = json!({"model": model});
            let runtime = claude_model_capability(model).unwrap();
            assert_eq!(
                body_model_supports_mid_conversation_system(&body),
                capabilities["midConversationSystem"].as_bool().unwrap(),
                "model capability fixture drift for {model}"
            );
            assert_eq!(
                runtime.context_window,
                capabilities["contextWindow"].as_u64().unwrap()
            );
            assert_eq!(
                runtime.max_output_tokens,
                capabilities["maxOutputTokens"].as_u64().unwrap()
            );
            assert_eq!(
                runtime.input_modalities,
                capabilities["inputModalities"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_str().unwrap())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                runtime.effort_levels,
                capabilities["effortLevels"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_str().unwrap())
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                runtime.dynamic_thinking,
                capabilities["dynamicThinking"].as_bool().unwrap()
            );
            assert_eq!(
                runtime.rejects_disabled_thinking,
                capabilities["rejectsDisabledThinking"].as_bool().unwrap()
            );
            assert_eq!(
                runtime.per_turn_effort,
                capabilities["perTurnEffort"].as_bool().unwrap()
            );
            assert_eq!(
                runtime.per_turn_timing,
                capabilities["perTurnTiming"].as_bool().unwrap()
            );
            assert_eq!(
                runtime.mid_conversation_tool_changes,
                capabilities["midConversationToolChanges"]
                    .as_bool()
                    .unwrap()
            );
            assert_eq!(
                runtime.web_search,
                capabilities["webSearch"].as_bool().unwrap()
            );
        }
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_allows_only_known_safe_client_markers() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(
                "custom-beta,prompt-caching-2024-07-31,prompt-caching-scope-2026-01-05,token-efficient-tools-2025-02-19,claude-code-20250219",
            ),
        );
        let body = json!({"thinking": {"type": "enabled"}});
        let beta = build_anthropic_beta_value(
            &headers,
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert_eq!(
            beta,
            "claude-code-20250219,oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,context-management-2025-06-27,prompt-caching-scope-2026-01-05,thinking-token-count-2026-05-13,effort-2025-11-24,extended-cache-ttl-2025-04-11,prompt-caching-2024-07-31,token-efficient-tools-2025-02-19"
        );
        assert!(!beta.contains("custom-beta"));
        assert_eq!(beta.matches(PROMPT_CACHING_SCOPE_BETA).count(), 1);
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_merges_repeated_header_fields() {
        let mut headers = HeaderMap::new();
        headers.append(
            "anthropic-beta",
            axum::http::HeaderValue::from_static("prompt-caching-2024-07-31"),
        );
        headers.append(
            "anthropic-beta",
            axum::http::HeaderValue::from_static("unknown-beta,token-efficient-tools-2025-02-19"),
        );

        let beta = build_anthropic_beta_value(
            &headers,
            None,
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(beta.contains("prompt-caching-2024-07-31"));
        assert!(beta.contains("token-efficient-tools-2025-02-19"));
        assert!(!beta.contains("unknown-beta"));
    }

    #[test]
    fn fallback_fields_require_the_exact_explicit_beta_for_their_shape() {
        fn apply(fallbacks: Value, beta: Option<&'static str>) -> (Value, String) {
            let mut headers = HeaderMap::new();
            if let Some(beta) = beta {
                headers.insert("anthropic-beta", axum::http::HeaderValue::from_static(beta));
            }
            let mut url = "https://api.anthropic.com/v1/messages".to_string();
            let mut body = Bytes::from(
                serde_json::to_vec(&json!({
                    "model": "claude-sonnet-5",
                    "fallbacks": fallbacks,
                    "messages": [{"role": "user", "content": "hi"}]
                }))
                .unwrap(),
            );
            let contract =
                apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None)
                    .unwrap();
            let body = serde_json::from_slice(&body).unwrap();
            let beta = contract
                .headers
                .iter()
                .find(|(name, _)| *name == "anthropic-beta")
                .unwrap()
                .1
                .clone();
            (body, beta)
        }

        let (body, beta) = apply(
            json!(["claude-opus-5"]),
            Some(SERVER_SIDE_FALLBACK_ARRAY_BETA),
        );
        assert_eq!(body["fallbacks"], json!(["claude-opus-5"]));
        assert!(beta
            .split(',')
            .any(|value| value == SERVER_SIDE_FALLBACK_ARRAY_BETA));
        assert!(!beta.contains(SERVER_SIDE_FALLBACK_DEFAULT_BETA));

        let (body, beta) = apply(json!("default"), Some(SERVER_SIDE_FALLBACK_DEFAULT_BETA));
        assert_eq!(body["fallbacks"], json!("default"));
        assert!(beta
            .split(',')
            .any(|value| value == SERVER_SIDE_FALLBACK_DEFAULT_BETA));
        assert!(!beta.contains(SERVER_SIDE_FALLBACK_ARRAY_BETA));

        for (fallbacks, beta) in [
            (
                json!(["claude-opus-5"]),
                Some(SERVER_SIDE_FALLBACK_DEFAULT_BETA),
            ),
            (json!("default"), Some(SERVER_SIDE_FALLBACK_ARRAY_BETA)),
            (json!(["claude-opus-5"]), None),
            (json!([]), Some(SERVER_SIDE_FALLBACK_ARRAY_BETA)),
        ] {
            let (body, outbound_beta) = apply(fallbacks, beta);
            assert!(body.get("fallbacks").is_none());
            assert!(!outbound_beta.contains(SERVER_SIDE_FALLBACK_ARRAY_BETA));
            assert!(!outbound_beta.contains(SERVER_SIDE_FALLBACK_DEFAULT_BETA));
        }
    }

    #[test]
    fn fallback_beta_can_be_explicit_in_repeated_headers_or_internal_fields() {
        let mut headers = HeaderMap::new();
        headers.append(
            "anthropic-beta",
            axum::http::HeaderValue::from_static("prompt-caching-2024-07-31"),
        );
        headers.append(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(SERVER_SIDE_FALLBACK_ARRAY_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from(
            serde_json::to_vec(&json!({
                "model": "claude-sonnet-5",
                "fallbacks": ["claude-opus-5"],
                "betas": [SERVER_SIDE_FALLBACK_ARRAY_BETA],
                "messages": []
            }))
            .unwrap(),
        );
        let contract =
            apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None)
                .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let beta = contract
            .headers
            .iter()
            .find(|(name, _)| *name == "anthropic-beta")
            .unwrap()
            .1
            .as_str();

        assert!(body.get("betas").is_none());
        assert!(body.get("fallbacks").is_some());
        assert_eq!(beta.matches(SERVER_SIDE_FALLBACK_ARRAY_BETA).count(), 1);
    }

    #[test]
    fn advisor_tool_beta_is_exact_shape_gated_and_ordered() {
        let body = json!({
            "model": "claude-sonnet-5",
            "tools": [{"type": "advisor_20260301", "defer_loading": true}]
        });
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        let betas = beta.split(',').collect::<Vec<_>>();
        assert!(!betas.contains(&MID_CONVERSATION_SYSTEM_BETA));
        let scope = betas
            .iter()
            .position(|beta| *beta == PROMPT_CACHING_SCOPE_BETA)
            .unwrap();
        let advisor = betas
            .iter()
            .position(|beta| *beta == ADVISOR_TOOL_BETA)
            .unwrap();
        let advanced = betas
            .iter()
            .position(|beta| *beta == ADVANCED_TOOL_USE_BETA)
            .unwrap();
        let thinking_count = betas
            .iter()
            .position(|beta| *beta == THINKING_TOKEN_COUNT_BETA)
            .unwrap();
        assert!(scope < advisor && advisor < thinking_count && thinking_count < advanced);

        let ordinary = json!({"tools": [{"type": "advisor"}]});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&ordinary),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(!beta.contains(ADVISOR_TOOL_BETA));
    }

    #[test]
    fn advanced_tool_beta_requires_an_audited_deferred_or_search_shape() {
        for ordinary in [
            json!({"tools": [{"name": "Read", "input_schema": {"type": "object"}}]}),
            json!({"tools": [{"name": "computer", "type": "computer_use_20250124"}]}),
            json!({"tools": [{"name": "bad", "defer_loading": "true"}]}),
        ] {
            let beta = build_anthropic_beta_value(
                &HeaderMap::new(),
                Some(&ordinary),
                &[],
                false,
                true,
                ClaudeBetaOperation::Messages,
            );
            assert!(!beta.contains(ADVANCED_TOOL_USE_BETA));
        }

        for advanced in [
            json!({"tools": [{"name": "deferred", "defer_loading": true}]}),
            json!({"tools": [{"name": "deferred", "custom": {"defer_loading": true}}]}),
            json!({"tools": [{"type": "tool_search_tool_regex_20251119"}]}),
            json!({"tools": [{"type": "tool_search_tool_bm25_20251119"}]}),
        ] {
            let beta = build_anthropic_beta_value(
                &HeaderMap::new(),
                Some(&advanced),
                &[],
                false,
                true,
                ClaudeBetaOperation::Messages,
            );
            assert!(beta.contains(ADVANCED_TOOL_USE_BETA));
        }
    }

    #[test]
    fn thinking_display_updates_beta_is_exact_and_excludes_redaction() {
        let updates = json!({"thinking": {"type": "adaptive", "display": "updates"}});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&updates),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(beta.contains(THINKING_DISPLAY_UPDATES_BETA));
        assert!(!beta.contains(REDACT_THINKING_BETA));

        let other = json!({"thinking": {"type": "adaptive", "display": "summary"}});
        let beta = build_anthropic_beta_value(
            &HeaderMap::new(),
            Some(&other),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        assert!(!beta.contains(THINKING_DISPLAY_UPDATES_BETA));
    }

    #[test]
    fn count_tokens_supports_advisor_but_strips_generation_fallback_fields() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(SERVER_SIDE_FALLBACK_DEFAULT_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages/count_tokens".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","tools":[{"type":"advisor_20260301"}],"fallbacks":"default","fallback_credit_token":"secret","messages":[]}"#,
        );
        let contract = apply_count_tokens_forward_contract(
            &mut url,
            &mut body,
            &headers,
            "account-123",
            false,
        )
        .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let beta = contract
            .headers
            .iter()
            .find(|(name, _)| *name == "anthropic-beta")
            .unwrap()
            .1
            .as_str();

        assert!(body.get("fallbacks").is_none());
        assert!(body.get("fallback_credit_token").is_none());
        assert!(beta.contains(ADVISOR_TOOL_BETA));
        assert!(!beta.contains(SERVER_SIDE_FALLBACK_DEFAULT_BETA));
    }

    #[test]
    fn native_beta_passthrough_drops_values_outside_the_audited_profile() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(
                "claude-code-20250219,unknown-beta,structured-outputs-2025-12-15",
            ),
        );
        let beta = build_anthropic_beta_value_for_class(
            &headers,
            None,
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
            ClaudeClientClass::NativeCli,
        );
        assert_eq!(
            beta,
            "claude-code-20250219,oauth-2025-04-20,structured-outputs-2025-12-15,extended-cache-ttl-2025-04-11"
        );
    }

    #[test]
    fn native_passthrough_enforces_new_advanced_and_display_shapes() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(
                "advanced-tool-use-2025-11-20,thinking-display-updates-2026-08-18,redact-thinking-2026-02-12",
            ),
        );
        let ordinary = json!({
            "thinking": {"type": "adaptive"},
            "tools": [{"name": "Read", "input_schema": {"type": "object"}}]
        });
        let beta = build_anthropic_beta_value_for_class(
            &headers,
            Some(&ordinary),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
            ClaudeClientClass::NativeCli,
        );
        assert!(!beta.contains(ADVANCED_TOOL_USE_BETA));
        assert!(!beta.contains(THINKING_DISPLAY_UPDATES_BETA));
        assert!(beta.contains(REDACT_THINKING_BETA));

        let matching = json!({
            "thinking": {"type": "adaptive", "display": "updates"},
            "tools": [{"name": "Read", "defer_loading": true}]
        });
        let beta = build_anthropic_beta_value_for_class(
            &headers,
            Some(&matching),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
            ClaudeClientClass::NativeCli,
        );
        assert!(beta.contains(ADVANCED_TOOL_USE_BETA));
        assert!(beta.contains(THINKING_DISPLAY_UPDATES_BETA));
        assert!(!beta.contains(REDACT_THINKING_BETA));
    }

    #[test]
    fn native_passthrough_accepts_the_audited_2_1_280_beta_set() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(
                "per-turn-control-2026-07-01,timing-2026-09-09,mid-conversation-tool-changes-2026-07-01,inline-tools-2026-09-15,mid-conversation-system-clear-at-2026-08-21,dangerous-tool-use-2026-09-03,thinking-binding-controls-2026-08-01,thinking-resumption-2026-07-17,prompt-caching-evict-2026-05-12",
            ),
        );
        let body = json!({"model": "claude-opus-5-5"});
        let beta = build_anthropic_beta_value_for_class(
            &headers,
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
            ClaudeClientClass::NativeCli,
        );
        for expected in [
            PER_TURN_CONTROL_BETA,
            PER_TURN_TIMING_BETA,
            MID_CONVERSATION_TOOL_CHANGES_BETA,
            INLINE_TOOLS_BETA,
            MID_CONVERSATION_SYSTEM_CLEAR_AT_BETA,
            DANGEROUS_TOOL_USE_BETA,
            THINKING_BINDING_CONTROLS_BETA,
            THINKING_RESUMPTION_BETA,
            PROMPT_CACHING_EVICT_BETA,
        ] {
            assert!(beta.contains(expected), "missing {expected}: {beta}");
        }
    }

    #[test]
    fn native_passthrough_also_enforces_fallback_body_beta_consistency() {
        let mut headers = HeaderMap::new();
        headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
        headers.insert(
            "user-agent",
            axum::http::HeaderValue::from_static("claude-cli/2.1.258 (external, cli)"),
        );
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(SERVER_SIDE_FALLBACK_ARRAY_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","fallbacks":"default","metadata":{"user_id":"user_a_account__session_abc"},"messages":[]}"#,
        );
        let contract =
            apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None)
                .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let beta = contract
            .headers
            .iter()
            .find(|(name, _)| *name == "anthropic-beta")
            .unwrap()
            .1
            .as_str();

        assert!(body.get("fallbacks").is_none());
        assert!(!beta.contains(SERVER_SIDE_FALLBACK_ARRAY_BETA));
        assert!(!beta.contains(SERVER_SIDE_FALLBACK_DEFAULT_BETA));
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_rejects_shape_betas_without_matching_body() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(
                "interleaved-thinking-2025-05-14,fine-grained-tool-streaming-2025-05-14,computer-use-2024-10-22,context-management-2025-06-27,context-1m-2025-08-07,effort-2025-11-24,extended-cache-ttl-2025-04-11,token-counting-2024-11-01",
            ),
        );
        let body = json!({
            "model": "claude-sonnet-4",
            "messages": [],
            "stream": false
        });

        let beta = build_anthropic_beta_value(
            &headers,
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(beta.starts_with("claude-code-20250219,oauth-2025-04-20,"));
        assert!(!beta.contains("fine-grained-tool-streaming"));
        assert!(!beta.contains("computer-use"));
        assert!(!beta.contains(CONTEXT_1M_BETA));
        assert!(!beta.contains(TOKEN_COUNTING_BETA));
    }

    #[test]
    fn anthropic_beta_non_oauth_path_preserves_client_markers() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static("custom-beta"),
        );

        let beta = build_anthropic_beta_value(
            &headers,
            None,
            &[],
            false,
            false,
            ClaudeBetaOperation::Messages,
        );

        assert_eq!(beta, "claude-code-20250219,custom-beta");
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_tracks_context_management() {
        let headers = HeaderMap::new();
        let body = json!({"context_management": {"edits": []}});
        let beta = build_anthropic_beta_value(
            &headers,
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(beta
            .split(',')
            .any(|value| value == CONTEXT_MANAGEMENT_BETA));
    }

    #[test]
    fn internal_beta_fields_are_removed_and_shape_betas_are_resolved() {
        let headers = HeaderMap::new();
        let mut body = json!({
            "model": "claude-opus-4-6",
            "anthropic_beta": [CONTEXT_1M_BETA, "custom-beta"],
            "betas": [EFFORT_BETA],
            "thinking": {"type": "adaptive"},
            "output_config": {"effort": "high"},
            "system": [{
                "type": "text",
                "text": "cached",
                "cache_control": {"type": "ephemeral", "ttl": "1h"}
            }]
        });
        let internal = take_internal_anthropic_betas(&mut body);
        let beta = build_anthropic_beta_value(
            &headers,
            Some(&body),
            &internal,
            true,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(body.get("anthropic_beta").is_none());
        assert!(body.get("betas").is_none());
        assert!(beta.contains(CONTEXT_1M_BETA));
        assert!(beta.contains(EFFORT_BETA));
        assert!(beta.contains(EXTENDED_CACHE_TTL_BETA));
        assert!(!beta.contains("custom-beta"));
    }

    #[test]
    fn context_1m_beta_requires_explicit_model_capability() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(CONTEXT_1M_BETA),
        );

        let blocked = build_anthropic_beta_value(
            &headers,
            None,
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );
        let allowed = build_anthropic_beta_value(
            &headers,
            None,
            &[],
            true,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(!blocked.contains(CONTEXT_1M_BETA));
        assert!(allowed.contains(CONTEXT_1M_BETA));
    }

    #[test]
    fn claude_code_like_system_keeps_system_and_adds_billing() {
        let body = json!({
            "model": "x",
            "max_tokens": 1,
            "system": CLAUDE_CODE_IDENTITY_TEXT,
            "messages": [{"role": "user", "content": "hi"}]
        });
        let result = ensure_claude_oauth_billing_header_system(body);
        let system = result["system"].as_array().expect("system must be array");

        assert_eq!(system.len(), 2);
        assert!(system[0]["text"]
            .as_str()
            .unwrap_or("")
            .starts_with(BILLING_PREFIX));
        assert_eq!(
            system[1]["text"].as_str().unwrap_or(""),
            CLAUDE_CODE_IDENTITY_TEXT
        );
        assert_eq!(result["messages"][0]["content"], json!("hi"));
    }

    #[test]
    fn claude_code_like_system_dedupes_existing_billing_block() {
        let existing_billing =
            "x-anthropic-billing-header: cc_version=2.1.100.47e; cc_entrypoint=cli; cch=00000;";
        let body = json!({
            "model": "x",
            "max_tokens": 1,
            "system": [
                {"type": "text", "text": CLAUDE_CODE_IDENTITY_TEXT},
                {"type": "text", "text": existing_billing},
                {"type": "text", "text": "Use concise answers."}
            ],
            "messages": [{"role": "user", "content": "hi"}]
        });
        let result = ensure_claude_oauth_billing_header_system(body);
        let system = result["system"].as_array().expect("system must be array");
        let billing_count = system
            .iter()
            .filter(|block| is_billing_block(block))
            .count();

        assert_eq!(billing_count, 1);
        assert_eq!(
            system.last().unwrap()["text"],
            json!("Use concise answers.")
        );
    }

    #[test]
    fn apply_forward_contract_injects_cli_headers_session_and_user_id() {
        let headers = HeaderMap::new();
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-4-6","max_tokens":16,"messages":[{"role":"user","content":"hi"}]}"#,
        );

        let contract =
            apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None)
                .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        let session_id = contract.session_id.as_deref().unwrap();

        assert!(url.ends_with("?beta=true"));
        assert!(contract
            .headers
            .iter()
            .any(|(name, value)| *name == "user-agent" && value.starts_with("claude-cli/")));
        assert!(contract
            .headers
            .iter()
            .any(|(name, value)| *name == "x-claude-code-session-id" && value == session_id));
        assert!(!contract.headers.iter().any(|(name, _)| matches!(
            *name,
            "anthropic-dangerous-direct-browser-access" | "sec-fetch-mode"
        )));
        assert!(value
            .pointer("/metadata/user_id")
            .and_then(Value::as_str)
            .and_then(parse_session_from_user_id)
            .is_some_and(|metadata_session| metadata_session == session_id));
        assert!(value["system"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .starts_with(BILLING_PREFIX));
        assert!(value["system"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("cc_version=2.1.321.cf7;"));
        assert!(value["system"][0].get("cache_control").is_none());
        assert_eq!(value["tools"], json!([]));
    }

    #[test]
    fn confirmed_native_and_helper_requests_take_the_minimal_body_path() {
        fn headers(beta: &'static str) -> HeaderMap {
            let mut headers = HeaderMap::new();
            headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
            headers.insert(
                "user-agent",
                axum::http::HeaderValue::from_static(
                    "claude-cli/2.1.258 (external, cli, linux-x64)",
                ),
            );
            headers.insert(
                "x-stainless-package-version",
                axum::http::HeaderValue::from_static("0.112.1"),
            );
            headers.insert("anthropic-beta", axum::http::HeaderValue::from_static(beta));
            headers
        }

        let mut native_url = "https://api.anthropic.com/v1/messages".to_string();
        let mut native_body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"user","content":"hi"}]}"#,
        );
        let native = apply_forward_contract(
            &mut native_url,
            &mut native_body,
            &headers(CLAUDE_CODE_BETA),
            "account-123",
            false,
            None,
        )
        .unwrap();
        let native_body: Value = serde_json::from_slice(&native_body).unwrap();
        assert!(native_body.get("system").is_none());
        assert!(native_body.get("tools").is_none());
        assert!(native_body.get("max_tokens").is_none());
        assert!(native_body.get("thinking").is_none());
        assert!(native
            .headers
            .iter()
            .any(|(name, value)| { *name == "x-stainless-package-version" && value == "0.112.1" }));

        let helper_beta = "oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,thinking-token-count-2026-05-13,context-management-2025-06-27,prompt-caching-scope-2026-01-05";
        let mut helper_url = "https://api.anthropic.com/v1/messages".to_string();
        let mut helper_body = Bytes::from_static(
            br#"{"model":"claude-haiku-4-5-20251001","max_tokens":1024,"metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"user","content":"classify"}]}"#,
        );
        apply_forward_contract(
            &mut helper_url,
            &mut helper_body,
            &headers(helper_beta),
            "account-123",
            false,
            None,
        )
        .unwrap();
        let helper_body: Value = serde_json::from_slice(&helper_body).unwrap();
        assert!(helper_body.get("system").is_none());
        assert!(helper_body.get("tools").is_none());
        assert_eq!(helper_body["max_tokens"], 1024);
    }

    #[test]
    fn helper_request_id_follows_the_actual_upstream_base() {
        const HELPER_BETA: &str = "oauth-2025-04-20,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,thinking-token-count-2026-05-13,context-management-2025-06-27,prompt-caching-scope-2026-01-05";
        const NATIVE_ID: &str = "66666666-7777-4888-8999-aaaaaaaaaaaa";

        for (upstream, incoming_id, expected) in [
            ("https://api.anthropic.com/v1/messages", None, "generated"),
            ("https://gateway.example/v1/messages", None, "absent"),
            (
                "https://gateway.example/v1/messages",
                Some(NATIVE_ID),
                "preserved",
            ),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
            headers.insert(
                "user-agent",
                axum::http::HeaderValue::from_static(
                    "claude-cli/2.1.258 (external, cli, linux-x64)",
                ),
            );
            headers.insert(
                "anthropic-beta",
                axum::http::HeaderValue::from_static(HELPER_BETA),
            );
            if let Some(incoming_id) = incoming_id {
                headers.insert(
                    "x-client-request-id",
                    axum::http::HeaderValue::from_static(incoming_id),
                );
            }
            let mut url = upstream.to_string();
            let mut body = Bytes::from_static(
                br#"{"model":"claude-haiku-4-5-20251001","max_tokens":1024,"metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"user","content":"classify"}]}"#,
            );
            let contract = apply_forward_contract(
                &mut url,
                &mut body,
                &headers,
                "account-helper",
                false,
                None,
            )
            .unwrap();
            let request_id = contract
                .headers
                .iter()
                .find_map(|(name, value)| (*name == "x-client-request-id").then_some(value));
            match expected {
                "generated" => {
                    let request_id = request_id.expect("first-party helper request id");
                    assert_eq!(request_id.len(), 36);
                    assert_eq!(request_id.as_bytes()[14], b'4');
                    assert!(matches!(
                        request_id.as_bytes()[19],
                        b'8' | b'9' | b'a' | b'b'
                    ));
                }
                "preserved" => assert_eq!(request_id.map(String::as_str), Some(NATIVE_ID)),
                "absent" => assert!(request_id.is_none()),
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn native_billing_without_cch_is_finalized_without_other_injection() {
        let mut headers = HeaderMap::new();
        headers.insert("x-app", axum::http::HeaderValue::from_static("cli"));
        headers.insert(
            "user-agent",
            axum::http::HeaderValue::from_static(
                "claude-cli/2.1.258 (external, sdk-cli, linux-x64)",
            ),
        );
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static(CLAUDE_CODE_BETA),
        );
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-5","system":[{"type":"text","text":"x-anthropic-billing-header: cc_version=2.1.258.1e2; cc_entrypoint=sdk-cli;"}],"metadata":{"user_id":"user_a_account__session_abc"},"messages":[{"role":"user","content":"hi"}]}"#,
        );
        apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None).unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let billing = body["system"][0]["text"].as_str().unwrap();
        assert!(billing.contains("cch="));
        assert!(!billing.contains("cch=00000;"));
        assert!(body.get("tools").is_none());
        assert!(body.get("max_tokens").is_none());
    }

    #[test]
    fn cli_headers_use_stream_sensitive_timeout() {
        let streaming = json!({"stream": true});
        let non_streaming = json!({"stream": false});

        assert!(claude_cli_headers(None, "account-1", Some(&streaming))
            .iter()
            .any(|(name, value)| *name == "x-stainless-timeout" && value == "600"));
        assert!(claude_cli_headers(None, "account-1", Some(&non_streaming))
            .iter()
            .any(|(name, value)| *name == "x-stainless-timeout" && value == "60"));
        assert!(claude_cli_headers(None, "account-1", None)
            .iter()
            .any(|(name, value)| *name == "x-stainless-timeout" && value == "60"));
    }

    #[test]
    fn apply_forward_contract_preserves_input_field_order() {
        let headers = HeaderMap::new();
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from_static(
            br#"{"model":"claude-sonnet-4-6","max_tokens":16,"messages":[{"role":"user","content":"hi"}],"stream":false}"#,
        );

        apply_forward_contract(&mut url, &mut body, &headers, "account-123", false, None).unwrap();
        let text = std::str::from_utf8(&body).unwrap();

        assert!(text.find("\"model\"").unwrap() < text.find("\"max_tokens\"").unwrap());
        assert!(text.find("\"max_tokens\"").unwrap() < text.find("\"messages\"").unwrap());
        assert!(text.find("\"messages\"").unwrap() < text.find("\"stream\"").unwrap());
    }

    #[test]
    fn claude_oauth_repairs_nonportable_history_tool_ids_as_one_pair() {
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from(
            json!({
                "model":"claude-sonnet-4-6","max_tokens":16,
                "messages":[
                    {"role":"assistant","content":[{"type":"tool_use","id":"call/one","name":"lookup","input":{}}]},
                    {"role":"user","content":[{"type":"tool_result","tool_use_id":"call/one","content":"ok"}]}
                ]
            })
            .to_string(),
        );
        apply_forward_contract(
            &mut url,
            &mut body,
            &HeaderMap::new(),
            "account-1",
            false,
            None,
        )
        .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        let call_id = value["messages"][0]["content"][0]["id"].as_str().unwrap();
        let result_id = value["messages"][1]["content"][0]["tool_use_id"]
            .as_str()
            .unwrap();
        assert_ne!(call_id, "call/one");
        assert!(call_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'));
        assert_eq!(call_id, result_id);
        assert_eq!(sign_claude_oauth_messages_body(value.clone()), value);
    }

    #[test]
    fn claude_tool_id_aliases_preserve_legal_ids_and_avoid_collisions() {
        let mut probe = json!({"messages":[{"content":[{"type":"tool_use","id":"call/one"}]}]});
        normalize_claude_oauth_tool_ids(&mut probe);
        let occupied = probe["messages"][0]["content"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let mut body = json!({"messages":[
            {"content":[
                {"type":"tool_use","id":occupied,"name":"lookup","input":{}},
                {"type":"tool_use","id":"call/one","name":"lookup","input":{}}
            ]},
            {"content":[
                {"type":"tool_result","tool_use_id":"call/one","content":"ok"},
                {"type":"text","id":"leave/ordinary/id","text":"hello"}
            ]}
        ]});
        normalize_claude_oauth_tool_ids(&mut body);
        assert_eq!(body["messages"][0]["content"][0]["id"], occupied);
        let repaired = body["messages"][0]["content"][1]["id"].as_str().unwrap();
        assert_ne!(repaired, occupied);
        assert!(repaired
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'));
        assert_eq!(body["messages"][1]["content"][0]["tool_use_id"], repaired);
        assert_eq!(body["messages"][1]["content"][1]["id"], "leave/ordinary/id");
        let once = body.clone();
        normalize_claude_oauth_tool_ids(&mut body);
        assert_eq!(body, once);
    }

    #[test]
    fn claude_oauth_tool_names_use_canonical_wire_case_and_restore_declared_case() {
        let mut request = json!({
            "tools": [
                {"name": "read", "input_schema": {"type": "object"}},
                {"name": "CustomLookup", "input_schema": {"type": "object"}}
            ],
            "tool_choice": {"type": "tool", "name": "READ"},
            "messages": [{
                "role": "assistant",
                "content": [{"type": "tool_use", "id": "toolu_1", "name": "rEaD", "input": {}}]
            }]
        });

        let aliases = normalize_claude_oauth_tool_names(&mut request, None).unwrap();
        assert_eq!(request.pointer("/tools/0/name"), Some(&json!("Read")));
        assert_eq!(
            request.pointer("/tools/1/name"),
            Some(&json!("CustomLookup"))
        );
        assert_eq!(request.pointer("/tool_choice/name"), Some(&json!("Read")));
        assert_eq!(
            request.pointer("/messages/0/content/0/name"),
            Some(&json!("Read"))
        );

        let response = Bytes::from_static(
            br#"{"content":[{"type":"tool_use","id":"toolu_1","name":"Read","input":{}},{"type":"tool_use","id":"toolu_2","name":"customlookup","input":{}}]}"#,
        );
        let restored = restore_claude_tool_names_in_response_bytes(response, &aliases);
        let restored: Value = serde_json::from_slice(&restored).unwrap();
        assert_eq!(restored.pointer("/content/0/name"), Some(&json!("read")));
        assert_eq!(
            restored.pointer("/content/1/name"),
            Some(&json!("CustomLookup"))
        );
    }

    #[test]
    fn claude_oauth_tool_names_reject_case_insensitive_declaration_collisions() {
        let mut request = json!({
            "tools": [
                {"name": "read", "input_schema": {"type": "object"}},
                {"name": "Read", "input_schema": {"type": "object"}}
            ]
        });

        let error = normalize_claude_oauth_tool_names(&mut request, None).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(error.message.contains("collide case-insensitively"));
    }

    #[test]
    fn invalid_custom_tool_alias_is_stable_scoped_and_round_trips() {
        let mut request = json!({
            "tools": [
                {"name": "CustomLookup", "input_schema": {"type": "object"}},
                {"name": "custom.lookup", "input_schema": {"type": "object"}},
                {"name": "mcp__weather:forecast", "type": "mcp_tool", "input_schema": {"type": "object"}},
                {"name": "web_search", "type": "web_search_20250305"},
                {"name": "server.tool", "type": "computer_20250124"}
            ],
            "tool_choice": {"type": "tool", "name": "custom.lookup"},
            "messages": [{"role": "assistant", "content": [
                {"type": "tool_use", "id": "toolu_1", "name": "custom.lookup", "input": {}},
                {"type": "tool_reference", "tool_name": "mcp__weather:forecast"}
            ]}]
        });
        let aliases =
            normalize_claude_oauth_tool_names(&mut request, Some("account-a\0session-a")).unwrap();
        assert_eq!(request["tools"][0]["name"], "CustomLookup");
        let custom_alias = request["tools"][1]["name"].as_str().unwrap().to_string();
        let mcp_alias = request["tools"][2]["name"].as_str().unwrap().to_string();
        assert!(custom_alias.starts_with("cc_tool_"));
        assert!(mcp_alias.starts_with("cc_tool_"));
        assert_ne!(custom_alias, mcp_alias);
        assert_eq!(request["tools"][3]["name"], "web_search");
        assert_eq!(request["tools"][4]["name"], "server.tool");
        assert_eq!(request["tool_choice"]["name"], custom_alias);
        assert_eq!(request["messages"][0]["content"][0]["name"], custom_alias);
        assert_eq!(request["messages"][0]["content"][1]["tool_name"], mcp_alias);

        let response = Bytes::from(
            serde_json::to_vec(&json!({
                "content": [{
                    "type": "tool_use",
                    "name": custom_alias,
                    "input": {
                        "function": {"name": custom_alias},
                        "functionCall": {"name": custom_alias, "args": {"name": custom_alias}},
                        "nested": {"type": "function_call", "name": custom_alias}
                    }
                }]
            }))
            .unwrap(),
        );
        let restored = restore_claude_tool_names_in_response_bytes(response, &aliases);
        let restored: Value = serde_json::from_slice(&restored).unwrap();
        assert_eq!(restored["content"][0]["name"], "custom.lookup");
        assert_eq!(
            restored.pointer("/content/0/input/function/name"),
            Some(&json!(custom_alias))
        );
        assert_eq!(
            restored.pointer("/content/0/input/functionCall/name"),
            Some(&json!(custom_alias))
        );
        assert_eq!(
            restored.pointer("/content/0/input/functionCall/args/name"),
            Some(&json!(custom_alias))
        );
        assert_eq!(
            restored.pointer("/content/0/input/nested/name"),
            Some(&json!(custom_alias))
        );
    }

    #[test]
    fn invalid_custom_tool_alias_rewrites_only_declared_tool_changes() {
        let mut request = json!({
            "tools":[{"name":"mcp__bad/name","input_schema":{"type":"object"}}],
            "messages":[{"role":"user","content":[
                {"type":"tool_addition","tool":{"type":"tool_reference","name":"mcp__bad/name"}},
                {"type":"tool_removal","tool":{"type":"tool_reference","name":"mcp__bad/name"}},
                {"type":"tool_addition","tool":{"type":"tool_definition","definition":{"type":"custom","name":"mcp__bad/name"}}},
                {"type":"tool_addition","tool":{"type":"tool_definition","definition":{"type":"web_search_20250305","name":"mcp__bad/name"}}},
                {"type":"text","text":"mcp__bad/name"}
            ]}]
        });
        normalize_claude_oauth_tool_names(&mut request, Some("account\0session")).unwrap();
        let alias = request["tools"][0]["name"].as_str().unwrap();
        assert!(alias.starts_with("cc_tool_"));
        for pointer in [
            "/messages/0/content/0/tool/name",
            "/messages/0/content/1/tool/name",
            "/messages/0/content/2/tool/definition/name",
        ] {
            assert_eq!(
                request.pointer(pointer).and_then(Value::as_str),
                Some(alias)
            );
        }
        assert_eq!(
            request
                .pointer("/messages/0/content/3/tool/definition/name")
                .and_then(Value::as_str),
            Some("mcp__bad/name")
        );
        assert_eq!(
            request
                .pointer("/messages/0/content/4/text")
                .and_then(Value::as_str),
            Some("mcp__bad/name")
        );
    }

    #[test]
    fn forward_contract_keeps_nested_tool_references_on_the_declared_alias() {
        let original = "mcp__weather:forecast";
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from(
            serde_json::to_vec(&json!({
                "model":"claude-sonnet-4-6",
                "max_tokens":64,
                "tools":[{"name":original,"input_schema":{"type":"object"}}],
                "messages":[
                    {"role":"user","content":[
                        {"type":"tool_result","tool_use_id":"toolu_1","content":[
                            {"type":"tool_reference","tool_name":original},
                            {"type":"text","text":"business","tool_name":original}
                        ]},
                        {"type":"tool_reference","tool_name":"undeclared"}
                    ]},
                    {"role":"assistant","content":[{"type":"tool_search_tool_result",
                        "content":{"tool_references":[
                            {"type":"tool_reference","tool_name":original},
                            {"type":"text","tool_name":original}
                        ]}
                    }]}
                ]
            }))
            .unwrap(),
        );
        apply_forward_contract(
            &mut url,
            &mut body,
            &HeaderMap::new(),
            "account",
            false,
            None,
        )
        .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        let alias = value["tools"][0]["name"].as_str().unwrap();
        assert!(alias.starts_with("cc_tool_"));
        assert_eq!(
            value["messages"][0]["content"][0]["content"][0]["tool_name"],
            alias
        );
        assert_eq!(
            value["messages"][1]["content"][0]["content"]["tool_references"][0]["tool_name"],
            alias
        );
        assert_eq!(
            value["messages"][0]["content"][0]["content"][1]["tool_name"],
            original
        );
        assert_eq!(
            value["messages"][1]["content"][0]["content"]["tool_references"][1]["tool_name"],
            original
        );
        assert_eq!(
            value["messages"][0]["content"][1]["tool_name"],
            "undeclared"
        );
    }

    #[test]
    fn response_restores_protocol_tool_references_but_not_tool_input() {
        let original = "mcp__weather:forecast";
        let alias = "cc_tool_alias";
        let aliases = BTreeMap::from([(alias.to_string(), original.to_string())]);
        let response = json!({"content":[
            {"type":"tool_reference","tool_name":alias},
            {"type":"tool_result","content":[{"type":"tool_reference","tool_name":alias}]},
            {"type":"tool_search_tool_result","content":{"tool_references":[
                {"type":"tool_reference","tool_name":alias}
            ]}},
            {"type":"tool_use","name":alias,"input":{"type":"tool_reference","tool_name":alias}}
        ]});
        let restored = restore_claude_tool_names_in_response_bytes(
            Bytes::from(serde_json::to_vec(&response).unwrap()),
            &aliases,
        );
        let value: Value = serde_json::from_slice(&restored).unwrap();
        for pointer in [
            "/content/0/tool_name",
            "/content/1/content/0/tool_name",
            "/content/2/content/tool_references/0/tool_name",
        ] {
            assert_eq!(value.pointer(pointer), Some(&json!(original)), "{pointer}");
        }
        assert_eq!(value["content"][3]["name"], original);
        assert_eq!(value["content"][3]["input"]["tool_name"], alias);
    }

    #[test]
    fn stream_restores_nested_tool_references_across_chunk_boundaries() {
        let original = "mcp__weather:forecast";
        let alias = "cc_tool_alias";
        let aliases = BTreeMap::from([(alias.to_string(), original.to_string())]);
        let event = format!(
            "event: content_block_start\ndata: {}\n\n",
            json!({"type":"content_block_start","index":0,"content_block":{
                "type":"tool_search_tool_result","content":{"tool_references":[
                    {"type":"tool_reference","tool_name":alias}
                ]}
            }})
        );
        let mut patcher = ClaudeToolNameStreamPatcher::new(aliases);
        let mut output = Vec::new();
        for chunk in event.as_bytes().chunks(7) {
            output.extend_from_slice(&patcher.push(Bytes::copy_from_slice(chunk)));
        }
        output.extend_from_slice(&patcher.finish());
        let data = std::str::from_utf8(&output).unwrap();
        let payload = data
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap();
        let value: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(
            value.pointer("/content_block/content/tool_references/0/tool_name"),
            Some(&json!(original))
        );
    }

    #[test]
    fn forward_contract_aliases_only_invalid_custom_names_by_default() {
        let mut url = "https://api.anthropic.com/v1/messages".to_string();
        let mut body = Bytes::from(
            serde_json::to_vec(&json!({
                "model": "claude-sonnet-4-6",
                "max_tokens": 16,
                "messages": [{"role": "user", "content": "hi"}],
                "tools": [
                    {"name": "valid_Custom-1", "input_schema": {"type": "object"}},
                    {"name": "mcp.server:lookup", "input_schema": {"type": "object"}},
                    {"name": "web_search", "type": "web_search_20250305"}
                ],
                "tool_choice": {"type": "tool", "name": "mcp.server:lookup"}
            }))
            .unwrap(),
        );

        let contract = apply_forward_contract(
            &mut url,
            &mut body,
            &HeaderMap::new(),
            "account-default-alias",
            false,
            None,
        )
        .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let alias = body["tools"][1]["name"].as_str().unwrap();
        assert_eq!(body["tools"][0]["name"], "valid_Custom-1");
        assert!(alias.starts_with("cc_tool_"));
        assert_eq!(body["tool_choice"]["name"], alias);
        assert_eq!(body["tools"][2]["name"], "web_search");
        assert_eq!(
            contract.tool_name_map.get(alias).map(String::as_str),
            Some("mcp.server:lookup")
        );
    }

    #[test]
    fn invalid_custom_tool_alias_can_be_disabled_for_incident_rollback() {
        let mut request = json!({
            "tools": [{"name": "mcp.server:lookup", "input_schema": {"type": "object"}}],
            "tool_choice": {"type": "tool", "name": "mcp.server:lookup"}
        });

        let aliases = normalize_claude_oauth_tool_names(&mut request, None).unwrap();
        assert_eq!(request["tools"][0]["name"], "mcp.server:lookup");
        assert_eq!(request["tool_choice"]["name"], "mcp.server:lookup");
        assert_eq!(
            aliases.get("mcp.server:lookup").map(String::as_str),
            Some("mcp.server:lookup")
        );
    }

    #[test]
    fn invalid_custom_tool_alias_rejects_reserved_wire_collision() {
        let seed = "account-a\0session-a";
        let invalid = "mcp.server:lookup";
        let colliding = custom_tool_alias(seed, &invalid.to_ascii_lowercase());
        let mut request = json!({
            "tools": [
                {"name": colliding, "input_schema": {"type": "object"}},
                {"name": invalid, "input_schema": {"type": "object"}}
            ]
        });

        let error = normalize_claude_oauth_tool_names(&mut request, Some(seed)).unwrap_err();
        assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
        assert!(error.message.contains("same wire alias"));
    }

    #[test]
    fn invalid_overlong_tool_names_get_distinct_bounded_aliases() {
        let shared_prefix = "a".repeat(64);
        let first = format!("{shared_prefix}.first");
        let second = format!("{shared_prefix}.second");
        let mut request = json!({
            "tools": [
                {"name": first, "input_schema": {"type": "object"}},
                {"name": second, "input_schema": {"type": "object"}}
            ]
        });

        normalize_claude_oauth_tool_names(&mut request, Some("account-a\0session-a")).unwrap();
        let first_alias = request["tools"][0]["name"].as_str().unwrap();
        let second_alias = request["tools"][1]["name"].as_str().unwrap();
        assert_ne!(first_alias, second_alias);
        assert!(first_alias.len() <= 64);
        assert!(second_alias.len() <= 64);
        assert!(claude_tool_name_is_legal(first_alias));
        assert!(claude_tool_name_is_legal(second_alias));
    }

    #[test]
    fn wire_profile_enables_invalid_tool_alias_with_explicit_rollback() {
        let profile: Value = serde_json::from_str(WIRE_PROFILE_JSON).unwrap();
        assert_eq!(
            profile.pointer("/runtimeControls/customToolAlias/default"),
            Some(&json!(true))
        );
        assert_eq!(
            profile.pointer("/runtimeControls/customToolAlias/rollback"),
            Some(&json!(false))
        );
    }

    #[test]
    fn hybrid_mcp_passthrough_names_recover_only_unique_declared_tools() {
        let aliases = BTreeMap::from([
            (
                "mcp__weather__forecast".to_string(),
                "mcp__weather__forecast".to_string(),
            ),
            (
                "mcp__calendar__lookup".to_string(),
                "mcp__calendar__lookup".to_string(),
            ),
        ]);
        assert_eq!(
            resolve_claude_tool_name("mcp__virtual__weather__forecast", &aliases).as_deref(),
            Some("mcp__weather__forecast")
        );
        assert_eq!(
            resolve_claude_tool_name("mcp__virtual__forecast", &aliases).as_deref(),
            Some("mcp__weather__forecast")
        );

        let ambiguous = BTreeMap::from([
            (
                "mcp__weather__lookup".to_string(),
                "mcp__weather__lookup".to_string(),
            ),
            (
                "mcp__calendar__lookup".to_string(),
                "mcp__calendar__lookup".to_string(),
            ),
        ]);
        assert!(resolve_claude_tool_name("mcp__virtual__lookup", &ambiguous).is_none());

        let client_precedence = BTreeMap::from([
            ("cc_tool_1234".to_string(), "Bash".to_string()),
            (
                "mcp__shell__bash".to_string(),
                "mcp__shell__Bash".to_string(),
            ),
        ]);
        assert_eq!(
            resolve_claude_tool_name("mcp__virtual__Bash", &client_precedence).as_deref(),
            Some("Bash")
        );
    }

    #[test]
    fn claude_tool_name_stream_patcher_restores_fragmented_sse_events() {
        let aliases = BTreeMap::from([(
            "cc_tool_deadbeef".to_string(),
            "mcp.server:read".to_string(),
        )]);
        let mut patcher = ClaudeToolNameStreamPatcher::new(aliases);

        assert!(patcher
            .push(Bytes::from_static(
                b"event: content_block_start\r\ndata: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"tool_use\",\"name\":\"cc_tool_dead"
            ))
            .is_empty());
        let output = patcher.push(Bytes::from_static(
            b"beef\",\"input\":{\"function\":{\"name\":\"cc_tool_deadbeef\"}}}}\r\n\r\ndata: {\"type\":\"message_stop\"}\r\n\r\n",
        ));
        let output = std::str::from_utf8(&output).unwrap();
        assert!(output.contains("\"name\":\"mcp.server:read\""));
        assert!(output.contains("\"function\":{\"name\":\"cc_tool_deadbeef\"}"));
        assert!(output.contains("event: content_block_start\r\n"));
        assert!(output.contains("data: {\"type\":\"message_stop\"}"));
        assert!(patcher.finish().is_empty());
    }

    #[test]
    fn claude_tool_name_stream_patcher_restores_cr_delimited_sse_events() {
        let mut patcher = ClaudeToolNameStreamPatcher::new(BTreeMap::from([(
            "cc_tool_deadbeef".to_string(),
            "mcp.server:read".to_string(),
        )]));
        let event = b"event: content_block_start\rdata: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"tool_use\",\"name\":\"cc_tool_deadbeef\"}}\r\r";
        let mut output = Vec::new();
        for chunk in event.chunks(5) {
            output.extend_from_slice(&patcher.push(Bytes::copy_from_slice(chunk)));
        }
        output.extend_from_slice(&patcher.finish());
        let output = std::str::from_utf8(&output).unwrap();
        assert!(output.contains("\"name\":\"mcp.server:read\""));
        assert!(output.ends_with("\r\r"));
    }

    #[test]
    fn claude_tool_name_stream_patcher_restores_mixed_blank_line_endings() {
        let event = b"event: content_block_start\ndata: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"tool_use\",\"name\":\"cc_tool_deadbeef\"}}\n\r\n";
        for split in 0..=event.len() {
            let mut patcher = ClaudeToolNameStreamPatcher::new(BTreeMap::from([(
                "cc_tool_deadbeef".to_string(),
                "mcp.server:read".to_string(),
            )]));
            let mut output = patcher
                .push(Bytes::copy_from_slice(&event[..split]))
                .to_vec();
            output.extend_from_slice(&patcher.push(Bytes::copy_from_slice(&event[split..])));
            output.extend_from_slice(&patcher.finish());
            let output = std::str::from_utf8(&output).unwrap();
            assert!(output.contains("\"name\":\"mcp.server:read\""));
            assert!(output.ends_with("\n\r\n"));
        }
    }

    #[test]
    fn claude_r4_forced_tool_choice_rejects_unsupported_model_without_downgrade() {
        for model in ["claude-opus-5-5", "claude-opus-5-5[1m]"] {
            for choice in [json!({"type":"any"}), json!({"type":"tool", "name":"Read"})] {
                let request = json!({
                    "model": model, "max_tokens": 64, "thinking": {"type":"adaptive"},
                    "tool_choice": choice, "tools":[{"name":"Read","input_schema":{"type":"object"}}],
                    "messages":[{"role":"user","content":"read file"}]
                });
                let mut body = Bytes::from(serde_json::to_vec(&request).unwrap());
                let original = body.clone();
                let mut url = "https://api.anthropic.com/v1/messages".to_string();
                let error = apply_forward_contract(
                    &mut url,
                    &mut body,
                    &HeaderMap::new(),
                    "r4-claude",
                    false,
                    None,
                )
                .err()
                .expect("unsupported forced tool choice must fail before forwarding");
                assert_eq!(error.status, axum::http::StatusCode::BAD_REQUEST);
                assert!(error.message.contains("forced tool_choice"));
                assert_eq!(body, original);

                apply_count_tokens_forward_contract(
                    &mut url,
                    &mut body,
                    &HeaderMap::new(),
                    "r4-claude",
                    false,
                )
                .unwrap();
                let counted: Value = serde_json::from_slice(&body).unwrap();
                assert!(counted.get("tool_choice").is_none());
                assert!(counted.get("thinking").is_none());
                assert_eq!(counted["tools"][0]["name"], "Read");
            }
        }
    }

    #[test]
    fn claude_r4_tool_choice_preserves_supported_models_and_nonforced_choices() {
        for model in [
            "claude-opus-5",
            "claude-sonnet-4-6",
            "claude-fable-5-1",
            "vendor-claude-opus-5-5",
        ] {
            let mut url = "https://api.anthropic.com/v1/messages".to_string();
            let mut body = Bytes::from(
                serde_json::to_vec(&json!({
                    "model":model, "max_tokens":64, "thinking":{"type":"adaptive"},
                    "tool_choice":{"type":"any"}, "messages":[{"role":"user","content":"hi"}],
                    "tools":[{"name":"Read","input_schema":{"type":"object"}}]
                }))
                .unwrap(),
            );
            apply_forward_contract(
                &mut url,
                &mut body,
                &HeaderMap::new(),
                "r4-claude-allowed",
                false,
                None,
            )
            .unwrap();
            let actual: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(actual["tool_choice"]["type"], "any", "{model}");
            assert!(
                actual.get("thinking").is_none(),
                "existing forced-tool compatibility: {model}"
            );
        }
        for choice in ["auto", "none"] {
            let mut url = "https://api.anthropic.com/v1/messages".to_string();
            let mut body = Bytes::from(
                serde_json::to_vec(&json!({
                    "model":"claude-opus-5-5", "max_tokens":64, "thinking":{"type":"adaptive"},
                    "tool_choice":{"type":choice}, "messages":[{"role":"user","content":"hi"}]
                }))
                .unwrap(),
            );
            apply_forward_contract(
                &mut url,
                &mut body,
                &HeaderMap::new(),
                "r4-claude-allowed",
                false,
                None,
            )
            .unwrap();
            let actual: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(actual["tool_choice"]["type"], choice);
            assert_eq!(actual["thinking"]["type"], "adaptive");
        }
    }

    #[test]
    fn count_tokens_contract_filters_generation_fields_and_signs_final_body() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "anthropic-beta",
            axum::http::HeaderValue::from_static("prompt-caching-2024-07-31,unknown-beta"),
        );
        let mut url = "https://api.anthropic.com/v1/messages/count_tokens".to_string();
        let mut body = Bytes::from_static(
            br#"{
                "model":"claude-fable-5-2","max_tokens":4096,"temperature":0.2,"top_p":0.9,"top_k":40,
                "stream":true,"stop_sequences":["x"],"anthropic_beta":["effort-2025-11-24"],
                "output_config":{"effort":"high"},"messages":[
                    {"role":"user","content":"hi"},
                    {"role":"system","content":[],"output_config":{"effort":"low"}}
                ]
            }"#,
        );

        let contract = apply_count_tokens_forward_contract(
            &mut url,
            &mut body,
            &headers,
            "account-123",
            false,
        )
        .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        for field in [
            "max_tokens",
            "temperature",
            "top_p",
            "top_k",
            "stream",
            "stop_sequences",
            "anthropic_beta",
            "betas",
            "thinking",
            "output_config",
            "context_management",
            "tool_choice",
        ] {
            assert!(value.get(field).is_none(), "unexpected field: {field}");
        }
        assert_eq!(contract.effective_reasoning_effort, None);
        let beta = contract
            .headers
            .iter()
            .find(|(name, _)| *name == "anthropic-beta")
            .map(|(_, value)| value.as_str())
            .unwrap();
        assert!(beta.contains(TOKEN_COUNTING_BETA));
        assert!(beta.contains("prompt-caching-2024-07-31"));
        assert!(!beta.contains(EFFORT_BETA));
        assert!(!beta.contains("unknown-beta"));

        let signed_again = sign_claude_oauth_messages_body(value.clone());
        assert_eq!(value, signed_again, "CCH must sign the final filtered body");
    }

    #[test]
    fn synth_session_id_uses_first_user_text_when_available() {
        let first = json!({
            "messages": [{"role": "user", "content": "same conversation"}]
        });
        let second = json!({
            "messages": [{"role": "user", "content": [{"type": "text", "text": "same conversation"}]}]
        });
        let different = json!({
            "messages": [{"role": "user", "content": "different conversation"}]
        });

        assert_eq!(
            synth_session_id("account-1", &first),
            synth_session_id("account-1", &second)
        );
        assert_ne!(
            synth_session_id("account-1", &first),
            synth_session_id("account-1", &different)
        );
    }

    #[test]
    fn retry_stage_thinking_downgrades_thinking_blocks_to_text() {
        let body = json!({
            "thinking": {"type": "enabled"},
            "system": [{"type": "text", "text": claude_billing_header_text()}],
            "messages": [{
                "role": "assistant",
                "content": [
                    {"type": "thinking", "thinking": "keep this", "signature": "bad"},
                    {"type": "redacted_thinking", "data": "secret"},
                    {"type": "text", "text": "visible"}
                ]
            }]
        });

        let result = apply_body_retry_stage(body, ClaudeBodyRetryStage::Thinking);
        let content = result["messages"][0]["content"].as_array().unwrap();
        assert!(result.get("thinking").is_none());
        assert_eq!(content[0]["type"], json!("text"));
        assert_eq!(content[0]["text"], json!("keep this"));
        assert_eq!(content[1]["text"], json!("visible"));
        assert_eq!(content.len(), 2);
    }

    #[test]
    fn retry_stage_signature_sensitive_downgrades_tool_blocks() {
        let body = json!({
            "system": [{"type": "text", "text": claude_billing_header_text()}],
            "messages": [
                {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_1", "name": "lookup", "input": {"q": "x"}}]},
                {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "ok"}]}
            ]
        });

        let result = apply_body_retry_stage(body, ClaudeBodyRetryStage::SignatureSensitive);
        assert_eq!(result["messages"][0]["content"][0]["type"], json!("text"));
        assert!(result["messages"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("(tool_use)"));
        assert_eq!(result["messages"][1]["content"][0]["type"], json!("text"));
    }

    #[test]
    fn retry_stage_web_search_removes_history_blocks() {
        let body = json!({
            "system": [{"type": "text", "text": claude_billing_header_text()}],
            "messages": [{
                "role": "assistant",
                "content": [
                    {"type": "server_tool_use", "id": "srvtoolu_ws_1", "name": "web_search", "input": {"query": "q"}},
                    {"type": "web_search_tool_result", "tool_use_id": "srvtoolu_ws_1", "content": []},
                    {"type": "text", "text": "summary"}
                ]
            }]
        });

        let result = apply_body_retry_stage(body, ClaudeBodyRetryStage::WebSearchHistory);
        let content = result["messages"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["text"], json!("summary"));
    }

    #[test]
    fn anthropic_beta_for_claude_oauth_is_request_shape_driven() {
        let headers = HeaderMap::new();
        let body = json!({
            "stream": true,
            "thinking": {"type": "enabled"},
            "tools": [
                {"name": "computer", "type": "computer_use_20250124"}
            ]
        });
        let beta = build_anthropic_beta_value(
            &headers,
            Some(&body),
            &[],
            false,
            true,
            ClaudeBetaOperation::Messages,
        );

        assert!(beta.contains(INTERLEAVED_THINKING_BETA));
        assert!(!beta.contains(ADVANCED_TOOL_USE_BETA));
        assert!(!beta.contains("fine-grained-tool-streaming"));
        assert!(!beta.contains("computer-use"));
    }

    #[test]
    fn sign_claude_oauth_messages_body_recomputes_cch() {
        let body = json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 16,
            "system": [{
                "type": "text",
                "text": "x-anthropic-billing-header: cc_version=2.1.195.47e; cc_entrypoint=cli; cch=00000;"
            }],
            "messages": [{"role": "user", "content": "hi"}]
        });
        let signed = sign_claude_oauth_messages_body(body);
        let text = signed["system"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("cch="));
        assert!(!text.contains("cch=00000;"));
    }

    #[test]
    fn cch_matches_current_claude_code_golden_vector() {
        let profile: Value = serde_json::from_str(WIRE_PROFILE_JSON).unwrap();
        let vector = profile["cch"]["goldenVectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|vector| vector["profile"] == "2.1.280-prompt-ping")
            .unwrap();
        assert_eq!(
            vector["syntheticBody"]["messages"][0]["content"][0]["text"],
            "ping"
        );
        let body = vector["syntheticBody"].clone();
        let expected_signature = vector["signature"].as_str().unwrap();
        let unsigned_billing = body["system"][0]["text"].as_str().unwrap().to_string();
        let signed = sign_claude_oauth_messages_body(body);
        let signed_billing = signed["system"][0]["text"].as_str().unwrap();
        assert!(
            signed_billing.contains(&format!("cch={expected_signature};")),
            "unexpected signed billing block: {signed_billing}"
        );

        let mut model_changed = signed.clone();
        model_changed["model"] = json!("model-b");
        model_changed["system"][0]["text"] = json!(unsigned_billing);
        assert!(
            sign_claude_oauth_messages_body(model_changed)["system"][0]["text"]
                .as_str()
                .unwrap()
                .contains(&format!("cch={expected_signature};"))
        );
    }
}
