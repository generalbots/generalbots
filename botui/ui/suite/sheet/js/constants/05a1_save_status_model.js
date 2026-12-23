"use strict";

/**
 * #4690 — pure normalisation for the Sheets save report and save-status reply.
 *
 * The save reply and `/api/sheet/save-status` carry separate machine objects:
 * `model_saved`, `write_back`, `source_update` (exact destination, in-place vs
 * sibling, retry/conflict, read-only copy action) and `calculation` (honest
 * formula cache coverage; never "freshly calculated" for an old cache).
 *
 * This module only turns those payloads into status specs. The DOM renderer in
 * `05a2_save_status.js` translates the specs through `SheetI18n.t()`/`gbT()`.
 * No hardcoded user-facing text lives here.
 */
(function () {
  var STATUS_NO_SOURCE = "sheet-save-status-title-no-source";

  function numberOf(value) {
    return (typeof value === "number" && isFinite(value)) ? value : null;
  }

  function codeOf(value) {
    var code = value ? String(value) : "unknown";
    // `SaveBackState` serialises `TimedOut` as `timed_out`, while the stable
    // `SaveBackCode::as_str()` label used by `source_update.retry` is
    // `write_timeout`. Keep the fallback vocabulary identical.
    return code === "timed_out" ? "write_timeout" : code;
  }

  function siblingPath(path) {
    var text = String(path || "");
    if (!text || text.endsWith(".gbsheet.xlsx")) return text;
    var base = text;
    [".xlsx", ".xlsm", ".xls", ".ods"].some(function (suffix) {
      if (text.endsWith(suffix)) {
        base = text.slice(0, text.length - suffix.length);
        return true;
      }
      return false;
    });
    return base + ".gbsheet.xlsx";
  }

  function retryOf(source) {
    if (!source || !source.retry || typeof source.retry !== "object") return null;
    var retry = {
      code: codeOf(source.retry.code),
      attempts: numberOf(source.retry.attempts) || 0,
    };
    if (numberOf(source.retry.next_retry_in_ms) !== null) {
      retry.next_retry_in_ms = numberOf(source.retry.next_retry_in_ms);
    }
    if (source.retry.terminal === true) retry.terminal = true;
    return retry;
  }

  function emptySource(persistedDraft) {
    return {
      state: "no_source",
      persisted_draft: persistedDraft === true,
      source_updated: false,
      destination: null,
      converted_sibling: null,
      retry: null,
      copy_action: null,
    };
  }

  function sourceFromWriteBack(writeBack, modelSaved) {
    if (!writeBack || typeof writeBack !== "object") {
      return emptySource(modelSaved === true);
    }
    // A typed write-back state means the working model was persisted first.
    var persisted = modelSaved !== false;
    var path = writeBack.path || null;
    var stateName = writeBack.state || "no_target";
    if (stateName === "no_target") {
      return emptySource(persisted);
    }
    if (stateName === "ok") {
      var inPlace = writeBack.in_place === true;
      return {
        state: inPlace ? "updated_in_place" : "saved_sibling",
        persisted_draft: persisted,
        source_updated: inPlace,
        destination: path,
        converted_sibling: inPlace ? null : path,
        retry: null,
        copy_action: null,
      };
    }
    if (stateName === "pending_retry") {
      return {
        state: "pending_retry",
        persisted_draft: persisted,
        source_updated: false,
        destination: path,
        converted_sibling: null,
        retry: {
          code: codeOf(writeBack.code),
          attempts: numberOf(writeBack.attempts) || 0,
          next_retry_in_ms: numberOf(writeBack.next_retry_in_ms) || 0,
        },
        copy_action: null,
      };
    }
    var code = codeOf(writeBack.code);
    var copyAction = null;
    if (code === "write_denied" && path) {
      copyAction = {
        action: "save_copy",
        destination: siblingPath(path),
        reason: "source_read_only",
      };
    }
    return {
      state: code === "conflict" ? "conflict" : "failed",
      persisted_draft: persisted,
      source_updated: false,
      destination: path,
      converted_sibling: null,
      retry: {
        code: code,
        attempts: numberOf(writeBack.attempts) || 0,
        terminal: true,
      },
      copy_action: copyAction,
    };
  }

  function normalizeSourceUpdate(response) {
    var body = (response && typeof response === "object") ? response : {};
    var raw = body.source_update;
    if (raw && typeof raw === "object") {
      var normalized = {
        state: raw.state || "no_source",
        persisted_draft: typeof raw.persisted_draft === "boolean"
          ? raw.persisted_draft
          : body.model_saved === true,
        source_updated: raw.source_updated === true,
        destination: raw.destination || null,
        converted_sibling: raw.converted_sibling || null,
        retry: retryOf(raw),
        copy_action: null,
      };
      if (raw.copy_action && typeof raw.copy_action === "object") {
        normalized.copy_action = {
          action: raw.copy_action.action || "save_copy",
          destination: raw.copy_action.destination || "",
          reason: raw.copy_action.reason || "source_read_only",
        };
      }
      if (!normalized.destination && body.write_back && body.write_back.path) {
        normalized.destination = body.write_back.path;
      }
      return normalized;
    }
    return sourceFromWriteBack(body.write_back, body.model_saved);
  }

  function normalizeCalculation(response) {
    var raw = response && response.calculation;
    if (!raw || typeof raw !== "object") {
      return {
        state: "not_checked",
        verified_fresh: false,
        formula_cells: null,
        missing_cache: null,
        error_cells: null,
      };
    }
    var stateName = raw.state || "not_checked";
    if (stateName === "not_verified") stateName = "not_checked";
    // Saving does not calculate. Cached or unchecked results must never be
    // presented as freshly calculated, whatever a payload claims.
    var saveStates = ["no_formulas", "missing_cache", "cached_unverified", "not_checked"];
    var verified = raw.verified_fresh === true && saveStates.indexOf(stateName) === -1;
    return {
      state: stateName,
      verified_fresh: verified,
      formula_cells: numberOf(raw.formula_cells),
      missing_cache: numberOf(raw.missing_cache),
      error_cells: numberOf(raw.error_cells),
    };
  }

  function normalize(response) {
    return {
      source_update: normalizeSourceUpdate(response),
      calculation: normalizeCalculation(response),
    };
  }

  function sourceTitleSpec(source) {
    switch (source.state) {
      case "updated_in_place":
      case "saved_sibling":
        return { key: "sheet-save-status-title-saved", fallback: "Saved" };
      case "pending_retry":
        return { key: "sheet-save-status-title-pending", fallback: "Save pending retry" };
      case "conflict":
        return {
          key: "sheet-save-status-title-conflict",
          fallback: "Source changed — not overwritten",
        };
      case "failed":
        return { key: "sheet-save-status-title-failed", fallback: "Save failed" };
      default:
        return {
          key: STATUS_NO_SOURCE,
          fallback: "Saved in General Bots",
        };
    }
  }

  function sourceTone(source) {
    if (source.state === "failed" || source.state === "conflict") return "is-error";
    if (source.state === "pending_retry" || source.state === "saved_sibling") return "is-warn";
    return "is-ok";
  }

  function sourceLines(source) {
    var lines = [];
    if (source.persisted_draft) {
      lines.push({ key: "sheet-save-status-model-saved", fallback: "Working model saved" });
    }
    var path = source.destination || "";
    var retry = source.retry || {};
    var code = retry.code || "unknown";
    var attempts = retry.attempts || 0;
    switch (source.state) {
      case "no_source":
        lines.push({
          key: "sheet-save-status-no-source",
          fallback: "No Drive file to update; the workbook is saved in General Bots.",
        });
        break;
      case "updated_in_place":
        lines.push({
          key: "sheet-save-status-in-place",
          fallback: "Updated opened file: { $path }",
          params: { path: path },
        });
        break;
      case "saved_sibling":
        lines.push({
          key: "sheet-save-status-sibling",
          fallback: "Saved copy: { $path } (opened file unchanged)",
          params: { path: path },
        });
        break;
      case "pending_retry":
        lines.push({
          key: "sheet-save-status-pending",
          fallback: "Write to { $path } pending retry ({ $code }, attempt { $attempts })",
          params: { path: path, code: code, attempts: attempts },
        });
        break;
      case "conflict":
        lines.push({
          key: "sheet-save-status-conflict",
          fallback: "Remote file changed since it was opened; { $path } was not overwritten",
          params: { path: path },
        });
        break;
      case "failed":
        lines.push({
          key: "sheet-save-status-failed",
          fallback: "Write to { $path } failed ({ $code }); edits remain in the working model",
          params: { path: path, code: code },
        });
        break;
      default:
        if (path) lines.push({ text: path });
        break;
    }
    if (source.copy_action && source.copy_action.action === "save_copy") {
      lines.push({
        key: "sheet-save-status-copy-destination",
        fallback: "Copy destination: { $path }",
        params: { path: source.copy_action.destination || "" },
      });
    }
    return lines.filter(function (line) { return !!(line.key || line.text); });
  }

  function calculationSpec(calc) {
    switch (calc.state) {
      case "no_formulas":
        return {
          key: "sheet-save-status-calculation-no-formulas",
          fallback: "Calculation: no formulas in this workbook.",
        };
      case "cached_unverified":
        return {
          key: "sheet-save-status-calculation-cached-unverified",
          fallback: "Calculation: formula results are cached and unverified — not freshly calculated.",
        };
      case "missing_cache":
        return {
          key: "sheet-save-status-calculation-missing-cache",
          fallback: "Calculation: { $count } formula cell(s) have no cached result.",
          params: { count: calc.missing_cache == null ? 0 : calc.missing_cache },
        };
      default:
        return {
          key: "sheet-save-status-calculation-not-checked",
          fallback: "Calculation: freshness not checked.",
        };
    }
  }

  function sheetIdOf(response, ctx) {
    if (response && typeof response.id === "string" && response.id) return response.id;
    if (ctx) {
      if (typeof ctx.sheetId === "string" && ctx.sheetId) return ctx.sheetId;
      if (ctx.loadedSheet && ctx.loadedSheet.id) return ctx.loadedSheet.id;
      if (ctx.inst) {
        if (ctx.inst.sheetId) return String(ctx.inst.sheetId);
        if (ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) return ctx.inst.loadedSheet.id;
      }
      if (ctx.body && ctx.body.dataset && ctx.body.dataset.sheetId) return ctx.body.dataset.sheetId;
    }
    var D = window.SheetDefaults;
    if (D && typeof D.currentSheetId === "function") {
      var found = D.currentSheetId((ctx && (ctx.inst || ctx.body)) || null);
      if (found) return String(found);
    }
    return "";
  }

  function isRealSheetId(id) {
    var value = String(id == null ? "" : id).trim();
    return value !== "" && value !== "current" && value !== "loading";
  }

  window.SheetSaveStatusModel = {
    normalize: normalize,
    normalizeSourceUpdate: normalizeSourceUpdate,
    normalizeCalculation: normalizeCalculation,
    sourceFromWriteBack: sourceFromWriteBack,
    sourceTitleSpec: sourceTitleSpec,
    sourceTone: sourceTone,
    sourceLines: sourceLines,
    calculationSpec: calculationSpec,
    sheetIdOf: sheetIdOf,
    isRealSheetId: isRealSheetId,
    siblingPath: siblingPath,
  };
})();
