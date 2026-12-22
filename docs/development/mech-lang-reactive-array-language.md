---
title: "Mech (mech-lang/mech): A Beta Array and State-Machine Language Implemented in Rust, and What Can Be Built on It Today"
category: patterns
languages: [mech, rust]
complexity: advanced
use_cases:
  - "deciding whether Mech 0.3.5 is mature enough to sit behind an API or a worker service"
  - "embedding the Mech interpreter in a Rust host and knowing which toolchain and threading limits apply"
  - "telling what a Mech release contains apart from what is only on the v0.4-beta or codex branches"
  - "writing Mech formulas, logical indexing, pattern-matched functions and state machines"
  - "checking the claim that Anthropic adopted Mech against primary sources"
summary: "A source-level profile of Mech as of 2026-12-22: an Apache-2.0 language by Corey Montella (Lehigh), conceived 2014, implemented in Rust since 2018, self-described beta and unstable before 1.0. The last release, v0.3.5-beta (2026-05-07), is a single-threaded interpreter (values are Rc<RefCell>) with array broadcasting, logical indexing, pattern-matched functions, state machines and literate Mechdown; `mech serve` is a GET-only document server, not an API server; the interpreter crate needs nightly Rust. Capabilities, hosts and a native build path exist only on the unreleased v0.4-beta branch; concurrency is planned for v0.5. No primary source links Mech to Anthropic. Includes commands run against the release binary and a feasibility table for building services on it."
provenance: researched
researched: 2026-12-22
sources:
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/README.md
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/Cargo.toml
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/design/ROADMAP.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/design/history.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/getting-started/install.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/getting-started/build-and-run.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/reference/state-machine.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/reference/function.mec
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/serve.rs
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/core/src/types/mod.rs
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/interpreter/src/lib.rs
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/interpreter/src/interpreter.rs
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/Dockerfile
  - https://github.com/mech-lang/mech/releases/tag/v0.3.5-beta
  - https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/README.md
  - https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/docs/reference/contexts/capabilities.mec
  - https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/docs/design/native-application-builds.md
  - https://github.com/mech-lang/mech/pull/1022
  - https://github.com/mech-lang/mech/releases/tag/evidence-native-compression-experiments-6
  - https://github.com/mech-lang/benchmarks/blob/e308e29df7329c528ca48d533683ab949861b79c/README.md
  - https://api.github.com/repos/mech-lang/mech
  - https://crates.io/crates/mech
  - https://mech-lang.org/post/2026-05-11-version-0.3/
  - https://mech-lang.org/post/2025-01-09-programming-chatgpt/
  - https://news.ycombinator.com/item?id=50955909
  - https://engineering.lehigh.edu/corey-montella
  - https://mech-lang.org/blog/
  - https://creativeinquiry.lehigh.edu/inquiry-impact-projects/mech-platform-robotics-outreach-education
  - https://web.archive.org/cdx/search/cdx?url=mech-lang.org
  - https://web.archive.org/web/20260609235109/https://mech-lang.org/
  - https://github.com/mech-lang/mech/commit/1c846a9d6d2146477747865f23ace70b5c8e116d
  - https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/bin/mech.rs
---

# Mech (mech-lang/mech): a beta array and state-machine language implemented in Rust

Numbers in square brackets refer to the Sources section. Everything here was checked on 2026-12-22. Links are pinned to the `v0.3.5-beta` tag or to a commit, because the repository's branches move.

## 1. The short version

| Question | Answer |
|---|---|
| What is it | A programming language "for building data-driven, reactive systems like robots, games, embedded devices and more" [1]. In practice today: a MATLAB-like array language with pattern-matched functions and state machines, written as literate documents. |
| Who | Corey Montella, a teaching professor in computer science at Lehigh University [26]. He holds 10,932 of the commits GitHub attributes to contributors; the next contributor has 112 [21]. |
| Licence | Apache-2.0 [1][2]. |
| Age | "Conception: started 2014. Implementation: started 2018" [3]. The oldest commit in the repository is dated 2014-12-13 [31]; the GitHub repository was created 2018-08-13 [21]; the `mech` crate was first published 2019-03-27 [22]. |
| Status | Beta. "Mech should be considered unstable and therefore unfit for use in critical systems until `v1.0` is released" [1]. No 1.0 date [3]. |
| Last release | `v0.3.5-beta`, published 2026-05-07 [14]; crates.io 0.3.5, updated 2026-05-06 [22]. |
| Implementation | Rust, edition 2024, `rust-version = "1.92"`, and the interpreter crate enables an unstable feature, so it needs nightly Rust [2][11]. |
| Anthropic link | None found in any primary source. See section 9. |

