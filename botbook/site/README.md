# BotBook docs site (Astro)

A custom Astro shell for the General Bots book. It replaces mdBook's page chrome
with the visual language of `generalbots.org`: graph-paper canvas, Geist
headlines, mono eyebrows, hairline rules, and the orange accent from
`DESIGN-SYSTEM.md`.

**Status:** GB Lite, English, all 15 parts / 60 pages migrated. Standard, Ops and
Dev still live in their mdBook builds.

## Commands

```bash
npm install
npm run dev      # content + dev server at http://localhost:4321
npm run build    # content + static build + Pagefind index
npm run preview  # serve the built site
```

`npm run build` produces `dist/` (62 HTML pages, ~2.8 MB plus a ~600 KB
Pagefind index).

## How content is generated

The source of truth stays `botbook/editions/lite/toc.json`:

- `scripts/prepare-content.py` writes one Markdown file per page into
  `src/content/lite/en/` and a nav tree into `src/data/lite-nav.json`.
- `src/pages/lite/en/[...slug].astro` renders each page and computes
  previous/next from the nav tree.
- Generated content is gitignored. Never edit `src/content/`; edit the TOC and
  run `npm run content`.

Landing copy (`src/pages/lite/en/index.astro` and `src/pages/index.astro`) is
hand-authored English.

## URLs

The goal is parity with the current mdBook URLs:

```text
/lite/en/00-start-here/what-gb-lite-is.html
```

`astro.config.mjs` sets `build.format: "file"`. Astro emits the landing route as
`dist/lite/en.html`; `scripts/fix-routes.mjs` moves it to `dist/lite/en/index.html`
so it sits next to the chapter files.

## Search

Pagefind indexes only `div.prose-body[data-pagefind-body]`, so the sidebar,
breadcrumbs and chapter metadata never pollute results. The dialog is opened with
`Ctrl/Cmd+K`, `/`, or the header button.

`pagefind` is pinned to **1.3.0**. The 1.6 prebuilt binary crashes with
`Illegal instruction` on the Intel Atom x5-Z8350 used for local builds; 1.3.0
runs on that CPU. CI on newer hardware can move back to the latest release after
verifying the binary.

## Design references

- `generalbots.org` — grid paper, Geist / Geist Mono, uppercase mono eyebrows,
  oversized headlines, numbered columns, black CTA, prism accent.
- `DESIGN-SYSTEM.md` (repo root) — accent `#F28C28`, ink `#2C2C2C`, 4 px spacing,
  8/12/16 radii, focus ring as `box-shadow: 0 0 0 2px var(--accent-text)`,
  reduced-motion handling.

Everything is local: fonts and the gear illustration are copied into
`public/`, with no CDN requests.

## Publishing (not wired yet)

`dist/` is static and can be staged like the current book. Before pointing the
deploy at it, update the guards that currently assume mdBook output:

- `scripts/deploy_botbook_stage.sh` (`pages >= 780`, `searchindex-*.js`)
- `scripts/deploy_botbook.py` (root index digest, probe paths)
- `.github/workflows/ci.yml` (rebuild-and-compare step)

The Lite tree alone is 60 pages; a full cutover only makes sense after all four
books are ported.
