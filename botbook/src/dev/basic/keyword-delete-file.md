# DELETE FILE 🟡 BETA

`DELETE FILE` removes a file from bot storage.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
DELETE FILE "path"
```

## Example

```basic
DELETE FILE "inbox/old.txt"
```

## What it does

`DELETE FILE` deletes the named file. The catalog also exposes a unified `DELETE` form.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [`DELETE`](./keyword-delete.md)
- [DELETE](./keyword-delete.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [COPY](./keyword-copy.md)
- [MOVE](./keyword-move.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
