//! Transactional repository and migration boundary for the Server's core
//! Provider, Account, Share, and Usage stores.
//!
//! Migration starts with a verified SQLite shadow, advances through a durable
//! prepared marker, and finally makes SQLite authoritative. Account and
//! Provider payloads are always copied from their encrypted persistence form;
//! plaintext credentials are never serialized into the database.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{ensure, Context};
use rusqlite::{params, Connection, OpenFlags, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::domain::accounts::store::AccountStore;
use crate::domain::providers::runtime::managed_account_binding_with_generation;
use crate::domain::providers::store::{providers_path, ProviderStore};
use crate::domain::sharing::shares::{shares_path, ShareStore};
use crate::domain::usage::store::{usage_directory, UsageLog, UsageStore};

pub(crate) mod capability_context;
mod history;
pub(crate) mod market_termination;
mod payload;
mod quota;
mod schema;
pub(crate) mod value_quota;
mod wal;

use payload::{
    encrypted_account_payloads, encrypted_provider_payloads,
    ensure_account_payload_secrets_are_encrypted, share_payloads,
};
use schema::initialize_schema;
use wal::validate_wal_if_present;

pub(crate) const DATABASE_FILE_NAME: &str = "server-store.sqlite3";
pub(crate) const MARKER_FILE_NAME: &str = "server-store-migration.json";
pub(crate) const ACTIVATION_REQUEST_FILE_NAME: &str = "server-store-activation-request.json";
const SCHEMA_VERSION: i64 = 11;
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AuthorityState {
    ShadowVerified,
    Prepared,
    Committed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MigrationMarker {
    pub schema_version: u32,
    pub authority: AuthorityState,
    pub source_digest: String,
    pub database_file: String,
    pub prepared_at_ms: Option<i64>,
    pub committed_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_backup_dir: Option<String>,
}

pub(crate) struct AuthoritativeStores {
    pub providers: ProviderStore,
    pub accounts: AccountStore,
    pub shares: ShareStore,
    pub usage: UsageStore,
}

struct CommitObservation {
    domain: &'static str,
    started: Instant,
    succeeded: bool,
}

impl CommitObservation {
    fn start(domain: &'static str) -> Self {
        Self {
            domain,
            started: Instant::now(),
            succeeded: false,
        }
    }

    fn succeed(&mut self) {
        self.succeeded = true;
    }
}

impl Drop for CommitObservation {
    fn drop(&mut self) {
        crate::metrics::record_server_sqlite_commit(
            self.domain,
            if self.succeeded { "success" } else { "failure" },
            self.started.elapsed(),
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShadowImportReport {
    pub source_digest: String,
    pub provider_count: usize,
    pub account_count: usize,
    pub share_count: usize,
    pub usage_count: usize,
    pub source_file_count: usize,
    pub credentials_verified: usize,
}

pub(crate) struct ShadowImportInput<'a> {
    pub providers: &'a ProviderStore,
    pub accounts: &'a AccountStore,
    pub shares: &'a ShareStore,
    pub usage: &'a UsageStore,
}

#[derive(Debug, Clone)]
struct SourceFile {
    relative_path: String,
    bytes: Vec<u8>,
    sha256: String,
}

pub(crate) fn database_path(config_dir: &Path) -> PathBuf {
    config_dir.join(DATABASE_FILE_NAME)
}

pub(crate) fn marker_path(config_dir: &Path) -> PathBuf {
    config_dir.join(MARKER_FILE_NAME)
}

/// Rebuild and atomically replace the shadow database. The caller must already
/// own the data-directory lock; Server startup satisfies that precondition.
pub(crate) fn refresh_shadow(
    config_dir: &Path,
    input: ShadowImportInput<'_>,
) -> anyhow::Result<ShadowImportReport> {
    refresh_shadow_with_hook(config_dir, input, |_| Ok(()))
}

/// Fast startup path: reuse an unchanged verified shadow, otherwise rebuild it
/// from the still-authoritative legacy stores.
pub(crate) fn ensure_shadow(
    config_dir: &Path,
    input: ShadowImportInput<'_>,
) -> anyhow::Result<ShadowImportReport> {
    upgrade_schema(config_dir)?;
    if read_marker(config_dir)?.is_some() {
        match verify_shadow(
            config_dir,
            ShadowImportInput {
                providers: input.providers,
                accounts: input.accounts,
                shares: input.shares,
                usage: input.usage,
            },
        ) {
            Ok(report) => return Ok(report),
            Err(error) => tracing::warn!(
                error = %error,
                "existing SQLite shadow is stale or invalid; rebuilding from authoritative legacy stores"
            ),
        }
    }
    refresh_shadow(config_dir, input)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShadowImportStage {
    SourcesRead,
    DatabaseCreated,
    TransactionCommitted,
    BeforeReplace,
    DatabaseReplaced,
    MarkerWritten,
}

pub(crate) fn refresh_shadow_with_hook(
    config_dir: &Path,
    input: ShadowImportInput<'_>,
    mut hook: impl FnMut(ShadowImportStage) -> anyhow::Result<()>,
) -> anyhow::Result<ShadowImportReport> {
    fs::create_dir_all(config_dir)
        .with_context(|| format!("create config directory {}", config_dir.display()))?;
    if read_marker(config_dir)?.is_some_and(|marker| marker.authority == AuthorityState::Committed)
    {
        anyhow::bail!("refusing to rebuild a committed SQLite authority from legacy files");
    }

    let sources = collect_sources(config_dir)?;
    hook(ShadowImportStage::SourcesRead)?;
    let source_digest = aggregate_source_digest(&sources);
    let temporary = temporary_database_path(config_dir);
    let result: anyhow::Result<ShadowImportReport> = (|| {
        let mut connection = open_database(&temporary, false)?;
        initialize_schema(&connection)?;
        hook(ShadowImportStage::DatabaseCreated)?;
        let transaction = connection
            .transaction()
            .context("begin Server SQLite shadow import")?;
        import_sources(&transaction, &sources)?;
        let credentials_verified = import_domain_rows(&transaction, config_dir, &input)?;
        set_meta(&transaction, "source_digest", &source_digest)?;
        set_meta(&transaction, "authority", "shadow_verified")?;
        set_meta(&transaction, "imported_at_ms", &now_ms().to_string())?;
        transaction
            .commit()
            .context("commit Server SQLite shadow import")?;
        hook(ShadowImportStage::TransactionCommitted)?;
        verify_connection(&connection, &input, &source_digest)?;
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .context("checkpoint Server SQLite shadow database")?;
        drop(connection);
        sync_file(&temporary)?;
        set_private_file_permissions(&temporary)?;
        hook(ShadowImportStage::BeforeReplace)?;
        fs::rename(&temporary, database_path(config_dir)).with_context(|| {
            format!(
                "replace Server SQLite shadow database {}",
                database_path(config_dir).display()
            )
        })?;
        crate::infra::storage::sync_directory(config_dir)?;
        hook(ShadowImportStage::DatabaseReplaced)?;
        write_marker(
            config_dir,
            &MigrationMarker {
                schema_version: SCHEMA_VERSION as u32,
                authority: AuthorityState::ShadowVerified,
                source_digest: source_digest.clone(),
                database_file: DATABASE_FILE_NAME.to_string(),
                prepared_at_ms: None,
                committed_at_ms: None,
                legacy_backup_dir: None,
            },
        )?;
        hook(ShadowImportStage::MarkerWritten)?;
        Ok(ShadowImportReport {
            source_digest,
            provider_count: input.providers.providers.len(),
            account_count: input.accounts.accounts.len(),
            share_count: input.shares.shares.len(),
            usage_count: input.usage.logs.len(),
            source_file_count: sources.len(),
            credentials_verified,
        })
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        let _ = fs::remove_file(temporary.with_extension("sqlite3-wal"));
        let _ = fs::remove_file(temporary.with_extension("sqlite3-shm"));
    }
    result
}

pub(crate) fn verify_shadow(
    config_dir: &Path,
    input: ShadowImportInput<'_>,
) -> anyhow::Result<ShadowImportReport> {
    let marker = read_marker(config_dir)?.context("Server SQLite migration marker is missing")?;
    ensure!(
        marker.authority != AuthorityState::Committed,
        "committed SQLite authority requires the authoritative repository reader"
    );
    let sources = collect_sources(config_dir)?;
    let source_digest = aggregate_source_digest(&sources);
    ensure!(
        marker.source_digest == source_digest,
        "legacy stores changed after the SQLite shadow was built"
    );
    let connection = open_database(&database_path(config_dir), true)?;
    verify_connection(&connection, &input, &source_digest)?;
    Ok(ShadowImportReport {
        source_digest,
        provider_count: input.providers.providers.len(),
        account_count: input.accounts.accounts.len(),
        share_count: input.shares.shares.len(),
        usage_count: input.usage.logs.len(),
        source_file_count: sources.len(),
        credentials_verified: input.accounts.accounts.len(),
    })
}

pub(crate) fn read_marker(config_dir: &Path) -> anyhow::Result<Option<MigrationMarker>> {
    let path = marker_path(config_dir);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    let marker: MigrationMarker =
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))?;
    ensure!(
        (1..=SCHEMA_VERSION as u32).contains(&marker.schema_version),
        "unsupported Server SQLite marker schema {}",
        marker.schema_version
    );
    ensure!(
        marker.database_file == DATABASE_FILE_NAME,
        "Server SQLite marker points outside its fixed database file"
    );
    Ok(Some(marker))
}

/// Only called on the live data directory (never by read-only restore
/// validation). Authority and source digest are preserved across the upgrade.
pub(crate) fn upgrade_schema(config_dir: &Path) -> anyhow::Result<()> {
    let Some(mut marker) = read_marker(config_dir)? else {
        return Ok(());
    };
    let database = database_path(config_dir);
    ensure!(
        database.is_file(),
        "SQLite migration marker has no database; restore a complete backup"
    );
    validate_wal_if_present(&database)?;
    let connection = open_database(&database, false)?;
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    ensure!(
        i64::from(marker.schema_version) <= version,
        "SQLite database schema is older than its authority marker; restore a complete backup"
    );
    let digest: String = connection.query_row(
        "SELECT value FROM meta WHERE key='source_digest'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        digest == marker.source_digest,
        "SQLite migration source digest mismatch"
    );
    schema::migrate_to_current(&connection)?;
    if version != SCHEMA_VERSION {
        checkpoint_database(&connection)?;
    }
    if marker.schema_version != SCHEMA_VERSION as u32 {
        marker.schema_version = SCHEMA_VERSION as u32;
        write_marker(config_dir, &marker)?;
    }
    Ok(())
}

pub(crate) fn validate_backup_pair(stage_dir: &Path) -> anyhow::Result<()> {
    let marker =
        read_marker(stage_dir)?.context("SQLite backup is missing its migration marker")?;
    let database = database_path(stage_dir);
    ensure!(
        database.is_file(),
        "SQLite backup is missing {DATABASE_FILE_NAME}"
    );
    validate_wal_if_present(&database)?;
    let connection = open_database(&database, true)?;
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "staged SQLite integrity_check failed: {integrity}"
    );
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    ensure!(
        (1..=SCHEMA_VERSION).contains(&version) && i64::from(marker.schema_version) <= version,
        "staged SQLite schema version is unsupported"
    );
    let source_digest: String = connection.query_row(
        "SELECT value FROM meta WHERE key='source_digest'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        source_digest == marker.source_digest,
        "SQLite marker/source digest mismatch"
    );
    let authority: String =
        connection.query_row("SELECT value FROM meta WHERE key='authority'", [], |row| {
            row.get(0)
        })?;
    ensure!(
        authority
            == match marker.authority {
                AuthorityState::ShadowVerified => "shadow_verified",
                AuthorityState::Prepared => "prepared",
                AuthorityState::Committed => "committed",
            },
        "SQLite marker/database authority mismatch"
    );
    validate_payload_digests(&connection)?;
    let fk_error: Option<(String, i64)> = connection
        .query_row("PRAGMA foreign_key_check", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    ensure!(
        fk_error.is_none(),
        "staged SQLite foreign-key graph is invalid"
    );
    let mut statement = connection.prepare(
        "SELECT relative_path,sha256,byte_length FROM legacy_blobs ORDER BY relative_path",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (relative, expected_sha, expected_len) = row?;
        let payload: Vec<u8> = connection.query_row(
            "SELECT payload FROM legacy_blobs WHERE relative_path=?1",
            params![relative],
            |row| row.get(0),
        )?;
        ensure!(
            i64::try_from(payload.len())? == expected_len && sha256_hex(&payload) == expected_sha,
            "staged SQLite legacy blob is corrupt: {relative}"
        );
        if marker.authority != AuthorityState::Committed {
            let path = stage_dir.join(safe_relative_path(&relative)?);
            let bytes = fs::read(&path)
                .with_context(|| format!("read staged SQLite source {}", path.display()))?;
            ensure!(
                bytes == payload,
                "staged SQLite source does not match legacy blob: {relative}"
            );
        }
    }
    drop(statement);
    validate_authoritative_graph(&connection, stage_dir)?;
    Ok(())
}

/// Rebuild the three reference-bearing stores from the encrypted rollback
/// payloads and validate their semantic graph. Materialization happens outside
/// the staged backup so validation is read-only with respect to restore input.
fn validate_authoritative_graph(connection: &Connection, key_dir: &Path) -> anyhow::Result<()> {
    let suffix: [u8; 8] = rand::random();
    let temporary = std::env::temp_dir().join(format!(
        "tokenswitch-client-store-validate-{}-{}",
        std::process::id(),
        hex::encode(suffix)
    ));
    fs::create_dir(&temporary)
        .with_context(|| format!("create SQLite graph validation dir {}", temporary.display()))?;
    set_private_directory_permissions(&temporary)?;
    let result = (|| {
        materialize_blob_if_present(connection, "providers.json", &temporary)?;
        materialize_blob_if_present(connection, "accounts.json", &temporary)?;
        materialize_blob_if_present(connection, "shares.json", &temporary)?;
        let key_source = crate::domain::accounts::store::accounts_key_path(key_dir);
        if key_source.is_file() {
            let key = fs::read(&key_source)
                .with_context(|| format!("read SQLite graph key {}", key_source.display()))?;
            crate::infra::storage::write_bytes_atomic(
                &crate::domain::accounts::store::accounts_key_path(&temporary),
                &key,
            )?;
        }

        let providers = ProviderStore::load_runtime_or_default(&temporary)
            .context("load Providers while validating SQLite graph")?;
        let accounts = AccountStore::load_from_path(
            key_dir,
            &crate::domain::accounts::store::accounts_path(&temporary),
        )
        .context("load Accounts while validating SQLite graph")?;
        let shares = ShareStore::load_or_default(&temporary)
            .context("load Shares while validating SQLite graph")?;

        for (table, expected) in [
            ("providers", providers.providers.len()),
            ("accounts", accounts.accounts.len()),
            ("shares", shares.shares.len()),
        ] {
            let count: i64 =
                connection.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })?;
            ensure!(
                count == i64::try_from(expected)?,
                "staged SQLite {table} rollback payload count mismatch"
            );
        }
        ensure!(
            provider_key_hash(connection)? == expected_provider_key_hash(&providers),
            "staged SQLite Provider rollback payload does not match normalized rows"
        );
        ensure!(
            account_key_hash(connection)? == expected_account_key_hash(&accounts),
            "staged SQLite Account rollback payload does not match normalized rows"
        );
        if let Some(error) =
            crate::domain::sharing::subscription_identity::subscription_reference_graph_errors(
                &providers, &accounts, &shares,
            )
            .into_iter()
            .next()
        {
            anyhow::bail!("staged SQLite subscription reference graph is invalid: {error}");
        }
        Ok(())
    })();
    let cleanup = fs::remove_dir_all(&temporary);
    if result.is_ok() {
        cleanup.with_context(|| {
            format!("remove SQLite graph validation dir {}", temporary.display())
        })?;
    } else {
        let _ = cleanup;
    }
    result
}

/// Promote a verified shadow to the sole authority. Every step is idempotent:
/// startup can call this again after a process exit at any marker boundary.
pub(crate) fn activate_authority(config_dir: &Path) -> anyhow::Result<MigrationMarker> {
    activate_authority_with_hook(config_dir, |_| Ok(()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuthorityTransitionStage {
    LegacyBackupCreated,
    DatabasePrepared,
    MarkerPrepared,
    DatabaseCommitted,
    MarkerCommitted,
    LegacyRetired,
}

pub(crate) fn activate_authority_with_hook(
    config_dir: &Path,
    mut hook: impl FnMut(AuthorityTransitionStage) -> anyhow::Result<()>,
) -> anyhow::Result<MigrationMarker> {
    upgrade_schema(config_dir)?;
    let mut marker = read_marker(config_dir)?.context("SQLite migration marker is missing")?;
    let database = database_path(config_dir);
    ensure!(database.is_file(), "SQLite authority database is missing");

    let backup_relative = marker.legacy_backup_dir.clone().unwrap_or_else(|| {
        let digest_prefix = marker
            .source_digest
            .get(..16)
            .unwrap_or(&marker.source_digest);
        let imported_at_ms = database_meta_value(config_dir, "imported_at_ms")
            .ok()
            .flatten()
            .unwrap_or_else(|| "unknown-time".to_string());
        format!("migration-backups/server-store-{imported_at_ms}-{digest_prefix}")
    });
    let backup_relative_path = safe_relative_path(&backup_relative)?;
    let backup_dir = config_dir.join(&backup_relative_path);

    if marker.authority == AuthorityState::ShadowVerified {
        create_readonly_legacy_backup(config_dir, &backup_dir)?;
        hook(AuthorityTransitionStage::LegacyBackupCreated)?;
        let prepared_at_ms = now_ms();
        set_database_authority(config_dir, AuthorityState::Prepared)?;
        hook(AuthorityTransitionStage::DatabasePrepared)?;
        marker.authority = AuthorityState::Prepared;
        marker.prepared_at_ms = Some(prepared_at_ms);
        marker.legacy_backup_dir = Some(relative_path_string(&backup_relative_path)?);
        write_marker(config_dir, &marker)?;
        hook(AuthorityTransitionStage::MarkerPrepared)?;
    }

    if marker.authority == AuthorityState::Prepared {
        ensure!(
            backup_dir.is_dir(),
            "prepared SQLite migration backup is missing"
        );
        let committed_at_ms = now_ms();
        set_database_authority(config_dir, AuthorityState::Committed)?;
        hook(AuthorityTransitionStage::DatabaseCommitted)?;
        marker.authority = AuthorityState::Committed;
        marker.committed_at_ms = Some(committed_at_ms);
        marker.legacy_backup_dir = Some(relative_path_string(&backup_relative_path)?);
        write_marker(config_dir, &marker)?;
        hook(AuthorityTransitionStage::MarkerCommitted)?;
    }

    ensure!(
        marker.authority == AuthorityState::Committed,
        "SQLite authority was not committed"
    );
    verify_committed_database(config_dir, &marker)?;
    retire_legacy_sources(config_dir)?;
    hook(AuthorityTransitionStage::LegacyRetired)?;
    Ok(marker)
}

pub(crate) fn is_committed(config_dir: &Path) -> anyhow::Result<bool> {
    Ok(
        read_marker(config_dir)?
            .is_some_and(|marker| marker.authority == AuthorityState::Committed),
    )
}

pub(crate) fn authority_activation_requested() -> bool {
    std::env::var("TOKENSWITCH_CLIENT_SQLITE_AUTHORITY")
        .ok()
        .is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "committed"
            )
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActivationRequestStatus {
    Pending,
    Failed,
}

/// An administrator's request, made while the Server runs, to commit the
/// SQLite authority at the next start. Startup owns the data-directory lock,
/// so the transition itself never runs beside live writers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActivationRequest {
    pub status: ActivationRequestStatus,
    pub requested_at_ms: i64,
    pub requested_by: String,
    #[serde(default)]
    pub failed_at_ms: Option<i64>,
    #[serde(default)]
    pub error: Option<String>,
}

pub(crate) fn activation_request_path(config_dir: &Path) -> PathBuf {
    config_dir.join(ACTIVATION_REQUEST_FILE_NAME)
}

/// A missing file is no request; an unreadable one is reported, never acted on.
pub(crate) fn read_activation_request(
    config_dir: &Path,
) -> anyhow::Result<Option<ActivationRequest>> {
    let path = activation_request_path(config_dir);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .with_context(|| format!("parse {}", path.display()))
}

pub(crate) fn write_activation_request(
    config_dir: &Path,
    request: &ActivationRequest,
) -> anyhow::Result<()> {
    crate::infra::storage::write_json_pretty(&activation_request_path(config_dir), request)
        .context("write Server SQLite activation request")
}

pub(crate) fn clear_activation_request(config_dir: &Path) -> anyhow::Result<()> {
    match fs::remove_file(activation_request_path(config_dir)) {
        Ok(()) => crate::infra::storage::sync_directory(config_dir),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("remove Server SQLite activation request"),
    }
}

/// Whether the shadow was built from the legacy files as they are now. A
/// running legacy Server keeps writing them, so `false` is normal: the next
/// start rebuilds the shadow before any activation.
pub(crate) fn shadow_is_current(config_dir: &Path) -> anyhow::Result<bool> {
    let marker = read_marker(config_dir)?.context("Server SQLite migration marker is missing")?;
    Ok(marker.source_digest == aggregate_source_digest(&collect_sources(config_dir)?))
}

static FRESH_INSTALL_ACTIVATION: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The shipped binary commits an empty installation at its first start;
/// embedders such as tests keep the legacy start unless they opt in.
pub(crate) fn enable_fresh_install_activation() {
    FRESH_INSTALL_ACTIVATION.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn fresh_install_activation_enabled() -> bool {
    FRESH_INSTALL_ACTIVATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Why startup commits the SQLite authority, which decides what a failure means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivationTrigger {
    /// A prepared marker or the operator's environment opt-in: failure stops startup.
    Required,
    /// An administrator's request from the running Server.
    Requested,
    /// Nothing to migrate yet: providers, accounts, shares and usage are empty.
    FreshInstall,
}

impl ActivationTrigger {
    pub(crate) fn decide(
        roll_forward_required: bool,
        environment_requested: bool,
        request_pending: bool,
        legacy_stores_empty: bool,
    ) -> Option<Self> {
        if roll_forward_required || environment_requested {
            Some(Self::Required)
        } else if request_pending {
            Some(Self::Requested)
        } else if legacy_stores_empty {
            Some(Self::FreshInstall)
        } else {
            None
        }
    }

    /// A best-effort trigger may leave the legacy stores authoritative only
    /// while the marker still says `shadow_verified`; once prepared, startup
    /// must roll forward like any interrupted migration.
    pub(crate) fn tolerates_failure(self, authority_after: Option<AuthorityState>) -> bool {
        self != Self::Required
            && matches!(authority_after, None | Some(AuthorityState::ShadowVerified))
    }
}

#[cfg(test)]
pub(crate) fn load_authoritative(config_dir: &Path) -> anyhow::Result<AuthoritativeStores> {
    load_stores(config_dir, false)
}

pub(crate) fn load_runtime(config_dir: &Path) -> anyhow::Result<AuthoritativeStores> {
    load_stores(config_dir, true)
}

fn load_stores(config_dir: &Path, runtime: bool) -> anyhow::Result<AuthoritativeStores> {
    upgrade_schema(config_dir)?;
    let marker = read_marker(config_dir)?.context("SQLite migration marker is missing")?;
    ensure!(
        marker.authority == AuthorityState::Committed,
        "SQLite authority is not committed"
    );
    verify_committed_database(config_dir, &marker)?;

    history::recover_interrupted(config_dir)?;
    retire_legacy_sources(config_dir)?;
    let connection = open_database(&database_path(config_dir), true)?;
    let temporary = temporary_materialization_dir(config_dir);
    fs::create_dir_all(&temporary)
        .with_context(|| format!("create SQLite materialization {}", temporary.display()))?;
    set_private_directory_permissions(&temporary)?;
    let result: anyhow::Result<(AuthoritativeStores, bool)> = (|| {
        materialize_blob_if_present(&connection, "providers.json", &temporary)?;
        materialize_blob_if_present(&connection, "accounts.json", &temporary)?;
        materialize_blob_if_present(&connection, "shares.json", &temporary)?;
        let key_source = crate::domain::accounts::store::accounts_key_path(config_dir);
        if key_source.is_file() {
            let key = fs::read(&key_source)
                .with_context(|| format!("read SQLite authority key {}", key_source.display()))?;
            crate::infra::storage::write_bytes_atomic(
                &crate::domain::accounts::store::accounts_key_path(&temporary),
                &key,
            )?;
        }
        let providers = ProviderStore::load_runtime_or_default(&temporary)
            .context("load Providers from committed SQLite authority")?;
        let accounts = AccountStore::load_from_path(
            config_dir,
            &crate::domain::accounts::store::accounts_path(&temporary),
        )
        .context("load Accounts from committed SQLite authority")?;
        let shares = ShareStore::load_or_default(&temporary)
            .context("load Shares from committed SQLite authority")?;
        let mut usage = if runtime {
            UsageStore::default()
        } else {
            UsageStore::from_authoritative_logs(load_usage_logs(&connection)?).0
        };
        let mut recovered = false;
        usage.quota_ledger = if runtime {
            quota::load_runtime(config_dir, &connection)?
        } else {
            quota::load(&connection)?
        };
        if !runtime {
            for log in &usage.logs {
                usage.quota_ledger.record(log).map_err(anyhow::Error::msg)?;
            }
            recovered |= usage.quota_ledger.recover_pending();
        }
        usage.set_export_watermark(history::next_export_sequence(&connection)?.saturating_sub(1));
        if runtime {
            history::attach(config_dir, &mut usage)?;
        }
        Ok((
            AuthoritativeStores {
                providers,
                accounts,
                shares,
                usage,
            },
            recovered,
        ))
    })();
    let cleanup = fs::remove_dir_all(&temporary);
    if let Err(error) = cleanup {
        tracing::warn!(error = %error, path = %temporary.display(), "failed to remove SQLite materialization directory");
    }
    let (stores, recovered) = result?;
    drop(connection);
    if recovered {
        persist_quota_metadata(config_dir, &stores.usage.quota_ledger)
            .context("persist interrupted quota recovery to SQLite authority")?;
    }
    Ok(stores)
}

pub(crate) fn runtime_quota(
    config_dir: &Path,
) -> anyhow::Result<crate::domain::usage::quota_ledger::QuotaUsageLedger> {
    let connection = open_database(&database_path(config_dir), true)?;
    quota::load_runtime(config_dir, &connection)
}

pub(crate) fn persist_quota_metadata(
    config_dir: &Path,
    ledger: &crate::domain::usage::quota_ledger::QuotaUsageLedger,
) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection.transaction()?;
    quota::merge(&transaction, ledger)?;
    bump_repository_generation(&transaction)?;
    transaction.commit()?;
    Ok(())
}

pub(crate) fn persist_providers(
    config_dir: &Path,
    providers: &ProviderStore,
) -> anyhow::Result<()> {
    let mut observation = CommitObservation::start("providers");
    assert_committed(config_dir)?;
    let bytes = serialize_provider_store(config_dir, providers)?;
    let root: Value =
        serde_json::from_slice(&bytes).context("parse encrypted Provider persistence payload")?;
    let payloads = encrypted_provider_payloads(Some(&root), providers)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction()
        .context("begin Provider SQLite commit")?;
    for stored in &providers.providers {
        let key = (stored.app.as_str().to_string(), stored.provider.id.clone());
        let payload = payloads
            .get(&key)
            .context("encrypted Provider record is missing")?;
        let payload_json = serde_json::to_string(payload)?;
        let changed = transaction.execute(
            "INSERT INTO providers(app,provider_id,provider_type,revision,credential_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(app,provider_id) DO UPDATE SET provider_type=excluded.provider_type,revision=excluded.revision,
             credential_generation=excluded.credential_generation,payload_json=excluded.payload_json,payload_sha256=excluded.payload_sha256
             WHERE excluded.revision > providers.revision OR
               (excluded.revision = providers.revision AND excluded.credential_generation >= providers.credential_generation)",
            params![stored.app.as_str(), stored.provider.id, stored.provider_type.as_str(),
                to_sql_u64(stored.resource.revision)?, to_sql_u64(stored.resource.credential_generation)?,
                payload_json, sha256_hex(payload_json.as_bytes())],
        )?;
        ensure!(
            changed == 1,
            "stale Provider revision/generation SQLite commit rejected"
        );
    }
    transaction.execute("DELETE FROM provider_accounts", [])?;
    delete_missing_composite_keys(
        &transaction,
        "providers",
        "app",
        "provider_id",
        providers
            .providers
            .iter()
            .map(|stored| (stored.app.as_str(), stored.provider.id.as_str())),
    )?;
    for stored in &providers.providers {
        if let Some((provider_type, account_id, generation)) =
            managed_account_binding_with_generation(stored)
        {
            transaction.execute(
                "INSERT INTO provider_accounts(app,provider_id,provider_type,account_id,auth_identity_generation) VALUES(?1,?2,?3,?4,?5)",
                params![stored.app.as_str(), stored.provider.id, provider_type.as_str(), account_id, to_sql_u64(generation)?],
            )?;
        }
    }
    upsert_legacy_blob(&transaction, "providers.json", &bytes)?;
    bump_repository_generation(&transaction)?;
    transaction
        .commit()
        .context("commit Provider SQLite transaction")?;
    checkpoint_database(&connection)?;
    observation.succeed();
    Ok(())
}

pub(crate) fn persist_accounts(config_dir: &Path, accounts: &AccountStore) -> anyhow::Result<()> {
    persist_accounts_with_hook(config_dir, accounts, || Ok(()))
}

fn persist_accounts_with_hook(
    config_dir: &Path,
    accounts: &AccountStore,
    mut before_commit: impl FnMut() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut observation = CommitObservation::start("accounts");
    assert_committed(config_dir)?;
    let bytes = serialize_account_store(config_dir, accounts)?;
    let root: Value =
        serde_json::from_slice(&bytes).context("parse encrypted Account persistence payload")?;
    let payloads = encrypted_account_payloads(Some(&root), accounts)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction()
        .context("begin Account SQLite commit")?;
    for account in &accounts.accounts {
        let key = (
            account.provider_type.as_str().to_string(),
            account.id.clone(),
        );
        let payload = payloads
            .get(&key)
            .context("encrypted Account record is missing")?;
        ensure_account_payload_secrets_are_encrypted(payload)?;
        let payload_json = serde_json::to_string(payload)?;
        let changed = transaction.execute(
            "INSERT INTO accounts(provider_type,account_id,auth_identity_generation,token_refresh_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(provider_type,account_id) DO UPDATE SET auth_identity_generation=excluded.auth_identity_generation,
             token_refresh_generation=excluded.token_refresh_generation,payload_json=excluded.payload_json,payload_sha256=excluded.payload_sha256
             WHERE excluded.auth_identity_generation > accounts.auth_identity_generation OR
               (excluded.auth_identity_generation = accounts.auth_identity_generation AND
                excluded.token_refresh_generation >= accounts.token_refresh_generation)",
            params![account.provider_type.as_str(), account.id, to_sql_u64(account.auth_identity_generation)?,
                to_sql_u64(account.token_refresh_generation)?, payload_json, sha256_hex(payload_json.as_bytes())],
        )?;
        ensure!(
            changed == 1,
            "stale Account identity/token generation SQLite commit rejected"
        );
    }
    delete_missing_composite_keys(
        &transaction,
        "accounts",
        "provider_type",
        "account_id",
        accounts
            .accounts
            .iter()
            .map(|account| (account.provider_type.as_str(), account.id.as_str())),
    )?;
    upsert_legacy_blob(&transaction, "accounts.json", &bytes)?;
    bump_repository_generation(&transaction)?;
    before_commit()?;
    transaction
        .commit()
        .context("commit Account SQLite transaction")?;
    checkpoint_database(&connection)?;
    observation.succeed();
    Ok(())
}

pub(crate) fn persist_shares(config_dir: &Path, shares: &ShareStore) -> anyhow::Result<()> {
    persist_shares_with_value_initializations(config_dir, shares, &ShareValueEdits::default())
}

#[derive(Clone, Default)]
pub(crate) struct ShareValueEdits {
    pub initializations: Vec<value_quota::Initialization>,
    pub conversions: Vec<value_quota::conversion::Conversion>,
    pub actor: String,
    pub now: i64,
    pub settings_receipt: Option<capability_context::SettingsReceipt>,
    pub reviewed_values: Vec<value_quota::ReviewedWindow>,
}

pub(crate) fn persist_shares_with_value_initializations(
    config_dir: &Path,
    shares: &ShareStore,
    edits: &ShareValueEdits,
) -> anyhow::Result<()> {
    let mut observation = CommitObservation::start("shares");
    assert_committed(config_dir)?;
    value_quota::ensure_initializations_unfenced(config_dir, &edits.initializations)?;
    value_quota::conversion::ensure_unfenced(config_dir, &edits.conversions)?;
    let bytes = serde_json::to_vec_pretty(shares).context("encode Share SQLite payload")?;
    let root: Value = serde_json::from_slice(&bytes)?;
    let payloads = share_payloads(Some(&root), shares)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .context("begin Share SQLite commit")?;
    for reviewed in &edits.reviewed_values {
        reviewed.verify(&transaction, config_dir)?;
    }
    validate_share_revision_transition(&transaction, shares)?;
    value_quota::conversion::apply_in_tx(&transaction, &edits.conversions)?;
    if !edits.initializations.is_empty() {
        value_quota::initialize_in_tx(
            &transaction,
            &edits.initializations,
            &edits.actor,
            edits.now,
        )?;
    }
    value_quota::conversion::finalize_in_tx(&transaction, &edits.conversions, shares)?;
    if let Some(receipt) = &edits.settings_receipt {
        capability_context::persist_settings_receipt(&transaction, receipt)?;
    }
    transaction.execute("DELETE FROM share_bindings", [])?;
    transaction.execute("DELETE FROM shares", [])?;
    import_share_rows(&transaction, shares, &payloads)?;
    upsert_legacy_blob(&transaction, "shares.json", &bytes)?;
    bump_repository_generation(&transaction)?;
    transaction
        .commit()
        .context("commit Share SQLite transaction")?;
    checkpoint_database(&connection)?;
    observation.succeed();
    Ok(())
}

/// Atomically replace the complete Provider/Account/Share reference graph.
/// This is used by identity rebind operations whose three generations must
/// become visible at one commit point.
pub(crate) fn persist_reference_graph(
    config_dir: &Path,
    providers: &ProviderStore,
    accounts: &AccountStore,
    shares: &ShareStore,
) -> anyhow::Result<()> {
    let mut observation = CommitObservation::start("reference_graph");
    assert_committed(config_dir)?;
    let provider_bytes = serialize_provider_store(config_dir, providers)?;
    let account_bytes = serialize_account_store(config_dir, accounts)?;
    let share_bytes = serde_json::to_vec_pretty(shares).context("encode Share SQLite payload")?;
    let provider_root: Value = serde_json::from_slice(&provider_bytes)?;
    let account_root: Value = serde_json::from_slice(&account_bytes)?;
    let share_root: Value = serde_json::from_slice(&share_bytes)?;
    let provider_payloads = encrypted_provider_payloads(Some(&provider_root), providers)?;
    let account_payloads = encrypted_account_payloads(Some(&account_root), accounts)?;
    let share_payloads = share_payloads(Some(&share_root), shares)?;

    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction()
        .context("begin reference graph SQLite commit")?;
    validate_share_revision_transition(&transaction, shares)?;
    transaction.execute("DELETE FROM share_bindings", [])?;
    transaction.execute("DELETE FROM shares", [])?;
    transaction.execute("DELETE FROM provider_accounts", [])?;

    for account in &accounts.accounts {
        let payload = account_payloads
            .get(&(
                account.provider_type.as_str().to_string(),
                account.id.clone(),
            ))
            .context("encrypted Account graph record is missing")?;
        ensure_account_payload_secrets_are_encrypted(payload)?;
        let payload_json = serde_json::to_string(payload)?;
        let changed = transaction.execute(
            "INSERT INTO accounts(provider_type,account_id,auth_identity_generation,token_refresh_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(provider_type,account_id) DO UPDATE SET auth_identity_generation=excluded.auth_identity_generation,
             token_refresh_generation=excluded.token_refresh_generation,payload_json=excluded.payload_json,payload_sha256=excluded.payload_sha256
             WHERE excluded.auth_identity_generation > accounts.auth_identity_generation OR
               (excluded.auth_identity_generation = accounts.auth_identity_generation AND
                excluded.token_refresh_generation >= accounts.token_refresh_generation)",
            params![account.provider_type.as_str(), account.id, to_sql_u64(account.auth_identity_generation)?,
                to_sql_u64(account.token_refresh_generation)?, payload_json, sha256_hex(payload_json.as_bytes())],
        )?;
        ensure!(
            changed == 1,
            "stale Account graph generation SQLite commit rejected"
        );
    }
    for stored in &providers.providers {
        let payload = provider_payloads
            .get(&(stored.app.as_str().to_string(), stored.provider.id.clone()))
            .context("encrypted Provider graph record is missing")?;
        let payload_json = serde_json::to_string(payload)?;
        let changed = transaction.execute(
            "INSERT INTO providers(app,provider_id,provider_type,revision,credential_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(app,provider_id) DO UPDATE SET provider_type=excluded.provider_type,revision=excluded.revision,
             credential_generation=excluded.credential_generation,payload_json=excluded.payload_json,payload_sha256=excluded.payload_sha256
             WHERE excluded.revision > providers.revision OR
               (excluded.revision = providers.revision AND excluded.credential_generation >= providers.credential_generation)",
            params![stored.app.as_str(), stored.provider.id, stored.provider_type.as_str(),
                to_sql_u64(stored.resource.revision)?, to_sql_u64(stored.resource.credential_generation)?,
                payload_json, sha256_hex(payload_json.as_bytes())],
        )?;
        ensure!(
            changed == 1,
            "stale Provider graph revision SQLite commit rejected"
        );
    }
    delete_missing_composite_keys(
        &transaction,
        "providers",
        "app",
        "provider_id",
        providers
            .providers
            .iter()
            .map(|stored| (stored.app.as_str(), stored.provider.id.as_str())),
    )?;
    delete_missing_composite_keys(
        &transaction,
        "accounts",
        "provider_type",
        "account_id",
        accounts
            .accounts
            .iter()
            .map(|account| (account.provider_type.as_str(), account.id.as_str())),
    )?;
    for stored in &providers.providers {
        if let Some((provider_type, account_id, generation)) =
            managed_account_binding_with_generation(stored)
        {
            transaction.execute(
                "INSERT INTO provider_accounts(app,provider_id,provider_type,account_id,auth_identity_generation) VALUES(?1,?2,?3,?4,?5)",
                params![stored.app.as_str(), stored.provider.id, provider_type.as_str(), account_id, to_sql_u64(generation)?],
            )?;
        }
    }
    import_share_rows(&transaction, shares, &share_payloads)?;
    upsert_legacy_blob(&transaction, "providers.json", &provider_bytes)?;
    upsert_legacy_blob(&transaction, "accounts.json", &account_bytes)?;
    upsert_legacy_blob(&transaction, "shares.json", &share_bytes)?;
    bump_repository_generation(&transaction)?;
    transaction
        .commit()
        .context("commit reference graph SQLite transaction")?;
    checkpoint_database(&connection)?;
    observation.succeed();
    Ok(())
}

/// Return the committed accounting metadata with the scoped USD recovery result.
/// Publication uses the exact metadata captured in the same write transaction.
pub(crate) fn upsert_usage_log(
    config_dir: &Path,
    log: &UsageLog,
) -> anyhow::Result<(bool, crate::domain::usage::quota_ledger::QuotaUsageLedger)> {
    let mut observation = CommitObservation::start("usage_upsert");
    assert_committed(config_dir)?;
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction()
        .context("begin Usage SQLite UPSERT")?;
    upsert_usage_row(&transaction, log)?;
    quota::upsert_log(&transaction, log)?;
    value_quota::evidence::capture_log(&transaction, log, None)?;
    capability_context::observe(&transaction, log)?;
    let value_degraded = value_quota::settle_usage_log_isolated(&transaction, log)?;
    market_termination::finalize_log_in(&transaction, log)?;
    bump_repository_generation(&transaction)?;
    let quota = quota::load_runtime(config_dir, &transaction)?;
    transaction.commit().context("commit Usage SQLite UPSERT")?;
    observation.succeed();
    Ok((value_degraded, quota))
}

pub(crate) fn replace_usage_records(config_dir: &Path, usage: &UsageStore) -> anyhow::Result<()> {
    let mut observation = CommitObservation::start("usage_replace");
    assert_committed(config_dir)?;
    let connection = open_database(&database_path(config_dir), false)?;
    replace_usage_records_in_connection(&connection, usage)?;
    observation.succeed();
    Ok(())
}

pub(crate) fn checkpoint_authority(config_dir: &Path) -> anyhow::Result<()> {
    assert_committed(config_dir)?;
    let connection = open_database(&database_path(config_dir), false)?;
    checkpoint_database(&connection)
}

fn verify_committed_database(config_dir: &Path, marker: &MigrationMarker) -> anyhow::Result<()> {
    let database = database_path(config_dir);
    let connection = open_database(&database, true)?;
    crate::infra::startup::advance("database_integrity", 0);
    connection.progress_handler(
        50_000,
        Some(|| {
            crate::infra::startup::advance("database_integrity", 50_000);
            false
        }),
    );
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "committed SQLite integrity_check failed: {integrity}"
    );
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    ensure!(
        version == SCHEMA_VERSION,
        "committed SQLite schema version is unsupported"
    );
    let authority: String =
        connection.query_row("SELECT value FROM meta WHERE key='authority'", [], |row| {
            row.get(0)
        })?;
    ensure!(
        authority == "committed",
        "SQLite database authority is not committed"
    );
    let source_digest: String = connection.query_row(
        "SELECT value FROM meta WHERE key='source_digest'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        source_digest == marker.source_digest,
        "committed SQLite marker/source digest mismatch"
    );
    connection.progress_handler(0, None::<fn() -> bool>);
    crate::infra::startup::advance("payload_validation", 0);
    validate_payload_digests(&connection)?;
    let fk_error: Option<(String, i64)> = connection
        .query_row("PRAGMA foreign_key_check", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    ensure!(
        fk_error.is_none(),
        "committed SQLite foreign-key graph is invalid"
    );
    Ok(())
}

fn validate_payload_digests(connection: &Connection) -> anyhow::Result<()> {
    quota::validate(connection)?;
    for table in ["providers", "shares", "usage_records"] {
        let mut statement =
            connection.prepare(&format!("SELECT payload_json,payload_sha256 FROM {table}"))?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for (index, row) in rows.enumerate() {
            let (payload, expected_sha) = row?;
            if index.is_multiple_of(256) {
                crate::infra::startup::advance("payload_validation", 256);
            }
            ensure!(
                sha256_hex(payload.as_bytes()) == expected_sha,
                "SQLite {table} payload digest mismatch"
            );
            if table == "usage_records" {
                let log: UsageLog =
                    serde_json::from_str(&payload).context("decode Usage SQLite payload")?;
                quota::validate_usage_log(connection, &log)?;
            }
        }
    }
    let mut statement = connection.prepare("SELECT payload_json,payload_sha256 FROM accounts")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (payload, expected_sha) = row?;
        ensure!(
            sha256_hex(payload.as_bytes()) == expected_sha,
            "SQLite accounts payload digest mismatch"
        );
        let value: Value =
            serde_json::from_str(&payload).context("decode encrypted SQLite Account payload")?;
        ensure_account_payload_secrets_are_encrypted(&value)?;
    }
    Ok(())
}

fn assert_committed(config_dir: &Path) -> anyhow::Result<MigrationMarker> {
    let marker = read_marker(config_dir)?.context("SQLite migration marker is missing")?;
    ensure!(
        marker.authority == AuthorityState::Committed,
        "SQLite authority is not committed"
    );
    let connection = open_database(&database_path(config_dir), true)?;
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    ensure!(
        version == SCHEMA_VERSION,
        "SQLite writer schema version is unsupported"
    );
    let authority: String =
        connection.query_row("SELECT value FROM meta WHERE key='authority'", [], |row| {
            row.get(0)
        })?;
    ensure!(
        authority == "committed",
        "SQLite writer authority is not committed"
    );
    Ok(marker)
}

fn authority_label(authority: AuthorityState) -> &'static str {
    match authority {
        AuthorityState::ShadowVerified => "shadow_verified",
        AuthorityState::Prepared => "prepared",
        AuthorityState::Committed => "committed",
    }
}

fn database_meta_value(config_dir: &Path, key: &str) -> anyhow::Result<Option<String>> {
    let connection = open_database(&database_path(config_dir), true)?;
    connection
        .query_row("SELECT value FROM meta WHERE key=?1", params![key], |row| {
            row.get(0)
        })
        .optional()
        .context("read Server SQLite metadata")
}

fn set_database_authority(config_dir: &Path, authority: AuthorityState) -> anyhow::Result<()> {
    let mut connection = open_database(&database_path(config_dir), false)?;
    let transaction = connection
        .transaction()
        .context("begin SQLite authority transition")?;
    transaction.execute(
        "INSERT INTO meta(key,value) VALUES('authority',?1)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![authority_label(authority)],
    )?;
    bump_repository_generation(&transaction)?;
    transaction
        .commit()
        .context("commit SQLite authority transition")?;
    checkpoint_database(&connection)
}

fn create_readonly_legacy_backup(config_dir: &Path, backup_dir: &Path) -> anyhow::Result<()> {
    const COMPLETE_FILE: &str = ".server-store-backup-complete";
    if backup_dir.exists() {
        ensure!(
            backup_dir.is_dir(),
            "legacy migration backup path is not a directory"
        );
        if backup_dir.join(COMPLETE_FILE).is_file() {
            return Ok(());
        }
        fs::remove_dir_all(backup_dir).with_context(|| {
            format!(
                "remove incomplete legacy migration backup {}",
                backup_dir.display()
            )
        })?;
    }
    fs::create_dir_all(backup_dir)
        .with_context(|| format!("create legacy migration backup {}", backup_dir.display()))?;
    set_private_directory_permissions(backup_dir)?;
    for source in core_legacy_sources(config_dir) {
        if !source.exists() {
            continue;
        }
        let relative = source
            .strip_prefix(config_dir)
            .context("legacy source escaped config directory")?;
        copy_path_recursively(&source, &backup_dir.join(relative))?;
    }
    crate::infra::storage::write_bytes_atomic(
        &backup_dir.join(COMPLETE_FILE),
        b"tokenswitch-client-store-backup-v1\n",
    )?;
    make_readonly_recursively(backup_dir)?;
    crate::infra::storage::sync_directory(backup_dir)?;
    if let Some(parent) = backup_dir.parent() {
        crate::infra::storage::sync_directory(parent)?;
    }
    Ok(())
}

fn retire_legacy_sources(config_dir: &Path) -> anyhow::Result<()> {
    for source in core_legacy_sources(config_dir) {
        if source.is_dir() {
            fs::remove_dir_all(&source)
                .with_context(|| format!("retire legacy directory {}", source.display()))?;
        } else if source.exists() {
            fs::remove_file(&source)
                .with_context(|| format!("retire legacy file {}", source.display()))?;
        }
    }
    crate::infra::storage::sync_directory(config_dir)
}

fn core_legacy_sources(config_dir: &Path) -> [PathBuf; 4] {
    [
        providers_path(config_dir),
        crate::domain::accounts::store::accounts_path(config_dir),
        shares_path(config_dir),
        usage_directory(config_dir),
    ]
}

fn copy_path_recursively(source: &Path, destination: &Path) -> anyhow::Result<()> {
    if source.is_dir() {
        fs::create_dir_all(destination)
            .with_context(|| format!("create backup directory {}", destination.display()))?;
        set_private_directory_permissions(destination)?;
        let mut entries = fs::read_dir(source)
            .with_context(|| format!("read legacy source {}", source.display()))?
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            ensure!(
                !entry.path().is_symlink(),
                "legacy migration source may not be a symlink"
            );
            copy_path_recursively(&entry.path(), &destination.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, destination).with_context(|| {
            format!(
                "copy legacy migration source {} to {}",
                source.display(),
                destination.display()
            )
        })?;
        sync_file(destination)?;
    }
    Ok(())
}

fn make_readonly_recursively(path: &Path) -> anyhow::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            make_readonly_recursively(&entry?.path())?;
        }
    }
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions)
        .with_context(|| format!("make migration backup readonly {}", path.display()))
}

