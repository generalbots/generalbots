"use strict";
/*
 * #4836 — Paste Special dialog and commit path.
 *
 * Ctrl+Alt+V opens the dialog with independent All / Values / Formulas /
 * Formats modes. HTML clipboard flavours (including the internal copy payload)
 * go through the atomic server paste handler so styles, formulas, validation
 * and recalc obey the same rules as every other write. Plain-text clipboards
 * fall back to the batch cell endpoint.
 */
(function () {
  var dialog = null;
  var busy = false;
  var previewClient = null;
  var previewSeq = 0;
  var previewRecord = null;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }
  function api() {
    if (window.SheetCore && window.SheetCore.api) return window.SheetCore.api();
    return window.SheetAPI || null;
  }
  function pure() {
    return window.GBSheetPasteSpecial || null;
  }
  function tr(key, fallback, params) {
    var text = fallback;
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      text = window.SheetI18n.t(key, fallback, params || {});
    } else if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params || {}) || fallback;
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var re = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = String(text).replace(re, String(params[name] == null ? "" : params[name]));
      });
    }
    return String(text == null ? fallback : text);
  }
  function selection() {
    if (window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function") {
      var sel = window.SheetAdvanced.getSelection();
      if (sel) return sel;
    }
    var g = grid();
    if (!g || g.selectedRow == null || g.selectedCol == null) return null;
    return {
      startRow: g.selectedRow, startCol: g.selectedCol,
      endRow: g.selectedRow, endCol: g.selectedCol
    };
  }
  function colName(index) {
    if (window.SheetCore && typeof window.SheetCore.colName === "function") return window.SheetCore.colName(index);
    var n = Number(index) + 1, out = "";
    while (n > 0) { out = String.fromCharCode(65 + ((n - 1) % 26)) + out; n = Math.floor((n - 1) / 26); }
    return out;
  }
  function selectionRange(sel) {
    if (!sel) return "";
    return colName(sel.startCol) + (sel.startRow + 1) + ":" + colName(sel.endCol) + (sel.endRow + 1);
  }
  function sheetId() {
    if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
      var id = window.SheetCore.currentSheetId();
      if (id) return String(id);
    }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return String(window.__LOADED_SHEET.id);
    return "current";
  }
  function worksheetIndex() {
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      return Math.max(0, Math.floor(Number(window.SheetCore.wsIndex()) || 0));
    }
    return Math.max(0, Number(window.SheetDefaults && window.SheetDefaults.WORKSHEET_INDEX) || 0);
  }
  function notify(message, isError) {
    if (window.sheetNotify) window.sheetNotify(message, Boolean(isError));
  }
  function announce(message) {
    var g = grid();
    if (g && typeof g.announce === "function") g.announce(message, false);
    var live = document.querySelector ? document.querySelector(".sheet-a11y-live") : null;
    if (live) live.textContent = message;
  }
  function selectedCells(sel) {
    var g = grid();
    var cells = [];
    if (!g || !sel) return cells;
    for (var r = sel.startRow; r <= sel.endRow; r += 1) {
      for (var c = sel.startCol; c <= sel.endCol; c += 1) {
        var data = g.cells && g.cells.get ? g.cells.get(r + "," + c) : null;
        cells.push({
          row: r,
          col: c,
          value: data && data.value != null ? String(data.value) : "",
          formula: data && data.formula ? String(data.formula) : null,
          style: data && data.style ? Object.assign({}, data.style) : null,
          format: data && data.format != null ? String(data.format) : null
        });
      }
    }
    return cells;
  }
  function blobText(blob) {
    if (!blob) return Promise.resolve("");
    if (typeof blob.text === "function") return blob.text();
    return new Promise(function (resolve) {
      if (typeof FileReader !== "function") return resolve("");
      var reader = new FileReader();
      reader.onload = function () { resolve(String(reader.result || "")); };
      reader.onerror = function () { resolve(""); };
      reader.readAsText(blob);
    });
  }
  async function readClipboard() {
    var result = { text: "", html: "", payload: null };
    var nav = typeof navigator !== "undefined" ? navigator : null;
    if (nav && nav.clipboard && typeof nav.clipboard.read === "function") {
      try {
        var items = await nav.clipboard.read();
        for (var i = 0; i < (items || []).length; i += 1) {
          var item = items[i];
          var types = Array.prototype.slice.call(item.types || []);
          if (!result.html && types.indexOf("text/html") >= 0 && item.getType) {
            result.html = await blobText(await item.getType("text/html"));
          }
          if (!result.text && types.indexOf("text/plain") >= 0 && item.getType) {
            result.text = await blobText(await item.getType("text/plain"));
          }
        }
      } catch (_) { /* permission denied: fall back to text and internal payload */ }
    }
    if (!result.text && !result.html && nav && nav.clipboard && typeof nav.clipboard.readText === "function") {
      try { result.text = await nav.clipboard.readText(); } catch (_) {}
    }
    var payload = window.__gbClipboardPayload;
    if (!result.text && !result.html && window.__gbClipboard) result.text = String(window.__gbClipboard);
    if (payload && payload.version === 1 && payload.html) {
      if (!result.text || result.text === payload.tsv) {
        result.payload = payload;
        result.html = payload.html;
        if (!result.text && payload.tsv) result.text = payload.tsv;
      }
    }
    return result;
  }

  function hasHtmlFormatting(html) {
    return /<td[^>]*(?:style=|data-format=|data-formula=)/i.test(String(html || ""));
  }
  function postJson(url, body) {
    var fetcher = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession)
      : (typeof fetch === "function" ? fetch : null);
    if (!fetcher) return Promise.reject(new Error("network unavailable"));
    return fetcher(url, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (data) {
        if (!response.ok || (data && data.success === false)) {
          var detail = data && (data.error || data.message) ? String(data.error || data.message) : "Request failed";
          if (data && data.address && detail.indexOf(data.address) < 0) detail = data.address + ": " + detail;
          var error = new Error(detail);
          error.code = data && data.code;
          error.status = response.status;
          throw error;
        }
        return data || {};
      });
    });
  }
  function refreshAfterPaste(sheet, out) {
    if (window.SheetVersion && typeof window.SheetVersion.observe === "function" && out && typeof out.seq === "number") {
      window.SheetVersion.observe(sheet, out.seq);
    }
    var g = grid();
    if (g) {
      if (typeof g.invalidateAllCells === "function") g.invalidateAllCells();
      else if (typeof g.invalidateCell === "function") g.invalidateCell(0, 0);
      g.lastRenderedRange = null;
      if (typeof g.requestRange === "function") g.requestRange(null, { force: true });
      if (typeof g.render === "function") g.render();
    }
    var D = window.SheetDefaults;
    if (D && typeof D.notifyChartDataChanged === "function") D.notifyChartDataChanged(sheet);
  }
  function planFor(mode, sel, clip) {
    var P = pure();
    if (!P) return null;
    if (clip.payload) {
      var range = clip.payload.range || {};
      return P.buildPlan({
        mode: mode,
        startRow: sel.startRow,
        startCol: sel.startCol,
        sourceRange: {
          startRow: range.start_row, startCol: range.start_col,
          endRow: range.end_row, endCol: range.end_col
        },
        sourceCells: clip.payload.cells || [],
        totalRows: grid() ? grid().totalRows : undefined,
        totalCols: grid() ? grid().totalCols : undefined,
        protectedRef: function (ref) {
          var guard = window.SheetControlsProtection;
          return !!(guard && typeof guard.isAllowed === "function" && !guard.isAllowed("format", ref));
        }
      });
    }
    if (!clip.html) {
      var cells = P.fromTsv(clip.text || "");
      if (!cells.length) return null;
      return P.buildPlan({
        mode: mode,
        startRow: sel.startRow,
        startCol: sel.startCol,
        sourceCells: cells,
        totalRows: grid() ? grid().totalRows : undefined,
        totalCols: grid() ? grid().totalCols : undefined,
        protectedRef: function (ref) {
          var guard = window.SheetControlsProtection;
          return !!(guard && typeof guard.isAllowed === "function" && !guard.isAllowed("format", ref));
        }
      });
    }
    return null;
  }

  async function applyPlainText(mode, plan, sel) {
    var writer = api();
    if (!writer) throw new Error(tr("sheet-paste-special-failed", "Paste failed: {message}", { message: "editor unavailable" }));
    if (!plan || !plan.cells.length) return { count: 0 };
    var items = [];
    plan.cells.forEach(function (cell) {
      if (!cell.hasValue) return;
      items.push({ ref: cell.ref, value: cell.isFormula ? cell.formula : cell.value });
    });
    if (!items.length) {
      if (mode.indexOf("formats") >= 0) {
        return { noFormats: true };
      }
      return { count: 0 };
    }
    var g = grid();
    var keys = plan.cells.filter(function (cell) { return cell.hasValue; }).map(function (cell) {
      return cell.row + "," + cell.col;
    });
    var undo = window.SheetUndo;
    if (undo && typeof undo.beforeBulk === "function") undo.beforeBulk("Paste Special", keys);
    var result;
    if (typeof writer.updateCells === "function") {
      result = await writer.updateCells(items);
    } else {
      var results = await Promise.all(items.map(function (item) {
        return writer.updateCell(item.ref, item.value);
      }));
      var failed = results.filter(function (r) { return r && r.ok === false && !r.queued; })[0];
      result = failed || { ok: true, success: true };
    }
    if (result && result.ok === false && !result.queued) {
      if (undo && typeof undo.cancelBulk === "function") undo.cancelBulk();
      throw new Error(result.error || tr("sheet-paste-special-failed", "Paste failed: {message}", { message: "rejected" }));
    }
    if (g) {
      plan.cells.forEach(function (cell) {
        if (!cell.hasValue) return;
        var existing = g.cells.get(cell.row + "," + cell.col) || {};
        var next = Object.assign({}, existing);
        if (cell.isFormula) {
          next.value = "";
          next.formula = cell.formula;
        } else {
          next.value = cell.value == null ? "" : String(cell.value);
          delete next.formula;
        }
        delete next.typed;
        if (cell.hasFormat) {
          if (cell.style) next.style = cell.style;
          else delete next.style;
          if (cell.format) next.format = cell.format;
          else delete next.format;
        }
        g.cells.set(cell.row + "," + cell.col, next);
      });
      if (undo && typeof undo.recordBulk === "function") undo.recordBulk();
      refreshAfterPaste(sheetId(), result);
    }
    return { count: items.length, queued: !!(result && result.queued) };
  }


  function pasteHtmlForPayload(mode, sel, clip, plan) {
    var domain = pure();
    if (!clip.payload || !domain || typeof domain.serializeRange !== "function" || !plan) {
      return clip.payload ? clip.payload.html : clip.html;
    }
    if (plan.skipped && plan.skipped.length) return clip.payload.html;
    var range = clip.payload.range || {};
    var rows = Number(range.end_row) - Number(range.start_row) + 1;
    var cols = Number(range.end_col) - Number(range.start_col) + 1;
    if (!Number.isFinite(rows) || !Number.isFinite(cols) || rows < 1 || cols < 1) {
      return clip.payload.html;
    }
    var targetRange = {
      startRow: sel.startRow,
      startCol: sel.startCol,
      endRow: sel.startRow + rows - 1,
      endCol: sel.startCol + cols - 1
    };
    var cells = plan.cells.map(function (cell) {
      return {
        row: cell.row,
        col: cell.col,
        value: cell.hasValue ? cell.value : "",
        formula: cell.hasValue && cell.isFormula ? cell.formula : null,
        style: cell.hasFormat ? cell.style : null,
        format: cell.hasFormat ? cell.format : null
      };
    });
    return domain.serializeRange(cells, targetRange).html;
  }

  async function applyMode(mode, sel, box) {
    var g = grid();
    if (!sel || !g) throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    var clip = await readClipboard();
    if (!clip.text && !clip.html && !clip.payload) {
      throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    }
    if (clip.html || clip.payload) {
      if (mode.indexOf("formats") >= 0 && mode.indexOf("all") < 0 && !clip.payload && !hasHtmlFormatting(clip.html)) {
        return { noFormats: true };
      }
      var plan = planFor(mode, sel, clip);
      var html = clip.payload && (!clip.html || clip.html === clip.payload.html)
        ? pasteHtmlForPayload(mode, sel, clip, plan) : clip.html;
      var body = {
        sheet_id: sheetId(),
        worksheet_index: worksheetIndex(),
        start_row: sel.startRow,
        start_col: sel.startCol,
        html: html,
        mode: mode
      };
      var out = await postJson("/api/sheet/paste", body);
      refreshAfterPaste(body.sheet_id, out);
      var count = plan && plan.cells ? plan.cells.length : 0;
      return { count: count, message: out.message || "" };
    }
    var P = pure();
    var flags = P ? P.parseMode(mode) : null;
    if (!flags || !flags.contents) {
      return { noFormats: true };
    }
    // Plain text carries no styling, so paste contents without wiping the
    // destination formatting.
    var contentsMode = flags.contents === "formulas" ? "formulas" : "values";
    var textPlan = planFor(contentsMode, sel, clip);
    if (!textPlan) throw new Error(tr("sheet-paste-special-empty", "The clipboard is empty."));
    return applyPlainText(contentsMode, textPlan, sel);
  }


  function baseScope(sel, mode) {
    return tr("sheet-paste-special-ready", "Ready to paste into {range}.", {
      range: selectionRange(sel)
    }) + " · " + mode;
  }

  // Preview through the shared Rust/WASM paste planner when the internal copy
  // payload is available; the worker/client never writes and falls back to the
  // JS mirror on its own.
  function renderPlanPreview(mode, sel, scope) {
    var payload = window.__gbClipboardPayload;
    var planApi = window.GBSheetPastePlan;
    if (!payload || !planApi || typeof planApi.buildPlanRequest !== "function" || !scope) {
      if (scope) scope.textContent = baseScope(sel, mode);
      return;
    }
    if (!previewClient) {
      if (!window.GBSheetPasteClient || typeof window.GBSheetPasteClient.createWorker !== "function") {
        scope.textContent = baseScope(sel, mode);
        return;
      }
      previewClient = window.GBSheetPasteClient.createWorker();
    }
    var range = payload.range || {};
    var startRow = Number(range.start_row);
    var startCol = Number(range.start_col);
    var endRow = Number(range.end_row);
    var endCol = Number(range.end_col);
    var rows = endRow - startRow + 1;
    var cols = endCol - startCol + 1;
    if (!Number.isFinite(rows) || !Number.isFinite(cols) || rows < 1 || cols < 1) {
      scope.textContent = baseScope(sel, mode);
      return;
    }
    var cells = [];
    (payload.cells || []).forEach(function (cell) {
      var rowOffset = Number(cell.row) - startRow;
      var colOffset = Number(cell.col) - startCol;
      if (rowOffset < 0 || colOffset < 0 || rowOffset >= rows || colOffset >= cols) return;
      cells.push({
        row_offset: rowOffset,
        col_offset: colOffset,
        value: cell.value == null ? "" : String(cell.value),
        formula: cell.formula == null ? null : String(cell.formula),
        style: cell.style ? JSON.stringify(cell.style) : null
      });
    });
    var request = planApi.buildPlanRequest({
      mode: mode,
      source_start_row: startRow,
      source_start_col: startCol,
      dest_start_row: sel.startRow,
      dest_start_col: sel.startCol,
      rows: rows,
      cols: cols,
      cells: cells
    });
    var seq = ++previewSeq;
    previewRecord = previewClient.plan(request, seq, function (record) {
      if (seq !== previewSeq || !scope) return;
      if (!record || !record.ok || !record.outcome || record.outcome.status !== "ok" ||
          !record.outcome.plan) {
        scope.textContent = baseScope(sel, mode);
        return;
      }
      var count = record.outcome.plan.cells ? record.outcome.plan.cells.length : 0;
      scope.textContent = tr("sheet-paste-special-preview", "Preview: {count} cell(s) into {range}.", {
        count: String(count), range: selectionRange(sel)
      }) + " · " + mode;
    });
  }

  function createFallbackDialog() {
    var layer = document.createElement("div");
    layer.className = "sheet-dialog-layer";
    var card = document.createElement("div");
    card.className = "ss-structured-dialog";
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");
    var header = document.createElement("div");
    header.className = "ss-structured-header";
    var title = document.createElement("h2");
    title.textContent = tr("sheet-paste-special-title", "Paste Special");
    header.appendChild(title);
    var body = document.createElement("div");
    body.className = "ss-structured-body";
    var footer = document.createElement("div");
    footer.className = "ss-structured-footer";
    var status = document.createElement("div");
    status.className = "ss-structured-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    footer.appendChild(status);
    card.appendChild(header);
    card.appendChild(body);
    card.appendChild(footer);
    layer.appendChild(card);
    document.body.appendChild(layer);
    return {
      dialog: card,
      body: body,
      footer: footer,
      status: status,
      close: function () { if (layer.parentNode) layer.parentNode.removeChild(layer); },
      setStatus: function (message, isError) {
        status.textContent = message;
        status.classList.toggle("ss-structured-status-error", Boolean(isError));
      }
    };
  }

  function open() {
    var P = pure();
    var sel = selection();
    if (!sel) {
      notify(tr("sheet-paste-special-empty", "The clipboard is empty."), true);
      return null;
    }
    previewSeq += 1;
    if (dialog && typeof dialog.close === "function") dialog.close();
    dialog = window.SheetStructured && typeof window.SheetStructured.createDialog === "function"
      ? window.SheetStructured.createDialog("sheet-paste-special-title", "Paste Special")
      : createFallbackDialog();
    var modeName = "sheet-paste-special-mode-" + Date.now();
    var hint = document.createElement("p");
    hint.className = "ss-structured-scope";
    hint.textContent = tr("sheet-paste-special-hint", "Choose what to paste from the clipboard.");
    hint.setAttribute("data-i18n", "sheet-paste-special-hint");
    dialog.body.appendChild(hint);
    var group = document.createElement("div");
    group.className = "ss-structured-form";
    group.setAttribute("role", "radiogroup");
    group.setAttribute("aria-label", tr("sheet-paste-special-title", "Paste Special"));
    var choices = [
      ["all", "sheet-paste-all", "All", "sheet-paste-all-hint", "Values, formulas and formats"],
      ["values", "sheet-paste-values", "Values only", "sheet-paste-values-hint", "Displayed values without formulas or formatting"],
      ["formulas", "sheet-paste-formulas", "Formulas only", "sheet-paste-formulas-hint", "Cell contents with formulas, without formatting"],
      ["formats", "sheet-paste-formats", "Formats only", "sheet-paste-formats-hint", "Formatting without replacing values or formulas"]
    ];
    var radios = [];
    choices.forEach(function (choice, index) {
      var label = document.createElement("label");
      label.className = "checkbox-label";
      label.style.cssText = "gap: 10px; padding: 8px 10px; border: 1px solid var(--sheet-border, var(--id-line)); border-radius: var(--id-radius-sm); align-items: flex-start;";
      var input = document.createElement("input");
      input.type = "radio";
      input.name = modeName;
      input.value = choice[0];
      input.id = modeName + "-" + choice[0];
      input.checked = index === 0;
      input.setAttribute("data-paste-mode", choice[0]);
      var text = document.createElement("span");
      var strong = document.createElement("strong");
      strong.textContent = tr(choice[1], choice[2]);
      strong.setAttribute("data-i18n", choice[1]);
      var small = document.createElement("span");
      small.style.cssText = "display:block; color: var(--sheet-muted, var(--id-muted)); font-weight: 400;";
      small.textContent = tr(choice[3], choice[4]);
      small.setAttribute("data-i18n", choice[3]);
      text.appendChild(strong);
      text.appendChild(small);
      label.appendChild(input);
      label.appendChild(text);
      group.appendChild(label);
      radios.push(input);
    });
    dialog.body.appendChild(group);
    var scope = document.createElement("p");
    scope.className = "ss-structured-scope";
    function updateScope() {
      var checked = radios.filter(function (input) { return input.checked; })[0];
      var modeLabel = checked ? checked.value : "all";
      scope.textContent = baseScope(sel, modeLabel);
      renderPlanPreview(modeLabel, sel, scope);
    }
    radios.forEach(function (input) { input.addEventListener("change", updateScope); });
    updateScope();
    dialog.body.appendChild(scope);
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "ss-structured-btn";
    cancel.textContent = tr("sheet-paste-special-cancel", "Cancel");
    cancel.setAttribute("data-i18n", "sheet-paste-special-cancel");
    var apply = document.createElement("button");
    apply.type = "button";
    apply.className = "ss-structured-btn ss-structured-primary";
    apply.id = "sheetPasteSpecialApply";
    apply.textContent = tr("sheet-paste-special-apply", "Paste");
    apply.setAttribute("data-i18n", "sheet-paste-special-apply");
    cancel.addEventListener("click", function () { dialog.close(); });
    apply.addEventListener("click", function () {
      if (busy) return;
      var checked = radios.filter(function (input) { return input.checked; })[0];
      var mode = checked ? checked.value : "all";
      busy = true;
      apply.disabled = true;
      dialog.setStatus(tr("sheet-paste-special-applying", "Pasting…"), false);
      var currentSelection = selection() || sel;
      Promise.resolve().then(function () {
        return applyMode(mode, currentSelection, dialog);
      }).then(function (result) {
        busy = false;
        apply.disabled = false;
        if (result && result.noFormats) {
          var noFormats = tr("sheet-paste-special-no-formats", "The clipboard does not include formatting to paste.");
          dialog.setStatus(noFormats, true);
          notify(noFormats, true);
          return;
        }
        var message = tr("sheet-paste-special-applied", "Pasted {mode} into {count} cell(s).", {
          mode: mode,
          count: String(result && result.count ? result.count : 1)
        });
        dialog.setStatus(message, false);
        dialog.close();
        announce(message);
        notify(message, false);
      }).catch(function (error) {
        busy = false;
        apply.disabled = false;
        var detail = error && error.message ? error.message : String(error || "");
        var message = (error && error.status === 422)
          ? tr("sheet-paste-special-refused", "Paste refused: {message}", { message: detail })
          : tr("sheet-paste-special-failed", "Paste failed: {message}", { message: detail });
        dialog.setStatus(message, true);
        notify(message, true);
      });
    });
    dialog.footer.appendChild(cancel);
    dialog.footer.appendChild(apply);
    apply.focus();
    return dialog;
  }

  function close() {
    previewSeq += 1;
    if (previewRecord && previewClient && typeof previewClient.cancel === "function") {
      previewClient.cancel(previewRecord);
    }
    previewRecord = null;
    if (dialog && typeof dialog.close === "function") dialog.close();
    dialog = null;
  }

  window.SheetPasteSpecial = {
    open: open,
    close: close,
    applyMode: applyMode,
    readClipboard: readClipboard
  };
})();
