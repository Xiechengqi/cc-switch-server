#!/usr/bin/env bash
set -euo pipefail

CONFIG_DIR="${TOKENSWITCH_CLIENT_CONFIG_DIR:-${HOME}/.tokenswitch-client}"
OWNER_EMAIL="${TOKENSWITCH_OWNER_EMAIL:?TOKENSWITCH_OWNER_EMAIL is required}"
ADMIN_PASSWORD="${TOKENSWITCH_ADMIN_PASSWORD:?TOKENSWITCH_ADMIN_PASSWORD is required}"
ROUTER_URL="${TOKENSWITCH_ROUTER_URL:?TOKENSWITCH_ROUTER_URL is required}"
CLIENT_SUBDOMAIN="${TOKENSWITCH_CLIENT_SUBDOMAIN:-}"
BIN="${TOKENSWITCH_CLIENT_BIN:-tokenswitch-client}"

INIT_ARGS=(
  --config-dir "${CONFIG_DIR}"
  init
  --owner-email "${OWNER_EMAIL}"
  --router-url "${ROUTER_URL}"
  --password "${ADMIN_PASSWORD}"
)

if [[ -n "${CLIENT_SUBDOMAIN}" ]]; then
  INIT_ARGS+=(--client-subdomain "${CLIENT_SUBDOMAIN}")
fi

echo "== cli init =="
"${BIN}" "${INIT_ARGS[@]}"

echo "== config validate =="
"${BIN}" --config-dir "${CONFIG_DIR}" config validate

echo "setup written to ${CONFIG_DIR}"
