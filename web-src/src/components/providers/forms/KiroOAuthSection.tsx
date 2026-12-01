import { useWorkspaceCommand } from "@/lib/workspaceScope";
import { useHostLock } from "@/components/settings/HostLocked";
import React from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { toast } from "sonner";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Check,
  Copy,
  ExternalLink,
  FileJson,
  Github,
  Globe2,
  KeyRound,
  Loader2,
  LogOut,
  Plus,
  Sparkles,
  User,
  Upload,
  X,
} from "lucide-react";
import { useKiroOauth } from "./hooks/useKiroOauth";
import { copyText } from "@/lib/clipboard";
import { authApi } from "@/lib/api";
import {
  logoutAccountsAndClearSelection,
  removeAccountAndUpdateSelection,
} from "./accountSelectionActions";
import { ManagedAuthStatusNotice } from "./ManagedAuthStatusNotice";

interface KiroOAuthSectionProps {
  className?: string;
  selectedAccountId?: string | null;
  onAccountSelect?: (accountId: string | null) => void;
  showLoggedInAccounts?: boolean;
}

export const KiroOAuthSection: React.FC<KiroOAuthSectionProps> = ({
  className,
  selectedAccountId,
  onAccountSelect,
  showLoggedInAccounts = false,
}) => {
  const { t } = useTranslation();
  // Reading the host machine's Kiro credentials is host-only: a tenant sees
  // the button locked in place.
  const importLock = useHostLock(
    !useWorkspaceCommand("kiro_import_local_credentials"),
    "sm:col-span-2",
  );
  const [copied, setCopied] = React.useState(false);
  const [copiedCode, setCopiedCode] = React.useState(false);
  const [importMode, setImportMode] = React.useState<
    "credentials" | "api-key" | null
  >(null);
  const [credentialsJson, setCredentialsJson] = React.useState("");
  const [apiKey, setApiKey] = React.useState("");
  const [apiRegion, setApiRegion] = React.useState("us-east-1");
  const [isImporting, setIsImporting] = React.useState(false);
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
    migrationError,
    addAccount,
    addSocialAccount,
    cancelAuth,
    logoutAsync,
    removeAccountAsync,
    setDefaultAccount,
    invalidateAccountViews,
    refetchStatus,
  } = useKiroOauth();

  const handleAccountSelect = (value: string) => {
    onAccountSelect?.(value === "none" ? null : value);
  };

  const accountDisplayName = (account: {
    email?: string | null;
    login: string;
  }) => account.email || account.login;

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

  const copyVerificationUrl = async () => {
    if (!deviceCode?.verification_uri) return;
    await copyText(deviceCode.verification_uri);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const copyUserCode = async () => {
    if (!deviceCode?.user_code) return;
    await copyText(deviceCode.user_code);
    setCopiedCode(true);
    setTimeout(() => setCopiedCode(false), 2000);
  };

  const finishImport = async (accountId: string) => {
    await invalidateAccountViews();
    onAccountSelect?.(accountId);
    setImportMode(null);
    toast.success(
      t("kiroOauth.importSuccess", { defaultValue: "Kiro 凭据已导入" }),
    );
  };

  const importLocalCredentials = async () => {
    setIsImporting(true);
    try {
      const response = await authApi.importKiroLocalCredentials();
      await finishImport(response.account.id);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setIsImporting(false);
    }
  };

  const importCredentials = async () => {
    let credentials: unknown;
    try {
      credentials = JSON.parse(credentialsJson);
    } catch {
      toast.error(
        t("kiroOauth.credentialsInvalid", {
          defaultValue: "credentials.json 不是合法 JSON",
        }),
      );
      return;
    }
    setIsImporting(true);
    try {
      const response = await authApi.importKiroCredentials(credentials);
      setCredentialsJson("");
      await finishImport(response.account.id);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setIsImporting(false);
    }
  };

  const importApiKey = async () => {
    if (!apiKey.trim().startsWith("ksk_")) {
      toast.error(
        t("kiroOauth.apiKeyInvalid", {
          defaultValue: "Kiro API Key 必须以 ksk_ 开头",
        }),
      );
      return;
    }
    setIsImporting(true);
    try {
      const response = await authApi.importKiroApiKey(
        apiKey.trim(),
        apiRegion.trim() || "us-east-1",
      );
      setApiKey("");
      await finishImport(response.account.id);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setIsImporting(false);
    }
  };

  if (isLoadingStatus || isStatusError) {
    return (
      <ManagedAuthStatusNotice
        className={className}
        title={t("kiroOauth.authStatus", {
          defaultValue: "Kiro OAuth 认证",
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
          {t("kiroOauth.authStatus", {
            defaultValue: "Kiro OAuth 认证",
          })}
        </Label>
        <Badge
          variant={hasAnyAccount ? "default" : "secondary"}
          className={hasAnyAccount ? "bg-green-500 hover:bg-green-600" : ""}
        >
          {hasAnyAccount
            ? t("kiroOauth.accountCount", {
                count: accounts.length,
                defaultValue: `${accounts.length} 个账号`,
              })
            : t("kiroOauth.notAuthenticated", {
                defaultValue: "未认证",
              })}
        </Badge>
      </div>

      {hasAnyAccount && showLoggedInAccounts && (
        <div className="space-y-2">
          <Label className="text-sm text-muted-foreground">
            {t("kiroOauth.loggedInAccounts", {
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
                    {accountDisplayName(account)}
                  </span>
                  {defaultAccountId === account.id && (
                    <Badge variant="secondary" className="text-xs">
                      {t("kiroOauth.defaultAccount", {
                        defaultValue: "默认",
                      })}
                    </Badge>
                  )}
                  {selectedAccountId === account.id && (
                    <Badge variant="outline" className="text-xs">
                      {t("kiroOauth.selected", {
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
                      disabled={isSettingDefaultAccount}
                    >
                      {t("kiroOauth.setAsDefault", {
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
                    disabled={isRemovingAccount}
                    title={t("kiroOauth.removeAccount", {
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
            {t("kiroOauth.selectAccount", {
              defaultValue: "选择账号",
            })}
          </Label>
          <Select
            value={selectedAccountId || "none"}
            onValueChange={handleAccountSelect}
          >
            <SelectTrigger>
              <SelectValue
                placeholder={t("kiroOauth.selectAccountPlaceholder", {
                  defaultValue: "选择一个 AWS Builder ID 账号",
                })}
              />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="none">
                <span className="text-muted-foreground">
                  {t("kiroOauth.useDefaultAccount", {
                    defaultValue: "使用默认账号",
                  })}
                </span>
              </SelectItem>
              {accounts.map((account) => (
                <SelectItem key={account.id} value={account.id}>
                  <div className="flex items-center gap-2">
                    <User className="h-4 w-4 text-muted-foreground" />
                    <span>{accountDisplayName(account)}</span>
                  </div>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}

      {migrationError && (
        <div className="rounded-md border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800 dark:border-amber-900/60 dark:bg-amber-950/30 dark:text-amber-200">
          {migrationError}
        </div>
      )}

      {!hasAnyAccount && pollingState === "idle" && (
        <div className="grid gap-2 sm:grid-cols-2">
          <Button
            type="button"
            onClick={addAccount}
            className="sm:col-span-2"
            variant="outline"
          >
            <Sparkles className="mr-2 h-4 w-4" />
            {t("kiroOauth.loginWithKiro", {
              defaultValue: "使用 AWS Builder ID 登录",
            })}
          </Button>
          <Button
            type="button"
            onClick={() => addSocialAccount("google")}
            variant="outline"
          >
            <Globe2 className="mr-2 h-4 w-4" />
            {t("kiroOauth.loginWithGoogle", {
              defaultValue: "使用 Google 登录",
            })}
          </Button>
          <Button
            type="button"
            onClick={() => addSocialAccount("github")}
            variant="outline"
          >
            <Github className="mr-2 h-4 w-4" />
            {t("kiroOauth.loginWithGithub", {
              defaultValue: "使用 GitHub 登录",
            })}
          </Button>
        </div>
      )}

      {hasAnyAccount && pollingState === "idle" && (
        <div className="grid gap-2 sm:grid-cols-2">
          <Button
            type="button"
            onClick={addAccount}
            className="sm:col-span-2"
            variant="outline"
            disabled={isAddingAccount}
          >
            <Plus className="mr-2 h-4 w-4" />
            {t("kiroOauth.addAnotherAccount", {
              defaultValue: "添加 AWS Builder ID 账号",
            })}
          </Button>
          <Button
            type="button"
            onClick={() => addSocialAccount("google")}
            variant="outline"
            disabled={isAddingAccount}
          >
            <Globe2 className="mr-2 h-4 w-4" />
            {t("kiroOauth.addGoogleAccount", {
              defaultValue: "添加 Google 账号",
            })}
          </Button>
          <Button
            type="button"
            onClick={() => addSocialAccount("github")}
            variant="outline"
            disabled={isAddingAccount}
          >
            <Github className="mr-2 h-4 w-4" />
            {t("kiroOauth.addGithubAccount", {
              defaultValue: "添加 GitHub 账号",
            })}
          </Button>
        </div>
      )}

      {pollingState === "idle" && (
        <div className="grid grid-cols-3 gap-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() =>
              setImportMode((mode) =>
                mode === "credentials" ? null : "credentials",
              )
            }
            disabled={isImporting}
          >
            <FileJson className="mr-2 h-4 w-4" />
            {t("kiroOauth.importJson", { defaultValue: "导入 JSON" })}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() =>
              setImportMode((mode) => (mode === "api-key" ? null : "api-key"))
            }
            disabled={isImporting}
          >
            <KeyRound className="mr-2 h-4 w-4" />
            {t("kiroOauth.importApiKey", { defaultValue: "API Key" })}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={importLocalCredentials}
            disabled={importLock.locked || isImporting}
            {...importLock.lockProps}
          >
            {isImporting ? (
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            ) : (
              <Upload className="mr-2 h-4 w-4" />
            )}
            {t("kiroOauth.importLocal", { defaultValue: "本机 Kiro" })}
          </Button>
          {importLock.hint}
        </div>
      )}

      {pollingState === "idle" && importMode === "credentials" && (
        <div className="space-y-2">
          <Textarea
            value={credentialsJson}
            onChange={(event) => setCredentialsJson(event.currentTarget.value)}
            placeholder="credentials.json"
            className="min-h-28 font-mono text-xs"
          />
          <div className="flex justify-end gap-2">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => setImportMode(null)}
            >
              {t("common.cancel", { defaultValue: "取消" })}
            </Button>
            <Button
              type="button"
              size="sm"
              onClick={importCredentials}
              disabled={isImporting || !credentialsJson.trim()}
            >
              {isImporting && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
              {t("common.import", { defaultValue: "导入" })}
            </Button>
          </div>
        </div>
      )}

      {pollingState === "idle" && importMode === "api-key" && (
        <div className="grid gap-2 sm:grid-cols-[1fr_9rem_auto]">
          <Input
            type="password"
            value={apiKey}
            onChange={(event) => setApiKey(event.currentTarget.value)}
            placeholder="ksk_..."
            autoComplete="off"
          />
          <Input
            value={apiRegion}
            onChange={(event) => setApiRegion(event.currentTarget.value)}
            placeholder="us-east-1"
          />
          <Button
            type="button"
            onClick={importApiKey}
            disabled={isImporting || !apiKey.trim()}
          >
            {isImporting && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
            {t("common.import", { defaultValue: "导入" })}
          </Button>
        </div>
      )}

      {isPolling && deviceCode && (
        <div className="space-y-3 rounded-lg border border-border bg-muted/50 p-4">
          <div className="flex items-center justify-center gap-2 text-sm text-muted-foreground">
            <Loader2 className="h-4 w-4 animate-spin" />
            {t("kiroOauth.waitingForBrowser", {
              defaultValue: "请手动打开下方授权链接并完成登录...",
            })}
          </div>
          {deviceCode.user_code && (
            <div className="rounded-md border bg-background/80 p-3">
              <p className="mb-2 text-xs text-muted-foreground">
                {t("kiroOauth.userCodeHint", {
                  defaultValue: "AWS Builder ID 设备验证码：",
                })}
              </p>
              <div className="flex items-center gap-2">
                <code className="flex-1 rounded bg-muted px-3 py-2 text-center text-lg font-semibold tracking-widest">
                  {deviceCode.user_code}
                </code>
                <Button
                  type="button"
                  size="icon"
                  variant="ghost"
                  onClick={copyUserCode}
                  title={t("kiroOauth.copyUserCode", {
                    defaultValue: "复制验证码",
                  })}
                >
                  {copiedCode ? (
                    <Check className="h-4 w-4 text-green-500" />
                  ) : (
                    <Copy className="h-4 w-4" />
                  )}
                </Button>
              </div>
            </div>
          )}
          <div className="rounded-md border bg-background/80 p-3">
            <p className="mb-2 text-xs text-muted-foreground">
              {t("kiroOauth.openLinkHint", {
                defaultValue:
                  "授权链接不会自动打开，请点击或复制后在浏览器中访问：",
              })}
            </p>
            <div className="flex items-center gap-2">
              <a
                href={deviceCode.verification_uri}
                target="_blank"
                rel="noopener noreferrer"
                className="min-w-0 flex-1 truncate text-sm text-blue-500 hover:underline"
                title={deviceCode.verification_uri}
              >
                {deviceCode.verification_uri}
              </a>
              <Button
                type="button"
                size="icon"
                variant="ghost"
                onClick={copyVerificationUrl}
                title={t("kiroOauth.copyLink", {
                  defaultValue: "复制链接",
                })}
              >
                {copied ? (
                  <Check className="h-4 w-4 text-green-500" />
                ) : (
                  <Copy className="h-4 w-4" />
                )}
              </Button>
              <a
                href={deviceCode.verification_uri}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex"
              >
                <Button type="button" variant="outline" size="sm">
                  {t("kiroOauth.openManually", {
                    defaultValue: "打开链接",
                  })}
                  <ExternalLink className="ml-1 h-3 w-3" />
                </Button>
              </a>
            </div>
          </div>
          <div className="text-center">
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={cancelAuth}
            >
              {t("common.cancel", {
                defaultValue: "取消",
              })}
            </Button>
          </div>
        </div>
      )}

      {error && (
        <div className="space-y-2">
          <p className="text-sm text-red-500">{error}</p>
          {pollingState === "error" && (
            <div className="flex gap-2">
              <Button
                type="button"
                onClick={addAccount}
                variant="outline"
                size="sm"
              >
                {t("kiroOauth.retry", {
                  defaultValue: "重试",
                })}
              </Button>
              <Button
                type="button"
                onClick={cancelAuth}
                variant="ghost"
                size="sm"
              >
                {t("common.cancel", {
                  defaultValue: "取消",
                })}
              </Button>
            </div>
          )}
        </div>
      )}

      {hasAnyAccount && accounts.length > 1 && (
        <Button
          type="button"
          variant="outline"
          onClick={() => void handleLogout()}
          disabled={isAddingAccount || isImporting}
          className="w-full text-red-500 hover:bg-red-50 hover:text-red-600 dark:hover:bg-red-950"
        >
          <LogOut className="mr-2 h-4 w-4" />
          {t("kiroOauth.logoutAll", {
            defaultValue: "注销所有账号",
          })}
        </Button>
      )}
    </div>
  );
};

export default KiroOAuthSection;
