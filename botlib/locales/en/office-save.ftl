# =============================================================================
# General Bots — en — Office save/export outcome (#3270)
# English is the source of truth: every key must be mirrored in all locales.
# Placeholders ({path}, {count}, {reason}, {code}, {fidelity}) are preserved.
# =============================================================================

office-save-title-saved = Saved
office-save-title-degraded = Saved with a warning
office-save-title-failed = Save failed
office-save-title-exported = Exported
office-save-title-export-degraded = Exported with a warning

office-save-target-in-place = Written in place: {path}
office-save-target-copy = Written as a copy: {path} (the opened file is unchanged)
office-save-target-model-only = Saved in General Bots only — this item has no Drive file to update.
office-save-target-unknown = The server did not report which file was written.
office-save-export-file = File: {path}

office-save-fidelity-preserved = Fidelity: preserved — the original package was kept
office-save-fidelity-regenerated = Fidelity: regenerated — rebuilt from the editor model
office-save-fidelity-regenerated-theme = Fidelity: regenerated — rebuilt, original theme kept
office-save-fidelity-in-place = Fidelity: in place — the opened file was patched
office-save-fidelity-html = Fidelity: HTML copy — no Office package
office-save-fidelity-model-only = Fidelity: editor model only
office-save-fidelity-not-written = Fidelity: not written to Drive
office-save-fidelity-unknown = Fidelity: {fidelity}

office-save-reason = Why: {reason}
office-save-reason-structural-change = the slide structure changed
office-save-reason-text-patch-failed = the original package could not be patched
office-save-reason-source-unreadable = the original package could not be read
office-save-reason-no-source-package = no original package was retained
office-save-reason-write-failed = the Drive file could not be written
office-save-reason-export-failed = the export could not be produced
office-save-reason-bucket-not-writable = the source bucket is not writable
office-save-reason-no-snapshot = no source workbook was retained
office-save-reason-non-ooxml-source = the source file is not an OOXML package

office-save-cells-preserved = Cells kept byte-identical: {count}
office-save-cells-reemitted = Cells re-emitted: {count}

office-save-warning-degraded = Some formatting from the source may be lost.
office-save-warning-not-written = The editor content was saved, but the Drive file was not updated.
office-save-warning-html-only = The opened Office file was not updated; only the General Bots copy changed.
office-save-warning-rich-text-flattened = Rich text was flattened to plain text.
office-save-warning-formula-structure-lost = The formula's shared/array structure was lost.
office-save-warning-worksheet-not-patched = A worksheet part was left untouched; its cells may not match the editor.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = The opened file was left untouched: {path}
office-save-reason-doc-save-fidelity-refused = the file could not be rewritten without losing its formatting
office-save-reason-package-not-refreshed = the stored Word package could not be refreshed
office-save-reason-not-representable = Docs can only write back .docx and .html files
office-save-reason-regenerate-failed = the document could not be rebuilt from the text
office-save-patch-not-preserved = Changes that could not be preserved:
office-save-patch-paragraph-count-drift = The file has {source} paragraph(s) and the editor has {model}: matching them by position would corrupt the file.
office-save-patch-unpatchable-paragraph = Paragraph {paragraph} has no text that can be rewritten without destroying its formatting.
office-save-patch-package-unreadable = The stored package could not be read ({detail}).
office-save-patch-table-style-change = Table {table} changed its style or formatting, which cannot be written back safely.
office-save-patch-table-structure-change = Table {table} changed its rows, columns, spans or cells (including empty rows), which cannot be written back safely.
office-save-patch-docx-source-read-failed = The stored Word package could not be read ({detail}).
office-save-patch-docx-source-missing = The stored Word package is missing ({detail}).
office-save-patch-docx-preservation-conflict = The edit would detach protected content, so the stored Word package was left untouched ({detail}).
office-save-rebuild-copy-action = Save a rebuilt copy
office-save-rebuild-copy-detail = The opened Drive file will be rebuilt from the editor text; unsupported table formatting will not be preserved.
office-save-warning-unknown = Warning: {code}
office-save-more-warnings = and {count} more warning(s)

office-save-dismiss = Dismiss save notice
office-save-no-report = The server did not report a save outcome.

office-save-classification-export = Classification: {label}
office-save-classification-downgrade = Classification: {label} — the watermark was not applied to this export.
office-save-reason-source-conflict = the opened file changed on Drive since it was opened
