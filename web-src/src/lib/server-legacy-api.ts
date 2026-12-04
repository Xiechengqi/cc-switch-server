import { invokeCommand, jsonFetch } from "@/lib/runtime";

export type AppKind = "claude" | "codex" | "gemini";

export interface Provider {
  id: string;
  name: string;
  settingsConfig?: Record<string, unknown>;
  category?: string | null;
  meta?: ProviderMeta | null;
  [key: string]: unknown;
}

export interface ProviderMeta {
  apiFormat?: string | null;
  providerType?: string | null;
  codexImageToolStripPolicy?: "never" | "on-error" | "always" | null;
  authBinding?: {
    source?: string | null;
    authProvider?: string | null;
    accountId?: string | null;
    authIdentityGeneration?: number | null;
  } | null;
  [key: string]: unknown;
}

export interface StoredProvider {
  app: AppKind;
  provider: Provider;
  providerType: string;
  providerTypeId: string;
}

export interface ProviderDefaults {
  baseUrl: string;
  apiFormat: string;
  model: string;
  key: string;
  awsRegion?: string | null;
}

export interface ProviderMatrixEntry {
  app: AppKind;
  providerType: string;
  providerTypeId: string;
  label: string;
  defaults: ProviderDefaults;
  templateEnv: string[];
  uiVisible: boolean;
  visibility: "ui" | "diagnostic_only";
  credentialMode: string;
  accountSupported: boolean;
  directConfigSupported: boolean;
  managedAccountRecommended: boolean;
  apiKeyUrl?: string | null;
  websiteUrl?: string | null;
  note: string;
}

export interface ProviderMatrix {
  ok: boolean;
  apps: AppKind[];
  entries: ProviderMatrixEntry[];
  summary: {
    uiVisibleEntries: number;
    diagnosticOnlyEntries: number;
  };
}

export interface ProviderPresetSummary {
  name: string;
  profileId?: string | null;
  profileSchemaRevision?: number | null;
  providerType?: string | null;
  apiFormat?: string | null;
  baseUrl?: string | null;
}

export interface ProviderSortUpdate {
  id: string;
  sortIndex: number;
}

export type ProviderPresetsByApp = Record<AppKind, ProviderPresetSummary[]>;

export interface ProviderHealth {
  providerId: string;
  app: AppKind;
  requests: number;
  successes: number;
  failures: number;
  successRate?: number | null;
  avgLatencyMs?: number | null;
  lastStatusCode?: number | null;
  lastRequestAtMs?: number | null;
  healthy: boolean;
  reason?: string | null;
}

export interface AccountRecord {
  id: string;
  providerType: string;
  authIdentityGeneration?: number;
  tokenRefreshGeneration?: number;
  email?: string | null;
  tokenType?: string | null;
  scopes?: string[];
  hasAccessToken: boolean;
  hasRefreshToken: boolean;
  credentialCapability?: "refreshable_oauth" | "access_only_setup_token";
  hasIdToken: boolean;
  hasApiKey: boolean;
  hasExtraHeaders: boolean;
  hasProfile: boolean;
  hasRaw: boolean;
  subscriptionLevel?: string | null;
  entitlementStatus?: string | null;
  quotaPercent?: number | null;
  quota?: AccountQuota | null;
  quotaRefreshedAt?: number | null;
  quotaNextRefreshAt?: number | null;
  expiresAt?: number | null;
  hasRefreshError: boolean;
  refreshConsecutiveFailures?: number;
  needsRelogin?: boolean;
  capabilityEvidence?: AccountCapabilityProjection[];
}

export type AccountCapabilityState =
  | "supported"
  | "unsupported"
  | "unknown"
  | "stale";

export type AccountCapabilityFreshness =
  | "fresh"
  | "unknown"
  | "stale"
  | "superseded";

export interface AccountCapabilityEvidenceProjection {
  state: AccountCapabilityState;
  freshness: AccountCapabilityFreshness;
  source: string;
  reason?: string | null;
  observedAtMs?: number | null;
  expiresAtMs?: number | null;
  evidenceAuthIdentityGeneration?: number | null;
}

export interface AccountCapabilityProjection {
  capability: string;
  rail: string;
  state: AccountCapabilityState;
  authIdentityGeneration: number;
  dimensions: Record<string, AccountCapabilityEvidenceProjection>;
}

export interface AccountQuota {
  success?: boolean;
  credentialMessage?: string | null;
  tiers?: AccountQuotaTier[];
  extraUsage?: unknown;
  [key: string]: unknown;
}

export interface AccountQuotaTier {
  name: string;
  utilization?: number | null;
  used?: number | null;
  limit?: number | null;
  unit?: string | null;
  resetsAt?: number | null;
  scope?: "account" | "model_family" | null;
  capacityPool?: string | null;
  modelFamily?: string | null;
  relativeWeeklyCapacity?: number | null;
  source?: string | null;
}