## 2. Execution model

Mech's own history page gives the motivation: in the 2007 DARPA Urban Challenge the one unfunded team that finished ran on about 5,000 lines of MATLAB while the others ran on hundreds of thousands of lines of C++, and "Mech is our attempt to build an open-source language in this space that combines the best features of MATLAB with the performance and flexibility of a systems programming" language [4].

What the v0.3.5 release implements [1][3]:

- **Array-first evaluation.** "Vector operations apply elementwise automatically, removing explicit loops" (broadcasting), and "vector elements are conditionally selected using broadcast logic operations" (logical indexing) [1].
- **Immutable by default.** "Variables are immutable unless specified" [1]; a leading `~` makes a variable mutable (section 3).
- **Kinds.** Types are called kinds and written in angle brackets, `<u64>`, `<[string]>`. They are inferred where possible [1].
- **Functions as ordered pattern branches**, with recursion [8].
- **State machines** as a first-class construct: a declaration of the legal states and their payloads, plus transitions and guards [7].
- **Comprehensions and relational joins** over tables and sets [1].
- **Mechdown.** A program is a document. "Mech programs support rich formatting and literate programming through Mechdown, a Markdown dialect" [1]. Indented lines and fenced `mech` blocks are code; the rest is prose.

Execution in the release is a tree interpreter that can also emit bytecode. `mech build` "Compiles Mech source code into bytecode" [6], and the roadmap rates "bytecode interpreter", "build system" and "self-contained binary executables" as alpha: "Missing features, many bugs, undocumented" [3].

**"Reactive" is the goal more than the shipped behaviour.** The README calls Mech a language for "data-driven, reactive systems" [1]. In v0.3.5 the roadmap says state machines "are probably the lest developed area of the language right now", that asynchronous state machines "which would allow you to model processes that interact with external systems, or that have some notion of time or waiting" are the next thing to add, and that a `~>` syntax is planned for asynchronous transitions [3]. A state machine today runs to its terminal state inside one evaluation (verified in Appendix A).

## 3. Syntax tour

Each block below was run against the v0.3.5 release binary (Appendix A) unless marked otherwise.

Formulas, mutable variables and logical indexing, adapted from the repository's FizzBuzz example [1]:

```mech
x := 1..=15
~y<[string]> := 1..=15
ix3 := (x % 3) == 0
ix5 := (x % 5) == 0
y[ix3] = "Fizz"
y[ix5] = "Buzz"
y[ix3 && ix5] = "FizzBuzz"
y
```

Output: a `[string]:1,15` row vector reading `"1" "2" "Fizz" "4" "Buzz" "Fizz" ... "14" "FizzBuzz"`. `:=` defines, `~` marks the variable mutable, `<[string]>` converts the range to strings, and `y[ix3] = ...` assigns where the boolean vector is true.

A state machine [7]:

```mech
#Fibonacci(n<u64>) => <u64>
  ├ :Compute(n<u64>, a<u64>, b<u64>)
  └ :Done(n<u64>).

#Fibonacci(n<u64>) -> :Compute(n, 0u64, 1u64)
  :Compute(n, a, b)
    ├ n > 0u64 -> :Compute(n - 1u64, b, a + b)
    └ n == 0u64 -> :Done(a)
  :Done(n) => n.

#Fibonacci(10u64)
```

Output: `55` of kind `u64`. The first block declares the interface and the full state set; the second gives the initial state, the guarded transitions (`->`) and the terminal output (`=>`). "Integer kinds are strict in machine transitions, so typed literals like `0u64` are often required" [7]. The box-drawing characters are part of the syntax.

