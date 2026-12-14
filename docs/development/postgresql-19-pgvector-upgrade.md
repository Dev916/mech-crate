---
title: "PostgreSQL 19 with pgvector: Upgrade Readiness, the pgvector 1.0 Defaults, and Major-Version Moves on Neon and Docker"
category: database
languages: [sql, bash, yaml, rust]
complexity: advanced
use_cases:
  - "deciding whether and when to move a pgvector-backed database from PostgreSQL 16 or 17 to 19"
  - "separating the PostgreSQL major upgrade from the pgvector 0.8 to 1.0 upgrade, and knowing which defaults each one changes"
  - "moving a Neon project to a new PostgreSQL major version, where there is no in-place upgrade"
  - "upgrading a containerised dev or CI database across the PostgreSQL 18+ image layout change, by dump and restore or by pg_upgrade with extension binaries on both sides"
  - "writing a go/no-go checklist for a major-version upgrade of a database that uses extensions"
summary: "State as of 2026-12-14. PostgreSQL 19.0 shipped on 2026-11-19 with no minor release yet (the next is scheduled for 2027-02-11); pgvector 1.0.0 followed on 2026-12-08 and turns on iterative HNSW scans and a new IVFFlat probes default. pgvector has no on-disk format change between 0.8.7 and 1.0.0, Neon offers PostgreSQL 19 but cannot upgrade a project in place, and the Docker images for 18 and later moved the data directory. A rehearsal against the mx techniques corpus (PostgreSQL 17.12 with pgvector 0.8.0 on Neon) restored cleanly into PostgreSQL 19.0 with pgvector 1.0.0, returned identical search results, and survived pg_upgrade with its HNSW index intact. Vendors advise testing now and holding production for 19.1."
provenance: researched
researched: 2026-12-14
sources:
  - https://www.postgresql.org/about/news/postgresql-19-released-3449/
  - https://www.postgresql.org/docs/19/release-19.html
  - https://www.postgresql.org/support/versioning/
  - https://www.postgresql.org/developer/roadmap/
  - https://www.postgresql.org/about/news/postgresql-19-beta-4-3386/
  - https://www.postgresql.org/docs/19/pgupgrade.html
  - https://www.postgresql.org/docs/18/release-18.html
  - https://www.postgresql.org/docs/19/libpq-connect.html
  - https://github.com/pgvector/pgvector/blob/master/CHANGELOG.md
  - https://github.com/pgvector/pgvector/blob/v1.0.0/README.md
  - https://github.com/pgvector/pgvector/blob/master/.github/workflows/build.yml
  - https://github.com/pgvector/pgvector/issues/1089
  - https://github.com/pgvector/pgvector/commit/66accb3a
  - https://hub.docker.com/r/pgvector/pgvector/tags
  - https://github.com/docker-library/docs/blob/master/postgres/content.md
  - https://github.com/docker-library/postgres/issues/1356
  - https://apt.postgresql.org/pub/repos/apt/dists/trixie-pgdg/main/binary-amd64/Packages.gz
  - https://neon.com/docs/postgresql/postgres-version-policy
  - https://neon.com/docs/postgresql/postgres-upgrade
  - https://neon.com/docs/extensions/pg-extensions
  - https://neon.com/blog/postgres-19-is-out-try-it-on-neon
  - https://neon.com/docs/guides/logical-replication-neon-to-neon
  - https://planetscale.com/blog/whats-the-rush-postgres-19-0-at-planetscale
  - https://www.theregister.com/databases/2026/10/16/postgres-19-delayed-after-ai-reviewers-find-more-bugs-than-humans-can-fix/5303471
  - https://github.com/pgautoupgrade/docker-pgautoupgrade
  - https://hub.docker.com/r/tianon/postgres-upgrade/tags
  - https://github.com/rust-postgres/rust-postgres/pull/1313
  - https://github.com/pgvector/pgvector-rust/blob/master/CHANGELOG.md
  - https://crates.io/crates/sqlx
  - https://news.ycombinator.com/item?id=50312408