export interface AccountManagerCapability {
  providerType: string;
  manager: string;
  managerKind: AccountManagerKind;
  support: string;
  status: string;
  blockingReason?: string | null;
  loginFlows: AccountLoginFlowCapability[];
  supportsStartLogin: boolean;
  supportsCallback: boolean;
  supportsRefresh: boolean;
  supportsQuota: boolean;
  supportsRefreshPlan: boolean;
  supportsCachedQuota: boolean;
  supportsLiveQuotaRefresh: boolean;
  supportsCheckin?: boolean;
  refreshCapability: AccountRefreshCapability;
  quotaCapability: AccountQuotaCapability;
  inferenceBindingSupported: boolean;
  credentialOwnership: AccountCredentialOwnership;
  deprecatedForInference: boolean;
  migrationTarget?: "provider" | null;
  supportsImport: boolean;
  supportsDelete: boolean;
  serverNativeStage?: string | null;
  profileStrategy?: string | null;
  quotaStrategy?: string | null;
  subscriptionExpiryCapability:
    | "automatic"
    | "automatic_or_manual"
    | "manual_required"
    | "research_pending"
    | "not_applicable";
}

export type AccountManagerKind =
  | "native_oauth"
  | "import_only"
  | "static_credential";

export type AccountRefreshCapability =
  | "oauth_request"
  | "provider_dynamic"
  | "unavailable";

export type AccountQuotaCapability =
  | "live_refresh"
  | "imported_snapshot"
  | "cached_only"
  | "unavailable";

export type AccountCredentialOwnership =
  | "managed_account"
  | "provider"
  | "metadata_only";

type AccountManagerCapabilityWire = Omit<
  AccountManagerCapability,
  | "managerKind"
  | "supportsCachedQuota"
  | "supportsLiveQuotaRefresh"
  | "refreshCapability"
  | "quotaCapability"
  | "inferenceBindingSupported"
  | "credentialOwnership"
  | "deprecatedForInference"
  | "migrationTarget"
> &
  Partial<
    Pick<
      AccountManagerCapability,
      | "managerKind"
      | "supportsCachedQuota"
      | "supportsLiveQuotaRefresh"
      | "refreshCapability"
      | "quotaCapability"
      | "inferenceBindingSupported"
      | "credentialOwnership"
      | "deprecatedForInference"
      | "migrationTarget"
    >
  >;

export interface AccountCapabilitiesResponse {
  ok: boolean;
  capabilities: AccountManagerCapabilityWire[];
}

export interface AccountLoginFlowCapability {
  kind: "browser_oauth" | "web_paste" | "device_code" | "cli_manual_callback";
  supportsCallback: boolean;
  supportsPoll: boolean;
  supportsCancel: boolean;
}

const LEGACY_MANAGED_ACCOUNT_PROVIDER_TYPES = new Set([
  "claude_oauth",
  "codex_oauth",
  "grok_oauth",
  "gemini_cli",
  "github_copilot",
  "deepseek_account",
  "kiro_oauth",
  "amazon_q_oauth",
  "cursor_oauth",
  "antigravity_oauth",
  "agy_oauth",
]);

const LEGACY_LIVE_QUOTA_PROVIDER_TYPES = new Set([
  "claude_oauth",
  "codex_oauth",
  "grok_oauth",
  "gemini_cli",
  "kiro_oauth",
  "amazon_q_oauth",
  "antigravity_oauth",
  "agy_oauth",
  "ollama_cloud",
]);

const LEGACY_IMPORTED_QUOTA_PROVIDER_TYPES = new Set([
  "github_copilot",
  "cursor_oauth",
  "cursor_apikey",
]);

export function normalizeAccountManagerCapability(
  wire: AccountManagerCapabilityWire,
): AccountManagerCapability {
  const credentialOwnership =
    wire.credentialOwnership ??
    (LEGACY_MANAGED_ACCOUNT_PROVIDER_TYPES.has(wire.providerType)
      ? "managed_account"
      : "metadata_only");
  const managerKind =
    wire.managerKind ??
    (wire.providerType === "deepseek_account"
      ? "import_only"
      : credentialOwnership === "managed_account"
        ? "native_oauth"
        : "static_credential");
  const refreshCapability =
    wire.refreshCapability ??
    (wire.supportsRefresh
      ? wire.providerType === "kiro_oauth"
        ? "provider_dynamic"
        : "oauth_request"
      : "unavailable");
  const quotaCapability =
    wire.quotaCapability ??
    (LEGACY_LIVE_QUOTA_PROVIDER_TYPES.has(wire.providerType)
      ? "live_refresh"
      : LEGACY_IMPORTED_QUOTA_PROVIDER_TYPES.has(wire.providerType)
        ? "imported_snapshot"
        : wire.supportsQuota
          ? "cached_only"
          : "unavailable");
  const deprecatedForInference =
    wire.deprecatedForInference ?? credentialOwnership === "metadata_only";

  return {
    ...wire,
    managerKind,
    supportsCachedQuota:
      wire.supportsCachedQuota ?? quotaCapability !== "unavailable",
    supportsLiveQuotaRefresh:
      wire.supportsLiveQuotaRefresh ?? quotaCapability === "live_refresh",
    refreshCapability,
    quotaCapability,
    inferenceBindingSupported:
      wire.inferenceBindingSupported ??
      (credentialOwnership === "managed_account" && !deprecatedForInference),
    credentialOwnership,
    deprecatedForInference,
    migrationTarget:
      wire.migrationTarget ?? (deprecatedForInference ? "provider" : null),
  };
}

