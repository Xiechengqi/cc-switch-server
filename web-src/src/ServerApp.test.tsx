import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import {
  OWNER_SCOPE,
  WorkspaceScope,
  type WorkspaceScopeValue,
} from "@/lib/workspaceScope";
import ServerApp from "./ServerApp";

vi.mock("@/hooks/useOauthQuotaRefreshBridge", () => ({ useOauthQuotaRefreshBridge: () => {} }));
vi.mock("@/hooks/useProviderHealthRefreshBridge", () => ({ useProviderHealthRefreshBridge: () => {} }));
vi.mock("@/server/providers/bundles/ProviderBundlesPage", () => ({
  ProviderBundlesPage: ({ toolbarActions }: { toolbarActions?: ReactNode }) => (
    <div data-page="providers">{toolbarActions}</div>
  ),
}));
vi.mock("@/components/share/SharePage", () => ({ SharePage: () => <div data-page="shares" /> }));
vi.mock("@/components/settings/SettingsPage", () => ({ SettingsPage: () => <div data-page="settings" /> }));
vi.mock("@/components/terminal/TerminalPage", () => ({ default: () => <div data-page="terminal" /> }));
vi.mock("@/components/WorkspaceChat", () => ({ WorkspaceChat: () => <div data-chat /> }));

const TENANT_SCOPE: WorkspaceScopeValue = {
  role: "tenant",
  commands: new Set<string>(),
  leaseId: "lease-1",
};

let container: HTMLDivElement;
let root: Root;

async function mount(scope: WorkspaceScopeValue, enableWebTerminal: boolean) {
  await act(async () =>
    root.render(
      <WorkspaceScope.Provider value={scope}>
        <ServerApp enableWebTerminal={enableWebTerminal} onSignOut={() => {}} />
      </WorkspaceScope.Provider>,
    ),
  );
}

function toolbarButton(label: string) {
  return Array.from(container.querySelectorAll<HTMLButtonElement>("button")).find(
    (button) => button.title === label,
  );
}

beforeEach(async () => {
  await i18n.changeLanguage("en");
  localStorage.clear();
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("ServerApp console shell", () => {
  it("gives a tenant the owner's toolbar with chat instead of Terminal", async () => {
    await mount(TENANT_SCOPE, false);
    expect(toolbarButton(i18n.t("terminal.nav"))).toBeUndefined();
    expect(toolbarButton(i18n.t("lease.chat"))).toBeTruthy();
    expect(toolbarButton(i18n.t("common.settings"))).toBeTruthy();
    expect(toolbarButton(i18n.t("share.title"))).toBeTruthy();
  });

  it("gives the owner Terminal and no chat", async () => {
    await mount(OWNER_SCOPE, true);
    expect(toolbarButton(i18n.t("terminal.nav"))).toBeTruthy();
    expect(toolbarButton(i18n.t("lease.chat"))).toBeUndefined();
  });

  it("uses the same page shell for both roles", async () => {
    await mount(OWNER_SCOPE, true);
    const owner = (container.firstElementChild as HTMLElement).className;
    await act(async () => root.unmount());
    root = createRoot(container);
    await mount(TENANT_SCOPE, false);
    expect((container.firstElementChild as HTMLElement).className).toBe(owner);
    expect(owner).toContain("h-screen");
  });

  it("never opens the stored terminal view for a tenant", async () => {
    localStorage.setItem("tokenswitch-client-view", "terminal");
    await mount(TENANT_SCOPE, false);
    expect(container.querySelector('[data-page="terminal"]')).toBeNull();
    expect(container.querySelector('[data-page="providers"]')).not.toBeNull();
  });
});
