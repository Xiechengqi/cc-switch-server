import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Plus, RefreshCw, User, X } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ManagedAuthAccount } from "@/lib/api/auth";
import { copyText } from "@/lib/clipboard";
import { useManagedAuth } from "./hooks/useManagedAuth";

function googleCodeLink(value: string): string | undefined {
  try {
    const url = new URL(value);
    if (url.origin === "https://accounts.google.com" && !url.username && !url.password &&
        url.pathname === "/o/oauth2/v2/auth" &&
        url.searchParams.get("redirect_uri") === "https://antigravity.google/oauth-callback") {
      return url.href;
    }
  } catch { /* The server must supply an absolute Google authorization URL. */ }
}

interface AntigravityOAuthSectionProps {
  selectedAccountId?: string;
  onAccountSelect?: (account: ManagedAuthAccount) => void;
}

export function AntigravityOAuthSection({ selectedAccountId, onAccountSelect }: AntigravityOAuthSectionProps) {
  const { t } = useTranslation();
  const id = useId();
  const auth = useManagedAuth("agy_oauth");
  const session = auth.deviceCode;
  const link = session && googleCodeLink(session.verification_uri);
  const hasAccounts = auth.accounts.length > 0;
  const availableAccounts = auth.accounts.filter((account) => !account.requiresReauthorization);
  const AuthorizationIcon = session ? RefreshCw : Plus;
  const removeAccountLabel = t("accountAuth.removeAccount");
  return (
    <div className="space-y-4">
      {hasAccounts && !onAccountSelect && (
        <div className="space-y-2">
          <p className="text-sm font-medium leading-none text-muted-foreground">
            {t("accountAuth.loggedInAccounts")}
          </p>
          <ul className="space-y-1">
            {auth.accounts.map((account) => {
              const name = account.email || account.login || account.id;
              return (
                <li
                  className="flex items-center justify-between gap-2 rounded-md border bg-muted/30 p-2"
                  key={account.id}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <User className="h-5 w-5 shrink-0 text-muted-foreground" aria-hidden="true" />
                    <span className="min-w-0 truncate text-sm font-medium" title={name}>
                      {name}
                    </span>
                    {account.requiresReauthorization && (
                      <Badge variant="secondary" className="shrink-0 text-xs">
                        {t("agyCode.reauthorize")}
                      </Badge>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="h-7 w-7 shrink-0 text-muted-foreground hover:text-red-500"
                    aria-label={removeAccountLabel}
                    title={removeAccountLabel}
                    disabled={auth.isRemovingAccount}
                    onClick={() => auth.removeAccount(account.id)}
                  >
                    <X className="h-4 w-4" aria-hidden="true" />
                  </Button>
                </li>
              );
            })}
          </ul>
        </div>
      )}

      {onAccountSelect && availableAccounts.length > 0 && (
        <div className="space-y-2">
          <Label htmlFor={`${id}-account`}>{t("accountAuth.selectAccount")}</Label>
          <Select
            value={availableAccounts.some((account) => account.id === selectedAccountId) ? selectedAccountId : ""}
            onValueChange={(accountId) => {
              const account = availableAccounts.find((item) => item.id === accountId);
              if (account) onAccountSelect(account);
            }}
          >
            <SelectTrigger id={`${id}-account`}>
              <SelectValue placeholder={t("accountAuth.selectAccountPlaceholder")} />
            </SelectTrigger>
            <SelectContent>
              {availableAccounts.map((account) => (
                <SelectItem key={account.id} value={account.id}>
                  {account.email || account.login || account.id}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}

      <div className="space-y-2">
        {hasAccounts && !session && (
          <p className="text-sm font-medium leading-none text-muted-foreground">
            {t("accountAuth.addAnotherAccount")}
          </p>
        )}
        <Button
          type="button"
          variant="outline"
          className="h-auto min-h-9 w-full justify-start whitespace-normal text-left"
          disabled={(!session && auth.isAddingAccount) || auth.isSubmittingOauthCallback}
          onClick={() => auth.addAccountWithMode("web_paste")}
        >
          <AuthorizationIcon className="mr-2 h-4 w-4 shrink-0" aria-hidden="true" />
          {t(session ? "agyCode.regenerate" : "agyCode.generate")}
        </Button>
      </div>

      {session && !link && (
        <p role="alert" className="text-sm text-destructive">{t("agyCode.invalidLink")}</p>
      )}
      {session && link && (
        <form
          key={session.device_code}
          className="space-y-3 rounded-lg border border-border bg-muted/50 p-4"
          onSubmit={(event) => {
            event.preventDefault();
            const input = new FormData(event.currentTarget).get("code");
            if (typeof input === "string" && input.trim()) {
              void auth.submitOauthCallback(input.trim()).then((account) => {
                if (account) onAccountSelect?.(account);
              }).catch(() => {});
            }
          }}
        >
          <div className="flex items-start gap-2">
            <a href={link} target="_blank" rel="noopener noreferrer" className="min-w-0 break-all text-primary underline">{link}</a>
            <Button
              type="button"
              size="sm"
              variant="outline"
              className="shrink-0"
              onClick={() => void copyText(link).catch(() => toast.error(t("agyCode.copyFailed")))}
            >
              {t("accountAuth.copyLink")}
            </Button>
          </div>
          <div className="space-y-2">
            <Label htmlFor={id}>{t("agyCode.code")}</Label>
            <Input id={id} name="code" type="password" required maxLength={4096} autoComplete="off" spellCheck={false} />
          </div>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" disabled={auth.isSubmittingOauthCallback || !auth.isPolling}>{t("agyCode.add")}</Button>
            <Button type="button" variant="outline" onClick={auth.cancelAuth}>{t("common.cancel")}</Button>
          </div>
        </form>
      )}
      {auth.error && <p role="alert" className="text-sm text-destructive">{auth.error}</p>}
    </div>
  );
}
