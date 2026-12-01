//! Reconcile a stored receipt against original metering records without sending a consume request.
use super::*;
use crate::repository::server_sqlite::value_quota as value_ledger;

#[derive(Default)]
struct Delta {
    tokens: u64,
    requests: u64,
    selected_tokens: u64,
    selected_requests: u64,
}

struct Review {
    reviewed_values: Vec<value_ledger::ReviewedWindow>,
    response: Value,
    fingerprint: String,
    effective: i64,
    applicable: bool,
}

struct ReviewInput {
    selected_at_ms: Option<i64>,
    offset: usize,
    now_ms: i64,
}

fn receipt_for(op: &ResetCreditOperation) -> Option<ConsumeResetCreditResult> {
    op.result
        .as_deref()
        .and_then(|r| serde_json::from_str(r).ok())
}

fn value_total(
    rows: &[value_ledger::RedemptionScopeUsage],
    selected: bool,
    empty_interval: bool,
    missing_scope: bool,
) -> anyhow::Result<Option<Value>> {
    if rows.is_empty() && !missing_scope {
        return Ok(None);
    }
    if missing_scope && !empty_interval {
        return Ok(Some(json!({"status":"unavailable"})));
    }
    let mut observed = 0u128;
    let mut pending = 0u128;
    let mut watermark = 0;
    let mut states = std::collections::BTreeSet::new();
    if !empty_interval {
        for row in rows {
            let balance = if selected {
                &row.selected
            } else {
                &row.disputed
            };
            let Some(balance) = balance else {
                return Ok(Some(json!({"status":"unavailable"})));
            };
            observed = observed
                .checked_add(balance.observed_picos.parse()?)
                .context("USD quota total overflow")?;
            pending = pending
                .checked_add(balance.pending_risk_picos.parse()?)
                .context("USD quota risk overflow")?;
            watermark = watermark.max(balance.usage_watermark);
            states.insert(balance.metering_status.as_str());
        }
    }
    let status = ["blocked", "pending", "conservative"]
        .into_iter()
        .find(|s| states.contains(s))
        .unwrap_or("observed");
    Ok(Some(
        json!({"observedPicos":observed.to_string(),"pendingRiskPicos":pending.to_string(),"status":status,"watermark":watermark}),
    ))
}

