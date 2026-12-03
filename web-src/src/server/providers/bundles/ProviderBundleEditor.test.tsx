import { beforeEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import type { ShareRecord, ShareUserGrantMap } from "@/lib/api/share";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ProviderBundleView, ProviderBundleWriteDraft } from "@/lib/api/providers";
import type { ManagedAuthAccount } from "@/lib/api/auth";
import { familyById } from "@/server/providerRegistry";
import i18n from "@/i18n";
import { HttpResponseError } from "@/lib/runtime";
import { normalizeShareRecord } from "@/utils/shareRecordNormalize";
import { ProviderBundleEditor } from "./ProviderBundleEditor";
import { ProviderBundlesPage } from "./ProviderBundlesPage";

const mocks = vi.hoisted(() => ({
  upsertBundle: vi.fn(), getBundle: vi.fn(), shareSave: vi.fn(), toastError: vi.fn(), onSaved: vi.fn(),
  validateBundleDraft: vi.fn(), previewGrant: vi.fn(), preflight: vi.fn(),
  shares: [] as ShareRecord[],
  fetchBuddyAccountModels: vi.fn(), getBundles: vi.fn(), getBundleDeletePreview: vi.fn(),
  accounts: [] as ManagedAuthAccount[],
}));
vi.mock("sonner", () => ({ toast: { error: mocks.toastError, success: vi.fn() } }));
vi.mock("@/lib/api/providers", () => ({ providersApi: {
  upsertBundle: mocks.upsertBundle,
  getBundle: mocks.getBundle,
  getBundles: mocks.getBundles,
  getBundleDeletePreview: mocks.getBundleDeletePreview,
  validateBundleDraft: mocks.validateBundleDraft,
  fetchBuddyAccountModels: mocks.fetchBuddyAccountModels,
  getRequestDefaults: async () => ({ requestTimeoutSeconds: 300, streamFirstByteTimeoutSeconds: 120, streamIdleTimeoutSeconds: 300 }),
  getHealthCheckConfig: async () => ({ timeoutSeconds: 30, maxRetries: 0, degradedThresholdSeconds: 10, testModels: { claude: "test", codex: "test", gemini: "test" } }),
} }));
vi.mock("@/lib/api/share", async (original) => ({
  ...await original<typeof import("@/lib/api/share")>(),
  shareApi: { saveProviderBundleShare: mocks.shareSave, preflightProviderBundleShare: mocks.preflight, previewGrantCapabilities: mocks.previewGrant },
}));
vi.mock("@/lib/query", async (original) => ({
  ...await original<typeof import("@/lib/query")>(),
  useManagedAccountsQuery: () => ({ data: mocks.accounts }),
  useSharesQuery: () => ({ data: mocks.shares }),
  useClientTunnelQuery: () => ({ data: { config: { ownerEmail: "owner@example.com" } } }),
}));
vi.mock("@/components/providers/ShareUserGrantsEditor", () => ({
  ShareUserGrantsEditor: ({ grantCapabilities, value, onChange }: {
    grantCapabilities?: boolean; value: ShareUserGrantMap; onChange: (grants: ShareUserGrantMap) => void;
  }) => grantCapabilities ? <button type="button" onClick={() => {
    const alice = value["alice@example.com"];
    onChange({ ...value, "alice@example.com": { ...alice, policy: { ...alice.policy, allowedOperations: ["tool.web_search"] } } });
  }}>Allow search for Alice</button> : null,
}));

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

