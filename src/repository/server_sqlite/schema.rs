use anyhow::Context;
use rusqlite::{Connection, OptionalExtension};

pub(super) fn initialize_schema(connection: &Connection) -> anyhow::Result<()> {
    connection
        .execute_batch(
            "BEGIN IMMEDIATE;
         CREATE TABLE schema_migrations(
           version INTEGER PRIMARY KEY,
           name TEXT NOT NULL,
           applied_at_ms INTEGER NOT NULL,
           checksum TEXT NOT NULL
         ) STRICT;
         CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
         CREATE TABLE legacy_blobs(
           relative_path TEXT PRIMARY KEY,
           payload BLOB NOT NULL,
           sha256 TEXT NOT NULL,
           byte_length INTEGER NOT NULL CHECK(byte_length >= 0)
         ) STRICT;
         CREATE TABLE providers(
           app TEXT NOT NULL,
           provider_id TEXT NOT NULL,
           provider_type TEXT NOT NULL,
           revision INTEGER NOT NULL CHECK(revision >= 0),
           credential_generation INTEGER NOT NULL CHECK(credential_generation >= 0),
           payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
           payload_sha256 TEXT NOT NULL,
           PRIMARY KEY(app, provider_id)
         ) STRICT;
         CREATE TABLE accounts(
           provider_type TEXT NOT NULL,
           account_id TEXT NOT NULL,
           auth_identity_generation INTEGER NOT NULL CHECK(auth_identity_generation >= 0),
           token_refresh_generation INTEGER NOT NULL CHECK(token_refresh_generation >= 0),
           payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
           payload_sha256 TEXT NOT NULL,
           PRIMARY KEY(provider_type, account_id)
         ) STRICT;
         CREATE TABLE provider_accounts(
           app TEXT NOT NULL,
           provider_id TEXT NOT NULL,
           provider_type TEXT NOT NULL,
           account_id TEXT NOT NULL,
           auth_identity_generation INTEGER NOT NULL,
           PRIMARY KEY(app, provider_id),
           FOREIGN KEY(app, provider_id) REFERENCES providers(app, provider_id),
           FOREIGN KEY(provider_type, account_id) REFERENCES accounts(provider_type, account_id)
         ) STRICT;
         CREATE TABLE shares(
           share_id TEXT PRIMARY KEY,
           app TEXT NOT NULL,
           provider_id TEXT NOT NULL,
           provider_type TEXT NOT NULL,
           config_revision INTEGER NOT NULL CHECK(config_revision >= 0),
           payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
           payload_sha256 TEXT NOT NULL,
           FOREIGN KEY(app, provider_id) REFERENCES providers(app, provider_id)
         ) STRICT;
         CREATE TABLE share_bindings(
           share_id TEXT NOT NULL,
           app TEXT NOT NULL,
           provider_id TEXT NOT NULL,
           provider_type TEXT NOT NULL,
           PRIMARY KEY(share_id, app),
           FOREIGN KEY(share_id) REFERENCES shares(share_id) ON DELETE CASCADE,
           FOREIGN KEY(app, provider_id) REFERENCES providers(app, provider_id)
         ) STRICT;
         CREATE TABLE usage_records(
           request_id TEXT PRIMARY KEY,
           created_at_ms INTEGER NOT NULL CHECK(created_at_ms >= 0),
           share_id TEXT,
           provider_id TEXT,
           usage_revision INTEGER NOT NULL CHECK(usage_revision >= 0),
           payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
           payload_sha256 TEXT NOT NULL
         ) STRICT;
         CREATE INDEX usage_records_created_idx ON usage_records(created_at_ms, request_id);
         CREATE INDEX usage_records_share_idx ON usage_records(share_id, created_at_ms);
         INSERT INTO schema_migrations(version,name,applied_at_ms,checksum)
         VALUES(1,'initial_server_store',0,'sha256:server-store-schema-v1');
         PRAGMA user_version=1;
         COMMIT;",
        )
        .context("initialize Server SQLite schema")?;
    migrate_to_current(connection)
}

