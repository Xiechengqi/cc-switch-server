use axum::body::Bytes;
use axum::extract::{OriginalUri, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::api::error::ApiError;
use crate::clients::oauth::quota::{
    refresh_account_quota, QuotaRefreshFailure, QuotaRefreshResult,
};
use crate::clients::oauth::refresh::provider_native_refresh_available;
use crate::domain::providers::model::AppKind;
use crate::domain::providers::runtime::PROVIDER_MODEL_PROBE_PROMPT;
use crate::domain::providers::store::StoredProvider;
use crate::domain::sharing::router_contract::{
    ShareAppAvailability, ShareAppProviders, ShareAppRuntimes, ShareDescriptor,
    ShareRequestLogEntry, ShareSettingsPatch, ShareSupport,
};
use crate::domain::sharing::shares::Share;
use crate::domain::sharing::shares::ShareBinding;
use crate::state::ServerState;

use super::{
    now_ms, parse_app_kind, web_provider_health_check_config, ABORT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
    APPLY_SHARE_SETTINGS_PATH, CLIENT_LOG_TAIL_PATH, COMMIT_CLIENT_SUBDOMAIN_ADOPTION_PATH,
    PREPARE_CLIENT_SUBDOMAIN_ADOPTION_PATH, REFRESH_SHARE_USAGE_PATH,
    VERIFY_SHARE_ACCOUNT_RECOVERY_PATH,
};

mod ctl;
mod share_router;

pub(crate) use ctl::{
    control_abort_client_subdomain_adoption, control_account_reset_details,
    control_apply_share_settings, control_client_log_tail,
    control_commit_client_subdomain_adoption, control_edit_value_usage,
    control_legacy_quota_credit, control_prepare_client_subdomain_adoption,
    control_prepare_quota_history, control_preview_account_reset,
    control_preview_share_capabilities, control_preview_value_quota,
    control_quota_conversion_receipt, control_refresh_share_usage, control_value_quota_breakdown,
    control_verify_share_account_recovery, verify_control_request,
};
pub use ctl::{
    control_signature, control_signature_for_method, refresh_share_usage_items,
    ControlRefreshShareUsageItem,
};
pub(crate) use share_router::{
    share_router_health, share_router_model_health, share_router_model_health_batch,
    share_router_model_health_batch_v2, share_router_request_logs, share_router_runtime,
};
