# Templates 🟡 PREVIEW - Bot Templates

<img src="../../../assets/suite/templates-app-screen.svg" alt="Bot Templates screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where bot templates fit in the desktop">

> **Not a launcher app.** The launcher entry named `templates` is the channel message catalog; this page documents the separate bot starter templates.

<!-- botbook:not-an-app reason="not in the catalogue — the launcher entry for templates is `templates`" -->

## What it is

Templates documents the shipped bot starter templates (`bottemplates/`), which are a different catalog from the `templates` registry app for channel messages.

## Open it

There is no tile for this page. To reach the launcher catalog, open [Message Templates](./templates.md) from the launcher; bot starter templates are repository content rather than a suite surface.

## Do this

| Task | Where to look |
|---|---|
| Channel message templates | [Message Templates](./templates.md) (`templates` registry id) |
| Bot starter templates | `bottemplates/` in the repository |
| Published bot templates | [AI OS marketplace](../../../dev/ai-os/marketplace.md) |
| Suite overview | [Suite apps](./README.md) |

1. Decide which catalog you need: channel messages use the `templates` app, bot starters are repository content.
2. For channel messages, open [Message Templates](./templates.md) and use **Create Template**.
3. For bot starters, read the template sources under `bottemplates/`; they are not launched from the desktop.

## Limits

- No `templates-app` id exists in `all_apps()`; the only templates id is `templates`.
- This page has no UI module of its own in `botui/ui/suite/`.

## Related

- [Suite apps](./README.md)
- [AI OS marketplace](../../../dev/ai-os/marketplace.md)
