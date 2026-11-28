# BotBook style

This is the naming and page contract for the four self-contained books. The
source of truth for page placement is `botbook/ia-map.yml`; this file is the
source of truth for how a page is named, titled and linked. The checker is
`scripts/botbook_style.py --check`.

## Books and paths

The first path segment is always one of `lite`, `desktop`, `admin`, `dev`.
A book may be flat (`guide/NN-page.md`) or chaptered
(`guide/NN-chapter/NN-page.md`); maximum depth is three segments below
`botbook/src/`.

- File names are kebab-case: `NN-page.md` or `page.md` inside a chapter.
- No dates, emoji, spaces, uppercase letters or underscores in file names.
- `index.md` is a guide cover. `README.md` is allowed only as a chapter index.
- No `NN-topic/` legacy folder is a published page. Legacy paths survive only
  as redirect sources (see `botbook/redirects.caddy`).

## Titles

- One level-1 heading (`# Title`), sentence case.
- No version numbers and no status words in the title. Status is a separate
  marker and uses exactly `GA`, `Preview` or `Deprecated`.
- No `Chapter N` prefix and no emoji in titles.

## Navigation

- Four tabs in this order: Lite, Standard, Admin, Dev (source folders `lite/`, `desktop/`, `admin/`, `dev/`).
- Maximum three levels; each chapter has an index page.
- Lite contains exactly its seven task pages and nothing from a legacy tree.
- A page belongs to exactly one book.

## Cross-links

- Links between pages are relative.
- Every page ends with a `## Related` section containing at least one link.
- A cross-guide link uses the canonical page of the other guide.

## Templates

`botbook/templates/` holds four starting shapes; new pages copy the one that
matches their job:

| Template | Use |
|---|---|
| `guide-1-task.md` | One task per page, ≤ 600 words, numbered steps, one screenshot, "If it goes wrong" |
| `guide-2-app.md` | What it is / Open it / Do this / Settings / Limits / Related |
| `guide-3-runbook.md` | When to use / Prerequisites / Steps (copy-paste) / Verify / Rollback |
| `guide-4-concept.md` | Concept / How it works / Code / Reference / Next |

## Scope of the checker

`scripts/botbook_style.py --check` enforces this contract on the four new guide
roots. The legacy `NN-topic/` tree is exempt until its pages are moved;
`--legacy` includes it for a progress report, and `--self-test` proves the
checker rejects a deliberately broken fixture.
