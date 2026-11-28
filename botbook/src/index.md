# General Bots Documentation

Four guides. Pick the one that matches what you are doing today.

<img src="./assets/guides/guide-map.svg" alt="Four guides: GB Lite for beginners, Desktop for all apps, Admin for operators, Dev for builders.">

| Guide | Read it when | Starts at |
|---|---|---|
| **GB Lite** | You use a desktop assistant and want to ask questions, keep files and change settings. No technical background needed. | [GB Lite](./lite/index.md) |
| **Desktop** | You use the full suite and need to find an app, do a task or check what an app can do. | [Desktop](./desktop/index.md) |
| **Admin** | You install, secure, connect, back up or scale a server. | [Admin](./admin/index.md) |
| **Dev** | You write scripts, call the API, extend an app or read generated reference. | [Dev](./dev/index.md) |

Each page has one reader and one job. Pages that are generated from source code
are marked as such and are never edited by hand.

## What ships today

The product version is **7.1.2** (`Cargo.toml`). The app registry has **72 apps**;
their status comes from `botserver/src/apps/registry/`, not from prose. Plans and
open work live in [GitHub issues](https://github.com/generalbots/generalbots/issues).

Reference that is generated from code: [app registry](./07-user-interface/apps/generated/registry.md),
[app cards](./07-user-interface/apps/generated/cards.md),
[version matrix](./12-ecosystem-reference/generated/versions.md),
[API reference](./08-rest-api-tools/generated/README.md),
[schema](./12-ecosystem-reference/schema.md) and
[what shipped](./what-shipped.md).

## Conventions

- A status marker in an app page title tells you if it is supported or still changing.
- Commands and configuration flags come from code. If a value is not in the source,
  it is not documented here.
- Older addresses keep working; they point at the guide that replaced them.