fn temporary_materialization_dir(config_dir: &Path) -> PathBuf {
    let suffix: [u8; 8] = rand::random();
    config_dir.join(format!(".server-store-materialize-{}", hex::encode(suffix)))
}

fn materialize_blob_if_present(
    connection: &Connection,
    relative: &str,
    destination_dir: &Path,
) -> anyhow::Result<()> {
    let payload = connection
        .query_row(
            "SELECT payload,sha256 FROM legacy_blobs WHERE relative_path=?1",
            params![relative],
            |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?;
    if let Some((payload, digest)) = payload {
        ensure!(
            sha256_hex(&payload) == digest,
            "SQLite legacy blob digest mismatch"
        );
        crate::infra::storage::write_bytes_atomic(&destination_dir.join(relative), &payload)?;
    }
    Ok(())
}

fn read_core_blob<T>(
    config_dir: &Path,
    relative: &str,
    load: impl FnOnce(&Path) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    assert_committed(config_dir)?;
    let connection = open_database(&database_path(config_dir), true)?;
    let temporary = temporary_materialization_dir(config_dir);
    fs::create_dir_all(&temporary)?;
    set_private_directory_permissions(&temporary)?;
    let result = (|| {
        materialize_blob_if_present(&connection, relative, &temporary)?;
        let key = crate::domain::accounts::store::accounts_key_path(config_dir);
        if key.is_file() {
            crate::infra::storage::write_bytes_atomic(
                &crate::domain::accounts::store::accounts_key_path(&temporary),
                &fs::read(key)?,
            )?;
        }
        load(&temporary)
    })();
    if let Err(error) = fs::remove_dir_all(&temporary) {
        tracing::warn!(%error,"remove scoped SQLite materialization failed");
    }
    result
}

pub(crate) fn read_accounts(config_dir: &Path) -> anyhow::Result<AccountStore> {
    read_core_blob(config_dir, "accounts.json", |temporary| {
        AccountStore::load_from_path(
            config_dir,
            &crate::domain::accounts::store::accounts_path(temporary),
        )
    })
}

pub(crate) fn read_providers(config_dir: &Path) -> anyhow::Result<ProviderStore> {
    read_core_blob(
        config_dir,
        "providers.json",
        ProviderStore::load_runtime_or_default,
    )
}

pub(crate) fn read_shares(config_dir: &Path) -> anyhow::Result<ShareStore> {
    read_core_blob(config_dir, "shares.json", ShareStore::load_or_default)
}

pub(crate) fn usage_record_count(config_dir: &Path) -> anyhow::Result<usize> {
    let connection = open_database(&database_path(config_dir), true)?;
    let count: i64 =
        connection.query_row("SELECT count(*) FROM usage_records", [], |row| row.get(0))?;
    Ok(usize::try_from(count)?)
}

pub(crate) fn read_runtime_usage(config_dir: &Path) -> anyhow::Result<UsageStore> {
    assert_committed(config_dir)?;
    let mut usage = UsageStore {
        quota_ledger: runtime_quota(config_dir)?,
        provider_health: crate::domain::health::ProviderHealthStore::load_rebuildable(config_dir),
        ..Default::default()
    };
    let connection = open_database(&database_path(config_dir), true)?;
    usage.set_export_watermark(history::next_export_sequence(&connection)?.saturating_sub(1));
    history::attach(config_dir, &mut usage)?;
    Ok(usage)
}

fn serialize_provider_store(
    config_dir: &Path,
    providers: &ProviderStore,
) -> anyhow::Result<Vec<u8>> {
    let temporary = temporary_materialization_dir(config_dir);
    fs::create_dir_all(&temporary)?;
    set_private_directory_permissions(&temporary)?;
    let result = (|| {
        providers.save(&temporary)?;
        fs::read(providers_path(&temporary)).context("read serialized Provider store")
    })();
    let _ = fs::remove_dir_all(&temporary);
    result
}

fn serialize_account_store(config_dir: &Path, accounts: &AccountStore) -> anyhow::Result<Vec<u8>> {
    let temporary = temporary_materialization_dir(config_dir);
    fs::create_dir_all(&temporary)?;
    set_private_directory_permissions(&temporary)?;
    let result = (|| {
        let path = crate::domain::accounts::store::accounts_path(&temporary);
        accounts.save_to_path(config_dir, &path)?;
        fs::read(path).context("read serialized Account store")
    })();
    let _ = fs::remove_dir_all(&temporary);
    result
}

fn delete_missing_composite_keys<'a>(
    transaction: &Transaction<'_>,
    table: &str,
    first_column: &str,
    second_column: &str,
    expected: impl Iterator<Item = (&'a str, &'a str)>,
) -> anyhow::Result<()> {
    let expected = expected
        .map(|(first, second)| (first.to_string(), second.to_string()))
        .collect::<std::collections::BTreeSet<_>>();
    let query = format!("SELECT {first_column},{second_column} FROM {table}");
    let mut statement = transaction.prepare(&query)?;
    let existing = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    let delete = format!("DELETE FROM {table} WHERE {first_column}=?1 AND {second_column}=?2");
    for (first, second) in existing {
        if !expected.contains(&(first.clone(), second.clone())) {
            transaction.execute(&delete, params![first, second])?;
        }
    }
    Ok(())
}

