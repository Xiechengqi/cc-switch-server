import { parseGrantPreview, type GrantPreviewInput, type GrantCapabilityEdit } from "../grant-capability-preview";
import { parseCapabilityPreview } from "@/lib/share-capabilities";
import type { ShareOperation, ShareCapabilityPolicy, CapabilityConsent } from "@/lib/share-capabilities";
import { invokeCommand, readToken } from "@/lib/runtime";
import { readRouterAccessToken } from "@/lib/routerAuth";
import {
  normalizeShareRecord,
  normalizeShareRecords,
} from "@/utils/shareRecordNormalize";

/** Wire representation of one provider binding per supported app. */
export type ShareBindings = Partial<
  Record<"claude" | "codex" | "gemini", string>
>;

export type BundleSharePreflight = {
  details?: unknown;
  bundleId: string;
  bundleRevision: number;
  enabledApps: Array<keyof ShareBindings>;
  canShare: boolean;
  reason?: "source_unverifiable" | "credential_mismatch" | "endpoint_mismatch" | "auth_mismatch" | "no_enabled_apps" | "resolution_failed";
  message?: string;
};

export type ShareTokenPeriod =
  "lifetime" | "day" | "week" | "sevenDays" | "calendarMonth" | "thirtyDays" | "accountReset";

export type AccountQuotaCycle = {
  streamIncarnation: string; sourceRef: string; sourceEpoch: number; bucketId: string;
  cycleId: string; cycleSequence: number; cycleRevision: number;
  startsAtMs: number; endsAtMs?: number | null; observedAtMs: number; eventId: string;
  basis: "upstreamWindow" | "derivedFromWindow" | "knownNaturalBoundary" | "publicAnnouncement" | "redeemConfirmation";
};
export type AccountResetCapability = {
  support: "supported" | "conditional" | "unsupported";
  syncStatus: "ready" | "initializing" | "stale" | "error" | "needsReconcile";
  reason?: string | null; minimumContractVersion: number;
};
export type AccountResetPreview = {
  diagnostics?: { coverageFromMs?: number | null; lastObservedAtMs?: number | null; pendingRequests?: number | null; ledgerError: boolean; boundaryNeedsReconcile: boolean; capacityLimited: boolean; readAtMs: number };
  ledgerHealth?: { revisionCount: number; capacityWarning: boolean; admissionLimit: number; retentionPolicy: string };
  shareId: string; configRevision: number; accountQuotaCycle?: AccountQuotaCycle;
  accountResetCapability: AccountResetCapability; complete: boolean; usageWatermark: number;
  defaultTokenPeriod: ShareTokenPeriod;
  rows: Array<{ email: string; currentTokens?: number | null; expectedTokens?: number | null;
    tokenLimit?: number | null; wouldExceed?: boolean | null; reason?: string | null }>;
};

export type ShareUserPolicy = {
  allowedOperations?: ShareOperation[];
  parallelLimit?: number;
  tokenLimit?: number;
  valueQuota?: {limitUsdMicros:string;tariffPolicyId:"api-equivalent-v1" | "api-equivalent-v2";unpricedUsage?:"zero"|"reject"};
  tokenPeriod: ShareTokenPeriod;
  tokenPeriodAnchorAtMs?: number;
  expiresAt?: number;
};

export type ShareUserUsageBucket = {
  startedAtMs: number;
  tokensUsed: number;
  requestsCount: number;
};

export type ShareAnchoredUsageBucket = ShareUserUsageBucket & {
  period: Extract<ShareTokenPeriod, "sevenDays" | "thirtyDays">;
  anchorAtMs: number;
};

export type ShareUserUsage = {
  lifetime: ShareUserUsageBucket;
  day: ShareUserUsageBucket;
  week: ShareUserUsageBucket;
  calendarMonth: ShareUserUsageBucket;
  anchored?: ShareAnchoredUsageBucket;
};

