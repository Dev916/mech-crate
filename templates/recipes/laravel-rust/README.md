# {{SERVICE_NAME}} on the mx stack (Laravel for Rust)

A [Laravel for Rust](https://laravel.com/rust/docs) app scaffolded by
`laravel new --rust`, wired into the mx stack. The framework is in beta
(`laravel-rust` 0.x): releases before 1.0 may change APIs and configuration.

## Who owns what

The Laravel CLI owns your app: `Cargo.toml`, `package.json`, `vite.config.ts`,
`src/`, `resources/`, `database/`, and its own `README.md`, `AGENTS.md` and
`.agents/skills/`. This recipe owns the infrastructure around it (Docker builds,
compose files, env templates, router labels) plus two app files:

- `vite.config.mx.ts`: Vite overrides for the dev container. It imports your
  `vite.config.ts` and changes only where Vite listens and where the browser
  finds it.
- `MECHCRATE.md`: this file.

## Getting started

```bash
# With Docker (brings up Postgres and Redis too)
make dev s={{SERVICE_NAME}}
make logs s={{SERVICE_NAME}}     # the first boot compiles the app: a few minutes

# Or on the host (needs a local Postgres, see .env)
laravel migrate
laravel dev
```

Once the stack is up:

| URL | What |
|---|---|
| `http://{{DOMAIN}}` | the app |
| `http://{{DOMAIN}}/up` | health route (200 once booted; does not check the database) |
| `http://{{DOMAIN}}/api/version` | the scaffold's sample API route |
| `http://vite.{{DOMAIN}}` | Vite dev server and HMR websocket (development only) |
| `ws://ws.{{DOMAIN}}` | Reverb WebSocket server (with the `reverb` feature) |
| `http://storage.{{DOMAIN}}` | S3 object storage emulator (with the `storage` feature) |

Nothing is published on a host port. Both hostnames go through the mx router.

## The dev container

It runs the same three processes `laravel dev` starts on a host, plus one each
for the scheduler and Reverb when those features are on:

| Process | Command | Restarts on |
|---|---|---|
| `server` | `cargo run` under nodemon | changes to `src/`, migrations, `Cargo.toml`, `Cargo.lock`, `.env` |
| `queue` | `cargo run -- queue:work` under nodemon | the same |
| `vite` | `vp dev --config vite.config.mx.ts` | never; it hot-reloads the frontend |
| `schedule` | `cargo run -- schedule:work` under nodemon (with `scheduler`) | changes to `src/`, `Cargo.toml`, `Cargo.lock`, `.env` |
| `reverb` | `cargo run -- reverb:start` under nodemon (with `reverb`) | the same |

Before they start, the entrypoint installs npm dependencies into a container
volume (host-installed modules have the wrong native binaries) and runs
`cargo run -- migrate --force`.

Cargo output lives in three named volumes (`target/`, the shared build dir the
scaffold's `.cargo/config.toml` points at, and the registry), so a rebuild
after a restart is incremental. To start clean:

```bash
make down s={{SERVICE_NAME}}
docker volume ls -q | grep {{SERVICE_NAME}}_cargo | xargs docker volume rm
```

Run console commands inside the container:

```bash
make exec s={{SERVICE_NAME}} c="cargo run -- route:list"
make exec s={{SERVICE_NAME}} c="cargo run -- migrate:status"
make exec s={{SERVICE_NAME}} c="cargo test"
```

`cargo test` gives every test its own database copy, so the database role must
be allowed to create databases. The stack's Postgres role can, so the suite
runs in the container as shipped.

## Optional features

Four features are off by default and chosen when the service is added:

```bash
mx add {{SERVICE_NAME}} --recipe laravel-rust --with scheduler,ssr,reverb,storage
```

On a terminal `mx add` asks about each one instead; `--no-prompt` takes the
defaults, and `--opt <feature>=true` works too. To add a feature to an existing
service, run the same command again with the full set you want: the app is
kept, and the infra files are rewritten for the new set.

| Feature | Development | Production |
|---|---|---|
| `scheduler` | a `schedule:work` process in the app container | a `{{SERVICE_NAME}}-scheduler` service running `schedule:work` |
| `ssr` | Vite renders pages on demand | the image builds the SSR bundle and runs `node bootstrap/ssr/app.js` beside the binary |
| `reverb` | a `reverb:start` process in the app container, routed at `ws.{{DOMAIN}}` | a `{{SERVICE_NAME}}-reverb` service, same hostname |
| `storage` | an S3 emulator service (`storage`), its bucket created on start | the same service; point `docker/.config/.env.storage` at a real bucket to replace it |

Notes on each:

- **Scheduler.** Run exactly one. Tasks are not de-duplicated across
  schedulers unless they are marked `on_one_runner`.
- **SSR.** The framework reaches its SSR server at `127.0.0.1:13714` and does
  not let that be configured, so the Node process shares the app container.
  If it dies the app keeps serving and renders on the client. The image
  carries Node and only the packages the SSR bundle imports, which roughly
  doubles its size.
- **Reverb.** Adds the `reverb` Cargo feature to the app's `laravel-rust`
  dependency and sets `BROADCAST_CONNECTION=reverb`. The app key is public
  (`{{SERVICE_SLUG}}-key`); the secret is generated into
  `docker/.config/.env.secrets`. The scaffold ships no Echo client: install
  `laravel-echo` and `pusher-js` and read the `VITE_REVERB_*` variables when
  you build the realtime UI. The framework documents Reverb as a local server,
  so plan on a managed one for a real deployment.
- **Storage.** Adds the `s3` Cargo feature and makes `s3` the default disk
  (`FILESYSTEM_DISK=s3`). The emulator is the same image the mx AWS lane uses
  and accepts any credentials. Inside the stack it is `http://storage:4566`
  with path-style addressing; from the workstation,
  `aws --endpoint-url http://storage.{{DOMAIN}} s3 ls`.

## Production mode

```bash
make prod s={{SERVICE_NAME}}
```

`make prod` takes the running stack down (volumes are kept), builds the
`production` target and starts every service the recipe defines: the app, the
queue worker, and the scheduler and Reverb services when those features are
on. Plain `make up` starts whatever image is already tagged, which after a
`make dev` is the development image.

The `production` stage builds the frontend (`npm run build`), compiles one
release binary, and ships it on `debian:bookworm-slim` with the three
directories the binary reads at run time: `public/`, `resources/views/` and
`storage/`. It runs as a non-root user and serves on port 8000.

- **APP_KEY.** Generated for you. The install declares `APP_KEY` in
  `docker/.config/.env.secrets`, and `make init` (which `make dev`, `make up`
  and `make prod` run first) fills it. The image has no `.env`, so in a real
  deployment supply `APP_KEY` through the environment, and use a different key
  per environment.
- **Migrations.** The entrypoint runs `app migrate --force` before serving.
  Migrations are forward-only and take no distributed lock, so when you run
  more than one replica set `RUN_MIGRATIONS=false` on all but one, or run the
  migration as a deploy step.
- **Queue worker.** `{{SERVICE_NAME}}-queue` is the same image started with
  `queue:work`. Rebuild and restart it with the server: a worker runs the code
  it was compiled with.
- **Trusted hosts.** With `APP_ENV=production` the app answers only the
  `APP_URL` host and its subdomains and returns 400 to anything else. Keep
  `APP_URL` in `docker/.config/.env.{{SERVICE_NAME}}` in step with the hostname
  you route.
- **TLS-terminating proxy.** Forwarded headers are ignored until you trust the
  proxy. Add this in `src/app.rs` so generated URLs use `https://` and
  `request.ip()` is the client's address:

  ```rust
  .with_middleware(|middleware, _| {
      middleware.trust_proxies(["10.0.0.0/8"]);
  })
  ```

- **Storage.** Without the `storage` feature, `storage/` is a named volume on
  one host. Put uploads on an S3-compatible disk before running more than one
  replica.

## Environment

Container values come from `docker/.config/.env.shared`, `.env.secrets` and
`.env.{{SERVICE_NAME}}`, layered in that order. Process environment outranks the
app's own `.env`, so inside a container those files win; anything they do not
set falls back to `apps/{{SERVICE_NAME}}/.env` in development.

`DATABASE_URL` points at the stack's `db` service and `REDIS_URL` at `redis`.
Sessions, cache and the queue use the database by default, as the scaffold
ships them.

## Re-scaffolding

`mx add` never overwrites an app that already has files in it. To start the app
over from a clean scaffold (this **deletes** `apps/{{SERVICE_NAME}}`):

```bash
mx add {{SERVICE_NAME}} --recipe laravel-rust --opt force_init=true
```

The scaffolder needs the Laravel CLI (0.5 or later), Rust 1.99+ and Node 22 or
24 on the host:

```bash
curl -fsSL https://laravel.com/install.sh | sh
```