A function, from the reference (illustrative, not run here) [8]:

```mech
factorial(n<u64>) => <u64>
  ├ 0u64 => 1u64
  └ n => n * factorial(n - 1u64).
```

"Branches are matched from top to bottom. The first matching branch is selected" [8].

Identifiers are kebab-case. Montella describes the choice himself: "I disallow [underscores] in Mech for uniformity", which also lets module paths read `math/trig/sin` [25].

## 4. Toolchain

**Install.** The docs list a Windows installer, prebuilt binaries for Windows x86-64, Linux x86-64, macOS aarch64 and a wasm package, in "Full" and "Base" variants ("Base installation includes the standard library but only `f64`, `i64`, and `r64` numeric types"), `cargo install mech`, and a source build [5]. The release page for `v0.3.5-beta` carries five assets: Linux and Windows in both variants and a wasm archive. There is no macOS asset on that release, although the docs link to one [14][5].

**Source build.** "Make sure to install a recent version on the nightly release channel, currently `nightly-2025-11-12`" [5]. The repository's Dockerfile does the same: `rustup default nightly-2025-11-12` then `cargo build --bin mech --release` on `rust:latest` [13].

**CLI.** `mech [OPTIONS] [mech_paths]... [SUBCOMMAND]` with subcommands `build`, `format`, `serve` and `help`; with no files it starts the REPL; options are `--debug`, `--repl`, `--time`, `--trace` and `--tree` [6]. Running a file is the default action, there is no `run` subcommand.

**`mech serve` is a document server.** The docs describe it as "Serves a Mech program over an HTTP server" [6]. The implementation is a single `warp::get()` filter that returns the compiled document as HTML, the syntax tree under `code/`, and images, with an embedded wasm build of Mech that runs the program in the visitor's browser [9]. It defaults to `127.0.0.1` and port `8081`, changed with `--address` and `--port` [32]. Checked live: `GET /` returns a 110 kB HTML page, unknown paths return 404, and `POST /` returns `405 Method Not Allowed` (Appendix A). It cannot receive a request body or return computed JSON.

**WebAssembly.** `mech-wasm` is "a web assembly wrapper for Mech core and syntax. Allows Mech to be embedded in the browser" and is what the online REPL and the served documents run on [1][2]. The v0.3 announcement notes that `u128` does not work on the wasm target yet [23].

## 5. Crates and embedding in Rust

The workspace at the release has four members: `mech-core`, `mech-syntax`, `mech-interpreter` and `mech-wasm`, with the `mech` crate on top providing the CLI, REPL, file watcher and server [2]. The standard library is split into "machines" (`mech-math`, `mech-matrix`, `mech-stats`, `mech-set`, `mech-string`, `mech-io`, `mech-logic`, `mech-compare`, `mech-combinatorics`, `mech-range`) [2]. Nearly every language feature is a Cargo feature, down to individual numeric kinds and matrix shapes, and a `no_std` feature is declared [2].

The embedding surface is small. `mech` re-exports `mech_core::*`, `mech_syntax::*` and `mech_interpreter::Interpreter`. The interpreter offers `Interpreter::new(id)`, `interpret(&Program) -> MResult<Value>`, `compile() -> MResult<Vec<u8>>` for bytecode and `run_program(&ParsedProgram)` to run it [12]; the parser is `mech_syntax::parser::parse(&str)`.

Three facts constrain any Rust host:

1. **Nightly only.** `mech-interpreter` starts with `#![feature(where_clause_attrs)]` [11], and the `mech` binary adds `#![feature(hash_extract_if)]` [32]. A host crate must build on the nightly the project names [5].
2. **Not `Send`.** The core reference type is `pub struct Ref<T>(pub Rc<RefCell<T>>)` [10], and the interpreter holds its state, symbol tables and sub-interpreters in `Ref`s [12]. An interpreter and its values cannot cross threads.
3. **The Rust integration is rated alpha** on the project's own scale, along with JavaScript; Python, C/C++ and Godot integrations are "Concept: just an idea, no implementation" [3].

crates.io reports one reverse dependency on `mech`, the project's own `mech-notebook` [22].

