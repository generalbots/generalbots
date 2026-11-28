# Maintaining BotBook

Naming, titles, navigation depth, cross-links and the four page templates are
defined in [STYLE.md](./STYLE.md); `python3 scripts/botbook_style.py --check`
enforces them on the four new guide roots. The legacy `NN-topic/` tree is
exempt until it is moved.

This book documents software that changes every week. The job is not to write
prose about General Bots; it is to make every sentence traceable to a file in
this repository, and to remove what cannot be traced.

The rule that governs everything below: **a claim that cannot be verified
against the code is deleted, not softened.**

## The one mechanism to understand first

MkDocs (through `mkdocs-literate-nav`) renders **only the pages listed in the
generated `src/NAV.md`**, which `scripts/gen_botbook_nav.py` derives from
`src/SUMMARY.md` and the four guide folders. A markdown file that exists in the
repository but is absent from the table of contents is never converted to
HTML, so:

- it does not appear in the sidebar, and
- every link pointing at it returns the 404 fallback for real readers.

Checking links against the filesystem therefore proves nothing. A previous
review pass reported "0 dead links" while 497 links pointed at 209 pages that
the nav never published. Always check against `SUMMARY.md`:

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
| `scripts/gen_catalogs.py --check` | the connector catalog (`admin/channels/connectors/`) and the skills catalog (`dev/ai-os/skills-catalog.md`) match the seeds, the adapter registry and `botskills/**` | 1 when a page is stale |
| `scripts/gen_api_reference.py --check` | the generated REST/WebSocket reference matches the route and catalog sources | 1 when a page is stale |
| `scripts/gen_schema_reference.py --check` | the schema reference matches `botschema` and the migrations | 1 when a page is stale |
| `scripts/gen_basic_reference.py --check` | the BASIC reference matches the registered keywords | 1 when a page is stale |
| `scripts/gen_botbook_nav.py --check` | `SUMMARY.md`/`NAV.md` match the four-book tree and contain no legacy chapters | 1 when navigation is stale or malformed |
| `scripts/botbook_ia.py --check` | every published page is mapped exactly once to a target inside the four books | 1 on an unmapped, missing or legacy target |
| `scripts/botbook_reindex.sh` | MkDocs builds, the search index exists, every `SUMMARY.md` link resolves and old URLs get redirect stubs | 1 when the build fails |

`botbook/guards-allowlist.txt` records reviewed debt (`kind|path|detail|reason`);
it may only shrink, and `python3 scripts/botbook_guards.py --prune` removes rows
that no longer match. Adding a row is a decision, not a way to silence a guard.

Still missing from #2082 and therefore **not** documented as available:
`docs_component_versions.py` (component versions against `3rdparty.toml`),
`docs_summary_sync.py` (auto-registering orphan pages), `docs_suite_apps_status.py`,
`docs_app_screens.py`, `docs_suite_svg_audit.py`, `docs_suite_svg_wire.py` and
`docs_code_ref_check.py`. Do not cite them as guards until they exist.


## App screens

`scripts/docs_app_screens.py` does **not exist yet** (#2082); the SVGs in
`src/assets/suite/` are maintained by hand. When editing one, check it against
the same two authorities a generator would read:

1. **`botserver/src/apps/registry/`** — the app list the suite renders
   (`all_apps()`); a screen for an id that is not there is a phantom.
2. **`botui/ui/suite/<app>/`** markup, following `hx-get` partials, and
   **`botlib/locales/en/ui-*.ftl`** for every `data-i18n` label (the old
   `ui.ftl` was split by topic in #2087).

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
python3 -m venv /tmp/botbook-docs-venv
/tmp/botbook-docs-venv/bin/pip install mkdocs-material mkdocs-literate-nav
cd botbook && NO_MKDOCS_2_WARNING=1 /tmp/botbook-docs-venv/bin/mkdocs build   # output in botbook/book/ (git-ignored)
find botbook/book -name '*.html' | wc -l
```

Or run `./scripts/build_botbook_docs.sh` from the repository root to regenerate
every reference page, verify all guards and build in one step.

`mkdocs.yml` uses MkDocs Material, `use_directory_urls: false` (so page URLs
match mdBook's `page.html`), and `SUMMARY.md` as the navigation file. The
theme mirrors the `--id-*` identity tokens from `DESIGN-SYSTEM.md` (light paper,
white surfaces, derived dark scheme, accent-only theming, hairline borders); the
header logo is the canonical
`logo.svg` copied to `src/assets/gb-logo.svg` and the Inter/Fira Sans woff2 fonts
are local copies from `botui/ui/suite/identity/fonts/`. Guide graphics live in
`src/assets/guides/` as self-contained SVGs using the same `--id-*` values. The
four guides are `lite/`, `desktop/`, `admin/` and `dev/`; old numbered addresses
are served by redirect stubs generated from `ia-map.yml` after each build so
existing links keep working. `SUMMARY.md` and `NAV.md` belong to
`gen_botbook_nav.py`. Other reference pages are generated by the `gen_*.py`
scripts and must not be edited by hand.

Open the pages you changed. A rendered page with the wrong title, a duplicated
heading or a broken screen tells you more than the markdown diff does.

## Publishing to docs.generalbots.org

The site is static, served by Caddy inside the `proxy` container from
`/opt/gbo/data/websites/docs.generalbots.org`. Pushes to `main` that change
`botbook/` or its scripts trigger the `docs-publish` job in `.github/workflows/ci.yml`.
It uses the repository secrets `DOCS_DEPLOY_HOST`, `DOCS_DEPLOY_USER` and
`DOCS_DEPLOY_PASSWORD` as environment variables (never in files or logs), runs
`scripts/deploy_botbook.py`, validates Caddy, swaps the site and verifies the
deployed checksum. Pull requests and the mirrored Forgejo CI never publish.
Manual publishing uses the same script with those variables exported.

```bash
# 1. build
./scripts/build_botbook_docs.sh
tar -czf /tmp/docs-book.tar.gz -C botbook/book .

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

**Do not trust a 200 alone.** The site block ends with
`try_files {path} {path}/ /index.html`, so a missing page returns the home page
with status 200. Compare the `<title>` of the page you requested against the
home page, or compare checksums.

## Failure modes this review actually found

Keeping these in mind is cheaper than rediscovering them.

1. **Pages written but never published** — 209 of them, because `SUMMARY.md` was
   never extended. Old build: 441 HTML files. Current: 794+ (MkDocs).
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