fn validate_share_revision_transition(
    transaction: &Transaction<'_>,
    incoming: &ShareStore,
) -> anyhow::Result<()> {
    let incoming_revisions = incoming
        .shares
        .iter()
        .map(|share| (share.id.as_str(), share.config_revision))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        incoming_revisions.len() == incoming.shares.len(),
        "duplicate Share identity in SQLite commit"
    );
    let deletion_tombstones = incoming
        .pending_router_deletes
        .iter()
        .map(|tombstone| tombstone.share_id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let mut statement = transaction.prepare("SELECT share_id,config_revision FROM shares")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (share_id, current_revision) = row?;
        let current_revision = u64::try_from(current_revision)
            .context("stored Share revision must be non-negative")?;
        match incoming_revisions.get(share_id.as_str()) {
            Some(incoming_revision) => ensure!(
                *incoming_revision >= current_revision,
                "stale Share config revision SQLite commit rejected"
            ),
            None => ensure!(
                deletion_tombstones.contains(share_id.as_str()),
                "stale Share snapshot attempted deletion without a tombstone"
            ),
        }
    }
    Ok(())
}

fn import_share_rows(
    transaction: &Transaction<'_>,
    shares: &ShareStore,
    payloads: &BTreeMap<String, Value>,
) -> anyhow::Result<()> {
    market_termination::archive_in(transaction, shares)?;
    for share in &shares.shares {
        let payload = payloads
            .get(&share.id)
            .context("Share persistence record is missing")?;
        let payload_json = serde_json::to_string(payload)?;
        transaction.execute(
            "INSERT INTO shares(share_id,app,provider_id,provider_type,config_revision,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![share.id, share.app.as_str(), share.provider_id, share.provider_type.as_str(),
                to_sql_u64(share.config_revision)?, payload_json, sha256_hex(payload_json.as_bytes())],
        )?;
        let mut bindings = BTreeMap::new();
        bindings.insert(
            share.app.as_str(),
            (share.provider_id.as_str(), share.provider_type.as_str()),
        );
        for binding in &share.bindings {
            bindings.insert(
                binding.app.as_str(),
                (binding.provider_id.as_str(), binding.provider_type.as_str()),
            );
        }
        for (app, (provider_id, provider_type)) in bindings {
            transaction.execute(
                "INSERT INTO share_bindings(share_id,app,provider_id,provider_type) VALUES(?1,?2,?3,?4)",
                params![share.id, app, provider_id, provider_type],
            )?;
        }
    }
    Ok(())
}