fn review(
    shares: &ShareStore,
    usage: &UsageStore,
    config: &ServerConfig,
    dir: &Path,
    op: &ResetCreditOperation,
    input: ReviewInput,
) -> anyhow::Result<Review> {
    let ReviewInput {
        selected_at_ms: requested,
        offset,
        now_ms: now,
    } = input;
    let ledger = &shares.quota_cycle_ledger;
    let source = ledger
        .source(&op.source_ref)
        .context("quota_source_missing")?;
    let cycle = source.cycle.as_ref().context("ACCOUNT_RESET_NOT_READY")?;
    let receipt = receipt_for(op);
    let successful = receipt.as_ref().is_some_and(|r| {
        r.status() == ResetCreditStatus::Confirmed && r.redeem_request_id == op.request_id
    });
    let event_id = format!("redeem:{}", op.request_id);
    let boundaries: Vec<_> = ledger
        .events
        .values()
        .filter(|event| {
            event.source_ref == op.source_ref
                && event.status == QuotaEventStatus::Committed
                && event.event_id != event_id
        })
        .collect();
    let following = |at: i64| {
        boundaries
            .iter()
            .copied()
            .filter(|event| event.effective_at_ms > at)
            .min_by_key(|event| event.effective_at_ms)
    };
    let next_event = following(op.created_at_ms);
    let earliest = op.created_at_ms.div_euclid(1000) * 1000;
    let valid = |at: i64| {
        at >= earliest && at <= now && next_event.is_none_or(|event| at <= event.effective_at_ms)
    };
    let upstream = receipt
        .as_ref()
        .and_then(|r| r.evidence.effective_at_ms)
        .filter(|at| valid(*at));
    let received = receipt
        .as_ref()
        .and_then(|r| r.evidence.received_at_ms)
        .filter(|at| valid(*at));
    let weekly_end = if cycle.starts_at_ms <= op.created_at_ms {
        cycle.ends_at_ms
    } else {
        next_event
            .filter(|e| e.basis == QuotaTimeBasis::KnownNaturalBoundary)
            .map(|e| e.effective_at_ms)
    };
    let inferred = weekly_end
        .and_then(|end| end.checked_sub(CODEX_WEEK_MS))
        .filter(|at| valid(*at));
    let effective = requested
        .or(upstream)
        .or(received)
        .or(inferred)
        .unwrap_or(op.created_at_ms);
    anyhow::ensure!(
        valid(effective) && received.is_none_or(|received| effective <= received),
        "selected time falls outside this operation's possible window"
    );
    let candidates = [
        Some(op.created_at_ms),
        inferred,
        received,
        upstream,
        Some(effective),
    ]
    .into_iter()
    .flatten()
    .collect::<std::collections::BTreeSet<_>>();
    let from = *candidates.first().context("missing candidate")?;
    let until = *candidates.last().context("missing candidate")?;
    let disputed = AccountQuotaCycle {
        starts_at_ms: from,
        ends_at_ms: Some(until),
        ..cycle.clone()
    };
    let mut deltas = BTreeMap::<(String, String), Delta>::new();
    let mut requests = Vec::new();
    let mut records = 0usize;
    let mut digest = Sha256::new();
    let complete = usage.quota_ledger.complete_for(&disputed);
    if complete && from < until {
        usage.quota_ledger.visit_window(&disputed, &mut |entry| {
            digest.update(serde_json::to_vec(entry).map_err(|_|"quota_entry_invalid")?);
            let delta = deltas.entry((entry.share_id.clone(),entry.user_email.clone())).or_default();
            delta.tokens = delta.tokens.checked_add(entry.tokens).ok_or("quota_token_overflow")?;
            delta.requests += u64::from(entry.count_request);
            if entry.attribution.started_at_ms >= effective {
                delta.selected_tokens = delta.selected_tokens.checked_add(entry.tokens).ok_or("quota_token_overflow")?;
                delta.selected_requests += u64::from(entry.count_request);
            }
            if records >= offset && requests.len() < 100 { requests.push(json!({
                "shareId":entry.share_id,"email":entry.user_email,"requestId":entry.request_id,
                "startedAtMs":entry.attribution.started_at_ms,"tokens":entry.tokens,"newWindow":entry.attribution.started_at_ms>=effective
            })); }
            records += 1;
            Ok(())
        }).map_err(anyhow::Error::msg)?;
    }
    let mut identities = deltas
        .keys()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut revisions = BTreeMap::new();
    let mut required_scopes = Vec::new();
    let mut missing_scopes = std::collections::BTreeSet::new();
    for (id, binding) in &shares.quota_cycle_sources {
        if binding == &op.source_ref {
            if let Some(share) = shares.get(id) {
                revisions.insert(id, share.config_revision);
                identities.extend(
                    share
                        .user_grants
                        .keys()
                        .map(|email| (id.clone(), email.to_ascii_lowercase())),
                );
                if from < until {
                    for (email, grant) in &share.user_grants {
                        if grant.policy.value_quota.is_some() {
                            match super::super::share_value_quota::grant_scope(
                                config, id, email, grant,
                            ) {
                                Ok(scope) => required_scopes.push(scope),
                                Err(_) => {
                                    missing_scopes.insert((id.clone(), email.to_ascii_lowercase()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut rows = Vec::new();
    let mut value_complete = missing_scopes.is_empty();
    let mut values_by_user = BTreeMap::<_, Vec<_>>::new();
    let mut reviewed_values = Vec::new();
    if from < until {
        let window = value_ledger::Window {
            id: format!("redeem-review:{}", op.request_id),
            starts_at_ms: from,
            ends_at_ms: Some(until),
            metered_from_ms: from,
            account: Some(disputed.clone()),
        };
        let (checks, balances) =
            value_ledger::redemption_usage(dir, &window, effective, required_scopes)?;
        reviewed_values = checks;
        for balance in balances {
            digest.update(serde_json::to_vec(&balance)?);
            let key = (balance.scope.share_id.clone(), balance.scope.email.clone());
            identities.insert(key.clone());
            values_by_user.entry(key).or_default().push(balance);
        }
    }
    for (id, email) in identities {
        let grant = shares.get(&id).and_then(|s| s.user_grants.get(&email));
        let ordinary_baseline = grant.and_then(|g| g.usage_rebase.as_ref());
        let baseline = grant.and_then(|g| g.account_usage_baseline.as_ref());
        let mut alternatives = Vec::new();
        for at in &candidates {
            let end = following(*at)
                .map(|e| e.effective_at_ms)
                .or(cycle.ends_at_ms.filter(|end| end > at));
            let window = AccountQuotaCycle {
                starts_at_ms: *at,
                ends_at_ms: end,
                ..cycle.clone()
            };
            let totals = if usage.quota_ledger.complete_for(&window) {
                Some(
                    usage
                        .quota_ledger
                        .query(&window, &id, &email, usage.quota_ledger.watermark)
                        .map_err(anyhow::Error::msg)?,
                )
            } else {
                None
            };
            alternatives.push(
                json!({"startsAtMs":at,"tokens":totals.map(|v|v.0),"requests":totals.map(|v|v.1)}),
            );
        }
        let key = (id.clone(), email.clone());
        let balances = values_by_user.remove(&key).unwrap_or_default();
        let missing_scope = missing_scopes.contains(&key);
        let amount = value_total(&balances, false, false, missing_scope)?;
        let selected_amount = value_total(&balances, true, effective == until, missing_scope)?;
        value_complete &= [&amount, &selected_amount]
            .into_iter()
            .flatten()
            .all(|value| !matches!(value["status"].as_str(), Some("unavailable" | "blocked")));
        digest.update(serde_json::to_vec(&(
            &id,
            &email,
            baseline,
            ordinary_baseline,
            &amount,
            &selected_amount,
        ))?);
        let delta = deltas.get(&(id.clone(), email.clone()));
        let current = grant.and_then(|g| current_grant_tokens(g, now));
        rows.push(json!({"shareId":id,"email":email,"currentPeriod":grant.map(|g|g.policy.token_period),
            "currentTokens":current,
            "baseline":baseline,"ordinaryBaseline":ordinary_baseline,"candidates":alternatives,"disputedTokens":complete.then(||delta.map_or(0,|v|v.tokens)),
            "disputedRequests":complete.then(||delta.map_or(0,|v|v.requests)),"disputedValue":amount,"selectedDisputedValue":selected_amount,
            "selectedDisputedTokens":complete.then(||delta.map_or(0,|v|v.selected_tokens)),
            "selectedDisputedRequests":complete.then(||delta.map_or(0,|v|v.selected_requests))}));
    }
    digest.update(serde_json::to_vec(&(
        &op.operation_id,
        &op.request_id,
        &op.result,
        &op.fence,
        &ledger.stream_incarnation,
        &source.source_ref,
        source.source_epoch,
        &cycle.cycle_id,
        cycle.cycle_revision,
        &revisions,
        (&candidates, effective, complete, value_complete),
    ))?);
    let fingerprint = hex::encode(digest.finalize());
    let applicable = op.status == ResetCreditStatus::Unknown
        && successful
        && complete
        && value_complete
        && source.fence.identity_generation == op.fence.identity_generation
        && !ledger.redeem_recovery_required;
    Ok(Review {
        reviewed_values,
        response: json!({"operationId":op.operation_id,"status":op.status,"receiptRecognized":successful,"createdAtMs":op.created_at_ms,
        "receivedAtMs":received,"upstreamEffectiveAtMs":upstream,"inferredStartMs":inferred,"selectedAtMs":effective,
        "sourceRef":op.source_ref,"cycle":cycle,"coverageFromMs":usage.quota_ledger.coverage_from_ms.get(&op.source_ref),
        "complete":complete,"usageWatermark":usage.quota_ledger.watermark,"rows":rows,"requests":requests,"requestCount":complete.then_some(records),
        "offset":offset,"canApply":applicable,"fingerprint":fingerprint}),
        fingerprint,
        effective,
        applicable,
    })
}

impl ServerStateInner {
    pub(crate) async fn reset_operations_for_account(
        &self,
        account_id: &str,
    ) -> anyhow::Result<Value> {
        let _workspace = self.codex_workspace_rebind_transactions.lock().await;
        let accounts = self.accounts.read().await;
        let account = accounts
            .find_for_provider(ProviderType::CodexOAuth, Some(account_id))
            .context("Codex account not found")?;
        let identity =
            codex_credit_identity(account, &accounts).context("unverified Codex workspace")?;
        let shares = self.shares.read().await;
        let ledger = &shares.quota_cycle_ledger;
        let mut operations = Vec::new();
        if let Some(source) = ledger
            .sources
            .get(&identity)
            .filter(|s| s.fence.identity_generation == account.auth_identity_generation)
        {
            for op in ledger.operations.values().filter(|op| {
                op.source_ref == source.source_ref
                    && op.fence.identity_generation == source.fence.identity_generation
            }) {
                operations.push(json!({"operationId":op.operation_id,"createdAtMs":op.created_at_ms,"status":op.status,
                    "receiptRecognized":receipt_for(op).is_some_and(|r|r.status()==ResetCreditStatus::Confirmed && r.redeem_request_id==op.request_id)}));
            }
        }
        operations.sort_by_key(|row| std::cmp::Reverse(row["createdAtMs"].as_i64()));
        Ok(json!({"operations":operations}))
    }

    pub(crate) async fn reconcile_reset_operation(
        self: &Arc<Self>,
        account_id: &str,
        operation_id: String,
        requested: Option<i64>,
        offset: usize,
        decision: Option<(String, String, String)>,
    ) -> anyhow::Result<Value> {
        let _workspace = self.codex_workspace_rebind_transactions.lock().await;
        if decision.is_some() {
            self.recover_pending_codex_workspace_rebind_transaction("Reset reconciliation")?;
            self.verify_reset_restore_fence().await?;
        }
        let _quota = self.share_quota_mutations.lock().await;
        let config = self.config_snapshot().await;
        let dir = self.config_dir.clone();
        let accounts = self.accounts.read().await;
        let account = accounts
            .find_for_provider(ProviderType::CodexOAuth, Some(account_id))
            .context("Codex account not found")?;
        let identity =
            codex_credit_identity(account, &accounts).context("unverified Codex workspace")?;
        let generation = account.auth_identity_generation;
        drop(accounts);
        let _usage = self.usage_persistence.gate.lock().await;
        let resolve = move |shares: &ShareStore| -> anyhow::Result<ResetCreditOperation> {
            let ledger = &shares.quota_cycle_ledger;
            let op = ledger
                .operations
                .get(&operation_id)
                .context("reset operation not found")?;
            anyhow::ensure!(
                ledger
                    .sources
                    .get(&identity)
                    .is_some_and(|s| s.source_ref == op.source_ref
                        && s.fence.identity_generation == generation)
                    && op.fence.identity_generation == generation,
                "reset identity changed"
            );
            Ok(op.clone())
        };
        let applying = decision.is_some();
        if let Some((expected, note, actor)) = decision {
            let current = self.shares.read().await;
            let previous = resolve(&current)?;
            if previous.status == ResetCreditStatus::Confirmed {
                let audit = receipt_for(&previous)
                    .and_then(|r| r.evidence.reconciliation)
                    .context("operation already confirmed")?;
                anyhow::ensure!(
                    audit["fingerprint"].as_str() == Some(&expected)
                        && audit["effectiveAtMs"].as_i64() == requested,
                    "conflicting reconciliation replay"
                );
                return Ok(audit);
            }
            drop(current);
            anyhow::ensure!(!self.quota_usage_is_degraded(), "QUOTA_LEDGER_UNAVAILABLE");
            anyhow::ensure!(
                requested.is_some() && !note.trim().is_empty() && note.len() <= 1024,
                "a boundary and reconciliation evidence are required"
            );
            let for_commit = resolve.clone();
            let commit_config = config.clone();
            let commit_dir = dir.clone();
            let result = self
                .try_commit_reviewed_shares(
                    None,
                    move |shares, usage, checks| -> anyhow::Result<Value> {
                        let op = for_commit(shares)?;
                        let mut receipt = receipt_for(&op).context("no stored receipt")?;
                        let now = now_ms_i64();
                        let input = ReviewInput {
                            selected_at_ms: requested,
                            offset: 0,
                            now_ms: now,
                        };
                        let checked =
                            review(shares, usage, &commit_config, &commit_dir, &op, input)?;
                        if checked.fingerprint != expected {
                            return Err(QuotaPreviewConflict(checked.response).into());
                        }
                        anyhow::ensure!(
                            checked.applicable,
                            "insufficient evidence for reconciliation"
                        );
                        let audit = json!({
                            "operationId": op.operation_id,
                            "effectiveAtMs": checked.effective,
                            "fingerprint": expected,
                            "basis": "operatorReconciliation",
                            "evidence": note,
                            "actor": actor,
                            "appliedAtMs": now,
                            "usageWatermark": usage.quota_ledger.watermark,
                            "disputedRecords": checked.response["requestCount"],
                            "userDifferences": checked.response["rows"],
                        });
                        *checks = checked.reviewed_values;
                        receipt.evidence.reconciliation = Some(audit.clone());
                        persist_credit_outcome(
                            shares,
                            usage,
                            &op,
                            ResetCreditStatus::Confirmed,
                            Some(&receipt),
                            Some(checked.effective),
                            now,
                        )
                        .map_err(anyhow::Error::msg)?;
                        Ok(audit)
                    },
                )
                .await;
            match result {
                Err(error) if error.is::<value_ledger::RedemptionUsageChanged>() => {}
                other => return other?,
            }
        }
        anyhow::ensure!(!self.quota_usage_is_degraded(), "QUOTA_LEDGER_UNAVAILABLE");
        let shares = self.shares.read().await.clone();
        let preview = self
            .query_usage(move |usage| {
                let op = resolve(&shares)?;
                Ok(review(
                    &shares,
                    usage,
                    &config,
                    &dir,
                    &op,
                    ReviewInput {
                        selected_at_ms: requested,
                        offset,
                        now_ms: now_ms_i64(),
                    },
                )?
                .response)
            })
            .await?;
        if applying {
            return Err(QuotaPreviewConflict(preview).into());
        }
        Ok(preview)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::usage::{
        quota_ledger::QuotaAttribution,
        store::{TokenUsage, UsageLog, UsageModelMetadata},
    };
    use crate::repository::server_sqlite as sqlite;

    #[test]
    fn historical_voucher_reports_exact_338946_token_difference_in_json_and_sqlite() {
        let dir = std::env::temp_dir().join(format!("tokenswitch-reset-review-{}", opaque_id()));
        std::fs::create_dir(&dir).unwrap();
        let mut shares = ShareStore::default();
        let ledger = &mut shares.quota_cycle_ledger;
        let fence = QuotaSourceFence::default();
        let source = ledger
            .register_source(
                "verified".into(),
                "codex_oauth".into(),
                "shared_weekly".into(),
                fence.clone(),
            )
            .unwrap();
        let initial = 1_795_503_600_000;
        let created = initial + 4 * 86_400_000 + 332_776;
        let inferred = created + 284_224;
        let now = inferred + 3 * 3_600_000;
        let observation = |end, at| QuotaWindowObservation {
            bucket_id: "shared_weekly".into(),
            starts_at_ms: None,
            ends_at_ms: end,
            duration_ms: Some(CODEX_WEEK_MS),
            observed_at_ms: at,
            basis: QuotaTimeBasis::DerivedFromWindow,
        };
        ledger
            .observe(
                &source,
                &fence,
                &observation(initial + CODEX_WEEK_MS, created - 60_000),
            )
            .unwrap();
        ledger
            .observe(&source, &fence, &observation(inferred + CODEX_WEEK_MS, now))
            .unwrap();
        let op=ResetCreditOperation {operation_id:"original".into(),request_id:"request".into(),source_ref:source.clone(),
            fence,status:ResetCreditStatus::Unknown,created_at_ms:created,confirmed_at_ms:None,credit_fingerprint:"fp".into(),
            result:Some(json!({"code":"reset","windows_reset":1,"credit_id":"","redeem_request_id":"request","available_count":0,"remaining_credits":[]}).to_string())};
        ledger.begin_redeem(op.clone()).unwrap();
        let mut usage = UsageStore::default();
        usage.quota_ledger.begin_collection(&source, created - 1000);
        let make = |id: &str, at: i64, tokens: u64| {
            let mut log = UsageLog::new(
                AppKind::Codex,
                "p".into(),
                "p".into(),
                ProviderType::CodexOAuth,
                200,
                1,
                UsageModelMetadata::default(),
                TokenUsage {
                    total_tokens: Some(tokens),
                    ..Default::default()
                },
            );
            log.request_id = id.into();
            log.started_at_ms = at as u128;
            log.created_at_ms = now as u128;
            log.share_id = Some("share".into());
            log.user_email = Some("user@example.com".into());
            log.quota_attribution = Some(QuotaAttribution {
                source_ref: source.clone(),
                source_epoch: 1,
                bucket_id: "shared_weekly".into(),
                started_at_ms: at,
            });
            log
        };
        let disputed = make("disputed", created + 254_545, 338_945);
        usage.push(disputed.clone());
        let mut corrected = disputed.clone();
        corrected.usage_revision += 1;
        corrected.total_tokens = Some(338_946);
        usage.push(corrected.clone());
        usage.push(make("at-boundary", inferred, 7));
        sqlite::refresh_shadow(
            &dir,
            sqlite::ShadowImportInput {
                providers: &ProviderStore::default(),
                accounts: &AccountStore::default(),
                shares: &shares,
                usage: &usage,
            },
        )
        .unwrap();
        sqlite::activate_authority(&dir).unwrap();
        let sqlite_usage = UsageStore {
            quota_ledger: sqlite::runtime_quota(&dir).unwrap(),
            ..Default::default()
        };
        let config = ServerConfig::empty();
        let check = |usage: &UsageStore, t| {
            let input = ReviewInput {
                selected_at_ms: Some(t),
                offset: 0,
                now_ms: now,
            };
            review(&shares, usage, &config, &dir, &op, input).unwrap()
        };
        let mut prints = Vec::new();
        for data in [&usage, &sqlite_usage] {
            let early = check(data, created);
            let late = check(data, inferred);
            assert!(early.applicable && late.applicable);
            assert_ne!(early.fingerprint, late.fingerprint);
            assert_eq!(early.response["rows"][0]["disputedTokens"], 338946);
            assert_eq!(early.response["rows"][0]["candidates"][0]["tokens"], 338953);
            assert_eq!(late.response["rows"][0]["candidates"][1]["tokens"], 7);
            assert_eq!(early.response["rows"][0]["selectedDisputedTokens"], 338_946);
            assert_eq!(late.response["rows"][0]["selectedDisputedTokens"], 0);
            assert_eq!(early.response["requests"][0]["newWindow"], true);
            assert_eq!(late.response["requests"][0]["newWindow"], false);
            prints.push(late.fingerprint);
        }
        assert_eq!(prints[0], prints[1]);
        usage.push(make("undisputed", inferred + 1, 5));
        assert_eq!(prints[0], check(&usage, inferred).fingerprint);
        corrected.usage_revision += 1;
        corrected.total_tokens = Some(1);
        usage.push(corrected);
        assert_ne!(prints[0], check(&usage, inferred).fingerprint);
        let receipt = receipt_for(&op).unwrap();
        persist_credit_outcome(
            &mut shares,
            &usage,
            &op,
            ResetCreditStatus::Confirmed,
            Some(&receipt),
            Some(inferred),
            now,
        )
        .unwrap();
        let cycle = shares
            .quota_cycle_ledger
            .source(&source)
            .unwrap()
            .cycle
            .as_ref()
            .unwrap();
        assert_eq!(
            (cycle.cycle_sequence, cycle.starts_at_ms, cycle.ends_at_ms),
            (2, inferred, Some(inferred + CODEX_WEEK_MS))
        );
        shares.quota_cycle_ledger.validate().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
