import { describe, expect, it } from "vitest";

import type { ManagedAuthAccount } from "@/lib/api/auth";
import type {
  ProviderBundleView,
  ProviderResource,
  ProviderRuntimePlan,
} from "@/lib/api/providers";
import type { CoreProviderApp } from "@/server/providerRegistry";
import type { ProviderMeta } from "@/types";
import {
  providerBundleDisplayTarget,
  providerBundlePrimaryResource,
  providerBundleTestResource,
} from "./bundleCard";

function runtime(
  app: CoreProviderApp,
  profileId: string,
  endpoint: string,
): ProviderRuntimePlan {
  return {
    providerKey: { app, providerId: "bundle-1" },
    providerRevision: 1,
    profileId,
    profileSchemaRevision: 1,
    driverId: "http.openai_chat",
    driverContractRevision: 1,
    endpoint,
    upstreamProtocol: "open_ai_chat",
    outboundIdentityPolicy: { kind: "server_identity" },
    authRef: { kind: "static_credential" },
    modelPolicy: { mode: "single", upstreamModel: "model" },
    transportPolicy: {
      timeoutMs: 300_000,
      streamFirstByteTimeoutMs: 120_000,
      streamIdleTimeoutMs: 300_000,
      redirectPolicy: "same_origin",
      directConnection: true,
    },
    extraHeaders: [],
    driverOptions: {},
    configurationState: "ready",
    warnings: [],
    runtimeFingerprint: "fixture",
  };
}

function resource(
  app: CoreProviderApp,
  profileId: string,
  settingsConfig: Record<string, unknown>,
  meta?: ProviderMeta,
  runtimeEndpoint?: string,
): ProviderResource {
  return {
    app,
    provider: {
      id: "bundle-1",
      name: "Provider",
      settingsConfig,
      meta,
    },
    providerType: meta?.providerType ?? "custom",
    providerTypeId: meta?.providerType ?? "custom",
    revision: 1,
    profileId,
    identity: { status: "bound" },
    credentialConfigured: true,
    credentialSlots: [],
    runtime: runtimeEndpoint
      ? runtime(app, profileId, runtimeEndpoint)
      : undefined,
  };
}

function bundle(
  familyId: string,
  surfaces: Partial<Record<CoreProviderApp, ProviderResource>>,
): ProviderBundleView {
  const supportedApps = Object.keys(surfaces) as CoreProviderApp[];
  return {
    id: "bundle-1",
    familyId,
    revision: 1,
    name: "Provider",
    modelPolicyScope: "global",
    testApp:
      familyId === "family.openai_oauth" && supportedApps.includes("codex")
        ? "codex"
        : (supportedApps[0] ?? "claude"),
    surfaceTestModels: {},
    transport: {},
    supportedApps,
    enabledApps: supportedApps,
    credentialConfigured: true,
    credentialSlots: [],
    surfaces,
  };
}

function account(): ManagedAuthAccount {
  return {
    id: "account-1",
    provider: "codex_oauth",
    authIdentityGeneration: 3,
    login: "openai-login",
    email: "owner@example.com",
    subscriptionLevel: "ChatGPT Plus",
    avatar_url: null,
    authenticated_at: 1,
    is_default: true,
    github_domain: "",
    subscriptionExpiry: {
      capability: "automatic",
      rule: null,
      ruleNextExpiresAt: null,
      automaticExpiresAt: null,
      legacyManualExpiresAt: null,
      manualExpiresAt: null,
      effectiveExpiresAt: null,
      source: null,
      kind: null,
    },
  };
}

