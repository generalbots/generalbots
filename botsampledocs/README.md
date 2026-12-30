# botsampledocs — pinned Office fidelity corpus

This directory is the versioned corpus contract for epic **#4245** and issues
**#4246** / **#4247**. It does not replace the document editors and it does not
claim compatibility for a format as a whole. Each file is reported separately
with its own pinned hash, structure, deterministic edit, allowed delta and
native reference status.

Revision: `2026-12-17.1` (schema version `1`).

## Pinned complex starters

| Case | Format | Pinned file | SHA-256 |
| --- | --- | --- | --- |
| `DOCX-RESUME-01` | DOCX | `bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx` | `6c4bd777d19cad248c570ecbcca3e18159ba7665aff13379ea3297657c43310d` |
| `XLSX-PAINEL-01` | XLSX | `bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx` | `39e3e650a0fd430cb76424c947acb028344a2d0d402df499d548923b6192a33b` |
| `PPTX-NUTRITION-01` | PPTX | `bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx` | `c93cbd2f6e7d9bb98350ba26c9af23a1674f33908316f33d0cff1c25ae4eeeb0` |

The starters are no-edit save controls. Their edited coverage lives in the
combined cases below.

## Pinned combined complex cases

| Case | Format | Pinned file | SHA-256 |
| --- | --- | --- | --- |
| `DOCX-AGREEMENT-01` | DOCX | `botsampledocs/cases/DOCX-AGREEMENT-01.docx` | `a0d12d7f4cca997726c382decd05ae6a5ae8c1b2ea0aec2e18c41c161a73ff1e` |
| `XLSX-CLOSE-01` | XLSX | `botsampledocs/cases/XLSX-CLOSE-01.xlsx` | `40e956380fb1208a6d34d54d115482ec4f863df4564850fc960acfdd82c3ab94` |
| `PPTX-BOARD-01` | PPTX | `botsampledocs/cases/PPTX-BOARD-01.pptx` | `2b68d35182d3aff298a71695b85b87d8ded16a66dea5359a9efc25768d6507b8` |

These three are deterministic synthetic OOXML packages authored in-repo with
the required structures, relationships and localised content for offline
#4245 verification. They are not customer files, contain no personal metadata,
and are **not** a substitute for native desktop Office authoring/reopen
evidence. The exact required structure, edit, allowed deltas, issue mapping and
required checks are recorded in `manifest.json` under `cases`.

The 200-file workday archive from #4244 is pinned only as the language/locale
fallback corpus. It must never silently replace a complex case. The archive
(`botsampledocs/fixtures/sample-workdays-10x10.zip`) and its local catalog
(`bottemplates/sample-workday/catalog.json`, SHA-256
`5bc56b14ab3afcc64b08bdeaf2741edda64b70e5d334573c8472f02ce55aa9a5`) are both
pinned in `manifest.json`; the offline catalog audit verifies all 200 Office
entries (100 DOCX, 100 XLSX, 0 PPTX) against their catalog hashes. The combined
DOCX contains exactly one declared inert external hyperlink relationship
(`word/_rels/document.xml.rels`, `rId11` -> `https://example.invalid/contract`,
`TargetMode="External"`), recorded in
`cases[DOCX-AGREEMENT-01].expected_structure.external_relationships`; it is
never fetched or activated, and `verify-manifest` rejects any undeclared or
altered external relationship.

Each combined case also pins separate no-edit and edited controls (plus Accept
All / Reject All resolution controls for `DOCX-AGREEMENT-01`) under
`cases/controls/`, and deterministic offline PNG render baselines under
`cases/renders/` (Word pages, Excel print areas, PowerPoint slides and notes
pages). The render settings, locales, tolerances and local font hashes are
pinned in `reference_environment`; proprietary reference fonts are covered by
legal installation instructions rather than bundled files. Native desktop
Microsoft Office authoring, reopen and reviewed native visual baselines remain
unverifiable in this offline harness and are reported as pending, never as
passed.

## Rules

1. **Immutable originals.** `source.sha256` pins the exact pristine input. Work
   on an isolated copy for every destructive step; never overwrite the pinned
   file.
2. **No silent fallback.** Missing, hash-mismatched, unreadable or structurally
   simplified inputs fail explicitly. Zero executed cases fail. External
   relationships are recorded and never fetched.
3. **Explicit edit allowance.** A no-edit round-trip allows no semantic delta.
   An edited run may pass only when every semantic delta matches the case's
   recorded `allowed_deltas` or independently justified dependent update.
4. **Similarity is diagnostic only.** A semantic delta (changed header story,
   changed formula expression even with an unchanged cached value, swapped
   picture binding, changed opaque part, dangling relationship) fails even when
   the weighted similarity score is `1.000000`.
5. **Per-case evidence.** `results` keeps `open verified`, `round-trip
   verified`, `protected read-only`, `failed` and `not run` separate. A blocked
   write preserves the original but earns no round-trip credit.

## Offline Rust checks and preflight runner

