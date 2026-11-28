# ADD SUGGESTION / CLEAR SUGGESTIONS Keywords 🟡 BETA

`ADD SUGGESTION` offers a tappable reply in chat.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
ADD SUGGESTION "reply the user can tap"
```

## Example

```basic
ADD SUGGESTION "Check my order"
```

## What it does

`ADD SUGGESTION` publishes a reply string the user can tap instead of typing it.

## CLEAR SUGGESTIONS

`CLEAR SUGGESTIONS` takes no arguments and clears the suggestions for the session.

```basic
CLEAR SUGGESTIONS
```

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `chat` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- The companion `CLEAR SUGGESTIONS` removes the current list.

## Related

- [TALK](./keyword-talk.md)
- [HEAR](./keyword-hear.md)
- [CARD](./keyword-card.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
