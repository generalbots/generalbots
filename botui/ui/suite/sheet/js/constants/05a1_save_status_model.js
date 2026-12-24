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
    [".xlsx", ".xlsm", ".xlsb", ".xls", ".ods"].some(function (suffix) {
      if (!text.endsWith(suffix)) return false;
      base = text.slice(0, text.length - suffix.length);
      return true;
    });
    return base + ".gbsheet.xlsx";
  }
  function retryOf(source) {
    if (!source || !source.retry || typeof source.retry !== "object") return null;
    var retry = { code: codeOf(source.retry.code), attempts: numberOf(source.retry.attempts) || 0 };
    if (numberOf(source.retry.next_retry_in_ms) !== null) retry.next_retry_in_ms = numberOf(source.retry.next_retry_in_ms);
    if (source.retry.terminal === true) retry.terminal = true;
    return retry;
  }
  function emptySource(persistedDraft) {
    return { state: "no_source", persisted_draft: persistedDraft === true, source_updated: false,
      destination: null, converted_sibling: null, retry: null, copy_action: null };
  }
  // #4690/#4691/#4693 — localized reason and actionable next step per typed
  // save-back code. The DOM renderer resolves every key through the locale
  // catalog; the English strings here are only an offline/last-resort fallback.
  var REASON_SUFFIX = { write_denied: "write-denied", produce_failed: "produce-failed",
    derived_reference: "derived-reference", untraceable_reference: "untraceable-reference",
    link_revoke_failed: "link-revoke-failed", conflict: "conflict", storage_failed: "storage-failed",
    write_timeout: "write-timeout", retry_exhausted: "retry-exhausted" };
  var REASON_TEXT = { "write-denied": "The opened file is read-only or you do not have permission to overwrite it.",
    "produce-failed": "The workbook could not be rewritten safely because a changed formula reaches a derived or untraceable reference that cannot be verified offline.",
    "derived-reference": "The workbook could not be rewritten safely because a changed formula reaches a defined name, structured table, spill/array range, cycle, external workbook or missing sheet that cannot be verified offline.",
    "untraceable-reference": "A defined name or structured table reference cannot be traced offline; the workbook was not rewritten.",
    "link-revoke-failed": "The file's shared links could not be revoked, so the update was stopped before overwriting the file.",
    "conflict": "The file changed on Drive since it was opened, or this retry belongs to an older save, so it was not overwritten.",
    "storage-failed": "The Drive storage could not be reached or rejected the upload.",
    "write-timeout": "The upload to Drive timed out.", "retry-exhausted": "All scheduled upload attempts failed.",
    "unknown": "The server reported a save error ({ $code })." };
  var NEXT_SUFFIX = { "write-denied": "write-denied", "produce-failed": "produce-failed",
    "derived-reference": "produce-failed", "untraceable-reference": "produce-failed",
    "link-revoke-failed": "link-revoke-failed", "conflict": "conflict",
    "storage-failed": "write-retry", "write-timeout": "write-retry", "retry-exhausted": "write-retry",
    "unknown": "unknown" };
  var NEXT_TEXT = { "write-denied": "Use Save a copy to write the sibling workbook, or ask the owner for edit access.",
    "produce-failed": "Remove or simplify the affected formula or reference, then retry the save; your edits remain in the working model.",
    "link-revoke-failed": "Retry the save; if it keeps failing, ask an administrator to check the file's sharing links.",
    "conflict": "Reload the latest Drive file or use Save a copy before saving again; your edits remain in the working model.",
    "write-retry": "Wait for the automatic retry or save again when the connection is restored; your edits remain in the working model.",
    "unknown": "Review the error, reload the latest version if needed, and try saving again; your edits remain in the working model." };
  function reasonSuffixOf(code, detail) {
    var normalized = codeOf(code);
    if (normalized === "produce_failed") {
      var text = String(detail || "").toLowerCase();
      if (text.indexOf("untraceable") !== -1 || text.indexOf("cannot be traced") !== -1) return "untraceable-reference";
      if (/defined name|structured table|spill|array|dynamic array|cycle|external workbook|missing worksheet/.test(text)) return "derived-reference";
      return "produce-failed";
    }
    return REASON_SUFFIX[normalized] || "unknown";
  }
  function reasonSpecFor(code, detail) {
    var suffix = reasonSuffixOf(code, detail);
    return { key: "sheet-save-status-reason-" + suffix, fallback: REASON_TEXT[suffix] || REASON_TEXT.unknown, params: { code: codeOf(code) } };
  }
  function nextStepSpecFor(code, detail) {
    var next = NEXT_SUFFIX[reasonSuffixOf(code, detail)] || "unknown";
    return { key: "sheet-save-status-next-step-" + next, fallback: NEXT_TEXT[next] || NEXT_TEXT.unknown };
  }
  var CALC_REASONS = { storage_unavailable: "storage-unavailable", access_denied: "access-denied",
    sheet_not_found: "sheet-not-found", workbook_unreadable: "workbook-unreadable", source_unavailable: "source-unavailable" };
  var CALC_FALLBACK = { "storage-unavailable": "Calculation: freshness was not checked because storage is unavailable; retry after saving again.",
    "access-denied": "Calculation: freshness was not checked because this account cannot read the workbook; ask the owner for access or reopen it.",
    "sheet-not-found": "Calculation: freshness was not checked because the workbook was not found; reload or save it again.",
    "workbook-unreadable": "Calculation: freshness was not checked because the workbook could not be read; retry after saving again or contact support.",
    "source-unavailable": "Calculation: freshness was not checked because the workbook source is unavailable; retry after saving again." };
  var COPY_SUFFIX = { sheet_copy_no_source: "no-source", sheet_copy_not_available: "not-available",
    sheet_copy_destination_mismatch: "destination-mismatch", sheet_copy_destination_unsafe: "destination-unsafe",
    sheet_copy_forbidden: "forbidden", sheet_acl_denied: "forbidden", sheet_unauthenticated: "forbidden",
    sheet_copy_destination_exists: "destination-exists", sheet_copy_storage_unavailable: "storage-unavailable",
    sheet_copy_produce_failed: "produce-failed", sheet_copy_candidate_invalid: "candidate-invalid",
    sheet_copy_upload_failed: "upload-failed" };
  var COPY_FALLBACK = {
    "no-source": "Could not save a copy: this workbook was not opened from a Drive file.",
    "not-available": "Could not save a copy: the copy action is only offered after a read-only write refusal.",
    "destination-mismatch": "Could not save a copy: the destination must be the canonical sibling { $path }.",
    "destination-unsafe": "Could not save a copy: the destination is not a safe sibling path ({ $path }).",
    "forbidden": "Could not save a copy: this account cannot edit the workbook or the destination.",
    "destination-exists": "Could not save a copy: the destination already exists ({ $path }). Choose a different destination or remove the existing file, then retry.",
    "storage-unavailable": "Could not save a copy: the destination could not be checked; retry when the connection is restored.",
    "produce-failed": "Could not save a copy: the workbook copy could not be produced; simplify the affected formula or reference and retry.",
    "candidate-invalid": "Could not save a copy: the produced copy was not a valid OOXML workbook; retry or contact support.",
    "upload-failed": "Could not save a copy: the copy could not be written; retry when the connection is restored.",
    "unknown": "Could not save a copy: { $reason }" };
  function sourceFromWriteBack(writeBack, modelSaved, body) {
    if (!writeBack || typeof writeBack !== "object") {
      return emptySource(modelSaved === true);
    }
    // A typed write-back state means the working model was persisted first.
    var persisted = modelSaved !== false;
    var path = writeBack.path || null;
    var stateName = writeBack.state || "no_target";
    var sourceBody = body && typeof body === "object" ? body : {};
    var detail = writeBack.reason || writeBack.refusal_reason || writeBack.message || writeBack.error
      || sourceBody.reason || sourceBody.produce_reason || sourceBody.refusal_reason
      || sourceBody.error || sourceBody.message || "";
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
        detail: String(detail || ""),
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
      detail: String(detail || ""),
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
        detail: String(raw.detail || raw.reason || raw.refusal_reason || raw.message
          || body.reason || body.produce_reason || body.error || body.message || ""),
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
    return sourceFromWriteBack(body.write_back, body.model_saved, body);
  }
  function normalizeCalculation(response) {
    var raw = response && response.calculation;
    if (!raw || typeof raw !== "object") {
      return {
        state: "not_checked",
        verified_fresh: false,
        reason: null,
        retryable: false,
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
      reason: raw.reason ? String(raw.reason) : null,
      retryable: raw.retryable === true,
      formula_cells: numberOf(raw.formula_cells),
      missing_cache: numberOf(raw.missing_cache),
      error_cells: numberOf(raw.error_cells),
    };
  }
  function normalize(response) {
    var body = response && typeof response === "object" ? response : {};
    return {
      source_update: normalizeSourceUpdate(body),
      calculation: normalizeCalculation(body),
      code: body.code ? String(body.code) : null,
      message: body.message || body.error || null,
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
    if (source.state === "failed" || source.state === "conflict" || source.state === "pending_retry") {
      var reason = reasonSpecFor(code, source.detail);
      reason.params = { code: code };
      lines.push(reason);
      var next = nextStepSpecFor(code, source.detail);
      if (next && next.key) lines.push(next);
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
      default: {
        var suffix = calc.reason ? CALC_REASONS[calc.reason] : null;
        if (suffix) {
          return {
            key: "sheet-save-status-calculation-not-checked-" + suffix,
            fallback: CALC_FALLBACK[suffix],
          };
        }
        return {
          key: "sheet-save-status-calculation-not-checked",
          fallback: "Calculation: freshness not checked.",
        };
      }
    }
  }
  function copyErrorSpec(code, body, rawReason) {
    var key = code ? String(code) : "";
    var suffix = COPY_SUFFIX[key];
    var payload = body && typeof body === "object" ? body : {};
    var path = payload.destination || (payload.copy && payload.copy.destination)
      || (rawReason && rawReason.indexOf(": ") !== -1 ? rawReason.split(": ").pop() : "") || "";
    if (suffix) {
      return { key: "sheet-save-status-copy-error-" + suffix, fallback: COPY_FALLBACK[suffix], params: { path: path } };
    }
    return {
      key: "sheet-save-status-copy-failed",
      fallback: "Could not save a copy: { $reason }",
      params: { reason: rawReason || "" },
    };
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
    sourceReasonSpec: function (source) {
      return reasonSpecFor((source.retry && source.retry.code) || "unknown", source.detail);
    },
    sourceNextStepSpec: function (source) {
      return nextStepSpecFor((source.retry && source.retry.code) || "unknown", source.detail);
    },
    reasonSpecFor: reasonSpecFor,
    nextStepSpecFor: nextStepSpecFor,
    calculationSpec: calculationSpec,
    copyErrorSpec: copyErrorSpec,
    sheetIdOf: sheetIdOf,
    isRealSheetId: isRealSheetId,
    siblingPath: siblingPath,
  };
})();
