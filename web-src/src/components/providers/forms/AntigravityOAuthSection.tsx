import React from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Label } from "@/components/ui/label";
import { Input } from "@/components/ui/input";
import { isRemoteWebMode, type AgyOAuthClientInput } from "@/lib/api/auth";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Copy, User, X, LogOut } from "lucide-react";
import { copyText } from "@/lib/clipboard";
import { useAntigravityOauth } from "./hooks/useAntigravityOauth";
import {
  logoutAccountsAndClearSelection,
  removeAccountAndUpdateSelection,
} from "./accountSelectionActions";
import { ManagedAuthStatusNotice } from "./ManagedAuthStatusNotice";

export type AntigravityAuthProvider = "agy_oauth" | "antigravity_oauth";

const loginMethods = [
  ["web_paste", "antigravityOauth.webPaste"],
  ["agy_localhost", "antigravityOauth.local"],
  ["hub_localhost", "antigravityOauth.hub"],
] as const;
export type AntigravityLoginMethod = (typeof loginMethods)[number][0];

export function antigravityProviderForMethod(method: AntigravityLoginMethod): AntigravityAuthProvider {
  return method === "hub_localhost" ? "antigravity_oauth" : "agy_oauth";
}

export function AntigravityAuthMethod({
  value, providers, onChange,
}: {
  value: AntigravityLoginMethod;
  providers?: readonly AntigravityAuthProvider[];
  onChange: (method: AntigravityLoginMethod) => void;
}) {
  const { t } = useTranslation();
  const options = loginMethods.filter(
    ([method]) => !providers || providers.includes(antigravityProviderForMethod(method)),
  );
  return (
    <label className="flex flex-col gap-1.5 text-sm font-medium">
      {t("antigravityOauth.authMethod")}
      <select
        className="h-9 w-full rounded-md border bg-background px-3 text-sm font-normal"
        value={value}
        disabled={options.length === 1}
        onChange={(event) => {
          const option = options.find(([method]) => method === event.target.value);
          if (option) onChange(option[0]);
        }}
      >
        {options.map(([method, label]) => (
          <option key={method} value={method}>{t(label)}</option>
        ))}
      </select>
    </label>
  );
}

function googleAuthorizationUrl(value?: string): URL | null {
  if (!value) return null;
  try {
    const url = new URL(value);
    return url.origin === "https://accounts.google.com" && !url.username && !url.password ? url : null;
  } catch {
    return null;
  }
}

function GoogleAuthorizationCode({
  submitting, unconfiguredClientId, onSubmit, onChangeClient,
}: {
  submitting: boolean;
  unconfiguredClientId: string | null;
  onSubmit: (code: string, client?: AgyOAuthClientInput) => void;
  onChangeClient: (client: AgyOAuthClientInput) => void;
}) {
  const { t } = useTranslation();
  const id = React.useId();
  const [input, setInput] = React.useState("");
  const [clientId, setClientId] = React.useState(unconfiguredClientId ?? "");
  const [secret, setSecret] = React.useState("");
  const code = input.trim();
  const invalid = /:\/\/|^code=|\s/.test(code);
  const changingClient = unconfiguredClientId !== null && clientId.trim() !== unconfiguredClientId;
  const missingCredentials = unconfiguredClientId !== null && (!secret.trim() || !clientId.trim());
  const disabled = submitting || missingCredentials || (!changingClient && (!code || invalid));
  const submit = () => {
    if (disabled) return;
    const client = unconfiguredClientId === null ? undefined : { clientId: clientId.trim(), clientSecret: secret.trim() };
    setInput("");
    setSecret("");
    if (changingClient && client) onChangeClient(client);
    else onSubmit(code, client);
  };
  return (
    <div className="space-y-2">
      {!changingClient && <>
        <Label htmlFor={id}>{t("antigravityOauth.code")}</Label>
        <Input id={id} value={input} type="password" autoComplete="off" spellCheck={false}
          aria-invalid={invalid} disabled={submitting} onChange={(event) => setInput(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") { event.preventDefault(); submit(); }
          }}
        />
        {invalid && <p role="alert" className="text-sm text-destructive">{t("antigravityOauth.codeOnly")}</p>}
      </>}
      {unconfiguredClientId !== null && <>
        <p className="text-sm">{t("antigravityOauth.clientSetup")}</p>
        <label className="block space-y-1 text-sm">
          <span>OAuth Client Secret</span>
          <Input type="password" value={secret} disabled={submitting} onChange={e => setSecret(e.target.value)} autoComplete="off" spellCheck={false} />
        </label>
        <details className="text-sm">
          <summary className="cursor-pointer">{t("antigravityOauth.changeClient")}</summary>
          <label className="mt-2 block space-y-1">
            <span>OAuth Client ID</span>
            <Input value={clientId} disabled={submitting} onChange={e => {
              setClientId(e.target.value);
              setSecret("");
            }} autoComplete="off" spellCheck={false} />
          </label>
        </details>
      </>}
      <Button type="button" onClick={submit} disabled={disabled}>
        {t(changingClient ? "antigravityOauth.continueLogin" : "antigravityOauth.complete")}
      </Button>
    </div>
  );
}