/** Server-owned baseline captured when an operator reconciles a Provider reset. */
export type ShareUserUsageRebase = {
  period: ShareTokenPeriod;
  anchorAtMs?: number;
  windowStartsAtMs?: number;
  windowEndsAtMs?: number;
  targetTokens: number;
  observedTokensAtRebase: number;
  observedRequestsAtRebase: number;
  usageWatermark: number;
  appliedAtMs: number;
  /** Verified admin identity that applied the baseline, when attributable. */
  appliedBy?: string;
  source: "manual" | "providerReset";
};

/**
 * Server-derived quota view for one grant's current window.  Read-only: the
 * Server recomputes it from Usage history on every rebuild, and a client that
 * re-derived it would disagree the moment the rebase arithmetic changes.
 */
export type ShareUserQuotaView = {
  usageWatermark?: number;
  period: ShareTokenPeriod;
  anchorAtMs?: number;
  /** Inclusive window start; absent for `lifetime`. */
  windowStartsAtMs?: number;
  /** Exclusive window end; absent for `lifetime`. */
  windowEndsAtMs?: number;
  /** What the limit is checked against. */
  effectiveTokensUsed: number;
  /** What the Usage history alone reports for this window. */
  observedTokensUsed: number;
  /** `effective - observed`; negative when a baseline was set below history. */
  manualOffsetTokens: number;
  observedRequestsCount: number;
  /** False once the rebase's window has rolled over. */
  rebaseApplies: boolean;
};

export type ShareUserUsageEdit = {
  expectedAccountCycle?: AccountQuotaCycle;
  action: "set" | "clear";
  /** Final effective token count desired at save time. */
  targetTokens?: number;
  expectedGrantRevision?: number;
  period?: ShareTokenPeriod;
  anchorAtMs?: number;
  source?: "manual" | "providerReset";
};

export type ShareUserUsageEditMap = Record<string, ShareUserUsageEdit>;

/**
 * Share-total consumed-token correction.  The Share total counter has no
 * window and is never rebuilt from Usage history, so this is a direct set
 * rather than the per-user rebase record.
 */
export type ShareTotalUsageEdit = {
  action: "set" | "clear";
  /** Required for `set`; `clear` means zero. */
  tokensUsed?: number;
};

export type ShareUserQuotaConversion = { credential: string; targetUsedPicos?: string; targetUsedTokens?: number; reason?: string };
export type ShareUserGrant = {
  reconfirmOperations?: ShareOperation[];
  quotaConversionId?: string;
  /** Local draft only; the save builder emits an explicit conversion input. */
  quotaUnitConversion?: ShareUserQuotaConversion;
  quotaUnitConversionPolicy?: string;
  valueMetering?: {quotaPolicyEpoch:string;valueMeteredFromMs:number;effectiveFromMs:number;pricingRevision:string};
  pendingValueQuota?: {policy:ShareUserPolicy;effectiveFromMs:number;retainAccess:boolean};
  /**
   * Client-side only: `valueQuota`, `pendingValueQuota` or `valueMetering`
   * could not be read and is kept exactly as received. Such a grant is shown
   * read-only and must not be re-sent as an edited policy.
   */
  valueQuotaMalformed?: boolean;
  accountQuotaCycle?: AccountQuotaCycle;
  accountResetCapability?: AccountResetCapability;
  accountUsageBaseline?: { sourceRef: string; cycleId: string; targetTokens: number;
    usageWatermark: number; appliedAtMs: number; appliedBy?: string | null };
  email: string;
  role: "owner" | "shareto";
  active: boolean;
  policy: ShareUserPolicy;
  usage?: ShareUserUsage;
  usageRebase?: ShareUserUsageRebase;
  usageQuota?: ShareUserQuotaView;
  createdAtMs?: number;
  updatedAtMs?: number;
  revokedAtMs?: number;
  revision?: number;
  manager?: "owner" | "manual" | "routerShareMarket";
  entitlementId?: string;
};

export type ShareUserGrantMap = Record<string, ShareUserGrant>;

