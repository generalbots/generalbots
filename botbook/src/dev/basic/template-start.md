# start.bas Template 🟡 BETA

`start.bas` runs once per session and commonly seeds the suggestion list.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
ADD SUGGESTION "Check my order"
```

## What it does

`ADD SUGGESTION` is registered and publishes a tappable reply; the session flag prevents the entry script from running again.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `chat` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- The exact Redis key format is an implementation detail and is not asserted here.

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)
