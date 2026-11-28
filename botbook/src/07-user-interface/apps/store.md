# App Store 🟡 PREVIEW

<img src="../../assets/suite/store-screen.svg" alt="App Store screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where App Store appears in the General Bots desktop">

## What it is

App Store browses, installs and manages applications for the desktop (registry description for `store`).

## Open it

The registry lists `store` as preview-only. Turn on **Preview mode**, click **Start**, type **App Store** and select its tile; see [Find an app](../../desktop/01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Open the store | **App Store** |
| Find an app | **Search the store...** |
| Check loading | **Loading the store…** |

1. Open **App Store**.
2. Use **Search the store...** to find an application.
3. Wait for **Loading the store…** to clear before choosing an entry.

## Limits

- Preview-only: the registry assigns `store` to `LauncherVisibility::Preview`.
- The shipped markup declares the search field and the loading state; no further labelled control is present in `botui/ui/suite/store/`.

## Related

- [Desktop](./desktop.md) — virtual desktop connection
- [Preview apps](../../12-ecosystem-reference/README.md#preview_apps)
- [Suite apps](./README.md)
