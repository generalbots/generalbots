# BotBook docs site (Astro)

The site serves four English guides and a shared [reference index](https://docs.generalbots.org/reference/index.html).
Each guide teaches a task. Keep route inventories, keyword signatures, schema
tables and configuration lists in the reference and link to the relevant page.

## Commands

```bash
npm ci
npm run dev      # content + dev server at http://localhost:4321
npm run build    # content + static build + Pagefind index
npm run preview  # serve the built site
```

`npm run build` uses Cargo for content generation and route fixes. The command produces
`dist/` and a Pagefind index over the guides and current references.

## How content is generated

The source of truth stays `botbook/editions/<book>/toc.json` for the four books,
and `botbook/src/SUMMARY.md` for the reference:

- The Rust `prepare-content` tool writes one Markdown file per page into
  `src/content/<book>/en/`, a shared nav tree into `src/data/nav.json`, and
  mirrors `botbook/src/assets` into `public/assets`.
  Incremental builds keep old copies. If a retired asset conflicts with a redirect,
  move the generated `public/assets` directory aside and rebuild from the current sources.
- `src/pages/[book]/en/[...slug].astro` renders the four editions.
- `src/pages/[...legacy].astro` renders reference pages at their original
  paths (`/01-getting-started/overview.html`, …), rewriting `.md` links to the
  published `.html` addresses and dropping links to pages the old SUMMARY never
  published.
- Generated content is gitignored. Never edit `src/content/`, `src/data/` or
  `public/assets/`; edit the TOC/SUMMARY and run `npm run content`.

Book names, headlines and landing copy live in `src/lib/books.js`.

## Reference navigation

- `src/lib/reference.js` assigns the subjects in `../src/SUMMARY.md` to Standard, Ops and Dev. Lite has a separate link. Each topic opens a native list with every entry, even with JavaScript disabled.
- `#part-0`, `#part-1` and `#archive` open the index. Other old topic fragments resolve to the corresponding subject.
- When a page moves to another reference, update `../redirects.json` and regenerate `../redirects.caddy` with `botbook-tools gen_botbook_redirects`. For a move to a guide, use `guide-redirects.json`. Update referring pages to point directly to the destination. The Astro build uses `write-redirects.js` to publish these old URLs as immediate redirects with a fallback link. It rejects missing targets, collisions and chains.
- The offline cover and the workspace test inventory have separate web destinations. The coverage check requires the inventory in the offline summary. The production readiness and security verification files are inputs to repository checks and remain outside the published directory.
- `src/lib/reference-terms.js` reads rendered headings and table rows, assigning
  the same fragment IDs to search results and definitions. Search links such as
  [chat models](https://docs.generalbots.org/reference/index.html?q=GET%20%2Fapi%2Fchat%2Fmodels) retain the query.
  For a guide example, link directly to its heading or highlighted table row.
- `src/lib/guide-links.js` connects the owners in `../editions/absorbed.json`
  to their references in both directions. Add cross-edition reading suggestions
  there without changing which guide owns the material.
- Keep `content.en.p*.json` and the corresponding English entry in `toc.json`
  in sync. The build reads the latter. Check the rendered title and destination
  when two source files share a directory name.
- Use the repository's Rust generators for reference data. For example, from
  the repository root, check the route tables with
  `cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin content-tools -- gen_api_reference --check`.
  The same tool checks `gen_schema_reference`, `gen_basic_reference` and
  `gen_catalogs`.

## BASIC keywords

The BASIC shortcut opens `/reference/basic.html`. The alphabetical directory and each
keyword page use `src/lib/basic-keywords.js` to read the category registrations,
default bindings and rewrite aliases under `../src/04-basic-scripting/generated/`.
Keep examples in the matching `keyword-*.md` file. The site reuses its URL and adds
the registered forms. For a name with no usage page, Astro builds a page directly
from the same inventories. Existing category and row bookmarks remain valid.

## URLs

```text
/lite/en/00-start-here/what-gb-lite-is.html
/standard/en/04-data/sheet.html
/ops/en/01-install/cloud-server.html
/dev/en/01-the-machine/network-contract.html
/reference/index.html                  # the subject index
/01-getting-started/overview.html      # an old address, unchanged
```

`astro.config.js` sets `build.format: "file"`. The Rust `fix-routes` command
moves the generated landing pages and redirects to `/<path>/index.html`
before Pagefind indexes them.

## Search

Pagefind indexes only `div.prose-body[data-pagefind-body]`, so the sidebar,
breadcrumbs and chapter metadata never pollute results. Each result carries the
guide and section labels, or the reference topic. The dialog opens with `Ctrl/Cmd+K`, `/`, or the header
button.

## Verify

```bash
npm run build
npm run verify
```

The build runs `npm run test:reference` on the final routes before Pagefind.
It checks navigation to every book and chapter, reference coverage, stable
anchors, representative search terms and reciprocal links. A file that serves
another page’s content fails the test even when the URL resolves.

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
