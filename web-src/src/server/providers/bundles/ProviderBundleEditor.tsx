import { grantMediaOperationLabel, GrantReviewCancelled } from "@/lib/grant-capability-preview";
import { readWebSessionToken } from "@/lib/runtime";
import {
  Fragment,
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import {
  ArrowLeft,
  ArrowRight,
  ArrowRightLeft,
  ChevronDown,
  Copy,
  KeyRound,
  Layers,
  LoaderCircle,
  Plus,
  RefreshCw,
  Save,
  Share2,
  SlidersHorizontal,
  Stethoscope,
  Target,
  Trash2,
  Wrench,
} from "lucide-react";
import { toast } from "sonner";
import {
  BuddyReasoningNotice,
  useBuddyModelCatalog,
  type BuddyModelCatalogControl,
} from "./BuddyModelSelector";
import type { SavedModelScope } from "@/lib/api/providers";
import { UpstreamModelInput } from "./UpstreamModelInput";
import { useZenModelCatalog, type ZenModelCatalogControl } from "./ZenModelSelector";
import { resolveBundleIcon } from "./bundleIcon";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { ProviderIconControl } from "@/components/providers/ProviderIconControl";
import { ShareSubheading } from "@/components/providers/ShareSubheading";
import { ShareUserGrantsEditor } from "@/components/providers/ShareUserGrantsEditor";
import { CodexBankedResetPanel } from "@/components/providers/forms/CodexBankedResetPanel";
import { ManagedAccountSection } from "@/components/providers/forms/ManagedAccountSection";
import {
  AntigravityAuthMethod, antigravityProviderForMethod, type AntigravityLoginMethod,
} from "@/components/providers/forms/AntigravityOAuthSection";
import { CodexReferralPanel } from "@/components/providers/forms/CodexReferralPanel";
import { SubdomainGeneratorButton } from "@/components/SubdomainGeneratorButton";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import type {
  ProviderBundleView,
  ProviderCustomBinding,
  ProviderHealthCheckConfig,
  ProviderRequestDefaults,
} from "@/lib/api/providers";
import { providersApi } from "@/lib/api/providers";
import { shareApi, type ShareUserPolicy } from "@/lib/api/share";
import { managedAuthAccountLabel, normalizeManagedAuthProvider } from "@/lib/authBinding";
import { useUnsavedChangesGuard } from "@/hooks/useUnsavedChangesGuard";
import { copyText } from "@/lib/clipboard";
import { stableStringify } from "@/lib/stableStringify";
import {
  managedAccountKeys,
  shareKeys,
  useClientTunnelQuery,
  useManagedAccountsQuery,
  useSharesQuery,
} from "@/lib/query";
import {
  customPolicyForProfile,
  customAuthSchemesForProtocol,
  driverForProfile,
  familyById,
  profileById,
  type CoreProviderApp,
  type ProviderFamilySpec,
} from "@/server/providerRegistry";
import {
  CodexFeatureOptions,
  type CodexFeatureOptionKey,
  type CodexFeatureOptionValues,
} from "@/server/providers/CodexFeatureOptions";
import {
  GrokFeatureOptions,
  type GrokFeatureOptionKey,
} from "@/server/providers/GrokFeatureOptions";
import { profileAllowsEndpointEditing } from "@/server/providers/editor/providerDraft";
import {
  credentialInputValue,
  updateCredentialInput,
  type CredentialEdit,
  type CredentialRevealStatus,
} from "@/server/providers/editor/credentialEditing";
import { SecretInput } from "@/server/ui/SecretInput";
import { cn } from "@/lib/utils";
import {
  buildShareUserGrants,
  isValidShareEmail,
  SHARE_TOKEN_PRESETS,
} from "@/utils/shareFormUtils";
import { DEFAULT_PARALLEL_LIMIT, formatShareTokens } from "@/utils/shareUtils";
import {
  BUNDLE_SHARE_EXPIRY_PRESETS,
  GROK_MEDIA_OPERATIONS,
  createBundleShareDraft,
  shareLimitInput,
  shareLimitState,
  isValidShareSlug,
  bundleShareGrantHandlers,
  saveBundleShare,
  shareForBundle,
  type BundleShareSaveAttempt,
  type ProviderBundleShareDraft,
} from "./bundleShare";
import {
  automaticBundleProbeApp,
  bundleProbeModel,
  BUNDLE_TEST_APP_ORDER,
  changeModelPolicyScope,
  defaultUpstreamModelForFamily,
  duplicateProviderBundleDraft,
  editProviderBundleDraft,
  familyCredentialSlots,
  modelPoliciesForFamily,
  modelPoliciesForSurface,
  normalizeBundleTestApp,
  perAppModelPoliciesDiffer,
  providerBundleIdentityEditable,
  requiresPerAppModelPolicy,
  resolvePersistedCodexControlTarget,
  supportsPerAppModelPolicy,
  updateBundleModel,
  updateSurfaceEndpoint,
  updateSurfaceModel,
  toProviderBundleWriteDraft,
  updateCustomProtocol,
  useRecommendedCustomAuth,
  type BundleHeaderDraft,
  type BundleSecretDraft,
  type BundleSurfaceEditorDraft,
  type BundleValidationField,
  type BundleValidationIssue,
  type ProviderBundleEditorDraft,
} from "./bundleDraft";
import { createDraftForSelectedFamily } from "./bundleDefaults";
import {
  applyBundleProviderSave,
  BundleSaveUncertainError,
  prepareBundleProviderSave,
  reconcileBundleSaveDraft,
  type BundleRebindConfirmation,
} from "./bundleSave";
import {
  bundleCredentialConflict,
  isBundleRefreshConflict,
} from "./bundleErrors";
import {
  bundleValidationFieldId,
  firstBundleValidationIssue,
  matchesBundleValidationIssue,
} from "./bundleValidation";
import {
  familyLabel,
  preferredManagedAccount,
  recommendedFamily,
} from "./familyCatalog";
import { FamilyPicker } from "./FamilyPicker";
import {
  canVisitCreateStep,
  CREATE_STEPS,
  nextCreateStep,
  previousCreateStep,
  unlockCreateStep,
  type CreateStep,
} from "./createStepNavigation";
import { isRetiredCursorBundle } from "./bundleCard";
import { readUpstreamModel, readModelPolicy } from "@/server/providers/editor/providerDraft";
import { APP_LABELS, AppLogo } from "./bundleApps";
import { ConfigCard } from "./ConfigCard";
import {
  BundleReadinessBar,
  StatusDot,
  readinessTone,
  useGapLabel,
} from "./BundleReadinessBar";
import { bundleReadiness, type BundleGap } from "./bundleReadiness";
import { runtimeSummaryRows, type RuntimeSummaryRowId } from "./runtimeSummary";

interface ProviderBundleEditorProps {
  initialFamilyId?: string;
  onCreateGrok?: () => void;
  bundle?: ProviderBundleView;
  duplicate?: boolean;
  initialSection?: "share";
  onCancel: () => void;
  onSaved: (bundle: ProviderBundleView) => void;
  onOpenShareSettings?: () => void;
}

function fieldErrorClass(invalid: boolean): string {
  return invalid ? "border-destructive focus-visible:ring-destructive" : "";
}

/**
 * Two frames, not one: opening a card is a state change, and Radix only mounts the
 * collapsed content on the commit after that, so a single rAF finds nothing.
 */
function scrollToWhenRendered(id: string, block: ScrollLogicalPosition) {
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      document
        .getElementById(id)
        ?.scrollIntoView({ behavior: "smooth", block });
    });
  });
}

function Section({
  title,
  icon,
  action,
  children,
}: {
  title: string;
  icon?: React.ReactNode;
  action?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="space-y-4 pb-6">
      <h2 className="flex items-center justify-between gap-3 text-sm font-semibold">
        <span className="flex min-w-0 items-center gap-2">
          {icon}
          {title}
        </span>
        {action}
      </h2>
      {children}
    </section>
  );
}

function fieldLabel(logical: string): string {
  if (logical.endsWith("/VOLC_ACCESS_KEY_ID")) {
    return "Volcengine Access Key ID";
  }
  if (logical.endsWith("/VOLC_SECRET_ACCESS_KEY")) {
    return "Volcengine Secret Access Key";
  }
  switch (logical) {
    case "access_key_id":
      return "AWS Access Key ID";
    case "secret_access_key":
      return "AWS Secret Access Key";
    case "session_token":
      return "AWS Session Token";
    default:
      return "API Key / Token";
  }
}

function credentialEditForBundleSecret(
  slot: string,
  secret: BundleSecretDraft,
): CredentialEdit {
  return {
    slot,
    configured: secret.configured,
    action: secret.clear
      ? "clear"
      : secret.value
        ? "replace"
        : secret.configured
          ? "keep"
          : "replace",
    value: secret.value,
  };
}

function bundleSecretFromCredentialEdit(
  edit: CredentialEdit,
): BundleSecretDraft {
  return {
    configured: edit.configured,
    value: edit.action === "replace" ? edit.value : "",
    clear: edit.action === "clear",
  };
}

function protocolLabel(protocol: string): string {
  switch (protocol) {
    case "anthropic_messages":
      return "Claude / Anthropic Messages";
    case "open_ai_chat":
      return "OpenAI Chat Completions";
    case "open_ai_responses":
      return "OpenAI Responses";
    case "gemini_native":
      return "Gemini Native";
    default:
      return protocol;
  }
}

function authSchemeLabel(scheme: string, protocol: string): string {
  switch (scheme) {
    case "api_key":
      return protocol === "gemini_native" ? "x-goog-api-key" : "x-api-key";
    case "bearer":
      return "Authorization: Bearer";
    case "custom_header":
      return "Custom Header";
    case "query":
      return "Query parameter";
    default:
      return scheme;
  }
}

type ConfigCardId =
  | "connection"
  | "model"
  | "surfaces"
  | "diagnostics"
  | "features"
  | "accountOps";

/**
 * Where a save-blocking issue actually lives now that the form is a card stack.
 * Without this, "保存失败" scrolls to a field inside a collapsed card and nothing moves.
 */
function cardForValidationField(
  field: BundleValidationField,
  endpointScope: ProviderFamilySpec["endpointScope"],
): ConfigCardId | null {
  switch (field) {
    case "account":
    case "credential":
    case "awsRegion":
    case "timeoutSeconds":
    case "streamFirstByteTimeoutSeconds":
    case "streamIdleTimeoutSeconds":
      return "connection";
    case "endpoint":
      return endpointScope === "bundle" ? "connection" : "surfaces";
    case "modelScope":
    case "modelPolicy":
    case "upstreamModel":
      return "model";
    case "testApp":
    case "testModel":
    case "surfaceTestModel":
      return "diagnostics";
    case "surfaces":
    case "customBinding":
    case "authField":
    case "surfaceSecret":
    case "headers":
      return "surfaces";
    default:
      return null;
  }
}

function CardGapStatus({ gap }: { gap: BundleGap | null }) {
  const gapLabel = useGapLabel();
  if (!gap) return null;
  return (
    <span className="inline-flex items-center gap-1.5 rounded-full bg-destructive/10 px-2 py-0.5 text-[11px] font-medium text-destructive">
      <StatusDot tone="gap" />
      {gapLabel(gap)}
    </span>
  );
}

/**
 * One App's model decision on one line. Used both for the per-App scope and for the
 * Profile-fixed Surfaces in global scope, so the two read as the same kind of thing.
 */
