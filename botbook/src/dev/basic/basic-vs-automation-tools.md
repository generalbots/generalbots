# BASIC vs Automation Tools: A Practical Comparison 🟡 BETA

BASIC is the chat-native scripting surface; external automation tools are separate systems.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

BASIC keywords run inside the bot session and can speak through `TALK`; automation platforms are configured outside the bot and are not BASIC keywords.

## Comparison

| Concern | BASIC | External automation tool |
|---|---|---|
| Where it runs | Inside the bot session | Outside the bot |
| Chat output | `TALK` | Not a registered keyword |
| Authority | Closed keyword catalog | Vendor configuration |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- No comparison benchmark or pricing claim is made here; none is in the authority sources.

## Related

- [Keywords Reference](./keywords.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [WEBHOOK](./keyword-webhook.md)
- [Templates](./templates.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
