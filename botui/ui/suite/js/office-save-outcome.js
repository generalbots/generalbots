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
    html: ["office-save-fidelity-html", "Fidelity: HTML copy — no Office package"],
    model_only: ["office-save-fidelity-model-only", "Fidelity: editor model only"],
    not_written: ["office-save-fidelity-not-written", "Fidelity: not written to Drive"]
  };

  var SAFE_FIDELITY = { preserved: true, in_place: true, html: true, model_only: true };

  var REASON_KEYS = {
    structural_change: ["office-save-reason-structural-change", "the slide structure changed"],
    text_patch_failed: ["office-save-reason-text-patch-failed", "the original package could not be patched"],
    source_unreadable: ["office-save-reason-source-unreadable", "the original package could not be read"],
    no_source_package: ["office-save-reason-no-source-package", "no original package was retained"],
    write_failed: ["office-save-reason-write-failed", "the Drive file could not be written"],
    export_failed: ["office-save-reason-export-failed", "the export could not be produced"],
    bucket_not_writable: ["office-save-reason-bucket-not-writable", "the source bucket is not writable"],
    no_snapshot: ["office-save-reason-no-snapshot", "no source workbook was retained"],
    "no-snapshot": ["office-save-reason-no-snapshot", "no source workbook was retained"],
    non_ooxml_source: ["office-save-reason-non-ooxml-source", "the source file is not an OOXML package"],
    "non-ooxml-source": ["office-save-reason-non-ooxml-source", "the source file is not an OOXML package"]
  };

  var WARNING_KEYS = {
    rich_text_flattened: ["office-save-warning-rich-text-flattened", "Rich text was flattened to plain text."],
    formula_structure_lost: ["office-save-warning-formula-structure-lost", "The formula's shared/array structure was lost."],
    worksheet_not_patched: ["office-save-warning-worksheet-not-patched", "A worksheet part was left untouched; its cells may not match the editor."]
  };

  // #3272 — the sheet write-back reports its own typed state. These codes all
  // mean the same thing to a reader: the Drive file was not written.
  var WRITE_BACK_REASONS = {
    write_denied: "write_failed",
    produce_failed: "write_failed",
    link_revoke_failed: "write_failed",
    storage_failed: "write_failed",
    write_timeout: "write_failed",
    retry_exhausted: "write_failed"
  };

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
    var warningCount = pickNumber(
      response.passthrough_warning_count,
      response.warning_count,
      report.warning_count,
      warnings.length
    );
    var fidelity = response.fidelity || response.save_fidelity || null;
    var reason = response.reason || response.fidelity_reason || null;
    var ok = response.success !== false && response.ok !== false;
    if (writeBack && (writeBack.state === "pending_retry" || writeBack.state === "failed")) {
      ok = false;
      fidelity = "not_written";
      reason = reason || WRITE_BACK_REASONS[writeBack.code] || "write_failed";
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
      message: response.message || response.error || null,
      filename: options.filename || null
    };
  }

  function isDegraded(outcome) {
    if (!outcome.ok) return true;
    if (outcome.warningCount > 0) return true;
    if (!outcome.fidelity) return false;
    if (outcome.fidelity === "html" && outcome.target && outcome.target.in_place === false) {
      // Docs saved only its own copy and deliberately left the opened Office
      // file untouched; the message explains why.
      return true;
    }
    return SAFE_FIDELITY[outcome.fidelity] !== true;
  }

  window.GBOfficeOutcome = {
    normalize: normalize,
    isDegraded: isDegraded,
    numberOrNull: numberOrNull,
    FIDELITY_KEYS: FIDELITY_KEYS,
    REASON_KEYS: REASON_KEYS,
    WARNING_KEYS: WARNING_KEYS
  };
})();
