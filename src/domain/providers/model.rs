use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Claude,
    Codex,
    Gemini,
}

impl AppKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }
}

/// Administrator-owned Codex service tier. An absent value keeps the legacy
/// codexFastMode behavior; clients cannot override this selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CodexServiceTier {
    Standard,
    Priority,
    Ultrafast,
}

impl CodexServiceTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Priority => "priority",
            Self::Ultrafast => "ultrafast",
        }
    }

    pub fn from_driver_options(options: &BTreeMap<String, Value>) -> Self {
        options
            .get("codexServiceTier")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_else(|| {
                Self::from(
                    options
                        .get("codexFastMode")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                )
            })
    }
}

impl From<bool> for CodexServiceTier {
    fn from(fast: bool) -> Self {
        if fast {
            Self::Priority
        } else {
            Self::Standard
        }
    }
}

/// Images requests choose a transport before sending. Failures never switch it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodexImageTransport {
    #[default]
    Responses,
    Images,
}

pub const DEFAULT_CODEX_IMAGE_RESPONSES_MODEL: &str = "gpt-6.2-sol";

pub fn normalize_codex_image_responses_model(
    value: Option<&str>,
) -> anyhow::Result<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 128
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
        || value
            .rsplit('/')
            .next()
            .unwrap_or(value)
            .to_ascii_lowercase()
            .starts_with("gpt-image-")
    {
        anyhow::bail!("codexImageResponsesModel must be a text model of at most 128 bytes without whitespace or control characters");
    }
    Ok(Some(value.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderType {
    #[serde(rename = "claude")]
    Claude,
    #[serde(rename = "claude_auth")]
    ClaudeAuth,
    #[serde(rename = "claude_oauth")]
    ClaudeOAuth,
    #[serde(rename = "codex")]
    Codex,
    #[serde(rename = "codex_oauth")]
    CodexOAuth,
    #[serde(rename = "gemini")]
    Gemini,
    #[serde(rename = "gemini_cli")]
    GeminiCli,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "github_copilot")]
    GitHubCopilot,
    #[serde(rename = "deepseek_account")]
    DeepSeekAccount,
    #[serde(rename = "kiro_oauth")]
    KiroOAuth,
    #[serde(rename = "amazon_q_oauth")]
    AmazonQOAuth,
    #[serde(rename = "kimi_code")]
    KimiCode,
    #[serde(rename = "qoder_cosy")]
    QoderCosy,
    #[serde(rename = "codebuddy_oauth")]
    CodeBuddyOAuth,
    #[serde(rename = "workbuddy_oauth")]
    WorkBuddyOAuth,
    #[serde(rename = "opencode_zen")]
    OpenCodeZen,
    #[serde(rename = "trae_solo")]
    TraeSolo,
    #[serde(rename = "trae_raw_chat")]
    TraeRaw,
    #[serde(rename = "trae_raw_chat_intl")]
    TraeIntl,
    #[serde(rename = "cursor_oauth")]
    CursorOAuth,
    #[serde(rename = "cursor_apikey")]
    CursorApiKey,
    #[serde(rename = "antigravity_oauth")]
    AntigravityOAuth,
    #[serde(rename = "agy_oauth")]
    AgyOAuth,
    #[serde(rename = "ollama_cloud")]
    OllamaCloud,
    #[serde(rename = "aws_bedrock")]
    AwsBedrock,
    #[serde(rename = "nvidia")]
    Nvidia,
    #[serde(rename = "deepseek_api")]
    DeepSeekApi,
    #[serde(rename = "grok_oauth")]
    GrokOAuth,
}

impl ProviderType {
    pub(crate) const ANTIGRAVITY_OAUTH_DRIVER: &'static str = "special.antigravity_oauth";
    pub(crate) const ANTIGRAVITY_OAUTH_ORIGIN: &'static str = "https://cloudcode-pa.googleapis.com";
    const ANTIGRAVITY_ONE_TIME_CODE_PROFILE_REVISION: u32 = 2;
    pub(crate) const ANTIGRAVITY_RETIREMENT_REASON: &'static str =
        "Antigravity OAuth is retired; existing records are read-only";

