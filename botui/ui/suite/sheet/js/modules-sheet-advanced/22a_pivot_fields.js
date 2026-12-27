"use strict";

/*
 * #4215 — range inference, field list and matrix estimate.
 *
 * Headers are resolved into stable IDs (`col:<index>`) independent from their
 * labels, so duplicate, empty, comma-containing and localized headers stay
 * distinct. Nothing here mutates the workbook or calls the network (#4216).
 */
(function () {
  var MAX_SOURCE_ROWS = 100000;
  var MAX_MATRIX_CELLS = 1000000;
  var WARN_MATRIX_CELLS = 10000;
  var PAGE_ROWS = 40;
  var PAGE_COLS = 16;
  var AGGS = ["SUM", "COUNT", "COUNT_NUMBERS", "AVG", "MIN", "MAX"];

  function colName(index) {
    var n = index + 1, out = "";
    while (n > 0) {
      var rem = (n - 1) % 26;
      out = String.fromCharCode(65 + rem) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out;
  }

  function parseRef(ref) {
    var m = /^\$?([A-Za-z]{1,3})\$?([0-9]+)$/.exec(String(ref || "").trim());
    if (!m) return null;
    var col = 0, letters = m[1].toUpperCase();
    for (var i = 0; i < letters.length; i += 1) col = col * 26 + letters.charCodeAt(i) - 64;
    var row = parseInt(m[2], 10);
    if (!(row >= 1) || row > 1048576 || col > 16384) return null;
    return { row: row - 1, col: col - 1 };
  }

  function parseRange(text) {
    var raw = String(text || "").trim();
    if (!raw) return null;
    var bang = raw.lastIndexOf("!");
    if (bang >= 0) raw = raw.slice(bang + 1).replace(/^['"]|['"]$/g, "");
    var parts = raw.replace(/\$/g, "").split(":");
    if (parts.length > 2) return null;
    var a = parseRef(parts[0]);
    var b = parseRef(parts[1] || parts[0]);
    if (!a || !b) return null;
    return {
      r1: Math.min(a.row, b.row), c1: Math.min(a.col, b.col),
      r2: Math.max(a.row, b.row), c2: Math.max(a.col, b.col),
    };
  }

  function rangeA1(range) {
    if (!range) return "";
    return colName(range.c1) + (range.r1 + 1) + ":" + colName(range.c2) + (range.r2 + 1);
  }

  function cell(ws, row, col) {
    return ws && ws.data ? ws.data[row + "," + col] || null : null;
  }

  function cellRaw(c) {
    if (c === null || c === undefined) return "";
    if (typeof c !== "object") return c;
    if (c.value !== undefined && c.value !== null) return c.value;
    if (c.v !== undefined && c.v !== null) return c.v;
    return "";
  }

  function typedInfo(c) {
    if (!c || typeof c !== "object" || c.typed === undefined || c.typed === null) return null;
    var t = c.typed;
    if (typeof t === "number") return { kind: "number", value: t };
    if (typeof t === "string") return { kind: "text", value: t };
    if (typeof t === "boolean") return { kind: "boolean", value: t };
    if (typeof t !== "object") return null;
    var tag = t.t !== undefined ? String(t.t).toLowerCase() : "";
    if (tag === "empty" || t.kind === "blank") return { kind: "blank", value: "" };
    if (tag === "bool") tag = "boolean";
    if (tag === "number" || tag === "text" || tag === "boolean" || tag === "error") return { kind: tag, value: t.v };
    if (Object.prototype.hasOwnProperty.call(t, "Number")) return { kind: "number", value: Number(t.Number) };
    if (Object.prototype.hasOwnProperty.call(t, "Text")) return { kind: "text", value: String(t.Text) };
    if (Object.prototype.hasOwnProperty.call(t, "Bool")) return { kind: "boolean", value: !!t.Bool };
    if (Object.prototype.hasOwnProperty.call(t, "Error")) return { kind: "error", value: String(t.Error) };
    if (t.kind === "number" || typeof t.number === "number" || typeof t.value === "number")
      return { kind: "number", value: Number(t.value !== undefined ? t.value : t.number) };
    return null;
  }
  function numeric(c) {
    var t = typedInfo(c), raw;
    if (t) return t.kind === "number" && isFinite(Number(t.value)) ? Number(t.value) : null;
    raw = cellRaw(c);
    if (typeof raw === "number") return isFinite(raw) ? raw : null;
    if (typeof raw !== "string" || raw.trim() === "" || /^0\d+$/.test(raw.trim())) return null;
    var n = Number(raw.trim());
    return isFinite(n) ? n : null;
  }
  function populated(c) {
    var t = typedInfo(c), raw;
    if (t) {
      if (t.kind === "blank" || t.kind === "error") return false;
      if (t.kind === "text") return String(t.value).trim() !== "";
      return t.kind === "number" ? isFinite(Number(t.value)) : true;
    }
    raw = cellRaw(c);
    if (raw === "" || raw === null || raw === undefined) return false;
    if (typeof raw === "number" || typeof raw === "boolean") return true;
    var text = String(raw).trim();
    return !!text && !/^#(DIV\/0!|N\/A$|NAME\?|NULL!|NUM!|REF!|VALUE!|SPILL!|CALC!|FIELD!|BLOCK!|CONNECT!|UNKNOWN!|BUSY!|GETTING_DATA|ERROR!)$/i.test(text);
  }
  function valueString(c) {
    var raw = cellRaw(c);
    if (raw === null || raw === undefined) return "";
    return String(raw).trim();
  }
  function looksDate(text) {
    var s = String(text || "").trim();
    if (!s) return false;
    return /^\d{4}[-/]\d{1,2}([-/]\d{1,2})?([ T]\d{1,2}:\d{2})?/.test(s) ||
      /^\d{1,2}[-/]\d{1,2}[-/]\d{4}$/.test(s);
  }

  function fieldType(ws, range, col) {
    var seen = { number: 0, date: 0, boolean: 0, text: 0 };
    var end = Math.min(range.r2, range.r1 + 60);
    for (var r = range.r1 + 1; r <= end; r += 1) {
      var c = cell(ws, r, col);
      if (!populated(c)) continue;
      var raw = cellRaw(c);
      if (numeric(c) !== null) seen.number += 1;
      else if (typeof raw === "boolean" || /^(true|false)$/i.test(String(raw))) seen.boolean += 1;
      else if (looksDate(raw)) seen.date += 1;
      else seen.text += 1;
    }
    if (seen.number) return "number";
    if (seen.date) return "date";
    if (seen.boolean) return "boolean";
    if (seen.text) return "text";
    return "empty";
  }

  function extractFields(ws, range) {
    if (!ws || !range) return [];
    var fields = [], totals = Object.create(null);
    for (var c = range.c1; c <= range.c2; c += 1) {
      var raw = valueString(cell(ws, range.r1, c));
      var name = raw || ("Column " + colName(c));
      totals[name] = (totals[name] || 0) + 1;
      fields.push({
        id: "col:" + c, col: c, name: name, rawName: raw,
        label: name, address: colName(c), type: fieldType(ws, range, c),
        blankHeader: !raw,
      });
    }
    fields.forEach(function (field) {
      field.duplicate = totals[field.name] > 1;
      field.displayName = field.name +
        (field.duplicate || field.blankHeader ? " (" + field.address + ")" : "");
    });
    return fields;
  }

  function findField(fields, ref) {
    if (!ref) return null;
    var id = typeof ref === "object" ? (ref.id || ref.field_id || ref.fieldId) : null;
    var name = typeof ref === "object" ? (ref.field || ref.name || ref.label) : String(ref);
    var i;
    if (id) {
      for (i = 0; i < fields.length; i += 1) if (fields[i].id === id) return fields[i];
    }
    if (name) {
      var matches = fields.filter(function (f) { return f.name === name || f.displayName === name; });
      if (matches.length === 1) return matches[0];
      for (i = 0; i < fields.length; i += 1) {
        if (fields[i].id === name || fields[i].label === name) return fields[i];
      }
    }
    return null;
  }

  function normalizeFieldRef(ref, area, fields) {
    if (!ref) return null;
    if (typeof ref === "string") ref = { field: ref };
    var out = {};
    Object.keys(ref).forEach(function (k) { out[k] = ref[k]; });
    out.fieldId = out.fieldId || out.field_id || out.id || "";
    out.field = out.field || out.name || out.label || "";
    out.area = area;
    if (fields) {
      var found = findField(fields, out.fieldId || out.field || out.label);
      if (!found && out.field) found = findField(fields, out.field);
      if (found) {
        out.fieldId = found.id;
        out.field = found.name;
        out.label = found.displayName || found.name;
      }
    }
    return out;
  }

  function normalizeDefinition(def, fields) {
    var d = def || {};
    var rows = Array.isArray(d.rows) ? d.rows : [];
    var cols = Array.isArray(d.cols) ? d.cols : (Array.isArray(d.columns) ? d.columns : []);
    var values = Array.isArray(d.values) ? d.values : [];
    var filters = Array.isArray(d.filters) ? d.filters :
      (d.filters && typeof d.filters === "object" ? [d.filters] :
        (d.filter && typeof d.filter === "object" ? (Array.isArray(d.filter) ? d.filter : [d.filter]) : []));
    return {
      rows: rows.map(function (r) { return normalizeFieldRef(r, "rows", fields); }).filter(Boolean),
      cols: cols.map(function (r) { return normalizeFieldRef(r, "cols", fields); }).filter(Boolean),
      values: values.map(function (v) {
        var ref = normalizeFieldRef(v, "values", fields) || {};
        var agg = String(ref.agg || ref.aggregation || "SUM").toUpperCase();
        if (agg === "AVERAGE" || agg === "MEAN") agg = "AVG";
        if (AGGS.indexOf(agg) < 0) agg = "SUM";
        return {
          fieldId: ref.fieldId || ref.id || "", field: ref.field || ref.name || "",
          label: ref.label || ref.field || ref.name || "",
          agg: agg, format: ref.format || ref.number_format || ref.numberFormat || "general",
          showAs: ref.showAs || ref.show_as || "none",
          dateGroup: ref.dateGroup || ref.date_group || "none",
        };
      }),
      filters: filters.map(function (f) {
        var ref = normalizeFieldRef(f, "filters", fields) || {};
        var values = f && f.values !== undefined ? f.values : (f && f.value !== undefined ? [f.value] : []);
        if (!Array.isArray(values)) values = String(values || "").split(",").map(function (x) { return x.trim(); }).filter(Boolean);
        return {
          fieldId: ref.fieldId || ref.id || "", field: ref.field || ref.name || "",
          label: ref.label || ref.field || ref.name || "",
          operator: String((f && (f.operator || f.op)) || "include").toLowerCase(),
          values: values.map(function (x) { return String(x); }),
        };
      }),
      sort: d.sort || d.sortBy || "key-asc",
      topN: Math.max(0, Math.min(MAX_SOURCE_ROWS, parseInt(d.topN || d.top_n || 0, 10) || 0)),
      dateGroup: d.dateGroup || d.date_group || "none",
      showSubtotals: d.showSubtotals !== undefined ? !!d.showSubtotals : (d.subtotals !== undefined ? !!d.subtotals : false),
      showRowTotals: d.showRowTotals !== undefined ? !!d.showRowTotals : true,
      showColTotals: d.showColTotals !== undefined ? !!d.showColTotals : true,
      showGrandTotal: d.showGrandTotal !== undefined ? !!d.showGrandTotal : true,
      name: d.name || "",
      id: d.id || d.pivot_id || "",
    };
  }

  function reconcile(oldDef, fields) {
    var old = normalizeDefinition(oldDef, null);
    var invalidated = [];
    function remap(list, area) {
      var out = [];
      (list || []).forEach(function (item) {
        var found = findField(fields, item.fieldId) || findField(fields, item.field);
        if (!found) {
          invalidated.push({
            area: area, fieldId: item.fieldId, label: item.label || item.field || item.fieldId || "",
            reason: "This field is no longer in the source range.",
          });
          return;
        }
        if (area === "values" && item.fieldId && found.id === item.fieldId &&
            item.field && found.name !== item.field) {
          invalidated.push({
            area: area, fieldId: item.fieldId, label: item.label || item.field,
            reason: "Header changed to " + found.name + ".",
          });
        }
        var next = {};
        Object.keys(item).forEach(function (k) { next[k] = item[k]; });
        next.fieldId = found.id;
        next.field = found.name;
        next.label = found.displayName || found.name;
        if ((area === "rows" || area === "cols") && !next.dateGroup) next.dateGroup = old.dateGroup || "none";
        out.push(next);
      });
      return out;
    }
    return {
      definition: {
        rows: remap(old.rows, "rows"), cols: remap(old.cols, "cols"),
        values: remap(old.values, "values"), filters: remap(old.filters, "filters"),
        sort: old.sort, topN: old.topN, dateGroup: old.dateGroup,
        showSubtotals: old.showSubtotals, showRowTotals: old.showRowTotals,
        showColTotals: old.showColTotals, showGrandTotal: old.showGrandTotal,
        name: old.name, id: old.id,
      },
      invalidated: invalidated,
    };
  }

  function walkCells(ws, fn) {
    if (!ws || !ws.data) return;
    Object.keys(ws.data).forEach(function (key) {
      var parts = key.split(",");
      if (parts.length !== 2) return;
      var r = parseInt(parts[0], 10), c = parseInt(parts[1], 10);
      if (isNaN(r) || isNaN(c)) return;
      fn(r, c, ws.data[key]);
    });
  }

  function tableBounds(table) {
    if (!table) return null;
    var r1 = table.start_row !== undefined ? table.start_row : table.startRow;
    var c1 = table.start_col !== undefined ? table.start_col : table.startCol;
    var r2 = table.end_row !== undefined ? table.end_row : table.endRow;
    var c2 = table.end_col !== undefined ? table.end_col : table.endCol;
    if (r1 === undefined || c1 === undefined || r2 === undefined || c2 === undefined) return null;
    return { r1: +r1, c1: +c1, r2: +r2, c2: +c2 };
  }

  function inferRange(ws, selection) {
    var sel = selection || (window.SheetAdvanced && window.SheetAdvanced.getSelection
      ? window.SheetAdvanced.getSelection() : null);
    if (sel && (sel.startRow === undefined || sel.startCol === undefined)) sel = null;
    if (ws && Array.isArray(ws.tables)) {
      for (var t = 0; t < ws.tables.length; t += 1) {
        var tb = tableBounds(ws.tables[t]);
        if (!tb) continue;
        if (!sel || (sel.startRow <= tb.r2 && sel.endRow >= tb.r1 &&
            sel.startCol <= tb.c2 && sel.endCol >= tb.c1)) {
          return { range: rangeA1(tb), bounds: tb, name: ws.tables[t].name || "", kind: "table" };
        }
      }
    }
    var occupied = {}, minR = Infinity, minC = Infinity, maxR = -1, maxC = -1, count = 0;
    walkCells(ws, function (r, c, data) {
      if (!populated(data)) return;
      occupied[r + "," + c] = true;
      count += 1;
      if (r < minR) minR = r;
      if (c < minC) minC = c;
      if (r > maxR) maxR = r;
      if (c > maxC) maxC = c;
    });
    if (count && sel && count <= 20000) {
      var seeds = [];
      if (occupied[sel.startRow + "," + sel.startCol]) seeds.push([sel.startRow, sel.startCol]);
      if (occupied[sel.endRow + "," + sel.endCol]) seeds.push([sel.endRow, sel.endCol]);
      if (seeds.length) {
        var seen = {}, queue = seeds.slice(), cr1 = Infinity, cc1 = Infinity, cr2 = -1, cc2 = -1;
        while (queue.length) {
          var pair = queue.shift(), key = pair[0] + "," + pair[1];
          if (seen[key] || !occupied[key]) continue;
          seen[key] = true;
          if (pair[0] < cr1) cr1 = pair[0];
          if (pair[1] < cc1) cc1 = pair[1];
          if (pair[0] > cr2) cr2 = pair[0];
          if (pair[1] > cc2) cc2 = pair[1];
          for (var dr = -1; dr <= 1; dr += 1) {
            for (var dc = -1; dc <= 1; dc += 1) {
              if (dr || dc) queue.push([pair[0] + dr, pair[1] + dc]);
            }
          }
        }
        var bounds = { r1: cr1, c1: cc1, r2: cr2, c2: cc2 };
        return { range: rangeA1(bounds), bounds: bounds, name: "", kind: "region" };
      }
    }
    if (count) {
      var box = { r1: minR, c1: minC, r2: maxR, c2: maxC };
      return { range: rangeA1(box), bounds: box, name: "", kind: "region" };
    }
    if (sel && !(sel.startRow === sel.endRow && sel.startCol === sel.endCol)) {
      var selBox = {
        r1: Math.min(sel.startRow, sel.endRow), c1: Math.min(sel.startCol, sel.endCol),
        r2: Math.max(sel.startRow, sel.endRow), c2: Math.max(sel.startCol, sel.endCol),
      };
      return { range: rangeA1(selBox), bounds: selBox, name: "", kind: "selection" };
    }
    return { range: "A1:C10", bounds: parseRange("A1:C10"), name: "", kind: "fallback" };
  }

  function groupedValue(text, mode) {
    if (!mode || mode === "none") return text;
    var s = String(text || "");
    var m = /^(\d{4})[-/](\d{1,2})(?:[-/](\d{1,2}))?/.exec(s);
    if (!m) return s;
    var year = m[1], month = parseInt(m[2], 10), day = m[3] ? parseInt(m[3], 10) : 1;
    if (month < 1 || month > 12) return s;
    if (mode === "year") return year;
    if (mode === "quarter") return year + " Q" + Math.floor((month - 1) / 3 + 1);
    if (mode === "month") return year + "-" + (month < 10 ? "0" : "") + month;
    if (mode === "day") return year + "-" + (month < 10 ? "0" : "") + month + "-" + (day < 10 ? "0" : "") + day;
    return s;
  }

  function filterTest(c, filter) {
    var op = filter.operator || "include";
    var raw = valueString(c);
    var num = numeric(c);
    var vals = filter.values || [];
    if (!vals.length && op !== "blank" && op !== "not_blank" && op !== "between") return true;
    var has = function (v) { return vals.indexOf(String(v)) >= 0; };
    if (op === "blank") return raw === "";
    if (op === "not_blank") return raw !== "";
    if (op === "include" || op === "in" || op === "equals" || op === "eq") return has(raw);
    if (op === "exclude" || op === "not_in" || op === "not_equals" || op === "ne") return !has(raw);
    if (op === "contains") return vals.some(function (v) { return raw.toLowerCase().indexOf(String(v).toLowerCase()) >= 0; });
    if (op === "not_contains") return !vals.some(function (v) { return raw.toLowerCase().indexOf(String(v).toLowerCase()) >= 0; });
    if (op === "gt" || op === "gte" || op === "lt" || op === "lte" || op === "between") {
      var target = vals.length ? vals[0] : filter.value;
      var tn = Number(target), cn = num;
      if (cn === null || isNaN(tn)) {
        if (raw === "") return false;
        if (op === "gt") return raw > String(target);
        if (op === "gte") return raw >= String(target);
        if (op === "lt") return raw < String(target);
        if (op === "lte") return raw <= String(target);
        return raw >= String(target) && raw <= String(vals[1] || target);
      }
      if (op === "gt") return cn > tn;
      if (op === "gte") return cn >= tn;
      if (op === "lt") return cn < tn;
      if (op === "lte") return cn <= tn;
      var high = Number(vals.length > 1 ? vals[1] : target);
      return cn >= tn && cn <= high;
    }
    return true;
  }

  window.SheetPivotFields = {
    MAX_SOURCE_ROWS: MAX_SOURCE_ROWS,
    MAX_MATRIX_CELLS: MAX_MATRIX_CELLS,
    WARN_MATRIX_CELLS: WARN_MATRIX_CELLS,
    PAGE_ROWS: PAGE_ROWS,
    PAGE_COLS: PAGE_COLS,
    AGGS: AGGS,
    colName: colName,
    parseRef: parseRef,
    parseRange: parseRange,
    rangeA1: rangeA1,
    cell: cell,
    cellRaw: cellRaw,
    typedInfo: typedInfo,
    numeric: numeric,
    populated: populated,
    valueString: valueString,
    extractFields: extractFields,
    findField: findField,
    normalizeDefinition: normalizeDefinition,
    reconcile: reconcile,
    inferRange: inferRange,
    groupedValue: groupedValue,
    filterTest: filterTest,
  };
})();
