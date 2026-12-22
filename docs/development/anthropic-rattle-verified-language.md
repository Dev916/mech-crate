---
title: "Anthropic's Rattle: A Rust-like Language with Machine-Checked Contracts, Read as a Research Preview"
category: theory
languages: [rattle, rust]
complexity: research
use_cases:
  - "deciding whether Rattle can be used for a service, a CLI or a project template today"
  - "understanding what a verified Rattle build guarantees and what it leaves trusted"
  - "checking that the anthropics/rattle repository is authentic before relying on reports about it"
  - "reading requires and ensures contracts and the three-folder crate layout (src, specs, proofs)"
  - "explaining why a proved parser can still reject valid programs"
summary: "A source-level profile of Rattle as published at github.com/anthropics/rattle on 2026-12-17: one commit, Apache-2.0, 'Research preview. Not maintained and not accepting contributions', not security audited. Rattle is a Rust dialect whose functions carry requires/ensures contracts written in AnTT, a new cubical proof assistant; proofs are about MIR and a verified backend carries them to an x86-64 Linux executable. The front end, AnTT, the machine model and the toolchain binary are trusted. It supports x86-64 Linux only, builds with Bazel, needs four to six hours and 32 GiB to bootstrap, and has no package manager. The repository is genuine (verified Anthropic organisation, Anthropic copyright, author statements on Hacker News). Nothing here was built or run by us."
provenance: researched
researched: 2026-12-22
sources:
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/GUIDE.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL_DETAILS.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/library/std/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/antt/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/examples/zlib/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/tests/first_programs/README.md
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/AGENTS.md
  - https://github.com/anthropics/rattle/commit/3237c1496bb7566637d2bacf51c67d8c984d4e56
  - https://api.github.com/repos/anthropics/rattle
  - https://api.github.com/orgs/anthropics
  - https://news.ycombinator.com/item?id=50953345
  - https://news.ycombinator.com/item?id=50956637
  - https://news.ycombinator.com/item?id=50956103
  - https://modulovalue.com/blog/bugs-in-a-verified-parser/
  - https://news.ycombinator.com/item?id=50958822
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/library/std/src/thread.rt
  - https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/NOTICE
---

# Anthropic's Rattle: a Rust-like language with machine-checked contracts

Numbers in square brackets refer to the Sources section. Everything here was read on 2026-12-22 from the repository's single commit, `3237c14`, and all links are pinned to it. We did not build the compiler or run any Rattle program; section 8 says why.

## 1. Is it real?

Yes. The evidence, in order of strength:

- The repository is `anthropics/rattle`, owned by the GitHub organisation `anthropics`, which GitHub marks as verified, with the website anthropic.com and a creation date of 2020-12-19 [13]. The repository was created 2026-12-17 and last pushed the same day [12].
- `NOTICE` reads "Rattle. Copyright 2026 Anthropic PBC. This product includes software developed at Anthropic PBC" [20]. The licence is Apache-2.0 [1].
- The author of the commit took part in the Hacker News discussion as one of the creators, answering technical questions about the design [15][16].
- The tree is large and internally consistent: 59,151 files, of which 41,131 are AnTT proofs and definitions, 8,002 are Rattle sources and 689 are Lean [11].

What is unusual, and is stated by the project itself:

- **One commit.** The history is a single commit, "Initial release", dated 2026-12-17 [11]. There is no development history to inspect.
- **Not maintained.** The first line of the README is "Research preview. Not maintained and not accepting contributions" [1].
- **Not audited.** "Rattle is not security audited, so it should not be used for deployment or verification of untrusted or malicious code" [1].
- **No company announcement was found** on anthropic.com. One of the authors said on Hacker News: "on governance, it's just a research preview for now, but we'll hopefully have more to share soon" [16].

Attention has been heavy: 30,198 stars, 2,455 forks and 616 open issues five days after release [12], and a Hacker News thread with 813 points and 467 comments [14]. Third-party tools, ports and "awesome" lists already exist; none of them is from Anthropic, and this document does not rely on them.

