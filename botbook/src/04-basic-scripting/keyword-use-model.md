# USE MODEL 🟡 BETA

`USE MODEL "name"` sets the model bucket for the current session. It returns a
confirmation string or raises an error if the session model cannot be stored.

## Syntax

```basic
USE MODEL "code"
answer = LLM "Review this function: " + source
```

The name is looked up in the bot's configured model buckets. A bucket is
configured with `llm-model-{name}`, `llm-url-{name}` and `llm-key-{name}` in
Vault; the default bucket uses the unsuffixed keys (`llm-model`, `llm-url`,
`llm-key`).

## Example

```basic
USE MODEL "quality"
summary = LLM "Summarize this contract: " + contract

USE MODEL "fast"
TALK "Summary ready"
```

## Limits

- The selection is stored on the session; it applies to later turns until it is
  changed again. It is not a one-shot override.
- The model name is not validated against the configured list at call time; an
  unknown bucket fails when the pipeline tries to use it.
- Routing is a separate setting: `SET MODEL ROUTING "auto"` can override which
  bucket a query uses.
- `USE MODEL` is a statement, not an expression. Do not write
  `model = USE MODEL "fast"`.

Implementation: `botserver/crates/botbasic_ai/src/keywords/model_routing/from_config.rs`
(`use_model_keyword`).

See also [MODEL ROUTE](./keyword-model-route.md) and
[the generated agent reference](./generated/agent.md).
