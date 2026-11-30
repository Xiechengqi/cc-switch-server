#[test]
fn interrupted_attempt_keeps_only_received_tokens_through_expiry_and_late_revision() {
    let (mut conn, scope, w, quota, revision) = setup();
    let tx = conn.transaction().unwrap();
    let mut admission = retention_admission(&scope, &w, &quota, &revision, "interrupted", 1);
    admission.parallel_limit = 1;
    admit_in_tx(&tx, &admission).unwrap();
    let mut log = log_for(&scope, "interrupted");
    let interrupted_revision = 3;
    log.usage_revision = interrupted_revision;
    log.is_streaming = true;
    log.stream_status = Some("client_cancelled".into());
    log.input_tokens = Some(4);
    log.value_streamed_text_bytes = Some(100_000);
    settle_usage_log(&tx, &log).unwrap();
    let partial = status_in_tx(&tx, &scope, &w).unwrap();
    assert_eq!(
        (&*partial.used_picos, &*partial.pending_risk_picos),
        ("4000000", "16000000")
    );
    assert!(admit_in_tx(
        &tx,
        &Admission {
            request_id: "next",
            ..admission.clone()
        }
    )
    .unwrap_err()
    .downcast_ref::<ValueQuotaRejection>()
    .is_some());
    // Cross the durable deadline without depending on wall-clock sleeps.
    tx.execute(
        "UPDATE value_quota_attempts SET evidence_due_ms=0 WHERE request_id='interrupted'",
        [],
    )
    .unwrap();
    sweep_one_in_tx(&tx, "interrupted", "1", &mut SweepReport::default()).unwrap();
    assert_eq!(
        status_in_tx(&tx, &scope, &w).unwrap().pending_risk_picos,
        "0"
    );
    log.stream_status = Some("pending".into());
    log.usage_revision = interrupted_revision + 1;
    assert!(!settle_log_in_tx(&tx, &log, false).unwrap());
    log.stream_status = Some("completed".into());
    log.input_tokens = Some(1);
    log.output_tokens = Some(1);
    log.usage_revision = interrupted_revision - 1;
    assert!(!settle_log_in_tx(&tx, &log, false).unwrap());
    // At the same revision, a complete receipt can replace unresolved evidence.
    log.usage_revision = interrupted_revision;
    assert!(settle_log_in_tx(&tx, &log, false).unwrap());
    assert!(!settle_log_in_tx(&tx, &log, false).unwrap());
    let done = status_in_tx(&tx, &scope, &w).unwrap();
    assert_eq!(
        (&*done.used_picos, &*done.metering_status),
        ("2000000", "observed")
    );
    assert_eq!(
        tx.query_row(
            "SELECT count(*) FROM value_quota_receipt_corrections",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert!(admit_in_tx(
        &tx,
        &Admission {
            request_id: "next",
            ..admission
        }
    )
    .is_ok());
}

#[test]
fn audited_credit_reconciles_historical_rows_and_late_receipt_without_double_credit() {
    let (fixture, scope, mut w, quota, revision) = setup();
    let raw: String = fixture
        .query_row(
            "SELECT payload_json FROM value_pricing_snapshots WHERE revision=?1",
            [&revision],
            |r| r.get(0),
        )
        .unwrap();
    let dir = std::env::temp_dir().join(format!("cc-quota-credit-{}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    refresh_shadow(
        &dir,
        ShadowImportInput {
            providers: &Default::default(),
            accounts: &Default::default(),
            shares: &Default::default(),
            usage: &Default::default(),
        },
    )
    .unwrap();
    let marker = activate_authority(&dir).unwrap();
    install_snapshot(
        &dir,
        &scope,
        &revision,
        &serde_json::from_str(&raw).unwrap(),
        0,
    )
    .unwrap();
    activate_snapshot(&dir, &scope, &revision).unwrap();
    cover_from(&dir, &scope, 0).unwrap();
    w.ends_at_ms = None;
    let mut conn = open_database(&database_path(&dir), false).unwrap();
    let mut log = log_for(&scope, "legacy");
    log.is_streaming = true;
    log.stream_status = Some("client_cancelled".into());
    log.value_streamed_text_bytes = Some(9);
    let a = retention_admission(&scope, &w, &quota, &revision, "legacy", 1);
    let tx = conn.transaction().unwrap();
    admit_versioned_in_tx(&tx, &a, None, false).unwrap();
    evidence::record_admission(&tx, &a, true).unwrap();
    evidence::capture_log(&tx, &log, Some(&scope)).unwrap();
    super::super::upsert_usage_row(&tx, &log).unwrap();
    settle_log_in_tx(&tx, &log, false).unwrap();
    tx.commit().unwrap();
    let preview = legacy_credit::review(&dir, &scope, &w, "epoch", "owner", None).unwrap();
    assert_eq!(preview["rows"][0]["beforePicos"], "13000000");
    assert_eq!(preview["rows"][0]["afterPicos"], "0");
    let before = breakdown::read(&dir, &scope, &w).unwrap();
    assert_eq!(
        serde_json::to_value(before.rows).unwrap()[0]["legacyEstimatePicos"],
        "13000000"
    );
    let digest = preview["previewDigest"].as_str().unwrap();
    let apply = Some((digest, "reviewed cancellation"));
    assert!(legacy_credit::review(&dir, &scope, &w, "epoch", "other", apply).is_err());
    let first = legacy_credit::review(&dir, &scope, &w, "epoch", "owner", apply).unwrap();
    assert_eq!(first["afterUsedPicos"], "0");
    assert_eq!(
        evidence::read_fact(&conn, "legacy", "1")
            .unwrap()
            .unwrap()
            .tokens,
        Some(ValueTokens::default())
    );
    assert_eq!(
        legacy_credit::review(&dir, &scope, &w, "epoch", "owner", apply).unwrap(),
        first
    );
    log.stream_status = Some("completed".into());
    log.input_tokens = Some(3);
    log.output_tokens = Some(2);
    let tx = conn.transaction().unwrap();
    settle_log_in_tx(&tx, &log, false).unwrap();
    tx.commit().unwrap();
    let after = breakdown::read(&dir, &scope, &w).unwrap();
    assert_eq!(after.status.used_picos, "5000000");
    assert_eq!(
        serde_json::to_value(after.rows).unwrap()[0]["confirmedPicos"],
        "5000000"
    );
    let tokens = ValueTokens {
        fresh_input: 7,
        output: 9,
        ..Default::default()
    };
    assert!(observe_attempt_tokens(&dir, "legacy", "1", tokens, false).unwrap());
    assert!(!observe_attempt_tokens(&dir, "legacy", "1", tokens, false).unwrap());
    drop(conn);
    set_private_directory_permissions(&dir.join(marker.legacy_backup_dir.unwrap())).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
