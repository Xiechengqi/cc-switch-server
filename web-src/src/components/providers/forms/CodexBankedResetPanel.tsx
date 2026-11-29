import React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Gift, Loader2, RefreshCw, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { ResetBoundaryReconciliation } from "./ResetBoundaryReconciliation";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { codexBankedResetApi } from "@/lib/api";
import type {
  CodexBankedResetCredit,
  CodexBankedResetStatus,
  CodexBankedResetTarget,
} from "@/lib/api";

interface CodexBankedResetPanelProps {
  accountId?: string | null;
  workspaceId?: string | null;
  providerId?: string | null;
  expectedRevision?: number | null;
}

function resetQueryKey(
  target: CodexBankedResetTarget,
  workspaceId: string | null | undefined,
) {
  return [
    "codex_banked_reset",
    "status",
    target.providerId ?? "account-control",
    target.expectedRevision ?? "current-revision",
    target.accountId ?? "default-account",
    workspaceId ?? "default-workspace",
  ] as const;
}

export const CodexBankedResetPanel: React.FC<CodexBankedResetPanelProps> = ({
  accountId,
  workspaceId,
  providerId,
  expectedRevision,
}) => {
  const { t, i18n } = useTranslation();
  const queryClient = useQueryClient();
  const [selectedCreditId, setSelectedCreditId] = React.useState<string>("");
  const [consumeConfirmOpen, setConsumeConfirmOpen] = React.useState(false);

  const target = React.useMemo<CodexBankedResetTarget>(
    () => ({ accountId, providerId, expectedRevision }),
    [accountId, expectedRevision, providerId],
  );
  const queryKey = React.useMemo(
    () => resetQueryKey(target, workspaceId),
    [target, workspaceId],
  );

  const statusQuery = useQuery({
    queryKey,
    queryFn: async () => {
      const status = await codexBankedResetApi.getCodexBankedResetStatus(
        target,
        false,
      );
      if (workspaceId && status.workspaceId !== workspaceId) {
        throw new Error(t("codexBankedReset.workspaceChanged"));
      }
      return status;
    },
    staleTime: 60_000,
    retry: false,
  });

  const refreshMutation = useMutation({
    mutationFn: async (target: {
      control: CodexBankedResetTarget;
      workspaceId: string | null | undefined;
    }) => {
      const status = await codexBankedResetApi.getCodexBankedResetStatus(
        target.control,
        true,
      );
      if (target.workspaceId && status.workspaceId !== target.workspaceId) {
        throw new Error(t("codexBankedReset.workspaceChanged"));
      }
      return status;
    },
    onSuccess: (status, target) => {
      queryClient.setQueryData(
        resetQueryKey(target.control, target.workspaceId),
        status,
      );
      if (status.workspaceId && status.workspaceId !== target.workspaceId) {
        queryClient.setQueryData(
          resetQueryKey(target.control, status.workspaceId),
          status,
        );
      }
    },
  });

  const availableCredits = React.useMemo(
    () => selectableBankedResetCredits(statusQuery.data),
    [statusQuery.data],
  );

  React.useEffect(() => {
    if (availableCredits.length === 0) {
      setSelectedCreditId("");
      return;
    }
    if (!availableCredits.some((credit) => credit.id === selectedCreditId)) {
      setSelectedCreditId(availableCredits[0].id);
    }
  }, [availableCredits, selectedCreditId]);

  const consumeOperations = React.useRef(new Map<string, string>());
  const consumeMutation = useMutation({
    mutationFn: (creditId: string) => {
      const key = JSON.stringify([accountId, workspaceId, creditId]);
      const operationId = consumeOperations.current.get(key) ?? crypto.randomUUID();
      consumeOperations.current.set(key, operationId);
      return codexBankedResetApi.consumeCodexBankedReset(target, creditId, operationId);
    },
    onSuccess: async (result, creditId) => {
      if (result.operationStatus === "confirmed") {
        toast.success(t(result.quotaRefreshPending ? "codexBankedReset.refreshPending" : "codexBankedReset.consumeSuccess"));
      } else if (result.operationStatus === "rejected") {
        toast.error(consumeMessage(result.code));
      } else {
        toast.warning(t("codexBankedReset.needsReconcile"));
      }
      if (!creditId && (result.operationStatus === "confirmed" || result.operationStatus === "rejected")) {
        consumeOperations.current.delete(JSON.stringify([accountId, workspaceId, creditId]));
      }
      await Promise.all([
        queryClient.invalidateQueries({ queryKey }),
        queryClient.invalidateQueries({ queryKey: ["codex_reset_operations", target] }),
        queryClient.invalidateQueries({ queryKey: ["codex_oauth", "quota", accountId ?? "default"] }),
      ]);
    },
    onError: (error) => {
      toast.error(error instanceof Error ? error.message : String(error));
    },
  });

  const selectedCredit = availableCredits.find(
    (credit) => credit.id === selectedCreditId,
  );
  const selectedCreditIndex = availableCredits.findIndex(
    (credit) => credit.id === selectedCreditId,
  );
  const selectedCreditTimeSummary = selectedCredit
    ? creditTimeSummary(selectedCredit, t, i18n.language)
    : null;
  const availableCount =
    statusQuery.data?.availableCount ?? availableCredits.length;
  const consumeCreditId = resolveBankedResetConsumeCreditId(
    availableCount,
    selectedCreditId,
    availableCredits,
  );
  const usesAutomaticSelection = consumeCreditId === "";

  const handleConsume = () => {
    if (consumeCreditId === null) return;
    setConsumeConfirmOpen(true);
  };

  const handleConsumeConfirm = () => {
    if (consumeCreditId === null) {
      setConsumeConfirmOpen(false);
      return;
    }
    consumeMutation.mutate(consumeCreditId);
    setConsumeConfirmOpen(false);
  };

  const consumeMessage = (code?: string | null) => {
    if (code === "nothing_to_reset" || code === "nothingToReset")
      return t("codexBankedReset.nothingToReset");
    if (code === "already_redeemed" || code === "alreadyRedeemed")
      return t("codexBankedReset.alreadyRedeemed");
    if (code === "no_credit" || code === "noCredit") return t("codexBankedReset.noCredit");
    return t("codexBankedReset.consumeSuccess");
  };

  const refreshTargetsCurrentAccount =
    refreshMutation.variables?.control === target &&
    (refreshMutation.variables?.workspaceId ?? null) === (workspaceId ?? null);
  const isRefreshing =
    statusQuery.isFetching ||
    (refreshMutation.isPending && refreshTargetsCurrentAccount);

  return (
    <section className="space-y-3 rounded-md border border-border-default bg-muted/20 p-3">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-2">
          <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-emerald-500 text-white">
            <Gift className="h-4 w-4" />
          </div>
          <div className="min-w-0">
            <Label className="text-sm font-medium">
              {t("codexBankedReset.title")}
            </Label>
            <p className="mt-1 text-xs text-muted-foreground">
              {t("codexBankedReset.description")}
            </p>
          </div>
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          className="h-8 w-8 shrink-0"
          onClick={() =>
            refreshMutation.mutate({ control: target, workspaceId })
          }
          disabled={isRefreshing}
          title={t("common.refresh")}
          aria-label={t("common.refresh")}
        >
          <RefreshCw
            className={`h-4 w-4 ${isRefreshing ? "animate-spin" : ""}`}
          />
        </Button>
      </div>

      {statusQuery.isLoading ? (
        <div className="flex items-center justify-center gap-2 py-5 text-sm text-muted-foreground">
          <Loader2 className="h-4 w-4 animate-spin" />
          {t("common.loading")}
        </div>
      ) : statusQuery.error ? (
        <div className="rounded-md border border-destructive/30 bg-destructive/5 p-3 text-sm text-destructive">
          {statusQuery.error instanceof Error
            ? statusQuery.error.message
            : String(statusQuery.error)}
        </div>
      ) : (
        <div className="space-y-3 rounded-md border border-border-default bg-background p-3">
          <div className="flex items-center justify-between gap-3">
            <div>
              <div className="text-xs text-muted-foreground">
                {t("codexBankedReset.available")}
              </div>
              <div className="mt-1 flex items-end gap-1">
                <span className="text-3xl font-semibold leading-none">
                  {availableCount}
                </span>
                <span className="text-xs text-muted-foreground">
                  {t("codexBankedReset.availableUnit")}
                </span>
              </div>
            </div>
            <RotateCcw className="h-5 w-5 text-emerald-600" />
          </div>

          {availableCredits.length > 0 ? (
            <div className="space-y-2">
              <Label className="text-xs text-muted-foreground">
                {t("codexBankedReset.selectedCredit")}
              </Label>
              <Select
                value={selectedCreditId}
                onValueChange={setSelectedCreditId}
              >
                <SelectTrigger>
                  <SelectValue placeholder={t("codexBankedReset.selectCredit")}>
                    {selectedCredit
                      ? creditLabel(selectedCredit, selectedCreditIndex, t)
                      : undefined}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent
                  position="item-aligned"
                  className="w-[22rem] max-w-[calc(100vw-2rem)]"
                >
                  {availableCredits.map((credit, index) => {
                    const summary = creditTimeSummary(credit, t, i18n.language);
                    return (
                      <SelectItem
                        key={credit.id}
                        value={credit.id}
                        className="py-2"
                      >
                        <div className="flex min-w-0 flex-col gap-0.5">
                          <span className="truncate">
                            {creditLabel(credit, index, t)}
                          </span>
                          {summary && (
                            <span className="truncate text-xs text-muted-foreground">
                              {summary}
                            </span>
                          )}
                        </div>
                      </SelectItem>
                    );
                  })}
                </SelectContent>
              </Select>
              {selectedCredit && (
                <div className="rounded-md bg-muted px-3 py-2 text-xs text-muted-foreground">
                  <p>
                    {selectedCredit.description ||
                      t("codexBankedReset.creditFallbackDescription")}
                  </p>
                  {selectedCreditTimeSummary && (
                    <p className="mt-1 font-mono">
                      {selectedCreditTimeSummary}
                    </p>
                  )}
                </div>
              )}
            </div>
          ) : (
            <p className="rounded-md border border-dashed border-border-default px-3 py-4 text-sm text-muted-foreground">
              {availableCount > 0
                ? t("codexBankedReset.detailsUnavailable", {
                    count: availableCount,
                  })
                : t("codexBankedReset.noCredits")}
            </p>
          )}

          <Button
            type="button"
            className="w-full"
            onClick={handleConsume}
            disabled={consumeCreditId === null || consumeMutation.isPending}
          >
            {consumeMutation.isPending ? (
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            ) : (
              <RotateCcw className="mr-2 h-4 w-4" />
            )}
            {t("codexBankedReset.useReset")}
          </Button>
        </div>
      )}
      <ResetBoundaryReconciliation key={JSON.stringify(queryKey)} target={target} />
      <ConfirmDialog
        isOpen={consumeConfirmOpen}
        title={t("codexBankedReset.useReset")}
        message={t(
          usesAutomaticSelection
            ? "codexBankedReset.consumeConfirmAutomatic"
            : "codexBankedReset.consumeConfirm",
        )}
        confirmText={t("codexBankedReset.useReset")}
        cancelText={t("common.cancel")}
        variant="destructive"
        onConfirm={handleConsumeConfirm}
        onCancel={() => setConsumeConfirmOpen(false)}
      />
    </section>
  );
};

