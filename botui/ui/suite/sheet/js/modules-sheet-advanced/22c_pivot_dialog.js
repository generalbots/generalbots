"use strict";
/* #4215/#4216 — pivot dialog controller: fields/filters/live preview/paging/Insert/Edit. */
(function () {
  var F = window.SheetPivotFields, M = window.SheetPivotModel, UI = window.SheetPivotDialogUI, label = UI.label;
  function cancelPreview(modal) {
    var state = modal.__pivotState, progress = modal.querySelector("#pivot-progress");
    if (state.previewToken) state.previewToken.cancelled = true; state.previewToken = null;
    state.previewSeq += 1; state.previewRunning = false;
    if (window.SheetPivotPlanPreview) window.SheetPivotPlanPreview.cancel(state);
    if (progress) progress.hidden = true; UI.renderPreview(modal);
  }
  function syncRange(modal, value) {
    var state = modal.__pivotState;
    state.rangeText = value;
    var bounds = F.parseRange(value);
    if (!bounds) {
      state.invalidated = [];
      UI.renderInvalidated(modal);
      UI.setStatus(modal, label("pivot-invalid-range", "Enter a valid range such as A1:D4."), true); return false;
    }
    state.bounds = bounds;
    state.fields = F.extractFields(state.source.worksheet, bounds);
    var rec = F.reconcile(state.definition, state.fields);
    state.definition = rec.definition;
    state.invalidated = rec.invalidated;
    state.rangeName = "";
    UI.renderFieldList(modal); UI.renderZones(modal);
    UI.renderInvalidated(modal);
    return true;
  }
  function runPreview(modal) {
    var state = modal.__pivotState;
    if (!state) return Promise.resolve(null);
    if (state.previewToken) state.previewToken.cancelled = true;
    state.previewToken = null; state.previewSeq += 1; if (window.SheetPivotPlanPreview) window.SheetPivotPlanPreview.cancel(state);
    var seq = state.previewSeq, progress = modal.querySelector("#pivot-progress");
    state.previewRunning = false;
    if (progress) progress.hidden = true;
    var rangeInput = modal.querySelector('[name="source_range"]');
    if (rangeInput && rangeInput.value.trim() !== state.rangeText) {
      syncRange(modal, rangeInput.value.trim());
    }
    if (UI.isStale(modal)) {
      state.result = { ok: false, blocked: true, error: UI.staleMessage() };
      state.lastEstimate = null; UI.renderEstimate(modal, null); UI.renderPreview(modal);
      UI.setStatus(modal, UI.staleMessage(), true);
      return Promise.resolve(null);
    }
    var bounds = F.parseRange(state.rangeText);
    if (!bounds) {
      state.result = { ok: false, error: label("pivot-invalid-range", "Enter a valid range such as A1:D4.") };
      state.lastEstimate = null; UI.renderInvalidated(modal); UI.renderEstimate(modal, null); UI.renderPreview(modal);
      return Promise.resolve(null);
    }
    state.bounds = bounds;
    state.fields = F.extractFields(state.source.worksheet, bounds);
    var previousInvalidated = state.invalidated || [];
    var rec = F.reconcile(state.definition, state.fields);
    state.definition = rec.definition;
    if (rec.invalidated.length) state.invalidated = rec.invalidated;
    else if (!previousInvalidated.length) state.invalidated = [];
    UI.renderInvalidated(modal);
    if (!state.definition.values.length) {
      state.result = { ok: false, error: label("pivot-need-value", "Choose at least one value field.") };
      state.lastEstimate = null; UI.renderEstimate(modal, null); UI.renderPreview(modal);
      return Promise.resolve(null);
    }
    var token = { cancelled: false };
    state.previewToken = token; state.previewRunning = true;
    if (progress) { progress.hidden = false; progress.setAttribute("aria-valuenow", "0"); }
    UI.renderPreview(modal);
    var cancelText = label("pivot-cancelled", "Preview cancelled.");
    var planPromise = window.SheetPivotPlanPreview ? window.SheetPivotPlanPreview.run(state.source.worksheet, bounds, seq, token, state) : Promise.resolve(null);
    var promise = planPromise.then(function () {
      if (seq !== state.previewSeq || token.cancelled) return { ok: false, cancelled: true, error: cancelText, estimate: state.lastEstimate || null, invalidated: state.invalidated || [] };
      return M.computeAsync(state.source.worksheet, bounds, state.definition, {
        fields: state.fields, definition: state.definition, token: token, cancelMessage: cancelText,
        cachePlan: state.cachePlan || null, planSource: state.planSource || "none",
        onProgress: function (info) {
          if (seq !== state.previewSeq) return;
          if (progress) {
            var pct = info.total ? Math.round((info.scanned / info.total) * 100) : 0;
            pct = Math.max(0, Math.min(100, pct));
            progress.setAttribute("aria-valuenow", String(pct));
            var lab = progress.querySelector(".ss-pivot-progress-label");
            if (lab) lab.textContent = label("pivot-calculating", "Calculating preview\u2026") + " " + pct + "%";
          }
        },
      });
    });
    return promise.then(function (result) {
      if (seq !== state.previewSeq || token.cancelled) return result;
      state.result = result;
      state.lastEstimate = result && result.estimate ? result.estimate : null;
      if (result && result.definition) state.definition = result.definition;
      if (result && result.invalidated && result.invalidated.length) state.invalidated = result.invalidated;
      state.previewRunning = false;
      if (state.previewToken === token) state.previewToken = null;
      if (progress) progress.hidden = true;
      UI.renderInvalidated(modal);
      UI.renderEstimate(modal, result);
      UI.renderPreview(modal); if (window.SheetPivotPlanPreview) window.SheetPivotPlanPreview.mark(modal, state);
      UI.renderDestination(modal);
      return result;
    }, function (error) {
      if (seq !== state.previewSeq || token.cancelled) return null;
      state.previewRunning = false;
      if (state.previewToken === token) state.previewToken = null;
      if (progress) progress.hidden = true;
      var text = label("pivot-failed", "Pivot failed: ") +
        (error && error.message ? error.message : error);
      state.result = { ok: false, error: text };
      UI.renderPreview(modal); UI.setStatus(modal, text, true);
      return null;
    });
  }
  function findField(state, id) {
    for (var i = 0; i < state.fields.length; i += 1) if (state.fields[i].id === id) return state.fields[i];
    return null;
  }
  function fieldObject(field, area) {
    var out = { fieldId: field.id, field: field.name, label: field.displayName || field.name };
    if (area === "rows" || area === "cols") out.dateGroup = "none";
    if (area === "values") {
      out.agg = field.type === "number" ? "SUM" : "COUNT";
      out.format = "general"; out.showAs = "none";
    }
    if (area === "filters") { out.operator = "include"; out.values = []; }
    return out;
  }
  function assignField(modal, fieldId, area) {
    var state = modal.__pivotState;
    var field = findField(state, fieldId);
    if (!field) return;
    if (area === "rows" || area === "cols") {
      var list = state.definition[area];
      if (!list.some(function (item) { return item.fieldId === fieldId; })) list.push(fieldObject(field, area));
    } else if (area === "values") state.definition.values.push(fieldObject(field, "values"));
    else if (area === "filters") {
      var exists = state.definition.filters.some(function (item) { return item.fieldId === fieldId; });
      if (!exists) state.definition.filters.push(fieldObject(field, "filters"));
    } else return;
    UI.renderZones(modal); runPreview(modal);
  }
  function removeAt(modal, area, index) {
    var state = modal.__pivotState;
    var list = state.definition[area];
    if (!list || index < 0 || index >= list.length) return;
    list.splice(index, 1);
    UI.renderZones(modal);
    runPreview(modal);
  }
  function onChange(modal, target) {
    var state = modal.__pivotState;
    if (!state || !target || !target.getAttribute) return;
    if (target.getAttribute("data-pivot-search") !== null) {
      state.search = target.value || "";
      UI.renderFieldList(modal);
      return;
    }
    if (target.getAttribute("data-pivot-move-field")) {
      if (target.value) assignField(modal, target.getAttribute("data-pivot-move-field"), target.value);
      target.value = "";
      return;
    }
    if (target.getAttribute("data-pivot-source-sheet") !== null) {
    var sourceIndex = parseInt(target.value, 10), sourceWs = state.source.sheet.worksheets[sourceIndex];
      if (sourceWs) {
        state.source.worksheet = sourceWs; state.source.worksheetIndex = sourceIndex;
        state.source.worksheetName = sourceWs.name;
        modal.__pivotSource.worksheet = sourceWs; modal.__pivotSource.worksheetIndex = sourceIndex;
        modal.__pivotSource.worksheetName = sourceWs.name;
        var inferred = F.inferRange(sourceWs);
        state.rangeText = inferred.range; state.bounds = inferred.bounds;
        state.rangeName = inferred.name || "";
        state.fields = F.extractFields(sourceWs, state.bounds);
        var rec = F.reconcile(state.definition, state.fields);
        state.definition = rec.definition; state.invalidated = rec.invalidated;
        var rangeInput = modal.querySelector('[name="source_range"]');
        if (rangeInput) rangeInput.value = state.rangeText;
        var sourceLabel = modal.querySelector("#pivot-source");
        if (sourceLabel) sourceLabel.textContent = UI.sourceLabel(state.source);
        UI.renderFieldList(modal); UI.renderZones(modal); UI.renderInvalidated(modal);
        runPreview(modal);
      }
      return;
    }
    if (target.getAttribute("name") === "source_range") {
      syncRange(modal, target.value.trim()); runPreview(modal); return;
    }
    var idx = parseInt(target.getAttribute("data-pivot-index"), 10);
    if (target.getAttribute("data-pivot-dategroup")) {
      var area = target.getAttribute("data-pivot-dategroup");
      if (state.definition[area][idx]) state.definition[area][idx].dateGroup = target.value;
      runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-filter-op")) {
      var fi = parseInt(target.getAttribute("data-pivot-filter-op"), 10);
      if (state.definition.filters[fi]) state.definition.filters[fi].operator = target.value;
      UI.renderZones(modal); runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-filter-values")) {
      var fvi = parseInt(target.getAttribute("data-pivot-filter-values"), 10);
      if (state.definition.filters[fvi]) {
        state.definition.filters[fvi].values = String(target.value || "").split(",")
          .map(function (x) { return x.trim(); }).filter(function (x) { return x !== ""; });
      }
      UI.renderAppliedFilters(modal); runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-value-agg")) {
      var ai = parseInt(target.getAttribute("data-pivot-value-agg"), 10);
      if (state.definition.values[ai]) state.definition.values[ai].agg = target.value;
      runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-value-format")) {
      var fmti = parseInt(target.getAttribute("data-pivot-value-format"), 10);
      if (state.definition.values[fmti]) state.definition.values[fmti].format = target.value;
      UI.renderZones(modal); runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-value-showas")) {
      var sai = parseInt(target.getAttribute("data-pivot-value-showas"), 10);
      if (state.definition.values[sai]) state.definition.values[sai].showAs = target.value;
      UI.renderZones(modal); runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-option")) {
      var key = target.getAttribute("data-pivot-option");
      if (key === "topN") state.definition.topN = Math.max(0, parseInt(target.value, 10) || 0);
      else if (key === "sort") state.definition.sort = target.value;
      else state.definition[key] = !!target.checked;
      runPreview(modal); return;
    }
    if (target.getAttribute("data-pivot-name") !== null) {
      state.name = target.value || "";
      state.definition.name = state.name;
      return;
    }
    if (target.getAttribute("data-pivot-destination") !== null) {
      state.destination.type = target.value;
      UI.renderDestination(modal);
      return;
    }
    if (target.getAttribute("data-pivot-dest-sheet") !== null) {
      state.destination.worksheetIndex = parseInt(target.value, 10);
      var ws = state.source.sheet.worksheets[state.destination.worksheetIndex];
      state.destination.worksheetName = ws ? ws.name : "";
      UI.renderDestination(modal); return;
    }
    if (target.getAttribute("data-pivot-start-cell") !== null) {
      state.destination.startCell = target.value.trim() || "A1";
      UI.renderDestination(modal); return;
    }
    if (target.getAttribute("data-pivot-overwrite") !== null) {
      state.destination.overwrite = !!target.checked; UI.renderDestination(modal); return;
    }
  }
  function onClick(modal, target) {
    var state = modal.__pivotState;
    if (!state || !target || !target.closest) return;
    if (target.closest("[data-pivot-close]")) { cancelPreview(modal); modal.remove(); return; }
    var toggle = target.closest("[data-pivot-fields-toggle]");
    if (toggle) {
      state.fieldsCollapsed = !state.fieldsCollapsed;
      toggle.setAttribute("aria-expanded", state.fieldsCollapsed ? "false" : "true");
      toggle.textContent = state.fieldsCollapsed ? label("pivot-show-fields", "Show fields") :
        label("pivot-hide-fields", "Hide fields");
      UI.renderFieldList(modal); return;
    }
    if (target.closest("[data-pivot-cancel]")) {
      cancelPreview(modal); UI.setStatus(modal, label("pivot-cancelled", "Preview cancelled."), false); return;
    }
    if (target.closest("[data-pivot-preview]")) { runPreview(modal); return; }
    var remove = target.closest("[data-pivot-remove]");
    if (remove) {
      removeAt(modal, remove.getAttribute("data-pivot-remove"), parseInt(remove.getAttribute("data-pivot-index"), 10));
      return;
    }
    var page = target.closest("[data-pivot-page]");
    if (page && state.result) {
      var kind = page.getAttribute("data-pivot-page");
      if (kind === "row-prev") state.pageRow = Math.max(0, state.pageRow - 1);
      if (kind === "row-next") state.pageRow += 1;
      if (kind === "col-prev") state.pageCol = Math.max(0, state.pageCol - 1);
      if (kind === "col-next") state.pageCol += 1;
      state.pageRow = Math.min(state.pageRow, Math.max(0, Math.ceil(state.result.entries.length / F.PAGE_ROWS) - 1));
      state.pageCol = Math.min(state.pageCol, Math.max(0, Math.ceil(state.result.colKeys.length / F.PAGE_COLS) - 1));
      UI.renderPreview(modal);
      return;
    }
    if (target.closest("[data-pivot-insert]") && window.SheetPivotSavedUI) {
      window.SheetPivotSavedUI.commitFromDialog(modal);
      return;
    }
    if (target.closest("[data-pivot-cancel-edit]")) {
      state.editingEntry = null; state.definition.id = ""; state.definition.name = ""; state.name = "";
      var nameInput = modal.querySelector("[data-pivot-name]");
      if (nameInput) nameInput.value = "";
      var cancelEdit = modal.querySelector("[data-pivot-cancel-edit]");
      if (cancelEdit) cancelEdit.hidden = true;
      UI.renderDestination(modal);
      if (window.SheetPivotSavedUI) window.SheetPivotSavedUI.renderSaved(modal); return;
    }
    if (window.SheetPivotSavedUI && target.closest("[data-pivot-saved], [data-pivot-undo]")) {
      window.SheetPivotSavedUI.handleClick(modal, target);
    }
  }
  function bindModal(modal) {
    modal.addEventListener("click", function (event) {
      if (event.preventDefault && event.target && event.target.closest &&
          event.target.closest("button, [data-pivot-page], [data-pivot-close]")) event.preventDefault();
      onClick(modal, event.target);
    });
    modal.addEventListener("change", function (event) { onChange(modal, event.target); });
    modal.addEventListener("input", function (event) {
      var target = event.target;
      if (target && target.getAttribute && (target.getAttribute("data-pivot-search") !== null ||
          target.getAttribute("data-pivot-filter-values") !== null ||
          target.getAttribute("name") === "source_range")) onChange(modal, target);
    });
    modal.addEventListener("dragstart", function (event) {
      var item = event.target && event.target.closest ? event.target.closest("[data-pivot-field-id]") : null;
      if (!item) return;
      modal.__pivotDragFieldId = item.getAttribute("data-pivot-field-id");
      if (event.dataTransfer && event.dataTransfer.setData) {
        try { event.dataTransfer.setData("text/plain", modal.__pivotDragFieldId); } catch (_) { /* ignore */ }
      }
    });
    modal.addEventListener("dragover", function (event) {
      var zone = event.target && event.target.closest ? event.target.closest("[data-pivot-zone]") : null;
      if (zone && event.preventDefault) event.preventDefault();
    });
    modal.addEventListener("drop", function (event) {
      var zone = event.target && event.target.closest ? event.target.closest("[data-pivot-zone]") : null;
      if (!zone) return;
      if (event.preventDefault) event.preventDefault();
      var id = modal.__pivotDragFieldId;
      if (event.dataTransfer && event.dataTransfer.getData) {
        try { id = event.dataTransfer.getData("text/plain") || id; } catch (_) { /* ignore */ }
      }
      if (id) assignField(modal, id, zone.getAttribute("data-pivot-zone"));
      modal.__pivotDragFieldId = "";
    });
    var form = modal.querySelector("#pivot-form");
    if (form) form.addEventListener("submit", function (event) {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      runPreview(modal);
    });
  }
  function resolveSourceForEdit(entry, base) {
    if (!entry || !entry.source) return base;
    var sheet = base.sheet, source = entry.source;
    var idx = window.SheetPivotSaved ?
      window.SheetPivotSaved.worksheetIndexByName(sheet, source.worksheetName) : -1;
    if (idx < 0 && typeof source.worksheetIndex === "number" && sheet.worksheets) {
      var candidate = sheet.worksheets[source.worksheetIndex];
      if (candidate && (!source.worksheetName || candidate.name === source.worksheetName)) idx = source.worksheetIndex;
    }
    if (idx < 0) return base;
    var ws = sheet.worksheets[idx];
    return {
      sheet: sheet, worksheet: ws, worksheetIndex: idx, worksheetName: ws.name,
      sheetId: base.sheetId, version: base.version,
    };
  }
  function open(opts) {
    opts = opts || {};
    var context = UI.pivotContext();
    if (!context.sheet || !context.worksheet) {
      UI.notify(label("sidebar-load-first", "Load a spreadsheet first."), true);
      return null;
    }
    var source = context;
    var editing = opts.edit || null;
    if (editing) {
      source = resolveSourceForEdit(editing, context);
      if (!source.worksheet) {
        UI.notify(label("pivot-source-missing", "The pivot source worksheet is no longer available."), true);
        return null;
      }
    }
    var host = document.getElementById("sheet-modal-container") || document.body;
    var existing = document.getElementById("pivot-modal");
    if (existing) { if (existing.__pivotState) cancelPreview(existing); existing.remove(); }
    var modal = document.createElement("div");
    modal.className = "ss-modal ss-pivot-modal";
    modal.id = "pivot-modal";
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    modal.setAttribute("aria-labelledby", "pivot-title");
    modal.__pivotSource = {
      sheet: source.sheet, worksheet: source.worksheet, worksheetIndex: source.worksheetIndex,
      worksheetName: source.worksheetName, sheetId: source.sheetId, version: source.version,
    };
    var inferred = editing && editing.source && editing.source.range
      ? { range: editing.source.range, bounds: F.parseRange(editing.source.range), name: "", kind: "range" }
      : F.inferRange(source.worksheet);
    var sourceForState = Object.assign({}, source, {
      rangeText: inferred.range, bounds: inferred.bounds,
      rangeName: inferred.name || "", rangeSource: inferred.kind,
    });
    var fields = F.extractFields(source.worksheet, inferred.bounds);
    var definition, initialInvalidated = [];
    if (editing && editing.definition) {
      var rec = F.reconcile(editing.definition, fields);
      definition = rec.definition; initialInvalidated = rec.invalidated;
      definition.id = editing.id || definition.id;
      definition.name = editing.name || definition.name;
    } else definition = F.normalizeDefinition({}, fields);
    var dest = editing && editing.destination ? Object.assign({}, editing.destination) : {
      type: "new", worksheetIndex: null, worksheetName: "", startCell: "A1", overwrite: false,
    };
    if (editing && !dest.type) dest.type = "existing";
    if (editing && dest.type === "existing") dest.overwrite = true;
    if (dest.type !== "existing") dest.type = dest.type || "new";
    if (dest.type === "existing" && typeof dest.worksheetIndex !== "number") {
      var defaultIndex = source.worksheetIndex;
      if (source.sheet.worksheets && source.sheet.worksheets.length > 1) defaultIndex = source.worksheetIndex === 0 ? 1 : 0;
      dest.worksheetIndex = defaultIndex;
      dest.worksheetName = source.sheet.worksheets[defaultIndex] ? source.sheet.worksheets[defaultIndex].name : source.worksheet.name;
    }
    var state = {
      source: sourceForState, rangeText: inferred.range, bounds: inferred.bounds,
      rangeName: inferred.name || "", rangeSource: inferred.kind,
      fields: fields, definition: definition, invalidated: initialInvalidated,
      result: null, lastEstimate: null, pageRow: 0, pageCol: 0,
      previewRunning: false, previewSeq: 0, previewToken: null,
      editingEntry: editing || null, destination: dest,
      name: editing ? (editing.name || definition.name || "") : (definition.name || ""),
      search: "", fieldsCollapsed: false, busy: false, lastDeleted: null,
    };
    modal.__pivotState = state;
    modal.innerHTML = UI.buildHtml(modal, state);
    host.appendChild(modal);
    bindModal(modal);
    UI.renderAll(modal);
    modal.__pivotPreviewPromise = runPreview(modal);
    if (window.SheetPivotSavedUI) window.SheetPivotSavedUI.renderSaved(modal);
    var saved = opts.focus === "saved" ? modal.querySelector("#pivot-saved") : null;
    if (saved && saved.scrollIntoView) saved.scrollIntoView();
    return modal;
  }
  window.SheetPivotDialog = {
    open: open, renderPreview: UI.renderPreview, runPreview: runPreview,
    renderAll: UI.renderAll, renderZones: UI.renderZones,
    renderFieldList: UI.renderFieldList, assignField: assignField,
    setStatus: UI.setStatus, cancelPreview: cancelPreview, label: label,
    escapeHtml: UI.escapeHtml, isStale: UI.isStale, staleMessage: UI.staleMessage,
    sourceLabel: UI.sourceLabel, pivotContext: UI.pivotContext,
  };
})();
