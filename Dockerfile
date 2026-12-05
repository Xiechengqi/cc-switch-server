# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS builder
WORKDIR /app
COPY . .
# Secret mounts alone do not invalidate BuildKit's cache when a registration rotates.
ARG AGY_BUNDLE_SHA256
RUN --mount=type=secret,id=agy_client_secret \
    set -eu; \
    if [ -n "${AGY_BUNDLE_SHA256:-}" ]; then \
        test -s /run/secrets/agy_client_secret; \
        printf '%s  /run/secrets/agy_client_secret\n' "$AGY_BUNDLE_SHA256" | sha256sum --check --status; \
        TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET="$(cat /run/secrets/agy_client_secret)"; \
        export TOKENSWITCH_BUNDLED_AGY_CLIENT_SECRET; \
    fi; \
    cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/tokenswitch-client /usr/local/bin/tokenswitch-client
COPY --from=builder /app/web-dist /opt/tokenswitch-client/web-dist
VOLUME ["/data/tokenswitch-client"]
EXPOSE 15721
ENV TOKENSWITCH_CLIENT_CONFIG_DIR=/data/tokenswitch-client
ENV TOKENSWITCH_CLIENT_WEB_DIST_DIR=/opt/tokenswitch-client/web-dist
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:15721/health >/dev/null || exit 1
CMD ["tokenswitch-client", "--host", "0.0.0.0", "--port", "15721"]