describe("Provider Bundle card data", () => {
  it("shows Buddy display metadata only from the exact product binding", () => {
    for (const product of ["workbuddy_oauth", "codebuddy_oauth"] as const) {
      const view = bundle(`family.${product}`, Object.fromEntries(
        (["claude", "codex", "gemini"] as const).map((app) => [app, resource(app, `${app}.${product}`, {}, {
          providerType: product,
          authBinding: { source: "managed_account", authProvider: product, accountId: "account-1" },
        })]),
      ));
      const buddy = { ...account(), provider: product, email: null, login: "account-1", displayName: "138****0000" };
      expect(providerBundleDisplayTarget(view, [buddy]).value).toBe("138****0000");
      expect(providerBundleDisplayTarget(view, [{ ...buddy, provider: "codex_oauth" }]).value).toBe("account-1");
    }
  });

  it("uses the family credential Surface and shows its runtime API URL", () => {
    const view = bundle("family.nvidia", {
      claude: resource(
        "claude",
        "claude.nvidia",
        {},
        undefined,
        "https://claude.nvidia.example",
      ),
      codex: resource(
        "codex",
        "codex.nvidia",
        {},
        undefined,
        "https://integrate.api.nvidia.com/v1",
      ),
    });

    expect(providerBundlePrimaryResource(view)?.app).toBe("codex");
    expect(providerBundleDisplayTarget(view, [])).toEqual({
      kind: "api_url",
      value: "https://integrate.api.nvidia.com/v1",
    });
  });

  it("falls back to an enabled Surface when the credential Surface has no runtime", () => {
    const view = bundle("family.custom_http", {
      claude: resource("claude", "claude.custom_http", {}),
      codex: resource(
        "codex",
        "codex.custom_http",
        {},
        undefined,
        "https://codex.gateway.example/v1",
      ),
      gemini: resource("gemini", "gemini.custom_http", {}),
    });
    view.enabledApps = ["codex"];

    expect(providerBundleDisplayTarget(view, [])).toEqual({
      kind: "api_url",
      value: "https://codex.gateway.example/v1",
    });
  });

  it("selects only the configured test Surface", () => {
    const view = bundle("family.custom_http", {
      claude: resource("claude", "claude.custom_http", {}),
      codex: resource("codex", "codex.custom_http", {}),
      gemini: resource("gemini", "gemini.custom_http", {}),
    });
    view.testApp = "gemini";

    expect(providerBundleTestResource(view)?.app).toBe("gemini");
    view.enabledApps = ["claude", "codex"];
    expect(providerBundleTestResource(view)).toBeUndefined();
  });

  it("shows the bound OAuth subscription account instead of the Server route", () => {
    const authBinding = {
      source: "managed_account" as const,
      authProvider: "codex_oauth",
      accountId: "account-1",
      authIdentityGeneration: 3,
    };
    const view = bundle("family.openai_oauth", {
      claude: resource(
        "claude",
        "claude.openai_oauth",
        {},
        { providerType: "codex_oauth", authBinding },
      ),
      codex: resource(
        "codex",
        "codex.openai_oauth",
        {},
        { providerType: "codex_oauth", authBinding },
      ),
    });

    expect(providerBundleDisplayTarget(view, [account()])).toEqual({
      kind: "oauth_account",
      value: "owner@example.com",
      subscriptionLevel: "ChatGPT Plus",
    });
  });

  it("falls back to the bound account id while account metadata loads", () => {
    const view = bundle("family.openai_oauth", {
      codex: resource(
        "codex",
        "codex.openai_oauth",
        {},
        {
          providerType: "codex_oauth",
          authBinding: {
            source: "managed_account",
            authProvider: "codex_oauth",
            accountId: "account-1",
          },
        },
      ),
    });

    expect(providerBundleDisplayTarget(view, [])).toEqual({
      kind: "oauth_account",
      value: "account-1",
      subscriptionLevel: null,
    });
  });

  it("shows the verified Cursor API-key account instead of the public API URL", () => {
    const cursor = resource(
      "codex",
      "codex.cursor_api_key",
      {},
      { providerType: "cursor_apikey" },
      "https://api.cursor.com",
    );
    cursor.cursorAccount = {
      label: "cursor-owner@example.com",
      email: "cursor-owner@example.com",
      name: "Cursor Owner",
      credentialName: "SDK key",
      subscriptionLevel: "Cursor Pro+",
    };
    const view = bundle("family.cursor_api_key", { codex: cursor });

    expect(providerBundleDisplayTarget(view, [])).toEqual({
      kind: "api_key_account",
      value: "cursor-owner@example.com",
      subscriptionLevel: "Cursor Pro+",
    });
  });
});
