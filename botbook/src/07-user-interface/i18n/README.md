# Localization (i18n) 🟡 BETA

**What it is.** One Fluent-style catalogue in `botlib/locales/`, one `Locale` type, and three consumers: the server, the suite shell and the login/cloud pages.

**Open it.** Read `botlib/locales/en/` for the English source of truth. Use the language picker in Settings to change the running app.

**Do this.** Add a key in English, mirror it into each shipped locale, use it from markup or JavaScript, then run `python3 scripts/i18n_lint.py --check`.

**Limits.** The parser supports flat keys, placeholders and `zero`/`one`/`other` blocks only. Logs and machine-readable payloads stay in English.

## Where the catalogues live

| Directory | Role |
|---|---|
| `botlib/locales/en/` | Source of truth; every key is authored here first |
| `botlib/locales/pt-BR/`, `es/`, `fr/`, `de/`, `ja/`, `ko/`, `zh-CN/`, `it/`, `ru/` | Translations; same topic-file family |
| `botui/ui/wizard/i18n/` | Wizard dictionaries, separate from this catalogue |
| `botapp/i18n/` | Native strings painted by the OS |

A locale exists if and only if its BCP-47 directory exists; `available_locales()` lists the directories it loaded. There is no second list to keep in sync.

### How the loader merges a locale directory

`LocaleBundle::load` parses every `*.ftl` file and merges into one flat map. The filename carries no meaning; `merge` is `HashMap::extend`, so a duplicate key is non-deterministic — the linter rejects duplicates. Missing files are not an error; those keys fall back to English. Splitting a catalogue therefore needs only a new file, no registration.

### Embedded vs. filesystem loading

| Mode | When | Behaviour |
|---|---|---|
| Embedded (`feature = "i18n"`) | Normal botserver build | `load_embedded()` merges embedded paths for the locale |
| Filesystem | Library builds without the feature | `load()` reads the directory passed to `i18n::init()` |

Embedding happens at compile time: editing an `.ftl` changes nothing until the binary is rebuilt. botserver calls `i18n::init_i18n(default_locales_path())` once at boot.

## The supported Fluent subset

The parser is a flat `key = value` reader, not a Fluent implementation.

### Messages and placeholders

```ftl
greeting = Hello, { $name }!
```

Keys are kebab-case. `#` starts a comment. A line without `=` continues the previous value. Both `{ $name }` and `{$name}` are substituted.

### Plural / select blocks

```ftl
admin-group-member-count = { $count ->
    [one] { $count } member
   *[other] { $count } members
}
```

`handle_plurals` finds the closing brace by depth; `select_plural_form` picks `[zero]` for 0 when present, `[one]` for 1 when present, and `*[other]` otherwise.

### What is *not* supported

Do not use functions (`NUMBER()`, `DATETIME()`), attributes, message references, terms, `[two]`/`[few]`/`[many]`, or raw text blocks. They render as literal text.

### What happens when an argument is missing

| Situation | Result |
|---|---|
| Key in neither locale nor English | `[the-key]`, with a warning |
| Placeholder argument absent | Placeholder stays literal |
| Rendered with no argument map | `{ … }` chunks containing `$` are stripped |

Always render plural keys with an argument map; use `translate` or `t_args`, not `i18n::get`.

## Coverage today

`en` is source and fallback. Coverage elsewhere is uneven: run `python3 scripts/i18n_report.py` (or `--json`, or `--app chat`) instead of quoting numbers from a page. A missing key is a silent English fallback, not a build error.

## Tooling

| Script | Purpose |
|---|---|
| `scripts/i18n_lint.py` | Gate; `--check` fails on violations beyond the shrinking baseline |
| `scripts/i18n_extract.py` | Translator handoff as JSON or CSV |
| `scripts/i18n_report.py` | Coverage report |
| `scripts/i18n_scan.py` | Finds hardcoded English text in UI surfaces |
| `scripts/i18n_pseudo.py` | Builds a pseudo-locale for overflow testing under `/tmp` |

Violation kinds include `DUPLICATE`, `CONFLICT`, `BAD_KEY`, `UNBALANCED`, `PLURAL_NO_OTHER`, `MISSING`, `PLACEHOLDER_MISMATCH` and `HARDCODED`. `vendor/` and `wizard/` are excluded from the `MISSING` scan because they do not consume this catalogue.

### The CI job

The `i18n` job in `.github/workflows/ci.yml` runs exactly two commands: `python3 scripts/i18n_lint.py --check` and `python3 scripts/i18n_pseudo.py --check`. The extract and report scripts are developer tools, not gates.

## Recipe: add a key

1. Author the key in the matching topic file under `botlib/locales/en/`.
2. Add the same key to each shipped locale; generate a handoff with `python3 scripts/i18n_extract.py --locale pt-BR --format csv --output /tmp/pt-BR.csv`.
3. No Rust change is needed: the server serves the union of its key list and `message_ids()`.
4. Use `data-i18n="key"` in markup, or `window.gbT("key", "English fallback")` in JS.
5. Run `python3 scripts/i18n_lint.py --check`.

## Recipe: add a language

```bash
mkdir -p botlib/locales/xx
cp botlib/locales/en/*.ftl botlib/locales/xx/
# translate the values in place — keep keys, placeholders and [one]/[other] labels
python3 scripts/i18n_report.py
python3 scripts/i18n_lint.py --check
```

Then rebuild (the catalogue is embedded), add the native name to `NATIVE_NAMES` in `botui/ui/cloud/js/i18n-switcher.js`, and add the code to `BUNDLED_LOCALES` for early boot. RTL languages need no extra file: the loaders set `<html dir="rtl">` for `ar`, `he`, `fa`, `ur`.

## Language-aware bot content

Bot content is not translated file by file. `load_system_prompt_for_channel` reads `PROMPT-{CHANNEL}.md`, then `PROMPT.md`, and appends a response-language instruction when the prompt does not state one. `ADD SUGGESTION … AS "<key>"` and `ADD SWITCHER … AS "<key>"` accept catalogue keys resolved for the session locale. Prompt filenames have no locale dimension; `PROMPT-pt-BR.md` is never read.

## What is deliberately not localized (yet)

| Content | Why it stays as-is |
|---|---|
| Log lines | Must remain greppable |
| JSON keys, provider codes, error envelopes | Machine-readable shape must not change |
| Channel identity data | Adapters resolve the bot's configured locale, not a person's preference |

## See also

- [i18n Server Surface](./server.md) — routes, negotiation, `LocalizedError`
- [i18n Client Runtime](./client.md) — `window.i18n`, attributes, formatters
- [i18n API](../../08-rest-api-tools/i18n-api.md) — the HTTP contract
- [Settings - User Preferences](../apps/settings.md) — the language picker