## 6. Concurrency

In the v0.3.5 release there is no language-level concurrency or parallelism.

- The interpreter is single-threaded by construction (section 5, fact 2).
- `tokio` and `warp` are dependencies of the `mech` crate for the server and for loading resources; the `async` Cargo feature switches resource loading between `reqwest` async and blocking calls [2][32]. Neither is exposed to Mech programs.
- `rayon` is an optional dependency of `mech-core` [2]. What it gates was not established for this document.
- The README does say logical indexing enables "declarative iteration and parallel execution" [1]. No parallel execution path was found in the release interpreter; treat that sentence as design intent.
- The roadmap lists "concurrent programming" and "distributed programs" under v0.4 at alpha, and "gpgpu" as a concept [3]. The README on the unreleased `v0.4-beta` branch moves this again: v0.4 becomes "system specification - modules, hosts, capabilities" and a new line reads "v0.5 - concurrency - parallel, asynchronous, and distributed execution" [15].

A `mech-program` crate (version 0.2.2) with a run loop on its own thread and `crossbeam` channels is still in the tree under `src/program`, but it is not a workspace member at the release [2]. It is legacy code from the 0.2 line.

## 7. What is released versus what is only on a branch

This matters more than usual for Mech, because most of the 2026 work is unreleased.

| Where | State on 2026-12-22 | Contains |
|---|---|---|
| Tag `v0.3.5-beta` = `main` plus a few README and build commits | Released 2026-05-07 [14]. Last commit on `main` is dated 2026-05-29 [21]. | Everything in sections 2 to 6. |
| Branch `v0.4-beta` | 1,557 commits ahead of `main`, last commit 2026-08-07 [21]. Crate version 0.3.6, never published [15][22]. | A restructured workspace (`abi`, `bytecode`, `build`, `engine`, `stdlib`, `runtime`, plus `hosts/browser`, `hosts/terminal`, `hosts/robot-arm`, `hosts/time` and others) [15]; capability-checked access to host contexts, "each read, write, or send still has to be permitted by runtime grants and provider rules" [16]; and `mech build` as "the authoritative path from trusted Mech source or official bytecode v1 to a deterministic native executable, bytecode file, build plan, or generated Cargo project" [17]. |
| 81 branches named `codex/...` | Open pull requests from the maintainer's account, the newest opened 2026-12-19 [18][21]. 207 pull requests are open [21]. | Native compiler work: checked "compact" native programs, DEFLATE and PolyBench experiments, bounds derived from the input program [18]. |
| Releases named `evidence-native-compression-experiments-*` | Six, 2026-11-01 to 2026-11-07 [19]. | "Hash-addressed diagnostic evidence for ongoing native compiler experiments" [19]. Not language releases. |

The default branch has not moved since 2026-05-29, which reflects where the work is happening and not inactivity: the repository was last pushed on 2026-12-20 [21].

The branch prefix `codex/` and the benchmark repository's statement that it "distinguishes published sources, local AI adaptations and generated programs" with "verified model IDs" [20] indicate AI-assisted development. The 2025 blog post says the author has "used AI to generate large portions of repetitive compiler code" [24]. No source names which vendor's tools produce the `codex/` branches, and the commits on those branches carry no co-author trailers [21].

## 8. Maturity, activity and users

- **Scale.** 318 stars, 23 forks, 470 open issues, 207 open pull requests, 14 public repositories in the organisation, eight of them archived [21].
- **Bus factor.** One person. See section 1.
- **Downloads.** The `mech` crate has 59,080 downloads all time and 3,452 recent; the v0.3.5 release binaries have between 7 and 37 downloads each [22][14].
- **Self-assessment.** The beta icon on the roadmap means "Completed, with bugs, some tests and docs". All v0.2 data features carry it. Every v0.3 program feature that exists is one step lower, alpha [3].
- **Known users.** Lehigh University programmes: a Creative Inquiry project, "Mech: A Platform for Robotics Outreach Education" [28], and Forward Robotics, an after-school programme the blog describes [27]. No company or production deployment was found.
- **Publications.** A LIVE 2019 workshop paper, "Mech: A Programming Language for Data Driven, Reactive Systems", and a HYTRADBOI 2022 talk [27].
- **Lineage.** Montella worked in industry on the Eve language in 2015 [26]. No source found calls Mech a successor to Eve; that description is common but unverified.
- **AI direction.** The v0.3 announcement introduces a mascot, Mika, planned as an AI coding assistant, and lists `synth` (AI code synthesis at compile time) and `gen` (AI value generation at run time) as planned operators [23]. The roadmap rates "synth/gen" as a concept with no implementation [3].

