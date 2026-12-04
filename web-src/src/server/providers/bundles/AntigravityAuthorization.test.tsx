import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as auth from "@/lib/api/auth";
import i18n from "@/i18n";
import { ProviderBundleEditor } from "./ProviderBundleEditor";

const api = vi.hoisted(() => ({
  start: vi.fn(), startWithClient: vi.fn(), submit: vi.fn(), poll: vi.fn(), save: vi.fn(), cancel: vi.fn(),
  accounts: [
    { provider: "agy_oauth", id: "old", login: "agy@example.org", authIdentityGeneration: 1, is_default: true },
    { provider: "antigravity_oauth", id: "hub", login: "hub@example.org", authIdentityGeneration: 9, is_default: true },
  ],
}));
vi.mock("@/lib/api", async (original) => ({
  ...await original<object>(),
  authApi: {
    authStartLogin: api.start, authStartAgyLoginWithClient: api.startWithClient, authPollForAccount: api.poll, authCancelLogin: api.cancel, authSubmitOauthCode: api.submit,
    authGetStatus: async (provider: string) => {
      const accounts = api.accounts.filter((account) => account.provider === provider);
      return { accounts, default_account_id: accounts[0]?.id };
    },
  },
}));
vi.mock("@/lib/api/providers", () => ({ providersApi: {
  getRequestDefaults: async () => ({}), getHealthCheckConfig: async () => ({ testModels: {} }), upsertBundle: api.save,
} }));
vi.mock("@/lib/query", async (original) => ({
  ...await original<object>(),
  useSharesQuery: () => ({ data: [] }), useClientTunnelQuery: () => ({ data: null }),
  useManagedAccountsQuery: () => ({ data: api.accounts }),
}));
vi.mock("@/components/providers/ShareUserGrantsEditor", () => ({ ShareUserGrantsEditor: () => null }));

let container: HTMLDivElement;
let root: Root;
let client: QueryClient;

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  vi.clearAllMocks();
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  client.setQueryData(["account-capabilities"], api.accounts.map(({ provider }) => ({
    providerType: provider, inferenceBindingSupported: true, credentialOwnership: "managed_account", supportsStartLogin: true,
  })));
  api.start.mockImplementation(async (provider, _domain, mode) => ({
    device_code: provider + "-" + mode, session_id: "session", flow: mode === "web_paste" ? "web_paste" : "browser",
    verification_uri: "https://accounts.google.com/test", expires_in: 300,
  }));
  api.poll.mockResolvedValue(null);
  api.submit.mockResolvedValue({ id: "returned", authIdentityGeneration: 7 });
  api.save.mockImplementation(async (draft) => ({
    ...draft, revision: 1, credentialSlots: [], surfaces: {}, surfaceTestModels: {},
    supportedApps: ["gemini", "claude"], enabledApps: ["gemini", "claude"], transport: {},
  }));
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.restoreAllMocks();
});

async function click(text: string) {
  const button = [...container.querySelectorAll("button")].find((b) => b.textContent?.trim() === text);
  expect(button, text).toBeDefined();
  await act(async () => button!.click());
}

function methodSelect() {
  const label = [...container.querySelectorAll("label")].find(
    (element) => element.firstChild?.textContent?.trim() === i18n.t("antigravityOauth.authMethod"),
  );
  return label?.querySelector("select");
}