The maintained corpus/certification checks are Rust `botcheck` binaries/tests.
`scripts/office-corpus-preflight.sh` is a deterministic offline preflight and
certification runner (shell wrapper plus embedded Python stdlib, no network) that
validates pinned hashes, catalog structure, per-case reports, matrix schema and
status enums, reconciliation evidence, and native/product not-run honesty, then
emits a JSON report. Its regression is
`scripts/tests/office_corpus_preflight_offline.js` (Node, no server/browser).

```sh
# Deterministic offline preflight report (exit 0 only when the corpus/matrix
# passes; tampered pins, status enums or false native/product pass claims fail).
scripts/office-corpus-preflight.sh --root . --report /tmp/office-corpus-preflight.json
node scripts/tests/office_corpus_preflight_offline.js
```

```sh
# Validate manifest pins, required parts/relationships and package counts.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  verify-manifest --manifest botsampledocs/manifest.json --root .

# Compare each pinned combined original (dir A) against its round-tripped
# edited copy (dir B). Exit 0 only when the case is semantically clean and
# above threshold.
for case in DOCX-AGREEMENT-01 XLSX-CLOSE-01 PPTX-BOARD-01; do
  cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
    certify --manifest botsampledocs/manifest.json --case "$case" \
    --original botsampledocs/cases \
    --roundtrip botsampledocs/results/2026-12-17.1/edited \
    --json "/tmp/office-fidelity-${case}.json" || exit 1
done

# Run the permanent negative controls (changed header, wrong formula
# with stale cache, follower-only shared formula, swapped picture targets,
# wrong-owner notes/comments, same-named cross-master layout redirect) plus
# harmless packaging controls.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  negative-controls --manifest botsampledocs/manifest.json --root .

# Materialize pinned inputs into the offline cache, validate from cache with
# local fixtures absent, and run per-combined-case green/failing controls.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  prepare-cache --manifest botsampledocs/manifest.json --root . \
  --cache "${BOTSAMPLEDOCS_CACHE:-/tmp/botsampledocs-cache}"
BOTSAMPLEDOCS_CACHE="${BOTSAMPLEDOCS_CACHE:-/tmp/botsampledocs-cache}" \
  cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  verify-manifest --manifest botsampledocs/manifest.json --root .
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  combined-controls --manifest botsampledocs/manifest.json --root . \
  --json /tmp/combined-controls.json

# Existing feature comparator and self-test, now gated by semantic checks.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  --original /path/to/originals --roundtrip /path/to/roundtrips \
  --threshold 1 --json /tmp/fidelity.json --md /tmp/fidelity.md
```

`scripts/botcheck/tests/regressions/office/office_fidelity_certification.rs` exercises the manifest
pins, the expanded negative controls and fail-explicit inputs.
`scripts/botcheck/tests/regressions/office/office_fidelity_corpus.rs` verifies the
combined corpus, the result reports and the published matrix, certifies the
edited artifacts through the manifest allowance, and checks that raw edits fail.
`scripts/botcheck/tests/regressions/office/office_combined_corpus_controls.rs` verifies #4246 metadata,
pinned controls/renders/fonts, fresh-checkout cache preparation and tamper
rejection, and one green control plus one failing mutation per combined fixture
with per-case `#4169` logging.
`scripts/botcheck/tests/regressions/office/office_certification_matrix_audit.rs`
audits matrix/manifest/negative-control agreement, recomputes summary counts,
requires every not-run lifecycle stage to be declared in `unverified_stages`,
validates `offline_fixes`/`reconciliation` commit evidence without accepting
product/native claims, and keeps recorded product-lifecycle blockers visible.
`scripts/botcheck/tests/regressions/office/office_corpus_catalog_audit.rs`
hash-checks every pinned manifest artifact, verifies all 200 workday Office
entries against the pinned local catalog, cross-checks `issue_4169_log.json`
and checks provenance/native-pending honesty.

Cache resolution is implemented by
`scripts/botcheck/src/bin/office_fidelity/corpus.rs`:
`BOTSAMPLEDOCS_CACHE/<sha256>/<basename>` is hash-checked first, then the
repository `local_path`; missing or tampered files fail before work and never
silently fall back. Combined controls are executed by
`scripts/botcheck/src/bin/office_fidelity/combined_controls.rs`; the committed
per-case `#4169` log is `results/2026-12-17.1/issue_4169_log.json`.

The permanent negative controls are also exercised by
`scripts/botcheck/tests/regressions/office/office_fidelity_certification.rs`:

- `NEG-DOCX-CHANGED-HEADER`: `word/header1.xml` `FIN-204` → `FIN-999`.
- `NEG-XLSX-WRONG-FORMULA`: `sheet1.xml` `F7` `D7-E7` → `D7+E7`, cached `0`
  unchanged (stale cache; 24 − 24 = 0 versus 24 + 24 = 48).
- `NEG-XLSX-FOLLOWER-ONLY`: `sheet1.xml` removes D5's shared master
  expression, leaving E5 as an expressionless `t="shared" si="0"` follower.
- `NEG-PPTX-SWAPPED-PICTURES`: swap `../media/image5.jpg` and
  `../media/image2.jpg` only in `ppt/slides/_rels/slide6.xml.rels`.
