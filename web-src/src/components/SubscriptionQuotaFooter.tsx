import React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { RefreshCw, AlertCircle, Clock } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import type { AppId } from "@/lib/api";
import { subscriptionApi } from "@/lib/api/subscription";
import {
  subscriptionKeys,
  useSubscriptionQuota,
} from "@/lib/query/subscription";
import type {
  CodexBankedResetQuotaSummary,
  QuotaTier,
  QuotaTierHint,
  SubscriptionInfo,
  SubscriptionQuota,
} from "@/types/subscription";
import { cn } from "@/lib/utils";
import { buildBuddyQuotaSummary } from "@/utils/buddyQuotaSummary";
import {
  PROVIDER_REFRESH_TITLE_KEY,
  resolveQuotaQueriedAt,
} from "@/utils/providerQuotaUi";
import { ProviderQuotaMetaRow } from "@/components/providers/ProviderQuotaMetaRow";
import { extractErrorMessage } from "@/utils/errorUtils";
import { formatOauthQuotaRetryDelay } from "@/lib/query/oauthQuotaSnapshot";

interface SubscriptionQuotaFooterProps {
  appId: AppId;
  inline?: boolean;
  isCurrent?: boolean;
  autoQueryInterval?: number;
}

export type SubscriptionQuotaDisplay = SubscriptionQuota & {
  refreshedAt?: number | null;
  nextRefreshAt?: number | null;
};

interface SubscriptionQuotaViewProps {
  quota: SubscriptionQuotaDisplay | undefined;
  loading: boolean;
  refetch: () => void | Promise<unknown>;
  /** 用于 `subscription.expiredHint` 的 {tool} 插值；解耦了 hook 的 appId */
  appIdForExpiredHint: string;
  inline?: boolean;
  visibleTierNames?: string[];
  buddyUsageSummary?: React.ReactNode;
}

/** 已知 tier 名称的显示映射（官方订阅 + Token Plan 共用） */
export const TIER_I18N_KEYS: Record<string, string> = {
  five_hour: "subscription.fiveHour",
  seven_day: "subscription.sevenDay",
  "30_day": "subscription.thirtyDay",
  seven_day_opus: "subscription.sevenDayOpus",
  // Upstream has occasionally exposed this typo-like key; treat it as Opus.
  seven_day_omelette: "subscription.sevenDayOpus",
  seven_day_sonnet: "subscription.sevenDaySonnet",
  seven_day_fable: "subscription.sevenDayFable",
  // Gemini 模型分类
  gemini_pro: "subscription.geminiPro",
  gemini_flash: "subscription.geminiFlash",
  gemini_flash_lite: "subscription.geminiFlashLite",
  // Token Plan（five_hour 已在上方官方映射中）
  weekly_limit: "subscription.sevenDay",
  // 火山方舟 Agent Plan / Coding Plan 的月窗口
  monthly: "subscription.monthly",
  // GitHub Copilot
  premium: "subscription.copilotPremium",
  // Kiro OAuth
  kiro_agentic_requests: "subscription.kiroAgenticRequests",
  grok_credits: "subscription.grokCredits",
  grok_weekly: "subscription.grokWeekly",
  grok_monthly: "subscription.grokMonthly",
  grok_on_demand: "subscription.grokOnDemand",
  grok_prepaid: "subscription.grokPrepaid",
  grok_frequent: "subscription.grokFrequent",
  grok_occasional: "subscription.grokOccasional",
  grok_spending_limit: "subscription.grokSpendingLimit",
};

/** 根据使用百分比返回颜色 class */
export function utilizationColor(utilization: number): string {
  if (utilization >= 90) return "text-red-500 dark:text-red-400";
  if (utilization >= 70) return "text-orange-500 dark:text-orange-400";
  return "text-green-600 dark:text-green-400";
}

/** 计算倒计时的纯时间字符串，如 "2h30m"、"3d12h" */
export function countdownStr(
  resetsAt: string | null,
  nowMs = Date.now(),
): string | null {
  if (!resetsAt) return null;
  const resetMs = new Date(resetsAt).getTime();
  if (!Number.isFinite(resetMs)) return null;
  const diffMs = resetMs - nowMs;
  if (diffMs <= 0) return null;

  const hours = Math.floor(diffMs / (1000 * 60 * 60));
  const minutes = Math.floor((diffMs % (1000 * 60 * 60)) / (1000 * 60));

  if (hours > 24) {
    const days = Math.floor(hours / 24);
    return `${days}d${hours % 24}h`;
  }
  if (hours > 0) return `${hours}h${minutes}m`;
  return `${minutes}m`;
}

