export type CredentialStatus =
  "valid" | "expired" | "not_found" | "parse_error";

export interface QuotaTier {
  name: string;
  label?: string | null;
  utilization: number; // 0-100
  resetsAt: string | null;
  expiresAt?: string | null;
  used?: number | null;
  limit?: number | null;
  unit?: string | null;
  usedValueUsd?: number | null;
  maxValueUsd?: number | null;
  planLabel?: string | null;
  scope?: "account" | "model_family" | "organization" | null;
  capacityPool?: string | null;
  modelFamily?: string | null;
  relativeWeeklyCapacity?: number | null;
  source?: string | null;
}

export interface QuotaTierHint {
  name: string;
  label?: string | null;
  scope: "account" | "model_family" | string;
  capacityPool: string;
  modelFamily?: string | null;
  relativeWeeklyCapacity?: number | null;
  source: string;
  reason: string;
}

export interface ExtraUsage {
  isEnabled: boolean;
  monthlyLimit: number | null;
  usedCredits: number | null;
  utilization: number | null;
  currency: string | null;
}

export interface CodexBankedResetQuotaCredit {
  id?: string | null;
  idAvailable?: boolean | null;
  status?: string | null;
  expiresAt?: string | number | null;
}

export interface CodexBankedResetQuotaSummary {
  availableCount?: number | null;
  detailsAvailable?: boolean | null;
  detailsStale?: boolean | null;
  nextExpiresAt?: string | number | null;
  credits?: CodexBankedResetQuotaCredit[];
}

export type SubscriptionExpiresKind =
  "subscription" | "billing_period" | "quota_period" | "unknown";

export interface SubscriptionInfo {
  planType?: string | null;
  planLabel?: string | null;
  planSource?: string | null;
  planStale?: boolean | null;
  planObservedAt?: number | null;
  expiresAt?: string | null;
  expiresSource?: string | null;
  expiresKind?: SubscriptionExpiresKind | null;
  expiryStale?: boolean | null;
  expiryCapability?:
    | "automatic"
    | "automatic_or_manual"
    | "manual_required"
    | "research_pending"
    | "not_applicable"
    | null;
  expiryAvailability?:
    | "available"
    | "upstream_not_provided"
    | "unauthorized"
    | "forbidden"
    | "anti_bot_challenge"
    | "rate_limited"
    | "upstream_error"
    | "network_error"
    | "parse_error"
    | "workspace_unverified"
    | null;
}

export type QuotaStatus =
  | "valid_numeric"
  | "valid_non_numeric"
  | "partial"
  | "unavailable"
  | "spending_limited";

export interface SubscriptionQuota {
  tool: string;
  credentialStatus: CredentialStatus;
  credentialMessage: string | null;
  subscription?: SubscriptionInfo | null;
  success: boolean;
  quotaStatus?: QuotaStatus | null;
  warningCodes?: string[];
  warnings?: string[];
  staleTierNames?: string[];
  tiers: QuotaTier[];
  unobservedTiers?: QuotaTierHint[];
  extraUsage: ExtraUsage | null;
  providerUsage?: {
    status?: "complete" | "unavailable";
    usageToday?: number;
    usage7Days?: number;
    usageThisMonth?: number;
    usageTotal?: number;
    rangeStart?: string;
    rangeEnd?: string;
    source?: string;
    scope?: "account";
    timezone?: "UTC" | "Asia/Shanghai";
    requestCount?: number;
    detailTruncated?: boolean;
    collectedAt?: number;
    error?: string;
  } | null;
  bankedReset?: CodexBankedResetQuotaSummary | null;
  error: string | null;
  queriedAt: number | null;
}
