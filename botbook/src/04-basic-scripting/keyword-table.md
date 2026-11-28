# TABLE Keyword 🟡 BETA

`TABLE` is not a registered BASIC keyword.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`crates/botbasic_data/src/keywords/table_definition/` parses `tables.bas` at compile time; it registers no `TABLE` keyword, and the closed catalog has no such entry.

## Limits

- No registration exists, so no Cargo feature enables this keyword.
- The schema is declared in `tables.bas`, not emitted from a keyword.

## Related

- [FIND](./keyword-find.md)
- [SAVE](./keyword-save.md)
- [INSERT](./keyword-insert.md)
- [UPDATE](./keyword-update.md)
- [DELETE](./keyword-delete.md)
- [config.csv](../10-configuration-deployment/config-csv.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