interface AntigravityOAuthSectionProps {
  className?: string;
  selectedAccountId?: string | null;
  onAccountSelect?: (accountId: string | null, generation?: number) => void;
  showLoggedInAccounts?: boolean;
  allowDefaultAccountOption?: boolean;
  method: AntigravityLoginMethod;
}

export const AntigravityOAuthSection: React.FC<
  AntigravityOAuthSectionProps
> = ({
  className,
  selectedAccountId,
  onAccountSelect,
  showLoggedInAccounts = false,
  allowDefaultAccountOption = true,
  method,
}) => {
  const { t } = useTranslation();
  const paste = method === "web_paste";
  const remote = isRemoteWebMode();
  const {
    accounts,
    hasAnyAccount,
    isLoadingStatus,
    isFetchingStatus,
    isStatusError,
    pollingState,
    deviceCode,
    error,
    isPolling,
    isAddingAccount,
    isRemovingAccount,
    isSettingDefaultAccount,
    defaultAccountId,
    addAccountWithMode,
    submitPasteCode,
    isSubmittingCode,
    cancelAuth,
    logoutAsync,
    removeAccountAsync,
    setDefaultAccount,
    refetchStatus,
  } = useAntigravityOauth(antigravityProviderForMethod(method));

  const authorizeUrl = googleAuthorizationUrl(deviceCode?.verification_uri);

  const handleAccountSelect = (value: string) => {
    onAccountSelect?.(value === "none" ? null : value);
  };

  const handleRemoveAccount = async (
    accountId: string,
    e: React.MouseEvent,
  ) => {
    e.stopPropagation();
    e.preventDefault();
    try {
      await removeAccountAndUpdateSelection({
        accountId,
        selectedAccountId,
        removeAccount: removeAccountAsync,
        onAccountSelect,
      });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const handleLogout = async () => {
    try {
      await logoutAccountsAndClearSelection({
        logout: logoutAsync,
        onAccountSelect,
      });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  if (isLoadingStatus || isStatusError) {
    return (
      <ManagedAuthStatusNotice
        className={className}
        title={t("antigravityOauth.authStatus", {
          defaultValue: "Antigravity 认证",
        })}
        error={error}
        isError={isStatusError}
        isFetching={isFetchingStatus}
        onRetry={() => void refetchStatus()}
      />
    );
  }

  return (
    <div className={`space-y-4 ${className || ""}`}>
      <div className="flex items-center justify-between">
        <Label>
          {t("antigravityOauth.authStatus", {
            defaultValue: "Antigravity 认证",
          })}
        </Label>
        <Badge
          variant={hasAnyAccount ? "default" : "secondary"}
          className={hasAnyAccount ? "bg-green-500 hover:bg-green-600" : ""}
        >
          {hasAnyAccount
            ? t("antigravityOauth.accountCount", {
                count: accounts.length,
                defaultValue: `${accounts.length} 个账号`,
              })
            : t("antigravityOauth.notAuthenticated", {
                defaultValue: "未认证",
              })}
        </Badge>
      </div>

      {hasAnyAccount && showLoggedInAccounts && (
        <div className="space-y-2">
          <Label className="text-sm text-muted-foreground">
            {t("antigravityOauth.loggedInAccounts", {
              defaultValue: "已登录账号",
            })}
          </Label>
          <div className="space-y-1">
            {accounts.map((account) => (
              <div
                key={account.id}
                className="flex items-center justify-between rounded-md border bg-muted/30 p-2"
              >
                <div className="flex min-w-0 items-center gap-2">
                  <User className="h-5 w-5 shrink-0 text-muted-foreground" />
                  <span className="truncate text-sm font-medium">
                    {account.login}
                  </span>
                  {defaultAccountId === account.id && (
                    <Badge variant="secondary" className="text-xs">
                      {t("antigravityOauth.defaultAccount", {
                        defaultValue: "默认",
                      })}
                    </Badge>
                  )}
                  {selectedAccountId === account.id && (
                    <Badge variant="outline" className="text-xs">
                      {t("antigravityOauth.selected", {
                        defaultValue: "已选中",
                      })}
                    </Badge>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  {defaultAccountId !== account.id && (
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="h-7 px-2 text-xs text-muted-foreground"
                      onClick={() => setDefaultAccount(account.id)}
                      disabled={isSettingDefaultAccount || isAddingAccount}
                    >
                      {t("antigravityOauth.setAsDefault", {
                        defaultValue: "设为默认",
                      })}
                    </Button>
                  )}
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="h-7 w-7 text-muted-foreground hover:text-red-500"
                    onClick={(e) => handleRemoveAccount(account.id, e)}
                    disabled={isRemovingAccount || isAddingAccount}
                    title={t("antigravityOauth.removeAccount", {
                      defaultValue: "移除账号",
                    })}
                  >
                    <X className="h-4 w-4" />
                  </Button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {hasAnyAccount && onAccountSelect && (
        <div className="space-y-2">
          <Label className="text-sm text-muted-foreground">
            {t("antigravityOauth.selectAccount", {
              defaultValue: "选择账号",
            })}
          </Label>
          <Select
            disabled={isAddingAccount}
            value={
              selectedAccountId ??
              (allowDefaultAccountOption ? "none" : undefined)
            }
            onValueChange={handleAccountSelect}
          >
            <SelectTrigger>
              <SelectValue
                placeholder={t("antigravityOauth.selectAccountPlaceholder", {
                  defaultValue: "选择一个 Antigravity 账号",
                })}
              />
            </SelectTrigger>
            <SelectContent>
              {allowDefaultAccountOption && (
                <SelectItem value="none">
                  <span className="text-muted-foreground">
                    {t("antigravityOauth.useDefaultAccount", {
                      defaultValue: "使用默认账号",
                    })}
                  </span>
                </SelectItem>
              )}
              {accounts.map((account) => (
                <SelectItem key={account.id} value={account.id}>
                  <div className="flex items-center gap-2">
                    <User className="h-4 w-4 text-muted-foreground" />
                    <span>{account.login}</span>
                  </div>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}

      {remote && !paste && (
        <p className="text-sm text-muted-foreground">{t("antigravityOauth.localOnly")}</p>
      )}
      {(paste || !remote) && (pollingState === "idle" || pollingState === "error") && (
        <Button type="button" variant="outline" className="w-full" disabled={isAddingAccount}
          onClick={() => addAccountWithMode(paste ? "web_paste" : "localhost")}>
          {pollingState === "error"
            ? t("antigravityOauth.restart")
            : t("antigravityOauth.loginWithGoogle")}
        </Button>
      )}

      {isPolling && deviceCode && (
        <div className="space-y-3 rounded-lg border border-border bg-muted/50 p-4">
          {authorizeUrl ? (
            <>
              <div className="flex min-w-0 items-start gap-2">
                <a href={authorizeUrl.href} target="_blank" rel="noopener noreferrer"
                  aria-label={t("antigravityOauth.openGoogle")}
                  className="max-h-24 min-w-0 flex-1 select-text overflow-y-auto break-all text-sm text-primary underline underline-offset-2">
                  {authorizeUrl.href}
                </a>
                <Button type="button" variant="outline" size="sm" className="shrink-0"
                  onClick={() => void copyText(authorizeUrl.href)
                    .then(() => toast.success(t("common.copied")))
                    .catch((e: Error) => toast.error(e.message))}>
                  <Copy className="h-4 w-4" /> {t("accountAuth.copyLink")}
                </Button>
              </div>
              {deviceCode.flow === "web_paste" ? (
                <>
                  <p className="text-sm">{t("antigravityOauth.pasteHint")}</p>
                  <GoogleAuthorizationCode key={deviceCode.device_code} submitting={isSubmittingCode}
                    unconfiguredClientId={deviceCode.requires_agy_client_config ? authorizeUrl.searchParams.get("client_id") ?? "" : null}
                    onChangeClient={agyOAuthClient => addAccountWithMode("web_paste", { agyOAuthClient })}
                    onSubmit={(code, client) => void submitPasteCode(code, (account) => {
                      onAccountSelect?.(account.id, account.authIdentityGeneration);
                    }, client)}
                  />
                </>
              ) : (
                <p role="status" className="text-sm">{t("antigravityOauth.waitLocal")}</p>
              )}
            </>
          ) : <p role="alert" className="text-sm text-destructive">{t("antigravityOauth.invalidLink")}</p>}
          <Button type="button" variant="outline" onClick={cancelAuth}>{t("common.cancel")}</Button>
        </div>
      )}

      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}

      {hasAnyAccount && (
        <Button
          type="button"
          variant="outline"
          className="w-full"
          onClick={() => void handleLogout()}
          disabled={isAddingAccount}
        >
          <LogOut className="mr-2 h-4 w-4" />
          {t("antigravityOauth.logoutAll", {
            defaultValue: "退出所有账号",
          })}
        </Button>
      )}
    </div>
  );
};

export default AntigravityOAuthSection;