---

# PostgreSQL 19 with pgvector: upgrade readiness

What is true on 2026-12-14 about running pgvector on PostgreSQL 19, and how to move a database there. Inline `[n]` cites key to `sources` in order. Statements marked **measured here** come from the rehearsal in §9, run against the mx techniques corpus; they are observations on one small database, not general guarantees.

## 1. The short version

| Question | Answer | Basis |
|---|---|---|
| Is PostgreSQL 19 released? | Yes, 19.0 on 2026-11-19. No 19.1 yet; the next scheduled minor release date is 2027-02-11 | [1][3][4] |
| Does pgvector run on it? | Yes. Images and PGDG packages exist for 19 at pgvector 0.8.7 and 1.0.0, and upstream CI builds against 19 | [11][14][17] |
| Is there an index format change to plan for? | No changelog entry between 0.8.7 and 1.0.0 mentions one, and none asks for a reindex | [9] |
| What changes behaviour? | pgvector 1.0.0, not PostgreSQL 19: iterative HNSW scans on by default, IVFFlat probes default `sqrt(lists)` | [9][10] |
| Can Neon upgrade in place? | No. New project on 19, then migrate the data | [19] |
| Is there pressure to move? | No. 16 is supported to 2028-11-09 and 17 to 2029-11-08 | [3] |
| What do vendors advise? | Test now, hold production for 19.1 | [21][23] |

## 2. PostgreSQL 19: release, schedule, support window

PostgreSQL 19 was released on 2026-11-19 [1]; the release notes carry "Release date: 2026-11-19" [2]. The versioning page lists 19.0 as the current minor [3], and the roadmap gives "February 11th, 2027" as the next minor release date [4].

It was late. The Beta 4 announcement of 2026-09-24 still said the GA "may also occur in October", and the same announcement lists features pulled back before release, among them "Revert SQL/PGQ" and "Revert online enabling and disabling of data checksums" [5]. The Register reported the delay and attributed part of the late bug volume to LLM-assisted code review [24]; the Hacker News discussion of a committer's post on the same subject reached 855 points [30]. That attribution rests on press and discussion, not on the release announcement.

Support windows from the versioning policy [3]:

| Version | Current minor | End of life |
|---|---|---|
| 19 | 19.0 | November 19, 2031 |
| 18 | 18.7 | November 14, 2030 |
| 17 | 17.12 | November 8, 2029 |
| 16 | 16.16 | November 9, 2028 |
| 15 | 15.20 | November 11, 2027 |

PostgreSQL 14 reached end of life in November 2026 [3].

## 3. What PostgreSQL 19 changes for an application using pgvector, pg_trgm and sqlx

All from the "Migration to Version 19" section and the change list of the release notes [2].

- **Index access methods must be rebuilt for 19.** "Change index access method handlers to use a static IndexAmRoutines structure" [2]. This is an extension-side change; it means a pgvector binary built for 18 cannot be loaded by 19, which is the normal rule for any major version.
- **pg_trgm and full text search classify characters differently in some databases.** "Change full text search and pg_trgm to use the database's locale provider" [2]. For affected databases upgraded with pg_upgrade, "it is recommended to reindex all indexes which use full text search and pg_trgm after the upgrade" [2]. A dump and restore rebuilds those indexes anyway.
- **JIT is off by default.** "Change JIT to be disabled by default" [2].
- **New TOAST values use lz4.** "Change the default TOAST compression method from pglz to the more efficient lz4" [2].
- **`io_workers` is gone.** "Remove server variable io_workers" [2]; a configuration file carried over from 18 that sets it needs editing.
- **Lock table sizing changed.** "Lock size allocation has changed" [2], with the `max_locks_per_transaction` default raised to compensate.
- **MD5 passwords now warn.** "Issue a warning after successful MD5 password authentication" [2]. They still work.
- **RADIUS is removed.** "Remove RADIUS support" [2].
- **Dumps taken with `standard_conforming_strings = off` by an older pg_dump "will not properly load into PostgreSQL 19"** [2]. Dump with the version 19 client.
- **`REPACK` arrives** as the built-in replacement for `VACUUM FULL` and `CLUSTER`, with a concurrent mode [1][2].

