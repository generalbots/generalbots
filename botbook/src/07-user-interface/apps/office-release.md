# Office release gates — formats, rollout and rollback

Office release gates control the new Rust routes for Docs, Sheets, Slides and
Project without changing the default legacy routes. The embedded matrix lives
in `botserver/crates/botsecurity-core/src/office_release_gates.json` and is
published read-only through `/api/product` under
`office_release_capabilities`.

## Supported formats and native-write metadata

The machine-readable `native_write` table declares supported outputs, their
format versions and pinned corpus references:

| Output | App | Native write | Format version | Corpus reference |
| --- | --- | --- | --- | --- |
| `.docx` | Docs | enabled | OOXML WordprocessingML Transitional | `botsampledocs/manifest.json` (`DOCX-AGREEMENT-01.docx`) |
| `.xlsx` | Sheets | enabled | OOXML SpreadsheetML Transitional | `botsampledocs/manifest.json` (`XLSX-CLOSE-01.xlsx`) |
| `.pptx` | Slides | enabled | OOXML PresentationML Transitional | `botsampledocs/manifest.json` (`PPTX-BOARD-01.pptx`) |
| `.html` | Docs | enabled | HTML5 document copy | `botsampledocs/manifest.json` |
| `.xml` | Project | enabled | Microsoft Project XML (MSPDI) | `botsampledocs/project/manifest.json` (`PROJECT-XML-01.xml`) |
| `.csv`, `.json` | Project | enabled | Project task/revision exports | `botsampledocs/project/manifest.json` |
| `.mpp` | Project | **disabled** | MPP14 read-only; native write disabled | `botproject/tests/fixtures/mpp/` |
| `.doc`, `.xls`, `.ppt` | Office | **disabled** | legacy binary formats unsupported | — |

A requested output is validated against this table for every format and route.
Unknown outputs refuse with `office_release_unknown_output`, outputs from
another app refuse with `office_release_output_format_mismatch`, disabled
outputs refuse with `mpp_native_write_disabled` or
`office_release_native_write_disabled`, and every refusal keeps
`fallback_allowed: false`.

## Feature flags, opt-in and rollback

All rollout keys use the `GB_OFFICE_RELEASE_*` prefix. Each capability row has
a feature flag; opt-in rows also need the opt-in switch plus a tenant listed in
`GB_OFFICE_RELEASE_OPT_IN_TENANTS`. `GB_OFFICE_RELEASE_ROLLBACK=1` is the global
kill switch for every new Rust route. Unknown or malformed
`GB_OFFICE_RELEASE_*` values invalidate the rollout configuration and fail
closed (`office_release_config_invalid`); a malformed rollback value also
activates rollback. Tenant allowlist ids are never serialized by `/api/product`.

New Rust writers are **fail-closed by default**: when no
`GB_OFFICE_RELEASE_*` env is set, the Docs story-patch writer refuses with
`office_release_feature_disabled` and `fallback_allowed: false`, without
writing any object. The legacy `/api/docs/save` route remains ungated and
continues to work as the explicit `legacy_stable` path; refusals never trigger
a silent fallback or rebuild an original file.

## Refusal codes and honest matrix state

Refusals are typed JSON with `code`, `error`, `fallback_allowed: false`,
`config_valid`, `rollback_active`, `legacy_route_available` and `legacy_route`.
Codes include `office_release_feature_disabled`,
`office_release_opt_in_required`, `office_release_tenant_not_opted_in`,
`office_release_shadow_read_only`, `office_release_rollback_active`,
`office_release_config_invalid`, `office_release_unsupported`,
`office_release_native_write_disabled`, `office_release_unknown_output`,
`office_release_output_format_mismatch` and `mpp_native_write_disabled`.
Shadow rows are read-only and can never write, even when their flags are on.

The matrix evidence stays `contract-only`, `live_proof: "not-run"` and
`tested_build: null`; it does not claim a live staging rollback, browser UAT or
native desktop round trip. Only `docs/save` is marked `wired: true`
(`route_status: "wired"`), because `POST /api/docs/docx/story-patch` is the only
runtime handler currently calling the gate. The opt-in `open` rows and every
other Rust row remain `wired: false` / `contract_only_unwired` until a later
issue wires them; legacy routes remain the default and more capable path.

## Microsoft Project (.mpp) limitation

Native `.mpp` writing stays disabled (`mpp_native_write_disabled`) until a
verified Microsoft Project desktop round trip exists. MPP14 import and the
original retained download remain available, and Project XML/CSV/JSON exports
remain supported; no edited `.mpp` is written or relabelled as XML. Slides has
no server-side edit undo route (deck history is generation history, not an edit
undo stack).