## 9. Is Mech connected to Anthropic?

No primary source supports it. What was checked:

- GitHub search for "anthropic", "claude" and "rattle" across code, issues, pull requests and commits in the `mech-lang` organisation: zero results for all nine queries [21].
- A full-text search of the `v0.3.5-beta` tree: no match for "anthropic" or "rattle".
- The Mech blog. The v0.3 post names Anthropic's Claude, Copilot and Codex only as examples of assistants that use a character [23]. The 2025 post mentions Copilot and no Anthropic product [24].
- Anthropic's side. The `anthropics` GitHub organisation has no fork of or reference to Mech among its repositories, and Rattle's README, related-work list and notices do not mention it.
- Montella's faculty page lists no Anthropic affiliation [26].

The one direct contact found runs the other way. On 2026-12-18, in the Hacker News thread about Anthropic's Rattle language, the account `cmontella` wrote: "I like how you went with kebab case, I made a similar choice in my language project Mech ... We actually share many design goals, we should get in touch and compare notes" [25]. No reply from Anthropic staff to that comment was found.

Two coincidences are worth knowing so they are not mistaken for a link. Rattle shipped with a verified zlib on 2026-12-17, and Mech has branches about DEFLATE compression (`codex/mechdeflate-library-release`, `codex/deflate-comparison-results`); the Mech compression experiments are documented from 2026-11-01 [19], before Rattle was public. And both projects publish proofs or bounds about native code; that is a shared research interest, with no shared code or authors found.

## 10. Names and dates next to MechCrate

Recorded because the names are close. These are dates from public records, with no inference about influence in either direction.

| Fact | Date | Source |
|---|---|---|
| Oldest commit in mech-lang/mech | 2014-12-13 | [31] |
| `mech-lang` GitHub organisation created | 2018-07-20 | [21] |
| First Wayback Machine capture of mech-lang.org | 2019-02-13 | [29] |
| First commit in Dev916/mech-crate | 2026-01-07 | repository history |
| Dev916/mech-crate created on GitHub (public) | 2026-01-08 | GitHub API |
| mech-lang.org homepage still on its earlier design ("Mech Programming Langauge" title) | captured 2026-05-10 | [29] |
| mech-lang.org homepage with a navy blueprint-style theme (page title "Blueprint Rectangular Solid (corrected a)", CSS variables `--bg-blue`, Fira Code) | first captured 2026-06-09 | [30] |
| MechCrate site scaffolded in the repository | 2026-08-25 | repository history |

Overlaps that can be stated factually:

- **Name.** "Mech" and "MechCrate" share a word. Mech's use of it predates MechCrate by years.
- **The word "blueprint".** MechCrate uses it for its project templates; the word appears in the MechCrate repository from its first commit. The Mech homepage adopted a blueprint visual theme between the 2026-05-10 and 2026-06-09 captures. Capture dates bound a change, they do not date it.
- **Concepts.** Mech's reference covers state machines, dataflow and reactive programming; the MechCrate corpus has documents on FSMs, FRP, dataflow, streams and the actor model. These are established topics with large literatures.
- **Visual theme.** As served on 2026-12-22, mech-lang.org is dark navy with a monospace face; docs.mech-lang.org loads Lato, Montserrat and Roboto on a cream background; mechcrate.dev is an Astro Starlight site with a blue accent and system fonts. A claim that the two sites load the same fonts was checked and is false: mechcrate.dev names Roboto only inside a system-font fallback list in diagram SVGs.

## 11. Common misconceptions

