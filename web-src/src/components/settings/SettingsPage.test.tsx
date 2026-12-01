import { act, type ComponentProps } from "react";
import { createRoot, type Root } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import i18n from "@/i18n";
import {
  OWNER_SCOPE,
  WorkspaceScope,
  type WorkspaceScopeValue,
} from "@/lib/workspaceScope";
import { SettingsPage, type SettingsTab } from "./SettingsPage";

// Host-only panels record every mount: in tenant scope none may mount, which
// is what keeps their host endpoints from being fetched at all.
// Hook results stay referentially stable across renders, as the real hooks do.
// A fresh object per render would re-create ShareSettingsTab's save callbacks,
// re-run its onSaveStateChange effect and re-render the page without end.
const mocks = vi.hoisted(() => ({
  hostMounted: [] as string[],
  clientTunnelQuery: vi.fn(),
  signOut: vi.fn(),
  settingsHook: {
    isLoading: false,
    isSaving: false,
    configDir: "/host/config",
    updateSettings: vi.fn(),
    saveSettings: vi.fn(async () => null),
    autoSaveSettings: vi.fn(async () => null),
    resetSettings: vi.fn(),
  },
  configureTunnel: { mutateAsync: vi.fn(), isPending: false },
  emptyQuery: { data: undefined },
}));
const { hostPanel, sharedPanel } = vi.hoisted(() => ({
  hostPanel: (name: string) =>
    function HostPanel() {
      mocks.hostMounted.push(name);
      return <div data-host-panel={name} />;
    },
  sharedPanel: (name: string) =>
    function SharedPanel() {
      return <div data-shared-panel={name} />;
    },
}));

vi.mock("framer-motion", () => ({
  motion: {
    div: ({
      initial: _initial,
      animate: _animate,
      transition: _transition,
      ...props
    }: ComponentProps<"div"> & { initial?: unknown; animate?: unknown; transition?: unknown }) => (
      <div {...props} />
    ),
  },
}));
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock("@/hooks/useSettings", async () => {
  const { SERVER_DEFAULT_SETTINGS: settings } = await import("@/lib/serverDefaultSettings");
  const result = { ...mocks.settingsHook, settings };
  return { useSettings: () => result };
});
vi.mock("@/lib/query", async (original) => {
  const { SERVER_DEFAULT_SETTINGS: settings } = await import("@/lib/serverDefaultSettings");
  const settingsQuery = { data: settings };
  return {
    ...(await original<object>()),
    useSettingsQuery: () => settingsQuery,
    useClientTunnelQuery: (enabled?: boolean) => mocks.clientTunnelQuery(enabled),
    useShareHealthQuery: () => mocks.emptyQuery,
    useConfigureTunnelMutation: () => mocks.configureTunnel,
  };
});

vi.mock("@/components/settings/ServerSecuritySettings", () => ({
  ServerSecuritySettings: hostPanel("security"),
}));
vi.mock("@/components/settings/ServerStorageSettings", () => ({
  ServerStorageSettings: hostPanel("storage"),
}));
vi.mock("@/components/settings/ServerConfigDirSettings", () => ({
  ServerConfigDirSettings: hostPanel("configDir"),
}));
vi.mock("@/components/settings/BackupListSection", () => ({
  BackupListSection: hostPanel("backup"),
}));
vi.mock("@/components/settings/LogConfigPanel", () => ({
  LogConfigPanel: hostPanel("logConfig"),
}));
vi.mock("@/components/settings/ApiManagementPanel", () => ({
  ApiManagementPanel: hostPanel("apiManagement"),
}));
vi.mock("@/components/settings/ClientTunnelSettingsPanel", () => ({
  ClientTunnelSettingsPanel: hostPanel("clientTunnel"),
}));
vi.mock("@/components/share/ShareRouterSelector", () => ({
  ShareRouterSelector: hostPanel("router"),
}));