function fixture(): ProviderBundleView {
  const family = familyById("family.custom_http")!;
  return {
    id: "custom-editor", familyId: family.familyId, name: "Custom", revision: 1,
    modelPolicyScope: "global", testApp: "codex", surfaceTestModels: {}, transport: {},
    supportedApps: ["claude", "codex", "gemini"], enabledApps: ["codex"], credentialConfigured: true, credentialSlots: [],
    surfaces: Object.fromEntries(family.surfaces.map(({ app, profileId }) => [app, {
      app, profileId, revision: 1, providerType: "custom", providerTypeId: "custom",
      provider: { id: "custom-editor", name: "Custom", settingsConfig: {
        env: app === "codex" ? { OPENAI_BASE_URL: "https://example.invalid/v1" } : {},
        modelMapping: { mode: "passthrough" },
      } },
      customBinding: {
        upstreamProtocol: app === "codex" ? "open_ai_responses" : app === "claude" ? "anthropic_messages" : "gemini_native",
        authScheme: app === "gemini" ? "api_key" : "bearer",
      },
      identity: { status: "bound" }, credentialConfigured: app === "codex",
      credentialSlots: app === "codex" ? ["/settingsConfig/apiKey"] : [],
    }])),
  };
}

function saveButton(): HTMLButtonElement {
  const button = Array.from(document.querySelectorAll<HTMLButtonElement>("button"))
    .find(button => button.textContent === i18n.t("common.save"));
  if (!button) throw new Error("save button missing");
  return button;
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.accounts = [];
  mocks.shares = [];
  mocks.preflight.mockResolvedValue({canShare:true});
  mocks.validateBundleDraft.mockResolvedValue({ requiresRebind: false });
  mocks.fetchBuddyAccountModels.mockImplementation(async (identity) => ({
    ...identity, models: [{ id: "hy3", upstreamModel: "hy3" }], source: "fixture", stale: false, fetchedAtMs: 1,
  }));
});

