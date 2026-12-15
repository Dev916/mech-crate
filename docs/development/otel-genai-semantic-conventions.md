---
title: "OpenTelemetry GenAI Semantic Conventions in Practice: Building LLM and Agent Telemetry on a Convention That Is Still Moving"
category: infra
languages: [yaml, python]
complexity: intermediate
use_cases:
  - "deciding whether to build LLM or agent telemetry on the OTel gen_ai.* names now or wait for a stable release"
  - "choosing which gen_ai attributes, span names and metrics a dashboard or alert may depend on"
  - "normalising telemetry from Claude Code, the Vercel AI SDK, Pydantic AI and other emitters that target different convention versions"
  - "deriving LLM cost from token telemetry when the convention has no cost attribute"
  - "keeping prompts, completions and tool arguments out of traces by default"
summary: "State of the OpenTelemetry GenAI semantic conventions as of 2026-12-07, read off the primary pages. Every gen_ai.* signal is still Development and there is no release candidate. The conventions left the core semantic-conventions repository in v1.42.0 and now live in semantic-conventions-genai, whose first release (v0.1.0, 2026-11-21) renamed the token and duration metrics, renamed cache_creation to cache_write and removed the OTEL_SEMCONV_STABILITY_OPT_IN guidance. No cost attribute exists; token counters are the spec's stated proxy. Emitters target different vintages and Claude Code uses its own claude_code.* names, so the working technique is a small pinned attribute subset, normalisation in the Collector transform processor, one decided rule for inclusive versus exclusive input tokens, backend-side cost from a versioned price table and content capture left off. Includes a tested token-normalisation routine and an illustrative Collector config."
provenance: researched
researched: 2026-12-07
sources:
  - https://github.com/open-telemetry/semantic-conventions-genai
  - https://github.com/open-telemetry/semantic-conventions-genai/releases/tag/v0.1.0
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/CHANGELOG.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/RELEASING.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/README.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-spans.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/client-inference.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-metrics.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-token-metrics.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-agent-spans.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/execute-tool.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/mcp.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/anthropic.md
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-events.md
  - https://github.com/open-telemetry/semantic-conventions-genai/issues/511
  - https://github.com/open-telemetry/semantic-conventions-genai/issues/443
  - https://github.com/open-telemetry/semantic-conventions-genai/issues/624
  - https://github.com/open-telemetry/semantic-conventions/releases
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions/v1.41.0/docs/gen-ai/README.md
  - https://opentelemetry.io/docs/specs/semconv/gen-ai/
  - https://opentelemetry.io/blog/2026/genai-observability/
  - https://github.com/open-telemetry/opentelemetry-python-contrib/tree/main/util/opentelemetry-util-genai
  - https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/processor/schemaprocessor/README.md
  - https://code.claude.com/docs/en/monitoring-usage
  - https://code.claude.com/docs/en/agent-sdk/observability
  - https://openai.github.io/openai-agents-python/tracing/
  - https://ai-sdk.dev/docs/ai-sdk-core/telemetry
  - https://pydantic.dev/docs/ai/integrations/logfire/
  - https://github.com/traceloop/openllmetry/issues/3515
  - https://arize.com/docs/phoenix/release-notes/05-2026/05-15-2026-otel-semconv-conversion
  - https://docs.langchain.com/langsmith/trace-with-opentelemetry
  - https://langfuse.com/integrations/native/opentelemetry
  - https://langfuse.com/docs/observability/features/token-and-cost-tracking
  - https://docs.datadoghq.com/llm_observability/instrumentation/otel_instrumentation/
  - https://docs.honeycomb.io/send-data/agents
  - https://www.dash0.com/knowledge/opentelemetry-genai-semantic-conventions-explained
  - https://dev.to/azena-ai/opentelemetrys-genai-semantic-conventions-are-not-stable-yet-heres-what-actually-shipped-in-2026-3mke
  - https://dev.to/dobybaxter127/i-instrumented-a-system-the-otel-genai-conventions-werent-built-for-heres-where-they-broke-40dh
  - https://www.solo.io/blog/tracing-genai-applications-is-not-enough
  - https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/main/docs/gen-ai/README.md
