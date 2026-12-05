# BotBook docs site (Astro)

A custom Astro shell for the General Bots book. It replaces mdBook's page chrome
with the visual language of **generalbots.org**: the `--id-*` identity tokens from
`DESIGN-SYSTEM.md` (canvas `#050505`, ink `#ededed`, 1px `#262626` borders,
Geist / Geist Mono, grayscale accent), the 56px glass header, mono eyebrows,
hairline rules and the oversized hero card.

**Status:** all four books (Lite, Standard, Ops, Dev) are English and live in the
new shell (236 pages), and the previous book's chapter tree is recovered at its
original URLs (766 more pages). Pagefind indexes 1,003 pages.

## Commands

```bash
npm install
npm run dev      # content + dev server at http://localhost:4321
npm run build    # content + static build + Pagefind index
npm run preview  # serve the built site
```

`npm run build` produces `dist/` and a Pagefind index over every chapter.

## How content is generated

The source of truth stays `botbook/editions/<book>/toc.json` for the four books,
and `botbook/src/SUMMARY.md` for the recovered reference:

- `scripts/prepare-content.py` writes one Markdown file per page into
  `src/content/<book>/en/`, a shared nav tree into `src/data/nav.json`, and
  mirrors `botbook/src/assets` into `public/assets`.
- `src/pages/[book]/en/[...slug].astro` renders the four editions.
- `src/pages/[...legacy].astro` renders the recovered book at the original
  paths (`/01-getting-started/overview.html`, …), rewriting `.md` links to the
  published `.html` addresses and dropping links to pages the old SUMMARY never
  published.
- Generated content is gitignored. Never edit `src/content/`, `src/data/` or
  `public/assets/`; edit the TOC/SUMMARY and run `npm run content`.

Book names, headlines and landing copy live in `src/lib/books.ts`.

## URLs

```text
/lite/en/00-start-here/what-gb-lite-is.html
/standard/en/04-data/sheet.html
/ops/en/01-install/cloud-server.html
/dev/en/01-the-machine/network-contract.html
/reference/index.html                  # the recovered book
/01-getting-started/overview.html      # an old address, unchanged
```

`astro.config.mjs` sets `build.format: "file"`. `scripts/fix-routes.mjs` moves
landing routes to `/<path>/index.html` and creates the `/<book>/` redirects.

## Search

Pagefind indexes only `div.prose-body[data-pagefind-body]`, so the sidebar,
breadcrumbs and chapter metadata never pollute results. Each result carries the
book and part labels. The dialog opens with `Ctrl/Cmd+K`, `/`, or the header
button.

## Verify

```bash
npm run build
python3 scripts/verify-site.py
```

`verify-site.py` checks 60/60/60/56 edition chapters, the recovered reference
(≥700 pages), one `h1` per page, `lang=en`, every relative link (resolved
against the page's own directory) and the Pagefind index.
