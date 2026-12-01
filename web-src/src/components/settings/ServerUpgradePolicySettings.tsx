import { Loader2, Shield } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from "@/components/ui/accordion";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import {
  DEFAULT_UPGRADE_POLICY,
  useSaveUpgradePolicyMutation,
  useUpgradePolicyQuery,
} from "@/lib/query/upgradePolicy";
import {
  useMarketWorkspaceQuery,
  useSaveTenantUpgradePolicyMutation,
} from "@/lib/query/marketWorkspace";
import { useIsTenant } from "@/lib/workspaceScope";
import { useHostLock } from "@/components/settings/HostLocked";
import type { UpgradePolicy } from "@/types";

/**
 * The owner edits the installation policy; a tenant edits the lease's policy
 * through `/web-api/market/upgrade-policy`. Router-owner delegation stays with
 * the host, so a tenant sees that switch locked.
 */
export function ServerUpgradePolicySettings() {
  const { t } = useTranslation();
  const tenant = useIsTenant();
  const owner = useUpgradePolicyQuery();
  const ownerSave = useSaveUpgradePolicyMutation();
  const workspace = useMarketWorkspaceQuery(tenant);
  const tenantSave = useSaveTenantUpgradePolicyMutation();
  const delegateLock = useHostLock(tenant);
  const policy: UpgradePolicy = tenant
    ? {
        delegateUpgradeToRouterOwner: false,
        autoUpgradeEnabled:
          workspace.data?.autoUpgradeEnabled ??
          DEFAULT_UPGRADE_POLICY.autoUpgradeEnabled,
        autoUpgradeCheckIntervalMinutes:
          workspace.data?.autoUpgradeCheckIntervalMinutes ??
          DEFAULT_UPGRADE_POLICY.autoUpgradeCheckIntervalMinutes,
      }
    : owner.policy;
  const isLoading = tenant ? workspace.isPending : owner.isLoading;
  const saveMutation = tenant ? tenantSave : ownerSave;
  const busy = saveMutation.isPending;
  const controlsDisabled = busy || isLoading;
  const [intervalDraft, setIntervalDraft] = useState(
    policy.autoUpgradeCheckIntervalMinutes,
  );

  useEffect(() => {
    setIntervalDraft(policy.autoUpgradeCheckIntervalMinutes);
  }, [policy.autoUpgradeCheckIntervalMinutes]);

  async function updatePolicy(patch: Partial<UpgradePolicy>) {
    const next = { ...policy, ...patch };
    try {
      await saveMutation.mutateAsync(next);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  }

  return (
    <Accordion type="multiple" defaultValue={[]} className="w-full">
      <AccordionItem
        value="upgradePolicy"
        className="rounded-xl glass-card overflow-hidden"
      >
        <AccordionTrigger className="px-6 py-4 hover:no-underline hover:bg-muted/50 data-[state=open]:bg-muted/50">
          <div className="flex min-w-0 flex-1 items-center gap-3">
            <Shield className="h-5 w-5 shrink-0 text-violet-500" />
            <div className="min-w-0 space-y-1 text-left">
              <h3 className="text-sm font-medium leading-none">
                {t("settings.upgradePolicy.title", {
                  defaultValue: "升级策略",
                })}
              </h3>
              <p className="text-xs font-normal text-muted-foreground">
                {t("settings.upgradePolicy.description", {
                  defaultValue: "控制 Router 代升级与后台自动检查更新行为。",
                })}
              </p>
            </div>
          </div>
        </AccordionTrigger>
        <AccordionContent className="px-6 pb-6 pt-4 border-t border-border/50">
          {isLoading ? (
            <div className="flex items-center gap-2 text-sm text-muted-foreground">
              <Loader2 className="h-4 w-4 animate-spin" />
              {t("common.loading", { defaultValue: "加载中" })}
            </div>
          ) : null}
          <div className="space-y-6">
            <div className="flex items-center justify-between gap-4">
              <div className="space-y-1">
                <Label>
                  {t("settings.upgradePolicy.delegateTitle", {
                    defaultValue: "授权 Router Owner 代升级",
                  })}
                </Label>
                <p className="text-xs text-muted-foreground">
                  {t("settings.upgradePolicy.delegateDescription", {
                    defaultValue:
                      "开启后，Router Web 中 Router owner 可对这台 server 执行强制升级。",
                  })}
                </p>
                {delegateLock.hint}
              </div>
              <Switch
                checked={policy.delegateUpgradeToRouterOwner}
                disabled={controlsDisabled || delegateLock.locked}
                {...delegateLock.lockProps}
                onCheckedChange={(checked) =>
                  void updatePolicy({ delegateUpgradeToRouterOwner: checked })
                }
              />
            </div>

            <div className="flex items-center justify-between gap-4">
              <div className="space-y-1">
                <Label>
                  {t("settings.upgradePolicy.autoUpgradeTitle", {
                    defaultValue: "自动升级",
                  })}
                </Label>
                <p className="text-xs text-muted-foreground">
                  {t("settings.upgradePolicy.autoUpgradeDescription", {
                    defaultValue:
                      "定时检查 GitHub Releases，仅当本地版本落后于最新版本时才执行升级。",
                  })}
                </p>
              </div>
              <Switch
                checked={policy.autoUpgradeEnabled}
                disabled={controlsDisabled}
                onCheckedChange={(checked) =>
                  void updatePolicy({ autoUpgradeEnabled: checked })
                }
              />
            </div>

            <div className="flex items-center justify-between gap-4">
              <div className="space-y-1">
                <Label>
                  {t("settings.upgradePolicy.intervalTitle", {
                    defaultValue: "自动检查间隔（分钟）",
                  })}
                </Label>
                <p className="text-xs text-muted-foreground">
                  {t("settings.upgradePolicy.intervalDescription", {
                    defaultValue: "默认 60 分钟，最小 5 分钟。",
                  })}
                </p>
              </div>
              <Input
                type="number"
                min={5}
                max={1440}
                className="w-28"
                disabled={controlsDisabled || !policy.autoUpgradeEnabled}
                value={intervalDraft}
                onChange={(event) => {
                  const value = Number.parseInt(event.target.value, 10);
                  if (!Number.isFinite(value)) return;
                  setIntervalDraft(value);
                }}
                onBlur={() => {
                  const minutes = Math.min(
                    1440,
                    Math.max(5, intervalDraft || 60),
                  );
                  setIntervalDraft(minutes);
                  if (minutes !== policy.autoUpgradeCheckIntervalMinutes) {
                    void updatePolicy({
                      autoUpgradeCheckIntervalMinutes: minutes,
                    });
                  }
                }}
              />
            </div>
          </div>
        </AccordionContent>
      </AccordionItem>
    </Accordion>
  );
}
