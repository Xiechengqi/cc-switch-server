use super::*;
use crate::clients::oauth::cursor;
use crate::proxy::cursor::credential_cache::{CursorModelCatalog, CursorModelCatalogScope};
use crate::proxy::provider_ops::ProviderExecution;

pub(super) const LOCAL_SELECTORS: &str = "cursor_local_selectors";
pub(super) const SDK_SOURCE: &str = "cursor_public_api";
const OAUTH_SOURCE: &str = "cursor_available_models";
const SDK_TTL_MS: i64 = 5 * 60 * 1000;

fn current_provider<'a>(
    providers: &'a ProviderStore,
    execution: &ProviderExecution,
) -> Result<&'a StoredProvider, ApiError> {
    let expected = &execution.stored;
    let changed = || ApiError::conflict("Cursor Provider binding changed during model discovery");
    let plan = providers
        .runtime_plan(expected.app, &expected.provider.id)
        .ok_or_else(changed)?;
    if plan.driver_id.as_str() != "special.cursor"
        || plan.configuration_state == RuntimeConfigurationState::NeedsAttention
        || plan.provider_revision != execution.plan.provider_revision
        || plan.runtime_fingerprint != execution.plan.runtime_fingerprint
        || plan.auth_ref != execution.plan.auth_ref
    {
        return Err(changed());
    }
    providers
        .providers
        .iter()
        .find(|p| {
            p.app == expected.app
                && p.provider.id == expected.provider.id
                && p.provider_type == expected.provider_type
                && p.resource.revision == expected.resource.revision
                && p.resource.credential_generation == expected.resource.credential_generation
        })
        .ok_or_else(changed)
}

fn check_sdk_key(
    providers: &ProviderStore,
    execution: &ProviderExecution,
    expected_key: &str,
) -> Result<(), ApiError> {
    let current = current_provider(providers, execution)?;
    let mut materialized = providers
        .materialize_provider_record(current)
        .map_err(ApiError::internal)?;
    let actual_key = cursor_provider_api_key(&materialized).map(Zeroizing::new);
    crate::domain::providers::credentials::zeroize_materialized_provider(
        &mut materialized.provider,
    );
    if actual_key.as_ref().map(|k| k.as_str()) != Some(expected_key) {
        return Err(ApiError::conflict(
            "Cursor API key changed during model discovery",
        ));
    }
    Ok(())
}

pub(super) async fn sdk_catalog(
    state: &ServerState,
    execution: &ProviderExecution,
    refresh: bool,
) -> Result<(CursorModelCatalog, bool), ApiError> {
    let stored = &execution.stored;
    if stored.provider_type != ProviderType::CursorApiKey
        || !matches!(
            execution.plan.auth_ref, RuntimeAuthRef::StaticCredential { credential_generation, .. }
            if credential_generation == stored.resource.credential_generation
        )
    {
        return Err(ApiError::conflict(
            "Cursor model discovery requires the bound SDK key",
        ));
    }
    let key = cursor_provider_api_key(stored)
        .map(Zeroizing::new)
        .ok_or_else(|| ApiError::bad_request("Cursor SDK key is missing"))?;
    let scope = CursorModelCatalogScope::derive(
        stored.app.as_str(),
        &stored.provider.id,
        stored.resource.revision,
        stored.resource.credential_generation,
        &execution.plan.runtime_fingerprint,
        &hex::encode(sha2::Sha256::digest(key.as_bytes())),
    );
    let cache = &state.cursor_model_catalogs;
    let now = || crate::infra::time::now_ms() as i64;
    if !refresh {
        if let Some(catalog) = cache.fresh(&scope, now()).await {
            check_sdk_key(&*state.providers.read().await, execution, &key)?;
            return Ok((catalog, false));
        }
    }
    let _flight = cache.lock(&scope).await.map_err(ApiError::proxy)?;
    {
        let providers = state.providers.read().await;
        check_sdk_key(&providers, execution, &key)?;
        if !refresh {
            if let Some(catalog) = cache.fresh(&scope, now()).await {
                return Ok((catalog, false));
            }
        }
    }
    let client = state.http_client().await;
    let origin = cursor::CURSOR_PUBLIC_API_ORIGIN;
    #[cfg(test)]
    let origin = stored
        .provider
        .settings_config
        .get("testCursorSdkModelsOrigin")
        .and_then(Value::as_str)
        .unwrap_or(origin);
    let response = cursor::available_models_at_origin(&client, &key, origin).await;
    // Keep the checked binding stable until its cache update is published.
    let providers = state.providers.read().await;
    check_sdk_key(&providers, execution, &key)?;
    match response {
        Ok(models) => Ok((cache.insert(scope, models, now(), SDK_TTL_MS).await, false)),
        Err(error) => {
            if !error.retryable {
                cache.invalidate(&scope).await;
            } else if !refresh {
                if let Some(catalog) = cache.last_known_good(&scope, now()).await {
                    return Ok((catalog, true));
                }
            }
            Err(ApiError::new(
                StatusCode::from_u16(error.status_code).unwrap_or(StatusCode::BAD_GATEWAY),
                "Cursor SDK model discovery failed for the bound key",
            ))
        }
    }
}

