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

These are the existing rich starters. They are **separate** from the future
combined cases `DOCX-AGREEMENT-01`, `XLSX-CLOSE-01` and `PPTX-BOARD-01`, which
must be authored and verified in native desktop Office, stripped of personal
metadata and given their own hashes before acceptance. Their required structure,
edit and allowed deltas are recorded in `manifest.json` under
`planned_combined_cases` with status `not-run-native-authoring-required`.

The 200-file workday archive from #4244 is pinned only as the language/locale
fallback corpus. It must never silently replace a complex case.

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

## Offline Rust checks

All maintained checks are Rust `botcheck` binaries/tests; no new Python or Node
scripts are added.

```sh
# Validate manifest pins, required parts/relationships and package counts.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin bottest-fidelity -- \
  verify-manifest --manifest botsampledocs/manifest.json --root .

# Compare pinned originals (dir A) against round-tripped copies (dir B).
# Exit 0 only when every case is semantically clean and above threshold.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin bottest-fidelity -- \
  certify --manifest botsampledocs/manifest.json \
  --original /path/to/originals --roundtrip /path/to/roundtrips \
  --json /tmp/office-fidelity-certification.json

# Run the permanent negative controls (changed header, wrong formula
# with stale cache, follower-only shared formula, swapped picture targets,
# wrong-owner notes/comments, same-named cross-master layout redirect) plus
# harmless packaging controls.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin bottest-fidelity -- \
  negative-controls --manifest botsampledocs/manifest.json --root .

# Existing feature comparator and self-test, now gated by semantic checks.
cargo run --manifest-path scripts/botcheck/Cargo.toml --bin bottest-fidelity -- \
  --original /path/to/originals --roundtrip /path/to/roundtrips \
  --threshold 1 --json /tmp/fidelity.json --md /tmp/fidelity.md
```

The permanent negative controls are also exercised by
`scripts/botcheck/tests/office_fidelity_certification.rs`:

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

## Directory layout

| Path | Role |
| --- | --- |
| `manifest.json` | Versioned schema, pins, structure assertions, edits, allowed deltas, native/visual baselines and negative-control metadata |
| `cases/` | Reserved for immutable combined fixtures once authored in desktop Office |
| `negative-controls/` | Reserved for pinned failure copies generated from the control table |

Native desktop Office results and visual baselines are deliberately `null` /
`not run` in this offline scaffolding revision. The harness reports those
stages as `not run`, never as verified.