fn upsert_usage_row(transaction: &Transaction<'_>, log: &UsageLog) -> anyhow::Result<()> {
    let payload_json = serde_json::to_string(log)?;
    let changed = transaction.execute(
        "INSERT INTO usage_records(request_id,created_at_ms,share_id,provider_id,usage_revision,payload_json,payload_sha256)
         VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(request_id) DO UPDATE SET created_at_ms=excluded.created_at_ms,share_id=excluded.share_id,
         provider_id=excluded.provider_id,usage_revision=excluded.usage_revision,payload_json=excluded.payload_json,
         payload_sha256=excluded.payload_sha256
         WHERE excluded.usage_revision >= usage_records.usage_revision",
        params![log.request_id, to_sql_u128(log.created_at_ms)?, log.share_id, log.provider_id,
            to_sql_u64(log.usage_revision)?, payload_json, sha256_hex(payload_json.as_bytes())],
    )?;
    ensure!(changed == 1, "stale Usage revision SQLite commit rejected");
    Ok(())
}

fn replace_usage_records_in_connection(
    connection: &Connection,
    usage: &UsageStore,
) -> anyhow::Result<()> {
    ensure!(
        usage.history.is_none(),
        "a recent Usage cache cannot replace durable history"
    );
    let transaction = connection
        .unchecked_transaction()
        .context("begin Usage SQLite replace")?;
    transaction.execute("DELETE FROM usage_records", [])?;
    for log in &usage.logs {
        upsert_usage_row(&transaction, log)?;
        value_quota::evidence::capture_log(&transaction, log, None)?;
    }
    // Detail replacement must not delete pinned exact revisions.
    quota::merge(&transaction, &usage.quota_ledger)?;
    bump_repository_generation(&transaction)?;
    transaction
        .commit()
        .context("commit Usage SQLite replace")?;
    checkpoint_database(connection)
}

