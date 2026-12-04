# ========================================
# {{SERVICE_NAME}} - Laravel for Rust
# Multi-stage build for development and production
# ========================================
# Build context is the project root (both compose and `make build` use it), so
# every COPY names apps/{{SERVICE_NAME}}. The sibling `app.dockerignore` keeps the
# host's target/ and node_modules/ out of that context.

ARG RUST_VERSION={{RUST_VERSION}}
ARG NODE_VERSION={{NODE_VERSION}}

# ========================================
# Node toolchain - copied into the stages that need it
# ========================================
FROM node:${NODE_VERSION}-bookworm-slim AS node

# ========================================
# Frontend stage - Vite build (public/build)
# ========================================
FROM node AS frontend
WORKDIR /app

COPY apps/{{SERVICE_NAME}}/package.json apps/{{SERVICE_NAME}}/package-lock.json* ./

RUN if [ -f package-lock.json ]; then npm ci --no-audit --no-fund; else npm install --no-audit --no-fund; fi

COPY apps/{{SERVICE_NAME}} .

RUN npm run build

# ========================================
# Builder stage - release binary
# ========================================
FROM rust:${RUST_VERSION}-bookworm AS builder
WORKDIR /app

COPY apps/{{SERVICE_NAME}} .

# The scaffold's .cargo/config.toml sends intermediate build output to
# $CARGO_HOME/build/laravel-rust and the final binary to target/, so both are
# cache mounts. The binary is named after the package (the first `name =` in
# Cargo.toml), which the app is free to rename, so it is looked up rather than
# assumed, and copied out of the cache mount in the same step.
RUN --mount=type=cache,id=cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id={{SERVICE_SLUG}}-cargo-build,target=/usr/local/cargo/build,sharing=locked \
    --mount=type=cache,id={{SERVICE_SLUG}}-cargo-target,target=/app/target,sharing=locked \
    cargo build --release && \
    bin="$(sed -n 's/^name *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)" && \
    install -D "target/release/${bin}" /out/app

# ========================================
# Production stage - one binary plus the directories it reads at runtime
# ========================================
FROM debian:bookworm-slim AS production

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/* && \
    useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin app

# The binary must start from the directory that holds public/, resources/ and
# storage/ (or be told where it is with APP_BASE_PATH).
WORKDIR /app

COPY --from=builder /out/app /usr/local/bin/app
COPY --from=frontend --chown=app:app /app/public ./public
COPY --chown=app:app apps/{{SERVICE_NAME}}/resources/views ./resources/views

RUN mkdir -p storage/app/public storage/logs && chown -R app:app storage

# With no arguments this serves HTTP, after applying pending migrations.
# With arguments it runs that console command instead (`queue:work`,
# `schedule:run`, `migrate:status`, ...) and leaves the schema alone.
COPY --chmod=755 <<'EOF' /usr/local/bin/entrypoint
#!/bin/sh
set -e

if [ "$#" -eq 0 ] && [ "${RUN_MIGRATIONS:-true}" = "true" ]; then
    app migrate --force
fi

exec app "$@"
EOF

ENV APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000

USER app

EXPOSE 8000

# /up answers 200 once the app has booted. It does not check the database.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://localhost:8000/up > /dev/null || exit 1

ENTRYPOINT ["entrypoint"]

# ========================================
# Development stage - cargo + nodemon rebuild loop, queue worker, Vite HMR
# ========================================
FROM rust:${RUST_VERSION}-bookworm AS development

COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm && \
    ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

WORKDIR /app

ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000

# 8000 is the app, 5173 is Vite. Neither is published: the mx router reaches
# both over the devmesh-traefik network.
EXPOSE 8000 5173

# The source is bind-mounted over /app at run time, so everything here happens
# at container start, not at image build.
COPY --chmod=755 <<'EOF' /usr/local/bin/dev-entrypoint
#!/bin/sh
set -e

# node_modules is a container volume: modules installed on the host carry
# native binaries for the host's OS. `npm install`, not `npm ci`: ci starts by
# deleting node_modules, which is a mount point here.
if [ ! -x node_modules/.bin/vp ] || [ package.json -nt node_modules/.package-lock.json ]; then
    npm install --no-audit --no-fund
fi

# Migrations never run at app start on their own. First boot compiles the app.
cargo run -- migrate --force

# The scaffold's `npm run dev` runs these same three processes; the only
# difference is that Vite takes the mx overrides from vite.config.mx.ts.
exec npx concurrently --kill-others \
    --names server,queue,vite --prefix-colors blue,green,magenta \
    "npm run dev:server" \
    "npm run dev:queue" \
    "npx vp dev --config vite.config.mx.ts"
EOF

CMD ["dev-entrypoint"]
