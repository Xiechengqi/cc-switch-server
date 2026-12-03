import React from "react";
import type { ProviderMeta } from "@/types";
import { useManagedOauthQuota } from "@/lib/query/subscription";
import { subscriptionApi } from "@/lib/api/subscription";
import { resolveManagedAccountIdentity } from "@/lib/authBinding";
import { PROVIDER_TYPES } from "@/config/constants";
import type { AppId } from "@/lib/api";
import { SubscriptionQuotaView } from "@/components/SubscriptionQuotaFooter";
import { refreshOauthQuotaAndReload } from "@/lib/query/oauthQuotaSnapshot";

interface ManagedOauthQuotaFooterProps {
  authProvider: typeof PROVIDER_TYPES.GROK_OAUTH | typeof PROVIDER_TYPES.KIMI_CODE;
  meta?: ProviderMeta;
  appId?: AppId;
  providerId?: string;
  inline?: boolean;
  isCurrent?: boolean;
}

const ManagedOauthQuotaFooter: React.FC<ManagedOauthQuotaFooterProps> = ({
  meta,
  authProvider,
  inline = false,
}) => {
  const {
    data: quota,
    isFetching: loading,
    refetch,
  } = useManagedOauthQuota(meta, authProvider);
  const identity = resolveManagedAccountIdentity(
    meta,
    authProvider,
  );
  const accountId = identity?.accountId ?? null;
  const handleRefresh = React.useCallback(
    () =>
      refreshOauthQuotaAndReload(
        () =>
          subscriptionApi.refreshOauthQuota(
            authProvider,
            accountId,
            meta?.providerType,
            undefined,
            undefined,
            true,
            identity?.authIdentityGeneration,
          ),
        () => refetch(),
      ),
    [
      accountId,
      authProvider,
      identity?.authIdentityGeneration,
      meta?.providerType,
      refetch,
    ],
  );

  return (
    <SubscriptionQuotaView
      quota={quota}
      loading={loading}
      refetch={handleRefresh}
      appIdForExpiredHint={authProvider}
      inline={inline}
    />
  );
};

export default ManagedOauthQuotaFooter;