export interface ShareRecord {
  grantCapabilityPolicy?: boolean;
  id: string;
  capacityPoolId: string;
  name: string;
  ownerEmail: string;
  description?: string | null;
  freeAccess: boolean;
  /** One to three entries, with at most one provider per app. */
  bindings: ShareBindings;
  apiKey: string;
  settingsConfig?: string | null;
  tokenLimit: number;
  parallelLimit: number;
  tokensUsed: number;
  requestsCount: number;
  expiresAt: string;
  shareSlug?: string | null;
  subdomain?: string | null;
  tunnelUrl?: string | null;
  status: string;
  autoStart: boolean;
  createdAt: string;
  lastUsedAt?: string | null;
  configRevision: number;
  routerSyncedRevision: number;
  descriptorGeneration: number;
  descriptorFingerprint?: string | null;
  routerSyncedDescriptorGeneration: number;
  routerSyncedDescriptorFingerprint?: string | null;
  routerLastSyncError?: string | null;
  allowPersonalCredits: boolean;
  autoConsumeBankedReset: boolean;
  bankedResetExpiryLeadMinutes: number;
  previousResponseCacheEnabled: boolean;
  capabilityPolicy?: ShareCapabilityPolicy;
  capabilityConsent?: CapabilityConsent;
  grokMediaPolicy?: GrokMediaPolicy;
  userGrants: ShareUserGrantMap;
}

export interface GrokMediaPolicy {
  imageGenerationEnabled: boolean;
  imageEditEnabled: boolean;
  videoGenerationEnabled: boolean;
}

export interface CreateShareParams {
  id?: string;
  expectedConfigRevision?: number;
  bindings: ShareBindings;
  description?: string;
  freeAccess: boolean;
  tokenLimit: number;
  parallelLimit: number;
  expiresAt: number;
  subdomain?: string;
  allowPersonalCredits?: boolean;
  autoConsumeBankedReset?: boolean;
  bankedResetExpiryLeadMinutes?: number;
  previousResponseCacheEnabled?: boolean;
  capabilityPolicy?: ShareCapabilityPolicy;
  capabilityConsent?: CapabilityConsent;
  grokMediaPolicy?: GrokMediaPolicy;
  userGrants?: ShareUserGrantMap;
}

export interface ShareReuseCandidate {
  shareId: string;
  shareName: string;
  subdomain?: string | null;
  apps: Array<keyof ShareBindings>;
  configRevision: number;
}

export interface ShareBindingMutationParams {
  shareId: string;
  app: keyof ShareBindings;
  providerId: string;
  expectedConfigRevision: number;
}

export interface RemoveShareBindingResult {
  ok: boolean;
  deletedShare: boolean;
  share?: ShareRecord | null;
}

export const SHARE_APP_TYPES: ReadonlyArray<keyof ShareBindings> = [
  "claude",
  "codex",
  "gemini",
];

/** Return every app bound to this Share. */
export function shareSupportedApps(
  share: Pick<ShareRecord, "bindings"> | null | undefined,
): Array<keyof ShareBindings> {
  if (!share) return [];
  return SHARE_APP_TYPES.filter((app) => {
    const pid = share.bindings?.[app];
    return typeof pid === "string" && pid.length > 0;
  });
}

/**
 * The first app in stable protocol order, used only for compact UI fallbacks.
 */
export function sharePrimaryApp(
  share: Pick<ShareRecord, "bindings"> | null | undefined,
): keyof ShareBindings | null {
  return shareSupportedApps(share)[0] ?? null;
}

/** 主 app 的 provider id（与 sharePrimaryApp 对应）。 */
export function sharePrimaryProviderId(
  share: Pick<ShareRecord, "bindings"> | null | undefined,
): string | null {
  const app = sharePrimaryApp(share);
  return app ? (share?.bindings?.[app] ?? null) : null;
}

