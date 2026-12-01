import { isTenantHost } from "@/lib/embeddedAuth";
import i18n from "@/i18n";
import { isRemoteWebMode } from "@/lib/api/auth";
import {
  clientRequestUrl,
  clearRouterSessionTokens,
  readRouterAccessToken,
  routerAuthFetch,
} from "@/lib/routerAuth";

function resolveRequestPath(input: RequestInfo | URL): string {
  if (typeof input === "string") {
    return input.startsWith("http") ? new URL(input).pathname : input;
  }
  if (input instanceof URL) {
    return input.pathname;
  }
  if (typeof input === "object" && input !== null && "url" in input) {
    const url = (input as Request).url;
    if (typeof url === "string") {
      try {
        return new URL(url, window.location.origin).pathname;
      } catch {
        return url;
      }
    }
  }
  return "";
}

function assertClientTunnelCompatiblePath(input: RequestInfo | URL): void {
  if (!isRemoteWebMode()) {
    return;
  }
  const path = resolveRequestPath(input);
  if (path.startsWith("/api/")) {
    throw new Error(
      `Legacy admin API ${path} is unavailable on client tunnel URLs. Use /web-api/invoke or /web-api/* instead.`,
    );
  }
}

export interface WebRuntimeFeature {
  id: string;
  label: string;
  reason?: string;
}

export interface WebRuntimeCommand {
  name: string;
  support: "native" | "shim" | "excluded";
  implemented: boolean;
  feature: string;
  endpoint?: string;
  notes?: string;
}

export interface WebRuntimeContext {
  localOwner?: boolean;
  leaseId?: string;
  openUrl?: string;
  marketListed?: boolean;
  leaseExpiresAt?: number;
  workspaceRole?: "tenant" | null;
  /** Tenant sign-in email; sent only to the tenant of the current lease. */
  tenantEmail?: string | null;
  mode: "local-admin" | "share" | "client-login";
  appMode?: string;
  platform?: string;
  status?: string;
  permissions?: string[];
  apps?: string[];
  providerContract?: {
    version: number;
    minSupported: number;
    maxSupported: number;
  };
  auth?: {
    authenticated?: boolean;
    setupRequired?: boolean;
    ownerEmail?: string | null;
    methods?: string[];
  };
  router?: {
    url?: string | null;
    domain?: string | null;
    clientSubdomain?: string | null;
    clientTunnelStatus?: string | null;
  };
  runtime?: {
    configDir?: string;
    webDistDir?: string | null;
    embeddedWebAssets?: number;
    enableWebTerminal?: boolean;
  };
  features?: {
    retained?: WebRuntimeFeature[];
    hidden?: WebRuntimeFeature[];
    excluded?: WebRuntimeFeature[];
  };
  commands?: WebRuntimeCommand[];
  uiAutomation?: {
    allowed?: boolean;
  };
}

export class HttpResponseError extends Error {
  public readonly code?: string;
  public readonly details?: unknown;
  public readonly retryable?: boolean;
  constructor(
    message: string,
    public readonly status: number,
    metadata: { code?: string; details?: unknown; retryable?: boolean } = {},
  ) {
    super(message);
    this.name = "HttpResponseError";
    this.code = metadata.code;
    this.details = metadata.details;
    this.retryable = metadata.retryable;
  }
}

function httpResponseError(data: unknown, status: number): HttpResponseError {
  const body = data && typeof data === "object" ? (data as Record<string, unknown>) : {};
  const nested =
    body.error && typeof body.error === "object" ? (body.error as Record<string, unknown>) : body;
  const message = [body.error, nested.message, body.message].find((value) => typeof value === "string");
  const code = typeof nested.code === "string" ? nested.code : undefined;
  const translation = code && workspaceMessages.get(code);
  return new HttpResponseError(
    translation ? i18n.t(translation) : typeof message === "string" ? message : `HTTP ${status}`,
    status,
    {
      code,
      details: nested.details,
      retryable: typeof nested.retryable === "boolean" ? nested.retryable : undefined,
    },
  );
}

const workspaceMessages = new Map([
  ["workspace_leased", "lease.locked"],
  ["unlist_first", "lease.unlistFirst"],
  ["tenant_session_required", "lease.routerHelp"],
  ["lease_ended", "lease.endedHelp"],
]);

const TOKEN_KEY = "tokenswitch_client_token";
export const PROVIDER_CONTRACT_VERSION = 2;
const PROVIDER_CONTRACT_HEADER = "x-tokenswitch-provider-contract-version";

export function readToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

/** Session token for EventSource/SSE: local admin token or remote web JWT. */
export function readWebSessionToken(): string | null {
  return readToken() || readRouterAccessToken();
}

export function writeToken(token: string | null): void {
  if (token) {
    localStorage.setItem(TOKEN_KEY, token);
  } else {
    localStorage.removeItem(TOKEN_KEY);
  }
}

