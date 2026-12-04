use std::collections::BTreeMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::domain::accounts::oauth::{
    build_authorize_url_for_client, build_code_request_for_client, oauth_provider_spec,
    provider_login_request_shape_available, provider_token_exchange_available, AgyOAuthClient,
    OAuthAuthorizeFlow, OAuthHttpRequest, OAuthSupportStage, AGY_WEB_PASTE_REDIRECT_URI,
};
use crate::domain::providers::model::ProviderType;

const LOGIN_SESSION_TTL_MS: i64 = 5 * 60 * 1000;
const EXPIRED_SESSION_RETENTION_MS: i64 = 5 * 60 * 1000;

#[derive(Debug, Default)]
pub struct OAuthLoginStore {
    sessions: BTreeMap<String, OAuthLoginSession>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct OAuthLoginSession {
    session_id: String,
    provider_type: ProviderType,
    state: String,
    code_verifier: String,
    code_challenge: String,
    authorize_url: String,
    redirect_uri: Option<String>,
    flow: OAuthAuthorizeFlow,
    stage: OAuthSupportStage,
    created_at_ms: i64,
    expires_at_ms: i64,
    status: OAuthLoginStatus,
    authorization_code: Option<String>,
    completed_account_id: Option<String>,
    principal_id: Option<String>,
    agy_client: Option<AgyOAuthClient>,
    uploaded_agy_client: bool,
}

impl OAuthLoginSession {
    fn is_agy_web_paste(&self) -> bool {
        self.provider_type == ProviderType::AgyOAuth
            && self.redirect_uri.as_deref() == Some(AGY_WEB_PASTE_REDIRECT_URI)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthSessionPollState {
    Pending,
    Ready,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthLoginStatus {
    Pending,
    TokenRequestPreviewed,
    TokenExchangeStarted,
    TokenExchanged,
    Cancelled,
    Expired,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthLoginStart {
    pub provider_type: ProviderType,
    pub method: &'static str,
    pub session_id: String,
    pub state: String,
    pub authorize_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    pub code_challenge: String,
    pub code_challenge_method: &'static str,
    pub flow: OAuthAuthorizeFlow,
    pub status: OAuthLoginStatus,
    pub server_native_stage: OAuthSupportStage,
    pub expires_at_ms: i64,
    pub token_exchange_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub requires_agy_client_config: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthLoginFinish {
    #[serde(skip)]
    pub(crate) uploaded_agy_client: bool,
    pub provider_type: ProviderType,
    pub method: &'static str,
    pub session_id: String,
    pub state: String,
    pub flow: OAuthAuthorizeFlow,
    pub status: OAuthLoginStatus,
    pub token_exchange_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_request: Option<OAuthHttpRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_import_hint: Option<Value>,
    pub message: String,
}

#[derive(Debug, Clone, Copy)]
pub struct OAuthLoginFinishAttempt<'a> {
    pub session_id: Option<&'a str>,
    pub state: Option<&'a str>,
    pub code: Option<&'a str>,
    pub execute_token_exchange: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthLoginCancellation {
    pub provider_type: ProviderType,
    pub session_id: String,
    pub state: String,
    pub status: OAuthLoginStatus,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum OAuthLoginError {
    Unsupported(String),
    NotFound,
    Expired,
    StateMismatch,
    ProviderMismatch,
    PrincipalMismatch,
    MissingCode,
    InvalidPasteCode,
    ClientConfiguration(String),
    AlreadyConsumed,
    Cancelled,
    InvalidTransition,
    RequestShape(String),
}

impl std::fmt::Display for OAuthLoginError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(message) => formatter.write_str(message),
            Self::NotFound => formatter.write_str("oauth login session not found"),
            Self::Expired => formatter.write_str("oauth login session expired"),
            Self::StateMismatch => formatter.write_str("oauth login state does not match session"),
            Self::ProviderMismatch => {
                formatter.write_str("oauth login session provider does not match request")
            }
            Self::PrincipalMismatch => {
                formatter.write_str("oauth login session belongs to another management principal")
            }
            Self::MissingCode => formatter.write_str("authorization code is required"),
            Self::InvalidPasteCode => {
                formatter.write_str("paste only the authorization code displayed by Google")
            }
            Self::AlreadyConsumed => formatter.write_str("oauth login session is already consumed"),
            Self::Cancelled => formatter.write_str("oauth login session was cancelled"),
            Self::InvalidTransition => {
                formatter.write_str("oauth login session is not ready for this transition")
            }
            Self::RequestShape(message) => formatter.write_str(message),
            Self::ClientConfiguration(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for OAuthLoginError {}

impl OAuthLoginStore {
    pub fn start(
        &mut self,
        provider_type: ProviderType,
        redirect_uri: Option<String>,
        now_ms: i64,
    ) -> Result<OAuthLoginStart, OAuthLoginError> {
        self.start_internal(provider_type, redirect_uri, None, None, now_ms)
    }

    pub fn start_for_principal(
        &mut self,
        provider_type: ProviderType,
        redirect_uri: Option<String>,
        principal_id: String,
        now_ms: i64,
    ) -> Result<OAuthLoginStart, OAuthLoginError> {
        self.start_internal(
            provider_type,
            redirect_uri,
            Some(principal_id),
            None,
            now_ms,
        )
    }

    pub(crate) fn start_with_agy_client(
        &mut self,
        principal_id: String,
        client: AgyOAuthClient,
        now_ms: i64,
    ) -> Result<OAuthLoginStart, OAuthLoginError> {
        client
            .validate_upload()
            .map_err(|e| OAuthLoginError::ClientConfiguration(e.into()))?;
        self.start_internal(
            ProviderType::AgyOAuth,
            Some(AGY_WEB_PASTE_REDIRECT_URI.to_owned()),
            Some(principal_id),
            Some(client),
            now_ms,
        )
    }

    fn start_internal(
        &mut self,
        provider_type: ProviderType,
        redirect_uri: Option<String>,
        principal_id: Option<String>,
        uploaded_client: Option<AgyOAuthClient>,
        now_ms: i64,
    ) -> Result<OAuthLoginStart, OAuthLoginError> {
        self.cleanup_expired(now_ms);
        if !provider_login_request_shape_available(provider_type) {
            return Err(OAuthLoginError::Unsupported(format!(
                "{} browser login request shape is not available",
                provider_type.as_str()
            )));
        }
        let spec = oauth_provider_spec(provider_type).ok_or_else(|| {
            OAuthLoginError::Unsupported(format!(
                "{} does not have an oauth provider spec",
                provider_type.as_str()
            ))
        })?;
        let session_id = generate_base64url_token();
        let state = generate_base64url_token();
        let code_verifier = generate_pkce_verifier(provider_type);
        let code_challenge = generate_code_challenge(&code_verifier);
        let effective_redirect_uri = redirect_uri.filter(|value| !value.trim().is_empty());
        let uploaded_agy_client = uploaded_client.is_some();
        let agy_client = uploaded_client
            .or_else(|| (provider_type == ProviderType::AgyOAuth).then(AgyOAuthClient::configured));
        let requires_agy_client_config = agy_client
            .as_ref()
            .is_some_and(AgyOAuthClient::needs_secret);
        if requires_agy_client_config
            && effective_redirect_uri.as_deref() != Some(AGY_WEB_PASTE_REDIRECT_URI)
        {
            return Err(OAuthLoginError::ClientConfiguration(
                "Agy localhost login requires TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET".into(),
            ));
        }
        let authorize_url = build_authorize_url_for_client(
            provider_type,
            effective_redirect_uri.as_deref(),
            Some(&code_challenge),
            &state,
            agy_client.as_ref(),
        )
        .map_err(|error| OAuthLoginError::RequestShape(error.message))?;
        let expires_at_ms = now_ms.saturating_add(LOGIN_SESSION_TTL_MS);
        let session = OAuthLoginSession {
            session_id: session_id.clone(),
            provider_type,
            state: state.clone(),
            code_verifier,
            code_challenge: code_challenge.clone(),
            authorize_url: authorize_url.clone(),
            redirect_uri: effective_redirect_uri.clone(),
            flow: spec.authorize_flow,
            stage: spec.stage,
            created_at_ms: now_ms,
            expires_at_ms,
            status: OAuthLoginStatus::Pending,
            authorization_code: None,
            completed_account_id: None,
            principal_id,
            agy_client,
            uploaded_agy_client,
        };
        let web_paste = session.is_agy_web_paste();
        if web_paste && session.principal_id.is_none() {
            return Err(OAuthLoginError::PrincipalMismatch);
        }
        self.sessions.insert(session_id.clone(), session);

        Ok(OAuthLoginStart {
            requires_agy_client_config,
            provider_type,
            method: if web_paste {
                "web_paste"
            } else {
                "browser_oauth_request_shape"
            },
            session_id,
            state,
            authorize_url,
            redirect_uri: effective_redirect_uri,
            code_challenge,
            code_challenge_method: "S256",
            flow: spec.authorize_flow,
            status: OAuthLoginStatus::Pending,
            server_native_stage: spec.stage,
            expires_at_ms,
            token_exchange_enabled: provider_token_exchange_available(provider_type),
            message: if requires_agy_client_config {
                "The server needs the matching Agy OAuth application credential before it can exchange an authorization code.".into()
            } else if web_paste {
                "Paste the authorization code displayed by Google into the originating management page.".to_string()
            } else if provider_token_exchange_available(provider_type) {
                "login request shape created; token exchange/account import can be executed explicitly after callback validation".to_string()
            } else {
                "login request shape created; token exchange is disabled until provider-specific validation is complete".to_string()
            },
        })
    }

    pub fn finish(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        code: Option<&str>,
        execute_token_exchange: bool,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_internal(
            OAuthLoginFinishAttempt {
                session_id,
                state,
                code,
                execute_token_exchange,
            },
            OAuthLoginAccess::Unbound,
            None,
            None,
            now_ms,
        )
    }

    pub fn finish_from_oauth_callback(
        &mut self,
        state: &str,
        code: Option<&str>,
        execute_token_exchange: bool,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_internal(
            OAuthLoginFinishAttempt {
                session_id: None,
                state: Some(state),
                code,
                execute_token_exchange,
            },
            OAuthLoginAccess::Callback,
            None,
            None,
            now_ms,
        )
    }

    pub fn finish_from_oauth_callback_with_expected_provider(
        &mut self,
        state: &str,
        code: Option<&str>,
        execute_token_exchange: bool,
        expected_provider_type: ProviderType,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_internal(
            OAuthLoginFinishAttempt {
                session_id: None,
                state: Some(state),
                code,
                execute_token_exchange,
            },
            OAuthLoginAccess::Callback,
            Some(expected_provider_type),
            None,
            now_ms,
        )
    }

    pub fn finish_for_principal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        code: Option<&str>,
        execute_token_exchange: bool,
        principal_id: &str,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_for_principal_with_client(
            OAuthLoginFinishAttempt {
                session_id,
                state,
                code,
                execute_token_exchange,
            },
            principal_id,
            None,
            None,
            now_ms,
        )
    }

    pub fn finish_for_principal_with_expected_provider(
        &mut self,
        attempt: OAuthLoginFinishAttempt<'_>,
        principal_id: &str,
        expected_provider_type: ProviderType,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_for_principal_with_client(
            attempt,
            principal_id,
            Some(expected_provider_type),
            None,
            now_ms,
        )
    }

    pub(crate) fn finish_for_principal_with_client(
        &mut self,
        attempt: OAuthLoginFinishAttempt<'_>,
        principal_id: &str,
        expected_provider_type: Option<ProviderType>,
        agy_client: Option<&AgyOAuthClient>,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        self.finish_internal(
            attempt,
            OAuthLoginAccess::Principal(principal_id),
            expected_provider_type,
            agy_client,
            now_ms,
        )
    }

    fn finish_internal(
        &mut self,
        attempt: OAuthLoginFinishAttempt<'_>,
        access: OAuthLoginAccess<'_>,
        expected_provider_type: Option<ProviderType>,
        agy_client: Option<&AgyOAuthClient>,
        now_ms: i64,
    ) -> Result<OAuthLoginFinish, OAuthLoginError> {
        let OAuthLoginFinishAttempt {
            session_id,
            state,
            code,
            execute_token_exchange,
        } = attempt;
        self.cleanup_expired(now_ms);
        let session_key = self.session_key(session_id, state)?;
        let session = self
            .sessions
            .get_mut(&session_key)
            .ok_or(OAuthLoginError::NotFound)?;
        ensure_principal(session, access)?;
        if expected_provider_type.is_some_and(|expected| expected != session.provider_type) {
            return Err(OAuthLoginError::ProviderMismatch);
        }
        if session.is_agy_web_paste() && state != Some(session.state.as_str()) {
            return Err(OAuthLoginError::StateMismatch);
        }
        if agy_client.is_some() && !(session.is_agy_web_paste() && execute_token_exchange) {
            return Err(OAuthLoginError::InvalidTransition);
        }
        if session.status == OAuthLoginStatus::TokenExchanged {
            return Ok(OAuthLoginFinish {
                uploaded_agy_client: false,
                provider_type: session.provider_type,
                method: "token_exchange_completed",
                session_id: session.session_id.clone(),
                state: session.state.clone(),
                flow: session.flow,
                status: session.status,
                token_exchange_enabled: provider_token_exchange_available(session.provider_type),
                account_id: session.completed_account_id.clone(),
                token_request: None,
                account_import_hint: None,
                message: "oauth login session was already completed".to_string(),
            });
        }
        if session.status == OAuthLoginStatus::Cancelled {
            return Err(OAuthLoginError::Cancelled);
        }
        if session.status == OAuthLoginStatus::TokenExchangeStarted {
            return Err(OAuthLoginError::AlreadyConsumed);
        }
        if session.status == OAuthLoginStatus::Expired {
            return Err(OAuthLoginError::Expired);
        }
        if execute_token_exchange && !provider_token_exchange_available(session.provider_type) {
            return Err(OAuthLoginError::Unsupported(format!(
                "{} token exchange is still preview-only",
                session.provider_type.as_str()
            )));
        }
        if let Some(state) = state {
            if session.state != state {
                return Err(OAuthLoginError::StateMismatch);
            }
        }

        let code = code.map(str::trim).filter(|value| !value.is_empty());
        if session.is_agy_web_paste() {
            if !execute_token_exchange {
                return Err(OAuthLoginError::InvalidTransition);
            }
            let code = code.ok_or(OAuthLoginError::MissingCode)?;
            if code.contains("://")
                || code.starts_with("code=")
                || code.chars().any(char::is_whitespace)
            {
                return Err(OAuthLoginError::InvalidPasteCode);
            }
        } else if let Some(code) = code {
            session.authorization_code = Some(code.to_string());
        }

        if let Some(client) = agy_client {
            if !session
                .agy_client
                .as_ref()
                .is_some_and(|issued| client.supplies_missing_secret_for(issued))
            {
                return Err(OAuthLoginError::ClientConfiguration(
                    "The OAuth client must match the unconfigured client used for this Google authorization link.".into(),
                ));
            }
            client
                .validate_upload()
                .map_err(|error| OAuthLoginError::ClientConfiguration(error.into()))?;
        }
        let token_request = match session.flow {
            OAuthAuthorizeFlow::AuthorizationCode | OAuthAuthorizeFlow::AuthorizationCodePkce => {
                let code = code
                    .or(session.authorization_code.as_deref())
                    .ok_or(OAuthLoginError::MissingCode)?;
                let redirect_uri = session.redirect_uri.as_deref().ok_or_else(|| {
                    OAuthLoginError::RequestShape("redirect_uri is required".to_string())
                })?;
                let code_verifier =
                    matches!(session.flow, OAuthAuthorizeFlow::AuthorizationCodePkce)
                        .then_some(session.code_verifier.as_str());
                let (authorization_code, token_state) =
                    if session.provider_type == ProviderType::ClaudeOAuth {
                        super::oauth::parse_claude_authorization_code_input(code, &session.state)
                            .map_err(|error| OAuthLoginError::RequestShape(error.message))?
                    } else if session.provider_type == ProviderType::GrokOAuth {
                        super::oauth::parse_grok_authorization_code_input(code, &session.state)
                            .map_err(|error| OAuthLoginError::RequestShape(error.message))?
                    } else {
                        (code.to_string(), session.state.clone())
                    };
                let exchange_client = agy_client.or(session.agy_client.as_ref());
                Some(
                    build_code_request_for_client(
                        session.provider_type,
                        &authorization_code,
                        redirect_uri,
                        code_verifier,
                        &token_state,
                        exchange_client,
                    )
                    .map_err(|error| {
                        if exchange_client.is_some_and(AgyOAuthClient::needs_secret) {
                            OAuthLoginError::ClientConfiguration(error.message)
                        } else {
                            OAuthLoginError::RequestShape(error.message)
                        }
                    })?,
                )
            }
            OAuthAuthorizeFlow::Unsupported => return Err(OAuthLoginError::NotFound),
        };
        session.status = if execute_token_exchange {
            OAuthLoginStatus::TokenExchangeStarted
        } else {
            OAuthLoginStatus::TokenRequestPreviewed
        };
        if session.is_agy_web_paste() {
            clear_session_secrets(session);
        }

        Ok(OAuthLoginFinish {
            uploaded_agy_client: session.uploaded_agy_client || agy_client.is_some(),
            provider_type: session.provider_type,
            method: if execute_token_exchange {
                "token_exchange_request"
            } else {
                "token_exchange_request_preview"
            },
            session_id: session.session_id.clone(),
            state: session.state.clone(),
            flow: session.flow,
            status: session.status,
            token_exchange_enabled: provider_token_exchange_available(session.provider_type),
            account_id: None,
            token_request,
            account_import_hint: Some(serde_json::json!({
                "providerType": session.provider_type.as_str(),
                "nextStep": if provider_token_exchange_available(session.provider_type) {
                    "Send executeTokenExchange=true to exchange/poll provider credentials and import the account."
                } else {
                    "After provider-specific token exchange is enabled, the token response will be converted into an account import/update."
                },
            })),
            message: if execute_token_exchange {
                "authorization code was validated against the session; token exchange execution has started".to_string()
            } else if provider_token_exchange_available(session.provider_type) {
                "authorization code was validated against the session; send executeTokenExchange=true to exchange/poll and import the account".to_string()
            } else {
                "authorization code was validated against the session; token exchange request is preview-only for this provider".to_string()
            },
        })
    }

    pub fn mark_exchanged(
        &mut self,
        session_id: &str,
        account_id: &str,
    ) -> Result<(), OAuthLoginError> {
        let session = self
            .sessions
            .get_mut(session_id)
            .ok_or(OAuthLoginError::NotFound)?;
        match session.status {
            OAuthLoginStatus::TokenExchangeStarted => {
                session.status = OAuthLoginStatus::TokenExchanged;
                session.completed_account_id = Some(account_id.to_string());
                clear_session_secrets(session);
                Ok(())
            }
            OAuthLoginStatus::TokenExchanged
                if session.completed_account_id.as_deref() == Some(account_id) =>
            {
                Ok(())
            }
            OAuthLoginStatus::TokenExchanged => Err(OAuthLoginError::InvalidTransition),
            OAuthLoginStatus::Cancelled => Err(OAuthLoginError::Cancelled),
            OAuthLoginStatus::Expired => Err(OAuthLoginError::Expired),
            OAuthLoginStatus::Pending | OAuthLoginStatus::TokenRequestPreviewed => {
                Err(OAuthLoginError::InvalidTransition)
            }
        }
    }

    pub fn ensure_exchange_commit_allowed(
        &mut self,
        session_id: &str,
        principal_id: Option<&str>,
        expected_provider_type: ProviderType,
        now_ms: i64,
    ) -> Result<(), OAuthLoginError> {
        self.cleanup_expired(now_ms);
        let session = self
            .sessions
            .get(session_id)
            .ok_or(OAuthLoginError::NotFound)?;
        ensure_principal(
            session,
            principal_id
                .map(OAuthLoginAccess::Principal)
                .unwrap_or(OAuthLoginAccess::Callback),
        )?;
        if session.provider_type != expected_provider_type {
            return Err(OAuthLoginError::ProviderMismatch);
        }
        match session.status {
            OAuthLoginStatus::TokenExchangeStarted => Ok(()),
            OAuthLoginStatus::Cancelled => Err(OAuthLoginError::Cancelled),
            OAuthLoginStatus::Expired => Err(OAuthLoginError::Expired),
            OAuthLoginStatus::TokenExchanged => Err(OAuthLoginError::AlreadyConsumed),
            OAuthLoginStatus::Pending | OAuthLoginStatus::TokenRequestPreviewed => {
                Err(OAuthLoginError::InvalidTransition)
            }
        }
    }

    pub fn mark_exchange_failed(&mut self, session_id: &str) {
        if let Some(session) = self.sessions.get_mut(session_id) {
            if session.status == OAuthLoginStatus::TokenExchangeStarted {
                if session.is_agy_web_paste() {
                    // Google may already have consumed the code, even on a transport error.
                    session.status = OAuthLoginStatus::Cancelled;
                    clear_session_secrets(session);
                } else {
                    session.status = OAuthLoginStatus::TokenRequestPreviewed;
                }
            }
        }
    }

    pub fn cancel(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cancel_internal(session_id, state, OAuthLoginAccess::Unbound, None, now_ms)
    }

    pub fn cancel_for_principal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        principal_id: &str,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cancel_internal(
            session_id,
            state,
            OAuthLoginAccess::Principal(principal_id),
            None,
            now_ms,
        )
    }

    pub fn cancel_for_principal_with_expected_provider(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        principal_id: &str,
        expected_provider_type: ProviderType,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cancel_internal(
            session_id,
            state,
            OAuthLoginAccess::Principal(principal_id),
            Some(expected_provider_type),
            now_ms,
        )
    }

    pub fn cancel_from_oauth_callback(
        &mut self,
        state: &str,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cancel_internal(None, Some(state), OAuthLoginAccess::Callback, None, now_ms)
    }

    pub fn cancel_from_oauth_callback_with_expected_provider(
        &mut self,
        state: &str,
        expected_provider_type: ProviderType,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cancel_internal(
            None,
            Some(state),
            OAuthLoginAccess::Callback,
            Some(expected_provider_type),
            now_ms,
        )
    }

    fn cancel_internal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        access: OAuthLoginAccess<'_>,
        expected_provider_type: Option<ProviderType>,
        now_ms: i64,
    ) -> Result<OAuthLoginCancellation, OAuthLoginError> {
        self.cleanup_expired(now_ms);
        let session_key = self.session_key(session_id, state)?;
        let session = self
            .sessions
            .get_mut(&session_key)
            .ok_or(OAuthLoginError::NotFound)?;
        ensure_principal(session, access)?;
        if expected_provider_type.is_some_and(|expected| expected != session.provider_type) {
            return Err(OAuthLoginError::ProviderMismatch);
        }
        match session.status {
            OAuthLoginStatus::Pending
            | OAuthLoginStatus::TokenRequestPreviewed
            | OAuthLoginStatus::TokenExchangeStarted => {
                session.status = OAuthLoginStatus::Cancelled;
                clear_session_secrets(session);
            }
            OAuthLoginStatus::Cancelled => {}
            OAuthLoginStatus::TokenExchanged => return Err(OAuthLoginError::AlreadyConsumed),
            OAuthLoginStatus::Expired => return Err(OAuthLoginError::Expired),
        }
        Ok(OAuthLoginCancellation {
            provider_type: session.provider_type,
            session_id: session.session_id.clone(),
            state: session.state.clone(),
            status: session.status,
            message: "oauth login session cancelled".to_string(),
        })
    }

    pub fn cancel_all_for_principal(
        &mut self,
        provider_type: ProviderType,
        principal_id: &str,
        now_ms: i64,
    ) -> usize {
        self.cleanup_expired(now_ms);
        let mut cancelled = 0;
        for session in self.sessions.values_mut().filter(|session| {
            session.provider_type == provider_type
                && session.principal_id.as_deref() == Some(principal_id)
        }) {
            if matches!(
                session.status,
                OAuthLoginStatus::Pending
                    | OAuthLoginStatus::TokenRequestPreviewed
                    | OAuthLoginStatus::TokenExchangeStarted
            ) {
                session.status = OAuthLoginStatus::Cancelled;
                clear_session_secrets(session);
                cancelled += 1;
            }
        }
        cancelled
    }

    pub fn poll_state_by_oauth_state(
        &mut self,
        state: &str,
        now_ms: i64,
    ) -> Result<OAuthSessionPollState, OAuthLoginError> {
        self.poll_state_internal(None, Some(state), None, now_ms)
    }

    pub fn poll_state_for_principal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        principal_id: &str,
        now_ms: i64,
    ) -> Result<OAuthSessionPollState, OAuthLoginError> {
        self.poll_state_internal(session_id, state, Some(principal_id), now_ms)
    }

    pub fn provider_type_for_principal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        principal_id: &str,
        now_ms: i64,
    ) -> Result<ProviderType, OAuthLoginError> {
        self.cleanup_expired(now_ms);
        let session_key = self.session_key(session_id, state)?;
        let session = self
            .sessions
            .get_mut(&session_key)
            .ok_or(OAuthLoginError::NotFound)?;
        ensure_principal(session, OAuthLoginAccess::Principal(principal_id))?;
        if session.status == OAuthLoginStatus::Expired {
            return Err(OAuthLoginError::Expired);
        }
        Ok(session.provider_type)
    }

    fn poll_state_internal(
        &mut self,
        session_id: Option<&str>,
        state: Option<&str>,
        principal_id: Option<&str>,
        now_ms: i64,
    ) -> Result<OAuthSessionPollState, OAuthLoginError> {
        self.cleanup_expired(now_ms);
        let session_key = self.session_key(session_id, state)?;
        let session = self
            .sessions
            .get(&session_key)
            .ok_or(OAuthLoginError::NotFound)?;
        ensure_principal(
            session,
            principal_id
                .map(OAuthLoginAccess::Principal)
                .unwrap_or(OAuthLoginAccess::Unbound),
        )?;
        if session.status == OAuthLoginStatus::TokenExchanged {
            return Ok(OAuthSessionPollState::Completed);
        }
        if session.status == OAuthLoginStatus::Cancelled {
            return Err(OAuthLoginError::Cancelled);
        }
        if session.status == OAuthLoginStatus::Expired {
            return Err(OAuthLoginError::Expired);
        }
        match session.flow {
            OAuthAuthorizeFlow::AuthorizationCode | OAuthAuthorizeFlow::AuthorizationCodePkce => {
                if session.status == OAuthLoginStatus::TokenRequestPreviewed
                    && session.authorization_code.is_some()
                {
                    Ok(OAuthSessionPollState::Ready)
                } else {
                    Ok(OAuthSessionPollState::Pending)
                }
            }
            OAuthAuthorizeFlow::Unsupported => Err(OAuthLoginError::Unsupported(
                "oauth login flow is unsupported".to_string(),
            )),
        }
    }

    fn session_key(
        &self,
        session_id: Option<&str>,
        state: Option<&str>,
    ) -> Result<String, OAuthLoginError> {
        if let Some(session_id) = session_id.map(str::trim).filter(|value| !value.is_empty()) {
            if let Some(state) = state.map(str::trim).filter(|value| !value.is_empty()) {
                let session = self
                    .sessions
                    .get(session_id)
                    .ok_or(OAuthLoginError::NotFound)?;
                if session.state != state {
                    return Err(OAuthLoginError::StateMismatch);
                }
            }
            return Ok(session_id.to_string());
        }
        let state = state
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(OAuthLoginError::NotFound)?;
        self.sessions
            .iter()
            .find(|(_, session)| session.state == state)
            .map(|(session_id, _)| session_id.clone())
            .ok_or(OAuthLoginError::NotFound)
    }

    fn cleanup_expired(&mut self, now_ms: i64) {
        self.sessions.retain(|_, session| {
            if session.expires_at_ms <= now_ms
                && (matches!(
                    session.status,
                    OAuthLoginStatus::Pending | OAuthLoginStatus::TokenRequestPreviewed
                ) || (session.is_agy_web_paste()
                    && session.status == OAuthLoginStatus::TokenExchangeStarted))
            {
                session.status = OAuthLoginStatus::Expired;
                clear_session_secrets(session);
            }
            session
                .expires_at_ms
                .saturating_add(EXPIRED_SESSION_RETENTION_MS)
                > now_ms
        });
    }
}

fn clear_session_secrets(session: &mut OAuthLoginSession) {
    session.code_verifier.clear();
    session.authorization_code = None;
    session.agy_client = None;
}

#[derive(Debug, Clone, Copy)]
enum OAuthLoginAccess<'a> {
    Unbound,
    Principal(&'a str),
    Callback,
}

fn ensure_principal(
    session: &OAuthLoginSession,
    access: OAuthLoginAccess<'_>,
) -> Result<(), OAuthLoginError> {
    if session.is_agy_web_paste() && !matches!(access, OAuthLoginAccess::Principal(_)) {
        return Err(OAuthLoginError::PrincipalMismatch);
    }
    let Some(expected) = session.principal_id.as_deref() else {
        return Ok(());
    };
    match access {
        OAuthLoginAccess::Callback => Ok(()),
        OAuthLoginAccess::Principal(actual) if actual == expected => Ok(()),
        OAuthLoginAccess::Unbound | OAuthLoginAccess::Principal(_) => {
            Err(OAuthLoginError::PrincipalMismatch)
        }
    }
}

fn generate_base64url_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn generate_pkce_verifier(provider_type: ProviderType) -> String {
    if provider_type == ProviderType::GrokOAuth {
        let mut bytes = [0u8; 96];
        rand::thread_rng().fill_bytes(&mut bytes);
        return URL_SAFE_NO_PAD.encode(bytes);
    }
    generate_base64url_token()
}

fn generate_code_challenge(code_verifier: &str) -> String {
    let digest = Sha256::digest(code_verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    static OAUTH_ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        name: &'static str,
        previous: Option<String>,
    }

    impl EnvGuard {
        fn set(name: &'static str, value: &'static str) -> Self {
            let previous = std::env::var(name).ok();
            std::env::set_var(name, value);
            Self { name, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            if let Some(previous) = &self.previous {
                std::env::set_var(self.name, previous);
            } else {
                std::env::remove_var(self.name);
            }
        }
    }

    struct GoogleOAuthTestEnv {
        // Fields drop in order. Restore every variable while the lock is still held.
        _variables: [EnvGuard; 4],
        _lock: MutexGuard<'static, ()>,
    }

    fn google_oauth_test_env() -> GoogleOAuthTestEnv {
        let guard = OAUTH_ENV_LOCK.lock().expect("oauth env lock");
        let vars = [
            EnvGuard::set("TOKENSWITCH_CLIENT_AGY_CLIENT_ID", "agy-client-fixture"),
            EnvGuard::set("TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET", "agy-secret-fixture"),
            EnvGuard::set(
                "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_ID",
                "antigravity-client-fixture",
            ),
            EnvGuard::set(
                "TOKENSWITCH_CLIENT_ANTIGRAVITY_CLIENT_SECRET",
                "antigravity-secret-fixture",
            ),
        ];
        GoogleOAuthTestEnv {
            _variables: vars,
            _lock: guard,
        }
    }

    #[test]
    fn agy_paste_binds_state_principal_provider_and_single_exchange() {
        let _env = google_oauth_test_env();
        let mut store = OAuthLoginStore::default();
        let provider = ProviderType::AgyOAuth;
        let uri = super::super::oauth::AGY_WEB_PASTE_REDIRECT_URI;
        let login = store
            .start_for_principal(provider, Some(uri.into()), "owner".into(), 100)
            .unwrap();
        let attempt = OAuthLoginFinishAttempt {
            session_id: Some(&login.session_id),
            state: Some(&login.state),
            code: Some(" 4/test-code "),
            execute_token_exchange: true,
        };
        assert!(matches!(
            store.finish_from_oauth_callback(&login.state, attempt.code, true, 101),
            Err(OAuthLoginError::PrincipalMismatch)
        ));
        assert!(matches!(
            store.cancel_from_oauth_callback(&login.state, 101),
            Err(OAuthLoginError::PrincipalMismatch)
        ));
        assert!(matches!(
            store.cancel_for_principal(None, Some(&login.state), "other", 101),
            Err(OAuthLoginError::PrincipalMismatch)
        ));
        assert!(matches!(
            store.finish_for_principal_with_expected_provider(attempt, "other", provider, 101),
            Err(OAuthLoginError::PrincipalMismatch)
        ));
        assert!(matches!(
            store.finish_for_principal_with_expected_provider(
                attempt,
                "owner",
                ProviderType::AntigravityOAuth,
                101
            ),
            Err(OAuthLoginError::ProviderMismatch)
        ));
        for state in [None, Some("wrong-state")] {
            assert!(matches!(
                store.finish_for_principal_with_expected_provider(
                    OAuthLoginFinishAttempt { state, ..attempt },
                    "owner",
                    provider,
                    101
                ),
                Err(OAuthLoginError::StateMismatch)
            ));
        }
        assert!(matches!(
            store.finish_for_principal_with_expected_provider(
                OAuthLoginFinishAttempt {
                    execute_token_exchange: false,
                    ..attempt
                },
                "owner",
                provider,
                101
            ),
            Err(OAuthLoginError::InvalidTransition)
        ));
        let request = store
            .finish_for_principal_with_expected_provider(attempt, "owner", provider, 101)
            .unwrap()
            .token_request
            .unwrap();
        assert_eq!(request.body["redirect_uri"], uri);
        assert_eq!(request.body["code"], "4/test-code");
        assert_eq!(
            generate_code_challenge(request.body["code_verifier"].as_str().unwrap()),
            login.code_challenge
        );
        assert!(matches!(
            store.finish_for_principal_with_expected_provider(attempt, "owner", provider, 102),
            Err(OAuthLoginError::AlreadyConsumed)
        ));
        assert!(store.sessions[&login.session_id].code_verifier.is_empty());
        assert!(store.sessions[&login.session_id]
            .authorization_code
            .is_none());
        store.mark_exchange_failed(&login.session_id);
        assert!(matches!(
            store.finish_for_principal_with_expected_provider(attempt, "owner", provider, 103),
            Err(OAuthLoginError::Cancelled)
        ));
    }

    #[test]
    fn agy_paste_cannot_import_a_late_response_after_cancel_or_expiry() {
        let _env = google_oauth_test_env();
        for cancel in [false, true] {
            let mut store = OAuthLoginStore::default();
            let provider = ProviderType::AgyOAuth;
            let login = store
                .start_for_principal(
                    provider,
                    Some(super::super::oauth::AGY_WEB_PASTE_REDIRECT_URI.into()),
                    "owner".into(),
                    100,
                )
                .unwrap();
            store
                .finish_for_principal(None, Some(&login.state), Some("code"), true, "owner", 101)
                .unwrap();
            if cancel {
                store
                    .cancel_for_principal(None, Some(&login.state), "owner", 102)
                    .unwrap();
            }
            let err = store
                .ensure_exchange_commit_allowed(
                    &login.session_id,
                    Some("owner"),
                    provider,
                    login.expires_at_ms,
                )
                .unwrap_err();
            assert!(matches!(
                (cancel, err),
                (true, OAuthLoginError::Cancelled) | (false, OAuthLoginError::Expired)
            ));
        }
    }

    #[test]
    fn codex_start_builds_pkce_session_with_explicit_exchange_available() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");

        assert_eq!(login.provider_type, ProviderType::CodexOAuth);
        assert_eq!(login.status, OAuthLoginStatus::Pending);
        assert!(login.token_exchange_enabled);
        assert!(login.authorize_url.contains("code_challenge_method=S256"));
        assert!(login.authorize_url.contains("originator=codex_cli_rs"));
        assert_eq!(login.expires_at_ms, 301_000);
    }

    #[test]
    fn oauth_session_rejects_another_management_principal() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                "owner@example.com:admin".to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .finish_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                "other@example.com:admin",
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::PrincipalMismatch));

