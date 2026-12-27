---
title: "Building a Real-Time Multiplayer Product with Agents: the Siegeframe Playbook"
category: process
languages: [rust, typescript, bash]
complexity: advanced
publish: false
use_cases:
  - "starting a real-time multiplayer game or any server-authoritative app that agents will build with one owner"
  - "writing an implementation plan that needs a proven process for records, verification, hand-offs and agent workers"
  - "designing browser checks that agents can run and trust, with their own servers, seeded scenes and no fixed sleeps"
  - "deciding how to group tests so daily work runs seconds of tests and a release runs everything once"
  - "sending each player only what they may see, and finding information leaks before players do"
  - "sizing how many sessions one server process can hold, from a load test instead of a guess"
summary: "What one project, Siegeframe (an isometric RTS: Astro client, Rust Actix server, in an mx stack, live on AWS), invented or learned in 283 commits over 23 days of agent-built work with one owner, with the game removed and the transferable parts kept. Covers the records that keep agents honest about what the owner decided (a rules file tagged Owner, Proposed, Built, Guessed, Measured; dated verbatim quotes in the agent rules; a fixed hand-off shape), verification an agent can run (page state hooks, checks on servers of their own, check-only settings for seed, army and speed, waits on state and game time, a watcher as ground truth, tests chosen by the files changed, a whole pass that stands until the code changes), a server-authoritative design (30 Hz steps, 10 Hz delta snapshots, interpolation without prediction, a pacer that drops ticks, one audience per seat built from sight, a leak test), many games in one process with a cap taken from a load test, the lab-page pattern for effects, hosting guard rails, rules for agent workers, the mistakes and what each changed, and a day-one starter list. The 3D asset pipeline is its own document."
provenance: researched
researched: 2026-12-27
sources:
  - Dev916/Siegeframe at 3ecc8c3 (2026-12-26), CLAUDE.md
  - Dev916/Siegeframe README.md ("How the netcode works", "Sprites", "Checks", "How many games a server holds")
  - Dev916/Siegeframe ASSETS.md
  - Dev916/Siegeframe HANDOFF.md and docs/handoffs/ (sessions 10 to 23)
  - Dev916/Siegeframe docs/rules.md, docs/story.md, docs/roadmap.md, docs/feedback-notes.md (structure only)
  - Dev916/Siegeframe docs/superpowers/plans/ (six plans, 13 to 17 December 2026)
  - Dev916/Siegeframe scripts/test.sh, scripts/test-groups.sh, scripts/checks.sh, make/test.mk
  - Dev916/Siegeframe docs/checks/ (run_check.sh, waits.mjs, play_through.mjs, computer_long_game.mjs, bandwidth_probe.mjs)
  - Dev916/Siegeframe tools/loadtest/loadtest.mjs
  - Dev916/Siegeframe apps/server/src (api/handlers/ws.rs, domain/services/room.rs, games.rs, runtimes.rs, cpu.rs, domain/models/world/sight.rs, mapgen.rs)
  - Dev916/Siegeframe apps/game/src/client (engine/net.ts, engine/snapshots.ts, game/fog.ts, game/iso.ts, main.ts)
  - Dev916/Siegeframe infra/aws/README.md, infra/aws/tf-prod.sh, infra/aws/terraform/
  - Dev916/Siegeframe git log (283 commits, 4 to 26 December 2026)
---

# Building a Real-Time Multiplayer Product with Agents: the Siegeframe Playbook

Siegeframe is an isometric real-time strategy game: a 2D canvas client in Astro, a Rust (Actix)
server that owns every game, in an `mx` Docker stack, live on AWS ECS Fargate. One owner and
coding agents built it in 283 commits between 4 and 26 December 2026.

This document leaves the game out. It records what the project worked out about building
software this way, in a form another project can start from. Each section says what the practice
is, why the project adopted it (usually an incident), and what to copy. File paths are in the
Siegeframe repository (`~/dev/dev916/Siegeframe`, `Dev916/Siegeframe`) unless they say otherwise.

The 3D art side has its own document: see `code-first-3d-asset-pipeline-blender-mcp.md`.

## How to use this

