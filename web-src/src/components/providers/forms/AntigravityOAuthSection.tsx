import { useId } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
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

export function AntigravityOAuthSection() {
  const { t } = useTranslation();
  const id = useId();
  const auth = useManagedAuth("agy_oauth");
  const session = auth.deviceCode;
  const link = session && googleCodeLink(session.verification_uri);
  return (
    <div className="space-y-3">
      {auth.accounts.map((account) => (
        <div className="flex items-center gap-2" key={account.id}>
          <span>{account.email || account.login || account.id}</span>
          {account.requiresReauthorization && (
            <span className="text-sm text-muted-foreground">{t("agyCode.reauthorize")}</span>
          )}
          <Button type="button" variant="ghost" size="sm" disabled={auth.isRemovingAccount}
            onClick={() => auth.removeAccount(account.id)}>{t("common.delete")}</Button>
        </div>
      ))}
      <Button type="button" variant="outline" disabled={(!session && auth.isAddingAccount) || auth.isSubmittingOauthCallback}
        onClick={() => auth.addAccountWithMode("web_paste")}>
        {t(session ? "agyCode.regenerate" : "agyCode.generate")}
      </Button>
      {session && !link && <p role="alert">{t("agyCode.invalidLink")}</p>}
      {session && link && (
        <form key={session.device_code} className="space-y-2" onSubmit={(event) => {
          event.preventDefault();
          const input = new FormData(event.currentTarget).get("code");
          if (typeof input === "string" && input.trim()) {
            void auth.submitOauthCallback(input.trim()).catch(() => {});
          }
        }}>
          <div className="flex items-start gap-2">
            <a href={link} target="_blank" rel="noopener noreferrer" className="min-w-0 break-all text-primary underline">{link}</a>
            <Button type="button" size="sm" variant="outline"
              onClick={() => void copyText(link).catch(() => toast.error(t("agyCode.copyFailed")))}>{t("accountAuth.copyLink")}</Button>
          </div>
          <label htmlFor={id}>{t("agyCode.code")}</label>
          <Input id={id} name="code" type="password" required maxLength={4096} autoComplete="off" spellCheck={false} />
          <div className="flex gap-2">
            <Button type="submit" disabled={auth.isSubmittingOauthCallback || !auth.isPolling}>{t("agyCode.add")}</Button>
            <Button type="button" variant="outline" onClick={auth.cancelAuth}>{t("common.cancel")}</Button>
          </div>
        </form>
      )}
      {auth.error && <p role="alert" className="text-destructive">{auth.error}</p>}
    </div>
  );
}
