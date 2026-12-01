#![allow(dead_code)]

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::cursor_client_contract::{
    cursor_membership_label, DASHBOARD_ORIGIN, DASHBOARD_REFERER, DASHBOARD_USER_AGENT,
    DEFAULT_DASHBOARD_PROFILE_URL,
};
use crate::domain::accounts::claude_subscription::{
    resolve_claude_subscription, ClaudeSubscriptionCandidate, ClaudeSubscriptionResolution,
    ClaudeSubscriptionSource,
};
use crate::domain::accounts::cursor_import::{
    cursor_account_id_from_stable_subject, cursor_workos_user_id_from_access_token,
    normalize_cursor_access_token,
};
use crate::domain::accounts::grok_subscription::canonical_grok_subscription_level;
use crate::domain::accounts::store::{
    Account, AccountQuota, AccountQuotaTier, AccountRefreshUpdate, UpsertAccountInput,
};
use crate::domain::providers::model::ProviderType;

const TOKEN_REFRESH_BUFFER_MS: i64 = 180_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthSupportStage {
    NativeRefreshProfile,
    FixtureReadyNativeDisabled,
    RequestShapeOnly,
    ManualImportOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthRequestBodyFormat {
    Form,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthAuthorizeFlow {
    AuthorizationCode,
    AuthorizationCodePkce,
    CursorDeepControl,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthProfileStrategy {
    JwtClaims,
    TokenResponseAccount,
    UserInfoEndpoint,
    ProviderSpecific,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthQuotaStrategy {
    ProviderSnapshot,
    UserInfoEndpoint,
    ProviderSpecific,
    NotAvailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthRefreshCapability {
    #[serde(rename = "oauth_request")]
    OAuthRequest,
    ProviderDynamic,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthQuotaCapability {
    LiveRefresh,
    ImportedSnapshot,
    CachedOnly,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthProviderSpec {
    pub provider_type: ProviderType,
    pub stage: OAuthSupportStage,
    pub authorize_url: Option<&'static str>,
    pub authorize_flow: OAuthAuthorizeFlow,
    pub authorize_scope: Option<&'static str>,
    pub token_urls: &'static [&'static str],
    pub token_body_format: OAuthRequestBodyFormat,
    pub client_id: Option<&'static str>,
    pub client_id_env: Option<&'static str>,
    pub client_secret: Option<&'static str>,
    pub client_secret_env: Option<&'static str>,
    pub refresh_scope: Option<&'static str>,
    pub user_agent: Option<&'static str>,
    pub profile_url: Option<&'static str>,
    pub profile_strategy: OAuthProfileStrategy,
    pub quota_strategy: OAuthQuotaStrategy,
    pub refresh_capability: OAuthRefreshCapability,
    pub quota_capability: OAuthQuotaCapability,
}

impl OAuthProviderSpec {
    pub fn server_native_refresh_enabled(self) -> bool {
        matches!(self.stage, OAuthSupportStage::NativeRefreshProfile)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthHttpRequest {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
    pub body_format: OAuthRequestBodyFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthErrorKind {
    AuthorizationPending,
    AccessDenied,
    InvalidGrant,
    ExpiredToken,
    MissingCredential,
    RateLimited,
    ProviderRejected,
    Network,
    Parse,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthErrorClassification {
    pub kind: OAuthErrorKind,
    pub retryable: bool,
    pub refresh_token_may_have_rotated: bool,
    pub immediate_relogin: bool,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokenResponse {
    #[serde(alias = "api_key")]
    #[serde(alias = "apiKey")]
    #[serde(alias = "access_token")]
    pub access_token: String,
    #[serde(default)]
    #[serde(alias = "refresh_token")]
    pub refresh_token: Option<String>,
    #[serde(default)]
    #[serde(alias = "id_token")]
    pub id_token: Option<String>,
    #[serde(default)]
    #[serde(alias = "token_type")]
    pub token_type: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    #[serde(alias = "expires_in")]
    pub expires_in: Option<i64>,
    #[serde(flatten)]
    pub extra: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthIdentity {
    pub account_id: Option<String>,
    pub subject: Option<String>,
    pub email: Option<String>,
    pub plan_type: Option<String>,
    pub subscription_expires_at: Option<String>,
    pub poid: Option<String>,
    pub organizations: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeCredentialCapability {
    RefreshableOAuth,
    AccessOnlySetupToken,
}

impl ClaudeCredentialCapability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RefreshableOAuth => "refreshable_oauth",
            Self::AccessOnlySetupToken => "access_only_setup_token",
        }
    }
}

/// Returns whether a Claude token scope is explicitly inference-only.
///
/// This decision is shared by login enrichment and credential persistence so
/// setup-token/access-only credentials never have to call profile endpoints
/// they are not authorized to use.
pub fn claude_scope_is_inference_only(scope: Option<&str>) -> bool {
    let scopes = scope.map(split_scopes).unwrap_or_default();
    !scopes.is_empty()
        && scopes.iter().any(|scope| scope == "user:inference")
        && !scopes
            .iter()
            .any(|scope| matches!(scope.as_str(), "user:profile" | "user:office"))
}

pub fn claude_setup_token_enabled() -> bool {
    let Ok(value) = std::env::var("TOKENSWITCH_CLAUDE_SETUP_TOKEN") else {
        return true;
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "enabled" => true,
        "0" | "false" | "no" | "off" | "disabled" => false,
        _ => true,
    }
}

fn stable_claude_setup_token_account_id(access_token: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:claude-setup-token:v1\0");
    digest.update(access_token.as_bytes());
    format!("claude-setup-{}", hex::encode(&digest.finalize()[..12]))
}

pub fn set_claude_credential_capability(
    profile: &mut Option<Value>,
    capability: ClaudeCredentialCapability,
) {
    let value = profile.get_or_insert_with(|| json!({}));
    if !value.is_object() {
        *value = json!({});
    }
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "credentialCapability".to_string(),
            Value::String(capability.as_str().to_string()),
        );
        object.insert(
            "profileEnrichment".to_string(),
            Value::String(
                if capability == ClaudeCredentialCapability::AccessOnlySetupToken {
                    "fail_soft"
                } else {
                    "supported"
                }
                .to_string(),
            ),
        );
    }
}

pub fn claude_credential_capability_from_profile(
    profile: Option<&Value>,
) -> Option<ClaudeCredentialCapability> {
    match profile?.get("credentialCapability")?.as_str()? {
        "refreshable_oauth" => Some(ClaudeCredentialCapability::RefreshableOAuth),
        "access_only_setup_token" => Some(ClaudeCredentialCapability::AccessOnlySetupToken),
        _ => None,
    }
}

static CODEX_TOKEN_URLS: &[&str] = &["https://auth.openai.com/oauth/token"];
static CODEX_AUTHORIZE_URL: &str = "https://auth.openai.com/oauth/authorize";
pub const CODEX_CLI_REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
static CODEX_AUTHORIZE_SCOPE: &str = "openid profile email offline_access";
static CODEX_OAUTH_ORIGINATOR: &str = "codex_cli_rs";
static CLAUDE_TOKEN_URLS: &[&str] = &[CLAUDE_PLATFORM_TOKEN_URL, CLAUDE_API_TOKEN_URL];
static CLAUDE_AUTHORIZE_URL: &str = "https://claude.ai/oauth/authorize";
pub const CLAUDE_WEB_PASTE_REDIRECT_URI: &str = "https://platform.claude.com/oauth/code/callback";
pub const CLAUDE_API_TOKEN_URL: &str = "https://api.anthropic.com/v1/oauth/token";
pub const CLAUDE_PLATFORM_TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
static GOOGLE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
static CURSOR_TOKEN_URLS: &[&str] = &["https://api2.cursor.sh/auth/exchange_user_api_key"];
static CURSOR_AUTHORIZE_URL: &str = "https://cursor.com/loginDeepControl";
static CURSOR_POLL_URL: &str = "https://api2.cursor.sh/auth/poll";
static ANTIGRAVITY_TOKEN_URLS: &[&str] = &["https://oauth2.googleapis.com/token"];
static ANTIGRAVITY_AUTHORIZE_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs";
static AGY_AUTHORIZE_SCOPE: &str = "openid https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs https://www.googleapis.com/auth/aicode";
static XAI_TOKEN_URLS: &[&str] = &["https://auth.x.ai/oauth2/token"];
static XAI_AUTHORIZE_URL: &str = "https://auth.x.ai/oauth2/authorize";
static XAI_AUTHORIZE_SCOPE: &str =
    "openid profile email offline_access grok-cli:access api:access conversations:read conversations:write workspaces:read workspaces:write";
pub const XAI_LOOPBACK_REDIRECT_URI: &str = "http://127.0.0.1:56121/callback";
static KIMI_TOKEN_URLS: &[&str] = &[crate::domain::kimi_cli::KIMI_TOKEN_URL];

pub fn claude_oauth_token_urls_for_redirect(redirect_uri: &str) -> Vec<&'static str> {
    let _ = redirect_uri;
    vec![CLAUDE_PLATFORM_TOKEN_URL, CLAUDE_API_TOKEN_URL]
}

pub fn claude_oauth_user_agent_for_token_url(token_url: &str) -> String {
    let _ = token_url;
    crate::domain::claude_cli::claude_axios_user_agent()
}

pub fn parse_claude_authorization_code_input(
    raw_code: &str,
    expected_state: &str,
) -> Result<(String, String), OAuthErrorClassification> {
    let trimmed = raw_code.trim();
    if trimmed.is_empty() {
        return Err(OAuthErrorClassification {
            kind: OAuthErrorKind::Unsupported,
            message: "authorization code is empty; paste the full code from platform.claude.com"
                .to_string(),
            retryable: false,
            refresh_token_may_have_rotated: false,
            immediate_relogin: false,
        });
    }

    let (code, state_from_code) = match trimmed.split_once('#') {
        Some((code, state)) => (code.trim(), Some(state.trim())),
        None => (trimmed, None),
    };

    if code.is_empty() {
        return Err(OAuthErrorClassification {
            kind: OAuthErrorKind::Unsupported,
            message: "authorization code format is invalid: missing code segment".to_string(),
            retryable: false,
            refresh_token_may_have_rotated: false,
            immediate_relogin: false,
        });
    }

    let token_state = match state_from_code {
        Some("") => expected_state.to_string(),
        Some(state) => {
            if state != expected_state {
                return Err(OAuthErrorClassification {
                    kind: OAuthErrorKind::Unsupported,
                    message: format!("state mismatch: expected {expected_state}, received {state}"),
                    retryable: false,
                    refresh_token_may_have_rotated: false,
                    immediate_relogin: false,
                });
            }
            state.to_string()
        }
        None => expected_state.to_string(),
    };

    Ok((code.to_string(), token_state))
}

pub fn parse_grok_authorization_code_input(
    raw_input: &str,
    expected_state: &str,
) -> Result<(String, String), OAuthErrorClassification> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err(OAuthErrorClassification {
            kind: OAuthErrorKind::Unsupported,
            message: "Grok authorization input is empty; paste the full callback URL, query string, or code".to_string(),
            retryable: false,
            refresh_token_may_have_rotated: false,
            immediate_relogin: false,
        });
    }

    let parsed = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        reqwest::Url::parse(trimmed).ok()
    } else if trimmed.starts_with('?') || trimmed.contains("code=") {
        reqwest::Url::parse(&format!(
            "http://127.0.0.1/callback?{}",
            trimmed.trim_start_matches('?')
        ))
        .ok()
    } else {
        None
    };

    let (code, state_from_input) = if let Some(url) = parsed {
        let mut code = None;
        let mut state = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "code" => code = Some(value.into_owned()),
                "state" => state = Some(value.into_owned()),
                _ => {}
            }
        }
        let code = code
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| OAuthErrorClassification {
                kind: OAuthErrorKind::Unsupported,
                message: "Grok callback URL/query is missing code".to_string(),
                retryable: false,
                refresh_token_may_have_rotated: false,
                immediate_relogin: false,
            })?;
        (code, state)
    } else {
        (trimmed.to_string(), None)
    };

    if let Some(state) = state_from_input
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        if state != expected_state {
            return Err(OAuthErrorClassification {
                kind: OAuthErrorKind::Unsupported,
                message: "Grok callback state does not match the login session".to_string(),
                retryable: false,
                refresh_token_may_have_rotated: false,
                immediate_relogin: false,
            });
        }
    }

    let token_state = state_from_input
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| expected_state.to_string());
    Ok((code, token_state))
}

fn set_oauth_user_agent(
    headers: &mut Vec<(String, String)>,
    provider_type: ProviderType,
    token_url: &str,
    default_user_agent: Option<&str>,
) {
    if provider_type == ProviderType::CodexOAuth {
        apply_codex_auth_identity(headers);
        return;
    }
    let user_agent = if provider_type == ProviderType::ClaudeOAuth {
        claude_oauth_user_agent_for_token_url(token_url)
    } else {
        default_user_agent
            .unwrap_or("tokenswitch-client-oauth")
            .to_string()
    };
    if let Some(entry) = headers
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
    {
        entry.1 = user_agent.clone();
    } else {
        headers.push(("User-Agent".to_string(), user_agent));
    }
}

fn apply_codex_auth_identity(headers: &mut Vec<(String, String)>) {
    let (originator, user_agent) = crate::codex_identity::canonical_auth_identity();
    upsert_owned_header(headers, "User-Agent", user_agent);
    upsert_owned_header(headers, "originator", originator);
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("version"));
}

fn upsert_owned_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    if let Some(entry) = headers
        .iter_mut()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
    {
        entry.1 = value;
    } else {
        headers.push((name.to_string(), value));
    }
}

fn validate_oauth_endpoint_url(
    provider_type: ProviderType,
    url: &str,
) -> Result<(), OAuthErrorClassification> {
    if provider_type != ProviderType::GrokOAuth {
        return Ok(());
    }
    let parsed = reqwest::Url::parse(url).map_err(|error| OAuthErrorClassification {
        kind: OAuthErrorKind::Unsupported,
        retryable: false,
        refresh_token_may_have_rotated: false,
        immediate_relogin: false,
        message: format!("invalid xAI OAuth endpoint URL: {error}"),
    })?;
    #[cfg(test)]
    if parsed.scheme() == "http"
        && parsed
            .host_str()
            .and_then(|host| host.parse::<std::net::IpAddr>().ok())
            .is_some_and(|address| address.is_loopback())
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.fragment().is_none()
    {
        return Ok(());
    }
    let allowed = std::iter::once(XAI_AUTHORIZE_URL).chain(XAI_TOKEN_URLS.iter().copied());
    if allowed
        .filter_map(|value| reqwest::Url::parse(value).ok())
        .any(|allowed| parsed == allowed)
    {
        return Ok(());
    }
    Err(OAuthErrorClassification {
        kind: OAuthErrorKind::Unsupported,
        retryable: false,
        refresh_token_may_have_rotated: false,
        immediate_relogin: false,
        message: format!("xAI OAuth endpoint is not allowed: {url}"),
    })
}

fn grok_authorize_url() -> String {
    #[cfg(test)]
    if let Some(value) = std::env::var("TOKENSWITCH_CLIENT_XAI_AUTHORIZE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        return value;
    }
    XAI_AUTHORIZE_URL.to_string()
}

fn grok_token_url(default: &'static str) -> String {
    #[cfg(test)]
    if let Some(value) = std::env::var("TOKENSWITCH_CLIENT_XAI_TOKEN_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        return value;
    }
    default.to_string()
}

pub fn grok_oauth_token_url() -> Result<String, OAuthErrorClassification> {
    let url = grok_token_url(XAI_TOKEN_URLS[0]);
    validate_oauth_endpoint_url(ProviderType::GrokOAuth, &url)?;
    Ok(url)
}