---

# OpenTelemetry GenAI Semantic Conventions in Practice

State of practice as of 2026-12-07. The attribute, metric and environment-variable names below were read off the primary pages on that date, and the load-bearing ones were re-checked by fetching the raw spec files (see "Verification notes"). Vendor behaviour is quoted from vendor docs. Anything this doc infers sits under "Synthesis (inferred)" at the end.

This doc answers the standing question from `llm-token-cache-efficiency.md`: is there a stable release of the GenAI conventions to build telemetry against, and does it carry cost? The answer is no on both counts, and the ground moved in a way that breaks dashboards built on the names most articles still quote.

## 1. Where the conventions stand

**Everything is still Development.** Each GenAI page in the conventions repository carries "Status: Development": spans, client inference, agent spans, tool execution, metrics, token metrics, events, MCP and the Anthropic page [6][7][8][9][10][11][12][13][14]. The repository README mentions neither a stable marking nor a release candidate [5].

**The conventions moved out of the core repository.** Core semantic-conventions v1.42.0 (2026-06-12) carries the note "Move Generative AI semantic conventions to a dedicated repository" and deprecates the `gen_ai.*` definitions in core [18]. The pages under opentelemetry.io/docs/specs/semconv/gen-ai are now stubs that say the content moved and is no longer maintained there [20]. The new home is `open-telemetry/semantic-conventions-genai` [1].

**The first standalone release is v0.1.0, published 2026-11-21.** Its changelog describes it as the "First standalone release of the GenAI semantic conventions", lists changes since core v1.41.0 and depends on core v1.45.0 [2][3]. Versioning is now an independent 0.x line. Anyone watching core semantic-conventions releases for a GenAI 1.0 is watching the wrong repository.

**The main branch is already ahead of the release, and it moves weekly.** This doc describes v0.1.0 unless it says otherwise, and the spec links in "Sources" are pinned to that tag. Unreleased changes on `main` are called out where they matter: the duration bucket boundaries and `gen_ai.agent.invocation.root` (section 2). On 2026-12-14 `main` also moved the cross-cutting guidance (content capture, the upload hook, the notes on token metrics) out of the per-signal pages into `docs/gen-ai/README.md` [40], so a link to a page on `main` may no longer hold the text it was cited for.

**Schema URLs are designed but not served.** The release process says a release publishes the development registry at `https://opentelemetry.io/schemas/semconv-genai-dev/X.Y.Z-dev` [4]. On 2026-12-07 the 0.1.0-dev URL returned HTTP 404, and the README's schema-URL section is a TODO [5].

**A stabilisation effort exists without a date.** Issue #511, "Stabilize inference and core agentic execution semantic conventions", opened 2026-09-11, scopes the first wave to the inference, `invoke_agent` and `execute_tool` spans, the duration, token and streaming metrics, and the inference-details and exception events. It leaves out MCP, embeddings, retrieval, evaluations and upload hooks, and it warns that "Inclusion does not mean a signal name, attribute, or schema has been accepted for stability." [15]

### What v0.1.0 broke

These are changes relative to core v1.41.0, all from the changelog [3]:

| Before | After |
|---|---|
| `gen_ai.client.token.usage` histogram with `gen_ai.token.type` | `gen_ai.client.inference.operation.input_tokens` and `.output_tokens` histograms |
| `gen_ai.usage.cache_creation.input_tokens` | `gen_ai.usage.cache_write.input_tokens` |
| `gen_ai.client.operation.duration` for inference | `gen_ai.client.inference.duration` |
| `gen_ai.client.operation.time_to_first_chunk`, `time_per_output_chunk` | `gen_ai.client.inference.time_to_first_chunk`, `time_per_output_chunk` |
| `gen_ai.client.operation.duration` for embeddings, agents, tools | `gen_ai.client.embeddings.duration`, `gen_ai.invoke_agent.duration`, `gen_ai.execute_tool.duration` |
| `gen_ai.client.operation.exception` event | `gen_ai.client.inference.exception`, `gen_ai.client.embeddings.exception`, `gen_ai.client.invoke_agent.exception` |
| `gen_ai.workflow.name` | `gen_ai.agent.name` (the workflow span merged into `gen_ai.invoke_agent.internal`) |
| provider value `mistral_ai` | `mistral` |
| `gen_ai.request.top_k` as double | int |

The same release removed the `OTEL_SEMCONV_STABILITY_OPT_IN` transition guidance [3]; see section 3.

### Earlier churn worth knowing

The core release notes record the history that older instrumentations still reflect [18]:

- v1.37.0 replaced per-message events with `gen_ai.input.messages`, `gen_ai.output.messages` and `gen_ai.system_instructions`, and replaced `gen_ai.system` with `gen_ai.provider.name`.
- v1.38.0 added the evaluation event and `gen_ai.tool.call.arguments` / `gen_ai.tool.call.result`.
- v1.39.0 added the MCP conventions.
- v1.40.0 added the cache token attributes and a retrieval span.
- v1.41.0 added `gen_ai.usage.reasoning.output_tokens`, the time-to-first-chunk metrics and the split of `invoke_agent` into client and internal spans.

## 2. What the convention defines today

### Spans

**Inference.** Span name `{gen_ai.operation.name} {gen_ai.request.model}`, kind CLIENT. `gen_ai.operation.name` and `gen_ai.provider.name` are required. `error.type`, `gen_ai.request.model`, `gen_ai.conversation.id` and `gen_ai.output.type` are conditionally required. `gen_ai.response.model`, `gen_ai.response.id`, `gen_ai.response.finish_reasons`, `gen_ai.usage.input_tokens` and `gen_ai.usage.output_tokens` are recommended [7].

**Tool execution.** Span name `execute_tool {gen_ai.tool.name}`, kind INTERNAL, with `gen_ai.tool.name` required and `gen_ai.tool.call.id` conditionally required. `gen_ai.tool.call.arguments` and `gen_ai.tool.call.result` are opt-in [11].

**Agents.** `gen_ai.invoke_agent.internal` is an INTERNAL span named `invoke_agent {gen_ai.agent.name}` when the agent name is available; remote agents get a client span [10]. On `main`, not in v0.1.0, `gen_ai.agent.invocation.root` marks a non-nested invocation (added 2026-12-04) [40]. The OpenTelemetry blog's reference tree is an `invoke_agent` span with child `chat` and `execute_tool` spans [21].

**MCP.** Spans are named `{mcp.method.name} {gen_ai.tool.name}`, with `mcp.method.name` required, and trace context travels in `params._meta` [12]. MCP is outside the first stabilisation wave [15].

**Events.** Evaluation results are recorded as the `gen_ai.evaluation.result` event [14]; evaluations are also outside the first stabilisation wave [15].

### Token accounting is inclusive

`gen_ai.usage.input_tokens` "SHOULD include cached tokens", and `gen_ai.usage.cache_read.input_tokens` and `gen_ai.usage.cache_write.input_tokens` are subsets of it [7]. `gen_ai.usage.output_tokens` includes reasoning tokens [7][9].

Anthropic's API reports input tokens without the cached ones, so the Anthropic page states the rule outright [13]:

```
gen_ai.usage.input_tokens = input_tokens + cache_read_input_tokens + cache_write_input_tokens
```

### Metrics

Token metrics come in two families [9]:

