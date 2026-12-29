"use strict";

/*
 * #4215 — sparse local pivot engine, paging and request definition builder.
 * Preview is computed in memory from the source range only; it never writes a
 * worksheet or persists a snapshot (#4216).
 */
(function () {
  var F = window.SheetPivotFields;

  function nullMap() { return Object.create(null); }
  function idKey(parts) { return JSON.stringify(parts); }

  function addAcc(map, key, val) {
    var acc = map[key];
    if (!acc) acc = map[key] = { p: 0, n: 0, sum: 0, min: Infinity, max: -Infinity };
    if (val.populated) acc.p += 1;
    if (val.num !== null && val.num !== undefined) {
      acc.n += 1;
      acc.sum += val.num;
      if (val.num < acc.min) acc.min = val.num;
      if (val.num > acc.max) acc.max = val.num;
    }
  }

  function accResult(acc, agg) {
    if (!acc) return null;
    if (agg === "COUNT") return acc.p;
    if (agg === "COUNT_NUMBERS") return acc.n;
    if (!acc.n) return null;
    if (agg === "SUM") return acc.sum;
    if (agg === "AVG") return acc.sum / acc.n;
    if (agg === "MIN") return acc.min;
    if (agg === "MAX") return acc.max;
    return acc.sum;
  }

  function createRun(ws, range, definition, fields, estimateInfo, cachePlan) {
    var def = definition;
    var rowFields = def.rows.map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field) || { id: ref.fieldId, col: -1, name: ref.field || "" };
      return { id: found.id, col: found.col, name: found.name || ref.field || "", dateGroup: ref.dateGroup || def.dateGroup || "none" };
    });
    var colFields = def.cols.map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field) || { id: ref.fieldId, col: -1, name: ref.field || "" };
      return { id: found.id, col: found.col, name: found.name || ref.field || "", dateGroup: ref.dateGroup || def.dateGroup || "none" };
    });
    var mappedRow = -1, mappedRecord = null, recordCursor = 0;
    function cacheBlank(cell) {
      var api = window.GBSheetPivotPlan;
      if (api && typeof api.valueFromCell === "function") {
        return api.valueFromCell(cell).kind === "blank";
      }
      if (cell === null || cell === undefined) return true;
      if (typeof cell !== "object") return false;
      var t = F.typedInfo ? F.typedInfo(cell) : null;
      if (t) return t.kind === "blank";
      if (cell.value !== undefined && cell.value !== null) return false;
      return cell.v === undefined || cell.v === null;
    }
    function recordForRow(r) {
      if (!cachePlan || r <= range.r1) return null;
      if (r === mappedRow) return mappedRecord;
      mappedRow = r;
      var rowOffset = r - (range.r1 + 1);
      var positions = cachePlan.recordByRow;
      if (Array.isArray(positions)) {
        var mapped = positions[rowOffset];
        mappedRecord = mapped === null || mapped === undefined ? null :
          (cachePlan.records && cachePlan.records[mapped]) || null;
        return mappedRecord;
      }
      var allBlank = true;
      for (var c = range.c1; c <= range.c2; c += 1) {
        if (!cacheBlank(F.cell(ws, r, c))) { allBlank = false; break; }
      }
      mappedRecord = allBlank ? null :
        (cachePlan.records && cachePlan.records[recordCursor]) || null;
      if (!allBlank) recordCursor += 1;
      return mappedRecord;
    }
    function sourceCell(r, c) {
      if (cachePlan && r > range.r1) {
        var colOffset = c - range.c1;
        if (colOffset < 0) return null;
        var record = recordForRow(r);
        if (!record) return null;
        var field = cachePlan.fields && cachePlan.fields[colOffset];
        var index = record && record.cells ? record.cells[colOffset] : null;
        if (index === null || index === undefined) return null;
        var item = field && field.sharedItems ? field.sharedItems[index] : null;
        if (!item || item.kind === "blank") return null;
        if (item.kind === "text") {
          var text = item.value === null || item.value === undefined ? "" : String(item.value);
          return { value: text, typed: { t: "text", v: text } };
        }
        if (item.kind === "number") {
          var number = Number(item.value);
          return { value: String(number), typed: { t: "number", v: number } };
        }
        if (item.kind === "boolean") {
          return { value: item.value ? "TRUE" : "FALSE", typed: { t: "bool", v: !!item.value } };
        }
        if (item.kind === "error") {
          var errorText = item.value === null || item.value === undefined ? "" : String(item.value);
          return { value: errorText, typed: { t: "error", v: errorText } };
        }
        return null;
      }
      return F.cell(ws, r, c);
    }
    var measures = def.values.map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field) || { id: ref.fieldId, col: -1 };
      return {
        col: found.col, field: found.name || ref.field, fieldId: found.id || ref.fieldId,
        agg: ref.agg || "SUM", format: ref.format || "general", showAs: ref.showAs || "none",
      };
    });
    var filters = def.filters.map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field) || { id: ref.fieldId, col: -1 };
      return Object.assign({}, ref, { _col: found.col });
    });
    var cells = nullMap(), rowAcc = nullMap(), colAcc = nullMap(), grandAcc = nullMap(), subAcc = nullMap(), subCellAcc = nullMap();
    var rowSet = nullMap(), colSet = nullMap(), rowKeys = [], colKeys = [];
    var rowAllSet = nullMap(), colAllSet = nullMap(), rowAllKeys = [], colAllKeys = [];
    var scanned = 0, accepted = 0, filteredOut = 0;

    function observe(r) {
      scanned += 1;
      var ok = true;
      for (var f = 0; f < filters.length; f += 1) {
        if (!F.filterTest(sourceCell(r, filters[f]._col), filters[f])) { ok = false; break; }
      }
      if (!ok) { filteredOut += 1; return; }
      accepted += 1;
      var rowParts = rowFields.map(function (field) {
        return F.itemKey(sourceCell(r, field.col), field.dateGroup);
      });
      var colParts = colFields.map(function (field) {
        return F.itemKey(sourceCell(r, field.col), field.dateGroup);
      });
      var rk = rowParts.join("\u0000"), ck = colParts.join("\u0000");
      if (!rowAllSet[rk]) { rowAllSet[rk] = true; rowAllKeys.push(rk); }
      if (!colAllSet[ck]) { colAllSet[ck] = true; colAllKeys.push(ck); }
      if (rowFields.length && !rowSet[rk]) { rowSet[rk] = true; rowKeys.push(rk); }
      if (colFields.length && !colSet[ck]) { colSet[ck] = true; colKeys.push(ck); }
      for (var m = 0; m < measures.length; m += 1) {
        var c = sourceCell(r, measures[m].col);
        var val = { populated: F.populated(c), num: F.numeric(c) };
        addAcc(cells, idKey(["c", rk, ck, m]), val);
        addAcc(rowAcc, idKey(["r", rk, m]), val);
        addAcc(colAcc, idKey(["k", ck, m]), val);
        addAcc(grandAcc, idKey(["g", m]), val);
        if (def.showSubtotals && rowParts.length > 1) {
          for (var p = 1; p < rowParts.length; p += 1) {
            var prefix = rowParts.slice(0, p).join("\u0000");
            addAcc(subAcc, idKey(["s", prefix, p, m]), val);
            addAcc(subCellAcc, idKey(["sc", prefix, p, ck, m]), val);
          }
        }
      }
    }

    function finish() {
      rowKeys.sort();
      colKeys.sort();
      var defSort = def.sort || "key-asc";
      if (defSort === "key-desc") { rowKeys.reverse(); colKeys.reverse(); }
      else if (defSort === "value-asc" || defSort === "value-desc") {
        var sign = defSort === "value-desc" ? -1 : 1;
        var firstAgg = measures[0] ? measures[0].agg : "SUM";
        var rowValue = function (key) { return accResult(rowAcc[idKey(["r", key, 0])], firstAgg); };
        var colValue = function (key) { return accResult(colAcc[idKey(["k", key, 0])], firstAgg); };
        rowKeys.sort(function (a, b) {
          var av = rowValue(a), bv = rowValue(b);
          if (av === null) av = -Infinity;
          if (bv === null) bv = -Infinity;
          return av === bv ? a.localeCompare(b) : (av - bv) * sign;
        });
        colKeys.sort(function (a, b) {
          var av = colValue(a), bv = colValue(b);
          if (av === null) av = -Infinity;
          if (bv === null) bv = -Infinity;
          return av === bv ? a.localeCompare(b) : (av - bv) * sign;
        });
      }
      var allRowCount = rowKeys.length;
      var rows = rowKeys.slice();
      if (def.topN > 0 && rows.length > def.topN) rows = rows.slice(0, def.topN);
      var cellsOut = nullMap(), rowTotals = nullMap(), colTotals = nullMap();
      Object.keys(cells).forEach(function (key) {
        var parts = JSON.parse(key), rk = parts[1], ck = parts[2], m = parts[3];
        cellsOut[rk + "\u0000" + ck + "\u0000" + m] = accResult(cells[key], measures[m].agg);
      });
      var rowTotalValues = nullMap(), colTotalValues = nullMap();
      rowAllKeys.forEach(function (rk) {
        var arr = measures.map(function (measure, m) {
          return accResult(rowAcc[idKey(["r", rk, m])], measure.agg);
        });
        rowTotalValues[rk] = arr;
        rowTotals[rk] = measures.length === 1 ? arr[0] : arr;
      });
      colAllKeys.forEach(function (ck) {
        var arr = measures.map(function (measure, m) {
          return accResult(colAcc[idKey(["k", ck, m])], measure.agg);
        });
        colTotalValues[ck] = arr;
        colTotals[ck] = measures.length === 1 ? arr[0] : arr;
      });
      var grandArr = measures.map(function (measure, m) {
        return accResult(grandAcc[idKey(["g", m])], measure.agg);
      });
      var subtotals = nullMap(), subtotalCells = nullMap();
      Object.keys(subAcc).forEach(function (key) {
        var parts = JSON.parse(key), prefix = parts[1], p = parts[2], m = parts[3];
        var skey = prefix + "\u0001" + p;
        if (!subtotals[skey]) subtotals[skey] = [];
        subtotals[skey][m] = accResult(subAcc[key], measures[m].agg);
      });
      Object.keys(subCellAcc).forEach(function (key) {
        var parts = JSON.parse(key), prefix = parts[1], p = parts[2], ck = parts[3], m = parts[4];
        var skey = prefix + "\u0001" + p;
        if (!subtotalCells[skey]) subtotalCells[skey] = nullMap();
        if (!subtotalCells[skey][ck]) subtotalCells[skey][ck] = [];
        subtotalCells[skey][ck][m] = accResult(subCellAcc[key], measures[m].agg);
      });
      var entries = [], prefixTotals = nullMap(), prefixSeen = nullMap();
      if (def.showSubtotals && rowFields.length > 1) {
        rows.forEach(function (rk) {
          var parts = rk === "" ? [] : rk.split("\u0000");
          for (var p = 1; p < parts.length; p += 1) {
            var prefix = parts.slice(0, p).join("\u0000");
            prefixTotals[prefix] = (prefixTotals[prefix] || 0) + 1;
          }
        });
      }
      rows.forEach(function (rk) {
        entries.push({ key: rk, label: rk, parts: rk === "" ? [] : rk.split("\u0000"), depth: 0, subtotal: false });
        if (def.showSubtotals && rowFields.length > 1) {
          var parts = rk === "" ? [] : rk.split("\u0000");
          for (var p = parts.length - 1; p >= 1; p -= 1) {
            var prefix = parts.slice(0, p).join("\u0000");
            prefixSeen[prefix] = (prefixSeen[prefix] || 0) + 1;
            if (prefixSeen[prefix] === prefixTotals[prefix]) {
              entries.push({
                key: prefix + "\u0001" + p,
                label: F.displayKey(prefix), parts: parts.slice(0, p),
                depth: p, subtotal: true, subtotalIndex: p,
              });
            }
          }
        }
      });
      return {
        ok: true,
        rowKeys: rowKeys, colKeys: colKeys, rows: rows, entries: entries,
        hasRowAxis: rowFields.length > 0, hasColAxis: colFields.length > 0,
        rowFieldNames: rowFields.map(function (field) { return field.name; }).filter(Boolean),
        colFieldNames: colFields.map(function (field) { return field.name; }).filter(Boolean),
        allRowCount: allRowCount, allColCount: colKeys.length,
        cells: cellsOut, rowTotals: rowTotals, colTotals: colTotals,
        rowTotalValues: rowTotalValues, colTotalValues: colTotalValues,
        subtotals: subtotals, subtotalCells: subtotalCells, grandValues: grandArr,
        grandTotal: measures.length === 1 ? grandArr[0] : grandArr,
        measures: measures,
        meta: {
          scanned: scanned, accepted: accepted, filteredOut: filteredOut,
          estimate: estimateInfo || null,
        },
      };
    }

    return { observe: observe, finish: finish };
  }

  function computeSync(ws, range, definition, opts) {
    opts = opts || {};
    var fields = opts.fields || F.extractFields(ws, range);
    var rec = opts.definition ? { definition: opts.definition, invalidated: [] } : F.reconcile(definition, fields);
    var def = rec.definition;
    if (!def.values.length) {
      return { ok: false, error: "Choose at least one value field.", invalidated: rec.invalidated, estimate: null };
    }
    var est = F.estimate(ws, range, def, fields);
    if (!est.ok) {
      return { ok: false, blocked: true, error: est.message, estimate: est, invalidated: rec.invalidated };
    }
    var run = createRun(ws, range, def, fields, est, opts.cachePlan || null);
    if (opts.onProgress) opts.onProgress({ scanned: 0, total: est.scanned, phase: "aggregate" });
    if (range && range.r2 > range.r1) {
      for (var r = range.r1 + 1; r <= range.r2; r += 1) {
        if (opts.token && opts.token.cancelled) {
          return {
            ok: false, cancelled: true, error: opts.cancelMessage || "Preview cancelled.",
            estimate: est, invalidated: rec.invalidated,
          };
        }
        run.observe(r);
        if (opts.onProgress && ((r - range.r1) % 250 === 0)) {
          opts.onProgress({ scanned: r - range.r1, total: est.scanned, phase: "aggregate" });
        }
      }
    }
    var result = run.finish();
    result.invalidated = rec.invalidated;
    result.definition = def;
    result.fields = fields;
    result.range = range;
    result.estimate = est;
    result.planSource = opts.planSource || "";
    result.cachePlanApplied = !!opts.cachePlan;
    return result;
  }

  function computeAsync(ws, range, definition, opts) {
    opts = opts || {};
    var fields = opts.fields || F.extractFields(ws, range);
    var rec = opts.definition ? { definition: opts.definition, invalidated: [] } : F.reconcile(definition, fields);
    var def = rec.definition;
    if (!def.values.length) {
      return Promise.resolve({ ok: false, error: "Choose at least one value field.", invalidated: rec.invalidated });
    }
    var est = F.estimate(ws, range, def, fields);
    if (!est.ok) {
      return Promise.resolve({ ok: false, blocked: true, error: est.message, estimate: est, invalidated: rec.invalidated });
    }
    if (est.scanned <= 500) {
      return Promise.resolve(computeSync(ws, range, def, {
        fields: fields, definition: def, onProgress: opts.onProgress, token: opts.token,
        cachePlan: opts.cachePlan || null, planSource: opts.planSource || "",
      }));
    }
    return new Promise(function (resolve) {
      var run = createRun(ws, range, def, fields, est, opts.cachePlan || null);
      var row = range.r1 + 1, chunk = 250;
      function step() {
        if (opts.token && opts.token.cancelled) {
          resolve({
            ok: false, cancelled: true, error: opts.cancelMessage || "Preview cancelled.",
            estimate: est, invalidated: rec.invalidated,
          });
          return;
        }
        var end = Math.min(range.r2, row + chunk - 1);
        while (row <= end) {
          run.observe(row);
          row += 1;
        }
        if (opts.onProgress) opts.onProgress({
          scanned: Math.min(row - range.r1 - 1, est.scanned), total: est.scanned, phase: "aggregate",
        });
        if (row <= range.r2) { setTimeout(step, 0); return; }
        var result = run.finish();
        result.invalidated = rec.invalidated;
        result.definition = def;
        result.fields = fields;
        result.range = range;
        result.estimate = est;
        result.planSource = opts.planSource || "";
        result.cachePlanApplied = !!opts.cachePlan;
        resolve(result);
      }
      setTimeout(step, 0);
    });
  }

  function formatValue(value, format, showAs) {
    if (value === null || value === undefined || value === "") return "";
    if (typeof value !== "number") return String(value);
    var out, f = format || "general";
    if (f === "integer" || f === "0") out = Math.round(value).toString();
    else if (f === "currency" || f === "accounting") {
      try {
        out = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD" }).format(value);
      } catch (_) { out = value.toFixed(2); }
    } else if (f === "percent" || f === "0.0%") out = value.toFixed(1) + "%";
    else if (f === "number" || f === "0.00") {
      try { out = value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 }); }
      catch (_) { out = value.toFixed(2); }
    } else out = String(Math.round(value * 1e9) / 1e9);
    if (showAs && showAs !== "none" && f !== "percent") out += "%";
    return out;
  }

  function buildRequestDefinition(def, fields) {
    var normalized = F.normalizeDefinition(def, fields);
    return {
      fields: fields.map(function (f) {
        return { id: f.id, name: f.name, label: f.displayName, type: f.type, address: f.address };
      }),
      rows: normalized.rows.map(function (r) {
        return { field: r.field, field_id: r.fieldId, label: r.label, date_group: r.dateGroup || "none" };
      }),
      cols: normalized.cols.map(function (r) {
        return { field: r.field, field_id: r.fieldId, label: r.label, date_group: r.dateGroup || "none" };
      }),
      values: normalized.values.map(function (v) {
        return {
          field: v.field, field_id: v.fieldId, label: v.label, agg: v.agg,
          format: v.format, number_format: v.format, show_as: v.showAs || "none",
        };
      }),
      filters: normalized.filters.map(function (f) {
        return {
          field: f.field, field_id: f.fieldId, label: f.label,
          operator: f.operator, values: f.values.slice(),
        };
      }),
      sort: normalized.sort, top_n: normalized.topN,
      date_group: normalized.dateGroup,
      subtotals: normalized.showSubtotals, row_totals: normalized.showRowTotals,
      col_totals: normalized.showColTotals, grand_total: normalized.showGrandTotal,
    };
  }

  window.SheetPivotModel = {
    MAX_SOURCE_ROWS: F.MAX_SOURCE_ROWS,
    MAX_MATRIX_CELLS: F.MAX_MATRIX_CELLS,
    WARN_MATRIX_CELLS: F.WARN_MATRIX_CELLS,
    PAGE_ROWS: F.PAGE_ROWS,
    PAGE_COLS: F.PAGE_COLS,
    AGGS: F.AGGS,
    colName: F.colName,
    parseRef: F.parseRef,
    parseRange: F.parseRange,
    rangeA1: F.rangeA1,
    cellRaw: F.cellRaw,
    numeric: F.numeric,
    populated: F.populated,
    extractFields: F.extractFields,
    inferRange: F.inferRange,
    normalizeDefinition: F.normalizeDefinition,
    reconcile: F.reconcile,
    estimate: F.estimate,
    computeSync: computeSync,
    computeAsync: computeAsync,
    compute: computeSync,
    formatValue: formatValue,
    displayKey: F.displayKey,
    buildRequestDefinition: buildRequestDefinition,
    sourcePreview: F.sourcePreview,
    fingerprint: F.fingerprint,
  };
})();
