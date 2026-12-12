---
title: Blueprints
description: What ships in the box, what each blueprint carries, the measured apply status, and how to write your own.
sidebar:
  order: 3
---

A blueprint is a production-shaped service definition. It carries the decisions of
the stack it came from: dependency choices, dockerfile targets, a dev override,
a health endpoint, admin tooling, deploy configuration. `mx add` applies all of
it in one motion.

:::note[Blueprints were called recipes]
Before mx 0.1.13 these were "recipes". The old spellings still work, so
`mx recipes list` and `mx add --recipe` do what `mx blueprints list` and
`mx add --blueprint` do. The files kept their names: a blueprint is still
described by `recipe.json`, lives under `templates/recipes/`, and is recorded
in `docker/.config/recipe-lock.json`. Unyform derives blueprints from your
repositories; mx ships ones built from scratch. They are the same thing.
:::

```bash
mx blueprints list                                      # what is installed
mx blueprints info rust-api                             # options, features, services
mx add api --blueprint rust-api --domain api.localhost  # apply it
```

## What ships

| Blueprint | Version | Apply | What it carries |
|---|---|---|---|
| `astro` | 2.1 | ✅ | Astro 5 with Vue 3 islands, SSR, shadcn-vue, PrimeVue, global state, Cloudflare deployment. Brings `db` and `redis`. |
| `laravel` | 12.0 | ✅ | Laravel 12 + Octane (Swoole), Filament admin, Inertia.js SSR. Brings a worker, a scheduler, `db` and `redis`. |
| `laravel-rust` | 0.3 | ✅ | Laravel for Rust (Axum + Tokio, Inertia + React) scaffolded by `laravel new --rust`. Brings a queue worker, `db` and `redis`; Vite hot reload is routed on its own hostname. Opt-in: scheduler, Inertia SSR, Reverb websockets, S3 object storage. |
| `nuxt` | 4.0 | ✅ | A Nuxt app scaffolded by `nuxi init`, with the Nitro server and a dependency-free `/api/health`. Standalone. |
| `rust-api` | 1.0 | ✅ | Actix-web + SQLx, hexagonal architecture. Brings `db` and `redis`. |
| `rust-leptos` | 1.0 | ✅ | Leptos SSR on Actix-web with shadcn-ui, actor model, Postgres and Redis. |
| `rust-worker` | 1.0 | ✅ | Job worker on Redis pub/sub with Postgres and local LLM evaluation. |
| `zola` | 1.0 | ✅ | Zola static site generator. Single binary, no runtime dependencies. |

:::note[How that column was measured]
Run, not asserted. On 2026-08-25, against a build of this repository, a scratch
project was created outside the repo with `mx new` and then each blueprint applied
into it:

```bash
mx add svc<blueprint> --blueprint <blueprint> --domain svc<blueprint>.localhost
```

All seven blueprints shipped at the time exited `0` and landed their compose files, dockerfiles and env files.
`laravel-rust` was added on 2026-12-04 and measured the same way, then booted:
`make dev` served the app and hot-reloaded it through the router, and the
production target built and served it.
This supersedes the ⚠️ markers the README carried for `laravel`, `rust-worker`
and `zola`, which described a Tera templating defect that has since been fixed.

Two later fixes are now gated rather than measured by hand. Every installed
blueprint's assembled dev config has to pass `docker compose config` straight after
`mx add`, against the file set `compose_context_files` hands `make dev`, and no
blueprint may reference a compose file it does not ship. That net was built for the
`astro` blueprint, which declared `include:` entries for `db.yml` and `redis.yml`
while shipping neither, and it immediately caught `rust-worker` depending on the
same two services without defining them. And `mx add` now runs a blueprint's
framework scaffolder for real, which it previously skipped every single time.

What the column still does **not** claim. "Applies" is not "builds": you still
run the dependency install yourself, and every blueprint prints its exact next steps
when it finishes.

Three further gates joined since. Every `env_file` list in every shipped compose
file has to follow the documented layering (`.env.shared` then `.env.secrets`
then `.env.<service>`), and a db-bearing blueprint has to carry `.env.secrets` at
all. No blueprint may pin a `container_name` or join an `external: true` network mx
does not create, both of which render clean through `docker compose config` and
then fail at `up`. And no blueprint may ship a `__GENERATE_*__` placeholder that
nothing replaces, which is what used to leave `rust-api` with a literal
`__GENERATE_DB_PASSWORD__` as its database password.
:::