/** 格式化订阅到期倒计时，如 "expire in 12d"。 */
export function formatExpireDistance(
  expiresAt: string | null | undefined,
  nowMs = Date.now(),
  t?: (key: string, options?: Record<string, unknown>) => string,
): string {
  if (!expiresAt) return t ? t("subscription.expiryUnknown") : "expire unknown";
  const expiresMs = new Date(expiresAt).getTime();
  if (!Number.isFinite(expiresMs))
    return t ? t("subscription.expiryUnknown") : "expire unknown";
  const diffMs = expiresMs - nowMs;
  if (diffMs <= 0) return t ? t("subscription.expired") : "expired";

  const minutes = Math.max(1, Math.floor(diffMs / (1000 * 60)));
  if (minutes < 60) {
    const time = `${minutes}m`;
    return t ? t("subscription.expiresIn", { time }) : `expire in ${time}`;
  }

  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const time = `${hours}h`;
    return t ? t("subscription.expiresIn", { time }) : `expire in ${time}`;
  }

  const time = `${Math.floor(hours / 24)}d`;
  return t ? t("subscription.expiresIn", { time }) : `expire in ${time}`;
}

export function formatSubscriptionExpirySummary(
  subscription: SubscriptionInfo,
  t?: (key: string, options?: Record<string, unknown>) => string,
  nowMs = Date.now(),
): string | null {
  if (subscription.expiresAt) {
    const expiry = formatExpireDistance(subscription.expiresAt, nowMs, t);
    if (!subscription.expiryStale) return expiry;
    return `${expiry} ${t ? t("subscription.expiryCached") : "cached"}`;
  }
  if (subscription.expiryCapability === "automatic_or_manual") {
    return t
      ? t("subscription.expiryManualNotSet")
      : "subscription expiry not set";
  }
  switch (subscription.expiryAvailability) {
    case "upstream_not_provided":
      return t
        ? t("subscription.expiryNotProvided")
        : "subscription expiry not provided";
    case "anti_bot_challenge":
      return t
        ? t("subscription.expiryAntiBotChallenge")
        : "subscription probe blocked by an upstream challenge";
    case "unauthorized":
      return t
        ? t("subscription.expiryUnauthorized")
        : "reconnect the OpenAI account";
    case "forbidden":
      return t
        ? t("subscription.expiryForbidden")
        : "subscription probe forbidden upstream";
    case "rate_limited":
      return t
        ? t("subscription.expiryRateLimited")
        : "subscription probe rate limited";
    case "upstream_error":
    case "network_error":
    case "parse_error":
      return t
        ? t("subscription.expiryUnavailable")
        : "subscription expiry unavailable";
    case "workspace_unverified":
      return t
        ? t("subscription.expiryWorkspaceUnverified")
        : "verify or select workspace";
    default:
      return subscription.expiryCapability === "not_applicable"
        ? null
        : t
          ? t("subscription.expiryUnknown")
          : "expire unknown";
  }
}

export function formatBankedResetSummary(
  summary: CodexBankedResetQuotaSummary | null | undefined,
  t?: (key: string, options?: Record<string, unknown>) => string,
  nowMs = Date.now(),
): string | null {
  if (!summary) return null;
  const availableCredits = (summary.credits ?? []).filter(
    (credit) => credit.status?.trim().toLowerCase() === "available",
  );
  const availableCount =
    typeof summary.availableCount === "number" &&
    Number.isFinite(summary.availableCount) &&
    summary.availableCount >= 0
      ? Math.floor(summary.availableCount)
      : availableCredits.length;
  if (availableCount <= 0) return null;

  const countText = t
    ? t("codexBankedReset.compactAvailable", { count: availableCount })
    : `Banked Reset ${availableCount}`;
  if (summary.detailsAvailable === false || summary.detailsStale === true) {
    const detailText = t
      ? t("codexBankedReset.compactDetailsUnavailable")
      : "details unavailable";
    return `${countText} · ${detailText}`;
  }

  const expiries = [
    summary.nextExpiresAt,
    ...availableCredits.map((credit) => credit.expiresAt),
  ]
    .map(normalizeBankedResetExpiry)
    .filter((value): value is { timestamp: number; text: string } =>
      Boolean(value),
    )
    .sort((left, right) => left.timestamp - right.timestamp)
    .filter(
      (value, index, values) =>
        index === 0 || value.timestamp !== values[index - 1].timestamp,
    )
    .map((value) => countdownStr(value.text, nowMs))
    .filter((value): value is string => Boolean(value))
    .slice(0, 3);
  if (expiries.length === 0) return countText;
  const expiryText = t
    ? t("codexBankedReset.compactExpiries", { times: expiries.join(" / ") })
    : `expires ${expiries.join(" / ")}`;
  return `${countText} · ${expiryText}`;
}

function normalizeBankedResetExpiry(
  value: string | number | null | undefined,
): { timestamp: number; text: string } | null {
  if (value == null) return null;
  const numeric = typeof value === "number" ? value : Number(value);
  const timestamp = Number.isFinite(numeric)
    ? numeric < 10_000_000_000
      ? numeric * 1000
      : numeric
    : new Date(String(value)).getTime();
  if (!Number.isFinite(timestamp)) return null;
  return { timestamp, text: new Date(timestamp).toISOString() };
}