/// OAuth quota UI hooks key accounts by this label (see `managed_auth_provider_label`).
pub fn oauth_quota_auth_provider_label(provider_type: ProviderType) -> &'static str {
    match provider_type {
        ProviderType::GeminiCli => "google_gemini_oauth",
        ProviderType::GitHubCopilot => "github_copilot",
        ProviderType::CodexOAuth => "codex_oauth",
        ProviderType::ClaudeOAuth => "claude_oauth",
        ProviderType::AntigravityOAuth => "antigravity_oauth",
        ProviderType::AgyOAuth => "agy_oauth",
        ProviderType::GrokOAuth => "grok_oauth",
        ProviderType::CursorOAuth => "cursor_oauth",
        ProviderType::CursorApiKey => "cursor_apikey",
        ProviderType::KiroOAuth => "kiro_oauth",
        ProviderType::AmazonQOAuth => "amazon_q_oauth",
        ProviderType::KimiCode => "kimi_code",
        ProviderType::OllamaCloud => "ollama_cloud",
        other => other.as_str(),
    }
}

pub fn oauth_provider_spec(provider_type: ProviderType) -> Option<OAuthProviderSpec> {
    match provider_type {
        ProviderType::CodexOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: Some(CODEX_AUTHORIZE_URL),
            authorize_flow: OAuthAuthorizeFlow::AuthorizationCodePkce,
            authorize_scope: Some(CODEX_AUTHORIZE_SCOPE),
            token_urls: CODEX_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Form,
            client_id: Some("app_EMoamEEZ73f0CkXaXp7hrann"),
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: Some("openid profile email"),
            user_agent: None,
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::JwtClaims,
            quota_strategy: OAuthQuotaStrategy::ProviderSnapshot,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::ClaudeOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: Some(CLAUDE_AUTHORIZE_URL),
            authorize_flow: OAuthAuthorizeFlow::AuthorizationCodePkce,
            authorize_scope: Some(
                "user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload",
            ),
            token_urls: CLAUDE_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: Some("9d1c250a-e61b-44d9-88ed-5944d1962f5e"),
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: Some(
                "user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload",
            ),
            user_agent: Some("tokenswitch-client-claude-oauth"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::TokenResponseAccount,
            quota_strategy: OAuthQuotaStrategy::ProviderSnapshot,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::GeminiCli => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::ManualImportOnly,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Form,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: None,
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::None,
            quota_strategy: OAuthQuotaStrategy::NotAvailable,
            refresh_capability: OAuthRefreshCapability::Unavailable,
            quota_capability: OAuthQuotaCapability::CachedOnly,
        }),
        ProviderType::CursorOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: Some(CURSOR_AUTHORIZE_URL),
            authorize_flow: OAuthAuthorizeFlow::CursorDeepControl,
            authorize_scope: None,
            token_urls: CURSOR_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: Some("KbZUR41cY7W6zRSdpSUJ7I7mLYBKOCmB"),
            client_id_env: Some("TOKENSWITCH_CLIENT_CURSOR_CLIENT_ID"),
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some(DASHBOARD_USER_AGENT),
            profile_url: Some("https://cursor.com/api/auth/me"),
            profile_strategy: OAuthProfileStrategy::UserInfoEndpoint,
            quota_strategy: OAuthQuotaStrategy::ProviderSnapshot,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::ImportedSnapshot,
        }),
        ProviderType::AntigravityOAuth | ProviderType::AgyOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: Some(GOOGLE_AUTHORIZE_URL),
            authorize_flow: if provider_type == ProviderType::AgyOAuth { OAuthAuthorizeFlow::AuthorizationCodePkce } else { OAuthAuthorizeFlow::AuthorizationCode },
            authorize_scope: Some(if provider_type == ProviderType::AgyOAuth { AGY_AUTHORIZE_SCOPE } else { ANTIGRAVITY_AUTHORIZE_SCOPE }),
            token_urls: ANTIGRAVITY_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Form,
            client_id: None,
            client_id_env: Some(if provider_type == ProviderType::AgyOAuth { "TOKENSWITCH_CLIENT_AGY_CLIENT_ID" } else { "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID" }),
            client_secret: None,
            client_secret_env: Some(if provider_type == ProviderType::AgyOAuth { "TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET" } else { "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET" }),
            refresh_scope: if provider_type == ProviderType::AgyOAuth { None } else { Some("https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile") },
            user_agent: Some(if provider_type == ProviderType::AgyOAuth { "tokenswitch-client-agy-oauth" } else { "tokenswitch-client-antigravity-oauth" }),
            profile_url: Some("https://www.googleapis.com/oauth2/v1/userinfo"),
            profile_strategy: OAuthProfileStrategy::UserInfoEndpoint,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::GrokOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: Some(XAI_AUTHORIZE_URL),
            authorize_flow: OAuthAuthorizeFlow::AuthorizationCodePkce,
            authorize_scope: Some(XAI_AUTHORIZE_SCOPE),
            token_urls: XAI_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Form,
            client_id: Some("b1a00492-073a-47ea-816f-4c329264a828"),
            client_id_env: Some("TOKENSWITCH_CLIENT_XAI_CLIENT_ID"),
            client_secret: None,
            client_secret_env: None,
            refresh_scope: Some(XAI_AUTHORIZE_SCOPE),
            user_agent: Some("tokenswitch-client-grok-oauth"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::JwtClaims,
            quota_strategy: OAuthQuotaStrategy::ProviderSnapshot,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::KimiCode => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: KIMI_TOKEN_URLS,
            token_body_format: OAuthRequestBodyFormat::Form,
            client_id: Some(crate::domain::kimi_cli::KIMI_CLIENT_ID),
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some(crate::domain::kimi_cli::KIMI_USER_AGENT),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::OAuthRequest,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::KiroOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("tokenswitch-client-kiro-oauth"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::AmazonQOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("AmazonQ-For-CLI"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::GitHubCopilot => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("tokenswitch-client-github-copilot"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            // The GitHub OAuth token is the long-lived credential. Refreshing
            // Copilot means exchanging it for a short-lived, account-bound
            // data-plane token, not sending that sub-token to a generic OAuth
            // refresh endpoint.
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::QoderCosy => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("tokenswitch-client-qoder-cosy"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::CodeBuddyOAuth | ProviderType::WorkBuddyOAuth => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("tokenswitch-client-codebuddy"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::TraeSolo | ProviderType::TraeRaw | ProviderType::TraeIntl => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::NativeRefreshProfile,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: Some("tokenswitch-client-trae-solo"),
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: OAuthQuotaStrategy::ProviderSpecific,
            refresh_capability: OAuthRefreshCapability::ProviderDynamic,
            quota_capability: OAuthQuotaCapability::LiveRefresh,
        }),
        ProviderType::DeepSeekAccount
        | ProviderType::CursorApiKey
        | ProviderType::OllamaCloud
        | ProviderType::AwsBedrock
        | ProviderType::Nvidia
        | ProviderType::DeepSeekApi => Some(OAuthProviderSpec {
            provider_type,
            stage: OAuthSupportStage::ManualImportOnly,
            authorize_url: None,
            authorize_flow: OAuthAuthorizeFlow::Unsupported,
            authorize_scope: None,
            token_urls: &[],
            token_body_format: OAuthRequestBodyFormat::Json,
            client_id: None,
            client_id_env: None,
            client_secret: None,
            client_secret_env: None,
            refresh_scope: None,
            user_agent: None,
            profile_url: None,
            profile_strategy: OAuthProfileStrategy::ProviderSpecific,
            quota_strategy: if provider_type == ProviderType::OllamaCloud {
                OAuthQuotaStrategy::ProviderSpecific
            } else {
                OAuthQuotaStrategy::ProviderSnapshot
            },
            refresh_capability: OAuthRefreshCapability::Unavailable,
            quota_capability: match provider_type {
                ProviderType::CursorApiKey => OAuthQuotaCapability::ImportedSnapshot,
                ProviderType::OllamaCloud => OAuthQuotaCapability::LiveRefresh,
                ProviderType::DeepSeekAccount
                | ProviderType::AwsBedrock
                | ProviderType::Nvidia
                | ProviderType::DeepSeekApi => OAuthQuotaCapability::CachedOnly,
                _ => unreachable!("manual account provider group is exhaustive"),
            },
        }),
        _ => None,
    }
}

pub fn oauth_specs() -> Vec<OAuthProviderSpec> {
    [
        ProviderType::CodexOAuth,
        ProviderType::ClaudeOAuth,
        ProviderType::GeminiCli,
        ProviderType::CursorOAuth,
        ProviderType::GitHubCopilot,
        ProviderType::DeepSeekAccount,
        ProviderType::KiroOAuth,
        ProviderType::AmazonQOAuth,
        ProviderType::KimiCode,
        ProviderType::QoderCosy,
        ProviderType::CodeBuddyOAuth,
        ProviderType::WorkBuddyOAuth,
        ProviderType::TraeSolo,
        ProviderType::TraeRaw,
        ProviderType::TraeIntl,
        ProviderType::CursorApiKey,
        ProviderType::AntigravityOAuth,
        ProviderType::AgyOAuth,
        ProviderType::OllamaCloud,
        ProviderType::AwsBedrock,
        ProviderType::Nvidia,
        ProviderType::DeepSeekApi,
        ProviderType::GrokOAuth,
    ]
    .into_iter()
    .filter_map(oauth_provider_spec)
    .collect()
}

pub fn provider_login_request_shape_available(provider_type: ProviderType) -> bool {
    oauth_provider_spec(provider_type).is_some_and(|spec| {
        spec.authorize_url.is_some()
            && !matches!(spec.authorize_flow, OAuthAuthorizeFlow::Unsupported)
    })
}

pub fn provider_token_exchange_available(provider_type: ProviderType) -> bool {
    matches!(
        provider_type,
        ProviderType::CodexOAuth
            | ProviderType::ClaudeOAuth
            | ProviderType::CursorOAuth
            | ProviderType::AntigravityOAuth
            | ProviderType::AgyOAuth
            | ProviderType::GrokOAuth
    )
}

pub fn build_authorize_url(
    provider_type: ProviderType,
    redirect_uri: Option<&str>,
    code_challenge: Option<&str>,
    state: &str,
) -> Result<String, OAuthErrorClassification> {
    let spec = oauth_provider_spec(provider_type).ok_or_else(|| unsupported(provider_type))?;
    let authorize_url = spec
        .authorize_url
        .ok_or_else(|| unsupported_login(provider_type))?;
    let authorize_url_owned;
    let authorize_url = if provider_type == ProviderType::GrokOAuth {
        authorize_url_owned = grok_authorize_url();
        authorize_url_owned.as_str()
    } else {
        authorize_url
    };
    validate_oauth_endpoint_url(provider_type, authorize_url)?;
    let client_id = resolve_spec_client_id(&spec)?;

    match spec.authorize_flow {
        OAuthAuthorizeFlow::AuthorizationCodePkce => {
            let redirect_uri = redirect_uri
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| missing_credential("redirect_uri is required"))?;
            let code_challenge = code_challenge
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| missing_credential("code_challenge is required"))?;
            let scope = spec.authorize_scope.unwrap_or_default();
            let mut params = vec![
                ("response_type", "code".to_string()),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri.to_string()),
                ("scope", scope.to_string()),
                ("code_challenge", code_challenge.to_string()),
                ("code_challenge_method", "S256".to_string()),
                ("state", state.to_string()),
            ];
            match provider_type {
                ProviderType::CodexOAuth => {
                    params.push(("id_token_add_organizations", "true".to_string()));
                    params.push(("codex_cli_simplified_flow", "true".to_string()));
                    params.push(("prompt", "login".to_string()));
                    params.push(("originator", CODEX_OAUTH_ORIGINATOR.to_string()));
                }
                ProviderType::ClaudeOAuth => {
                    params.insert(0, ("code", "true".to_string()));
                    params.push(("prompt", "login".to_string()));
                }
                ProviderType::GrokOAuth => {
                    params.push(("plan", "generic".to_string()));
                    params.push(("referrer", "tokenswitch-client".to_string()));
                    params.push(("nonce", state.to_string()));
                }
                ProviderType::AgyOAuth => {
                    params.push(("access_type", "offline".to_string()));
                    params.push(("prompt", "consent".to_string()));
                }
                _ => {}
            }
            Ok(format!("{authorize_url}?{}", query_string(&params)))
        }
        OAuthAuthorizeFlow::AuthorizationCode => {
            let redirect_uri = redirect_uri
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| missing_credential("redirect_uri is required"))?;
            let scope = spec
                .authorize_scope
                .or(spec.refresh_scope)
                .unwrap_or_default();
            let params = vec![
                ("client_id", client_id),
                ("redirect_uri", redirect_uri.to_string()),
                ("response_type", "code".to_string()),
                ("scope", scope.to_string()),
                ("access_type", "offline".to_string()),
                ("prompt", "consent".to_string()),
                ("state", state.to_string()),
            ];
            Ok(format!("{authorize_url}?{}", query_string(&params)))
        }
        OAuthAuthorizeFlow::CursorDeepControl => {
            let code_challenge = code_challenge
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| missing_credential("code_challenge is required"))?;
            let params = vec![
                ("challenge", code_challenge.to_string()),
                ("uuid", state.to_string()),
                ("mode", "login".to_string()),
                ("redirectTarget", "cli".to_string()),
            ];
            Ok(format!("{authorize_url}?{}", query_string(&params)))
        }
        OAuthAuthorizeFlow::Unsupported => Err(unsupported_login(provider_type)),
    }
}

pub fn build_authorization_code_request(
    provider_type: ProviderType,
    code: &str,
    redirect_uri: &str,
    code_verifier: Option<&str>,
    state: &str,
) -> Result<OAuthHttpRequest, OAuthErrorClassification> {
    let spec = oauth_provider_spec(provider_type).ok_or_else(|| unsupported(provider_type))?;
    if !matches!(
        spec.authorize_flow,
        OAuthAuthorizeFlow::AuthorizationCode | OAuthAuthorizeFlow::AuthorizationCodePkce
    ) {
        return Err(unsupported_login(provider_type));
    }
    if spec.authorize_flow == OAuthAuthorizeFlow::AuthorizationCodePkce
        && code_verifier.is_none_or(|value| value.trim().is_empty())
    {
        return Err(missing_credential("code_verifier is required for PKCE"));
    }
    let token_url_owned;
    let token_url = if provider_type == ProviderType::ClaudeOAuth {
        claude_oauth_token_urls_for_redirect(redirect_uri)[0]
    } else if provider_type == ProviderType::GrokOAuth {
        let default = spec
            .token_urls
            .first()
            .copied()
            .ok_or_else(|| unsupported(provider_type))?;
        token_url_owned = grok_token_url(default);
        token_url_owned.as_str()
    } else {
        spec.token_urls
            .first()
            .copied()
            .ok_or_else(|| unsupported(provider_type))?
    };
    validate_oauth_endpoint_url(provider_type, token_url)?;
    let client_id = resolve_spec_client_id(&spec)?;
    let client_secret = resolve_spec_client_secret(&spec);

    let mut headers = vec![
        (
            "Content-Type".to_string(),
            match spec.token_body_format {
                OAuthRequestBodyFormat::Form => "application/x-www-form-urlencoded".to_string(),
                OAuthRequestBodyFormat::Json => "application/json".to_string(),
            },
        ),
        (
            "Accept".to_string(),
            "application/json, text/plain, */*".to_string(),
        ),
    ];
    set_oauth_user_agent(&mut headers, provider_type, token_url, spec.user_agent);
    let mut body = json!({
        "grant_type": "authorization_code",
        "code": code,
        "redirect_uri": redirect_uri,
        "client_id": client_id,
    });
    if let Some(code_verifier) = code_verifier.filter(|value| !value.trim().is_empty()) {
        body["code_verifier"] = Value::String(code_verifier.to_string());
    }
    if let Some(client_secret) = client_secret {
        body["client_secret"] = Value::String(client_secret);
    }
    if provider_type == ProviderType::ClaudeOAuth {
        body["state"] = Value::String(state.to_string());
    }

    Ok(OAuthHttpRequest {
        method: "POST",
        url: token_url.to_string(),
        headers,
        body,
        body_format: spec.token_body_format,
    })
}

