import { invokeCommand } from "@/lib/runtime";

export interface CodexBankedResetCredit {
  id: string;
  idAvailable?: boolean;
  status?: string | null;
  grantedAt?: string | number | null;
  expiresAt?: string | number | null;
  title?: string | null;
  description?: string | null;
  profileUserId?: string | null;
  profileImageUrl?: string | null;
  resetType?: string | null;
}

export interface CodexBankedResetStatus {
  enabled?: boolean;
  readOnly?: boolean;
  workspaceId?: string | null;
  availableCount?: number | null;
  credits: CodexBankedResetCredit[];
  countSource?: string | null;
  detailsSource?: string | null;
  countFetchedAt?: string | number | null;
  detailsFetchedAt?: string | number | null;
  detailsAvailable?: boolean;
  detailsStale?: boolean;
  detailsError?: string | null;
  nextExpiresAt?: string | number | null;
  queriedAt?: string | number | null;
  source?: string | null;
}

export interface CodexBankedResetConsumeResult {
  operationId?: string;
  quotaRefreshPending?: boolean;
  operationStatus?: "confirmed" | "rejected" | "unknown";
  sharedWeeklyConfirmed?: boolean;
  code?: string | null;
  creditId: string;
  redeemRequestId: string;
  availableCount?: number | null;
  remainingCredits: unknown[];
}

export interface CodexBankedResetTarget {
  accountId?: string | null;
  providerId?: string | null;
  expectedRevision?: number | null;
}

export async function getCodexBankedResetStatus(
  target: CodexBankedResetTarget,
  force = false,
): Promise<CodexBankedResetStatus> {
  return invokeCommand<CodexBankedResetStatus>("codex_banked_reset_status", {
    accountId: target.accountId || null,
    providerId: target.providerId || null,
    expectedRevision: target.expectedRevision ?? null,
    force,
  });
}

export async function consumeCodexBankedReset(
  target: CodexBankedResetTarget,
  creditId?: string | null,
  operationId?: string,
): Promise<CodexBankedResetConsumeResult> {
  return invokeCommand<CodexBankedResetConsumeResult>(
    "codex_banked_reset_consume",
    {
      accountId: target.accountId || null,
      providerId: target.providerId || null,
      expectedRevision: target.expectedRevision ?? null,
      creditId: creditId?.trim() || null,
      operationId: operationId ?? (creditId?.trim() ? undefined : crypto.randomUUID()),
    },
  );
}

export interface ResetOperationSummary {
  operationId: string;
  createdAtMs: number;
  status: "unknown" | "dispatched" | "intentDurable" | "rejected" | "confirmed";
  receiptRecognized: boolean;
}

export interface ResetBoundaryReview extends ResetOperationSummary {
  receivedAtMs: number | null;
  upstreamEffectiveAtMs: number | null;
  inferredStartMs: number | null;
  selectedAtMs: number;
  coverageFromMs: number | null;
  usageWatermark: number;
  complete: boolean;
  canApply: boolean;
  fingerprint: string;
  requestCount: number | null;
  offset: number;
  rows: {
    shareId: string;
    email: string;
    currentPeriod: string | null;
    currentTokens: number | null;
    disputedTokens: number | null;
    selectedDisputedTokens: number | null;
    selectedDisputedValue: { observedPicos?: string; pendingRiskPicos?: string; status: string } | null;
    baseline: { targetTokens: number; cycleId: string; usageWatermark: number } | null;
    ordinaryBaseline: { targetTokens: number; period: string; usageWatermark: number } | null;
    disputedValue: { observedPicos?: string; pendingRiskPicos?: string; status: string } | null;
    candidates: { startsAtMs: number; tokens: number | null; requests: number | null }[];
  }[];
  requests: { requestId: string; shareId: string; email: string; startedAtMs: number; tokens: number; newWindow: boolean }[];
}

export function parseResetBoundaryUtc(input: string): number {
  const match = /^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d{1,3}))?Z$/.exec(input.trim());
  if (!match) return NaN;
  const normalized = match[1] + "." + (match[2] ?? "").padEnd(3, "0") + "Z";
  const ms = Date.parse(normalized);
  return Number.isFinite(ms) && new Date(ms).toISOString() === normalized ? ms : NaN;
}

type StoredBoundary = {
  received_at_ms?: number;
  effective_at_ms?: number;
  reconciliation?: {
    actor: string; evidence: string; effectiveAtMs: number; appliedAtMs: number; usageWatermark: number;
    userDifferences: ResetBoundaryReview["rows"];
  };
};

export const codexBankedResetApi = {
  getReceipt: (operationId: string) =>
    invokeCommand<{ receipt?: StoredBoundary | null }>("get_codex_banked_reset_operation", { operationId }),
  listOperations: (target: CodexBankedResetTarget) =>
    invokeCommand<{ operations: ResetOperationSummary[] }>("preview_codex_reset_reconciliation", { ...target }),
  reviewBoundary: (target: CodexBankedResetTarget, operationId: string, effectiveAtMs: number | null, offset: number) =>
    invokeCommand<ResetBoundaryReview>("preview_codex_reset_reconciliation", { ...target, operationId, effectiveAtMs, offset }),
  applyBoundary: (target: CodexBankedResetTarget, operationId: string, effectiveAtMs: number, fingerprint: string, evidence: string) =>
    invokeCommand<{ effectiveAtMs: number; actor: string }>("apply_codex_reset_reconciliation", { ...target, operationId, effectiveAtMs, fingerprint, evidence }),
  getCodexBankedResetStatus,
  consumeCodexBankedReset,
};