- `NEG-PPTX-WRONG-OWNER-NOTES` / `NEG-PPTX-WRONG-OWNER-COMMENTS`: swap the
  notes or comment relationship targets between two slides with identical
  visible `Review` text.
- `NEG-PPTX-LAYOUT-REDIRECT`: redirect slide 1 from its master's `Title Only`
  layout (`slideLayout1.xml`) to the same-named layout on the other master
  (`slideLayout4.xml`). Slide XML, text and object counts stay identical, so
  only the relationship graph diagnostic rejects it at threshold `1`.
  Paired native PowerPoint renders and live #4247 comparison evidence remain
  blocked until desktop PowerPoint is available; the offline control records
  the relationship diff instead.
- `NEG-XLSX-MISSING-CACHE-RELATION`: remove the workbook
  `pivotCacheDefinition` relationship for `cacheId="0"` while the pivot table
  and cache parts remain.
- `NEG-XLSX-CHARTSHEET-MISCLASSIFIED`: re-type Chart2's workbook relationship
  from `/chartsheet` to `/worksheet` for `xl/chartsheets/sheet1.xml`.
- `NEG-DOCX-SWAPPED-FOOTER`: swap distinct odd/even footer targets across
  three sections with an inherited footer.
- `NEG-DOCX-EXTERNAL-HYPERLINK-TARGET`: change the declared inert hyperlink
  target in `word/_rels/document.xml.rels` from
  `https://example.invalid/contract` to `https://example.invalid/tampered`.

## Results, render evidence and pass/fail matrix

`matrix.json` is the reproducible per-file / per-stage matrix for revision
`2026-12-17.1`. It lists all manifest negative controls, declares every not-run
stage in `unverified_stages`, and records the known product-lifecycle failures
observed on build `7ba52e89` plus the missing native desktop Office gap in
`known_failures` without claiming certification. `offline_fixes` cites committed
source/tests for verified offline fixes (embedded workbook import, XLSX
`t="str"` matching, Docs no-op/package fidelity, PPTX section import/CSRF/chart
workbook); reconciled failures use `fixed-offline-pending-product-reverify` and
still block certification until live product/native re-verification. The PPTX
ordinary Save failure stays `failed` because `#slidesSaveBtn` is still absent
from the current Slides source. Each case also has a JSON report and the exact
no-edit/edited artifacts under `results/2026-12-17.1/`:

| Case | Report | Unmodified output | Edited output | Offline semantic | LibreOffice render | Native desktop reopen | Product route |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `DOCX-RESUME-01` | `results/2026-12-17.1/DOCX-RESUME-01.json` | `unmodified/` | n/a (control) | PASS | PASS | not run | not run |
| `XLSX-PAINEL-01` | `results/2026-12-17.1/XLSX-PAINEL-01.json` | `unmodified/` | n/a (control) | PASS | PASS | not run | not run |
| `PPTX-NUTRITION-01` | `results/2026-12-17.1/PPTX-NUTRITION-01.json` | `unmodified/` | n/a (control) | PASS | PASS | not run | not run |
| `DOCX-AGREEMENT-01` | `results/2026-12-17.1/DOCX-AGREEMENT-01.json` | `unmodified/` | `edited/` | PASS (unmodified + edited) | PASS | not run | not run |
| `XLSX-CLOSE-01` | `results/2026-12-17.1/XLSX-CLOSE-01.json` | `unmodified/` | `edited/` | PASS (unmodified + edited) | PASS | not run | not run |
| `PPTX-BOARD-01` | `results/2026-12-17.1/PPTX-BOARD-01.json` | `unmodified/` | `edited/` | PASS (unmodified + edited) | PASS | not run | not run |

Render evidence is produced with LibreOffice 26.8.2.2 headless PDF export and
`pdfinfo`/`pdftotext`, recording page counts, text hashes and expected-edit token
visibility. It is environment-specific evidence, not Microsoft Office and not a
reviewed pixel baseline. Microsoft Word/Excel/PowerPoint reopen and the product
open → edit → save route are **not run** in this offline revision and are
never counted as passed. No percentage or format-wide claim overrides an
individual data-loss failure.

## Directory layout

| Path | Role |
| --- | --- |
| `manifest.json` | Versioned schema, pins, structure assertions, edits, allowed deltas, issue/check mapping, preconditions, native/visual baselines, controls, render/font pins and negative-control metadata |
| `cases/` | Immutable combined fixtures pinned by SHA-256 |
| `cases/controls/` | Pinned no-edit, edited and DOCX Accept All/Reject All resolution controls |
| `cases/renders/` | Deterministic offline LibreOffice PNG render baselines (pages, print areas, slides, notes) pinned by SHA-256 |
| `results/2026-12-17.1/` | Per-case reports, no-edit copies, deterministic edited outputs and `issue_4169_log.json` |
| `matrix.json` | Published per-case / per-stage pass/fail matrix for revision `2026-12-17.1`, including `offline_fixes`, reconciliation status and known-failure blockers |
| `negative-controls/` | Reserved for pinned failure copies generated from the control table |