async function changeMethod(value: string) {
  const select = methodSelect()!;
  await act(async () => {
    select.value = value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  expect(methodSelect()?.value).toBe(value);
}

async function fill(input: HTMLInputElement | HTMLTextAreaElement, value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function openAntigravityConfig() {
  await act(async () => root.render(<QueryClientProvider client={client}>
    <ProviderBundleEditor onSaved={() => {}} onCancel={() => {}} />
  </QueryClientProvider>));
  await click("Gemini");
  const cards = [...container.querySelectorAll<HTMLButtonElement>('[role="radio"]')].filter((card) => card.textContent?.includes("Antigravity"));
  expect(cards).toHaveLength(1);
  await act(async () => cards[0].click());
  expect(methodSelect()).toBeUndefined();
  await click(i18n.t("common.next"));
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  const method = methodSelect()!;
  expect(method.closest("#bundle-section-supply")).toBeTruthy();
  expect(method.value).toBe("web_paste");
  expect([...method.options].map((option) => option.text)).toEqual([
    i18n.t("antigravityOauth.webPaste"), i18n.t("antigravityOauth.local"), i18n.t("antigravityOauth.hub"),
  ]);
}

it("defaults the remote Gemini wizard to code paste and binds the returned Agy account", async () => {
  vi.spyOn(auth, "isRemoteWebMode").mockReturnValue(true);
  await openAntigravityConfig();
  await click(i18n.t("antigravityOauth.loginWithGoogle"));
  expect(api.start.mock.calls[0].slice(0, 3)).toEqual(["agy_oauth", undefined, "web_paste"]);
  await fill(container.querySelector<HTMLInputElement>('input[type="password"]')!, "4/code");
  await click(i18n.t("antigravityOauth.complete"));
  expect(api.submit).toHaveBeenCalledWith("agy_oauth", "agy_oauth-web_paste", "4/code", "session");
  expect(api.poll).not.toHaveBeenCalled();
  await changeMethod("agy_localhost");
  expect(container.textContent).toContain(i18n.t("antigravityOauth.localOnly"));
  expect(container.textContent).not.toContain(i18n.t("antigravityOauth.loginWithGoogle"));
  await changeMethod("web_paste");
  await click(i18n.t("common.next"));
  await click(i18n.t("common.save"));
  expect(api.save).toHaveBeenCalledWith(expect.objectContaining({
    familyId: "family.antigravity_cli", managedAccount: { accountId: "returned", authIdentityGeneration: 7 },
  }));
  expect([...methodSelect()!.options].map((option) => option.value)).toEqual(["web_paste", "agy_localhost"]);
});

it("configures an unprovisioned Client before Google consent and keeps the secret out of the editor cache", async () => {
  vi.spyOn(auth, "isRemoteWebMode").mockReturnValue(true);
  api.start.mockResolvedValueOnce({
    device_code: "setup", session_id: "setup-session", flow: "web_paste", expires_in: 300,
    requires_agy_client_config: true, verification_uri: "https://accounts.google.com/o/oauth2/v2/auth?client_id=public-id",
  });
  api.startWithClient.mockResolvedValueOnce({
    device_code: "configured", session_id: "ready-session", flow: "web_paste", expires_in: 300,
    verification_uri: "https://accounts.google.com/o/oauth2/v2/auth?client_id=issued-client",
  });
  await openAntigravityConfig();
  await click(i18n.t("antigravityOauth.loginWithGoogle"));
  expect(container.querySelector('a[href*="accounts.google.com"]')).toBeNull();
  const labels = [...container.querySelectorAll("label")];
  const id = labels.find(el => el.textContent?.includes("OAuth Client ID"))!.querySelector("input")!;
  const secret = labels.find(el => el.textContent?.includes("OAuth Client Secret"))!.querySelector("input")!;
  expect(id.value).toBe("public-id");
  await fill(id, "issued-client");
  await fill(secret, "test-registration-secret");
  await click(i18n.t("antigravityOauth.continueLogin"));
  expect(api.cancel).toHaveBeenCalledWith("agy_oauth", "setup");
  expect(api.startWithClient).toHaveBeenCalledWith({clientId: "issued-client", clientSecret: "test-registration-secret"});
  expect(client.getMutationCache().getAll().some(m =>
    JSON.stringify(m.state.variables).includes("test-registration-secret"))).toBe(false);
  expect(container.querySelector<HTMLAnchorElement>('a[href*="accounts.google.com"]')!.href).toContain("client_id=issued-client");
  await fill(container.querySelector<HTMLInputElement>('input[type="password"]')!, "4/code");
  await click(i18n.t("antigravityOauth.complete"));
  expect(api.submit).toHaveBeenCalledWith("agy_oauth", "configured", "4/code", "ready-session");
});

it("keeps the configuration while switching legacy callbacks and saves the Hub binding", async () => {
  vi.spyOn(auth, "isRemoteWebMode").mockReturnValue(false);
  await openAntigravityConfig();
  const notes = () => container.querySelector<HTMLTextAreaElement>("#bundle-section-supply textarea")!;
  await fill(notes(), "Gemini provider");
  await changeMethod("agy_localhost");
  await click(i18n.t("common.previous"));
  expect(methodSelect()).toBeUndefined();
  await click(i18n.t("common.next"));
  expect(methodSelect()?.value).toBe("agy_localhost");
  await click(i18n.t("antigravityOauth.loginWithGoogle"));
  expect(api.start.mock.lastCall!.slice(0, 3)).toEqual(["agy_oauth", undefined, "localhost"]);
  expect(container.querySelector('input[type="password"]')).toBeNull();

  await changeMethod("hub_localhost");
  expect(api.cancel).toHaveBeenCalledWith("agy_oauth", "agy_oauth-localhost");
  expect(notes().value).toBe("Gemini provider");
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  await click(i18n.t("antigravityOauth.loginWithGoogle"));
  expect(api.start.mock.lastCall!.slice(0, 3)).toEqual(["antigravity_oauth", undefined, "localhost"]);
  await click(i18n.t("common.next"));
  await click(i18n.t("common.save"));
  expect(api.save).toHaveBeenCalledWith(expect.objectContaining({
    familyId: "family.antigravity_oauth", notes: "Gemini provider",
    managedAccount: { accountId: "hub", authIdentityGeneration: 9 },
    surfaces: [
      expect.objectContaining({ app: "claude", profileId: "claude.antigravity_oauth" }),
      expect.objectContaining({ app: "gemini", profileId: "gemini.antigravity_oauth" }),
    ],
  }));
  expect(methodSelect()?.value).toBe("hub_localhost");
  expect(methodSelect()?.disabled).toBe(true);
});
