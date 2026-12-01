import { useState } from "react";
import {
  Check,
  Copy,
  Eye,
  EyeOff,
  Loader2,
  RotateCcw,
  ShieldAlert,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { copyText } from "@/lib/clipboard";
import { jsonFetch } from "@/lib/runtime";
import { extractErrorMessage } from "@/utils/errorUtils";

/**
 * Tenant scope of Settings → Advanced → API management: rotate the lease API
 * token (`/web-api/market/token`). The host's debug-token capabilities are not
 * reachable by a tenant, so only the lease token is offered here.
 */
export function TenantApiTokenPanel() {
  const { t } = useTranslation();
  const [saving, setSaving] = useState(false);
  const [confirmRotate, setConfirmRotate] = useState(false);
  const [visibleToken, setVisibleToken] = useState<string | null>(null);
  const [tokenRevealed, setTokenRevealed] = useState(false);
  const [copied, setCopied] = useState(false);

  const rotate = async () => {
    setConfirmRotate(false);
    setSaving(true);
    try {
      const { token } = await jsonFetch<{ token: string }>(
        "/web-api/market/token",
        { method: "POST" },
      );
      setVisibleToken(token);
      setTokenRevealed(false);
    } catch (error) {
      toast.error(extractErrorMessage(error) || String(error));
    } finally {
      setSaving(false);
    }
  };

  const copyToken = async () => {
    if (!visibleToken) return;
    try {
      await copyText(visibleToken);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex items-start gap-3 border-b border-border/60 pb-5">
        <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-amber-500" />
        <p className="text-sm leading-6 text-muted-foreground">
          {t("lease.tokenHint")}
        </p>
      </div>

      <div className="space-y-4">
        <Button onClick={() => setConfirmRotate(true)} disabled={saving}>
          {saving ? (
            <Loader2 className="mr-2 h-4 w-4 animate-spin" />
          ) : (
            <RotateCcw className="mr-2 h-4 w-4" />
          )}
          {t("lease.rotate")}
        </Button>
        {visibleToken ? (
          <div className="flex items-center gap-2">
            <code className="min-w-0 flex-1 break-all border bg-muted/30 p-3 text-xs">
              {tokenRevealed
                ? visibleToken
                : `${"•".repeat(24)}${visibleToken.slice(-4)}`}
            </code>
            <Button
              size="icon"
              variant="outline"
              title={t(tokenRevealed ? "common.hide" : "common.show")}
              aria-label={t(tokenRevealed ? "common.hide" : "common.show")}
              onClick={() => setTokenRevealed((current) => !current)}
            >
              {tokenRevealed ? (
                <EyeOff className="h-4 w-4" />
              ) : (
                <Eye className="h-4 w-4" />
              )}
            </Button>
            <Button
              size="icon"
              variant="outline"
              title={t("common.copy")}
              aria-label={t("common.copy")}
              onClick={() => void copyToken()}
            >
              {copied ? (
                <Check className="h-4 w-4" />
              ) : (
                <Copy className="h-4 w-4" />
              )}
            </Button>
            <Button
              size="icon"
              variant="ghost"
              title={t("common.close")}
              aria-label={t("common.close")}
              onClick={() => {
                setVisibleToken(null);
                setTokenRevealed(false);
              }}
            >
              <X className="h-4 w-4" />
            </Button>
          </div>
        ) : null}
      </div>

      <ConfirmDialog
        isOpen={confirmRotate}
        title={t("lease.rotate")}
        message={t("lease.rotateConfirm")}
        confirmText={t("lease.rotate")}
        variant="destructive"
        onConfirm={() => void rotate()}
        onCancel={() => setConfirmRotate(false)}
      />
    </div>
  );
}
