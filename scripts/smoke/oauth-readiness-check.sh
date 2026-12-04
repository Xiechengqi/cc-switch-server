#!/usr/bin/env bash
set -euo pipefail

SERVER_URL="${SERVER_URL:-http://127.0.0.1:15721}"
API_TOKEN="${TOKENSWITCH_CLIENT_TOKEN:-}"
EVIDENCE_FILE="${EVIDENCE_FILE:-}"
RUN_LOCAL_TESTS="${RUN_LOCAL_TESTS:-1}"
FAILURES=0
WARNINGS=0
SKELETON_TOTAL=0
OAUTH_NATIVE_READY=false
OAUTH_GATE_STATUS="unknown"
GROK_GATE_STATUS="unknown"
COPILOT_GATE_STATUS="unknown"
AMAZON_Q_GATE_STATUS="unknown"
CLAUDE_MAX_5X_GATE_STATUS="unknown"
CLAUDE_MAX_20X_GATE_STATUS="unknown"

pass() { echo "[PASS] $*"; }
warn() { WARNINGS=$((WARNINGS + 1)); echo "[WARN] $*"; }
fail() { FAILURES=$((FAILURES + 1)); echo "[FAIL] $*"; }

env_present() {
  local name="$1"
  [[ -n "${!name:-}" && "${!name}" != \<* ]]
}

join_missing() {
  local output=""
  local item
  for item in "$@"; do
    if [[ -z "$output" ]]; then
      output="$item"
    else
      output="${output}, ${item}"
    fi
  done
  printf '%s' "$output"
}

check_required_vars() {
  local label="$1"
  shift
  local missing=()
  local var
  for var in "$@"; do
    if ! env_present "$var"; then
      missing+=("$var")
    fi
  done
  if [[ "${#missing[@]}" -eq 0 ]]; then
    pass "$label inputs present"
  else
    warn "$label blocked by missing $(join_missing "${missing[@]}")"
  fi
}

check_any_var() {
  local label="$1"
  shift
  local var
  for var in "$@"; do
    if env_present "$var"; then
      pass "$label input present via $var"
      return
    fi
  done
  warn "$label blocked; set at least one of $(join_missing "$@")"
}

check_grok_external_gate() {
  local missing=()
  local var
  for var in GROK_OAUTH_TEST_ACCOUNT TOKENSWITCH_SHARE_URL ROUTER_API_TOKEN; do
    if ! env_present "$var"; then
      missing+=("$var")
    fi
  done
  if [[ "${#missing[@]}" -eq 0 ]]; then
    GROK_GATE_STATUS="inputs-ready"
    echo "[EXTERNAL-READY] Grok OAuth inputs present; live smoke has not run"
  else
    GROK_GATE_STATUS="blocked-inputs"
    echo "[EXTERNAL-BLOCKED] Grok OAuth live smoke missing $(join_missing "${missing[@]}")"
  fi
  for var in GROK_OAUTH_CALLBACK_URL GROK_OAUTH_REFRESH_TOKEN_FIXTURE GROK_OAUTH_AUTH_JSON_FIXTURE TOKENSWITCH_GROK_MODEL TOKENSWITCH_GROK_MEDIA_SMOKE; do
    if env_present "$var"; then
      echo "[EXTERNAL-SET] $var"
    else
      echo "[EXTERNAL-OPTIONAL] $var is not set"
    fi
  done
}

check_copilot_external_gate() {
  local missing=()
  local var
  for var in GITHUB_COPILOT_TEST_ACCOUNT SERVER_URL TOKENSWITCH_CLIENT_TOKEN TOKENSWITCH_SHARE_URL ROUTER_API_TOKEN TOKENSWITCH_COPILOT_CLAUDE_PROVIDER_ID TOKENSWITCH_COPILOT_CODEX_PROVIDER_ID; do
    if ! env_present "$var"; then
      missing+=("$var")
    fi
  done
  if [[ "${#missing[@]}" -eq 0 ]]; then
    COPILOT_GATE_STATUS="inputs-ready"
    echo "[EXTERNAL-READY] GitHub Copilot two-surface inputs present; live smoke has not run"
  else
    COPILOT_GATE_STATUS="blocked-inputs"
    echo "[EXTERNAL-BLOCKED] GitHub Copilot two-surface smoke missing $(join_missing "${missing[@]}")"
  fi
  for var in GITHUB_COPILOT_GITHUB_DOMAIN GITHUB_COPILOT_TOKEN_FIXTURE TOKENSWITCH_COPILOT_MODEL; do
    if env_present "$var"; then
      echo "[EXTERNAL-SET] $var"
    else
      echo "[EXTERNAL-OPTIONAL] $var is not set"
    fi
  done
}

