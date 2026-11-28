# Chapter 4: BASIC Scripting 🟡 BETA

Chapter 4 covers the BASIC language used to write General Bots tools.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
TALK "Hello from a tool"
```

## What it does

BASIC is the scripting language a bot runs for a tool or an event. This chapter points to the verified keyword reference, the execution modes and the template examples.

## In this chapter

| Topic | Page |
|---|---|
| Dialog basics | [BASIC Basics](./basics.md) |
| Execution modes | [Execution Modes](./execution-modes.md) |
| Keyword catalog | [Keyword Reference](./keywords.md) |
| Exact signatures | [Generated BASIC Reference](./generated/index.md) |
| Templates | [Template Examples](./templates.md) |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- A keyword is available only when it appears in the closed catalog or a keyword registration site.
- Generated reference pages under `generated/` are produced from source and are not edited by hand.

## Related

- [BASIC Basics](./basics.md)
- [Execution Modes](./execution-modes.md)
- [Keyword Reference](./keywords.md)
- [Generated BASIC Reference](./generated/index.md)
- [Template Examples](./templates.md)
- [Basics](./basics.md)
- [Keywords Reference](./keywords.md)
- [Templates](./templates.md)
- [Universal Messaging](./universal-messaging.md)
- [TALK](./keyword-talk.md)
- [HEAR](./keyword-hear.md)
- [SET CONTEXT](./keyword-set-context.md)
- [USE KB](./keyword-use-kb.md)
- [GET/SET BOT MEMORY](./keyword-get-bot-memory.md)
- [GET/SET USER MEMORY](./keyword-get-user-memory.md)
- [GET](./keyword-get.md)
- [SAVE](./keyword-save.md)
- [FIND](./keyword-find.md)
- [POST](./keyword-post.md)
- [PUT](./keyword-put.md)
- [DELETE](./keyword-delete-http.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [UPLOAD](./keyword-upload.md)
- [Chapter 4: BASIC Scripting](./README.md)
