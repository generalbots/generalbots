# BotBook docs site (Astro)

A custom Astro shell for the General Bots book. It replaces mdBook's page chrome
with the visual language of `generalbots.org`: graph-paper canvas, Geist
headlines, mono eyebrows, hairline rules, and the orange accent from
`DESIGN-SYSTEM.md`.

**Status:** all four books (Lite, Standard, Ops, Dev) are migrated in English —
236 pages, 59 parts — before any translation work.

## Commands

```bash
npm install
npm run dev      # content + dev server at http://localhost:4321
npm run build    # content + static build + Pagefind index
npm run preview  # serve the built site
```

`npm run build` produces `dist/` and a Pagefind index over every chapter.

## How content is generated

The source of truth stays `botbook/editions/<book>/toc.json`:

- `scripts/prepare-content.py` writes one Markdown file per page into
  `src/content/<book>/en/` and a shared nav tree into `src/data/nav.json`.
- `src/pages/[book]/en/[...slug].astro` renders each page and computes
  previous/next within its book.
- Generated content is gitignored. Never edit `src/content/` or `src/data/`;
  edit the TOC and run `npm run content`.

The English bodies in Standard, Ops and Dev were rebuilt from the legacy
chapters in a one-time pass: headings, lists, tables and complete code fences
are kept, each page selects a specific section of its source, and no two pages
share the same text. `toc.json` is now the source of truth for every page.

Book names, headlines and landing copy live in `src/lib/books.ts`.

## URLs

The goal is parity with the current mdBook URLs:

```text
/lite/en/00-start-here/what-gb-lite-is.html
/standard/en/02-talk/chat.html
/ops/en/01-install/cloud-server.html
/dev/en/01-the-machine/network-contract.html
```

`astro.config.mjs` sets `build.format: "file"`. Astro emits a landing route as
`dist/standard/en.html`; `scripts/fix-routes.mjs` moves it to
`dist/standard/en/index.html` and also creates the `/<book>/` redirect pages
that point at `/<book>/en/`.

## Search

Pagefind indexes only `div.prose-body[data-pagefind-body]`, so the sidebar,
breadcrumbs and chapter metadata never pollute results. Each result carries the
book and part labels. The dialog is opened with `Ctrl/Cmd+K`, `/`, or the header
button, and covers all four books.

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

## Verification

```bash
npm run build
python3 scripts/verify-site.py
```

`verify-site.py` checks the chapter count per book (60/60/60/56), one `<h1>`
per page, `lang="en"`, every internal link, the Pagefind index, and that no
placeholder text survived.

## Publishing (not wired yet)

`dist/` is static and can be staged like the current book. Before pointing the
deploy at it, update the guards that currently assume mdBook output:

- `scripts/deploy_botbook_stage.sh` (`pages >= 780`, `searchindex-*.js`)
- `scripts/deploy_botbook.py` (root index digest, probe paths)
- `.github/workflows/ci.yml` (rebuild-and-compare step)
