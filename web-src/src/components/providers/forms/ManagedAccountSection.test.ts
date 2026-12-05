import { describe, expect, it } from "vitest";

import { providerRegistry } from "@/server/providerRegistry";
import { resolveManagedAccountSectionProviderType } from "./ManagedAccountSection";

describe("ManagedAccountSection", () => {
  it("provides an authentication entry for every managed account profile", () => {
    const providerTypes = new Set(
      providerRegistry.profiles.flatMap((profile) =>
        profile.creationPolicy === "create_allowed" && profile.credentialPolicy.mode === "managed_account"
          ? [profile.credentialPolicy.accountProviderType]
          : [],
      ),
    );

    for (const providerType of providerTypes) {
      expect(
        resolveManagedAccountSectionProviderType(providerType),
        providerType,
      ).toBe(providerType);
    }
  });

  it("offers the hosted-code account and excludes the legacy Hub account", () => {
    expect(resolveManagedAccountSectionProviderType("agy_oauth")).toBe("agy_oauth");
    expect(resolveManagedAccountSectionProviderType("antigravity_oauth")).toBeNull();
  });

  it("rejects unknown managed account types", () => {
    expect(
      resolveManagedAccountSectionProviderType("unknown_oauth"),
    ).toBeNull();
  });
});
