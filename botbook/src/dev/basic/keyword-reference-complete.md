# Complete Keyword Reference 🟡 BETA

The closed catalog is the authority for which BASIC keywords exist.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
TALK "Order confirmed"
```

## What it does

`botserver/src/basic/keywords/keyword_reference.rs` publishes exact signatures for the keywords a generated automation realistically uses; `get_all_keywords()` in `mod.rs` is the closed set.

## Verified signatures

| Keyword | Exact form |
|---|---|
| `TALK` | `TALK "text"` |
| `SET` | `SET name = expression` |
| `GET` | `GET FROM table WHERE condition` |
| `SAVE` | `SAVE record TO table` |
| `SEND MAIL` | `SEND MAIL "to@x.com", "subject", "body", "attachments"` |
| `SET SCHEDULE` | `SET SCHEDULE "0 9 * * 1"` |
| `READ TEXT` | `text = READ TEXT "inbox/report.pdf"` |
| `DOWNLOAD` | `DOWNLOAD "url", "path"` |

The complete table is in [Generated BASIC Reference](./generated/index.md).

## Control flow

`IF … THEN … ELSE … END IF`, `FOR EACH … NEXT`, `WHILE … WEND`, `SWITCH … CASE … DEFAULT … END SWITCH`, `ON ERROR RESUME NEXT …`, and `CALL "procedure"`.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Names without a published signature are listed in the catalog but have no documented argument order here.
- Keywords absent from both sources are unavailable; this page does not carry them forward.

## Related

- [Generated BASIC Reference](./generated/index.md)
- [Generated BASIC reference](./generated/index.md)
- [Grammar summary](./generated/grammar-summary.md)
- [Chapter 4: BASIC Scripting](./README.md)
