---
title: "mx Blueprints & Build Pipeline: Lifecycle, Distribution, and Images"
category: process
languages: []
complexity: advanced
use_cases:
  - understanding how mx blueprints (local and Unyform-hosted) are discovered, versioned, and distributed
  - updating consumers when a blueprint changes upstream (what exists vs the standard approach)
  - building images the mx way (make build vs compose vs cloudflare paths)
  - running or debugging the release/version-bump flow in an mx project
summary: Complete trace of the mx blueprint lifecycle (local blueprints and Unyform-hosted blueprints), how updates reach consumers, and the three image-build paths with their version/tag semantics — researched from source with known gaps flagged.
provenance: researched
researched: 2026-07-19
sources:
  - crates/mx-cli/src/commands/{recipes,unyform,init,upgrade,build,self_update}.rs (mx repo)
  - crates/mx-lib/src/{recipe,unyform,upgrade,paths,config,docker}/ (mx repo)
  - crates/mx-mcp-server/src/{tools/mod.rs,unyform/mod.rs,mx/mod.rs} (mx repo)
  - templates/recipes/ (recipe.json specs, dockerfiles, compose fragments)
  - templates/make/{build,release,cloudflare,common}.mk + templates/scripts/{build.sh,simple-release.sh,app-version.mjs,release-sync-versions.mjs,.bashrc} (mx repo)
  - templates/recipes/README.md; docs/development/RECIPE_AUTHORING_GUIDE.md; docs/development/appendix-build-deploy-recipe.md
  - tests/testbed/ (mx repo)
---

# mx Blueprints & Build Pipeline