## 2. What it is

"Rattle is a Rust-like, dependently-typed language" with three stated goals: correctness ("end-to-end verification of general-purpose programs, all the way down to their executable's bytes running on the target processor"), fast compilation ("10x faster debug builds than Rust ... less than 100ms from an edit to a binary in incremental mode") and fast binaries ("a fully verified, self-hosted O3 backend that is competitive with LLVM O3") [1]. These are the project's own claims; the performance figures are labelled preliminary where they appear [1][8].

The stated reason for building it: "We believe formal verification of programs is a critical technology for enabling the correct and secure development of software when LLMs write most code", with a design "intended to scale to large codebases and with increasing model intelligence, where smarter models can assist with mechanizing the proofs" [1].

The repository holds three artifacts [1]:

| Folder | Contents |
|---|---|
| `rattle/` | The language: compiler, program logic, standard library, examples |
| `antt/` | AnTT, "the dependent type theory and proof assistant in which contracts and proofs are written" |
| `x86-model/` | "A formal model of x86 processors and Linux processes, in both Lean and AnTT" |

## 3. How verification works

**Contracts.** Functions carry `requires` and `ensures` clauses written in AnTT. The README's example is a `Vec` accessor with no bounds check, "since each caller proves that the index is in bounds" [1]:

```rattle
#[total]
pub fn at(&self, index: usize) -> &T
    requires { index < length self.now }
    ensures { specs.IsAt self.now index result.now }
{
    unsafe { &*self.buffer.as_ptr().add(index) }
}
```

**Proof obligations.** "The compiler turns each function into proof obligations, discharges the routine ones from the borrow checker, and leaves the rest to a tactic or handwritten proof" [2]. `unsafe` blocks "are verified along with everything else" [2].

**Where the proofs live.** "Rattle has fully defined formal semantics on its MIR, the compiler's intermediate representation, and a function's contracts are lifted into proof obligations over its MIR. The compiler then lowers MIR into an x86 Linux executable via its verified backends, and each backend has to prove that it preserves the original program's semantics" [1].

**The gap at the top.** "Because the surface language does not currently have defined semantics, the frontend's compilation of Rattle source to MIR is trusted" [1]. An author put it this way: "if there's a bug in the frontend where rattle gets mistranslated to the wrong MIR, then we'd be proving (true) theorems about the wrong program" [15].

**Crate layout.** Code and contracts go in `src/` as `.rt` files, the definitions contracts use go in `specs/`, proofs in `proofs/`, proofs other crates may import in `lemmas/`, and a `BUILD.bazel` file declares a `rattle_library` or `rattle_binary`. "To learn what a crate promises, you only need to read its contracts, its `specs/`, the definitions that they import, and its Bazel file, since AnTT checks the proofs for you" [3].

**Starting from Rust.** `#![dialect(Rust)]` or a `.rs` file selects a Rust dialect in which "overflows and out of bounds indices panic". Rattle proves such code memory safe "without any contracts or handwritten proofs", and the guide is explicit about the limit: "This only shows that the program is safe, so it may still panic, run forever or print the wrong answer" [3]. The repository's set of ordinary programs converted this way notes that six of them "do end in a panic" [9].

**AnTT.** A new proof assistant "implementing predicative Cartesian cubical type theory", "designed for large-scale verification projects consisting primarily of agent-authored code", packaged as a Rust library [7]. Its README carries the same "Research preview. Not maintained" line [7].

## 4. What a verified build guarantees, and what it trusts

From the threat model [4]. "Assuming that the trusted base is correct, every run of a verified executable":

- "Has no undefined behavior, for any input and any thread schedule."
- "Meets `main`'s contract, including never panicking if the contract says so."
- "Terminates if `main` is total, no thread is starved, and Linux answers the runtime's calls. A system call may block, so a total program does no IO."

