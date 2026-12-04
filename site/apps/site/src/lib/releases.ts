/**
 * Release history, newest first.
 *
 * The landing page shows the first entry as the current version and
 * `/docs/project/releases/` renders the whole list. Each entry is condensed
 * from the notes published with the release at `RELEASES_URL`.
 *
 * `src/lib/__tests__/releases.test.ts` fails when the first entry is not the
 * version in the workspace `Cargo.toml`, so a release that does not add its
 * entry here cannot pass the site build: the site cannot fall a version behind.
 *
 * Highlights are inline markdown (code spans, bold, links), rendered by
 * `renderInline`.
 */

export const RELEASES_URL = 'https://github.com/unyform-ai/mech-crate-releases/releases';

export interface Release {
  /** Without the leading `v`. */
  version: string;
  /** Publication date, `YYYY-MM-DD`. */
  date: string;
  /** One line: what this release is for. */
  summary: string;
  highlights: string[];
}

export const RELEASES: Release[] = [
  {
    version: '0.1.9',
    date: '2026-12-04',
    summary: 'A Laravel for Rust recipe, opt-in recipe features, and `make prod`.',
    highlights: [
      '**New recipe: `laravel-rust`.** [Laravel for Rust](https://laravel.com/rust/docs) scaffolded by the official `laravel new --rust`, with Postgres, Redis, a queue worker, dev and production Docker builds, and Vite hot reload routed through the mx router on its own hostname, with no host port.',
      '**Opt-in recipe features.** `mx add web --recipe laravel-rust --with scheduler,ssr,reverb,storage` switches on the task scheduler, Inertia server-side rendering, the Reverb WebSocket server and S3 object storage. On a terminal `mx add` asks about each one; `--no-prompt` takes the defaults.',
      '**`make prod`.** Takes the running stack down, rebuilds the production target and starts every service it defines. Use it instead of `make up` after `make dev`. Existing projects pick it up with `mx upgrade`.',
      '**Generated secrets.** A recipe can declare the secrets it needs and `make init` generates them, so `laravel-rust` has no manual `APP_KEY` step.',
      '**For recipe authors.** `condition` on template mappings is now honoured, template files take `# mx:if NAME` / `# mx:endif` blocks, and options can carry a `prompt`.',
    ],
  },
  {
    version: '0.1.8',
    date: '2026-12-04',
    summary: 'An optional relevance stage for retrieval, and a refreshed laravel lock.',
    highlights: [
      '**`mx rag`: optional Jev relevance stage** behind retrieval. Off by default; nothing changes unless you turn it on.',
      '**laravel recipe lock** refreshed past the advisories published since 0.1.7; `composer audit` is clean and the recipe test suite passes on the new lock.',
    ],
  },
  {
    version: '0.1.7',
    date: '2026-11-25',
    summary: 'Router diagnostics, Cloudflare credential fixes, and a recipe audit lane.',
    highlights: [
      '**`mx router status`** detects a Traefik on the host ports that cannot see this Docker daemon (two daemons each running an mx-router), explains it, and exits non-zero.',
      '**`cf-init`** honours Cloudflare credentials set in the environment, so CI-style setups with no credentials file work. **`cf-setup`** no longer offers `linux/arm64`, which Cloudflare Containers do not run.',
      '**laravel recipe lock** regenerated past 70 published advisories.',
      'New `make recipe-audit` target and CI lane that audits shipped recipe lockfiles on every pull request.',
    ],
  },
  {
    version: '0.1.6',
    date: '2026-11-20',
    summary: 'A sweep of recipe and credential fixes. No new commands.',
    highlights: [
      '**Credential hygiene.** Global credential files written by `mx infra setup` are created owner-only.',
      '**Recipe installer** honours the payload `.gitignore`, so an untracked local file in a template directory is no longer copied into scaffolds.',
      '**zola** builds on Apple silicon; **laravel** no longer installs a fixed database password; **nuxt** drops its dead app payload, since `nuxi init` owns the app.',
      '**`make build s=<svc>`** passes the build script its full argument contract.',
    ],
  },
  {
    version: '0.1.5',
    date: '2026-11-19',
    summary: 'The AWS lane: a local emulator behind the router and a sandbox-account gate.',
    highlights: [
      '**AWS lane.** `mx new <name> --infra aws` scaffolds a local AWS emulator reached through the mx router, plus a sandbox-account gate that refuses to run against the wrong account.',
      '**`mx aws`** and **`mx cf`**: thin wrappers over the project `make aws-*` and `make cf-*` targets.',
      'Compose templates: Traefik labels are project-qualified and host ports no longer block a second stack.',
      '`mx-mcp` retries the techniques-corpus connection on the next RAG call instead of reporting offline for the life of the process.',
    ],
  },
  {
    version: '0.1.4',
    date: '2026-09-19',
    summary: 'Atomic corpus ingest.',
    highlights: [
      '**`mx rag ingest` is atomic per document.** A failed embedding call or chunk write can no longer leave a document with a new checksum and no chunks.',
    ],
  },
];

/** The current release. */
export const LATEST_RELEASE: Release = RELEASES[0]!;