export function normalizeAccountCapabilitiesResponse(
  response: AccountCapabilitiesResponse,
): AccountManagerCapability[] {
  if (!response.ok || !Array.isArray(response.capabilities)) {
    throw new Error("account capability response is invalid");
  }
  return response.capabilities.map(normalizeAccountManagerCapability);
}

export async function loadAccountCapabilities(): Promise<
  AccountManagerCapability[]
> {
  const response = await invokeCommand<AccountCapabilitiesResponse>(
    "get_account_capabilities",
    undefined,
    { cache: "no-store" },
  );
  return normalizeAccountCapabilitiesResponse(response);
}

export interface AccountImportTemplate {
  providerType: string;
  credentialKind: string;
  requiredFields: string[];
  optionalFields: string[];
  profileHints: string[];
  rawHints: string[];
  notes: string;
}

export interface UpsertAccountInput {
  id?: string;
  providerType: string;
  email?: string;
  accessToken?: string;
  refreshToken?: string;
  idToken?: string;
  tokenType?: string;
  apiKey?: string;
  extraHeaders?: Record<string, string>;
  scopes?: string[];
  profile?: unknown;
  raw?: unknown;
  subscriptionLevel?: string;
  quotaPercent?: number;
  quota?: AccountQuota;
  quotaRefreshedAt?: number;
  quotaNextRefreshAt?: number;
  expiresAt?: number;
  lastRefreshError?: string;
}

export interface OAuthHttpRequest {
  method: string;
  url: string;
  headers: Array<[string, string]>;
  body: unknown;
  bodyFormat: string;
}

export interface OAuthLoginStart {
  providerType: string;
  method: string;
  sessionId: string;
  state: string;
  authorizeUrl: string;
  redirectUri?: string | null;
  codeChallenge: string;
  codeChallengeMethod: string;
  flow: string;
  status: string;
  serverNativeStage: string;
  expiresAtMs: number;
  tokenExchangeEnabled: boolean;
  message: string;
}

export interface OAuthLoginFinish {
  providerType: string;
  method: string;
  sessionId: string;
  state: string;
  flow: string;
  status: string;
  tokenExchangeEnabled: boolean;
  tokenRequest?: OAuthHttpRequest | null;
  accountImportHint?: unknown;
  message: string;
}

export interface AccountLoginAccountSummary {
  id: string;
  providerType: string;
  authIdentityGeneration: number;
  tokenRefreshGeneration: number;
  email?: string | null;
  subscriptionLevel?: string | null;
  entitlementStatus?: string | null;
  expiresAt?: number | null;
  hasAccessToken: boolean;
  hasRefreshToken: boolean;
  credentialCapability?: "refreshable_oauth" | "access_only_setup_token";
  scopes: string[];
}

export interface AccountRefreshPlanResponse {
  ok: boolean;
  accountId: string;
  providerType: string;
  refreshRequired: boolean;
  serverNativeStage?: string | null;
  quotaStrategy?: string | null;
  refreshRequest?: OAuthHttpRequest | null;
  profileRequest?: OAuthHttpRequest | null;
  message: string;
}

export interface AccountQuotaResponse {
  ok: boolean;
  quota?: AccountQuota | null;
  account?: AccountRecord | null;
  refreshed: boolean;
  message?: string | null;
  nextRefreshAt?: number | null;
}

export interface AccountDeviceCodeResponse {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  verificationUriComplete?: string | null;
  expiresIn: number;
  interval: number;
  githubDomain?: string;
  region?: string;
  startUrl?: string;
}

export interface AccountDevicePollResponse {
  ok: boolean;
  pending: boolean;
  message: string;
  retryAfterSecs?: number | null;
  account?: AccountLoginAccountSummary | null;
}

export interface ShareBinding {
  app: AppKind;
  providerId: string;
  providerType: string;
}

