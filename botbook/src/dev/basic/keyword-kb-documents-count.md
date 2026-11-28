# KB DOCUMENTS COUNT 🟡 BETA

`KB DOCUMENTS COUNT` returns the number of documents in a collection.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`KB DOCUMENTS COUNT` is registered with `engine.register_fn` in `crates/botbasic_data/src/keywords/kb_statistics.rs`.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Registered as an engine function, so it is used as a call expression rather than a statement.

## Related

- [KB STATISTICS](./keyword-kb-statistics.md)
- [KB DOCUMENTS ADDED SINCE](./keyword-kb-documents-added-since.md)
- [KB STORAGE SIZE](./keyword-kb-storage-size.md)
- [KB LIST COLLECTIONS](./keyword-kb-list-collections.md)
- [CLEAR KB](./keyword-clear-kb.md)
- [USE KB](./keyword-use-kb.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