fn load_usage_logs(connection: &Connection) -> anyhow::Result<Vec<UsageLog>> {
    let mut statement = connection.prepare(
        "SELECT payload_json,payload_sha256 FROM usage_records ORDER BY created_at_ms,request_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut logs = Vec::new();
    for row in rows {
        let (payload, expected_sha) = row?;
        ensure!(
            sha256_hex(payload.as_bytes()) == expected_sha,
            "Usage SQLite payload digest mismatch"
        );
        logs.push(serde_json::from_str(&payload).context("decode Usage SQLite payload")?);
    }
    Ok(logs)
}

fn upsert_legacy_blob(
    transaction: &Transaction<'_>,
    relative: &str,
    bytes: &[u8],
) -> anyhow::Result<()> {
    transaction.execute(
        "INSERT INTO legacy_blobs(relative_path,payload,sha256,byte_length) VALUES(?1,?2,?3,?4)
         ON CONFLICT(relative_path) DO UPDATE SET payload=excluded.payload,sha256=excluded.sha256,byte_length=excluded.byte_length",
        params![relative, bytes, sha256_hex(bytes), i64::try_from(bytes.len())?],
    )?;
    Ok(())
}

fn bump_repository_generation(transaction: &Transaction<'_>) -> anyhow::Result<()> {
    transaction.execute(
        "INSERT INTO meta(key,value) VALUES('repository_generation','1')
         ON CONFLICT(key) DO UPDATE SET value=CAST(CAST(value AS INTEGER)+1 AS TEXT)",
        [],
    )?;
    Ok(())
}

fn checkpoint_database(connection: &Connection) -> anyhow::Result<()> {
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .context("checkpoint authoritative Server SQLite database")
}

pub(crate) fn write_marker(config_dir: &Path, marker: &MigrationMarker) -> anyhow::Result<()> {
    crate::infra::storage::write_json_pretty(&marker_path(config_dir), marker)
        .context("write Server SQLite migration marker")
}

/// Create a transactionally consistent standalone SQLite backup.
#[allow(dead_code)]
pub(crate) fn online_backup(config_dir: &Path, destination: &Path) -> anyhow::Result<()> {
    let source_path = database_path(config_dir);
    let source = open_database(&source_path, true)?;
    if destination.exists() {
        anyhow::bail!(
            "SQLite backup destination already exists: {}",
            destination.display()
        );
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create SQLite backup directory {}", parent.display()))?;
    }
    let mut target = open_database(destination, false)?;
    let backup = rusqlite::backup::Backup::new(&source, &mut target)
        .context("start SQLite online backup")?;
    backup
        .run_to_completion(128, Duration::from_millis(5), None)
        .context("complete SQLite online backup")?;
    drop(backup);
    drop(target);
    sync_file(destination)?;
    set_private_file_permissions(destination)?;
    Ok(())
}

/// Exact DB-to-legacy rollback export. Payloads are the original encrypted
/// source bytes, not reserialized in-memory Accounts or Providers.
#[allow(dead_code)]
pub(crate) fn export_legacy(config_dir: &Path, destination_dir: &Path) -> anyhow::Result<usize> {
    ensure!(
        !destination_dir.exists(),
        "legacy export destination already exists: {}",
        destination_dir.display()
    );
    fs::create_dir_all(destination_dir)
        .with_context(|| format!("create legacy export {}", destination_dir.display()))?;
    let connection = open_database(&database_path(config_dir), true)?;
    let committed = connection
        .query_row("SELECT value FROM meta WHERE key='authority'", [], |row| {
            row.get::<_, String>(0)
        })
        .optional()?
        .is_some_and(|authority| authority == "committed");
    let mut statement = connection
        .prepare("SELECT relative_path, payload, sha256 FROM legacy_blobs ORDER BY relative_path")
        .context("query SQLite legacy blobs")?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .context("read SQLite legacy blobs")?;
    let mut count = 0usize;
    for row in rows {
        let (relative, bytes, expected_sha) = row.context("decode SQLite legacy blob")?;
        if committed && (relative == "usage" || relative.starts_with("usage/")) {
            continue;
        }
        let relative = safe_relative_path(&relative)?;
        ensure!(
            sha256_hex(&bytes) == expected_sha,
            "SQLite legacy blob digest mismatch"
        );
        let path = destination_dir.join(relative);
        crate::infra::storage::write_bytes_atomic(&path, &bytes)?;
        count = count.saturating_add(1);
    }
    drop(statement);
    if committed {
        let (mut usage, _) = UsageStore::from_authoritative_logs(load_usage_logs(&connection)?);
        usage.quota_ledger = quota::load(&connection)?;
        for log in &usage.logs {
            usage.quota_ledger.record(log).map_err(anyhow::Error::msg)?;
        }
        usage
            .save(destination_dir)
            .context("export authoritative SQLite Usage to legacy format")?;
        count = count.saturating_add(
            collect_sources(destination_dir)?
                .into_iter()
                .filter(|source| source.relative_path.starts_with("usage/"))
                .count(),
        );
    }
    // The root key deliberately remains outside SQLite so disclosure of the
    // database alone does not collapse the field-encryption boundary. An
    // offline rollback therefore also requires the still-present data-dir key.
    let key_source = crate::domain::accounts::store::accounts_key_path(config_dir);
    if key_source.is_file() {
        let key = fs::read(&key_source)
            .with_context(|| format!("read rollback key {}", key_source.display()))?;
        crate::infra::storage::write_bytes_atomic(
            &crate::domain::accounts::store::accounts_key_path(destination_dir),
            &key,
        )?;
        count = count.saturating_add(1);
    }
    Ok(count)
}

fn open_database(path: &Path, read_only: bool) -> anyhow::Result<Connection> {
    let flags = if read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
    };
    let connection = Connection::open_with_flags(path, flags)
        .with_context(|| format!("open Server SQLite database {}", path.display()))?;
    connection.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
    connection.execute_batch(
        "PRAGMA foreign_keys=ON;
         PRAGMA trusted_schema=OFF;
         PRAGMA recursive_triggers=OFF;
         PRAGMA cache_size=-4096;
         PRAGMA temp_store=FILE;",
    )?;
    if !read_only {
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             PRAGMA wal_autocheckpoint=1000;",
        )?;
    }
    Ok(connection)
}

fn import_sources(transaction: &Transaction<'_>, sources: &[SourceFile]) -> anyhow::Result<()> {
    let mut statement = transaction.prepare(
        "INSERT INTO legacy_blobs(relative_path,payload,sha256,byte_length) VALUES(?1,?2,?3,?4)",
    )?;
    for source in sources {
        statement.execute(params![
            source.relative_path,
            source.bytes,
            source.sha256,
            i64::try_from(source.bytes.len()).unwrap_or(i64::MAX),
        ])?;
    }
    Ok(())
}