export interface ShareRecord {
  id: string;
  capacityPoolId?: string;
  ownerEmail?: string | null;
  app: AppKind;
  providerId: string;
  providerType: string;
  displayName?: string | null;
  enabled: boolean;
  status: string;
  subscriptionLevel?: string | null;
  accountEmail?: string | null;
  quotaPercent?: number | null;
  tunnelSubdomain?: string | null;
  tokenLimit?: number | null;
  parallelLimit?: number | null;
  tokensUsed: number;
  requestsCount: number;
  createdAtMs?: number | null;
  createdAt?: number | string | null;
  created_at_ms?: number | string | null;
  created_at?: number | string | null;
  expiresAt?: number | null;
  freeAccess?: boolean;
  allowPersonalCredits?: boolean;
  autoConsumeBankedReset?: boolean;
  bankedResetExpiryLeadMinutes?: number;
  previousResponseCacheEnabled?: boolean;
  autoStart: boolean;
  description?: string | null;
  bindings?: ShareBinding[];
  bindingHistory?: unknown[];
  runtimeSnapshot?: unknown;
  lastError?: string | null;
  routerLastSyncedAtMs?: number | null;
  routerLastSyncError?: string | null;
  routerUrl?: string | null;
  userGrants?: import("@/lib/api/share").ShareUserGrantMap;
}

export interface UpsertShareInput {
  id?: string;
  capacityPoolId?: string;
  ownerEmail?: string;
  app: AppKind;
  providerId: string;
  providerType: string;
  displayName?: string | null;
  enabled?: boolean;
  status?: string;
  subscriptionLevel?: string | null;
  accountEmail?: string | null;
  quotaPercent?: number | null;
  tunnelSubdomain?: string | null;
  tokenLimit?: number;
  parallelLimit?: number;
  expiresAt?: number;
  freeAccess?: boolean;
  allowPersonalCredits?: boolean;
  autoConsumeBankedReset?: boolean;
  bankedResetExpiryLeadMinutes?: number;
  previousResponseCacheEnabled?: boolean;
  autoStart?: boolean;
  description?: string | null;
  bindings?: ShareBinding[];
  runtimeSnapshot?: unknown;
  userGrants?: import("@/lib/api/share").ShareUserGrantMap;
}

export interface ShareConnectInfo {
  ok: boolean;
  shareId: string;
  tunnelUrl: string;
  subdomain: string;
  routerDomain: string;
  snippets: Array<{
    app: AppKind;
    title: string;
    env: Record<string, string>;
  }>;
  note: string;
}

export interface RouterShareEditPullResponse {
  ok: boolean;
  summary: unknown;
}

export interface UsageRollup {
  requests: number;
  successes: number;
  failures: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheCreationTokens: number;
  totalTokens: number;
}

export interface UsageTrendPoint {
  startMs: number;
  endMs: number;
  rollup: UsageRollup;
  avgDurationMs?: number | null;
  avgFirstTokenMs?: number | null;
  lastRequestAtMs?: number | null;
}

export interface UsageLog {
  requestId: string;
  app: AppKind;
  providerId: string;
  providerName: string;
  providerType: string;
  model?: string | null;
  requestAgent?: string | null;
  sessionId?: string | null;
  requestedModel?: string | null;
  actualModel?: string | null;
  actualModelSource?: string | null;
  reportedModel?: string | null;
  reportedModelSource?: string | null;
  reportedModelMismatch?: boolean | null;
  reportedModelConflict?: boolean | null;
  requestedReasoningEffort?: string | null;
  effectiveReasoningEffort?: string | null;
  clientServiceTier?: string | null;
  effectiveServiceTier?: string | null;
  serviceTierDecision?: string | null;
  statusCode: number;
  durationMs: number;
  firstTokenMs?: number | null;
  rawInputTokens?: number | null;
  inputTokens?: number | null;
  outputTokens?: number | null;
  cacheReadTokens?: number | null;
  cacheCreationTokens?: number | null;
  totalTokens?: number | null;
  imageCount?: number | null;
  imageBytes?: number | null;
  imageFormat?: string | null;
  imageWidth?: number | null;
  imageHeight?: number | null;
  imageSize?: string | null;
  shareId?: string | null;
  shareName?: string | null;
  userEmail?: string | null;
  dataSource?: string | null;
  isHealthCheck: boolean;
  isStreaming: boolean;
  streamStatus?: string | null;
  usageState?:
    | "pending"
    | "observed"
    | "missing"
    | "parse_error"
    | "interrupted"
    | string;
  usageRevision?: number;
  userCountry?: string | null;
  userCountryIso3?: string | null;
  routerLastSyncedAtMs?: number | null;
  routerLastSyncError?: string | null;
  routerSyncAttemptCount?: number;
  createdAtMs: number;
}

