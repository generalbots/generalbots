# HEAR Keyword 🟡 BETA

`HEAR` pauses a script until the user replies.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`HEAR` stores the next user message in a variable and then continues the script. It does not re-run the statements above it.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- In RUNTIME mode the wait holds the script thread; see [Execution Modes](./execution-modes.md).

## Related

- [Execution Modes](./execution-modes.md)
- [TALK Keyword](./keyword-talk.md)
- [Dialog Basics](./basics.md)
- [Template Variables](./template-variables.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