- **Starting a similar project:** go to "Day one: what to set up" at the end, then read the
  sections it points to.
- **Writing an implementation plan:** lift the records (section 1), the verification design
  (section 2) and the worker rules (section 7) into the plan as standing requirements. They do
  not depend on the product being a game.
- **Building anything server-authoritative** (a game, a collaborative editor, a live dashboard
  with private data): sections 3 and 4 are the design, with measured numbers.

## 1. Records: how the owner's word survives many sessions

An agent starts each session knowing nothing. The project's answer was to write down, in the
repository, what the owner decided, in the owner's words, and to make every other statement
carry a label saying how much it can be trusted.

### A rules file with a trust tag on every entry

`docs/rules.md` is the record of the product's rules. Every entry is tagged:

| Tag | Meaning |
|---|---|
| **Owner** | The owner said it. Quoted, dated, typos kept. |
| **Proposed** | An agent's suggestion, not yet agreed. |
| **Built** | In the code now. |
| **Guessed** | A value an agent chose because none was given. |
| **Measured** | A number that came from a run, with how it was measured. |
| **Verified** | Checked against the running product. |
| **Not seen** | Built, but nobody has looked at it. |

Conventions that made it work:

- Quotes are verbatim and dated. A paraphrase drifts; a quote does not.
- Open decisions are numbered (D1 to D10 in one plan) so the owner can answer them one by one.
- A decision that is settled is struck through under "Still to decide", not deleted.
- A rule the owner withdrew stays in the file, marked withdrawn, with the quote that withdrew it.
- The agent rules say: "Do not invent rules it does not have."
- A plan requires the rules entry to change in the same commit as the code.

The same shape is used for the story (`docs/story.md`), which also carries an "On hold" banner
telling agents not to build on it or ask the owner its open questions. A roadmap says at its top
that nothing in it is a rule.

**Copy this:** one decisions file per product, the seven tags, and the rule that an agent may add
**Proposed** and **Guessed** entries but never an **Owner** one.

### Dated quotes in the agent rules

`CLAUDE.md` states process rules with their source: "the owner, 6 December 2026: 'push every
session, i always want you to push for this'". When two rules conflict, the dated quote wins and
the reader can see how old it is. This settled a real conflict: tracker boilerplate said to push
every session while the owner's standing rule was not to commit unless asked. The agent raised
it, held to the owner's rule, and recorded the answer when it came.

### A fixed hand-off shape

Each session ends with a hand-off kept whole in `docs/handoffs/`, with the newest also at
`HANDOFF.md`. Every one has the same sections:

- Where the session stopped
- What was verified, and how
- Not seen
- What the owner still owes
- Known warts
- Things that cost time
- State outside this folder

"Not seen" and "Things that cost time" are the two that pay for themselves. The first stops the
next session from assuming something was looked at. The second is where environment traps are
recorded once instead of rediscovered. Hand-offs are kept as whole files because briefs kept
only in a scratch folder were lost when it was cleared. A hand-off tells its reader to "trust it
over assumptions, but check anything you are about to rely on."

### Asking the owner

- **Plain text, a few questions at a time.** Question dialogs sat open for hours and nothing was
  built meanwhile.
- **Propose, measure, show, then land.** A change with wide effects goes to the owner as a plan
  with pictures and measured costs, uncommitted until approved. One rule that "sounded small"
  was withdrawn once its consequences were shown.
- **Lab first.** A new look is built on a lab page, often as versions A, B and C, and "the game is
  not changed until the owner has chosen."
- **Look at a page the way the owner will use it.** A check-only address hid the menus, and the
  owner thought a button was broken.
- The owner's raw feedback is kept verbatim in a notes file, and each note becomes one issue.

## 2. Verification an agent can run and trust

The project's rule for its 3D assets applies to everything: the tool an agent worked in is not
the finish line. Work is done when the running product shows it and a check read the result.

### Pages that report their own state

Every page sets `window.__harness` once it has loaded what it needs. That is the readiness
signal for any script. The main page also assigns `window.__game` every frame: what is drawn and
where on screen, what is selected, the camera, frame time, latency, the server's state as the
page received it, and counters for each effect. Checks read state from there and click at
points taken from there.

