import { invokeCommand } from "@/lib/runtime";
import { isTenantHost } from "@/lib/embeddedAuth";

export type ManagedAuthProvider =
  | "github_copilot"
  | "codex_oauth"
  | "grok_oauth"
  | "claude_oauth"
  | "google_gemini_oauth"
  | "antigravity_oauth"
  | "agy_oauth"
  | "cursor_oauth"
  | "kiro_oauth"
  | "amazon_q_oauth"
  | "kimi_code"
  | "qoder_cosy"
  | "codebuddy_oauth"
  | "workbuddy_oauth"
  | "trae_solo"
  | "trae_raw_chat"
  | "trae_raw_chat_intl";

export type QoderSite = "global" | "cn";
export type CodeBuddySite = "intl" | "cn";

export type WorkBuddyCheckinStatus = "success" | "already" | "inactive" | "authentication_required" | "retryable_error" | "error" | "unknown";
export interface WorkBuddyCheckinView {
  supported: boolean;
  reason: string | null;
  enabled: boolean;
  time: string;
  timezone: string;
  revision: number;
  todayCheckedIn: boolean;
  pending: boolean;
  lastResult: { status: WorkBuddyCheckinStatus; atMs: number; message: string } | null;
  nextRetryAt: number | null;
  quotaPending: boolean;
}
export function authGetCheckin(accountId: string, authIdentityGeneration: number) {
  return invokeCommand<WorkBuddyCheckinView>("auth_get_checkin", { accountId, authIdentityGeneration });
}
export function authSetCheckinPolicy(accountId: string, authIdentityGeneration: number, revision: number, enabled: boolean, time: string) {
  return invokeCommand<WorkBuddyCheckinView>("auth_set_checkin_policy", { accountId, authIdentityGeneration, revision, enabled, time });
}
export function authCheckin(accountId: string, authIdentityGeneration: number) {
  return invokeCommand<WorkBuddyCheckinView>("auth_checkin", { accountId, authIdentityGeneration });
}
export type QoderCredentialRail = "global_oauth" | "cn_oauth" | "pat_job_token";

export interface DeepSeekAccount {
  id: string;
  login: string;
  authenticated_at: number;
  is_default: boolean;
  has_password: boolean;
}

export interface DeepSeekAccountStatus {
  authenticated: boolean;
  default_account_id: string | null;
  accounts: DeepSeekAccount[];
}

export interface ManagedAuthAccount {
  id: string;
  provider: ManagedAuthProvider;
  authIdentityGeneration: number;
  login: string;
  email?: string | null;
  displayName?: string | null;
  subscriptionLevel?: string | null;
  avatar_url: string | null;
  authenticated_at: number;
  is_default: boolean;
  github_domain: string;
  workspaces?: Array<{ id: string; name: string }>;
  selected_workspace_id?: string | null;
  qoder?: {
    site: QoderSite;
    credentialRail: QoderCredentialRail;
  } | null;
  buddy?: { site: CodeBuddySite } | null;
  subscriptionExpiry: ManagedAuthSubscriptionExpiry;
}

export type ManagedAuthSubscriptionExpiryCapability =
  | "automatic"
  | "automatic_or_manual"
  | "manual_required"
  | "research_pending"
  | "not_applicable";

export type SubscriptionExpiryCadence = "monthly" | "yearly";

export interface SubscriptionExpiryRuleDraft {
  cadence: SubscriptionExpiryCadence;
  month: number | null;
  day: number;
  timeZone: string;
}

export interface SubscriptionExpiryRule extends SubscriptionExpiryRuleDraft {
  updatedAtMs: number;
}

export interface ManagedAuthSubscriptionExpiry {
  capability: ManagedAuthSubscriptionExpiryCapability;
  rule: SubscriptionExpiryRule | null;
  ruleNextExpiresAt: string | null;
  automaticExpiresAt: string | null;
  legacyManualExpiresAt: string | null;
  manualExpiresAt: string | null;
  effectiveExpiresAt: string | null;
  source: "automatic" | "recurring_rule" | "manual" | null;
  kind: "subscription" | "recurring_billing_period" | "billing_period" | null;
}

export type CodexOAuthAccountSelectionStatus =
  "unconfigured" | "ready" | "needs_selection";

export interface CodexOAuthAccountSelection {
  status: CodexOAuthAccountSelectionStatus;
  accountCount: number;
  activeAccountId?: string | null;
}

export interface ManagedAuthStatus {
  provider: ManagedAuthProvider;
  authenticated: boolean;
  default_account_id: string | null;
  migration_error?: string | null;
  codex_oauth?: CodexOAuthAccountSelection | null;
  accounts: ManagedAuthAccount[];
}

