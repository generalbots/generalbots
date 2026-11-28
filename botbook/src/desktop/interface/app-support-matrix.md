# Supported Matrix 🟢 GA

**What it is.** A generated view of the app registry: which apps exist, their status, their owner and whether the launcher shows them. The registry, not this page, is the authority.

**Open it.** Read the [generated app registry](./apps/generated/registry.md). The table on that page is produced from `all_apps()` in `botserver/src/apps/registry/` and from `registry/ownership.rs`.

**Do this.** Look up an app ID, read its `Status` and `Launcher` columns, then open the linked app page for the task steps.

![Desktop app map: Chat, Office, Tasks, Meet, Work apps, Settings and Help](../../assets/guides/desktop-map.svg)

## The build tiers

The source tree does not define a separate support tier per build. What it defines are Cargo features in `botserver/Cargo.toml` (for example `chat`, `drive`, `mail`, `sheet`, and the reduced `chat-drive` set) that decide which app code is compiled, plus a product configuration that decides which registered apps the shell advertises. A missing feature is not a preview: it means the app is not built into that binary.

## Apps per tier

| Registry column | Meaning | Use it for |
|---|---|---|
| `Status` | `Supported`, `Preview` or `Deprecated` from `registry/ownership.rs` | Deciding whether to rely on an app |
| `Launcher` | `Always`, `Preview` or `no` | Predicting whether the app icon appears |
| `Owner` | Owning area | Knowing where a change belongs |
| `Page` / `Screen` | Whether BotBook ships a page and an SVG screen | Finding documentation and artwork |

The generated registry lists every ID from `all_apps()`, including apps whose launcher entry is `no`.

## Complexity budget

`scripts/app_complexity_budget.toml` records ceilings, not snapshots, for `routes`, `js_modules` and `loc` per app. A metric may stay equal or fall. Raising a ceiling requires an owner note in that file or a code split; re-baseline with the script's `--update` flag.

## Ownership and deprecation

Each app has an owner in the registry. A `Deprecated` status means the ID still exists in the registry but is not a surface to build new work on. `scripts/gen_source_catalogs.py` regenerates the registry table — edit the registry and ownership source, not the generated page.

## Running the guards

1. From the repository root, run `python3 scripts/botbook_guards.py --check`.
2. Run the generator check for source catalogs to confirm the registry table matches the code.
3. If a row drifts, change the source and regenerate; do not hand-edit the generated table.

## Related

- [Generated app registry](./apps/generated/registry.md)
- [Suite apps](./apps/README.md)
- [Chapter overview](./README.md)
