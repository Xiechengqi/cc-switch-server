-- Existing attempts keep the settlement contract under which they started.
ALTER TABLE value_quota_attempts ADD COLUMN settlement_version INTEGER NOT NULL DEFAULT 1 CHECK(settlement_version IN (1,2));
ALTER TABLE value_quota_attempts ADD COLUMN evidence_due_ms INTEGER CHECK(evidence_due_ms >= 0);
CREATE INDEX value_quota_evidence_due_idx ON value_quota_attempts(evidence_due_ms)
 WHERE evidence_due_ms IS NOT NULL AND metering_status='pending';
CREATE INDEX value_quota_scope_evidence_due_idx ON value_quota_attempts(scope,evidence_due_ms)
 WHERE evidence_due_ms IS NOT NULL AND metering_status='pending';
CREATE TABLE value_quota_legacy_credits (
    preview_digest TEXT PRIMARY KEY,
    scope TEXT NOT NULL,
    window_id TEXT NOT NULL,
    receipt_json TEXT NOT NULL CHECK(json_valid(receipt_json))
) STRICT;
CREATE TABLE value_quota_receipt_corrections (
    request_id TEXT NOT NULL, attempt_id TEXT NOT NULL,
    old_digest TEXT, new_digest TEXT NOT NULL,
    before_picos TEXT NOT NULL, after_picos TEXT NOT NULL,
    from_revision INTEGER NOT NULL, to_revision INTEGER NOT NULL, recorded_at_ms INTEGER NOT NULL,
    PRIMARY KEY(request_id,attempt_id,new_digest)
) STRICT;
