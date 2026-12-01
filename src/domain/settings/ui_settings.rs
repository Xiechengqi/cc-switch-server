use std::fs;
use std::path::Path;

use anyhow::Context;
use serde_json::{json, Value};

use crate::domain::settings::config::ServerConfig;
use crate::domain::sharing::share_router_domain::resolve_share_router_domain;

const UI_SETTINGS_FILE_NAME: &str = "ui-settings.json";
pub const DEFAULT_OAUTH_QUOTA_REFRESH_INTERVAL_MINUTES: u64 = 30;
pub const DEFAULT_OAUTH_QUOTA_REFRESH_TIMEOUT_SECONDS: u64 = 10;
pub const DEFAULT_BACKUP_INTERVAL_HOURS: u64 = 12;
pub const DEFAULT_BACKUP_RETAIN_COUNT: usize = 3;

const SUPPORTED_BACKUP_INTERVAL_HOURS: &[u64] = &[0, 6, 12, 24, 48, 168];
const SUPPORTED_BACKUP_RETAIN_COUNTS: &[usize] = &[3, 5, 10, 15, 20, 30, 50];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupPolicy {
    pub interval_hours: u64,
    pub retain_count: usize,
}

impl Default for BackupPolicy {
    fn default() -> Self {
        Self {
            interval_hours: DEFAULT_BACKUP_INTERVAL_HOURS,
            retain_count: DEFAULT_BACKUP_RETAIN_COUNT,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UiSettingsStore {
    pub value: Value,
}

impl UiSettingsStore {
    pub fn load_or_default(config_dir: &Path) -> anyhow::Result<Self> {
        let path = ui_settings_path(config_dir);
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(&path)
            .with_context(|| format!("read ui settings {}", path.display()))?;
        let value = serde_json::from_str(&content)
            .with_context(|| format!("parse ui settings {}", path.display()))?;
        let mut store = Self { value };
        if store.remove_obsolete_cost_settings() > 0 {
            store.save(config_dir)?;
            tracing::info!("removed obsolete UI cost settings");
        }
        Ok(store)
    }

    pub fn save(&self, config_dir: &Path) -> anyhow::Result<()> {
        fs::create_dir_all(config_dir)
            .with_context(|| format!("create config dir {}", config_dir.display()))?;
        let path = ui_settings_path(config_dir);
        crate::infra::storage::write_json_pretty(&path, &self.value)
            .with_context(|| format!("write ui settings {}", path.display()))
    }

    pub fn for_frontend(&self) -> Value {
        merge_json_values(default_ui_settings(), self.value.clone())
    }

    pub fn settings_for_frontend(&self, server_config: &ServerConfig) -> Value {
        let mut settings = self.for_frontend();
        let stored_domain = self.value.get("shareRouterDomain").and_then(Value::as_str);
        let resolved_domain = resolve_share_router_domain(
            stored_domain,
            server_config.router.domain.as_deref(),
            server_config.router.url.as_deref(),
        );
        let upgrade_policy = server_config.upgrade_policy.clone().normalize();
        if let Value::Object(ref mut map) = settings {
            map.insert("shareRouterDomain".into(), json!(resolved_domain));
            map.insert(
                "upgradePolicy".into(),
                json!({
                    "delegateUpgradeToRouterOwner": upgrade_policy.delegate_upgrade_to_router_owner,
                    "autoUpgradeEnabled": upgrade_policy.auto_upgrade_enabled,
                    "autoUpgradeCheckIntervalMinutes": upgrade_policy.auto_upgrade_check_interval_minutes,
                }),
            );
        }
        settings
    }

    pub fn apply_patch(&mut self, patch: Value) {
        self.value = merge_json_values(self.value.clone(), patch);
        self.remove_obsolete_cost_settings();
    }

    fn remove_obsolete_cost_settings(&mut self) -> usize {
        let Some(settings) = self.value.as_object_mut() else {
            return 0;
        };
        [
            "defaultCostMultiplier",
            "default_cost_multiplier",
            "pricingModelSource",
            "pricing_model_source",
        ]
        .into_iter()
        .map(|key| usize::from(settings.remove(key).is_some()))
        .sum()
    }
}

pub fn ui_settings_path(config_dir: &Path) -> std::path::PathBuf {
    config_dir.join(UI_SETTINGS_FILE_NAME)
}

pub fn oauth_quota_refresh_interval_minutes_from_value(value: &Value) -> u64 {
    value
        .get("oauthQuotaRefreshIntervalMinutes")
        .and_then(Value::as_u64)
        .filter(|minutes| *minutes >= 1)
        .unwrap_or(DEFAULT_OAUTH_QUOTA_REFRESH_INTERVAL_MINUTES)
}

pub fn oauth_quota_refresh_interval_minutes(store: &UiSettingsStore) -> u64 {
    oauth_quota_refresh_interval_minutes_from_value(&store.for_frontend())
}

pub fn oauth_quota_refresh_interval_ms(store: &UiSettingsStore) -> i64 {
    oauth_quota_refresh_interval_minutes(store) as i64 * 60 * 1000
}

pub fn default_oauth_quota_refresh_interval_ms() -> i64 {
    DEFAULT_OAUTH_QUOTA_REFRESH_INTERVAL_MINUTES as i64 * 60 * 1000
}

pub fn oauth_quota_refresh_timeout_seconds_from_value(value: &Value) -> u64 {
    value
        .get("oauthQuotaRefreshTimeoutSeconds")
        .and_then(Value::as_u64)
        .filter(|seconds| (1..=120).contains(seconds))
        .unwrap_or(DEFAULT_OAUTH_QUOTA_REFRESH_TIMEOUT_SECONDS)
}

pub fn oauth_quota_refresh_timeout_seconds(store: &UiSettingsStore) -> u64 {
    oauth_quota_refresh_timeout_seconds_from_value(&store.for_frontend())
}

pub fn oauth_quota_refresh_timeout_ms(store: &UiSettingsStore) -> i64 {
    oauth_quota_refresh_timeout_seconds(store) as i64 * 1000
}

pub fn default_oauth_quota_refresh_timeout_ms() -> i64 {
    DEFAULT_OAUTH_QUOTA_REFRESH_TIMEOUT_SECONDS as i64 * 1000
}

pub fn backup_policy_from_value(value: &Value) -> BackupPolicy {
    let interval_hours = value
        .get("backupIntervalHours")
        .and_then(Value::as_u64)
        .filter(|hours| SUPPORTED_BACKUP_INTERVAL_HOURS.contains(hours))
        .unwrap_or(DEFAULT_BACKUP_INTERVAL_HOURS);
    let retain_count = value
        .get("backupRetainCount")
        .and_then(Value::as_u64)
        .and_then(|count| usize::try_from(count).ok())
        .filter(|count| SUPPORTED_BACKUP_RETAIN_COUNTS.contains(count))
        .unwrap_or(DEFAULT_BACKUP_RETAIN_COUNT);
    BackupPolicy {
        interval_hours,
        retain_count,
    }
}

pub fn backup_policy(store: &UiSettingsStore) -> BackupPolicy {
    backup_policy_from_value(&store.for_frontend())
}

fn validate_backup_policy_patch(patch: &Value) -> Result<(), String> {
    if let Some(value) = patch.get("backupIntervalHours") {
        let hours = value
            .as_u64()
            .ok_or_else(|| "backupIntervalHours must be an integer".to_string())?;
        if !SUPPORTED_BACKUP_INTERVAL_HOURS.contains(&hours) {
            return Err(format!(
                "backupIntervalHours must be one of {}",
                SUPPORTED_BACKUP_INTERVAL_HOURS
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if let Some(value) = patch.get("backupRetainCount") {
        let count = value
            .as_u64()
            .and_then(|count| usize::try_from(count).ok())
            .ok_or_else(|| "backupRetainCount must be an integer".to_string())?;
        if !SUPPORTED_BACKUP_RETAIN_COUNTS.contains(&count) {
            return Err(format!(
                "backupRetainCount must be one of {}",
                SUPPORTED_BACKUP_RETAIN_COUNTS
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    Ok(())
}

pub fn default_ui_settings() -> Value {
    json!({
        "showInTray": false,
        "minimizeToTrayOnClose": false,
        "useAppWindowControls": false,
        "enableClaudePluginIntegration": false,
        "skipClaudeOnboarding": false,
        "launchOnStartup": false,
        "silentStartup": false,
        "enableLocalProxy": true,
        "proxyConfirmed": true,
        "usageConfirmed": true,
        "streamCheckConfirmed": true,
        "preserveCodexOfficialAuthOnSwitch": false,
        "unifyCodexSessionHistory": false,
        "unifyCodexMigrateExisting": false,
        "firstRunNoticeConfirmed": true,
        "autoSyncConfirmed": true,
        "commonConfigConfirmed": false,
        "oauthQuotaRefreshIntervalMinutes": 30,
        "oauthQuotaRefreshTimeoutSeconds": 10,
        "language": "zh",
        "visibleApps": {
            "claude": true,
            "claude-desktop": false,
            "codex": true,
            "gemini": true,
            "opencode": false,
            "openclaw": false,
            "hermes": false
        },
        "backupIntervalHours": DEFAULT_BACKUP_INTERVAL_HOURS,
        "backupRetainCount": DEFAULT_BACKUP_RETAIN_COUNT,
        "rectifierConfig": default_rectifier_config(),
        "optimizerConfig": default_optimizer_config(),
        "logConfig": default_log_config(),
        "apiManagement": default_api_management_config(),
    })
}

pub fn default_rectifier_config() -> Value {
    json!({
        "enabled": true,
        "requestThinkingSignature": true,
        "requestThinkingBudget": true,
        "requestMediaFallback": true,
        "requestMediaHeuristic": true,
    })
}

pub fn default_optimizer_config() -> Value {
    json!({
        "enabled": false,
        "thinkingOptimizer": true,
        "cacheInjection": true,
        "cacheTtl": "1h",
    })
}

pub fn rectifier_config_for_frontend(store: &UiSettingsStore) -> Value {
    let stored = store
        .value
        .get("rectifierConfig")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    merge_json_values(default_rectifier_config(), stored)
}

pub fn optimizer_config_for_frontend(store: &UiSettingsStore) -> Value {
    let stored = store
        .value
        .get("optimizerConfig")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    merge_json_values(default_optimizer_config(), stored)
}

pub const LOG_API_MAX_TAIL_LINES: usize = 1_000;
pub const LOG_API_DEFAULT_TAIL_LINES: usize = 100;

pub fn default_log_config() -> Value {
    json!({
        "enabled": true,
        "level": "info",
        "collectionEnabled": true,
        "apiEnabled": false,
        "apiTailLines": LOG_API_DEFAULT_TAIL_LINES,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedApiManagementConfig {
    pub log_enabled: bool,
    pub restart_enabled: bool,
    pub upgrade_enabled: bool,
    pub diagnostics_enabled: bool,
    pub log_tail_lines: usize,
}

pub fn default_api_management_config() -> Value {
    json!({
        "logEnabled": false,
        "restartEnabled": false,
        "upgradeEnabled": false,
        "diagnosticsEnabled": true,
        "logTailLines": LOG_API_DEFAULT_TAIL_LINES,
    })
}

pub fn api_management_config_for_frontend(store: &UiSettingsStore) -> Value {
    let mut stored = store
        .value
        .get("apiManagement")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    // Read the legacy log API settings until every existing installation has
    // saved the new API Management form at least once.
    if store.value.get("apiManagement").is_none() {
        if let Some(log) = store.value.get("logConfig") {
            if let Value::Object(ref mut map) = stored {
                if let Some(value) = log.get("apiEnabled") {
                    map.insert("logEnabled".into(), value.clone());
                }
                if let Some(value) = log.get("apiTailLines") {
                    map.insert("logTailLines".into(), value.clone());
                }
            }
        }
    }
    merge_json_values(default_api_management_config(), stored)
}

pub fn parse_api_management_config(value: &Value) -> ParsedApiManagementConfig {
    ParsedApiManagementConfig {
        log_enabled: value
            .get("logEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        restart_enabled: value
            .get("restartEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        upgrade_enabled: value
            .get("upgradeEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        diagnostics_enabled: value
            .get("diagnosticsEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        log_tail_lines: value
            .get("logTailLines")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or(LOG_API_DEFAULT_TAIL_LINES)
            .clamp(1, LOG_API_MAX_TAIL_LINES),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLogConfig {
    pub enabled: bool,
    pub level: String,
    pub collection_enabled: bool,
    pub api_enabled: bool,
    pub api_tail_lines: usize,
}

pub fn parse_log_config(value: &Value) -> ParsedLogConfig {
    let enabled = value
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let level = value
        .get("level")
        .and_then(Value::as_str)
        .unwrap_or("info")
        .to_ascii_lowercase();
    let api_enabled = value
        .get("apiEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let collection_enabled = value
        .get("collectionEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let api_tail_lines = value
        .get("apiTailLines")
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .unwrap_or(100)
        .clamp(1, LOG_API_MAX_TAIL_LINES);
    ParsedLogConfig {
        enabled,
        level,
        collection_enabled,
        api_enabled,
        api_tail_lines,
    }
}

pub fn validate_log_config(value: &Value) -> Result<(), String> {
    let parsed = parse_log_config(value);
    if parsed.collection_enabled && (!parsed.enabled || !parsed.level.eq_ignore_ascii_case("info"))
    {
        return Err(
            "log collection can only be enabled while local logging uses info level".into(),
        );
    }
    Ok(())
}

pub fn log_config_for_frontend(store: &UiSettingsStore) -> Value {
    let stored = store
        .value
        .get("logConfig")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    merge_json_values(default_log_config(), stored)
}

pub fn normalize_common_config_app_type(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-desktop" => Some("claude"),
        "codex" | "omo" | "omo_slim" => Some("codex"),
        "gemini" => Some("gemini"),
        _ => None,
    }
}

pub fn common_config_snippet_for_frontend(store: &UiSettingsStore, app_type: &str) -> Value {
    let Some(key) = normalize_common_config_app_type(app_type) else {
        return Value::Null;
    };
    store
        .value
        .get("commonConfigSnippets")
        .and_then(|snippets| snippets.get(key))
        .and_then(Value::as_str)
        .filter(|snippet| !snippet.trim().is_empty())
        .map(|snippet| json!(snippet))
        .unwrap_or(Value::Null)
}

fn merge_json_values(base: Value, patch: Value) -> Value {
    match (base, patch) {
        (Value::Object(mut base_map), Value::Object(patch_map)) => {
            for (key, patch_value) in patch_map {
                match base_map.get_mut(&key) {
                    Some(existing) => {
                        *existing = merge_json_values(existing.clone(), patch_value);
                    }
                    None => {
                        base_map.insert(key, patch_value);
                    }
                }
            }
            Value::Object(base_map)
        }
        (_, patch_value) => patch_value,
    }
}

pub fn settings_patch_from_args(args: &Value) -> Result<Value, String> {
    let patch = args
        .get("settings")
        .cloned()
        .ok_or_else(|| "settings payload is required".to_string())?;
    if let Some(log_config) = patch.get("logConfig") {
        validate_log_config(log_config)?;
    }
    validate_backup_policy_patch(&patch)?;
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::settings::config::ServerConfig;

    #[test]
    fn settings_for_frontend_prefers_server_router_config() {
        let store = UiSettingsStore {
            value: json!({ "shareRouterDomain": "jptokenswitch.cc" }),
        };
        let config = ServerConfig {
            workspace: None,
            initialized_at_ms: None,
            auth: Default::default(),
            owner: Default::default(),
            router: crate::domain::settings::config::RouterConfig {
                url: Some("https://sgptokenswitch.cc".to_string()),
                domain: Some("sgptokenswitch.cc".to_string()),
                ..Default::default()
            },
            client: Default::default(),
            setup_completion_notification: None,
            upgrade_policy: Default::default(),
            provider_request_defaults: Default::default(),
            provider_health_check: Default::default(),
            enable_web_terminal: false,
            request_body_limits: Default::default(),
        };
        let settings = store.settings_for_frontend(&config);
        assert_eq!(
            settings["shareRouterDomain"].as_str(),
            Some("sgptokenswitch.cc")
        );
        assert_eq!(
            settings["upgradePolicy"]["delegateUpgradeToRouterOwner"],
            json!(true)
        );
        assert_eq!(
            settings["upgradePolicy"]["autoUpgradeEnabled"],
            json!(false)
        );
        assert_eq!(
            settings["upgradePolicy"]["autoUpgradeCheckIntervalMinutes"],
            json!(60)
        );
    }

    #[test]
    fn merge_preserves_nested_objects() {
        let base = json!({
            "commonConfigConfirmed": false,
            "visibleApps": { "claude": true, "codex": true }
        });
        let patch = json!({
            "commonConfigConfirmed": true,
            "visibleApps": { "gemini": true }
        });
        let merged = merge_json_values(base, patch);
        assert_eq!(merged["commonConfigConfirmed"], json!(true));
        assert_eq!(merged["visibleApps"]["claude"], json!(true));
        assert_eq!(merged["visibleApps"]["codex"], json!(true));
        assert_eq!(merged["visibleApps"]["gemini"], json!(true));
    }

    #[test]
    fn oauth_quota_refresh_interval_reads_settings_or_default() {
        let store = UiSettingsStore {
            value: json!({ "oauthQuotaRefreshIntervalMinutes": 15 }),
        };
        assert_eq!(oauth_quota_refresh_interval_minutes(&store), 15);
        assert_eq!(oauth_quota_refresh_interval_ms(&store), 15 * 60 * 1000);

        let store = UiSettingsStore::default();
        assert_eq!(
            oauth_quota_refresh_interval_minutes(&store),
            DEFAULT_OAUTH_QUOTA_REFRESH_INTERVAL_MINUTES
        );
        assert_eq!(
            oauth_quota_refresh_interval_minutes_from_value(&json!(0)),
            DEFAULT_OAUTH_QUOTA_REFRESH_INTERVAL_MINUTES
        );
    }

    #[test]
    fn oauth_quota_refresh_timeout_reads_settings_or_default() {
        let store = UiSettingsStore {
            value: json!({ "oauthQuotaRefreshTimeoutSeconds": 20 }),
        };
        assert_eq!(oauth_quota_refresh_timeout_seconds(&store), 20);
        assert_eq!(oauth_quota_refresh_timeout_ms(&store), 20_000);

        let store = UiSettingsStore::default();
        assert_eq!(
            oauth_quota_refresh_timeout_seconds(&store),
            DEFAULT_OAUTH_QUOTA_REFRESH_TIMEOUT_SECONDS
        );
        assert_eq!(
            oauth_quota_refresh_timeout_seconds_from_value(&json!(0)),
            DEFAULT_OAUTH_QUOTA_REFRESH_TIMEOUT_SECONDS
        );
    }

    #[test]
    fn backup_policy_reads_supported_values_or_defaults() {
        assert_eq!(
            backup_policy(&UiSettingsStore::default()),
            BackupPolicy::default()
        );

        let configured = UiSettingsStore {
            value: json!({
                "backupIntervalHours": 0,
                "backupRetainCount": 50
            }),
        };
        assert_eq!(
            backup_policy(&configured),
            BackupPolicy {
                interval_hours: 0,
                retain_count: 50,
            }
        );

        let malformed = json!({
            "backupIntervalHours": 7,
            "backupRetainCount": 0
        });
        assert_eq!(
            backup_policy_from_value(&malformed),
            BackupPolicy::default()
        );
    }

    #[test]
    fn generic_settings_patch_validates_backup_policy() {
        assert!(settings_patch_from_args(&json!({
            "settings": {
                "backupIntervalHours": 12,
                "backupRetainCount": 3
            }
        }))
        .is_ok());
        assert!(settings_patch_from_args(&json!({
            "settings": { "backupIntervalHours": 7 }
        }))
        .unwrap_err()
        .contains("backupIntervalHours"));
        assert!(settings_patch_from_args(&json!({
            "settings": { "backupRetainCount": 0 }
        }))
        .unwrap_err()
        .contains("backupRetainCount"));
    }

    #[test]
    fn for_frontend_applies_defaults() {
        let store = UiSettingsStore {
            value: json!({ "commonConfigConfirmed": true }),
        };
        let frontend = store.for_frontend();
        assert_eq!(frontend["commonConfigConfirmed"], json!(true));
        assert!(frontend.get("visibleApps").is_some());
    }

    #[test]
    fn rectifier_and_optimizer_configs_merge_defaults() {
        let store = UiSettingsStore {
            value: json!({
                "rectifierConfig": { "enabled": false },
                "optimizerConfig": { "enabled": true, "cacheTtl": "5m" }
            }),
        };
        let rectifier = rectifier_config_for_frontend(&store);
        assert_eq!(rectifier["enabled"], json!(false));
        assert_eq!(rectifier["requestThinkingSignature"], json!(true));

        let optimizer = optimizer_config_for_frontend(&store);
        assert_eq!(optimizer["enabled"], json!(true));
        assert_eq!(optimizer["cacheTtl"], json!("5m"));
        assert_eq!(optimizer["thinkingOptimizer"], json!(true));
    }

    #[test]
    fn common_config_snippet_round_trip() {
        let mut store = UiSettingsStore::default();
        store.apply_patch(json!({
            "commonConfigSnippets": {
                "claude": "{ \"env\": {} }",
                "codex": "# common"
            }
        }));
        assert_eq!(
            common_config_snippet_for_frontend(&store, "claude"),
            json!("{ \"env\": {} }")
        );
        assert_eq!(
            normalize_common_config_app_type("claude-desktop"),
            Some("claude")
        );
        assert_eq!(normalize_common_config_app_type("omo"), Some("codex"));
        assert!(normalize_common_config_app_type("hermes").is_none());
    }

    #[test]
    fn log_config_merges_defaults() {
        let store = UiSettingsStore {
            value: json!({
                "logConfig": { "level": "debug" }
            }),
        };
        let log = log_config_for_frontend(&store);
        assert_eq!(log["enabled"], json!(true));
        assert_eq!(log["level"], json!("debug"));
        assert_eq!(log["collectionEnabled"], json!(true));
        assert_eq!(log["apiEnabled"], json!(false));
        assert_eq!(log["apiTailLines"], json!(LOG_API_DEFAULT_TAIL_LINES));
    }

    #[test]
    fn parse_log_config_clamps_api_tail_lines() {
        let parsed = parse_log_config(&json!({
            "enabled": false,
            "level": "WARN",
            "apiEnabled": true,
            "apiTailLines": 5000
        }));
        assert!(!parsed.enabled);
        assert_eq!(parsed.level, "warn");
        assert!(parsed.collection_enabled);
        assert!(parsed.api_enabled);
        assert_eq!(parsed.api_tail_lines, LOG_API_MAX_TAIL_LINES);

        let parsed = parse_log_config(&json!({}));
        assert!(parsed.enabled);
        assert_eq!(parsed.level, "info");
        assert!(parsed.collection_enabled);
        assert!(!parsed.api_enabled);
        assert_eq!(parsed.api_tail_lines, LOG_API_DEFAULT_TAIL_LINES);
    }

    #[test]
    fn log_collection_requires_enabled_info_logging() {
        assert!(validate_log_config(&json!({
            "enabled": true,
            "level": "info",
            "collectionEnabled": true
        }))
        .is_ok());
        assert!(validate_log_config(&json!({
            "enabled": true,
            "level": "debug",
            "collectionEnabled": false
        }))
        .is_ok());
        assert!(validate_log_config(&json!({
            "enabled": true,
            "level": "debug",
            "collectionEnabled": true
        }))
        .is_err());
        assert!(validate_log_config(&json!({
            "enabled": false,
            "level": "info",
            "collectionEnabled": true
        }))
        .is_err());
    }

    #[test]
    fn generic_settings_patch_enforces_log_collection_invariants() {
        assert!(settings_patch_from_args(&json!({
            "settings": {
                "logConfig": {
                    "enabled": true,
                    "level": "debug",
                    "collectionEnabled": true
                }
            }
        }))
        .is_err());
    }

    #[test]
    fn api_management_migrates_legacy_log_api_settings() {
        let legacy = UiSettingsStore {
            value: json!({
                "logConfig": { "apiEnabled": true, "apiTailLines": 250 }
            }),
        };
        let migrated = api_management_config_for_frontend(&legacy);
        let parsed = parse_api_management_config(&migrated);
        assert!(parsed.log_enabled);
        assert_eq!(parsed.log_tail_lines, 250);
        assert!(!parsed.restart_enabled);
        assert!(!parsed.upgrade_enabled);

        let explicit = UiSettingsStore {
            value: json!({
                "logConfig": { "apiEnabled": true, "apiTailLines": 250 },
                "apiManagement": { "logEnabled": false, "logTailLines": 20 }
            }),
        };
        let parsed = parse_api_management_config(&api_management_config_for_frontend(&explicit));
        assert!(!parsed.log_enabled);
        assert_eq!(parsed.log_tail_lines, 20);
    }

    #[test]
    fn round_trip_save_load() {
        let dir =
            std::env::temp_dir().join(format!("tokenswitch-ui-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut store = UiSettingsStore::default();
        store.apply_patch(json!({ "language": "en" }));
        store.save(&dir).unwrap();
        let loaded = UiSettingsStore::load_or_default(&dir).unwrap();
        assert_eq!(loaded.value["language"], json!("en"));
        let _ = fs::remove_dir_all(&dir);
    }
}
