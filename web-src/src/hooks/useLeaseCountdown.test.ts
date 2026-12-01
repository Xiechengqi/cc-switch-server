import type { TFunction } from "i18next";
import { describe, expect, it } from "vitest";
import { formatLeaseRemaining } from "./useLeaseCountdown";

const t = ((key: string, options?: { count?: number }) =>
  `${key}:${options?.count}`) as unknown as TFunction;

describe("formatLeaseRemaining", () => {
  it("counts whole days, hours or minutes, rounding up", () => {
    expect(formatLeaseRemaining(t, 3 * 86400 + 1)).toBe("lease.daysLeft:4");
    expect(formatLeaseRemaining(t, 86400)).toBe("lease.hoursLeft:24");
    expect(formatLeaseRemaining(t, 3601)).toBe("lease.hoursLeft:2");
    expect(formatLeaseRemaining(t, 3600)).toBe("lease.minutesLeft:60");
    expect(formatLeaseRemaining(t, 61)).toBe("lease.minutesLeft:2");
  });

  it("never goes negative after the lease ends", () => {
    expect(formatLeaseRemaining(t, -30)).toBe("lease.minutesLeft:0");
  });
});