Checksums are a PostgreSQL 18 change that bites at the 19 upgrade if the source is 17 or older: "Change initdb default to enable data checksums", and "pg_upgrade requires matching cluster checksum settings" [7].

## 4. pgvector: 0.8.7, 1.0.0 and PostgreSQL 19

**Versions.** 0.8.7 is dated 2026-10-01 and 1.0.0 is dated 2026-12-08 [9]. The changelog has no line announcing PostgreSQL 19 support; support shows up as packaging and CI instead: Docker tags `0.8.7-pg19` and `1.0.0-pg19` [14], PGDG packages `postgresql-19-pgvector` at 0.8.7 and 1.0.0 [17], and a CI matrix that includes 19 [11]. The 1.0.0 README lists a `pg19` tag and states that pgvector "supports Postgres 15+" [10]; the changelog entry is "Dropped support for Postgres 13 and 14" [9].

**What 1.0.0 changes** [9][10]:

| Change (changelog wording) | Consequence | How to get the old behaviour |
|---|---|---|
| "Enabled iterative index scans by default for HNSW" | Filtered queries return full result sets instead of silently short ones; the README warns "this can cause a performance regression for queries with a distance filter" | `ALTER DATABASE dbname SET hnsw.iterative_scan = off;` [10] |
| "Changed default probes to sqrt(lists) for IVFFlat" | Higher recall and slower IVFFlat queries by default | Set `ivfflat.probes` explicitly [10] |
| "Added asynchronous I/O for indexes" | Index scans use the server's read-stream machinery; the PostgreSQL 19 code path for IVFFlat is in commit 66accb3a [13] | n/a |
| "Fixed index scans being used without LIMIT" | Plans can change for unbounded `ORDER BY` distance queries | n/a |
| "Updated Docker tags to use Trixie by default" | Floating image tags changed their Debian base (see §7) | Pin a `-bookworm` tag |

**Measured here:** on `pgvector/pgvector:pg19`, after `LOAD 'vector'`, `SHOW hnsw.iterative_scan` returns `strict_order` and `SHOW ivfflat.probes` returns `-1`.

**Bug fixes worth knowing when coming from an old 0.8.x.** "Fixed possible index corruption with HNSW vacuuming" is in the 0.8 series, and 1.0.0 has "Fixed broken HOT chain handling for parallel index builds" [9]. The earlier CVE in parallel HNSW builds (0.8.0 and 0.8.1) is covered in `pgvector-rust-batch-embedding.md` §2.

**Open issue in 1.0.0.** Issue #1089, opened 2026-12-13, reports HNSW and IVFFlat cosine index scans returning unsorted rows in 1.0.0 for vectors of extreme magnitude [12]. It had no maintainer triage when this was written.

**Updating the extension.** Install the new binaries, then per database: `ALTER EXTENSION vector UPDATE;` [10].

## 5. Extensions across pg_upgrade

- The new cluster needs the extension's binaries before the upgrade runs: "shared object files matching the new server binary must be installed in the new cluster" [6]. Do not `CREATE EXTENSION` there; the definitions come over from the old cluster [6].
- "If extension updates are available, pg_upgrade will report this and create a script that can be run later to update them" [6].
- pg_upgrade states that "All failure, rebuild, and reindex cases will be reported by pg_upgrade if they affect your installation" [6]. Neither it nor the pgvector documentation lists vector indexes as a rebuild case [6][10].
- Optimizer statistics carry over since 18: "Allow pg_upgrade to preserve optimizer statistics" [7]. The 19 documentation still recommends a `vacuumdb ... --missing-stats-only` pass afterwards [6].
- `--swap` is the fastest transfer mode and is destructive: once file transfer starts, the old cluster will "no longer be safe to start" [6].
- pg_upgrade to 19 "supports upgrades from 9.2.X and later" [6].