/** Complete settings payload saved atomically from a Provider edit page. */
export interface SaveProviderShareParams {
  expectedAccountCycle?: AccountQuotaCycle;
  shareId: string;
  expectedConfigRevision: number;
  subdomain: string;
  description?: string;
  freeAccess: boolean;
  tokenLimit: number;
  parallelLimit: number;
  expiresAt: string;
  allowPersonalCredits: boolean;
  autoConsumeBankedReset: boolean;
  bankedResetExpiryLeadMinutes: number;
  previousResponseCacheEnabled: boolean;
  grokMediaPolicy?: GrokMediaPolicy;
  userGrants: ShareUserGrantMap;
  userUsageEdits?: ShareUserUsageEditMap;
  shareUsageEdit?: ShareTotalUsageEdit;
}

/** Bundle-scoped Share payload; enabled Surface bindings are derived by the Server. */
export interface SaveProviderBundleShareParams {
  grantCapabilityEdits?: Record<string, GrantCapabilityEdit>;
  capabilityConsent?: CapabilityConsent;
  expectedAccountCycle?: AccountQuotaCycle;
  userGrantEdits?: Record<string, { expectedRevision: number; policy: ShareUserPolicy | null }>;
  bundleId: string;
  shareId?: string;
  expectedConfigRevision?: number;
  enabled: boolean;
  subdomain: string;
  description?: string;
  freeAccess: boolean;
  tokenLimit: number;
  parallelLimit: number;
  expiresAt: string;
  allowPersonalCredits: boolean;
  autoConsumeBankedReset: boolean;
  bankedResetExpiryLeadMinutes: number;
  previousResponseCacheEnabled: boolean;
  grokMediaPolicy?: GrokMediaPolicy;
  userGrants?: ShareUserGrantMap;
  userUsageEdits?: ShareUserUsageEditMap;
  userValueUsageInitializations?: ShareUserValueUsageInitializationMap;
  userQuotaConversions?: Record<string, ShareUserQuotaConversion>;
  valueUsageOperationId?: string;
  shareUsageEdit?: ShareTotalUsageEdit;
}

export type ShareUserValueUsageInitializationMap = Record<string, {targetPicos: string; windowId: string; reason: string}>;

export interface UpdateShareTokenLimitParams {
  shareId: string;
  tokenLimit: number;
}

export interface UpdateShareParallelLimitParams {
  shareId: string;
  parallelLimit: number;
}

export interface UpdateShareSubdomainParams {
  shareId: string;
  subdomain: string;
}

export interface UpdateShareDescriptionParams {
  shareId: string;
  description?: string;
}

export interface UpdateShareExpirationParams {
  shareId: string;
  expiresAt: string;
}

export interface TunnelInfo {
  tunnelUrl: string;
  subdomain: string;
  remotePort: number;
  healthy: boolean;
  status?: string;
  kind?: string;
  generation?: number;
  desiredGeneration?: number;
  transportState?: string | null;
  startReason?: string | null;
}

export interface ShareTunnelStatus {
  info?: TunnelInfo | null;
  lastError?: string | null;
  tunnelStatus?: string | null;
  blockedReasonCode?: string | null;
  recoveryRequired?: boolean;
  requiresOwnerLogin: boolean;
}

export interface TunnelConfig {
  domain: string;
}

export interface ConnectInfo {
  tunnelUrl: string;
  subdomain: string;
}

export interface ClientTunnelConfig {
  ownerEmail: string;
  subdomain: string;
  enabled: boolean;
  autoStart: boolean;
  tunnelUrl?: string | null;
  expectedUrl?: string | null;
}

export interface ClientTunnelState {
  config: ClientTunnelConfig;
  status: ShareTunnelStatus;
}

export interface ClientTunnelUpdateParams {
  subdomain: string;
  enabled: boolean;
  autoStart: boolean;
}

export type ShareHealthLevel = "healthy" | "warning" | "unhealthy";

