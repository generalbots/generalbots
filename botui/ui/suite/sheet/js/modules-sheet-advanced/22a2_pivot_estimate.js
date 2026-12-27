"use strict";

/*
 * #4215 — shape/size estimate before allocation, source preview table and
 * source fingerprint for stale saved pivots. Kept separate from the field
 * model so each client module stays readable.
 */
(function () {
  var F = window.SheetPivotFields;

  function t(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    else if (window.SheetI18n && typeof window.SheetI18n.t === "function") text = window.SheetI18n.t(key, fallback, params);
    if (params && typeof params === "object" && text === fallback) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function estimate(ws, range, definition, fields) {
    var def = definition || {};
    var rowFields = (def.rows || []).map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field);
      return found ? { id: found.id, col: found.col, dateGroup: ref.dateGroup || def.dateGroup || "none" } : null;
    }).filter(Boolean);
    var colFields = (def.cols || []).map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field);
      return found ? { id: found.id, col: found.col, dateGroup: ref.dateGroup || def.dateGroup || "none" } : null;
    }).filter(Boolean);
    var filters = (def.filters || []).map(function (ref) {
      var found = F.findField(fields, ref.fieldId || ref.field);
      return found ? Object.assign({}, ref, { _col: found.col }) : null;
    }).filter(Boolean);
    var measures = Math.max(1, (def.values || []).length);
    var rowSet = Object.create(null), colSet = Object.create(null), rowCount = 0, colCount = 0, sourceRows = 0, scanned = 0, filteredOut = 0;
    if (!range || range.r2 <= range.r1) {
      return {
        ok: true, sourceRows: 0, scanned: 0, filteredOut: 0, rowCount: 0, colCount: 0,
        measures: measures, possibleCells: 0, level: "ok", message: "",
      };
    }
    for (var r = range.r1 + 1; r <= range.r2 && scanned < F.MAX_SOURCE_ROWS; r += 1) {
      scanned += 1;
      var keep = true;
      for (var f = 0; f < filters.length; f += 1) {
        if (!F.filterTest(F.cell(ws, r, filters[f]._col), filters[f])) { keep = false; break; }
      }
      if (!keep) { filteredOut += 1; continue; }
      sourceRows += 1;
      var rk = rowFields.length ? rowFields.map(function (field) {
        return F.itemKey(F.cell(ws, r, field.col), field.dateGroup);
      }).join("\u0000") : "";
      var ck = colFields.length ? colFields.map(function (field) {
        return F.itemKey(F.cell(ws, r, field.col), field.dateGroup);
      }).join("\u0000") : "";
      if (!rowSet[rk]) { rowSet[rk] = true; rowCount += 1; }
      if (!colSet[ck]) { colSet[ck] = true; colCount += 1; }
    }
    rowCount = Math.max(rowCount, rowFields.length ? 0 : 1);
    colCount = Math.max(colCount, colFields.length ? 0 : 1);
    var possible = rowCount * colCount * measures;
    var level = "ok", message = "";
    if (scanned >= F.MAX_SOURCE_ROWS && range.r2 - range.r1 > F.MAX_SOURCE_ROWS) {
      level = "block";
      message = t("pivot-estimate-max-rows",
        "Source has more than {max} rows. Narrow the source range or add a filter.", { max: F.MAX_SOURCE_ROWS });
    } else if (possible > F.MAX_MATRIX_CELLS) {
      level = "block";
      message = t("pivot-estimate-blocked-cells",
        "This layout can create about {cells} cells. Narrow the source range, add filters, or move a field out of Columns.",
        { cells: possible.toLocaleString() });
    } else if (possible > F.WARN_MATRIX_CELLS) {
      level = "warn";
      message = t("pivot-estimate-warn-cells",
        "This layout can create about {cells} cells. Preview is paged and only occupied cells are kept; consider narrowing the request.",
        { cells: possible.toLocaleString() });
    }
    return {
      ok: level !== "block", sourceRows: sourceRows, scanned: scanned, filteredOut: filteredOut,
      rowCount: rowCount, colCount: colCount, measures: measures, possibleCells: possible,
      level: level, message: message,
    };
  }

  function itemInfo(c) {
    var t = F.typedInfo ? F.typedInfo(c) : null;
    if (t) {
      if (t.kind === "blank") return { kind: "blank", value: "" };
      if (t.kind === "text") return { kind: "text", value: String(t.value) };
      if (t.kind === "number") return isFinite(Number(t.value)) ? { kind: "number", value: Number(t.value) } : { kind: "error", value: "#NUM!" };
      if (t.kind === "boolean") return { kind: "boolean", value: !!t.value };
      if (t.kind === "error") return { kind: "error", value: String(t.value) };
    }
    if (c === null || c === undefined) return { kind: "blank", value: "" };
    var raw = F.cellRaw(c);
    if (raw === null || raw === undefined) return { kind: "blank", value: "" };
    var s = String(raw), trimmed = s.trim();
    if (trimmed === "") return { kind: "text", value: s };
    if (/^0\d+$/.test(trimmed)) return { kind: "text", value: s };
    var n = Number(trimmed);
    if (isFinite(n)) return { kind: "number", value: n };
    if (/^(true|false)$/i.test(trimmed)) return { kind: "boolean", value: trimmed.toLowerCase() === "true" };
    if (/^#(DIV\/0!|N\/A$|NAME\?|NULL!|NUM!|REF!|VALUE!|SPILL!|CALC!|FIELD!|BLOCK!|CONNECT!|UNKNOWN!|BUSY!|GETTING_DATA|ERROR!)$/i.test(trimmed)) {
      return { kind: "error", value: trimmed.toUpperCase() };
    }
    return { kind: "text", value: s };
  }
  function rawKey(c) {
    var info = itemInfo(c);
    return JSON.stringify([info.kind, info.value]);
  }
  function itemKey(c, dateGroup) {
    var info = itemInfo(c), label = info.kind === "blank" ? "" : String(info.value);
    var grouped = F.groupedValue(label, dateGroup);
    var kind = dateGroup && dateGroup !== "none" && grouped !== label ? "text" : info.kind;
    return JSON.stringify([kind, grouped]);
  }
  function decodeKeyPart(part) {
    if (part === "") return "(blank)";
    if (part.charAt(0) === "[") {
      try {
        var info = JSON.parse(part);
        if (Array.isArray(info) && info.length >= 2) {
          if (info[0] === "blank") return "(blank)";
          if (info[0] === "boolean") return info[1] ? "TRUE" : "FALSE";
          return String(info[1] === null || info[1] === undefined ? "" : info[1]);
        }
      } catch (_) {}
    }
    return part;
  }
  function displayKey(key) {
    if (key === "" || key === null || key === undefined) return "(blank)";
    return String(key).split("\u0000").map(function (part) {
      var text = decodeKeyPart(part);
      return text === "" ? "(blank)" : text;
    }).join(" / ");
  }

  function sourcePreview(ws, range, limit) {
    if (!ws || !range) return { rows: [], fields: [] };
    var fields = F.extractFields(ws, range);
    var maxRows = limit === undefined || limit === null ? 5 : Math.max(0, Math.floor(limit) || 0);
    var out = [], c2 = Math.min(range.c2, range.c1 + 63);
    for (var r = range.r1; r <= Math.min(range.r2, range.r1 + maxRows); r += 1) {
      var row = [];
      for (var c = range.c1; c <= c2; c += 1) row.push(F.valueString(F.cell(ws, r, c)));
      out.push(row);
    }
    return { rows: out, fields: fields };
  }

  function fingerprint(ws, range) {
    if (!ws || !range) return "";
    var parts = [range.r1 + "," + range.c1 + "," + range.r2 + "," + range.c2];
    var data = ws.data || {};
    Object.keys(data).sort().forEach(function (key) {
      var pair = key.split(",");
      if (pair.length !== 2) return;
      var r = parseInt(pair[0], 10), c = parseInt(pair[1], 10);
      if (isNaN(r) || isNaN(c) || r < range.r1 || r > range.r2 || c < range.c1 || c > range.c2) return;
      parts.push(key + "=" + rawKey(data[key]));
    });
    var text = parts.join("\u001f"), hash = 2166136261;
    for (var i = 0; i < text.length; i += 1) {
      hash ^= text.charCodeAt(i);
      hash = (hash * 16777619) >>> 0;
    }
    return text.length + ":" + hash.toString(16);
  }

  F.itemInfo = itemInfo;
  F.itemKey = itemKey;
  F.rawKey = rawKey;
  F.estimate = estimate;
  F.displayKey = displayKey;
  F.sourcePreview = sourcePreview;
  F.fingerprint = fingerprint;
})();