**Measured here:** pg_upgrade from 17.12 to 19.0 with pgvector 1.0.0 installed for both majors passed `--check`, completed in 11 seconds for the 75 MB corpus table, left the HNSW index valid, and an index-ordered top-10 query returned the same rows before and after (§9).

## 6. Neon

- Neon "currently supports Postgres 14, 15, 16, 17, 18, and 19" [18].
- There is no in-place path: "Neon doesn't upgrade a project to a new major version in place", and it "doesn't support pg_upgrade" [19]. The documented route is to "create a new project on that version and migrate your data to it" [19].
- For dump and restore: "pg_dump must use an unpooled connection string", and "an older pg_restore refuses to restore into a newer server", so use version 19 client tools [19].
- For near-zero downtime Neon documents logical replication between projects [22]. Its guide lists the costs of turning it on; read them before enabling it on a production project [22].
- Neon's extension table lists the pgvector and pg_trgm versions available per PostgreSQL version [20]. **Measured here:** our PostgreSQL 17 project reports `default_version` 0.8.7 for `vector`, so 1.0.0 was not offered there on 2026-12-14. What a PostgreSQL 19 project offers was not checked on a live project.
- Neon's own advice at launch: "Keep production on your current version until you're comfortable with the results" [21].

Because every Neon route is a logical copy, the target rebuilds its indexes; nothing about the old HNSW file is carried over.

## 7. Docker images

**The data directory moved in 18.** The official image's `PGDATA` "was changed to be version specific in PostgreSQL 18 and above", for example `/var/lib/postgresql/19/docker`, and the declared volume "was changed in 18 and above to /var/lib/postgresql" [15]. A compose file that mounts a volume at `/var/lib/postgresql/data` is written for 17 and earlier. **Measured here:** `pgvector/pgvector:pg19` reports `PGDATA=/var/lib/postgresql/19/docker` and a volume at `/var/lib/postgresql`; `pgvector/pgvector:pg17` reports `PGDATA=/var/lib/postgresql/data`.

**Floating tags moved under you.** pgvector's `pg17`-style tags now resolve to 1.0.0 on Debian Trixie; explicit `0.8.7-pg17` and `-bookworm` variants remain [10][14]. A Debian base change under an existing volume brings a C library change, and the official image has an open report of collation version warnings after exactly that kind of pull [16]. **Measured here:** a `pgvector/pgvector:pg17` image pulled in July 2026 contains pgvector 0.8.5 on Bookworm, while PGDG's Trixie repository offers 1.0.0 for PostgreSQL 17 today. The same tag name is two different databases depending on pull date.

**Upgrade helper images.** `tianon/postgres-upgrade` publishes `17-to-19` style tags [26] and `pgautoupgrade` publishes 19 images that upgrade a data directory in place at container start [25]. Both are built on the stock PostgreSQL image, so by the rule in §5 a database with pgvector needs a derived image that has `vector` for the old and the new major.

## 8. Rust clients

- libpq 19 keeps protocol 3.0 as the default unless a connection option needs a newer one [8]; a PostgreSQL 19 server does not require a 3.2-capable driver.
- tokio-postgres has an open pull request for protocol 3.2 [27], which is therefore not a prerequisite for connecting to 19.
- The `pgvector` crate's changelog ties its releases to sqlx versions, not to server versions [28]. sqlx's current release line is on crates.io [29].

**Measured here:** see §9 for the mx corpus test suite (sqlx) against a PostgreSQL 19 server.

## 9. Rehearsal against the mx techniques corpus (2026-12-14)