    pub const fn retirement(self) -> Option<(Option<&'static str>, &'static str)> {
        match self {
            Self::GeminiCli => Some((None, "gemini_cli is retired")),
            Self::AgyOAuth => Some((None, Self::ANTIGRAVITY_RETIREMENT_REASON)),
            Self::CursorOAuth | Self::CursorApiKey => Some((Some("grok_oauth"), "Cursor is retired; select a separately authorized Grok Build OAuth account and model")),
            _ => None,
        }
    }

    pub const fn is_retired_cursor(self) -> bool {
        matches!(self, Self::CursorOAuth | Self::CursorApiKey)
    }

    pub const fn is_retired(self) -> bool {
        self.retirement().is_some()
    }

    pub(crate) fn stored_retirement(
        self,
        profile_schema_revision: Option<u32>,
    ) -> Option<(Option<&'static str>, &'static str)> {
        if self == Self::AntigravityOAuth
            && profile_schema_revision.unwrap_or_default()
                < Self::ANTIGRAVITY_ONE_TIME_CODE_PROFILE_REVISION
        {
            return Some((None, Self::ANTIGRAVITY_RETIREMENT_REASON));
        }
        self.retirement()
    }

    pub(crate) const fn account_retirement(self) -> Option<(Option<&'static str>, &'static str)> {
        match self {
            Self::AntigravityOAuth => Some((None, Self::ANTIGRAVITY_RETIREMENT_REASON)),
            _ => self.retirement(),
        }
    }

    pub fn ensure_active(self) -> anyhow::Result<()> {
        if let Some((_, reason)) = self.retirement() {
            anyhow::bail!(reason);
        }
        Ok(())
    }

