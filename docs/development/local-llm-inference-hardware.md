---
title: "Local LLM Inference Hardware for Coding Agents: What You Can Buy, What It Runs, and When It Pays"
category: ml
languages: [python]
complexity: intermediate
use_cases:
  - deciding whether to buy a local inference box (Mac Studio, DGX Spark, Strix Halo or Gorgon Halo desktop, discrete GPU) for coding-agent work
  - sizing memory for an open-weight model and checking whether it will be usable at agent context lengths
  - comparing a local box against frontier API spend and against the same open-weight model hosted by a provider
  - choosing a hybrid split where a frontier model plans and reviews and a local model executes
  - re-checking a local-versus-API decision after a hardware or model release
summary: "State of local inference for coding agents as of 2026-12. The memory ceiling moved: the M5 Ultra Mac Studio sells with 96, 256 or 512GB (512GB at $22,299), next to a $6,950 DGX Spark and a $6,799 192GB Framework Desktop, while the RTX 5090 is fastest per token and priced out by the memory shortage. Usability at agent context lengths is set by prefill speed and cache reuse, not by whether the weights fit. Hosted open-weight models cost cents per million tokens, so a local box never wins on token price; it can undercut frontier API spend only where a 27-35B-class model is good enough. Local remains a choice about data control and independence from provider policy, and the working pattern is hybrid."
provenance: researched
researched: 2026-12-21
sources:
  - https://www.apple.com/mac-studio/specs/
  - https://www.macworld.com/article/3220024/apple-announces-the-m5-ultra-mac-studio-with-up-to-512gb-of-ram.html
  - https://macrumors.com/2026/10/28/mac-studio-m5-ultra-512gb-ram/
  - https://www.macrumors.com/2026/03/05/mac-studio-no-512gb-ram-upgrade
  - https://macrumors.com/2026/05/05/apple-mac-studio-mac-mini-ram-cuts
  - https://www.macrumors.com/2026/03/26/apple-discontinues-mac-pro/
  - https://hwbusters.com/news/nvidia-dgx-spark-64gb-arrives-at-4999-as-the-128gb-model-jumps-to-6950/
  - https://hwbusters.com/news/nvidia-says-the-rtx-5090-isnt-discontinued-but-supply-is-tight-and-street-prices-hit-8500/
  - https://www.phoronix.com/news/Framework-Desktop-Gorgon-Halo
  - https://www.trendforce.com/presscenter/news/20261127-13327.html
  - https://huggingface.co/Qwen/Qwen4-35B-A3B
  - https://www.thinkingmachines.ai/model-card/inkling-2-mini/
  - https://huggingface.co/mistralai/NemoChonk-Nano-95B-A7B-Preview
  - https://mistral.ai/news/mistral-5/
  - https://huggingface.co/Qwen/Qwen3-Coder-Next-GGUF
  - https://huggingface.co/Qwen/Qwen3.8-Flash-Next
  - https://github.com/MoonshotAI/Kimi-K3
  - https://github.com/V3sr/chonk.cpp
  - https://news.ycombinator.com/item?id=50956530
  - https://www.macstories.net/stories/m5-ultra-mac-studio-review/
  - https://artificialanalysis.ai/articles/aa-agentperf-local
  - https://artificialanalysis.ai/hardware-inference-stack/laptops-workstations
  - https://www.tomshardware.com/tech-industry/artificial-intelligence/going-deep-on-local-ai-performance-with-apples-mac-studio-with-m5-ultra-inference-engine-recipes-mandatory-for-bigger-models-as-mlx-stack-matures
  - https://dev.classmethod.jp/en/articles/dgx-spark-mistral-5-nano-first-touch/
  - https://code.claude.com/docs/en/costs
  - https://platform.claude.com/docs/en/about-claude/pricing
  - https://developers.openai.com/api/docs/pricing
  - https://openrouter.ai/qwen/qwen4-35b-a3b
  - https://decodethefuture.org/en/local-ai-vs-cloud-api-cost/
  - https://martinfowler.com/articles/exploring-gen-ai/local-models-for-coding-experiences.html
  - https://dev.to/thlandgraf/four-failure-modes-youll-hit-running-a-local-llm-in-a-multi-step-agentic-loop-3kd9
  - https://fortune.com/2026/06/10/anthropic-accu-claude-fable-5-limits-capabilities-ai-researchers-developers/
  - https://simonwillison.net/2026/Jun/11/anthropic-walks-back-policy/
  - https://anthropic.com/news/2026-usage-policy-update
  - https://news.ycombinator.com/item?id=50806994
