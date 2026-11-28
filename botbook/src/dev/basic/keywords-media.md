# Media & Messaging Keywords 🟡 BETA

Media keywords describe or transcribe uploaded files.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
text = DESCRIBE IMAGE "inbox/photo.jpg"
```

## What it does

The catalog registers `DESCRIBE IMAGE`, `DESCRIBE VIDEO` and `SPEECH TO TEXT`, together with `QR CODE`.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `DESCRIBE IMAGE` | Text description of an image |
| `DESCRIBE VIDEO` | Text description of a video |
| `SPEECH TO TEXT` | Transcription of audio |
| `QR CODE` | Generate a QR image |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `llm` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- `CLASSIFY` is deliberately absent from the catalog; only the published forms are available.

## Related

- [PLAY](./keyword-play.md)
- [QR CODE](./keyword-qrcode.md)
- [SEND SMS](./keyword-sms.md)
- [Universal Messaging](./universal-messaging.md)
- [SEND MAIL](./keyword-send-mail.md)
- [TALK](./keyword-talk.md)
- [File Operations](./keywords-file.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
