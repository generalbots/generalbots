# Maintaining BotBook

This book documents software that changes every week. The job is not to write
prose about General Bots; it is to make every sentence traceable to a file in
this repository, and to remove what cannot be traced.

**Rule:** a claim that cannot be verified against the code is deleted, not softened.

## The mechanism to understand first

mdBook renders **only the pages listed in `src/SUMMARY.md`**. A Markdown file
that exists in the repository but is absent from the table of contents is never
converted to HTML, so it does not appear in the sidebar and its links 404 for
real readers. Always check against `SUMMARY.md`, not only the filesystem.

BotBook tooling is Rust under `scripts/botcheck/`. Run tools from the repository
root:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools,audit --bin botbook-tools -- \
  botbook_guards --check
```

Use `botbook-tools` for guards/editions/redirects/deploy, `content-tools` for the
generated references and catalogs, `botbook-svgs` for suite artwork, and
`check-config-csv-retired` / `check-botbook-identity` / `check-doc-ips` for the
focused repository checks. The full CI manifest is `.github/workflows/ci.yml`
(jobs `guards` and `botbook`).

## Workflow

1. **Open a tracking issue** with the scope and measured numbers, so a long
   review stays reviewable. Close it only with evidence.
2. **Locate the authority** for each claim (table below). Read the file.
3. **Write from the source**, not from the existing page.
4. **Run the guards** (all of them, from the repository root).
5. **Build and inspect** the rendered page, not only the Markdown.
6. **Commit per issue** with the measured numbers in the message.

## Where the truth lives

| Claim | Authority |
|---|---|
| Which apps exist, their titles/categories | `botserver/src/apps/registry/` (`entries.rs`, `entries_extra.rs`, `mod.rs::all_apps`) |
| What an app's UI actually offers | `botui/ui/suite/<app>/` (page plus `partials/`, `modules/*.js`) |
| Dependency versions (Postgres, Valkey, Vault, …) | `botserver/3rdparty.toml` |
| Product version | `Cargo.toml` at the repository root |
| Available BASIC keywords | `botserver/crates/botbasic_*/src/keywords/` plus local keywords in `botserver/src/basic/keywords/` |
| Integration providers, auth and actions | `botserver/src/apps/integration_catalog/` and `botserver/crates/botintegrations/src/providers/` |
| Curated skills | `botskills/<category>/<skill>/SKILL.md` |
| Retrieval behavior and configuration keys | `botserver/src/core/bot/kb_context/` and `botserver/crates/botcore/src/kb/` |
| Crate layout and responsibilities | `botserver/crates/*/` and `botserver/CRATES.md` |
| Live hostnames, ports and generated routes | installer registrations under `botserver/crates/botcorepkg/src/installer_regs/` and generated `conf/topology.json` |

If a page quotes a port, flag name, model name or default value you cannot
reproduce from these, treat the sentence as wrong.

## Investigation techniques that resolve pages

- **Read the app's own strings.** Grep the app's HTML/JS for button labels,
  empty-state copy and menu names. That vocabulary is the real UI; do not invent
  menus that match a general idea of the app.
- **Look for consumers before documenting a capability.** A tuner or config key
  with no callers outside its own crate is dead code; document it as unused.
- **Confirm a feature gate gates something.** A flag read into a variable that
  nothing branches on is not a gate.
- **Prefer the manifest to prose** for anything versioned; the BotBook guards
  fail a product-version claim that disagrees with `Cargo.toml`.
- **Check artwork like prose.** Mockups carry dates and version labels that go
  stale; verify labels against the manifest/registry.
- **Cut unsupported specificity.** Model names, chunk sizes, top-k values and
  thresholds not present in code are the most common fabricated sentences.
- **Search before naming endpoints or keywords.** A fabricated keyword or route
  must be removed, not softened.

## Conventions

**Maturity marker in every app page title.** The title carries the status:

| Marker | Meaning | Examples |
|---|---|---|
| `🟢 GA` | shipped and supported | Chat, Drive, Vibe |
| `🟡 PREVIEW (advanced)` | usable, still changing | Mail, Sheet |
| `🟡 PREVIEW — IN TEST` | under active development | Docs, Slides |
| `🟡 PREVIEW` | everything else in the catalog | most apps |

**Screens.** One SVG per app in `src/assets/suite/`, referenced relatively with
descriptive alt text on its own line. Do not leave an asset orphaned.

**Links.** Relative, to a unique real path. Never point at `README.md` directly
— the book cover is not published; link to `./introduction.md` or the chapter
overview instead.

**No ASCII mockups where an SVG exists.** Prefer `src/assets/suite/*.svg`.

**Style.** Formal language, no slang. Name the mechanism and the trade-off.
Where a capability is not implemented, say so in a short table.

## Guards and generated references

Run from the repository root. Replace the binary/subcommand shown with:

```bash
COMMON="--locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit"
BOTBOOK="cargo run $COMMON --bin botbook-tools --"
CONTENT="cargo run $COMMON --bin content-tools --"
SVGS="cargo run $COMMON --bin botbook-svgs --"
```

| Command | Checks | Exit code |
|---|---|---|
| `$BOTBOOK botbook_guards --check` | SUMMARY chapters exist and have a body, every relative link resolves to a published page and real anchor, product versions match `Cargo.toml`, port claims match `AGENTS.md` | 1 on an unallowlisted violation |
| `$BOTBOOK botbook_guards --self-test` | injects bad link/anchor, empty chapter, stale version and wrong port; asserts each is reported | 1 when a guard stops catching its defect |
| `$BOTBOOK botbook_guards --prune` | removes allowlist rows that no longer match | — |
| `$CONTENT gen_catalogs --check` (also `--report`) | connector and skills catalogs match seeds/registry/`botskills/**` | 1 when stale |
| `$CONTENT gen_api_reference --check` / `gen_api_ws --check` | generated REST/WebSocket reference matches routes/catalog | 1 when stale |
| `$CONTENT gen_schema_reference --check` | schema reference matches `botschema` and migrations | 1 when stale |
| `$CONTENT gen_basic_reference --check` | BASIC reference matches registered keywords/bindings | 1 when stale |
| `$BOTBOOK gen_botbook_redirects --check` | `redirects.caddy` matches `redirects.json`, targets published, no chains/live source | 1 when stale |
| `$BOTBOOK botbook_editions_audit --check` | every published narrative chapter of `src/` has one owner in `editions/absorbed.json`; no orphan/double owner/stale row | 1 on violation |
| `cargo run $COMMON --bin check-config-csv-retired` | `config.csv` is read only by the one-shot importer; key/owner tables agree both ways | 1 on violation |
| `cargo run $COMMON --bin check-basic-surface` | BASIC surface matches generated reference | 1 on drift |
| `cargo run $COMMON --bin check-botbook-identity` | product identity rules for BotBook pages | 1 on drift |
| `$SVGS --check` | stale/orphaned/invented SVG labels, geometry and flow targets | 1 on violation |
| `$BOTBOOK gen_botbook_edition_toc --check` | per-edition/per-locale SUMMARY files match `toc.json` | 1 when stale |
| `$BOTBOOK gen_screen_atlas_i18n --check` | localized screen-atlas labels are current | 1 when stale |
| `scripts/botbook_reindex.sh` | mdBook builds, localized edition builds exist and have search indexes, SUMMARY links resolve | 1 on failure |

`botbook/guards-allowlist.txt` records reviewed debt
(`kind|path|detail|reason`); it may only shrink. Adding a row is a decision, not
a way to silence a guard.

**Generated pages carry their own table of contents.** The reference generators
insert a `## Table of Contents` block for long pages (over 2,000 words with at
least three `##`/`###` headings) using mdBook anchors. Pure table pages get no
TOC. Never edit that block by hand — the next generator run replaces the page.
To regenerate a page, run the matching `content-tools` generator without
`--check`.

## The four editions

`botbook/editions/<id>/toc.json` is the canonical table of contents of each book
(Lite, Standard, Ops, Dev); the ten `SUMMARY.<locale>.md` files are generated
from it by `botbook-tools gen_botbook_edition_toc`, and the English page bodies
in `content.en.p*.json` are merged into the TOC by
`botbook-tools merge_botbook_edition_content <book...>`. Edit those inputs, never
the generated files. `botbook-tools build_botbook_editions_i18n` renders the
localized edition builds during `botbook_reindex.sh`; `botbook-tools
gen_botbook_dev_toc` maintains the dev edition TOC.

`botbook/editions/absorbed.json` is the redistribution ledger: every published
narrative chapter of `src/` names the edition and page that owns it, and
book-cover-only chapters are listed under `book_scope` with a reason. The ledger
is checked, not trusted:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin botbook-tools -- \
  botbook_editions_audit --check
```

It fails on an unowned chapter, a chapter under two owners, an owner page the
edition does not publish, and a ledger row whose source is no longer published.
A merged batch updates the ledger in the same commit; generated pages
(`*/generated/`, `12-ecosystem-reference/schema/`) are Reference material and do
not appear in it.

**Old URLs point at the owner.** The Astro site publishes legacy addresses, so a
reader who kept a link must be told where the chapter went.
`botbook/site` builds content with the Rust `prepare-content` binary (run via
`npm run content`), which turns ledger rows into `movedTo` / `movedToTitle` /
`movedToBook` frontmatter; the legacy route renders it as a callout above the
chapter body. The Rust `verify-site` binary (`npm run verify`) fails the publish
when a redistributed chapter renders no pointer, when the pointer disagrees with
the ledger, or when a pointer exists without a row. Book-scope rows get no
pointer.

## App screens

The SVGs in `src/assets/suite/` are generated (#3276) by `botbook-svgs`; never
edit one by hand. The generator reads the same authorities a reviewer checks:

1. **`botserver/src/apps/registry/`** — the app list the suite renders
   (`all_apps()`); a screen for an id that is not there is a phantom.
2. **`botui/ui/suite/<app>/`** markup and **`botlib/locales/en/ui-*.ftl`** for
   every `data-i18n` label.
3. **`botui/ui/suite/identity/tokens.css`** — every color, radius and font is a
   `var(--id-*)` identity token.

```bash
SVGS="cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-svgs --"
$SVGS --write   # regenerate all artwork
$SVGS --check   # stale, orphaned, invented labels, geometry
$SVGS --list    # asset → source provenance
```

Conventions for screens:

- **Row and card bodies stay neutral.** Region names, tabs, filters, columns and
  actions are real; record payloads are skeleton blocks. Never invent records.
- **`display:none` is not absent.** Suite apps ship shells hidden and reveal
  them on hydration.
- **Modals are not the surface.** An app is documented by its shell, not a
  dialog.
- **A conversation surface keeps its declared thread** instead of falling back
  to recovered script markup.

After editing a screen, run the guards and review the diff: losing real labels
is a regression even if the SVG still parses.

## Build and read the result

```bash
cargo install mdbook          # or unpack a prebuilt release
cd botbook && mdbook build    # output in botbook/book/ (git-ignored)
find book -name '*.html' | wc -l
```

Open the pages you changed. A rendered page with the wrong title, duplicated
heading or broken screen tells you more than the Markdown diff does.

For the Astro site (`botbook/site/`), the `package.json` scripts are the
authoritative build: `npm run build` runs `prepare-content` (Rust), `astro
build`, `fix-routes` (Rust), `test:reference`, and `pagefind`; `npm run verify`
runs the Rust `verify-site` check. Node/astro tooling is confined to this docs
site; generation helpers live as Rust binaries under `scripts/botcheck`.

## Publishing to docs.generalbots.org

CI publishes from `main` in `.github/workflows/ci.yml` job `docs-publish`:

- `botbook-tools deploy_botbook` deploys the verified mdBook output (saved as
  the `botbook-site` artifact by the `reindex` job).
- The Astro site is built from `botbook/site` and published with
  `botbook-tools deploy_botbook_astro` (best-effort steps; see the workflow).
- `botbook-tools deploy_botbook` / `deploy_botbook_astro` read the deployment
  host/user/password from environment/CI secrets. Never commit credentials or
  hardcode operator hosts in docs; use placeholders and the private operator
  record.

Retired pages keep their URLs: `botbook/redirects.json` is the source of truth
(retired path → owning page). `botbook-tools gen_botbook_redirects` validates it
against `SUMMARY.md` and emits `botbook/redirects.caddy`; the deploy stage
installs that snippet so retired paths answer 301 instead of falling through
`try_files` to the home page.

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin botbook-tools -- \
  gen_botbook_redirects           # regenerate after editing the map
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin botbook-tools -- \
  gen_botbook_redirects --check   # CI: committed snippet must be current
```

The generator fails if a target is not in `SUMMARY.md`, on a redirect chain, or
when a source is published again — delete the row instead of redirecting a live
page.

**Do not trust a 200 alone.** Caddy's generated site block uses `try_files`, so
a missing page can return the home page with status 200. Compare the requested
page `<title>` against the home page or compare checksums/body content.

## Failure modes this review found

Keeping these in mind is cheaper than rediscovering them:

1. **Pages written but never in SUMMARY.md** — they build but are not published.
2. **Link checks measuring the filesystem instead of the published book** — they
   miss files mdBook never renders.
3. **Fabricated implementation detail** — numbers, thresholds or providers that
   appear nowhere in the code.
4. **Dead code documented as a feature** — no consumers outside its own crate.
5. **Wrong stack claims** — e.g. old web/SQL frameworks; always read the manifest
   and `Cargo.toml`.
6. **Stale versions in prose and artwork** — verify against `3rdparty.toml` and
   the product version.
7. **Empty stubs** — single-heading files referenced from a chapter index.
8. **Generated output edited by hand** — the next generator overwrites it; fix
   the authority and regenerate.