/** 格式化重置时间为倒计时文本（带 i18n 模板） */
function formatResetTime(
  resetsAt: string | null,
  t: (key: string, options?: Record<string, string>) => string,
): string | null {
  const time = countdownStr(resetsAt);
  if (!time) return null;
  return t("subscription.resetsIn", { time });
}

/** 不需要在 inline 模式显示的 tier */
const HIDDEN_INLINE_TIERS = new Set(["seven_day_sonnet", "seven_day_omelette"]);
// Grok task counters are feature limits, not token/credit usage.
const SUPPRESSED_TIERS = new Set([
  "seven_day_omelette",
  "grok_frequent",
  "grok_occasional",
]);

const COMPACT_TIER_LABELS: Record<string, string> = {
  five_hour: "5h",
  seven_day: "7d",
  weekly_limit: "7d",
  "30_day": "30d",
  monthly: "30d",
  seven_day_opus: "7d Opus",
  seven_day_omelette: "7d Opus",
  seven_day_sonnet: "7d Sonnet",
  seven_day_fable: "Fable 7d",
  premium: "Premium",
  kiro_agentic_requests: "Kiro",
  grok_credits: "Credits",
  grok_weekly: "Weekly",
  grok_monthly: "Monthly",
  grok_on_demand: "On-demand",
  grok_prepaid: "Prepaid",
  grok_frequent: "Frequent",
  grok_occasional: "Occasional",
  grok_spending_limit: "Limit",
  cursor_credits: "Usage",
  cursor_included_usage: "Usage",
};

function formatCompactNumber(value: number): string {
  return new Intl.NumberFormat("en-US", {
    maximumFractionDigits: value % 1 === 0 ? 0 : 2,
    useGrouping: false,
  }).format(value);
}

function formatCompactTierAmount(tier: QuotaTier): string | null {
  const used = tier.used;
  const limit = tier.limit;
  if (
    typeof used === "number" &&
    Number.isFinite(used) &&
    typeof limit === "number" &&
    Number.isFinite(limit)
  ) {
    const unit = tier.unit?.trim().toUpperCase();
    if (unit === "USD") {
      return `$${formatCompactNumber(used)}/$${formatCompactNumber(limit)}`;
    }
    const suffix = tier.unit?.trim() ? ` ${tier.unit.trim()}` : "";
    return `${formatCompactNumber(used)}/${formatCompactNumber(limit)}${suffix}`;
  }

  if (
    typeof tier.usedValueUsd === "number" &&
    Number.isFinite(tier.usedValueUsd) &&
    typeof tier.maxValueUsd === "number" &&
    Number.isFinite(tier.maxValueUsd)
  ) {
    return `$${formatCompactNumber(tier.usedValueUsd)}/$${formatCompactNumber(
      tier.maxValueUsd,
    )}`;
  }

  return null;
}

function normalizedTierIdentity(value: string | null | undefined): string {
  const normalized = value?.trim().toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (!normalized) return "";
  if (
    normalized === "sevendayfable" ||
    normalized === "fable7d" ||
    normalized === "fable7day"
  ) {
    return "seven_day_fable";
  }
  return normalized;
}

function tierIdentityKeys(
  tier: Pick<QuotaTier, "name" | "label" | "capacityPool"> | QuotaTierHint,
): string[] {
  const keys = new Set<string>();
  const capacityPool = tier.capacityPool?.trim().toLowerCase();
  if (capacityPool) keys.add(`pool:${capacityPool}`);
  const name = normalizedTierIdentity(tier.name);
  if (name) keys.add(`tier:${name}`);
  const label = normalizedTierIdentity(tier.label);
  if (label) keys.add(`tier:${label}`);
  return [...keys];
}

function visibleUnobservedQuotaTiers(
  quota: SubscriptionQuota,
): QuotaTierHint[] {
  const observedKeys = new Set(
    (quota.tiers ?? []).flatMap((tier) => tierIdentityKeys(tier)),
  );
  const emittedKeys = new Set<string>();
  return (quota.unobservedTiers ?? []).filter((hint) => {
    const keys = tierIdentityKeys(hint);
    if (keys.some((key) => observedKeys.has(key))) return false;
    if (keys.some((key) => emittedKeys.has(key))) return false;
    keys.forEach((key) => emittedKeys.add(key));
    return true;
  });
}

function unobservedTierLabel(
  tier: QuotaTierHint,
  t?: (key: string, options?: Record<string, unknown>) => string,
): string {
  return (
    tier.label?.trim() ||
    COMPACT_TIER_LABELS[tier.name] ||
    (t && TIER_I18N_KEYS[tier.name] ? t(TIER_I18N_KEYS[tier.name]) : tier.name)
  );
}