## A blueprint boots unaided

`mx new`, `mx add <svc> --blueprint <r>`, `make dev`. No hand edit in between, for
every blueprint that brings Postgres with it.

That is new. `scripts/init.sh` used to copy `.env.secrets.template` verbatim,
leaving `DB_USER`, `DB_PASSWORD` and `DB_NAME` empty, and Postgres refuses to
initialize with an empty password. `scripts/generate-secrets.sh` is now the single
generation point every blueprint shares: `make init` runs it, `make dev` runs
`make init`, and it fills only what is still empty or still a placeholder. See
[Compose &amp; env conventions](/docs/framework/compose-env/#the-three-env-layers).

## Optional features: `--with` and prompts

A blueprint can ship features that are off unless you ask for them. `laravel-rust`
has four:

```bash
mx add web --blueprint laravel-rust --with scheduler,ssr,reverb,storage
```

| Feature | What you get |
|---|---|
| `scheduler` | The task scheduler (`schedule:work`): a process in the dev container, its own service in production |
| `ssr` | Inertia server-side rendering: Vite renders in development, the production image builds the SSR bundle and runs it beside the binary |
| `reverb` | The Reverb WebSocket server for broadcasting, routed at `ws.<domain>` |
| `storage` | S3 object storage on a local emulator, routed at `storage.<domain>`, as the app's default disk |

`--with a,b` is shorthand for `--opt a=true --opt b=true`, and a name the
blueprint does not declare is an error rather than a silent no-op. Run `mx add` on
a terminal without the flag and it asks about each feature instead.
`--no-prompt` skips the questions; so does any non-interactive caller (a pipe,
CI, an agent through the MCP server), which gets the defaults.

To add a feature to a service that already exists, run the same `mx add` again
with the full set you want. The app is left alone (the scaffolder is skipped)
and the infrastructure files are rewritten for the new set.

Features that need a credential declare it. The install adds the key, empty,
to `docker/.config/.env.secrets`, and `make init` generates the value the next
time `make dev`, `make up` or `make prod` runs. That is also how `laravel-rust`
gets its `APP_KEY` with no manual step.

:::note[What was measured]
On 2026-12-04 a scratch project was installed with all four features and run
both ways. In development and in production: pages arrived server-rendered, a
WebSocket handshake through `ws.<domain>` returned `101`, and a route that
wrote a file to the default disk read it back from the bucket. `make prod`
straight after `make dev` rebuilt and started the app, queue worker,
scheduler, Reverb and storage in 1 minute 48 seconds. The production image is
169 MB without SSR and 417 MB with it, because SSR needs Node beside the
binary.
:::

## Re-scaffolding: `force_init`

`astro`, `laravel-rust`, `nuxt` and `zola` run a framework initializer, and by default a second
`mx add` over a service that already has an app skips it and says so. To start
over from the framework's own starter:

```bash
mx add site --blueprint astro --opt force_init=true
```

This **deletes** `apps/site/` and re-runs the initializer before mx's wiring is
layered back on. Destructive by design, and it refuses any `target_dir` that
escapes the project rather than following it outward.

:::note[The division of labour inside an Astro service]
Worth stating because getting it wrong is what broke the blueprint. The scaffolder
(`create-astro`) owns `package.json`, `tsconfig.json` and the app payload. The
blueprint owns the infrastructure (compose, dockerfiles, env) plus exactly one app
file: a dependency-free `/api/health`. It has to run on a fresh scaffold with
nothing installed but `astro` itself, which is why it imports nothing. It used to
import `@/lib/db` and `@/lib/redis` from a payload the blueprint never installed,
under a path alias the scaffolded `tsconfig.json` never defines, so `/api/health`
answered 500 on every new service and the container healthcheck never passed.

The production image serves whichever shape the build produced.
`create-astro --template minimal` ships no adapter, so `astro build` emits a
static `dist/` and no `dist/server/entry.mjs`. The stage runs the SSR entry when
the app built one, and otherwise serves the static build. Adding the adapter is
the app's call (`astro add node`), because the scaffolder owns
`astro.config.mjs`. Both shapes answer `/api/health`: with static output the
route is prerendered to `dist/api/health`.

`nuxt` follows the same division: `nuxi init` owns `package.json`, the
framework config and the app tree, and the blueprint ships only
`server/api/health.get.ts`. A fresh scaffold has no lockfile, so the dockerfiles
run `npm ci` only when one exists and `npm install` otherwise.
:::

:::note[The same division inside a Laravel for Rust service]
`laravel new --rust` owns the app: `Cargo.toml`, `package.json`,
`vite.config.ts`, `src/` and `resources/`. The blueprint owns the infrastructure
plus two app files: `MECHCRATE.md` with the stack's notes, and
`vite.config.mx.ts`, which imports the app's own Vite config and changes only
where Vite listens and where the browser finds it. That second file is what
lets hot reload travel through the router on `vite.<domain>` instead of a
published `localhost:5173`.

The Laravel CLI compiles the new app on your machine as its last step, which
needs Rust 1.99 or later. If only that step fails, the install continues: the
app is already on disk and the dev container carries its own toolchain.

The framework is in beta, and its API documentation ships inside the crate at
the exact version an app depends on. The corpus has the operational detail:

**→ [Laravel for Rust on the mx stack](/docs/corpus/architecture/laravel-rust-on-mx/)**
:::

## What `mx add` actually does

`mx add` reads the blueprint manifest and works through it in order:

1. **Options**: defaults from the manifest, overridden by `--domain`, any
   `--opt key=value` and any `--with feature`. On a terminal, options the
   blueprint marks with a prompt and that you did not pass are asked for. `mx blueprints info <name>` lists what a blueprint accepts;
   `rust-api`, for example, takes `rust`, `port` and `domain`.
2. **Placeholders**: `{{SERVICE_NAME}}`, the port, the domain and the rest are
   substituted through every template.
3. **Framework scaffold** (`init_app`, where a blueprint declares one): `astro`,
   `laravel-rust`, `nuxt` and `zola` run the framework's own initializer here. `mx add` prints
   `Scaffolding the app…` and then the command it used, or
   `Scaffolder skipped: <dir> already holds an app` when the target is not empty.
   This step comes *first*, so mx's own wiring layers on top of the starter files
   and wins every collision with them.
4. **Directories**: any part of the app's source tree the scaffolder did not
   create is filled in.
5. **Templates**: the app files, `docker/compose/<service>.yml` and
   `<service>.dev.yml`, `docker/dockerfiles/<service>/app` and `app.prod`, and
   `docker/.config/.env.<service>`.
6. **Router labels**: the `Host()` rule for your `--domain` and the
   `devmesh-traefik` wiring.
7. **Post-install**: anything the blueprint declares: renames, `.gitignore`
   entries, commands, and the secret keys it needs generated.
8. **Lock**: the blueprint, its version, the options you chose and a hash of every
   file it rendered are recorded in `docker/.config/recipe-lock.json`, and a
   copy of each file as rendered is kept under
   `docker/.config/recipe-base/<service>/`. Commit both; they are what make
   the next section possible. Neither holds a secret: the secrets file is
   not copied.

Templates and post-install steps can be conditional on an option, which is how
an optional feature installs nothing at all when it is off.

Blueprints that need backing services also drop `db.yml` / `redis.yml` in, once.

A scaffolder command has to be non-interactive, because `mx add` runs it without a
terminal. The shipped defaults carry the flags that make that true, and a command
that exits `0` while leaving the target empty is treated as a failure rather than
a success, with the command, its working directory and both streams reported. To
use a different starter, pass your own:
`mx add site --blueprint astro --opt init_cmd='...'`.

The corpus has the long-form version of this, including how blueprints and the build
system fit together:

**→ [mx blueprints and build](/docs/corpus/process/mx-recipes-and-build/)**

## Updating a service from its blueprint

Blueprints change: a Dockerfile gets a fix, a compose file gains a healthcheck.
`mx upgrade` refreshes the project's tooling (`make/`, `scripts/`), but it does
not touch the files a blueprint generated, because you are expected to edit those.
Two commands cover them instead:

```bash
mx blueprints diff api      # what does the blueprint render now that this project lacks?
mx blueprints update api    # apply the changes that do not touch your edits
```

`diff` renders the blueprint again, with the options recorded at `mx add`, into a
scratch directory, and compares three things per file: what the blueprint
installed (the hash in the lock), the file in your project, and the new render.
That says who changed it:

| Listed as | Meaning | `update` |
|---|---|---|
| `blueprint changed` | The blueprint changed it; you did not | applies it |
| `new in blueprint` | The blueprint renders a file it did not before | adds it |
| `removed from blueprint` | The blueprint dropped it; you never changed it | asks; keeps it by default |
| `both changed` | You and the blueprint both changed it | merges it if the changes are in different places; otherwise skips it |
| `edited locally` | You changed it; the blueprint did not | nothing to do |
| `deleted locally` | You deleted it; the blueprint did not change it | nothing to do |

When both sides changed a file, `update` merges the two sets of changes,
starting from the original it kept at `mx add`. Changes to different parts of
the file combine cleanly: you keep your edit and get the blueprint's, with no
flag and no backup, because nothing is lost. The listing says which it will
be: `merges cleanly` or `cannot merge`. `--no-merge` skips these files instead.

Changes to the same lines cannot be combined for you. On a terminal, `update`
asks what to do with each such file: skip it, take the blueprint's version,
keep yours and stop being told about the change, or write both versions into
the file between `<<<<<<< yours` and `>>>>>>> blueprint` for you to edit.
`--conflict-markers` chooses that last one for every such file, which is the
way to do it in a script. Your version is kept as `<file>.bak` first. A file
with markers in it will not build until you resolve them.

A file cannot be merged when its original is not on record (a service added
with mx 0.1.12 or 0.1.13 and edited on both sides since) or when it is not
text. It is skipped.

For a skipped file, read the diff and either port the change by hand or take
the blueprint's version with `mx blueprints update api --only <path>`. `--force` takes
the blueprint's version of every file. Both keep your version as `<file>.bak`.
`--dry-run` lists what would happen and writes nothing, and
`mx blueprints diff api --exit-code` exits 1 when the blueprint has changes, for CI.

`update` shows the plan and asks before it writes. In a script, where there is
nobody to ask, pass `--yes`. A file the blueprint dropped is never deleted on a
plain yes: on a terminal you are asked about each one, and with `--yes` it is
kept. Delete one by naming it: `mx blueprints update api --only <path>`.

Rendering runs no scaffolder and no command, so `diff` is safe to run at any
time. Pass `--opt key=value` to compare against different options, for example
to see what switching a feature on would add; `update` then records them.

A service added before mx 0.1.12 has no lock entry. Name its blueprint once:

```bash
mx blueprints diff web --blueprint zola
mx blueprints update web --blueprint zola --only docker/dockerfiles/web/app
```

Without a recorded base, a file that differs is listed as `differs` (or
`missing`): mx can see the difference but not which side made it, so `update`
applies those only with `--only` or `--force`. The first `update` records the
service, and from then on files you took from the blueprint are tracked normally.

A service added with mx 0.1.12 or 0.1.13 has a lock entry but no copies of
the originals. The next `mx blueprints update <service> --yes` fills them in
for every file whose original can be known: one you never edited is its own
original. Nothing else changes, and the files you edited are left as they are.

## Writing your own

Blueprints are directories of templates plus a `recipe.json` manifest that declares
options, placeholders, directories, templates, an optional `init_app` command and
optional post-install steps. Optional features are built from four small
pieces: an option with a `prompt`, a `condition` on a template mapping,
`# mx:if NAME` / `# mx:endif` blocks inside a template file, and
`post_install.secrets`. The full authoring guide (manifest schema,
placeholder rules, the conformance tests a blueprint has to pass) is in the corpus:

**→ [Blueprint Authoring Guide](/docs/corpus/process/recipe-authoring-guide/)**

Also useful while authoring:
[Docker assembly guide](/docs/corpus/docker/docker-assembly-guide/) for the
dockerfile and compose halves, and
[Compose &amp; env conventions](/docs/framework/compose-env/) for what your
generated compose files have to honour.

## Remote blueprints

`mx blueprints pull`, `mx blueprints versions` and `mx blueprints cache` work against
Unyform-hosted blueprints. That path is optional and needs an account; local
blueprints need neither. See [Remote blueprints](/docs/framework/unyform/).
