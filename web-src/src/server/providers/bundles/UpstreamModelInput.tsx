import type { SavedModelScope } from "@/lib/api/providers";
import { SavedUpstreamModelInput } from "./SavedModelSelector";
import { BuddyUpstreamModelInput, type BuddyModelCatalogControl } from "./BuddyModelSelector";
import { ZenUpstreamModelInput, type ZenModelCatalogControl } from "./ZenModelSelector";
import type { ModelInputProps } from "./EditableModelInput";

export function UpstreamModelInput({ catalog, zenCatalog, savedScope, ...input }: ModelInputProps & {
  catalog?: BuddyModelCatalogControl;
  zenCatalog?: ZenModelCatalogControl;
  savedScope?: SavedModelScope | null;
}) {
  if (savedScope !== undefined) return <SavedUpstreamModelInput {...input} scope={savedScope} />;
  return zenCatalog?.supported
    ? <ZenUpstreamModelInput {...input} catalog={zenCatalog} />
    : <BuddyUpstreamModelInput {...input} catalog={catalog} />;
}
