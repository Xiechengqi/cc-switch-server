import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
const readinessScript = path.join(repoRoot, "scripts/release-readiness.sh");

test("static checks and Rust regressions run independently and preserve the release gates", () => {
  const workflow = fs.readFileSync(
    path.join(repoRoot, ".github/workflows/_build-release-assets.yml"),
    "utf8",
  ).replaceAll("\r\n", "\n");
  function job(name) {
    const body = workflow.split(`\n  ${name}:\n`)[1]?.split(/^  \S/m)[0];
    assert.ok(body, `missing release job ${name}`);
    return body;
  }
  const staticJob = job("validate");
  const rustJob = job("rust-regressions");
  assert.doesNotMatch(staticJob, /^    needs:/m);
  assert.doesNotMatch(rustJob, /^    needs:/m);
  assert.match(job("build"), /^    needs: web$/m);
  assert.match(staticJob, /^        run: scripts\/static-checks\.sh$/m);
  assert.doesNotMatch(staticJob, /cargo test /);
  const cacheKey = (body) => {
    const match = body.match(/^          shared-key: (\S+)$/m);
    assert.ok(match, "Rust dependencies must be cached");
    return match[1];
  };
  assert.notEqual(cacheKey(staticJob), cacheKey(rustJob));
  const jobEnvironment = rustJob.match(/^    env:\n((?:^      [^\n]*\n)+)/m)?.[1] || "";
  assert.match(jobEnvironment, /^      CARGO_BUILD_JOBS: "2"$/m);
  assert.match(jobEnvironment, /^      CARGO_PROFILE_TEST_DEBUG: "0"$/m);
  assert.match(jobEnvironment, /^      RUST_MIN_STACK: "67108864"$/m);

  for (const filter of [
    "domain::providers::registry::tests", "amazon_q", "web_session", "market_termination",
    "market_lease::", "market_workspace_roles", "identity_recovery", "model_health_refresh_",
    "local_initialization_", "blocked_identity_records_reason_", "client_control_readiness_",
    "registration_cannot_silently_replace_a_known_client_identity", "workspace_nonces",
    "repository::server_sqlite::schema::tests", "opening_usd", "domain::usage::value_pricing::",
    "value_quota", "capability", "workbuddy_value", "opencode_zen",
  ]) {
    assert.ok(
      rustJob.includes(`          cargo test --locked ${filter} --lib\n`),
      `the ${filter} regression must continue to run in the configured job`,
    );
  }
  assert.match(rustJob, /^          cargo test --locked codex_websocket_large_upload --lib -- --test-threads=1$/m);
  assert.match(rustJob, /^          bun-version: \d+\.\d+\.\d+$/m);
  assert.match(rustJob, /^        run: TOKENSWITCH_ZEN_TEST_BUN=.+ cargo test --locked zen_bun_ --lib -- --include-ignored$/m);
  for (const script of [
    "scripts/audit/validate-local.sh",
    "scripts/release-readiness.sh",
    "scripts/smoke/code-agent-regression.sh",
  ]) {
    assert.ok(
      fs.readFileSync(path.join(repoRoot, script), "utf8").includes(
        'export RUST_MIN_STACK="${RUST_MIN_STACK:-67108864}"',
      ),
      `${script} must keep the same configurable default stack budget`,
    );
  }
});

test("skipped local contracts block release readiness and evidence", () => {
  const directory = fs.mkdtempSync(
    path.join(os.tmpdir(), "tokenswitch-release-readiness-"),
  );
  const evidenceFile = path.join(directory, "evidence.json");
  const environment = {
    ...process.env,
    RUN_TESTS: "0",
    RUN_REAL: "0",
    RUN_DEPLOYMENT_TESTS: "0",
    EVIDENCE_FILE: evidenceFile,
    TOKENSWITCH_ROUTER_AUDIT_ROOT: path.join(directory, "missing-router"),
    TOKENSWITCH_CLIENT_TOKEN: "",
    ROUTER_BASE_URL: "",
    SHARE_ID: "",
    TOKENSWITCH_SHARE_URL: "",
    ROUTER_API_TOKEN: "",
    CLAUDE_PROVIDER_TOKEN: "",
    CODEX_PROVIDER_TOKEN: "",
    GEMINI_PROVIDER_TOKEN: "",
    TOKENSWITCH_CODEX_IMAGES_SMOKE: "0",
  };

  const result = spawnSync("bash", [readinessScript], {
    cwd: repoRoot,
    env: environment,
    encoding: "utf8",
  });

  assert.equal(result.status, 1, result.stderr);
  assert.match(
    result.stdout,
    /\[SKIP\] Router cross-repository audit unavailable while local tests are disabled/,
  );
  assert.match(result.stdout, /\[BLOCKED-INTERNAL\] local-contracts-unverified/);
  assert.match(result.stdout, /decision=blocked/);
  assert.match(result.stdout, /verificationState=blocked_inputs/);
  assert.match(result.stdout, /failures=0/);
  assert.doesNotMatch(
    result.stdout,
    /decision=ready-with-known-external-blockers/,
  );

  const evidence = JSON.parse(fs.readFileSync(evidenceFile, "utf8"));
  assert.equal(evidence.status, "blocked");
  assert.equal(evidence.verificationState, "blocked_inputs");
  assert.equal(evidence.blockerGroup, "local-contracts-unverified");
  assert.equal(evidence.checks.releaseDecision, "blocked");
  assert.equal(evidence.checks.blockedGroups, "local-contracts-unverified");
  assert.equal(evidence.checks.codexImagesGateStatus, "disabled");
  assert.match(evidence.notes, /internalBlockers=local-contracts-unverified/);
});