export function selectableBankedResetCredits(
  status?: CodexBankedResetStatus,
): CodexBankedResetCredit[] {
  if (status?.detailsAvailable === false || status?.detailsStale === true) {
    return [];
  }
  return (status?.credits ?? []).filter(
    (credit) =>
      credit.status?.trim().toLowerCase() === "available" &&
      credit.idAvailable !== false &&
      Boolean(credit.id?.trim()),
  );
}

export function resolveBankedResetConsumeCreditId(
  availableCount: number,
  selectedCreditId: string,
  availableCredits: CodexBankedResetCredit[],
): string | null {
  const selected = selectedCreditId.trim();
  if (
    selected &&
    availableCredits.some((credit) => credit.id.trim() === selected)
  ) {
    return selected;
  }
  return availableCount > 0 && availableCredits.length === 0 ? "" : null;
}

function creditLabel(
  credit: CodexBankedResetCredit,
  index: number,
  t: ReturnType<typeof useTranslation>["t"],
) {
  const safeIndex = index >= 0 ? index : 0;
  return `${credit.title || t("codexBankedReset.creditFallbackTitle")} #${
    safeIndex + 1
  }`;
}

function creditTimeSummary(
  credit: CodexBankedResetCredit,
  t: ReturnType<typeof useTranslation>["t"],
  locale: string,
) {
  const grantedAt = formatCreditDate(credit.grantedAt, locale);
  const expiresAt = formatCreditDate(credit.expiresAt, locale);
  const parts: string[] = [];
  if (grantedAt) {
    parts.push(`${t("codexBankedReset.creditGrantedAt")} ${grantedAt}`);
  }
  if (expiresAt) {
    parts.push(`${t("codexBankedReset.creditExpiresAt")} ${expiresAt}`);
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

function formatCreditDate(
  value: string | number | null | undefined,
  locale: string,
) {
  if (!value) return null;
  const text = String(value).trim();
  if (!text) return null;
  const numeric = Number(text);
  const date = Number.isFinite(numeric)
    ? new Date(numeric > 10_000_000_000 ? numeric : numeric * 1000)
    : new Date(text);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(locale, {
    year: "2-digit",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export default CodexBankedResetPanel;