    pub const fn is_trae(self) -> bool {
        matches!(self, Self::TraeSolo | Self::TraeRaw | Self::TraeIntl)
    }
    pub const fn trae_driver_id(self) -> Option<&'static str> {
        match self {
            Self::TraeSolo => Some("special.trae_solo"),
            Self::TraeRaw => Some("special.trae_raw_chat"),
            Self::TraeIntl => Some("special.trae_raw_chat_intl"),
            _ => None,
        }
    }

    pub const fn is_buddy_oauth(self) -> bool {
        matches!(self, Self::CodeBuddyOAuth | Self::WorkBuddyOAuth)
    }

    pub const fn buddy_driver_id(self) -> Option<&'static str> {
        match self {
            Self::CodeBuddyOAuth => Some("special.codebuddy_oauth"),
            Self::WorkBuddyOAuth => Some("special.workbuddy_oauth"),
            Self::OpenCodeZen => Some("special.opencode_zen"),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::ClaudeAuth => "claude_auth",
            Self::ClaudeOAuth => "claude_oauth",
            Self::Codex => "codex",
            Self::CodexOAuth => "codex_oauth",
            Self::Gemini => "gemini",
            Self::GeminiCli => "gemini_cli",
            Self::OpenRouter => "openrouter",
            Self::GitHubCopilot => "github_copilot",
            Self::DeepSeekAccount => "deepseek_account",
            Self::KiroOAuth => "kiro_oauth",
            Self::AmazonQOAuth => "amazon_q_oauth",
            Self::KimiCode => "kimi_code",
            Self::QoderCosy => "qoder_cosy",
            Self::CodeBuddyOAuth => "codebuddy_oauth",
            Self::WorkBuddyOAuth => "workbuddy_oauth",
            Self::OpenCodeZen => "opencode_zen",
            Self::TraeSolo => "trae_solo",
            Self::TraeRaw => "trae_raw_chat",
            Self::TraeIntl => "trae_raw_chat_intl",
            Self::CursorOAuth => "cursor_oauth",
            Self::CursorApiKey => "cursor_apikey",
            Self::AntigravityOAuth => "antigravity_oauth",
            Self::AgyOAuth => "agy_oauth",
            Self::OllamaCloud => "ollama_cloud",
            Self::AwsBedrock => "aws_bedrock",
            Self::Nvidia => "nvidia",
            Self::DeepSeekApi => "deepseek_api",
            Self::GrokOAuth => "grok_oauth",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub settings_config: Value,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub meta: Option<ProviderMeta>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMeta {
    #[serde(default, rename = "custom_endpoints", alias = "customEndpoints")]
    pub custom_endpoints: Option<BTreeMap<String, Value>>,
    #[serde(default)]
    pub common_config_enabled: Option<bool>,
    #[serde(default)]
    pub claude_desktop_mode: Option<String>,
    #[serde(default)]
    pub claude_desktop_model_routes: Option<BTreeMap<String, Value>>,
    #[serde(default, rename = "usage_script", alias = "usageScript")]
    pub usage_script: Option<Value>,
    #[serde(default)]
    pub endpoint_auto_select: Option<bool>,
    #[serde(default)]
    pub is_partner: Option<bool>,
    #[serde(default)]
    pub partner_promotion_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_config: Option<Value>,
    #[serde(default)]
    pub api_format: Option<String>,
    #[serde(default)]
    pub provider_type: Option<String>,
    #[serde(default)]
    #[serde(alias = "github_account_id")]
    pub github_account_id: Option<String>,
    #[serde(default)]
    pub auth_binding: Option<AuthBinding>,
    #[serde(default)]
    pub api_key_field: Option<String>,
    #[serde(default)]
    pub custom_user_agent: Option<String>,
    #[serde(default)]
    pub is_full_url: Option<bool>,
    #[serde(default)]
    pub prompt_cache_key: Option<String>,
    #[serde(default)]
    pub codex_fast_mode: Option<bool>,
    #[serde(default)]
    pub codex_service_tier: Option<CodexServiceTier>,
    #[serde(default)]
    pub codex_image_generation_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_image_responses_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_image_transport: Option<CodexImageTransport>,
    #[serde(default)]
    pub grok_image_generation_enabled: Option<bool>,
    #[serde(default)]
    pub grok_image_edit_enabled: Option<bool>,
    #[serde(default)]
    pub grok_video_generation_enabled: Option<bool>,
    #[serde(default)]
    pub codex_image_tool_strip_policy: Option<CodexImageToolStripPolicy>,
    #[serde(default)]
    pub codex_websocket_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trae_tool_simulation_enabled: Option<bool>,
    #[serde(default)]
    pub codex_responses_keepalive_interval_ms: Option<u64>,
    #[serde(default)]
    pub codex_routing_hint_enabled: Option<bool>,
    #[serde(default)]
    pub codex_chat_reasoning: Option<Value>,
    #[serde(default)]
    pub local_proxy_request_overrides: Option<Value>,
    #[serde(default, flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CodexImageToolStripPolicy {
    Never,
    #[serde(alias = "on_error")]
    OnError,
    Always,
}

pub const MANAGED_ACCOUNT_AUTH_BINDING_SOURCE: &str = "managed_account";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthBinding {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub auth_provider: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_identity_generation: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTypeRequest {
    pub app: AppKind,
    pub provider: Provider,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTypeResponse {
    pub provider_type: ProviderType,
    pub provider_type_id: &'static str,
}

pub fn classify_provider(app: AppKind, provider: &Provider) -> ProviderType {
    match app {
        AppKind::Claude => classify_claude_provider(provider),
        AppKind::Codex => classify_codex_provider(provider),
        AppKind::Gemini => classify_gemini_provider(provider),
    }
}

pub fn classify_provider_response(app: AppKind, provider: &Provider) -> ProviderTypeResponse {
    let provider_type = classify_provider(app, provider);
    ProviderTypeResponse {
        provider_type,
        provider_type_id: provider_type.as_str(),
    }
}

fn classify_claude_provider(provider: &Provider) -> ProviderType {
    match provider_type(provider) {
        Some("antigravity_oauth") => return ProviderType::AntigravityOAuth,
        Some("agy_oauth") => return ProviderType::AgyOAuth,
        Some("claude") => return ProviderType::Claude,
        Some("claude_auth") => return ProviderType::ClaudeAuth,
        Some("gemini") => return ProviderType::Gemini,
        Some("gemini_cli") | Some("google_gemini_oauth") => return ProviderType::GeminiCli,
        Some("openrouter") => return ProviderType::OpenRouter,
        _ => {}
    }

    if claude_api_format(provider) == Some("gemini_native") {
        return if gemini_uses_oauth(provider) {
            ProviderType::GeminiCli
        } else {
            ProviderType::Gemini
        };
    }

    match provider_type(provider) {
        Some("github_copilot") => return ProviderType::GitHubCopilot,
        Some("codex_oauth") => return ProviderType::CodexOAuth,
        Some("claude_oauth") => return ProviderType::ClaudeOAuth,
        Some("deepseek_account") => return ProviderType::DeepSeekAccount,
        Some("aws_bedrock") => return ProviderType::AwsBedrock,
        Some("nvidia") => return ProviderType::Nvidia,
        Some("deepseek_api") => return ProviderType::DeepSeekApi,
        Some("grok_oauth") => return ProviderType::GrokOAuth,
        Some("ollama_cloud") => return ProviderType::OllamaCloud,
        Some("kiro_oauth") => return ProviderType::KiroOAuth,
        Some("amazon_q_oauth") | Some("amazon_q") | Some("amazon-q") => {
            return ProviderType::AmazonQOAuth
        }
        Some("kimi_code") => return ProviderType::KimiCode,
        Some("qoder_cosy") => return ProviderType::QoderCosy,
        Some("codebuddy_oauth") => return ProviderType::CodeBuddyOAuth,
        Some("workbuddy_oauth") => return ProviderType::WorkBuddyOAuth,
        Some("opencode_zen") => return ProviderType::OpenCodeZen,
        Some("trae_solo") => return ProviderType::TraeSolo,
        Some("trae_raw_chat") => return ProviderType::TraeRaw,
        Some("trae_raw_chat_intl") => return ProviderType::TraeIntl,
        Some("cursor_oauth") => return ProviderType::CursorOAuth,
        Some("cursor_apikey") => return ProviderType::CursorApiKey,
        _ => {}
    }

    if let Some(base_url) = claude_base_url(provider) {
        if base_url.contains("githubcopilot.com") {
            return ProviderType::GitHubCopilot;
        }
        if base_url.contains("openrouter.ai") {
            return ProviderType::OpenRouter;
        }
        if base_url.contains("bedrock-runtime.") || base_url.contains("amazonaws.com") {
            return ProviderType::AwsBedrock;
        }
        if base_url.contains("integrate.api.nvidia.com") {
            return ProviderType::Nvidia;
        }
        if base_url.contains("api.deepseek.com") {
            return ProviderType::DeepSeekApi;
        }
    }

    if auth_mode(provider) == Some("bearer_only") {
        return ProviderType::ClaudeAuth;
    }

    ProviderType::Claude
}

fn classify_codex_provider(provider: &Provider) -> ProviderType {
    match provider_type(provider) {
        Some("claude") => ProviderType::Claude,
        Some("claude_auth") => ProviderType::ClaudeAuth,
        Some("claude_oauth") => ProviderType::ClaudeOAuth,
        Some("gemini") => ProviderType::Gemini,
        Some("gemini_cli") | Some("google_gemini_oauth") => ProviderType::GeminiCli,
        Some("openrouter") => ProviderType::OpenRouter,
        Some("cursor_oauth") => ProviderType::CursorOAuth,
        Some("cursor_apikey") => ProviderType::CursorApiKey,
        Some("ollama_cloud") => ProviderType::OllamaCloud,
        Some("codex_oauth") => ProviderType::CodexOAuth,
        Some("github_copilot") => ProviderType::GitHubCopilot,
        Some("nvidia") => ProviderType::Nvidia,
        Some("deepseek_api") => ProviderType::DeepSeekApi,
        Some("grok_oauth") => ProviderType::GrokOAuth,
        Some("kimi_code") => ProviderType::KimiCode,
        Some("qoder_cosy") => ProviderType::QoderCosy,
        Some("codebuddy_oauth") => ProviderType::CodeBuddyOAuth,
        Some("workbuddy_oauth") => ProviderType::WorkBuddyOAuth,
        Some("opencode_zen") => ProviderType::OpenCodeZen,
        Some("trae_solo") => ProviderType::TraeSolo,
        Some("trae_raw_chat") => ProviderType::TraeRaw,
        Some("trae_raw_chat_intl") => ProviderType::TraeIntl,
        Some("kiro_oauth") => ProviderType::KiroOAuth,
        Some("amazon_q_oauth") | Some("amazon_q") | Some("amazon-q") => ProviderType::AmazonQOAuth,
        _ => {
            if provider_base_url(provider).is_some_and(|url| url.contains("githubcopilot.com")) {
                ProviderType::GitHubCopilot
            } else if provider_base_url(provider).is_some_and(|url| url.contains("openrouter.ai")) {
                ProviderType::OpenRouter
            } else if provider_base_url(provider)
                .is_some_and(|url| url.contains("integrate.api.nvidia.com"))
            {
                ProviderType::Nvidia
            } else if provider_base_url(provider)
                .is_some_and(|url| url.contains("api.deepseek.com"))
            {
                ProviderType::DeepSeekApi
            } else {
                ProviderType::Codex
            }
        }
    }
}

fn classify_gemini_provider(provider: &Provider) -> ProviderType {
    match provider_type(provider) {
        Some("claude") => return ProviderType::Claude,
        Some("claude_auth") => return ProviderType::ClaudeAuth,
        Some("claude_oauth") => return ProviderType::ClaudeOAuth,
        Some("codex") => return ProviderType::Codex,
        Some("codex_oauth") => return ProviderType::CodexOAuth,
        Some("gemini") => return ProviderType::Gemini,
        Some("gemini_cli") => return ProviderType::GeminiCli,
        Some("openrouter") => return ProviderType::OpenRouter,
        Some("github_copilot") => return ProviderType::GitHubCopilot,
        Some("cursor_oauth") => return ProviderType::CursorOAuth,
        Some("cursor_apikey") => return ProviderType::CursorApiKey,
        Some("nvidia") => return ProviderType::Nvidia,
        Some("deepseek_api") => return ProviderType::DeepSeekApi,
        Some("grok_oauth") => return ProviderType::GrokOAuth,
        Some("kimi_code") => return ProviderType::KimiCode,
        Some("qoder_cosy") => return ProviderType::QoderCosy,
        Some("codebuddy_oauth") => return ProviderType::CodeBuddyOAuth,
        Some("workbuddy_oauth") => return ProviderType::WorkBuddyOAuth,
        Some("opencode_zen") => return ProviderType::OpenCodeZen,
        Some("trae_solo") => return ProviderType::TraeSolo,
        Some("trae_raw_chat") => return ProviderType::TraeRaw,
        Some("trae_raw_chat_intl") => return ProviderType::TraeIntl,
        Some("amazon_q_oauth") | Some("amazon_q") | Some("amazon-q") => {
            return ProviderType::AmazonQOAuth
        }
        Some("antigravity_oauth") => return ProviderType::AntigravityOAuth,
        Some("agy_oauth") => return ProviderType::AgyOAuth,
        Some("google_gemini_oauth") => return ProviderType::GeminiCli,
        _ => {}
    }

    if provider_base_url(provider).is_some_and(|url| url.contains("githubcopilot.com")) {
        ProviderType::GitHubCopilot
    } else if provider_base_url(provider).is_some_and(|url| url.contains("openrouter.ai")) {
        ProviderType::OpenRouter
    } else if gemini_uses_oauth(provider) {
        ProviderType::GeminiCli
    } else {
        ProviderType::Gemini
    }
}

fn provider_type(provider: &Provider) -> Option<&str> {
    provider
        .meta
        .as_ref()
        .and_then(|meta| meta.provider_type.as_deref())
}

fn claude_api_format(provider: &Provider) -> Option<&str> {
    provider
        .meta
        .as_ref()
        .and_then(|meta| meta.api_format.as_deref())
}

fn claude_base_url(provider: &Provider) -> Option<&str> {
    app_base_url(provider, AppKind::Claude)
}

fn provider_base_url(provider: &Provider) -> Option<&str> {
    app_base_url(provider, AppKind::Claude)
        .or_else(|| app_base_url(provider, AppKind::Codex))
        .or_else(|| app_base_url(provider, AppKind::Gemini))
        .or_else(|| {
            provider
                .settings_config
                .get("BASE_URL")
                .and_then(Value::as_str)
        })
}

fn app_base_url(provider: &Provider, app: AppKind) -> Option<&str> {
    let keys: &[&str] = match app {
        AppKind::Claude => &["ANTHROPIC_BASE_URL", "BASE_URL"],
        AppKind::Codex => &["OPENAI_BASE_URL", "CODEX_BASE_URL", "BASE_URL", "base_url"],
        AppKind::Gemini => &["GOOGLE_GEMINI_BASE_URL", "GEMINI_BASE_URL", "BASE_URL"],
    };

    for key in keys {
        let pointer = format!("/env/{key}");
        if let Some(value) = provider
            .settings_config
            .pointer(&pointer)
            .and_then(Value::as_str)
        {
            return Some(value);
        }
        if let Some(value) = provider.settings_config.get(*key).and_then(Value::as_str) {
            return Some(value);
        }
    }

    if app == AppKind::Codex {
        if let Some(value) = provider
            .settings_config
            .pointer("/config/base_url")
            .and_then(Value::as_str)
        {
            return Some(value);
        }
        if let Some(value) = provider
            .settings_config
            .get("config")
            .and_then(Value::as_str)
            .and_then(extract_codex_toml_base_url)
        {
            return Some(value);
        }
    }

    None
}

fn extract_codex_toml_base_url(config: &str) -> Option<&str> {
    for marker in ["base_url = \"", "base_url = '"] {
        let Some(start) = config.find(marker) else {
            continue;
        };
        let quote = marker.chars().last()?;
        let rest = &config[start + marker.len()..];
        let Some(end) = rest.find(quote) else {
            continue;
        };
        let value = rest[..end].trim();
        if !value.is_empty() {
            return Some(value);
        }
    }
    None
}

fn auth_mode(provider: &Provider) -> Option<&str> {
    provider
        .settings_config
        .get("auth_mode")
        .and_then(Value::as_str)
        .or_else(|| {
            provider
                .settings_config
                .pointer("/env/AUTH_MODE")
                .and_then(Value::as_str)
        })
}

fn gemini_uses_oauth(provider: &Provider) -> bool {
    gemini_api_key(provider).is_some_and(|key| {
        let value = key.trim();
        value.starts_with("ya29.") || value.starts_with('{')
    })
}

fn gemini_api_key(provider: &Provider) -> Option<&str> {
    provider
        .settings_config
        .pointer("/env/GEMINI_API_KEY")
        .and_then(Value::as_str)
        .or_else(|| {
            provider
                .settings_config
                .pointer("/env/GOOGLE_API_KEY")
                .and_then(Value::as_str)
        })
        .or_else(|| {
            provider
                .settings_config
                .get("GEMINI_API_KEY")
                .and_then(Value::as_str)
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn provider(meta_type: Option<&str>) -> Provider {
        Provider {
            id: "p1".to_string(),
            name: "test".to_string(),
            settings_config: json!({}),
            category: None,
            meta: meta_type.map(|provider_type| ProviderMeta {
                provider_type: Some(provider_type.to_string()),
                ..ProviderMeta::default()
            }),
            extra: Default::default(),
        }
    }

    #[test]
    fn classifies_claude_meta_provider_types() {
        let cases = [
            ("github_copilot", ProviderType::GitHubCopilot),
            ("claude", ProviderType::Claude),
            ("claude_auth", ProviderType::ClaudeAuth),
            ("codex_oauth", ProviderType::CodexOAuth),
            ("claude_oauth", ProviderType::ClaudeOAuth),
            ("gemini", ProviderType::Gemini),
            ("gemini_cli", ProviderType::GeminiCli),
            ("openrouter", ProviderType::OpenRouter),
            ("deepseek_account", ProviderType::DeepSeekAccount),
            ("aws_bedrock", ProviderType::AwsBedrock),
            ("nvidia", ProviderType::Nvidia),
            ("deepseek_api", ProviderType::DeepSeekApi),
            ("ollama_cloud", ProviderType::OllamaCloud),
            ("kiro_oauth", ProviderType::KiroOAuth),
            ("qoder_cosy", ProviderType::QoderCosy),
            ("cursor_oauth", ProviderType::CursorOAuth),
            ("cursor_apikey", ProviderType::CursorApiKey),
            ("antigravity_oauth", ProviderType::AntigravityOAuth),
            ("agy_oauth", ProviderType::AgyOAuth),
        ];
        for (meta_type, expected) in cases {
            assert_eq!(
                classify_provider(AppKind::Claude, &provider(Some(meta_type))),
                expected
            );
        }
    }

    #[test]
    fn provider_meta_omits_optional_control_fields_when_none() {
        let meta = ProviderMeta::default();
        let value = serde_json::to_value(&meta).expect("serialize ProviderMeta");

        assert!(value.get("testConfig").is_none());
    }

    #[test]
    fn serializes_provider_type_with_tokenswitch_ids() {
        assert_eq!(
            serde_json::to_value(ProviderType::GitHubCopilot).unwrap(),
            json!("github_copilot")
        );
        assert_eq!(
            serde_json::to_value(ProviderType::ClaudeOAuth).unwrap(),
            json!("claude_oauth")
        );
        assert_eq!(
            serde_json::to_value(ProviderType::CursorApiKey).unwrap(),
            json!("cursor_apikey")
        );
        assert_eq!(
            serde_json::to_value(ProviderType::AwsBedrock).unwrap(),
            json!("aws_bedrock")
        );
    }

    #[test]
    fn classifies_claude_base_url_and_auth_mode_fallbacks() {
        let mut copilot = provider(None);
        copilot.settings_config =
            json!({"env": {"ANTHROPIC_BASE_URL": "https://api.githubcopilot.com"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &copilot),
            ProviderType::GitHubCopilot
        );

        let mut openrouter = provider(None);
        openrouter.settings_config =
            json!({"env": {"ANTHROPIC_BASE_URL": "https://openrouter.ai/api"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &openrouter),
            ProviderType::OpenRouter
        );

        let mut nvidia = provider(None);
        nvidia.settings_config =
            json!({"env": {"ANTHROPIC_BASE_URL": "https://integrate.api.nvidia.com"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &nvidia),
            ProviderType::Nvidia
        );

        let mut bedrock = provider(None);
        bedrock.settings_config = json!({
            "env": {
                "ANTHROPIC_BASE_URL": "https://bedrock-runtime.us-west-2.amazonaws.com",
                "CLAUDE_CODE_USE_BEDROCK": "1"
            }
        });
        assert_eq!(
            classify_provider(AppKind::Claude, &bedrock),
            ProviderType::AwsBedrock
        );

        let mut bearer = provider(None);
        bearer.settings_config = json!({"env": {"AUTH_MODE": "bearer_only"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &bearer),
            ProviderType::ClaudeAuth
        );
    }

    #[test]
    fn classifies_codex_meta_provider_types() {
        let cases = [
            ("claude", ProviderType::Claude),
            ("claude_auth", ProviderType::ClaudeAuth),
            ("claude_oauth", ProviderType::ClaudeOAuth),
            ("gemini", ProviderType::Gemini),
            ("gemini_cli", ProviderType::GeminiCli),
            ("openrouter", ProviderType::OpenRouter),
            ("cursor_oauth", ProviderType::CursorOAuth),
            ("cursor_apikey", ProviderType::CursorApiKey),
            ("ollama_cloud", ProviderType::OllamaCloud),
            ("codex_oauth", ProviderType::CodexOAuth),
            ("github_copilot", ProviderType::GitHubCopilot),
            ("kiro_oauth", ProviderType::KiroOAuth),
            ("nvidia", ProviderType::Nvidia),
            ("deepseek_api", ProviderType::DeepSeekApi),
        ];
        for (meta_type, expected) in cases {
            assert_eq!(
                classify_provider(AppKind::Codex, &provider(Some(meta_type))),
                expected
            );
        }
        assert_eq!(
            classify_provider(AppKind::Codex, &provider(None)),
            ProviderType::Codex
        );

        let mut openrouter = provider(None);
        openrouter.settings_config =
            json!({"env": {"OPENAI_BASE_URL": "https://openrouter.ai/api/v1"}});
        assert_eq!(
            classify_provider(AppKind::Codex, &openrouter),
            ProviderType::OpenRouter
        );

        let mut deepseek = provider(None);
        deepseek.settings_config = json!({"env": {"OPENAI_BASE_URL": "https://api.deepseek.com"}});
        assert_eq!(
            classify_provider(AppKind::Codex, &deepseek),
            ProviderType::DeepSeekApi
        );

        let mut copilot = provider(None);
        copilot.settings_config =
            json!({"env": {"OPENAI_BASE_URL": "https://api.githubcopilot.com"}});
        assert_eq!(
            classify_provider(AppKind::Codex, &copilot),
            ProviderType::GitHubCopilot
        );

        let mut nvidia = provider(None);
        nvidia.settings_config = json!({
            "config": "model_provider = \"custom\"\nmodel = \"moonshotai/kimi-k2.5\"\n\n[model_providers.custom]\nname = \"nvidia\"\nbase_url = \"https://integrate.api.nvidia.com/v1\"\n"
        });
        assert_eq!(
            classify_provider(AppKind::Codex, &nvidia),
            ProviderType::Nvidia
        );
    }

    #[test]
    fn classifies_gemini_meta_and_oauth_keys() {
        assert_eq!(
            classify_provider(AppKind::Gemini, &provider(Some("antigravity_oauth"))),
            ProviderType::AntigravityOAuth
        );
        assert_eq!(
            classify_provider(AppKind::Gemini, &provider(Some("agy_oauth"))),
            ProviderType::AgyOAuth
        );
        assert_eq!(
            classify_provider(AppKind::Gemini, &provider(Some("google_gemini_oauth"))),
            ProviderType::GeminiCli
        );
        let cases = [
            ("claude", ProviderType::Claude),
            ("claude_auth", ProviderType::ClaudeAuth),
            ("claude_oauth", ProviderType::ClaudeOAuth),
            ("codex", ProviderType::Codex),
            ("codex_oauth", ProviderType::CodexOAuth),
            ("gemini", ProviderType::Gemini),
            ("gemini_cli", ProviderType::GeminiCli),
            ("openrouter", ProviderType::OpenRouter),
            ("github_copilot", ProviderType::GitHubCopilot),
            ("cursor_oauth", ProviderType::CursorOAuth),
            ("cursor_apikey", ProviderType::CursorApiKey),
            ("nvidia", ProviderType::Nvidia),
            ("deepseek_api", ProviderType::DeepSeekApi),
        ];
        for (meta_type, expected) in cases {
            assert_eq!(
                classify_provider(AppKind::Gemini, &provider(Some(meta_type))),
                expected
            );
        }

        let mut oauth = provider(None);
        oauth.settings_config = json!({"env": {"GEMINI_API_KEY": "ya29.token"}});
        assert_eq!(
            classify_provider(AppKind::Gemini, &oauth),
            ProviderType::GeminiCli
        );

        let mut openrouter = provider(None);
        openrouter.settings_config =
            json!({"env": {"GOOGLE_GEMINI_BASE_URL": "https://openrouter.ai/api"}});
        assert_eq!(
            classify_provider(AppKind::Gemini, &openrouter),
            ProviderType::OpenRouter
        );
        let mut copilot = provider(None);
        copilot.settings_config =
            json!({"env": {"GEMINI_BASE_URL": "https://api.githubcopilot.com"}});
        assert_eq!(
            classify_provider(AppKind::Gemini, &copilot),
            ProviderType::GitHubCopilot
        );
        assert_eq!(
            classify_provider(AppKind::Gemini, &provider(None)),
            ProviderType::Gemini
        );
    }

    #[test]
    fn classifies_claude_gemini_native() {
        let mut gemini_native = provider(None);
        gemini_native.meta = Some(ProviderMeta {
            api_format: Some("gemini_native".to_string()),
            ..ProviderMeta::default()
        });
        gemini_native.settings_config = json!({"env": {"GEMINI_API_KEY": "plain-key"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &gemini_native),
            ProviderType::Gemini
        );

        gemini_native.settings_config = json!({"env": {"GEMINI_API_KEY": "ya29.token"}});
        assert_eq!(
            classify_provider(AppKind::Claude, &gemini_native),
            ProviderType::GeminiCli
        );
    }
}
