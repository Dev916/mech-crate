---
title: "MCP Tasks for Long-Running Tool Calls: the 2026-07-28 Extension, Who Supports It, and the Fallback You Still Need"
category: api-design
languages: [typescript, rust, csharp, python]
complexity: advanced
use_cases:
  - deciding whether an MCP server should return tasks for slow tool calls or keep a start-and-poll tool pair
  - migrating a server from the experimental 2025-11-25 tasks API to the io.modelcontextprotocol/tasks extension
  - choosing where task state lives behind a load balancer now that MCP has no sessions
  - setting ttlMs, pollIntervalMs, result retention and cancellation behaviour that real hosts honour
  - checking which SDKs and hosts implement tasks before depending on them
summary: "State of MCP Tasks as of 2026-12-28: the redesign informally called Tasks V2 shipped as SEP-2663, the io.modelcontextprotocol/tasks extension (schema 2026-07-28), and is not wire-compatible with the experimental 2025-11-25 tasks. The server alone decides per tools/call whether to answer with a task; clients poll tasks/get, answer input with tasks/update, and cancel with tasks/cancel. Released support is uneven (C# and Rust since July, TypeScript since 2.6.0 in December, Python, Go, Java and Kotlin not yet; Claude and Claude Code drive it, ChatGPT, Cursor and VS Code Copilot are not listed), so every server still needs a non-task path."
provenance: researched
researched: 2026-12-28
sources:
  - https://github.com/modelcontextprotocol/ext-tasks/blob/main/specification/2026-07-28/tasks.md
  - https://modelcontextprotocol.io/seps/2663-tasks-extension
  - https://modelcontextprotocol.io/specification/2026-07-28/changelog
  - https://blog.modelcontextprotocol.io/posts/2026-07-28/
  - https://modelcontextprotocol.io/specification/2026-07-28/basic/patterns/mrtr
  - https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/tasks
  - https://code.claude.com/docs/en/mcp
  - https://claude.com/resources/articles/skills-over-mcp-tasks-and-more
  - https://modelcontextprotocol.io/extensions/client-matrix
  - https://modelcontextprotocol.io/development/roadmap
  - https://github.com/modelcontextprotocol/ext-tasks
  - https://github.com/modelcontextprotocol/typescript-sdk/releases/tag/v2.6.0
  - https://github.com/modelcontextprotocol/python-sdk/issues/2806
  - https://github.com/modelcontextprotocol/rust-sdk/releases
  - https://github.com/modelcontextprotocol/csharp-sdk/releases
  - https://github.com/modelcontextprotocol/go-sdk/issues/1559
  - https://github.com/modelcontextprotocol/java-sdk/issues/1013
  - https://github.com/modelcontextprotocol/kotlin-sdk/issues/817
  - https://kinlab.ai/engineering/how-long-mcp-clients-wait-for-a-tool-call
  - https://www.startuphub.ai/ai-news/artificial-intelligence/2026/mcp-tasks-why-agents-aren-t-supporting-them
  - https://news.ycombinator.com/item?id=49088058
---

# MCP Tasks for Long-Running Tool Calls

State of practice as of 2026-12-28. Inline `[n]` cites key to `sources` in order. The wire rules in sections 2 to 4 were read from the extension specification [1] and SEP-2663 [2] directly; SDK versions and dates come from each repository's release data; host behaviour comes from vendor documentation where it exists and is marked where it does not. JSON is adapted from the specification's examples and is illustrative.

This doc answers a backlog watch item: "MCP Tasks V2 wire protocol: re-check when the redesign lands in released SDKs". It has landed, partially.

## 1. What changed, in one screen

- **The redesign shipped.** The experimental tasks feature of the 2025-11-25 specification [6] was removed from the core in the 2026-07-28 revision and replaced by an official extension, `io.modelcontextprotocol/tasks`, with poll-based `tasks/get`, a new `tasks/update`, and no `tasks/list` [3][4]. The design is SEP-2663, status Final, created 2026-04-27, written by Luca Chang and Caitie McCaffrey for the Agents Working Group [2].
- **"Tasks V2" is an informal name.** The official identifiers are the extension id and a dated schema: `2026-07-28` is the stable version and `draft` is in development [11].
- **The two generations do not interoperate.** SEP-2663: the 2025-11-25 experimental feature "is **not wire-compatible** with this extension" [2].
- **It is still an extension.** The roadmap lists continued work on SEP-2663 toward eventual inclusion in the core protocol, with no date; the next specification revision is targeted for 2027-03-30 [10].
- **2026-07-28 is also the stateless revision.** The `initialize` handshake and `Mcp-Session-Id` are gone and every request is self-contained [3][4], which is why task state placement (section 5) is now the server author's problem.