check_amazon_q_external_gate() {
  local missing=()
  local var
  for var in AMAZON_Q_TEST_ACCOUNT SERVER_URL TOKENSWITCH_CLIENT_TOKEN TOKENSWITCH_SHARE_URL ROUTER_API_TOKEN TOKENSWITCH_AMAZON_Q_CLAUDE_PROVIDER_ID TOKENSWITCH_AMAZON_Q_CODEX_PROVIDER_ID; do
    if ! env_present "$var"; then
      missing+=("$var")
    fi
  done
  if [[ "${#missing[@]}" -eq 0 ]]; then
    AMAZON_Q_GATE_STATUS="inputs-ready"
    echo "[EXTERNAL-READY] Amazon Q bound-account two-surface inputs present; live smoke has not run"
  else
    AMAZON_Q_GATE_STATUS="blocked-inputs"
    echo "[EXTERNAL-BLOCKED] Amazon Q two-surface smoke missing $(join_missing "${missing[@]}")"
  fi
  for var in AMAZON_Q_REFRESH_TOKEN_FIXTURE TOKENSWITCH_AMAZON_Q_MODEL TOKENSWITCH_AMAZON_Q_RUNTIME_REGION TOKENSWITCH_AMAZON_Q_PROFILE_ARN; do
    if env_present "$var"; then
      echo "[EXTERNAL-SET] $var"
    else
      echo "[EXTERNAL-OPTIONAL] $var is not set"
    fi
  done
}

check_claude_max_external_gate() {
  local label="$1"
  local account_var="$2"
  local status_var="$3"
  if env_present "$account_var"; then
    printf -v "$status_var" '%s' "inputs-ready"
    echo "[EXTERNAL-READY] $label account present; live plan validation has not run"
  else
    printf -v "$status_var" '%s' "blocked-inputs"
    echo "[EXTERNAL-BLOCKED] $label missing $account_var"
  fi
}

echo "== local fixtures =="
if [[ "$RUN_LOCAL_TESTS" == "1" ]]; then
  cargo test core::account_managers:: --quiet
  cargo test core::accounts:: --quiet
  cargo test core::oauth_clients:: --quiet
  cargo test proxy::adapters:: --quiet
  pass "account, oauth client, and adapter fixture tests"
else
  warn "RUN_LOCAL_TESTS=0; skipped cargo fixture tests"
fi

echo "== skeleton adapter visibility =="
SKELETON_TOTAL="$( (rg -o '"[^"]*_skeleton"' src/proxy/adapters.rs || true) | wc -l | tr -d ' ')"
echo "skeletonAdapters=${SKELETON_TOTAL}"
(rg -o '"[^"]*_skeleton"' src/proxy/adapters.rs || true) | sort -u | sed 's/^/- /'
if [[ "$SKELETON_TOTAL" -gt 0 ]]; then
  pass "skeleton adapters remain visible before real adapter evidence"
else
  warn "no skeleton adapters found; verify production checklist before claiming long-tail coverage"
fi

echo "== capability guard =="
if [[ -z "$API_TOKEN" ]]; then
  warn "TOKENSWITCH_CLIENT_TOKEN not set; skipped live capability guard"
  OAUTH_GATE_STATUS="blocked-inputs"
else
  accounts="$(curl -fsS -H "Authorization: Bearer $API_TOKEN" "$SERVER_URL/api/accounts/capabilities")"
  proxy="$(curl -fsS -H "Authorization: Bearer $API_TOKEN" "$SERVER_URL/api/proxy/capabilities")"
  if jq -e 'all(.capabilities[]; .support != "native_oauth" and .supportsStartLogin == ((.loginFlows | length) > 0))' <<<"$accounts" >/dev/null; then
    pass "account login capabilities match their declared flows and support level"
  else
    fail "account login declaration disagrees with its flows or advertises unverified native OAuth support"
  fi
  if jq -e 'any(.capabilities[]; .providerType == "agy_oauth" and
    (.loginFlows[0] | .kind == "web_paste" and .supportsCancel == true and .supportsPoll == false and .supportsCallback == false))' <<<"$accounts" >/dev/null; then
    pass "Agy advertises browser code paste as its default login"
  else
    fail "Agy browser code paste capability is missing or inconsistent"
  fi
  if printf '%s' "$proxy" | jq -e '.capabilities[] | select(.supportsOauthRefresh == true)' >/dev/null; then
    fail "proxy capability prematurely exposes OAuth refresh"
  else
    pass "proxy capabilities do not claim OAuth refresh yet"
  fi
  OAUTH_GATE_STATUS="guarded"
fi

