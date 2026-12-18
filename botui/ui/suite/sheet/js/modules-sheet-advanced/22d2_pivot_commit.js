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
    if (!range) {
      var invalid = new Error("Enter a valid range such as A1:D4.");
      invalid.code = "pivot_invalid_range";
      return Promise.reject(invalid);
    }
    var fields = F.extractFields(ws, range);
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
        var entryName = opts.name || normalized.name || meta.name || "Pivot";
        var canonicalId = typeof meta.index === "number"
          ? "pivot:" + meta.index + ":" + (meta.pivotName || entryName) : "";
        var entryId = canonicalId || opts.entryId || meta.pivotId ||
          (typeof meta.index === "number" ? "pivot:" + meta.index : "pivot:" + entryName);
        if (opts.entryId && opts.entryId !== entryId) {
          S.removeLocalEntry(body.sheet_id, opts.entryId);
        }
        var sourceWs = (loaded && S.sourceWorksheetFor(loaded, source)) || ws;
        var entry = {
          id: entryId,
          name: entryName,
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
    sheet = sheet || window.__LOADED_SHEET || null;
    var destIndex = S.worksheetIndexByName(sheet, dest.worksheetName);
    if (destIndex < 0 && !dest.worksheetName && typeof dest.worksheetIndex === "number") {
      destIndex = dest.worksheetIndex;
    }
    var targetName = destIndex >= 0 && sheet && sheet.worksheets && sheet.worksheets[destIndex]
      ? sheet.worksheets[destIndex].name : (dest.worksheetName || "");
    var body = {
      sheet_id: (sheet && sheet.id) || S.currentSheetId(),
      pivot_id: entry.id || "",
      name: entry.name || "",
      worksheet_index: destIndex >= 0 ? destIndex : null,
      worksheet_name: targetName,
      mode: "delete",
      action: "delete",
      destination: { type: "existing", worksheet_index: destIndex >= 0 ? destIndex : null, worksheet_name: targetName },
    };
    return S.postJson("/api/sheet/pivot", body).then(function (response) {
      S.assertPersisted(response);
      var sheetId = body.sheet_id;
      S.removeLocalEntry(sheetId, entry.id);
      var after = response && response.sheet ? response.sheet : null;
      return (after ? Promise.resolve(after) : S.loadFreshSheet(sheetId).catch(function () { return null; }))
        .then(function (fresh) {
          if (fresh) S.applySheet(fresh);
          var loaded = fresh || window.__LOADED_SHEET;
          if (destIndex >= 0 && loaded && Array.isArray(loaded.worksheets)) {
            var active = S.activeWorksheetIndex();
            if (active !== null) {
              var next = active;
              if (destIndex < active) next = active - 1;
              else if (destIndex === active) next = Math.min(destIndex, Math.max(0, loaded.worksheets.length - 1));
              next = Math.max(0, Math.min(next, Math.max(0, loaded.worksheets.length - 1)));
              if (next !== active) {
                S.setActiveWorksheetIndex(next);
                if (window.SheetTabs && typeof window.SheetTabs.switchWorksheet === "function") {
                  window.SheetTabs.switchWorksheet(next);
                }
              }
            }
          }
          if (window.SheetTabs && typeof window.SheetTabs.render === "function") window.SheetTabs.render();
          else if (window.SheetCore && typeof window.SheetCore.renderTabBar === "function") window.SheetCore.renderTabBar();
          return { ok: true, deleted: entry, response: response };
        });
    });
  }

  function sourceForEntry(entry, sheet) {
    sheet = sheet || window.__LOADED_SHEET || null;
    var source = entry.source || {};
    var srcName = source.worksheetName || "";
    var srcIndex = S.worksheetIndexByName(sheet, srcName);
    if (srcIndex < 0 && typeof source.worksheetIndex === "number" && sheet && sheet.worksheets) {
      var candidate = sheet.worksheets[source.worksheetIndex];
      if (candidate && (!srcName || candidate.name === srcName)) srcIndex = source.worksheetIndex;
    }
    var ws = sheet && sheet.worksheets ? sheet.worksheets[srcIndex] : null;
    if (!ws) {
      var error = new Error("The pivot source worksheet is no longer available.");
      error.code = "pivot_source_missing";
      throw error;
    }
    if (!F.parseRange(source.range)) {
      var invalid = new Error("Enter a valid range such as A1:D4.");
      invalid.code = "pivot_invalid_range";
      throw invalid;
    }
    return {
      sheet: sheet, sheetId: sheet.id, worksheet: ws,
      worksheetIndex: srcIndex, worksheetName: ws.name,
      range: source.range,
      version: sheet.version || null,
    };
  }

  function destinationForEntry(entry, sheet) {
    var dest = entry.destination || {};
    var destName = dest.worksheetName || "";
    var idx = S.worksheetIndexByName(sheet, destName);
    if (idx < 0 && !destName && typeof dest.worksheetIndex === "number" &&
        sheet && sheet.worksheets && sheet.worksheets[dest.worksheetIndex]) {
      idx = dest.worksheetIndex;
    }
    if (idx < 0) {
      var error = new Error("The pivot destination worksheet is no longer available.");
      error.code = "pivot_destination_missing";
      throw error;
    }
    return {
      type: "existing", worksheetIndex: idx, worksheetName: sheet.worksheets[idx].name,
      startCell: dest.startCell || "A1", overwrite: true,
    };
  }

  function refreshEntry(entry, sheet) {
    var source = sourceForEntry(entry, sheet);
    return sendCommit("refresh", source, entry.definition,
      destinationForEntry(entry, source.sheet || sheet), {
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