export interface UsageStatsFilter {
  limit?: number;
  fromMs?: number;
  toMs?: number;
  windowMs?: number;
  app?: AppKind;
  providerId?: string;
  shareId?: string;
  userEmail?: string;
  sessionId?: string;
  dataSource?: string;
  isHealthCheck?: boolean;
  streamStatus?: string;
}

export interface ProviderUsageStats {
  app: AppKind;
  providerId: string;
  providerName: string;
  providerType: string;
  rollup: UsageRollup;
  avgDurationMs?: number | null;
  avgFirstTokenMs?: number | null;
  lastRequestAtMs?: number | null;
}

export interface ModelUsageStats {
  app: AppKind;
  model: string;
  requestedModel?: string | null;
  actualModel?: string | null;
  actualModelSource?: string | null;
  rollup: UsageRollup;
  avgDurationMs?: number | null;
  avgFirstTokenMs?: number | null;
  lastRequestAtMs?: number | null;
}

export interface ProviderLimitShareStatus {
  shareId: string;
  shareName: string;
  status: string;
  enabled: boolean;
  tokenLimit?: number | null;
  tokensUsed: number;
  parallelLimit?: number | null;
  expiresAt?: number | null;
  tokenExceeded: boolean;
  expired: boolean;
  blocked: boolean;
  warnings: string[];
}

export interface ProviderLimitStatus {
  app: AppKind;
  providerId: string;
  providerName: string;
  providerType: string;
  accountId?: string | null;
  accountEmail?: string | null;
  accountQuotaPercent?: number | null;
  accountQuotaRefreshedAt?: number | null;
  accountLastRefreshError?: string | null;
  shares: ProviderLimitShareStatus[];
  warnings: string[];
  blocked: boolean;
}

export interface ConfigSnapshot {
  ownerEmail?: string | null;
  routerUrl?: string | null;
  clientTunnelSubdomain?: string | null;
}

export interface RouterConfigView {
  url?: string | null;
  apiBase?: string | null;
  domain?: string | null;
  region?: string | null;
  sshHost?: string | null;
  sshUser?: string | null;
  custom: boolean;
  installationId?: string | null;
  publicKey?: string | null;
  controlSecretPresent: boolean;
  lastRegisterError?: string | null;
  lastRegisteredAtMs?: number | null;
}

export interface UpdateRouterConfigInput {
  url?: string;
  apiBase?: string;
  domain?: string;
  region?: string;
  sshHost?: string;
  sshUser?: string;
  custom?: boolean;
}

export interface TunnelRuntimeStatus {
  key: string;
  kind: string;
  status: string;
  tunnelUrl?: string | null;
  subdomain?: string | null;
  leaseId?: string | null;
  connectionId?: string | null;
  leaseExpiresAt?: string | null;
  remotePort?: number | null;
  lastError?: string | null;
  blockedReasonCode?: string | null;
  connectedAtMs?: number | null;
  generation: number;
  desiredGeneration: number;
  transportState?: string | null;
  startReason?: string | null;
  specId?: string | null;
  updatedAtMs: number;
}

export interface ClientTunnelResponse {
  ok: boolean;
  tunnelSubdomain?: string | null;
  tunnelStatus?: string | null;
  lastHeartbeatMs?: number | null;
  runtimeStatus?: TunnelRuntimeStatus | null;
}

export interface RouterStatusResponse {
  ok: boolean;
  registered: boolean;
  lastError?: string | null;
  lastHeartbeatMs?: number | null;
  pendingRequestLogSync: number;
  connectivity: RouterConnectivity;
}

export interface RouterConnectivity {
  initialized: boolean;
  routerConfigurationReady: boolean;
  localReady: boolean;
  registered: boolean;
  heartbeatOnline: boolean;
  clientTunnelOnline: boolean;
  phase: string;
  recoveryRequired: boolean;
  reasonCode?: string | null;
  tunnelStatus?: string | null;
  tunnelUpdatedAtMs?: number | null;
  lastTunnelError?: string | null;
}

export interface ShareSyncDiagnostic {
  shareId: string;
  shareName: string;
  status: string;
  enabled: boolean;
  routerLastSyncedAtMs?: number | null;
  routerLastSyncError?: string | null;
  routerUrl?: string | null;
}

export interface RouterDiagnosticsResponse extends RouterStatusResponse {
  router: RouterConfigView;
  tunnels: TunnelRuntimeStatus[];
  shareSync: ShareSyncDiagnostic[];
}

export interface BackupFile {
  fileName: string;
  sizeBytes: number;
}

export interface BackupManifest {
  id: string;
  createdAtMs: number;
  reason?: string | null;
  files: BackupFile[];
}

export interface BackupRestoreResult {
  restored: BackupManifest;
  preRestore?: BackupManifest | null;
}

