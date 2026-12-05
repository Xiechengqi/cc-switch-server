use axum::http::HeaderMap;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::api::error::ApiError;
use crate::domain::providers::model::ProviderType;
use crate::state::ServerState;

pub(crate) async fn require_session(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    require_web_admin_session(state, headers).await.map(|_| ())
}

pub(crate) async fn require_web_admin_session(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<WebAdminPrincipal, ApiError> {
    resolve_web_admin_principal(state, headers)
        .await?
        .ok_or_else(|| ApiError::unauthorized("missing or invalid bearer token"))
}

pub(crate) async fn resolve_web_admin_principal(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<Option<WebAdminPrincipal>, ApiError> {
    if let Some(user_email) = router_web_user_email(headers) {
        let (owner, grant, live) = state.market_workspace.access();
        let label = headers
            .get("x-tokenswitch-client-tunnel-subdomain")
            .and_then(|value| value.to_str().ok());
        let source = if let Some(grant) = grant.as_ref().filter(|g| label == Some(g.alias.as_str()))
        {
            if !live || grant.tenant_email != user_email {
                return Ok(None);
            }
            WebPrincipalSource::LeaseTenant
        } else if state.market_workspace.management_locked()
            || owner.as_ref().is_some_and(|owner| owner != &user_email)
        {
            return Ok(None);
        } else {
            WebPrincipalSource::Router
        };
        return Ok(Some(WebAdminPrincipal {
            source,
            user_email,
            role: router_web_role(headers),
            session_id: None,
        }));
    }

    if state.market_workspace.management_locked() {
        return Ok(None);
    }

    let Some(token) = bearer_token(headers) else {
        return Ok(None);
    };

    if let Ok(Some(principal)) = state.web_auth.authenticate_access_token(token) {
        return Ok(Some(WebAdminPrincipal {
            source: WebPrincipalSource::LocalOwner,
            user_email: principal.user_email,
            role: principal.role,
            session_id: Some(principal.session_id),
        }));
    }

    if state
        .sessions
        .read()
        .await
        .iter()
        .any(|session| session.token == token)
    {
        let config = state.config.read().await;
        return Ok(Some(WebAdminPrincipal {
            source: WebPrincipalSource::LocalOwner,
            user_email: config
                .owner
                .email
                .clone()
                .unwrap_or_else(|| "local-admin@tokenswitch.local".to_string()),
            role: "admin".to_string(),
            session_id: None,
        }));
    }

    let config = state.config.read().await;
    if config.verify_api_token(token) {
        return Ok(Some(WebAdminPrincipal {
            source: WebPrincipalSource::LocalOwner,
            user_email: config
                .owner
                .email
                .clone()
                .unwrap_or_else(|| "local-admin@tokenswitch.local".to_string()),
            role: "admin".to_string(),
            session_id: None,
        }));
    }

    Ok(None)
}

pub(crate) fn is_router_delegated_session(headers: &HeaderMap) -> bool {
    router_web_user_email(headers).is_some()
}

pub(crate) async fn require_local_server_owner_session(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<WebAdminPrincipal, ApiError> {
    if is_router_delegated_session(headers) {
        return Err(ApiError::forbidden(
            "only local server owner can change this setting",
        ));
    }
    require_web_admin_session(state, headers).await
}

pub(crate) fn router_web_user_email(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-tokenswitch-web-user-email")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase())
}

pub(crate) fn router_web_role(headers: &HeaderMap) -> String {
    headers
        .get("x-tokenswitch-web-role")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("owner")
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WebPrincipalSource {
    LocalOwner,
    Router,
    LeaseTenant,
}

#[derive(Debug, Clone)]
pub(crate) struct WebAdminPrincipal {
    pub(crate) source: WebPrincipalSource,
    user_email: String,
    role: String,
    session_id: Option<String>,
}

impl WebAdminPrincipal {
    pub(crate) fn user_email(&self) -> &str {
        &self.user_email
    }

    #[allow(dead_code)]
    pub(crate) fn role(&self) -> &str {
        &self.role
    }

    pub(crate) fn oauth_binding_id(&self) -> String {
        format!(
            "{}:{}",
            self.user_email.trim().to_ascii_lowercase(),
            self.role.trim().to_ascii_lowercase()
        )
    }

    pub(crate) fn oauth_login_binding_id(
        &self,
        provider_type: ProviderType,
        state: &ServerState,
        headers: &HeaderMap,
    ) -> String {
        let principal = self.oauth_binding_id();
        if provider_type != ProviderType::AgyOAuth {
            return principal;
        }
        let binding = match self.source {
            WebPrincipalSource::LocalOwner => {
                // The persistent session ID survives rotation of its access token.
                serde_json::json!([
                    "local",
                    principal,
                    self.session_id,
                    self.session_id
                        .is_none()
                        .then(|| bearer_token(headers))
                        .flatten()
                ])
            }
            WebPrincipalSource::Router | WebPrincipalSource::LeaseTenant => {
                // Ingress middleware sets these fields only after verifying the signature.
                let host = headers
                    .get("x-tokenswitch-client-tunnel-host")
                    .and_then(|value| value.to_str().ok());
                let installation = headers
                    .get("x-tokenswitch-installation-id")
                    .and_then(|value| value.to_str().ok());
                serde_json::json!([
                    "router",
                    principal,
                    installation,
                    host,
                    state.market_workspace.boot_lease
                ])
            }
        };
        format!("{:x}", Sha256::digest(binding.to_string()))
    }
}

pub(crate) async fn require_event_session(
    state: &ServerState,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    if resolve_web_admin_principal(state, headers).await?.is_some() {
        return Ok(());
    }
    if state.market_workspace.management_locked() {
        return Err(ApiError::forbidden("current tenant required"));
    }
    if let Some(token) = bearer_token(headers) {
        if state
            .web_auth
            .authenticate_access_token(token)
            .ok()
            .flatten()
            .is_some()
        {
            return Ok(());
        }
        let config = state.config.read().await;
        if config.verify_api_token(token) {
            return Ok(());
        }
        return require_session_token(state, token).await;
    }
    Err(ApiError::unauthorized("missing bearer token"))
}

pub(crate) async fn require_session_token(
    state: &ServerState,
    token: &str,
) -> Result<(), ApiError> {
    if state
        .sessions
        .read()
        .await
        .iter()
        .any(|session| session.token == token)
    {
        Ok(())
    } else {
        Err(ApiError::unauthorized("invalid bearer token"))
    }
}

pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

pub(crate) fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue};

    use super::bearer_token;

    #[test]
    fn bearer_token_accepts_only_bearer_authorization() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer token-1"),
        );
        assert_eq!(bearer_token(&headers), Some("token-1"));

        headers.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Basic token-1"),
        );
        assert_eq!(bearer_token(&headers), None);
    }
}