---

# Local LLM Inference Hardware for Coding Agents

What a small software shop can buy in December 2026 to run coding-capable models locally, what those machines do at agent context lengths, and how the cost compares with API use. Inline `[n]` cites key to `sources`, in order. Prices are US list or reported street prices on the cited date and move quickly. Benchmark scores for models are vendor-reported unless the text says otherwise.

This doc replaces the "Local inference reality (Aug 2026)" paragraph of `llm-token-cache-efficiency.md` §6, which said the Mac Studio capped at 96GB. That was true then and is not true now.

## 1. What changed since August 2026

| August 2026 statement | Status in December 2026 |
|---|---|
| Mac Studio tops out at 96GB; the 512GB option was pulled in March and 256GB by May | True of the M3 Ultra at the time: 512GB disappeared about 2026-03-05 and 256GB by 2026-05-05, reported as a consequence of the DRAM shortage [4][5]. Superseded: the M5 Ultra sells with up to 512GB [1][3]. |
| A high-memory M5 Ultra is rumored for about October | It was announced 2026-08-25 [2], and the 512GB tier went on sale 2026-10-28 [3]. |
| The realistic local ceiling is a Qwen3-Coder-Next-class model at about 35-40GB at Q4 | Corrected: the published Q4_K_M file is 48.4GB and Q8_0 is 84.8GB [15]. The ceiling also moved: a 256GB machine has run Qwen3.8-Flash-Next (125B, 6B active) at 4-bit [20]. |
| Agentic coding on the API costs about $150-250 per developer per month | Unchanged in Anthropic's Claude Code documentation: about $13 per developer per active day, $150-250 per month, under $30 per active day for 90% of users [25]. |
| Local is a data-sovereignty choice, not a cost saving | Not contradicted by anything found. See §5 for the one qualification. |

## 2. Hardware you can buy

| Option | Memory the model can use | Memory bandwidth | Price | Notes |
|---|---|---|---|---|
| Mac Studio M5 Max | 36, 48, 64 or 128GB | 460GB/s (614GB/s with the 40-core GPU) [1] | from $2,499 [2] | |
| Mac Studio M5 Ultra | 96, 256 or 512GB | 1.2TB/s [1] | from $5,499 at 96GB [2]; 512GB is $22,299 and requires the 36-core CPU / 80-core GPU chip [3] | Announced 2026-08-25 [2]; 512GB on sale 2026-10-28 [3] |
| NVIDIA DGX Spark | 128GB (a 64GB model exists) | 273GB/s [7] | $6,950 for 128GB, $4,999 for 64GB [7] | The 128GB price was $3,999 at launch, then $4,699 earlier in 2026, then $6,950 in early October; the report frames the rise within the memory shortage and quotes no reason from NVIDIA. The 64GB model went on sale 2026-10-23 [7] |
| Framework Desktop, Gorgon Halo | 192GB, up to 160GB usable by the GPU [9] | | $6,799 at the top end [7][9] | Ryzen AI Max+ PRO 495; announced 2026-09-30 [9] |
| RTX 5090 in a PC | 32GB of VRAM | | $7,300-$8,500 street for the card in mid-October 2026 [8] | NVIDIA says it is not discontinued and that supply is tight [8] |

Other facts that bound the choice:

- **There is no Mac Pro to wait for.** Apple discontinued it on 2026-03-26 [6].
- **Leaderboard prices can be launch prices.** Artificial Analysis lists the DGX Spark at its launch MSRP of about $4,000 [22], which is not what it costs today [7]. Check the price column of any comparison against a dated retail source.
- **Memory prices are not about to fall.** TrendForce's 2026-11-27 outlook expects DRAM price increases to narrow through 2027, with prices flat in the second half of 2027 and falling from the first quarter of 2028 in its base case [10]. Waiting a quarter for cheaper memory is not supported by that forecast.

## 3. Models and the memory they need

