import { useEffect, useState } from "react";
import type { TFunction } from "i18next";

/** "N days left" / "within N hours" / "within N minutes" for a lease ending in `remaining` seconds. */
export function formatLeaseRemaining(t: TFunction, remaining: number): string {
  if (remaining > 86400)
    return t("lease.daysLeft", { count: Math.ceil(remaining / 86400) });
  if (remaining > 3600)
    return t("lease.hoursLeft", { count: Math.ceil(remaining / 3600) });
  return t("lease.minutesLeft", { count: Math.ceil(Math.max(0, remaining) / 60) });
}

/** Seconds left until `expiresAt` (Unix seconds), refreshed every 15 seconds. */
export function useLeaseRemaining(expiresAt?: number): number | null {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!expiresAt) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 15_000);
    return () => clearInterval(timer);
  }, [expiresAt]);
  return expiresAt == null ? null : Math.max(0, expiresAt - Math.floor(now / 1000));
}