This replaced fixed screen coordinates, which broke every time the layout moved, and it means a
check can assert on what the page was sent, not only on pixels.

A 15-line script (`shot_harness.mjs`, from the asset pipeline skill) screenshots any such page:
open, wait for `window.__harness`, optionally run a line of JavaScript, save a PNG, print the
harness object and any page errors as JSON.

### Checks on a server of their own

A page check is a Node script that drives a headless browser against the running page and
writes a JSON result with a `pass` block. Each one starts its own server process on its own
port and opens the page with `?server=<that server>`:

- The owner's running game is never touched or wiped.
- Checks run side by side, three lanes by default, each lane with its own port.
- The `?server=` override is honoured only in development builds.

`docs/checks/run_check.sh <check> <output folder> [settings]` frees the port, starts the server
with the settings, waits for its status endpoint, and runs the check.

### Settings that exist only for checks

The server takes environment settings that make a scene repeatable and fast. Any of them also
gives the server a default game that a page can join without a code:

| Setting | Effect |
|---|---|
| `SIEGEFRAME_SEED` | The same map every time |
| `SIEGEFRAME_MUSTER=1` | A check may ask for an army instead of building one |
| `SIEGEFRAME_SPEED` (1 to 60) | That many game steps for each tick of the clock |
| `SIEGEFRAME_CREDITS`, `SIEGEFRAME_MAP` | Starting money, map size |
| `SIEGEFRAME_FORFEIT`, `SIEGEFRAME_EMPTY` | Shorter timeouts, so a check can watch them expire |

Speed 20 plays 157 game minutes in 8. Before these existed, one drawing task took 100 minutes
because the agent waited for a base to be built at normal speed.

Production sets none of them. The agent rules say never to put one in production's
environment, because it would bring back the default game and its watchers.

**Copy this:** design the check-only switches (seed, pre-built state, time scale, short
timeouts) on the first day, and make production refuse or lack them.

### Wait for a state, not for a time

`docs/checks/waits.mjs` is shared by every check:

- `until(page, test, seconds)` polls the page's state about every 150 ms up to a bound.
- `need(...)` is for a state the check cannot continue without. When the bound runs out it
  prints the result so far with a plain `failed` message and stops. It does not record a null
  and carry on.
- `untilGame` and `needGame` bound a wait in **game time** (the server's elapsed seconds), with
  a generous wall-clock cap. A busy machine runs a fast server slower than asked, and a
  wall-clock bound would fail what the product did right.
- `gameSeconds(page, n)` waits for game time to pass, for asserting that something did **not**
  happen.
- `dice(seed)` gives repeatable random scenes. `Math.random()` made scenes that failed one run
  in several.
- Click helpers pick a point on the field away from any unit. A click once landed on a menu
  button instead.

### A watcher as ground truth

Players are sent only what they can see (section 3). A check that needs the truth opens a third
browser that watches and is sent everything, then compares: the second player sees none of the
first player's hidden units, and the watcher's positions agree with the first player's to a
measured gap. One long check listens to the watcher's raw WebSocket frames to time events by
server tick.

### Honest summaries

A crashed check was once counted as passing, because it reported zero false readings. The
summary now marks a check failed for any of:

- no result, or a result that is not its JSON
- a non-zero exit or a script error
- a `failed` message
- a page error
- "panicked" in its server's log
- any reading in its `pass` block that is not true

Readings outside `pass` that are false or null are counted and shown as information, because
some are false by design. Each script's header says which.

Two rules from the hand-offs:

- "A check that passes on less is not passing."
- See a new test fail on the old behaviour before trusting it. A first test once passed on the
  old code.

### Tests chosen by what changed

The owner's direction, quoted in the README: "daily code should be tested with relevant tests
only", "releases should run the full test suite to check for regressions".

```bash
make test                  # quick tests for the files changed: seconds
make test g=cpu long=1     # one group, with its long tests
make checks                # the page checks the changed files call for
make test since=pass       # everything changed since the last whole pass
make test-release          # everything
```

How it works (`scripts/test-groups.sh`):

- **Groups are the server's modules.** A `case` over changed paths maps each file to groups, and
  each group to test filters and page checks. Groups depend downwards: a change to the world
  model also runs the quick tests of everything that runs the world.
- **"Changed"** is `git diff HEAD` plus untracked files. On a clean tree it is the last commit.
- **Long tests are marked**, not separated: `#[ignore = "long: about N s; make test g=<group>
  long=1"]`. Plain `cargo test` skips them.
- **Printers are not tests.** A test that only prints something for a person to read is named
  `print_…`, ignored, and never run by `make test`.
- **Every release target runs `make test-release` first.**

### A whole pass stands until the code changes

The owner again: "if i ran a full test suite and don't do anything with the code again but do
another operation, aint no sense in running the full test suite again."

`make test-release` records its pass in the repository's own `.git` folder (a machine-local
file, never committed): a fingerprint, the commit and the time. The fingerprint is a hash over
git's tree hashes of the folders the tests run on (server source, page source, the checks, the
test scripts). It is empty when any of those has uncommitted changes, so no pass can be recorded
for a dirty tree.