- **"`mech serve` gives me an API."** It serves documents over GET (section 4).
- **"Mech is reactive today."** Asynchronous state machines are planned, not shipped (section 2).
- **"Mech programs run in parallel."** Not in the release (section 6).
- **"The capability system is available."** Only on `v0.4-beta`, which has no release (section 7).
- **"`mech build` makes a native binary."** At v0.3.5 it writes `output.mecb` bytecode (Appendix A). The native path is `v0.4-beta` and `codex/` work [17].
- **"It builds on stable Rust."** The interpreter crate needs nightly (section 5).

## Synthesis (inferred)

Everything in this section is our reading, not a claim from the sources.

**What Mech is good for right now.** Numeric and tabular logic that reads well as a document: formulas, lookups, small state machines, teaching material. The release binary ran every example we gave it and the error and trace tooling is real. It is a reasonable embedded calculation language if the host supplies all input and output.

**What a host has to supply.** All of the service shape. Mech 0.3.5 has no request handling, no way to wait on external events, no threads, and its only I/O machine prints. A service built on it is a Rust program that happens to evaluate Mech source.

**Feasibility on the mx stack.**

| Idea | Feasible on v0.3.5? | Why | Must be proven live |
|---|---|---|---|
| Publish `.mec` documents behind the router | Yes | `mech serve --address 0.0.0.0` in a container, GET only. | The Linux binary under arm64 hosts (we ran it under amd64 emulation only); whether the page works offline (it loads KaTeX and Mermaid from a CDN). |
| HTTP API whose handlers evaluate Mech | Yes, with a Rust host | Embed `mech-interpreter`; one interpreter per worker thread because it is not `Send`. | That the crates build from crates.io on the pinned nightly in a container; how to pass request data in (no input-binding API was verified, the fallback is generating source text); `Value` to JSON; that `todo!()` paths in the interpreter cannot take down the process. |
| Multithreaded job runner | Yes, with a Rust host | Parallelism comes from running many independent interpreters, not from Mech. | Interpreter start cost and memory per instance (the full binary is 101 MB); that throughput scales with threads. |
| Mech-native concurrency, capabilities, native executables | No | Unreleased branches. | Wait for a v0.4 release. |

**Risk.** One maintainer, no stable release, a nightly pin from November 2025, and a development line 1,557 commits ahead of the last release with a different crate layout. Anything built on 0.3.5 should expect to be rewritten for 0.4. Pin the crate versions exactly and keep the Mech surface behind one module.

**Naming.** A MechCrate blueprint for Mech will be read as "the Mech crate". If one is built, name it for what it does (for example `formula-api`) and mention Mech in the description.

## Appendix A: verification notes and commands run (2026-12-22)

The Linux x86-64 "full" asset of `v0.3.5-beta` (SHA-256 `a5674d9c0ba938b3fdf64ba51af9cd4680af521ea83497f8a5ffc74fb6f28107`, a 101 MB dynamically linked ELF) was run in `debian:stable-slim` with `--platform linux/amd64 --network none` on an Apple Silicon host, so timings include emulation.

| Check | Result |
|---|---|
| `mech --version` | `Mech 0.3.5` |
| `mech --help` | Subcommands `format`, `build`, `serve`, `help`; options as in section 4 |
| FizzBuzz program from section 3 | Printed the expected 15-element string vector, exit 0 |
| Fibonacci state machine from section 3, with `-t` | `55`, "Parse Time: 3687549 ns", "Cycle Time: 12689424 ns" |
| `mech build -o out fsm.mec` | Wrote `out/output.mecb`, 7,324 bytes |
| `mech serve fizz.mec` | "Awaiting connections at 127.0.0.1:8081"; stylesheet, shim, wasm and JS all "Using embedded resource" |
| `GET /` | 200, `text/html`, 110,663 bytes |
| `GET /api`, `GET /fizz.mec` | 404 |
| `POST /` | 405 Method Not Allowed |

Not tested: the REPL, `mech format`, the wasm package, building from source, embedding the crates in a Rust program, anything on `v0.4-beta`.

