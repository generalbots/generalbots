# RUN PYTHON / RUN JAVASCRIPT / RUN BASH 🟡 BETA

`RUN PYTHON`, `RUN JAVASCRIPT` and `RUN BASH` execute code in a sandbox.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

Each form runs the supplied source in the corresponding runtime and returns its output.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- The three names are separate catalog entries; the runtime decides the interpreter from the keyword used.

## Related

- [`GET`](./keyword-get.md)
- [`SAVE`](./keyword-save.md)
- [Code Sandbox Architecture](../02-architecture-packages/containers.md)
- [Security Features](../09-security/security-features.md)
- [Data Operations](./keywords-data.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
