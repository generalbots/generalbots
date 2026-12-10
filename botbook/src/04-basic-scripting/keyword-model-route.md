# MODEL ROUTE 🟡 BETA

These keywords select or configure the model used for a session. The page name
is descriptive; the runtime does not register a `MODEL ROUTE` keyword.

## Keywords

| Keyword | Effect |
|---|---|
| `USE MODEL "name"` | set the session's model |
| `SET MODEL ROUTING "strategy"` | set the session's routing strategy |
| `GET CURRENT MODEL` | return the session's model name |
| `LIST MODELS` | return the available models for the bot |

## Strategies

```basic
SET MODEL ROUTING "manual"
SET MODEL ROUTING "auto"
SET MODEL ROUTING "load-balanced"
SET MODEL ROUTING "fallback"
```

`manual` is the default. Any unrecognised string falls back to `manual`.
`load-balanced` currently selects the default model, and `fallback` also uses
the default. `auto` inspects the query text:

| Query hint | Model bucket |
|---|---|
| code, program, function, debug, error, syntax | `code` |
| analyze, explain, compare, evaluate, or more than 500 characters | `quality` |
| fewer than 100 characters, or hello/define/what is | `fast` |
| otherwise | `default` |

A bucket is used only when it exists in the bot's configured models.

## Configuration

Models are read from the bot configuration in Vault, one set per bucket:
`llm-model`, `llm-url`, `llm-key` for the default and
`llm-model-{name}`, `llm-url-{name}`, `llm-key-{name}` for a named bucket.
The list is the semicolon-separated model names passed to the router; the first
name becomes the default.

## Example

```basic
USE MODEL "code"
review = LLM "Review this function: " + source

USE MODEL "fast"
TALK "Review complete"
```

## Limits

- `USE MODEL` changes the session model; it is not a single-request override
  that resets afterwards.
- There is no `cost` or `quality` routing string. The router's strategies are
  the four above, and `quality` is a model bucket name, not a strategy.
- `GET CURRENT MODEL` and `LIST MODELS` are zero-argument functions; write them
  without parentheses.

Implementation: `botserver/crates/botbasic_ai/src/keywords/model_routing/`.

See also [USE MODEL](./keyword-use-model.md) and
[the generated agent reference](./generated/agent.md).
