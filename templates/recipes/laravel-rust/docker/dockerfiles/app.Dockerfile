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

# mx:if REVERB
# Vite inlines VITE_* at build time, and the app's .env is not in the build
# context. These are the browser-side Reverb settings: a public key and the
# router hostname, nothing secret.
ENV VITE_REVERB_APP_KEY={{SERVICE_SLUG}}-key \
    VITE_REVERB_HOST=ws.{{DOMAIN}} \
    VITE_REVERB_PORT=80 \
    VITE_REVERB_SCHEME=http

# mx:endif
# mx:if SSR
# Client bundle (public/build) and the SSR bundle (bootstrap/ssr).
RUN npm run build:ssr

# The SSR bundle imports a handful of packages at run time (React, Inertia).
# The app's node_modules is the whole build toolchain, several hundred MB, so
# install just what the bundle names, at the versions already resolved here,
# into /ssr for the production stage to copy.
RUN node <<'EOF'
const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const wanted = new Set();
for (const file of fs.readdirSync('bootstrap/ssr', { recursive: true })) {
    if (!/\.m?js$/.test(String(file))) continue;
    const source = fs.readFileSync(path.join('bootstrap/ssr', String(file)), 'utf8');
    for (const [, spec] of source.matchAll(/(?:from|import)\s*\(?\s*["']([^"'./][^"']*)["']/g)) {
        if (spec.startsWith('node:')) continue;
        const parts = spec.split('/');
        wanted.add(spec.startsWith('@') ? parts.slice(0, 2).join('/') : parts[0]);
    }
}

const dependencies = {};
for (const name of wanted) {
    const manifest = path.join('node_modules', name, 'package.json');
    if (fs.existsSync(manifest)) dependencies[name] = JSON.parse(fs.readFileSync(manifest, 'utf8')).version;
}

fs.mkdirSync('/ssr', { recursive: true });
fs.writeFileSync('/ssr/package.json', JSON.stringify({ private: true, type: 'module', dependencies }, null, 2));
console.log('SSR runtime dependencies:', dependencies);
execSync('npm install --omit=dev --no-audit --no-fund', { cwd: '/ssr', stdio: 'inherit' });
EOF
# mx:endif
# mx:if !SSR
RUN npm run build
# mx:endif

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

# mx:if SSR
# Inertia SSR: the framework posts pages to a Node process on 127.0.0.1:13714,
# an address it does not let you change, so that process runs in this container
# beside the binary. The bundle imports a few packages at run time, hence the
# trimmed node_modules built in the frontend stage.
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=frontend --chown=app:app /app/bootstrap/ssr ./bootstrap/ssr
COPY --from=frontend --chown=app:app /ssr/node_modules ./node_modules
COPY --from=frontend --chown=app:app /ssr/package.json ./package.json

# mx:endif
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

# mx:if SSR
# Start the SSR server before the app: outside debug mode the app looks for the
# bundle once, at boot. If the Node process dies the app keeps serving and
# falls back to client-side rendering.
if [ "$#" -eq 0 ] && [ "${INERTIA_SSR:-false}" = "true" ] && [ -f bootstrap/ssr/app.js ]; then
    node bootstrap/ssr/app.js &
fi

# mx:endif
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

# 8000 is the app, 80 is Vite (see vite.config.mx.ts for why 80), 8080 is
# Reverb when enabled. None is published: the mx router reaches them over the
# devmesh-traefik network.
EXPOSE 8000 80 8080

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

# The scaffold's `npm run dev` runs the same server, queue and vite processes;
# the only difference is that Vite takes the mx overrides from
# vite.config.mx.ts. The scheduler and Reverb join them when the recipe was
# installed with those features (MX_SCHEDULER / MX_REVERB in the env file), under
# the same nodemon rebuild loop the scaffold uses for the queue worker.
names="server,queue,vite"
colors="blue,green,magenta"
set -- "npm run dev:server" "npm run dev:queue" "npx vp dev --config vite.config.mx.ts"

watch="nodemon --watch src --watch Cargo.toml --watch Cargo.lock --watch .env --ext rs,toml,lock,env --delay 300ms --signal SIGTERM --exec"
if [ "${MX_SCHEDULER:-false}" = "true" ]; then
    names="$names,schedule"; colors="$colors,yellow"
    set -- "$@" "npx $watch \"cargo run --quiet -- schedule:work\""
fi
if [ "${MX_REVERB:-false}" = "true" ]; then
    names="$names,reverb"; colors="$colors,cyan"
    set -- "$@" "npx $watch \"cargo run --quiet -- reverb:start\""
fi

exec npx concurrently --kill-others --names "$names" --prefix-colors "$colors" "$@"
EOF

CMD ["dev-entrypoint"]
