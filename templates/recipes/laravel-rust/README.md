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

Nothing is published on a host port. Both hostnames go through the mx router.

## The dev container

It runs the same three processes `laravel dev` starts on a host:

| Process | Command | Restarts on |
|---|---|---|
| `server` | `cargo run` under nodemon | changes to `src/`, migrations, `Cargo.toml`, `Cargo.lock`, `.env` |
| `queue` | `cargo run -- queue:work` under nodemon | the same |
| `vite` | `vp dev --config vite.config.mx.ts` | never; it hot-reloads the frontend |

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

## Production image

```bash
make build s={{SERVICE_NAME}} m=prod     # or: make up s={{SERVICE_NAME}}
```

The `production` stage builds the frontend (`npm run build`), compiles one
release binary, and ships it on `debian:bookworm-slim` with the three
directories the binary reads at run time: `public/`, `resources/views/` and
`storage/`. It runs as a non-root user and serves on port 8000.

- **APP_KEY.** The image has no `.env`. Add an empty `APP_KEY=` line to
  `docker/.config/.env.secrets` and run `make init`; the generator fills it.
  Use a different key per environment.
- **Migrations.** The entrypoint runs `app migrate --force` before serving.
  Migrations are forward-only and take no distributed lock, so when you run
  more than one replica set `RUN_MIGRATIONS=false` on all but one, or run the
  migration as a deploy step.
- **Queue worker.** `{{SERVICE_NAME}}-queue` is the same image started with
  `queue:work`. Rebuild and restart it with the server: a worker runs the code
  it was compiled with.
- **Scheduler.** Not wired by default (a fresh app schedules nothing). Add a
  service that runs `schedule:run` once a minute when you need it.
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

- **SSR.** Off by default. To turn it on, build with `npm run build:ssr`, ship
  `bootstrap/ssr/`, run `node bootstrap/ssr/app.js` beside the binary and set
  `INERTIA_SSR=true`; the shipped Dockerfile does none of that.
- **Storage.** `storage/` is a named volume on one host. Put uploads on an
  S3-compatible disk before running more than one replica.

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