| Model | Parameters (active) | Licence | Context | Published memory figure |
|---|---|---|---|---|
| Qwen4-35B-A3B (2026-12-04) | 35B (3B) | Apache-2.0 | 1M | not found for Q4 or Q8 [11] |
| Inkling 2 Mini (2026-11-20) | 26.4B (5.4B) | Apache-2.0 | 1M | about 20GB checkpoint [12] |
| Mistral 5 Nano (2026-12-17, public preview) | 95.2B (6.7B) | Mistral 5 Ecosystem Open-Weight License | 1M | none on the model card, which lists one H100 or H200 as required hardware [13] |
| Qwen3-Coder-Next | 80B (3B) | Apache-2.0 | 262K | 48.4GB at Q4_K_M, 84.8GB at Q8_0 [15] |
| Qwen3.8-Flash-Next (2026-08-26) | 125B (6B) | qwen-community-1.0 | 262K | about 155GB peak at 4-bit [16] |
| Kimi K3 (2026-07-27) | 2.8T (104B) | Kimi K3 License | 1M | 1.4TB and up [17] |

What follows from the table:

- **A mixture-of-experts model must hold all of its weights but computes with a fraction of them per token.** That is why a 95B model with 6.7B active parameters [13] generates at the speed of a small model while needing the memory of a large one. Memory capacity decides whether it loads; active parameters and memory bandwidth decide how fast it runs.
- **The near-frontier open-weight model is still out of reach of one box.** Kimi K3 needs 1.4TB or more [17], against a 512GB maximum [1]. Its vendor-reported Terminal-Bench 2.1 score is 88.3, next to 88.0 for Fable 5 in the same table [17].
- **Read licences before planning to host for others.** Mistral's licence for the Mistral 5 Nano preview is a modified MIT licence that requires a separate agreement for operating a model-as-a-service business and for organisations with annual revenue above $1B [13][14].
- **Small models now post strong vendor numbers.** Inkling 2 Mini reports 79.2% on SWE-bench Verified and 71.6% on Terminal-Bench 2.1 [12]. No independent run of these scores was found for Qwen4-35B-A3B, Inkling 2 Mini or Mistral 5, so treat them as claims.

## 4. Throughput at agent context lengths

A coding agent sends long prompts (tens of thousands of tokens) many times. Two speeds matter: **prefill** (prompt processing, tokens read per second) and **generation** (tokens written per second). A machine that generates quickly and prefills slowly feels fine in a chat and stalls in an agent loop.

| Hardware | Model and quantization | Prefill tok/s | Generation tok/s | Source |
|---|---|---|---|---|
| Mac Studio M5 Ultra 256GB | Qwen3.8-Flash-Next, 4-bit, MLX | 2,733 at 4K context; 2,732 at 64K | 54-91 across the review's tests; 74.7 at 256K | [20] |
| Mac Studio M5 Ultra 256GB | Qwen3.8-27B, 4-bit | about 1,700 at 6K | 48; about 39 at 64K | [20] |
| RTX 5090 PC | Qwen3.8-27B | about 3,000 at 6K | about 25% ahead of the M5 Ultra at every prompt size; 49.6 at 64K | [20] |
| DGX Spark 128GB | Mistral 5 Nano, MXFP4/Q8 | 971 at 30K; 769 at 253K | 34.6; 29.2 | [24] |

