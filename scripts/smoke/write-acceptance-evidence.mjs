#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

function argValue(name, fallback = "") {
  const index = process.argv.indexOf(name);
  if (index >= 0 && index + 1 < process.argv.length) {
    return process.argv[index + 1];
  }
  return fallback;
}

function env(name, fallback = "") {
  return process.env[name] || fallback;
}

function gitCommit() {
  try {
    return execFileSync("git", ["rev-parse", "--short", "HEAD"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return "unknown";
  }
}

function redactEmail(value) {
  if (!value || !value.includes("@")) {
    return value || "";
  }
  const [name, domain] = value.split("@");
  const head = name.slice(0, 2);
  return `${head}${"*".repeat(Math.max(1, name.length - 2))}@${domain}`;
}

function nonEmptyObject(object) {
  return Object.fromEntries(
    Object.entries(object).filter(
      ([, value]) => value !== undefined && value !== "",
    ),
  );
}

function assertNoSecrets(serialized) {
  const patterns = [
    /Bearer\s+[A-Za-z0-9._~+/=-]{10,}/,
    /sk-[A-Za-z0-9._-]{10,}/,
    /ya29\.[A-Za-z0-9._-]+/,
    /[A-Za-z0-9_-]*refresh[_-]?token[A-Za-z0-9_-]*["']?\s*[:=]\s*["'][^"']{6,}/i,
    /[A-Za-z0-9_-]*access[_-]?token[A-Za-z0-9_-]*["']?\s*[:=]\s*["'][^"']{6,}/i,
  ];
  const match = patterns.find((pattern) => pattern.test(serialized));
  if (match) {
    console.error(
      `refusing to write evidence; secret-like pattern matched: ${match}`,
    );
    process.exit(3);
  }
}

const output = argValue("--out", env("EVIDENCE_FILE"));
if (!output) {
  console.error("--out or EVIDENCE_FILE is required");
  process.exit(2);
}

const verificationState = env("EVIDENCE_VERIFICATION_STATE", "unknown");
const evidenceTarget = env("EVIDENCE_TARGET");
const verificationStates = new Set([
  "unknown",
  "contract_verified",
  "live_verified",
  "blocked_inputs",
  "failed",
]);
if (!verificationStates.has(verificationState)) {
  console.error(
    `unsupported evidence verification state: ${verificationState}`,
  );
  process.exit(2);
}
if (verificationState === "live_verified" && env("RUN_REAL") !== "1") {
  console.error("refusing to write live_verified evidence without RUN_REAL=1");
  process.exit(2);
}
if (
  verificationState === "live_verified" &&
  evidenceTarget === "code-agent-matrix"
) {
  const requiredGates = {
    FAILURES: "0",
    CONTRACT_FAILURES: "0",
    RUN_CONTRACT_TESTS: "1",
    CONTRACT_TESTS_PASSED: "1",
    STREAM_PROBE: "1",
    REQUIRE_STREAM_USAGE: "1",
    MATRIX_FIXTURE_EVIDENCE_COMPLETE: "true",
    MATRIX_FIXTURE_EVIDENCE_MISSING: "0",
    MATRIX_SKIPPED: "0",
    SKIPPED: "0",
    LIVE_VERIFICATION_COMPLETE: "1",
  };
  const incomplete = Object.entries(requiredGates)
    .filter(([name, expected]) => env(name) !== expected)
    .map(([name]) => name);
  const matrixTotalRaw = env("MATRIX_TOTAL", "0");
  const matrixRunnableRaw = env("MATRIX_RUNNABLE", "0");
  const matrixTotal = Number.parseInt(matrixTotalRaw, 10);
  const matrixRunnable = Number.parseInt(matrixRunnableRaw, 10);
  if (
    !/^\d+$/.test(matrixTotalRaw) ||
    !/^\d+$/.test(matrixRunnableRaw) ||
    !Number.isSafeInteger(matrixTotal) ||
    matrixTotal <= 0 ||
    matrixRunnable !== matrixTotal
  ) {
    incomplete.push("MATRIX_RUNNABLE");
  }
  if (incomplete.length > 0) {
    console.error(
      `refusing to write code-agent live_verified; incomplete gates: ${incomplete.join(",")}`,
    );
    process.exit(2);
  }
}

const evidence = {
  date: new Date().toISOString(),
  stage: env("EVIDENCE_STAGE", env("STAGE", "unknown")),
  status: env("EVIDENCE_STATUS", "unknown"),
  verificationState,
  verificationScope: env("EVIDENCE_VERIFICATION_SCOPE"),
  serverCommit: env("SERVER_COMMIT", gitCommit()),
  target: evidenceTarget,
  source: env("EVIDENCE_SOURCE"),
  app: env("EVIDENCE_APP"),
  provider: env("EVIDENCE_PROVIDER"),
  providerType: env("EVIDENCE_PROVIDER_TYPE"),
  blockerGroup: env("BLOCKER_GROUP"),
  failureClass: env("FAILURE_CLASS"),
  deploymentNotTested: env("DEPLOYMENT_NOT_TESTED"),
  serverUrl: env("SERVER_URL"),
  routerBaseUrl: env("ROUTER_BASE_URL"),
  routerShareUrl: env("TOKENSWITCH_SHARE_URL"),
  shareId: env("SHARE_ID"),
  requestId: env("REQUEST_ID"),
  oauthAccounts: nonEmptyObject({
    codex: redactEmail(env("CODEX_OAUTH_TEST_ACCOUNT")),
    claude: redactEmail(env("CLAUDE_OAUTH_TEST_ACCOUNT")),
    claudeMax5x: redactEmail(env("CLAUDE_OAUTH_MAX_5X_TEST_ACCOUNT")),
    claudeMax20x: redactEmail(env("CLAUDE_OAUTH_MAX_20X_TEST_ACCOUNT")),
    grok: redactEmail(env("GROK_OAUTH_TEST_ACCOUNT")),
    cursor: redactEmail(env("CURSOR_OAUTH_TEST_ACCOUNT")),
    antigravity: redactEmail(env("ANTIGRAVITY_OAUTH_TEST_ACCOUNT")),
    agy: redactEmail(env("AGY_OAUTH_TEST_ACCOUNT")),
    githubCopilot: redactEmail(env("GITHUB_COPILOT_TEST_ACCOUNT")),
    kiro: redactEmail(env("KIRO_TEST_ACCOUNT")),
    amazonQ: redactEmail(env("AMAZON_Q_TEST_ACCOUNT")),
  }),
  streamProbe: env("STREAM_PROBE"),
  probeModel: env("PROBE_MODEL"),
  routerTokenPresent: Boolean(env("ROUTER_API_TOKEN")),
  providerTokensPresent: {
    claude: Boolean(env("CLAUDE_PROVIDER_TOKEN")),
    codex: Boolean(env("CODEX_PROVIDER_TOKEN")),
    gemini: Boolean(env("GEMINI_PROVIDER_TOKEN")),
  },
  oauthFixturesPresent: {
    codex: Boolean(
      env("CODEX_OAUTH_REFRESH_TOKEN_FIXTURE") ||
      env("CODEX_OAUTH_REFRESH_TOKEN"),
    ),
    claude: Boolean(
      env("CLAUDE_OAUTH_REFRESH_TOKEN_FIXTURE") ||
      env("CLAUDE_OAUTH_REFRESH_TOKEN"),
    ),
    grok: Boolean(
      env("GROK_OAUTH_REFRESH_TOKEN_FIXTURE") ||
      env("GROK_OAUTH_AUTH_JSON_FIXTURE"),
    ),
    cursor: Boolean(
      env("CURSOR_OAUTH_REFRESH_TOKEN_FIXTURE") ||
      env("CURSOR_API_KEY_FIXTURE"),
    ),
    antigravity: Boolean(env("ANTIGRAVITY_OAUTH_REFRESH_TOKEN_FIXTURE")),
    agy: Boolean(env("AGY_OAUTH_REFRESH_TOKEN_FIXTURE")),
    githubCopilot: Boolean(env("GITHUB_COPILOT_TOKEN_FIXTURE")),
    kiro: Boolean(env("KIRO_REFRESH_TOKEN_FIXTURE")),
    amazonQ: Boolean(env("AMAZON_Q_REFRESH_TOKEN_FIXTURE")),
  },
  longTailInputsPresent: {
    codexGptImage25ProviderId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_PROVIDER_ID")),
    codexGptImage25ShareId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SHARE_ID")),
    codexGptImage25Model: env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_MODEL"),
    codexGptImage25ReceiptFile: Boolean(env("CODEX_GPT_IMAGE_2_5_REAL_RECEIPT_FILE")),
    codexGptImage25FlareProviderId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_PROVIDER_ID")),
    codexGptImage25FlareShareId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_SHARE_ID")),
    codexGptImage25FlareModel: env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_MODEL"),
    codexGptImage25FlareReceiptFile: Boolean(env("CODEX_GPT_IMAGE_2_5_FLARE_REAL_RECEIPT_FILE")),
    codexGptImage25SunburstProviderId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_PROVIDER_ID")),
    codexGptImage25SunburstShareId: Boolean(env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_SHARE_ID")),
    codexGptImage25SunburstModel: env("TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_MODEL"),
    codexGptImage25SunburstReceiptFile: Boolean(env("CODEX_GPT_IMAGE_2_5_SUNBURST_REAL_RECEIPT_FILE")),
    codexWsPrewarmProviderId: Boolean(env("TOKENSWITCH_CODEX_WS_PREWARM_PROVIDER_ID")),
    codexWsPrewarmShareId: Boolean(env("TOKENSWITCH_CODEX_WS_PREWARM_SHARE_ID")),
    codexWsPrewarmModel: env("TOKENSWITCH_CODEX_WS_PREWARM_MODEL"),
    codexWsPrewarmReceiptFile: Boolean(env("CODEX_WS_PREWARM_REAL_RECEIPT_FILE")),
    claudeOauthProviderId: Boolean(env("TOKENSWITCH_CLAUDE_OAUTH_PROVIDER_ID")),
    claudeOauthShareId: Boolean(env("TOKENSWITCH_CLAUDE_OAUTH_SHARE_ID")),
    claudeOauthModel: env("TOKENSWITCH_CLAUDE_OAUTH_MODEL"),
    claudeOauthReceiptFile: Boolean(env("CLAUDE_OAUTH_INFERENCE_REAL_RECEIPT_FILE")),
    claudeMax5xProviderId: Boolean(env("TOKENSWITCH_CLAUDE_MAX_5X_PROVIDER_ID")),
    claudeMax5xShareId: Boolean(env("TOKENSWITCH_CLAUDE_MAX_5X_SHARE_ID")),
    claudeMax5xModel: env("TOKENSWITCH_CLAUDE_MAX_5X_MODEL"),
    claudeMax5xReceiptFile: Boolean(env("CLAUDE_MAX_5X_REAL_RECEIPT_FILE")),
    claudeMax20xProviderId: Boolean(env("TOKENSWITCH_CLAUDE_MAX_20X_PROVIDER_ID")),
    claudeMax20xShareId: Boolean(env("TOKENSWITCH_CLAUDE_MAX_20X_SHARE_ID")),
    claudeMax20xModel: env("TOKENSWITCH_CLAUDE_MAX_20X_MODEL"),
    claudeMax20xReceiptFile: Boolean(env("CLAUDE_MAX_20X_REAL_RECEIPT_FILE")),
    claudeFable51ProviderId: Boolean(env("TOKENSWITCH_CLAUDE_FABLE_5_1_PROVIDER_ID")),
    claudeFable51ShareId: Boolean(env("TOKENSWITCH_CLAUDE_FABLE_5_1_SHARE_ID")),
    claudeFable51Model: env("TOKENSWITCH_CLAUDE_FABLE_5_1_MODEL"),
    claudeFable51ReceiptFile: Boolean(env("CLAUDE_FABLE_5_1_REAL_RECEIPT_FILE")),
    claudeFable52ProviderId: Boolean(env("TOKENSWITCH_CLAUDE_FABLE_5_2_PROVIDER_ID")),
    claudeFable52ShareId: Boolean(env("TOKENSWITCH_CLAUDE_FABLE_5_2_SHARE_ID")),
    claudeFable52Model: env("TOKENSWITCH_CLAUDE_FABLE_5_2_MODEL"),
    claudeFable52ReceiptFile: Boolean(env("CLAUDE_FABLE_5_2_REAL_RECEIPT_FILE")),
    antigravityOauthAccount: Boolean(env("ANTIGRAVITY_OAUTH_TEST_ACCOUNT")),
    antigravityOauthClaudeProviderId: Boolean(env("TOKENSWITCH_ANTIGRAVITY_OAUTH_CLAUDE_PROVIDER_ID")),
    antigravityOauthGeminiProviderId: Boolean(env("TOKENSWITCH_ANTIGRAVITY_OAUTH_GEMINI_PROVIDER_ID")),
    antigravityOauthReceiptFile: Boolean(env("ANTIGRAVITY_OAUTH_REAL_RECEIPT_FILE")),
    agyOauthAccount: Boolean(env("AGY_OAUTH_TEST_ACCOUNT")),
    agyOauthClaudeProviderId: Boolean(env("TOKENSWITCH_AGY_OAUTH_CLAUDE_PROVIDER_ID")),
    agyOauthGeminiProviderId: Boolean(env("TOKENSWITCH_AGY_OAUTH_GEMINI_PROVIDER_ID")),
    agyOauthReceiptFile: Boolean(env("AGY_OAUTH_REAL_RECEIPT_FILE")),
    grokSignedUser: Boolean(env("TOKENSWITCH_GROK_SIGNED_USER")),
    grokSessionId: Boolean(env("TOKENSWITCH_GROK_SESSION_ID")),
    grokTurnIndex: env("TOKENSWITCH_GROK_TURN_INDEX"),
    grokInferenceProviderId: Boolean(env("TOKENSWITCH_GROK_INFERENCE_PROVIDER_ID")),
    grokInferenceShareId: Boolean(env("TOKENSWITCH_GROK_INFERENCE_SHARE_ID")),
    grokInferenceModel: env("TOKENSWITCH_GROK_INFERENCE_MODEL"),
    grokInferenceReceiptFile: Boolean(env("GROK_INFERENCE_REAL_RECEIPT_FILE")),
    grokMediaProviderId: Boolean(env("TOKENSWITCH_GROK_MEDIA_PROVIDER_ID")),
    grokMediaShareId: Boolean(env("TOKENSWITCH_GROK_MEDIA_SHARE_ID")),
    grokMediaModel: env("TOKENSWITCH_GROK_MEDIA_MODEL"),
    grokMediaReceiptFile: Boolean(env("GROK_MEDIA_REAL_RECEIPT_FILE")),
    grokCompactionProviderId: Boolean(env("TOKENSWITCH_GROK_COMPACTION_PROVIDER_ID")),
    grokCompactionShareId: Boolean(env("TOKENSWITCH_GROK_COMPACTION_SHARE_ID")),
    grokCompactionModel: env("TOKENSWITCH_GROK_COMPACTION_MODEL"),
    grokCompactionReceiptFile: Boolean(env("GROK_REMOTE_COMPACTION_REAL_RECEIPT_FILE")),
    cursorOAuthAccount: Boolean(env("CURSOR_OAUTH_TEST_ACCOUNT")),
    cursorCallbackUrl: Boolean(env("CURSOR_OAUTH_CALLBACK_URL")),
    cursorOauthProviderId: Boolean(env("TOKENSWITCH_CURSOR_OAUTH_PROVIDER_ID")),
    cursorOauthShareId: Boolean(env("TOKENSWITCH_CURSOR_OAUTH_SHARE_ID")),
    cursorOauthModel: env("TOKENSWITCH_CURSOR_OAUTH_MODEL"),
    cursorOauthReceiptFile: Boolean(env("CURSOR_OAUTH_REAL_RECEIPT_FILE")),
    cursorApiKeyProviderId: Boolean(env("TOKENSWITCH_CURSOR_API_KEY_PROVIDER_ID")),
    cursorApiKeyShareId: Boolean(env("TOKENSWITCH_CURSOR_API_KEY_SHARE_ID")),
    cursorApiKeyModel: env("TOKENSWITCH_CURSOR_API_KEY_MODEL"),
    cursorApiKeyReceiptFile: Boolean(env("CURSOR_API_KEY_REAL_RECEIPT_FILE")),
    qoderGlobalOauthAccount: Boolean(env("QODER_GLOBAL_OAUTH_TEST_ACCOUNT")),
    qoderGlobalOauthClaudeProviderId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_OAUTH_CLAUDE_PROVIDER_ID")),
    qoderGlobalOauthCodexProviderId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_OAUTH_CODEX_PROVIDER_ID")),
    qoderGlobalOauthShareId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_OAUTH_SHARE_ID")),
    qoderGlobalPatAccount: Boolean(env("QODER_GLOBAL_PAT_TEST_ACCOUNT")),
    qoderGlobalPatClaudeProviderId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_PAT_CLAUDE_PROVIDER_ID")),
    qoderGlobalPatCodexProviderId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_PAT_CODEX_PROVIDER_ID")),
    qoderGlobalPatShareId: Boolean(env("TOKENSWITCH_QODER_GLOBAL_PAT_SHARE_ID")),
    qoderCnOauthAccount: Boolean(env("QODER_CN_OAUTH_TEST_ACCOUNT")),
    qoderCnOauthClaudeProviderId: Boolean(env("TOKENSWITCH_QODER_CN_OAUTH_CLAUDE_PROVIDER_ID")),
    qoderCnOauthCodexProviderId: Boolean(env("TOKENSWITCH_QODER_CN_OAUTH_CODEX_PROVIDER_ID")),
    qoderCnOauthShareId: Boolean(env("TOKENSWITCH_QODER_CN_OAUTH_SHARE_ID")),
    codebuddyIntlAccount: Boolean(env("CODEBUDDY_INTL_TEST_ACCOUNT")),
    codebuddyIntlClaudeProviderId: Boolean(env("TOKENSWITCH_CODEBUDDY_INTL_CLAUDE_PROVIDER_ID")),
    codebuddyIntlCodexProviderId: Boolean(env("TOKENSWITCH_CODEBUDDY_INTL_CODEX_PROVIDER_ID")),
    codebuddyIntlShareId: Boolean(env("TOKENSWITCH_CODEBUDDY_INTL_SHARE_ID")),
    codebuddyIntlModel: env("TOKENSWITCH_CODEBUDDY_INTL_MODEL"),
    codebuddyIntlReceiptFile: Boolean(env("CODEBUDDY_INTL_REAL_RECEIPT_FILE")),
    codebuddyCnAccount: Boolean(env("CODEBUDDY_CN_TEST_ACCOUNT")),
    codebuddyCnClaudeProviderId: Boolean(env("TOKENSWITCH_CODEBUDDY_CN_CLAUDE_PROVIDER_ID")),
    codebuddyCnCodexProviderId: Boolean(env("TOKENSWITCH_CODEBUDDY_CN_CODEX_PROVIDER_ID")),
    codebuddyCnShareId: Boolean(env("TOKENSWITCH_CODEBUDDY_CN_SHARE_ID")),
    codebuddyCnModel: env("TOKENSWITCH_CODEBUDDY_CN_MODEL"),
    codebuddyCnReceiptFile: Boolean(env("CODEBUDDY_CN_REAL_RECEIPT_FILE")),
    githubCopilotAccount: Boolean(env("GITHUB_COPILOT_TEST_ACCOUNT")),
    githubCopilotDomain: env("GITHUB_COPILOT_GITHUB_DOMAIN"),
    githubCopilotClaudeProviderId: Boolean(env("TOKENSWITCH_COPILOT_CLAUDE_PROVIDER_ID")),
    githubCopilotCodexProviderId: Boolean(env("TOKENSWITCH_COPILOT_CODEX_PROVIDER_ID")),
    kiroAccount: Boolean(env("KIRO_TEST_ACCOUNT")),
    kiroRegion: env("KIRO_REGION"),
    kiroStartUrl: env("KIRO_START_URL"),
    kiroSignedUser: Boolean(env("TOKENSWITCH_KIRO_SIGNED_USER")),
    kiroSessionId: Boolean(env("TOKENSWITCH_KIRO_SESSION_ID")),
    kiroBuilderIdUsEast1ReceiptFile: Boolean(env("KIRO_BUILDER_ID_US_EAST_1_REAL_RECEIPT_FILE")),
    kiroBuilderIdEuCentral1ReceiptFile: Boolean(env("KIRO_BUILDER_ID_EU_CENTRAL_1_REAL_RECEIPT_FILE")),
    kiroIdcUsEast1ReceiptFile: Boolean(env("KIRO_IDC_US_EAST_1_REAL_RECEIPT_FILE")),
    kiroIdcEuCentral1ReceiptFile: Boolean(env("KIRO_IDC_EU_CENTRAL_1_REAL_RECEIPT_FILE")),
    kiroSocialUsEast1ReceiptFile: Boolean(env("KIRO_SOCIAL_US_EAST_1_REAL_RECEIPT_FILE")),
    kiroSocialEuCentral1ReceiptFile: Boolean(env("KIRO_SOCIAL_EU_CENTRAL_1_REAL_RECEIPT_FILE")),
    kiroApiKeyUsEast1ReceiptFile: Boolean(env("KIRO_API_KEY_US_EAST_1_REAL_RECEIPT_FILE")),
    kiroApiKeyEuCentral1ReceiptFile: Boolean(env("KIRO_API_KEY_EU_CENTRAL_1_REAL_RECEIPT_FILE")),
    amazonQAccount: Boolean(env("AMAZON_Q_TEST_ACCOUNT")),
    amazonQClaudeProviderId: Boolean(env("TOKENSWITCH_AMAZON_Q_CLAUDE_PROVIDER_ID")),
    amazonQCodexProviderId: Boolean(env("TOKENSWITCH_AMAZON_Q_CODEX_PROVIDER_ID")),
    amazonQModel: env("TOKENSWITCH_AMAZON_Q_MODEL"),
    amazonQRuntimeRegion: env("TOKENSWITCH_AMAZON_Q_RUNTIME_REGION"),
    amazonQProfileArnPresent: Boolean(env("TOKENSWITCH_AMAZON_Q_PROFILE_ARN")),
    bedrockRegion: env("AWS_REGION"),
    bedrockAccessKeyPresent: Boolean(env("AWS_ACCESS_KEY_ID")),
    bedrockSecretKeyPresent: Boolean(env("AWS_SECRET_ACCESS_KEY")),
    bedrockSessionTokenPresent: Boolean(env("AWS_SESSION_TOKEN")),
    bedrockModelId: env("BEDROCK_MODEL_ID"),
  },
  checks: nonEmptyObject({
    failures: env("FAILURES"),
    warnings: env("WARNINGS"),
    blockedGroups: env("BLOCKED_GROUPS"),
    externalBlockedGroups: env("EXTERNAL_BLOCKED_GROUPS"),
    shareNoAuthStatus: env("SHARE_NOAUTH_STATUS"),
    sharePublicStatus: env("SHARE_PUBLIC_STATUS"),
    sharePublicStreamStatus: env("SHARE_PUBLIC_STREAM_STATUS"),
    shareClaudeStatus: env("SHARE_CLAUDE_STATUS"),
    shareCodexStatus: env("SHARE_CODEX_STATUS"),
    shareGeminiStatus: env("SHARE_GEMINI_STATUS"),
    shareClaudeStreamStatus: env("SHARE_CLAUDE_STREAM_STATUS"),
    shareCodexStreamStatus: env("SHARE_CODEX_STREAM_STATUS"),
    shareGeminiStreamStatus: env("SHARE_GEMINI_STREAM_STATUS"),
    serverHealthStatus: env("SERVER_HEALTH_STATUS"),
    routerStatusStatus: env("ROUTER_STATUS_STATUS"),
    routerDiagnosticsStatus: env("ROUTER_DIAGNOSTICS_STATUS"),
    routerTunnelsStatus: env("ROUTER_TUNNELS_STATUS"),
    sharesStatus: env("SHARES_STATUS"),
    usageRequestsStatus: env("USAGE_REQUESTS_STATUS"),
    providerHealthStatus: env("PROVIDER_HEALTH_STATUS"),
    diagnosticsClassification: env("DIAGNOSTICS_CLASSIFICATION"),
    matrixTotal: env("MATRIX_TOTAL"),
    matrixRunnable: env("MATRIX_RUNNABLE"),
    matrixSkipped: env("MATRIX_SKIPPED"),
    matrixSkeleton: env("MATRIX_SKELETON"),
    matrixFixtureEvidenceComplete: env("MATRIX_FIXTURE_EVIDENCE_COMPLETE"),
    matrixFixtureEvidenceMissing: env("MATRIX_FIXTURE_EVIDENCE_MISSING"),
    runContractTests: env("RUN_CONTRACT_TESTS"),
    contractTestsPassed: env("CONTRACT_TESTS_PASSED"),
    contractFailures: env("CONTRACT_FAILURES"),
    requireStreamUsage: env("REQUIRE_STREAM_USAGE"),
    skipped: env("SKIPPED"),
    liveVerificationComplete: env("LIVE_VERIFICATION_COMPLETE"),
    oauthNativeReady: env("OAUTH_NATIVE_READY"),
    oauthGateStatus: env("OAUTH_GATE_STATUS"),
    claudeOauthInferenceGateStatus: env("CLAUDE_OAUTH_INFERENCE_GATE_STATUS"),
    claudeMax5xGateStatus: env("CLAUDE_MAX_5X_GATE_STATUS"),
    claudeMax20xGateStatus: env("CLAUDE_MAX_20X_GATE_STATUS"),
    claudeFable51GateStatus: env("CLAUDE_FABLE_5_1_GATE_STATUS"),
    claudeFable52GateStatus: env("CLAUDE_FABLE_5_2_GATE_STATUS"),
    codexGptImage25GateStatus: env("CODEX_GPT_IMAGE_2_5_GATE_STATUS"),
    codexGptImage25FlareGateStatus: env("CODEX_GPT_IMAGE_2_5_FLARE_GATE_STATUS"),
    codexGptImage25SunburstGateStatus: env("CODEX_GPT_IMAGE_2_5_SUNBURST_GATE_STATUS"),
    codexWsPrewarmGateStatus: env("CODEX_WS_PREWARM_GATE_STATUS"),
    codexImagesGateStatus: env("CODEX_IMAGES_GATE_STATUS"),
    grokGateStatus: env("GROK_GATE_STATUS"),
    grokInferenceGateStatus: env("GROK_INFERENCE_GATE_STATUS"),
    grokMediaGateStatus: env("GROK_MEDIA_GATE_STATUS"),
    grokRemoteCompactionGateStatus: env("GROK_REMOTE_COMPACTION_GATE_STATUS"),
    antigravityOauthGateStatus: env("ANTIGRAVITY_OAUTH_GATE_STATUS"),
    agyOauthGateStatus: env("AGY_OAUTH_GATE_STATUS"),
    grokReadyStatus: env("GROK_READY_STATUS"),
    grokModelsStatus: env("GROK_MODELS_STATUS"),
    grokJsonStatus: env("GROK_JSON_STATUS"),
    grokStreamStatus: env("GROK_STREAM_STATUS"),
    grokChatJsonStatus: env("GROK_CHAT_JSON_STATUS"),
    grokChatStreamStatus: env("GROK_CHAT_STREAM_STATUS"),
    grokMediaStatus: env("GROK_MEDIA_STATUS"),
    cursorGateStatus: env("CURSOR_GATE_STATUS"),
    cursorOauthGateStatus: env("CURSOR_OAUTH_GATE_STATUS"),
    cursorApiKeyGateStatus: env("CURSOR_API_KEY_GATE_STATUS"),
    kiroBuilderIdUsEast1GateStatus: env("KIRO_BUILDER_ID_US_EAST_1_GATE_STATUS"),
    kiroBuilderIdEuCentral1GateStatus: env("KIRO_BUILDER_ID_EU_CENTRAL_1_GATE_STATUS"),
    kiroIdcUsEast1GateStatus: env("KIRO_IDC_US_EAST_1_GATE_STATUS"),
    kiroIdcEuCentral1GateStatus: env("KIRO_IDC_EU_CENTRAL_1_GATE_STATUS"),
    kiroSocialUsEast1GateStatus: env("KIRO_SOCIAL_US_EAST_1_GATE_STATUS"),
    kiroSocialEuCentral1GateStatus: env("KIRO_SOCIAL_EU_CENTRAL_1_GATE_STATUS"),
    kiroApiKeyUsEast1GateStatus: env("KIRO_API_KEY_US_EAST_1_GATE_STATUS"),
    kiroApiKeyEuCentral1GateStatus: env("KIRO_API_KEY_EU_CENTRAL_1_GATE_STATUS"),
    qoderGlobalOauthGateStatus: env("QODER_GLOBAL_OAUTH_GATE_STATUS"),
    qoderGlobalPatGateStatus: env("QODER_GLOBAL_PAT_GATE_STATUS"),
    qoderCnOauthGateStatus: env("QODER_CN_OAUTH_GATE_STATUS"),
    codebuddyIntlGateStatus: env("CODEBUDDY_INTL_GATE_STATUS"),
    codebuddyCnGateStatus: env("CODEBUDDY_CN_GATE_STATUS"),
    copilotGateStatus: env("COPILOT_GATE_STATUS"),
    copilotBindingsStatus: env("COPILOT_BINDINGS_STATUS"),
    copilotModelsStatus: env("COPILOT_MODELS_STATUS"),
    copilotQuotaStatus: env("COPILOT_QUOTA_STATUS"),
    copilotClaudeStatus: env("COPILOT_CLAUDE_STATUS"),
    copilotCodexStatus: env("COPILOT_CODEX_STATUS"),
    amazonQGateStatus: env("AMAZON_Q_GATE_STATUS"),
    kiroGateStatus: env("KIRO_GATE_STATUS"),
    bedrockGateStatus: env("BEDROCK_GATE_STATUS"),
    skeletonTotal: env("SKELETON_TOTAL"),
    skeletonBatch: env("SKELETON_BATCH"),
    releaseDecision: env("RELEASE_DECISION"),
    deploymentNotTested: env("DEPLOYMENT_NOT_TESTED"),
    requestLogStatus: env("REQUEST_LOG_STATUS"),
    directLogDuplicateStatus: env("DIRECT_LOG_DUPLICATE_STATUS"),
  }),
  notes: env("EVIDENCE_NOTES"),
};

const clean = nonEmptyObject(evidence);
const serialized = `${JSON.stringify(clean, null, 2)}\n`;
assertNoSecrets(serialized);

fs.mkdirSync(path.dirname(output), { recursive: true });
fs.writeFileSync(output, serialized, { mode: 0o600 });
console.log(`wrote redacted evidence: ${output}`);
