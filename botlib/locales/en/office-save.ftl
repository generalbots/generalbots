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
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = the opened file is read-only or cannot be overwritten by this account
office-save-reason-derived-reference = the workbook could not be rewritten safely because a changed formula reaches a derived or untraceable reference (defined name, structured table, spill/array range, cycle, external workbook or missing sheet)
office-save-reason-untraceable-reference = a defined name or structured table reference cannot be traced offline
office-save-reason-link-revoke-failed = the file's shared links could not be revoked before the update
office-save-reason-storage-unavailable = the workbook storage is temporarily unavailable
office-save-reason-access-denied = this account does not have permission for this action
office-save-reason-not-found = the workbook could not be found
office-save-reason-preview-incomplete = the workbook is still a first-viewport preview and is not fully loaded
office-save-reason-resource-limit = the request exceeds a spreadsheet memory, size or range limit
office-save-reason-server-busy = the server is busy with another office export
office-save-reason-destination-exists = the copy destination already exists
office-save-reason-destination-mismatch = the copy destination is not the canonical sibling path
office-save-reason-destination-unsafe = the copy destination is not a safe sibling path
office-save-reason-copy-unavailable = Save a copy is not available for this workbook state
office-save-reason-copy-invalid = the produced copy was not a valid OOXML workbook
office-save-reason-worksheet-protected = the worksheet or range is protected against this change
office-save-reason-calculation-not-checked = calculation freshness was not checked for the persisted workbook
office-save-failure-keeps-edits = The Drive file was not updated; your edits remain in the working model.
office-save-next-step = Next step: {step}
office-save-next-step-write-denied = Use Save a copy to write the sibling workbook, or ask the owner for edit access.
office-save-next-step-derived-reference = Remove or simplify the affected formula or reference, then retry; your edits remain in the working model.
office-save-next-step-link-revoke-failed = Retry the save; if it keeps failing, ask an administrator to check the file's sharing links.
office-save-next-step-source-conflict = Reload the latest Drive file or use Save a copy before saving again; your edits remain in the working model.
office-save-next-step-write-failed = Wait for the automatic retry or save again when the connection is restored; your edits remain in the working model.
office-save-next-step-storage-unavailable = Retry after the connection is restored; your edits remain in the working model.
office-save-next-step-access-denied = Ask the workbook owner for edit access or sign in with the right account, then retry.
office-save-next-step-not-found = Reload the workbook list or save the workbook again before retrying.
office-save-next-step-preview-incomplete = Wait for the full workbook to finish loading, then save again.
office-save-next-step-resource-limit = Reduce the workbook size, cell count or requested range, then retry.
office-save-next-step-server-busy = Wait a few seconds and retry; your edits remain in the working model.
office-save-next-step-destination-exists = Choose a different destination or remove the existing file, then retry.
office-save-next-step-destination-mismatch = Use the canonical .gbsheet.xlsx sibling destination offered by the save status.
office-save-next-step-destination-unsafe = Use the canonical .gbsheet.xlsx sibling destination offered by the save status.
office-save-next-step-copy-unavailable = Save the workbook again and use the copy action offered after a read-only refusal.
office-save-next-step-copy-invalid = Retry the copy; if it keeps failing, simplify the workbook or contact support.
office-save-next-step-worksheet-protected = Unlock the protected sheet or range in the owner account, then retry.
office-save-next-step-generic = Review the error, reload the latest version if needed, and try again; your edits remain in the working model.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = the new Rust Office writer is stopped by the release rollback switch
office-save-reason-release-config-invalid = the Office release configuration is invalid and new Rust writes fail closed
office-save-reason-release-feature-disabled = the Rust Office feature switch for this operation is not enabled
office-save-reason-release-tenant-not-opted-in = this workspace is not opted into the new Rust Office writer
office-save-reason-release-shadow-read-only = shadow mode compares output read-only and cannot save changes
office-save-reason-release-capability-unavailable = this new Rust Office write is not available for the selected format or operation
office-save-reason-mpp-native-write-disabled = native Microsoft Project (.mpp) writing is disabled
office-save-next-step-release-rollback = Your edit was kept. Use the existing save route or ask an administrator to re-enable the new writer; it is not retried automatically.
office-save-next-step-release-config-invalid = Your edit was kept. Ask an administrator to correct the release configuration; the new writer was not used.
office-save-next-step-release-feature-disabled = Your edit was kept. Use the existing save route or ask an administrator to enable the feature for test workspaces.
office-save-next-step-release-tenant-not-opted-in = Your edit was kept. Use the existing save route or ask an administrator to opt this test workspace in.
office-save-next-step-release-shadow-read-only = Your edit was kept. Use the existing save route; shadow mode never writes.
office-save-next-step-release-capability-unavailable = Your edit was kept. Use the existing save route; the refused new writer is not retried automatically.
office-save-next-step-mpp-native-write-disabled = Export Microsoft Project XML instead; your edit was kept and no .mpp file was written.
office-save-reason-block-patch-invalid = the compact block edit did not match the saved document revision
office-save-next-step-block-patch-invalid = Reload the latest revision and retry your edit; your local changes remain in the editor.
office-save-reason-timing-change = animation and transition timing changed