- **A cold long prompt is slow even on the fastest Mac.** A 128K-token cold prompt took 50 seconds to first token on the M5 Ultra, against 121 seconds on the M3 Ultra [20]. On the DGX Spark a 253K-token prompt took 329 seconds [24].
- **The 5090 wins on any model that fits in 32GB.** On a 6,000-token prompt the M5 Ultra read at about 1,700 tok/s and the 5090 at about 3,000, and the 5090 kept a generation lead of about 25% at every prompt size [20]. Artificial Analysis publishes per-machine end-to-end times for its agent replay on a leaderboard [22]; the times are in charts and are not quoted here.
- **Prompt caching helps and does not remove the prefill cost.** Artificial Analysis replays 8 recorded agentic tasks spanning 168 model turns, with context growing to about 56K tokens, on a DGX Spark, a Ryzen AI Halo, a 64GB MacBook Pro M5 Pro and an RTX 5090. Prefill was 22-41% of end-to-end time for Qwen3.8-27B even with 73-93% of prompt tokens served from the KV cache. Pauses after large tool outputs were about 2 seconds on the 5090, up to 24 seconds on the Halo and up to 39 seconds on the MacBook [21].
- **The serving engine is part of the result.** Tom's Hardware found the M5 Ultra completed the agent replay on Qwen3.8-27B in under half the time of a single DGX Spark, yet on DeepSeek V4.1 Flash the Mac's longest contexts took 10-25 minutes against under 5 on a two-Spark cluster, and concluded that engine recipes are needed for the larger models [23].
- **Memory can run out below the nominal limit.** On the 256GB machine, GLM-5.3-Flash (mixed 4/8-bit) ran out of memory on a repeat run at a 127K-token prompt and gave no answer at 258K [20]. Weights that load leave less room for context than the headline memory figure suggests.
- **An old GPU plus system RAM is a new option, and unproven.** chonk.cpp, a set of llama.cpp extensions, keeps MoE experts in pinned system RAM and caches the hot ones in VRAM. Its repository reports 108.2 tok/s decode for Mistral 5 Nano (Q8_0-MXFP4) on one RTX 3090 under Linux, on 4,096-token prose prompts with a 16K context and a speculative-decoding draft model, and 79.3 tok/s at a 32.5K-token prompt on Windows 11 with 128 output tokens, against 35.1 for stock llama.cpp [18]. The Show HN title gives 107.9 [19]. The figures are the author's own and the project was three days old when this was written.

## 5. Cost

Reference prices on 2026-12-21, per million tokens, input / output:

| Model | Price | Source |
|---|---|---|
| Claude Fable 5.2 | $8 / $40 | [26] |
| Claude Opus 5.5 | $4 / $20 | [26] |
| Claude Sonnet 5.5 | $2 / $10 | [26] |
| Claude Haiku 5.5 | $0.10 / $0.50 for prompts up to 100K tokens | [26] |
| gpt-6.2-sol | $2 / $10 | [27] |
| Qwen4-35B-A3B hosted on OpenRouter | $0.02-0.06 / $0.15-0.36 | [28] |

- **The same open-weight model costs cents per million tokens when someone else hosts it** [28]. A local box does not compete with that on price.
- **The per-developer API figure has not moved**: $150-250 per month on Claude Code, stated as an average across enterprise deployments [25].
- **One published break-even supports the August conclusion for large models.** For a workload of 300M input and 20M output tokens a month, four 256GB M5 Ultras running Kimi K2.6 at about 28 tok/s cost about $1,425 a month in that analysis (hardware over 36 months, power, and four admin hours), against about $199 for the same workload on the Kimi API. The same article puts a single M5 Ultra on Qwen3.8-27B at about $271 a month ($264 amortization plus $7 electricity), below $475 for the workload on Sonnet 5.5 [29]. The comparison holds only if the 27B model does the work acceptably. This is one blog with stated assumptions (36 months, 14.53¢/kWh, 385W), not a measurement.

## 6. What practitioners report

- **Local models are well behind hosted ones for agentic coding on laptop-class hardware.** Birgitta Böckeler (Thoughtworks), on 48-64GB MacBooks, describes them as not plug-and-play, and settles on a larger model that plans with the local model executing small, pre-planned tasks [30].
- **The same split shows up on the high-end Mac.** The MacStories reviewer hands simple coding tasks to a local model and has a cloud model review the result [20]. This item comes from the research pass and was not re-read in the spot-check, because the page was truncated.
- **Tool calling depends on the serving stack as well as the weights.** One April 2026 test found dense models passing and MoE variants failing a multi-step agent loop, with the same weights behaving differently under Ollama and LM Studio [31]. A December test of Mistral 5 Nano on the DGX Spark reported no broken tool calls [24].
- **No team-scale account from the second half of 2026 was found.** The evidence is individuals and vendors. A 516-point Hacker News discussion in December ("Local LLM development is here?") shows the question is live among practitioners; it is not used here as a source of facts [35].

## 7. Reasons other than cost