- **Usage counters**, unit `{token}`: `gen_ai.client.inference.usage.input_tokens`, `.output_tokens`, `.cache_read.input_tokens`, `.cache_write.input_tokens` and `.reasoning.output_tokens`. The cache and reasoning counters report subsets of the input and output counters. The spec calls these counters "a proxy for cost approximation".
- **Per-operation histograms**: `gen_ai.client.inference.operation.input_tokens` and `.output_tokens`. The spec says they "should not be used for total usage or cost calculations"; they exist for percentiles and outliers.

When a provider reports both consumed and billable tokens, instrumentation "MUST report billable tokens" [9].

Duration metrics are histograms in seconds, and their bucket boundaries are not settled either. In v0.1.0, `gen_ai.client.inference.duration` and `gen_ai.execute_tool.duration` use `[0.01, 0.02, 0.04, 0.08, 0.16, 0.32, 0.64, 1.28, 2.56, 5.12, 10.24, 20.48, 40.96, 81.92]` [7][8][11]. Unreleased `main` replaces that with `[0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2.5, 5, 10, 30, 60]` [40], so histograms recorded by libraries on either side of the next release will not share buckets. `gen_ai.invoke_agent.duration` uses a longer scale that starts at 0.1 seconds in both [8]. Agent loops also get `gen_ai.invoke_agent.inference_calls` and `gen_ai.invoke_agent.tool_calls` with buckets `[1, 2, 4, 8, 16, 32, 64, 128]` [8].

### No cost

The spec has no cost attribute and no cost metric [2][3]. The live proposal is #443, opened 2026-08-09 and still open with changes requested, which proposes `gen_ai.usage.cost.amount`, `gen_ai.usage.cost.currency`, `gen_ai.usage.cost.source` and a cost histogram. The maintainer objection on the thread is "We can't move this proposal forward without addressing how this information is collected." [16] A follow-up issue asks for pricing provenance on top of it [17].

## 3. Opt-in and content capture

**The stability opt-in is in limbo.** Up to core v1.41.0 the spec told instrumentations on v1.36.0 or earlier not to change what they emit by default and to honour `OTEL_SEMCONV_STABILITY_OPT_IN=gen_ai_latest_experimental`, which switches to the latest version without emitting the old one [19]. v0.1.0 removed that guidance [3]. The Python `opentelemetry-util-genai` package still documents the variable [22], and Datadog's docs say it is needed for frameworks that previously emitted older conventions [34].

**Content is off by default.** The spec variable is `OTEL_INSTRUMENTATION_GENAI_CAPTURE_CONTENT`, with values `NO_CONTENT`, `SPAN_ONLY`, `EVENT_ONLY` and `SPAN_AND_EVENT` [6]. The Python util documents the older name `OTEL_INSTRUMENTATION_GENAI_CAPTURE_MESSAGE_CONTENT` with the same values [22].

**Content can live outside the telemetry.** The spec describes an upload hook (`OTEL_INSTRUMENTATION_GENAI_CONTENT_HOOK`, with base path, format and queue-size variables) and `*_ref` attributes such as `gen_ai.input.messages_ref` that point at externally stored content [6]. Upload hooks are outside the stabilisation wave [15].

**Defaults differ outside OTel's own instrumentations.** The Vercel AI SDK records inputs and outputs unless `recordInputs` / `recordOutputs` are turned off [27]. The OpenAI Agents SDK defaults `trace_include_sensitive_data` to true [26]. Claude Code leaves prompt and tool content out unless variables such as `OTEL_LOG_USER_PROMPTS` are set [24].

## 4. Who emits what

