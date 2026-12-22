# Combined reference cases

This directory contains the immutable pinned combined fixtures for revision
`2026-12-17.1`:

- `DOCX-AGREEMENT-01.docx`
- `XLSX-CLOSE-01.xlsx`
- `PPTX-BOARD-01.pptx`

Status: `pinned-combined-offline-verified-native-pending`.

Each combined file is a deterministic synthetic OOXML package authored from the
required structures in `../manifest.json` (no customer data, no personal
metadata) and pinned by its own SHA-256. It is used offline for structural,
semantic and LibreOffice render checks plus deterministic no-edit/edited
artifacts under `../results/2026-12-17.1/`.

Native desktop Word, Excel or PowerPoint authoring, reopen and reviewed
baselines remain pending; do not describe these files as desktop Office
certified. The offline harness fails explicitly when a required fixture is
absent or structurally simplified instead of substituting a simpler file.

## Controls, renders and provenance

For each combined fixture `controls/` pins a no-edit copy and a deterministic
edited copy produced with only the manifest `edit.allowed_deltas`
(`DOCX-AGREEMENT-01` also has Accept All and Reject All resolution controls).
`renders/<CASE>/` pins PNG renders of every control exported with LibreOffice
26.8.2.2 headless PDF export and `pdftoppm` at 96 dpi under `C.UTF-8`/`UTC`;
PowerPoint controls also pin notes-page renders. Every path and SHA-256 is
recorded in `../manifest.json` under `cases[].controls` and
`cases[].visual.control_renders`. Native Microsoft Office desktop renders and
independent human visual review remain unverifiable in the offline harness and
are recorded separately as pending.

Generation and redistribution metadata is recorded in
`../manifest.json` under `provenance.generation_instructions`: combined files
are deterministic synthetic stored-ZIP OOXML packages with fixed timestamps,
no customer data, no personal `docProps/core` metadata, no macros, no active
content and no network dependencies. `DOCX-AGREEMENT-01` contains exactly one
declared inert external hyperlink relationship (`rId11` in
`word/_rels/document.xml.rels` to `https://example.invalid/contract`,
`TargetMode="External"`), recorded in
`cases[DOCX-AGREEMENT-01].expected_structure.external_relationships` and never
fetched or activated; `XLSX-CLOSE-01` and `PPTX-BOARD-01` have no external
relationships. License: MIT repository `LICENSE`.
Regeneration instructions: keep the pinned part names/contents and fixed ZIP
timestamps, apply only manifest allowed deltas for edited controls, verify
hashes and structures with `prepare-cache`/`verify-manifest`, and publish any
change as a new manifest revision rather than overwriting pinned files.

## Offline cache and combined controls

`BOTSAMPLEDOCS_CACHE` resolves pinned inputs in the order
`$BOTSAMPLEDOCS_CACHE/<sha256>/<basename>`, repository `source.local_path`,
then `source.repository at source.revision` (online fetch disabled offline).
`prepare-cache` validates local hashes and materializes immutable cache copies;
`verify-manifest` and `certify` hash-check cache/local inputs before work. A
missing or tampered input fails explicitly and the workday fallback is never
substituted for a complex case.

```sh
# Materialize pinned inputs into the offline cache (fresh checkout prep).
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  prepare-cache --manifest botsampledocs/manifest.json --root . \
  --cache "${BOTSAMPLEDOCS_CACHE:-/tmp/botsampledocs-cache}"

# Validate from the local cache offline, then run one green control, one
# allowed edit and one failing mutation per combined fixture.
BOTSAMPLEDOCS_CACHE="${BOTSAMPLEDOCS_CACHE:-/tmp/botsampledocs-cache}" \
  cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  verify-manifest --manifest botsampledocs/manifest.json --root .
cargo run --locked --manifest-path scripts/botcheck/Cargo.toml --bin office-fidelity -- \
  combined-controls --manifest botsampledocs/manifest.json --root . \
  --json /tmp/combined-controls.json
```

`combined-controls` reports the exact failing object for each combined fixture
and emits a per-case `issue_4169_log` entry; the committed log is
`results/2026-12-17.1/issue_4169_log.json`. The regression coverage lives in
`scripts/botcheck/tests/regressions/office/office_combined_corpus_controls.rs`.