export interface ShareHealthLink {
  status: ShareHealthLevel;
  domain?: string;
  registered?: boolean;
  lastHeartbeatMs?: number | null;
  lastError?: string | null;
  subdomain?: string;
  claimStatus?: "unclaimed" | "claimed" | "conflict" | "error" | string;
  connectivityStatus?: "disconnected" | "connecting" | "connected" | string;
  expectedUrl?: string | null;
  activeUrl?: string | null;
  tunnelUrl?: string | null;
}

export interface ShareHealthItem {
  id: string;
  name: string;
  status: ShareHealthLevel;
  shareStatus: string;
  enabled: boolean;
  routerLastSyncError?: string | null;
  routerLastSyncedAtMs?: number | null;
  tunnelStatus?: string | null;
  tunnelError?: string | null;
}

export interface ShareHealthStatus {
  overall: ShareHealthLevel;
  issueCount: number;
  shareIssueCount: number;
  router: ShareHealthLink;
  clientTunnel: ShareHealthLink;
  shares: ShareHealthItem[];
}

async function getShareHealthStatus(): Promise<ShareHealthStatus> {
  return invokeCommand<ShareHealthStatus>("get_share_health_status");
}

async function invokeShareRecord(
  command: string,
  args: Record<string, unknown>,
): Promise<ShareRecord> {
  const raw = await invokeCommand<unknown>(command, args);
  const normalized = normalizeShareRecord(raw);
  if (!normalized) {
    throw new Error("Invalid share response");
  }
  return normalized;
}

async function create(params: CreateShareParams): Promise<ShareRecord> {
  return invokeShareRecord("create_share", { params });
}

async function listReuseCandidates(
  app: keyof ShareBindings,
  providerId: string,
): Promise<ShareReuseCandidate[]> {
  const response = await invokeCommand<{
    ok: boolean;
    candidates: ShareReuseCandidate[];
  }>("list_share_reuse_candidates", { app, providerId });
  return response.candidates ?? [];
}

async function addBinding(
  params: ShareBindingMutationParams,
): Promise<ShareRecord> {
  return invokeShareRecord("add_share_binding", { params });
}

async function removeBinding(
  params: ShareBindingMutationParams,
): Promise<RemoveShareBindingResult> {
  const response = await invokeCommand<RemoveShareBindingResult>(
    "remove_share_binding",
    { params },
  );
  return {
    ...response,
    share: response.share ? normalizeShareRecord(response.share) : null,
  };
}

async function remove(shareId: string): Promise<void> {
  return invokeCommand("delete_share", { shareId });
}

async function pause(shareId: string): Promise<void> {
  return invokeCommand("pause_share", { shareId });
}

async function resume(shareId: string): Promise<void> {
  return invokeCommand("resume_share", { shareId });
}

async function enable(shareId: string): Promise<ShareRecord> {
  return invokeShareRecord("enable_share", { shareId });
}

async function disable(shareId: string): Promise<void> {
  return invokeCommand("disable_share", { shareId });
}

async function resetUsage(shareId: string): Promise<ShareRecord> {
  return invokeShareRecord("reset_share_usage", { shareId });
}

async function updateTokenLimit(
  params: UpdateShareTokenLimitParams,
): Promise<ShareRecord> {
  return invokeShareRecord("update_share_token_limit", { params });
}

async function updateParallelLimit(
  params: UpdateShareParallelLimitParams,
): Promise<ShareRecord> {
  return invokeShareRecord("update_share_parallel_limit", { params });
}

async function updateSubdomain(
  params: UpdateShareSubdomainParams,
): Promise<ShareRecord> {
  return invokeShareRecord("update_share_subdomain", { params });
}

async function updateDescription(
  params: UpdateShareDescriptionParams,
): Promise<ShareRecord> {
  return invokeShareRecord("update_share_description", { params });
}

async function updateExpiration(
  params: UpdateShareExpirationParams,
): Promise<ShareRecord> {
  return invokeShareRecord("update_share_expiration", { params });
}