export async function loginWithPassword(password: string): Promise<string> {
  const response = await apiFetch("/api/auth/login", {
    method: "POST",
    headers: {
      accept: "application/json",
      "content-type": "application/json",
    },
    body: JSON.stringify({ method: "password", password }),
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw httpResponseError(data, response.status);
  }
  const token = String(data?.token ?? "");
  if (!token) {
    throw new Error("login response is missing token");
  }
  clearRouterSessionTokens();
  writeToken(token);
  return token;
}

async function localApiFetch(input: RequestInfo | URL, init: RequestInit = {}): Promise<Response> {
  if (clientRequestUrl(input).origin !== window.location.origin) return fetch(input, init);
  const request = () => {
    const headers = new Headers(init.headers || {});
    const token = readToken();
    if (token) headers.set("authorization", `Bearer ${token}`);
    return fetch(input, { ...init, headers, mode: "same-origin" });
  };

  let response = await request();
  if (response.status !== 401) {
    return response;
  }

  if (!resolveRequestPath(input).startsWith("/web-api/auth/password/")) writeToken(null);
  return response;
}

export async function apiFetch(input: RequestInfo | URL, init: RequestInit = {}): Promise<Response> {
  assertClientTunnelCompatiblePath(input);
  const headers = new Headers(init.headers || {});
  headers.set(PROVIDER_CONTRACT_HEADER, String(PROVIDER_CONTRACT_VERSION));
  const requestInit = { ...init, headers };
  if (isRemoteWebMode()) {
    return routerAuthFetch(input, requestInit);
  }
  return localApiFetch(input, requestInit);
}

export async function jsonFetch<T>(input: RequestInfo | URL, init: RequestInit = {}): Promise<T> {
  const response = await apiFetch(input, {
    ...init,
    headers: {
      accept: "application/json",
      ...(init.headers || {}),
    },
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw httpResponseError(data, response.status);
  }
  return data as T;
}

export async function getWebRuntimeContext(allowAutoLogin = true): Promise<WebRuntimeContext> {
  if (isRemoteWebMode()) {
    return getRemoteWebRuntimeContext(allowAutoLogin);
  }
  const response = await apiFetch("/web-api/context", {
    headers: { accept: "application/json" },
  });
  if (response.status === 401) {
    writeToken(null);
    return tryAutoLoginFromCache(allowAutoLogin);
  }
  if (response.status === 403) {
    const error = await response.json().catch(() => null);
    if (error?.code === "workspace_leased") {
      writeToken(null);
      return {mode:"client-login",status:"workspace_leased"};
    }
    return tryAutoLoginFromCache(allowAutoLogin);
  }
  const data = (await response.json().catch(() => ({}))) as WebRuntimeContext;
  if (!response.ok) {
    throw new Error(
      (data as { error?: string; message?: string })?.error ||
        (data as { error?: string; message?: string })?.message ||
        `HTTP ${response.status}`,
    );
  }
  if (data.mode !== "local-admin") {
    writeToken(null);
    return tryAutoLoginFromCache(allowAutoLogin, data);
  }
  return data;
}

async function getRemoteWebRuntimeContext(allowAutoLogin: boolean): Promise<WebRuntimeContext> {
  const response = await routerAuthFetch("/web-api/context", {
    headers: { accept: "application/json" },
    cache: "no-store",
  });
  if (response.status === 403 && !isTenantHost()) {
    const error = await response.clone().json().catch(() => null);
    if (error?.code === "workspace_leased") {
      clearRouterSessionTokens();
      return {mode:"client-login",status:"workspace_leased"};
    }
  }
  if ([401, 403, 409, 410].includes(response.status) && isTenantHost()) {
    const data = await response.json().catch(() => ({}));
    return {
      mode: "client-login",
      workspaceRole: "tenant",
      status: response.status === 410 ? "lease_ended" : data.code || "tenant_session_required",
      openUrl: data.details?.openUrl,
    };
  }
  if (response.status === 401) {
    const retried = await tryRemoteAutoLogin(allowAutoLogin);
    if (retried.mode !== "local-admin") {
      clearRouterSessionTokens();
    }
    return retried;
  }
  const data = (await response.json().catch(() => ({}))) as WebRuntimeContext;
  if (!response.ok) {
    throw new Error(
      (data as { error?: string; message?: string })?.error ||
        (data as { error?: string; message?: string })?.message ||
        `HTTP ${response.status}`,
    );
  }
  if (data.mode !== "local-admin") {
    return tryRemoteAutoLogin(allowAutoLogin, data);
  }
  return data;
}

async function tryRemoteAutoLogin(
  allowAutoLogin: boolean,
  fallback: WebRuntimeContext = {
    mode: "client-login",
    status: "auth-required",
  },
): Promise<WebRuntimeContext> {
  void allowAutoLogin;
  return fallback;
}

async function tryAutoLoginFromCache(
  allowAutoLogin: boolean,
  fallback: WebRuntimeContext = {
    mode: "client-login",
    status: "auth-required",
  },
): Promise<WebRuntimeContext> {
  void allowAutoLogin;
  return fallback;
}

export async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>,
  options: { cache?: RequestCache; signal?: AbortSignal } = {},
): Promise<T> {
  return jsonFetch<T>(`/web-api/invoke/${encodeURIComponent(command)}`, {
    method: "POST",
    cache: options.cache,
    signal: options.signal,
    headers: { "content-type": "application/json" },
    body: JSON.stringify(args ?? {}),
  });
}

/** True for this repository's Server administration UI. */
export function isServerWebRuntime(): boolean {
  return true;
}