| Emitter or backend | What it speaks |
|---|---|
| Claude Code, Claude Agent SDK | Its own `claude_code.*` metrics and events. Trace spans are beta behind `CLAUDE_CODE_ENHANCED_TELEMETRY_BETA`. A handful of gen_ai attributes appear, including the older `gen_ai.system`. The docs state "Claude Code doesn't set `gen_ai.usage.*` attributes" and give the mapping [24]. The Agent SDK passes telemetry configuration through to the Claude Code CLI [25]. |
| OpenAI Agents SDK | Its own trace model, exported to OpenAI's backend by default [26]. |
| Vercel AI SDK | gen_ai spans (`invoke_agent`, `chat`, `execute_tool`) in the current integration; `ai.*` in the legacy one. It mixes vintages, with `gen_ai.client.inference.duration` next to the pre-rename `gen_ai.usage.cache_creation.input_tokens` [27]. |
| Pydantic AI | gen_ai names pinned by an `InstrumentationSettings(version=...)` setting whose default follows semconv 1.37.0, plus its own cost histogram [28]. |
| OpenLLMetry | Historically `gen_ai.prompt.N.*`; the maintainer closed the migration to `gen_ai.input.messages` as effectively complete in May 2026 [29], while a September 2026 survey still describes it as not fully converged [36]. |
| OpenInference (Arize) | A separate convention (`llm.*`, `openinference.span.kind`). Phoenix converts gen_ai to OpenInference at ingest since the 2026-05-15 release [30]. |
| LangSmith | Ingests gen_ai in old and new spellings, including both cache-write names [31]. |
| Langfuse | OTLP over HTTP at `/api/public/otel`; reads `gen_ai.usage.*` and maps `gen_ai.usage.cost` when present [32]. |
| Datadog | Accepts gen_ai 1.37+ or OpenInference. Its docs list the unmerged `gen_ai.usage.cost.amount` among attributes it preserves [34]. |
| Honeycomb | States that Claude Code "does not set agent names, semantic-convention span names, or token usage" and recommends a Collector transform processor to remap [35]. |

## 5. Deriving cost

Backends price tokens themselves. Langfuse keeps model definitions with per-usage-type prices, lets ingested cost take priority over inferred cost, and applies a price change only to generations ingested after it [33]. It also subtracts cache reads and writes from OTel's inclusive `input` to store non-overlapping buckets [33].

Emitters that stamp cost do so under their own names: Claude Code emits `claude_code.cost.usage` [24] and Pydantic AI emits its own cost histogram [28].

## 6. Pitfalls practitioners report

- **Silent under-counting.** "Cost dashboards built on the old names silently under-count once emitters switch." [37] v0.1.0's removal of `gen_ai.client.token.usage` is a concrete case [3].
- **Schema translation is not available.** The Collector `schemaprocessor` is alpha and depends on published schema files [23], and none exists for GenAI [5]. Dash0's survey says "no schema file exists yet to automate migration" and points to the transform processor [36].
- **Content is larger and more sensitive than ordinary span data.** Vendors cap attribute and span sizes even though OTel does not, and prompt content in spans becomes a security-review item [39].
- **Agent structure is unsettled.** One practitioner found no vocabulary for non-model phases and refusals folded into `error.type` [38]. The changelog shows the workflow span merged into the agent span in the latest release [3].
- **Sampling distorts token sums taken from spans.** Honeycomb advises against sampling GenAI telemetry [35].
- **Streaming is thin.** The streaming-chunks section of the spans page is still a TODO [6].

## 7. Worked example: one token rule for mixed emitters

Claude Code reports exclusive input tokens and the convention wants inclusive ones [24][13]. Langfuse wants exclusive buckets again for pricing [33]. The routine below does both conversions and was run with the assertions shown (Python 3, standard library only).