        let error = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::PrincipalMismatch));

        let finish = store
            .finish_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                "owner@example.com:admin",
                2_000,
            )
            .unwrap();
        assert_eq!(finish.status, OAuthLoginStatus::TokenRequestPreviewed);

        let callback_login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                "owner@example.com:admin".to_string(),
                3_000,
            )
            .unwrap();
        let finish = store
            .finish_from_oauth_callback(&callback_login.state, Some("auth-code"), false, 3_001)
            .unwrap();
        assert_eq!(finish.status, OAuthLoginStatus::TokenRequestPreviewed);
    }

    #[test]
    fn provider_type_lookup_enforces_management_principal() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                "owner@example.com:admin".to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .provider_type_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                "other@example.com:admin",
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::PrincipalMismatch));

        assert_eq!(
            store
                .provider_type_for_principal(
                    Some(&login.session_id),
                    Some(&login.state),
                    "owner@example.com:admin",
                    2_001,
                )
                .unwrap(),
            ProviderType::CodexOAuth
        );
    }

    #[test]
    fn oauth_session_rejects_provider_mismatch_before_consuming_code() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                "owner@example.com:admin".to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .finish_for_principal_with_expected_provider(
                OAuthLoginFinishAttempt {
                    session_id: Some(&login.session_id),
                    state: Some(&login.state),
                    code: Some("wrong-provider-code"),
                    execute_token_exchange: true,
                },
                "owner@example.com:admin",
                ProviderType::ClaudeOAuth,
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::ProviderMismatch));

        let finish = store
            .finish_for_principal_with_expected_provider(
                OAuthLoginFinishAttempt {
                    session_id: Some(&login.session_id),
                    state: Some(&login.state),
                    code: Some("correct-provider-code"),
                    execute_token_exchange: false,
                },
                "owner@example.com:admin",
                ProviderType::CodexOAuth,
                2_000,
            )
            .unwrap();
        assert_eq!(finish.status, OAuthLoginStatus::TokenRequestPreviewed);
        assert_eq!(
            finish
                .token_request
                .as_ref()
                .and_then(|request| request.body.get("code"))
                .and_then(Value::as_str),
            Some("correct-provider-code")
        );
    }

    #[test]
    fn oauth_callback_rejects_provider_mismatch_before_consuming_code() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start_for_principal(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:54545/web-api/oauth/claude-cli/callback".to_string()),
                "owner@example.com:admin".to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .finish_from_oauth_callback_with_expected_provider(
                &login.state,
                Some("wrong-provider-code"),
                true,
                ProviderType::CodexOAuth,
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::ProviderMismatch));

        let finish = store
            .finish_from_oauth_callback_with_expected_provider(
                &login.state,
                Some("correct-provider-code"),
                false,
                ProviderType::ClaudeOAuth,
                2_001,
            )
            .unwrap();
        assert_eq!(finish.status, OAuthLoginStatus::TokenRequestPreviewed);
        assert_eq!(
            finish
                .token_request
                .as_ref()
                .and_then(|request| request.body.get("code"))
                .and_then(Value::as_str),
            Some("correct-provider-code")
        );
    }

    #[test]
    fn finish_preview_does_not_consume_session() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");
        let finish = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                2_000,
            )
            .expect("finish");

        assert_eq!(finish.status, OAuthLoginStatus::TokenRequestPreviewed);
        assert!(finish.token_exchange_enabled);
        let request = finish.token_request.expect("token request");
        assert_eq!(request.method, "POST");
        assert_eq!(request.body["grant_type"], "authorization_code");
        assert_eq!(request.body["code"], "auth-code");
        assert!(request.body.get("code_verifier").is_some());
        let second_preview = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                2_001,
            )
            .expect("preview remains available");
        assert_eq!(
            second_preview.status,
            OAuthLoginStatus::TokenRequestPreviewed
        );
    }

    #[test]
    fn non_pkce_authorization_code_finish_omits_code_verifier() {
        let _env = google_oauth_test_env();
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::AntigravityOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("gemini login");
        let finish = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                2_000,
            )
            .expect("finish");
        let request = finish.token_request.expect("token request");

        assert_eq!(request.body["grant_type"], "authorization_code");
        assert_eq!(request.body["code"], "auth-code");
        assert!(request.body.get("code_verifier").is_none());
    }

    #[test]
    fn expired_sessions_are_rejected() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");
        let error = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                302_000,
            )
            .expect_err("expired");

        assert!(matches!(error, OAuthLoginError::Expired));
        assert!(matches!(
            store.cancel(Some(&login.session_id), Some(&login.state), 302_001),
            Err(OAuthLoginError::Expired)
        ));
        assert!(matches!(
            store.poll_state_by_oauth_state(&login.state, 302_002),
            Err(OAuthLoginError::Expired)
        ));

        assert!(matches!(
            store.finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                601_000,
            ),
            Err(OAuthLoginError::NotFound)
        ));
    }

    #[test]
    fn codex_exchange_mode_marks_session_in_progress_and_can_complete() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");

        let finish = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                2_000,
            )
            .expect("begin exchange");
        assert_eq!(finish.status, OAuthLoginStatus::TokenExchangeStarted);
        assert!(finish.token_exchange_enabled);
        assert!(store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                2_001,
            )
            .is_err());

        store.mark_exchange_failed(&login.session_id);
        assert!(store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                2_002,
            )
            .is_ok());
        store
            .mark_exchanged(&login.session_id, "account-1")
            .expect("mark exchanged");
        store
            .mark_exchanged(&login.session_id, "account-1")
            .expect("mark exchanged remains idempotent");
        assert!(matches!(
            store.mark_exchanged(&login.session_id, "different-account"),
            Err(OAuthLoginError::InvalidTransition)
        ));
        let completed = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                false,
                2_003,
            )
            .expect("completion is idempotent");
        assert_eq!(completed.status, OAuthLoginStatus::TokenExchanged);
        assert_eq!(completed.account_id.as_deref(), Some("account-1"));
        assert!(matches!(
            store.poll_state_by_oauth_state(&login.state, 2_004),
            Ok(OAuthSessionPollState::Completed)
        ));
        assert!(matches!(
            store.finish(None, Some("unknown-state"), None, false, 2_005),
            Err(OAuthLoginError::NotFound)
        ));
    }

    #[test]
    fn exchange_started_session_survives_expiry_cleanup_until_completion() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");

        store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                300_000,
            )
            .expect("begin exchange");
        store
            .start(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                302_000,
            )
            .expect("trigger concurrent cleanup");

        assert!(matches!(
            store.poll_state_by_oauth_state(&login.state, 302_001),
            Ok(OAuthSessionPollState::Pending)
        ));
        store
            .ensure_exchange_commit_allowed(
                &login.session_id,
                None,
                ProviderType::CodexOAuth,
                302_002,
            )
            .expect("exchange remains eligible for commit");
        store
            .mark_exchanged(&login.session_id, "account-1")
            .expect("complete exchange after cleanup");

        let completed = store
            .finish(
                Some(&login.session_id),
                Some(&login.state),
                None,
                false,
                302_003,
            )
            .expect("completed exchange remains observable");
        assert_eq!(completed.status, OAuthLoginStatus::TokenExchanged);
        let session = store.sessions.get(&login.session_id).expect("session");
        assert!(session.code_verifier.is_empty());
        assert!(session.authorization_code.is_none());
    }

    #[test]
    fn exchange_started_session_can_be_cancelled_before_commit() {
        let mut store = OAuthLoginStore::default();
        let principal_id = "owner@example.com:owner";
        let login = store
            .start_for_principal(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                principal_id.to_string(),
                1_000,
            )
            .expect("login");
        store
            .finish_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                principal_id,
                2_000,
            )
            .expect("begin exchange");

        let cancelled = store
            .cancel_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                principal_id,
                2_001,
            )
            .expect("cancel in-flight exchange");
        assert_eq!(cancelled.status, OAuthLoginStatus::Cancelled);
        assert!(matches!(
            store.ensure_exchange_commit_allowed(
                &login.session_id,
                Some(principal_id),
                ProviderType::ClaudeOAuth,
                2_002,
            ),
            Err(OAuthLoginError::Cancelled)
        ));
        assert!(matches!(
            store.mark_exchanged(&login.session_id, "late-account"),
            Err(OAuthLoginError::Cancelled)
        ));
    }

    #[test]
    fn cancel_all_for_principal_is_provider_scoped() {
        let mut store = OAuthLoginStore::default();
        let principal_id = "owner@example.com:owner";
        let claude = store
            .start_for_principal(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                principal_id.to_string(),
                1_000,
            )
            .expect("claude login");
        let codex = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                principal_id.to_string(),
                1_000,
            )
            .expect("codex login");

        assert_eq!(
            store.cancel_all_for_principal(ProviderType::ClaudeOAuth, principal_id, 2_000),
            1
        );
        assert!(matches!(
            store.poll_state_for_principal(
                Some(&claude.session_id),
                Some(&claude.state),
                principal_id,
                2_001,
            ),
            Err(OAuthLoginError::Cancelled)
        ));
        assert_eq!(
            store
                .poll_state_for_principal(
                    Some(&codex.session_id),
                    Some(&codex.state),
                    principal_id,
                    2_001,
                )
                .expect("other provider remains pending"),
            OAuthSessionPollState::Pending
        );
    }

    #[test]
    fn oauth_session_cancel_is_idempotent_and_terminal() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start(
                ProviderType::ClaudeOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                1_000,
            )
            .expect("login");

        let cancelled = store
            .cancel(Some(&login.session_id), Some(&login.state), 2_000)
            .expect("cancel");
        assert_eq!(cancelled.status, OAuthLoginStatus::Cancelled);
        let cancelled_again = store
            .cancel(None, Some(&login.state), 2_001)
            .expect("cancel remains idempotent");
        assert_eq!(cancelled_again.status, OAuthLoginStatus::Cancelled);
        assert!(matches!(
            store.finish(
                Some(&login.session_id),
                Some(&login.state),
                Some("auth-code"),
                true,
                2_002,
            ),
            Err(OAuthLoginError::Cancelled)
        ));
        assert!(matches!(
            store.poll_state_by_oauth_state(&login.state, 2_003),
            Err(OAuthLoginError::Cancelled)
        ));

        store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                302_000,
            )
            .expect("trigger cleanup after original ttl");
        let cancelled_after_ttl = store
            .cancel(Some(&login.session_id), Some(&login.state), 302_001)
            .expect("cancelled terminal state survives original ttl");
        assert_eq!(cancelled_after_ttl.status, OAuthLoginStatus::Cancelled);
        let session = store.sessions.get(&login.session_id).expect("session");
        assert!(session.code_verifier.is_empty());
        assert!(session.authorization_code.is_none());

        store
            .start(
                ProviderType::CodexOAuth,
                Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                601_000,
            )
            .expect("trigger retention cleanup");
        assert!(matches!(
            store.cancel(Some(&login.session_id), Some(&login.state), 601_001),
            Err(OAuthLoginError::NotFound)
        ));
    }

    #[test]
    fn oauth_session_cancel_rejects_provider_mismatch_before_mutation() {
        let mut store = OAuthLoginStore::default();
        let login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                "owner@example.com:admin".to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .cancel_for_principal_with_expected_provider(
                Some(&login.session_id),
                Some(&login.state),
                "owner@example.com:admin",
                ProviderType::ClaudeOAuth,
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::ProviderMismatch));

        let cancelled = store
            .cancel_for_principal_with_expected_provider(
                Some(&login.session_id),
                Some(&login.state),
                "owner@example.com:admin",
                ProviderType::CodexOAuth,
                2_001,
            )
            .unwrap();
        assert_eq!(cancelled.status, OAuthLoginStatus::Cancelled);
    }

    #[test]
    fn oauth_callback_error_can_cancel_principal_bound_session() {
        let mut store = OAuthLoginStore::default();
        let principal_id = "owner@example.com:admin";
        let login = store
            .start_for_principal(
                ProviderType::CodexOAuth,
                Some(super::super::oauth::CODEX_CLI_REDIRECT_URI.to_string()),
                principal_id.to_string(),
                1_000,
            )
            .unwrap();

        let error = store
            .cancel_from_oauth_callback_with_expected_provider(
                &login.state,
                ProviderType::ClaudeOAuth,
                2_000,
            )
            .unwrap_err();
        assert!(matches!(error, OAuthLoginError::ProviderMismatch));
        assert_eq!(
            store
                .poll_state_for_principal(
                    Some(&login.session_id),
                    Some(&login.state),
                    principal_id,
                    2_001,
                )
                .unwrap(),
            OAuthSessionPollState::Pending
        );

        let cancelled = store
            .cancel_from_oauth_callback_with_expected_provider(
                &login.state,
                ProviderType::CodexOAuth,
                2_002,
            )
            .unwrap();
        assert_eq!(cancelled.status, OAuthLoginStatus::Cancelled);
        assert!(matches!(
            store.poll_state_for_principal(
                Some(&login.session_id),
                Some(&login.state),
                principal_id,
                2_003,
            ),
            Err(OAuthLoginError::Cancelled)
        ));
    }

    #[test]
    fn account_import_exchange_is_available_for_supported_login_providers() {
        let _env = google_oauth_test_env();
        for provider_type in [
            ProviderType::CodexOAuth,
            ProviderType::ClaudeOAuth,
            ProviderType::AntigravityOAuth,
            ProviderType::AgyOAuth,
        ] {
            let mut store = OAuthLoginStore::default();
            let login = store
                .start(
                    provider_type,
                    Some("http://localhost:15721/api/accounts/login/callback".to_string()),
                    1_000,
                )
                .expect("login");
            assert!(login.token_exchange_enabled);
        }
    }
}