async function saveProviderShare(
  params: SaveProviderShareParams,
): Promise<ShareRecord> {
  return invokeShareRecord("save_provider_share", { params });
}

async function saveProviderBundleShare(
  params: SaveProviderBundleShareParams,
): Promise<ShareRecord | undefined> {
  const raw = await invokeCommand<unknown>("save_provider_bundle_share", {
    params,
  });
  if (raw == null) return undefined;
  const normalized = normalizeShareRecord(raw);
  if (!normalized) throw new Error("Invalid Provider Bundle Share response");
  return normalized;
}

export interface ImportSharesResult {
  imported: number;
  skippedExisting: string[];
  skippedProviderMissing: string[];
}

async function exportAll(): Promise<ShareRecord[]> {
  const raw = await invokeCommand<unknown>("export_all_shares");
  return normalizeShareRecords(raw);
}

async function importMany(shares: ShareRecord[]): Promise<ImportSharesResult> {
  return invokeCommand<ImportSharesResult>("import_shares", { shares });
}

async function list(): Promise<ShareRecord[]> {
  const raw = await invokeCommand<unknown>("list_shares");
  return normalizeShareRecords(raw);
}

async function getDetail(shareId: string): Promise<ShareRecord | null> {
  const raw = await invokeCommand<unknown>("get_share_detail", { shareId });
  return normalizeShareRecord(raw);
}

async function startTunnel(shareId: string): Promise<ShareRecord> {
  return invokeShareRecord("start_share_tunnel", { shareId });
}

async function stopTunnel(shareId: string): Promise<void> {
  return invokeCommand("stop_share_tunnel", { shareId });
}

async function getTunnelStatus(shareId: string): Promise<ShareTunnelStatus> {
  const raw = await invokeCommand<
    ShareTunnelStatus & {
      runtimeStatus?: {
        tunnelUrl?: string | null;
        subdomain?: string | null;
        remotePort?: number | null;
        status?: string | null;
        lastError?: string | null;
        blockedReasonCode?: string | null;
      } | null;
    }
  >("get_tunnel_status", { shareId });
  return normalizeShareTunnelStatus(raw);
}

function normalizeShareTunnelStatus(
  raw: ShareTunnelStatus & {
    runtimeStatus?: {
      tunnelUrl?: string | null;
      subdomain?: string | null;
      remotePort?: number | null;
      status?: string | null;
      lastError?: string | null;
      blockedReasonCode?: string | null;
    } | null;
  },
): ShareTunnelStatus {
  if (raw.info) {
    return {
      ...raw,
      info: raw.info,
      lastError: raw.lastError ?? null,
      requiresOwnerLogin: raw.requiresOwnerLogin ?? false,
    };
  }
  const runtime = raw.runtimeStatus;
  if (runtime?.tunnelUrl) {
    const status = runtime.status?.trim().toLowerCase() ?? "";
    return {
      ...raw,
      info: {
        tunnelUrl: runtime.tunnelUrl,
        subdomain: runtime.subdomain?.trim() || "",
        remotePort: runtime.remotePort ?? 0,
        healthy:
          status === "connected" ||
          status === "running" ||
          status === "active" ||
          status === "renewing" ||
          status === "renewal_retrying",
      },
      lastError: raw.lastError ?? runtime.lastError ?? null,
      tunnelStatus: raw.tunnelStatus ?? runtime.status,
      blockedReasonCode: raw.blockedReasonCode ?? runtime.blockedReasonCode,
      recoveryRequired: raw.recoveryRequired ?? runtime.status === "blocked",
      requiresOwnerLogin: raw.requiresOwnerLogin ?? false,
    };
  }
  return {
    ...raw,
    info: null,
    lastError: raw.lastError ?? runtime?.lastError ?? null,
    tunnelStatus: raw.tunnelStatus ?? runtime?.status,
    blockedReasonCode: raw.blockedReasonCode ?? runtime?.blockedReasonCode,
    recoveryRequired: raw.recoveryRequired ?? runtime?.status === "blocked",
    requiresOwnerLogin: raw.requiresOwnerLogin ?? false,
  };
}