export interface ManagedAuthDeviceCodeResponse {
  provider: ManagedAuthProvider;
  flow?: "device" | "browser" | "cli_manual" | "web_paste";
  session_id?: string | null;
  requires_agy_client_config?: boolean;
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
  state?: string | null;
  verification_uri_complete?: string | null;
  site?: QoderSite | CodeBuddySite | null;
}

export interface AgyOAuthClientInput {
  clientId: string;
  clientSecret: string;
}

function requireSecureAgyClientOrigin() {
  if (typeof window !== "undefined") {
    const { protocol, hostname } = window.location;
    if (protocol !== "https:" && !(protocol === "http:" && isSecureLoopbackHostname(hostname))) {
      throw new Error("Agy OAuth client configuration requires HTTPS or a loopback management page.");
    }
  }
}

export async function authStartAgyLoginWithClient(client: AgyOAuthClientInput) {
  requireSecureAgyClientOrigin();
  return invokeCommand<ManagedAuthDeviceCodeResponse>("auth_start_login", {
    authProvider: "agy_oauth",
    oauthFlowMode: "web_paste",
    agyOAuthClient: client,
  }, { cache: "no-store" });
}

export interface ImportGrokAuthJsonResponse {
  ok: boolean;
  account: ManagedAuthAccount;
}

export interface ImportKiroCredentialsResponse {
  ok: boolean;
  account: ManagedAuthAccount;
  source?: string | null;
}

export interface ImportQoderPatResponse {
  ok: boolean;
  account: ManagedAuthAccount;
}

const WEB_PASTE_CAPABLE_PROVIDERS = new Set<ManagedAuthProvider>([
  "claude_oauth",
  "grok_oauth",
  "agy_oauth",
]);

const LOCAL_CALLBACK_AUTH_PROVIDERS = new Set<ManagedAuthProvider>([
  "claude_oauth",
  "grok_oauth",
  "google_gemini_oauth",
  "antigravity_oauth",
  "agy_oauth",
]);

function isLoopbackHostname(hostname: string): boolean {
  const value = hostname.trim().toLowerCase();
  return (
    value === "localhost" ||
    value.endsWith(".localhost") ||
    value === "127.0.0.1" ||
    value === "0.0.0.0" ||
    value === "::1" ||
    value === "[::1]"
  );
}

function isSecureLoopbackHostname(hostname: string): boolean {
  const value = hostname.trim().toLowerCase();
  if (
    value === "localhost" ||
    value.endsWith(".localhost") ||
    value === "::1" ||
    value === "[::1]"
  ) {
    return true;
  }
  const octets = value.split(".");
  return (
    octets.length === 4 &&
    octets[0] === "127" &&
    octets.every((octet) => {
      const parsed = Number(octet);
      return /^\d{1,3}$/.test(octet) && parsed >= 0 && parsed <= 255;
    })
  );
}

/** Match the backend's origin requirement for manually submitted CLI OAuth callbacks. */
export function canUseOpenAiCliOAuth(
  configuredClientUrl?: string | null,
): boolean {
  return isOpenAiCliOAuthOriginAllowed(
    typeof window === "undefined" ? undefined : window.location.origin,
    configuredClientUrl,
  );
}

export function isOpenAiCliOAuthOriginAllowed(
  currentOrigin: string | undefined,
  configuredClientUrl?: string | null,
): boolean {
  if (currentOrigin === undefined) return true;

  let current: URL;
  try {
    current = new URL(currentOrigin);
  } catch {
    return false;
  }
  if (!["http:", "https:"].includes(current.protocol)) return false;
  if (isSecureLoopbackHostname(current.hostname)) return true;
  if (current.protocol !== "https:" || !configuredClientUrl) return false;

  try {
    const configured = new URL(configuredClientUrl);
    return (
      configured.protocol === "https:" && configured.origin === current.origin
    );
  } catch {
    return false;
  }
}

const DIRECT_SERVER_PORTS = new Set(["15721", "15722"]);

/**
 * Browser is talking to tokenswitch-client directly (loopback, /etc/hosts alias, or
 * the well-known server bind port), not through a router client-tunnel hostname.
 */
export function isDirectServerWebAccess(): boolean {
  if (typeof window === "undefined") return true;
  if (
    isTenantHost() ||
    (window.parent !== window && new URLSearchParams(window.location.search).has("routerOrigin"))
  )
    return false;
  if (isLoopbackHostname(window.location.hostname)) return true;
  const port = window.location.port;
  return DIRECT_SERVER_PORTS.has(port);
}

export function isLocalCallbackAuthProvider(
  authProvider: ManagedAuthProvider,
): boolean {
  return LOCAL_CALLBACK_AUTH_PROVIDERS.has(authProvider);
}

/**
 * 判断当前会话是否处于"远程 web 模式"——即通过 client URL 访问，tokenswitch 进程
 * 的本机 localhost 端口不可达。用来决定 OAuth 流程要不要走 web-paste 分支。
 */
