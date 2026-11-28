# Suite Apps Status 🟡 BETA

<img src="../../../assets/guides/desktop-map.svg" alt="Where the desktop app catalog is shown">

> **Not a launcher app.** This is a status reference, not a suite surface.

<!-- botbook:not-an-app reason="generated status reference, not a suite app" -->

## What it is

Suite Apps Status records the counts derived from the app registry and points at the generated inventories instead of keeping a hand-written list.

## Open it

This is a documentation page. Open the [generated app registry](./generated/registry.md) for ids, titles, owners and visibility, or the [generated app cards](./generated/cards.md) for per-app summaries.

## Do this

| Fact derived from source | Value |
|---|---|
| Registry ids (`entries.rs` + `entries_extra.rs`) | **72** |
| `AppStatus::Supported` / `Preview` / `Hidden` / `Deprecated` | **26 / 44 / 1 / 1** |
| Hidden / deprecated ids | `research` / `clock` |
| `LauncherVisibility::Always` / `Preview` | **25 / 47** |

1. Check an id, owner and visibility in the [generated app registry](./generated/registry.md).
2. Check the support contract in the [Supported Matrix](../app-support-matrix.md).
3. Use the [generated app cards](./generated/cards.md) for the short per-app summary.

## Limits

- The maturity badge on an app page is an editorial label; `AppStatus` is the support contract. An app is GA only when it has an owner, docs, i18n keys, contract tests, a feature in every supported build and an on-call path.
- Non-catalog surfaces (`vibe-*` toolwindows, `admin`, `biometry`, `sales`, `vdi`) are shell views, not registry entries, so they are excluded from these counts.
- The counts above are read from `botserver/src/apps/registry/`; do not maintain an inventory by hand.

## Related

- [Generated registry](./generated/registry.md)
- [Generated cards](./generated/cards.md)
- [Supported Matrix](../app-support-matrix.md)
