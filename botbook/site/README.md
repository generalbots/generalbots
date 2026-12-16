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

`npm run build` uses Cargo for content generation and route fixes. The command produces
`dist/` and a Pagefind index over every chapter.

## How content is generated

The source of truth stays `botbook/editions/<book>/toc.json` for the four books,
and `botbook/src/SUMMARY.md` for the recovered reference:

- The Rust `prepare-content` tool writes one Markdown file per page into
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

`astro.config.mjs` sets `build.format: "file"`. The Rust `fix-routes` command
moves the generated landing pages and redirects to `/<path>/index.html`
before Pagefind indexes them.

## Search

Pagefind indexes only `div.prose-body[data-pagefind-body]`, so the sidebar,
breadcrumbs and chapter metadata never pollute results. Each result carries the
book and part labels. The dialog opens with `Ctrl/Cmd+K`, `/`, or the header
button.

## Verify

```bash
npm run build
npm run verify
```

The Rust verifier checks 60/60/60/56 edition chapters, at least 700 recovered
reference pages, chapter body length, owner pointers against the edition ledger,
one `h1` per page, `lang=en`, the viewport declaration, internal links and the
Pagefind index.

### Offline fixtures

The Rust fixtures check content generation, route moves, and successful and
failed verification on a temporary site. From the repository root run

```bash
cargo test --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features site --test site --test content
```
