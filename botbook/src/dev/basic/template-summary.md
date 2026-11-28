# generate-summary.bas Template 🟡 BETA

A summary tool asks the model for text with `LLM` and delivers it with `TALK`.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
summary = LLM "Summarize the last messages"
TALK summary
```

## What it does

Both names are in the closed catalog; `LLM` has the exact call form `answer = LLM "prompt"`.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `llm` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
