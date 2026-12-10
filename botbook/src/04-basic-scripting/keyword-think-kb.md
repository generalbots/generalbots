# THINK KB 🟡 BETA

`THINK KB "query"` runs a knowledge-base search that also consolidates what it
finds. It returns a map, not a chat reply.

## Syntax

```basic
result = THINK KB "what changed in the refund policy?"
```

The result contains `results` (the matched records) and
`consolidation_insights` (the consolidated view). The caller decides what to do
with them.

## Example

```basic
result = THINK KB "summarize the onboarding steps"
TALK "Matches: " + LEN(result.results)
TALK "Insights: " + LEN(result.consolidation_insights)
```

## Limits

- `THINK KB` takes one query string. It does not accept a collection name; use
  `USE KB` first to scope the session.
- The search is asynchronous under the hood but the keyword blocks the script
  thread until it finishes.
- It returns a map; it does not print or stream an answer.
- Use `FIND` for a plain retrieval and `LLM` to compose a user-facing answer.

Implementation: `botserver/crates/botbasic_data/src/keywords/think_kb/`.

See also [USE KB](./keyword-use-kb.md) and
[the generated KB reference](./generated/kb.md).
