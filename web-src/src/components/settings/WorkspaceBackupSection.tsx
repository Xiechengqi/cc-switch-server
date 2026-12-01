import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Download, RotateCcw } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { HostLockedNotice } from "@/components/settings/HostLocked";
import { apiFetch, jsonFetch } from "@/lib/runtime";
import { useWorkspaceScope } from "@/lib/workspaceScope";
import { extractErrorMessage } from "@/utils/errorUtils";

const base = "/web-api/market/backups";

interface WorkspaceBackups {
  backups: string[];
  restorable: boolean;
}

/**
 * Tenant scope of Settings → Advanced → Backup: the lease's workspace
 * snapshots. Export downloads a zip; restore is offered only while the
 * backend reports the workspace `restorable`. The backup schedule belongs to
 * the host and stays locked.
 */
export function WorkspaceBackupSection() {
  const { t } = useTranslation();
  const { leaseId = "" } = useWorkspaceScope();
  const [data, setData] = useState<WorkspaceBackups | null>(null);
  const [revision, setRevision] = useState(0);
  const [exporting, setExporting] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [confirmId, setConfirmId] = useState<string | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    jsonFetch<WorkspaceBackups>(base, { signal: controller.signal })
      .then((value) => {
        if (!controller.signal.aborted) setData(value);
      })
      .catch((error) => {
        if (controller.signal.aborted) return;
        setData({ backups: [], restorable: false });
        toast.error(extractErrorMessage(error) || String(error));
      });
    return () => controller.abort();
  }, [leaseId, revision]);

  const exportBackup = useCallback(async () => {
    if (exporting) return;
    setExporting(true);
    try {
      const response = await apiFetch(base, { method: "POST" });
      if (!response.ok) throw new Error(t("lease.backupFailed"));
      const url = URL.createObjectURL(await response.blob());
      const link = document.createElement("a");
      link.href = url;
      link.download = `workspace-${leaseId}.zip`;
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      toast.success(t("lease.downloaded"));
      setRevision((n) => n + 1);
    } catch (error) {
      toast.error(extractErrorMessage(error) || t("lease.backupFailed"));
    } finally {
      setExporting(false);
    }
  }, [exporting, leaseId, t]);

  const restore = useCallback(async () => {
    if (!confirmId || restoring) return;
    setRestoring(true);
    try {
      await jsonFetch(`${base}/${encodeURIComponent(confirmId)}/restore`, {
        method: "POST",
      });
      window.location.reload();
    } catch (error) {
      toast.error(
        extractErrorMessage(error) ||
          t("settings.backupManager.restoreFailed", {
            defaultValue: "Restore failed",
          }),
      );
      setRestoring(false);
    }
  }, [confirmId, restoring, t]);

  const backups = data?.backups ?? [];
  const restorable = data?.restorable === true;

  return (
    <div className="space-y-4">
      <HostLockedNotice />

      <div>
        <div className="mb-2 flex items-center justify-between">
          <h4 className="text-sm font-medium">{t("lease.snapshot")}</h4>
          <Button
            variant="outline"
            size="sm"
            className="h-7 px-2 text-xs"
            disabled={exporting || restoring}
            onClick={() => void exportBackup()}
          >
            <Download className="mr-1 h-3 w-3" />
            {t("lease.export")}
          </Button>
        </div>

        {data === null ? (
          <div className="py-2 text-sm text-muted-foreground">
            {t("common.loading")}
          </div>
        ) : backups.length === 0 ? (
          <div className="py-2 text-sm text-muted-foreground">
            {t("settings.backupManager.empty", {
              defaultValue: "No backups yet",
            })}
          </div>
        ) : (
          <>
            {!restorable ? (
              <p className="mb-2 text-xs text-muted-foreground">
                {t("lease.restoreUnavailable")}
              </p>
            ) : null}
            <ul className="max-h-48 space-y-1.5 overflow-y-auto">
              {backups.map((id) => (
                <li
                  key={id}
                  className="flex items-center justify-between gap-2 rounded-lg bg-muted/30 px-3 py-2 text-sm transition-colors hover:bg-muted/50"
                >
                  <span className="min-w-0 flex-1 truncate font-mono text-xs">
                    {id}
                  </span>
                  {restorable ? (
                    <Button
                      variant="ghost"
                      size="sm"
                      className="h-7 shrink-0 px-2 text-xs"
                      disabled={restoring || exporting}
                      onClick={() => setConfirmId(id)}
                    >
                      <RotateCcw className="mr-1 h-3 w-3" />
                      {t("lease.restore")}
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          </>
        )}
      </div>

      <Dialog
        open={!!confirmId}
        onOpenChange={(open) => !open && !restoring && setConfirmId(null)}
      >
        <DialogContent className="max-w-md" zIndex="alert">
          <DialogHeader>
            <DialogTitle>
              {t("settings.backupManager.confirmTitle", {
                defaultValue: "Confirm Restore",
              })}
            </DialogTitle>
            <DialogDescription>{t("lease.restoreConfirm")}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              onClick={() => setConfirmId(null)}
              disabled={restoring}
            >
              {t("common.cancel", { defaultValue: "Cancel" })}
            </Button>
            <Button onClick={() => void restore()} disabled={restoring}>
              {restoring
                ? t("settings.backupManager.restoring", {
                    defaultValue: "Restoring...",
                  })
                : t("lease.restore")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