export interface EmailCodeRequestResponse {
  ok: boolean;
  cooldownSecs: number;
  maskedDestination: string;
}

export interface LoginResponse {
  ok: boolean;
  token: string;
  tokenType: string;
}

export interface SettingsPageData {
  config: ConfigSnapshot;
  router: RouterConfigView;
  tunnel: ClientTunnelResponse;
  routerStatus: RouterStatusResponse;
  diagnostics: RouterDiagnosticsResponse;
  backups: BackupManifest[];
  buildInfo: BuildInfo;
}

export interface BuildInfo {
  name: string;
  version: string;
  versionLine: string;
  commitId: string;
  commitShort: string;
  commitMessage: string;
  commitTime: string;
  buildTime: string;
  target: string;
  profile: string;
  rustcVersion: string;
  dirty: boolean;
}

export interface RuntimeVersionInfo extends BuildInfo {
  processId: number;
  processInstanceId: string;
}

export interface AdminVersionInfo extends BuildInfo {
  binaryPath: string;
  rollbackPath: string;
  rollbackAvailable: boolean;
  processId: number;
  processInstanceId: string;
  uptimeSecs: number;
  restartPending: boolean;
  upgradeCapable: boolean;
  service: {
    manager: "systemd" | "openrc" | "nohup";
    active: boolean;
    unitName?: string | null;
    activeState?: string | null;
    unitFileState?: string | null;
  };
  latest: {
    binaryUrl: string;
    available: boolean;
    commitId?: string | null;
    commitShort?: string | null;
    updateAvailable?: boolean;
    etag?: string | null;
    contentLength?: number | null;
    error?: string | null;
  };
}

const ADMIN_VERSION_CACHE_KEY = "tokenswitch_admin_version_info_v1";

interface AdminVersionInfoCacheEntry {
  cachedAt: number;
  info: AdminVersionInfo;
}

export function readAdminVersionInfoCache(): AdminVersionInfo | null {
  if (typeof window === "undefined") {
    return null;
  }
  try {
    const raw = window.localStorage.getItem(ADMIN_VERSION_CACHE_KEY);
    if (!raw) {
      return null;
    }
    const parsed = JSON.parse(raw) as AdminVersionInfoCacheEntry;
    if (!parsed?.info?.commitId || !parsed.info.processInstanceId) {
      return null;
    }
    return parsed.info;
  } catch {
    return null;
  }
}

export function writeAdminVersionInfoCache(info: AdminVersionInfo): void {
  if (typeof window === "undefined") {
    return;
  }
  try {
    const entry: AdminVersionInfoCacheEntry = {
      cachedAt: Date.now(),
      info,
    };
    window.localStorage.setItem(ADMIN_VERSION_CACHE_KEY, JSON.stringify(entry));
  } catch {
    // ignore quota / private mode errors
  }
}

export function clearAdminVersionInfoCache(): void {
  if (typeof window === "undefined") {
    return;
  }
  try {
    window.localStorage.removeItem(ADMIN_VERSION_CACHE_KEY);
  } catch {
    // ignore
  }
}

export interface ProviderTestResult {
  ok: boolean;
  providerId: string;
  app: AppKind;
  providerType: string;
  adapter: string;
  support: "native" | "genericFallback" | "planned" | string;
  endpoint: string;
  model: string;
  stream: boolean;
  headerNames: string[];
  networkChecked: boolean;
  networkStatusCode?: number | null;
  networkLatencyMs?: number | null;
  networkStreamCompleted?: boolean | null;
  networkError?: string | null;
  reconciliation?: {
    readOnly: boolean;
    bindingStatusBefore:
      | "current"
      | "missing_binding"
      | "missing_account"
      | "provider_type_mismatch"
      | "stale_identity";
    bindingStatusAfter:
      | "current"
      | "missing_binding"
      | "missing_account"
      | "provider_type_mismatch"
      | "stale_identity";
    plannedCredentialAction: "none" | "refresh" | "relogin";
    plannedCredentialReason: string;
    remainingCredentialAction: "none" | "refresh" | "relogin";
    remainingCredentialReason: string;
    expectedAuthIdentityGeneration?: number | null;
    observedAuthIdentityGenerationBefore?: number | null;
    observedAuthIdentityGenerationAfter?: number | null;
    tokenRefreshGenerationBefore?: number | null;
    tokenRefreshGenerationAfter?: number | null;
    refreshPerformed: boolean;
    identityStable: boolean;
    endpointPolicyStatus:
      | "expected"
      | "configured_override_ignored"
      | "unexpected_runtime_endpoint";
    responsesEndpointStatus:
      | "not_checked"
      | "supported"
      | "unsupported"
      | "inconclusive";
    modelStatus:
      | "not_checked"
      | "supported"
      | "unsupported"
      | "inconclusive";
    capabilityEvidence?: AccountCapabilityProjection | null;
  };
  message: string;
}

