"use strict";
/*
 * #4834 — Sheet validation preflight: runs the shared worker/local evaluator
 * on a single proposed edit or a pasted batch, shows per-cell feedback and
 * blocks clearly invalid batches before any optimistic cell mutation.
 *
 * This module never writes the workbook and never reports a saved edit. The
 * server re-validates every write against the current rules under its write
 * guard; an unresolved formula is deferred to that native evaluation.
 */
(function (window) {
  var client = null;
  var revision = 0;

  function tr(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params || {});
      if (value != null && value !== "" && value !== key) text = String(value);
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var replace = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = text.replace(replace, String(params[name] == null ? "" : params[name]));
      });
    }
    return text;
  }
  function colName(index) {
    if (window.SheetCore && typeof window.SheetCore.colName === "function") {
      return window.SheetCore.colName(index);
    }
    var n = index + 1, out = "";
    while (n > 0) { out = String.fromCharCode(65 + ((n - 1) % 26)) + out; n = Math.floor((n - 1) / 26); }
    return out;
  }
  function grid() {
    if (window.SheetCore && typeof window.SheetCore.getGrid === "function") {
      return window.SheetCore.getGrid();
    }
    return window.SheetVirtualGrid || null;
  }
  function ruleFor(row, col, wsIndex) {
    if (typeof wsIndex !== "number") {
      if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") wsIndex = window.SheetCore.wsIndex();
      else wsIndex = 0;
    }
    var sheet = window.__LOADED_SHEET;
    var ws = sheet && sheet.worksheets ? sheet.worksheets[wsIndex] : null;
    var map = ws && ws.validations;
    if (map && map[row + "," + col]) return map[row + "," + col];
    if (window.SheetCore && typeof window.SheetCore.validationForCell === "function") {
      return window.SheetCore.validationForCell(row, col);
    }
    return null;
  }
  function ensureClient() {
    if (client) return client;
    var api = window.GBSheetValidationClient;
    if (!api) return null;
    var meta = typeof document !== "undefined" && document.querySelector
      ? document.querySelector('meta[name="gb-sheet-validation-wasm-url"]') : null;
    var wasmUrl = window.GB_SHEET_VALIDATION_WASM_URL || (meta ? meta.content : "");
    client = api.createWorker({ revision: revision });
    if (client.worker && wasmUrl) {
      try {
        client.worker.postMessage({
          type: "gb-sheet-validation-init",
          requestId: "sv-init",
          wasmUrl: wasmUrl
        });
      } catch (error) { /* worker falls back to local rules */ }
    }
    return client;
  }
  function announce(message) {
    if (!message) return;
    if (typeof window.sheetNotify === "function") {
      window.sheetNotify(message, true);
      return;
    }
    var live = document.querySelector(".sheet-a11y-live");
    if (live) live.textContent = message;
  }
  function paintFeedback(cells, results) {
    var g = grid();
    var firstBlocked = null;
    (cells || []).forEach(function (cell, index) {
      var result = results && results[index] ? results[index] : null;
      if (!result) return;
      var node = g && g.bodyInner
        ? g.bodyInner.querySelector('[data-row="' + cell.row + '"][data-col="' + cell.col + '"]')
        : null;
      if (node) {
        node.dataset.validationStatus = result.status;
        node.dataset.validationMessage = result.message || "";
        if (result.status === "rejected" || result.status === "unresolved") {
          if (!result.message) result.message = tr("sheet-invalid-value", "Invalid value");
          if (node.setAttribute) node.setAttribute("aria-invalid", result.advisory ? "false" : "true");
          if (!node.title) node.title = result.message;
        } else if (node.removeAttribute) {
          node.removeAttribute("aria-invalid");
        }
      }
      if (!firstBlocked && result && result.status !== "accepted" &&
          !(result.status === "rejected" && result.advisory) &&
          result.reason !== "formula_requires_native") {
        firstBlocked = { cell: cell, result: result };
      }
    });
    if (firstBlocked) {
      var address = firstBlocked.cell.address || colName(firstBlocked.cell.col) + (firstBlocked.cell.row + 1);
      var message = tr("sheet-validation-refused",
        "{address}: {message}", { address: address, message: firstBlocked.result.message || "" });
      announce(message);
    }
    return firstBlocked;
  }
  function blockedOf(cells, results) {
    for (var i = 0; i < (results || []).length; i += 1) {
      var result = results[i];
      if (!result || result.status === "accepted") continue;
      if (result.status === "rejected" && result.advisory === true) continue;
      if (result.reason === "formula_requires_native") continue;
      var cell = cells[i] || {};
      return {
        cell: cell,
        result: result,
        address: cell.address || colName(cell.col || 0) + ((cell.row || 0) + 1),
        message: result.message || tr("sheet-invalid-value", "Invalid value")
      };
    }
    return null;
  }

  function evaluateBatch(cells, options) {
    var workbookId = (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "current";
    var wsIndex = (options && typeof options.worksheetIndex === "number")
      ? options.worksheetIndex
      : (window.SheetCore && typeof window.SheetCore.wsIndex === "function"
        ? window.SheetCore.wsIndex() : (window.SheetDefaults ? window.SheetDefaults.WORKSHEET_INDEX || 0 : 0));
    var batch = (cells || []).map(function (cell) {
      var entry = {
        row: cell.row,
        col: cell.col,
        address: cell.address || (colName(cell.col) + (cell.row + 1)),
        value: cell.value == null ? "" : String(cell.value),
        rule: cell.rule !== undefined ? cell.rule : ruleFor(cell.row, cell.col, wsIndex),
        allow_blank: cell.allowBlank === true || (cell.allowBlank == null &&
          !!(cell.rule && cell.rule.allow_blank))
      };
      return entry;
    });
    if (!window.GBSheetValidationRules) {
      return Promise.resolve({ ok: true, blocked: null, results: [], source: "unavailable",
        saved: false, cells: batch, workbookId: workbookId });
    }
    var active = ensureClient();
    if (!active) {
      var results = window.GBSheetValidationRules.evaluateBatch(batch);
      var blocked = blockedOf(batch, results);
      if (blocked) paintFeedback(batch, results);
      return Promise.resolve({ ok: !blocked, blocked: blocked, results: results,
        source: "fallback", saved: false, cells: batch, workbookId: workbookId });
    }
    revision += 1;
    return new Promise(function (resolve) {
      var settled = false;
      function finish(record) {
        if (settled) return;
        settled = true;
        var output = record && Array.isArray(record.results) ? record.results : [];
        var blocked = blockedOf(batch, output);
        if (blocked) paintFeedback(batch, output);
        resolve({
          ok: !blocked,
          blocked: blocked,
          results: output,
          source: record ? record.source : "unavailable",
          saved: false,
          cells: batch,
          workbookId: workbookId
        });
      }
      var record = active.preview(batch, revision, finish);
      if (record.done) {
        finish(record);
        return;
      }
      if (typeof setTimeout === "function") {
        setTimeout(function () {
          if (settled) return;
          active.disable();
          finish(record);
        }, 2000);
      }
    });
  }

  function evaluateCell(row, col, value, options) {
    return evaluateBatch([{ row: row, col: col, value: value,
      rule: ruleFor(row, col, options && options.worksheetIndex) }], options);
  }

  window.SheetValidationPreflight = {
    ruleFor: ruleFor,
    evaluateCell: evaluateCell,
    evaluateBatch: evaluateBatch,
    blockedOf: blockedOf,
    paintFeedback: paintFeedback,
    client: function () { return ensureClient(); },
    disableWorker: function () { if (client) client.disable(); },
    reset: function () { revision += 1; if (client) client.reset(revision); }
  };
})(typeof window !== "undefined" ? window : globalThis);