```python
def claude_code_to_gen_ai(input_tokens, cache_read_tokens, cache_creation_tokens, output_tokens):
    """Claude Code span/event counts -> gen_ai.usage.* (inclusive input)."""
    return {
        "gen_ai.usage.input_tokens": input_tokens + cache_read_tokens + cache_creation_tokens,
        "gen_ai.usage.cache_read.input_tokens": cache_read_tokens,
        "gen_ai.usage.cache_write.input_tokens": cache_creation_tokens,
        "gen_ai.usage.output_tokens": output_tokens,
    }


def gen_ai_to_billing_buckets(attrs):
    """Inclusive gen_ai.usage.* -> non-overlapping buckets for a price table.

    Accepts the pre-0.1.0 cache_creation name as a fallback.
    """
    read = attrs.get("gen_ai.usage.cache_read.input_tokens", 0)
    write = attrs.get(
        "gen_ai.usage.cache_write.input_tokens",
        attrs.get("gen_ai.usage.cache_creation.input_tokens", 0),
    )
    uncached = attrs["gen_ai.usage.input_tokens"] - read - write
    if uncached < 0:
        raise ValueError("input_tokens is not inclusive of cache tokens")
    return {
        "input": uncached,
        "cache_read": read,
        "cache_write": write,
        "output": attrs["gen_ai.usage.output_tokens"],
    }


def cost_usd(buckets, price_per_mtok):
    return sum(buckets[k] * price_per_mtok[k] for k in buckets) / 1_000_000


if __name__ == "__main__":
    a = claude_code_to_gen_ai(120, 9000, 800, 350)
    assert a["gen_ai.usage.input_tokens"] == 9920
    b = gen_ai_to_billing_buckets(a)
    assert b == {"input": 120, "cache_read": 9000, "cache_write": 800, "output": 350}
    old = {"gen_ai.usage.input_tokens": 9920, "gen_ai.usage.cache_creation.input_tokens": 800,
           "gen_ai.usage.cache_read.input_tokens": 9000, "gen_ai.usage.output_tokens": 350}
    assert gen_ai_to_billing_buckets(old) == b
    try:
        gen_ai_to_billing_buckets({"gen_ai.usage.input_tokens": 120,
                                   "gen_ai.usage.cache_read.input_tokens": 9000,
                                   "gen_ai.usage.output_tokens": 1})
        raise SystemExit("exclusive input was not rejected")
    except ValueError:
        pass
    prices = {"input": 2.0, "cache_read": 0.2, "cache_write": 2.5, "output": 10.0}  # placeholder prices
    assert abs(cost_usd(b, prices) - 0.00754) < 1e-9
    print("ok")
```

The prices in the test are placeholders, not a vendor's rates.

The same normalisation can run in the Collector. This config is illustrative: it was not run, because no Collector binary was available on the authoring machine.

```yaml
# Illustrative, not run. OTTL in the transform processor.
processors:
  transform/genai_normalise:
    error_mode: ignore
    trace_statements:
      - context: span
        statements:
          # older emitters: gen_ai.system -> gen_ai.provider.name
          - set(attributes["gen_ai.provider.name"], attributes["gen_ai.system"]) where attributes["gen_ai.provider.name"] == nil and attributes["gen_ai.system"] != nil
          # pre-0.1.0 cache name -> cache_write
          - set(attributes["gen_ai.usage.cache_write.input_tokens"], attributes["gen_ai.usage.cache_creation.input_tokens"]) where attributes["gen_ai.usage.cache_write.input_tokens"] == nil and attributes["gen_ai.usage.cache_creation.input_tokens"] != nil
          # Claude Code llm_request spans: bare counts -> inclusive gen_ai.usage.*
          - set(attributes["gen_ai.usage.cache_read.input_tokens"], attributes["cache_read_tokens"]) where name == "claude_code.llm_request" and attributes["cache_read_tokens"] != nil
          - set(attributes["gen_ai.usage.cache_write.input_tokens"], attributes["cache_creation_tokens"]) where name == "claude_code.llm_request" and attributes["cache_creation_tokens"] != nil
          - set(attributes["gen_ai.usage.input_tokens"], attributes["input_tokens"] + attributes["cache_read_tokens"] + attributes["cache_creation_tokens"]) where name == "claude_code.llm_request" and attributes["input_tokens"] != nil and attributes["cache_read_tokens"] != nil and attributes["cache_creation_tokens"] != nil
          - set(attributes["gen_ai.usage.output_tokens"], attributes["output_tokens"]) where name == "claude_code.llm_request" and attributes["output_tokens"] != nil
```