export interface FetchModelsResult {
  ok: boolean;
  providerId: string;
  app: AppKind;
  providerType: string;
  url: string;
  merged: boolean;
  mergedCount: number;
  models: Array<{ id: string; upstreamModel: string; displayName?: string | null }>;
  provider?: StoredProvider;
}

export async function loadBuildInfo(): Promise<BuildInfo> {
  return invokeCommand<BuildInfo>("get_build_info");
}

export async function loadRuntimeVersionInfo(): Promise<RuntimeVersionInfo> {
  return invokeCommand<RuntimeVersionInfo>("get_build_info");
}

export async function loadAdminRuntimeVersionInfo(): Promise<AdminVersionInfo> {
  return invokeCommand<AdminVersionInfo>("get_admin_version_info", {
    checkRemote: false,
  });
}

export async function loadAdminVersionInfo(): Promise<AdminVersionInfo> {
  return invokeCommand<AdminVersionInfo>("get_admin_version_info", {
    checkRemote: true,
  });
}

export async function restartServerService(): Promise<void> {
  await invokeCommand<{ ok: boolean }>("restart_server_service");
}

export async function rollbackServerService(): Promise<void> {
  await invokeCommand<{ ok: boolean }>("rollback_server_service");
}

/**
 * Waits (up to `maxAttempts` seconds) for a different Server process to
 * answer, then reloads the page. False when the old process is still there.
 */
export async function pollReplacementAndReload(
  previous: { processId: number; processInstanceId: string },
  maxAttempts = 60,
): Promise<boolean> {
  for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
    await new Promise((resolve) => window.setTimeout(resolve, 1000));
    try {
      const runtime = await loadRuntimeVersionInfo();
      if (
        (runtime.processInstanceId &&
          runtime.processInstanceId !== previous.processInstanceId) ||
        (runtime.processId > 0 &&
          previous.processId > 0 &&
          runtime.processId !== previous.processId)
      ) {
        window.location.reload();
        return true;
      }
    } catch {
      // service may be restarting
    }
  }
  return false;
}

/** Which store the Server reads and writes as the source of truth. */
export type ServerStoreAuthorityState =
  | "legacy"
  | "shadow_verified"
  | "prepared"
  | "committed";

/** An owner's request to commit SQLite at the next Server start. */
export interface ServerStoreActivationRequest {
  status: "pending" | "failed";
  requestedAtMs: number;
  requestedBy: string;
  failedAtMs: number | null;
  error: string | null;
}

export interface ServerStoreAuthority {
  authority: ServerStoreAuthorityState;
  committedAtMs: number | null;
  legacyBackupDir: string | null;
  /** Shadow DB matches the current legacy files; null when committed or no shadow. */
  shadowCurrent: boolean | null;
  shadowError: string | null;
  activationRequest: ServerStoreActivationRequest | null;
  restartStrategy: "systemd" | "openrc" | "standalone";
  counts: {
    providers: number;
    accounts: number;
    shares: number;
    usageRecords: number;
  };
}

export async function loadServerStoreAuthority(): Promise<ServerStoreAuthority> {
  return invokeCommand<ServerStoreAuthority>("get_server_store_authority");
}

/**
 * Asks the Server to commit SQLite at its next start, and by default to
 * restart now. 409 when storage is already committed.
 */
export async function requestServerStoreActivation(
  input: { restart?: boolean } = {},
): Promise<{
  ok: true;
  activationRequest: ServerStoreActivationRequest;
  restartOperationId: string | null;
  restartError: string | null;
}> {
  return invokeCommand("request_server_store_activation", {
    restart: input.restart ?? true,
  });
}

/** Clears a pending or failed activation request. */
export async function cancelServerStoreActivation(): Promise<void> {
  await invokeCommand<{ ok: true }>("cancel_server_store_activation");
}

export async function startServerUpgrade(input: {
  restartAfter: boolean;
  force?: boolean;
}): Promise<{ taskId: string }> {
  const result = await invokeCommand<{ ok: boolean; taskId: string }>(
    "start_admin_upgrade",
    { restartAfter: input.restartAfter, force: input.force ?? false },
  );
  return { taskId: result.taskId };
}

import type { UpgradePolicy } from "@/types";

export type { UpgradePolicy };

export async function loadUpgradePolicy(): Promise<UpgradePolicy> {
  return invokeCommand<UpgradePolicy>("get_upgrade_policy");
}

export async function saveUpgradePolicy(
  policy: UpgradePolicy,
): Promise<UpgradePolicy> {
  return invokeCommand<UpgradePolicy>(
    "set_upgrade_policy",
    { ...policy } as Record<string, unknown>,
  );
}