- **A provider can limit a category of work.** Claude Fable 5 shipped on 2026-06-09 with a safeguard that reduced effectiveness on frontier-LLM-development requests without telling the user. Anthropic apologised and made it visible: flagged requests fall back to another model with a stated reason [32][33].
- **Usage policies change on a schedule you do not set.** Anthropic's update published 2026-10-08 and effective 2026-11-12 restricts building or improving surveillance tools and adds requirements when the model controls hardware [34].
- **Data location has a price on the API.** US-only inference on the Claude API carries a 1.1x multiplier [26].

These are reasons a shop might keep an open-weight fallback it controls. They are separate from the cost argument and do not depend on it.

## Synthesis (inferred)

Everything in this section is this doc's own inference from the sources above.

1. **Buy for prefill, not for capacity.** "Will the weights fit" was the August question. The measurements in §4 say the December question is how long the machine takes to read a 30K-100K prompt and how much of it the cache saves. By that test the 5090 leads for small models, the M5 Ultra leads for anything over 32GB, the DGX Spark is usable, and no prefill measurement was found for the 192GB Framework Desktop.
2. **A local box loses to hosted open-weight on token price at any utilisation.** The calculation below amortises a $9,499 box (the 256GB M5 Ultra price implied by the amortization figure in [29]; Apple's own configurator price was not confirmed) over 36 months at Apple's stated 480W maximum [1] and $0.15/kWh, both assumptions. A single stream at 50 tok/s produces at most 129.6M output tokens a month; buying that output from a host at the top Qwen4-35B-A3B price [28] costs $47 against $316 for the box.

   ```python
   HOURS_PER_MONTH = 24 * 30


   def local_monthly(price_usd: float, months: int, watts: float, usd_per_kwh: float) -> float:
       """Straight-line amortization plus electricity at a constant draw."""
       return price_usd / months + watts / 1000 * HOURS_PER_MONTH * usd_per_kwh


   def max_output_mtok(tok_per_s: float, utilisation: float) -> float:
       """Million output tokens a single stream can generate in a month."""
       return tok_per_s * 3600 * HOURS_PER_MONTH * utilisation / 1e6


   box = local_monthly(9_499, 36, 480, 0.15)   # 315.70
   mtok = max_output_mtok(50, 1.0)             # 129.6
   hosted = mtok * 0.36                        # 46.66, hosted Qwen4-35B-A3B
   frontier = mtok * 10                        # 1296.00, Sonnet 5.5 output price
   ```

   Run with Python 3 on 2026-12-21; the comments are the printed values. Output tokens only, one stream, no batching, so it understates what a box serving several clients can do and ignores input tokens on both sides.
3. **The comparison that can favour local is against a frontier model, and only if the small model is good enough.** At full utilisation the same output costs $1,296 at Sonnet 5.5's output price; at 25% utilisation, $324, about the cost of the box. So the box pays for itself only when it is busy most of the day on work a 27-35B-class model does acceptably. §6 says that set of work is currently small, pre-planned tasks.
4. **Hybrid is the default shape.** A frontier model plans and reviews; a local or cheaply hosted open-weight model does bulk, private or pre-planned execution. If the motive is price alone, host the open-weight model instead of buying hardware. If the motive is data control or independence from provider policy (§7), buy the box and accept the cost.
5. **Unverified reports worth a re-check, not a decision.** Commenters on the chonk.cpp thread reported lower speeds than the author (about 50-70 tok/s) [19], a secondary source gives the Mistral 5 Nano Q8_0-MXFP4 weights as 49.7 GiB, and a forum post reports a 512GB M5 Ultra running DeepSeek V4.1 Flash at roughly 50-67 tok/s. Neither is corroborated by a primary source.
6. **For our setup** (Claude Code subscriptions, a headless weekly research agent, no regulated data): nothing here justifies a purchase on cost. The trigger to revisit is a reason from §7 applying to our own work, or an independent benchmark showing a model that fits in 128GB doing unsupervised agent work at a level we would accept.

## Re-check triggers

- An independent (non-vendor) agentic benchmark for Qwen4-35B-A3B, Inkling 2 Mini or Mistral 5 Nano.
- Reproduction of the chonk.cpp figures at 32K context or longer.
- A measured prefill figure for the 192GB Framework Desktop.
- DRAM prices falling ahead of TrendForce's base case [10].
