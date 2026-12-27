"use strict";

/*
 * #4216 — saved pivot definitions, explicit insertion/refresh, and workbook
 * reconciliation. Preview stays local; only Insert/Update/Refresh/Delete issue
 * a network request, and success is announced after the response and reload.
 */
(function () {
  var F = window.SheetPivotFields;
  var M = window.SheetPivotModel;
  var STORE_PREFIX = "gb-sheet-pivots:";
  function authHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      return security.buildAuthHeaders(headers);
    }
    // Standalone sheet route has no shell security bootstrap. Cookie-only
    // sessions still need the CSRF double-submit header on writes.
    var match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match && !headers["X-CSRF-Token"]) {
      headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }
  function parseJson(response) {
    return response.json().catch(function () { return {}; }).then(function (data) {
      if (!response.ok) {
        var error = new Error((data && (data.error || data.message)) || "HTTP " + response.status);
        error.status = response.status;
        error.code = data && data.code;
        error.data = data;
        throw error;
      }
      return data || {};
    });
  }
  function postJson(url, body) {
    var options = {
      method: "POST",
      credentials: "same-origin",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(body),
    };
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(url, options) : fetch(url, options);
    return request.then(parseJson);
  }
  function currentSheetId() {
    return (window.__LOADED_SHEET && window.__LOADED_SHEET.id) ||
      window.__SHEET_INITIAL_ID || "current";
  }

  function activeInstance() {
    try {
      return window.SheetDefaults && typeof window.SheetDefaults.getActiveSheetInstance === "function"
        ? window.SheetDefaults.getActiveSheetInstance() : null;
    } catch (_) { return null; }
  }

  function notify(message, isError) {
    if (typeof window.sheetNotify === "function") {
      window.sheetNotify(message, isError);
      return;
    }
    console[isError ? "error" : "log"](message);
  }

  function readLocal(sheetId) {
    try {
      var raw = localStorage.getItem(STORE_PREFIX + sheetId);
      if (!raw) return [];
      var parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) return parsed;
      return parsed && Array.isArray(parsed.entries) ? parsed.entries : [];
    } catch (_) { return []; }
  }

  function writeLocal(sheetId, entries) {
    try {
      localStorage.setItem(STORE_PREFIX + sheetId, JSON.stringify({ entries: entries }));
      return true;
    } catch (_) { return false; }
  }

  function mapAgg(token) {
    var t = String(token || "sum").toLowerCase();
    if (t === "count") return "COUNT";
    if (t === "count_numbers" || t === "countnumbers" || t === "count_nums" || t === "countnums") return "COUNT_NUMBERS";
    if (t === "average" || t === "avg") return "AVG";
    if (t === "maximum" || t === "max") return "MAX";
    if (t === "minimum" || t === "min") return "MIN";
    return "SUM";
  }

  function worksheetIndexByName(sheet, name) {
    if (!sheet || !name || !Array.isArray(sheet.worksheets)) return -1;
    for (var i = 0; i < sheet.worksheets.length; i += 1) {
      if (sheet.worksheets[i] && sheet.worksheets[i].name === name) return i;
    }
    return -1;
  }

  function sourceWorksheetFor(sheet, source) {
    if (!sheet || !Array.isArray(sheet.worksheets) || !source) return null;
    if (typeof source.worksheetIndex === "number" && sheet.worksheets[source.worksheetIndex]) {
      var byIndex = sheet.worksheets[source.worksheetIndex];
      if (!source.worksheetName || byIndex.name === source.worksheetName) return byIndex;
    }
    var found = worksheetIndexByName(sheet, source.worksheetName || source.sheetName);
    return found >= 0 ? sheet.worksheets[found] : null;
  }

  var DISPLAY_AGG = /^(.*)\s+\((SUM|COUNT|COUNT_NUMBERS|COUNT NUMS|COUNTNUMS|COUNTNUMBERS|AVG|AVERAGE|MEAN|MIN|MAX)\)$/i;
  function parseNativeField(name, field, sourceWs, parsedRange) {
    var text = String(name || "").trim();
    var agg = field ? mapAgg(field.aggregation) : "";
    var match = DISPLAY_AGG.exec(text);
    if (match) { text = match[1].trim(); agg = mapAgg(match[2]); }
    var fieldId = "";
    if (sourceWs && parsedRange && typeof field.index === "number") {
      var col = parsedRange.c1 + Number(field.index);
      if (col >= parsedRange.c1 && col <= parsedRange.c2) {
        fieldId = "col:" + col;
        var header = F.valueString(F.cell(sourceWs, parsedRange.r1, col));
        if (header) text = header;
      }
    }
    return { fieldId: fieldId, field: text, agg: agg || "SUM" };
  }
  function repairDefinition(definition, sourceWs, parsedRange) {
    if (!definition || !sourceWs || !parsedRange) return definition;
    var fields = F.extractFields(sourceWs, parsedRange);
    function repair(item, isValue) {
      if (!item) return item;
      var copy = typeof item === "string" ? { field: item } : Object.assign({}, item);
      var raw = typeof item === "string" ? item : (item.field || item.name || item.label || "");
      var suffix = DISPLAY_AGG.exec(String(raw).trim());
      var base = suffix ? suffix[1].trim() : raw;
      var found = F.findField(fields, copy.fieldId) || F.findField(fields, raw) || F.findField(fields, base);
      if (!found) return copy;
      copy.fieldId = found.id;
      copy.field = found.name;
      copy.label = found.displayName || found.name;
      if (isValue && suffix) copy.agg = mapAgg(suffix[2]);
      return copy;
    }
    return Object.assign({}, definition, {
      rows: (definition.rows || []).map(function (item) { return repair(item, false); }),
      cols: (definition.cols || []).map(function (item) { return repair(item, false); }),
      values: (definition.values || []).map(function (item) { return repair(item, true); }),
      filters: (definition.filters || []).map(function (item) { return repair(item, false); }),
    });
  }
  function fromNativePivot(pivot, ws, wsIndex, sheet) {
    var srcName = pivot.source && pivot.source.sheet;
    var srcIndex = worksheetIndexByName(sheet, srcName);
    if (srcIndex < 0 && sheet && sheet.worksheets && sheet.worksheets.length === 1) srcIndex = 0;
    var rangeText = pivot.source && pivot.source.range ? pivot.source.range : "";
    var sourceWs = srcIndex >= 0 && sheet.worksheets ? sheet.worksheets[srcIndex] : null;
    var parsed = F.parseRange(rangeText);
    var fields = Array.isArray(pivot.fields) ? pivot.fields : [];
    var rows = [], cols = [], filters = [], values = [];
    fields.forEach(function (field) {
      var rawName = field.name || ("Column " + F.colName(field.index || 0));
      var match = DISPLAY_AGG.exec(rawName);
      var parsedField = sourceWs && parsed ? parseNativeField(rawName, field, sourceWs, parsed) : {
        fieldId: "", field: match ? match[1].trim() : rawName,
        agg: mapAgg(field.aggregation || (match && match[2])),
      };
      var ref = { field: parsedField.field, fieldId: parsedField.fieldId, label: parsedField.field };
      if (field.axis === "row") rows.push(ref);
      else if (field.axis === "column") cols.push(ref);
      else if (field.axis === "page") filters.push(Object.assign({ operator: "include", values: [] }, ref));
      else if (field.axis === "data") values.push(Object.assign({ agg: parsedField.agg, format: "general", showAs: "none" }, ref));
    });
    var destIndex = typeof pivot.worksheet_index === "number" ? pivot.worksheet_index : wsIndex;
    var startCell = String(pivot.location || "A1").split(":")[0] || "A1";
    return {
      // #4216 — the commit response names the saved pivot `pivot:<sheet>:<name>`
      // and the persisted worksheet pivot has no separate id. Match that id so
      // a freshly inserted pivot is listed once, not beside a second native row.
      id: "pivot:" + destIndex + ":" + (pivot.name || "pivot"),
      name: pivot.name || (ws && ws.name) || "Pivot",
      native: true,
      static: false,
      source: {
        worksheetIndex: srcIndex >= 0 ? srcIndex : 0,
        worksheetName: srcName || (sourceWs && sourceWs.name) || "",
        range: rangeText,
      },
      destination: {
        worksheetIndex: destIndex,
        worksheetName: pivot.worksheet_name || (ws && ws.name) || "",
        startCell: startCell,
      },
      definition: { rows: rows, cols: cols, values: values, filters: filters },
      sourceFingerprint: sourceWs && parsed ? F.fingerprint(sourceWs, parsed) : "",
      degraded: !!(pivot.source && pivot.source.status && pivot.source.status !== "ok"),
    };
  }

  function annotate(entry, sheet) {
    var copy = {};
    Object.keys(entry).forEach(function (key) { copy[key] = entry[key]; });
    copy.source = Object.assign({}, entry.source || {});
    copy.destination = Object.assign({}, entry.destination || {});
    var src = sourceWorksheetFor(sheet, copy.source);
    var srcIndex = worksheetIndexByName(sheet, copy.source.worksheetName);
    if (src && srcIndex >= 0) copy.source.worksheetIndex = srcIndex;
    copy.sourceMissing = !src;
    var range = F.parseRange(copy.source.range);
    copy.sourceRangeValid = !!range;
    if (copy.definition) copy.definition = repairDefinition(copy.definition, src, range);
    var fp = src && range ? F.fingerprint(src, range) : "";
    copy.currentFingerprint = fp;
    copy.stale = !!copy.sourceMissing || (!copy.sourceFingerprint && !copy.native) ||
      (!!copy.sourceFingerprint && !!fp && copy.sourceFingerprint !== fp) ||
      !range || !src;
    var destIndex = copy.destination.worksheetName
      ? worksheetIndexByName(sheet, copy.destination.worksheetName) : -1;
    if (destIndex < 0 && !copy.destination.worksheetName &&
        typeof copy.destination.worksheetIndex === "number" &&
        sheet && sheet.worksheets && sheet.worksheets[copy.destination.worksheetIndex]) {
      destIndex = copy.destination.worksheetIndex;
    }
    if (destIndex >= 0) {
      copy.destination.worksheetIndex = destIndex;
      if (sheet && sheet.worksheets && sheet.worksheets[destIndex]) {
        copy.destination.worksheetName = sheet.worksheets[destIndex].name;
      }
    }
    copy.destinationExists = destIndex >= 0;
    return copy;
  }

  function listEntries(sheet, sheetId) {
    sheet = sheet || window.__LOADED_SHEET || null;
    var id = sheetId || (sheet && sheet.id) || currentSheetId();
    var entries = readLocal(id);
    var byId = Object.create(null);
    var localIds = Object.create(null);
    var migrated = false;
    entries.forEach(function (entry) {
      if (entry && entry.id) {
        byId[entry.id] = entry;
        localIds[entry.id] = true;
      }
    });
    if (sheet && Array.isArray(sheet.worksheets)) {
      sheet.worksheets.forEach(function (ws, wsIndex) {
        var pivots = ws && Array.isArray(ws.pivots) ? ws.pivots : [];
        pivots.forEach(function (pivot, index) {
          var native = fromNativePivot(pivot, ws, wsIndex, sheet);
          native.id = native.id || ("native:" + wsIndex + ":" + index);
          if (byId[native.id]) return;
          // #4216 — a rename/undo stores the pivot under its canonical
          // `pivot:<sheet>:<name>` identity. Re-key an older local entry that
          // describes the same saved pivot so it is listed once, not twice.
          var matchKey = null;
          Object.keys(byId).forEach(function (key) {
            if (matchKey || key === native.id) return;
            var local = byId[key];
            if (!local || !local.destination || !native.destination) return;
            if (local.destination.worksheetIndex !== native.destination.worksheetIndex) return;
            if ((local.name || "Pivot") !== (native.name || "Pivot")) return;
            if (local.source && native.source && local.source.range !== native.source.range) return;
            matchKey = key;
          });
          if (matchKey) {
            var adopted = byId[matchKey];
            adopted.id = native.id;
            byId[native.id] = adopted;
            delete byId[matchKey];
            delete localIds[matchKey];
            localIds[native.id] = true;
            migrated = true;
          } else {
            byId[native.id] = native;
          }
        });
      });
    }
    if (migrated) {
      var stored = [];
      Object.keys(byId).forEach(function (key) {
        if (localIds[key] && byId[key]) stored.push(byId[key]);
      });
      writeLocal(id, stored);
    }
    var out = Object.keys(byId).map(function (key) {
      return annotate(byId[key], sheet);
    });
    out.sort(function (a, b) {
      var da = typeof a.destination.worksheetIndex === "number" ? a.destination.worksheetIndex : 9999;
      var db = typeof b.destination.worksheetIndex === "number" ? b.destination.worksheetIndex : 9999;
      return da === db ? String(a.name || "").localeCompare(String(b.name || "")) : da - db;
    });
    return out;
  }

  function saveLocalEntry(sheetId, entry) {
    var entries = readLocal(sheetId);
    var replaced = false;
    for (var i = 0; i < entries.length; i += 1) {
      if (entries[i] && entries[i].id === entry.id) {
        entries[i] = entry;
        replaced = true;
        break;
      }
    }
    if (!replaced) entries.push(entry);
    writeLocal(sheetId, entries);
    return entries;
  }

  function removeLocalEntry(sheetId, id) {
    var entries = readLocal(sheetId).filter(function (entry) { return entry && entry.id !== id; });
    writeLocal(sheetId, entries);
    return entries;
  }

  function activeWorksheetIndex() {
    var inst = activeInstance();
    if (inst && typeof inst.worksheetIndex === "number") return Math.floor(inst.worksheetIndex);
    if (window.SheetDefaults && typeof window.SheetDefaults.WORKSHEET_INDEX === "number") {
      return Math.floor(window.SheetDefaults.WORKSHEET_INDEX);
    }
    return null;
  }

  function setActiveWorksheetIndex(index) {
    var inst = activeInstance();
    if (inst) inst.worksheetIndex = index;
    if (window.SheetDefaults) window.SheetDefaults.WORKSHEET_INDEX = index;
  }

  function applySheet(sheet) {
    if (!sheet) return;
    window.__LOADED_SHEET = sheet;
    if (sheet.id) window.__SHEET_INITIAL_ID = sheet.id;
    var inst = activeInstance();
    if (inst) {
      inst.loadedSheet = sheet;
      if (sheet.id) inst.sheetId = sheet.id;
    }
  }

  function loadFreshSheet(sheetId) {
    var id = sheetId || currentSheetId();
    var url = "/api/sheet/load?id=" + encodeURIComponent(id);
    var options = { method: "GET", credentials: "same-origin", headers: authHeaders() };
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(url, options) : fetch(url, options);
    return request.then(parseJson).then(function (sheet) {
      applySheet(sheet);
      return sheet;
    });
  }

  function openWorksheet(index, sheet) {
    if (typeof index !== "number" || index < 0) return;
    var inst = activeInstance();
    if (inst) inst.worksheetIndex = index;
    if (window.SheetDefaults) window.SheetDefaults.WORKSHEET_INDEX = index;
    if (window.SheetTabs && typeof window.SheetTabs.render === "function") window.SheetTabs.render();
    else if (window.SheetCore && typeof window.SheetCore.renderTabBar === "function") window.SheetCore.renderTabBar();
    else if (window.SheetTabs && typeof window.SheetTabs.switchWorksheet === "function") {
      window.SheetTabs.switchWorksheet(index);
      return;
    }
    if (window.SheetTabs && typeof window.SheetTabs.switchWorksheet === "function") {
      window.SheetTabs.switchWorksheet(index);
    } else if (typeof document !== "undefined" && document.dispatchEvent) {
      try {
        document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: index }, bubbles: true }));
      } catch (_) { /* older DOM hosts */ }
    }
    if (sheet && typeof sheet.onWorksheetOpened === "function") sheet.onWorksheetOpened(index);
  }

  function responseMeta(response) {
    var pivot = response && (response.pivot || response.committed_pivot);
    var dest = response && (response.destination || response.target || response.committed_sheet ||
      response.committed_worksheet) || {};
    var index = response && typeof response.worksheet_index === "number" ? response.worksheet_index :
      (typeof dest.worksheet_index === "number" ? dest.worksheet_index :
        (typeof dest.index === "number" ? dest.index : null));
    if (index === null && pivot && typeof pivot.worksheet_index === "number") index = pivot.worksheet_index;
    var name = (response && (response.worksheet_name || response.pivot_name || response.name)) ||
      dest.worksheet_name || dest.name || (pivot && (pivot.worksheet_name || pivot.name)) || "";
    // #4216 — a commit answers with both a start cell (`A1`) and the placed
    // range (`A1:B4`). Saved pivots need the start cell so Refresh can place
    // the updated matrix at the same origin instead of rejecting the range.
    var rawLocation = dest.start_cell || (response && response.start_cell) ||
      dest.location || (response && response.location) ||
      (pivot && (pivot.start_cell || pivot.location)) || "";
    var location = String(rawLocation).split(":")[0];
    var saved = response && response.pivot_id ? response.pivot_id :
      (pivot && pivot.id ? pivot.id : "");
    var pivotName = (response && response.pivot_name) ||
      (pivot && pivot.name) || "";
    var explicitStatic = response &&
      (response.native_persistence === false || response.static_copy === true ||
        response.pivot_persistence === "static" || response.persistence === "static" ||
        response.save_outcome === "static_copy");
    var native = response && (response.native_persistence === true || response.native === true ||
      response.pivot_persistence === "native" || response.persistence === "native" ||
      (pivot && typeof pivot === "object"));
    return {
      index: index, name: name, location: location, pivotId: saved,
      pivotName: pivotName, staticCopy: explicitStatic ? true : !native,
    };
  }

  function assertPersisted(response) {
    if (!response) return;
    if (response.ok === false || response.success === false || response.committed === false ||
        response.persisted === false || response.saved === false) {
      var error = new Error(response.error || response.message || "The pivot was not saved.");
      error.code = response.code || "pivot_not_saved";
      error.data = response;
      throw error;
    }
    if (response.save_outcome && /fail|error/i.test(String(response.save_outcome))) {
      var saveError = new Error(response.error || response.message || "The pivot could not be saved.");
      saveError.code = response.code || "pivot_save_failed";
      saveError.data = response;
      throw saveError;
    }
  }

  window.SheetPivotSaved = {
    listEntries: listEntries,
    loadFreshSheet: loadFreshSheet,
    applySheet: applySheet,
    openWorksheet: openWorksheet,
    currentSheetId: currentSheetId,
    notify: notify,
    responseMeta: responseMeta,
    assertPersisted: assertPersisted,
    postJson: postJson,
    saveLocalEntry: saveLocalEntry,
    removeLocalEntry: removeLocalEntry,
    sourceWorksheetFor: sourceWorksheetFor,
    worksheetIndexByName: worksheetIndexByName,
    activeWorksheetIndex: activeWorksheetIndex,
    setActiveWorksheetIndex: setActiveWorksheetIndex,
  };
})();