The Claude Code attribute names (`input_tokens`, `cache_read_tokens`, `cache_creation_tokens`) and the addition rule come from its monitoring docs [24]. Its trace spans are beta, so re-check the names on upgrade.

## Synthesis (inferred)

The points below are this doc's own reading of the sources, not claims any source makes.

**Build now, on a narrow base.** Waiting for a 1.0 has no date attached [15], and the names that carry most dashboards have held since v1.37: `gen_ai.operation.name`, `gen_ai.provider.name`, `gen_ai.request.model`, `gen_ai.response.model`, `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens`, `gen_ai.response.finish_reasons`, `gen_ai.conversation.id`, `gen_ai.agent.name`, `gen_ai.tool.name`, `gen_ai.tool.call.id`, `error.type`, and the span names `chat {model}`, `invoke_agent {agent}`, `execute_tool {tool}`. All are inside the stabilisation scope. Treat every metric name, the cache and reasoning attributes, MCP, retrieval, memory and evaluation signals as likely to change again.

**Prefer spans over library metrics for token totals until the metric names settle.** The token histogram was replaced once and libraries lag by different amounts (section 4). Summing span attributes after normalisation, or emitting your own counters under the v0.1.0 names, avoids depending on which vintage a library ships. This holds only with unsampled GenAI spans.

**Normalise in one place.** With the schema processor unusable for GenAI, the Collector transform processor is the single point where `gen_ai.system`, `cache_creation` and Claude Code's bare counts can be rewritten. Keep both old and new names for one dashboard cycle when a rename lands, since nothing emits both for you.

**Decide inclusive versus exclusive once, and test it.** Three conventions are in play: the spec (inclusive), Anthropic's API and Claude Code (exclusive), and pricing backends (exclusive buckets). A cached Anthropic call is the test case that exposes a wrong assumption; the routine in section 7 rejects input that cannot be inclusive.

**Keep cost on the backend, with a versioned price table.** The spec offers token counters as the cost proxy, the cost proposal is blocked on how cost would be collected, and Langfuse's behaviour shows that price changes do not rewrite history. Record the price-table version next to the computed cost. If cost must be stamped at emit time, the names in #443 are the least-bad choice because one backend already reads them, and they may still be renamed.

**Set both spellings of the environment variables and verify by output.** The opt-in variable is removed from the spec but still read by libraries, and the content-capture variable has two names. Setting both and asserting on the attributes a library actually emits, in a contract test run on each library upgrade, is cheaper than tracking each library's reading of the spec.

**Leave content at `NO_CONTENT` in production and switch off the SDK defaults that capture it.** The Vercel AI SDK and OpenAI Agents SDK capture content unless told not to. Where content is needed for debugging, events or external storage with `*_ref` attributes keep it out of span attributes, where size limits and access rules are hardest to control.