Asked again with the fingerprint unchanged, `make test-release` says so and stops. A deploy, a
Terraform change, a docs edit and tracker work never call for a rerun. `force=1` overrides.

The agent rules add: say what was run and what was not.

### What it cost and saved

- 116 quick server tests run in about 3 seconds. One long test left unmarked took the suite from
  35 to 140 seconds.
- Run one at a time, the 32 page checks of a release took 93 minutes. Three lanes brought the
  whole release suite from over 100 minutes to about 34.
- For two days each worker ran only its nearest checks. The first whole run after that found a
  phone layout where the main button could not be tapped. The rule that followed: run the whole
  suite after every few pieces of work, not only at a release.
- Do not load the machine while page checks run. Compiling during a release run made checks
  fail. A git worktree with its own build folder lets other work continue.

## 3. A server that owns everything

The design follows an earlier project of the same owner (pongballz), adapted from one fast
object to many slow ones.

### Steps, snapshots and what goes on the wire

- One task per game owns its world. It steps 30 times a second and sends a snapshot on every
  third step, 10 a second, stamped with its tick and the server clock.
- Clients send orders. They never move anything themselves.
- Messages are JSON text over one WebSocket. Client messages are a tagged enum; an unknown type
  is ignored. A refusal is a `refused` message in words and is always the last message before
  the socket closes.
- **Snapshots carry only what changed.** Each audience has a record of what it was last sent. A
  snapshot lists the rows that differ and a `gone` list of ids. Positions are quantised to whole
  centimetres and headings to milliradians, so "did it change" is an exact comparison.
- A snapshot goes out every interval even when empty: it is the heartbeat that keeps client
  clocks in step.
- A slower `state` message (money, buildings, timers) is sent only when its text differs from
  the last one sent.
- A seat belongs to a player code kept in the browser, not to a connection, so a refresh
  returns to the same seat.

Measured with 100 units: 0.7 KB/s with everyone standing, 13 KB/s with half moving, 24 KB/s
with all moving. A whole game sends 12 KB/s early and 25 to 35 KB/s at its busiest.

### Interpolation, and no prediction

The client keeps a buffer of 32 snapshots and draws the world 200 ms in the past (two snapshot
intervals), interpolating positions and taking headings the short way round. Its clock advances
on the frame clock and is nudged 10 % toward the newest server time on each snapshot.

Outside the buffer it holds still: "a stall freezes units rather than guessing." For slow units
ordered by clicks, the 200 ms is not felt, and the client stays simple.

### The pacer: drop ticks, never burst

When the server falls behind its clock it lets the missed ticks go. It does not run them in a
burst to catch up. Players see a short stall, never a jump.