#[derive(PartialEq, Eq)]
struct OAuthCredential {
    incarnation: u64,
    token_generation: u64,
    bearer: Option<Zeroizing<String>>,
}

async fn oauth_credential(
    state: &ServerState,
    execution: &ProviderExecution,
    account_id: &str,
    generation: u64,
) -> Result<OAuthCredential, ApiError> {
    if state.credential_persistence_degraded() {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "managed account credentials are waiting for durable persistence",
        ));
    }
    let providers = state.providers.read().await;
    current_provider(&providers, execution)?;
    let accounts = state.accounts.read().await;
    let changed = || ApiError::conflict("Cursor OAuth account changed during model discovery");
    let account = accounts
        .find_for_provider(ProviderType::CursorOAuth, Some(account_id))
        .filter(|account| account.auth_identity_generation == generation)
        .ok_or_else(changed)?;
    if account.needs_relogin {
        return Err(ApiError::unauthorized(
            "Cursor OAuth account needs to sign in again",
        ));
    }
    let bearer = account
        .access_token
        .as_deref()
        .map(str::trim)
        .map(crate::domain::accounts::cursor_import::normalize_cursor_access_token)
        .filter(|s| !s.is_empty())
        .map(|s| Zeroizing::new(s.to_owned()));
    Ok(OAuthCredential {
        incarnation: accounts
            .account_incarnation(account_id)
            .ok_or_else(changed)?,
        token_generation: account.token_refresh_generation,
        bearer,
    })
}

pub(super) async fn fetch(
    state: &ServerState,
    execution: &ProviderExecution,
    timeout: Duration,
) -> Result<providers::ProviderModelsFetchResult, ApiError> {
    let (url, ids, source, stale, fetched_at_ms) = match execution.stored.provider_type {
        ProviderType::CursorApiKey => {
            let (catalog, stale) = sdk_catalog(state, execution, true).await?;
            (
                format!("{}/v1/models", cursor::CURSOR_PUBLIC_API_ORIGIN),
                catalog.models,
                SDK_SOURCE,
                stale,
                catalog.fetched_at_ms,
            )
        }
        ProviderType::CursorOAuth => {
            let Some((ProviderType::CursorOAuth, id, generation)) =
                execution.managed_account_identity_target()
            else {
                return Err(ApiError::conflict(
                    "Cursor model discovery requires the bound OAuth account",
                ));
            };
            let incarnation = oauth_credential(state, execution, id, generation)
                .await?
                .incarnation;
            state
                .refresh_managed_account_if_needed_for_generation(
                    ProviderType::CursorOAuth,
                    id,
                    generation,
                )
                .await
                .map_err(map_managed_account_refresh_error)?;
            let active = oauth_credential(state, execution, id, generation).await?;
            if incarnation != active.incarnation {
                return Err(ApiError::conflict(
                    "Cursor account was recreated during model discovery",
                ));
            }
            let bearer = active.bearer.as_ref().ok_or_else(|| {
                ApiError::unauthorized("Cursor OAuth account needs a valid access token")
            })?;
            let url = cursor::CURSOR_OAUTH_MODELS_URL;
            #[cfg(test)]
            let url = execution
                .stored
                .provider
                .settings_config
                .get("testCursorModelsUrl")
                .and_then(Value::as_str)
                .unwrap_or(url);
            let response =
                cursor::oauth_available_models(&state.http_client().await, bearer, url, timeout)
                    .await;
            let current = oauth_credential(state, execution, id, generation).await?;
            if active != current {
                return Err(ApiError::conflict(
                    "Cursor OAuth credential changed during model discovery",
                ));
            }
            let ids = response.map_err(|error| {
                ApiError::new(
                    StatusCode::from_u16(error.status_code).unwrap_or(StatusCode::BAD_GATEWAY),
                    error.message,
                )
            })?;
            (
                url.to_owned(),
                ids,
                OAUTH_SOURCE,
                false,
                crate::infra::time::now_ms() as i64,
            )
        }
        _ => {
            return Err(ApiError::conflict(
                "Cursor model discovery ProviderType and driver do not match",
            ))
        }
    };
    Ok(providers::ProviderModelsFetchResult {
        url,
        source: Some(source.to_string()),
        stale: Some(stale),
        fetched_at_ms: Some(fetched_at_ms),
        models: ids
            .into_iter()
            .map(|id| FetchedProviderModel {
                raw: json!({"id":id, "source":source}),
                upstream_model: id.clone(),
                id,
                display_name: None,
            })
            .collect(),
    })
}
