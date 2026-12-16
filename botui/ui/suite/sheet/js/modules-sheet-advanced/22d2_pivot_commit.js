"use strict";

/*
 * #4216 — explicit commit requests (insert/update/refresh/delete/restore).
 * Preview never reaches this module.
 */
(function () {
  var F = window.SheetPivotFields;
  var M = window.SheetPivotModel;
  var S = window.SheetPivotSaved;

  function sendCommit(mode, source, definition, destination, opts) {
    opts = opts || {};
    var sheet = source.sheet || window.__LOADED_SHEET;
    var ws = source.worksheet || (sheet && sheet.worksheets ? sheet.worksheets[source.worksheetIndex] : null);
    var range = F.parseRange(source.range || source.rangeText || "");
    var fields = range ? F.extractFields(ws, range) : [];
    var normalized = F.normalizeDefinition(definition, fields);
    var requestDef = M.buildRequestDefinition(normalized, fields);
    var dest = destination || {};
    var startCell = dest.startCell || dest.start_cell || "A1";
    var destinationBody = {
      type: dest.type || "new",
      worksheet_index: typeof dest.worksheetIndex === "number" ? dest.worksheetIndex : null,
      worksheet_name: dest.worksheetName || "",
      start_cell: startCell,
      location: startCell,
      overwrite: !!dest.overwrite,
      preserve_formatting: opts.preserveFormatting !== false,
    };
    var body = {
      sheet_id: source.sheetId || (sheet && sheet.id) || S.currentSheetId(),
      worksheet_index: source.worksheetIndex,
      worksheet_name: source.worksheetName,
      source_range: source.range || source.rangeText || F.rangeA1(range),
      source: {
        worksheet_index: source.worksheetIndex,
        worksheet_name: source.worksheetName,
        range: source.range || source.rangeText || F.rangeA1(range),
        version: source.version || (sheet && sheet.version) || null,
      },
      rows: requestDef.rows.map(function (r) { return r.field; }),
      cols: requestDef.cols.map(function (r) { return r.field; }),
      columns: requestDef.cols.map(function (r) { return r.field; }),
      row_fields: requestDef.rows,
      col_fields: requestDef.cols,
      column_fields: requestDef.cols,
      values: requestDef.values,
      filter: requestDef.filters,
      filters: requestDef.filters,
      definition: requestDef,
      pivot_id: opts.pivotId || normalized.id || "",
      name: opts.name || normalized.name || dest.name || "",
      mode: mode,
      action: mode,
      preview: false,
      commit: true,
      insert: mode === "insert",
      update: mode === "update",
      refresh: mode === "refresh",
      destination: destinationBody,
      target: destinationBody,
      start_cell: startCell,
      overwrite: !!dest.overwrite,
      preserve_formatting: opts.preserveFormatting !== false,
      source_version: source.version || (sheet && sheet.version) || null,
    };
    return S.postJson("/api/sheet/pivot", body).then(function (response) {
      S.assertPersisted(response);
      var meta = S.responseMeta(response);
      var beforeCount = sheet && sheet.worksheets ? sheet.worksheets.length : 0;
      var after = response && response.sheet ? response.sheet : null;
      var load = after ? Promise.resolve(after) :
        S.loadFreshSheet(body.sheet_id).catch(function () { return null; });
      return load.then(function (fresh) {
        if (fresh) S.applySheet(fresh);
        var loaded = fresh || window.__LOADED_SHEET || sheet;
        if (meta.index === null) {
          if (dest.type === "existing" && typeof dest.worksheetIndex === "number") meta.index = dest.worksheetIndex;
          else if (dest.type === "new" && loaded && Array.isArray(loaded.worksheets) &&
              loaded.worksheets.length > beforeCount) meta.index = loaded.worksheets.length - 1;
        }
        if (!meta.name && meta.index !== null && loaded && loaded.worksheets && loaded.worksheets[meta.index]) {
          meta.name = loaded.worksheets[meta.index].name;
        }
        var entryId = opts.entryId || meta.pivotId ||
          (typeof meta.index === "number" ? "pivot:" + meta.index : "pivot:" + (opts.name || normalized.name || "pivot"));
        var sourceWs = ws || S.sourceWorksheetFor(loaded, source);
        var entry = {
          id: entryId,
          name: opts.name || normalized.name || meta.name || "Pivot",
          sheetId: body.sheet_id,
          native: !meta.staticCopy,
          static: meta.staticCopy,
          source: {
            worksheetIndex: source.worksheetIndex,
            worksheetName: source.worksheetName,
            sheetName: sheet && sheet.name ? sheet.name : "",
            range: body.source_range,
          },
          destination: {
            worksheetIndex: meta.index !== null ? meta.index :
              (typeof dest.worksheetIndex === "number" ? dest.worksheetIndex : null),
            worksheetName: meta.name || dest.worksheetName || "",
            startCell: meta.location || startCell,
          },
          definition: normalized,
          sourceFingerprint: sourceWs && range ? F.fingerprint(sourceWs, range) : "",
          savedAt: Date.now(),
          saveOutcome: response && response.save_outcome ? response.save_outcome : (meta.staticCopy ? "static_copy" : "saved"),
        };
        S.saveLocalEntry(body.sheet_id, entry);
        if (typeof meta.index === "number") S.openWorksheet(meta.index, loaded);
        else if (window.SheetTabs && typeof window.SheetTabs.render === "function") window.SheetTabs.render();
        else if (window.SheetCore && typeof window.SheetCore.renderTabBar === "function") window.SheetCore.renderTabBar();
        return {
          ok: true, mode: mode, entry: entry, response: response, sheet: loaded,
          destinationIndex: meta.index, destinationName: entry.destination.worksheetName,
          staticCopy: meta.staticCopy, saveOutcome: entry.saveOutcome,
        };
      });
    });
  }

  function deleteEntry(entry, sheet) {
    var dest = entry.destination || {};
    var body = {
      sheet_id: (sheet && sheet.id) || S.currentSheetId(),
      pivot_id: entry.id || "",
      name: entry.name || "",
      worksheet_index: dest.worksheetIndex,
      worksheet_name: dest.worksheetName || "",
      mode: "delete",
      action: "delete",
      destination: { type: "existing", worksheet_index: dest.worksheetIndex, worksheet_name: dest.worksheetName || "" },
    };
    return S.postJson("/api/sheet/pivot", body).then(function (response) {
      S.assertPersisted(response);
      var sheetId = body.sheet_id;
      S.removeLocalEntry(sheetId, entry.id);
      var after = response && response.sheet ? response.sheet : null;
      return (after ? Promise.resolve(after) : S.loadFreshSheet(sheetId).catch(function () { return null; }))
        .then(function (fresh) {
          if (fresh) S.applySheet(fresh);
          if (window.SheetTabs && typeof window.SheetTabs.render === "function") window.SheetTabs.render();
          else if (window.SheetCore && typeof window.SheetCore.renderTabBar === "function") window.SheetCore.renderTabBar();
          return { ok: true, deleted: entry, response: response };
        });
    });
  }

  function sourceForEntry(entry, sheet) {
    sheet = sheet || window.__LOADED_SHEET || null;
    var srcIndex = S.worksheetIndexByName(sheet, entry.source && entry.source.worksheetName);
    if (srcIndex < 0 && entry.source && typeof entry.source.worksheetIndex === "number") {
      srcIndex = entry.source.worksheetIndex;
    }
    var ws = sheet && sheet.worksheets ? sheet.worksheets[srcIndex] : null;
    if (!ws) {
      var error = new Error("The pivot source worksheet is no longer available.");
      error.code = "pivot_source_missing";
      throw error;
    }
    return {
      sheet: sheet, sheetId: sheet.id, worksheet: ws,
      worksheetIndex: srcIndex, worksheetName: ws.name,
      range: entry.source.range,
      version: sheet.version || null,
    };
  }

  function refreshEntry(entry, sheet) {
    var source = sourceForEntry(entry, sheet);
    return sendCommit("refresh", source, entry.definition, {
      type: "existing", worksheetIndex: entry.destination.worksheetIndex,
      worksheetName: entry.destination.worksheetName,
      startCell: entry.destination.startCell || "A1",
      overwrite: true, name: entry.name,
    }, {
      name: entry.name, pivotId: entry.id, entryId: entry.id,
      preserveFormatting: true,
    });
  }

  function updateEntry(entry, source, definition, destination, opts) {
    return sendCommit("update", source, definition, destination, Object.assign({
      name: entry && entry.name, pivotId: entry && entry.id, entryId: entry && entry.id,
      preserveFormatting: true,
    }, opts || {}));
  }

  function restoreEntry(entry, sheet) {
    var source = sourceForEntry(entry, sheet);
    var dest = Object.assign({}, entry.destination);
    var existingIndex = S.worksheetIndexByName(sheet, dest.worksheetName);
    var stillExists = existingIndex >= 0;
    dest.type = stillExists ? "existing" : "new";
    if (stillExists) dest.worksheetIndex = existingIndex;
    else { dest.worksheetIndex = null; dest.worksheetName = ""; }
    dest.overwrite = false;
    return sendCommit("insert", source, entry.definition, dest, {
      name: entry.name, pivotId: entry.id, entryId: entry.id,
      preserveFormatting: true,
    });
  }

  S.sendCommit = sendCommit;
  S.deleteEntry = deleteEntry;
  S.refreshEntry = refreshEntry;
  S.updateEntry = updateEntry;
  S.restoreEntry = restoreEntry;
})();