async function getConnectInfo(shareId: string): Promise<ConnectInfo> {
  return invokeCommand<ConnectInfo>("get_share_connect_info", { shareId });
}

async function configureTunnel(config: TunnelConfig): Promise<void> {
  return invokeCommand("configure_tunnel", { config });
}

async function getClientTunnel(): Promise<ClientTunnelState> {
  return invokeCommand<ClientTunnelState>("get_client_tunnel");
}

async function checkClientTunnelSubdomain(
  subdomain: string,
): Promise<{ ok: boolean; available: boolean; reason?: string | null }> {
  return invokeCommand("check_client_tunnel_subdomain", { subdomain });
}

async function suggestClientTunnelSubdomain(): Promise<{
  subdomain: string;
  available: boolean;
  checked: boolean;
  attempts: number;
}> {
  return invokeCommand("suggest_client_tunnel_subdomain");
}

async function suggestShareSlug(): Promise<{
  subdomain: string;
  available: boolean;
  checked: boolean;
  attempts: number;
}> {
  return invokeCommand("suggest_share_slug");
}

async function checkRouterReachable(): Promise<{ reachable: boolean }> {
  return invokeCommand("check_router_reachable");
}

async function claimClientTunnel(
  params: ClientTunnelUpdateParams,
): Promise<ClientTunnelState> {
  return invokeCommand<ClientTunnelState>("claim_client_tunnel", { params });
}

async function updateClientTunnel(
  params: ClientTunnelUpdateParams,
): Promise<ClientTunnelState> {
  return invokeCommand<ClientTunnelState>("update_client_tunnel", { params });
}

async function startClientTunnel(): Promise<TunnelInfo> {
  return invokeCommand<TunnelInfo>("start_client_tunnel");
}

async function stopClientTunnel(): Promise<void> {
  return invokeCommand("stop_client_tunnel");
}

async function getClientTunnelStatus(): Promise<ShareTunnelStatus> {
  return invokeCommand<ShareTunnelStatus>("get_client_tunnel_status");
}

export interface RequestMeteringEvidence {
  requestId: string;
  attempt: number;
  chargeMode: "debited" | "estimate" | "none" | "unknown";
  model?: string | null;
  operations: ShareOperation[];
  meteringStatus: string;
  settledPicos?: string | null;
  pendingRiskPicos?: string | null;
  pricingRevision?: string | null;
  unpricedReason?: string | null;
  estimated?: boolean | null;
  dimensions: { dimension: string; quantity: number; amountPicos?: string | null; pricing: string }[];
}