Companion to `mx-app-playbook.md`. That doc covers *using* mx; this one covers the machinery underneath: where blueprints come from, how they reach machines and projects, what happens (and doesn't) when they change, and exactly how images get built. All bracketed citations are repo-relative paths in the mech-crate repo.

## 1. One name, two sources: local blueprints and Unyform blueprints

| | **Local blueprints** (built from scratch, shipped with mx) | **Unyform blueprints** (derived from connected repos) |
|---|---|---|
| Live at | `templates/recipes/<name>/` (JSON + template tree) | `api.unyform.ai`, generated server-side from connected repos |
| Consumed by | `mx add`, `mx new --with`, `mx blueprints list/info` | `mx blueprints pull/apply/versions/cache`, `mx unyform`, MCP `unyform_*` |
| Produce | Real files: `apps/`, compose pair, dockerfiles, env | One coding-rules doc: `.cursor/rules/<name>-patterns.md` |
| Versioning | `version` field exists but is **dead metadata** — never read, shown, or compared [crates/mx-lib/src/recipe/parser.rs:26-28] | Real versions: list/pull `name@version`, `versions` endpoint, cached per-version |

Both were called "recipes" in mx until 0.1.13 (bd:mech-crate-3qd). They are the same idea from two sources and now share the name blueprint; `mx recipes`, `--recipe` and the old MCP tool names remain as hidden aliases. On disk nothing was renamed: `recipe.json`, `templates/recipes/`, `docker/.config/recipe-lock.json`, `~/.mech-crate/recipes`, the gateway's `/v1/orgs/{org}/recipes` routes and the Rust types keep their names. What still differs is what each source produces, per the table.

`mx blueprints` straddles both: `list`/`info` are local, `pull/apply/versions/cache` are Unyform [crates/mx-cli/src/commands/recipes.rs:57-69].

## 2. Local blueprint lifecycle

**Authoring.** A blueprint is `recipe.json` (services, options, placeholders with `slug|upper|rust_crate|ssr_bool` transforms, `init_app` scaffolder, `templates` mappings, `post_install`, `next_steps`) plus its template files [templates/recipes/README.md; crates/mx-lib/src/recipe/parser.rs]. Shared fragments are referenced cross-blueprint via `common://` → `templates/recipes/common/` [installer.rs:202-214]. Full authoring guide: `RECIPE_AUTHORING_GUIDE.md`.

**Discovery & resolution.** `mx blueprints list/info` and `mx add` resolve blueprints ONLY from `<templates>/recipes`, where `<templates>` is searched in order: `$MECH_CRATE_ROOT/templates` → `~/.mech-crate/templates` → exe-relative walk-up [crates/mx-lib/src/paths.rs:65-102]. Two traps:
- `~/.mech-crate/recipes` is **not** a blueprint source — it's the Unyform download cache [crates/mx-lib/src/config.rs:39-42].
- **Projects cannot carry their own blueprints** — resolution never consults the project dir or cwd.

**Consumption.** `mx add <name> --blueprint=<r>` runs the installer: placeholders → mkdir → `init_app` (skipped if target exists + `skip_if_exists`) → Tera-interpolated template copy → post_install → next_steps [installer.rs:71-123]. File mapping (rust-api, representative): `service.yml`→`docker/compose/<svc>.yml`, `service.dev.yml`→`<svc>.dev.yml`, `app.Dockerfile`→`docker/dockerfiles/<svc>/app`, `app.prod.Dockerfile`→`…/app.prod`, `app/`→`apps/<svc>/` [templates/recipes/rust-api/recipe.json:61-80].

**Maintenance & testing.** Blueprints are hand-edited in `templates/recipes/`. Validation today: serde parse at load + parser/interpolator unit tests against hardcoded JSON only [parser.rs:359-420]; shell smoke tests exist in `tests/testbed/` (laravel, rust-api scaffold) but are **not wired into CI** [.github/workflows/release.yml is the only workflow]. No linter loads the real on-disk recipe.json files.

**Distribution to machines.** Blueprint edits reach a machine only via a full templates recopy:
- `mx init --update` (or `--force`): deletes and recopies `~/.mech-crate/templates` from the source repo [crates/mx-cli/src/commands/init.rs:92-121].
- `mx self-update [--pull]`: git pull, rebuild binaries, then runs `mx init --force` — so it refreshes blueprints as a side effect [crates/mx-cli/src/commands/self_update.rs:96-249].
- There is **no unyform push** — the remote registry is read-only from this CLI; blueprints are generated server-side from connected repositories [crates/mx-mcp-server/src/tools/mod.rs:2275-2278].

## 3. Unyform blueprint distribution (the built mechanism)

**Auth.** `mx unyform login --api-key <k>` → `POST /v1/auth/login` (the key is exchanged for a session; `GET /v1/auth/me` only accepts a session token and was the wrong endpoint until mx 0.1.12), credentials stored at `~/.mech-crate/config/unyform/credentials.json` (0600) [crates/mx-lib/src/unyform/mod.rs:119-157, 241-270]. Default base `https://api.unyform.ai`. Browser OAuth is not implemented in the CLI [crates/mx-cli/src/commands/unyform.rs:73-107].

**Commands and endpoints** [mx-lib/unyform/mod.rs:296-452; blueprints.rs:178-338]:

| Command | Endpoint | Effect |
|---|---|---|
| `mx blueprints list` | `GET /v1/orgs/{org}/recipes` | Remote list appended after local list when logged in |
| `mx blueprints versions <name>` | `GET …/recipes/{name}/versions` | Prints version, is_latest, generated_at |
| `mx blueprints pull <name[@ver]>` | `GET …/recipes/{name}[/versions/{v}]` | Caches to `~/.mech-crate/recipes/{org}/{name}/{version}/recipe.json` + `latest` symlink |
| `mx blueprints apply <name[@ver]>` | same GET (always API, ignores cache) | Writes `.cursor/rules/<name>-patterns.md` from `patterns` |
| `mx blueprints cache [list\|clear]` | — | Walks/clears the cache tree |

**Cache layout:** `~/.mech-crate/recipes/{org}/{name}/{version}/recipe.json`; `latest` symlink points at the **last pulled** version (not necessarily newest). The MCP client also writes a `manifest.json` (`pulled_at/org/name/version`) — the only pull provenance that exists anywhere.

**Known defects in this surface** (verified; candidates for issues):
- `apply --fix` is a dead flag (`_fix` unused) and the advertised dependency-drift/infrastructure comparison is unimplemented [blueprints.rs:206; tools/mod.rs:1325-1333, 2358].
- Fixed (bd:mech-crate-rnj): both Unyform clients address `/v1/orgs/{org}` by the org **slug**, built by one shared helper (`mx_lib::unyform::org_url` + `resolve_org_slug`); the CLI used to send the org id. The gateway's org routes match `{org}` against the caller's org slugs.
- No update checking or pinning: nothing compares cached vs remote versions.
- `mx init` records `~/.mech-crate/config/source-root` but `mx self-update`'s fallback reads `~/.mech-crate/source` — mismatched marker files [paths.rs:17-21 vs self_update.rs:315].

## 4. Consumer update propagation — what exists vs the standard approach

**What exists today (the honest answer): recipe-generated files have no update path.**
- `mx upgrade` refreshes *tooling* (make/, scripts/, Makefile — prompt-to-update with `.bak` backups) and treats docker config as add-if-missing; anything under `recipes/` is categorized **Skip** — recipe-generated services are never touched [crates/mx-lib/src/upgrade/mod.rs:66-102]. (And upgrade is currently broken anyway — see `mx-app-playbook.md` §4.)
- Re-running `mx add` overwrites template-managed files **unconditionally** — an "update" that also clobbers local edits, with no diff, no merge, no prompt [installer.rs:252-299].
- Unyform `apply` rewrites its rules file wholesale each run; fine for that file, irrelevant for scaffolded code.
- ~~No project records which blueprint or version generated its services.~~ Fixed (bd:mech-crate-p6j, mx 0.1.12): `mx add` and `mx new --with` write `docker/.config/recipe-lock.json` (blueprint, blueprint version, mx version, the options given, and a SHA-256 of every rendered file as the base). `mx blueprints diff <svc>` re-renders the blueprint into a scratch directory (`RecipeInstaller::render`: templates plus `post_install` create/rename/chmod, no scaffolder, no commands) and classifies each file three-way against the base; `mx blueprints update <svc>` asks first (`--yes` for scripts), applies the files the project has not changed, skips conflicts, keeps a file the blueprint dropped unless it is named, and takes single files with `--only` or everything with `--force` (backups as `<file>.bak`). Since mx 0.1.14 (bd:mech-crate-smir) a copy of each rendered file is also kept under `docker/.config/recipe-base/<service>/` (`lock::BASE_DIR`, read through `lock::base_content`, which returns it only while its SHA-256 equals the lock hash); `update` backfills copies for 0.1.12/0.1.13 locks where the project file still equals the hash, and the secrets file is never copied. The three-way merge (bd:mech-crate-6ne0, mx 0.1.14) is built on it: for a file both sides changed, `lock::merge_preview` merges base copy, project file and new render with `diffy`; a clean merge is applied by `update` by default (`--no-merge` turns it off), and overlapping changes are skipped unless chosen per file at the terminal picker or with `--conflict-markers` (`lock::Overlap`: markers, take the blueprint's, keep mine). After a merge or a choice the lock base moves to the new render, so the file reads as `edited locally` from then on. A service with no lock entry is compared two-way after naming its blueprint with `--blueprint` [crates/mx-lib/src/recipe/lock.rs; crates/mx-cli/src/commands/recipes.rs].

### Synthesis (inferred)

The standard approach until mx grows native support — treat blueprints as **scaffolding, not a managed dependency**, and make provenance explicit:

1. **Record provenance at add-time.** Immediately after `mx add`, commit a `docker/.config/recipe-lock.json` in the project: `{service: {recipe, version (from recipe.json), templates_sha (git SHA of mech-crate at add time), added_at}}`. This is convention, not tooling — but it makes every later question answerable.
2. **Updating a service against a newer blueprint** = regenerate-and-diff, never overwrite-in-place: run `mx add <svc> --blueprint=<r>` in a **scratch project**, then diff the rendered output against the real project's files and port changes deliberately. Hand-edited compose/dockerfiles are the norm, so a blind re-add is a destructive operation — the scratch-render diff is the safe substitute for the missing update command.
3. **Divergence is expected and fine** for app source (`apps/`); keep the *contract surfaces* (compose labels/networks, env layering, dockerfile stage names) recipe-conformant so tooling and the router keep working.
4. **Unyform blueprints**: pull pinned (`name@version`), commit the applied `.cursor/rules` file, and re-apply deliberately after reviewing `mx blueprints versions <name>` — the `latest` symlink is last-pulled, so never trust it as "newest".
5. **The native fix** shipped in mx 0.1.12 (see above): steps 1 and 2 are now `mx add` writing the lock and `mx blueprints diff` / `mx blueprints update`. Use those instead of the scratch-project procedure; steps 3 and 4 still apply.

## 5. The build pipeline — three paths, three version semantics

| Aspect | `make build` / `mx build` | Compose (`make dev`/`up`) | Cloudflare (`make cf-*`) |
|---|---|---|---|
| Dockerfile (prod) | prefers `docker/dockerfiles/<svc>/app.prod`, falls back to `app` | always `app`, `target: production` | `app` |
| Builder | `DOCKER_BUILDKIT=1 docker build` | `docker compose up` — builds only if image absent (**no `--build` anywhere**) | `docker buildx build --platform linux/amd64 --load` |
| Version into image | `IMAGE_VERSION` = git `branch:sha8[-dirty]`; tag from `t=` (default `latest`) | none | `APP_VERSION` = package.json version |
| Image name | `<PROJECT>/<svc>:<tag>` + `:<tag>-dev\|-prod` twin | compose default naming or `<SVC>_IMAGE_TAG` from `docker/compose/.env` | `registry.cloudflare.com/<acct>/<app>:v<ver>` |
| Push | `docker push` iff `push=1` (no registry prefix logic) | n/a | `npx wrangler containers push` |

[templates/make/build.mk; templates/scripts/build.sh:29-202; templates/scripts/.bashrc:36-180; templates/make/cloudflare.mk, targets `cf-build` through `cf-deploy`]

**`make build s=<svc> [t=<tag>] [prod=1] [push=1] [nocache=1]`** → `scripts/build.sh`: picks the dockerfile by mode (prod prefers the hardened distroless `app.prod`; dev uses the `app` file's `development` stage), builds from **project root** context, passes `IMAGE_VERSION/IMAGE_TAG/BUILD_TIME/BUILD_MODE` build-args (+`NODE_ENV/RUST_ENV/APP_ENV=production` in prod), runs an optional `scripts/prebuild/<svc>.sh` hook, and writes the tag back to `docker/compose/.env` as `<SVC>_IMAGE_TAG` [build.sh:55-185]. `mx build` is a thin wrapper over `make _build` (MCP `mx_build` → `mx build` → make → build.sh) [crates/mx-cli/src/commands/build.rs:48-102; crates/mx-mcp-server/src/mx/mod.rs:215-239].

**Compose builds**: blueprint compose declares `build: {context: ../.., dockerfile: docker/dockerfiles/<svc>/app, target: production}` with the dev override flipping only `target: development` [templates/recipes/rust-api/docker/compose/service.yml:9-14, service.dev.yml:6-8]. Because `up` never passes `--build`, **compose reuses existing images; to pick up code changes in the image you must `make build` (or rely on dev bind-mounts, which is why dev mode rarely needs rebuilds)**. There is no `make rebuild` — it's listed `.PHONY` but never defined [templates/make/common.mk:4].

**Dockerfile convention** (rust-api, representative): one multi-stage `app` file — `chef → planner → builder` (cargo-chef cached deps) then a `development` stage (`cargo watch`) and a `production` stage (alpine, non-root) [templates/recipes/rust-api/docker/dockerfiles/app.Dockerfile]; plus a hardened `app.prod` (static musl, stripped, distroless nonroot) used only by the standalone prod build [app.prod.Dockerfile].

**Release flow**: `make release* app=<app>` targets [templates/make/release.mk] — version source of truth is `apps/<app>/package.json`; conventional-commit releases delegate to per-app `yarn release*` (standard-version), `post_release` syncs versions into `.release-please-manifest.json` and amends the changelog; `release` auto-pushes with `--follow-tags`. The simple path (`release-simple*`) uses `npm version` + tag `<app>-v<ver>` without conventional commits [simple-release.sh]. **Gap:** recipe-generated apps don't ship the `release*` package scripts or standard-version — `make release` fails on a fresh blueprint app until they're added (bootstrap steps in `appendix-build-deploy-recipe.md`); `release-simple` works out of the box.

**Released version ≠ image version** for standalone/compose builds (git-derived `IMAGE_VERSION` only); the **Cloudflare path is the only one that stamps `APP_VERSION` from package.json** into the image [cloudflare.mk, `cf-build`].

## 6. Gaps inventory (as of research date)

Filed or worth filing as mx issues; treat these as "known, don't rediscover":
1. Local blueprint `version` is dead metadata; no changelog/version discipline for scaffolding blueprints.
2. ~~No consumer provenance (no lockfile).~~ Fixed (bd:mech-crate-p6j): blueprint lock plus `mx blueprints diff` / `update`.
3. `mx blueprints apply --fix` dead flag; advertised dependency/infrastructure comparison unimplemented.
4. ~~Unyform org id-vs-slug mismatch between CLI and MCP clients.~~ Fixed (bd:mech-crate-rnj): both send the slug.
5. `mx upgrade` broken (`templates/project/` missing — also flagged in mx-app-playbook).
6. `mx build --platform` is accepted but dropped by the make layer (`_build` doesn't forward it); only `build-multiplatform` wires platforms through.
7. No `make rebuild`; compose never passes `--build`.
8. Blueprint apps lack `release*` scripts → `make release` fails until bootstrapped.
9. `source-root` vs `source` marker mismatch (init vs self-update).
10. testbed smoke tests not in CI; no recipe.json validator.

## 7. Agent quick-reference

- "Blueprint" alone = local scaffolding; "blueprint"/pull/apply/versions = Unyform remote. Different systems, different outputs.
- Updating a recipe-built service: scratch-render + diff (§4.2). Never re-run `mx add` over hand-edited files.
- After editing blueprints in the mx repo: `mx init --update` to distribute to the machine.
- Fresh code into a prod image: `make build s=<svc> prod=1` (compose won't rebuild for you).
- Pin Unyform pulls with `@version`; don't trust the `latest` symlink.
