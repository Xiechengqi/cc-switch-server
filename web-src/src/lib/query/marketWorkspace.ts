import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { jsonFetch } from "@/lib/runtime";
import type { UpgradePolicy } from "@/types";

/** `GET /web-api/market/workspace`: the tenant's view of the leased Client. */
export interface MarketWorkspaceView {
  role: "tenant";
  leaseId: string;
  expiresAt: number;
  upgrade: { taskId: string; status: string } | null;
  autoUpgradeEnabled: boolean;
  autoUpgradeCheckIntervalMinutes: number;
}

export const marketWorkspaceKey = ["market", "workspace"] as const;

/** Tenant scope only: owners get 403 here, so callers pass `enabled = isTenant`. */
export function useMarketWorkspaceQuery(enabled: boolean, refetchInterval = 5_000) {
  return useQuery<MarketWorkspaceView>({
    queryKey: marketWorkspaceKey,
    queryFn: ({ signal }) =>
      jsonFetch<MarketWorkspaceView>("/web-api/market/workspace", { signal }),
    enabled,
    refetchInterval: enabled ? refetchInterval : false,
  });
}

/** Writes the lease's upgrade policy; Router-owner delegation is not the tenant's to grant. */
export function useSaveTenantUpgradePolicyMutation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (policy: UpgradePolicy) =>
      jsonFetch<UpgradePolicy>("/web-api/market/upgrade-policy", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          autoUpgradeEnabled: policy.autoUpgradeEnabled,
          autoUpgradeCheckIntervalMinutes: policy.autoUpgradeCheckIntervalMinutes,
        }),
      }),
    onSuccess: (saved) => {
      queryClient.setQueryData<MarketWorkspaceView>(marketWorkspaceKey, (current) =>
        current
          ? {
              ...current,
              autoUpgradeEnabled: saved.autoUpgradeEnabled,
              autoUpgradeCheckIntervalMinutes: saved.autoUpgradeCheckIntervalMinutes,
            }
          : current,
      );
    },
  });
}