fn import_domain_rows(
    transaction: &Transaction<'_>,
    config_dir: &Path,
    input: &ShadowImportInput<'_>,
) -> anyhow::Result<usize> {
    let provider_root = read_json_if_exists(&providers_path(config_dir))?;
    let account_root =
        read_json_if_exists(&crate::domain::accounts::store::accounts_path(config_dir))?;
    let share_root = read_json_if_exists(&shares_path(config_dir))?;

    let provider_payloads = encrypted_provider_payloads(provider_root.as_ref(), input.providers)?;
    ensure!(
        provider_payloads.len() == input.providers.providers.len(),
        "Provider source/runtime count mismatch"
    );
    for stored in &input.providers.providers {
        let key = (stored.app.as_str().to_string(), stored.provider.id.clone());
        let payload = provider_payloads
            .get(&key)
            .context("Provider source record is missing")?;
        let payload_json = serde_json::to_string(payload)?;
        transaction.execute(
            "INSERT INTO providers(app,provider_id,provider_type,revision,credential_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                stored.app.as_str(),
                stored.provider.id,
                stored.provider_type.as_str(),
                to_sql_u64(stored.resource.revision)?,
                to_sql_u64(stored.resource.credential_generation)?,
                payload_json,
                sha256_hex(payload_json.as_bytes()),
            ],
        )?;
    }

    let account_payloads = encrypted_account_payloads(account_root.as_ref(), input.accounts)?;
    ensure!(
        account_payloads.len() == input.accounts.accounts.len(),
        "Account source/runtime count mismatch"
    );
    for account in &input.accounts.accounts {
        let key = (
            account.provider_type.as_str().to_string(),
            account.id.clone(),
        );
        let payload = account_payloads
            .get(&key)
            .context("Account source record is missing")?;
        ensure_account_payload_secrets_are_encrypted(payload)?;
        let payload_json = serde_json::to_string(payload)?;
        transaction.execute(
            "INSERT INTO accounts(provider_type,account_id,auth_identity_generation,token_refresh_generation,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                account.provider_type.as_str(),
                account.id,
                to_sql_u64(account.auth_identity_generation)?,
                to_sql_u64(account.token_refresh_generation)?,
                payload_json,
                sha256_hex(payload_json.as_bytes()),
            ],
        )?;
    }

    for stored in &input.providers.providers {
        if let Some((provider_type, account_id, auth_generation)) =
            managed_account_binding_with_generation(stored)
        {
            transaction.execute(
                "INSERT INTO provider_accounts(app,provider_id,provider_type,account_id,auth_identity_generation)
                 VALUES(?1,?2,?3,?4,?5)",
                params![
                    stored.app.as_str(),
                    stored.provider.id,
                    provider_type.as_str(),
                    account_id,
                    to_sql_u64(auth_generation)?,
                ],
            )?;
        }
    }

    let share_payloads = share_payloads(share_root.as_ref(), input.shares)?;
    ensure!(
        share_payloads.len() == input.shares.shares.len(),
        "Share source/runtime count mismatch"
    );
    for share in &input.shares.shares {
        let payload = share_payloads
            .get(&share.id)
            .context("Share source record is missing")?;
        let payload_json = serde_json::to_string(payload)?;
        transaction.execute(
            "INSERT INTO shares(share_id,app,provider_id,provider_type,config_revision,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                share.id,
                share.app.as_str(),
                share.provider_id,
                share.provider_type.as_str(),
                to_sql_u64(share.config_revision)?,
                payload_json,
                sha256_hex(payload_json.as_bytes()),
            ],
        )?;
        let mut bindings = BTreeMap::new();
        bindings.insert(
            share.app.as_str().to_string(),
            (share.provider_id.as_str(), share.provider_type.as_str()),
        );
        for binding in &share.bindings {
            bindings.insert(
                binding.app.as_str().to_string(),
                (binding.provider_id.as_str(), binding.provider_type.as_str()),
            );
        }
        for (app, (provider_id, provider_type)) in bindings {
            transaction.execute(
                "INSERT INTO share_bindings(share_id,app,provider_id,provider_type) VALUES(?1,?2,?3,?4)",
                params![share.id, app, provider_id, provider_type],
            )?;
        }
    }

    for log in &input.usage.logs {
        let payload_json = serde_json::to_string(log)?;
        transaction.execute(
            "INSERT INTO usage_records(request_id,created_at_ms,share_id,provider_id,usage_revision,payload_json,payload_sha256)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                log.request_id,
                to_sql_u128(log.created_at_ms)?,
                log.share_id,
                log.provider_id,
                to_sql_u64(log.usage_revision)?,
                payload_json,
                sha256_hex(payload_json.as_bytes()),
            ],
        )?;
    }
    quota::merge(transaction, &input.usage.quota_ledger)?;

    // Loading these stores already authenticated every credential envelope.
    // Matching every encrypted source key and generation to that runtime view
    // makes that decryption validation part of the shadow-import receipt.
    Ok(input.accounts.accounts.len())
}

fn verify_connection(
    connection: &Connection,
    input: &ShadowImportInput<'_>,
    source_digest: &str,
) -> anyhow::Result<()> {
    let persisted_quota = quota::load(connection)?;
    ensure!(
        serde_json::to_value(&persisted_quota)? == serde_json::to_value(&input.usage.quota_ledger)?,
        "SQLite exact quota ledger differs from authoritative usage"
    );
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    ensure!(
        integrity == "ok",
        "SQLite integrity_check failed: {integrity}"
    );
    let foreign_keys: i64 = connection.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    ensure!(foreign_keys == 1, "SQLite foreign keys are disabled");
    let stored_digest: String = connection.query_row(
        "SELECT value FROM meta WHERE key='source_digest'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        stored_digest == source_digest,
        "SQLite source digest mismatch"
    );
    for (table, expected) in [
        ("providers", input.providers.providers.len()),
        ("accounts", input.accounts.accounts.len()),
        ("shares", input.shares.shares.len()),
        ("usage_records", input.usage.logs.len()),
    ] {
        let count: i64 =
            connection.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })?;
        ensure!(
            count == i64::try_from(expected)?,
            "SQLite {table} count mismatch"
        );
    }
    let fk_error: Option<(String, i64)> = connection
        .query_row("PRAGMA foreign_key_check", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    ensure!(fk_error.is_none(), "SQLite foreign-key graph is invalid");
    ensure!(
        provider_key_hash(connection)? == expected_provider_key_hash(input.providers),
        "SQLite Provider key/revision hash mismatch"
    );
    ensure!(
        account_key_hash(connection)? == expected_account_key_hash(input.accounts),
        "SQLite Account key/generation hash mismatch"
    );
    Ok(())
}

fn collect_sources(config_dir: &Path) -> anyhow::Result<Vec<SourceFile>> {
    let mut paths = Vec::new();
    for path in [
        providers_path(config_dir),
        crate::domain::accounts::store::accounts_path(config_dir),
        shares_path(config_dir),
    ] {
        if path.is_file() {
            paths.push(path);
        }
    }
    collect_files_recursively(config_dir, &usage_directory(config_dir), &mut paths)?;
    paths.sort();
    let mut sources = Vec::new();
    for path in paths {
        let relative = path
            .strip_prefix(config_dir)
            .context("source path escaped config directory")?;
        let relative_path = relative_path_string(relative)?;
        let bytes =
            fs::read(&path).with_context(|| format!("read migration source {}", path.display()))?;
        sources.push(SourceFile {
            relative_path,
            sha256: sha256_hex(&bytes),
            bytes,
        });
    }
    Ok(sources)
}

fn collect_files_recursively(
    root: &Path,
    path: &Path,
    output: &mut Vec<PathBuf>,
) -> anyhow::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    ensure!(
        path.starts_with(root),
        "migration source escaped config directory"
    );
    if path.is_file() {
        output.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries = fs::read_dir(path)
        .with_context(|| format!("read migration source directory {}", path.display()))?
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let candidate = entry.path();
        ensure!(
            !candidate.is_symlink(),
            "migration sources may not contain symlinks"
        );
        collect_files_recursively(root, &candidate, output)?;
    }
    Ok(())
}

fn aggregate_source_digest(sources: &[SourceFile]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"tokenswitch-client:sqlite-shadow-sources:v1\0");
    for source in sources {
        digest.update((source.relative_path.len() as u64).to_be_bytes());
        digest.update(source.relative_path.as_bytes());
        digest.update((source.bytes.len() as u64).to_be_bytes());
        digest.update(source.sha256.as_bytes());
    }
    hex::encode(digest.finalize())
}

fn expected_provider_key_hash(providers: &ProviderStore) -> String {
    let mut rows = providers
        .providers
        .iter()
        .map(|stored| {
            format!(
                "{}\0{}\0{}\0{}\0{}",
                stored.app.as_str(),
                stored.provider.id,
                stored.provider_type.as_str(),
                stored.resource.revision,
                stored.resource.credential_generation
            )
        })
        .collect::<Vec<_>>();
    rows.sort();
    sha256_hex(rows.join("\n").as_bytes())
}

fn provider_key_hash(connection: &Connection) -> anyhow::Result<String> {
    query_key_hash(connection, "SELECT app,provider_id,provider_type,revision,credential_generation FROM providers ORDER BY app,provider_id")
}

fn expected_account_key_hash(accounts: &AccountStore) -> String {
    let mut rows = accounts
        .accounts
        .iter()
        .map(|account| {
            format!(
                "{}\0{}\0{}\0{}",
                account.provider_type.as_str(),
                account.id,
                account.auth_identity_generation,
                account.token_refresh_generation
            )
        })
        .collect::<Vec<_>>();
    rows.sort();
    sha256_hex(rows.join("\n").as_bytes())
}

fn account_key_hash(connection: &Connection) -> anyhow::Result<String> {
    let mut statement = connection.prepare("SELECT provider_type,account_id,auth_identity_generation,token_refresh_generation FROM accounts ORDER BY provider_type,account_id")?;
    let rows = statement.query_map([], |row| {
        Ok(format!(
            "{}\0{}\0{}\0{}",
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?
        ))
    })?;
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(sha256_hex(rows.join("\n").as_bytes()))
}

fn query_key_hash(connection: &Connection, sql: &str) -> anyhow::Result<String> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        Ok(format!(
            "{}\0{}\0{}\0{}\0{}",
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?
        ))
    })?;
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(sha256_hex(rows.join("\n").as_bytes()))
}

fn set_meta(transaction: &Transaction<'_>, key: &str, value: &str) -> anyhow::Result<()> {
    transaction.execute(
        "INSERT INTO meta(key,value) VALUES(?1,?2)",
        params![key, value],
    )?;
    Ok(())
}

fn read_json_if_exists(path: &Path) -> anyhow::Result<Option<Value>> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("parse {}", path.display()))
        .map(Some)
}

fn safe_relative_path(value: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(value);
    ensure!(!path.is_absolute(), "legacy blob path must be relative");
    ensure!(
        path.components()
            .all(|component| matches!(component, std::path::Component::Normal(_))),
        "legacy blob path contains an unsafe component"
    );
    Ok(path.to_path_buf())
}

fn relative_path_string(path: &Path) -> anyhow::Result<String> {
    let value = path
        .to_str()
        .context("migration source path must be UTF-8")?;
    safe_relative_path(value)?;
    Ok(value.replace('\\', "/"))
}

fn temporary_database_path(config_dir: &Path) -> PathBuf {
    let suffix: [u8; 8] = rand::random();
    config_dir.join(format!(".{DATABASE_FILE_NAME}.{}.tmp", hex::encode(suffix)))
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn to_sql_u64(value: u64) -> anyhow::Result<i64> {
    i64::try_from(value).context("value exceeds SQLite signed integer range")
}

fn to_sql_u128(value: u128) -> anyhow::Result<i64> {
    i64::try_from(value).context("timestamp exceeds SQLite signed integer range")
}

fn sync_file(path: &Path) -> anyhow::Result<()> {
    fs::OpenOptions::new()
        .read(true)
        .open(path)
        .with_context(|| format!("open {} for sync", path.display()))?
        .sync_all()
        .with_context(|| format!("sync {}", path.display()))
}

fn set_private_file_permissions(path: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .with_context(|| format!("chmod 0600 {}", path.display()))?;
    }
    Ok(())
}

fn set_private_directory_permissions(path: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .with_context(|| format!("chmod 0700 {}", path.display()))?;
    }
    Ok(())
}