What it does not cover: "A verified program can still abort by running out of a resource, such as stack, heap or threads, and the backend's theorem allows a stack overflow at any call. This means that a program that overflows its stack immediately satisfies any contract"; "We make no claims about time, memory usage or side channels"; and "Rattle makes no guarantees for a program that's built without proofs, where even safe code can corrupt memory" [4].

The trusted base, in the project's words [4]:

| Trusted | Note |
|---|---|
| AnTT's kernel, elaborator and cache | "Its kernel and elaborator are new, and no person has read the kernel line by line." |
| The front end | "a bug in lowering source to MIR or in reading a contract means that we verify the wrong program or statement" |
| The definitions | MIR semantics, the program logic, the statements of the theorems, the standard library's contracts |
| The machine model | Models of x86 and Linux "whose Lean version is tested ... but not proven to match real systems" |
| The `rattle` executable | "The backend's source is verified, but the executable that you run is not" |
| The build | Bazel, the build rules, caches, SHA-256 |

Foreign code widens this: "Each foreign function's contract becomes an axiom, and one false axiom voids every guarantee, including memory safety" [4].

The project lists its own known holes, including that "AnTT has accepted false statements because of stale files" and that a contrived custom axiom was used "to verify a false contract, including under Bazel" [4]. The detailed threat model has a section titled "Known bugs in the front end" and reports that in December 2026 AI agents reading the tree "found no verdict that is false of its MIR, and no miscompilation in a proved build's backend" but "did find about 40 bugs in the front end, about ten in our support for foreign code, and over a dozen more ways for a contract to mislead" [5].

## 5. Language notes that differ from Rust

From the guide [3]:

- **Operators need proofs** in plain Rattle; in the Rust dialect overflow panics instead.
- **Types are linear unless they implement `Drop`.**
- **Panics abort.**
- **Threads.** "A plain `Mutex` doesn't need any proofs, but it may deadlock. To rule this out, use a `Mutex<T, Leveled>`, which gives each lock a numeric level." Deadlock freedom is proved only "if its `main` is `#[total]`, which means that it can't read or write".
- **Pinning and async.** "Pinning is part of the language, so futures are polled through `&pin mut` references." `async` blocks and functions exist; async closures are limited.
- **SIMD** is a library type, `Simd<T, N>`.
- **Inline assembly** is an `asm fn` "verified against its contract".

The standard library has "`Arc`, `String`, formatting, `fs`, `io`, `thread` and the locks of `sync`" [6]. `std::thread` exposes `spawn`, `join`, detached spawns and re-exports `available_parallelism` [19]. The tree also contains `std::net` modules for TCP, UDP and DNS; we did not check how complete they are. There is no HTTP library.

## 6. What is missing

The guide's own list [3]:

- No `static mut`, `union`, `repr(packed)`, `asm!`, `core::arch` or `include_bytes!`; "We also don't have procedural macros, build scripts or a package manager."
- The standard library "lacks their rarer methods and can't start a process. `os::linux` only has some system calls, and it doesn't have `mmap` or `io_uring`."
- "All but a few modules of the library are proven safe, but most of it doesn't have functional contracts yet."
- Verified FFI is absent: a foreign function's contract is taken as an axiom.
- "The compiler can't generate proofs for some safe code, and for some valid functions it generates a proof that doesn't check."
- Executables "have function names but no line or unwind tables".

And from the compiler's README [2]: "Rattle only supports x86-64 Linux."

The README's open questions add effects, contract legibility, resource bounds, liveness and constant time, FFI proofs, kernel targets, more architectures, distributed systems, incremental adoption from Rust, and packaging: "Rattle currently assumes a monorepo-like setup driven by Bazel and doesn't provide any package registry" [1].

## 7. Demonstrations the repository claims

All of these are the project's statements; none was reproduced here.

