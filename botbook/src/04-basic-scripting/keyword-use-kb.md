# USE KB 🟡 BETA

`USE KB "name"` attaches a knowledge base collection to the current session.
Retrieval for later turns can then read it; the keyword itself does not answer a
question.

## Syntax

```basic
USE KB "product-docs"
```

The name must match a collection the bot owns. The keyword returns unit on
success and raises an error if the collection cannot be attached.

## Example

```basic
USE KB "policies"
TALK "Ask me about our policies"
```

## Limits

- `USE KB` takes one collection name. Attach several by calling it several
  times.
- It is session-scoped and does not change the bot's default retrieval setting.
- It does not create the collection. Ingest documents first with the Knowledge
  Base tools.
- The function forms `use_kb(...)` / `USE_KB(...)` exist for the compiler, but
  scripts should use the statement form.

Implementation: `botserver/crates/botbasic_data/src/keywords/use_kb.rs`
(`add_kb_to_session`).

See also [THINK KB](./keyword-think-kb.md),
[CLEAR KB](./keyword-clear-kb.md) and
[the generated KB reference](./generated/kb.md).
