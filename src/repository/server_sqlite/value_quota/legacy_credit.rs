//! Explicit owner relief for retained, interrupted v1 text receipts in an open grant window.
use super::*;
use crate::domain::usage::store::{RequestKind, UsageLog};

const PAGE: usize = 100;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Credit {
    request_id: String,
    attempt_id: String,
    model: String,
    usage_revision: i64,
    watermark: i64,
    before_picos: String,
    after_picos: String,
    receipt_hash: String,
    #[serde(skip)]
    tokens: ValueTokens,
}

fn candidates(tx: &Transaction<'_>, scope: &Scope, window: &Window) -> anyhow::Result<Vec<Credit>> {
    let clock = evidence::attempt_clock(window);
    let mut query = tx.prepare(&format!(
        "SELECT a.request_id,a.attempt_id,a.effective_model,a.effective_tier,a.usage_revision,a.watermark,
                a.usage_picos,a.frozen_tariff_json,u.payload_json
         FROM value_quota_attempts a JOIN usage_records u USING(request_id)
         JOIN value_quota_revisions r ON r.request_id=a.request_id AND r.attempt_id=a.attempt_id AND r.usage_revision=a.usage_revision
         LEFT JOIN quota_metering_facts f USING(request_id,attempt_id)
         WHERE a.scope=?1 AND {clock}>=?2 AND (?3 IS NULL OR {clock}<?3) AND (?4 IS NULL OR f.account_key=?4)
           AND a.settlement_version=1 AND a.metering_status='conservative' AND a.usage_picos!='0'
           AND (f.request_id IS NULL OR (f.scope=a.scope AND f.usage_revision<a.usage_revision
               AND json_extract(f.fact_json,'$.outcome') NOT IN ('final','finalConservative')))
           AND a.unpriced_reason IS NULL AND json_extract(r.observation_json,'$.outcome')='interrupted'
           AND json_extract(u.payload_json,'$.streamStatus')='client_cancelled'
         ORDER BY a.started_at_ms,a.request_id,a.attempt_id"
    ))?;
    let mut rows = query.query(params![
        scope.key()?,
        window.metered_start_ms(),
        window.ends_at_ms,
        window.account_key()?
    ])?;
    let mut credits = Vec::new();
    while let Some(r) = rows.next()? {
        let request: String = r.get(0)?;
        let attempt: String = r.get(1)?;
        let model: String = r.get(2)?;
        let tier: String = r.get(3)?;
        let revision: i64 = r.get(4)?;
        let before: String = r.get(6)?;
        let frozen: String = r.get(7)?;
        let raw: String = r.get(8)?;
        let log: UsageLog = serde_json::from_str(&raw)?;
        if log.request_id != request
            || log.share_id.as_deref() != Some(&scope.share_id)
            || !log
                .user_email
                .as_deref()
                .is_some_and(|email| email.eq_ignore_ascii_case(&scope.email))
            || log.attempt_count.max(1).to_string() != attempt
            || log.request_kind != RequestKind::Text
            || log.usage_revision.checked_add(1) != u64::try_from(revision).ok()
            || log
                .value_resources
                .as_ref()
                .is_some_and(|r| r.quantities.values().any(|n| *n > 0))
            || log.usage_estimated
        {
            continue;
        }
        let Some(mut meta) = read_attempt_meta(tx, &request, &attempt)? else {
            continue;
        };
        if meta
            .resource_plan
            .as_ref()
            .is_some_and(|p| !p.text_tokens || !p.quantities.is_empty())
            || meta.frozen_tariff_sha256.as_ref() != Some(&sha256_hex(frozen.as_bytes()))
        {
            continue;
        }
        meta.evidence_only = true;
        let (outcome, tokens, observed_tier) =
            classify_log(&log, &model, &tier, Some(&meta), false);
        if outcome != ObservedOutcome::Interrupted
            || observed_tier.is_some()
            || log.reported_model.as_ref().is_some_and(|reported| {
                reported != &model
                    && meta.exact_aliases.get(reported).unwrap_or(reported)
                        != meta.exact_aliases.get(&model).unwrap_or(&model)
            })
        {
            continue;
        }
        let Some(tokens) = tokens else { continue };
        let tariff: ExecutionModelPrice = serde_json::from_str(&frozen)?;
        if !tariff.supports_tier(&tier) {
            continue;
        }
        let after = tariff.partial_text_picos(&tier, &tokens, None, None)?;
        if after >= unsigned_decimal(&before)? {
            continue;
        }
        credits.push(Credit {
            request_id: request,
            attempt_id: attempt,
            model,
            usage_revision: revision,
            watermark: r.get(5)?,
            before_picos: before,
            after_picos: after.to_string(),
            receipt_hash: sha256_hex(raw.as_bytes()),
            tokens,
        });
        if credits.len() > PAGE {
            break;
        }
    }
    Ok(credits)
}