export function formatUnobservedQuotaTier(
  tier: QuotaTierHint,
  t?: (key: string, options?: Record<string, unknown>) => string,
): string {
  const state = t
    ? t("subscription.awaitingObservation")
    : "awaiting observation";
  return `${unobservedTierLabel(tier, t)} ${state}`;
}

export function formatCompactTier(
  tier: QuotaTier,
  t?: (key: string, options?: Record<string, unknown>) => string,
  nowMs = Date.now(),
  percentDigits = 0,
): string {
  const label =
    tier.label?.trim() ||
    COMPACT_TIER_LABELS[tier.name] ||
    (t && TIER_I18N_KEYS[tier.name] ? t(TIER_I18N_KEYS[tier.name]) : tier.name);
  const buddyPackage = /^codebuddy_package_[1-9]\d*$/.test(tier.name);
  const amount = formatCompactTierAmount(tier);
  const countdown = countdownStr(
    buddyPackage ? tier.resetsAt || tier.expiresAt || null : tier.resetsAt,
    nowMs,
  );
  if (buddyPackage && amount) return [label, amount, countdown].filter(Boolean).join(" ");
  const utilization = buddyPackage && tier.utilization > 0 && tier.utilization < 0.1
    ? "<0.1%"
    : `${buddyPackage ? Math.round(tier.utilization * 10) / 10 : Number(tier.utilization.toFixed(percentDigits))}%`;
  return [label, amount, utilization, countdown].filter(Boolean).join(" ");
}

export function formatQuotaSummary(
  quota: SubscriptionQuota,
  tiers: QuotaTier[],
  t?: (key: string, options?: Record<string, unknown>) => string,
  nowMs = Date.now(),
  unobservedTiers = visibleUnobservedQuotaTiers(quota),
): string {
  const resolvedPlanLabel =
    quota.subscription?.planLabel?.trim() || quota.credentialMessage?.trim();
  const planLabel =
    resolvedPlanLabel && quota.subscription?.planStale
      ? `${resolvedPlanLabel} ${t ? t("subscription.planCached") : "(cached)"}`
      : resolvedPlanLabel;
  const segments = [
    planLabel,
    quota.subscription
      ? formatSubscriptionExpirySummary(quota.subscription, t, nowMs)
      : null,
    ...tiers.map((tier) => formatCompactTier(tier, t, nowMs, quota.tool === "kimi_code" ? 2 : 0)),
    ...unobservedTiers.map((tier) => formatUnobservedQuotaTier(tier, t)),
    formatBankedResetSummary(quota.bankedReset, t, nowMs),
    quota.quotaStatus === "valid_non_numeric"
      ? t
        ? t("subscription.numericQuotaNotExposed")
        : "numeric quota not exposed"
      : quota.quotaStatus === "partial"
        ? t
          ? t("subscription.quotaPartial")
          : "partial quota data"
        : null,
  ].filter((segment): segment is string => Boolean(segment));

  return segments.join(" · ");
}

/** 格式化相对时间（与 UsageFooter 一致） */
export function formatRelativeTime(
  timestamp: number,
  now: number,
  t: (key: string, options?: { count?: number }) => string,
): string {
  const diff = Math.floor((now - timestamp) / 1000);
  if (diff < 60) return t("usage.justNow");
  if (diff < 3600)
    return t("usage.minutesAgo", { count: Math.floor(diff / 60) });
  if (diff < 86400)
    return t("usage.hoursAgo", { count: Math.floor(diff / 3600) });
  return t("usage.daysAgo", { count: Math.floor(diff / 86400) });
}

/**
 * 纯展示组件：渲染 SubscriptionQuota 的 5 种状态（not_found / parse_error /
 * expired / API 失败 / 成功），支持 inline / expanded 两种布局。
 *
 * 数据源由调用方 hook 注入，方便不同的额度后端复用同一套渲染逻辑：
 * - `SubscriptionQuotaFooter`（CLI 凭据路径，by appId）
 * - `CodexOauthQuotaFooter`（tokenswitch 自管 OAuth 路径，by ChatGPT account）
 */
