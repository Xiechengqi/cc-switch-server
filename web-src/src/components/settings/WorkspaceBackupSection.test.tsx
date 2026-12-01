import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { WorkspaceScope, type WorkspaceScopeValue } from "@/lib/workspaceScope";
import { WorkspaceBackupSection } from "./WorkspaceBackupSection";

const mocks = vi.hoisted(() => ({ jsonFetch: vi.fn(), apiFetch: vi.fn() }));
vi.mock("@/lib/runtime", async (original) => ({
  ...(await original<object>()),
  jsonFetch: mocks.jsonFetch,
  apiFetch: mocks.apiFetch,
}));
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

const SCOPE: WorkspaceScopeValue = { role: "tenant", commands: new Set(), leaseId: "lease-1" };
let container: HTMLDivElement;
let root: Root;

async function mount() {
  await act(async () =>
    root.render(
      <WorkspaceScope.Provider value={SCOPE}>
        <WorkspaceBackupSection />
      </WorkspaceScope.Provider>,
    ),
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

function buttons(label: string) {
  return Array.from(document.body.querySelectorAll<HTMLButtonElement>("button")).filter(
    (button) => button.textContent === label,
  );
}

beforeEach(async () => {
  await i18n.changeLanguage("en");
  mocks.jsonFetch.mockReset();
  mocks.apiFetch.mockReset();
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

describe("WorkspaceBackupSection", () => {
  it("lists workspace snapshots and offers restore only when restorable", async () => {
    mocks.jsonFetch.mockResolvedValueOnce({ backups: ["snap-a", "snap-b"], restorable: true });
    await mount();
    expect(mocks.jsonFetch.mock.calls[0][0]).toBe("/web-api/market/backups");
    expect(container.textContent).toContain("snap-a");
    expect(buttons(i18n.t("lease.restore"))).toHaveLength(2);
    expect(container.textContent).toContain(i18n.t("lease.hostManaged"));
  });

  it("hides restore and explains why when the workspace is busy", async () => {
    mocks.jsonFetch.mockResolvedValueOnce({ backups: ["snap-a"], restorable: false });
    await mount();
    expect(buttons(i18n.t("lease.restore"))).toHaveLength(0);
    expect(container.textContent).toContain(i18n.t("lease.restoreUnavailable"));
  });

  it("asks before restoring the chosen snapshot", async () => {
    mocks.jsonFetch.mockResolvedValueOnce({ backups: ["snap-a"], restorable: true });
    await mount();
    await act(async () => buttons(i18n.t("lease.restore"))[0].click());
    expect(document.body.textContent).toContain(i18n.t("lease.restoreConfirm"));
    expect(mocks.jsonFetch).toHaveBeenCalledTimes(1);
  });

  it("exports the workspace as a zip download", async () => {
    mocks.jsonFetch.mockResolvedValue({ backups: [], restorable: true });
    // A string body: Node's Response cannot read jsdom's Blob, which lacks stream().
    mocks.apiFetch.mockResolvedValueOnce(
      new Response("zip", { status: 200, headers: { "content-type": "application/zip" } }),
    );
    const createObjectURL = vi.fn(() => "blob:workspace");
    Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() });
    const download = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    await mount();
    await act(async () => buttons(i18n.t("lease.export"))[0].click());
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(mocks.apiFetch).toHaveBeenCalledWith("/web-api/market/backups", { method: "POST" });
    expect(createObjectURL).toHaveBeenCalled();
    expect(download).toHaveBeenCalled();
    download.mockRestore();
  });
});
