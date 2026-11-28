# Data Sync Tools 🟡 BETA

Data-sync tools are example scripts, not a registered `SYNCHRONIZE` keyword.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

The scripts use catalogued keywords such as `GET HTTP`, `FIND`, `INSERT` and `UPDATE`; the `SYNCHRONIZE` registration is empty and is therefore unavailable.

## Verified vocabulary

| Operation | Keyword |
|---|---|
| Read remote data | `GET HTTP` |
| Find local rows | `FIND` |
| Add rows | `INSERT` |
| Change rows | `UPDATE` |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- `register_synchronize_keywords` has an empty body, so no SYNCHRONIZE keyword exists at run time.

## Related

- [WEBHOOK](./keyword-webhook.md)
- [ON](./keyword-on.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [Generated BASIC reference](./generated/index.md)
- [Consolidated Examples](./examples-consolidated.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
