"use strict";
/*
 * #4836 — Paste Special dialog and commit path.
 *
 * Ctrl+Alt+V opens the dialog with independent All / Values / Formulas /
 * Formats modes. HTML clipboard flavours (including the internal copy payload)
 * go through the atomic server paste handler so styles, formulas, validation
 * and recalc obey the same rules as every other write. Plain-text clipboards
 * fall back to the batch cell endpoint (sheet-paste-apply.js posts HTML
 * flavours to /api/sheet/paste; plain text uses the batch cell endpoint).
 */
(function () {
  var dialog = null;
  var busy = false;
  var previewClient = null;
  var previewSeq = 0;
  var previewRecord = null;
  var dialogKeyHandler = null;
  var H = window.GBSheetPasteHost || {};
  var A = window.GBSheetPasteApply || {};
  var tr = H.tr;
  var selection = H.selection;
  var selectionRange = H.selectionRange;
  var notify = H.notify;
  var announce = H.announce;
  function readClipboard() {
    var payload = window.__gbClipboardPayload;
    return H.readClipboard(payload);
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
    if (previewRecord && previewClient && typeof previewClient.cancel === "function") {
      previewClient.cancel(previewRecord);
    }
    previewRecord = null;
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
      var meta = typeof document !== "undefined" && document.querySelector
        ? document.querySelector('meta[name="gb-sheet-paste-wasm-url"]') : null;
      var wasmUrl = window.GB_SHEET_PASTE_WASM_URL || (meta ? meta.content : "");
      previewClient = window.GBSheetPasteClient.createWorker();
      if (wasmUrl && typeof previewClient.init === "function") {
        try { previewClient.init(wasmUrl); } catch (_) { /* mirror fallback */ }
      }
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
    var request;
    try {
      request = planApi.buildPlanRequest({
        mode: mode,
        source_start_row: startRow,
        source_start_col: startCol,
        dest_start_row: sel.startRow,
        dest_start_col: sel.startCol,
        rows: rows,
        cols: cols,
        cells: cells
      });
    } catch (_) {
      scope.textContent = baseScope(sel, mode);
      return;
    }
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
    var sel = selection();
    if (!sel) {
      notify(tr("sheet-paste-special-empty", "The clipboard is empty."), true);
      return null;
    }
    previewSeq += 1;
    if (dialog) close();
    dialog = window.SheetStructured && typeof window.SheetStructured.createDialog === "function"
      ? window.SheetStructured.createDialog("sheet-paste-special-title", "Paste Special")
      : createFallbackDialog();
    if (!dialogKeyHandler && typeof document !== "undefined" && typeof document.addEventListener === "function") {
      dialogKeyHandler = function (event) {
        if (!event || event.key !== "Escape") return;
        event.preventDefault();
        close();
      };
      document.addEventListener("keydown", dialogKeyHandler, true);
    }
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
    cancel.addEventListener("click", function () { close(); });
    apply.addEventListener("click", function () {
      if (busy) return;
      var checked = radios.filter(function (input) { return input.checked; })[0];
      var mode = checked ? checked.value : "all";
      busy = true;
      apply.disabled = true;
      dialog.setStatus(tr("sheet-paste-special-applying", "Pasting…"), false);
      var currentSelection = selection() || sel;
      Promise.resolve().then(function () {
        return A.applyMode(mode, currentSelection, dialog);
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
        close();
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
    if (dialogKeyHandler && typeof document !== "undefined" && typeof document.removeEventListener === "function") {
      document.removeEventListener("keydown", dialogKeyHandler, true);
      dialogKeyHandler = null;
    }
    var current = dialog;
    dialog = null;
    if (current && typeof current.close === "function") current.close();
  }

  window.SheetPasteSpecial = {
    open: open,
    close: close,
    applyMode: function (mode, sel, box) {
      return A.applyMode ? A.applyMode(mode, sel, box) : Promise.reject(new Error("Paste Special unavailable"));
    },
    readClipboard: readClipboard
  };
})();