pub fn build_cursor_poll_request(
    state: &str,
    verifier: &str,
) -> Result<OAuthHttpRequest, OAuthErrorClassification> {
    let params = vec![
        ("uuid", state.to_string()),
        ("verifier", verifier.to_string()),
    ];
    Ok(OAuthHttpRequest {
        method: "GET",
        url: format!("{CURSOR_POLL_URL}?{}", query_string(&params)),
        headers: vec![
            (
                "Accept".to_string(),
                "application/json, text/plain, */*".to_string(),
            ),
            ("User-Agent".to_string(), DASHBOARD_USER_AGENT.to_string()),
        ],
        body: Value::Null,
        body_format: OAuthRequestBodyFormat::Json,
    })
}

pub fn token_expires_soon(account: &Account, now_ms: i64) -> bool {
    account
        .expires_at
        .is_some_and(|expires_at| expires_at.saturating_sub(now_ms) <= TOKEN_REFRESH_BUFFER_MS)
}

pub fn build_refresh_request(
    provider_type: ProviderType,
    account: &Account,
) -> Result<OAuthHttpRequest, OAuthErrorClassification> {
    let spec = oauth_provider_spec(provider_type).ok_or_else(|| unsupported(provider_type))?;
    let token_url_owned;
    let token_url = spec
        .token_urls
        .first()
        .copied()
        .ok_or_else(|| unsupported(provider_type))?;
    let token_url = if provider_type == ProviderType::GrokOAuth {
        token_url_owned = grok_token_url(token_url);
        token_url_owned.as_str()
    } else {
        token_url
    };
    build_refresh_request_for_token_url(provider_type, account, token_url)
}

pub fn build_refresh_request_for_token_url(
    provider_type: ProviderType,
    account: &Account,
    token_url: &str,
) -> Result<OAuthHttpRequest, OAuthErrorClassification> {
    if provider_type.is_retired() {
        return Err(missing_credential(
            "gemini_cli is retired; sign in to agy_oauth explicitly",
        ));
    }
    let spec = oauth_provider_spec(provider_type).ok_or_else(|| unsupported(provider_type))?;
    validate_oauth_endpoint_url(provider_type, token_url)?;
    let refresh_token = account
        .refresh_token
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| missing_credential("refresh token is required"))?;
    if provider_type == ProviderType::CursorOAuth {
        let mut headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            (
                "Authorization".to_string(),
                format!("Bearer {refresh_token}"),
            ),
        ];
        set_oauth_user_agent(&mut headers, provider_type, token_url, spec.user_agent);
        return Ok(OAuthHttpRequest {
            method: "POST",
            url: token_url.to_string(),
            headers,
            body: json!({}),
            body_format: OAuthRequestBodyFormat::Json,
        });
    }
    let client_id = resolve_client_id(&spec, account)?;
    let client_secret = resolve_client_secret(&spec, account)?;

    let mut headers = vec![(
        "Content-Type".to_string(),
        match spec.token_body_format {
            OAuthRequestBodyFormat::Form => "application/x-www-form-urlencoded".to_string(),
            OAuthRequestBodyFormat::Json => "application/json".to_string(),
        },
    )];
    set_oauth_user_agent(&mut headers, provider_type, token_url, spec.user_agent);
    if provider_type == ProviderType::KimiCode {
        let identity =
            crate::domain::kimi_cli::device_identity_from_profile(account.profile.as_ref())
                .ok_or_else(|| {
                    missing_credential(
                        "Kimi account-scoped device identity is required for refresh",
                    )
                })?;
        for (name, value) in identity.headers() {
            if let Some(entry) = headers
                .iter_mut()
                .find(|(candidate, _)| candidate.eq_ignore_ascii_case(&name))
            {
                entry.1 = value;
            } else {
                headers.push((name, value));
            }
        }
    }

    let mut body = json!({
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
    });
    if let Some(client_id) = client_id {
        body["client_id"] = Value::String(client_id);
    }
    if let Some(client_secret) = client_secret {
        body["client_secret"] = Value::String(client_secret);
    }
    if let Some(scope) = spec.refresh_scope {
        body["scope"] = Value::String(scope.to_string());
    }

    Ok(OAuthHttpRequest {
        method: "POST",
        url: token_url.to_string(),
        headers,
        body,
        body_format: spec.token_body_format,
    })
}

pub fn build_profile_request(
    provider_type: ProviderType,
    access_token: &str,
) -> Option<OAuthHttpRequest> {
    if provider_type == ProviderType::CursorOAuth {
        return None;
    }
    let spec = oauth_provider_spec(provider_type)?;
    let profile_url = spec.profile_url?;
    let mut headers = vec![
        (
            "Authorization".to_string(),
            format!("Bearer {}", access_token.trim()),
        ),
        (
            "Accept".to_string(),
            "application/json, text/plain, */*".to_string(),
        ),
    ];
    if let Some(user_agent) = spec.user_agent {
        headers.push(("User-Agent".to_string(), user_agent.to_string()));
    }
    Some(OAuthHttpRequest {
        method: "GET",
        url: profile_url.to_string(),
        headers,
        body: Value::Null,
        body_format: OAuthRequestBodyFormat::Json,
    })
}

pub fn build_cursor_profile_request(
    access_token: &str,
    workos_user_id: &str,
) -> Option<OAuthHttpRequest> {
    let access_token = access_token.trim();
    let workos_user_id = workos_user_id.trim();
    if access_token.is_empty() || workos_user_id.is_empty() {
        return None;
    }
    Some(OAuthHttpRequest {
        method: "GET",
        url: DEFAULT_DASHBOARD_PROFILE_URL.to_string(),
        headers: vec![
            (
                "Cookie".to_string(),
                format!("WorkosCursorSessionToken={workos_user_id}::{access_token}"),
            ),
            ("Origin".to_string(), DASHBOARD_ORIGIN.to_string()),
            ("Referer".to_string(), DASHBOARD_REFERER.to_string()),
            (
                "Accept".to_string(),
                "application/json, text/plain, */*".to_string(),
            ),
            ("User-Agent".to_string(), DASHBOARD_USER_AGENT.to_string()),
        ],
        body: Value::Null,
        body_format: OAuthRequestBodyFormat::Json,
    })
}

