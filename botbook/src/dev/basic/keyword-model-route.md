# MODEL ROUTE Keywords 🟡 BETA

The catalog exposes `USE MODEL` for model selection.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`USE MODEL` selects the model for the session; the routing helpers are not registered.

## Unregistered forms

`SET MODEL ROUTING`, `GET CURRENT MODEL` and `LIST MODELS` are absent from the closed catalog and must not be emitted.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `llm` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [USE MODEL](./keyword-use-model.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