export const shareApi = {
  requestMetering: async (shareId: string, requestId: string, signal?: AbortSignal) => {
    const token = readToken();
    const router = readRouterAccessToken();
    const response = await invokeCommand<{ shareId: string; requestId: string; rows: RequestMeteringEvidence[] }>(
      "preview_share_capabilities", { shareId, requestId }, { signal, cache: "no-store" },
    );
    if (token !== readToken() || router !== readRouterAccessToken()) throw new DOMException("Sign-in session changed", "AbortError");
    if (response?.shareId !== shareId || response.requestId !== requestId || !Array.isArray(response.rows)
      || response.rows.length > 100 || response.rows.some(row => !row || row.requestId !== requestId || !Number.isInteger(row.attempt)
        || !["debited", "estimate", "none", "unknown"].includes(row.chargeMode) || !Array.isArray(row.operations) || !Array.isArray(row.dimensions))) {
      throw new Error("Invalid request metering response");
    }
    return response.rows;
  },
  previewGrantCapabilities: async (shareId: string, input: GrantPreviewInput, signal?: AbortSignal) => {
    const token = readToken();
    const router = readRouterAccessToken();
    const result = await invokeCommand<unknown>("preview_share_capabilities", { shareId, ...input }, { signal, cache: "no-store" });
    if (token !== readToken() || router !== readRouterAccessToken()) throw new DOMException("Sign-in session changed", "AbortError");
    return parseGrantPreview(result, shareId, input);
  },
  previewCapabilities: async (shareId:string, input:unknown, signal?:AbortSignal) => {
    const token=readToken(),router=readRouterAccessToken();
    const result=await invokeCommand<import("../share-capabilities").CapabilityPreview>("preview_share_capabilities",{shareId,...input as object},{signal,cache:"no-store"});
    if(token!==readToken()||router!==readRouterAccessToken())throw new DOMException("Sign-in session changed","AbortError");
    return parseCapabilityPreview(result,shareId,input);
  },
  preflightProviderBundleShare: (bundleId: string) =>
    invokeCommand<BundleSharePreflight>("get_provider_bundle_share_preflight", { bundleId }, { cache: "no-store" }),
  editValueUsage: async (shareId:string,expectedConfigRevision:number,edits:Record<string,import("../share-value-quota").ValueUsageEdit>) => {
    const session = readToken(), router = readRouterAccessToken();
    const result = await invokeCommand<{items:import("../share-value-quota").ValueStatus[]}>("edit_share_value_quota_usage",{shareId,expectedConfigRevision,edits});
    if (session !== readToken() || router !== readRouterAccessToken()) throw new DOMException("The signed-in user changed", "AbortError");
    return result;
  },
  prepareQuotaHistory: (shareId: string, expectedConfigRevision: number, emails: string[], signal?: AbortSignal) =>
    invokeCommand<{items: {email: string; preparation: {state: "preparing" | "complete"; processed: number}}[]}>("prepare_share_quota_history", {shareId, expectedConfigRevision, emails}, {signal, cache: "no-store"}),
  previewValueQuota: (shareId:string,expectedConfigRevision:number,policies?:Record<string,ShareUserPolicy>,signal?:AbortSignal) =>
    invokeCommand<import("../share-value-quota").ValuePreview>("preview_share_value_quota",{shareId,expectedConfigRevision,policies},{signal,cache:"no-store"}),
  valueQuotaStatus: (shareId:string) => invokeCommand<{items:import("../share-value-quota").ValueStatus[];diagnostics?:import("../share-value-quota").ValueDiagnostics}>("get_share_value_quota_status",{shareId}),
  accountResetDetails: (shareId: string, expectedConfigRevision: number) =>
    invokeCommand<AccountResetPreview>("get_share_account_reset_details", { shareId, expectedConfigRevision }),
  previewAccountReset: (shareId: string, expectedConfigRevision: number, policies?: Record<string, ShareUserPolicy>) =>
    invokeCommand<AccountResetPreview>("preview_share_account_reset", { shareId, expectedConfigRevision, policies }),
  create,
  listReuseCandidates,
  addBinding,
  removeBinding,
  delete: remove,
  pause,
  resume,
  enable,
  disable,
  resetUsage,
  updateTokenLimit,
  updateParallelLimit,
  updateSubdomain,
  updateDescription,
  updateExpiration,
  saveProviderShare,
  saveProviderBundleShare,
  exportAll,
  importMany,
  list,
  getDetail,
  startTunnel,
  stopTunnel,
  getTunnelStatus,
  getConnectInfo,
  configureTunnel,
  getClientTunnel,
  claimClientTunnel,
  checkClientTunnelSubdomain,
  checkRouterReachable,
  suggestClientTunnelSubdomain,
  suggestShareSlug,
  updateClientTunnel,
  startClientTunnel,
  stopClientTunnel,
  getClientTunnelStatus,
  getShareHealthStatus,
};

export const createShare = create;
export const deleteShare = remove;
export const listShares = list;
export const getShareDetail = getDetail;
export const startShareTunnel = startTunnel;
export const stopShareTunnel = stopTunnel;
export const getShareConnectInfo = getConnectInfo;
