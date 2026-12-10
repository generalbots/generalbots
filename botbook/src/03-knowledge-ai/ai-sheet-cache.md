# AI Sheet Formulas

`=BOT_AI_PROMPT("instruction", A2, B2)` sends a cell's prompt to the configured
AI endpoint and writes the answer back into the sheet. The formula parser in
`botsheet-core` only resolves the arguments and returns an `__BOT_AI__:` marker;
the editor evaluates it through `botserver/crates/botsheet/src/handlers/ai.rs`.

## Configuration

| Key | Where | Meaning |
|---|---|---|
| `BOT_AI_PROMPT_URL` | environment | Chat-completions endpoint; unset means the feature reports `not_configured` |
| `BOT_AI_PROMPT_MODEL` | environment | Model name sent to that endpoint (default `default`) |

The editor is compiled by the `sheet` Cargo feature. There is no second
`sheet-ai-*` configuration key: the retired knob table is not read.

## Cache and limits

| Property | Today |
|---|---|
| Cache | in-process `HashMap` keyed by `SHA256(prompt)`; no TTL, no external backend, and no cell values or model in the key |
| Lifetime | until the process restarts |
| Concurrency | 10 simultaneous calls (`MAX_CONCURRENT_LLM`) |
| Batch | up to 100 prompts per request (`MAX_BATCH_SIZE`) |
| Endpoints | `POST /api/sheet/ai/evaluate-prompt`, `POST /api/sheet/ai/batch-evaluate` |

An unconfigured or failing provider answers `503 ai_unavailable`; it never
fabricates a result. The single-prompt request is `{"prompt": "..."}` and the
batch request is `{"prompts": ["...", "..."]}`. A cache hit returns
`cached: true`. See [Sheet](./../07-user-interface/apps/sheet.md) for the app.
