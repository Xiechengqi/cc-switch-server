import { skipToken, useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { providersApi, type SavedModelScope } from "@/lib/api/providers";
import { managedAccountKeys } from "@/lib/query/accounts";
import { EditableModelInput, type ModelInputProps } from "./EditableModelInput";

export function SavedUpstreamModelInput({ scope, ...input }: ModelInputProps & { scope: SavedModelScope | null }) {
  const { t } = useTranslation();
  const query = useQuery({
    queryKey: [...managedAccountKeys.all, "saved-provider-models", scope],
    queryFn: scope ? ({ signal }) => providersApi.fetchSavedModels(scope, signal) : skipToken,
    staleTime: 60_000,
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false,
  });
  const catalog = scope && !query.error ? query.data : undefined;
  return <EditableModelInput {...input}
    ready={Boolean(scope)} isFetching={query.isFetching} refresh={() => query.refetch()}
    labels={{ choose: t("buddyModels.choose"), search: t("buddyModels.search"), refresh: t("buddyModels.refresh"), noMatch: t("buddyModels.noMatch") }}
    options={(catalog?.models ?? []).map((model) => ({
      id: model.id, value: model.upstreamModel, name: model.displayName || model.id,
      detail: model.id !== model.upstreamModel ? t("savedModels.route", { model: model.upstreamModel }) : undefined,
    }))}>
    <div role="status" className="text-xs text-muted-foreground">
      {!scope ? t("savedModels.saveBinding") : query.isFetching ? t("buddyModels.loading")
        : query.error ? t("buddyModels.failed", { message: query.error.message })
        : catalog && <>
          {t(catalog.stale ? "buddyModels.stale" : "buddyModels.updated", { time: new Date(catalog.fetchedAtMs).toLocaleString() })}
          {" "}{t("savedModels.source", { source: catalog.source })}
          {!catalog.models.length && <span className="block">{t("savedModels.empty")}</span>}
        </>}
    </div>
  </EditableModelInput>;
}
