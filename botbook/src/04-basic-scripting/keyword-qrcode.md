# QR CODE 🟡 BETA

`QR CODE` renders a QR image into the bot's drive and returns its path.

## Syntax

```basic
path = QR CODE data
path = QR CODE data, size
```

`data` is the text or URL to encode. `size` is the image edge in pixels and
defaults to 256. The result is the stored image path, suitable for `SEND FILE`.

## Example

```basic
url = "https://example.com/profile/" + user_id
path = QR CODE url, 400
SEND FILE path
```

## Limits

- There are one- and two-argument forms. The old three-argument
  `QR CODE data, size, output_path` is not registered; choose the output by
  moving or copying the returned path.
- Only text/URL payloads are encoded. A payment or check-in scheme is your
  payload format; the keyword does not implement one.
- Generation runs on a worker with a 30-second timeout.
- The returned path is a drive object, not a host file path.

Implementation: `botserver/crates/botbasic_ai/src/keywords/qrcode.rs`
(`register_qr_code_keyword`, `register_qr_code_with_size_keyword`).

See also [SEND MAIL](./keyword-send-mail.md) and
[the generated media reference](./generated/media.md).
