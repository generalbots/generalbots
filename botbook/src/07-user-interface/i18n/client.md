# i18n Client Runtime 🟡 BETA

**What it is.** The browser-side loaders that turn catalogue keys into visible text: `window.i18n` in the suite, a smaller copy on login and cloud pages.

**Open it.** Read `botui/ui/suite/js/i18n.js`, `botui/ui/cloud/js/i18n-lite.js` and `botui/ui/suite/js/i18n-format.js`.

**Do this.** Mark up with `data-i18n*`, use `window.gbT` in JS, and listen for `localeChanged` when you build your own DOM.

**Limits.** Only the attributes listed below are recognised. An invented `data-i18n-*` name does nothing.

| Surface | File | Loaded by |
|---|---|---|
| Suite | `botui/ui/suite/js/i18n.js` | `desktop.html`, with `app-i18n.js` and `i18n-format.js` |
| Login and cloud | `botui/ui/cloud/js/i18n-lite.js` | Login and cloud pages, with `i18n-switcher.js` |

## Why `i18n-lite.js` exists

The suite loader assumes the desktop shell and is served by the suite router. The login router serves `/js/*` from `login/js` with a `cloud/js` fallback, so the suite bundle is not reachable there. One smaller loader in `cloud/js/` covers both routers against the same endpoints.

| Difference | Suite | Lite |
|---|---|---|
| Cache key | `gb-i18n-cache-<locale>-<build>` | `gb-i18n-lite-<locale>` |
| Persists preference | Yes, best effort | No; local storage only |
| Reads server preference on boot | Yes, when local storage is empty | No |
| `data-i18n-label` | No | Yes |
| `formatRelativeTime` | Yes | No |
| Sends `Accept-Language` | No | Yes |

Both keep a one-hour TTL and fall back to English.

## `window.i18n`

| Method | Effect |
|---|---|
| `t(key, params)` | Translated value, or the key when missing |
| `tOr(key, fallback, params)` | Fallback when the key is missing |
| `init()` | Idempotent; both loaders call it |
| `setLocale(locale)` | Switch, re-render and announce |
| `getLocale()` | Active locale |
| `getAvailableLocales()` | From `/api/i18n/locales` |
| `translatePage(root?)` | Translate a subtree |
| `translateElement(el)` | Translate one node |
| `clearCache()` | Drop cache entries (suite) |

`window.gbT` is `tOr` under a short name, for strings built in JavaScript. Markup uses `data-i18n`; JavaScript uses `gbT` or `tOr`, so a missing key never leaks an identifier into generated text.

## The `data-i18n*` attribute list

| Attribute | Writes to | Supported by |
|---|---|---|
| `data-i18n="key"` | `textContent` | both |
| `data-i18n-html="key"` | `innerHTML`, opt-in | both |
| `data-i18n-placeholder="key"` | `placeholder` | both |
| `data-i18n-title="key"` | `title` | both |
| `data-i18n-aria-label="key"` | `aria-label` | both |
| `data-i18n-value="key"` | `value` | both |
| `data-i18n-label="key"` | `label` | lite only |
| `data-i18n-params='{"count":3}'` | Arguments for that key | both |
| `data-i18n-document-title="key"` | `document.title` | both |

Substitution is textual: both `{ $count }` and `{$count}` become the value.

### Dynamically injected DOM

The suite loader re-translates on `htmx:afterSwap` and `htmx:afterSettle` and watches `document.body` with a `MutationObserver`; the lite loader also watches mutations. Code that replaces markup wholesale must call `window.i18n.translatePage(node)` or re-render on `localeChanged`.

## The `localeChanged` event

Both loaders dispatch a `CustomEvent` on `window` after a switch and after the first successful load:

```javascript
window.addEventListener("localeChanged", (event) => {
  const locale = event.detail.locale;
  rerenderMyOwnDom();
});
```

The suite loader also dispatches `i18n:localeChanged` with the same detail. `setLocale` updates `<html lang>` and `<html dir>` (`rtl` for `ar`, `he`, `fa`, `ur`).

## Formatters

`i18n-format.js` adds `Intl`-based helpers: `formatDate`, `formatNumber`, `formatCurrency` (default USD) and `formatRelativeTime` (suite only). A bad value or unsupported locale returns the input as a string rather than throwing.

## Locale detection and caching (suite)

1. Read `/api/product` for the build version, which forms the cache key.
2. Fetch `/api/i18n/locales` and adopt that list.
3. Pick the locale: `localStorage["gb-locale"]`, then `GET /api/i18n/preference`, then the browser language, then `en`.
4. Load the dictionary from the one-hour cache or `GET /api/i18n/<locale>`.
5. Translate the page, install observers, dispatch `localeChanged`.

Settings calls `window.i18n.setLocale` directly, so a language change needs no reload. `translations.js` is a compatibility shim delegating to `i18n.js`.

## The language switcher (login / cloud)

`i18n-switcher.js` mounts a `<select>` at each `[data-i18n-switcher]`; when a page declares none but has `.mgmt-topbar-actions`, it appends there. Labels come from `NATIVE_NAMES`, so a new locale needs an entry or the raw code is shown.

## The desktop shell: suite JS, tray, splash and native dialogs

| Surface | Painted by | Catalogue |
|---|---|---|
| Suite apps and JS-built chrome | Webview | `botlib/locales/<locale>/*.ftl` via `window.gbT` |
| Tray menu, splash line, native Save dialog | OS, `botapp` | `botapp/i18n/<locale>.json` |
| Wizard content | Webview | `botui/ui/wizard/i18n/<locale>.js` |

### Suite JS: always go through `window.gbT`

Use `window.gbT(key, "English fallback")` so a missing entry still renders a sentence. Keys are kebab-case and surface-prefixed; generic verbs reuse `action-*`. New keys go into `botlib/locales/en/desktop.ftl` plus the other locales.

### Native strings: `botapp/i18n/*.json`

`botapp` embeds one JSON file per locale with `include_str!`. Resolution is `GB_LOCALE`, then `LC_ALL`, `LANG`, then `en`; regional tags are normalised and missing keys fall back per key. Adding a locale means copying `botapp/i18n/en.json`, translating values and listing the file in `CATALOGUES` — a test fails on a gap. Bundle metadata is not translatable.

### Content that is not UI

Prompts, template suggestions and skill instructions carry the language contract; the model translates at answer time. See [What is deliberately not localized](./README.md#what-is-deliberately-not-localized-yet).

## See also

- [Localization (i18n)](./README.md) — catalogue and tooling
- [i18n Server Surface](./server.md) — the endpoints these loaders call
- [i18n API](../../08-rest-api-tools/i18n-api.md) — the HTTP reference
