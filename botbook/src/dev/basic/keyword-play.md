# PLAY 🟡 BETA

`PLAY` starts playing media for the session.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`PLAY` is registered as `["PLAY", "$expr$"]` with a `PLAY WITH OPTIONS` variant and the `STOP`, `PAUSE`, `RESUME`, `PREVIEW` companions (`crates/botbasic_comms/src/keywords/play/play_keyword.rs`).

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `meet` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [SEND FILE](./keyword-send-mail.md)
- [TALK](./keyword-talk.md)
- [UPLOAD](./keyword-upload.md)
- [DOWNLOAD](./keyword-download.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