// Panels both roles share; their own behaviour is covered elsewhere.
vi.mock("@/components/settings/LanguageSettings", () => ({
  LanguageSettings: sharedPanel("language"),
}));
vi.mock("@/components/settings/ThemeSettings", () => ({
  ThemeSettings: sharedPanel("theme"),
}));
vi.mock("@/components/settings/ServerVersionSettings", () => ({
  ServerVersionSettings: sharedPanel("version"),
}));
vi.mock("@/components/settings/ServerUpgradePolicySettings", () => ({
  ServerUpgradePolicySettings: sharedPanel("upgradePolicy"),
}));
vi.mock("@/components/settings/AuthCenterPanel", () => ({
  AuthCenterPanel: sharedPanel("auth"),
}));
vi.mock("@/components/settings/ProviderRuntimeDefaultsPanel", () => ({
  ProviderRuntimeDefaultsPanel: sharedPanel("providerDefaults"),
}));
vi.mock("@/components/usage/ModelTestConfigPanel", () => ({
  ModelTestConfigPanel: sharedPanel("modelTest"),
}));
vi.mock("@/components/usage/UsageDashboard", () => ({
  UsageDashboard: sharedPanel("usage"),
}));
vi.mock("@/components/settings/ShareHealthStatusPanel", async (original) => ({
  ...(await original<object>()),
  ShareHealthStatusPanel: sharedPanel("health"),
}));

const TENANT_SCOPE: WorkspaceScopeValue = {
  role: "tenant",
  commands: new Set(["get_settings", "save_settings"]),
  leaseId: "lease-1",
  leaseExpiresAt: Math.floor(Date.now() / 1000) + 3 * 86400,
  tenantEmail: null,
  onSignOut: () => mocks.signOut(),
};

let container: HTMLDivElement;
let root: Root;
let client: QueryClient;
let fetchMock: Mock<(input: RequestInfo | URL) => Promise<Response>>;

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function mount(scope: WorkspaceScopeValue, defaultTab: SettingsTab = "general") {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <WorkspaceScope.Provider value={scope}>
          <SettingsPage open onOpenChange={() => {}} defaultTab={defaultTab} onSignOut={() => {}} />
        </WorkspaceScope.Provider>
      </QueryClientProvider>,
    ),
  );
  await settle();
}

async function remount(scope: WorkspaceScopeValue, defaultTab: SettingsTab = "general") {
  await act(async () => root.unmount());
  root = createRoot(container);
  await mount(scope, defaultTab);
}

function tabLabels() {
  return Array.from(container.querySelectorAll('[role="tab"]')).map((tab) => tab.textContent);
}

function accordionTitles() {
  return Array.from(container.querySelectorAll('[role="tabpanel"] button[aria-expanded] h3')).map(
    (title) => title.textContent,
  );
}

async function openAllAccordionItems() {
  const triggers = Array.from(
    container.querySelectorAll<HTMLButtonElement>('[role="tabpanel"] button[aria-expanded="false"]'),
  );
  for (const trigger of triggers) {
    await act(async () => trigger.click());
  }
  await settle();
}

function fetchedPaths() {
  return fetchMock.mock.calls.map(([input]) => String(input));
}