pub fn refresh_update_from_token_response(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
    raw: Value,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> AccountRefreshUpdate {
    // OpenAI identity is populated only by callers that completed JWKS
    // verification. Token material still needs to be persisted here.
    let mut identity = if matches!(
        provider_type,
        ProviderType::CodexOAuth | ProviderType::GrokOAuth
    ) {
        OAuthIdentity::default()
    } else {
        unverified_identity_from_token_response(provider_type, response)
    };
    if !matches!(
        provider_type,
        ProviderType::CodexOAuth | ProviderType::GrokOAuth
    ) && identity == OAuthIdentity::default()
    {
        identity = identity_from_provider_value(&raw).unwrap_or_default();
    }
    let quota = quota_from_provider_snapshot(provider_type, &raw);
    let quota_percent = quota
        .as_ref()
        .and_then(|quota| quota.tiers.first())
        .and_then(|tier| tier.utilization)
        .map(|utilization| utilization * 100.0);
    let access_token = if provider_type == ProviderType::CursorOAuth {
        normalize_cursor_access_token(&response.access_token).to_string()
    } else {
        response.access_token.clone()
    };
    AccountRefreshUpdate {
        email: identity.email.clone(),
        access_token: Some(access_token),
        refresh_token: response.refresh_token.clone(),
        id_token: response.id_token.clone(),
        token_type: response.token_type.clone(),
        scopes: response.scope.as_deref().map(split_scopes),
        profile: profile_value(provider_type, &identity, &raw),
        raw: Some(raw),
        subscription_level: identity.plan_type.clone(),
        quota_percent,
        quota,
        quota_refreshed_at: quota_percent.map(|_| now_ms),
        quota_next_refresh_at: quota_percent
            .map(|_| now_ms.saturating_add(quota_refresh_interval_ms)),
        expires_at: response
            .expires_in
            .map(|seconds| now_ms.saturating_add(seconds.saturating_mul(1000)))
            .or_else(|| {
                (provider_type == ProviderType::CursorOAuth)
                    .then(|| cursor_token_expiry_ms(&response.access_token))
                    .flatten()
            }),
        ..Default::default()
    }
}

pub fn merge_account_refresh_raw(existing: Option<&Value>, refreshed: Value) -> Value {
    let Some(existing) = existing.and_then(Value::as_object) else {
        return refreshed;
    };
    let refreshed = match refreshed {
        Value::Object(refreshed) => refreshed,
        other => return other,
    };

    let mut merged = existing.clone();
    for key in [
        "access_token",
        "accessToken",
        "refresh_token",
        "refreshToken",
        "id_token",
        "idToken",
        "token_type",
        "tokenType",
        "expires_in",
        "expiresIn",
        "scope",
    ] {
        merged.remove(key);
    }
    if merged.contains_key("token") {
        merged.insert("token".to_string(), Value::Object(refreshed.clone()));
    }
    merged.extend(refreshed);
    Value::Object(merged)
}

pub fn refresh_update_from_verified_openai_token_response(
    response: &OAuthTokenResponse,
    raw: Value,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> AccountRefreshUpdate {
    let mut update = refresh_update_from_token_response(
        ProviderType::CodexOAuth,
        response,
        raw.clone(),
        now_ms,
        quota_refresh_interval_ms,
    );
    update.email = verified_identity.email.clone();
    update.subscription_level = verified_identity.plan_type.clone();
    update.profile = profile_value(ProviderType::CodexOAuth, verified_identity, &raw);
    update
}

pub fn enrich_refresh_update_with_verified_openai_identity(
    update: &mut AccountRefreshUpdate,
    raw: &Value,
    identity: &OAuthIdentity,
    canonical_claims: Value,
) {
    update.email = identity.email.clone();
    update.subscription_level = identity.plan_type.clone();
    update.profile = profile_value(ProviderType::CodexOAuth, identity, raw);
    crate::domain::accounts::store::set_verified_openai_claims(
        &mut update.profile,
        Some(canonical_claims),
    );
}

pub fn refresh_update_from_verified_grok_token_response(
    response: &OAuthTokenResponse,
    raw: Value,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> AccountRefreshUpdate {
    let mut update = refresh_update_from_token_response(
        ProviderType::GrokOAuth,
        response,
        raw.clone(),
        now_ms,
        quota_refresh_interval_ms,
    );
    update.email = verified_identity.email.clone();
    update.subscription_level = verified_identity.plan_type.clone();
    update.profile = profile_value(ProviderType::GrokOAuth, verified_identity, &raw);
    crate::domain::accounts::store::set_verified_grok_claims(
        &mut update.profile,
        Some(canonical_grok_claims(verified_identity)),
    );
    update
}

pub fn enrich_refresh_update_with_verified_grok_identity(
    update: &mut AccountRefreshUpdate,
    raw: &Value,
    identity: &OAuthIdentity,
    canonical_claims: Value,
) {
    update.email = identity.email.clone();
    update.subscription_level = identity.plan_type.clone();
    update.profile = profile_value(ProviderType::GrokOAuth, identity, raw);
    crate::domain::accounts::store::set_verified_grok_claims(
        &mut update.profile,
        Some(canonical_claims),
    );
}

pub fn refresh_update_from_profile_response(
    provider_type: ProviderType,
    raw: Value,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> AccountRefreshUpdate {
    let mut identity = identity_from_provider_value(&raw).unwrap_or_default();
    if provider_type == ProviderType::CursorOAuth {
        identity.plan_type = identity
            .plan_type
            .as_deref()
            .and_then(cursor_membership_label);
    }
    let claude_subscription = (provider_type == ProviderType::ClaudeOAuth)
        .then(|| claude_subscription_from_bootstrap_profile(&raw))
        .flatten();
    let quota = quota_from_provider_snapshot(provider_type, &raw);
    let quota_percent = quota
        .as_ref()
        .and_then(|quota| quota.tiers.first())
        .and_then(|tier| tier.utilization)
        .map(|utilization| utilization * 100.0)
        .or_else(|| quota_percent_from_value(&raw));
    let subscription_level = claude_subscription
        .as_ref()
        .map(|resolution| resolution.plan.label().to_string())
        .or_else(|| identity.plan_type.clone());
    let mut profile = json!({
        "providerType": provider_type.as_str(),
        "source": "profile_response",
        "accountId": identity.account_id,
        "email": identity.email,
        "planType": identity.plan_type,
        "subscriptionExpiresAt": identity.subscription_expires_at,
        "subscription": {"expiresAt": identity.subscription_expires_at},
        "raw": raw
    });
    if let Some(resolution) = claude_subscription.as_ref() {
        apply_claude_subscription_to_profile(&mut profile, resolution);
    }
    AccountRefreshUpdate {
        email: identity.email.clone(),
        profile: Some(profile),
        subscription_level,
        quota_percent,
        quota,
        quota_refreshed_at: quota_percent.map(|_| now_ms),
        quota_next_refresh_at: quota_percent
            .map(|_| now_ms.saturating_add(quota_refresh_interval_ms)),
        ..Default::default()
    }
}

pub fn upsert_input_from_token_response(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
    raw: Value,
    now_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_login_response(
        provider_type,
        response,
        raw,
        None,
        now_ms,
        crate::domain::settings::ui_settings::default_oauth_quota_refresh_interval_ms(),
    )
}

pub fn upsert_input_from_login_response(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
    token_raw: Value,
    profile_raw: Option<Value>,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_login_response_inner(
        provider_type,
        response,
        token_raw,
        profile_raw,
        now_ms,
        quota_refresh_interval_ms,
        None,
    )
}

pub fn upsert_input_from_verified_openai_token_response(
    response: &OAuthTokenResponse,
    token_raw: Value,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_verified_openai_login_response(
        response,
        token_raw,
        None,
        verified_identity,
        now_ms,
        crate::domain::settings::ui_settings::default_oauth_quota_refresh_interval_ms(),
    )
}

pub fn upsert_input_from_verified_openai_login_response(
    response: &OAuthTokenResponse,
    token_raw: Value,
    profile_raw: Option<Value>,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_login_response_inner(
        ProviderType::CodexOAuth,
        response,
        token_raw,
        profile_raw,
        now_ms,
        quota_refresh_interval_ms,
        Some(verified_identity),
    )
}

pub fn upsert_input_from_verified_grok_token_response(
    response: &OAuthTokenResponse,
    token_raw: Value,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_verified_grok_login_response(
        response,
        token_raw,
        None,
        verified_identity,
        now_ms,
        crate::domain::settings::ui_settings::default_oauth_quota_refresh_interval_ms(),
    )
}

pub fn upsert_input_from_verified_grok_login_response(
    response: &OAuthTokenResponse,
    token_raw: Value,
    profile_raw: Option<Value>,
    verified_identity: &OAuthIdentity,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    upsert_input_from_login_response_inner(
        ProviderType::GrokOAuth,
        response,
        token_raw,
        profile_raw,
        now_ms,
        quota_refresh_interval_ms,
        Some(verified_identity),
    )
}

fn upsert_input_from_login_response_inner(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
    token_raw: Value,
    profile_raw: Option<Value>,
    now_ms: i64,
    quota_refresh_interval_ms: i64,
    verified_identity: Option<&OAuthIdentity>,
) -> Result<UpsertAccountInput, OAuthErrorClassification> {
    if provider_type.is_retired() {
        return Err(missing_credential(
            "gemini_cli is retired; sign in to agy_oauth explicitly",
        ));
    }
    if provider_type == ProviderType::ClaudeOAuth
        && claude_scope_is_inference_only(response.scope.as_deref())
        && response
            .refresh_token
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        && !claude_setup_token_enabled()
    {
        return Err(missing_credential(
            "Claude access-only setup-token support is disabled",
        ));
    }
    let claude_credential_capability = (provider_type == ProviderType::ClaudeOAuth).then(|| {
        if response
            .refresh_token
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            ClaudeCredentialCapability::RefreshableOAuth
        } else if claude_scope_is_inference_only(response.scope.as_deref()) {
            ClaudeCredentialCapability::AccessOnlySetupToken
        } else {
            ClaudeCredentialCapability::RefreshableOAuth
        }
    });
    let claude_access_only =
        claude_credential_capability == Some(ClaudeCredentialCapability::AccessOnlySetupToken);
    let identity = match provider_type {
        ProviderType::CodexOAuth => verified_identity.cloned().ok_or_else(|| {
            missing_credential("codex_oauth account import requires verified OpenAI identity")
        })?,
        ProviderType::GrokOAuth => verified_identity.cloned().ok_or_else(|| {
            missing_credential("grok_oauth account import requires verified xAI identity")
        })?,
        _ => login_identity(provider_type, response, &token_raw, profile_raw.as_ref()),
    };
    let account_id = match provider_type {
        ProviderType::CodexOAuth => {
            if identity
                .account_id
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
            {
                return Err(missing_credential(
                    "codex_oauth verified identity does not contain chatgpt_account_id",
                ));
            }
            identity
                .subject
                .as_deref()
                .and_then(openai_account_record_id_from_subject)
                .ok_or_else(|| {
                    missing_credential("codex_oauth verified identity does not contain subject")
                })?
        }
        ProviderType::GrokOAuth => identity
            .subject
            .as_deref()
            .and_then(grok_account_record_id_from_subject)
            .ok_or_else(|| {
                missing_credential("grok_oauth verified identity does not contain subject")
            })?,
        ProviderType::ClaudeOAuth if claude_access_only => identity
            .account_id
            .clone()
            .unwrap_or_else(|| stable_claude_setup_token_account_id(&response.access_token)),
        _ => identity.account_id.clone().ok_or_else(|| {
            missing_credential(format!(
                "{} token response does not contain an account id",
                provider_type.as_str()
            ))
        })?,
    };
    if provider_token_exchange_available(provider_type)
        && !claude_access_only
        && response
            .refresh_token
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
    {
        return Err(missing_credential(format!(
            "{} oauth token response is missing refresh_token",
            provider_type.as_str()
        )));
    }

    let mut update = refresh_update_from_token_response(
        provider_type,
        response,
        token_raw.clone(),
        now_ms,
        quota_refresh_interval_ms,
    );
    if !matches!(
        provider_type,
        ProviderType::CodexOAuth | ProviderType::GrokOAuth
    ) {
        if let Some(profile_raw) = profile_raw.clone() {
            update = merge_refresh_updates(
                update,
                refresh_update_from_profile_response(
                    provider_type,
                    profile_raw,
                    now_ms,
                    quota_refresh_interval_ms,
                ),
            );
        }
    }
    if update.email.is_none() {
        update.email = identity.email.clone();
    }
    if update.subscription_level.is_none() {
        update.subscription_level = identity.plan_type.clone();
    }
    update.profile =
        login_profile_value(provider_type, &identity, &token_raw, profile_raw.as_ref())
            .or(update.profile);
    if let Some(capability) = claude_credential_capability {
        set_claude_credential_capability(&mut update.profile, capability);
    }
    if provider_type == ProviderType::GrokOAuth {
        crate::domain::accounts::store::set_verified_grok_claims(
            &mut update.profile,
            Some(canonical_grok_claims(&identity)),
        );
    }
    update.raw = Some(login_raw_value(token_raw, profile_raw));

    Ok(UpsertAccountInput {
        id: Some(account_id),
        provider_type,
        email: update.email,
        access_token: update.access_token,
        refresh_token: update.refresh_token,
        id_token: update.id_token,
        token_type: update.token_type,
        api_key: None,
        extra_headers: None,
        scopes: update.scopes.unwrap_or_default(),
        profile: update.profile,
        raw: update.raw,
        subscription_level: update.subscription_level,
        entitlement_status: update.entitlement_status,
        quota_percent: update.quota_percent,
        quota: update.quota,
        quota_refreshed_at: update.quota_refreshed_at,
        quota_next_refresh_at: update.quota_next_refresh_at,
        expires_at: update.expires_at,
        rate_limited_until: None,
        last_refresh_error: None,
    })
}

pub fn merge_refresh_updates(
    mut base: AccountRefreshUpdate,
    overlay: AccountRefreshUpdate,
) -> AccountRefreshUpdate {
    if overlay.email.is_some() {
        base.email = overlay.email;
    }
    if overlay.access_token.is_some() {
        base.access_token = overlay.access_token;
    }
    if overlay.refresh_token.is_some() {
        base.refresh_token = overlay.refresh_token;
    }
    if overlay.id_token.is_some() {
        base.id_token = overlay.id_token;
    }
    if overlay.token_type.is_some() {
        base.token_type = overlay.token_type;
    }
    if overlay.scopes.is_some() {
        base.scopes = overlay.scopes;
    }
    if overlay.profile.is_some() {
        let claude_capability = claude_credential_capability_from_profile(base.profile.as_ref());
        base.profile = overlay.profile;
        if let Some(capability) = claude_capability {
            set_claude_credential_capability(&mut base.profile, capability);
        }
    }
    if overlay.raw.is_some() {
        base.raw = overlay.raw;
    }
    if overlay.subscription_level.is_some() {
        base.subscription_level = overlay.subscription_level;
    }
    if overlay.quota_percent.is_some() {
        base.quota_percent = overlay.quota_percent;
    }
    if overlay.quota.is_some() {
        base.quota = overlay.quota;
    }
    if overlay.quota_refreshed_at.is_some() {
        base.quota_refreshed_at = overlay.quota_refreshed_at;
    }
    if overlay.quota_next_refresh_at.is_some() {
        base.quota_next_refresh_at = overlay.quota_next_refresh_at;
    }
    if overlay.expires_at.is_some() {
        base.expires_at = overlay.expires_at;
    }
    if overlay.last_refresh_error.is_some() {
        base.last_refresh_error = overlay.last_refresh_error;
    }
    base
}

/// Parses provider-returned JWT payloads without authenticating them. This is
/// intentionally private; security boundaries must use provider verification.
fn unverified_identity_from_token_response(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
) -> OAuthIdentity {
    if provider_type == ProviderType::CodexOAuth {
        let primary = response
            .id_token
            .as_deref()
            .and_then(openai_identity_from_jwt)
            .unwrap_or_default();
        let fallback = openai_identity_from_jwt(&response.access_token).unwrap_or_default();
        return merge_verified_openai_identities(primary, fallback).unwrap_or_default();
    }
    let mut identity = response
        .id_token
        .as_deref()
        .and_then(identity_from_jwt)
        .or_else(|| identity_from_jwt(normalize_cursor_access_token(&response.access_token)))
        .unwrap_or_default();
    if provider_type == ProviderType::CursorOAuth {
        if let Some(subject) = cursor_workos_user_id_from_access_token(&response.access_token) {
            identity.subject = Some(subject.clone());
            identity.account_id = cursor_account_id_from_stable_subject(&subject);
        }
    }
    identity
}

pub fn identity_from_jwt(token: &str) -> Option<OAuthIdentity> {
    let claims = decode_jwt_claims(token)?;
    Some(OAuthIdentity {
        account_id: string_at(&claims, &["/chatgpt_account_id"])
            .or_else(|| string_at(&claims, &["/openai_auth/chatgpt_account_id"]))
            .or_else(|| string_at(&claims, &["/organizations/0/id"]))
            .or_else(|| string_at(&claims, &["/user_id"]))
            .or_else(|| string_at(&claims, &["/sub"])),
        subject: string_at(&claims, &["/sub"]),
        email: string_at(&claims, &["/email", "/preferred_username"]),
        plan_type: plan_type_at(
            &claims,
            &[
                "/openai_auth/chatgpt_plan_type",
                "/plan_type",
                "/plan",
                "/tier",
                "/subscription_tier",
            ],
        ),
        subscription_expires_at: string_or_integer_at(
            &claims,
            &[
                "/subscription/expiresAt",
                "/subscription/expires_at",
                "/subscription/activeUntil",
                "/subscription/active_until",
                "/subscription_expires_at",
                "/subscriptionExpiresAt",
                "/openai_auth/subscription/expiresAt",
                "/openai_auth/subscription/expires_at",
                "/openaiAuth/subscription/expiresAt",
            ],
        ),
        poid: string_at(&claims, &["/poid", "/openai_auth/poid"]),
        organizations: claims.pointer("/organizations").cloned(),
    })
}

const OPENAI_AUTH_CLAIM: &str = "https://api.openai.com/auth";
const OPENAI_PROFILE_CLAIM: &str = "https://api.openai.com/profile";

/// Extract OpenAI identity claims without deciding whether the containing JWT
/// is trusted. Callers at security boundaries must verify the token first.
/// A ChatGPT workspace is never inferred from a user subject, organization, or
/// generic account ID.
pub fn openai_identity_from_claims(claims: &Value) -> OAuthIdentity {
    let auth = claims.get(OPENAI_AUTH_CLAIM);
    let legacy_auth = claims.get("openai_auth");
    let profile = claims.get(OPENAI_PROFILE_CLAIM);
    OAuthIdentity {
        account_id: string_field(auth, "chatgpt_account_id")
            .or_else(|| string_field(Some(claims), "chatgpt_account_id"))
            .or_else(|| string_field(legacy_auth, "chatgpt_account_id")),
        subject: string_field(Some(claims), "sub")
            .or_else(|| string_field(Some(claims), "subject")),
        email: string_field(Some(claims), "email")
            .or_else(|| string_field(profile, "email"))
            .or_else(|| string_field(Some(claims), "preferred_username")),
        plan_type: plan_type_field(auth, "chatgpt_plan_type")
            .or_else(|| plan_type_field(legacy_auth, "chatgpt_plan_type"))
            .or_else(|| plan_type_field(Some(claims), "chatgpt_plan_type"))
            .or_else(|| plan_type_field(Some(claims), "plan_type")),
        subscription_expires_at: string_or_integer_field(auth, "chatgpt_subscription_active_until")
            .or_else(|| string_or_integer_field(legacy_auth, "chatgpt_subscription_active_until"))
            .or_else(|| string_or_integer_field(Some(claims), "subscription_expires_at"))
            .or_else(|| {
                claims
                    .get("subscription")
                    .and_then(|value| string_or_integer_field(Some(value), "expiresAt"))
            }),
        poid: string_field(auth, "poid")
            .or_else(|| string_field(legacy_auth, "poid"))
            .or_else(|| string_field(Some(claims), "poid")),
        organizations: claims
            .get("organizations")
            .or_else(|| auth.and_then(|value| value.get("organizations")))
            .or_else(|| legacy_auth.and_then(|value| value.get("organizations")))
            .cloned(),
    }
}

pub fn merge_verified_openai_identities(
    primary: OAuthIdentity,
    fallback: OAuthIdentity,
) -> Result<OAuthIdentity, String> {
    reject_openai_identity_conflict(
        "subject",
        primary.subject.as_deref(),
        fallback.subject.as_deref(),
    )?;
    reject_openai_identity_conflict(
        "chatgpt_account_id",
        primary.account_id.as_deref(),
        fallback.account_id.as_deref(),
    )?;
    Ok(OAuthIdentity {
        account_id: primary.account_id.or(fallback.account_id),
        subject: primary.subject.or(fallback.subject),
        email: primary.email.or(fallback.email),
        plan_type: primary.plan_type.or(fallback.plan_type),
        subscription_expires_at: primary
            .subscription_expires_at
            .or(fallback.subscription_expires_at),
        poid: primary.poid.or(fallback.poid),
        organizations: primary.organizations.or(fallback.organizations),
    })
}

pub fn canonical_openai_claims(identity: &OAuthIdentity) -> Value {
    let mut claims = serde_json::Map::new();
    insert_optional_string(&mut claims, "subject", identity.subject.as_deref());
    insert_optional_string(
        &mut claims,
        "chatgpt_account_id",
        identity.account_id.as_deref(),
    );
    insert_optional_string(&mut claims, "email", identity.email.as_deref());
    insert_optional_string(
        &mut claims,
        "chatgpt_plan_type",
        identity.plan_type.as_deref(),
    );
    insert_optional_string(
        &mut claims,
        "subscription_expires_at",
        identity.subscription_expires_at.as_deref(),
    );
    insert_optional_string(&mut claims, "poid", identity.poid.as_deref());
    if let Some(organizations) = identity.organizations.clone() {
        claims.insert("organizations".to_string(), organizations);
    }
    Value::Object(claims)
}

fn reject_openai_identity_conflict(
    field: &str,
    primary: Option<&str>,
    fallback: Option<&str>,
) -> Result<(), String> {
    if let (Some(primary), Some(fallback)) = (primary, fallback) {
        if primary.trim() != fallback.trim() {
            return Err(format!(
                "verified OpenAI tokens contain conflicting {field} values"
            ));
        }
    }
    Ok(())
}

fn string_field(value: Option<&Value>, field: &str) -> Option<String> {
    value
        .and_then(|value| value.get(field))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn string_or_integer_field(value: Option<&Value>, field: &str) -> Option<String> {
    let value = value?.get(field)?;
    value
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| value.as_i64().map(|value| value.to_string()))
        .or_else(|| value.as_u64().map(|value| value.to_string()))
}

fn plan_type_field(value: Option<&Value>, field: &str) -> Option<String> {
    string_field(value, field).and_then(normalize_oauth_plan_type)
}

fn insert_optional_string(
    map: &mut serde_json::Map<String, Value>,
    key: &str,
    value: Option<&str>,
) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        map.insert(key.to_string(), Value::String(value.to_string()));
    }
}

pub fn chatgpt_account_id_from_jwt(token: &str) -> Option<String> {
    let claims = decode_jwt_claims(token)?;
    openai_identity_from_claims(&claims).account_id
}

pub fn openai_account_record_id_from_subject(subject: &str) -> Option<String> {
    let subject = subject.trim();
    if subject.is_empty() {
        return None;
    }
    let digest = Sha256::digest(subject.as_bytes());
    Some(format!("codex-oauth-{}", hex::encode(&digest[..16])))
}

pub fn grok_account_record_id_from_subject(subject: &str) -> Option<String> {
    let subject = subject.trim();
    if subject.is_empty() {
        return None;
    }
    let digest = Sha256::digest(subject.as_bytes());
    Some(format!("grok-oauth-{}", hex::encode(&digest[..16])))
}

pub fn grok_identity_from_claims(claims: &Value) -> OAuthIdentity {
    let subject =
        string_field(Some(claims), "sub").or_else(|| string_field(Some(claims), "subject"));
    let plan_type = plan_type_field(Some(claims), "tier")
        .or_else(|| plan_type_field(Some(claims), "subscription_tier"))
        .or_else(|| plan_type_field(Some(claims), "plan"))
        .and_then(|value| canonical_grok_subscription_level(&value));
    OAuthIdentity {
        account_id: subject.clone(),
        subject,
        email: string_field(Some(claims), "email")
            .or_else(|| string_field(Some(claims), "preferred_username")),
        plan_type,
        subscription_expires_at: string_or_integer_field(claims.get("subscription"), "expires_at")
            .or_else(|| string_or_integer_field(Some(claims), "subscription_expires_at")),
        poid: None,
        organizations: None,
    }
}

pub fn canonical_grok_claims(identity: &OAuthIdentity) -> Value {
    let mut claims = serde_json::Map::new();
    insert_optional_string(&mut claims, "subject", identity.subject.as_deref());
    insert_optional_string(&mut claims, "email", identity.email.as_deref());
    insert_optional_string(&mut claims, "planType", identity.plan_type.as_deref());
    insert_optional_string(
        &mut claims,
        "subscriptionExpiresAt",
        identity.subscription_expires_at.as_deref(),
    );
    Value::Object(claims)
}

fn openai_identity_from_jwt(token: &str) -> Option<OAuthIdentity> {
    decode_jwt_claims(token).map(|claims| openai_identity_from_claims(&claims))
}

pub fn classify_oauth_error(status_code: Option<u16>, body: &str) -> OAuthErrorClassification {
    let body_lower = body.to_ascii_lowercase();
    let json_message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            string_at(
                &value,
                &[
                    "/error_description",
                    "/message",
                    "/detail",
                    "/error/message",
                    "/error",
                ],
            )
        })
        .unwrap_or_else(|| body.trim().chars().take(300).collect::<String>());
    let message_lower = json_message.to_ascii_lowercase();
    let haystack = format!("{body_lower}\n{message_lower}");

    let kind = if haystack.contains("authorization_pending") || haystack.contains("slow_down") {
        OAuthErrorKind::AuthorizationPending
    } else if haystack.contains("access_denied") {
        OAuthErrorKind::AccessDenied
    } else if haystack.contains("invalid_grant") || haystack.contains("refresh token") {
        OAuthErrorKind::InvalidGrant
    } else if haystack.contains("expired_token") {
        OAuthErrorKind::ExpiredToken
    } else if status_code == Some(429) || haystack.contains("rate limit") {
        OAuthErrorKind::RateLimited
    } else if matches!(status_code, Some(500..=599)) {
        OAuthErrorKind::ProviderRejected
    } else if matches!(status_code, Some(401 | 403)) {
        OAuthErrorKind::InvalidGrant
    } else {
        OAuthErrorKind::Unknown
    };

    OAuthErrorClassification {
        kind,
        retryable: matches!(
            kind,
            OAuthErrorKind::AuthorizationPending
                | OAuthErrorKind::RateLimited
                | OAuthErrorKind::ProviderRejected
                | OAuthErrorKind::Network
        ),
        refresh_token_may_have_rotated: matches!(kind, OAuthErrorKind::InvalidGrant),
        immediate_relogin: kind == OAuthErrorKind::InvalidGrant
            && invalid_grant_requires_immediate_relogin(&haystack),
        message: if json_message.is_empty() {
            "oauth request failed".to_string()
        } else {
            json_message
        },
    }
}