/// v1 is immutable. This transaction can be retried after a crash before the
/// separate authority marker was updated; it never reimports legacy files.
pub(super) fn migrate_to_current(connection: &Connection) -> anyhow::Result<()> {
    use sha2::{Digest, Sha256};
    let value_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!("value_quota_schema.sql")))
    );
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    anyhow::ensure!((1..=super::SCHEMA_VERSION).contains(&version),
        "unsupported Server SQLite schema {version}; use a matching Server binary/backup (never downgrade)");
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=1",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        checksum == "sha256:server-store-schema-v1",
        "Server SQLite v1 migration checksum mismatch"
    );
    if version == 1 {
        connection
            .execute_batch(
                "BEGIN IMMEDIATE;
             CREATE TABLE quota_usage_entries(
               request_id TEXT NOT NULL,
               usage_revision INTEGER NOT NULL CHECK(usage_revision >= 0),
               watermark INTEGER NOT NULL UNIQUE CHECK(watermark > 0),
               source_ref TEXT NOT NULL,
               source_epoch INTEGER NOT NULL,
               bucket_id TEXT NOT NULL,
               share_id TEXT NOT NULL,
               user_email TEXT NOT NULL,
               started_at_ms INTEGER NOT NULL CHECK(started_at_ms >= 0),
               payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
               payload_sha256 TEXT NOT NULL,
               PRIMARY KEY(request_id,usage_revision)
             ) STRICT;
             CREATE INDEX quota_usage_scope_start_idx ON quota_usage_entries(
               source_ref,source_epoch,bucket_id,share_id,user_email,started_at_ms,watermark);
             INSERT INTO schema_migrations(version,name,applied_at_ms,checksum)
             VALUES(2,'exact_account_quota_usage',0,'sha256:server-store-schema-v2-quota');
             PRAGMA user_version=2;
             COMMIT;",
            )
            .context("migrate Server SQLite v1 to v2")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=2",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        checksum == "sha256:server-store-schema-v2-quota",
        "Server SQLite v2 migration checksum mismatch"
    );
    if version < 3 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("value_quota_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations(version,name,applied_at_ms,checksum)
                 VALUES(3,'share_usd_equivalent_quota',0,?1)",
                [&value_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=3; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v3 value quotas")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=3",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        checksum == value_checksum,
        "Server SQLite v3 migration checksum mismatch"
    );
    let termination_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "market_termination_schema.sql"
        )))
    );
    if version < 4 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("market_termination_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(4,'market_termination_evidence',0,?1)",
                [&termination_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=4; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v4 Market settlement")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=4",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == termination_checksum,
        "Server SQLite v4 migration checksum mismatch"
    );
    let resource_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!("value_resources_schema.sql")))
    );
    if version < 5 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("value_resources_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(5,'universal_value_resources',0,?1)",
                [&resource_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=5; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v5 resource metering")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=5",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == resource_checksum,
        "Server SQLite v5 migration checksum mismatch"
    );
    let conversion_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "quota_conversion_schema.sql"
        )))
    );
    if version < 6 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("quota_conversion_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(6,'quota_unit_conversion',0,?1)",
                [&conversion_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=6; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v6 quota conversion")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=6",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == conversion_checksum,
        "Server SQLite v6 migration checksum mismatch"
    );
    let unpriced_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "value_quota_unpriced_schema.sql"
        )))
    );
    if version < 7 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("value_quota_unpriced_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(7,'value_quota_unpriced_zero',0,?1)",
                [&unpriced_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=7; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v7 unpriced value attempts")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=7",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == unpriced_checksum,
        "Server SQLite v7 migration checksum mismatch"
    );
    let capability_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "capability_context_schema.sql"
        )))
    );
    if version < 8 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("capability_context_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(8,'share_capability_policy',0,?1)",
                [&capability_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=8;")?;
            Ok(())
        })();
        match result {
            Ok(()) => connection.execute_batch("COMMIT;")?,
            Err(e) => {
                connection.execute_batch("ROLLBACK;")?;
                return Err(e);
            }
        }
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=8",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == capability_checksum,
        "Server SQLite v8 migration checksum mismatch"
    );
    let retention_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "value_quota_retention_schema.sql"
        )))
    );
    if version < 9 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("value_quota_retention_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(9,'value_quota_hardening',0,?1)",
                [&retention_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=9; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v9 value quota hardening")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=9",
        [],
        |r| r.get(0),
    )?;
    anyhow::ensure!(
        checksum == retention_checksum,
        "Server SQLite v9 migration checksum mismatch"
    );
    let grant_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!(
            "grant_capability_schema.sql"
        )))
    );
    if version < 10 {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("grant_capability_schema.sql"))?;
            connection.execute(
                "INSERT INTO schema_migrations VALUES(10,'share_grant_capabilities',0,?1)",
                [&grant_checksum],
            )?;
            connection.execute_batch("PRAGMA user_version=10; COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("migrate Server SQLite to v10 grant permissions")?;
    }
    let checksum: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=10",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        checksum == grant_checksum,
        "Server SQLite v10 migration checksum mismatch"
    );
    let evidence_sql = include_str!("value_quota_evidence_schema.sql");
    let evidence_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(evidence_sql.as_bytes()))
    );
    if version < 11 {
        let tx = connection.unchecked_transaction()?;
        tx.execute_batch(evidence_sql)?;
        tx.execute(
            "INSERT INTO schema_migrations VALUES(11,'evidence_based_value_settlement',0,?1)",
            [&evidence_checksum],
        )?;
        tx.pragma_update(None, "user_version", 11)?;
        tx.commit()?;
    }
    let installed: String = connection.query_row(
        "SELECT checksum FROM schema_migrations WHERE version=11",
        [],
        |row| row.get(0),
    )?;
    anyhow::ensure!(
        installed == evidence_checksum,
        "Server SQLite v11 migration checksum mismatch"
    );
    // This derived read extension is compatible with v10 readers/writers:
    // payloads, base columns and accounting tables keep their existing format.
    // Keep its own checksum so binary rollback does not require DB downgrade.
    let query_checksum = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(include_bytes!("usage_query_schema.sql")))
    );
    let installed = connection
        .query_row(
            "SELECT value FROM meta WHERE key='usage_query_schema_v1'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    if let Some(checksum) = installed {
        anyhow::ensure!(
            checksum == query_checksum,
            "Usage query extension checksum mismatch"
        );
    } else {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        let result = (|| -> anyhow::Result<()> {
            connection.execute_batch(include_str!("usage_query_schema.sql"))?;
            connection.execute(
                "INSERT INTO meta(key,value) VALUES('usage_query_schema_v1',?1)",
                [&query_checksum],
            )?;
            connection.execute_batch("COMMIT;")?;
            Ok(())
        })();
        if result.is_err() {
            let _ = connection.execute_batch("ROLLBACK;");
        }
        result.context("install compatible indexed Usage query extension")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_v1_migration_is_idempotent_and_preserves_original_checksum() {
        let connection = Connection::open_in_memory().unwrap();
        initialize_schema(&connection).unwrap();
        connection.execute_batch("DELETE FROM meta WHERE key='usage_query_schema_v1'; DROP INDEX usage_provider_statistics_idx; DROP INDEX usage_probe_identity_idx; DROP INDEX usage_provider_recent_idx; DROP INDEX usage_share_export_idx; DROP INDEX usage_pending_export_idx; ALTER TABLE usage_records DROP COLUMN app; ALTER TABLE usage_records DROP COLUMN is_health_check; ALTER TABLE usage_records DROP COLUMN record_kind; ALTER TABLE usage_records DROP COLUMN data_source; ALTER TABLE usage_records DROP COLUMN health_fingerprint; ALTER TABLE usage_records DROP COLUMN requested_model; ALTER TABLE usage_records DROP COLUMN status_code; ALTER TABLE usage_records DROP COLUMN duration_ms_text; ALTER TABLE usage_records DROP COLUMN router_export_sequence; ALTER TABLE usage_records DROP COLUMN router_last_synced_at_ms; ALTER TABLE usage_records DROP COLUMN router_next_sync_attempt_at_ms; DROP TABLE quota_metering_facts; DROP TABLE quota_history_preparations; DROP TABLE quota_conversion_receipts; DROP TABLE quota_adjustment_mappings; DROP TABLE quota_shadow_intervals; DROP INDEX usage_records_quota_backfill_idx; DROP TABLE market_settlement_ack_outbox; DROP TABLE market_settlement_receipts; DROP TABLE market_settlement_requests; DELETE FROM meta WHERE key='market_settlement_since_ms';
            DROP TABLE value_quota_legacy_credits; DROP TABLE value_quota_receipt_corrections; DROP TABLE value_async_tasks;
            DROP TABLE value_quota_revisions; DROP TABLE value_quota_attempts;
            DROP TABLE value_quota_checkpoints;
            DROP TABLE value_quota_adjustments; DROP TABLE value_quota_gaps; DROP TABLE value_quota_coverage; DROP TABLE value_pricing_snapshots;
            DELETE FROM meta WHERE key='value_quota_watermark_v1';
            DROP TABLE quota_usage_entries; DELETE FROM schema_migrations WHERE version>=2; PRAGMA user_version=1;").unwrap();
        connection
            .execute(
                "INSERT INTO meta(key,value) VALUES('existing','preserved')",
                [],
            )
            .unwrap();
        migrate_to_current(&connection).unwrap();
        migrate_to_current(&connection).unwrap();
        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            super::super::SCHEMA_VERSION
        );
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            super::super::SCHEMA_VERSION
        );
        assert_eq!(
            connection
                .query_row("SELECT value FROM meta WHERE key='existing'", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "preserved"
        );
    }

    #[test]
    fn quota_higher_schema_or_changed_migration_is_never_downgraded() {
        let connection = Connection::open_in_memory().unwrap();
        initialize_schema(&connection).unwrap();
        let future_version = super::super::SCHEMA_VERSION + 1;
        connection
            .pragma_update(None, "user_version", future_version)
            .unwrap();
        assert!(migrate_to_current(&connection)
            .unwrap_err()
            .to_string()
            .contains("never downgrade"));
        assert_eq!(
            connection
                .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            future_version
        );
        connection.execute_batch("PRAGMA user_version=2; UPDATE schema_migrations SET checksum='modified' WHERE version=1;").unwrap();
        assert!(migrate_to_current(&connection).is_err());
    }
}
