import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

const repoRoot = path.resolve(new URL("../..", import.meta.url).pathname);
const envCheckScript = path.join(
  repoRoot,
  "scripts/smoke/real-acceptance-env-check.sh",
);

function kiroPrefix(authKind, region) {
  return `${authKind}_${region}`.replaceAll("-", "_").toUpperCase();
}

function clearedKiroMatrixEnv() {
  const cleared = {
    TOKENSWITCH_KIRO_SIGNED_USER: "",
    TOKENSWITCH_KIRO_SESSION_ID: "",
  };
  for (const authKind of ["builder_id", "idc", "social", "api_key"]) {
    for (const region of ["us-east-1", "eu-central-1"]) {
      const prefix = kiroPrefix(authKind, region);
      for (const name of [
        `KIRO_${prefix}_TEST_ACCOUNT`,
        `TOKENSWITCH_KIRO_${prefix}_CLAUDE_PROVIDER_ID`,
        `TOKENSWITCH_KIRO_${prefix}_CODEX_PROVIDER_ID`,
        `TOKENSWITCH_KIRO_${prefix}_SHARE_ID`,
        `TOKENSWITCH_KIRO_${prefix}_MODEL`,
        `KIRO_${prefix}_REAL_RECEIPT_FILE`,
      ]) {
        cleared[name] = "";
      }
    }
  }
  return cleared;
}

function kiroScopeEnv(authKind, region) {
  const prefix = kiroPrefix(authKind, region);
  return {
    [`KIRO_${prefix}_TEST_ACCOUNT`]: `kiro-${authKind}-${region}-account`,
    [`TOKENSWITCH_KIRO_${prefix}_CLAUDE_PROVIDER_ID`]: `kiro-${authKind}-${region}-claude`,
    [`TOKENSWITCH_KIRO_${prefix}_CODEX_PROVIDER_ID`]: `kiro-${authKind}-${region}-codex`,
    [`TOKENSWITCH_KIRO_${prefix}_SHARE_ID`]: `kiro-${authKind}-${region}-share`,
    [`TOKENSWITCH_KIRO_${prefix}_MODEL`]: "claude-sonnet-4-5",
    [`KIRO_${prefix}_REAL_RECEIPT_FILE`]: `/tmp/kiro-${authKind}-${region}.json`,
  };
}

function clearedCodeBuddyEnv() {
  const cleared = { TOKENSWITCH_CODEBUDDY_REAL_SITE: "" };
  for (const site of ["INTL", "CN"]) {
    for (const name of [
      `CODEBUDDY_${site}_TEST_ACCOUNT`,
      `TOKENSWITCH_CODEBUDDY_${site}_CLAUDE_PROVIDER_ID`,
      `TOKENSWITCH_CODEBUDDY_${site}_CODEX_PROVIDER_ID`,
      `TOKENSWITCH_CODEBUDDY_${site}_SHARE_ID`,
      `TOKENSWITCH_CODEBUDDY_${site}_MODEL`,
      `CODEBUDDY_${site}_REAL_RECEIPT_FILE`,
    ]) {
      cleared[name] = "";
    }
  }
  return cleared;
}

function codeBuddySiteEnv(site) {
  const prefix = site.toUpperCase();
  return {
    [`CODEBUDDY_${prefix}_TEST_ACCOUNT`]: `codebuddy-${site}-account`,
    [`TOKENSWITCH_CODEBUDDY_${prefix}_CLAUDE_PROVIDER_ID`]: `codebuddy-${site}-claude`,
    [`TOKENSWITCH_CODEBUDDY_${prefix}_CODEX_PROVIDER_ID`]: `codebuddy-${site}-codex`,
    [`TOKENSWITCH_CODEBUDDY_${prefix}_SHARE_ID`]: `codebuddy-${site}-share`,
    [`TOKENSWITCH_CODEBUDDY_${prefix}_MODEL`]: site === "intl" ? "default-model" : "default",
    [`CODEBUDDY_${prefix}_REAL_RECEIPT_FILE`]: `/tmp/codebuddy-${site}.json`,
  };
}