export const SubscriptionQuotaView: React.FC<SubscriptionQuotaViewProps> = ({
  quota,
  loading,
  refetch,
  appIdForExpiredHint,
  inline = false,
  visibleTierNames,
  buddyUsageSummary,
}) => {
  const { t } = useTranslation();
  const refreshTitle = t(PROVIDER_REFRESH_TITLE_KEY, {
    defaultValue: "供应商信息刷新",
  });
  const [lastManualRefreshAt, setLastManualRefreshAt] = React.useState<
    number | null
  >(null);
  const [manualRefreshLoading, setManualRefreshLoading] = React.useState(false);
  const effectiveLoading = loading || manualRefreshLoading;

  const handleRefresh = React.useCallback(async () => {
    if (manualRefreshLoading) return;
    setManualRefreshLoading(true);
    try {
      await refetch();
      setLastManualRefreshAt(Date.now());
    } catch (error) {
      toast.error(extractErrorMessage(error) || t("subscription.queryFailed"));
    } finally {
      setManualRefreshLoading(false);
    }
  }, [manualRefreshLoading, refetch, t]);

  React.useEffect(() => {
    const serverRefreshedAt = quota?.refreshedAt ?? quota?.queriedAt;
    if (serverRefreshedAt && serverRefreshedAt > 0) {
      setLastManualRefreshAt(null);
    }
  }, [quota?.queriedAt, quota?.refreshedAt]);

  const displayQueriedAt = resolveQuotaQueriedAt(
    quota?.refreshedAt ?? quota?.queriedAt,
    lastManualRefreshAt,
  );

  // 定期更新相对时间显示
  const [now, setNow] = React.useState(Date.now());
  React.useEffect(() => {
    if (
      !displayQueriedAt &&
      !quota?.subscription?.expiresAt &&
      !quota?.tiers?.some((tier) => tier.resetsAt || tier.expiresAt) &&
      !quota?.nextRefreshAt
    ) {
      return;
    }
    const interval = setInterval(() => setNow(Date.now()), 30000);
    return () => clearInterval(interval);
  }, [
    displayQueriedAt,
    quota?.nextRefreshAt,
    quota?.subscription?.expiresAt,
    quota?.tiers,
  ]);

  const retryDelay = formatOauthQuotaRetryDelay(quota?.nextRefreshAt, now);
  const retryText = retryDelay
    ? t("subscription.retryAfter", { time: retryDelay })
    : null;

  if (!quota) return null;
  if (quota.credentialStatus === "not_found" && !retryDelay) return null;

  // 凭据过期
  if (quota.credentialStatus === "expired" && !quota.success) {
    const expiredStatusText = [t("subscription.expired"), retryText]
      .filter(Boolean)
      .join(" · ");
    const expiredRefreshDisabled = effectiveLoading || Boolean(retryDelay);
    const expiredRefreshTitle = retryText || refreshTitle;
    if (inline) {
      return (
        <div className="inline-flex min-w-0 max-w-full flex-wrap items-center gap-2 text-xs rounded-lg border border-amber-200 dark:border-amber-800 bg-amber-50 dark:bg-amber-900/20 px-3 py-2 shadow-sm">
          <div className="flex min-w-0 items-center gap-1.5 text-amber-600 dark:text-amber-400">
            <AlertCircle size={12} />
            <span className="break-words">{expiredStatusText}</span>
          </div>
          <button
            onClick={() => void handleRefresh()}
            disabled={expiredRefreshDisabled}
            className="p-1 rounded hover:bg-muted transition-colors disabled:opacity-50 flex-shrink-0"
            title={expiredRefreshTitle}
          >
            <RefreshCw
              size={12}
              className={effectiveLoading ? "animate-spin" : ""}
            />
          </button>
        </div>
      );
    }
    return (
      <div className="mt-3 rounded-xl border border-amber-200 dark:border-amber-800 bg-amber-50 dark:bg-amber-900/20 px-4 py-3 shadow-sm">
        <div className="flex items-center justify-between gap-2 text-xs">
          <div className="flex items-center gap-2 text-amber-600 dark:text-amber-400">
            <AlertCircle size={14} />
            <div>
              <span className="font-medium">{t("subscription.expired")}</span>
              <span className="ml-2 text-amber-500/70 dark:text-amber-400/70">
                {t("subscription.expiredHint", { tool: appIdForExpiredHint })}
              </span>
              {retryText && (
                <span className="ml-2 text-amber-500/70 dark:text-amber-400/70">
                  {retryText}
                </span>
              )}
            </div>
          </div>
          <button
            onClick={() => void handleRefresh()}
            disabled={expiredRefreshDisabled}
            className="p-1 rounded hover:bg-amber-100 dark:hover:bg-amber-800/30 transition-colors disabled:opacity-50 flex-shrink-0"
            title={expiredRefreshTitle}
          >
            <RefreshCw
              size={12}
              className={effectiveLoading ? "animate-spin" : ""}
            />
          </button>
        </div>
      </div>
    );
  }

  // API 调用失败
  if (!quota.success) {
    const credentialError =
      quota.credentialStatus === "parse_error"
        ? quota.error || t("subscription.credentialParseFailed")
        : quota.credentialStatus === "not_found"
          ? quota.error || t("subscription.queryFailed")
          : quota.error;
    const subscriptionSummary = quota.subscription
      ? formatQuotaSummary(quota, [], t, now)
      : null;
    const hasQueryError = Boolean(credentialError) || !subscriptionSummary;
    const statusText = [
      credentialError || (hasQueryError ? t("subscription.queryFailed") : null),
      subscriptionSummary,
      retryText,
    ]
      .filter(Boolean)
      .join(" · ");
    const refreshDisabled = effectiveLoading || Boolean(retryDelay);
    const failureRefreshTitle = retryText || refreshTitle;
    if (inline) {
      return (
        <div className="inline-flex min-w-0 max-w-full flex-wrap items-center gap-2 text-xs rounded-lg border border-border-default bg-card px-3 py-2 shadow-sm">
          <div
            className={cn(
              "flex min-w-0 items-center gap-1.5",
              hasQueryError
                ? "text-red-500 dark:text-red-400"
                : "text-muted-foreground",
            )}
          >
            {hasQueryError ? <AlertCircle size={12} /> : <Clock size={12} />}
            <span className="break-words">{statusText}</span>
          </div>
          <button
            onClick={() => void handleRefresh()}
            disabled={refreshDisabled}
            className="p-1 rounded hover:bg-muted transition-colors disabled:opacity-50 flex-shrink-0"
            title={failureRefreshTitle}
          >
            <RefreshCw
              size={12}
              className={effectiveLoading ? "animate-spin" : ""}
            />
          </button>
        </div>
      );
    }
    return (
      <div className="mt-3 rounded-xl border border-border-default bg-card px-4 py-3 shadow-sm">
        <div className="flex items-center justify-between gap-2 text-xs">
          <div
            className={cn(
              "flex items-center gap-2",
              hasQueryError
                ? "text-red-500 dark:text-red-400"
                : "text-muted-foreground",
            )}
          >
            {hasQueryError ? <AlertCircle size={14} /> : <Clock size={14} />}
            <span>{statusText}</span>
          </div>
          <button
            onClick={() => void handleRefresh()}
            disabled={refreshDisabled}
            className="p-1 rounded hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors disabled:opacity-50 flex-shrink-0"
            title={failureRefreshTitle}
          >
            <RefreshCw
              size={12}
              className={effectiveLoading ? "animate-spin" : ""}
            />
          </button>
        </div>
      </div>
    );
  }

  // 成功获取数据
  const allowUnknownTierNames =
    appIdForExpiredHint === "antigravity_oauth" ||
    appIdForExpiredHint === "agy_oauth" ||
    appIdForExpiredHint === "kimi_code" ||
    appIdForExpiredHint === "grok_oauth";
  const buddy = appIdForExpiredHint === "workbuddy_oauth" || appIdForExpiredHint === "codebuddy_oauth";
  const tiers = (quota.tiers || []).filter((tier) => {
    if (!allowUnknownTierNames && !(tier.name in TIER_I18N_KEYS)
      && !(buddy && /^codebuddy_package_[1-9]\d*$/.test(tier.name))) return false;
    if (visibleTierNames && !visibleTierNames.includes(tier.name)) return false;
    return true;
  });
  const inlineTiers = tiers.filter(
    (tier) =>
      !HIDDEN_INLINE_TIERS.has(tier.name) && !SUPPRESSED_TIERS.has(tier.name),
  );
  const summaryTiers = inline
    ? inlineTiers
    : tiers.filter((tier) => !SUPPRESSED_TIERS.has(tier.name));
  const unobservedTiers = visibleUnobservedQuotaTiers(quota).filter((tier) => {
    if (!allowUnknownTierNames && !(tier.name in TIER_I18N_KEYS)) return false;
    if (visibleTierNames && !visibleTierNames.includes(tier.name)) return false;
    return !SUPPRESSED_TIERS.has(tier.name);
  });
  const summaryUnobservedTiers = inline
    ? unobservedTiers.filter((tier) => !HIDDEN_INLINE_TIERS.has(tier.name))
    : unobservedTiers;
  const buddySummary = buddy ? buildBuddyQuotaSummary(summaryTiers, t, now,
    quota.quotaStatus === "partial" || summaryUnobservedTiers.length > 0
      || (quota.staleTierNames?.length ?? 0) > 0) : null;
  const summaryText = buddy
    ? [
        buddySummary?.text,
        ...summaryUnobservedTiers.map((tier) => formatUnobservedQuotaTier(tier, t)),
        quota.quotaStatus === "partial" ? t("subscription.quotaPartial") : null,
      ].filter(Boolean).join(" · ") || t("subscription.numericQuotaNotExposed")
    : formatQuotaSummary(quota, summaryTiers, t, now, summaryUnobservedTiers);
  const fablePoolHelp =
    summaryTiers.some((tier) => tier.name === "seven_day_fable") ||
    summaryUnobservedTiers.some((tier) => tier.name === "seven_day_fable")
    ? t("subscription.fablePoolHelp")
    : undefined;
  if (tiers.length === 0 && unobservedTiers.length === 0 && !summaryText)
    return null;

  if (buddy) {
    return (
      <div className="flex min-w-0 items-start justify-between gap-2 text-xs">
        <span className="min-w-0 break-words" title={buddySummary?.details}>
          {summaryText}
          {buddyUsageSummary ? <> · {buddyUsageSummary}</> : null}
        </span>
        <button
          type="button"
          onClick={(event) => {
            event.stopPropagation();
            void handleRefresh();
          }}
          disabled={effectiveLoading}
          className="flex-shrink-0 rounded p-1 text-muted-foreground transition-colors hover:bg-muted disabled:opacity-50"
          title={refreshTitle}
        >
          <RefreshCw size={12} className={effectiveLoading ? "animate-spin" : ""} />
        </button>
      </div>
    );
  }

  // ── inline 模式：紧凑两行显示 ──
  if (inline) {
    return (
      <div className="flex min-w-0 max-w-full flex-col items-end gap-1 text-xs">
        {/* 第一行：查询时间 + 刷新 */}
        <ProviderQuotaMetaRow
          timeLabel={
            displayQueriedAt
              ? formatRelativeTime(displayQueriedAt, now, t)
              : t("provider.quotaNeverUpdated", { defaultValue: "从未更新" })
          }
          loading={effectiveLoading}
          onRefresh={(event) => {
            event.stopPropagation();
            void handleRefresh();
          }}
          refreshTitle={refreshTitle}
        />

        {/* 第二行：plan · expire · tiers */}
        <div
          className="min-w-0 max-w-full text-right text-[10px] font-medium text-gray-700 dark:text-gray-200 break-words"
          title={fablePoolHelp}
        >
          {summaryText}
        </div>
      </div>
    );
  }

  // ── 展开模式：详细信息 ──
  return (
    <div className="mt-3 rounded-xl border border-border-default bg-card px-4 py-3 shadow-sm">
      <div className="flex items-center justify-between mb-2">
        <span className="text-xs text-gray-500 dark:text-gray-400 font-medium">
          {t("subscription.title", { defaultValue: "Subscription Quota" })}
        </span>
        <div className="flex items-center gap-2">
          {displayQueriedAt && (
            <span className="text-[10px] text-muted-foreground/70 flex items-center gap-1">
              <Clock size={10} />
              {formatRelativeTime(displayQueriedAt, now, t)}
            </span>
          )}
          <button
            onClick={() => void handleRefresh()}
            disabled={effectiveLoading}
            className="p-1 rounded hover:bg-muted transition-colors disabled:opacity-50"
            title={refreshTitle}
          >
            <RefreshCw
              size={12}
              className={effectiveLoading ? "animate-spin" : ""}
            />
          </button>
        </div>
      </div>

      {summaryText && (
        <div
          className="mb-2 text-xs font-medium text-gray-700 dark:text-gray-200 break-words"
          title={fablePoolHelp}
        >
          {summaryText}
        </div>
      )}

      {tiers.length > 0 && (
        <div className="flex flex-col gap-2">
          {tiers
            .filter((tier) => !SUPPRESSED_TIERS.has(tier.name))
            .map((tier) => (
              <TierBar key={tier.name} tier={tier} t={t} percentDigits={quota.tool === "kimi_code" ? 2 : 0} />
            ))}
        </div>
      )}

      {unobservedTiers.length > 0 && (
        <div className="mt-2 flex flex-col gap-2">
          {unobservedTiers.map((tier) => (
            <UnobservedTierRow key={tier.capacityPool || tier.name} tier={tier} t={t} />
          ))}
        </div>
      )}

      {/* 超额使用 */}
      {quota.extraUsage?.isEnabled && (
        <div className="mt-2 pt-2 border-t border-border-default text-xs text-gray-500 dark:text-gray-400">
          <span className="font-medium">{t("subscription.extraUsage")}: </span>
          <span className="tabular-nums">
            {quota.extraUsage.currency === "USD" ? "$" : ""}
            {(quota.extraUsage.usedCredits ?? 0).toFixed(2)}
            {quota.extraUsage.monthlyLimit != null && (
              <>
                {" "}
                / {quota.extraUsage.currency === "USD" ? "$" : ""}
                {quota.extraUsage.monthlyLimit.toFixed(2)}
              </>
            )}
          </span>
        </div>
      )}
    </div>
  );
};

