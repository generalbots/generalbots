# Office Accessibility Conformance Report (VPAT-style baseline) — Slides

Record what can be evidenced about Slides accessibility from the offline suite slice, and list the gaps that must stay open until tested.

## Summary

This is a baseline, not a certification. Only statements backed by the shipped markup, local catalogs or the design system are recorded; a criterion with no evidence is marked open.

| Area | Evidence basis | Status |
|---|---|---|
| Keyboard operation | suite app markup and handlers | recorded where verified |
| Labels and roles | `data-i18n` keys and ARIA attributes | recorded where present |
| Colour and contrast | `--id-*` tokens in `DESIGN-SYSTEM.md` | token-level evidence only |
| Focus indication | `box-shadow: var(--id-focus)` | token-level evidence only |

## WCAG 2.2 A/AA criteria mapping (baseline)

| Criterion | Evidence | Result |
|---|---|---|
| 1.1.1 Non-text content | alt text on shipped SVG artwork | evidenced where present |
| 1.4.3 Contrast (minimum) | identity tokens, theme contract | token-level only |
| 2.1.1 Keyboard | slide controls and editor handlers | evidenced where present |
| 4.1.2 Name, role, value | `data-i18n`, ARIA attributes | evidenced where present |

A row without an observed result is **not assessed**, not "pass".

## Known gaps relevant to enterprise/a11y procurement (current)

| Gap | Why it stays open |
|---|---|
| Screen-reader pass over a presentation | requires a browser session with assistive technology |
| Reading order of slide content | must be exercised in the running app |
| Localisation coverage in every locale catalog | key presence must be checked per catalog |

## Evidence basis for this baseline

- `botui/ui/suite/slides/` markup and its modules, with `botlib/locales/en/ui-*.ftl` for labels.
- The mandatory design system `DESIGN-SYSTEM.md` at the repository root for tokens, focus and contrast rules.
- No CDN and no ad-hoc colours: every visual claim must trace to a token.

## Deferred (not provided by this offline slice)

A signed VPAT, an independent audit report and a dated conformance claim are not shipped in this repository. Do not present this page as one.

## Related

- [Office accessibility baseline — Docs](./office-a11y-conformance-docs.md)
- [Office accessibility baseline — Sheets](./office-a11y-conformance-sheets.md)
- [Security policy](./security-policy.md)
- [Compliance requirements](./compliance-requirements.md)