describe("Provider Bundle editor save stages", () => {
  it.each(["family.cursor_oauth", "family.cursor_api_key"])(
    "opens a read-only %s migration preview and starts a separately bound Grok draft",
    async (familyId) => {
      const family = familyById(familyId)!;
      const bundle = { ...fixture(), familyId, name: "Old Cursor" };
      bundle.surfaces = Object.fromEntries(family.surfaces.map(({ app, profileId }) => [app, {
        ...bundle.surfaces[app]!, profileId,
        provider: {
          id: bundle.id, name: bundle.name,
          settingsConfig: { modelMapping: { mode: "single", upstreamModel: app === "codex" ? "cursor-composer-fast" : "cursor-ask" } },
          meta: { authBinding: { accountId: "old-cursor-account" } },
        },
      }]));
      mocks.getBundles.mockResolvedValue([bundle]);
      mocks.getBundleDeletePreview.mockResolvedValue({ shareIds: ["share-one", "share-two"] });
      const container = document.createElement("div");
      document.body.appendChild(container);
      const root = createRoot(container);
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const button = (key: string) => Array.from(container.querySelectorAll("button"))
        .find((item) => item.textContent === i18n.t(key));
      try {
        await act(async () => root.render(<QueryClientProvider client={client}><ProviderBundlesPage /></QueryClientProvider>));
        await vi.waitFor(() => expect(button("cursorRetirement.preview")).toBeDefined());
        await act(async () => button("cursorRetirement.preview")!.click());
        await vi.waitFor(() => expect(container.textContent).toContain("share-one, share-two"));
        expect(container.textContent).toContain("cursor-composer-fast");
        expect(container.textContent).toContain("cursor-ask");
        expect(container.textContent).toContain(i18n.t("cursorRetirement.fast"));
        expect(container.querySelector("input")).toBeNull();
        expect(mocks.getBundleDeletePreview).toHaveBeenCalledWith(bundle.id);
        await act(async () => button("cursorRetirement.create")!.click());
        await act(async () => button("common.next")!.click());
        expect(container.querySelector<HTMLInputElement>("#bundle-field-name")?.value)
          .toBe(familyById("family.grok_oauth")!.label);
        expect(container.textContent).not.toContain("old-cursor-account");
        expect(mocks.upsertBundle).not.toHaveBeenCalled();
        expect(mocks.shareSave).not.toHaveBeenCalled();
      } finally {
        await act(async () => root.unmount());
        client.clear();
        container.remove();
      }
    },
  );

  it("saves and reopens the Grok switches on legacy Shares and locates permissions by user on v14", async () => {
    const family = familyById("family.grok_oauth")!;
    const bundle = fixture();
    bundle.familyId = family.familyId;
    bundle.surfaces = Object.fromEntries(family.surfaces.map(({ app, profileId }) => [app, {
      ...bundle.surfaces[app]!, profileId, providerType: "grok_oauth", providerTypeId: "grok_oauth",
      provider: { id: bundle.id, name: "Grok", settingsConfig: { modelMapping: { mode: "single", upstreamModel: "grok-4.6" } },
        meta: { authBinding: { source: "managed_account", authProvider: "grok_oauth", accountId: "grok-account", authIdentityGeneration: 1 } } },
    }]));
    const before = { imageGenerationEnabled: true, imageEditEnabled: false, videoGenerationEnabled: false };
    const legacy = normalizeShareRecord({ id: "grok-share", bindings: { codex: bundle.id }, ownerEmail: "owner@example.com",
      status: "active", shareSlug: "grok-share", expiresAt: "2099-01-01T00:00:00Z", configRevision: 1, grokMediaPolicy: before })!;
    const after = { ...before, videoGenerationEnabled: true };
    const saved = { ...legacy, configRevision: 2, grokMediaPolicy: after };
    mocks.shareSave.mockResolvedValue(saved);
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    async function open(share: ShareRecord) {
      mocks.shares = [share];
      await act(async () => root.render(<QueryClientProvider client={client}>
        <ProviderBundleEditor key={share.configRevision} bundle={bundle} onSaved={mocks.onSaved} onCancel={() => {}} />
      </QueryClientProvider>));
    }
    const toggle = (key: keyof typeof before) => container.querySelector<HTMLButtonElement>(`#bundle-share-${key}`);
    try {
      await open(legacy);
      expect(toggle("imageGenerationEnabled")?.getAttribute("aria-checked")).toBe("true");
      expect(toggle("imageEditEnabled")?.getAttribute("aria-checked")).toBe("false");
      expect(toggle("videoGenerationEnabled")?.getAttribute("aria-checked")).toBe("false");
      await act(async () => toggle("videoGenerationEnabled")!.click());
      await act(async () => saveButton().click());
      expect(mocks.shareSave).toHaveBeenCalledWith(expect.objectContaining({ shareId: legacy.id, grokMediaPolicy: after }));
      expect(mocks.onSaved).toHaveBeenCalledTimes(1);
      await open(saved);
      expect(toggle("videoGenerationEnabled")?.getAttribute("aria-checked")).toBe("true");
      await open({ ...saved, configRevision: 3, grantCapabilityPolicy: true });
      expect(toggle("videoGenerationEnabled")).toBeNull();
      expect(container.textContent).toContain(i18n.t("share.grantMedia.byUserHint"));
    } finally {
      await act(async () => root.unmount());
      client.clear(); container.remove();
    }
  });

  it("starts Custom creation with neutral identity and no connection preset", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(<QueryClientProvider client={client}>
        <ProviderBundleEditor onSaved={mocks.onSaved} onCancel={() => {}} />
      </QueryClientProvider>));
      const familyLogo = Array.from(container.querySelectorAll("[title]"))
        .find((element) => element.getAttribute("title") === i18n.t("providerBundle.familyCustom"));
      expect(familyLogo?.querySelectorAll("svg circle").length).toBe(3);
      const next = Array.from(container.querySelectorAll<HTMLButtonElement>("button"))
        .find((button) => button.textContent === i18n.t("common.next"))!;
      await act(async () => next.click());
      expect(container.querySelector<HTMLInputElement>("#bundle-field-name")?.value).toBe("Custom Provider");
      expect(container.querySelector('[title="Custom Provider"]')?.querySelectorAll("svg circle").length).toBe(3);
      expect(container.querySelector("#provider-bundle-quick-preset")).toBeNull();
      expect(container.querySelector("#provider-bundle-quick-preset-hint")).toBeNull();
      expect(container.textContent).not.toContain("Anthropic Bearer Relay");
      expect(mocks.upsertBundle).not.toHaveBeenCalled();
    } finally {
      await act(async () => root.unmount());
      client.clear();
      container.remove();
    }
  });

  it("edits a legacy Anthropic Bearer relay without a preset or implicit configuration changes", async () => {
    const bundle = fixture();
    bundle.name = "Anthropic Bearer Relay";
    bundle.websiteUrl = "https://relay.example";
    bundle.icon = "anthropic";
    bundle.iconColor = "#D4915D";
    bundle.enabledApps = ["claude"];
    bundle.testApp = "claude";
    for (const resource of Object.values(bundle.surfaces)) {
      if (!resource) continue;
      const enabled = resource.app === "claude";
      resource.providerType = enabled ? "claude_auth" : "custom";
      resource.providerTypeId = resource.providerType;
      resource.provider.name = bundle.name;
      resource.provider.settingsConfig = {
        env: enabled ? { ANTHROPIC_BASE_URL: "https://relay.example/v1" } : {},
        modelMapping: { mode: "passthrough" },
      };
      resource.credentialConfigured = enabled;
      resource.credentialSlots = enabled ? ["/settingsConfig/apiKey"] : [];
    }
    const saved = { ...bundle, notes: "Reviewed relay", revision: 2 };
    mocks.upsertBundle.mockResolvedValue(saved);
    mocks.shareSave.mockResolvedValue(undefined);
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(<QueryClientProvider client={client}>
        <ProviderBundleEditor bundle={bundle} onSaved={mocks.onSaved} onCancel={() => {}} />
      </QueryClientProvider>));
      expect(container.querySelector("#provider-bundle-quick-preset")).toBeNull();
      expect(container.querySelector<HTMLInputElement>("#bundle-field-name")?.value).toBe(bundle.name);
      expect(mocks.upsertBundle).not.toHaveBeenCalled();
      const advanced = Array.from(container.querySelectorAll<HTMLButtonElement>("button"))
        .find((button) => button.textContent === i18n.t("providerBundle.authAdvanced"))!;
      await act(async () => advanced.click());
      expect(container.textContent).toContain("Authorization: Bearer");
      expect(container.querySelector("#provider-bundle-quick-preset")).toBeNull();
      await act(async () => {
        const notes = container.querySelector<HTMLTextAreaElement>("textarea")!;
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(notes, saved.notes);
        notes.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await act(async () => saveButton().click());
      expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
      expect(mocks.upsertBundle).toHaveBeenCalledWith(expect.objectContaining({
        name: bundle.name,
        websiteUrl: bundle.websiteUrl,
        icon: bundle.icon,
        iconColor: bundle.iconColor,
        notes: saved.notes,
        modelPolicyScope: "global",
        modelPolicy: "passthrough",
        testApp: "claude",
      }));
      const write = mocks.upsertBundle.mock.calls[0]![0] as ProviderBundleWriteDraft;
      expect(write.surfaces.map(({ app, enabled }) => ({ app, enabled })))
        .toEqual([
          { app: "claude", enabled: true },
          { app: "codex", enabled: false },
          { app: "gemini", enabled: false },
        ]);
      expect(write.surfaces[0]).toMatchObject({
        endpoint: "https://relay.example/v1",
        customBinding: { upstreamProtocol: "anthropic_messages", authScheme: "bearer" },
        credentialPatches: { "/settingsConfig/apiKey": { action: "keep" } },
      });
      expect(mocks.onSaved).toHaveBeenCalledWith(saved);
    } finally {
      await act(async () => root.unmount());
      client.clear();
      container.remove();
    }
  });

  it("shows Buddy account labels and follows the upstream probe model instead of global defaults", async () => {
    for (const product of ["workbuddy_oauth", "codebuddy_oauth"] as const) {
      const family = familyById(`family.${product}`)!;
      const view = fixture();
      view.familyId = family.familyId;
      view.enabledApps = ["claude", "codex", "gemini"];
      view.surfaces = Object.fromEntries(family.surfaces.map(({ app, profileId }) => [app, {
        ...view.surfaces[app]!, profileId, providerType: product, providerTypeId: product,
        provider: { id: view.id, name: "Buddy", settingsConfig: { modelMapping: { mode: "single", upstreamModel: "auto" } },
          meta: { providerType: product, authBinding: { source: "managed_account", authProvider: product, accountId: "buddy-local-id", authIdentityGeneration: 1 } } },
      }]));
      mocks.accounts = [{ id: "buddy-local-id", provider: product, authIdentityGeneration: 1,
        login: "buddy-local-id", email: null, displayName: "旧账号昵称", avatar_url: null,
        authenticated_at: 1, is_default: true, github_domain: "",
        subscriptionExpiry: { capability: "automatic", rule:null, ruleNextExpiresAt:null, automaticExpiresAt:null,
          legacyManualExpiresAt:null, manualExpiresAt:null, effectiveExpiresAt:null, source:null, kind:null },
      }];
      const container = document.createElement("div");
      document.body.appendChild(container);
      const root = createRoot(container);
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      client.setQueryData(["managed-auth-status", product], { accounts: mocks.accounts, authenticated:true, default_account_id:"buddy-local-id" });
      client.setQueryData(["account-capabilities"], [{ providerType: product,
        inferenceBindingSupported:true, credentialOwnership:"managed_account", deprecatedForInference:false,
        supportsStartLogin:true, supportsImport:true,
      }]);
      try {
        await act(async () => root.render(<QueryClientProvider client={client}>
          <ProviderBundleEditor bundle={view} onSaved={mocks.onSaved} onCancel={() => {}} />
        </QueryClientProvider>));
        expect(container.textContent).toContain("旧账号昵称");
        await act(async () => container.querySelector<HTMLButtonElement>("#bundle-card-diagnostics")!.click());
        const model = container.querySelector<HTMLInputElement>("#provider-bundle-test-model")!;
        expect(model.value).toBe("auto");
        expect(model.disabled).toBe(true);
        expect(container.textContent).toContain(i18n.t("providerBundle.testModelFollowsUpstreamHint", { model:"auto" }));
        expect(container.textContent).not.toContain(i18n.t("providerBundle.testModelDefaultHint", { model:"test" }));
      } finally {
        await act(async () => root.unmount()); client.clear(); container.remove();
      }
    }
  });

  it("hides authentication controls, keeps API Key visible and preserves stored Bearer", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(<QueryClientProvider client={client}>
        <ProviderBundleEditor bundle={fixture()} onSaved={mocks.onSaved} onCancel={() => {}} />
      </QueryClientProvider>));
      expect(container.textContent).not.toContain(i18n.t("serverProviderForm.binding.authScheme"));
      expect(container.textContent).toContain(i18n.t("providerBundle.apiKey"));
      const advanced = Array.from(container.querySelectorAll<HTMLButtonElement>("button"))
        .find(button => button.textContent === i18n.t("providerBundle.authAdvanced"))!;
      expect(advanced).toBeDefined();
      await act(async () => advanced.click());
      expect(container.textContent).toContain(i18n.t("serverProviderForm.binding.authScheme"));
      expect(container.textContent).toContain("Authorization: Bearer");
      expect(mocks.upsertBundle).not.toHaveBeenCalled();
    } finally {
      await act(async () => root.unmount()); client.clear(); container.remove();
    }
  });

  it("stops before any writes on a typed draft conflict and does not ask for refresh", async () => {
    mocks.validateBundleDraft.mockRejectedValue(new HttpResponseError("carrier mismatch", 409, {
      code: "tokenswitch_share_credential_source_mismatch",
      details: { reason: "auth_mismatch", app: "codex", firstApp: "claude" },
    }));
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(<QueryClientProvider client={client}>
        <ProviderBundleEditor bundle={fixture()} onSaved={mocks.onSaved} onCancel={() => {}} />
      </QueryClientProvider>));
      await act(async () => {
        const input = container.querySelector<HTMLInputElement>("#bundle-field-name")!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Renamed");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await act(async () => saveButton().click());
      expect(mocks.validateBundleDraft).toHaveBeenCalledTimes(1);
      expect(mocks.upsertBundle).not.toHaveBeenCalled();
      expect(mocks.shareSave).not.toHaveBeenCalled();
      expect(mocks.toastError).toHaveBeenCalledWith(expect.stringContaining(i18n.t("providerBundle.sharePreflight.auth_mismatch")));
      expect(container.textContent).toContain(i18n.t("serverProviderForm.binding.authScheme"));
      expect(container.querySelector("#bundle-field-customBinding-codex")).not.toBeNull();
    } finally {
      await act(async () => root.unmount()); client.clear(); container.remove();
    }
  });
  it("keeps Share retry enabled after Provider saves, without writing Provider twice", async () => {
    const bundle = fixture();
    const saved = { ...bundle, name: "Renamed", revision: 2 };
    mocks.upsertBundle.mockResolvedValue(saved);
    mocks.shareSave.mockRejectedValueOnce(new Error("Share temporarily unavailable"))
      .mockResolvedValueOnce(undefined);
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(
        <QueryClientProvider client={client}>
          <ProviderBundleEditor bundle={bundle} onSaved={mocks.onSaved} onCancel={() => {}} />
        </QueryClientProvider>,
      ));
      await act(async () => {
        const input = document.querySelector<HTMLInputElement>("#bundle-field-name")!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Renamed");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await act(async () => saveButton().click());
      expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
      expect(mocks.shareSave).toHaveBeenCalledTimes(1);
      expect(mocks.toastError).toHaveBeenCalledWith(i18n.t("providerBundle.shareSaveFailed", { error: "Share temporarily unavailable" }));
      expect(mocks.onSaved).not.toHaveBeenCalled();
      expect(saveButton().disabled).toBe(false);
      await act(async () => saveButton().click());
      expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
      expect(mocks.shareSave).toHaveBeenCalledTimes(2);
      expect(mocks.onSaved).toHaveBeenCalledWith(saved);
    } finally {
      await act(async () => root.unmount());
      client.clear();
      container.remove();
    }
  });

  it("keeps Share completion retryable after a lost Provider response is safely reconciled", async () => {
    const bundle = fixture();
    const saved = { ...bundle, name: "Renamed", revision: 2 };
    mocks.upsertBundle.mockRejectedValue(new TypeError("Failed to fetch"));
    mocks.getBundle.mockResolvedValue(saved);
    mocks.shareSave.mockResolvedValue(undefined);
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      await act(async () => root.render(
        <QueryClientProvider client={client}>
          <ProviderBundleEditor bundle={bundle} onSaved={mocks.onSaved} onCancel={() => {}} />
        </QueryClientProvider>,
      ));
      await act(async () => {
        const input = document.querySelector<HTMLInputElement>("#bundle-field-name")!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Renamed");
        input.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await act(async () => saveButton().click());
      expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
      expect(mocks.getBundle).toHaveBeenCalledWith(bundle.id);
      expect(mocks.shareSave).not.toHaveBeenCalled();
      expect(mocks.onSaved).not.toHaveBeenCalled();
      expect(saveButton().disabled).toBe(false);
      await act(async () => saveButton().click());
      expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
      expect(mocks.shareSave).toHaveBeenCalledTimes(1);
      expect(mocks.onSaved).toHaveBeenCalledWith(saved);
    } finally {
      await act(async () => root.unmount());
      client.clear();
      container.remove();
    }
  });
});


