# Model Routing and Fallback 🟡 BETA

Three separate mechanisms in the code could be called "model routing"; they are independent, and only one is on the live chat path today.

![The developer build path](../assets/guides/dev-map.svg)

| Mechanism | Crate / module | Wired to chat? |
|---|---|---|
| Boot-time single provider from Vault | `botserver/src/main_module/state_builder.rs` | **Yes** — the path every turn uses |
| Multi-profile router, circuit breaker, council | `botserver/crates/botllm/src/{profiles,router,breaker,council}.rs` | **No** — library API with no production caller |
| BASIC `USE MODEL` / `SET MODEL ROUTING` | `botbasic_ai/src/keywords/model_routing/` | **No** — records a preference nothing reads |

## What actually answers a chat turn

1. At boot, `state_builder.rs` builds one provider with `create_llm_provider_from_url`.
2. Its URL, model and key come from Vault (`secret/gbo/{org}/{branch}/{bot}`, falling back to `secret/gbo/llm`); the provider type is derived from the URL pattern.
3. Every request in `core/bot/pipeline/llm/` uses that provider.
4. With no Vault entry the server falls back to `LLM_URL`, `LLM_MODEL`, `LLM_KEY` (or `OPENAI_API_KEY`).

Per-bot model selection therefore happens at boot, not per turn. A
single-provider deployment is unchanged by the mechanisms below.

## Multi-profile routing (botllm)

### Profile resolution order

`profiles::load_profiles()` stops at the first source that yields at least one entry:

| Order | Source |
|---|---|
| 1 | `GB_LLM_PROFILES` — a JSON array of profiles in the environment |
| 2 | `GB_LLM_PROFILES_FILE` — a path to a JSON file with the same array |
| 3 | The legacy single provider from `LLM_URL` / `LLM_MODEL` / `LLM_KEY` (or `OPENAI_API_KEY`), emitted as one profile with id `default` |

Entries with an empty `url` are discarded. A malformed JSON array logs an error
and contributes nothing.

### Profile fields

| Field | Meaning |
|---|---|
| `id` | Stable identifier in logs, breaker state and council attribution |
| `url` | OpenAI-compatible chat-completions base URL |
| `model` | Model identifier sent to the provider |
| `key` | Bearer key for this provider |
| `caps` | Capability tags used for filtering, such as `vision` and `tools` |
| `cost_per_1k` | Monetary cost per 1000 tokens, used by cheap preference |
| `priority` | Ordering weight; higher is attempted first |

### Decision path

`chat_with_fallback(system, user, params, caps)`:

1. `route_candidates(caps, prefer_cheap)` drops profiles whose breaker is open or that lack a requested capability, sorts by effective priority (cost-adjusted when `prefer_cheap`) and rotates the list.
2. For each candidate, up to `MAX_ATTEMPTS` attempts: acquire its semaphore, generate through the provider client, return text plus `RouteMeta` on success, or record a failure and try the next candidate.
3. When all candidates fail, return an "all LLM profiles failed" error.

| Constant | Value |
|---|---|
| `MAX_CONCURRENCY_PER_PROFILE` | 8 |
| `FAILURE_THRESHOLD` | 5 consecutive failures |
| `OPEN_SECS` | 60 |
| `MAX_ATTEMPTS` | 4 |

`RouteMeta` reports `profile_id`, `tokens_in`, `tokens_out` and `fallback_used`,
so a caller can tell a fallback occurred.

### Circuit breaker

`breaker.rs` counts consecutive failures per profile. At the threshold it stores
an `open_until` instant and `allow()` returns `false` until it passes. Any
success resets the counter and closes the circuit. There is no half-open probe:
the first request after expiry is the probe.

### Council mode

`council::council_answer(system, user, n, caps)` selects up to `n` distinct
profiles (deduplicated by `id`), asks them concurrently through the same attempt
helper, drops failures and merges the survivors with a second routed call whose
system prompt is the arbiter instruction. `CouncilOutcome` lists the
`contributors`. With fewer than `n` healthy profiles it uses all available ones;
if none answer it errors.

### The gap

`chat_with_fallback` and `council_answer` have **no callers outside `botllm`**:
only their definitions, the council's internal call and their tests exist.
Setting `GB_LLM_PROFILES` does not change how a chat turn is answered. Treat the
router as an available library API, not a deployed feature, until a caller is
added to `pipeline/llm/`.

## BASIC model keywords

`register_model_routing_keywords` registers four keywords with a narrower
behaviour than the reference page suggests:

| Keyword | What it does | What it does not do |
|---|---|---|
| `USE MODEL "name"` | Upserts `session_preferences (session_id, 'current_model')` | Does not change the generation provider |
| `SET MODEL ROUTING "auto"` | Upserts `session_preferences (session_id, 'model_routing')` | Nothing reads the value on the chat path |
| `GET CURRENT MODEL` | Reads the preference back, falling back to the bot's configured model | — |
| `LIST MODELS` | Lists models built from `llm-model[-suffix]`, `llm-url[-suffix]`, `llm-key[-suffix]` Vault keys | — |

`ModelRouter::auto_route` is a keyword heuristic (`code`, `quality`, `fast`
buckets) over the bot's configured model list; `load_balanced_route` returns the
default model unchanged. Because no pipeline code reads `current_model`, these
keywords record intent in the database and report it back without an actuator.

## Smart router

`botllm/src/smart_router.rs` is a fourth mechanism: a performance cache keyed by
model name with `OptimizationGoal::{Speed, Cost, Quality, Balanced}`. Its only
intended entry point is the `LLM` BASIC keyword in
`botbasic_ai/src/keywords/enhanced_llm.rs`, which is **not registered** — no
production call registers it. Its cache is populated only by `track_performance`,
which also has no callers, so `select_optimal_model` would return a hardcoded
fallback. Treat this module as unreachable.

## Related pages

- [AI and LLM Integration](../03-knowledge-ai/ai-llm.md) — Vault keys and provider configuration.
- [LLM Configuration](../10-configuration-deployment/llm-config.md) — the per-bot settings an operator edits.
- [USE MODEL](../04-basic-scripting/keyword-use-model.md) and [MODEL ROUTE Keywords](../04-basic-scripting/keyword-model-route.md) — the keyword surface.