pub fn invalid_grant_requires_immediate_relogin(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    [
        "refresh_token_reused",
        "refresh token reused",
        "refresh token already used",
        "refresh token has already been used",
    ]
    .iter()
    .any(|marker| message.contains(marker))
}

pub fn is_refresh_race_recoverable(error: &OAuthErrorClassification) -> bool {
    error.refresh_token_may_have_rotated
        || error.message.to_ascii_lowercase().contains("refresh token")
}

pub fn quota_from_provider_snapshot(
    provider_type: ProviderType,
    value: &Value,
) -> Option<AccountQuota> {
    if provider_type == ProviderType::OllamaCloud {
        return None;
    }
    let percent = quota_percent_from_value(value)?;
    Some(AccountQuota {
        success: true,
        credential_message: Some("quota parsed from provider snapshot".to_string()),
        tiers: vec![AccountQuotaTier {
            name: provider_type.as_str().to_string(),
            label: None,
            utilization: Some((percent / 100.0).clamp(0.0, 1.0)),
            used: None,
            limit: None,
            unit: Some("percent".to_string()),
            resets_at: integer_at(value, &["/resetsAt", "/reset_at", "/quota/resetAt"]),
            ..Default::default()
        }],
        extra_usage: Some(value.clone()),
    })
}

fn resolve_client_id(
    spec: &OAuthProviderSpec,
    account: &Account,
) -> Result<Option<String>, OAuthErrorClassification> {
    if let Some(value) = string_at(account.raw.as_ref().unwrap_or(&Value::Null), &["/clientId"]) {
        return Ok(Some(value));
    }
    if let Some(env_name) = spec.client_id_env {
        if let Some(value) = std::env::var(env_name)
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            return Ok(Some(value));
        }
    }
    if let Some(value) = spec.client_id {
        return Ok(Some(value.to_string()));
    }
    if let Some(env_name) = spec.client_id_env {
        return Err(missing_credential(format!("{env_name} is required")));
    }
    Ok(None)
}

fn resolve_client_secret(
    spec: &OAuthProviderSpec,
    account: &Account,
) -> Result<Option<String>, OAuthErrorClassification> {
    if let Some(value) = string_at(
        account.raw.as_ref().unwrap_or(&Value::Null),
        &["/clientSecret"],
    ) {
        return Ok(Some(value));
    }
    if let Some(env_name) = spec.client_secret_env {
        if let Some(value) = std::env::var(env_name)
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            return Ok(Some(value));
        }
    }
    if let Some(value) = spec.client_secret {
        return Ok(Some(value.to_string()));
    }
    if let Some(env_name) = spec.client_secret_env {
        return Err(missing_credential(format!("{env_name} is required")));
    }
    Ok(None)
}

fn decode_jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn cursor_token_expiry_ms(token: &str) -> Option<i64> {
    decode_jwt_claims(normalize_cursor_access_token(token))?
        .get("exp")?
        .as_i64()
        .map(|seconds| seconds.saturating_mul(1000))
}

fn profile_value(
    provider_type: ProviderType,
    identity: &OAuthIdentity,
    raw: &Value,
) -> Option<Value> {
    if identity == &OAuthIdentity::default() {
        return None;
    }
    let mut value = json!({
        "providerType": provider_type.as_str(),
        "accountId": identity.account_id,
        "email": identity.email,
        "planType": identity.plan_type,
        "subscriptionExpiresAt": identity.subscription_expires_at,
        "subscription": {"expiresAt": identity.subscription_expires_at},
        "poid": identity.poid,
        "organizations": identity.organizations,
        "source": "token_response",
        "rawKeys": raw.as_object().map(|object| object.keys().cloned().collect::<Vec<_>>()).unwrap_or_default()
    });
    enrich_codex_profile_value(provider_type, identity, &mut value);
    enrich_grok_profile_value(provider_type, raw, &mut value);
    enrich_cursor_profile_value(provider_type, identity, &mut value, "oauth_refresh");
    Some(value)
}

fn login_identity(
    provider_type: ProviderType,
    response: &OAuthTokenResponse,
    token_raw: &Value,
    profile_raw: Option<&Value>,
) -> OAuthIdentity {
    let mut identity = unverified_identity_from_token_response(provider_type, response);
    if identity == OAuthIdentity::default() {
        identity = identity_from_provider_value(token_raw).unwrap_or_default();
    }
    if identity == OAuthIdentity::default() {
        if let Some(profile_raw) = profile_raw {
            identity = identity_from_provider_value(profile_raw).unwrap_or_default();
        }
    }
    if provider_type == ProviderType::CursorOAuth {
        if let Some(profile_identity) = profile_raw.and_then(identity_from_provider_value) {
            if identity.email.is_none() {
                identity.email = profile_identity.email;
            }
            if identity.plan_type.is_none() {
                identity.plan_type = profile_identity.plan_type;
            }
            if identity.subscription_expires_at.is_none() {
                identity.subscription_expires_at = profile_identity.subscription_expires_at;
            }
        }
        let stable_subject = cursor_workos_user_id_from_access_token(&response.access_token)
            .or_else(|| {
                response
                    .id_token
                    .as_deref()
                    .and_then(cursor_workos_user_id_from_access_token)
            })
            .or_else(|| {
                profile_raw.and_then(|value| string_at(value, &["/sub", "/user_id", "/id"]))
            });
        if let Some(subject) = stable_subject {
            identity.subject = Some(subject.clone());
            identity.account_id = cursor_account_id_from_stable_subject(&subject);
        } else if let Some(refresh_token) = response
            .refresh_token
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            identity.account_id = Some(cursor_account_id_from_refresh_token(refresh_token));
        }
        identity.plan_type = identity
            .plan_type
            .as_deref()
            .and_then(cursor_membership_label);
    }
    if identity.email.is_none() {
        identity.email = profile_raw.and_then(|value| {
            string_at(
                value,
                &[
                    "/userEmail",
                    "/email",
                    "/email_address",
                    "/user/email",
                    "/profile/email",
                    "/account/email",
                    "/account/email_address",
                ],
            )
        });
    }
    if matches!(
        provider_type,
        ProviderType::GeminiCli | ProviderType::AntigravityOAuth | ProviderType::AgyOAuth
    ) && identity.account_id.is_none()
    {
        identity.account_id = identity.email.clone();
    }
    identity
}

fn login_profile_value(
    provider_type: ProviderType,
    identity: &OAuthIdentity,
    token_raw: &Value,
    profile_raw: Option<&Value>,
) -> Option<Value> {
    if identity == &OAuthIdentity::default() && profile_raw.is_none() {
        return None;
    }
    let claude_subscription = if provider_type == ProviderType::ClaudeOAuth {
        profile_raw.and_then(claude_subscription_from_bootstrap_profile)
    } else {
        None
    };
    let mut value = json!({
        "providerType": provider_type.as_str(),
        "source": "login_exchange",
        "accountId": identity.account_id,
        "email": identity.email,
        "planType": identity.plan_type,
        "subscriptionExpiresAt": identity.subscription_expires_at,
        "subscription": {"expiresAt": identity.subscription_expires_at},
        "poid": identity.poid,
        "organizations": identity.organizations,
        "tokenRawKeys": token_raw.as_object().map(|object| object.keys().cloned().collect::<Vec<_>>()).unwrap_or_default()
    });
    enrich_codex_profile_value(provider_type, identity, &mut value);
    enrich_grok_profile_value(provider_type, token_raw, &mut value);
    enrich_cursor_profile_value(provider_type, identity, &mut value, "oauth_login");
    if let Some(resolution) = claude_subscription.as_ref() {
        apply_claude_subscription_to_profile(&mut value, resolution);
    }
    if let Some(profile_raw) = profile_raw {
        value["profileRaw"] = profile_raw.clone();
        if provider_type == ProviderType::ClaudeOAuth {
            for key in [
                "accountUUID",
                "organizationUUID",
                "organizationName",
                "organizationType",
                "organizationRateLimitTier",
                "bootstrapRefreshedAt",
                "organizationTypeObservedAt",
                "organizationRateLimitTierObservedAt",
            ] {
                if let Some(field) = profile_raw.get(key) {
                    value[key] = field.clone();
                }
            }
        }
    }
    if matches!(
        provider_type,
        ProviderType::AntigravityOAuth | ProviderType::AgyOAuth
    ) {
        value["postExchangeEnrichment"] =
            Value::String("project_and_tier_deferred_to_quota_refresh".to_string());
    }
    Some(value)
}

fn claude_subscription_from_bootstrap_profile(
    profile: &Value,
) -> Option<ClaudeSubscriptionResolution> {
    resolve_claude_subscription(
        [
            profile
                .pointer("/organizationRateLimitTier")
                .and_then(Value::as_str)
                .map(|value| {
                    ClaudeSubscriptionCandidate::new(
                        ClaudeSubscriptionSource::BootstrapRateLimitTier,
                        value,
                    )
                }),
            profile
                .pointer("/organizationType")
                .and_then(Value::as_str)
                .map(|value| {
                    ClaudeSubscriptionCandidate::new(
                        ClaudeSubscriptionSource::BootstrapOrganizationType,
                        value,
                    )
                }),
        ]
        .into_iter()
        .flatten(),
    )
}

fn apply_claude_subscription_to_profile(
    profile: &mut Value,
    resolution: &ClaudeSubscriptionResolution,
) {
    profile["planType"] = Value::String(resolution.plan.plan_type().to_string());
    profile["planLabel"] = Value::String(resolution.plan.label().to_string());
    profile["claudeSubscriptionEvidence"] = json!({
        "source": resolution.source.as_str(),
        "stale": resolution.stale,
        "conflict": resolution.conflict,
        "conflictingPlanTypes": resolution.conflicting_plan_types,
    });
}

fn login_raw_value(token_raw: Value, profile_raw: Option<Value>) -> Value {
    match profile_raw {
        Some(profile_raw) => json!({
            "token": token_raw,
            "profile": profile_raw,
        }),
        None => token_raw,
    }
}

fn cursor_account_id_from_refresh_token(refresh_token: &str) -> String {
    let digest = Sha256::digest(refresh_token.as_bytes());
    let hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("cursor_{}", &hex[..24])
}

fn identity_from_provider_value(value: &Value) -> Option<OAuthIdentity> {
    let identity = OAuthIdentity {
        account_id: string_at(
            value,
            &[
                "/account/email_address",
                "/account/email",
                "/account/uuid",
                "/accountUUID",
                "/userId",
                "/user_id",
                "/user/email",
                "/profile/email",
                "/email",
                "/email_address",
                "/id",
                "/sub",
            ],
        ),
        subject: string_at(value, &["/sub"]),
        email: string_at(
            value,
            &[
                "/userEmail",
                "/account/email_address",
                "/account/email",
                "/user/email",
                "/profile/email",
                "/email",
                "/email_address",
            ],
        ),
        plan_type: plan_type_at(
            value,
            &[
                "/plan",
                "/Plan",
                "/planType",
                "/plan_type",
                "/subscriptionLevel",
                "/subscription_level",
                "/account/plan",
                "/account/plan_type",
                "/user/plan",
                "/profile/plan",
                "/tier",
                "/subscription_tier",
                "/stripeStatus/membershipType",
                "/stripe_status/membership_type",
                "/membershipType",
                "/membership_type",
            ],
        ),
        subscription_expires_at: string_or_integer_at(
            value,
            &[
                "/subscription/expiresAt",
                "/subscription/expires_at",
                "/subscriptionExpiresAt",
                "/subscription_expires_at",
                "/subscriptionPeriodEnd",
                "/account/subscription/expiresAt",
                "/account/subscription/expires_at",
                "/profile/subscription/expiresAt",
            ],
        ),
        poid: string_at(value, &["/poid", "/openai_auth/poid", "/openaiAuth/poid"]),
        organizations: value
            .pointer("/organizations")
            .or_else(|| value.pointer("/openai_auth/organizations"))
            .or_else(|| value.pointer("/openaiAuth/organizations"))
            .cloned(),
    };
    (identity != OAuthIdentity::default()).then_some(identity)
}