it("reviews after cancellation and replays a reviewed Share save after losing the response", async () => {
  const bundle = fixture();
  const saved = { ...bundle, name: "Renamed", revision: 2 };
  mocks.shares = [{ id: "cap-share", name: "Capability", bindings: { codex: bundle.id }, ownerEmail: "owner@example.com", freeAccess: false,
    shareSlug: "cap-share", status: "active", tokenLimit: -1, parallelLimit: -1, expiresAt: "2099-12-31T23:59:59Z", configRevision: 1,
    grantCapabilityPolicy: true, userGrants: {
      "alice@example.com": { email: "alice@example.com", active: true, role: "shareto", revision: 7,
        policy: { tokenPeriod: "lifetime", tokenLimit: 100_000, allowedOperations: [] } },
    }, bankedResetExpiryLeadMinutes: 60 } as ShareRecord];
  mocks.upsertBundle.mockResolvedValue(saved);
  mocks.previewGrant.mockResolvedValue({ ready: true, expiresAt: Date.now() + 60_000, previewCredential: "reviewed-ticket",
    requiredAcknowledgements: [{ scope: "alice@example.com", operation: "tool.web_search", condition: "gap" }] });
  const confirmation = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValueOnce(true);
  const alice = mocks.shares[0].userGrants!["alice@example.com"];
  mocks.shareSave.mockRejectedValueOnce(new TypeError("Connection closed")).mockResolvedValue({
    ...mocks.shares[0], userGrants: { "alice@example.com": { ...alice, policy: { ...alice.policy, allowedOperations: ["tool.web_search"] } } },
  });
  const container = document.createElement("div"); document.body.appendChild(container);
  const root = createRoot(container), client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  try {
    await act(async () => root.render(<QueryClientProvider client={client}><ProviderBundleEditor bundle={bundle} onSaved={mocks.onSaved} onCancel={() => {}} /></QueryClientProvider>));
    await act(async () => {
      const input = container.querySelector<HTMLInputElement>("#bundle-field-name")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Renamed");
      input.dispatchEvent(new Event("input", { bubbles: true }));
      [...container.querySelectorAll("button")].find(button => button.textContent === "Allow search for Alice")!.click();
    });
    await act(async () => saveButton().click());
    expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
    expect(mocks.previewGrant).toHaveBeenCalledTimes(1);
    expect(mocks.shareSave).not.toHaveBeenCalled();
    expect(saveButton().disabled).toBe(false);
    await act(async () => saveButton().click());
    expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
    expect(mocks.previewGrant).toHaveBeenCalledTimes(2);
    expect(mocks.shareSave).toHaveBeenCalledWith(expect.objectContaining({
      grantCapabilityEdits: { "alice@example.com": { operations: ["tool.web_search"], expectedRevision: 7 } },
      capabilityConsent: { credential: "reviewed-ticket", acceptUncovered: ["gap"] },
    }));
    expect(mocks.onSaved).not.toHaveBeenCalled();
    mocks.shares = [{ ...mocks.shares[0], configRevision: 2 }];
    mocks.previewGrant.mockRejectedValue(new HttpResponseError("Share changed", 409));
    await act(async () => saveButton().click());
    expect(mocks.upsertBundle).toHaveBeenCalledTimes(1);
    expect(mocks.previewGrant).toHaveBeenCalledTimes(2);
    expect(confirmation).toHaveBeenCalledTimes(2);
    expect(mocks.shareSave).toHaveBeenCalledTimes(2);
    expect(mocks.shareSave.mock.calls[1][0]).toEqual(mocks.shareSave.mock.calls[0][0]);
    expect(mocks.onSaved).toHaveBeenCalledWith(saved);
  } finally {
    confirmation.mockRestore();
    await act(async () => root.unmount());
    client.clear(); container.remove();
  }
});
