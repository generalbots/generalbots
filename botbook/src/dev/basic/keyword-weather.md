# WEATHER / FORECAST Keywords 🟡 BETA

`WEATHER` retrieves current conditions for a place.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`WEATHER` and `FORECAST` are registered in `crates/botbasic_comms/src/keywords/weather.rs`.

## FORECAST

`FORECAST` is the registered companion for multi-day data.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `video` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