fn enrich_codex_profile_value(
    provider_type: ProviderType,
    identity: &OAuthIdentity,
    value: &mut Value,
) {
    if provider_type != ProviderType::CodexOAuth {
        return;
    }
    let Some(account_id) = identity.account_id.as_ref() else {
        return;
    };
    value["chatgpt_account_id"] = Value::String(account_id.clone());
    value["chatgptAccountId"] = Value::String(account_id.clone());
}

fn enrich_grok_profile_value(provider_type: ProviderType, token_raw: &Value, value: &mut Value) {
    if provider_type != ProviderType::GrokOAuth {
        return;
    }
    let claims = string_at(token_raw, &["/id_token", "/idToken"])
        .and_then(|token| decode_jwt_claims(&token))
        .or_else(|| {
            string_at(token_raw, &["/access_token", "/accessToken", "/key"])
                .and_then(|token| decode_jwt_claims(&token))
        });
    let Some(claims) = claims else {
        return;
    };
    for (target, pointers) in [
        ("sub", &["/sub"][..]),
        ("userId", &["/user_id", "/userId"][..]),
        (
            "preferredUsername",
            &["/preferred_username", "/preferredUsername"][..],
        ),
        ("teamId", &["/team_id", "/teamId"][..]),
        (
            "tier",
            &["/tier", "/subscription_tier", "/subscriptionTier"][..],
        ),
        ("principalType", &["/principal_type", "/principalType"][..]),
        (
            "entitlementStatus",
            &["/entitlement_status", "/entitlementStatus"][..],
        ),
    ] {
        if let Some(item) = string_at(&claims, pointers) {
            value[target] = Value::String(item);
        }
    }
    value["claimsTrust"] = Value::String("unverified_display_only".to_string());
    value["unverifiedTokenClaims"] = claims;
}

fn enrich_cursor_profile_value(
    provider_type: ProviderType,
    identity: &OAuthIdentity,
    value: &mut Value,
    source: &str,
) {
    if provider_type != ProviderType::CursorOAuth {
        return;
    }
    let Some(subject) = identity
        .subject
        .as_deref()
        .map(str::trim)
        .filter(|subject| !subject.is_empty())
    else {
        return;
    };
    value["cursorIdentity"] = json!({
        "subject": subject,
        "source": source,
    });
}

fn split_scopes(scope: &str) -> Vec<String> {
    scope
        .split_whitespace()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect()
}

fn string_at(value: &Value, pointers: &[&str]) -> Option<String> {
    pointers.iter().find_map(|pointer| {
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn string_or_integer_at(value: &Value, pointers: &[&str]) -> Option<String> {
    pointers.iter().find_map(|pointer| {
        let value = value.pointer(pointer)?;
        if let Some(text) = value
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(text.to_string());
        }
        value.as_i64().map(|number| number.to_string())
    })
}

fn plan_type_at(value: &Value, pointers: &[&str]) -> Option<String> {
    string_at(value, pointers).and_then(normalize_oauth_plan_type)
}

fn normalize_oauth_plan_type(value: String) -> Option<String> {
    let normalized = value.trim();
    if normalized.is_empty() {
        return None;
    }
    let lower = normalized.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "unknown" | "none" | "null" | "undefined" | "n/a" | "na"
    ) {
        return None;
    }
    Some(normalized.to_string())
}

fn integer_at(value: &Value, pointers: &[&str]) -> Option<i64> {
    pointers
        .iter()
        .find_map(|pointer| value.pointer(pointer).and_then(Value::as_i64))
}

fn quota_percent_from_value(value: &Value) -> Option<f64> {
    [
        "/quotaPercent",
        "/quota_percent",
        "/usage/percent",
        "/usage/quotaPercent",
        "/limits/percent",
    ]
    .iter()
    .find_map(|pointer| value.pointer(pointer).and_then(Value::as_f64))
    .filter(|percent| percent.is_finite())
}

fn resolve_spec_client_id(spec: &OAuthProviderSpec) -> Result<String, OAuthErrorClassification> {
    if let Some(env_name) = spec.client_id_env {
        if let Some(value) = std::env::var(env_name)
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            return Ok(value);
        }
    }
    spec.client_id
        .map(str::to_string)
        .ok_or_else(|| missing_credential("client_id is required"))
}

fn resolve_spec_client_secret(spec: &OAuthProviderSpec) -> Option<String> {
    spec.client_secret_env
        .and_then(|env_name| std::env::var(env_name).ok())
        .filter(|value| !value.trim().is_empty())
        .or_else(|| spec.client_secret.map(str::to_string))
}