**For this corpus's own guidance:** the recommendation in `llm-token-cache-efficiency.md` to build on Claude Code's exporter with a versioned price table still holds. What changes is the watch target (the `semantic-conventions-genai` releases and issue #511, not core semconv) and the cache attribute name (`cache_write`).

## Verification notes

- Re-checked on 2026-12-07 by fetching the raw files: the Development status on nine spec pages; every rename in the v0.1.0 table; the removal of the `OTEL_SEMCONV_STABILITY_OPT_IN` guidance; the capture and upload variable names; the token counter and histogram names; "proxy for cost approximation"; "MUST report billable tokens"; the Anthropic addition rule; the duration and agent-loop buckets; the 404 on the schema URL; the v0.1.0 publication timestamp from the GitHub releases API; Claude Code's statement that it does not set `gen_ai.usage.*` and its mapping; Langfuse's `/api/public/otel` endpoint.
- Not re-checked beyond the research pass: Datadog's attribute list (the page renders client-side and a plain fetch returned none of the strings), the Vercel, Pydantic, OpenAI Agents, LangSmith, Phoenix and Honeycomb statements, and the issue threads #443, #511 and #624.
- The Python routine in section 7 was run and printed `ok`. The Collector config was not run.
- Reviewed 2026-12-15 against the v0.1.0 tag and `main`. Confirmed at the tag: the release date, the Development status of the nine pages, every rename in the table, the token counter and histogram names and the three quoted rules, the Anthropic addition rule, the content-capture and upload-hook variables, the agent-loop buckets, the schema-URL TODO and the 404, and the state and quoted text of #443, #511 and #624. Two things the first pass had read off `main` are not in v0.1.0 and are now marked as such: the `[0.01 ... 60]` duration buckets and `gen_ai.agent.invocation.root`. The spec links were re-pointed from `main` to the tag because `main` was restructured on 2026-12-14.

## Sources

1. https://github.com/open-telemetry/semantic-conventions-genai
2. https://github.com/open-telemetry/semantic-conventions-genai/releases/tag/v0.1.0
3. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/CHANGELOG.md
4. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/RELEASING.md
5. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/README.md
6. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-spans.md
7. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/client-inference.md
8. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-metrics.md
9. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-token-metrics.md
10. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-agent-spans.md
11. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/execute-tool.md
12. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/mcp.md
13. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/anthropic.md
14. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/v0.1.0/docs/gen-ai/gen-ai-events.md
15. https://github.com/open-telemetry/semantic-conventions-genai/issues/511
16. https://github.com/open-telemetry/semantic-conventions-genai/issues/443
17. https://github.com/open-telemetry/semantic-conventions-genai/issues/624
18. https://github.com/open-telemetry/semantic-conventions/releases
19. https://raw.githubusercontent.com/open-telemetry/semantic-conventions/v1.41.0/docs/gen-ai/README.md
20. https://opentelemetry.io/docs/specs/semconv/gen-ai/
21. https://opentelemetry.io/blog/2026/genai-observability/
22. https://github.com/open-telemetry/opentelemetry-python-contrib/tree/main/util/opentelemetry-util-genai
23. https://github.com/open-telemetry/opentelemetry-collector-contrib/blob/main/processor/schemaprocessor/README.md
24. https://code.claude.com/docs/en/monitoring-usage
25. https://code.claude.com/docs/en/agent-sdk/observability
26. https://openai.github.io/openai-agents-python/tracing/
27. https://ai-sdk.dev/docs/ai-sdk-core/telemetry
28. https://pydantic.dev/docs/ai/integrations/logfire/
29. https://github.com/traceloop/openllmetry/issues/3515
30. https://arize.com/docs/phoenix/release-notes/05-2026/05-15-2026-otel-semconv-conversion
31. https://docs.langchain.com/langsmith/trace-with-opentelemetry
32. https://langfuse.com/integrations/native/opentelemetry
33. https://langfuse.com/docs/observability/features/token-and-cost-tracking
34. https://docs.datadoghq.com/llm_observability/instrumentation/otel_instrumentation/
35. https://docs.honeycomb.io/send-data/agents
36. https://www.dash0.com/knowledge/opentelemetry-genai-semantic-conventions-explained
37. https://dev.to/azena-ai/opentelemetrys-genai-semantic-conventions-are-not-stable-yet-heres-what-actually-shipped-in-2026-3mke
38. https://dev.to/dobybaxter127/i-instrumented-a-system-the-otel-genai-conventions-werent-built-for-heres-where-they-broke-40dh
39. https://www.solo.io/blog/tracing-genai-applications-is-not-enough
40. https://raw.githubusercontent.com/open-telemetry/semantic-conventions-genai/main/docs/gen-ai/README.md