A fast server (the checks') counts the game time it owes and runs up to three ticks at once,
carries at most three more, and lets the rest go, counting them. The status endpoint reports
steps run, steps dropped, and game seconds per clock second. A long check reads those and marks
its own result `ranSlow` when more than a tenth of the steps were dropped, because it then
watched fewer game minutes than it asked for.

### Each player is sent only what they can see

This is the rule the project spent the most review effort on. The page's fog is drawing only.
Nothing hidden is in the page at all.

- The server builds one **audience** per seat, plus one for watchers. Each audience has its own
  sight, its own record of what it was sent, and its own memory of things last seen.
- Every snapshot and every state message is built per audience from that audience's sight.
- A unit that leaves sight is listed in `gone`, exactly as a destroyed one is.
- Events are filtered per audience, field by field. A projectile's origin is told only to those
  who see the origin; its target only to those who see the target.
- **Orders are checked against sight.** An order to attack something the player cannot see is
  dropped. The code comment gives the reason: "ids are easy to guess, and the walk there would
  give the place away."
- The computer opponent uses the same sight function as a person. It is not told where the
  enemy is.

Leaks found, almost all by review after the feature worked:

| Leak | Where it was |
|---|---|
| An effect's event sent to everyone | A melee attack, then four separate fields of a missile barrage |
| A unit's aim target | In the unit's row, visible when the target was not |
| Refusal messages | "You cannot build there" revealed an unseen enemy building |
| The join message | Carried building footprints the player had not seen |
| The public status endpoint | Bytes sent and step cost told a player what the other side was doing |
| Matchmaking | A seat could be held without being taken |

Two techniques came out of it:

- **The leak test.** Build two worlds that differ only in something the player cannot see. Every
  message that player receives, and every answer to every order they send, must be identical in
  both.
- **Treat every channel as a channel.** Refusals, timings, counts, status pages and error text
  all carry information. The public status endpoint now reports only coarse counts, with load
  rounded to a tenth.

**Copy this** for any product where users must not see each other's data in a shared session:
per-recipient views built on the server, the client never trusted to hide, orders validated
against the sender's view, and the two-worlds test.

## 4. Many sessions in one process, sized by measurement

### Rooms, threads and codes

- One server process holds many games. Each is a room with its own world, seed and seats.
- **One room thread per core of CPU the process may use**, each a single-threaded async runtime.
  A room runs on one thread from start to end, so a slow room holds up only its neighbours on
  that thread. A new room goes to the thread with the fewest rooms.
- The CPU count comes from a setting if given, else the container's cgroup limit, else the
  machine. **On Fargate the setting is required**: the task's limit is not visible to the
  container.
- Anything long and one-off (making a map) runs off the room threads.
- What crosses threads is channels and small reports. No lock is held across an await.
- A game is known by a code of 6 characters from an alphabet of 31 (no 0, O, 1, I or L):
  887,503,681 codes, drawn by rejection sampling so none is favoured.

### Lifetimes and limits

Every room ends by one of: a player gone 30 s (forfeit), nobody connected for 60 s, never
started in 15 minutes, 5 minutes after a win, or 30 minutes without an order.

Per address: 10 new games a minute, 3 live rooms, 20 quick-match requests a minute, and a
lockout after 20 wrong codes in a minute. The client address is the **last** entry of
`X-Forwarded-For`, which the load balancer appends; anything before it is the client's own
claim. The code comment is exact about the limit of this: it is right only behind exactly one
proxy.

### Two status endpoints

- **Public:** counts of games, how many are playing and waiting, the cap, and load to a tenth.
  Nothing measured.
- **Operator:** behind a bearer token compared in constant time and never logged; without the
  token configured it answers 404. It carries everything measured: pace, steps dropped, tick
  cost mean and worst, bytes per second, threads, memory and CPU.

### The cap comes from a load test

`tools/loadtest/loadtest.mjs` starts the production image in Docker with the CPU and memory
limits of the real task, then adds games in steps. Each game is two computer players at war, so
it is as busy as a real one. Each names its own address so the per-address limits do not stop
it. At each level it reads the operator status every 5 seconds.

A level is **slow** when either:

- any game let go more than 2 % of the steps it owed over the last minute, or
- the 99th percentile gap between snapshots at the client passed 150 ms (they are 100 ms apart)
  while the harness's own lag stayed under 50 ms.

It always removes its server, on Ctrl-C too.

| CPU given | Games held without slowing |
|---|---|
| 0.5 core | 51 to 54 |
| 1 core | 85 to 95 |
| 2 cores | 240 |
| 4 cores | 275 |

The cap in the code is 85 games per core times a margin of 0.35: 14, 29 or 59 games. Memory is
3.4 to 5 MB a game. One game costs about 1 % of a core early and 3 % at its busiest.

What the measurement showed that a guess would not: the limit is not average CPU. It is spikes
in single steps (route finding for many units at once, 25 to 130 ms), which make a game drop
steps long before the CPU is busy. So scale out on CPU over 60 % or on games against the cap
over 0.8, and note that an 85 % CPU alarm fires after games are already slow.

The numbers were measured in Docker on a laptop, not on Fargate itself. The repository says so.

### A performance finding worth repeating

Each world step cost 4 to 19 ms, with worst steps of 200 to 400 ms. The first explanation
(copying a grid) was wrong. Profiling with the OS sampler showed route finding running failed
searches over the whole map: 220,000 cells and 30 ms each. After the fix a failed search cost
under 0.06 ms and a step 0.34 to 0.46 ms.

Two habits came from it:

- "Measure, then say." A cause stated without a profile was wrong.
- **Bound cost in tests without a clock.** The route finder counts the cells it searches, and a
  test asserts the count. It cannot flake on a slow machine.

## 5. The client: one page for players, lab pages for building

- **The player's page loads the least it can.** It is a 2D canvas and must not import the 3D
  library or load a model. 3D exists only on tool pages. The library was once found loading on
  the game page; a reading in the check output showed it and nobody had read it.
- **Assets load when first needed.** A sprite sheet is fetched when a unit of that kind first
  comes on screen. A building has four baked views and only the view in use is downloaded.
  Larger sheets load only on wide screens with a fine pointer.
- **One projection object.** Everything that puts a map point on screen or a screen point on
  the map goes through one class that also holds the camera's turn. Nothing projects by hand.
  The server never hears of the camera.
- **The production image ships only what the player's page loads.** Anything new from another
  folder has to be added to the image by name.

### The lab page

`/fx` is a page that shows every visual effect looping beside the sprites it applies to, with
query parameters to pick one station, zoom, switch day and night, and turn the camera. Two
hooks make it a test bench:

- `?manual=1` with `window.__advance(seconds)` steps an effect by hand, so a check can take a
  picture at an exact moment.
- A cost probe per effect (`window.__burnCost()` and the like) reports what ten of them at once
  cost in frame time.

The same idea is used for menus (`/menu`) and terrain (`/terrain`). The owner chooses on the
lab page; only then does the product change.

When measuring frame rate, a headless browser in software rendering runs at about 26 frames a
second whatever the page does. Use the machine's GPU (`--use-angle=metal --enable-gpu` on a Mac)
or the number means nothing.

## 6. Hosting with guard rails

Production is two ECS Fargate services behind one load balancer: a static page served by nginx,
and the game server. There is no state store: games live in memory.

- **A wrapper for every dangerous tool.** `infra/aws/tf-prod.sh` is the only way Terraform runs.
  It refuses if an emulator endpoint is set, forces the right AWS profile, and passes the DNS
  provider's token only as an environment variable, never into a variables file or state. The
  provider is pinned to the one allowed account.
- **Deploy only when the owner asks**, and say what a deploy costs: the game service runs one
  task with minimum healthy 0 %, so a deploy ends every game being played. The agent rules say to
  ask first if someone may be playing.
- **The load balancer's idle timeout is one hour**, so a player who is thinking is not cut off.
- **Deletion protection is on**; destroying or shrinking production needs the owner's say.
- **The page's build fails** if the API address is not set. A silent default would ship a page
  that talks to nothing.
- Cost is about 45 USD a month, of which the load balancer is about 17.

Incidents recorded:

- The first production image did not start: a minimal base image with a binary that needed a
  dynamic loader. The local stack had never run that image.
- A local build target stopped fitting its build context and nobody noticed until the deploy.
- Alarms exist and have no subscriber.

## 7. Working with agent workers

The session that talks to the owner often hands pieces to worker agents. What the project
learned:

**Limits**

- Three or four heavy workers at most. Ten Blender workers took the machine's load over 300 and
  it ran out of memory and restarted.
- Tasks that touch the same file run one at a time. The world model was one large file, so
  server tasks queued. It was later split by subject "so that two changes rarely touch the same
  file."

**Briefs**

- Name the exact thing by its id. A worker told about a unit's sword found the unit had none.
- State the acceptance bar as a comparison that can be made. "Closer, but not a match" was
  being reported as done; the rule became that it is rejected.

**Commits**

- "Commit only your own files, each by name; never `git add -A`."
- Workers do not push. The session pushes once at its end.

**What a worker's report is worth**

- A "completed" notice only means the worker stopped. Only its result block is the result.
- A worker's last change can come after its own test run. The session's own run is what proves
  the whole.
- Say what is done, not what is in progress: "I am reading for the plan" was reported when
  little had been read.
- A worker resumed from an old transcript answers as if it were the session that owns the
  work. Check who is speaking.
- Where an automatic review of each commit exists, read it after every server commit. When none
  arrived, a separate reader was asked.

## 8. Mistakes, and what each changed

| What happened | What changed |
|---|---|
| A crashed check was counted as passing | Any missing result, error, panic or untrue `pass` reading fails the run |
| Checks clicked fixed coordinates and broke with the layout | Click points come from the page's own state |
| A scene failed one run in several | Seeded dice for every scene; read the check's own server log before blaming load |
| A map change was blamed for failures without proof | "The map changed" is never accepted without proof; a new map feature is laid last, with its own random stream, and pinned across 450 maps so other seeds do not move |
| Saving a client file reloaded every open page and three full runs were thrown away | A frozen copy of the page for checks |
| A shell loop that relied on word splitting ran nothing and reported done | Loops are written for the shell in use; the count of what ran is printed |
| A test gave unlimited money and the computer player filled the disk | A test of an automated player must stop it making things without end |
| A new rule accepted no valid spot on one of the two reference maps | Every rule is measured on both reference maps before it lands |
| The 3D library loaded on the player's page | The check output's download list is read, not only its pass block |
| An artist's kit followed another game's files | "Do not use risky art directly, may reference." Shapes are built from scratch |
| The owner's notes swapped two unit names | Briefs name things by id, and the mismatch is raised |
| A stale Docker link cache broke the server build, five sessions running | The fix (`cargo clean -p server`) is in every hand-off's "Things that cost time" |
| Another tool's install removed the shared headless browser | Recorded; the browser's path can be overridden |
| The scratch folder was cleared mid-session | Anything worth keeping goes in the repository |

## 9. Numbers

| What | Value |
|---|---|
| Commits, days | 283 in 23 (4 to 26 December 2026) |
| Server tests | 73 at the start of the record, 505 at the end |
| Quick server tests | 116 in about 3 s |
| Page checks | 11, then 32 |
| Release suite | over 100 minutes one at a time; about 34 in three lanes |
| Step rate, snapshot rate | 30 a second, 10 a second |
| Interpolation delay | 200 ms |
| Bandwidth, 100 units | 0.7, 13, 24 KB/s (still, half moving, all moving) |
| World step, busiest minutes | 4 to 19 ms before profiling; 0.34 to 0.46 ms after |
| Fast server | 157 game minutes in 8 at speed 20 |
| Phone screen (emulated) | 60 frames a second with 87 to 100 units, 3.6 ms a frame |
| Games per core | 85 to 95 measured; cap 29 |
| Memory per game | 3.4 to 5 MB |
| Hosting | about 45 USD a month |
| Player page image | 34 MB |

## 10. Known weaknesses

Recorded by the project itself, and worth knowing before copying it:

- No whole test pass is on record for the last commits.
- It has never been tried on a real phone, only an emulated one.
- Every deploy of the game server ends live games.
- Page checks are fragile when the machine is busy. One check takes 11 to 15 minutes and nobody
  has found out why.
- Many values are still tagged **Guessed**, and "What the owner still owes" carries over from
  one hand-off to the next.
- Rebuilding a sprite does not give the same pixels twice (an unseeded texture bake).
- Two agent rule files disagree: one was updated for a tracker move and a new asset tier, and
  the other was not. Keep one source and generate or link the other.
- The page checks import the headless browser from an absolute path in one person's home
  directory.

## Day one: what to set up

In this order. Each line points at the section that explains it.

1. **A decisions file** with the trust tags, and the rule that agents never write an Owner
   entry (section 1).
2. **Agent rules** that quote the owner with dates, and a hand-off template with "Not seen" and
   "Things that cost time" (section 1).
3. **A readiness signal and a state object on every page** (`window.__harness`, and the
   product's equivalent of `window.__game`), and a screenshot script that waits for the signal
   (section 2).
4. **Check-only server settings**: a seed, pre-built state, a time scale, short timeouts. Decide
   now that production never sets them (section 2).
5. **A check runner** that gives each check its own server and port, a shared waits module that
   polls state with bounds, and a summary that fails on anything missing (section 2).
6. **Test groups by changed file**, long tests marked, printers named, and the pass fingerprint
   (section 2).
7. **Per-recipient views on the server** if users must not see each other's data, with the
   two-worlds leak test written before the second feature (section 3).
8. **A public status endpoint that leaks nothing and an operator one behind a token** (section
   4).
9. **A lab page** for anything visual, with manual stepping and a cost probe (section 5).
10. **A load harness** against the production image with the real limits, before choosing a
    task size or a cap (section 4).
11. **Wrappers** for Terraform and deploys, and the sentence in the agent rules that says what
    a deploy interrupts (section 6).
12. **Worker rules**: how many at once, commit by file name, no pushing, and what counts as
    done (section 7).

In an `mx` project, items 3 to 6 fit the stack directly: each service runs behind the router on
a `.localhost` name, `make` targets wrap the scripts, and a check's server is one more process
on a port of its own.

## Related

- `code-first-3d-asset-pipeline-blender-mcp.md`: how the project's art is built by script,
  verified in the engine and baked to sprites, with the Blender MCP and the skill it uses.
- `mx-app-playbook.md`: the `mx` stack the project runs in.

## Sources

All in `Dev916/Siegeframe` at commit `3ecc8c3` (26 December 2026), read on 27 December 2026:

1. `CLAUDE.md`: working rules, hosting, assets, issue tracking.
2. `README.md`: "How the netcode works", "Sprites", "Checks", "How many games a server holds".
3. `ASSETS.md`.
4. `HANDOFF.md` and `docs/handoffs/2026-12-06-session-10.md` to `2026-12-22-session-23.md`.
5. `docs/rules.md`, `docs/story.md`, `docs/roadmap.md`, `docs/feedback-notes.md`, for their
   structure and conventions only.
6. `docs/superpowers/plans/`, six plans dated 13 to 17 December 2026.
7. `scripts/test.sh`, `scripts/test-groups.sh`, `scripts/checks.sh`, `make/test.mk`.
8. `docs/checks/run_check.sh`, `waits.mjs`, `play_through.mjs`, `computer_long_game.mjs`,
   `bandwidth_probe.mjs`.
9. `tools/loadtest/loadtest.mjs`.
10. `apps/server/src/api/handlers/ws.rs`, `domain/services/room.rs`, `games.rs`, `runtimes.rs`,
    `cpu.rs`, `domain/models/world/sight.rs`, `mapgen.rs`.
11. `apps/game/src/client/engine/net.ts`, `engine/snapshots.ts`, `game/fog.ts`, `game/iso.ts`,
    `main.ts`.
12. `infra/aws/README.md`, `infra/aws/tf-prod.sh`, `infra/aws/terraform/`.
13. `git log`, all 283 commits.

## Verification notes

- Read directly for this document: `CLAUDE.md`, `ASSETS.md`, the README sections named above,
  `scripts/test-groups.sh`, `docs/checks/waits.mjs`, and the art scripts.
- Read by two research passes and reported with file and line references: the hand-offs, plans
  and commit history; and the server, check, load-test and infrastructure code. Their findings
  were not each re-opened line by line.
- The load-test figures are the repository's own, measured in Docker on a laptop.
- Two places where the repository's documents disagree with its code were found and are not
  relied on here: the task sizes in the cost line of `infra/aws/README.md`, and a header comment
  that still says the server holds one game.
- Nothing was run against the live service.