pub(crate) fn review(
    dir: &Path,
    scope: &Scope,
    window: &Window,
    epoch: &str,
    actor: &str,
    apply: Option<(&str, &str)>,
) -> anyhow::Result<serde_json::Value> {
    assert_committed(dir)?;
    ensure!(
        scope.entitlement_id.is_none() && !restore_fence_blocks(dir, scope, window)?,
        "VALUE_QUOTA_TARGET_INVALID: legacy credit requires an eligible ordinary grant and a reviewed digest with a reason"
    );
    let mut conn = open_database(&database_path(dir), apply.is_none())?;
    let tx = if apply.is_some() {
        conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?
    } else {
        conn.transaction()?
    };
    if let Some((digest, reason)) = apply {
        ensure!(
            digest.len() == 64
                && digest.bytes().all(|c| c.is_ascii_hexdigit())
                && !reason.trim().is_empty()
                && reason.len() <= 1000,
            "VALUE_QUOTA_TARGET_INVALID: legacy credit requires an eligible ordinary grant and a reviewed digest with a reason"
        );
        let saved:Option<String>=tx.query_row("SELECT receipt_json FROM value_quota_legacy_credits WHERE preview_digest=?1 AND scope=?2 AND window_id=?3",
            params![digest,scope.key()?,window.id], |r|r.get(0)).optional()?;
        if let Some(saved) = saved {
            let receipt: serde_json::Value = serde_json::from_str(&saved)?;
            ensure!(
                receipt["actor"] == actor && receipt["reason"] == reason.trim(),
                "VALUE_QUOTA_REVISION_CONFLICT"
            );
            return Ok(receipt);
        }
    }
    let status = status_in_tx(&tx, scope, window)?;
    ensure!(
        status.metering_status != "blocked" && window.ends_at_ms.is_none_or(|end| now_ms() < end),
        "VALUE_QUOTA_REVISION_CONFLICT"
    );
    let mut rows = candidates(&tx, scope, window)?;
    let more = rows.len() > PAGE;
    rows.truncate(PAGE);
    let digest = sha256_hex(&serde_json::to_vec(&(scope, window, epoch, actor, &rows))?);
    let credit = rows.iter().try_fold(0_i128, |total, row| {
        total
            .checked_add(unsigned_decimal(&row.before_picos)? - unsigned_decimal(&row.after_picos)?)
            .context("value quota credit overflow")
    })?;
    let mut result = serde_json::json!({"previewDigest":digest,"rows":rows,"hasMore":more,"creditPicos":credit.to_string(),
        "usageWatermark":status.usage_watermark,"usedPicos":status.used_picos,"windowId":window.id,"applied":false});
    if let Some((expected, reason)) = apply {
        ensure!(
            expected == digest && !rows.is_empty(),
            "VALUE_QUOTA_REVISION_CONFLICT"
        );
        for row in &rows {
            let old = read_attempt_row(&tx, &row.request_id, &row.attempt_id)?
                .context("VALUE_QUOTA_ATTEMPT_UNKNOWN")?;
            let mut meta = read_attempt_meta(&tx, &row.request_id, &row.attempt_id)?
                .context("VALUE_QUOTA_ATTEMPT_UNKNOWN")?;
            meta.evidence_only = true;
            tx.execute(
                "UPDATE meta SET value=?2 WHERE key=?1",
                params![
                    attempt_meta_key(&row.request_id, &row.attempt_id)?,
                    serde_json::to_string(&meta)?
                ],
            )?;
            tx.execute("UPDATE value_quota_attempts SET settlement_version=2,evidence_due_ms=?3 WHERE request_id=?1 AND attempt_id=?2",params![row.request_id,row.attempt_id,now_ms()])?;
            let evidence=serde_json::json!({"outcome":"interrupted","legacyCredit":digest,"receiptHash":row.receipt_hash}).to_string();
            write_settlement(
                &tx,
                &row.request_id,
                &row.attempt_id,
                &old,
                row.usage_revision,
                &format!("synthetic:{}", sha256_hex(evidence.as_bytes())),
                &evidence,
                unsigned_decimal(&row.after_picos)?,
                "conservative",
                0,
                None,
            )?;
            evidence::apply_legacy_credit(&tx, &row.request_id, &row.attempt_id, row.tokens)?;
        }
        let after = status_in_tx(&tx, scope, window)?;
        ensure!(
            window.ends_at_ms.is_none_or(|end| now_ms() < end),
            "VALUE_QUOTA_REVISION_CONFLICT"
        );
        ensure!(
            unsigned_decimal(&status.used_picos)?.checked_sub(credit)
                == Some(unsigned_decimal(&after.used_picos)?),
            "VALUE_QUOTA_CHECKPOINT_CORRUPT"
        );
        result["applied"] = true.into();
        result["actor"] = actor.into();
        result["reason"] = reason.trim().into();
        result["appliedAtMs"] = now_ms().into();
        result["afterUsedPicos"] = after.used_picos.into();
        tx.execute("INSERT INTO value_quota_legacy_credits(preview_digest,scope,window_id,receipt_json) VALUES(?1,?2,?3,?4)",
            params![digest,scope.key()?,window.id,serde_json::to_string(&result)?])?;
    }
    tx.commit()?;
    Ok(result)
}