function SurfaceModelRow({
  catalog,
  zenCatalog,
  savedScope,
  surface,
  validation,
  onChange,
}: {
  catalog?: BuddyModelCatalogControl;
  zenCatalog?: ZenModelCatalogControl;
  savedScope?: SavedModelScope | null;
  surface: BundleSurfaceEditorDraft;
  validation: BundleValidationIssue | null;
  onChange: (surface: BundleSurfaceEditorDraft) => void;
}) {
  const { t } = useTranslation();
  const profile = profileById(surface.profileId);
  if (!profile) return null;
  const allowedModelPolicies = modelPoliciesForSurface(surface);
  const configurable = allowedModelPolicies.length > 1;
  return (
    <div className="grid items-center gap-2 border-t py-2.5 first:border-t-0 sm:grid-cols-[minmax(0,7rem)_minmax(0,1fr)]">
      <div className="flex min-w-0 items-center gap-2">
        <AppLogo app={surface.app} size={15} muted={!surface.enabled} />
        <span
          className={cn(
            "truncate text-sm",
            !surface.enabled && "text-muted-foreground",
          )}
        >
          {APP_LABELS[surface.app]}
        </span>
      </div>
      {configurable ? (
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Tabs
            value={surface.modelPolicy}
            onValueChange={(value) => {
              if (value !== "single" && value !== "passthrough") return;
              if (!allowedModelPolicies.includes(value)) return;
              onChange(
                updateSurfaceModel(
                  surface,
                  value,
                  value === "single" && !surface.upstreamModel.trim()
                    ? (profile.defaultUpstreamModel ?? "")
                    : surface.upstreamModel,
                ),
              );
            }}
          >
            <TabsList className="h-9 gap-1 border bg-muted/40 p-1">
              {allowedModelPolicies.map((policy) => (
                <TabsTrigger
                  key={policy}
                  value={policy}
                  className="h-7 min-w-0 gap-1.5 rounded-sm px-3 text-xs data-[state=active]:bg-background data-[state=active]:text-foreground"
                >
                  {policy === "single" ? (
                    <Target className="h-3.5 w-3.5 shrink-0" />
                  ) : (
                    <ArrowRightLeft className="h-3.5 w-3.5 shrink-0" />
                  )}
                  {policy === "single"
                    ? t("providerBundle.modelSingle")
                    : t("providerBundle.modelPassthrough")}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
          {surface.modelPolicy === "single" ? (
            <UpstreamModelInput
              catalog={catalog}
              zenCatalog={zenCatalog}
              savedScope={savedScope}
              id={bundleValidationFieldId({
                code: "surfaceUpstreamModelRequired",
                field: "upstreamModel",
                message: "",
                surface: surface.app,
              })}
              aria-label={t("serverProviderForm.model.upstreamModel")}
              placeholder={profile.defaultUpstreamModel ?? undefined}
              className={cn(
                "h-9 min-w-0 flex-1 basis-48",
                fieldErrorClass(
                  matchesBundleValidationIssue(
                    validation,
                    "upstreamModel",
                    surface.app,
                  ),
                ),
              )}
              value={surface.upstreamModel}
              onValueChange={(value) =>
                onChange(
                  updateSurfaceModel(
                    surface,
                    surface.modelPolicy,
                    value,
                  ),
                )
              }
            />
          ) : <BuddyReasoningNotice catalog={catalog} />}
        </div>
      ) : (
        <div className="flex min-w-0 items-center gap-2 text-sm">
          <Badge variant="secondary">
            {t("providerBundle.modelProfileFixed")}
          </Badge>
          <span className="min-w-0 truncate text-muted-foreground">
            {surface.modelPolicy === "single"
              ? surface.upstreamModel
              : t("providerBundle.modelPassthrough")}
          </span>
        </div>
      )}
    </div>
  );
}
function runtimeRowLabel(id: RuntimeSummaryRowId, t: TFunction): string {
  switch (id) {
    case "endpoint":
      return t("serverProviderForm.endpoint.url");
    case "protocol":
      return t("serverProviderForm.binding.upstreamProtocol");
    case "driver":
      return t("providerBundle.runtimeDriver", { defaultValue: "驱动" });
    case "model":
      return t("serverProviderForm.model.upstreamModel");
    case "timeout":
      return t("providerBundle.connectionTimeouts", {
        defaultValue: "连接与超时",
      });
    case "headers":
      return t("serverProviderForm.headers.title");
    case "region":
      return "AWS Region";
    default:
      return t("providerBundle.runtimeState", { defaultValue: "配置状态" });
  }
}

function SurfaceEditor({
  surface,
  validation,
  onChange,
}: {
  surface: BundleSurfaceEditorDraft;
  validation: BundleValidationIssue | null;
  onChange: (surface: BundleSurfaceEditorDraft) => void;
}) {
  const { t } = useTranslation();
  const [showRuntimeJson, setShowRuntimeJson] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const profile = profileById(surface.profileId);
  if (!profile) return null;
  const customPolicy = customPolicyForProfile(profile);
  const customCredentialLabel = t("providerBundle.apiKey");
  const headers = surface.headers.filter((header) => !header.removed);
  const updateDriverOptions = (
    patch: Partial<BundleSurfaceEditorDraft["driverOptions"]>,
  ) =>
    onChange({
      ...surface,
      driverOptions: { ...surface.driverOptions, ...patch },
    });
  const updateHeader = (id: string, patch: Partial<BundleHeaderDraft>) =>
    onChange({
      ...surface,
      headers: surface.headers.map((item) =>
        item.id === id ? { ...item, ...patch } : item,
      ),
    });

  return (
    <div className="space-y-5 pt-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Badge variant="outline">{profile.label}</Badge>
        <div className="flex items-center gap-2">
          <Label htmlFor={`surface-${surface.app}-enabled`}>
            {t("providerBundle.surfaceEnabled", { defaultValue: "启用 API" })}
          </Label>
          <Switch
            id={`surface-${surface.app}-enabled`}
            checked={surface.enabled}
            onCheckedChange={(enabled) => onChange({ ...surface, enabled })}
          />
        </div>
      </div>

      {profile.formComposition === "custom" && customPolicy ? (
        <div className="space-y-4">
          <div className="grid gap-4 md:grid-cols-2">
            <div className="space-y-2 md:col-span-2">
              <Label htmlFor={`bundle-field-endpoint-${surface.app}`}>
                {t("serverProviderForm.endpoint.url")}
              </Label>
              <Input
                id={bundleValidationFieldId({
                  code: "endpointInvalid",
                  field: "endpoint",
                  message: "",
                  surface: surface.app,
                })}
                type="url"
                placeholder="https://api.example.com/v1"
                className={fieldErrorClass(
                  matchesBundleValidationIssue(
                    validation,
                    "endpoint",
                    surface.app,
                  ),
                )}
                value={surface.endpoint}
                onChange={(event) =>
                  onChange(updateSurfaceEndpoint(surface, event.target.value))
                }
              />
            </div>
            <div className="space-y-2">
              <Label>{t("serverProviderForm.binding.upstreamProtocol")}</Label>
              <Select
                value={surface.customBinding?.upstreamProtocol}
                onValueChange={(upstreamProtocol) =>
                  onChange(
                    updateCustomProtocol(
                      surface,
                      upstreamProtocol as ProviderCustomBinding["upstreamProtocol"],
                    ),
                  )
                }
              >
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {customPolicy.protocols.map((protocol) => (
                    <SelectItem key={protocol} value={protocol}>
                      {protocolLabel(protocol)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div
              className={cn(
                "space-y-2",
                surface.customBinding?.authScheme !== "custom_header" &&
                  surface.customBinding?.authScheme !== "query" &&
                  "md:col-span-2",
              )}
            >
              <Label htmlFor={`bundle-field-surfaceSecret-${surface.app}`}>
                {customCredentialLabel}
              </Label>
              <SecretInput
                id={bundleValidationFieldId({
                  code: "surfaceCredentialRequired",
                  field: "surfaceSecret",
                  message: "",
                  surface: surface.app,
                })}
                className={fieldErrorClass(
                  matchesBundleValidationIssue(
                    validation,
                    "surfaceSecret",
                    surface.app,
                  ),
                )}
                value={surface.secret.value}
                placeholder={surface.secret.configured ? "••••••••" : undefined}
                onChange={(event) =>
                  onChange({
                    ...surface,
                    secret: {
                      ...surface.secret,
                      value: event.target.value,
                      clear: false,
                    },
                  })
                }
              />
            </div>
          </div>

          <p className="text-xs text-muted-foreground">
            {t(
              surface.authMode === "recommended"
                ? "providerBundle.authAutomatic"
                : "providerBundle.authPreserved",
            )}
          </p>
          <Collapsible
            open={
              advancedOpen ||
              (validation?.surface === surface.app &&
                ["customBinding", "authField", "headers"].includes(
                  validation.field,
                ))
            }
            onOpenChange={setAdvancedOpen}
          >
            <CollapsibleTrigger asChild>
              <Button type="button" variant="ghost" size="sm">
                <ChevronDown className="mr-1.5 h-3.5 w-3.5" />
                {t("providerBundle.authAdvanced")}
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent className="space-y-4 pt-3">
              <p className="text-xs text-muted-foreground">
                {t("providerBundle.authAdvancedHint")}
              </p>
              <div className="grid gap-4 md:grid-cols-2">
                <div className="space-y-2">
                  <Label htmlFor={`bundle-field-customBinding-${surface.app}`}>
                    {t("serverProviderForm.binding.authScheme")}
                  </Label>
                  <Select
                    value={
                      surface.authMode === "recommended"
                        ? "recommended"
                        : surface.customBinding?.authScheme
                    }
                    onValueChange={(authScheme) => {
                      if (authScheme === "recommended") {
                        onChange(useRecommendedCustomAuth(surface));
                        return;
                      }
                      const typedAuthScheme =
                        authScheme as ProviderCustomBinding["authScheme"];
                      const requiresField =
                        typedAuthScheme === "custom_header" ||
                        typedAuthScheme === "query";
                      onChange({
                        ...surface,
                        authMode: "manual",
                        customBinding: {
                          ...(surface.customBinding ?? {
                            upstreamProtocol: customPolicy
                              .protocols[0]! as ProviderCustomBinding["upstreamProtocol"],
                          }),
                          authScheme: typedAuthScheme,
                        },
                        driverOptions: {
                          ...surface.driverOptions,
                          apiKeyField: requiresField
                            ? surface.driverOptions.apiKeyField ||
                              (typedAuthScheme === "query"
                                ? "key"
                                : "x-api-key")
                            : undefined,
                        },
                      });
                    }}
                  >
                    <SelectTrigger
                      id={bundleValidationFieldId({
                        code: "customBindingInvalid",
                        field: "customBinding",
                        message: "",
                        surface: surface.app,
                      })}
                      className={fieldErrorClass(
                        matchesBundleValidationIssue(
                          validation,
                          "customBinding",
                          surface.app,
                        ),
                      )}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="recommended">
                        {t("providerBundle.authRecommended")}
                      </SelectItem>
                      {customAuthSchemesForProtocol(
                        profile,
                        surface.customBinding!.upstreamProtocol,
                      ).map((scheme) => (
                        <SelectItem key={scheme} value={scheme}>
                          {authSchemeLabel(
                            scheme,
                            surface.customBinding!.upstreamProtocol,
                          )}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </div>
                {surface.customBinding?.authScheme === "custom_header" ||
                surface.customBinding?.authScheme === "query" ? (
                  <div className="space-y-2">
                    <Label htmlFor={`bundle-field-authField-${surface.app}`}>
                      {surface.customBinding.authScheme === "query"
                        ? t("providerBundle.queryParameter", {
                            defaultValue: "API Key 查询参数名",
                          })
                        : t("providerBundle.authHeader", {
                            defaultValue: "API Key Header 名称",
                          })}
                    </Label>
                    <Input
                      id={bundleValidationFieldId({
                        code: "authFieldRequired",
                        field: "authField",
                        message: "",
                        surface: surface.app,
                      })}
                      value={surface.driverOptions.apiKeyField ?? ""}
                      placeholder={
                        surface.customBinding.authScheme === "query"
                          ? "key"
                          : "x-api-key"
                      }
                      onChange={(event) =>
                        updateDriverOptions({ apiKeyField: event.target.value })
                      }
                    />
                  </div>
                ) : null}
              </div>
              {surface.customBinding?.authScheme === "query" ? (
                <p className="text-xs text-amber-600">
                  {t("providerBundle.authQueryWarning")}
                </p>
              ) : null}
              {/* A table, not a stack of loose input pairs: header rows are two columns of
              the same shape repeated, and a header row makes that readable at a glance. */}
              <div
                id={bundleValidationFieldId({
                  code: "shareCredentialConflict",
                  field: "headers",
                  message: "",
                  surface: surface.app,
                })}
                className={cn(
                  "space-y-2 rounded-md",
                  fieldErrorClass(
                    matchesBundleValidationIssue(
                      validation,
                      "headers",
                      surface.app,
                    ),
                  ),
                )}
              >
                <Label>{t("serverProviderForm.headers.title")}</Label>
                <div className="overflow-hidden rounded-md border">
                  {headers.length ? (
                    <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_2.25rem] items-center gap-2 border-b bg-muted/40 px-2 py-1.5 text-xs text-muted-foreground">
                      <span>
                        {t("providerBundle.headerName", {
                          defaultValue: "名称",
                        })}
                      </span>
                      <span>
                        {t("providerBundle.headerValue", {
                          defaultValue: "值",
                        })}
                      </span>
                      <span />
                    </div>
                  ) : null}
                  {headers.map((header) => (
                    <div
                      key={header.id}
                      className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_2.25rem] items-center gap-2 border-b px-2 py-2"
                    >
                      <Input
                        className="h-9"
                        value={header.name}
                        placeholder="x-header-name"
                        aria-label={t("providerBundle.headerName", {
                          defaultValue: "名称",
                        })}
                        onChange={(event) =>
                          updateHeader(header.id, { name: event.target.value })
                        }
                      />
                      <SecretInput
                        className="h-9"
                        value={header.value}
                        placeholder={header.configured ? "••••••••" : undefined}
                        aria-label={t("providerBundle.headerValue", {
                          defaultValue: "值",
                        })}
                        onChange={(event) =>
                          updateHeader(header.id, { value: event.target.value })
                        }
                      />
                      <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="h-9 w-9"
                        title={t("common.delete")}
                        aria-label={t("common.delete")}
                        onClick={() =>
                          updateHeader(header.id, { removed: true })
                        }
                      >
                        <Trash2 className="h-4 w-4" />
                      </Button>
                    </div>
                  ))}
                  <button
                    type="button"
                    className="flex w-full items-center gap-2 px-3 py-2 text-xs text-muted-foreground transition-colors hover:bg-muted/40 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
                    onClick={() =>
                      onChange({
                        ...surface,
                        headers: [
                          ...surface.headers,
                          {
                            id: crypto.randomUUID(),
                            name: "",
                            configured: false,
                            value: "",
                            removed: false,
                          },
                        ],
                      })
                    }
                  >
                    <Plus className="h-3.5 w-3.5" />
                    {headers.length
                      ? t("common.add")
                      : t("providerBundle.headersEmpty", {
                          defaultValue: "添加自定义请求头",
                        })}
                  </button>
                </div>
              </div>

              <Collapsible>
                <CollapsibleTrigger asChild>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="h-8 px-2 text-xs"
                  >
                    <ChevronDown className="mr-1.5 h-3.5 w-3.5" />
                    {t("providerBundle.moreOptions", {
                      defaultValue: "更多选项",
                    })}
                  </Button>
                </CollapsibleTrigger>
                <CollapsibleContent className="pt-3">
                  <div className="space-y-2">
                    <Label htmlFor={`surface-${surface.app}-user-agent`}>
                      {t("serverProviderForm.usage.customUserAgent")}
                    </Label>
                    <Input
                      id={`surface-${surface.app}-user-agent`}
                      value={surface.driverOptions.customUserAgent ?? ""}
                      onChange={(event) =>
                        updateDriverOptions({
                          customUserAgent: event.target.value,
                        })
                      }
                    />
                  </div>
                </CollapsibleContent>
              </Collapsible>
            </CollapsibleContent>
          </Collapsible>
        </div>
      ) : null}

      {surface.runtime ? (
        <div className="space-y-2 rounded-md border bg-muted/20 p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-xs font-medium">
              {t("providerBundle.effectiveConfig", {
                defaultValue: "有效运行配置",
              })}
            </span>
            <div className="flex items-center gap-1">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                className="h-7 px-2 text-xs"
                onClick={() => setShowRuntimeJson((current) => !current)}
              >
                {showRuntimeJson
                  ? t("providerBundle.runtimeTable", { defaultValue: "摘要" })
                  : "JSON"}
              </Button>
              <Button
                type="button"
                size="icon"
                variant="ghost"
                className="h-7 w-7"
                title={t("common.copy")}
                aria-label={t("common.copy")}
                onClick={() =>
                  void copyText(JSON.stringify(surface.runtime, null, 2))
                }
              >
                <Copy className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>
          {showRuntimeJson ? (
            <pre className="max-h-80 overflow-auto rounded-md border bg-background p-3 font-mono text-xs leading-relaxed">
              {JSON.stringify(surface.runtime, null, 2)}
            </pre>
          ) : (
            <dl className="grid gap-x-4 gap-y-1.5 text-xs sm:grid-cols-[minmax(0,7rem)_minmax(0,1fr)]">
              {runtimeSummaryRows(surface.runtime).map((row) => (
                <Fragment key={row.id}>
                  <dt className="text-muted-foreground">
                    {runtimeRowLabel(row.id, t)}
                  </dt>
                  <dd className="min-w-0 break-all font-mono">
                    {row.value == null ? (
                      <span className="font-sans text-muted-foreground">
                        {row.id === "model"
                          ? t("providerBundle.modelPassthrough")
                          : t("providerBundle.runtimeUnset", {
                              defaultValue: "默认",
                            })}
                      </span>
                    ) : row.id === "protocol" ? (
                      protocolLabel(row.value)
                    ) : (
                      row.value
                    )}
                  </dd>
                </Fragment>
              ))}
            </dl>
          )}
        </div>
      ) : null}
    </div>
  );
}

function positiveShareLimit(value: string): number | undefined {
  const parsed = shareLimitInput(value);
  return typeof parsed === "number" ? parsed : undefined;
}

function defaultBundleUserPolicy(
  draft: ProviderBundleShareDraft,
): ShareUserPolicy {
  const expiryPreset = BUNDLE_SHARE_EXPIRY_PRESETS.find(
    (preset) => preset.value === draft.expiry,
  );
  const currentExpiry = draft.expiry === "current" && draft.baseline
    ? Date.parse(draft.baseline.expiresAt)
    : Number.NaN;
  return {
    parallelLimit: positiveShareLimit(draft.parallelLimit),
    tokenLimit: positiveShareLimit(draft.tokenLimit),
    tokenPeriod: "lifetime",
    expiresAt: expiryPreset
      ? Date.now() + expiryPreset.seconds * 1000
      : Number.isFinite(currentExpiry) ? currentExpiry : undefined,
  };
}

/**
 * Private or public, as one choice. Public means any signed-in Router user may
 * call with their own token; it is never anonymous.
 */
function ShareAccessModeField({ value, onChange, disabled }: {
  value: boolean; onChange: (freeAccess: boolean) => void; disabled?: boolean;
}) {
  const { t } = useTranslation();
  const options = [
    { id: false, label: t("share.freeAccess.private") },
    { id: true, label: t("share.freeAccess.public") },
  ];
  return (
    <div className="space-y-1.5">
      <div
        role="radiogroup"
        aria-labelledby="bundle-share-access-title"
        className="inline-grid h-9 grid-cols-2 gap-0.5 rounded-md border border-border-default bg-muted/40 p-0.5"
        onKeyDown={(event) => {
          if (disabled || !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) return;
          event.preventDefault();
          onChange(!value);
          (event.currentTarget.querySelector(`[data-access="${!value}"]`) as HTMLButtonElement | null)?.focus();
        }}
      >
        {options.map((option) => {
          const selected = option.id === value;
          return (
            <button
              key={String(option.id)}
              type="button"
              role="radio"
              data-access={String(option.id)}
              aria-checked={selected}
              tabIndex={selected ? 0 : -1}
              disabled={disabled}
              onClick={() => onChange(option.id)}
              className={cn(
                "rounded px-4 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50",
                selected ? "bg-background text-foreground shadow-sm" : "text-muted-foreground hover:text-foreground",
              )}
            >
              {option.label}
            </button>
          );
        })}
      </div>
      <p className="text-xs text-muted-foreground">
        {value ? t("share.freeAccess.publicHint") : t("share.freeAccess.privateHint")}
      </p>
    </div>
  );
}

function BundleShareEditor({
  draft,
  grokMedia,
  onChange,
  ownerEmail,
  shareUrl,
  disabled = false,
}: {
  draft: ProviderBundleShareDraft;
  grokMedia: boolean;
  /**
   * A state setter, not a plain callback: ShareUserGrantsEditor reports a
   * grant change and its usage-edit change through two callbacks in the same
   * tick, so both updates must be applied functionally or the second one
   * overwrites the first from a stale draft.
   */
  onChange: Dispatch<SetStateAction<ProviderBundleShareDraft>>;
  ownerEmail: string;
  shareUrl?: string | null;
  disabled?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const routerManagedEmails = useMemo(
    () =>
      new Set(
        Object.values(draft.userGrants)
          .filter(
            (grant) =>
              grant.active !== false && grant.manager === "routerShareMarket",
          )
          .map((grant) => grant.email.trim().toLowerCase()),
      ),
    [draft.userGrants],
  );
  const protectedGrantEmails = useMemo(
    () => routerManagedEmails,
    [routerManagedEmails],
  );
  const normalizedOwnerEmail = ownerEmail.trim().toLowerCase();
  const defaultUserPolicy = useMemo(
    () => defaultBundleUserPolicy(draft),
    [draft.expiry, draft.parallelLimit, draft.tokenLimit],
  );
  const displayedUserGrants = useMemo(
    () =>
      buildShareUserGrants({
        source: draft.userGrants,
        ownerEmail: normalizedOwnerEmail,
        aclEmails: Object.values(draft.userGrants)
          .filter((grant) => grant.active !== false && grant.role === "shareto")
          .map((grant) => grant.email),
        defaultPolicy: defaultUserPolicy,
      }),
    [defaultUserPolicy, draft.userGrants, normalizedOwnerEmail],
  );
  const slugInvalid = Boolean(
    draft.subdomain.trim() && !isValidShareSlug(draft.subdomain),
  );
  const {
    onChange: updateUserGrants,
    onUsageEditsChange: updateUserUsageEdits,
    onValueUsageInitializationsChange: updateValueUsageInitializations,
  } = bundleShareGrantHandlers(onChange);
  const updateDraft = (patch: Partial<ProviderBundleShareDraft>) =>
    onChange((current) => ({ ...current, ...patch }));
  const tokenLimitValue = shareLimitState(draft.tokenLimit, draft.baseline?.tokenLimit);
  const tokenLimitInvalid = tokenLimitValue === "invalid";
  const parallelLimitState = shareLimitState(draft.parallelLimit, draft.baseline?.parallelLimit);
  const parallelLimitInvalid = parallelLimitState === "invalid";
  // A stored 0 still saves untouched; it is flagged so the owner fixes it.
  const tokenLimitLegacy = tokenLimitValue === "legacy";
  const parallelLimitLegacy = parallelLimitState === "legacy";
  const currentExpiryParsed = draft.baseline && draft.baseline.expiry === "current"
    ? Date.parse(draft.baseline.expiresAt)
    : Number.NaN;
  const currentExpiryMs = Number.isFinite(currentExpiryParsed) ? currentExpiryParsed : undefined;

  return (
    <Section
      title={t("provider.share.sectionTitle", { defaultValue: "远程分享" })}
      icon={<Share2 className="h-4 w-4" />}
      action={
        <Switch
          id="bundle-share-enabled"
          checked={draft.enabled}
          aria-label={t("provider.share.enableShare", {
            defaultValue: "启用远程分享",
          })}
          onCheckedChange={(enabled) => updateDraft({ enabled })}
        />
      }
    >
      {draft.enabled ? (
        <div className="grid gap-4 md:grid-cols-2">
          {shareUrl ? (
            <div className="space-y-2 md:col-span-2">
              <Label htmlFor="bundle-share-host">
                {t("share.subdomain", { defaultValue: "Share 完整域名" })}
              </Label>
              <div
                id="bundle-share-host"
                className="flex min-h-10 items-center gap-2 rounded-lg border border-border/60 bg-muted/30 px-3 py-2"
              >
                <p className="min-w-0 flex-1 truncate font-mono text-sm">
                  {shareUrl}
                </p>
                <Button
                  type="button"
                  size="icon"
                  variant="ghost"
                  className="h-8 w-8 shrink-0"
                  title={t("common.copy")}
                  aria-label={t("common.copy")}
                  onClick={() => void copyText(shareUrl)}
                >
                  <Copy className="h-4 w-4" />
                </Button>
              </div>
            </div>
          ) : null}
          <div className="space-y-2">
            <Label htmlFor="bundle-share-subdomain">
              {t("share.shareSlug", { defaultValue: "Share slug" })}
            </Label>
            <div className="flex items-center gap-2">
              <Input
                id="bundle-share-subdomain"
                value={draft.subdomain}
                aria-invalid={slugInvalid}
                className={cn(slugInvalid && "border-destructive")}
                onChange={(event) =>
                  updateDraft({ subdomain: event.target.value })
                }
              />
              <SubdomainGeneratorButton
                embedded={false}
                onGenerated={(subdomain) => updateDraft({ subdomain })}
                onError={(message) => toast.error(message)}
                suggest={() => shareApi.suggestShareSlug()}
              />
            </div>
            {slugInvalid ? (
              <p className="text-xs text-destructive">
                {t("share.validation.invalidShareSlug", {
                  defaultValue:
                    "Share slug must be 6-30 lowercase DNS characters without '--'",
                })}
              </p>
            ) : null}
          </div>
          <div className="space-y-2 md:col-span-2">
            <Label>
              {t("provider.share.description", { defaultValue: "描述" })}
            </Label>
            <Input
              value={draft.description}
              onChange={(event) =>
                updateDraft({ description: event.target.value })
              }
            />
          </div>
          {grokMedia && draft.baseline?.legacyGrokMediaPolicy && (
            <fieldset className="space-y-2 md:col-span-2">
              <legend className="text-sm font-medium">{t("grokOauth.shareMediaPolicy")}</legend>
              {GROK_MEDIA_OPERATIONS.map(([key, operation]) => (
                <div key={key} className="flex items-center justify-between gap-3">
                  <Label htmlFor={`bundle-share-${key}`}>{grantMediaOperationLabel(operation)}</Label>
                  <Switch id={`bundle-share-${key}`} checked={draft.grokMediaPolicy[key]}
                    onCheckedChange={enabled => onChange(current => ({
                      ...current, grokMediaPolicy: { ...current.grokMediaPolicy, [key]: enabled },
                    }))} />
                </div>
              ))}
            </fieldset>
          )}
          {/* Outside in: who may call, the Share-wide limits, then each user's own. */}
          <div className="space-y-3 border-t border-border-default/70 pt-4 md:col-span-2">
            <ShareSubheading id="bundle-share-access-title" title={t("share.freeAccess.title")} />
            <ShareAccessModeField
              value={draft.freeAccess}
              disabled={disabled}
              onChange={(freeAccess) => updateDraft({ freeAccess })}
            />
          </div>
          <div className="space-y-3 border-t border-border-default/70 pt-4 md:col-span-2">
            <ShareSubheading
              title={t("provider.share.limitsTitle")}
              description={t("provider.share.limitsHint")}
            />
            <div className="grid gap-4 md:grid-cols-3">
              <div className="space-y-2">
                <Label htmlFor="bundle-share-token-limit">{t("share.tokenLimit")}</Label>
                <Input
                  id="bundle-share-token-limit"
                  type="number"
                  min={1}
                  step={1}
                  placeholder={t("share.unlimited")}
                  aria-invalid={tokenLimitInvalid || undefined}
                  aria-describedby="bundle-share-token-limit-note"
                  className={cn(tokenLimitInvalid && "border-destructive")}
                  value={draft.tokenLimit}
                  onChange={(event) =>
                    updateDraft({ tokenLimit: event.target.value })
                  }
                />
                <div className="flex flex-wrap gap-1.5">
                  <Button
                    type="button"
                    variant={draft.tokenLimit === "" ? "secondary" : "outline"}
                    size="sm"
                    className="h-7 px-2 text-xs"
                    onClick={() => updateDraft({ tokenLimit: "" })}
                  >
                    {t("share.unlimited")}
                  </Button>
                  {SHARE_TOKEN_PRESETS.map((preset) => (
                    <Button
                      key={preset}
                      type="button"
                      variant={
                        draft.tokenLimit === String(preset)
                          ? "secondary"
                          : "outline"
                      }
                      size="sm"
                      className="h-7 px-2 text-xs"
                      onClick={() => updateDraft({ tokenLimit: String(preset) })}
                    >
                      {formatShareTokens(preset, i18n.language)}
                    </Button>
                  ))}
                </div>
                <p
                  id="bundle-share-token-limit-note"
                  className={cn("text-xs", tokenLimitInvalid ? "text-destructive" : tokenLimitLegacy ? "text-warning" : "text-muted-foreground")}
                >
                  {tokenLimitInvalid
                    ? t("provider.share.limitInvalid")
                    : tokenLimitLegacy
                      ? t("provider.share.limitLegacyZero")
                    : typeof tokenLimitValue === "number"
                      ? t("share.userLimit.tokenEcho", { value: formatShareTokens(tokenLimitValue, i18n.language) })
                      : t("provider.share.tokenLimitHint")}
                </p>
              </div>
              <div className="space-y-2">
                <Label htmlFor="bundle-share-parallel-limit">{t("share.parallelLimit")}</Label>
                <Input
                  id="bundle-share-parallel-limit"
                  type="number"
                  min={1}
                  step={1}
                  placeholder={t("share.unlimited")}
                  aria-invalid={parallelLimitInvalid || undefined}
                  aria-describedby={parallelLimitInvalid || parallelLimitLegacy ? "bundle-share-parallel-limit-error" : undefined}
                  className={cn(parallelLimitInvalid && "border-destructive")}
                  value={draft.parallelLimit}
                  onChange={(event) =>
                    updateDraft({ parallelLimit: event.target.value })
                  }
                />
                <div className="flex flex-wrap gap-1.5">
                  <Button
                    type="button"
                    variant={draft.parallelLimit === "" ? "secondary" : "outline"}
                    size="sm"
                    className="h-7 px-2 text-xs"
                    onClick={() => updateDraft({ parallelLimit: "" })}
                  >
                    {t("share.unlimited")}
                  </Button>
                  <Button
                    type="button"
                    variant={
                      draft.parallelLimit === String(DEFAULT_PARALLEL_LIMIT)
                        ? "secondary"
                        : "outline"
                    }
                    size="sm"
                    className="h-7 px-2 text-xs"
                    onClick={() =>
                      updateDraft({
                        parallelLimit: String(DEFAULT_PARALLEL_LIMIT),
                      })
                    }
                  >
                    {DEFAULT_PARALLEL_LIMIT}
                  </Button>
                </div>
                {parallelLimitInvalid ? (
                  <p id="bundle-share-parallel-limit-error" className="text-xs text-destructive">
                    {t("provider.share.limitInvalid")}
                  </p>
                ) : parallelLimitLegacy ? (
                  <p id="bundle-share-parallel-limit-error" className="text-xs text-warning">
                    {t("provider.share.limitLegacyZero")}
                  </p>
                ) : null}
              </div>
              <div className="space-y-2">
                <Label id="bundle-share-expiry-label">{t("share.expiration")}</Label>
                <Select
                  value={draft.expiry}
                  onValueChange={(expiry) =>
                    updateDraft({
                      expiry: expiry as ProviderBundleShareDraft["expiry"],
                    })
                  }
                >
                  <SelectTrigger aria-labelledby="bundle-share-expiry-label" aria-describedby="bundle-share-expiry-hint">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {currentExpiryMs != null ? (
                      <SelectItem value="current">
                        {currentExpiryMs <= Date.now()
                          ? t("provider.share.expiryEnded", { date: new Date(currentExpiryMs).toLocaleString(i18n.language) })
                          : t("provider.share.expiryCurrent", { date: new Date(currentExpiryMs).toLocaleString(i18n.language) })}
                      </SelectItem>
                    ) : null}
                    <SelectItem value="permanent">
                      {t("share.expiry.permanent")}
                    </SelectItem>
                    {BUNDLE_SHARE_EXPIRY_PRESETS.map((preset) => (
                      <SelectItem key={preset.value} value={preset.value}>
                        {t("provider.share.expiryFromNow", { duration: t(preset.labelKey) })}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <p id="bundle-share-expiry-hint" className="text-xs text-muted-foreground">
                  {t("provider.share.expiryHint")}
                </p>
              </div>
            </div>
          </div>
          <div className="border-t border-border-default/70 pt-4 md:col-span-2">
            {grokMedia && (!draft.baseline || draft.baseline.grantCapabilityPolicy) && (
              <p className="mb-2 text-xs text-muted-foreground">{t("share.grantMedia.byUserHint")}</p>
            )}
            <ShareUserGrantsEditor grantCapabilities={draft.baseline?.grantCapabilityPolicy} shareTokenLimit={Number(draft.tokenLimit) || -1}
              shareId={draft.baseline?.shareId}
              configRevision={draft.baseline?.configRevision}
              disabled={disabled}
              freeAccess={draft.freeAccess}
              value={displayedUserGrants}
              ownerEmail={normalizedOwnerEmail}
              defaultPolicy={defaultUserPolicy}
              protectedEmails={protectedGrantEmails}
              usageEdits={draft.userUsageEdits}
              savedGrants={draft.baseline?.userGrants ?? {}}
              valueUsageInitializations={draft.userValueUsageInitializations}
              onValueUsageInitializationsChange={updateValueUsageInitializations}
              onUsageEditsChange={updateUserUsageEdits}
              onChange={userGrants => updateUserGrants(userGrants)}
            />
          </div>
        </div>
      ) : null}
    </Section>
  );
}

function CursorMigrationPreview({
  bundle,
  onCancel,
  onCreateGrok,
}: {
  bundle: ProviderBundleView;
  onCancel: () => void;
  onCreateGrok?: () => void;
}) {
  const { t } = useTranslation();
  const references = useQuery({
    queryKey: ["retired-provider-references", bundle.id, bundle.revision],
    queryFn: () => providersApi.getBundleDeletePreview(bundle.id),
    staleTime: 0,
  });
  const shareList = references.isError
    ? t("cursorRetirement.readError")
    : references.data
      ? references.data.shareIds.join(", ") || t("cursorRetirement.none")
      : t("common.loading");

  return (
    <section className="space-y-4 rounded-lg border p-5">
      <h2 className="text-lg font-semibold">
        {bundle.name} · {t("cursorRetirement.preview")}
      </h2>
      <p>{t("cursorRetirement.instructions")}</p>
      <ul className="space-y-1">
        {Object.values(bundle.surfaces).map((resource) => {
          const settings = { ...resource.provider.settingsConfig };
          const profile = resource.profileId ? profileById(resource.profileId) : undefined;
          const model = readUpstreamModel(settings) || profile?.defaultUpstreamModel;
          const passthrough = profile && readModelPolicy(settings, profile) === "passthrough";
          const fast = !passthrough && model && [
            "cursor-composer-fast", "composer-2.5-fast", "grok-composer", "grok-composer-2.5-fast",
          ].includes(model);
          return (
            <li key={resource.app}>
              <strong>{APP_LABELS[resource.app]}</strong>
              {" · "}{passthrough ? t("providerBundle.modelPassthrough") : model || "—"}
              {" · "}{t(fast ? "cursorRetirement.fast" : "cursorRetirement.selectModel")}
            </li>
          );
        })}
      </ul>
      <p>{t("cursorRetirement.shares")} · {shareList}</p>
      <p>{t("cursorRetirement.ledger")}</p>
      <div className="flex gap-2">
        <Button variant="outline" onClick={onCancel}>{t("common.back")}</Button>
        {onCreateGrok && <Button onClick={onCreateGrok}>{t("cursorRetirement.create")}</Button>}
      </div>
    </section>
  );
}

export function ProviderBundleEditor(props: ProviderBundleEditorProps) {
  if (props.bundle && isRetiredCursorBundle(props.bundle)) {
    return (
      <CursorMigrationPreview
        bundle={props.bundle}
        onCancel={props.onCancel}
        onCreateGrok={props.onCreateGrok}
      />
    );
  }
  return <ActiveProviderBundleEditor {...props} />;
}

function ActiveProviderBundleEditor({
  initialFamilyId,
  bundle,
  duplicate = false,
  initialSection,
  onCancel,
  onSaved,
  onOpenShareSettings,
}: ProviderBundleEditorProps) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const initialFamily = (initialFamilyId && familyById(initialFamilyId)) || recommendedFamily();
  const [draft, setDraft] = useState<ProviderBundleEditorDraft>(() =>
    bundle
      ? duplicate
        ? duplicateProviderBundleDraft(bundle)
        : editProviderBundleDraft(bundle)
      : createDraftForSelectedFamily(initialFamily),
  );
  const persisted =
    (Boolean(bundle) && !duplicate) || draft.expectedRevision !== undefined;
  const family = familyById(draft.familyId) ?? initialFamily;
  const [agyLoginMethod, setAgyLoginMethod] = useState<Exclude<AntigravityLoginMethod, "hub_localhost">>("web_paste");
  const identityEditable = providerBundleIdentityEditable(family);
  const [activeApp, setActiveApp] = useState<CoreProviderApp>(
    draft.surfaces[0]?.app ?? "claude",
  );
  const [createStep, setCreateStep] = useState<CreateStep>(
    persisted ? "supply" : "family",
  );
  const [highestCreateStep, setHighestCreateStep] = useState<CreateStep>(
    persisted ? "share" : "family",
  );
  const [validation, setValidation] = useState<BundleValidationIssue | null>(
    null,
  );
  const [saving, setSaving] = useState(false);
  const savingRef = useRef(false);
  const savedBundleRef = useRef<ProviderBundleView | undefined>(
    bundle && !duplicate ? bundle : undefined,
  );
  const [rebindConfirmation, setRebindConfirmation] =
    useState<BundleRebindConfirmation | null>(null);
  const [shareSavePending, setShareSavePending] = useState(false);
  const [requestDefaults, setRequestDefaults] =
    useState<ProviderRequestDefaults | null>(null);
  const [healthCheckConfig, setHealthCheckConfig] =
    useState<ProviderHealthCheckConfig | null>(null);
  const [modelScopeConfirmOpen, setModelScopeConfirmOpen] = useState(false);
  // The three cards that always hold a decision start open; the rest are opt-in, so a
  // fresh provider is a short page instead of six equally loud blocks of whitespace.
  const [openCards, setOpenCards] = useState<Record<ConfigCardId, boolean>>({
    connection: true,
    model: true,
    surfaces: true,
    diagnostics: false,
    features: false,
    accountOps: false,
  });
  const [revealedCredentialValues, setRevealedCredentialValues] = useState<
    Record<string, string>
  >({});
  const [credentialRevealStatuses, setCredentialRevealStatuses] = useState<
    Record<string, CredentialRevealStatus>
  >({});
  const credentialRevealGeneration = useRef(0);
  const shareSectionRef = useRef<HTMLDivElement>(null);
  const sharesQuery = useSharesQuery();
  const clientTunnelQuery = useClientTunnelQuery();
  const existingShare = shareForBundle(sharesQuery.data, draft.id);
  const [shareDraft, setShareDraft] = useState<ProviderBundleShareDraft>(() =>
    createBundleShareDraft(existingShare),
  );
  const shareSaveAttempt = useRef<BundleShareSaveAttempt>();
  const draftBaselineRef = useRef(stableStringify(draft));
  const shareBaselineRef = useRef(stableStringify(shareDraft));
  const shareDirtyRef = useRef(false);
  const shareDirty = stableStringify(shareDraft) !== shareBaselineRef.current;
  shareDirtyRef.current = shareDirty || shareSavePending;
  const dirty =
    stableStringify(draft) !== draftBaselineRef.current ||
    shareDirty ||
    shareSavePending;
  const closeGuard = useUnsavedChangesGuard({
    active: true,
    dirty: dirty && !saving,
    onClose: onCancel,
  });
  const accountsQuery = useManagedAccountsQuery();
  const credentialProfile = profileById(family.credentialProfileId);
  const credentialSourceApp = credentialProfile?.app;
  const configuredCredentialSlotsKey = Object.entries(draft.secrets)
    .filter(([, secret]) => secret.configured)
    .map(([slot]) => slot)
    .sort()
    .join("\n");
  const allowedModelPolicies = modelPoliciesForFamily(family);
  const defaultSharedModel = defaultUpstreamModelForFamily(family);
  const perAppModelPolicySupported = supportsPerAppModelPolicy(family);
  const perAppModelPolicyRequired = requiresPerAppModelPolicy(family);
  const fixedModelSurfaces = draft.surfaces.filter(
    (surface) => modelPoliciesForSurface(surface).length === 1,
  );
  const enabledTestApps = BUNDLE_TEST_APP_ORDER.filter((app) =>
    draft.surfaces.some((surface) => surface.app === app && surface.enabled),
  );
  const managedProviderType =
    credentialProfile?.credentialPolicy.mode === "managed_account"
      ? credentialProfile.credentialPolicy.accountProviderType
      : undefined;
  const hasSavedCatalog = [
    "family.grok_oauth", "family.qoder_cosy", "family.kimi_code",
  ].includes(family.familyId);
  const savedBindingDraft = useMemo(
    () => hasSavedCatalog && persisted && bundle ? editProviderBundleDraft(bundle) : undefined,
    [hasSavedCatalog, persisted, bundle],
  );
  function savedModelScope(app?: CoreProviderApp): SavedModelScope | null | undefined {
    if (!hasSavedCatalog) return undefined;
    const saved = savedBindingDraft;
    const resource = app && bundle?.surfaces[app];
    if (!app || !saved || !resource?.runtime) return null;
    const bindingChanged =
      saved.id !== draft.id || saved.expectedRevision !== draft.expectedRevision ||
      saved.endpoint !== draft.endpoint ||
      Object.values(draft.secrets).some((secret) => secret.clear || secret.value);
    if (bindingChanged) return null;

    const original = saved.surfaces.find((surface) => surface.app === app);
    const current = draft.surfaces.find((surface) => surface.app === app);
    if (!original || !current || current.endpoint !== original.endpoint ||
      current.profileId !== original.profileId || current.secret.clear || current.secret.value ||
      stableStringify(original.headers) !== stableStringify(current.headers)) return null;

    if (managedProviderType) {
      const binding = resource.provider.meta?.authBinding;
      if (binding?.accountId !== draft.accountId || binding.authIdentityGeneration !== draft.accountGeneration) return null;
      const currentAccount = accountsQuery.data?.find((account) =>
        account.id === draft.accountId &&
        normalizeManagedAuthProvider(account.provider) === normalizeManagedAuthProvider(managedProviderType),
      );
      if (accountsQuery.data && currentAccount?.authIdentityGeneration !== draft.accountGeneration) return null;
    }
    return {
      app, providerId: resource.provider.id, providerRevision: resource.revision,
      runtimeFingerprint: resource.runtime.runtimeFingerprint,
    };
  }
  const globalCatalogApp = credentialSourceApp && bundle?.enabledApps.includes(credentialSourceApp) &&
    bundle.surfaces[credentialSourceApp]?.runtime
    ? credentialSourceApp
    : bundle?.enabledApps.find((app) => bundle.surfaces[app]?.runtime) ?? credentialSourceApp;
  const buddyCatalog = useBuddyModelCatalog(
    managedProviderType, draft.accountId, draft.accountGeneration,
    draft.modelPolicyScope === "global" ? draft.modelPolicy === "single"
      : draft.surfaces.some((surface) => surface.modelPolicy === "single"),
  );
  const zenCatalog = useZenModelCatalog(
    family.familyId,
    draft.modelPolicyScope === "global" ? draft.modelPolicy === "single"
      : draft.surfaces.some((surface) => surface.modelPolicy === "single"),
  );
  const accounts = useMemo(
    () =>
      accountsQuery.data?.filter(
        (account) =>
          managedProviderType &&
          normalizeManagedAuthProvider(account.provider) ===
            normalizeManagedAuthProvider(managedProviderType),
      ) ?? [],
    [accountsQuery.data, managedProviderType],
  );
  const commonEndpointEditable =
    family.endpointScope === "bundle" &&
    family.surfaces.some((surface) => {
      const profile = profileById(surface.profileId);
      return profile ? profileAllowsEndpointEditing(profile) : false;
    });
  const codexDriverOptions = draft.surfaces.some((surface) => {
    const profile = profileById(surface.profileId);
    return profile
      ? driverForProfile(profile)?.driverId === "oauth.openai_codex"
      : false;
  });
  const codexControlTarget = codexDriverOptions
    ? resolvePersistedCodexControlTarget(bundle, draft, duplicate)
    : null;
  const codexControlAccount = codexControlTarget
    ? accounts.find((account) => account.id === codexControlTarget.accountId)
    : undefined;
  const codexControlWorkspaceId =
    codexControlAccount?.selected_workspace_id ??
    codexControlAccount?.workspaces?.[0]?.id;
  const grokDriverOptions = draft.surfaces.some((surface) => {
    const profile = profileById(surface.profileId);
    return profile
      ? driverForProfile(profile)?.driverId === "oauth.grok_responses"
      : false;
  });
  const ownerEmail =
    existingShare?.ownerEmail ??
    clientTunnelQuery.data?.config.ownerEmail ??
    "";

  useEffect(() => {
    let active = true;
    void Promise.all([
      providersApi.getRequestDefaults(),
      providersApi.getHealthCheckConfig(),
    ])
      .then(([request, health]) => {
        if (active) {
          setRequestDefaults(request);
          setHealthCheckConfig(health);
        }
      })
      .catch((error) => {
        if (active) {
          setRequestDefaults(null);
          setHealthCheckConfig(null);
          toast.error(error instanceof Error ? error.message : String(error));
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (credentialProfile?.credentialPolicy.mode !== "managed_account") return;
    if (draft.accountId) {
      if (draft.accountGeneration != null) return;
      const account = accounts.find((item) => item.id === draft.accountId);
      if (account?.authIdentityGeneration == null) return;
      setDraft((current) => {
        if (
          current.accountId !== account.id ||
          current.accountGeneration != null
        ) {
          return current;
        }
        return {
          ...current,
          accountGeneration: account.authIdentityGeneration,
        };
      });
      return;
    }
    const preferred = preferredManagedAccount(accounts);
    if (!preferred) return;
    setDraft((current) => {
      if (current.accountId) return current;
      return {
        ...current,
        accountId: preferred.id,
        accountGeneration: preferred.authIdentityGeneration,
      };
    });
  }, [
    accounts,
    credentialProfile?.credentialPolicy.mode,
    draft.accountGeneration,
    draft.accountId,
  ]);

  useEffect(() => {
    const generation = credentialRevealGeneration.current + 1;
    credentialRevealGeneration.current = generation;
    setRevealedCredentialValues({});
    setCredentialRevealStatuses({});

    const slots = configuredCredentialSlotsKey
      ? configuredCredentialSlotsKey.split("\n")
      : [];
    if (!persisted || !credentialSourceApp || slots.length === 0) return;

    setCredentialRevealStatuses(
      Object.fromEntries(slots.map((slot) => [slot, "loading" as const])),
    );
    for (const slot of slots) {
      void providersApi
        .getCredential(credentialSourceApp, draft.id, slot)
        .then((value) => {
          if (credentialRevealGeneration.current !== generation) return;
          setRevealedCredentialValues((current) => ({
            ...current,
            [slot]: value,
          }));
          setCredentialRevealStatuses((current) => ({
            ...current,
            [slot]: "ready",
          }));
        })
        .catch(() => {
          if (credentialRevealGeneration.current !== generation) return;
          setCredentialRevealStatuses((current) => ({
            ...current,
            [slot]: "error",
          }));
        });
    }

    return () => {
      if (credentialRevealGeneration.current === generation) {
        credentialRevealGeneration.current += 1;
      }
    };
  }, [
    configuredCredentialSlotsKey,
    credentialSourceApp,
    draft.expectedRevision,
    draft.id,
    persisted,
  ]);

  useEffect(() => {
    const nextShareDraft = createBundleShareDraft(existingShare);
    if (shareDirtyRef.current) return;
    const nextFingerprint = stableStringify(nextShareDraft);
    if (nextFingerprint === shareBaselineRef.current) return;
    shareBaselineRef.current = nextFingerprint;
    setShareDraft(nextShareDraft);
  }, [existingShare?.id, existingShare?.configRevision]);

  useEffect(() => {
    if (initialSection !== "share") return;
    const frame = requestAnimationFrame(() => {
      shareSectionRef.current?.scrollIntoView?.({
        behavior: "smooth",
        block: "start",
      });
    });
    return () => cancelAnimationFrame(frame);
  }, [initialSection]);

  useEffect(() => {
    if (!shareDraft.enabled || shareDraft.subdomain.trim() || existingShare)
      return;
    let active = true;
    void shareApi
      .suggestShareSlug()
      .then((result) => {
        if (active)
          setShareDraft((current) => ({
            ...current,
            subdomain: result.subdomain,
          }));
      })
      .catch((error) => {
        if (active) {
          toast.error(error instanceof Error ? error.message : String(error));
        }
      });
    return () => {
      active = false;
    };
  }, [existingShare, shareDraft.enabled, shareDraft.subdomain]);

  const applyFamily = (familyId: string) => {
    if (persisted) return;
    const next = familyById(familyId);
    if (!next) return;
    const nextDraft = createDraftForSelectedFamily(next);
    setAgyLoginMethod("web_paste");
    setDraft(nextDraft);
    setActiveApp(nextDraft.surfaces[0]?.app ?? "claude");
    setShareDraft(createBundleShareDraft());
    setValidation(null);
    setCreateStep("family");
    setHighestCreateStep("family");
  };

  const changeFamily = (familyId: string) => {
    if (persisted || familyId === draft.familyId) return;
    applyFamily(familyId);
  };

  const changeAntigravityMethod = (method: AntigravityLoginMethod) => {
    const provider = antigravityProviderForMethod(method);
    if (provider !== managedProviderType) {
      if (persisted) return;
      const target = familyById(provider === "agy_oauth" ? "family.antigravity_cli" : "family.antigravity_oauth");
      if (!target) return;
      const defaults = createDraftForSelectedFamily(target);
      setDraft((current) => ({
        ...current,
        familyId: target.familyId,
        name: defaults.name,
        websiteUrl: defaults.websiteUrl,
        endpoint: defaults.endpoint,
        accountId: "",
        accountGeneration: undefined,
        surfaces: defaults.surfaces.map((surface) => {
          const previous = current.surfaces.find((item) => item.app === surface.app);
          if (!previous) return surface;
          return {
            ...surface,
            enabled: previous.enabled,
            modelPolicy: previous.modelPolicy,
            upstreamModel: previous.upstreamModel,
            headers: previous.headers,
          };
        }),
      }));
      setValidation(null);
    }
    if (method !== "hub_localhost") setAgyLoginMethod(method);
  };

  const validationMessage = (issue: BundleValidationIssue): string =>
    t(`providerBundle.validation.${issue.code}`, {
      defaultValue: issue.message,
      app: issue.surface ? APP_LABELS[issue.surface] : undefined,
    });

  const setCardOpen = (card: ConfigCardId, open: boolean) =>
    setOpenCards((current) => ({ ...current, [card]: open }));

  const revealCard = (card: ConfigCardId) => {
    setCardOpen(card, true);
    scrollToWhenRendered(`bundle-card-${card}`, "start");
  };

  const focusSurface = (app: CoreProviderApp) => {
    setActiveApp(app);
    revealCard("surfaces");
  };

  const focusIssue = (issue: BundleValidationIssue) => {
    if (issue.surface) setActiveApp(issue.surface);
    if (!persisted) {
      setCreateStep(issue.field === "family" ? "family" : "supply");
    }
    // A collapsed card keeps its content unmounted, so opening it has to happen before
    // there is anything to scroll to.
    const card = cardForValidationField(issue.field, family.endpointScope);
    if (card) setCardOpen(card, true);
    scrollToWhenRendered(bundleValidationFieldId(issue), "center");
  };

  const selectCreateStep = (step: CreateStep) => {
    if (!canVisitCreateStep(step, highestCreateStep)) return;
    setCreateStep(step);
  };

  const advanceCreateStep = () => {
    const next = nextCreateStep(createStep);
    if (!next) return;
    setHighestCreateStep((current) => unlockCreateStep(current, next));
    setCreateStep(next);
  };

  const retreatCreateStep = () => {
    const previous = previousCreateStep(createStep);
    if (previous) setCreateStep(previous);
  };

  const retryCredentialReveal = async (slot: string) => {
    if (!persisted || !credentialSourceApp) return;
    const generation = credentialRevealGeneration.current;
    setCredentialRevealStatuses((current) => ({
      ...current,
      [slot]: "loading",
    }));
    try {
      const value = await providersApi.getCredential(
        credentialSourceApp,
        draft.id,
        slot,
      );
      if (credentialRevealGeneration.current !== generation) return;
      setRevealedCredentialValues((current) => ({
        ...current,
        [slot]: value,
      }));
      setCredentialRevealStatuses((current) => ({
        ...current,
        [slot]: "ready",
      }));
    } catch {
      if (credentialRevealGeneration.current !== generation) return;
      setCredentialRevealStatuses((current) => ({
        ...current,
        [slot]: "error",
      }));
    }
  };

  const updateSurface = (next: BundleSurfaceEditorDraft) =>
    setDraft((current) =>
      normalizeBundleTestApp({
        ...current,
        surfaces: current.surfaces.map((surface) =>
          surface.app === next.app ? next : surface,
        ),
      }),
    );

  const setDriverOption = <K extends CodexFeatureOptionKey>(key: K, checked: CodexFeatureOptionValues[K]) =>
    setDraft((current) => ({
      ...current,
      surfaces: current.surfaces.map((surface) => {
        const profile = profileById(surface.profileId);
        if (driverForProfile(profile!)?.driverId !== "oauth.openai_codex")
          return surface;
        return {
          ...surface,
          driverOptions: { ...surface.driverOptions, [key]: checked },
        };
      }),
    }));

  const setGrokDriverOption = (key: GrokFeatureOptionKey, checked: boolean) =>
    setDraft((current) => ({
      ...current,
      surfaces: current.surfaces.map((surface) => {
        const profile = profileById(surface.profileId);
        if (driverForProfile(profile!)?.driverId !== "oauth.grok_responses")
          return surface;
        return {
          ...surface,
          driverOptions: { ...surface.driverOptions, [key]: checked },
        };
      }),
    }));

  const submit = async (confirmation?: BundleRebindConfirmation) => {
    if (savingRef.current) return;
    const nextValidation = firstBundleValidationIssue(draft);
    setValidation(nextValidation);
    if (nextValidation) {
      toast.error(validationMessage(nextValidation));
      focusIssue(nextValidation);
      return;
    }
    if (
      shareDraft.enabled &&
      shareDraft.subdomain.trim() &&
      !isValidShareSlug(shareDraft.subdomain)
    ) {
      if (!persisted) setCreateStep("share");
      toast.error(
        t("share.validation.invalidShareSlug", {
          defaultValue:
            "Share slug must be 6-30 lowercase DNS characters without '--'",
        }),
      );
      return;
    }
    if (
      Object.values(shareDraft.userGrants).some(
        (grant) => !isValidShareEmail(grant.email),
      )
    ) {
      if (!persisted) setCreateStep("share");
      toast.error(
        t("share.validation.invalidEmail", {
          defaultValue: "邮箱格式无效",
        }),
      );
      return;
    }
    savingRef.current = true;
    setSaving(true);
    const session = readWebSessionToken();
    let providerSaved = false;
    try {
      if (family.familyId === "family.custom_http") {
        await providersApi.validateBundleDraft(
          toProviderBundleWriteDraft(draft),
          shareDraft.enabled,
        );
      }
      const result = confirmation
        ? {
            kind: "saved" as const,
            bundle: await applyBundleProviderSave(draft, confirmation),
          }
        : await prepareBundleProviderSave(draft, savedBundleRef.current);
      if (result.kind === "confirm") {
        setRebindConfirmation(result.confirmation);
        return;
      }
      const saved = result.bundle;
      providerSaved = true;
      savedBundleRef.current = saved;
      setRebindConfirmation(null);
      const savedDraft = editProviderBundleDraft(saved);
      setDraft(savedDraft);
      draftBaselineRef.current = stableStringify(savedDraft);
      setShareSavePending(true);
      const savedShare = await saveBundleShare(saved.id, shareDraft, existingShare, {
        providerRevision: saved.revision,
        session,
        attempt: shareSaveAttempt,
      });
      const savedShareDraft = savedShare
        ? createBundleShareDraft(savedShare)
        : shareDraft;
      shareBaselineRef.current = stableStringify(savedShareDraft);
      setShareDraft(savedShareDraft);
      setShareSavePending(false);
      await Promise.allSettled([
        queryClient.invalidateQueries({ queryKey: ["provider-bundles"] }),
        queryClient.invalidateQueries({ queryKey: shareKeys.list() }),
        queryClient.invalidateQueries({ queryKey: managedAccountKeys.all }),
      ]);
      toast.success(
        t("providerBundle.saved", { defaultValue: "供应商已保存" }),
      );
      onSaved(saved);
    } catch (error) {
      setRebindConfirmation(null);
      if (error instanceof BundleSaveUncertainError && error.latest) {
        const latest = error.latest;
        const recovered = reconcileBundleSaveDraft(draft, latest);
        if (recovered) {
          savedBundleRef.current = latest;
          draftBaselineRef.current = stableStringify(
            editProviderBundleDraft(latest),
          );
          setDraft(recovered);
          setShareSavePending(true);
        }
      }
      await Promise.allSettled([
        queryClient.invalidateQueries({ queryKey: ["provider-bundles"] }),
        queryClient.invalidateQueries({ queryKey: shareKeys.list() }),
        queryClient.invalidateQueries({ queryKey: managedAccountKeys.all }),
      ]);
      if (error instanceof GrantReviewCancelled) return;
      const conflict = bundleCredentialConflict(error, t);
      if (conflict) {
        setValidation(conflict);
        focusIssue(conflict);
      }
      const message =
        conflict?.message ??
        (error instanceof Error ? error.message : String(error));
      toast.error(
        providerSaved
          ? t("providerBundle.shareSaveFailed", { error: message })
          : error instanceof BundleSaveUncertainError
            ? t(
                error.latest
                  ? "providerBundle.saveUncertainReadBack"
                  : "providerBundle.saveUncertain",
                { diagnostics: error.diagnostics },
              )
            : isBundleRefreshConflict(error)
              ? t("providerBundle.saveConflict", { error: message })
              : message,
      );
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  };

  const shareUrl = existingShare?.tunnelUrl ?? existingShare?.subdomain;
  const showFamilyStep = !persisted && createStep === "family";
  const showSupplyStep = persisted || createStep === "supply";
  const showShareStep = persisted || createStep === "share";
  const showSurfaceTabs =
    draft.surfaces.length > 1 || family.endpointScope === "surface";
  const activeSurface =
    draft.surfaces.find((surface) => surface.app === activeApp) ??
    draft.surfaces[0];

  const readiness = bundleReadiness(draft);
  const surfaceTone = (app: CoreProviderApp) => {
    const item = readiness.surfaces.find((entry) => entry.app === app);
    return item ? readinessTone(item) : "off";
  };
  // Each card only claims the gaps it can actually fix: a missing per-App model is the
  // model card's problem even though it is a Surface-level value.
  const modelGap = readiness.surfaces.some(
    (surface) => surface.ownGap === "model",
  );
  const surfaceGapCount = readiness.surfaces.filter(
    (surface) => surface.ownGap && surface.ownGap !== "model",
  ).length;
  const selectedAccount = accounts.find(
    (account) => account.id === draft.accountId,
  );
  const connectionSummary =
    [
      credentialProfile?.credentialPolicy.mode === "managed_account"
        ? (selectedAccount ? managedAuthAccountLabel(selectedAccount) : null)
        : null,
      commonEndpointEditable ? draft.endpoint.trim() || null : null,
    ]
      .filter(Boolean)
      .join(" · ") || null;
  const modelSummary =
    draft.modelPolicyScope === "per_app"
      ? t("providerBundle.modelScopePerApp")
      : draft.modelPolicy === "single"
        ? draft.upstreamModel.trim() || t("providerBundle.modelSingle")
        : t("providerBundle.modelPassthrough");
  const surfacesSummary =
    draft.surfaces
      .filter((surface) => surface.enabled)
      .map((surface) => APP_LABELS[surface.app])
      .join(" · ") || t("providerBundle.surfaceOff", { defaultValue: "关" });
  const automaticProbeApp = automaticBundleProbeApp(draft.surfaces);
  const probeModel = bundleProbeModel(draft, draft.testApp, healthCheckConfig?.testModels[draft.testApp]);
  const diagnosticsSummary = automaticProbeApp ? [
    APP_LABELS[draft.testApp],
    probeModel.effectiveModel,
  ]
    .filter(Boolean)
    .join(" · ") : t("health.unsupported");
  const surfaceTestModelOverrides = enabledTestApps.filter((app) =>
    !bundleProbeModel(draft, app).fixedModel && draft.surfaceTestModels[app]?.trim(),
  ).length;
  const enabledFeatureCount = [
    "codexFastMode",
    "codexImageGenerationEnabled",
    "codexWebsocketEnabled",
    "grokImageGenerationEnabled",
    "grokImageEditEnabled",
    "grokVideoGenerationEnabled",
  ].filter((key) =>
    draft.surfaces.some(
      (surface) =>
        key === "codexFastMode"
          ? surface.driverOptions.codexServiceTier
            ? surface.driverOptions.codexServiceTier !== "standard"
            : surface.driverOptions.codexFastMode === true
          : surface.driverOptions[
              key as keyof BundleSurfaceEditorDraft["driverOptions"]
            ] === true,
    ),
  ).length;
  const featuresSummary = enabledFeatureCount
    ? t("providerBundle.featuresEnabledCount", {
        defaultValue: "已开启 {{count}} 项",
        count: enabledFeatureCount,
      })
    : t("providerBundle.featuresAllOff", { defaultValue: "全部关闭" });

  return (
    <fieldset
      disabled={saving}
      className="mx-auto m-0 flex min-w-0 w-full max-w-5xl flex-col gap-6 border-0 p-0 pb-24"
    >
      <div className="flex items-center gap-3">
        <Button
          type="button"
          size="icon"
          variant="outline"
          onClick={closeGuard.requestClose}
          title={t("common.back")}
        >
          <ArrowLeft className="h-4 w-4" />
        </Button>
        <div className="min-w-0 flex-1">
          <h1 className="truncate text-lg font-semibold">
            {persisted
              ? t("providerBundle.edit", { defaultValue: "编辑供应商" })
              : t("providerBundle.create", { defaultValue: "新建供应商" })}
          </h1>
          <div className="mt-1 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
            {family.surfaces.map((surface) => (
              <AppLogo key={surface.app} app={surface.app} />
            ))}
            <span className="truncate">{familyLabel(family, t)}</span>
            {dirty ? (
              <Badge variant="outline">
                {t("providerBundle.unsaved", { defaultValue: "未保存" })}
              </Badge>
            ) : null}
          </div>
        </div>
      </div>

      {!persisted ? (
        <div
          role="tablist"
          aria-label={t("providerBundle.stepNavigation", {
            defaultValue: "Provider creation steps",
          })}
          className="grid grid-cols-3 gap-2"
        >
          {CREATE_STEPS.map((step, index) => (
            <button
              key={step}
              id={`bundle-tab-${step}`}
              type="button"
              role="tab"
              aria-selected={createStep === step}
              aria-controls={`bundle-section-${step}`}
              aria-disabled={!canVisitCreateStep(step, highestCreateStep)}
              disabled={!canVisitCreateStep(step, highestCreateStep)}
              className={cn(
                "min-w-0 rounded-md border px-2 py-2 text-center text-xs font-medium sm:px-3 sm:text-sm",
                createStep === step
                  ? "border-primary bg-primary/5 text-foreground"
                  : "border-border text-muted-foreground",
                !canVisitCreateStep(step, highestCreateStep) &&
                  "cursor-not-allowed opacity-50",
              )}
              onClick={() => selectCreateStep(step)}
            >
              {index + 1}.{" "}
              {step === "family"
                ? t("providerBundle.stepFamily", { defaultValue: "选择类型" })
                : step === "supply"
                  ? t("providerBundle.stepSupply", { defaultValue: "配置" })
                  : t("providerBundle.stepShare", { defaultValue: "远程分享" })}
            </button>
          ))}
        </div>
      ) : (
        <div className="flex flex-wrap gap-2 text-xs">
          {(
            [
              [
                "supply",
                t("providerBundle.stepSupply", { defaultValue: "配置" }),
              ],
              [
                "share",
                t("providerBundle.stepShare", { defaultValue: "远程分享" }),
              ],
            ] as const
          ).map(([section, label]) => (
            <Button
              key={section}
              type="button"
              size="sm"
              variant="outline"
              onClick={() =>
                document
                  .getElementById(`bundle-section-${section}`)
                  ?.scrollIntoView({ behavior: "smooth", block: "start" })
              }
            >
              {label}
            </Button>
          ))}
        </div>
      )}

      <div className="space-y-6">
        {showFamilyStep ? (
          <div
            id="bundle-section-family"
            role="tabpanel"
            aria-labelledby="bundle-tab-family"
          >
            <Section
              title={t("providerBundle.family", { defaultValue: "供应商类型" })}
            >
              <FamilyPicker
                selectedFamilyId={draft.familyId}
                onSelect={changeFamily}
                onAutoSelect={applyFamily}
              />
            </Section>
          </div>
        ) : null}

        {showSupplyStep ? (
          <div
            id="bundle-section-supply"
            role="tabpanel"
            aria-labelledby="bundle-tab-supply"
            className="space-y-4"
          >
            <BundleReadinessBar readiness={readiness} onSelect={focusSurface} />

            <Section
              title={t("providerBundle.basic", { defaultValue: "基本信息" })}
            >
              <div className="grid gap-4 md:grid-cols-2">
                <div className="space-y-2 md:col-span-2">
                  <div className="flex items-center justify-center">
                    <ProviderIconControl
                      icon={resolveBundleIcon(draft.familyId, draft.icon)}
                      iconColor={draft.iconColor}
                      providerName={draft.name}
                      onChange={(icon, iconColor) =>
                        setDraft((current) => ({
                          ...current,
                          icon,
                          iconColor,
                        }))
                      }
                    />
                  </div>
                  {persisted ? (
                    <p className="text-center text-sm text-muted-foreground">
                      {familyLabel(family, t)}
                    </p>
                  ) : null}
                  {duplicate ? (
                    <p className="text-center text-sm text-muted-foreground">
                      {t("providerBundle.duplicateSecretsCleared", {
                        defaultValue:
                          "Credentials are not copied. Enter them again before saving.",
                      })}
                    </p>
                  ) : null}
                </div>
                <div className="space-y-2">
                  <Label>{t("serverProviderForm.basic.name")}</Label>
                  <Input
                    id={bundleValidationFieldId({
                      code: "nameRequired",
                      field: "name",
                      message: "",
                    })}
                    value={draft.name}
                    className={cn(
                      fieldErrorClass(
                        matchesBundleValidationIssue(validation, "name"),
                      ),
                      !identityEditable &&
                        "cursor-default bg-muted/40 text-muted-foreground",
                    )}
                    readOnly={!identityEditable}
                    onChange={(event) =>
                      identityEditable &&
                      setDraft({ ...draft, name: event.target.value })
                    }
                  />
                </div>
                <div className="space-y-2">
                  <Label>{t("serverProviderForm.basic.website")}</Label>
                  <Input
                    type="url"
                    value={draft.websiteUrl}
                    readOnly={!identityEditable}
                    className={cn(
                      !identityEditable &&
                        "cursor-default bg-muted/40 text-muted-foreground",
                    )}
                    onChange={(event) =>
                      identityEditable &&
                      setDraft({ ...draft, websiteUrl: event.target.value })
                    }
                  />
                </div>
                <div className="space-y-2 md:col-span-2">
                  <Label>{t("serverProviderForm.basic.notes")}</Label>
                  <Textarea
                    rows={2}
                    value={draft.notes}
                    onChange={(event) =>
                      setDraft({ ...draft, notes: event.target.value })
                    }
                  />
                </div>
              </div>
            </Section>

            <ConfigCard
              id="bundle-card-connection"
              title={t("providerBundle.cardConnection", {
                defaultValue: "上游连接",
              })}
              icon={<KeyRound className="h-4 w-4 text-muted-foreground" />}
              summary={connectionSummary}
              status={<CardGapStatus gap={readiness.connection} />}
              open={openCards.connection}
              onOpenChange={(open) => setCardOpen("connection", open)}
            >
              <div className="space-y-5">
                {credentialProfile?.credentialPolicy.mode ===
                "managed_account" ? (
                  <div
                    id={bundleValidationFieldId({
                      code: "accountRequired",
                      field: "account",
                      message: "",
                    })}
                    className={cn(
                      matchesBundleValidationIssue(validation, "account") &&
                        "rounded-md border border-destructive p-3",
                    )}
                  >
                    {(managedProviderType === "agy_oauth" || managedProviderType === "antigravity_oauth") && (
                      <div className="mb-4">
                        <AntigravityAuthMethod
                          value={managedProviderType === "antigravity_oauth" ? "hub_localhost" : agyLoginMethod}
                          providers={persisted ? [managedProviderType] : undefined}
                          onChange={changeAntigravityMethod}
                        />
                      </div>
                    )}
                    <ManagedAccountSection
                      providerType={
                        credentialProfile.credentialPolicy.accountProviderType
                      }
                      selectedAccountId={draft.accountId || null}
                      selectedAccountGeneration={draft.accountGeneration}
                      agyLoginMethod={agyLoginMethod}
                      buddyLoginSite={draft.buddyLoginSite}
                      onBuddyLoginSiteChange={(buddyLoginSite) => {
                        setDraft((current) => ({ ...current, buddyLoginSite }));
                      }}
                      onAccountSelect={(accountId, generation) => {
                        const account = accounts.find(
                          (item) => item.id === accountId,
                        );
                        setDraft((current) => {
                          if (current.familyId !== family.familyId) return current;
                          return {
                            ...current,
                            accountId: accountId ?? "",
                            accountGeneration: generation ?? account?.authIdentityGeneration,
                          };
                        });
                      }}
                    />
                    {matchesBundleValidationIssue(validation, "account") &&
                    validation ? (
                      <p className="mt-2 text-xs text-destructive">
                        {validationMessage(validation)}
                      </p>
                    ) : null}
                  </div>
                ) : null}

                {familyCredentialSlots(family).length ? (
                  <div className="grid gap-4 md:grid-cols-2">
                    {familyCredentialSlots(family).map(
                      ({ logical, pointer }) => {
                        const actualPointer =
                          Object.keys(draft.secrets).find(
                            (slot) =>
                              slot === pointer ||
                              slot.endsWith(
                                pointer.slice(pointer.lastIndexOf("/")),
                              ),
                          ) ?? pointer;
                        const secret = draft.secrets[actualPointer] ?? {
                          configured: false,
                          value: "",
                          clear: false,
                        };
                        const edit = credentialEditForBundleSecret(
                          actualPointer,
                          secret,
                        );
                        const revealedValue =
                          revealedCredentialValues[actualPointer];
                        const revealStatus =
                          credentialRevealStatuses[actualPointer] ?? "idle";
                        const value = credentialInputValue(edit, revealedValue);
                        const loadingCurrent =
                          edit.configured &&
                          edit.action === "keep" &&
                          revealStatus === "loading";
                        const currentRevealFailed =
                          edit.configured &&
                          edit.action === "keep" &&
                          revealStatus === "error";
                        return (
                          <div key={logical} className="space-y-2">
                            <div className="flex min-h-6 items-center justify-between gap-2">
                              <Label>{fieldLabel(logical)}</Label>
                              {loadingCurrent ? (
                                <LoaderCircle className="h-4 w-4 animate-spin text-muted-foreground" />
                              ) : currentRevealFailed ? (
                                <Button
                                  type="button"
                                  size="icon"
                                  variant="ghost"
                                  className="h-6 w-6"
                                  title={t("common.retry")}
                                  aria-label={t("common.retry")}
                                  onClick={() =>
                                    void retryCredentialReveal(actualPointer)
                                  }
                                >
                                  <RefreshCw className="h-3.5 w-3.5" />
                                </Button>
                              ) : null}
                            </div>
                            <SecretInput
                              id={bundleValidationFieldId({
                                code: "credentialRequired",
                                field: "credential",
                                message: "",
                              })}
                              className={fieldErrorClass(
                                matchesBundleValidationIssue(
                                  validation,
                                  "credential",
                                ),
                              )}
                              value={value}
                              disabled={
                                loadingCurrent || edit.action === "clear"
                              }
                              autoComplete="new-password"
                              placeholder={
                                loadingCurrent
                                  ? t("serverProviderForm.credentials.loading")
                                  : currentRevealFailed
                                    ? t(
                                        "serverProviderForm.credentials.loadFailedPlaceholder",
                                      )
                                    : t(
                                        "serverProviderForm.credentials.placeholder",
                                      )
                              }
                              onChange={(event) => {
                                const next = updateCredentialInput(
                                  edit,
                                  event.target.value,
                                  {
                                    optional: logical === "session_token",
                                    revealedValue,
                                    revealStatus,
                                  },
                                );
                                setDraft((current) => ({
                                  ...current,
                                  secrets: {
                                    ...current.secrets,
                                    [actualPointer]:
                                      bundleSecretFromCredentialEdit(next),
                                  },
                                }));
                              }}
                            />
                            {currentRevealFailed ? (
                              <p className="text-xs text-destructive">
                                {t("serverProviderForm.credentials.loadFailed")}
                              </p>
                            ) : null}
                          </div>
                        );
                      },
                    )}
                    {credentialProfile?.formComposition === "aws" ? (
                      <div className="space-y-2">
                        <Label>AWS Region</Label>
                        <Input
                          id={bundleValidationFieldId({
                            code: "awsRegionRequired",
                            field: "awsRegion",
                            message: "",
                          })}
                          className={fieldErrorClass(
                            matchesBundleValidationIssue(
                              validation,
                              "awsRegion",
                            ),
                          )}
                          value={draft.awsRegion}
                          onChange={(event) =>
                            setDraft({
                              ...draft,
                              awsRegion: event.target.value,
                            })
                          }
                        />
                      </div>
                    ) : null}
                  </div>
                ) : null}

                {commonEndpointEditable ? (
                  <div className="space-y-2">
                    <Label htmlFor="provider-bundle-endpoint">
                      {t("serverProviderForm.endpoint.url")}
                    </Label>
                    <Input
                      id={bundleValidationFieldId({
                        code: "endpointInvalid",
                        field: "endpoint",
                        message: "",
                      })}
                      type="url"
                      placeholder="https://api.example.com/v1"
                      className={fieldErrorClass(
                        matchesBundleValidationIssue(validation, "endpoint"),
                      )}
                      value={draft.endpoint}
                      onChange={(event) =>
                        setDraft({ ...draft, endpoint: event.target.value })
                      }
                    />
                  </div>
                ) : null}

                {/* The address lives on each Surface for this family. Say so and point at
                    it, rather than leaving a connection card that looks half-empty. */}
                {family.endpointScope === "surface" ? (
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-dashed px-3 py-2.5">
                    <span className="text-xs text-muted-foreground">
                      {t("providerBundle.endpointPerSurfaceHint", {
                        defaultValue:
                          "该供应商的 API 地址与凭据在每个应用接口里单独配置。",
                      })}
                    </span>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="h-7 px-2 text-xs"
                      onClick={() => revealCard("surfaces")}
                    >
                      {t("providerBundle.goToSurfaces", {
                        defaultValue: "前往应用接口",
                      })}
                      <ArrowRight className="ml-1 h-3.5 w-3.5" />
                    </Button>
                  </div>
                ) : null}

                <div className="space-y-2 border-t pt-4">
                  <div className="flex flex-wrap items-baseline justify-between gap-2">
                    <Label>
                      {t("providerBundle.connectionTimeouts", {
                        defaultValue: "连接与超时",
                      })}
                    </Label>
                    <span className="text-xs text-muted-foreground">
                      {t("providerBundle.timeoutHint", {
                        defaultValue: "留空即使用全局默认值",
                      })}
                    </span>
                  </div>
                  <div className="grid gap-3 sm:grid-cols-3">
                    {[
                      {
                        key: "timeoutSeconds" as const,
                        defaultKey: "requestTimeoutSeconds" as const,
                        label: t("providerBundle.requestTimeoutShort", {
                          defaultValue: "请求超时",
                        }),
                        max: 3_600,
                      },
                      {
                        key: "streamFirstByteTimeoutSeconds" as const,
                        defaultKey: "streamFirstByteTimeoutSeconds" as const,
                        label: t("providerBundle.firstByteTimeoutShort", {
                          defaultValue: "首字节超时",
                        }),
                        max: 600,
                      },
                      {
                        key: "streamIdleTimeoutSeconds" as const,
                        defaultKey: "streamIdleTimeoutSeconds" as const,
                        label: t("providerBundle.streamIdleTimeoutShort", {
                          defaultValue: "流空闲超时",
                        }),
                        max: 3_600,
                      },
                    ].map(({ key, defaultKey, label, max }) => (
                      <div key={key} className="space-y-1.5">
                        <Label
                          htmlFor={`provider-bundle-${key}`}
                          className="text-xs font-normal text-muted-foreground"
                        >
                          {label}
                        </Label>
                        {/* The unit belongs in the field, not in the label: three labels
                            each ending in "（秒）" made the row read as boilerplate. */}
                        <div className="relative">
                          <Input
                            id={`provider-bundle-${key}`}
                            type="number"
                            min={1}
                            max={max}
                            step={1}
                            value={draft.transport[key]}
                            placeholder={
                              requestDefaults
                                ? String(requestDefaults[defaultKey])
                                : undefined
                            }
                            className="pr-9 focus:placeholder:text-transparent [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
                            onChange={(event) =>
                              setDraft((current) => ({
                                ...current,
                                transport: {
                                  ...current.transport,
                                  [key]: event.target.value,
                                },
                              }))
                            }
                          />
                          <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-xs text-muted-foreground">
                            {t("providerBundle.secondsUnit", {
                              defaultValue: "秒",
                            })}
                          </span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            </ConfigCard>

            <ConfigCard
              id="bundle-card-model"
              title={t("serverProviderForm.model.title")}
              icon={<Target className="h-4 w-4 text-muted-foreground" />}
              summary={modelSummary}
              status={<CardGapStatus gap={modelGap ? "model" : null} />}
              open={openCards.model}
              onOpenChange={(open) => setCardOpen("model", open)}
            >
              <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <Label className="shrink-0">
                    {t("providerBundle.modelScope")}
                  </Label>
                  {perAppModelPolicyRequired ? (
                    <Badge variant="secondary">
                      {t("providerBundle.modelScopePerApp")}
                    </Badge>
                  ) : perAppModelPolicySupported ? (
                    <Tabs
                      value={draft.modelPolicyScope}
                      onValueChange={(value) => {
                        if (value !== "global" && value !== "per_app") return;
                        if (
                          value === "global" &&
                          draft.modelPolicyScope === "per_app" &&
                          perAppModelPoliciesDiffer(draft)
                        ) {
                          setModelScopeConfirmOpen(true);
                          return;
                        }
                        setDraft((current) =>
                          changeModelPolicyScope(current, value),
                        );
                      }}
                    >
                      <TabsList className="h-9 gap-1 border bg-muted/40 p-1">
                        <TabsTrigger
                          value="global"
                          className="h-7 rounded-sm px-3 text-xs"
                        >
                          {t("providerBundle.modelScopeGlobal")}
                        </TabsTrigger>
                        <TabsTrigger
                          value="per_app"
                          className="h-7 rounded-sm px-3 text-xs"
                        >
                          {t("providerBundle.modelScopePerApp")}
                        </TabsTrigger>
                      </TabsList>
                    </Tabs>
                  ) : (
                    <Badge variant="secondary">
                      {t("providerBundle.modelScopeGlobal")}
                    </Badge>
                  )}
                </div>
                {/* One sentence about the mode you are actually in beats a paragraph
                    describing both of them. */}
                <p className="text-xs text-muted-foreground">
                  {draft.modelPolicyScope === "per_app"
                    ? t("providerBundle.modelScopePerAppHint", {
                        defaultValue: "每个应用接口各自决定使用哪个上游模型。",
                      })
                    : t("providerBundle.modelScopeGlobalHint", {
                        defaultValue:
                          "所有可配置的应用接口共用同一个上游模型。",
                      })}
                </p>

                {draft.modelPolicyScope === "global" ? (
                  <>
                    <div className="flex flex-wrap items-center gap-2">
                      {allowedModelPolicies.length > 1 ? (
                        <Tabs
                          value={draft.modelPolicy}
                          onValueChange={(value) => {
                            if (value !== "single" && value !== "passthrough")
                              return;
                            if (!allowedModelPolicies.includes(value)) return;
                            setDraft((current) =>
                              updateBundleModel(
                                current,
                                value,
                                value === "single" &&
                                  !current.upstreamModel.trim()
                                  ? defaultSharedModel
                                  : current.upstreamModel,
                              ),
                            );
                          }}
                        >
                          <TabsList className="h-9 gap-1 border bg-muted/40 p-1">
                            {allowedModelPolicies.map((policy) => (
                              <TabsTrigger
                                key={policy}
                                value={policy}
                                className="h-7 min-w-0 gap-1.5 rounded-sm px-3 text-xs data-[state=active]:bg-background data-[state=active]:text-foreground"
                              >
                                {policy === "single" ? (
                                  <Target className="h-3.5 w-3.5 shrink-0" />
                                ) : (
                                  <ArrowRightLeft className="h-3.5 w-3.5 shrink-0" />
                                )}
                                {policy === "single"
                                  ? t("providerBundle.modelSingle")
                                  : t("providerBundle.modelPassthrough")}
                              </TabsTrigger>
                            ))}
                          </TabsList>
                        </Tabs>
                      ) : (
                        <div className="inline-flex h-9 items-center gap-2 rounded-md border bg-muted/40 px-3 text-xs font-medium">
                          {draft.modelPolicy === "single" ? (
                            <Target className="h-3.5 w-3.5" />
                          ) : (
                            <ArrowRightLeft className="h-3.5 w-3.5" />
                          )}
                          {draft.modelPolicy === "single"
                            ? t("providerBundle.modelSingle")
                            : t("providerBundle.modelPassthrough")}
                        </div>
                      )}
                      {draft.modelPolicy === "single" ? (
                        <UpstreamModelInput
                          catalog={buddyCatalog}
                          zenCatalog={zenCatalog}
                          savedScope={savedModelScope(globalCatalogApp)}
                          id={bundleValidationFieldId({
                            code: "upstreamModelRequired",
                            field: "upstreamModel",
                            message: "",
                          })}
                          aria-label={t(
                            "serverProviderForm.model.upstreamModel",
                          )}
                          placeholder={
                            defaultSharedModel ||
                            t("serverProviderForm.model.upstreamModel")
                          }
                          className={cn(
                            "h-9 min-w-0 flex-1 basis-56",
                            fieldErrorClass(
                              matchesBundleValidationIssue(
                                validation,
                                "upstreamModel",
                              ),
                            ),
                          )}
                          value={draft.upstreamModel}
                          onValueChange={(value) =>
                            setDraft((current) =>
                              updateBundleModel(
                                current,
                                current.modelPolicy,
                                value,
                              ),
                            )
                          }
                        />
                      ) : <BuddyReasoningNotice catalog={buddyCatalog} />}
                    </div>
                    {fixedModelSurfaces.length ? (
                      <div className="rounded-md border px-3">
                        {fixedModelSurfaces.map((surface) => (
                          <SurfaceModelRow
                            catalog={buddyCatalog}
                            zenCatalog={zenCatalog}
                            savedScope={savedModelScope(surface.app)}
                            key={surface.app}
                            surface={surface}
                            validation={validation}
                            onChange={updateSurface}
                          />
                        ))}
                      </div>
                    ) : null}
                  </>
                ) : (
                  /* Per App means every Surface gets a line here — one place to compare
                     them, instead of one model field buried in each Surface tab. */
                  <div className="rounded-md border px-3">
                    {draft.surfaces.map((surface) => (
                      <SurfaceModelRow
                        catalog={buddyCatalog}
                        zenCatalog={zenCatalog}
                        savedScope={savedModelScope(surface.app)}
                        key={surface.app}
                        surface={surface}
                        validation={validation}
                        onChange={updateSurface}
                      />
                    ))}
                  </div>
                )}
              </div>
            </ConfigCard>

            {showSurfaceTabs || family.endpointScope === "surface" ? (
              <ConfigCard
                id="bundle-card-surfaces"
                title={t("providerBundle.surfaces", {
                  defaultValue: "应用接口",
                })}
                icon={<Layers className="h-4 w-4 text-muted-foreground" />}
                summary={surfacesSummary}
                status={
                  surfaceGapCount ? (
                    <span className="inline-flex items-center gap-1.5 rounded-full bg-destructive/10 px-2 py-0.5 text-[11px] font-medium text-destructive">
                      <StatusDot tone="gap" />
                      {t("providerBundle.cardPending", {
                        defaultValue: "待完善",
                      })}
                      <span className="tabular-nums">{surfaceGapCount}</span>
                    </span>
                  ) : null
                }
                open={openCards.surfaces}
                onOpenChange={(open) => setCardOpen("surfaces", open)}
              >
                {showSurfaceTabs ? (
                  <Tabs
                    value={activeApp}
                    onValueChange={(value) =>
                      setActiveApp(value as CoreProviderApp)
                    }
                  >
                    <TabsList
                      className="grid h-auto w-full"
                      style={{
                        gridTemplateColumns: `repeat(${draft.surfaces.length}, minmax(0, 1fr))`,
                      }}
                    >
                      {draft.surfaces.map((surface) => (
                        <TabsTrigger
                          key={surface.app}
                          value={surface.app}
                          className="min-w-0 gap-2"
                        >
                          <AppLogo app={surface.app} muted={!surface.enabled} />
                          <span className="truncate">
                            {APP_LABELS[surface.app]}
                          </span>
                          <StatusDot tone={surfaceTone(surface.app)} />
                        </TabsTrigger>
                      ))}
                    </TabsList>
                    {draft.surfaces.map((surface) => (
                      <TabsContent key={surface.app} value={surface.app}>
                        <SurfaceEditor
                          surface={surface}
                          validation={validation}
                          onChange={updateSurface}
                        />
                      </TabsContent>
                    ))}
                  </Tabs>
                ) : activeSurface ? (
                  <SurfaceEditor
                    surface={activeSurface}
                    validation={validation}
                    onChange={updateSurface}
                  />
                ) : null}
              </ConfigCard>
            ) : null}

            <ConfigCard
              id="bundle-card-diagnostics"
              title={t("providerBundle.cardDiagnostics", {
                defaultValue: "连通性测试",
              })}
              icon={<Stethoscope className="h-4 w-4 text-muted-foreground" />}
              summary={diagnosticsSummary}
              open={openCards.diagnostics}
              onOpenChange={(open) => setCardOpen("diagnostics", open)}
            >
              <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <Label className="shrink-0">
                    {t("providerBundle.testApp")}
                  </Label>
                  <span className="inline-flex h-9 items-center gap-1.5 rounded-md border bg-muted/40 px-3 text-xs font-medium">
                    {automaticProbeApp ? <><AppLogo app={automaticProbeApp} size={14} />{APP_LABELS[automaticProbeApp]}</> : t("health.unsupported")}
                  </span>
                </div>
                <p className="text-xs text-muted-foreground">{t("providerBundle.automaticProbeHint")}</p>

                <div className="space-y-1.5">
                  <Label htmlFor="provider-bundle-test-model">
                    {t("providerBundle.providerTestModel", {
                      defaultValue: "供应商默认测试模型",
                    })}
                  </Label>
                  <Input
                    id="provider-bundle-test-model"
                    disabled={!automaticProbeApp || Boolean(probeModel.fixedModel)}
                    value={probeModel.fixedModel ?? draft.testModel}
                    placeholder={probeModel.defaultModel}
                    className="focus:placeholder:text-transparent"
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        testModel: event.target.value,
                      }))
                    }
                  />
                  {/* An empty field with a grey placeholder is ambiguous — it could be a
                      default or it could be nothing. Spell the fallback out. */}
                  {probeModel.fixedModel ? (
                    <p className="text-xs text-muted-foreground">
                      {t("providerBundle.testModelFollowsUpstreamHint", { model: probeModel.fixedModel })}
                    </p>
                  ) : !draft.testModel.trim() && probeModel.defaultModel ? (
                    <p className="text-xs text-muted-foreground">
                      {t("providerBundle.testModelDefaultHint", {
                        defaultValue: "留空则使用 {{model}}",
                        model: probeModel.defaultModel,
                      })}
                    </p>
                  ) : null}
                </div>

                <Collapsible>
                  <CollapsibleTrigger asChild>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="h-8 px-2 text-xs"
                    >
                      <ChevronDown className="mr-1.5 h-3.5 w-3.5" />
                      {t("providerBundle.surfaceTestModelOverrides", {
                        defaultValue: "App 特例",
                      })}
                      {surfaceTestModelOverrides ? (
                        <Badge variant="secondary" className="ml-1.5">
                          {surfaceTestModelOverrides}
                        </Badge>
                      ) : null}
                    </Button>
                  </CollapsibleTrigger>
                  <CollapsibleContent className="pt-3">
                    <div className="grid gap-3 md:grid-cols-3">
                      {enabledTestApps.map((app) => (
                        <div key={app} className="space-y-1.5">
                          <Label
                            htmlFor={`provider-bundle-${app}-test-model`}
                            className="flex items-center gap-2 text-xs font-normal text-muted-foreground"
                          >
                            <AppLogo app={app} size={14} />
                            {APP_LABELS[app]}
                          </Label>
                          <Input
                            id={`provider-bundle-${app}-test-model`}
                            disabled={Boolean(bundleProbeModel(draft, app).fixedModel)}
                            value={bundleProbeModel(draft, app).fixedModel ?? draft.surfaceTestModels[app]}
                            placeholder={
                              bundleProbeModel(draft, app, healthCheckConfig?.testModels[app]).inheritedModel
                            }
                            className="focus:placeholder:text-transparent"
                            onChange={(event) =>
                              setDraft((current) => ({
                                ...current,
                                surfaceTestModels: {
                                  ...current.surfaceTestModels,
                                  [app]: event.target.value,
                                },
                              }))
                            }
                          />
                        </div>
                      ))}
                    </div>
                  </CollapsibleContent>
                </Collapsible>
              </div>
            </ConfigCard>

            {codexDriverOptions ||
            grokDriverOptions ||
            draft.familyId === "family.trae_raw_chat" ||
            draft.familyId === "family.trae_raw_chat_intl" ? (
              <ConfigCard
                id="bundle-card-features"
                title={t("providerBundle.cardFeatures", {
                  defaultValue: "功能开关",
                })}
                icon={
                  <SlidersHorizontal className="h-4 w-4 text-muted-foreground" />
                }
                summary={featuresSummary}
                open={openCards.features}
                onOpenChange={(open) => setCardOpen("features", open)}
              >
                <div className="space-y-5">
                  {draft.familyId === "family.trae_raw_chat" ||
                  draft.familyId === "family.trae_raw_chat_intl" ? (
                    <Label className="flex items-center gap-2">
                      <Checkbox
                        checked={draft.surfaces.some(
                          (surface) =>
                            surface.driverOptions.traeToolSimulationEnabled === true,
                        )}
                        onCheckedChange={(checked) =>
                          setDraft((current) => ({
                            ...current,
                            surfaces: current.surfaces.map((surface) => ({
                              ...surface,
                              driverOptions: {
                                ...surface.driverOptions,
                                traeToolSimulationEnabled: checked === true,
                              },
                            })),
                          }))
                        }
                      />
                      {t("traeOauth.toolSimulation", {
                        defaultValue: "启用工具提示词模拟（由模型遵从提示词生成调用）",
                      })}
                    </Label>
                  ) : null}

                  {codexDriverOptions ? (
                    <CodexFeatureOptions
                      values={{
                        codexServiceTier: draft.surfaces.find(
                          (surface) => surface.driverOptions.codexServiceTier,
                        )?.driverOptions.codexServiceTier ?? (
                          draft.surfaces.some((surface) => surface.driverOptions.codexFastMode === true)
                            ? "priority" : "standard"
                        ),
                        codexImageGenerationEnabled: draft.surfaces.some(
                          (surface) =>
                            surface.driverOptions
                              .codexImageGenerationEnabled === true,
                        ),
                        codexImageResponsesModel: draft.surfaces.find(
                          (surface) => surface.driverOptions.codexImageResponsesModel,
                        )?.driverOptions.codexImageResponsesModel ?? "",
                        codexImageTransport: draft.surfaces.find(
                          (surface) => surface.driverOptions.codexImageTransport,
                        )?.driverOptions.codexImageTransport ?? "responses",
                        codexWebsocketEnabled: draft.surfaces.some(
                          (surface) =>
                            surface.driverOptions.codexWebsocketEnabled ===
                            true,
                        ),
                      }}
                      onChange={setDriverOption}
                    />
                  ) : null}
                  {grokDriverOptions ? (
                    <div className="space-y-2">
                      {codexDriverOptions ? (
                        <Label>
                          {t("grokOauth.featureOptionsTitle", {
                            defaultValue: "Grok OAuth 媒体能力",
                          })}
                        </Label>
                      ) : null}
                      <GrokFeatureOptions
                        providerId={bundle?.surfaces.codex?.provider.id}
                        values={{
                          grokImageGenerationEnabled: draft.surfaces.some(
                            (surface) =>
                              surface.driverOptions
                                .grokImageGenerationEnabled === true,
                          ),
                          grokImageEditEnabled: draft.surfaces.some(
                            (surface) =>
                              surface.driverOptions.grokImageEditEnabled ===
                              true,
                          ),
                          grokVideoGenerationEnabled: draft.surfaces.some(
                            (surface) =>
                              surface.driverOptions
                                .grokVideoGenerationEnabled === true,
                          ),
                        }}
                        onChange={setGrokDriverOption}
                      />
                    </div>
                  ) : null}
                </div>
              </ConfigCard>
            ) : null}

            {codexControlTarget ? (
              <ConfigCard
                id="bundle-card-account-ops"
                title={t("providerBundle.cardAccountOps", {
                  defaultValue: "账号运维",
                })}
                icon={<Wrench className="h-4 w-4 text-muted-foreground" />}
                summary={t("providerBundle.cardAccountOpsSummary", {
                  defaultValue: "额度重置 · 邀请码",
                })}
                open={openCards.accountOps}
                onOpenChange={(open) => setCardOpen("accountOps", open)}
              >
                <div className="space-y-6">
                  <CodexBankedResetPanel
                    accountId={codexControlTarget.accountId}
                    providerId={codexControlTarget.providerId}
                    expectedRevision={codexControlTarget.expectedRevision}
                    workspaceId={codexControlWorkspaceId}
                  />
                  <div className="space-y-3 border-t pt-5">
                    <h3 className="text-sm font-semibold">
                      {t("codexReferrals.sectionTitle")}
                    </h3>
                    <CodexReferralPanel
                      providerId={codexControlTarget.providerId}
                      expectedRevision={codexControlTarget.expectedRevision}
                    />
                  </div>
                </div>
              </ConfigCard>
            ) : null}
          </div>
        ) : null}

        {(showShareStep || !!shareDraft.baseline) ? (
          <div
            hidden={!showShareStep}
            id="bundle-section-share"
            role="tabpanel"
            aria-labelledby="bundle-tab-share"
            ref={shareSectionRef}
          >
            {shareDirty &&
            existingShare &&
            shareDraft.baseline?.configRevision !==
              existingShare.configRevision ? (
              <div
                role="alert"
                className="mb-3 flex items-center gap-3 text-sm text-warning"
              >
                <span>{t("share.userLimit.remoteChanged")}</span>
                <Button
                  type="button"
                  variant="outline"
                  disabled={saving}
                  onClick={() => {
                    const next = createBundleShareDraft(existingShare);
                    shareBaselineRef.current = stableStringify(next);
                    setShareDraft(next);
                  }}
                >
                  {t("share.userLimit.reloadShare")}
                </Button>
              </div>
            ) : null}
            <fieldset disabled={saving} className="min-w-0">
              <BundleShareEditor
                draft={shareDraft}
                grokMedia={grokDriverOptions}
                onChange={setShareDraft}
                ownerEmail={ownerEmail}
                shareUrl={shareUrl}
                disabled={saving}
              />
            </fieldset>
          </div>
        ) : null}
      </div>

      <div className="sticky bottom-0 z-20 flex flex-wrap items-center justify-end gap-2 bg-background/95 py-4 backdrop-blur">
        <Button
          type="button"
          variant="outline"
          onClick={closeGuard.requestClose}
          disabled={saving}
        >
          {t("common.cancel")}
        </Button>
        {!persisted && createStep !== "family" ? (
          <Button
            type="button"
            variant="outline"
            onClick={retreatCreateStep}
            disabled={saving}
          >
            {t("common.previous")}
          </Button>
        ) : null}
        {!persisted && createStep !== "share" ? (
          <Button type="button" onClick={advanceCreateStep} disabled={saving}>
            {t("common.next")}
          </Button>
        ) : (
          <Button
            type="button"
            onClick={() => void submit()}
            disabled={saving || (persisted && !dirty)}
          >
            {saving ? (
              <LoaderCircle className="mr-2 h-4 w-4 animate-spin" />
            ) : (
              <Save className="mr-2 h-4 w-4" />
            )}
            {t("common.save")}
          </Button>
        )}
      </div>
      <ConfirmDialog
        isOpen={rebindConfirmation !== null}
        title={t("providerBundle.rebindTitle")}
        message={
          rebindConfirmation
            ? [
                ...rebindConfirmation.preview.changes.map(
                  (change) =>
                    `${APP_LABELS[change.app]}: ${protocolLabel(change.before.upstreamProtocol)} / ${authSchemeLabel(change.before.authScheme, change.before.upstreamProtocol)} → ${protocolLabel(change.after.upstreamProtocol)} / ${authSchemeLabel(change.after.authScheme, change.after.upstreamProtocol)}`,
                ),
                t("providerBundle.rebindShares", {
                  count: rebindConfirmation.preview.shareIds.length,
                }),
              ].join("\n\n")
            : ""
        }
        confirmText={t("providerBundle.rebindConfirm")}
        cancelText={t("common.cancel")}
        confirmDisabled={saving}
        variant="info"
        zIndex="top"
        onConfirm={() =>
          rebindConfirmation ? submit(rebindConfirmation) : undefined
        }
        onCancel={() => setRebindConfirmation(null)}
      />
      <ConfirmDialog
        isOpen={modelScopeConfirmOpen}
        title={t("providerBundle.modelScopeMergeTitle")}
        message={t("providerBundle.modelScopeMergeMessage")}
        confirmText={t("providerBundle.modelScopeMergeConfirm")}
        cancelText={t("common.cancel")}
        variant="info"
        zIndex="top"
        onConfirm={() => {
          setDraft((current) => changeModelPolicyScope(current, "global"));
          setModelScopeConfirmOpen(false);
        }}
        onCancel={() => setModelScopeConfirmOpen(false)}
      />
      <ConfirmDialog
        isOpen={closeGuard.confirmOpen}
        title={t("provider.unsavedChanges.title")}
        message={t("provider.unsavedChanges.editMessage")}
        confirmText={t("provider.unsavedChanges.discard")}
        cancelText={t("provider.unsavedChanges.keepEditing")}
        variant="destructive"
        zIndex="top"
        onConfirm={closeGuard.discardAndClose}
        onCancel={closeGuard.keepEditing}
      />
    </fieldset>
  );
}