Source: the live corpus on Neon. Target: `pgvector/pgvector:pg19` (image created 2026-12-08) on Docker 29.8.2, arm64. All access to the live database was read-only.

| Fact | Live (Neon) | Local target |
|---|---|---|
| Server | PostgreSQL 17.12 | PostgreSQL 19.0 (Debian 19.0-2.pgdg13+1) |
| `vector` installed / offered | 0.8.0 / 0.8.7 | 1.0.0 / 1.0.0 |
| `pg_trgm` | 1.6 | 1.6 |
| Locale provider | builtin, `C.UTF-8` | libc, `en_US.utf8` |
| `jit` | on | off |
| `default_toast_compression` | pglz | lz4 |
| `data_checksums` | on | on |
| Size | 83 MB database, 75 MB `technique_chunks` | 27 MB HNSW index after restore |

Steps and results:

1. **Dump** with the version 19 `pg_dump -Fc --no-owner --no-acl` over the direct (non-pooler) host: 68 seconds, 25.3 MB archive.
2. **Restore** into 19 with `pg_restore --exit-on-error`: 3 seconds, exit 0. Counts match the source: 93 documents, 3,483 chunks (all with embeddings), 927 logged queries. All ten indexes are valid, including the HNSW and the trigram GIN index. The restored extension is `vector` 1.0.0.
3. **Result parity.** For 25 query chunks, the exact top-10 by cosine distance and the application's hybrid top-5 (`0.85 * (1 - cosine distance) + 0.15 * similarity()`, scores rounded to six places) were hashed on both servers. Both hashes are identical between 17.12 with 0.8.0 and 19.0 with 1.0.0.
4. **HNSW on 19.** With sequential scans disabled, recall@10 of the HNSW index against exact search over 200 query chunks is 1.0000 at the default `hnsw.ef_search = 40`.
5. **Plan parity.** For `ORDER BY embedding <=> $1 LIMIT 10`, both servers choose a sequential scan with a top-N sort over the 3,483 rows. The HNSW index is not used on either version at this size.
6. **pg_upgrade** 17.12 to 19.0 (both with pgvector 1.0.0 from PGDG, old cluster initialised with `--data-checksums`): `--check` reports "Clusters are compatible"; the upgrade takes 11 seconds; row counts, index validity and an index-ordered top-10 are unchanged.
7. **Application tests.** `cargo nextest run -p mx-lib -E 'test(corpus)'` with `MX_RAG_TEST_DATABASE_URL` pointed at the 19.0 container: 38 tests run, 38 passed. These are the sqlx-backed corpus tests (migrations, ingest, hybrid search, trigram-only search, query logging), and the test database held the migrated tables afterwards. The `mx-mcp-server` stdio tests were not run against 19.

Not covered by the rehearsal: a PostgreSQL 19 project on Neon itself, the pooler in front of 19, write traffic during a cutover, and any database large enough for index build time to matter.

## 10. Known 19.0 defects and the case for waiting

PlanetScale, offering 19.0 as a preview, says it does "not recommend using it in production" and "We expect 19.1 to release in Q1 of 2027" [23]. Its post lists defects found in 19.0 after release, including a crash involving `auto_explain` and a planner regression "slowing planning by up to 4x" for a class of SQL functions [23]. This is one vendor's list; the underlying bug threads were not read for this document. Neon's advice points the same way [21], and the project's own schedule puts the first minor release on 2027-02-11 [4].

## 11. Procedures

**Neon, by dump and restore** (from [19], with the order of checks from §5 and §6):

```bash
# 1. New project on PostgreSQL 19; reapply compute size, autoscaling, IP allow list.
# 2. Dump with v19 client tools over the UNPOOLED source connection string.
pg_dump "$SOURCE_DIRECT_URL" -Fc --no-owner --no-acl -f corpus.dump
# 3. Restore; indexes (including HNSW) are rebuilt on the target.
pg_restore -d "$TARGET_DIRECT_URL" --no-owner --no-acl --exit-on-error corpus.dump
# 4. Verify, then repoint the application's pooled connection string.
psql "$TARGET_DIRECT_URL" -c "SELECT extname, extversion FROM pg_extension" -c "ANALYZE"
```

