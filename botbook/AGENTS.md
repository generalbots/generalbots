# Maintaining BotBook

This book documents software that changes every week. The job is not to write
prose about General Bots; it is to make every sentence traceable to a file in
this repository, and to remove what cannot be traced.

The rule that governs everything below: **a claim that cannot be verified
against the code is deleted, not softened.**

## The one mechanism to understand first

mdBook renders **only the pages listed in `src/SUMMARY.md`**. A markdown file
that exists in the repository but is absent from the table of contents is never
converted to HTML, so:

- it does not appear in the sidebar, and
- every link pointing at it returns the 404 fallback for real readers.

Checking links against the filesystem therefore proves nothing. A previous
review pass reported "0 dead links" while 497 links pointed at 209 pages that
mdBook never published. Always check against `SUMMARY.md`:

```bash
python3 scripts/botbook_guards.py --check   # MISSING, UNPUBLISHED, BAD_ANCHOR, drift; exit 1
python3 scripts/botbook_guards.py           # same scan, report only (exit 0)
```

## Workflow

1. **Open a tracking issue** with the scope and the numbers you measured, so a
   long review stays reviewable. Close it only with evidence.
2. **Locate the authority** for each claim (table below). Read the file.
3. **Write from the source**, not from the existing page. Existing prose is the
   thing under review.
4. **Run the guards** (all of them, from the repository root).
5. **Build and inspect** the rendered page, not just the markdown.
6. **Commit per issue** with the measured numbers in the message.

## Where the truth lives

| Claim | Authority |
|---|---|
| Which apps exist, their titles/categories | `botserver/src/apps/registry/` (`entries.rs`, `entries_extra.rs`, `mod.rs::all_apps`) |
| What an app's UI actually offers | `botui/ui/suite/<app>/` — the `.html` plus `modules/*.js` |
| Dependency versions (Postgres, Valkey, Vault, …) | `botserver/3rdparty.toml` |
| Product version | `Cargo.toml` at the repository root |
| Available BASIC keywords | `botserver/crates/botbasic_*/src/keywords/` plus local keywords in `botserver/src/basic/keywords/` |
| Integration providers, auth and actions | `botserver/src/apps/integration_catalog/` (seeds) and `botserver/crates/botintegrations/src/providers/` (adapters) |
| Curated skills | `botskills/<category>/<skill>/SKILL.md` |
| Retrieval behaviour and configuration keys | `botserver/src/core/bot/kb_context/` |
| Crate layout and responsibilities | `botserver/crates/*/` |
| Live hostnames and routing | Caddy config on the `proxy` container |

If a page quotes a port, a flag name, a model name or a default value and you
cannot reproduce it from one of these, treat the sentence as wrong.

## Investigation techniques that actually resolve pages

- **Read the app's own strings.** Grep the app's HTML/JS for button labels,
  empty-state copy and menu names. That vocabulary is the real UI; do not invent
  menus that match the general idea of the app.
- **Look for consumers before documenting a capability.** A hybrid-search
  engine, a tuner or a config key with no callers outside its own crate is dead
  code. Documenting it as a feature sends users to settings that do nothing —
  say it is unused instead.
- **Confirm a feature gate gates something.** A flag read into a variable that
  nothing branches on is not a gate.
- **Prefer the manifest to prose** for anything versioned; `scripts/botbook_guards.py`
  fails a product-version claim that disagrees with `Cargo.toml`.
- **Check artwork the way you check prose.** Screen mockups carry dates and
  version badges that go stale: verify a calendar grid has the right number of
  days and that its weekdays line up, and verify version labels against the
  manifest.
- **Cut unsupported specificity.** Model names, chunk sizes, top-k values,
  thresholds and "the system uses X internally" are the most commonly fabricated
  sentences in this book. If the number is not in the code, the sentence goes.
- **Fabricated keywords and endpoints.** Search for the keyword or route before
  documenting it (`ADD_SELECTION` was documented for months and exists nowhere).

## Conventions