const UnobservedTierRow: React.FC<{
  tier: QuotaTierHint;
  t: (key: string, options?: Record<string, unknown>) => string;
}> = ({ tier, t }) => {
  const help =
    tier.name === "seven_day_fable"
      ? t("subscription.fablePoolHelp")
      : undefined;
  return (
    <div
      className="flex items-center gap-3 text-xs text-muted-foreground"
      title={help}
    >
      <span className="min-w-0 font-medium" style={{ width: "25%" }}>
        {unobservedTierLabel(tier, t)}
      </span>
      <div className="flex flex-1 items-center gap-1.5">
        <Clock size={11} aria-hidden="true" />
        <span>{t("subscription.awaitingObservation")}</span>
      </div>
    </div>
  );
};

/** inline 模式下的单个 tier 显示 */
export const TierBadge: React.FC<{
  tier: QuotaTier;
  t: (key: string, options?: Record<string, unknown>) => string;
}> = ({ tier, t }) => {
  if (/^codebuddy_package_[1-9]\d*$/.test(tier.name)) {
    return <span className="text-xs break-words">{formatCompactTier(tier, t)}</span>;
  }
  const label =
    tier.label?.trim() ||
    (TIER_I18N_KEYS[tier.name] ? t(TIER_I18N_KEYS[tier.name]) : tier.name);
  const countdown = countdownStr(tier.resetsAt);

  const hasUsd = tier.usedValueUsd != null && tier.maxValueUsd != null;

  return (
    <div className="inline-flex max-w-full flex-wrap items-center gap-x-0.5 gap-y-0 break-words">
      <span className="text-gray-500 dark:text-gray-400">{label}:</span>
      <span
        className={`font-semibold tabular-nums ${utilizationColor(tier.utilization)}`}
      >
        {t("subscription.utilization", { value: Math.round(tier.utilization) })}
      </span>
      {hasUsd && (
        <span className="text-muted-foreground/60">
          (${tier.usedValueUsd!.toFixed(2)}/${tier.maxValueUsd!.toFixed(2)})
        </span>
      )}
      {countdown && (
        <span className="text-muted-foreground/60 ml-0.5 flex items-center gap-px">
          <Clock size={10} />
          {countdown}
        </span>
      )}
    </div>
  );
};