echo "== real credential gates =="
check_required_vars "AB5 Codex OAuth" CODEX_OAUTH_TEST_ACCOUNT CODEX_OAUTH_CALLBACK_URL
check_any_var "AB5 Codex refresh/import fixture" CODEX_OAUTH_REFRESH_TOKEN_FIXTURE CODEX_OAUTH_REFRESH_TOKEN
check_required_vars "AB6 Claude OAuth" CLAUDE_OAUTH_TEST_ACCOUNT CLAUDE_OAUTH_CALLBACK_URL
check_any_var "AB6 Claude refresh/import fixture" CLAUDE_OAUTH_REFRESH_TOKEN_FIXTURE CLAUDE_OAUTH_REFRESH_TOKEN
check_claude_max_external_gate "AB6 Claude Max 5x plan resolution" CLAUDE_OAUTH_MAX_5X_TEST_ACCOUNT CLAUDE_MAX_5X_GATE_STATUS
check_claude_max_external_gate "AB6 Claude Max 20x plan resolution" CLAUDE_OAUTH_MAX_20X_TEST_ACCOUNT CLAUDE_MAX_20X_GATE_STATUS
check_required_vars "AB6 Antigravity Hub OAuth" ANTIGRAVITY_OAUTH_TEST_ACCOUNT ANTIGRAVITY_OAUTH_CALLBACK_URL
check_any_var "AB6 Antigravity Hub refresh/import fixture" ANTIGRAVITY_OAUTH_REFRESH_TOKEN_FIXTURE
check_required_vars "AB6 Agy OAuth test account (antigravity.google code page)" AGY_OAUTH_TEST_ACCOUNT
if ! env_present TOKENSWITCH_CLIENT_AGY_CLIENT_SECRET; then
  echo "[INFO] Agy code exchange with the default Google client requires a matching deployment registration or one supplied in the management page."
fi
check_any_var "AB6 Agy CLI refresh/import fixture" AGY_OAUTH_REFRESH_TOKEN_FIXTURE
check_grok_external_gate
check_copilot_external_gate
check_required_vars "AB7 Kiro device flow" KIRO_TEST_ACCOUNT KIRO_REGION KIRO_START_URL
check_any_var "AB7 Kiro refresh/import fixture" KIRO_REFRESH_TOKEN_FIXTURE
check_amazon_q_external_gate
check_required_vars "AB7 AWS Bedrock signed request" AWS_REGION AWS_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY BEDROCK_MODEL_ID

echo "== summary =="
if [[ "$FAILURES" -gt 0 ]]; then
  OAUTH_GATE_STATUS="fail"
fi
echo "failures=${FAILURES} warnings=${WARNINGS}"
echo "oauthNativeReady=${OAUTH_NATIVE_READY} oauthGateStatus=${OAUTH_GATE_STATUS} grokGateStatus=${GROK_GATE_STATUS} copilotGateStatus=${COPILOT_GATE_STATUS} amazonQGateStatus=${AMAZON_Q_GATE_STATUS} skeletonTotal=${SKELETON_TOTAL}"
if [[ -n "$EVIDENCE_FILE" ]]; then
  EVIDENCE_STAGE="${EVIDENCE_STAGE:-AB5-AB7-oauth-readiness}" \
  EVIDENCE_STATUS="$([[ "$FAILURES" -eq 0 ]] && echo pass || echo fail)" \
  OAUTH_NATIVE_READY="$OAUTH_NATIVE_READY" OAUTH_GATE_STATUS="$OAUTH_GATE_STATUS" \
  GROK_GATE_STATUS="$GROK_GATE_STATUS" \
  CLAUDE_MAX_5X_GATE_STATUS="$CLAUDE_MAX_5X_GATE_STATUS" \
  CLAUDE_MAX_20X_GATE_STATUS="$CLAUDE_MAX_20X_GATE_STATUS" \
  COPILOT_GATE_STATUS="$COPILOT_GATE_STATUS" \
  AMAZON_Q_GATE_STATUS="$AMAZON_Q_GATE_STATUS" \
  KIRO_GATE_STATUS="$([[ "$WARNINGS" -eq 0 ]] && echo ready || echo blocked-inputs)" \
  BEDROCK_GATE_STATUS="$([[ "$WARNINGS" -eq 0 ]] && echo ready || echo blocked-inputs)" \
  SKELETON_TOTAL="$SKELETON_TOTAL" \
  FAILURES="$FAILURES" WARNINGS="$WARNINGS" \
    node scripts/smoke/write-acceptance-evidence.mjs --out "$EVIDENCE_FILE"
fi

if [[ "$FAILURES" -gt 0 ]]; then
  exit 1
fi