fn query_string(params: &[(&str, String)]) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn percent_encode(input: &str) -> String {
    let mut encoded = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    encoded
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn unsupported(provider_type: ProviderType) -> OAuthErrorClassification {
    OAuthErrorClassification {
        kind: OAuthErrorKind::Unsupported,
        retryable: false,
        refresh_token_may_have_rotated: false,
        immediate_relogin: false,
        message: format!(
            "{} server-native oauth flow is not enabled",
            provider_type.as_str()
        ),
    }
}

fn unsupported_login(provider_type: ProviderType) -> OAuthErrorClassification {
    OAuthErrorClassification {
        kind: OAuthErrorKind::Unsupported,
        retryable: false,
        refresh_token_may_have_rotated: false,
        immediate_relogin: false,
        message: format!(
            "{} browser login request shape is not available",
            provider_type.as_str()
        ),
    }
}

fn missing_credential(message: impl Into<String>) -> OAuthErrorClassification {
    OAuthErrorClassification {
        kind: OAuthErrorKind::MissingCredential,
        retryable: false,
        refresh_token_may_have_rotated: false,
        immediate_relogin: false,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::accounts::store::AccountStore;
    use crate::domain::accounts::store::UpsertAccountInput;

    fn account(provider_type: ProviderType) -> Account {
        let mut store = AccountStore::default();
        store.upsert(UpsertAccountInput {
            id: Some("acct-1".to_string()),
            provider_type,
            email: Some("owner@example.com".to_string()),
            access_token: Some("old-access".to_string()),
            refresh_token: Some("refresh-token".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: None,
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota: None,
            quota_percent: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: Some(1_100_000),
            rate_limited_until: None,
            last_refresh_error: None,
        })
    }

    fn account_with_raw(provider_type: ProviderType, raw: Value) -> Account {
        let mut account = account(provider_type);
        account.raw = Some(raw);
        account
    }

    fn jwt(payload: &str) -> String {
        format!("header.{}.sig", URL_SAFE_NO_PAD.encode(payload.as_bytes()))
    }

    #[test]
    fn grok_identity_canonicalizes_legacy_grokpro_tier() {
        let identity = grok_identity_from_claims(&json!({
            "sub": "xai-user-1",
            "email": "owner@example.com",
            "tier": "GrokPro"
        }));

        assert_eq!(identity.plan_type.as_deref(), Some("SuperGrok"));
        assert_eq!(canonical_grok_claims(&identity)["planType"], "SuperGrok");
    }

    #[test]
    fn codex_refresh_request_is_tauri_free_form_request() {
        let request =
            build_refresh_request(ProviderType::CodexOAuth, &account(ProviderType::CodexOAuth))
                .expect("codex request");

        assert_eq!(request.method, "POST");
        assert_eq!(request.url, "https://auth.openai.com/oauth/token");
        assert_eq!(request.body_format, OAuthRequestBodyFormat::Form);
        assert_eq!(request.body["grant_type"], "refresh_token");
        assert_eq!(request.body["refresh_token"], "refresh-token");
        assert_eq!(request.body["client_id"], "app_EMoamEEZ73f0CkXaXp7hrann");
        assert_eq!(request.body["scope"], "openid profile email");
    }

    #[test]
    fn claude_web_paste_authorization_request_prefers_platform_token_url() {
        let request = build_authorization_code_request(
            ProviderType::ClaudeOAuth,
            "auth-code",
            CLAUDE_WEB_PASTE_REDIRECT_URI,
            Some("verifier"),
            "state-1",
        )
        .expect("claude request");
        assert_eq!(request.url, CLAUDE_PLATFORM_TOKEN_URL);
        assert!(request
            .headers
            .iter()
            .any(|(name, value)| name == "User-Agent" && value == "axios/1.15.2"));
    }

    #[test]
    fn parse_claude_authorization_code_input_accepts_code_with_state_fragment() {
        let (code, state) =
            parse_claude_authorization_code_input("auth-code#state-1", "state-1").expect("parsed");
        assert_eq!(code, "auth-code");
        assert_eq!(state, "state-1");
    }

    #[test]
    fn parse_claude_authorization_code_input_rejects_state_mismatch() {
        let error = parse_claude_authorization_code_input("auth-code#other", "state-1")
            .expect_err("mismatch");
        assert!(error.message.contains("state mismatch"));
    }

    #[test]
    fn parse_grok_authorization_code_input_accepts_callback_query_and_code() {
        let (code, state) = parse_grok_authorization_code_input(
            "http://127.0.0.1:56121/callback?code=auth-code&state=state-1",
            "state-1",
        )
        .expect("callback URL should parse");
        assert_eq!(code, "auth-code");
        assert_eq!(state, "state-1");

        let (code, state) =
            parse_grok_authorization_code_input("?code=query-code&state=state-1", "state-1")
                .expect("query string should parse");
        assert_eq!(code, "query-code");
        assert_eq!(state, "state-1");

        let (code, state) =
            parse_grok_authorization_code_input("?code=query-code&state=", "state-1")
                .expect("empty state should fall back to session state");
        assert_eq!(code, "query-code");
        assert_eq!(state, "state-1");

        let (code, state) =
            parse_grok_authorization_code_input("bare-code", "state-1").expect("bare code");
        assert_eq!(code, "bare-code");
        assert_eq!(state, "state-1");
    }

    #[test]
    fn parse_grok_authorization_code_input_rejects_state_mismatch() {
        let error = parse_grok_authorization_code_input("?code=auth-code&state=other", "state-1")
            .expect_err("state mismatch should fail");
        assert_eq!(error.kind, OAuthErrorKind::Unsupported);
    }

    #[test]
    fn grok_oauth_requests_include_workspace_scopes() {
        let spec = oauth_provider_spec(ProviderType::GrokOAuth).unwrap();
        let scopes = spec
            .authorize_scope
            .unwrap()
            .split_whitespace()
            .collect::<std::collections::BTreeSet<_>>();
        assert!(scopes.contains("workspaces:read"));
        assert!(scopes.contains("workspaces:write"));
        assert_eq!(spec.authorize_scope, spec.refresh_scope);

        let authorize = build_authorize_url(
            ProviderType::GrokOAuth,
            Some(XAI_LOOPBACK_REDIRECT_URI),
            Some("challenge"),
            "state-workspace",
        )
        .unwrap();
        let authorize = reqwest::Url::parse(&authorize).unwrap();
        let query = authorize
            .query_pairs()
            .into_owned()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert!(query["scope"].contains("workspaces:read"));
        assert!(query["scope"].contains("workspaces:write"));
        assert_eq!(query["nonce"], "state-workspace");
    }

    #[test]
    fn claude_refresh_request_keeps_api_and_platform_fallback_urls() {
        let spec = oauth_provider_spec(ProviderType::ClaudeOAuth).unwrap();
        assert_eq!(spec.token_urls.len(), 2);
        assert_eq!(spec.token_urls, CLAUDE_TOKEN_URLS);
        assert_eq!(spec.token_body_format, OAuthRequestBodyFormat::Json);
        assert_eq!(
            spec.profile_strategy,
            OAuthProfileStrategy::TokenResponseAccount
        );
        assert_eq!(spec.quota_strategy, OAuthQuotaStrategy::ProviderSnapshot);

        let request = build_refresh_request(
            ProviderType::ClaudeOAuth,
            &account(ProviderType::ClaudeOAuth),
        )
        .expect("claude request");
        assert_eq!(request.url, CLAUDE_PLATFORM_TOKEN_URL);
        assert_eq!(request.body_format, OAuthRequestBodyFormat::Json);
    }

    #[test]
    fn google_style_provider_specs_require_external_client_credentials() {
        let gemini = oauth_provider_spec(ProviderType::AgyOAuth).unwrap();
        assert_eq!(gemini.client_id, None);
        assert_eq!(
            gemini.client_id_env,
            Some("TOKENSWITCH_CLIENT_AGY_CLIENT_ID")
        );
        assert_eq!(gemini.client_secret, None);
        assert_eq!(
            gemini.client_secret_env,
            Some("TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET")
        );

        let antigravity = oauth_provider_spec(ProviderType::AntigravityOAuth).unwrap();
        assert_eq!(antigravity.client_id, None);
        assert_eq!(
            antigravity.client_id_env,
            Some("TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID")
        );
        assert_eq!(antigravity.client_secret, None);
        assert_eq!(
            antigravity.client_secret_env,
            Some("TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET")
        );
    }

    #[test]
    fn retired_gemini_cli_has_no_login_import_refresh_or_profile_requests() {
        let legacy = account(ProviderType::GeminiCli);
        assert!(build_refresh_request(ProviderType::GeminiCli, &legacy).is_err());
        assert!(build_refresh_request_for_token_url(
            ProviderType::GeminiCli,
            &legacy,
            "https://oauth2.googleapis.com/token"
        )
        .is_err());
        assert!(build_profile_request(ProviderType::GeminiCli, "token").is_none());
        let raw = json!({"access_token":"token", "refresh_token":"refresh"});
        let response = serde_json::from_value(raw.clone()).unwrap();
        assert!(upsert_input_from_login_response(
            ProviderType::GeminiCli,
            &response,
            raw,
            None,
            1,
            1000
        )
        .is_err());
        let spec = oauth_provider_spec(ProviderType::GeminiCli).unwrap();
        assert_eq!(spec.stage, OAuthSupportStage::ManualImportOnly);
        assert!(spec.authorize_url.is_none());
        assert!(!provider_token_exchange_available(ProviderType::GeminiCli));
    }

    #[test]
    fn agy_pkce_scopes_and_credentials_are_independent_from_hub() {
        let cli = oauth_provider_spec(ProviderType::AgyOAuth).unwrap();
        let hub = oauth_provider_spec(ProviderType::AntigravityOAuth).unwrap();
        assert_eq!(
            cli.authorize_flow,
            OAuthAuthorizeFlow::AuthorizationCodePkce
        );
        assert_eq!(hub.authorize_flow, OAuthAuthorizeFlow::AuthorizationCode);
        assert_eq!(cli.authorize_scope.unwrap().split_whitespace().count(), 7);
        assert!(cli
            .authorize_scope
            .unwrap()
            .split_whitespace()
            .any(|scope| scope == "openid"));
        assert_ne!(cli.client_id_env, hub.client_id_env);
        assert_ne!(cli.client_secret_env, hub.client_secret_env);
        assert!(cli.refresh_scope.is_none());
        assert!(build_authorization_code_request(
            ProviderType::AgyOAuth,
            "code",
            "http://localhost/callback",
            None,
            "state"
        )
        .is_err());
    }

    #[test]
    fn detects_expiring_tokens_with_refresh_buffer() {
        let account = account(ProviderType::CodexOAuth);
        assert!(token_expires_soon(&account, 920_001));
        assert!(!token_expires_soon(&account, 919_999));
    }

    #[test]
    fn parses_codex_jwt_identity_and_refresh_update() {
        let id_token = jwt(
            r#"{"sub":"user-123","email":"owner@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acc-123","chatgpt_plan_type":"plus"}}"#,
        );
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "id_token": id_token,
            "token_type": "Bearer",
            "scope": "openid profile email",
            "expires_in": 3600
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let identity = unverified_identity_from_token_response(ProviderType::CodexOAuth, &response);
        assert_eq!(identity.account_id.as_deref(), Some("acc-123"));
        assert_eq!(identity.subject.as_deref(), Some("user-123"));
        assert_eq!(identity.email.as_deref(), Some("owner@example.com"));
        assert_eq!(identity.plan_type.as_deref(), Some("plus"));

        let update = refresh_update_from_verified_openai_token_response(
            &response,
            raw,
            &identity,
            1_000,
            30 * 60 * 1000,
        );
        assert_eq!(update.access_token.as_deref(), Some("access-new"));
        assert_eq!(update.refresh_token.as_deref(), Some("refresh-new"));
        assert_eq!(update.scopes.unwrap(), vec!["openid", "profile", "email"]);
        assert_eq!(update.subscription_level.as_deref(), Some("plus"));
        assert_eq!(update.expires_at, Some(3_601_000));
    }

    #[test]
    fn codex_identity_persists_subscription_expiry_and_ignores_unknown_plan() {
        let id_token = jwt(
            r#"{"chatgpt_account_id":"acc-123","email":"owner@example.com","openai_auth":{"chatgpt_plan_type":"unknown"},"subscription":{"expiresAt":"2026-08-01T00:00:00Z"}}"#,
        );
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "id_token": id_token,
            "token_type": "Bearer"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let identity = unverified_identity_from_token_response(ProviderType::CodexOAuth, &response);
        let update = refresh_update_from_verified_openai_token_response(
            &response,
            raw,
            &identity,
            1_000,
            30 * 60 * 1000,
        );

        assert_eq!(update.subscription_level, None);
        let profile = update.profile.expect("profile");
        assert_eq!(
            profile
                .pointer("/subscription/expiresAt")
                .and_then(Value::as_str),
            Some("2026-08-01T00:00:00Z")
        );
        assert_eq!(
            profile.get("subscriptionExpiresAt").and_then(Value::as_str),
            Some("2026-08-01T00:00:00Z")
        );
    }

    #[test]
    fn chatgpt_account_id_from_jwt_does_not_fall_back_to_user_subject() {
        let nested = jwt(
            r#"{"sub":"user-1","https://api.openai.com/auth":{"chatgpt_account_id":"workspace-1"}}"#,
        );
        assert_eq!(
            chatgpt_account_id_from_jwt(&nested).as_deref(),
            Some("workspace-1")
        );

        let user_only = jwt(r#"{"sub":"user-1","user_id":"user-1"}"#);
        assert!(chatgpt_account_id_from_jwt(&user_only).is_none());
    }

    #[test]
    fn openai_account_record_id_is_stable_and_subject_scoped() {
        let first = openai_account_record_id_from_subject(" user-1 ").unwrap();
        assert_eq!(
            first,
            openai_account_record_id_from_subject("user-1").unwrap()
        );
        assert_ne!(
            first,
            openai_account_record_id_from_subject("user-2").unwrap()
        );
        assert!(first.starts_with("codex-oauth-"));
        assert!(openai_account_record_id_from_subject("  ").is_none());
    }

    #[test]
    fn canonical_openai_identity_merges_verified_sources_and_rejects_conflicts() {
        let id_identity = openai_identity_from_claims(&json!({
            "sub": "user-1",
            "email": "owner@example.com"
        }));
        let access_identity = openai_identity_from_claims(&json!({
            "sub": "user-1",
            "https://api.openai.com/auth": {
                "chatgpt_account_id": "workspace-1",
                "chatgpt_plan_type": "pro"
            },
            "https://api.openai.com/profile": {"email": "owner@example.com"}
        }));
        let merged = merge_verified_openai_identities(id_identity, access_identity).unwrap();
        assert_eq!(merged.subject.as_deref(), Some("user-1"));
        assert_eq!(merged.account_id.as_deref(), Some("workspace-1"));
        assert_eq!(merged.plan_type.as_deref(), Some("pro"));
        assert_eq!(
            canonical_openai_claims(&merged)["chatgpt_account_id"],
            "workspace-1"
        );

        let conflict = merge_verified_openai_identities(
            openai_identity_from_claims(&json!({"sub": "user-1"})),
            openai_identity_from_claims(&json!({"sub": "user-2"})),
        )
        .unwrap_err();
        assert!(conflict.contains("subject"));
    }

    #[test]
    fn codex_token_and_refresh_requests_use_canonical_auth_identity_without_version() {
        let (originator, user_agent) = crate::codex_identity::canonical_auth_identity();
        let exchange = super::build_authorization_code_request(
            ProviderType::CodexOAuth,
            "code",
            super::CODEX_CLI_REDIRECT_URI,
            Some("verifier"),
            "state",
        )
        .unwrap();
        assert_eq!(
            header(&exchange.headers, "user-agent"),
            Some(user_agent.as_str())
        );
        assert_eq!(
            header(&exchange.headers, "originator"),
            Some(originator.as_str())
        );
        assert!(header(&exchange.headers, "version").is_none());

        let refresh = super::build_refresh_request(
            ProviderType::CodexOAuth,
            &account(ProviderType::CodexOAuth),
        )
        .unwrap();
        assert_eq!(
            header(&refresh.headers, "user-agent"),
            Some(user_agent.as_str())
        );
        assert_eq!(
            header(&refresh.headers, "originator"),
            Some(originator.as_str())
        );
        assert!(header(&refresh.headers, "version").is_none());
    }

    fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .rev()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn openai_protocol_fixture_matches_identity_and_oauth_contract() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../assets/contract/openai-oauth-protocol.json"
        ))
        .unwrap();
        let spec = oauth_provider_spec(ProviderType::CodexOAuth).unwrap();
        assert_eq!(
            spec.authorize_url,
            fixture
                .pointer("/oauth/authorizeUrl")
                .and_then(Value::as_str)
        );
        assert_eq!(
            spec.token_urls.first().copied(),
            fixture.pointer("/oauth/tokenUrl").and_then(Value::as_str)
        );
        assert_eq!(
            Some(CODEX_CLI_REDIRECT_URI),
            fixture
                .pointer("/oauth/cliRedirectUri")
                .and_then(Value::as_str)
        );

        for case in fixture["identityCases"].as_array().unwrap() {
            let primary = openai_identity_from_claims(&case["idTokenClaims"]);
            let fallback = openai_identity_from_claims(&case["accessTokenClaims"]);
            if let Some(expected_error) = case.get("mergeError").and_then(Value::as_str) {
                let error = merge_verified_openai_identities(primary, fallback).unwrap_err();
                assert!(error.contains(expected_error), "{}: {error}", case["name"]);
                continue;
            }

            let identity = merge_verified_openai_identities(primary, fallback).unwrap();
            let expected = &case["expected"];
            assert_eq!(
                identity.subject.as_deref(),
                expected.get("subject").and_then(Value::as_str),
                "{}",
                case["name"]
            );
            assert_eq!(
                identity.account_id.as_deref(),
                expected.get("chatgptAccountId").and_then(Value::as_str),
                "{}",
                case["name"]
            );
            assert_eq!(
                identity.plan_type.as_deref(),
                expected.get("planType").and_then(Value::as_str),
                "{}",
                case["name"]
            );
        }
    }

    #[test]
    fn codex_profile_refresh_unknown_plan_preserves_existing_subscription_level() {
        let update = refresh_update_from_profile_response(
            ProviderType::CodexOAuth,
            json!({
                "chatgpt_account_id": "acc-123",
                "email": "owner@example.com",
                "planType": "unknown",
                "subscription": {"expiresAt": "2026-08-01T00:00:00Z"}
            }),
            1_000,
            30 * 60 * 1000,
        );

        assert_eq!(update.subscription_level, None);
        let profile = update.profile.expect("profile");
        assert_eq!(
            profile
                .pointer("/subscription/expiresAt")
                .and_then(Value::as_str),
            Some("2026-08-01T00:00:00Z")
        );
    }

    #[test]
    fn codex_token_response_builds_account_import_input() {
        let id_token = jwt(
            r#"{"sub":"user-123","chatgpt_account_id":"acc-123","email":"owner@example.com","poid":"poid-123","organizations":[{"id":"org-1"}],"openai_auth":{"chatgpt_plan_type":"pro"}}"#,
        );
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "id_token": id_token,
            "token_type": "Bearer",
            "scope": "openid profile email",
            "expires_in": 3600
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let identity = unverified_identity_from_token_response(ProviderType::CodexOAuth, &response);
        let input =
            upsert_input_from_verified_openai_token_response(&response, raw, &identity, 1_000)
                .expect("account input");

        assert_eq!(input.id, openai_account_record_id_from_subject("user-123"));
        assert_eq!(input.provider_type, ProviderType::CodexOAuth);
        assert_eq!(input.email.as_deref(), Some("owner@example.com"));
        assert_eq!(input.refresh_token.as_deref(), Some("refresh-new"));
        assert_eq!(input.scopes, vec!["openid", "profile", "email"]);
        assert_eq!(input.subscription_level.as_deref(), Some("pro"));
        assert_eq!(input.expires_at, Some(3_601_000));
        let profile = input.profile.as_ref().expect("profile");
        assert_eq!(profile["chatgpt_account_id"], json!("acc-123"));
        assert_eq!(profile["chatgptAccountId"], json!("acc-123"));
        assert_eq!(profile["poid"], json!("poid-123"));
        assert_eq!(profile["organizations"][0]["id"], json!("org-1"));
    }

    #[test]
    fn codex_account_import_rejects_missing_refresh_token_or_account_id() {
        let id_token =
            jwt(r#"{"sub":"user-123","chatgpt_account_id":"acc-123","email":"owner@example.com"}"#);
        let raw = json!({
            "access_token": "access-new",
            "id_token": id_token,
            "expires_in": 3600
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let identity = unverified_identity_from_token_response(ProviderType::CodexOAuth, &response);
        let error =
            upsert_input_from_verified_openai_token_response(&response, raw, &identity, 1_000)
                .expect_err("missing refresh token");
        assert!(error.message.contains("refresh_token"));

        let raw = json!({
            "access_token": "plain-access-token",
            "refresh_token": "refresh-new"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let error = upsert_input_from_verified_openai_token_response(
            &response,
            raw,
            &OAuthIdentity::default(),
            1_000,
        )
        .expect_err("missing account id");
        assert!(error.message.contains("chatgpt_account_id"));

        let raw = json!({
            "access_token": "plain-access-token",
            "refresh_token": "refresh-new"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let error = upsert_input_from_verified_openai_token_response(
            &response,
            raw,
            &OAuthIdentity {
                account_id: Some("workspace-only".to_string()),
                ..Default::default()
            },
            1_000,
        )
        .expect_err("missing subject");
        assert!(error.message.contains("subject"));
    }

    #[test]
    fn claude_token_response_import_uses_email_then_account_uuid() {
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "expires_in": 3600,
            "account": {"uuid": "claude-account-uuid", "email_address": "owner@example.com"},
            "organization": {"uuid": "org-uuid"}
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::ClaudeOAuth,
            &response,
            raw,
            Some(json!({
                "accountUUID": "claude-account-uuid",
                "organizationUUID": "org-uuid",
                "organizationName": "Example",
                "organizationType": "team",
                "organizationRateLimitTier": "tier-2",
                "bootstrapRefreshedAt": 999
            })),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(input.id.as_deref(), Some("owner@example.com"));
        assert_eq!(input.email.as_deref(), Some("owner@example.com"));
        assert_eq!(input.refresh_token.as_deref(), Some("refresh-new"));
        assert_eq!(input.expires_at, Some(3_601_000));
        assert_eq!(
            input
                .profile
                .as_ref()
                .and_then(|value| value["organizationUUID"].as_str()),
            Some("org-uuid")
        );
        assert_eq!(
            input
                .profile
                .as_ref()
                .and_then(|value| value["source"].as_str()),
            Some("login_exchange")
        );
    }

    #[test]
    fn claude_inference_only_token_is_explicitly_access_only() {
        let raw = json!({
            "access_token": "setup-token-secret",
            "scope": "user:inference user:ccr_inference user:file_upload"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::ClaudeOAuth,
            &response,
            raw,
            None,
            1_000,
            30 * 60 * 1000,
        )
        .expect("inference-only setup token");

        assert!(input.id.as_deref().unwrap().starts_with("claude-setup-"));
        assert_eq!(input.refresh_token, None);
        assert_eq!(input.expires_at, None);
        assert_eq!(
            input.profile.as_ref().unwrap()["credentialCapability"],
            "access_only_setup_token"
        );
        assert_eq!(
            input.profile.as_ref().unwrap()["profileEnrichment"],
            "fail_soft"
        );
        assert_eq!(
            input.scopes,
            vec!["user:inference", "user:ccr_inference", "user:file_upload"]
        );
    }

    #[test]
    fn claude_inference_only_scope_requires_inference_and_excludes_profile_scopes() {
        assert!(claude_scope_is_inference_only(Some(
            "user:inference user:ccr_inference user:file_upload"
        )));
        assert!(!claude_scope_is_inference_only(Some(
            "user:inference user:profile"
        )));
        assert!(!claude_scope_is_inference_only(Some(
            "user:inference user:office"
        )));
        assert!(!claude_scope_is_inference_only(Some("user:file_upload")));
        assert!(!claude_scope_is_inference_only(None));
    }

    #[test]
    fn claude_missing_refresh_is_not_inferred_as_setup_token_without_scope() {
        let raw = json!({"access_token": "ambiguous-token"});
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let error = upsert_input_from_login_response(
            ProviderType::ClaudeOAuth,
            &response,
            raw,
            None,
            1_000,
            30 * 60 * 1000,
        )
        .expect_err("missing explicit inference-only scope");
        assert!(error.message.contains("account id") || error.message.contains("refresh_token"));
    }

    #[test]
    fn claude_profile_refresh_resolves_max_multiplier_labels() {
        for (rate_limit_tier, expected_type, expected_label) in [
            ("default_claude_max_5x", "claude_max_5x", "Claude Max 5x"),
            ("default_claude_max_20x", "claude_max_20x", "Claude Max 20x"),
        ] {
            let update = refresh_update_from_profile_response(
                ProviderType::ClaudeOAuth,
                json!({
                    "accountUUID": "claude-account-uuid",
                    "email": "owner@example.com",
                    "organizationType": "claude_max",
                    "organizationRateLimitTier": rate_limit_tier,
                }),
                1_000,
                30 * 60 * 1000,
            );

            assert_eq!(update.subscription_level.as_deref(), Some(expected_label));
            let profile = update.profile.unwrap();
            assert_eq!(profile["planType"], expected_type);
            assert_eq!(profile["planLabel"], expected_label);
            assert_eq!(
                profile["claudeSubscriptionEvidence"]["source"],
                "bootstrap_rate_limit_tier"
            );
        }
    }

    #[test]
    fn claude_login_persists_resolved_max_multiplier() {
        let token_raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "expires_in": 3600,
            "account": {
                "uuid": "claude-account-uuid",
                "email_address": "owner@example.com"
            }
        });
        let response: OAuthTokenResponse = serde_json::from_value(token_raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::ClaudeOAuth,
            &response,
            token_raw,
            Some(json!({
                "accountUUID": "claude-account-uuid",
                "email": "owner@example.com",
                "organizationType": "claude_max",
                "organizationRateLimitTier": "default_claude_max_20x",
                "bootstrapRefreshedAt": 999
            })),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(input.subscription_level.as_deref(), Some("Claude Max 20x"));
        let profile = input.profile.unwrap();
        assert_eq!(profile["planType"], "claude_max_20x");
        assert_eq!(profile["planLabel"], "Claude Max 20x");
    }

    #[test]
    fn agy_login_import_uses_userinfo_email() {
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "expires_in": 3600
        });
        let profile = json!({
            "email": "gemini@example.com",
            "name": "Gemini Owner",
            "picture": "https://example.com/avatar.png"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::AgyOAuth,
            &response,
            raw,
            Some(profile.clone()),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(input.id.as_deref(), Some("gemini@example.com"));
        assert_eq!(input.email.as_deref(), Some("gemini@example.com"));
        assert_eq!(
            input
                .profile
                .as_ref()
                .and_then(|value| value["profileRaw"]["name"].as_str()),
            Some("Gemini Owner")
        );
        assert_eq!(
            input
                .raw
                .as_ref()
                .and_then(|value| value["profile"]["email"].as_str()),
            Some("gemini@example.com")
        );
    }

    #[test]
    fn antigravity_login_import_marks_project_enrichment_deferred() {
        let raw = json!({
            "access_token": "access-new",
            "refresh_token": "refresh-new",
            "expires_in": 3600
        });
        let profile = json!({"email": "agy@example.com", "name": "Agy Owner"});
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::AntigravityOAuth,
            &response,
            raw,
            Some(profile),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(input.id.as_deref(), Some("agy@example.com"));
        assert_eq!(
            input
                .profile
                .as_ref()
                .and_then(|value| value["postExchangeEnrichment"].as_str()),
            Some("project_and_tier_deferred_to_quota_refresh")
        );
    }

    #[test]
    fn cursor_poll_response_import_uses_workos_subject_hash_id() {
        let access_token = jwt(r#"{"sub":"workos-subject","email":"cursor@example.com"}"#);
        let raw = json!({
            "accessToken": access_token,
            "refreshToken": "refresh-new",
            "email": "cursor@example.com"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::CursorOAuth,
            &response,
            raw,
            None,
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(
            input.id,
            cursor_account_id_from_stable_subject("workos-subject")
        );
        assert_eq!(input.email.as_deref(), Some("cursor@example.com"));
        assert_eq!(input.refresh_token.as_deref(), Some("refresh-new"));
    }

    #[test]
    fn cursor_login_import_persists_dashboard_account_and_membership() {
        let access_token = jwt(r#"{"sub":"workos-subject"}"#);
        let raw = json!({
            "accessToken": access_token,
            "refreshToken": "refresh-new"
        });
        let profile = json!({
            "userEmail": "owner@example.com",
            "stripeStatus": {"membershipType": "pro_plus"}
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::CursorOAuth,
            &response,
            raw,
            Some(profile),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(input.email.as_deref(), Some("owner@example.com"));
        assert_eq!(input.subscription_level.as_deref(), Some("Cursor Pro+"));
        let stored_profile = input.profile.expect("profile");
        assert_eq!(stored_profile["email"], "owner@example.com");
        assert_eq!(stored_profile["planType"], "Cursor Pro+");
        assert_eq!(
            stored_profile["profileRaw"]["stripeStatus"]["membershipType"],
            "pro_plus"
        );
    }

    #[test]
    fn cursor_profile_refresh_persists_dashboard_account_and_membership() {
        let update = refresh_update_from_profile_response(
            ProviderType::CursorOAuth,
            json!({
                "userEmail": "owner@example.com",
                "stripeStatus": {"membershipType": "pro_plus"}
            }),
            1_000,
            30 * 60 * 1000,
        );

        assert_eq!(update.email.as_deref(), Some("owner@example.com"));
        assert_eq!(update.subscription_level.as_deref(), Some("Cursor Pro+"));
        let profile = update.profile.expect("profile");
        assert_eq!(profile["email"], "owner@example.com");
        assert_eq!(profile["planType"], "Cursor Pro+");
        assert_eq!(profile["raw"]["stripeStatus"]["membershipType"], "pro_plus");
    }

    #[test]
    fn cursor_login_import_uses_profile_subject_when_tokens_have_no_subject() {
        let raw = json!({
            "accessToken": "access-new",
            "refreshToken": "refresh-new",
            "email": "cursor@example.com"
        });
        let profile = json!({
            "sub": "profile-workos-subject",
            "email": "cursor@example.com"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::CursorOAuth,
            &response,
            raw,
            Some(profile),
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(
            input.id,
            cursor_account_id_from_stable_subject("profile-workos-subject")
        );
    }

    #[test]
    fn cursor_poll_response_import_falls_back_to_refresh_token_hash_id() {
        let id_token = jwt(r#"{"email":"cursor@example.com"}"#);
        let raw = json!({
            "accessToken": "access-new",
            "refreshToken": "refresh-new",
            "idToken": id_token,
            "email": "cursor@example.com"
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let input = upsert_input_from_login_response(
            ProviderType::CursorOAuth,
            &response,
            raw,
            None,
            1_000,
            30 * 60 * 1000,
        )
        .expect("account input");

        assert_eq!(
            input.id.as_deref(),
            Some(cursor_account_id_from_refresh_token("refresh-new").as_str())
        );
        assert_eq!(input.email.as_deref(), Some("cursor@example.com"));
        assert_eq!(input.refresh_token.as_deref(), Some("refresh-new"));
        assert!(input
            .id_token
            .as_deref()
            .is_some_and(|value| { value.contains("eyJlbWFpbCI6ImN1cnNvckBleGFtcGxlLmNvbSJ9") }));
    }

    #[test]
    fn parses_camel_case_token_response_and_access_token_identity() {
        let access_token = jwt(
            r#"{"sub":"subject-123","https://api.openai.com/auth":{"chatgpt_account_id":"workspace-123","chatgpt_plan_type":"team"},"https://api.openai.com/profile":{"email":"owner@example.com"}}"#,
        );
        let raw = json!({
            "accessToken": access_token,
            "refreshToken": "refresh-new",
            "tokenType": "Bearer",
            "expiresIn": 120
        });
        let response: OAuthTokenResponse = serde_json::from_value(raw.clone()).unwrap();
        let identity = unverified_identity_from_token_response(ProviderType::CodexOAuth, &response);

        assert_eq!(identity.account_id.as_deref(), Some("workspace-123"));
        assert_eq!(identity.subject.as_deref(), Some("subject-123"));
        assert_eq!(identity.email.as_deref(), Some("owner@example.com"));
        assert_eq!(identity.plan_type.as_deref(), Some("team"));

        let update = refresh_update_from_verified_openai_token_response(
            &response,
            raw,
            &identity,
            10,
            30 * 60 * 1000,
        );
        assert_eq!(update.token_type.as_deref(), Some("Bearer"));
        assert_eq!(update.expires_at, Some(120_010));
        assert_eq!(update.subscription_level.as_deref(), Some("team"));
    }

    #[test]
    fn classifies_refresh_errors_and_race_recovery() {
        let error = classify_oauth_error(
            Some(400),
            r#"{"error":"invalid_grant","error_description":"refresh token already used"}"#,
        );
        assert_eq!(error.kind, OAuthErrorKind::InvalidGrant);
        assert!(error.refresh_token_may_have_rotated);
        assert!(error.immediate_relogin);
        assert_eq!(error.message, "refresh token already used");
        assert!(is_refresh_race_recoverable(&error));

        let pending = classify_oauth_error(Some(400), r#"{"error":"authorization_pending"}"#);
        assert_eq!(pending.kind, OAuthErrorKind::AuthorizationPending);
        assert!(pending.retryable);

        let slow_down = classify_oauth_error(Some(400), r#"{"error":"slow_down"}"#);
        assert_eq!(slow_down.kind, OAuthErrorKind::AuthorizationPending);
        assert!(slow_down.retryable);
    }

    #[test]
    fn classifies_provider_oauth_error_matrix() {
        let denied = classify_oauth_error(Some(403), r#"{"error":"access_denied"}"#);
        assert_eq!(denied.kind, OAuthErrorKind::AccessDenied);
        assert!(!denied.retryable);

        let expired = classify_oauth_error(Some(400), r#"{"error":"expired_token"}"#);
        assert_eq!(expired.kind, OAuthErrorKind::ExpiredToken);
        assert!(!expired.retryable);

        let limited = classify_oauth_error(Some(429), r#"{"message":"rate limit exceeded"}"#);
        assert_eq!(limited.kind, OAuthErrorKind::RateLimited);
        assert!(limited.retryable);

        let upstream = classify_oauth_error(Some(502), "bad gateway");
        assert_eq!(upstream.kind, OAuthErrorKind::ProviderRejected);
        assert!(upstream.retryable);

        let unauthorized = classify_oauth_error(Some(401), r#"{"message":"unauthorized"}"#);
        assert_eq!(unauthorized.kind, OAuthErrorKind::InvalidGrant);
        assert!(unauthorized.refresh_token_may_have_rotated);
        assert!(!unauthorized.immediate_relogin);
    }

    #[test]
    fn profile_request_exists_only_for_endpoint_based_providers() {
        assert!(build_profile_request(ProviderType::CodexOAuth, "token").is_none());
        assert!(build_profile_request(ProviderType::CursorOAuth, "token").is_none());
        let request = build_cursor_profile_request("token", "workos-user").unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.url, "https://cursor.com/api/auth/me");
        assert!(request.headers.iter().any(|(name, value)| {
            name == "Cookie" && value == "WorkosCursorSessionToken=workos-user::token"
        }));
    }

    #[test]
    fn ac6_ac7_refresh_requests_are_server_native_refresh_ready() {
        let gemini = build_refresh_request(
            ProviderType::AgyOAuth,
            &account_with_raw(
                ProviderType::AgyOAuth,
                json!({"clientId":"gemini-client-fixture","clientSecret":"gemini-secret-fixture"}),
            ),
        )
        .expect("gemini request");
        assert_eq!(gemini.url, "https://oauth2.googleapis.com/token");
        assert_eq!(gemini.body_format, OAuthRequestBodyFormat::Form);
        assert_eq!(gemini.body["client_id"], "gemini-client-fixture");
        assert_eq!(gemini.body["client_secret"], "gemini-secret-fixture");

        let cursor = build_refresh_request(
            ProviderType::CursorOAuth,
            &account_with_raw(
                ProviderType::CursorOAuth,
                json!({"clientId":"cursor-client-fixture"}),
            ),
        )
        .expect("cursor request");
        assert_eq!(
            cursor.url,
            "https://api2.cursor.sh/auth/exchange_user_api_key"
        );
        assert_eq!(cursor.body_format, OAuthRequestBodyFormat::Json);
        assert_eq!(cursor.body, json!({}));
        assert!(cursor.body.get("client_secret").is_none());
        assert!(cursor
            .headers
            .iter()
            .any(|(name, value)| { name == "Authorization" && value == "Bearer refresh-token" }));
        assert!(cursor.headers.iter().any(|(name, value)| {
            name == "User-Agent" && value == "Cursor/1.1.6 (tokenswitch browser login)"
        }));

        let antigravity = build_refresh_request(
            ProviderType::AntigravityOAuth,
            &account_with_raw(
                ProviderType::AntigravityOAuth,
                json!({"clientId":"antigravity-client-fixture","clientSecret":"antigravity-secret-fixture"}),
            ),
        )
        .expect("antigravity request");
        assert_eq!(antigravity.url, "https://oauth2.googleapis.com/token");
        assert_eq!(antigravity.body_format, OAuthRequestBodyFormat::Form);
        assert_eq!(
            antigravity.body["client_secret"],
            "antigravity-secret-fixture"
        );
    }

    #[test]
    fn oauth_specs_enable_refresh_without_claiming_browser_login() {
        let codex = oauth_provider_spec(ProviderType::CodexOAuth).unwrap();
        assert_eq!(codex.stage, OAuthSupportStage::NativeRefreshProfile);

        for provider_type in [
            ProviderType::ClaudeOAuth,
            ProviderType::CursorOAuth,
            ProviderType::AntigravityOAuth,
            ProviderType::AgyOAuth,
        ] {
            let spec = oauth_provider_spec(provider_type).unwrap();
            assert_eq!(spec.stage, OAuthSupportStage::NativeRefreshProfile);
            assert!(!spec.token_urls.is_empty());
        }

        for provider_type in [
            ProviderType::GeminiCli,
            ProviderType::DeepSeekAccount,
            ProviderType::CursorApiKey,
            ProviderType::OllamaCloud,
            ProviderType::AwsBedrock,
            ProviderType::Nvidia,
            ProviderType::DeepSeekApi,
        ] {
            let spec = oauth_provider_spec(provider_type).unwrap();
            assert_eq!(spec.stage, OAuthSupportStage::ManualImportOnly);
            assert!(spec.token_urls.is_empty());
        }

        let kiro = oauth_provider_spec(ProviderType::KiroOAuth).unwrap();
        assert_eq!(kiro.stage, OAuthSupportStage::NativeRefreshProfile);
        assert!(kiro.token_urls.is_empty());

        let copilot = oauth_provider_spec(ProviderType::GitHubCopilot).unwrap();
        assert_eq!(copilot.stage, OAuthSupportStage::NativeRefreshProfile);
        assert!(copilot.token_urls.is_empty());
    }

    #[test]
    fn oauth_specs_publish_refresh_and_quota_execution_truth() {
        let cases = [
            (
                ProviderType::ClaudeOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::CodexOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::GrokOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::GeminiCli,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::CachedOnly,
            ),
            (
                ProviderType::GitHubCopilot,
                OAuthRefreshCapability::ProviderDynamic,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::DeepSeekAccount,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::CachedOnly,
            ),
            (
                ProviderType::KiroOAuth,
                OAuthRefreshCapability::ProviderDynamic,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::KimiCode,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::CursorOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::ImportedSnapshot,
            ),
            (
                ProviderType::CursorApiKey,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::ImportedSnapshot,
            ),
            (
                ProviderType::AntigravityOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::AgyOAuth,
                OAuthRefreshCapability::OAuthRequest,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::OllamaCloud,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::LiveRefresh,
            ),
            (
                ProviderType::AwsBedrock,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::CachedOnly,
            ),
            (
                ProviderType::Nvidia,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::CachedOnly,
            ),
            (
                ProviderType::DeepSeekApi,
                OAuthRefreshCapability::Unavailable,
                OAuthQuotaCapability::CachedOnly,
            ),
        ];

        assert_eq!(cases.len(), 16);
        for (provider_type, refresh_capability, quota_capability) in cases {
            let spec = oauth_provider_spec(provider_type).expect("provider spec");
            assert_eq!(
                spec.refresh_capability, refresh_capability,
                "{provider_type:?}"
            );
            assert_eq!(spec.quota_capability, quota_capability, "{provider_type:?}");
        }
    }

    #[test]
    fn ollama_cloud_quota_does_not_emit_fake_zero_percent() {
        assert!(quota_from_provider_snapshot(ProviderType::OllamaCloud, &json!({})).is_none());
        assert!(quota_from_provider_snapshot(
            ProviderType::OllamaCloud,
            &json!({"quotaPercent": 0})
        )
        .is_none());

        let quota =
            quota_from_provider_snapshot(ProviderType::CursorOAuth, &json!({"quotaPercent": 42.0}))
                .expect("cursor quota");
        assert_eq!(quota.tiers[0].utilization, Some(0.42));
    }

    #[test]
    fn provider_quota_snapshot_parses_nested_percent_and_reset() {
        let quota = quota_from_provider_snapshot(
            ProviderType::CodexOAuth,
            &json!({"usage":{"quotaPercent": 125.0},"quota":{"resetAt": 1_234_567}}),
        )
        .expect("quota");

        assert_eq!(quota.tiers[0].utilization, Some(1.0));
        assert_eq!(quota.tiers[0].resets_at, Some(1_234_567));
        assert!(quota_from_provider_snapshot(ProviderType::CodexOAuth, &json!({})).is_none());
    }
}
