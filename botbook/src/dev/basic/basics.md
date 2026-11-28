# Dialog Basics 🟡 BETA

A BASIC tool answers a user by pairing `TALK` output with `HEAR` input.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
TALK "What is your name?"
HEAR name
```

## What it does

The smallest dialog is one `TALK` followed by one `HEAR`. Both forms are in the closed catalog; `TALK` has the exact signature `TALK "text"`.

## A minimal dialog

| Step | Keyword | Effect |
|---|---|---|
| Ask | `TALK` | Sends one message to the conversation |
| Wait | `HEAR` | Stores the reply in a variable |
| Answer | `TALK` | Sends the follow-up |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- `HEAR` holds the script thread in RUNTIME mode; see [Execution Modes](./execution-modes.md).

## Related

- [Execution Modes](./execution-modes.md)
- [Keywords Reference](./keywords.md)
- [Chapter Overview](./README.md)
- [Templates](./templates.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