export interface AdminUpgradeStatus {
  taskId: string;
  status: "running" | "success" | "failed";
  restartPending: boolean;
  targetCommitId?: string | null;
  logs: Array<{
    taskId?: string;
    step?: number;
    totalSteps?: number;
    level?: string;
    message?: string;
    progress?: number | null;
    at?: string;
  }>;
}

export async function loadUpgradeStatus(
  taskId: string,
): Promise<AdminUpgradeStatus> {
  const params = new URLSearchParams({ taskId });
  return jsonFetch<AdminUpgradeStatus>(
    `/web-api/admin/upgrade/status?${params}`,
  );
}

export async function checkSetupSubdomain(input: {
  routerUrl: string;
  subdomain: string;
}): Promise<{
  ok: boolean;
  available: boolean;
  checked: boolean;
  reason?: string | null;
}> {
  return jsonFetch("/api/setup/check-subdomain", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      routerUrl: input.routerUrl,
      subdomain: input.subdomain,
    }),
  });
}

export async function checkSetupRouter(input: {
  routerUrl: string;
}): Promise<{ reachable: boolean; subdomainCheckSupported: boolean }> {
  return jsonFetch("/api/setup/check-router", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      routerUrl: input.routerUrl,
    }),
  });
}

export async function suggestSetupSubdomain(input: {
  routerUrl: string;
}): Promise<{
  subdomain: string;
  available: boolean;
  checked: boolean;
  attempts: number;
}> {
  return jsonFetch("/api/setup/suggest-subdomain", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      routerUrl: input.routerUrl,
    }),
  });
}

export async function bootstrapServerSetup(input: {
  password: string;
  ownerEmail: string;
  routerUrl: string;
  clientTunnelSubdomain?: string;
  options?: {
    issueApiToken?: boolean;
  };
}): Promise<{
  ok: boolean;
  sessionToken?: string;
  apiToken?: string;
  clientTunnelSubdomain?: string;
  clientTunnelClaimStatus?: string;
  setupCompletionNotificationStatus?:
    | "waiting_for_claim"
    | "pending"
    | "acknowledged"
    | "terminal_failed";
  warnings?: string[];
}> {
  return jsonFetch("/api/setup/bootstrap", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      password: input.password,
      ownerEmail: input.ownerEmail,
      routerUrl: input.routerUrl,
      clientTunnelSubdomain: input.clientTunnelSubdomain ?? "",
      options: {
        allowOffline: false,
        ...input.options,
      },
    }),
  });
}

export type SetupCompletionResponse = {
  ok: boolean;
  clientTunnelSubdomain?: string;
  clientTunnelClaimStatus?: string;
  setupCompletionNotificationStatus?:
    | "waiting_for_claim"
    | "pending"
    | "acknowledged"
    | "terminal_failed";
  warnings?: string[];
  message?: string;
};

export async function completeServerSetup(input: {
  password: string;
  ownerEmail: string;
  routerUrl: string;
  clientTunnelSubdomain?: string;
}): Promise<SetupCompletionResponse> {
  return jsonFetch<SetupCompletionResponse>("/api/setup", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      password: input.password,
      ownerEmail: input.ownerEmail,
      routerUrl: input.routerUrl,
      clientTunnelSubdomain: input.clientTunnelSubdomain,
      options: {
        allowOffline: false,
      },
    }),
  });
}

export async function loginWithApiToken(apiToken: string): Promise<LoginResponse> {
  return invokeCommand<LoginResponse>("login_with_api_token", { apiToken });
}

/**
 * 直接设置管理员密码，**不需要旧密码**（设计如此，见 AGENTS.md）。
 *
 * `/web-api/auth/password/set` 只校验当前请求携带的管理员会话，改完后端会清空
 * 全部会话。不要改成 `/web-api/auth/password/change`——那条路径要求
 * `currentPassword`，而邮箱验证码 / API Token / Router SSO 登录时前端没有明文
 * 密码可填。
 */
export async function changeServerPassword(
  newPassword: string,
): Promise<void> {
  const trimmed = newPassword.trim();
  if (trimmed.length < 8) {
    throw new Error("新密码至少 8 位");
  }
  await jsonFetch<{ ok: boolean }>("/web-api/auth/password/set", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ newPassword: trimmed }),
  });
}

export async function requestEmailLoginCode(
  email: string,
): Promise<EmailCodeRequestResponse> {
  return jsonFetch<EmailCodeRequestResponse>("/api/auth/email/request-code", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ email }),
  });
}

export async function verifyEmailLoginCode(input: {
  email: string;
  code: string;
}): Promise<LoginResponse> {
  return jsonFetch<LoginResponse>("/api/auth/email/verify-code", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(input),
  });
}