### Why the first design was replaced

SEP-2663 gives four reasons [2]:

1. **The handshake was fragile.** Support was expressed three ways at once: a method-level capability, a per-tool `execution.taskSupport` field, and a per-request `task` parameter from the client.
2. **`tasks/result` was "a blocking trap".** A client that saw `input_required` had to call `tasks/result` early so the server had a stream to send elicitation or sampling requests over, and the call then blocked until the whole operation finished.
3. **`tasks/list` scoping could not be defined.** Tasks need an authorization context to be listed safely, and the protocol has none to offer once sessions are removed.
4. **Client-hosted tasks became inexpressible** after SEP-2260 required every server request to be tied to a client request.

A widely repeated summary says the first wire protocol was "too involved" for clients to adopt. That phrasing was not found in any maintainer source; it traces to secondary write-ups of a conference talk [20]. The four reasons above are the documented ones.

## 2. The wire protocol

### Negotiation

- The client declares the extension on **every** request, under `params._meta["io.modelcontextprotocol/clientCapabilities"].extensions`, as `"io.modelcontextprotocol/tasks": {}`. The empty object means support; no settings are defined [1].
- "The server is the sole decider; clients do not signal task preference on the request itself." A server that has negotiated the extension MAY answer any supported request with a task, per request [1].
- A server "**MUST NOT** return `CreateTaskResult` to a client that did not include the extension capability on its request, regardless of prior declarations" [1].
- If the server cannot serve the request without a task, it MUST return error `-32021` (Missing Required Client Capability) naming the extension [1].
- The only task-eligible request is `tools/call` [1].

### Create, poll, finish

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call",
 "params":{"name":"export_report","arguments":{},
  "_meta":{"io.modelcontextprotocol/clientCapabilities":
    {"extensions":{"io.modelcontextprotocol/tasks":{}}}}}}

{"jsonrpc":"2.0","id":2,
 "result":{"resultType":"task",
  "taskId":"786512e2-9e0d-44bd-8f29-789f320fe840",
  "status":"working",
  "createdAt":"2026-12-28T10:30:00Z","lastUpdatedAt":"2026-12-28T10:30:00Z",
  "ttlMs":3600000,"pollIntervalMs":5000}}

{"jsonrpc":"2.0","id":3,"method":"tasks/get",
 "params":{"taskId":"786512e2-9e0d-44bd-8f29-789f320fe840"}}

{"jsonrpc":"2.0","id":3,
 "result":{"resultType":"complete",
  "taskId":"786512e2-9e0d-44bd-8f29-789f320fe840",
  "status":"completed",
  "createdAt":"2026-12-28T10:30:00Z","lastUpdatedAt":"2026-12-28T10:41:00Z",
  "ttlMs":3600000,"pollIntervalMs":5000,
  "result":{"content":[{"type":"text","text":"Report written."}],"isError":false}}}