function runEnvCheck(overrides) {
  const directory = fs.mkdtempSync(
    path.join(os.tmpdir(), "tokenswitch-real-env-check-"),
  );
  const evidenceFile = path.join(directory, "evidence.json");
  const result = spawnSync("bash", [envCheckScript], {
    cwd: repoRoot,
    env: {
      ...process.env,
      STAGE: "AB6",
      STRICT: "0",
      EVIDENCE_FILE: evidenceFile,
      GROK_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_GROK_SIGNED_USER: "",
      TOKENSWITCH_GROK_SESSION_ID: "",
      TOKENSWITCH_GROK_TURN_INDEX: "",
      TOKENSWITCH_GROK_INFERENCE_PROVIDER_ID: "",
      TOKENSWITCH_GROK_INFERENCE_SHARE_ID: "",
      TOKENSWITCH_GROK_INFERENCE_MODEL: "",
      GROK_INFERENCE_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_GROK_MEDIA_PROVIDER_ID: "",
      TOKENSWITCH_GROK_MEDIA_SHARE_ID: "",
      TOKENSWITCH_GROK_MEDIA_MODEL: "",
      GROK_MEDIA_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_GROK_COMPACTION_PROVIDER_ID: "",
      TOKENSWITCH_GROK_COMPACTION_SHARE_ID: "",
      TOKENSWITCH_GROK_COMPACTION_MODEL: "",
      GROK_REMOTE_COMPACTION_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_SHARE_URL: "",
      ROUTER_API_TOKEN: "",
      CLAUDE_OAUTH_TEST_ACCOUNT: "",
      CLAUDE_OAUTH_MAX_5X_TEST_ACCOUNT: "",
      CLAUDE_OAUTH_MAX_20X_TEST_ACCOUNT: "",
      TOKENSWITCH_CLAUDE_OAUTH_PROVIDER_ID: "",
      TOKENSWITCH_CLAUDE_OAUTH_SHARE_ID: "",
      TOKENSWITCH_CLAUDE_OAUTH_MODEL: "",
      CLAUDE_OAUTH_INFERENCE_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CLAUDE_MAX_5X_PROVIDER_ID: "",
      TOKENSWITCH_CLAUDE_MAX_5X_SHARE_ID: "",
      TOKENSWITCH_CLAUDE_MAX_5X_MODEL: "",
      CLAUDE_MAX_5X_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CLAUDE_MAX_20X_PROVIDER_ID: "",
      TOKENSWITCH_CLAUDE_MAX_20X_SHARE_ID: "",
      TOKENSWITCH_CLAUDE_MAX_20X_MODEL: "",
      CLAUDE_MAX_20X_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CLAUDE_FABLE_5_1_PROVIDER_ID: "",
      TOKENSWITCH_CLAUDE_FABLE_5_1_SHARE_ID: "",
      TOKENSWITCH_CLAUDE_FABLE_5_1_MODEL: "",
      CLAUDE_FABLE_5_1_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CLAUDE_FABLE_5_2_PROVIDER_ID: "",
      TOKENSWITCH_CLAUDE_FABLE_5_2_SHARE_ID: "",
      TOKENSWITCH_CLAUDE_FABLE_5_2_MODEL: "",
      CLAUDE_FABLE_5_2_REAL_RECEIPT_FILE: "",
      ANTIGRAVITY_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_ANTIGRAVITY_OAUTH_SHARE_ID: "",
      TOKENSWITCH_ANTIGRAVITY_OAUTH_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_ANTIGRAVITY_OAUTH_GEMINI_PROVIDER_ID: "",
      TOKENSWITCH_ANTIGRAVITY_OAUTH_CLAUDE_MODEL: "",
      TOKENSWITCH_ANTIGRAVITY_OAUTH_GEMINI_MODEL: "",
      ANTIGRAVITY_OAUTH_REAL_RECEIPT_FILE: "",
      AGY_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_AGY_OAUTH_SHARE_ID: "",
      TOKENSWITCH_AGY_OAUTH_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_AGY_OAUTH_GEMINI_PROVIDER_ID: "",
      TOKENSWITCH_AGY_OAUTH_CLAUDE_MODEL: "",
      TOKENSWITCH_AGY_OAUTH_GEMINI_MODEL: "",
      AGY_OAUTH_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CODEX_IMAGES_SMOKE: "0",
      CODEX_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_PROVIDER_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SHARE_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_MODEL: "",
      CODEX_GPT_IMAGE_2_5_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_PROVIDER_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_SHARE_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_FLARE_MODEL: "",
      CODEX_GPT_IMAGE_2_5_FLARE_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_PROVIDER_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_SHARE_ID: "",
      TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SUNBURST_MODEL: "",
      CODEX_GPT_IMAGE_2_5_SUNBURST_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CODEX_WS_PREWARM_PROVIDER_ID: "",
      TOKENSWITCH_CODEX_WS_PREWARM_SHARE_ID: "",
      TOKENSWITCH_CODEX_WS_PREWARM_MODEL: "",
      CODEX_WS_PREWARM_REAL_RECEIPT_FILE: "",
      CURSOR_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_CURSOR_OAUTH_PROVIDER_ID: "",
      TOKENSWITCH_CURSOR_OAUTH_SHARE_ID: "",
      TOKENSWITCH_CURSOR_OAUTH_MODEL: "",
      CURSOR_OAUTH_REAL_RECEIPT_FILE: "",
      TOKENSWITCH_CURSOR_API_KEY_PROVIDER_ID: "",
      TOKENSWITCH_CURSOR_API_KEY_SHARE_ID: "",
      TOKENSWITCH_CURSOR_API_KEY_MODEL: "",
      CURSOR_API_KEY_REAL_RECEIPT_FILE: "",
      GITHUB_COPILOT_TEST_ACCOUNT: "",
      TOKENSWITCH_COPILOT_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_COPILOT_CODEX_PROVIDER_ID: "",
      QODER_GLOBAL_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_QODER_GLOBAL_OAUTH_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_QODER_GLOBAL_OAUTH_CODEX_PROVIDER_ID: "",
      TOKENSWITCH_QODER_GLOBAL_OAUTH_SHARE_ID: "",
      QODER_GLOBAL_PAT_TEST_ACCOUNT: "",
      TOKENSWITCH_QODER_GLOBAL_PAT_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_QODER_GLOBAL_PAT_CODEX_PROVIDER_ID: "",
      TOKENSWITCH_QODER_GLOBAL_PAT_SHARE_ID: "",
      QODER_CN_OAUTH_TEST_ACCOUNT: "",
      TOKENSWITCH_QODER_CN_OAUTH_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_QODER_CN_OAUTH_CODEX_PROVIDER_ID: "",
      TOKENSWITCH_QODER_CN_OAUTH_SHARE_ID: "",
      AMAZON_Q_TEST_ACCOUNT: "",
      TOKENSWITCH_AMAZON_Q_CLAUDE_PROVIDER_ID: "",
      TOKENSWITCH_AMAZON_Q_CODEX_PROVIDER_ID: "",
      ...clearedKiroMatrixEnv(),
      ...clearedCodeBuddyEnv(),
      TOKENSWITCH_CLIENT_TOKEN: "",
      SERVER_URL: "",
      ...overrides,
    },
    encoding: "utf8",
  });

  try {
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(fs.readFileSync(evidenceFile, "utf8"));
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
}

test("Claude operation receipts and Grok external input gates remain isolated", () => {
  const grokReady = runEnvCheck({
    GROK_OAUTH_TEST_ACCOUNT: "grok-test-account",
    TOKENSWITCH_SHARE_URL: "https://grok-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  });
  assert.equal(grokReady.checks.grokGateStatus, "inputs-ready");
  assert.equal(grokReady.checks.grokInferenceGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.grokMediaGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.grokRemoteCompactionGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.claudeOauthInferenceGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.claudeMax5xGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.claudeMax20xGateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.claudeFable51GateStatus, "blocked-inputs");
  assert.equal(grokReady.checks.claudeFable52GateStatus, "blocked-inputs");

  const maxReady = runEnvCheck({
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://share.example.test",
    ROUTER_API_TOKEN: "router-token",
    CLAUDE_OAUTH_MAX_5X_TEST_ACCOUNT: "max-5x-test-account",
    CLAUDE_OAUTH_MAX_20X_TEST_ACCOUNT: "max-20x-test-account",
    TOKENSWITCH_CLAUDE_MAX_5X_PROVIDER_ID: "max-5x-provider",
    TOKENSWITCH_CLAUDE_MAX_5X_SHARE_ID: "max-5x-share",
    TOKENSWITCH_CLAUDE_MAX_5X_MODEL: "claude-sonnet-4-6",
    CLAUDE_MAX_5X_REAL_RECEIPT_FILE: "/tmp/claude-max-5x.json",
    TOKENSWITCH_CLAUDE_MAX_20X_PROVIDER_ID: "max-20x-provider",
    TOKENSWITCH_CLAUDE_MAX_20X_SHARE_ID: "max-20x-share",
    TOKENSWITCH_CLAUDE_MAX_20X_MODEL: "claude-sonnet-4-6",
    CLAUDE_MAX_20X_REAL_RECEIPT_FILE: "/tmp/claude-max-20x.json",
  });
  assert.equal(maxReady.checks.grokGateStatus, "blocked-inputs");
  assert.equal(maxReady.checks.claudeOauthInferenceGateStatus, "blocked-inputs");
  assert.equal(maxReady.checks.claudeMax5xGateStatus, "inputs-ready");
  assert.equal(maxReady.checks.claudeMax20xGateStatus, "inputs-ready");
  assert.equal(maxReady.checks.claudeFable51GateStatus, "blocked-inputs");
  assert.equal(maxReady.checks.claudeFable52GateStatus, "blocked-inputs");
  assert.equal(maxReady.longTailInputsPresent.claudeMax5xProviderId, true);
  assert.equal(maxReady.longTailInputsPresent.claudeMax20xReceiptFile, true);
});

test("Fable 5.2 gate cannot reuse Fable 5.1 scope or receipt inputs", () => {
  const common = {
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://share.example.test",
    ROUTER_API_TOKEN: "router-token",
    CLAUDE_OAUTH_MAX_20X_TEST_ACCOUNT: "max-20x-test-account",
  };
  const oldOnly = runEnvCheck({
    ...common,
    TOKENSWITCH_CLAUDE_FABLE_5_1_PROVIDER_ID: "fable51-provider",
    TOKENSWITCH_CLAUDE_FABLE_5_1_SHARE_ID: "fable51-share",
    TOKENSWITCH_CLAUDE_FABLE_5_1_MODEL: "claude-fable-5-1",
    CLAUDE_FABLE_5_1_REAL_RECEIPT_FILE: "/tmp/fable51.json",
  });
  assert.equal(oldOnly.checks.claudeFable51GateStatus, "inputs-ready");
  assert.equal(oldOnly.checks.claudeFable52GateStatus, "blocked-inputs");
  const current = runEnvCheck({
    ...common,
    TOKENSWITCH_CLAUDE_FABLE_5_2_PROVIDER_ID: "fable52-provider",
    TOKENSWITCH_CLAUDE_FABLE_5_2_SHARE_ID: "fable52-share",
    TOKENSWITCH_CLAUDE_FABLE_5_2_MODEL: "claude-fable-5-2",
    CLAUDE_FABLE_5_2_REAL_RECEIPT_FILE: "/tmp/fable52.json",
  });
  assert.equal(current.checks.claudeFable52GateStatus, "inputs-ready");
  assert.equal(current.checks.claudeFable51GateStatus, "blocked-inputs");
  assert.equal(current.longTailInputsPresent.claudeFable52ReceiptFile, true);
});

test("Grok inference, media, and compaction receipts remain independently gated", () => {
  const common = {
    STAGE: "AB6",
    GROK_OAUTH_TEST_ACCOUNT: "grok-test-account",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://grok-share.example.test",
    ROUTER_API_TOKEN: "router-token",
    TOKENSWITCH_GROK_SIGNED_USER: "signed-user@example.test",
    TOKENSWITCH_GROK_SESSION_ID: "grok-session",
    TOKENSWITCH_GROK_TURN_INDEX: "7",
  };
  const inference = runEnvCheck({
    ...common,
    TOKENSWITCH_GROK_INFERENCE_PROVIDER_ID: "grok-inference-provider",
    TOKENSWITCH_GROK_INFERENCE_SHARE_ID: "grok-inference-share",
    TOKENSWITCH_GROK_INFERENCE_MODEL: "grok-4.6",
    GROK_INFERENCE_REAL_RECEIPT_FILE: "/tmp/grok-inference.json",
  });
  assert.equal(inference.checks.grokInferenceGateStatus, "inputs-ready");
  assert.equal(inference.checks.grokMediaGateStatus, "blocked-inputs");
  assert.equal(inference.checks.grokRemoteCompactionGateStatus, "blocked-inputs");
  assert.equal(inference.longTailInputsPresent.grokInferenceReceiptFile, true);

  const mediaAndCompaction = runEnvCheck({
    ...common,
    TOKENSWITCH_GROK_MEDIA_PROVIDER_ID: "grok-media-provider",
    TOKENSWITCH_GROK_MEDIA_SHARE_ID: "grok-media-share",
    TOKENSWITCH_GROK_MEDIA_MODEL: "grok-4.6",
    GROK_MEDIA_REAL_RECEIPT_FILE: "/tmp/grok-media.json",
    TOKENSWITCH_GROK_COMPACTION_PROVIDER_ID: "grok-compaction-provider",
    TOKENSWITCH_GROK_COMPACTION_SHARE_ID: "grok-compaction-share",
    TOKENSWITCH_GROK_COMPACTION_MODEL: "grok-4.6",
    GROK_REMOTE_COMPACTION_REAL_RECEIPT_FILE: "/tmp/grok-compaction.json",
  });
  assert.equal(mediaAndCompaction.checks.grokInferenceGateStatus, "blocked-inputs");
  assert.equal(mediaAndCompaction.checks.grokMediaGateStatus, "inputs-ready");
  assert.equal(mediaAndCompaction.checks.grokRemoteCompactionGateStatus, "inputs-ready");
  assert.equal(mediaAndCompaction.longTailInputsPresent.grokMediaReceiptFile, true);
  assert.equal(mediaAndCompaction.longTailInputsPresent.grokCompactionReceiptFile, true);
});

test("Kiro auth-kind and region receipt gates remain independently scoped", () => {
  const common = {
    STAGE: "AB7",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://share.example.test",
    ROUTER_API_TOKEN: "router-token",
    TOKENSWITCH_KIRO_SIGNED_USER: "signed-user@example.test",
    TOKENSWITCH_KIRO_SESSION_ID: "kiro-session",
  };
  const builderUsEast = runEnvCheck({
    ...common,
    ...kiroScopeEnv("builder_id", "us-east-1"),
  });
  assert.equal(
    builderUsEast.checks.kiroBuilderIdUsEast1GateStatus,
    "inputs-ready",
  );
  assert.equal(
    builderUsEast.checks.kiroBuilderIdEuCentral1GateStatus,
    "blocked-inputs",
  );
  assert.equal(builderUsEast.checks.kiroIdcUsEast1GateStatus, "blocked-inputs");
  assert.equal(builderUsEast.checks.kiroSocialUsEast1GateStatus, "blocked-inputs");
  assert.equal(builderUsEast.checks.kiroApiKeyUsEast1GateStatus, "blocked-inputs");
  assert.equal(
    builderUsEast.longTailInputsPresent.kiroBuilderIdUsEast1ReceiptFile,
    true,
  );

  const apiKeyEuCentral = runEnvCheck({
    ...common,
    ...kiroScopeEnv("api_key", "eu-central-1"),
  });
  assert.equal(
    apiKeyEuCentral.checks.kiroApiKeyEuCentral1GateStatus,
    "inputs-ready",
  );
  assert.equal(
    apiKeyEuCentral.checks.kiroApiKeyUsEast1GateStatus,
    "blocked-inputs",
  );
  assert.equal(
    apiKeyEuCentral.checks.kiroBuilderIdUsEast1GateStatus,
    "blocked-inputs",
  );
  assert.equal(
    apiKeyEuCentral.longTailInputsPresent.kiroApiKeyEuCentral1ReceiptFile,
    true,
  );
});

test("Antigravity and Agy external gates require independent bindings and receipts", () => {
  const common = {
    STAGE: "AB6",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://share.example.test",
    ROUTER_API_TOKEN: "router-token",
  };
  const antigravity = runEnvCheck({
    ...common,
    ANTIGRAVITY_OAUTH_TEST_ACCOUNT: "antigravity-account",
    TOKENSWITCH_ANTIGRAVITY_OAUTH_SHARE_ID: "antigravity-share",
    TOKENSWITCH_ANTIGRAVITY_OAUTH_CLAUDE_PROVIDER_ID: "antigravity-claude",
    TOKENSWITCH_ANTIGRAVITY_OAUTH_GEMINI_PROVIDER_ID: "antigravity-gemini",
    TOKENSWITCH_ANTIGRAVITY_OAUTH_CLAUDE_MODEL: "claude-sonnet-4-6",
    TOKENSWITCH_ANTIGRAVITY_OAUTH_GEMINI_MODEL: "gemini-3.5-flash-medium",
    ANTIGRAVITY_OAUTH_REAL_RECEIPT_FILE: "/tmp/antigravity-receipt.json",
  });
  assert.equal(antigravity.checks.antigravityOauthGateStatus, "inputs-ready");
  assert.equal(antigravity.checks.agyOauthGateStatus, "blocked-inputs");

  const agy = runEnvCheck({
    ...common,
    AGY_OAUTH_TEST_ACCOUNT: "agy-account",
    TOKENSWITCH_AGY_OAUTH_SHARE_ID: "agy-share",
    TOKENSWITCH_AGY_OAUTH_CLAUDE_PROVIDER_ID: "agy-claude",
    TOKENSWITCH_AGY_OAUTH_GEMINI_PROVIDER_ID: "agy-gemini",
    TOKENSWITCH_AGY_OAUTH_CLAUDE_MODEL: "claude-sonnet-4-6",
    TOKENSWITCH_AGY_OAUTH_GEMINI_MODEL: "gemini-3.5-flash-medium",
    AGY_OAUTH_REAL_RECEIPT_FILE: "/tmp/agy-receipt.json",
  });
  assert.equal(agy.checks.antigravityOauthGateStatus, "blocked-inputs");
  assert.equal(agy.checks.agyOauthGateStatus, "inputs-ready");
});

test("Codex Images gate distinguishes disabled, blocked, and input-ready states", () => {
  const disabled = runEnvCheck({ STAGE: "AB5" });
  assert.equal(disabled.checks.codexImagesGateStatus, "disabled");

  const blocked = runEnvCheck({
    STAGE: "AB5",
    TOKENSWITCH_CODEX_IMAGES_SMOKE: "1",
  });
  assert.equal(blocked.checks.codexImagesGateStatus, "blocked-inputs");

  const ready = runEnvCheck({
    STAGE: "AB5",
    TOKENSWITCH_CODEX_IMAGES_SMOKE: "1",
    TOKENSWITCH_SHARE_URL: "https://images-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  });
  assert.equal(ready.checks.codexImagesGateStatus, "inputs-ready");
});

test("Codex operation receipts remain independently gated", () => {
  const common = {
    STAGE: "AB5",
    CODEX_OAUTH_TEST_ACCOUNT: "codex-test-account",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://share.example.test",
    ROUTER_API_TOKEN: "router-token",
  };
  const image = runEnvCheck({
    ...common,
    TOKENSWITCH_CODEX_GPT_IMAGE_2_5_PROVIDER_ID: "image-provider",
    TOKENSWITCH_CODEX_GPT_IMAGE_2_5_SHARE_ID: "image-share",
    TOKENSWITCH_CODEX_GPT_IMAGE_2_5_MODEL: "gpt-image-2.5",
    CODEX_GPT_IMAGE_2_5_REAL_RECEIPT_FILE: "/tmp/codex-image-2-5.json",
  });
  assert.equal(image.checks.codexGptImage25GateStatus, "inputs-ready");
  assert.equal(image.checks.codexGptImage25FlareGateStatus, "blocked-inputs");
  assert.equal(image.checks.codexGptImage25SunburstGateStatus, "blocked-inputs");
  assert.equal(image.checks.codexWsPrewarmGateStatus, "blocked-inputs");
  assert.equal(image.longTailInputsPresent.codexGptImage25ReceiptFile, true);

  const websocket = runEnvCheck({
    ...common,
    TOKENSWITCH_CODEX_WS_PREWARM_PROVIDER_ID: "ws-provider",
    TOKENSWITCH_CODEX_WS_PREWARM_SHARE_ID: "ws-share",
    TOKENSWITCH_CODEX_WS_PREWARM_MODEL: "gpt-5.4-mini",
    CODEX_WS_PREWARM_REAL_RECEIPT_FILE: "/tmp/codex-ws-prewarm.json",
  });
  assert.equal(websocket.checks.codexGptImage25GateStatus, "blocked-inputs");
  assert.equal(websocket.checks.codexWsPrewarmGateStatus, "inputs-ready");
  assert.equal(websocket.longTailInputsPresent.codexWsPrewarmReceiptFile, true);
});

test("Cursor OAuth and API-key receipt inputs remain independently gated", () => {
  const common = {
    STAGE: "AB7",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://cursor-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  };
  const oauth = runEnvCheck({
    ...common,
    CURSOR_OAUTH_TEST_ACCOUNT: "cursor-oauth-account",
    TOKENSWITCH_CURSOR_OAUTH_PROVIDER_ID: "cursor-oauth-provider",
    TOKENSWITCH_CURSOR_OAUTH_SHARE_ID: "cursor-oauth-share",
    TOKENSWITCH_CURSOR_OAUTH_MODEL: "composer-2.5-fast",
    CURSOR_OAUTH_REAL_RECEIPT_FILE: "/tmp/cursor-oauth.json",
  });
  assert.equal(oauth.checks.cursorOauthGateStatus, "inputs-ready");
  assert.equal(oauth.checks.cursorApiKeyGateStatus, "blocked-inputs");
  assert.equal(oauth.longTailInputsPresent.cursorOauthReceiptFile, true);

  const apiKey = runEnvCheck({
    ...common,
    TOKENSWITCH_CURSOR_API_KEY_PROVIDER_ID: "cursor-api-key-provider",
    TOKENSWITCH_CURSOR_API_KEY_SHARE_ID: "cursor-api-key-share",
    TOKENSWITCH_CURSOR_API_KEY_MODEL: "composer-2.5-fast",
    CURSOR_API_KEY_REAL_RECEIPT_FILE: "/tmp/cursor-api-key.json",
  });
  assert.equal(apiKey.checks.cursorOauthGateStatus, "blocked-inputs");
  assert.equal(apiKey.checks.cursorApiKeyGateStatus, "inputs-ready");
  assert.equal(apiKey.longTailInputsPresent.cursorApiKeyReceiptFile, true);
});

test("Copilot external gate requires one account, control plane, Share, and two Provider IDs", () => {
  const blocked = runEnvCheck({
    STAGE: "AB7",
    GITHUB_COPILOT_TEST_ACCOUNT: "copilot-test-account",
    TOKENSWITCH_SHARE_URL: "https://copilot-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  });
  assert.equal(blocked.checks.copilotGateStatus, "blocked-inputs");

  const ready = runEnvCheck({
    STAGE: "AB7",
    GITHUB_COPILOT_TEST_ACCOUNT: "copilot-test-account",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://copilot-share.example.test",
    ROUTER_API_TOKEN: "router-token",
    TOKENSWITCH_COPILOT_CLAUDE_PROVIDER_ID: "provider-claude",
    TOKENSWITCH_COPILOT_CODEX_PROVIDER_ID: "provider-codex",
  });
  assert.equal(ready.checks.copilotGateStatus, "inputs-ready");
  assert.equal(ready.longTailInputsPresent.githubCopilotClaudeProviderId, true);
  assert.equal(ready.longTailInputsPresent.githubCopilotCodexProviderId, true);
});

test("Qoder external gates keep the three credential rails independent", () => {
  const common = {
    STAGE: "AB7",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://qoder-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  };
  const globalOauth = runEnvCheck({
    ...common,
    QODER_GLOBAL_OAUTH_TEST_ACCOUNT: "qoder-global-oauth-account",
    TOKENSWITCH_QODER_GLOBAL_OAUTH_CLAUDE_PROVIDER_ID: "qoder-global-oauth-claude",
    TOKENSWITCH_QODER_GLOBAL_OAUTH_CODEX_PROVIDER_ID: "qoder-global-oauth-codex",
    TOKENSWITCH_QODER_GLOBAL_OAUTH_SHARE_ID: "qoder-global-oauth-share",
  });
  assert.equal(globalOauth.checks.qoderGlobalOauthGateStatus, "inputs-ready");
  assert.equal(globalOauth.checks.qoderGlobalPatGateStatus, "blocked-inputs");
  assert.equal(globalOauth.checks.qoderCnOauthGateStatus, "blocked-inputs");

  const globalPatAndCn = runEnvCheck({
    ...common,
    QODER_GLOBAL_PAT_TEST_ACCOUNT: "qoder-global-pat-account",
    TOKENSWITCH_QODER_GLOBAL_PAT_CLAUDE_PROVIDER_ID: "qoder-global-pat-claude",
    TOKENSWITCH_QODER_GLOBAL_PAT_CODEX_PROVIDER_ID: "qoder-global-pat-codex",
    TOKENSWITCH_QODER_GLOBAL_PAT_SHARE_ID: "qoder-global-pat-share",
    QODER_CN_OAUTH_TEST_ACCOUNT: "qoder-cn-oauth-account",
    TOKENSWITCH_QODER_CN_OAUTH_CLAUDE_PROVIDER_ID: "qoder-cn-oauth-claude",
    TOKENSWITCH_QODER_CN_OAUTH_CODEX_PROVIDER_ID: "qoder-cn-oauth-codex",
    TOKENSWITCH_QODER_CN_OAUTH_SHARE_ID: "qoder-cn-oauth-share",
  });
  assert.equal(globalPatAndCn.checks.qoderGlobalOauthGateStatus, "blocked-inputs");
  assert.equal(globalPatAndCn.checks.qoderGlobalPatGateStatus, "inputs-ready");
  assert.equal(globalPatAndCn.checks.qoderCnOauthGateStatus, "inputs-ready");
});

test("CodeBuddy Intl and CN private receipt gates remain independent", () => {
  const common = {
    STAGE: "AB7",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://codebuddy-share.example.test",
    ROUTER_API_TOKEN: "router-token",
  };
  const intl = runEnvCheck({
    ...common,
    ...codeBuddySiteEnv("intl"),
  });
  assert.equal(intl.checks.codebuddyIntlGateStatus, "inputs-ready");
  assert.equal(intl.checks.codebuddyCnGateStatus, "blocked-inputs");
  assert.equal(intl.longTailInputsPresent.codebuddyIntlReceiptFile, true);
  assert.equal(intl.longTailInputsPresent.codebuddyCnReceiptFile, false);

  const cn = runEnvCheck({
    ...common,
    ...codeBuddySiteEnv("cn"),
  });
  assert.equal(cn.checks.codebuddyIntlGateStatus, "blocked-inputs");
  assert.equal(cn.checks.codebuddyCnGateStatus, "inputs-ready");
  assert.equal(cn.longTailInputsPresent.codebuddyIntlReceiptFile, false);
  assert.equal(cn.longTailInputsPresent.codebuddyCnReceiptFile, true);
});

test("Amazon Q external gate is independent from Kiro and requires two explicit Provider IDs", () => {
  const blocked = runEnvCheck({
    STAGE: "AB7",
    AMAZON_Q_TEST_ACCOUNT: "amazon-q-test-account",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://amazon-q-share.example.test",
    ROUTER_API_TOKEN: "router-token",
    KIRO_TEST_ACCOUNT: "kiro-decoy-account",
  });
  assert.equal(blocked.checks.amazonQGateStatus, "blocked-inputs");

  const ready = runEnvCheck({
    STAGE: "AB7",
    AMAZON_Q_TEST_ACCOUNT: "amazon-q-test-account",
    SERVER_URL: "https://server.example.test",
    TOKENSWITCH_CLIENT_TOKEN: "server-token",
    TOKENSWITCH_SHARE_URL: "https://amazon-q-share.example.test",
    ROUTER_API_TOKEN: "router-token",
    TOKENSWITCH_AMAZON_Q_CLAUDE_PROVIDER_ID: "amazon-q-claude",
    TOKENSWITCH_AMAZON_Q_CODEX_PROVIDER_ID: "amazon-q-codex",
  });
  assert.equal(ready.checks.amazonQGateStatus, "inputs-ready");
  assert.equal(ready.longTailInputsPresent.amazonQClaudeProviderId, true);
  assert.equal(ready.longTailInputsPresent.amazonQCodexProviderId, true);
});
