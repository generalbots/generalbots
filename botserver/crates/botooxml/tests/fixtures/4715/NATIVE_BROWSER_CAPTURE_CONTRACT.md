# Future native/browser capture metadata contract (R08 #4715)

Status: **native/browser preview capture still unverified** — the project has
an inert browser-Gantt fixture render oracle
(`app=project status=approved-inert-render-baseline`), but no approved native
Microsoft Office/Microsoft Project captures or reviewer-approved
`native_browser_captures.json`:
`native_browser=unverified-no-approved-capture`.

This file documents the exact metadata required before any future native
Microsoft Office or browser product-preview baseline may be marked approved. It
is a contract, not evidence: no native/browser product capture is claimed as
verified in this tree. The six LibreOffice PNGs under
`botsampledocs/cases/renders/` and the project browser-Gantt fixture oracle
under `botsampledocs/project/renders/` remain inert offline render-oracle
metadata and are **not** native Microsoft Office/Microsoft Project captures or
browser product-preview captures.

## Offline validator

Run the deterministic Python validator (stdlib only, no cargo/browser/network):

```bash
python3 botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py
python3 scripts/tests/issue_4715_r08_baseline_contract_offline.py
```

The validator reads `approved_inert_references.txt` and:

- requires exactly the seven pinned references (six
  `docs`/`sheet`/`slides` LibreOffice PNGs plus the project Gantt fixture
  oracle PNG), verifies each recorded 64-character SHA-256 against the actual
  file bytes and validates `project_gantt_render_oracle.json`;
- rejects a mutated manifest digest, a missing digest field, a missing reference
  PNG, a PNG whose bytes no longer match its recorded digest, and project oracle
  metadata that claims native evidence or loses its damaged changed region;
- requires `app=project status=approved-inert-render-baseline` together with
  `native_browser=unverified-no-approved-capture` while no approved product
  capture manifest exists (the inert project oracle does not satisfy native
  capture);
- rejects `native_browser=verified` unless
  `app=project status=approved-render-baseline` is also declared and a complete
  approved `native_browser_captures.json` exists (default path: same directory
  as the manifest; override with `--capture-manifest`).

## Required approved capture manifest

When an authorized native and browser capture run is actually performed, add
`native_browser_captures.json` only with real evidence and reviewer approval:

```json
{
  "schema_version": 1,
  "status": "approved",
  "approval": {
    "issue": 4715,
    "approved_by": "reviewer identity",
    "approved_at": "YYYY-MM-DD"
  },
  "captures": [
    {
      "app": "docs",
      "case": "DOCX-RESUME-01",
      "kind": "native",
      "renderer": "Microsoft Word desktop",
      "build": "exact version/build string",
      "fonts": [
        {
          "family": "Calibri",
          "file": "Calibri-Regular.ttf",
          "sha256": "64-lowercase-hex"
        }
      ],
      "locale": "en-US",
      "timezone": "UTC",
      "scale": 1.0,
      "viewport": {
        "width_css_px": 1280.0,
        "height_css_px": 720.0
      },
      "tolerance": {
        "geometry_delta_css_px": 0.5,
        "allowed_antialias_delta": 2,
        "max_changed_region_fraction": 0.01
      },
      "changed_regions": [
        {
          "bbox": [0, 0, 10, 10],
          "changed_pixels": 12,
          "above_tolerance": 4,
          "fraction": 0.0001,
          "max_delta": 255
        }
      ],
      "reference_png": {
        "path": "path/to/approved-reference.png",
        "sha256": "64-lowercase-hex"
      },
      "candidate_png": {
        "path": "path/to/current-candidate.png",
        "sha256": "64-lowercase-hex"
      }
    }
  ]
}
```

Exact required per-capture fields:

- `app`: one of `docs`, `sheet`, `slides`, `project`.
- `case`: fixture case id (for example `DOCX-RESUME-01`).
- `kind`: `native` or `browser`.
- `renderer` and `build`: application identity, renderer engine and exact
  build/version string used for the capture.
- `fonts`: non-empty list of `{family, file, sha256}` with the exact font file
  hashes used for rendering (no substitutions).
- `locale`: exact locale (for example `en-US` or `C.UTF-8`).
- `timezone`: exact `TZ` value (for example `UTC`).
- `scale`: positive CSS scale factor (for example `1.0`).
- `viewport`: `{width_css_px, height_css_px}` positive CSS pixel dimensions.
- `tolerance`: `{geometry_delta_css_px, allowed_antialias_delta,
  max_changed_region_fraction}` with explicit non-negative values; the changed
  region fraction is at most `1`.
- `changed_regions`: list of per-region records with
  `{bbox:[x,y,width,height], changed_pixels, above_tolerance, fraction,
  max_delta}`; use `[]` only when there are zero changed pixels. `bbox` has a
  positive width/height, `above_tolerance <= changed_pixels`, `fraction` in
  `[0, 1]` and `max_delta <= 255`.
- `reference_png` and `candidate_png`: `{path, sha256}` relative to the
  repository root; both files must exist, start with the PNG signature and
  match their recorded SHA-256.

Coverage rules for an approved manifest: all four apps (`docs`, `sheet`,
`slides`, `project`) must have both a `native` and a `browser` capture entry
(no duplicate `app/kind/case` entries). Every image path and digest is verified
offline by the validator; a missing file, mutated digest, partial metadata or
partial coverage fails validation.

## Current blocker

No native Microsoft Office/Microsoft Project renderer capture and no
server-product browser preview capture exists in this tree, and no approved
`native_browser_captures.json` has been created. The inert project Gantt browser
fixture oracle satisfies the positive/damaged render-oracle fixture comparison
for Project without claiming native parity. The project keeps
`approved-inert-render-baseline` and `unverified-no-approved-capture` until an
authorized runner produces and reviews real native/product capture evidence.