fn now_ms() -> i64 {
    crate::infra::time::now_ms().min(i64::MAX as u128) as i64
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::domain::accounts::store::UpsertAccountInput;
    use crate::domain::providers::model::ProviderType;
    use crate::domain::usage::store::{TokenUsage, UsageModelMetadata};

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "tokenswitch-client-sqlite-{label}-{}",
            rand::random::<u64>()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn account_store_with_token(token: &str) -> AccountStore {
        let mut accounts = AccountStore::default();
        accounts.upsert(UpsertAccountInput {
            id: Some("account-1".to_string()),
            provider_type: ProviderType::ClaudeOAuth,
            email: Some("owner@example.com".to_string()),
            access_token: Some(token.to_string()),
            refresh_token: Some("refresh-must-not-enter-db".to_string()),
            id_token: None,
            token_type: Some("Bearer".to_string()),
            api_key: None,
            extra_headers: None,
            scopes: Vec::new(),
            profile: None,
            raw: None,
            subscription_level: None,
            entitlement_status: None,
            quota_percent: None,
            quota: None,
            quota_refreshed_at: None,
            quota_next_refresh_at: None,
            expires_at: None,
            rate_limited_until: None,
            last_refresh_error: None,
        });
        accounts
    }

    fn usage_log(sequence: usize) -> UsageLog {
        let mut log = UsageLog::new(
            crate::domain::providers::model::AppKind::Codex,
            "provider-1".to_string(),
            "Provider 1".to_string(),
            ProviderType::Codex,
            200,
            1,
            UsageModelMetadata::default(),
            TokenUsage {
                input_tokens: Some(1),
                output_tokens: Some(1),
                total_tokens: Some(2),
                ..Default::default()
            },
        );
        log.request_id = format!("request-{sequence:04}");
        log.created_at_ms = u128::try_from(sequence).unwrap().saturating_add(1);
        log
    }

    #[test]
    fn activation_trigger_prefers_required_over_requests_and_fresh_installs() {
        use ActivationTrigger::*;
        assert_eq!(
            ActivationTrigger::decide(true, false, true, true),
            Some(Required)
        );
        assert_eq!(
            ActivationTrigger::decide(false, true, true, true),
            Some(Required)
        );
        assert_eq!(
            ActivationTrigger::decide(false, false, true, true),
            Some(Requested)
        );
        assert_eq!(
            ActivationTrigger::decide(false, false, false, true),
            Some(FreshInstall)
        );
        assert_eq!(ActivationTrigger::decide(false, false, false, false), None);
    }

    #[test]
    fn only_best_effort_triggers_tolerate_a_failure_before_prepare() {
        use ActivationTrigger::*;
        for trigger in [Requested, FreshInstall] {
            assert!(trigger.tolerates_failure(None));
            assert!(trigger.tolerates_failure(Some(AuthorityState::ShadowVerified)));
            assert!(!trigger.tolerates_failure(Some(AuthorityState::Prepared)));
            assert!(!trigger.tolerates_failure(Some(AuthorityState::Committed)));
        }
        assert!(!Required.tolerates_failure(Some(AuthorityState::ShadowVerified)));
        assert!(!Required.tolerates_failure(None));
    }

    #[test]
    fn activation_request_round_trips_and_clears_idempotently() {
        let dir = temp_dir("activation-request");
        assert_eq!(read_activation_request(&dir).unwrap(), None);
        let request = ActivationRequest {
            status: ActivationRequestStatus::Failed,
            requested_at_ms: 1,
            requested_by: "owner@example.com".into(),
            failed_at_ms: Some(2),
            error: Some("shadow invalid".into()),
        };
        write_activation_request(&dir, &request).unwrap();
        assert_eq!(read_activation_request(&dir).unwrap(), Some(request));
        let raw: Value =
            serde_json::from_slice(&fs::read(activation_request_path(&dir)).unwrap()).unwrap();
        assert_eq!(raw["status"], "failed");
        assert_eq!(raw["requestedBy"], "owner@example.com");
        clear_activation_request(&dir).unwrap();
        clear_activation_request(&dir).unwrap();
        assert_eq!(read_activation_request(&dir).unwrap(), None);
        // The request is not a migration source, so it never changes the digest.
        assert!(!collect_sources(&dir)
            .unwrap()
            .iter()
            .any(|source| source.relative_path == ACTIVATION_REQUEST_FILE_NAME));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shadow_freshness_follows_later_legacy_writes() {
        let dir = temp_dir("shadow-current");
        let providers = ProviderStore::default();
        let accounts = account_store_with_token("token-a");
        accounts.save(&dir).unwrap();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        assert!(shadow_is_current(&dir).unwrap());
        account_store_with_token("token-b").save(&dir).unwrap();
        assert!(!shadow_is_current(&dir).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shadow_import_preserves_encrypted_account_bytes_and_exports_exactly() {
        let dir = temp_dir("roundtrip");
        let accounts = account_store_with_token("plaintext-must-not-enter-db");
        accounts.save(&dir).unwrap();
        let encrypted_source =
            fs::read(crate::domain::accounts::store::accounts_path(&dir)).unwrap();
        assert!(!String::from_utf8_lossy(&encrypted_source).contains("plaintext-must-not-enter-db"));
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        let report = refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        assert_eq!(report.account_count, 1);
        assert_eq!(report.credentials_verified, 1);
        let database_bytes = fs::read(database_path(&dir)).unwrap();
        assert!(!String::from_utf8_lossy(&database_bytes).contains("plaintext-must-not-enter-db"));

        let export = dir.with_extension("export");
        let count = export_legacy(&dir, &export).unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            fs::read(crate::domain::accounts::store::accounts_path(&export)).unwrap(),
            encrypted_source
        );
        let reloaded = AccountStore::load_or_default(&export).unwrap();
        assert_eq!(
            reloaded.accounts[0].access_token.as_deref(),
            Some("plaintext-must-not-enter-db")
        );

        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&export).unwrap();
    }

    #[test]
    fn failed_replacement_keeps_the_previous_verified_database_and_marker() {
        let dir = temp_dir("fault");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        let input = || ShadowImportInput {
            providers: &providers,
            accounts: &accounts,
            shares: &shares,
            usage: &usage,
        };
        refresh_shadow(&dir, input()).unwrap();
        let database_before = fs::read(database_path(&dir)).unwrap();
        let marker_before = fs::read(marker_path(&dir)).unwrap();
        let error = refresh_shadow_with_hook(&dir, input(), |stage| {
            if stage == ShadowImportStage::BeforeReplace {
                anyhow::bail!("injected before replace");
            }
            Ok(())
        })
        .unwrap_err();
        assert!(error.to_string().contains("injected before replace"));
        assert_eq!(fs::read(database_path(&dir)).unwrap(), database_before);
        assert_eq!(fs::read(marker_path(&dir)).unwrap(), marker_before);
        assert!(verify_shadow(&dir, input()).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn online_backup_is_integrity_checked_and_exportable() {
        let dir = temp_dir("backup");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        let destination = dir.join("backup.sqlite3");
        online_backup(&dir, &destination).unwrap();
        let connection = open_database(&destination, true).unwrap();
        let integrity: String = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn source_digest_drift_invalidates_the_shadow_until_it_is_rebuilt() {
        let dir = temp_dir("source-drift");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        let input = || ShadowImportInput {
            providers: &providers,
            accounts: &accounts,
            shares: &shares,
            usage: &usage,
        };
        refresh_shadow(&dir, input()).unwrap();
        fs::write(shares_path(&dir), b"{\"shares\":[]}\n").unwrap();
        let error = verify_shadow(&dir, input()).unwrap_err();
        assert!(error
            .to_string()
            .contains("legacy stores changed after the SQLite shadow was built"));
        let rebuilt = ensure_shadow(&dir, input()).unwrap();
        assert_eq!(
            read_marker(&dir).unwrap().unwrap().source_digest,
            rebuilt.source_digest
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn schema_foreign_keys_reject_orphaned_share_graphs() {
        let dir = temp_dir("foreign-key");
        let path = dir.join("fixture.sqlite3");
        let connection = open_database(&path, false).unwrap();
        initialize_schema(&connection).unwrap();
        let error = connection
            .execute(
                "INSERT INTO shares(share_id,app,provider_id,provider_type,config_revision,payload_json,payload_sha256)
                 VALUES('share-1','claude','missing','claude_oauth',1,'{}','digest')",
                [],
            )
            .unwrap_err();
        assert!(error.to_string().contains("FOREIGN KEY constraint failed"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn staged_backup_requires_matching_database_marker_and_legacy_bytes() {
        let dir = temp_dir("backup-validate");
        fs::write(shares_path(&dir), b"{\"shares\":[]}\n").unwrap();
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        assert!(validate_backup_pair(&dir).is_ok());
        fs::write(shares_path(&dir), b"{\"shares\":[{\"id\":\"tampered\"}]}\n").unwrap();
        let error = validate_backup_pair(&dir).unwrap_err();
        assert!(error
            .to_string()
            .contains("staged SQLite source does not match legacy blob"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn committed_authority_retires_legacy_and_roundtrips_account_writes() {
        let dir = temp_dir("authority-roundtrip");
        let accounts = account_store_with_token("first-secret");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        let marker = activate_authority(&dir).unwrap();
        assert_eq!(marker.authority, AuthorityState::Committed);
        assert!(!crate::domain::accounts::store::accounts_path(&dir).exists());
        assert!(dir
            .join(marker.legacy_backup_dir.as_deref().unwrap())
            .join("accounts.json")
            .is_file());

        let mut loaded = load_authoritative(&dir).unwrap();
        assert_eq!(
            loaded.accounts.accounts[0].access_token.as_deref(),
            Some("first-secret")
        );
        loaded.accounts.accounts[0].access_token = Some("rotated-secret".to_string());
        loaded.accounts.accounts[0].token_refresh_generation += 1;
        persist_accounts(&dir, &loaded.accounts).unwrap();
        let reloaded = load_authoritative(&dir).unwrap();
        assert_eq!(
            reloaded.accounts.accounts[0].access_token.as_deref(),
            Some("rotated-secret")
        );
        let database_bytes = fs::read(database_path(&dir)).unwrap();
        assert!(!String::from_utf8_lossy(&database_bytes).contains("rotated-secret"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_authority_transition_crash_point_rolls_forward() {
        for stage in [
            AuthorityTransitionStage::LegacyBackupCreated,
            AuthorityTransitionStage::DatabasePrepared,
            AuthorityTransitionStage::MarkerPrepared,
            AuthorityTransitionStage::DatabaseCommitted,
            AuthorityTransitionStage::MarkerCommitted,
            AuthorityTransitionStage::LegacyRetired,
        ] {
            let dir = temp_dir(&format!("transition-{stage:?}"));
            let accounts = account_store_with_token("crash-safe-secret");
            accounts.save(&dir).unwrap();
            let providers = ProviderStore::default();
            let shares = ShareStore::default();
            let usage = UsageStore::default();
            refresh_shadow(
                &dir,
                ShadowImportInput {
                    providers: &providers,
                    accounts: &accounts,
                    shares: &shares,
                    usage: &usage,
                },
            )
            .unwrap();
            let error = activate_authority_with_hook(&dir, |observed| {
                if observed == stage {
                    anyhow::bail!("injected transition crash")
                }
                Ok(())
            })
            .unwrap_err();
            assert!(error.to_string().contains("injected transition crash"));
            let marker = activate_authority(&dir).unwrap();
            assert_eq!(marker.authority, AuthorityState::Committed);
            assert_eq!(
                load_authoritative(&dir).unwrap().accounts.accounts[0]
                    .access_token
                    .as_deref(),
                Some("crash-safe-secret")
            );
            assert!(!crate::domain::accounts::store::accounts_path(&dir).exists());
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn committed_authority_ignores_and_retires_reintroduced_legacy_files() {
        let dir = temp_dir("no-reverse-import");
        let accounts = account_store_with_token("database-secret");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        fs::write(
            crate::domain::accounts::store::accounts_path(&dir),
            b"{malformed legacy must not win",
        )
        .unwrap();
        assert_eq!(
            load_authoritative(&dir).unwrap().accounts.accounts[0]
                .access_token
                .as_deref(),
            Some("database-secret")
        );
        activate_authority(&dir).unwrap();
        assert!(!crate::domain::accounts::store::accounts_path(&dir).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stale_account_generation_cannot_overwrite_a_newer_sqlite_commit() {
        let dir = temp_dir("account-generation-cas");
        let accounts = account_store_with_token("generation-zero");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let mut stale = load_authoritative(&dir).unwrap().accounts;
        stale.accounts[0].token_refresh_generation = 1;
        stale.accounts[0].access_token = Some("stale-token".to_string());
        let mut current = stale.clone();
        current.accounts[0].token_refresh_generation = 2;
        current.accounts[0].access_token = Some("current-token".to_string());
        persist_accounts(&dir, &current).unwrap();
        let error = persist_accounts(&dir, &stale).unwrap_err();
        assert!(error
            .to_string()
            .contains("stale Account identity/token generation"));
        let reloaded = load_authoritative(&dir).unwrap();
        assert_eq!(
            reloaded.accounts.accounts[0].access_token.as_deref(),
            Some("current-token")
        );
        assert_eq!(reloaded.accounts.accounts[0].token_refresh_generation, 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stale_share_snapshot_cannot_overwrite_or_delete_newer_rows() {
        let dir = temp_dir("share-revision-cas");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let connection = open_database(&database_path(&dir), false).unwrap();
        let provider_payload = "{}";
        connection
            .execute(
                "INSERT INTO providers(app,provider_id,provider_type,revision,credential_generation,payload_json,payload_sha256)
                 VALUES('claude','provider-1','claude_oauth',2,1,?1,?2)",
                params![provider_payload, sha256_hex(provider_payload.as_bytes())],
            )
            .unwrap();
        let share_payload = "{}";
        connection
            .execute(
                "INSERT INTO shares(share_id,app,provider_id,provider_type,config_revision,payload_json,payload_sha256)
                 VALUES('share-1','claude','provider-1','claude_oauth',2,?1,?2)",
                params![share_payload, sha256_hex(share_payload.as_bytes())],
            )
            .unwrap();
        drop(connection);

        let error = persist_shares(&dir, &ShareStore::default()).unwrap_err();
        assert!(error
            .to_string()
            .contains("attempted deletion without a tombstone"));
        let connection = open_database(&database_path(&dir), true).unwrap();
        let count: i64 = connection
            .query_row("SELECT count(*) FROM shares", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            count, 1,
            "rejected stale commit must have no partial effect"
        );
        drop(connection);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sqlite_full_fault_rolls_back_account_transaction_without_losing_authority() {
        let dir = temp_dir("sqlite-full");
        let accounts = account_store_with_token("before-full");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let mut enlarged = load_authoritative(&dir).unwrap().accounts;
        let original_generation = enlarged.accounts[0].token_refresh_generation;
        enlarged.accounts[0].token_refresh_generation = original_generation.saturating_add(1);
        enlarged.accounts[0].access_token = Some("must-not-commit".to_string());
        enlarged.accounts[0].raw = Some(json!({"padding": "x".repeat(4096)}));
        let error = persist_accounts_with_hook(&dir, &enlarged, || {
            Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL),
                Some("database or disk is full".to_string()),
            )
            .into())
        })
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("database or disk is full"),
            "unexpected failure: {error:#}"
        );
        let reloaded = load_authoritative(&dir).unwrap();
        assert_eq!(
            reloaded.accounts.accounts[0].access_token.as_deref(),
            Some("before-full")
        );
        assert_eq!(
            reloaded.accounts.accounts[0].token_refresh_generation,
            original_generation
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn online_backup_is_consistent_during_usage_upserts() {
        let dir = temp_dir("concurrent-usage-backup");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let completed = Arc::new(AtomicUsize::new(0));
        let writer_completed = Arc::clone(&completed);
        let writer_dir = dir.clone();
        let writer = std::thread::spawn(move || {
            for sequence in 0..256 {
                upsert_usage_log(&writer_dir, &usage_log(sequence)).unwrap();
                writer_completed.store(sequence + 1, Ordering::Release);
            }
        });
        while completed.load(Ordering::Acquire) == 0 {
            std::thread::yield_now();
        }
        let backup = dir.join("concurrent-backup.sqlite3");
        online_backup(&dir, &backup).unwrap();
        writer.join().unwrap();

        let connection = open_database(&backup, true).unwrap();
        let integrity: String = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
        validate_payload_digests(&connection).unwrap();
        let count: i64 = connection
            .query_row("SELECT count(*) FROM usage_records", [], |row| row.get(0))
            .unwrap();
        assert!((1..=256).contains(&count));
        drop(connection);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn staged_restore_rejects_tampered_semantic_rollback_payload() {
        let dir = temp_dir("semantic-rollback-payload");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        shares.save(&dir).unwrap();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let invalid = br#"{"shares":[{"id":"orphaned"}]}"#;
        let connection = open_database(&database_path(&dir), false).unwrap();
        connection
            .execute(
                "UPDATE legacy_blobs SET payload=?1,sha256=?2,byte_length=?3 WHERE relative_path='shares.json'",
                params![invalid, sha256_hex(invalid), i64::try_from(invalid.len()).unwrap()],
            )
            .unwrap();
        drop(connection);
        let error = validate_backup_pair(&dir).unwrap_err();
        assert!(
            format!("{error:#}").contains("load Shares while validating SQLite graph"),
            "unexpected validation error: {error:#}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn committed_online_backup_validates_without_legacy_source_files() {
        let dir = temp_dir("committed-backup");
        let accounts = account_store_with_token("backup-secret");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        let stage = dir.join("backup-stage");
        fs::create_dir_all(&stage).unwrap();
        online_backup(&dir, &database_path(&stage)).unwrap();
        fs::copy(marker_path(&dir), marker_path(&stage)).unwrap();
        fs::copy(
            crate::domain::accounts::store::accounts_key_path(&dir),
            crate::domain::accounts::store::accounts_key_path(&stage),
        )
        .unwrap();
        assert!(validate_backup_pair(&stage).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_committed_database_fails_closed() {
        let dir = temp_dir("committed-corruption");
        let accounts = account_store_with_token("corruption-secret");
        accounts.save(&dir).unwrap();
        let providers = ProviderStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        fs::write(database_path(&dir), b"not a sqlite database").unwrap();
        assert!(load_authoritative(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_nonempty_wal_fails_closed_before_authoritative_load() {
        let dir = temp_dir("wal-corruption");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        fs::write(
            database_path(&dir).with_extension("sqlite3-wal"),
            b"corrupt committed WAL",
        )
        .unwrap();

        let error = match load_authoritative(&dir) {
            Ok(_) => panic!("corrupt WAL must not be accepted"),
            Err(error) => error,
        };
        assert!(
            format!("{error:#}").contains("WAL"),
            "unexpected corruption error: {error:#}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn wal_checksum_validation_accepts_complete_frames_and_rejects_bit_flips() {
        use std::io::{Read as _, Seek, SeekFrom, Write as _};

        let dir = temp_dir("wal-checksum");
        let providers = ProviderStore::default();
        let accounts = AccountStore::default();
        let shares = ShareStore::default();
        let usage = UsageStore::default();
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &providers,
                accounts: &accounts,
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        let database = database_path(&dir);
        let connection = open_database(&database, false).unwrap();
        connection
            .execute(
                "UPDATE meta SET value='1' WHERE key='repository_generation'",
                [],
            )
            .unwrap();
        validate_wal_if_present(&database).unwrap();

        let wal = database.with_file_name(format!(
            "{}-wal",
            database.file_name().unwrap().to_str().unwrap()
        ));
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&wal)
            .unwrap();
        let last = file.metadata().unwrap().len() - 1;
        file.seek(SeekFrom::Start(last)).unwrap();
        let mut byte = [0_u8; 1];
        file.read_exact(&mut byte).unwrap();
        file.seek(SeekFrom::Start(last)).unwrap();
        file.write_all(&[byte[0] ^ 0x01]).unwrap();
        file.sync_all().unwrap();
        let error = validate_wal_if_present(&database).unwrap_err();
        assert!(error.to_string().contains("WAL checksum mismatch"));

        drop(file);
        drop(connection);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_marker_schema_is_rejected_by_downgrade_binary() {
        let dir = temp_dir("downgrade-marker");
        fs::write(
            marker_path(&dir),
            serde_json::to_vec(&serde_json::json!({
                "schemaVersion": SCHEMA_VERSION + 1,
                "authority": "committed",
                "sourceDigest": "fixture",
                "databaseFile": DATABASE_FILE_NAME,
                "preparedAtMs": 1,
                "committedAtMs": 2
            }))
            .unwrap(),
        )
        .unwrap();
        let error = read_marker(&dir).unwrap_err();
        assert!(error
            .to_string()
            .contains("unsupported Server SQLite marker schema"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn quota_schema_marker_crash_recovers_each_authority_without_reimport() {
        for authority in [
            AuthorityState::ShadowVerified,
            AuthorityState::Prepared,
            AuthorityState::Committed,
        ] {
            let dir = temp_dir(&format!("quota-marker-{authority:?}"));
            let providers = ProviderStore::default();
            let accounts = AccountStore::default();
            let shares = ShareStore::default();
            let mut usage = UsageStore::default();
            let mut log = usage_log(0);
            log.share_id = Some("share".into());
            log.user_email = Some("u@example.com".into());
            log.quota_attribution = Some(crate::domain::usage::quota_ledger::QuotaAttribution {
                source_ref: "opaque".into(),
                source_epoch: 1,
                bucket_id: "weekly".into(),
                started_at_ms: log.started_at_ms as i64,
            });
            usage.quota_ledger.begin_collection("opaque", 0);
            usage.push(log);
            refresh_shadow(
                &dir,
                ShadowImportInput {
                    providers: &providers,
                    accounts: &accounts,
                    shares: &shares,
                    usage: &usage,
                },
            )
            .unwrap();
            if authority == AuthorityState::Committed {
                activate_authority(&dir).unwrap();
            } else if authority == AuthorityState::Prepared {
                activate_authority_with_hook(&dir, |stage| {
                    if stage == AuthorityTransitionStage::MarkerPrepared {
                        anyhow::bail!("crash")
                    } else {
                        Ok(())
                    }
                })
                .unwrap_err();
            }
            // SQL v2 already committed, but the marker write was lost. None
            // of the authoritative exact rows may be reimported from JSON.
            let mut marker = read_marker(&dir).unwrap().unwrap();
            let digest = marker.source_digest.clone();
            marker.schema_version = 1;
            write_marker(&dir, &marker).unwrap();
            upgrade_schema(&dir).unwrap();
            upgrade_schema(&dir).unwrap();
            let upgraded = read_marker(&dir).unwrap().unwrap();
            assert_eq!(upgraded.schema_version, SCHEMA_VERSION as u32);
            assert_eq!(upgraded.authority, authority);
            assert_eq!(upgraded.source_digest, digest);
            let connection = open_database(&database_path(&dir), true).unwrap();
            assert_eq!(quota::load(&connection).unwrap().watermark, 1);
            drop(connection);
            activate_authority(&dir).unwrap();
            assert_eq!(
                load_authoritative(&dir)
                    .unwrap()
                    .usage
                    .quota_ledger
                    .watermark,
                1
            );
            let export_parent = temp_dir("quota-rollback-export");
            let export = export_parent.join("export");
            export_legacy(&dir, &export).unwrap();
            assert_eq!(
                UsageStore::load_read_only(&export)
                    .unwrap()
                    .quota_ledger
                    .watermark,
                1
            );
            fs::remove_dir_all(export_parent).unwrap();
            fs::remove_dir_all(dir).unwrap();
        }
    }
    #[test]
    fn live_authority_switch_publishes_quota_revision_once() {
        use crate::domain::usage::quota_ledger::QuotaAttribution;

        let dir = temp_dir("live-quota-authority");
        let mut log = usage_log(0);
        log.created_at_ms = crate::infra::time::now_ms();
        log.started_at_ms = log.created_at_ms;
        log.share_id = Some("share".into());
        log.user_email = Some("reader@example.com".into());
        log.quota_attribution = Some(QuotaAttribution {
            source_ref: "source".into(),
            source_epoch: 1,
            bucket_id: "weekly".into(),
            started_at_ms: i64::try_from(log.started_at_ms).unwrap(),
        });
        let mut usage = UsageStore::default();
        usage.quota_ledger.begin_collection("source", 0);
        usage.push(log.clone());
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &ProviderStore::default(),
                accounts: &AccountStore::default(),
                shares: &ShareStore::default(),
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();

        log.usage_revision += 1;
        log.output_tokens = Some(5);
        log.total_tokens = Some(6);
        let append = usage.prepare_append(log).unwrap();
        let (_, quota) = upsert_usage_log(&dir, append.log()).unwrap();
        let committed_watermark = quota.watermark;
        assert_eq!(committed_watermark, 2);
        assert!(usage.history.is_none());
        usage.quota_ledger = quota;
        usage.apply_append(append);

        assert_eq!(usage.quota_ledger.watermark, committed_watermark);
        assert!(usage.quota_ledger.entries.is_empty());
        usage.quota_ledger.validate().unwrap();
        assert_eq!(usage.logs.len(), 1);
        assert_eq!(usage.logs[0].total_tokens, Some(6));
        assert_eq!(
            usage
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            1
        );
        assert_eq!(runtime_quota(&dir).unwrap().watermark, committed_watermark);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn runtime_cache_eviction_preserves_reports_and_late_request_updates() {
        let dir = temp_dir("bounded-runtime-history");
        let now = crate::infra::time::now_ms();
        let logs = (0..2056)
            .map(|index| {
                let mut log = usage_log(index);
                log.created_at_ms = now.saturating_sub(10_000).saturating_add(index as u128);
                log.started_at_ms = log.created_at_ms;
                log.share_id = Some("share-history".into());
                log.user_email = Some("reader@example.com".into());
                log
            })
            .collect();
        let usage = UsageStore::from_authoritative_logs(logs).0;
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &ProviderStore::default(),
                accounts: &AccountStore::default(),
                shares: &ShareStore::default(),
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        let mut runtime = load_runtime(&dir).unwrap().usage;
        assert!(runtime.logs.len() <= 2048);
        assert_eq!(usage_record_count(&dir).unwrap(), 2056);
        assert!(!runtime
            .logs
            .iter()
            .any(|log| log.request_id == "request-0000"));
        assert_eq!(
            runtime
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            2056
        );
        assert_eq!(
            runtime
                .try_share_user_quota_usage("share-history", "READER@example.com", 0, i64::MAX)
                .unwrap(),
            (4112, 2056)
        );
        let mut previous = runtime.find_request("request-0000").unwrap().unwrap();
        previous.usage_revision += 1;
        previous.output_tokens = Some(5);
        previous.total_tokens = Some(6);
        let append = runtime.prepare_append(previous).unwrap();
        upsert_usage_log(&dir, append.log()).unwrap();
        runtime.quota_ledger = runtime_quota(&dir).unwrap();
        runtime.apply_append(append);
        assert_eq!(
            runtime
                .find_request("request-0000")
                .unwrap()
                .unwrap()
                .total_tokens,
            Some(6)
        );
        assert_eq!(
            runtime
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            2056
        );
        assert!(replace_usage_records(&dir, &runtime).is_err());
        persist_quota_metadata(&dir, &runtime.quota_ledger).unwrap();
        assert_eq!(
            load_runtime(&dir)
                .unwrap()
                .usage
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            2056
        );
        let snapshot = UsageStore {
            history: Some(runtime.history.as_ref().unwrap().snapshot().unwrap()),
            ..Default::default()
        };
        let mut added = usage_log(2056);
        added.created_at_ms = now;
        upsert_usage_log(&dir, &added).unwrap();
        assert_eq!(
            snapshot
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            2056
        );
        assert_eq!(
            runtime
                .query_overview(&Default::default())
                .unwrap()
                .metrics
                .request_count,
            2057
        );
        assert_eq!(usage_record_count(&dir).unwrap(), 2057);
        drop(snapshot);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn startup_recovery_updates_only_pending_revisions_and_is_repeatable() {
        use crate::domain::usage::store::{UsageOutcome, UsageState};
        let dir = temp_dir("incremental-startup-recovery");
        let mut pending = usage_log(0);
        pending.created_at_ms = crate::infra::time::now_ms();
        pending.usage_state = UsageState::Pending;
        pending.outcome = UsageOutcome::Pending;
        let mut finished = usage_log(1);
        finished.created_at_ms = pending.created_at_ms;
        let usage = UsageStore::from_authoritative_logs(vec![finished.clone()]).0;
        refresh_shadow(
            &dir,
            ShadowImportInput {
                providers: &ProviderStore::default(),
                accounts: &AccountStore::default(),
                shares: &ShareStore::default(),
                usage: &usage,
            },
        )
        .unwrap();
        activate_authority(&dir).unwrap();
        upsert_usage_log(&dir, &pending).unwrap();
        let runtime = load_runtime(&dir).unwrap().usage;
        let recovered = runtime.find_request(&pending.request_id).unwrap().unwrap();
        assert_eq!(recovered.usage_state, UsageState::Interrupted);
        assert_eq!(recovered.usage_revision, pending.usage_revision + 1);
        assert_eq!(
            serde_json::to_value(runtime.find_request(&finished.request_id).unwrap().unwrap())
                .unwrap(),
            serde_json::to_value(&finished).unwrap()
        );
        let restarted = load_runtime(&dir).unwrap().usage;
        assert_eq!(
            restarted
                .find_request(&pending.request_id)
                .unwrap()
                .unwrap()
                .usage_revision,
            recovered.usage_revision
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