export function isRemoteWebMode(): boolean {
  if (typeof window === "undefined") return false;
  return !isDirectServerWebAccess();
}

export function supportsWebPasteFlow(
  authProvider: ManagedAuthProvider,
): boolean {
  return WEB_PASTE_CAPABLE_PROVIDERS.has(authProvider);
}

export function shouldBlockLocalCallbackAuthInClientWeb(
  authProvider: ManagedAuthProvider,
  mode?: string,
): boolean {
  if (!isLocalCallbackAuthProvider(authProvider)) {
    return false;
  }
  if (typeof window === "undefined") {
    return false;
  }
  if (!isRemoteWebMode()) {
    return false;
  }
  return (authProvider === "agy_oauth" && mode === "localhost") || !supportsWebPasteFlow(authProvider);
}

export function localCallbackAuthBlockedMessage(): string {
  return "当前通过 Client URL 访问，无法添加需要 localhost 回调的 OAuth 账号。请通过 Server 的本地管理地址完成该账号登录，再回到 Client URL 使用。Codex、Copilot、Kiro 等非 localhost 回调登录不受影响。";
}

export async function authStartLogin(
  authProvider: ManagedAuthProvider,
  githubDomain?: string,
  oauthFlowMode?: "web_paste" | "localhost" | "cli" | "cli_manual" | "device",
  kiroLoginProvider?: "google" | "github" | null,
  qoderSite?: QoderSite | null,
  codeBuddySite?: CodeBuddySite | null,
  accountId?: string | null,
): Promise<ManagedAuthDeviceCodeResponse> {
  if (shouldBlockLocalCallbackAuthInClientWeb(authProvider, oauthFlowMode)) {
    throw new Error(localCallbackAuthBlockedMessage());
  }
  return invokeCommand<ManagedAuthDeviceCodeResponse>("auth_start_login", {
    authProvider,
    githubDomain: githubDomain || null,
    oauthFlowMode: oauthFlowMode || null,
    kiroLoginProvider: kiroLoginProvider || null,
    qoderSite: qoderSite || null,
    ...(codeBuddySite ? { codeBuddySite } : {}),
    ...(accountId ? { accountId } : {}),
  });
}

export async function authSubmitOauthCode(
  authProvider: ManagedAuthProvider,
  deviceCode: string,
  code: string,
  sessionId?: string | null,
  agyOAuthClient?: AgyOAuthClientInput,
): Promise<ManagedAuthAccount> {
  const args = {
    authProvider,
    deviceCode,
    code,
    ...(sessionId ? { sessionId, state: deviceCode } : {}),
  };
  if (agyOAuthClient) {
    if (authProvider !== "agy_oauth") throw new Error("An Agy OAuth client can only be used with Agy sign-in.");
    requireSecureAgyClientOrigin();
    return invokeCommand<ManagedAuthAccount>("auth_submit_oauth_code", { ...args, agyOAuthClient }, { cache: "no-store" });
  }
  return invokeCommand<ManagedAuthAccount>("auth_submit_oauth_code", args);
}

export async function authSubmitOauthCallback(
  authProvider: ManagedAuthProvider,
  deviceCode: string,
  callbackUrl: string,
): Promise<ManagedAuthAccount> {
  return invokeCommand<ManagedAuthAccount>("auth_submit_oauth_code", {
    authProvider,
    deviceCode,
    callbackUrl,
  });
}

export async function authPollForAccount(
  authProvider: ManagedAuthProvider,
  deviceCode: string,
  githubDomain?: string,
  flowState?: string | null,
): Promise<ManagedAuthAccount | null> {
  return invokeCommand<ManagedAuthAccount | null>("auth_poll_for_account", {
    authProvider,
    deviceCode,
    githubDomain: githubDomain || null,
    flowState: flowState || null,
  });
}

export async function authCancelLogin(
  authProvider: ManagedAuthProvider,
  deviceCode: string,
): Promise<void> {
  await invokeCommand("auth_cancel_login", {
    authProvider,
    deviceCode,
  });
}

export async function authListAccounts(
  authProvider?: ManagedAuthProvider,
): Promise<ManagedAuthAccount[]> {
  return invokeCommand<ManagedAuthAccount[]>(
    "auth_list_accounts",
    authProvider ? { authProvider } : undefined,
  );
}

export async function authGetStatus(
  authProvider: ManagedAuthProvider,
): Promise<ManagedAuthStatus> {
  return invokeCommand<ManagedAuthStatus>("auth_get_status", {
    authProvider,
  });
}

export async function authRemoveAccount(
  authProvider: ManagedAuthProvider,
  accountId: string,
): Promise<void> {
  return invokeCommand("auth_remove_account", {
    authProvider,
    accountId,
  });
}

