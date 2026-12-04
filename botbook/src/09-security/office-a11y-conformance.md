# Office Accessibility Conformance Baseline (VPAT-style) 🟡 BETA

**Status:** Provisional current-state baseline (not a formal audit), one page for
the three Office editors.

**Products and scope:**

| App | Source | Scope |
|---|---|---|
| Docs | `botui/ui/suite/docs/`, `botserver/crates/botdocs` | Editor UI and related dialogs |
| Sheets | `botui/ui/suite/sheet/`, `botserver/crates/botsheet`, `botserver/crates/botsheet-core` | Grid/editor UI and dialogs |
| Slides | `botui/ui/suite/slides/`, `botserver/crates/botslides` | Editor, presenter-related UI and dialogs |

**Report date:** 2026-11-19 (offline documentation slice) · **Standard
referenced:** WCAG 2.2 Level A/AA — informational mapping only, not a
conformance claim · **Evaluation method:** source and documentation review of
the repository state only. No browser or assistive-technology testing, no
axe-core CI run, no keyboard-only end-to-end completion evidence, no PDF/UA
validation and no manual audit were performed for this baseline.

> This page describes **what the product does today** from repository evidence.
> It does **not** certify WCAG 2.2 AA conformance and does **not** replace a
> formal VPAT/ACR produced from audited testing.

## Summary

- **Overall conformance claim:** **Not Evaluated / Does Not Conform (no formal
  evidence)** for all three editors.
- Known suite-wide gaps: no published audited accessibility conformance per app,
  no evidenced CI axe-core gate for the trio, keyboard/focus/contrast/roles and
  states coverage not formally verified, and localization completeness not
  verified across all labels.
- Tagged PDF/UA export is not evidenced as passing a validator for any of the
  three.

## WCAG 2.2 A/AA criteria mapping (baseline)

Every criterion area below is **Not Evaluated**; the column records what is
missing per editor.

| Criterion area | Docs | Sheets | Slides |
|---|---|---|---|
| 1.1 Text Alternatives | Inserted images/equations exist in the UI; programmatic alt-text requirements and coverage across dialogs not audited | Charts and visual elements exist; text alternatives not audited | Slide/media objects exist; alt-text authoring and enforcement not audited |
| 1.3 Adaptable | Heading/structure tools exist (TOC, headings, tables/captions); DOM semantics and reading order not formally tested | Grid/table semantics, header associations and programmatic relationships not tested | Slide/canvas structure and reading order not tested; fixed-canvas behaviour may affect adaptability (not measured) |
| 1.4 Distinguishable | No contrast/reflow/text-spacing evidence; theme behaviour under zoom not verified | No contrast/reflow evidence; grid/canvas rendering under zoom not verified | No contrast/reflow evidence; desktop-first layouts not verified for a11y |
| 2.1 Keyboard Accessible | Toolbar and dialogs exist; complete keyboard path for create→edit→comment→export, and absence of traps, not demonstrated | Grid navigation/editing and toolbar commands exist; complete keyboard path not demonstrated | Toolbars and dialogs exist; complete keyboard path for authoring, comment and export/present flows not demonstrated |
| 2.4 Navigable | Focus management in modals and panels, and focus visibility, not audited | Focus management between grid, formula bar, panels and dialogs not audited | Focus management in canvas, toolbars and modals not audited |
| 2.5 Input Modalities | Touch target sizes and gesture alternatives not measured | Pointer/selection interactions are central; target sizes and non-pointer alternatives not measured | Touch targets and alternatives not measured (issue #2461 tracks the requirement, not met) |
| 3.1/3.2 Readable, Predictable | Suite i18n exists; full en/pt-BR/es coverage and locale behaviour for Docs not verified | Suite i18n exists; locale-aware number/date/currency behaviour in the grid not verified | Suite i18n exists; label coverage and locale behaviour for Slides not verified |
| 3.3 Input Assistance | Validation, error identification and recovery in forms not evaluated | Formula/input validation and correction assistance not evaluated | Validation and recovery in dialogs and authoring flows not evaluated |
| 4.1 Compatible | Some ARIA/live-region patterns may exist; name/role/value and status-message behaviour not audited | Grid/cell roles, recalculation announcements and control naming not audited | Role/state correctness and status announcements, including presenter and collaboration states, not audited |

## Known gaps relevant to enterprise procurement (current)

- No formal WCAG 2.2 AA audit and no published audited VPAT/ACR for Docs,
  Sheets or Slides.
- No evidenced CI axe-core gate reporting zero critical issues for the trio.
- Keyboard-only completion of create→edit→comment→export not evidenced.
- Tagged PDF/UA export not evidenced as passing a validator.
- Full localization and hardcoded-string elimination not evidenced in this
  baseline.
- Sheets: grid accessibility (semantics, focus, announcements) not formally
  verified (tracked in part by related grid/accessibility work).
- Slides: presenter/canvas interactions may rely on pointer and visual
  affordances; assistive-technology support not verified. Responsive/touch
  accessibility and 44 px target compliance not evidenced.
- Docs: review/collaboration features include local-preview behaviours whose
  accessibility has not been assessed.

## Evidence basis

- [Docs](../07-user-interface/apps/docs.md), [Sheets](../07-user-interface/apps/sheet.md)
  and [Slides](../07-user-interface/apps/slides.md) — shipped behaviour and
  preview context.
- Issue #2454 (compliance, records and accessibility scope), #2461
  (mobile/touch scope) and #2493 (grid accessibility gaps).
- Repository source presence of `botui/ui/suite/{docs,sheet,slides}/` and the
  `botdocs`, `botsheet`, `botsheet-core`, `botslides` crates.

## Deferred (not provided by this offline slice)

- Formal manual WCAG 2.2 AA audit and remediated conformance claims.
- Automated axe-core results and gates in CI, plus browser and
  assistive-technology testing.
- PDF/UA validator evidence for exported Docs, Sheets and Slides PDFs.
- Verified keyboard-only and screen-reader transcripts per editor.
- i18n completeness verification (including es) across all three editors.

## See also

- [Security overview](./) — where conformance evidence sits in the
  chapter
- [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md) — the
  DOCX/PPTX/XLSX format contract these editors implement