- A verified compiler from a small expression language to x86 executables [1].
- A verified zlib "that decompresses whole files about 1.5x as fast as libdeflate, the fastest unverified library in our preliminary benchmark", with three implementations meeting one 500-line specification [1][8]. Its README frames the goal: "not to release a better `zlib`, but to show that Rattle can enable verification of an implementation against a small specification" [8].
- A verified ray tracer, "proved from the physics over real numbers down to floating point, SIMD and threads" [1].
- In AnTT: a translation of "nearly all of Lean's Mathlib ... over 230,000 theorems", and a translated Lean proof of the Generalized Riemann Hypothesis, with the note "this proof has not been peer-reviewed yet" [1]. A translated and re-checked proof is as sound as the original and the translation; the README makes no stronger claim.
- The x86 model boots Linux "from reset to a shell on four processors" and runs GCC, Python, Java, nginx and Doom [1].

## 8. Cost of trying it

- **Platform.** "x86-64 Linux with AVX2, 16 GiB of memory, about 10 GB of disk, network access, gcc, and Bazelisk" to use it [2].
- **Bootstrap.** Building the compiler "takes four to six hours on 12 cores with 32 GiB of memory" and needs rustup [2]. The agent instructions in the repository repeat this: "The compiler has to be built from source first, which takes hours" [10].
- **Tests.** "About 90 and 45 minutes on 12 cores, and you should allow 32 GiB of memory and 100 GB of disk", and "The tests run unverified programs, so we recommend running them in a sandbox" [2].
- **Iteration.** `rattle build --unproved` "skips all proofs, which is the fastest way to iterate. Rattle makes no guarantees for these builds, and even safe code can corrupt memory" [2].
- **Clone size.** A shallow clone is about 1 GB on disk.
- **Agent support.** The repository ships two Agent Skills, `skills/rattle` and `skills/antt`, and an `AGENTS.md` that says "Neither is Rust, Lean or Agda, so read the matching skill before you write any" [10].

We did not build it: our machines are Apple Silicon, the toolchain is x86-64 Linux only and requires AVX2, and the bootstrap needs 32 GiB.

## 9. Outside scrutiny in the first week

- **Three parser bugs.** A post dated 2026-12-19, "Three bugs in Anthropic's verified Rattle parser", reports three valid programs that the parser rejects: an attribute before a character-literal match arm, a trait bound named `spec`, and an `impl ... for` return type after bounds [17]. All three are wrongful rejections, not unsound acceptances. The discussion drew 585 points [18]. The criticism that stuck is about what was proved: the proof shows the parser matches its specification, not that the specification matches Rust's grammar. This is consistent with the project's own statement that the front end is trusted [1][5].
- **Framing.** In the main thread commenters asked how the refinement guarantee compares with CompCert's, whether the preview is meant for production, and objected to the no-contributions policy [14]. No commenter in the parts read disputed that the release is authentic.
- **Unverified claims to ignore for now.** A widely shared "ML audit" page and several benchmark and "runs on macOS" projects appeared within days. They are anonymous or unreviewed and nothing in this document depends on them.

## 10. Common misconceptions

- **"Verified means bug-free."** It means the executable meets `main`'s contract given a trusted base that includes an unverified front end and a new proof checker (section 4).
- **"The compiler binary is verified."** The backend's source is; "the executable that you run is not" [4].
- **"It is a maintained Anthropic product."** It is an unmaintained research preview with one commit (section 1).
- **"Rust code just works."** The Rust dialect proves memory safety only, and the library and language are incomplete (sections 3 and 6).
- **"It is cross-platform."** x86-64 Linux only [2].

## Synthesis (inferred)

Everything in this section is our reading, not a claim from the sources.

**How to place it.** Rattle is the most complete public attempt so far at one pipeline from Rust-shaped source to proved machine code, and its documentation is unusually candid about what is trusted. It is also a snapshot: one commit, no maintenance promise, no package manager, one platform. Read it as a research result and a statement of direction, not as a toolchain to adopt.