export async function authSetDefaultAccount(
  authProvider: ManagedAuthProvider,
  accountId: string,
): Promise<void> {
  return invokeCommand("auth_set_default_account", {
    authProvider,
    accountId,
  });
}

export async function authSetWorkspace(
  authProvider: ManagedAuthProvider,
  accountId: string,
  workspaceId: string,
): Promise<ManagedAuthAccount> {
  return invokeCommand<ManagedAuthAccount>("auth_set_workspace", {
    authProvider,
    accountId,
    workspaceId,
  });
}

export async function authSetManualSubscriptionExpiry(
  authProvider: ManagedAuthProvider,
  accountId: string,
  expiresAt: string | null,
): Promise<ManagedAuthAccount> {
  return invokeCommand<ManagedAuthAccount>(
    "auth_set_manual_subscription_expiry",
    {
      authProvider,
      accountId,
      expiresAt,
    },
  );
}

export async function authSetSubscriptionExpiryRule(
  authProvider: ManagedAuthProvider,
  accountId: string,
  rule: SubscriptionExpiryRuleDraft | null,
): Promise<ManagedAuthAccount> {
  return invokeCommand<ManagedAuthAccount>(
    "auth_set_subscription_expiry_rule",
    {
      authProvider,
      accountId,
      rule,
    },
  );
}

export async function authLogout(
  authProvider: ManagedAuthProvider,
): Promise<void> {
  return invokeCommand("auth_logout", {
    authProvider,
  });
}

export async function importGrokAuthJson(
  authJson: unknown,
): Promise<ImportGrokAuthJsonResponse> {
  return invokeCommand<ImportGrokAuthJsonResponse>("grok_import_auth_json", {
    authJson,
  });
}

export async function importKiroCredentials(
  credentials: unknown,
): Promise<ImportKiroCredentialsResponse> {
  return invokeCommand<ImportKiroCredentialsResponse>(
    "kiro_import_credentials_json",
    { credentials },
  );
}

export async function importKiroLocalCredentials(
  path?: string | null,
): Promise<ImportKiroCredentialsResponse> {
  return invokeCommand<ImportKiroCredentialsResponse>(
    "kiro_import_local_credentials",
    { path: path || null },
  );
}

export async function importKiroApiKey(
  apiKey: string,
  region?: string | null,
): Promise<ImportKiroCredentialsResponse> {
  return invokeCommand<ImportKiroCredentialsResponse>("kiro_import_api_key", {
    apiKey,
    region: region || null,
  });
}

export async function importQoderPat(
  personalToken: string,
): Promise<ImportQoderPatResponse> {
  return invokeCommand<ImportQoderPatResponse>("qoder_import_pat", {
    personalToken,
  });
}

export async function deepseekAccountAdd(params: {
  identifier?: string | null;
  accessToken: string;
}): Promise<DeepSeekAccount> {
  return invokeCommand<DeepSeekAccount>("deepseek_account_add", {
    identifier: params.identifier || null,
    accessToken: params.accessToken,
  });
}

export async function deepseekAccountList(): Promise<DeepSeekAccount[]> {
  return invokeCommand<DeepSeekAccount[]>("deepseek_account_list");
}

export async function deepseekAccountStatus(): Promise<DeepSeekAccountStatus> {
  return invokeCommand<DeepSeekAccountStatus>("deepseek_account_status");
}

export async function deepseekAccountRemove(accountId: string): Promise<void> {
  return invokeCommand("deepseek_account_remove", { accountId });
}

export async function deepseekAccountSetDefault(
  accountId: string,
): Promise<void> {
  return invokeCommand("deepseek_account_set_default", { accountId });
}

export interface BuddyImportResult {
  ok: boolean;
  preview: boolean;
  accounts: Array<{ id: string; email?: string | null }>;
}

export async function authImportBuddyCredentials(
  providerType: "codebuddy_oauth" | "workbuddy_oauth",
  site: CodeBuddySite,
  payload: unknown,
  preview = false,
): Promise<BuddyImportResult> {
  return invokeCommand<BuddyImportResult>("auth_import_buddy", { providerType, site, payload, preview });
}

export const authApi = {
  authImportBuddyCredentials,
  authStartLogin,
  authCancelLogin,
  authSubmitOauthCode,
  authPollForAccount,
  authListAccounts,
  authGetStatus,
  authRemoveAccount,
  authSetDefaultAccount,
  authSetWorkspace,
  authLogout,
  importGrokAuthJson,
  importKiroCredentials,
  importKiroLocalCredentials,
  importKiroApiKey,
  deepseekAccountAdd,
  deepseekAccountList,
  deepseekAccountStatus,
  deepseekAccountRemove,
  deepseekAccountSetDefault,
};