```

Rules that govern that exchange, all from [1]:

| Topic | Rule |
|---|---|
| Durability | The server MUST NOT return the task until it is durably created, "until a `tasks/get` for the returned `taskId` would resolve"; in an eventually consistent store it MUST wait for consistency first |
| Statuses | `working`, `input_required`, `completed`, `cancelled`, `failed` |
| Result delivery | There is no separate fetch call. `tasks/get` carries `result` when completed, the error when failed, and `inputRequests` when input is required; its own `resultType` is always `"complete"` |
| Tool errors | A tool result with `isError: true` is `completed`, not `failed`. `failed` is reserved for protocol-level errors |
| Polling | Clients SHOULD respect `pollIntervalMs`, which MAY change during the task; servers MAY rate-limit faster polling. Clients SHOULD persist task ids so polling can resume after a restart |
| TTL | `ttlMs` is a number or `null`. After `createdAt` plus `ttlMs` the server MAY mark the task `failed` and later delete it; the value MAY change |
| Unknown task | An invalid, nonexistent or purged `taskId` is `-32602`. Servers "are not required to retain tasks indefinitely" |
| HTTP routing | On Streamable HTTP the client MUST set the `Mcp-Name` header to the `taskId` on `tasks/get`, `tasks/update` and `tasks/cancel`, so intermediaries can route to the instance that holds the state |
| Progress | `notifications/progress` and `notifications/message` "are not supported on tasks in general in this specification". Put progress text in `statusMessage` |
| Cancellation | `tasks/cancel` signals intent; `notifications/cancelled` MUST NOT be used for tasks |

### Input in the middle of a task

Outside tasks, the 2026-07-28 revision replaced server-initiated elicitation, sampling and roots requests with Multi Round-Trip Requests: the server returns `resultType: "input_required"` with `inputRequests`, and the client retries the original request with `inputResponses` [4][5].

Inside a task there is no retry. The task moves to `input_required`, `tasks/get` returns every outstanding request in `inputRequests`, and the client answers through `inputResponses` on one or more `tasks/update` calls [1].

An optional push channel exists (`notifications/tasks` over `subscriptions/listen`) [1], but see section 6 before relying on it.

## 3. Migrating from the 2025-11-25 experimental tasks

Differences, from comparing [6] with [1] and the SEP's migration notes [2]:

| Aspect | Experimental (2025-11-25) | Extension (2026-07-28) |
|---|---|---|
| Field names | `ttl`, `pollInterval` | `ttlMs`, `pollIntervalMs` |
| Opt-in | Client sends a `task` parameter; tools declare `execution.taskSupport` | Server decides per request; client only declares the extension |
| Fetching the result | `tasks/result` (blocking) | Inlined in `tasks/get` |
| `tasks/list` | Present | Removed |
| Tool result with `isError: true` | `failed` | `completed` |
| Mid-task input | Side channel on the `tasks/result` stream | `inputRequests` on `tasks/get`, answered with `tasks/update` |
| Progress notifications | Supported | Not supported; use `statusMessage` |
| Status notification | `notifications/tasks/status` | `notifications/tasks` |

A server that must serve both generations dispatches on the negotiated protocol version and on whether the client declared the extension [2]. Never returning a task remains compliant: the extension is a MAY for servers [1].

The extension is still moving. As of this writing the `ext-tasks` repository has open pull requests against the draft schema that would add a `taskSupport` hint back onto tools, let the create result carry an immediate result or input request, and add related-task ids [11]. None is in the stable schema.

## 4. Who implements it

### SDKs (latest release as of 2026-12-28)

| SDK | Latest release | Tasks extension | Note |
|---|---|---|---|
| C# | v2.5.0, 2026-12-18 | Server and client since 2.0.0 (2026-07-28) [15] | Experimental API removed, no compatibility layer |
| Rust (`rmcp`) | 3.17.0, 2026-12-22 | Server and client since 3.0.0 (2026-07-28) [14] | Reference task store is in memory |
| TypeScript | v2.6.0, 2026-12-17 | Added in 2.6.0, marked experimental [12] | The 1.x line keeps the experimental 2025-11-25 API |
| Python | v2.4.1, 2026-12-21 | Not in a release; tracking issue open [13] | |
| Go | v1.9.1, 2026-12-07 | First-class support not confirmed; an issue for task notifications on `subscriptions/listen` is open [16] | |
| Java | v2.2.1, 2026-12-10 | Not supported [17] | |
| Kotlin | 0.17.0, 2026-12-22 | Not on the 2026-07-28 revision [18] | |

Release tags and dates were read from each repository's latest release; the C#, Rust, Go, Java and Kotlin support notes come from the web research pass and were not each re-opened.

### Hosts

- **Claude Code** drives the extension from v2.1.304, on servers connected at protocol revision 2026-07-28. It sends `tasks/get`, `tasks/update` and `tasks/cancel`; `tasks/result`, `tasks/list` and `notifications/tasks` are "Not used, so put the outcome in your `tasks/get` responses" [7].
- **Claude (web) and Claude Code**: Anthropic announced Tasks as generally available on Pro, Max and Ultra plans on 2026-11-24, rolling out to Team and Enterprise, and named ZoomInfo as a server using them [8].
- **Everything else**: the community-maintained client matrix ticks Tasks for a handful of other hosts and tools (Kiro, Glean, the MCP Inspector among them) and does not tick ChatGPT, Cursor, VS Code Copilot or Claude Desktop [9]. Gemini CLI and Codex are not listed, and the research pass found no evidence of support in either. Treat the matrix as self-reported.

### What Claude Code actually does with a task [7]

| Behaviour | Value |
|---|---|
| Poll interval | Clamped to 250 to 30000 ms outside the cloud; 2000 ms when absent or `null`. In the cloud, 1000 to 30000 ms, slowing as the task ages |
| `ttlMs` | "Claude Code doesn't drop a task because its `ttlMs` has passed"; send longest run time plus retention, or `null` |
| Result retention | "Keep a finished task's result for at least an hour, and longer if you can" |
| Input | Keys beyond 16 per task are ignored |
| Cancel | Sent when Claude or the person stops the task; **not sent on exit**, so a remote server's task keeps running |

## 5. Server-side design consequences

**State lives with the server, and there are no sessions to hang it on.** The specification gives intermediaries the `Mcp-Name` header to route a task's requests to the instance holding its state [1]. The SDK reference stores are in memory (reported for TypeScript, C# and Rust by the research pass), so a multi-replica deployment needs either routing on that header or a shared store.

**Authorization is per request.** Task ids MAY act as bearer tokens and MUST have enough entropy that a third party cannot guess them; servers MUST authenticate and authorize every task request; the removal of `tasks/list` is presented as a security improvement because a badly scoped list can no longer leak other callers' task ids [1].

**Resource limits are yours to set.** The extension says only that servers MAY rate-limit polling and need not keep tasks forever [1]. Concurrency caps, a maximum TTL and orphan cleanup are not specified.

**A lost task id is a lost task.** With no list method a client cannot rediscover tasks; the specification's answer is that clients SHOULD persist ids [1].

**Cancellation is cooperative and may never arrive.** `tasks/cancel` signals intent [1], and the main host that supports tasks does not send it on exit [7].

## 6. What a host does when it has no tasks

A client that does not declare the extension must get a plain result or `-32021` [1], so the blocking path is not optional. How long it may block depends on the host:

| Host | Limit | Evidence |
|---|---|---|
| Claude Code | A main-conversation MCP call past two minutes moves to a background task (`CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS`). A call with no response or progress fails after 30 minutes on stdio and five minutes on HTTP. `MCP_TOOL_TIMEOUT` unset is about 28 hours | Vendor docs [7] |
| Codex | 300 s wall clock; progress notifications do not extend it | One third-party measurement [19] |
| Gemini CLI | 600 s default; progress notifications do not extend it | One third-party measurement [19] |
| ChatGPT, Cursor CLI, Claude Desktop remote connectors | Roughly 60 s, 60 s and 4 minutes | Forum reports quoted in [19], not measured |

The rows below Claude Code rest on a single secondary source and should be re-measured before a design depends on them.

Open problems reported in the extension's issue tracker by the research pass, not individually re-opened [11]: a client that relies only on notifications can miss a status change across a `subscriptions/listen` reconnect; `ttlMs` governs retention and not when work stops; and one client library reported a lost `tasks/get` as a failed task while the work was still running, which invites a duplicate run on retry. No security advisory or production postmortem specific to tasks was found.

Practitioner discussion on Hacker News at the time of the 2026-07-28 release [21] is the discovery source for this topic; nothing in this doc rests on comment claims.

## Synthesis (inferred)

Everything in this section is this library's own reading of the evidence above.

**Build on the extension now if** the server is written in C#, Rust or TypeScript 2.6 or later and its users are on Claude or Claude Code. Pin the TypeScript minor version while the API is marked experimental. **Wait if** the server is on Python, Go, Java or Kotlin: implementing `tasks/*` by hand works but will be redone when the SDK ships. **Build nothing new on the 2025-11-25 API.**

**Ship two front doors onto one job store.** Because the specification forbids returning a task to a client that did not ask, and most hosts do not ask, the practical design is:

1. One durable job table keyed by an unguessable id and bound to the authenticated principal.
2. The task path: `tools/call` returns a task whose `taskId` is the job id.
3. The fallback path, chosen per request when the extension is not declared: if the job fits under the tightest host limit (design for about 60 seconds, and do not count on progress notifications extending it), block and return. Otherwise expose a `start_x` tool that returns the job id as a handle and a `get_x_status` tool that reads the same row. This matches the handle guidance already in `mcp-server-tool-design.md` (State row of the checklist) and maps one-to-one onto the task store.

**Operating defaults that follow from section 4:**

- Keep finished results at least an hour.
- Set `pollIntervalMs` between 10 and 30 seconds for jobs longer than a minute; values above 30000 are followed as sent in Claude's cloud and only delay the result.
- Report progress in `statusMessage`.
- Make the job idempotent on its inputs, because a client that loses a poll may call the tool again.
- Enforce your own per-principal concurrency cap and maximum lifetime, and reap jobs yourself; assume `tasks/cancel` never comes.
- Do not depend on `notifications/tasks`.

**For this repository's own servers:** `mx-mcp` is a stdio server whose slow tools (builds, ingests) run under Claude Code's 30-minute stdio idle limit and its two-minute auto-backgrounding, so tasks buy little today. The case for adopting them is a remote HTTP server with jobs longer than five minutes. Re-check when the Python SDK implements SEP-2663 and when a second major host (ChatGPT, Cursor or VS Code Copilot) is ticked in the client matrix; either would change the "fallback first" ordering above.