**Maturity marker in every app page title.** The title carries the status, so a
reader knows before opening the page:

| Marker | Meaning | Examples |
|---|---|---|
| `🟢 GA` | shipped and supported | Chat, Drive, Vibe |
| `🟡 PREVIEW (advanced)` | usable, still changing | Mail, Sheet |
| `🟡 PREVIEW — IN TEST` | under active development | Docs, Slides |
| `🟡 PREVIEW` | everything else in the catalog | most apps |

**Screens.** One SVG per app in `src/assets/suite/`, referenced relatively with
descriptive alt text on its own line. Do not leave an asset orphaned: an SVG
that no page references is invisible to readers.

**Links.** Relative, to a unique real path. Never point at `README.md` directly
— the book cover is not published; link to `./introduction.md` or the chapter
overview instead.

**No ASCII mockups where an SVG exists.** Prefer `src/assets/suite/*.svg`.

**Style.** Formal language, no slang. Name the mechanism and the trade-off.
Where a capability is not implemented, say so in a short table rather than
leaving the reader to discover it.

## Guards

Run from the repository root. Everything in this table exists today; the
generated-reference scripts are listed with the pages they own.

| Script | Checks | Exit code |
|---|---|---|
| `scripts/botbook_guards.py --check` | SUMMARY chapters exist and have a body, every relative link resolves to a published page and a real anchor, product versions match `Cargo.toml`, port claims match `AGENTS.md` | 1 on a violation that is not in the allowlist |
| `scripts/botbook_guards.py --self-test` | injects a bad link, a bad anchor, an empty chapter, a stale version and a wrong port; asserts each is reported | 1 when a guard stops catching its defect |
| `scripts/gen_catalogs.py --check` | the connector catalog (`06-channels/connectors/`) and the skills catalog (`13-ai-os/skills-catalog.md`) match the seeds, the adapter registry and `botskills/**` | 1 when a page is stale |
| `scripts/gen_api_reference.py --check` | the generated REST/WebSocket reference matches the route and catalog sources | 1 when a page is stale |
| `scripts/gen_schema_reference.py --check` | the schema reference matches `botschema` and the migrations | 1 when a page is stale |
| `scripts/gen_basic_reference.py --check` | the BASIC reference matches the registered keywords | 1 when a page is stale |
| `scripts/gen_botbook_redirects.py --check` | `botbook/redirects.caddy` matches `botbook/redirects.json`, every target is published, no chains, no live source | 1 when the map is stale or invalid |
| `scripts/botbook_editions_audit.py --check` | every published narrative chapter of `src/` has exactly one owner page in exactly one edition (`botbook/editions/absorbed.json`); no orphan, no double owner, no stale row | 1 on a chapter with no owner or an owner the edition does not publish |
| `scripts/check_config_csv_retired.py` | `config.csv` is read only by the one-shot importer, `sync_bot_config` stays deleted, and the BotBook key table and the owner table name the same keys **in both directions** (#3240) | 1 on a new reader, a returning entry point, a key advertised with no owner, or an owner row no page advertises |
| `scripts/botbook_reindex.sh` | mdBook builds and the search index exists; every `SUMMARY.md` link resolves | 1 when the build fails |

`botbook/guards-allowlist.txt` records reviewed debt (`kind|path|detail|reason`);
it may only shrink, and `python3 scripts/botbook_guards.py --prune` removes rows
that no longer match. Adding a row is a decision, not a way to silence a guard.

**Generated pages carry their own table of contents.** The four reference
generators call `insert_toc` (`scripts/catalog_common.py`), which writes a
`## Table of Contents` block after the intro of any page over 2,000 words that
has at least three `##`/`###` headings, with the anchor ids mdBook renders. A
pure table page (no sections) gets no TOC, because there is nothing to list;
that is the only accepted exception to the "no long page without a TOC" rule.
Never add or edit that block by hand — the next `gen_*` run replaces the page.

Still missing from #2082 and therefore **not** documented as available:
`docs_component_versions.py` (component versions against `3rdparty.toml`),
`docs_summary_sync.py` (auto-registering orphan pages), `docs_suite_apps_status.py`,
`docs_app_screens.py`, `docs_suite_svg_audit.py`, `docs_suite_svg_wire.py` and
`docs_code_ref_check.py`. Do not cite them as guards until they exist.


## The four editions

`botbook/editions/<id>/toc.json` is the canonical table of contents of each book
(Lite, Standard, Ops, Dev); the ten `SUMMARY.<locale>.md` files are generated
from it by `scripts/gen_botbook_edition_toc.py`, and the English page bodies in
`content.en.p*.json` are merged into the TOC by
`scripts/merge_botbook_edition_content.py`. Edit those two inputs, never the
generated files.

`botbook/editions/absorbed.json` is the redistribution ledger: every published
narrative chapter of `src/` names the edition and the page that owns it, and the
chapters that belong to the book cover alone are listed under `book_scope` with
the reason. The ledger is checked, not trusted:

```bash
python3 scripts/botbook_editions_audit.py           # report: chapters per edition
python3 scripts/botbook_editions_audit.py --check   # exit 1 on a violation
```

It fails on a chapter with no owner, a chapter listed under two owners (or under
an owner and the book cover), an owner that names a page the edition does not
publish, and a ledger row whose source is no longer a published narrative page.
A merged batch updates the ledger in the same commit; the 196 generated pages
(`*/generated/`, `12-ecosystem-reference/schema/`) and the 110 BASIC keyword
usage pages (`04-basic-scripting/keyword*.md`) are Reference material and do not
appear in it.

**The old URL redirects to its one owner.** The Astro site still answers every
legacy address. `botbook/site/scripts/prepare-content.py` turns each ledger row
into an entry in `botbook/site/src/data/reference-redirects.json`, and
`botbook/site/src/pages/[...legacy].astro` renders that entry as a redirect to
`/<book>/en/<slug>.html`. A chapter no edition owns is published once, under
`/reference/<slug>.html`, and its old address redirects there. The reference is
one continuous library at new URLs; it never republishes a chapter that a book
already explains. `scripts/verify-site.py` fails the publish when an old
address has no redirect, when a redirect disagrees with the ledger, or when a
chapter is published in both a book and the reference. Book-scope rows get no
redirect: they were not redistributed.

## App screens

The SVGs in `src/assets/suite/` are generated (#3276) by
`scripts/gen_botbook_svgs.py`; never edit one by hand. The generator reads the
same authorities a reviewer would check:

1. **`botserver/src/apps/registry/`** — the app list the suite renders
   (`all_apps()`); a screen for an id that is not there is a phantom.
2. **`botui/ui/suite/<app>/`** markup (the page plus its `partials/`) and
   **`botlib/locales/en/ui-*.ftl`** for every `data-i18n` label (the old
   `ui.ftl` was split by topic in #2087).
3. **`botui/ui/suite/identity/tokens.css`** — every colour, radius and font in
   the artwork is a `var(--id-*)` from the design system.

```bash
python3 scripts/gen_botbook_svgs.py --write   # regenerate all artwork
python3 scripts/gen_botbook_svgs.py --check   # stale, orphaned, invented labels, geometry
python3 scripts/gen_botbook_svgs.py --list    # asset → source provenance
```

`--check` fails on an asset that no page embeds (`ORPHAN`), an asset whose
source changed (`STALE`), a screen label that no catalog entry carries
(`INVENTED`), a shape drawn outside the viewBox (`GEOMETRY`), and a flow stage
that points at a file or route that no longer exists.

Conventions the screens must follow:

- **Row and card bodies stay neutral.** Region names, tabs, filters, columns and
  actions are real; record payloads are skeleton blocks. Never invent records.
- **`display:none` is not absent.** Suite apps ship shells hidden and reveal
  them on hydration, so those containers are the real interface.
- **Modals are not the surface.** Dialogs, masks and drawers are transient: an
  app is documented by its shell, not by a dialog.
- **A conversation surface keeps its declared thread** instead of falling back
  to recovered script markup.

After editing a screen, run the guards above and review the diff: a screen that
loses real labels has regressed, even if it still parses.

## Build and read the result

```bash
cargo install mdbook          # or unpack a prebuilt release into /tmp
cd botbook && mdbook build    # output in botbook/book/ (git-ignored)
find book -name '*.html' | wc -l
```

Open the pages you changed. A rendered page with the wrong title, a duplicated
heading or a broken screen tells you more than the markdown diff does.

## Publishing to docs.generalbots.org

The site is static, served by Caddy inside the `proxy` container from
`/opt/gbo/data/websites/docs.generalbots.org`. There is no CI for the book; the
build is produced locally and swapped in.

```bash
# 1. build
cd botbook && mdbook build
tar -czf /tmp/docs-book.tar.gz -C book .

# 2. upload and swap (SRV1_HOST/SRV1_PASS from ~/.prod)
sshpass -p "$SRV1_PASS" ssh root@"$SRV1_HOST" "cat > /tmp/docs-book.tar.gz" < /tmp/docs-book.tar.gz
incus file push /tmp/docs-book.tar.gz proxy/tmp/
# stage, assert the page count, then move it into place — never extract over the live root

# 3. verify the deployed bytes are the bytes you built
sha256sum book/index.html
curl -s https://docs.generalbots.org/ | sha256sum
```

Caddy's site block for this host is in `/opt/gbo/conf/config` inside the
`proxy` container. Validate before reloading, always:

```bash
incus exec proxy -- /opt/gbo/bin/caddy validate --adapter caddyfile --config /opt/gbo/conf/config
incus exec proxy -- /opt/gbo/bin/caddy reload  --adapter caddyfile --config /opt/gbo/conf/config
```

### Retired pages keep their URLs

Every page a review pass retires keeps its old URL alive. `botbook/redirects.json`
is the source of truth (retired path → the page that now owns the content);
`scripts/gen_botbook_redirects.py` validates it against `SUMMARY.md` and emits
`botbook/redirects.caddy`. `scripts/deploy_botbook_stage.sh` installs that snippet
and imports it as the first directive of the `docs.generalbots.org` site block
before Caddy is validated and reloaded, so a retired path answers 301 instead of
falling through `try_files` to the home page.

```bash
python3 scripts/gen_botbook_redirects.py           # regenerate after editing the map
python3 scripts/gen_botbook_redirects.py --check   # CI: the committed snippet is current
```

The generator fails on a target that is not in `SUMMARY.md`, on a redirect
chain, and on a source that is published again — delete the row instead of
redirecting a live page. A publish with no map at all is allowed (the stale
import is removed); a map that cannot be imported aborts the publish before the
site is swapped.

**Do not trust a 200 alone.** The site block ends with
`try_files {path} {path}/ /index.html`, so a missing page returns the home page
with status 200. Compare the `<title>` of the page you requested against the
home page, or compare checksums.

## Failure modes this review actually found

Keeping these in mind is cheaper than rediscovering them.

1. **Pages written but never published** — 209 of them, because `SUMMARY.md` was
   never extended. Old build: 441 HTML files. Current: 546.
2. **A link check that measured the filesystem** instead of the published book,
   so the breakage above looked like success.
3. **Fabricated implementation detail** — BGE embeddings, 500-token chunks, HNSW
   parameters, top-k and thresholds that appear nowhere in the code.
4. **Dead code documented as a feature** — a BM25 tuner and a query decomposer
   with no consumers.
5. **Wrong stack claims** — the roadmap said Actix-Web and SQLx; the server is
   Axum and Diesel.
6. **Stale versions in prose and in artwork** — Vault 1.15.4 vs 1.18.2, Rust
   1.78 vs 1.97, a `v6.4.0` badge against 6.3.1.
7. **Empty stubs** — files containing a single heading, referenced from a
   chapter index. Deleted.
8. **A vhost pointing at a renamed directory**, which took the whole site down
   with a Caddy 404 that a status-code-only check would have accepted.
