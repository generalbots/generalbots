# USE MODEL 🟡 BETA

`USE MODEL` selects the model used for generation.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`USE MODEL` overrides the model for the current session.

## Related routing forms

The closed catalog lists `USE MODEL` only. Names such as `SET MODEL ROUTING`, `GET CURRENT MODEL` and `LIST MODELS` are not registered and are not documented here.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `llm` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [`SET CONTEXT`](./keyword-set-context.md)
- [`BEGIN SYSTEM PROMPT`](./prompt-blocks.md)
- [LLM Configuration](../10-configuration-deployment/llm-config.md)
- [Multi-Agent Orchestration](../03-knowledge-ai/multi-agent-orchestration.md)
- [Metrics Collection](../02-architecture-packages/observability.md#metrics-collection)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
