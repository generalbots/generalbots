"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var OPS = (NS.ops = NS.ops || {});
  var PAD_CLASSES = ["docs-tbl-pad-compact", "", "docs-tbl-pad-relaxed"];
  var VALIGN_CLASSES = ["docs-cell-valign-top", "docs-cell-valign-middle", "docs-cell-valign-bottom"];
  function say(key, fallback) { NS.status(NS.tr(key, fallback)); }
  function current() { return NS.cellFromSelection(); }
  function commit(model) {
    return !model ? false : typeof NS.commitModel === "function" ? !!NS.commitModel(model) : !!NS.replaceTable(model.table, NS.modelToTable(model));
  }
  function cloneCommit(table, mutate) {
    if (!table) return false;
    if (typeof NS.commitTable === "function") return !!NS.commitTable(table, function () { mutate(table); });
    var clone = table.cloneNode(true);
    mutate(clone);
    return !!NS.replaceTable(table, clone);
  }
  function classAttr(ref) { var found = null; for (var i = 0; i < ref.attrs.length; i++) if (ref.attrs[i][0] === "class") found = ref.attrs[i]; if (!found) { found = ["class", ""]; ref.attrs.push(found); } return found; }
  function refClass(ref, name, force) {
    var pair = classAttr(ref), raw = String(pair[1] || ""), list = raw.split(/\s+/).filter(function (c) { return c && c !== name; });
    var want = force === undefined ? raw.split(/\s+/).indexOf(name) < 0 : !!force;
    if (want) list.push(name);
    pair[1] = list.join(" ");
    if (!pair[1]) ref.attrs.splice(ref.attrs.indexOf(pair), 1);
    return want;
  }
  function styleAttr(ref) { var found = null; for (var i = 0; i < ref.attrs.length; i++) if (ref.attrs[i][0] === "style") found = ref.attrs[i]; if (!found) { found = ["style", ""]; ref.attrs.push(found); } return found; }
  function stripStyleDeclarations(onNode, shouldRemove) {
    if (!onNode || !onNode.getAttribute) return;
    var raw = onNode.getAttribute("style");
    if (!raw) return;
    var kept = raw.split(";").map(function (decl) { return decl.trim(); }).filter(function (decl) {
      var separator = decl.indexOf(":");
      if (!decl) return false;
      return separator < 0 || !shouldRemove(decl.slice(0, separator).trim().toLowerCase(), String(onNode.tagName || "").toLowerCase());
    });
    if (kept.length) onNode.setAttribute("style", kept.join(";")); else onNode.removeAttribute("style");
  }
  function ownNodes(table, selector) {
    return !table || !table.querySelectorAll ? [] : Array.prototype.filter.call(table.querySelectorAll(selector), function (node) { return NS.closestEl(node, "table") === table; });
  }
  function stripInlineDesignProps(table, kind) {
    if (!table) return;
    var borders = /^(border|border-(top|right|bottom|left|width|style|color)|border-(top|right|bottom|left)-(width|style|color))$/;
    var backgrounds = /^(background|background-color|background-image)$/;
    [table].concat(ownNodes(table, "thead,tbody,tfoot,tr,th,td")).forEach(function (node) {
      stripStyleDeclarations(node, function (prop, tag) {
        if (kind === "border") return borders.test(prop);
        if (kind === "banded") return backgrounds.test(prop);
        if (kind === "full") return borders.test(prop) || backgrounds.test(prop) || (tag === "th" && prop === "color");
        return false;
      });
      if ((kind === "banded" || kind === "full") && node.getAttribute && node.getAttribute("bgcolor") !== null) {
        node.removeAttribute("bgcolor");
      }
      if ((kind === "banded" || kind === "full") && node.getAttribute && node.getAttribute("background") !== null) {
        node.removeAttribute("background");
      }
    });
  }
  function stripRefBackground(ref) {
    var pair = null, at = -1;
    for (var i = 0; i < ref.attrs.length; i++) if (ref.attrs[i][0] === "style") { pair = ref.attrs[i]; at = i; break; }
    if (!pair) return;
    pair[1] = String(pair[1] || "").split(";").map(function (decl) { return decl.trim(); }).filter(function (decl) { return decl && !/^(background|background-color|background-image)\s*:/i.test(decl); }).join(";");
    if (!pair[1]) ref.attrs.splice(at, 1);
  }
  function setWidth(ref, px) {
    var pair = styleAttr(ref), decls = String(pair[1] || "").split(";").map(function (d) { return d.trim(); }).filter(function (d) { return d && !/^width\s*:/i.test(d); });
    if (px > 0) decls.push("width:" + Math.round(px) + "px");
    pair[1] = decls.join(";");
    if (!pair[1]) ref.attrs.splice(ref.attrs.indexOf(pair), 1);
  }
  function refsForSelection() {
    var cur = current();
    if (!cur) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return null; }
    var indexes = NS.selectedCells(cur.table).map(function (cell) { return NS.ownCells(cur.table).indexOf(cell); });
    if (indexes.indexOf(cur.ref._idx) < 0) indexes.push(cur.ref._idx);
    return { model: cur.model, cur: cur, indexes: indexes };
  }
  function setStyleProp(node, prop, value) {
    if (!node || !node.getAttribute) return;
    var target = String(prop).toLowerCase(), decls = String(node.getAttribute("style") || "").split(";").map(function (d) { return d.trim(); }).filter(function (d) {
      var i = d.indexOf(":");
      return d && (i < 0 || d.slice(0, i).trim().toLowerCase() !== target);
    });
    if (value != null && String(value) !== "") decls.push(target + ":" + value);
    if (decls.length) node.setAttribute("style", decls.join(";")); else node.removeAttribute("style");
  }
  function stripWidths(table) {
    stripStyleDeclarations(table, function (prop) { return /^(width|min-width|max-width|table-layout)$/.test(prop); });
    if (table.getAttribute("width") !== null) table.removeAttribute("width");
    var nodes = ownNodes(table, "colgroup,col");
    NS.ownCells(table).forEach(function (cell) { nodes.push(cell); });
    nodes.forEach(function (node) {
      stripStyleDeclarations(node, function (prop) { return /^(width|min-width|max-width)$/.test(prop); });
      if (node.getAttribute("width") !== null) node.removeAttribute("width");
    });
  }
  function tableWidthValue(table) {
    var match = /(?:^|;)\s*width\s*:\s*([^;]+)/i.exec(table.getAttribute("style") || "");
    if (match) return match[1].trim();
    var raw = String(table.getAttribute("width") || "").trim();
    return /^\d+(?:\.\d+)?$/.test(raw) ? raw + "px" : raw;
  }
  function percentWidth(span, cols) { return String(Math.round((span * 100 / Math.max(1, cols)) * 10000) / 10000) + "%"; }
  function distributeColumns(table, model) {
    var cols = Math.max(1, model.cols || 1), covered = 0;
    var colEls = ownNodes(table, "col");
    if (colEls.length) {
      colEls.forEach(function (col) {
        if (covered >= cols) return;
        var span = parseInt(col.getAttribute("span"), 10) || 1, use = Math.min(span, cols - covered);
        setStyleProp(col, "width", percentWidth(use, cols));
        covered += use;
      });
      return;
    }
    var seen = [], cells = NS.ownCells(table);
    model.placements.forEach(function (p) {
      if (seen.indexOf(p.ref) >= 0) return;
      seen.push(p.ref);
      var cell = p.ref.el || cells[p.ref._idx];
      if (cell) setStyleProp(cell, "width", percentWidth(Math.max(1, p.ref.colSpan || 1), cols));
    });
  }
  function applyFitPolicy(table, model, fit, px) {
    ["contents", "page", "fixed", "distribute"].forEach(function (name) { NS.toggleClass(table, "docs-tbl-fit-" + name, name === fit); });
    table.setAttribute("data-docs-tbl-fit", fit);
    if (fit === "contents" || fit === "page") {
      stripWidths(table);
      if (fit === "page") setStyleProp(table, "width", "100%");
      setStyleProp(table, "table-layout", "auto");
    } else if (fit === "fixed") {
      var hadStyle = /(?:^|;)\s*width\s*:/i.test(table.getAttribute("style") || ""), oldWidth = tableWidthValue(table);
      if (table.getAttribute("width") !== null) table.removeAttribute("width");
      if (px > 0) setStyleProp(table, "width", Math.round(px) + "px");
      else if (!hadStyle) setStyleProp(table, "width", oldWidth || "600px");
      setStyleProp(table, "table-layout", "fixed");
    } else if (fit === "distribute") {
      var hadStyle = /(?:^|;)\s*width\s*:/i.test(table.getAttribute("style") || ""), width = tableWidthValue(table);
      if (table.getAttribute("width") !== null) table.removeAttribute("width");
      if (px > 0) setStyleProp(table, "width", Math.round(px) + "px");
      else if (!hadStyle) setStyleProp(table, "width", width || "100%");
      setStyleProp(table, "table-layout", "fixed");
      distributeColumns(table, model);
    }
  }
  function applyColGroupWidth(table, gridCol, px) {
    var colEls = ownNodes(table, "col"), covered = 0, text = px > 0 ? Math.round(px) + "px" : "";
    for (var i = 0; i < colEls.length; i++) {
      var col = colEls[i], span = parseInt(col.getAttribute("span"), 10) || 1;
      if (gridCol >= covered && gridCol < covered + span) {
        if (span === 1) {
          setStyleProp(col, "width", text);
          if (px > 0 && col.getAttribute("width") !== null) col.setAttribute("width", String(Math.round(px)));
          else if (px <= 0) col.removeAttribute("width");
        }
        return;
      }
      covered += span;
    }
  }
  function plainText(html) {
    return String(html || "").replace(/<[^>]*>/g, "").replace(/&nbsp;/gi, " ").replace(/&amp;/gi, "&")
      .replace(/&lt;/gi, "<").replace(/&gt;/gi, ">").replace(/&#39;/gi, "'").replace(/&quot;/gi, '"').trim();
  }
  function parseNumberText(text) {
    var raw = String(text || "").replace(/[\s\u00a0]/g, ""), negative = false;
    if (/^\(.*\)$/.test(raw)) { negative = true; raw = raw.slice(1, -1); }
    var currency = "(?:R\\$|US\\$|[$€£¥₹]|USD|EUR|BRL|GBP|JPY)", sign = "";
    var lead = new RegExp("^([+-]?)" + currency + "?([+-]?)", "i").exec(raw);
    if (lead) { sign = lead[1] || lead[2] || ""; raw = raw.slice(lead[0].length); }
    raw = raw.replace(new RegExp(currency + "([+-]?)$", "i"), function (all, tail) { if (tail && !sign) sign = tail; return ""; }).replace(/%$/, "");
    if (/^[+-]/.test(raw)) { if (!sign) sign = raw.charAt(0); raw = raw.slice(1); }
    if (!raw || !/\d/.test(raw)) return null;
    var comma = raw.lastIndexOf(","), dot = raw.lastIndexOf(".");
    if (comma >= 0 && dot >= 0) raw = comma > dot ? raw.replace(/\./g, "").replace(",", ".") : raw.replace(/,/g, "");
    else if (comma >= 0) { var parts = raw.split(","); raw = parts.length === 2 && parts[1].length !== 3 ? parts[0] + "." + parts[1] : raw.replace(/,/g, ""); }
    else if ((raw.match(/\./g) || []).length > 1) raw = raw.replace(/\./g, "");
    if (!/^(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(raw)) return null;
    var value = Number((sign === "-" ? "-" : "") + raw);
    if (negative) value = -value;
    return isFinite(value) ? value : null;
  }
  function parseDateText(text) {
    var raw = String(text || "").trim();
    if (!raw) return null;
    function stamp(y, m, d, h, mi, sec) {
      if (m < 1 || m > 12 || d < 1 || d > 31 || h < 0 || h > 23 || mi < 0 || mi > 59 || sec < 0 || sec > 59) return null;
      var t = Date.UTC(y, m - 1, d, h || 0, mi || 0, sec || 0), dt = new Date(t);
      return dt.getUTCFullYear() === y && dt.getUTCMonth() === m - 1 && dt.getUTCDate() === d ? t : null;
    }
    var iso = /^(\d{4})-(\d{1,2})-(\d{1,2})(?:[ T](\d{1,2}):(\d{2})(?::(\d{2}))?)?$/.exec(raw);
    if (iso) return stamp(+iso[1], +iso[2], +iso[3], +(iso[4] || 0), +(iso[5] || 0), +(iso[6] || 0));
    var dmy = /^(\d{1,2})[\/.\-](\d{1,2})[\/.\-](\d{2,4})$/.exec(raw);
    if (dmy) {
      var first = +dmy[1], second = +dmy[2], year = +dmy[3];
      if (year < 100) year += 2000;
      return stamp(year, first > 12 ? second : first, first > 12 ? first : second, 0, 0, 0);
    }
    var parsed = Date.parse(raw);
    return isNaN(parsed) ? null : parsed;
  }
  function textCompare(a, b, locale, opts) {
    try {
      return String(a).localeCompare(String(b), locale || undefined, { sensitivity: opts && opts.sensitivity ? opts.sensitivity : "base", numeric: !!(opts && opts.numeric) });
    } catch (error) {
      var left = String(a).toLowerCase(), right = String(b).toLowerCase();
      return left < right ? -1 : (left > right ? 1 : 0);
    }
  }
  function resolveSortType(requested, values) {
    var name = String(requested || "auto").toLowerCase();
    if (/date|time/.test(name)) return "date";
    if (/num|int|float|money|currency/.test(name)) return "numeric";
    if (/text|string|locale|alpha/.test(name)) return "text";
    var filled = values.filter(function (value) { return value !== ""; });
    if (filled.length) {
      if (filled.every(function (value) { return parseNumberText(value) !== null; })) return "numeric";
      if (filled.every(function (value) { return parseDateText(value) !== null; })) return "date";
    }
    return "text";
  }
  function compareSortValues(a, b, type, desc, locale, opts) {
    if (a === "" || b === "") return a === b ? 0 : (a === "" ? 1 : -1);
    var cmp = 0;
    if (type === "numeric") {
      var na = parseNumberText(a), nb = parseNumberText(b);
      cmp = na !== null && nb !== null ? na - nb : (na !== null ? -1 : (nb !== null ? 1 : textCompare(a, b, locale, opts)));
    } else if (type === "date") {
      var da = parseDateText(a), db = parseDateText(b);
      cmp = da !== null && db !== null ? da - db : (da !== null ? -1 : (db !== null ? 1 : textCompare(a, b, locale, opts)));
    } else cmp = textCompare(a, b, locale, opts);
    return desc ? -cmp : cmp;
  }
  OPS.toggleBanded = function () {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var design = NS.resolveDesign(table);
    return cloneCommit(table, function (clone) {
      stripInlineDesignProps(clone, "banded");
      NS.setDesignState(clone, { banded: !design.banded });
    });
  };
  OPS.toggleBorders = function () {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var design = NS.resolveDesign(table);
    return cloneCommit(table, function (clone) {
      stripInlineDesignProps(clone, "border");
      if (!design.borders && NS.clearDesignOverrides) NS.clearDesignOverrides(clone, false);
      NS.setDesignState(clone, { borders: !design.borders });
    });
  };
  OPS.toggleShading = function () {
    var sel = refsForSelection();
    if (!sel) return false;
    sel.model.placements.forEach(function (p) {
      if (sel.indexes.indexOf(p.ref._idx) >= 0) {
        stripRefBackground(p.ref);
        refClass(p.ref, "docs-cell-shade");
      }
    });
    return commit(sel.model);
  };
  OPS.cellPadding = function (delta) {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var currentName = PAD_CLASSES.filter(function (name) {
      return name && (table.getAttribute("class") || "").split(/\s+/).indexOf(name) >= 0;
    })[0] || "";
    var index = PAD_CLASSES.indexOf(currentName);
    var next = PAD_CLASSES[Math.max(0, Math.min(PAD_CLASSES.length - 1, index + delta))];
    return cloneCommit(table, function (clone) {
      PAD_CLASSES.forEach(function (name) { if (name) NS.toggleClass(clone, name, false); });
      if (next) NS.toggleClass(clone, next, true);
    });
  };
  OPS.vAlign = function (value) {
    var sel = refsForSelection();
    if (!sel) return false;
    var wanted = "docs-cell-valign-" + value;
    if (VALIGN_CLASSES.indexOf(wanted) < 0) return false;
    sel.model.placements.forEach(function (p) {
      if (sel.indexes.indexOf(p.ref._idx) < 0) return;
      VALIGN_CLASSES.forEach(function (name) { refClass(p.ref, name, name === wanted); });
    });
    return commit(sel.model);
  };
  OPS.setColumnWidth = function (px) {
    var sel = refsForSelection();
    if (!sel) return false;
    var col = sel.cur.col, table = sel.model.table;
    sel.model.placements.forEach(function (p) {
      if (p.col === col) setWidth(p.ref, px);
    });
    var applied = false;
    if (typeof NS.commitTable === "function") {
      applied = !!NS.commitTable(table, function () {
        applyColGroupWidth(table, col, px);
        return NS.applyModel(sel.model);
      });
    } else {
      applied = commit(sel.model);
    }
    if (applied) say("docs-tables-width-applied", "Column width applied");
    return applied;
  };
  OPS.autofit = function (mode, value) {
    var sel = refsForSelection();
    if (!sel) return false;
    var opts = mode && typeof mode === "object" ? mode : { mode: mode, width: value };
    var aliases = {
      contents: "contents", content: "contents", "fit-contents": "contents", "fit-to-contents": "contents", auto: "contents",
      page: "page", "fit-page": "page", "fit-to-page": "page", full: "page", window: "page",
      fixed: "fixed", "fixed-width": "fixed", width: "fixed",
      distribute: "distribute", "distribute-columns": "distribute", distribute_columns: "distribute", equal: "distribute",
    };
    var raw = opts.mode == null ? "contents" : String(opts.mode).toLowerCase();
    var fit = aliases[raw] || "contents";
    var px = Number(opts.width != null ? opts.width : value);
    var table = sel.model.table;
    if (typeof NS.commitTable !== "function") return false;
    var applied = !!NS.commitTable(table, function () { applyFitPolicy(table, sel.model, fit, px); });
    if (applied) say("docs-tables-fit-applied", "Table width updated");
    return applied;
  };
  OPS.setTableWidthPolicy = OPS.autofit;
  OPS.applyStyle = function (name) {
    var table = NS.activeTable();
    if (!table) return false;
    var key = String(name || "").replace(/^docs-tbl-style-/, "");
    if (!NS.STYLE_PRESETS || !NS.STYLE_PRESETS[key]) return false;
    var applied = cloneCommit(table, function (clone) {
      if (NS.clearDesignOverrides) NS.clearDesignOverrides(clone, true);
      stripInlineDesignProps(clone, "full");
      ownNodes(clone, "td,th").forEach(function (cell) {
        NS.toggleClass(cell, "docs-cell-shade", false);
      });
      NS.setDesignState(clone, { style: key });
    });
    if (applied) {
      if (window.DocsTablesUI && typeof window.DocsTablesUI.rememberStyle === "function") {
        window.DocsTablesUI.rememberStyle(key);
      }
      say("docs-tables-style-applied", "Table style applied");
    }
    return applied;
  };
  function refSetStyleProp(ref, prop, value) {
    if (!ref) return;
    var pair = null, at = -1;
    for (var i = 0; i < ref.attrs.length; i++) if (ref.attrs[i][0] === "style") { pair = ref.attrs[i]; at = i; break; }
    if (!pair) {
      if (value == null || String(value) === "") return;
      pair = ["style", ""];
      ref.attrs.push(pair);
    }
    var target = String(prop).toLowerCase();
    var decls = String(pair[1] || "").split(";").map(function (d) { return d.trim(); }).filter(function (d) {
      var idx = d.indexOf(":");
      return d && (idx < 0 || d.slice(0, idx).trim().toLowerCase() !== target);
    });
    if (value != null && String(value) !== "") decls.push(target + ":" + value);
    pair[1] = decls.join(";");
    if (!pair[1]) ref.attrs.splice(ref.attrs.indexOf(pair), 1);
  }
  function setTableStyleVar(table, name, value) {
    if (!table || !table.getAttribute) return;
    // Operate directly on the table's style attribute.
    var raw = String(table.getAttribute("style") || "");
    var decls = raw.split(";").map(function (d) { return d.trim(); }).filter(function (d) {
      var idx = d.indexOf(":");
      return d && (idx < 0 || d.slice(0, idx).trim() !== name);
    });
    if (value != null && String(value) !== "") decls.push(name + ":" + value);
    if (decls.length) table.setAttribute("style", decls.join(";"));
    else table.removeAttribute("style");
  }
  OPS.clearFormatting = function () {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var applied = cloneCommit(table, function (clone) {
      stripInlineDesignProps(clone, "full");
      (NS.STYLE_CLASSES || []).forEach(function (name) { NS.toggleClass(clone, name, false); });
      ["docs-tbl-banded", "docs-tbl-noborders", "docs-tbl-borders", "docs-tbl-pad-compact", "docs-tbl-pad-relaxed"].forEach(function (name) {
        NS.toggleClass(clone, name, false);
      });
      ["data-docs-tbl-style", "data-docs-tbl-borders", "data-docs-tbl-banded", "data-docs-tbl-total-row", "data-docs-tbl-first-col", "data-docs-tbl-last-col", "data-docs-tbl-col-banded", "data-docs-tbl-line-color", "data-docs-tbl-line-width", "data-docs-tbl-line-style", "data-docs-tbl-edges"].forEach(function (attr) {
        clone.removeAttribute(attr);
      });
      var rawStyle = String(clone.getAttribute("style") || "");
      var kept = rawStyle.split(";").map(function (d) { return d.trim(); }).filter(function (d) { return d && !/^--gb-dtbl-/.test(d); });
      if (kept.length) clone.setAttribute("style", kept.join(";")); else clone.removeAttribute("style");
      ownNodes(clone, "td,th").forEach(function (cell) {
        ["docs-cell-shade", "docs-cell-valign-top", "docs-cell-valign-middle", "docs-cell-valign-bottom"].forEach(function (name) { NS.toggleClass(cell, name, false); });
        stripStyleDeclarations(cell, function (prop) {
          return /^(background|background-color|color|border|border-(top|right|bottom|left)(-(width|style|color))?|vertical-align|padding|padding-(top|right|bottom|left))$/.test(prop);
        });
      });
      NS.setDesignState(clone, { style: "plain", borders: false, banded: false });
    });
    if (applied) say("docs-tables-formatting-cleared", "Table formatting cleared");
    return applied;
  };
  OPS.setCellFill = function (color) {
    var sel = refsForSelection();
    if (!sel) return false;
    var value = color == null ? "" : String(color).trim();
    if (/^(none|transparent)$/i.test(value)) value = "";
    sel.model.placements.forEach(function (p) {
      if (sel.indexes.indexOf(p.ref._idx) < 0) return;
      refClass(p.ref, "docs-cell-shade", false);
      refSetStyleProp(p.ref, "background-color", value);
    });
    var applied = commit(sel.model);
    if (applied) say("docs-tables-fill-applied", value ? "Cell fill applied" : "Cell fill cleared");
    return applied;
  };
  OPS.setBorders = function (options) {
    var sel = refsForSelection();
    if (!sel) return false;
    var opts = options || {};
    var table = sel.model.table;
    var width = Math.max(1, Math.min(12, parseInt(opts.width, 10) || 1)) + "px";
    var style = /^(solid|dashed|dotted|double)$/i.test(String(opts.style || "")) ? String(opts.style).toLowerCase() : "solid";
    var color = String(opts.color || "").trim() || "var(--gb-border, var(--id-line))";
    var requested = (Array.isArray(opts.edges) ? opts.edges : String(opts.edges || "all").split(",")).map(function (e) { return String(e).trim().toLowerCase(); }).filter(Boolean);
    if (!requested.length || requested.indexOf("all") >= 0) requested = ["outer", "inner"];
    var selectedSet = sel.indexes;
    var multiple = NS.selectedCells ? NS.selectedCells(table).length > 1 : false;
    var model = sel.model;
    var occ = NS.layout(model);
    var targets = model.placements.filter(function (p) { return multiple ? selectedSet.indexOf(p.ref._idx) >= 0 : true; });
    var minRow = Infinity, maxRow = -1, minCol = Infinity, maxCol = -1;
    targets.forEach(function (p) {
      var rs = p.ref.rowSpan || 1, cs = p.ref.colSpan || 1;
      minRow = Math.min(minRow, p.row); maxRow = Math.max(maxRow, p.row + rs - 1);
      minCol = Math.min(minCol, p.col); maxCol = Math.max(maxCol, p.col + cs - 1);
    });
    targets.forEach(function (p) {
      var rs = p.ref.rowSpan || 1, cs = p.ref.colSpan || 1;
      var isTop = p.row === minRow, isBottom = p.row + rs - 1 === maxRow;
      var isLeft = p.col === minCol, isRight = p.col + cs - 1 === maxCol;
      ["top", "right", "bottom", "left"].forEach(function (side) {
        var edgeOuter = (side === "top" && isTop) || (side === "bottom" && isBottom) ||
          (side === "left" && isLeft) || (side === "right" && isRight);
        var want = requested.indexOf(side) >= 0 ||
          (requested.indexOf("outer") >= 0 && edgeOuter) ||
          (requested.indexOf("inner") >= 0 && !edgeOuter);
        if (!want) return;
        refSetStyleProp(p.ref, "border-" + side + "-width", width);
        refSetStyleProp(p.ref, "border-" + side + "-style", style);
        refSetStyleProp(p.ref, "border-" + side + "-color", color);
      });
    });
    if (table && table.setAttribute) {
      table.setAttribute("data-docs-tbl-line-color", color);
      table.setAttribute("data-docs-tbl-line-width", width);
      table.setAttribute("data-docs-tbl-line-style", style);
      table.setAttribute("data-docs-tbl-edges", requested.join(" "));
      setTableStyleVar(table, "--gb-dtbl-line-color", color);
      setTableStyleVar(table, "--gb-dtbl-line-width", width);
      setTableStyleVar(table, "--gb-dtbl-line-style", style);
    }
    var applied = commit(sel.model);
    if (applied) say("docs-tables-borders-applied", "Table borders applied");
    return applied;
  };
  OPS.setRegions = function (options) {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var opts = options || {};
    var attrs = {
      totalRow: "data-docs-tbl-total-row",
      firstCol: "data-docs-tbl-first-col",
      lastCol: "data-docs-tbl-last-col",
      bandCols: "data-docs-tbl-col-banded",
    };
    var applied = cloneCommit(table, function (clone) {
      Object.keys(attrs).forEach(function (name) {
        if (!Object.prototype.hasOwnProperty.call(opts, name)) return;
        if (opts[name]) clone.setAttribute(attrs[name], "1");
        else clone.removeAttribute(attrs[name]);
      });
      if (Object.prototype.hasOwnProperty.call(opts, "bandRows")) {
        NS.setDesignState(clone, { banded: !!opts.bandRows });
      }
    });
    if (applied) say("docs-tables-regions-applied", "Table regions updated");
    return applied;
  };
  OPS.sort = function (descOrOptions, maybeOptions) {
    var opts = {}, descending = false;
    if (descOrOptions && typeof descOrOptions === "object") {
      opts = descOrOptions;
      descending = opts.desc === true || /^desc/i.test(String(opts.direction || opts.order || ""));
    } else {
      opts = maybeOptions || {};
      descending = descOrOptions === true || /^desc/i.test(String(descOrOptions || "")) || opts.desc === true || /^desc/i.test(String(opts.direction || opts.order || ""));
    }
    var cur = current();
    if (!cur) return false;
    var model = cur.model, r;
    if (model.placements.some(function (p) { return p.ref.rowSpan > 1 || p.ref.colSpan > 1; })) { say("docs-tables-sort-spans", "Unmerge cells before sorting the table"); return false; }
    var occ = NS.layout(model), col = cur.col, headerRows = {}, hasThead = false;
    for (r = 0; r < model.rows; r++) if (model.rowSections[r] === "thead") { headerRows[r] = true; hasThead = true; }
    if ((opts.header === true || opts.hasHeader === true) && !hasThead) for (r = 0; r < model.rows; r++) if (model.rowSections[r] === "tbody") { headerRows[r] = true; break; }
    if (typeof opts.headerRows === "number" && opts.headerRows > 0) {
      var headerCount = 0;
      for (r = 0; r < model.rows && headerCount < opts.headerRows; r++) {
        if (headerRows[r] || model.rowSections[r] === "tbody") { headerRows[r] = true; headerCount += 1; }
      }
    }
    var rawScope = String(opts.scope || opts.groupScope || opts.target || "group").toLowerCase();
    var tableScope = rawScope === "table" || rawScope === "all" || rawScope === "body" || rawScope === "document";
    var groups = {}, allRows = [];
    for (r = 0; r < model.rows; r++) {
      if (model.rowSections[r] !== "tbody" || headerRows[r]) continue;
      var secIdx = model.rowSectionIdx ? model.rowSectionIdx[r] : 0;
      if (!groups[secIdx]) groups[secIdx] = [];
      groups[secIdx].push(r);
      allRows.push(r);
    }
    if (!allRows.length) return true;
    var valueOf = function (row) { var entry = occ[row] && occ[row][col]; return plainText(entry ? entry.ref.html : ""); };
    var locale = opts.locale;
    if (!locale) { try { if (window.i18n && typeof window.i18n.getLocale === "function") locale = window.i18n.getLocale(); } catch (error) { locale = undefined; } }
    var type = resolveSortType(opts.type || opts.kind || opts.dataType, allRows.map(valueOf));
    var sortRows = function (rows) {
      return rows.slice().sort(function (a, b) { var cmp = compareSortValues(valueOf(a), valueOf(b), type, descending, locale, opts); return cmp !== 0 ? cmp : a - b; });
    };
    var slots = {};
    if (tableScope) {
      var sortedAll = sortRows(allRows), cursor = 0;
      for (r = 0; r < model.rows; r++) if (model.rowSections[r] === "tbody" && !headerRows[r]) slots[r] = sortedAll[cursor++];
    } else {
      Object.keys(groups).forEach(function (key) {
        var rows = groups[key], sorted = sortRows(rows);
        for (var i = 0; i < rows.length; i++) slots[rows[i]] = sorted[i];
      });
    }
    var newOrder = [];
    for (r = 0; r < model.rows; r++) newOrder.push(Object.prototype.hasOwnProperty.call(slots, r) ? slots[r] : r);
    var newSections = newOrder.map(function (original) { return model.rowSections[original]; }), map = {};
    newOrder.forEach(function (original, position) { map[original] = position; });
    model.placements.forEach(function (p) { p.row = map[p.row]; p.ref.sectionTag = newSections[p.row] || p.ref.sectionTag; });
    model.rowSections = newSections;
    model.rowAttrs = newOrder.map(function (original) { return model.rowAttrs[original] || []; });
    if (model.rowEls) model.rowEls = newOrder.map(function (original) { return model.rowEls[original]; });
    commit(model);
    say("docs-tables-sorted", "Table sorted");
    return true;
  };
  OPS.textToTable = function (text, separator) {
    var lines = String(text || "").replace(/\r/g, "").split("\n").filter(function (line) { return line.trim().length > 0; });
    if (!lines.length) return false;
    var delimiter = lines.some(function (line) { return line.indexOf("\t") >= 0; }) ? "\t" : (separator || ",");
    var matrix = lines.map(function (line) { return line.split(delimiter); });
    var cols = matrix.reduce(function (max, row) { return Math.max(max, row.length); }, 1);
    var model = { table: document.createElement("table"), placements: [], rowSections: [], rowAttrs: [], sectionAttrs: { thead: [], tbody: [], tfoot: [] }, cols: cols, rows: matrix.length };
    matrix.forEach(function (cells, r) {
      var section = r === 0 ? "thead" : "tbody";
      model.rowSections.push(section);
      model.rowAttrs.push([]);
      for (var c = 0; c < cols; c++) {
        var ref = NS.blankRef(section);
        ref.html = NS.esc(c < cells.length ? cells[c] : "");
        model.placements.push({ ref: ref, row: r, col: c });
      }
    });
    var table = NS.modelToTable(model);
    if (window.DocsAuthoringCore && typeof window.DocsAuthoringCore.insertNodeAtCaret === "function") window.DocsAuthoringCore.insertNodeAtCaret(table);
    else { var article = NS.getArticle(); if (article) { article.appendChild(table); NS.save(); } }
    if (window.DocsTablesUI && typeof window.DocsTablesUI.refresh === "function") window.DocsTablesUI.refresh(table);
    say("docs-tables-converted-table", "Text converted to a table");
    return true;
  };
  OPS.tableToText = function () {
    var table = NS.activeTable();
    if (!table) { say("docs-tables-no-table", "Place the cursor in a table to edit it"); return false; }
    var model = NS.buildModel(table);
    var occ = NS.layout(model);
    var lines = [];
    for (var r = 0; r < model.rows; r++) {
      var values = [];
      for (var c = 0; c < model.cols; c++) {
        var entry = occ[r][c];
        if (!entry || !entry.start) { values.push(""); continue; }
        var cell = NS.ownCells(table)[entry.ref._idx];
        values.push(cell ? NS.cellText(cell) : "");
      }
      lines.push(values.join("\t"));
    }
    var html = "<p>" + lines.map(function (line) { return NS.esc(line); }).join("<br>") + "</p>";
    if (!NS.replaceNode(table, html)) return false;
    say("docs-tables-converted-text", "Table converted to text");
    return true;
  };
})(window);
