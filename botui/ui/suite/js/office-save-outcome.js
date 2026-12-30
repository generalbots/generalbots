"use strict";
/*
 * #3270 — vocabulary and normalisation for the office save/export outcome.
 *
 * The three office crates answer with slightly different shapes (a Docs
 * `target`, a Sheet `write_back` state, a Slides `fidelity` + `reason`). This
 * module turns any of them into one outcome the shared notice renders, and owns
 * the machine-code → catalogue-key maps. Strings are translated by
 * `office-save-notice.js` through `gbT()`; keys live in
 * `botlib/locales/<locale>/office-save.ftl`.
 */
(function () {
  var FIDELITY_KEYS = {
    preserved: ["office-save-fidelity-preserved", "Fidelity: preserved — the original package was kept"],
    regenerated: ["office-save-fidelity-regenerated", "Fidelity: regenerated — rebuilt from the editor model"],
    "regenerated+theme": ["office-save-fidelity-regenerated-theme", "Fidelity: regenerated — rebuilt, original theme kept"],
    in_place: ["office-save-fidelity-in-place", "Fidelity: in place — the opened file was patched"],
    model_only: ["office-save-fidelity-model-only", "Fidelity: editor model only"],
    not_written: ["office-save-fidelity-not-written", "Fidelity: not written to Drive"]
  };

  var SAFE_FIDELITY = { preserved: true, in_place: true, model_only: true };

  var REASON_KEYS = {
    structural_change: ["office-save-reason-structural-change", "the slide structure changed"],
    // #4849 — authored animations/transitions require a rebuilt PPTX package.
    timing_change: ["office-save-reason-timing-change", "animation and transition timing changed"],
    text_patch_failed: ["office-save-reason-text-patch-failed", "the original package could not be patched"],
    source_unreadable: ["office-save-reason-source-unreadable", "the original package could not be read"],
    no_source_package: ["office-save-reason-no-source-package", "no original package was retained"],
    write_failed: ["office-save-reason-write-failed", "the Drive file could not be written"],
    export_failed: ["office-save-reason-export-failed", "the export could not be produced"],
    bucket_not_writable: ["office-save-reason-bucket-not-writable", "the source bucket is not writable"],
    no_snapshot: ["office-save-reason-no-snapshot", "no source workbook was retained"],
    "no-snapshot": ["office-save-reason-no-snapshot", "no source workbook was retained"],
    non_ooxml_source: ["office-save-reason-non-ooxml-source", "the source file is not an OOXML package"],
    "non-ooxml-source": ["office-save-reason-non-ooxml-source", "the source file is not an OOXML package"],
    // #4690 — Sheet detected a changed remote revision and refused to overwrite.
    source_conflict: ["office-save-reason-source-conflict", "the opened file changed on Drive since it was opened"],
    // #4690/#4691/#4693 — Sheets typed refusal and status reasons.
    write_denied: ["office-save-reason-write-denied", "the opened file is read-only or cannot be overwritten by this account"],
    derived_reference: [
      "office-save-reason-derived-reference",
      "the workbook could not be rewritten safely because a changed formula reaches a derived or untraceable reference (defined name, structured table, spill/array range, cycle, external workbook or missing sheet)"
    ],
    untraceable_reference: [
      "office-save-reason-untraceable-reference",
      "a defined name or structured table reference cannot be traced offline"
    ],
    link_revoke_failed: [
      "office-save-reason-link-revoke-failed",
      "the file's shared links could not be revoked before the update"
    ],
    storage_unavailable: [
      "office-save-reason-storage-unavailable",
      "the workbook storage is temporarily unavailable"
    ],
    access_denied: [
      "office-save-reason-access-denied",
      "this account does not have permission for this action"
    ],
    not_found: ["office-save-reason-not-found", "the workbook could not be found"],
    preview_incomplete: [
      "office-save-reason-preview-incomplete",
      "the workbook is still a first-viewport preview and is not fully loaded"
    ],
    resource_limit: [
      "office-save-reason-resource-limit",
      "the request exceeds a spreadsheet memory, size or range limit"
    ],
    server_busy: ["office-save-reason-server-busy", "the server is busy with another office export"],
    destination_exists: [
      "office-save-reason-destination-exists",
      "the copy destination already exists"
    ],
    destination_mismatch: [
      "office-save-reason-destination-mismatch",
      "the copy destination is not the canonical sibling path"
    ],
    destination_unsafe: [
      "office-save-reason-destination-unsafe",
      "the copy destination is not a safe sibling path"
    ],
    copy_unavailable: [
      "office-save-reason-copy-unavailable",
      "Save a copy is not available for this workbook state"
    ],
    copy_invalid: [
      "office-save-reason-copy-invalid",
      "the produced copy was not a valid OOXML workbook"
    ],
    worksheet_protected: [
      "office-save-reason-worksheet-protected",
      "the worksheet or range is protected against this change"
    ],
    // #3301 — botdocs `SaveBackError::FidelityRefused::code()`: the opened
    // `.docx` was not patched because the patch would have destroyed something.
    doc_save_fidelity_refused: [
      "office-save-reason-doc-save-fidelity-refused",
      "the file could not be rewritten without losing its formatting"
    ],
    // #3264 — the DOCX package stored beside the document was not refreshed.
    docx_patch_refused: [
      "office-save-reason-package-not-refreshed",
      "the stored Word package could not be refreshed"
    ],
    // The other two refusals that still reach a 200 with the Docs copy saved
    // (botdocs `payload.rs::keeps_docs_copy`).
    doc_save_not_representable: [
      "office-save-reason-not-representable",
      "Docs can only write back .docx and .html files"
    ],
    doc_save_regenerate_failed: ["office-save-reason-regenerate-failed", "the document could not be rebuilt from the text"],
    // #4828 — a compact block patch that no longer addresses the stored body.
    block_patch_invalid: ["office-save-reason-block-patch-invalid", "the compact block edit did not match the saved document revision"],
    // #4721 Q05 — release-gate refusals from the server response adapter.
    release_rollback: ["office-save-reason-release-rollback", "the new Rust Office writer is stopped by the release rollback switch"],
    release_config_invalid: ["office-save-reason-release-config-invalid", "the Office release configuration is invalid and new Rust writes fail closed"],
    release_feature_disabled: ["office-save-reason-release-feature-disabled", "the Rust Office feature switch for this operation is not enabled"],
    release_tenant_not_opted_in: ["office-save-reason-release-tenant-not-opted-in", "this workspace is not opted into the new Rust Office writer"],
    release_shadow_read_only: ["office-save-reason-release-shadow-read-only", "shadow mode compares output read-only and cannot save changes"],
    release_capability_unavailable: ["office-save-reason-release-capability-unavailable", "this new Rust Office write is not available for the selected format or operation"],
    mpp_native_write_disabled: ["office-save-reason-mpp-native-write-disabled", "native Microsoft Project (.mpp) writing is disabled"]
  };

  // #3301 — the typed reasons a DOCX patch was refused, from
  // `botdocs::docx_patch::DocxPatchWarning::code()`. Each one names the change
  // that could not be preserved; values carry the file/model counts.
  var PATCH_WARNING_KEYS = {
    paragraph_count_drift: [
      "office-save-patch-paragraph-count-drift",
      "The file has {source} paragraph(s) and the editor has {model}: matching them by position would corrupt the file."
    ],
    unpatchable_paragraph: [
      "office-save-patch-unpatchable-paragraph",
      "Paragraph {paragraph} has no text that can be rewritten without destroying its formatting."
    ],
    package_unreadable: [
      "office-save-patch-package-unreadable",
      "The stored package could not be read ({detail})."
    ],
    // #4210 — a table style/format or row/cell structure edit the paragraph
    // patcher cannot express. The Drive file stays untouched; the editable
    // model is kept in Docs and the user can ask for a clearly described
    // rebuilt copy (allow_regenerate).
    table_style_change: [
      "office-save-patch-table-style-change",
      "Table {table} changed its style or formatting, which cannot be written back safely."
    ],
    table_structure_change: [
      "office-save-patch-table-structure-change",
      "Table {table} changed its rows, columns, spans or cells (including empty rows), which cannot be written back safely."
    ],
    // #4685 — the remaining typed DOCX patch refusals travel through the same
    // agent/UI save response; each needs a readable label instead of falling
    // back to the raw machine code.
    docx_source_read_failed: [
      "office-save-patch-docx-source-read-failed",
      "The stored Word package could not be read ({detail})."
    ],
    docx_source_missing: [
      "office-save-patch-docx-source-missing",
      "The stored Word package is missing ({detail})."
    ],
    docx_preservation_conflict: [
      "office-save-patch-docx-preservation-conflict",
      "The edit would detach protected content, so the stored Word package was left untouched ({detail})."
    ]
  };

  var WARNING_KEYS = {
    rich_text_flattened: ["office-save-warning-rich-text-flattened", "Rich text was flattened to plain text."],
    formula_structure_lost: ["office-save-warning-formula-structure-lost", "The formula's shared/array structure was lost."],
    worksheet_not_patched: ["office-save-warning-worksheet-not-patched", "A worksheet part was left untouched; its cells may not match the editor."]
  };

  // #3272 — the sheet write-back reports its own typed state. Each code maps
  // to the reason the save notice explains, with an actionable next step.
  var WRITE_BACK_REASONS = {
    write_denied: "write_denied",
    produce_failed: "derived_reference",
    link_revoke_failed: "link_revoke_failed",
    conflict: "source_conflict",
    storage_failed: "write_failed",
    write_timeout: "write_failed",
    timed_out: "write_failed",
    retry_exhausted: "write_failed"
  };

  // Top-level save/status/copy refusal codes that do not carry write_back.
  var TOP_LEVEL_REASONS = {
    // #4685 — Docs source precondition (`doc_save_conflict`) and stored
    // revision (`doc_save_version_conflict`) conflicts use the same
    // revision-conflict policy as Sheets, so large-save and normal-save
    // refusals share one vocabulary.
    doc_save_conflict: "source_conflict",
    doc_save_version_conflict: "source_conflict",
    office_payload_too_large: "resource_limit",
    office_memory_budget_exceeded: "resource_limit",
    office_busy: "server_busy",
    sheet_storage_unavailable: "storage_unavailable",
    sheet_preview_incomplete: "preview_incomplete",
    sheet_range_too_large: "resource_limit",
    sheet_acl_denied: "access_denied",
    sheet_read_only: "access_denied",
    sheet_unauthenticated: "access_denied",
    policy_range_protected: "worksheet_protected",
    policy_range_role_denied: "access_denied",
    policy_export_denied: "access_denied",
    worksheet_protected: "worksheet_protected",
    sheet_not_found: "not_found",
    sheet_id_required: "not_found",
    sheet_not_saved: "not_found",
    sheet_copy_no_source: "copy_unavailable",
    sheet_copy_not_available: "copy_unavailable",
    sheet_copy_destination_mismatch: "destination_mismatch",
    sheet_copy_destination_unsafe: "destination_unsafe",
    sheet_copy_forbidden: "access_denied",
    sheet_copy_destination_exists: "destination_exists",
    sheet_copy_storage_unavailable: "storage_unavailable",
    sheet_copy_produce_failed: "derived_reference",
    sheet_copy_candidate_invalid: "copy_invalid",
    sheet_copy_upload_failed: "write_failed",
    doc_save_block_patch_invalid: "block_patch_invalid",
    // #4721 Q05 — typed release-gate refusals never fall back silently.
    office_release_rollback_active: "release_rollback",
    office_release_config_invalid: "release_config_invalid", office_release_policy_not_fail_closed: "release_config_invalid",
    office_release_feature_disabled: "release_feature_disabled", office_release_disabled: "release_feature_disabled", office_release_shadow_disabled: "release_capability_unavailable",
    office_release_opt_in_missing: "release_tenant_not_opted_in", office_release_opt_in_required: "release_tenant_not_opted_in", office_release_tenant_required: "release_tenant_not_opted_in", office_release_tenant_not_opted_in: "release_tenant_not_opted_in",
    office_release_shadow_read_only: "release_shadow_read_only", office_release_write_not_allowed: "release_capability_unavailable", office_release_unsupported: "release_capability_unavailable",
    office_release_legacy_unsupported: "release_capability_unavailable", office_release_unknown_format: "release_capability_unavailable", office_release_unknown_operation: "release_capability_unavailable",
    office_release_unknown_capability: "release_capability_unavailable", office_release_ambiguous_capability: "release_capability_unavailable",
    office_release_unknown_output: "release_capability_unavailable", office_release_native_write_disabled: "release_capability_unavailable",
    office_release_output_format_mismatch: "release_capability_unavailable", mpp_native_write_disabled: "mpp_native_write_disabled"
  };

  var NEXT_STEP_KEYS = {
    write_denied: ["office-save-next-step-write-denied", "Use Save a copy to write the sibling workbook, or ask the owner for edit access."],
    source_conflict: ["office-save-next-step-source-conflict", "Reload the latest Drive file or use Save a copy before saving again; your edits remain in the working model."],
    derived_reference: ["office-save-next-step-derived-reference", "Remove or simplify the affected formula or reference, then retry; your edits remain in the working model."],
    untraceable_reference: ["office-save-next-step-derived-reference", "Remove or simplify the affected formula or reference, then retry; your edits remain in the working model."],
    link_revoke_failed: ["office-save-next-step-link-revoke-failed", "Retry the save; if it keeps failing, ask an administrator to check the file's sharing links."],
    write_failed: ["office-save-next-step-write-failed", "Wait for the automatic retry or save again when the connection is restored; your edits remain in the working model."],
    storage_unavailable: ["office-save-next-step-storage-unavailable", "Retry after the connection is restored; your edits remain in the working model."],
    access_denied: ["office-save-next-step-access-denied", "Ask the workbook owner for edit access or sign in with the right account, then retry."],
    not_found: ["office-save-next-step-not-found", "Reload the workbook list or save the workbook again before retrying."],
    preview_incomplete: ["office-save-next-step-preview-incomplete", "Wait for the full workbook to finish loading, then save again."],
    resource_limit: ["office-save-next-step-resource-limit", "Reduce the workbook size, cell count or requested range, then retry."],
    server_busy: ["office-save-next-step-server-busy", "Wait a few seconds and retry; your edits remain in the working model."],
    destination_exists: ["office-save-next-step-destination-exists", "Choose a different destination or remove the existing file, then retry."],
    destination_mismatch: ["office-save-next-step-destination-mismatch", "Use the canonical .gbsheet.xlsx sibling destination offered by the save status."],
    destination_unsafe: ["office-save-next-step-destination-unsafe", "Use the canonical .gbsheet.xlsx sibling destination offered by the save status."],
    copy_unavailable: ["office-save-next-step-copy-unavailable", "Save the workbook again and use the copy action offered after a read-only refusal."],
    copy_invalid: ["office-save-next-step-copy-invalid", "Retry the copy; if it keeps failing, simplify the workbook or contact support."],
    worksheet_protected: ["office-save-next-step-worksheet-protected", "Unlock the protected sheet or range in the owner account, then retry."],
    block_patch_invalid: ["office-save-next-step-block-patch-invalid", "Reload the latest revision and retry your edit; your local changes remain in the editor."],
    release_rollback: ["office-save-next-step-release-rollback", "Your edit was kept. Use the existing save route or ask an administrator to re-enable the new writer; it is not retried automatically."],
    release_config_invalid: ["office-save-next-step-release-config-invalid", "Your edit was kept. Ask an administrator to correct the release configuration; the new writer was not used."],
    release_feature_disabled: ["office-save-next-step-release-feature-disabled", "Your edit was kept. Use the existing save route or ask an administrator to enable the feature for test workspaces."],
    release_tenant_not_opted_in: ["office-save-next-step-release-tenant-not-opted-in", "Your edit was kept. Use the existing save route or ask an administrator to opt this test workspace in."],
    release_shadow_read_only: ["office-save-next-step-release-shadow-read-only", "Your edit was kept. Use the existing save route; shadow mode never writes."],
    release_capability_unavailable: ["office-save-next-step-release-capability-unavailable", "Your edit was kept. Use the existing save route; the refused new writer is not retried automatically."],
    mpp_native_write_disabled: ["office-save-next-step-mpp-native-write-disabled", "Export Microsoft Project XML instead; your edit was kept and no .mpp file was written."]
  };

  function isReleaseRefusal(value) {
    var code = value && typeof value === "object" ? (value.code || value.error || "") : (value || "");
    code = String(code);
    return code.indexOf("office_release_") === 0 || code === "mpp_native_write_disabled";
  }

  function typedCodeOf(response) {
    if (response.code) return String(response.code);
    var error = typeof response.error === "string" ? response.error.trim() : "";
    return /^[a-z][a-z0-9_]+$/.test(error) && TOP_LEVEL_REASONS[error] ? error : null;
  }

  function classifyProduce(detail) {
    var text = String(detail || "").toLowerCase();
    if (!text) return "derived_reference";
    if (text.indexOf("untraceable") !== -1 || text.indexOf("cannot be traced") !== -1) {
      return "untraceable_reference";
    }
    return "derived_reference";
  }

  function numberOrNull(value) {
    if (value === null || value === undefined || value === "") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function pickNumber() {
    for (var i = 0; i < arguments.length; i++) {
      var value = numberOrNull(arguments[i]);
      if (value !== null) return value;
    }
    return null;
  }

  function warningCodes(input) {
    var codes = [];
    var list = input.warnings || input.passthrough_warnings || input.warning_codes;
    if (typeof list === "string") list = list.split(",");
    if (Array.isArray(list)) {
      list.forEach(function (item) {
        if (item && typeof item === "object" && item.code) codes.push(String(item.code));
        else if (typeof item === "string" && item.trim()) codes.push(item.trim());
      });
    }
    return codes;
  }

  /* #3301 — `docx_patch.warnings` are objects (`{code, source, model}`); keep
   * the parameters so the notice can name the actual paragraphs or counts. */
  function patchWarnings(patch) {
    var list = patch && Array.isArray(patch.warnings) ? patch.warnings : [];
    var out = [];
    list.forEach(function (warning) {
      if (!warning || !warning.code) return;
      var params = {};
      Object.keys(warning).forEach(function (key) {
        if (key !== "code") params[key] = warning[key];
      });
      out.push({ code: String(warning.code), params: params });
    });
    return out;
  }

  function saveTarget(value) {
    if (!value || typeof value !== "object") return null;
    var target = { bucket: value.bucket || null, path: value.path || null, in_place: value.in_place === true };
    return target.path || target.bucket ? target : null;
  }

  function normalize(input, opts) {
    var response = input || {};
    var options = opts || {};
    var target = response.target || response.save_target || null;
    var writeBack = response.write_back || null;
    if (!target && writeBack && writeBack.path && writeBack.state === "ok") {
      target = {
        bucket: writeBack.bucket || null,
        path: writeBack.path,
        in_place: writeBack.in_place === true
      };
    }
    var report = response.passthrough || response.report || {};
    var warnings = warningCodes(response);
    // #3301 — a refused DOCX write-back carries the typed paragraphs in
    // `docx_patch` and the object left byte-for-byte untouched in
    // `untouched_source` (botdocs `DocsSaveResponse`).
    var patch = response.docx_patch || report.docx_patch || null;
    var patchReasons = patchWarnings(patch);
    var untouched = saveTarget(response.untouched_source || response.untouchedSource);
    var warningCount = pickNumber(
      response.passthrough_warning_count,
      response.warning_count,
      report.warning_count
    );
    if (warningCount === null) warningCount = warnings.length + patchReasons.length;
    var fidelity = response.fidelity || response.save_fidelity || null;
    var reason = response.reason || response.fidelity_reason || null;
    var topCode = typedCodeOf(response);
    var writeBackCode = writeBack && writeBack.code ? String(writeBack.code) : null;
    var ok = response.success !== false && response.ok !== false;
    // #4721 Q05 — a release refusal is always a failure, even without success:false.
    if (isReleaseRefusal(topCode)) ok = false;
    if (writeBack && (writeBack.state === "pending_retry" || writeBack.state === "failed")) {
      ok = false;
      fidelity = "not_written";
      reason = reason || WRITE_BACK_REASONS[writeBack.code] || "write_failed";
    }
    if (!ok && !reason && topCode) reason = TOP_LEVEL_REASONS[topCode] || null;
    if (!ok && writeBackCode === "produce_failed") {
      reason = classifyProduce(response.error || response.message || writeBack.reason);
    }
    // #4140 — for Slides a `model_only` receipt is a save only when it names
    // the deck object the server created/updated. Without that identity the
    // deck stayed local, so the shared notice must say "Save failed" instead of
    // rendering a green "Saved" receipt. Docs/Sheet keep their model-only copy
    // behaviour: their server artifact is the saved document themselves.
    if (options.app === "slides" && ok && fidelity === "model_only") {
      /* #4140 — a `target` object is not an identity by itself: a serialised
       * default `SaveTargetInfo` carries empty `bucket`/`path`, exactly like no
       * target at all. Validate it the same way the Slides close gate does, so
       * the receipt cannot say "Saved" while the deck stayed local. */
      var identity = saveTarget(target);
      var durable = response.durable === true || response.server_id || response.serverId;
      if (!identity && !durable) {
        ok = false;
        reason = "not_persisted";
      }
    }
    if (!fidelity && target && target.in_place) fidelity = "in_place";
    return {
      kind: options.kind === "export" ? "export" : "save",
      ok: ok,
      id: response.id || null,
      target: target,
      fidelity: fidelity ? String(fidelity) : null,
      reason: reason,
      preserved: pickNumber(response.cells_preserved, response.cellsPreserved, report.cells_preserved),
      reemitted: pickNumber(response.cells_reemitted, response.cellsReemitted, report.cells_reemitted),
      warningCount: warningCount || 0,
      warnings: warnings,
      patch: patch
        ? {
            preserved: numberOrNull(patch.preserved),
            reemitted: numberOrNull(patch.re_emitted),
            warnings: patchReasons
          }
        : null,
      untouched: untouched,
      classification: response.classification || null,
      message: response.message || response.error || null,
      filename: options.filename || null,
      app: options.app || null,
      code: topCode || writeBackCode || null,
      writeBackCode: writeBackCode,
      calculation: response.calculation || null
    };
  }

  function isDegraded(outcome) {
    if (!outcome.ok) return true;
    // #3301 — the opened file was deliberately left untouched: the edit reached
    // only the Docs copy, so the save must never look like a clean one. The
    // fidelity code alone cannot say this (`model_only` also covers a document
    // that simply has no Drive file), so `untouched_source` decides it.
    if (outcome.untouched) return true;
    if (outcome.warningCount > 0) return true;
    if (!outcome.fidelity) return false;
    // A brand-new Docs document gets its default DOCX package generated from
    // the editor model: regenerated without a refusal reason is the normal
    // created package, not a degraded source rebuild.
    if (outcome.fidelity === "regenerated" && !outcome.reason) return false;
    return SAFE_FIDELITY[outcome.fidelity] !== true;
  }

  window.GBOfficeOutcome = {
    normalize: normalize,
    isDegraded: isDegraded, isReleaseRefusal: isReleaseRefusal,
    numberOrNull: numberOrNull,
    classifyProduce: classifyProduce,
    FIDELITY_KEYS: FIDELITY_KEYS,
    REASON_KEYS: REASON_KEYS,
    NEXT_STEP_KEYS: NEXT_STEP_KEYS,
    WRITE_BACK_REASONS: WRITE_BACK_REASONS,
    TOP_LEVEL_REASONS: TOP_LEVEL_REASONS,
    WARNING_KEYS: WARNING_KEYS,
    PATCH_WARNING_KEYS: PATCH_WARNING_KEYS
  };
})();
