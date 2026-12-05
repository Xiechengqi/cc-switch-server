use super::oauth::{
    OAuthAuthorizeFlow, OAuthProfileStrategy, OAuthProviderSpec, OAuthQuotaCapability,
    OAuthQuotaStrategy, OAuthRefreshCapability, OAuthRequestBodyFormat, OAuthSupportStage,
    OAuthTokenResponse,
};
use super::store::Account;
use crate::domain::providers::model::ProviderType;

pub const CALLBACK: &str = "https://antigravity.google/oauth-callback";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub(super) const MISSING_REGISTRATION: &str = "This build lacks the Antigravity OAuth registration";
const SCOPE: &str = "openid https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs https://www.googleapis.com/auth/aicode";

pub(super) fn registration() -> Option<(&'static str, &'static str)> {
    let client_id = option_env!("TOKENSWITCH_BUNDLED_AGY_CLIENT_ID")?.trim();
    let client_secret = option_env!("TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET")?.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        return None;
    }
    Some((client_id, client_secret))
}

pub fn client_id() -> Option<&'static str> {
    registration().map(|(client_id, _)| client_id)
}

pub fn issued_to_this_client(account: &Account) -> bool {
    let Some(client_id) = client_id() else {
        return false;
    };
    account.provider_type == ProviderType::AgyOAuth
        && account
            .profile
            .as_ref()
            .and_then(|p| p.get("agyWebClientId"))
            .and_then(|id| id.as_str())
            == Some(client_id)
}

pub(crate) fn validate_token_response(
    response: &OAuthTokenResponse,
    require_refresh_token: bool,
) -> Result<(), &'static str> {
    let usable = |token: &str| {
        !token.is_empty()
            && !token
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
    };
    if !usable(&response.access_token) || response.expires_in.is_none_or(|seconds| seconds <= 0) {
        return Err("Google did not return a usable Antigravity access token with an expiry");
    }
    match response.refresh_token.as_deref() {
        Some(token) if usable(token) => Ok(()),
        None if !require_refresh_token => Ok(()),
        _ => Err("Google did not return a usable Antigravity refresh token"),
    }
}

pub(super) fn spec() -> Option<OAuthProviderSpec> {
    Some(OAuthProviderSpec {
        provider_type: ProviderType::AgyOAuth,
        stage: OAuthSupportStage::NativeRefreshProfile,
        authorize_url: Some("https://accounts.google.com/o/oauth2/v2/auth"),
        authorize_flow: OAuthAuthorizeFlow::AuthorizationCodePkce,
        authorize_scope: Some(SCOPE),
        token_urls: &[TOKEN_URL],
        token_body_format: OAuthRequestBodyFormat::Form,
        client_id: Some(client_id()?),
        client_id_env: None,
        // Specs are exposed by the capabilities API. Only construct the secret-bearing token request privately.
        client_secret: None,
        client_secret_env: None,
        refresh_scope: None,
        user_agent: None,
        profile_url: Some("https://www.googleapis.com/oauth2/v1/userinfo"),
        profile_strategy: OAuthProfileStrategy::UserInfoEndpoint,
        quota_strategy: OAuthQuotaStrategy::NotAvailable,
        refresh_capability: OAuthRefreshCapability::OAuthRequest,
        quota_capability: OAuthQuotaCapability::Unavailable,
    })
}
