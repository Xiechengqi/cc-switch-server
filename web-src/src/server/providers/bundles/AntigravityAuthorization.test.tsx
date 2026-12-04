import { act } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { ProviderBundleEditor } from "./ProviderBundleEditor";

const api = vi.hoisted(() => ({
  start: vi.fn(), submit: vi.fn(), poll: vi.fn(), save: vi.fn(), cancel: vi.fn(),
  older: { provider: "agy_oauth", id: "old", login: "older", authIdentityGeneration: 1, is_default: true },
}));
vi.mock("@/lib/api", async (original) => ({
  ...await original<object>(),
  authApi: {
    authStartLogin: api.start, authPollForAccount: api.poll, authCancelLogin: api.cancel, authSubmitOauthCode: api.submit,
    authGetStatus: async () => ({ accounts: [api.older], default_account_id: "old" }),
  },
}));
vi.mock("@/lib/api/providers", () => ({ providersApi: {
  getRequestDefaults: async () => ({}), getHealthCheckConfig: async () => ({ testModels: {} }), upsertBundle: api.save,
} }));
vi.mock("@/lib/query", async (original) => ({
  ...await original<object>(),
  useSharesQuery: () => ({ data: [] }), useClientTunnelQuery: () => ({ data: null }),
  useManagedAccountsQuery: () => ({ data: [api.older] }),
}));
vi.mock("@/components/providers/ShareUserGrantsEditor", () => ({ ShareUserGrantsEditor: () => null }));

it("creates an Antigravity provider bound to the pasted Agy account even before list refresh", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  client.setQueryData(["account-capabilities"], ["agy_oauth", "antigravity_oauth"].map((providerType) => ({
    providerType, inferenceBindingSupported: true, credentialOwnership: "managed_account", supportsStartLogin: true,
  })));
  api.start.mockResolvedValue({ device_code: "state", session_id: "session", flow: "web_paste",
    verification_uri: "https://accounts.google.com/test", expires_in: 300 });
  api.submit.mockResolvedValue({ id: "returned", authIdentityGeneration: 7 });
  api.save.mockImplementation(async (draft) => ({
    ...draft, name: "Antigravity", revision: 1, credentialSlots: [], surfaces: {},
    supportedApps: ["gemini", "claude"], enabledApps: ["gemini", "claude"], transport: {},
  }));
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  const click = async (key: string) => {
    const button = [...container.querySelectorAll("button")].find((b) => b.textContent === i18n.t(key));
    expect(button, key).toBeDefined();
    await act(async () => button!.click());
  };
  try {
    await act(async () => root.render(<QueryClientProvider client={client}>
      <ProviderBundleEditor initialFamilyId="family.antigravity_cli" onSaved={() => {}} onCancel={() => {}} />
    </QueryClientProvider>));
    expect([...container.querySelectorAll('[role="radio"]')].filter((b) => b.textContent?.includes("Antigravity"))).toHaveLength(1);
    const method = container.querySelector("select")!;
    expect(method.value).toBe("agy_oauth");
    for (const provider of ["antigravity_oauth", "agy_oauth"]) {
      await act(async () => { method.value = provider; method.dispatchEvent(new Event("change", { bubbles: true })); });
      expect(method.value).toBe(provider);
      expect(container.querySelector('[role="radio"][aria-checked="true"]')?.textContent).toContain("Antigravity");
    }
    await click("common.next");
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    await click("antigravityOauth.loginWithGoogle");
    expect(api.start.mock.calls[0].slice(0, 3)).toEqual(["agy_oauth", undefined, "web_paste"]);
    const input = container.querySelector<HTMLInputElement>('input[type="password"]')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "4/code");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await click("antigravityOauth.complete");
    expect(api.submit).toHaveBeenCalledWith("agy_oauth", "state", "4/code", "session");
    expect(api.poll).not.toHaveBeenCalled();
    await click("common.next");
    await click("common.save");
    expect(api.save).toHaveBeenCalledWith(expect.objectContaining({
      familyId: "family.antigravity_cli", managedAccount: { accountId: "returned", authIdentityGeneration: 7 },
    }));
  } finally {
    await act(async () => root.unmount());
    container.remove();
    client.clear();
  }
});