**The useful idea to take now.** The crate layout separates what a reviewer must read (contracts and `specs/`) from what a machine checks (`proofs/`). That division of labour applies to agent-written code in any language: keep the specification small and human-owned, let the agent produce the bulk, and make the checker the gate. The parser episode is the matching warning: a proof is only as good as the specification, and a round-trip test would have caught what the proof did not.

**Feasibility for a project template on our stack.**

| Idea | Feasible today? | Why |
|---|---|---|
| A template that scaffolds a Rattle service | No | x86-64 Linux with AVX2 only; a four to six hour, 32 GiB bootstrap; Bazel monorepo assumption; no registry; no HTTP library; unmaintained. |
| A prebuilt toolchain image to experiment with | Possibly | Would need an x86-64 builder with 32 GiB. Whether the result runs under emulation on Apple Silicon is unknown and depends on AVX2 support in the emulator. |
| A small verified core called from Rust | No | FFI contracts are axioms and "a program that foreign code calls into needs `proved = False`" [3]. |
| Using the contract style as a convention in Rust code | Yes | No dependency on Rattle. Tools already in the corpus (Prusti, Kani and others in the formal verification appendix) fill the checker role. |

**What would change this assessment.** A second commit; a statement about maintenance; prebuilt binaries; a target other than x86-64 Linux; or a package story that does not require living inside the Rattle monorepo.

## Verification notes

- Read from a shallow clone of `anthropics/rattle` at `3237c1496bb7566637d2bacf51c67d8c984d4e56` on 2026-12-22. File counts are from `git ls-files`.
- Repository and organisation metadata are from the GitHub REST API on 2026-12-22 and will drift.
- Quotations were copied from the files named in Sources. Performance and proof-scale figures are the project's and were not reproduced.
- Hacker News comments by the commit author were retrieved through the Algolia API by author and story id. The account name matches the commit author's name; GitHub does not list that account as a public member of the organisation, which is common and proves nothing either way.
- No Rattle or AnTT code was compiled or checked by us. The code block in section 3 is copied from the README and is illustrative.
- A search of anthropic.com for an announcement was done through a research agent and found none; absence of a post is not confirmed beyond that search.

## Sources

Numbers match the order of the `sources:` list in the frontmatter. Repository links are pinned to commit `3237c14`.

1. Rattle, top-level README. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/README.md
2. Rattle compiler README (how it works, bootstrapping, limitations, building). https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md
3. "A guide to Rattle". https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/GUIDE.md
4. Threat model. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md
5. Threat model details. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL_DETAILS.md
6. `std` library README. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/library/std/README.md
7. AnTT README. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/antt/README.md
8. "A Verified zlib in Rattle". https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/examples/zlib/README.md
9. "First programs". https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/tests/first_programs/README.md
10. `AGENTS.md`. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/AGENTS.md
11. The single commit, "Initial release", 2026-12-17. https://github.com/anthropics/rattle/commit/3237c1496bb7566637d2bacf51c67d8c984d4e56
12. GitHub REST API, repository metadata, read 2026-12-22. https://api.github.com/repos/anthropics/rattle
13. GitHub REST API, organisation metadata, read 2026-12-22. https://api.github.com/orgs/anthropics
14. Hacker News, "Anthropic's Rattle Language", 2026-12-18. https://news.ycombinator.com/item?id=50953345
15. Hacker News comment by `sujayakar` on MIR and the front end, 2026-12-18. https://news.ycombinator.com/item?id=50956637
16. Hacker News comment by `sujayakar` on FFI and governance, 2026-12-18. https://news.ycombinator.com/item?id=50956103
17. Modestas Valauskas, "Three bugs in Anthropic's verified Rattle parser", 2026-12-19. https://modulovalue.com/blog/bugs-in-a-verified-parser/
18. Hacker News discussion of [17]. https://news.ycombinator.com/item?id=50958822
19. `std::thread` source. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/library/std/src/thread.rt
20. `NOTICE`. https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/NOTICE