Source reading was done on a shallow clone of the `v0.3.5-beta` tag (commit `f7d551ca8914a72df575fd40b94dba82d1d23fe6`) and of `v0.4-beta` at `7af9de38dfffe913eba105910d4fee46f7105da4`. GitHub figures come from the REST API on 2026-12-22.

## Sources

Numbers match the order of the `sources:` list in the frontmatter.

1. Mech README at `v0.3.5-beta`. https://github.com/mech-lang/mech/blob/v0.3.5-beta/README.md
2. Mech `Cargo.toml` at `v0.3.5-beta` (features, dependencies, workspace). https://github.com/mech-lang/mech/blob/v0.3.5-beta/Cargo.toml
3. Mech project roadmap. https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/design/ROADMAP.mec
4. Mech design history. https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/design/history.mec
5. "Download and Install Mech". https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/getting-started/install.mec
6. "Build and Run Mech Programs". https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/getting-started/build-and-run.mec
7. State machine reference. https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/reference/state-machine.mec
8. Function reference. https://github.com/mech-lang/mech/blob/v0.3.5-beta/docs/reference/function.mec
9. `src/serve.rs`, the HTTP server. https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/serve.rs
10. `mech-core` types, definition of `Ref`. https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/core/src/types/mod.rs
11. `mech-interpreter` crate root. https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/interpreter/src/lib.rs
12. `Interpreter` struct and methods. https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/interpreter/src/interpreter.rs
13. Dockerfile. https://github.com/mech-lang/mech/blob/v0.3.5-beta/Dockerfile
14. Release `v0.3.5-beta`, 2026-05-07. https://github.com/mech-lang/mech/releases/tag/v0.3.5-beta
15. README on `v0.4-beta` at commit `7af9de3`. https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/README.md
16. "Context Capabilities" on `v0.4-beta`. https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/docs/reference/contexts/capabilities.mec
17. "Native Mech applications" on `v0.4-beta`. https://github.com/mech-lang/mech/blob/7af9de38dfffe913eba105910d4fee46f7105da4/docs/design/native-application-builds.md
18. Pull request 1022, "Prove compact table, history and writer bounds from the input program", opened 2026-12-19. https://github.com/mech-lang/mech/pull/1022
19. Release "Native compiler experiment evidence 6", 2026-11-07. https://github.com/mech-lang/mech/releases/tag/evidence-native-compression-experiments-6
20. mech-lang/benchmarks README at commit `e308e29`. https://github.com/mech-lang/benchmarks/blob/e308e29df7329c528ca48d533683ab949861b79c/README.md
21. GitHub REST API for mech-lang/mech and the mech-lang organisation (metadata, contributors, commits, branches, comparison, search), read 2026-12-22. https://api.github.com/repos/mech-lang/mech
22. crates.io, `mech` and its sibling crates, read 2026-12-22. https://crates.io/crates/mech
23. Mech blog, "v0.3 Beta", 2026-05-11. https://mech-lang.org/post/2026-05-11-version-0.3/
24. Mech blog, "LLMs Won't Replace Programming Languages", 2025-01-09. https://mech-lang.org/post/2025-01-09-programming-chatgpt/
25. Hacker News comment by `cmontella`, 2026-12-18. https://news.ycombinator.com/item?id=50955909
26. Lehigh University faculty page for Corey Montella. https://engineering.lehigh.edu/corey-montella
27. Mech blog index. https://mech-lang.org/blog/
28. Lehigh Creative Inquiry, "Mech: A Platform for Robotics Outreach Education". https://creativeinquiry.lehigh.edu/inquiry-impact-projects/mech-platform-robotics-outreach-education
29. Internet Archive CDX index for mech-lang.org. https://web.archive.org/cdx/search/cdx?url=mech-lang.org
30. Internet Archive capture of mech-lang.org, 2026-06-09. https://web.archive.org/web/20260609235109/https://mech-lang.org/
31. Oldest commit in mech-lang/mech, 2014-12-13. https://github.com/mech-lang/mech/commit/1c846a9d6d2146477747865f23ace70b5c8e116d
32. `src/bin/mech.rs`, the CLI. https://github.com/mech-lang/mech/blob/v0.3.5-beta/src/bin/mech.rs
