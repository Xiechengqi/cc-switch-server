//! Private reconciliation of one grant, read on expansion rather than on admission.
use super::*;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelCharge {
    model: String,
    attempts: u64,
    unconfirmed_attempts: u64,
    #[serde(serialize_with = "decimal")]
    confirmed_picos: i128,
    #[serde(serialize_with = "decimal")]
    legacy_estimate_picos: i128,
    #[serde(serialize_with = "decimal")]
    conservative_picos: i128,
    #[serde(serialize_with = "decimal")]
    partial_picos: i128,
}

fn decimal<S: serde::Serializer>(n: &i128, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&n.to_string())
}

pub(crate) struct WindowCharges {
    pub status: QuotaStatus,
    pub pricing_revision: String,
    pub unpriced: UnpricedSummary,
    pub rows: Vec<ModelCharge>,
}

pub(crate) fn read(dir: &Path, scope: &Scope, window: &Window) -> anyhow::Result<WindowCharges> {
    assert_committed(dir)?;
    let fenced = restore_fence_blocks(dir, scope, window)?;
    let mut conn = open_database(&database_path(dir), true)?;
    let tx = conn.transaction()?;
    let pricing_revision = tx
        .query_row(
            "SELECT value FROM meta WHERE key=?1",
            [tariff::active_key(scope)],
            |r| r.get(0),
        )
        .optional()?
        .context("VALUE_QUOTA_SNAPSHOT_UNAVAILABLE")?;
    let mut status = status_in_tx(&tx, scope, window)?;
    if fenced {
        status.metering_status = "blocked".into();
    }
    let key = scope.key()?;
    // Use exactly the source identity and millisecond clock of account_aggregate.
    let from = if window.account.is_some() {
        "FROM quota_metering_facts f JOIN value_quota_attempts a USING(request_id,attempt_id)
         WHERE f.scope=?1 AND f.account_key=?4 AND f.account_started_at_ms>=?2
           AND (?3 IS NULL OR f.account_started_at_ms<?3)"
    } else {
        "FROM value_quota_attempts a WHERE a.scope=?1 AND a.started_at_ms>=?2
           AND (?3 IS NULL OR a.started_at_ms<?3) AND ?4 IS NULL"
    };
    let mut groups = BTreeMap::<String, ModelCharge>::new();
    let mut sum = 0i128;
    let mut risk = 0i128;
    {
        let mut query = tx.prepare(&format!(
            "SELECT a.effective_model,a.metering_status,a.usage_picos,
            a.pending_risk_picos,a.settlement_version,a.evidence_due_ms IS NOT NULL {from}"
        ))?;
        let mut rows = query.query(params![
            key,
            window.metered_start_ms(),
            window.ends_at_ms,
            window.account_key()?
        ])?;
        while let Some(row) = rows.next()? {
            let model: String = row.get(0)?;
            let state: String = row.get(1)?;
            let amount = unsigned_decimal(&row.get::<_, String>(2)?)?;
            let held = unsigned_decimal(&row.get::<_, String>(3)?)?;
            let version: i64 = row.get(4)?;
            let incomplete: bool = row.get(5)?;
            let group = groups.entry(model.clone()).or_insert_with(|| ModelCharge {
                model,
                ..Default::default()
            });
            group.attempts += 1;
            group.unconfirmed_attempts += u64::from(incomplete);
            let category = match (state.as_str(), version, incomplete) {
                (_, _, true) | ("pending", _, _) => &mut group.partial_picos,
                ("observed", _, _) => &mut group.confirmed_picos,
                ("conservative", 1, _) => &mut group.legacy_estimate_picos,
                _ => &mut group.conservative_picos,
            };
            *category = category
                .checked_add(amount)
                .context("quota breakdown overflow")?;
            sum = sum
                .checked_add(amount)
                .context("quota breakdown overflow")?;
            risk = risk.checked_add(held).context("quota breakdown overflow")?;
        }
    }
    ensure!(
        sum == unsigned_decimal(&status.observed_picos)?
            && risk == unsigned_decimal(&status.pending_risk_picos)?,
        "VALUE_QUOTA_CHECKPOINT_CORRUPT"
    );
    let unpriced = unpriced_summary_in(&tx, scope, window)?;
    tx.commit()?;
    Ok(WindowCharges {
        status,
        pricing_revision,
        unpriced,
        rows: groups.into_values().collect(),
    })
}
