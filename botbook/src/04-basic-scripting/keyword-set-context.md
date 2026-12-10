# SET CONTEXT 🟡 BETA

`SET CONTEXT "name" AS value` gives the model a named piece of background text
for the current session.

## Syntax

```basic
SET CONTEXT "announcements" AS announcement_text
```

The value is stored in the session cache under the user, session and context
name; it is not inserted into the knowledge base or the database. The `AS`
form is the registered syntax; `= value` is not.

## Example

```basic
resume = GET BOT MEMORY "resume"
SET CONTEXT "resume" AS resume
TALK "Ask me about the resume"
```

## Limits

- `SET CONTEXT` sets one named context at a time. Call it again for another
  name.
- The value must be text; objects should be serialized first.
- If no cache is configured, the value is not persisted and the call only logs.
- It is not a per-turn override: the context stays until it is replaced.

Implementation: `botserver/crates/botbasic_core/src/keywords/set_context.rs`.

See also [GET BOT MEMORY](./keyword-get-bot-memory.md) and
[the generated dialog reference](./generated/dialog.md).
