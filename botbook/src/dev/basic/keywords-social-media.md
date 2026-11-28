# Social Media Keywords 🟡 BETA

Social media keywords post and read content on configured channels.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

The social module registers `POST TO`, `POST TO … AT`, `GET POSTS`, `GET METRICS` and `DELETE POST`.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `POST TO` | Publish a post |
| `POST TO … AT` | Schedule a post |
| `GET POSTS` | List posts |
| `GET METRICS` | Read engagement figures |
| `DELETE POST` | Remove a post |

## Limits

- Registered at `crates/botbasic_comms/src/keywords/social/`; it is not part of the closed generator catalog, so the runtime help is authoritative for its arguments.
- Available only when the `social` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- Platform names are configuration values, not keyword arguments; none are invented here.

## Related

- [SET SCHEDULE](./keyword-set-schedule.md)
- [Template Variables](./template-variables.md)
- [SEND TEMPLATE](./keywords.md)
- [GET BOT MEMORY](./keyword-get-bot-memory.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