**Docker dev database, by dump and restore:** dump from the old container, start the 19 image with a new volume mounted at `/var/lib/postgresql` [15], restore, `ANALYZE`.

**Docker, by pg_upgrade:** only with an image that carries the extension for both majors [6]; run `--check` first; match checksum settings [7]; afterwards run the extension update script pg_upgrade writes and the `vacuumdb` commands it prints [6].

The commands above were exercised in §9 against a local target, not against a second Neon project.

## Synthesis (inferred)

These are our conclusions from the evidence above, not statements from the sources.

1. **Two upgrades, not one.** Moving to PostgreSQL 19 and moving to pgvector 1.0 are independent, and the behaviour changes are almost all in the second. Do them in separate steps so a plan or latency change has one suspect. On Neon the order is forced for now, since the PostgreSQL 17 project offers 0.8.7 and not 1.0.0.
2. **The urgent item is not PostgreSQL 19.** The live corpus runs pgvector 0.8.0, which `pgvector-rust-batch-embedding.md` §2 already tells us to leave (CVE-2026-3172, fixed in 0.8.2), and Neon offers 0.8.7 on the same project. `ALTER EXTENSION vector UPDATE;` on the existing database is a one-statement fix that needs no migration. It changes a production database, so it is a decision for the owner, not something this research run did.
3. **Hold the corpus on 17 until 19.1, then move by dump and restore.** The rehearsal says the move is mechanically boring for us: about a minute to dump, seconds to restore, identical results. There is no feature in 19 the corpus needs and three years of support left on 17. The remaining unknown is Neon-side (what its PostgreSQL 19 projects offer for `vector`), which a throwaway project answers in minutes.
4. **Pin the image tags in CI and install hints.** `ci.yml`, `release.yml`, `install.sh` and the `mx rag` hint all use the floating `pgvector/pgvector:pg17`, which since 2026-12-08 means pgvector 1.0.0 on Trixie while production runs 0.8.0 on Neon. CI is therefore testing different pgvector defaults than production has. Pin to `0.8.7-pg17` to mirror Neon, and add a second job on `1.0.0-pg19` to see the future early.
5. **The compose templates will break at 18.** `templates/**/compose/db.yml` mount `db_data:/var/lib/postgresql/data` on `postgres:16-alpine`. Bumping the image tag to 18 or 19 without changing the mount to `/var/lib/postgresql` runs into the layout change in §7, and existing volumes need a dump and restore in any case. That belongs in the template change that does the bump, with a migration note for scaffolded projects.
6. **The HNSW index on the corpus is unused on both versions.** The planner picks a sequential scan at 3,483 rows (§9 step 5), and the application's hybrid query orders by a computed score that no vector index can serve. The index costs 27 MB of a 75 MB table and build time on every restore. This confirms the earlier synthesis in `pgvector-rust-batch-embedding.md` with a measurement; dropping it would also make the iterative-scan default in 1.0 irrelevant to us.
7. **pg_trgm deserves one look at cutover.** The live database uses the builtin locale provider, which is the case the release note in §3 is about. Hybrid scores matched in the rehearsal, but the local target used a libc locale, so that comparison did not exercise the new classification path. Create the target database with the same provider and locale as the source and repeat the parity hash before cutting over.
8. **A reindex of long-lived HNSW indexes after leaving early 0.8.x is cheap insurance.** The changelog fixes an HNSW vacuum corruption bug in the 0.8 series but does not tell users to rebuild. A dump and restore rebuilds the index as a side effect; an in-place `ALTER EXTENSION ... UPDATE` does not.