/** 展开模式下的单个 tier 进度条 */
const TierBar: React.FC<{
  tier: QuotaTier;
  t: (key: string, options?: Record<string, unknown>) => string;
  percentDigits: number;
}> = ({ tier, t, percentDigits }) => {
  if (/^codebuddy_package_[1-9]\d*$/.test(tier.name)) {
    return <div className="text-xs break-words">{formatCompactTier(tier, t)}</div>;
  }
  const label =
    tier.label?.trim() ||
    (TIER_I18N_KEYS[tier.name] ? t(TIER_I18N_KEYS[tier.name]) : tier.name);
  const resetText = formatResetTime(tier.resetsAt, t);
  const help =
    tier.name === "seven_day_fable"
      ? t("subscription.fablePoolHelp")
      : undefined;

  return (
    <div className="flex items-center gap-3 text-xs" title={help}>
      <span
        className="text-gray-500 dark:text-gray-400 min-w-0 font-medium"
        style={{ width: "25%" }}
      >
        {label}
      </span>

      {/* 进度条 */}
      <div className="flex-1 h-2 bg-gray-100 dark:bg-gray-800 rounded-full overflow-hidden">
        <div
          className={`h-full rounded-full transition-all ${
            tier.utilization >= 90
              ? "bg-red-500"
              : tier.utilization >= 70
                ? "bg-orange-500"
                : "bg-green-500"
          }`}
          style={{ width: `${Math.min(tier.utilization, 100)}%` }}
        />
      </div>

      <div
        className="flex items-center gap-2 flex-shrink-0"
        style={{ width: "30%" }}
      >
        <span
          className={`font-semibold tabular-nums ${utilizationColor(tier.utilization)}`}
        >
          {Number(tier.utilization.toFixed(percentDigits))}%
        </span>
        {resetText && (
          <span
            className="text-[10px] text-muted-foreground/70 truncate"
            title={resetText}
          >
            {resetText}
          </span>
        )}
      </div>
    </div>
  );
};

/**
 * CLI 凭据路径下的薄 wrapper：通过 useSubscriptionQuota(appId) 自取数据
 * 后转发到 SubscriptionQuotaView。对外 props/行为与重构前完全一致。
 */
const SubscriptionQuotaFooter: React.FC<SubscriptionQuotaFooterProps> = ({
  appId,
  inline = false,
  isCurrent = false,
  autoQueryInterval = 5,
}) => {
  const queryClient = useQueryClient();
  const { data: quota, isFetching: loading } = useSubscriptionQuota(
    appId,
    isCurrent,
    isCurrent && autoQueryInterval > 0,
    autoQueryInterval,
  );

  if (!isCurrent) return null;

  const handleRefresh = async () => {
    const refreshed = await subscriptionApi.getQuota(appId, true);
    queryClient.setQueryData(subscriptionKeys.quota(appId), refreshed);
  };

  return (
    <SubscriptionQuotaView
      quota={quota}
      loading={loading}
      refetch={handleRefresh}
      appIdForExpiredHint={appId}
      inline={inline}
    />
  );
};

export default SubscriptionQuotaFooter;