beforeEach(async () => {
  await i18n.changeLanguage("en");
  mocks.hostMounted = [];
  mocks.clientTunnelQuery.mockReset();
  mocks.clientTunnelQuery.mockReturnValue(mocks.emptyQuery);
  mocks.signOut.mockReset();
  fetchMock = vi.fn(async (input: RequestInfo | URL) => {
    const path = String(input);
    const body = path.startsWith("/web-api/market/backups")
      ? { backups: ["snapshot-1"], restorable: true }
      : {};
    return new Response(JSON.stringify(body), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  });
  vi.stubGlobal("fetch", fetchMock);
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
});

afterEach(async () => {
  await act(async () => root.unmount());
  client.clear();
  container.remove();
  vi.unstubAllGlobals();
});

describe("SettingsPage in tenant scope", () => {
  it("shows the same tabs, in the same order, as the owner", async () => {
    await mount(OWNER_SCOPE);
    const owner = tabLabels();
    await remount(TENANT_SCOPE);
    expect(owner).toHaveLength(5);
    expect(tabLabels()).toEqual(owner);
  });

  it("keeps the owner's advanced accordion items, in the same order", async () => {
    await mount(OWNER_SCOPE, "advanced");
    const owner = accordionTitles();
    await remount(TENANT_SCOPE, "advanced");
    expect(owner).toHaveLength(6);
    expect(accordionTitles()).toEqual(owner);
  });

  it("swaps the password card for the lease session and locks storage in place", async () => {
    await mount(TENANT_SCOPE);
    expect(mocks.hostMounted).toEqual([]);
    expect(container.querySelector('[data-shared-panel="version"]')).not.toBeNull();
    expect(container.querySelector('[data-shared-panel="upgradePolicy"]')).not.toBeNull();
    expect(container.textContent).toContain(i18n.t("lease.sessionTitle"));
    expect(container.textContent).toContain(i18n.t("lease.hostManaged"));
    expect(container.textContent).toContain(i18n.t("settings.serverStorage.title"));

    const signOut = Array.from(container.querySelectorAll("button")).find(
      (button) => button.textContent === i18n.t("lease.signOut"),
    );
    expect(signOut).toBeTruthy();
    await act(async () => signOut!.click());
    expect(mocks.signOut).toHaveBeenCalledTimes(1);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("locks host-only advanced panels without fetching them", async () => {
    await mount(TENANT_SCOPE, "advanced");
    await openAllAccordionItems();

    expect(mocks.hostMounted).toEqual([]);
    // Directory and log config are locked; backup also locks its schedule.
    const locked = Array.from(container.querySelectorAll('[role="note"]')).filter(
      (note) => note.textContent === i18n.t("lease.hostManaged"),
    );
    expect(locked.length).toBeGreaterThanOrEqual(3);
    // Only the tenant workspace endpoints are reached.
    expect(fetchedPaths().length).toBeGreaterThan(0);
    for (const path of fetchedPaths()) {
      expect(path.startsWith("/web-api/market/")).toBe(true);
    }
    expect(container.textContent).toContain("snapshot-1");
    expect(container.textContent).toContain(i18n.t("lease.rotate"));
    expect(container.querySelector('[data-shared-panel="providerDefaults"]')).not.toBeNull();
    expect(container.querySelector('[data-shared-panel="modelTest"]')).not.toBeNull();
  });

  it("locks the Client tunnel and Router sections of the share tab but keeps health", async () => {
    await mount(TENANT_SCOPE, "share");
    await openAllAccordionItems();

    expect(mocks.hostMounted).toEqual([]);
    expect(mocks.clientTunnelQuery).toHaveBeenCalled();
    for (const [enabled] of mocks.clientTunnelQuery.mock.calls) {
      expect(enabled).toBe(false);
    }
    expect(container.querySelector('[data-shared-panel="health"]')).not.toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("does not show the owner's market-listed notice", async () => {
    await mount({ ...TENANT_SCOPE, marketListed: true });
    expect(container.textContent).not.toContain(i18n.t("lease.listed"));
  });
});

describe("SettingsPage in owner scope", () => {
  it("mounts the host panels", async () => {
    await mount(OWNER_SCOPE, "advanced");
    await openAllAccordionItems();
    expect(mocks.hostMounted).toEqual(
      expect.arrayContaining(["configDir", "backup", "logConfig", "apiManagement"]),
    );
  });

  it("shows the market-listed notice at the top of general only when listed", async () => {
    await mount(OWNER_SCOPE);
    expect(container.textContent).not.toContain(i18n.t("lease.listed"));
    await remount({ ...OWNER_SCOPE, marketListed: true });
    expect(container.textContent).toContain(i18n.t("lease.listed"));
    expect(mocks.hostMounted).toEqual(expect.arrayContaining(["security", "storage"]));
  });
});
