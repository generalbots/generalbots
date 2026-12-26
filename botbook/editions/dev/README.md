# Dev BotBook — multilingual build

Status: scaffold. The TOC and screen-atlas localization pipeline are in place; the
page content still needs to be written/migrated.

## Languages

Use the same ten language codes as `generalbots.org`:

```text
en  pt  es  fr  de  it  ja  ko  ru  zh-cn
```

These are the codes in `generalbots.org/js/i18n.js`, not the internal
`botlib/locales` names. Do not use `pt-BR` or `zh-CN` in public docs URLs.

Publishing paths:

```text
/dev/en/
/dev/pt/
/dev/es/
/dev/fr/
/dev/de/
/dev/it/
/dev/ja/
/dev/ko/
/dev/ru/
/dev/zh-cn/
```

## TOC

The canonical TOC is `botbook/editions/dev/toc.json`. `BOTBOOK` in the
commands below stands for:

```bash
BOTBOOK="cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools --"
```

It uses stable IDs and one title per locale. A generator produces:

```text
SUMMARY.md          # en
SUMMARY.pt.md
SUMMARY.es.md
SUMMARY.fr.md
SUMMARY.de.md
SUMMARY.it.md
SUMMARY.ja.md
SUMMARY.ko.md
SUMMARY.ru.md
SUMMARY.zh-cn.md
```

Commands (Rust `botbook-tools` binary from the repository root):

```bash
BOTBOOK="cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools --"
$BOTBOOK gen_botbook_dev_toc
$BOTBOOK gen_botbook_dev_toc --check
$BOTBOOK gen_botbook_dev_toc --stats
```

Do not hand-edit ten `SUMMARY` files. Edit `toc.json`.

## Build

```bash
$BOTBOOK build_botbook_dev_i18n
$BOTBOOK build_botbook_dev_i18n --locale pt
```

Output lands in `botbook/book/dev/<locale>/`. The root book links to the
edition from `botbook/src/dev-edition.md`.

`scripts/botbook_reindex.sh` builds the root book and all ten Dev locales in
one pass, so CI and deploy always carry the same verified artifact.

## Screen atlas

Every real UI screen gets an SVG screen reference, and every SVG gets one
variant per language.

Source:

```text
botbook/src/common/screen-atlas/
  screens.json
  labels.json
  templates/*.svg
  dist/<locale>/*.svg
```

`templates/*.svg` use `{{key}}` placeholders. `labels.json` holds the ten
translations. The generator renders one SVG per locale:

```bash
$BOTBOOK gen_screen_atlas_i18n
$BOTBOOK gen_screen_atlas_i18n --check
$BOTBOOK gen_screen_atlas_i18n --stats
```

Current sample: `lite-assistant-chat`, generated in all ten languages.

Rules:

- English is the canonical authoring language.
- Technical names such as `Drive`, `WhatsApp`, `REST`, `WebSocket`, `BASIC`,
  `MCP`, `RBAC`, `CLI`, and `SLO` may stay untranslated.
- Every screen reference must point to the real UI source in `screens.json`.
- Screens that are hidden in a product tier must not appear in that tier's book.
- The screen atlas is structural; screenshots remain the visual reference.

## Best approach for mdBook

mdBook has no native multilingual support. Do not fork the content tree.

Enterprise shape:

1. Keep one canonical English source tree.
2. Keep one stable TOC with IDs and locale titles.
3. Generate one `SUMMARY.md` per locale from that TOC.
4. Use a gettext-based content translation flow (`mdbook-i18n-helpers`) for page
   prose, with English fallback.
5. Build one mdBook output per locale from a staged source tree.
6. Share the theme and assets; swap only the locale strings and CSS direction
   when needed.
7. Publish each locale under its language code.
8. Add a language switcher in the custom `theme/` header.
9. Fail CI when:
   - a locale is missing a TOC title,
   - a SUMMARY file is stale,
   - a screen label is missing,
   - a localized SVG is stale,
   - a locale build fails.

This keeps ten languages from becoming ten divergent books.
