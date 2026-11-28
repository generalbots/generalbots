# KB LIST COLLECTIONS 🟡 BETA

`KB LIST COLLECTIONS` lists the knowledge collections available to the session.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`KB LIST COLLECTIONS` is registered with `engine.register_fn` in `crates/botbasic_data/src/keywords/kb_statistics.rs`.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Registered as an engine function, so it is used as a call expression rather than a statement.

## Related

- [KB STATISTICS](./keyword-kb-statistics.md)
- [KB COLLECTION STATS](./keyword-kb-collection-stats.md)
- [KB DOCUMENTS COUNT](./keyword-kb-documents-count.md)
- [KB STORAGE SIZE](./keyword-kb-storage-size.md)
- [USE KB](./keyword-use-kb.md)
- [CLEAR KB](./keyword-clear-kb.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
