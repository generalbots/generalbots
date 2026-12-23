"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var STYLE_CLASSES = [
    "docs-tbl-style-plain", "docs-tbl-style-grid", "docs-tbl-style-banded",
    "docs-tbl-style-accent", "docs-tbl-style-minimal", "docs-tbl-style-light",
    "docs-tbl-style-medium", "docs-tbl-style-dark", "docs-tbl-style-custom",
  ];
  var STYLE_ORDER = [
    "plain", "grid", "banded", "accent", "minimal",
    "light", "medium", "dark", "custom",
  ];
  var STYLE_PRESETS = {
    plain: { className: "docs-tbl-style-plain", borders: false, banded: false, borderMode: "none" },
    grid: { className: "docs-tbl-style-grid", borders: true, banded: false, borderMode: "grid" },
    banded: { className: "docs-tbl-style-banded", borders: true, banded: true, borderMode: "grid" },
    accent: { className: "docs-tbl-style-accent", borders: true, banded: false, borderMode: "accent" },
    minimal: { className: "docs-tbl-style-minimal", borders: true, banded: false, borderMode: "minimal" },
    light: { className: "docs-tbl-style-light", borders: true, banded: false, borderMode: "light" },
    medium: { className: "docs-tbl-style-medium", borders: true, banded: false, borderMode: "medium" },
    dark: { className: "docs-tbl-style-dark", borders: true, banded: false, borderMode: "dark" },
    custom: { className: "docs-tbl-style-custom", borders: true, banded: false, borderMode: "custom" },
  };

  function nav() { return window.DocsNav || {}; }
  function tr(key, fallback, params) {
    var n = nav();
    if (typeof n.tr === "function") return n.tr(key, fallback, params);
    if (typeof docsT === "function") return docsT(key, fallback, params);
    if (window.gbT) return window.gbT(key, fallback, params);
    return fallback || key;
  }
  NS.tr = tr;
  function esc(value) {
    var n = nav();
    return typeof n.escapeHtml === "function" ? n.escapeHtml(value) : String(value == null ? "" : value);
  }
  NS.esc = esc;
  function getArticle() {
    var n = nav();
    if (typeof n.getArticle === "function") return n.getArticle();
    return document.querySelector("article[contenteditable]");
  }
  NS.getArticle = getArticle;

  function status(message) {
    var ui = window.DocsTablesUI;
    if (ui && typeof ui.setStatus === "function") ui.setStatus(message);
    else if (typeof nav().status === "function") nav().status(message);
  }
  NS.status = status;

  function save() {
    if (typeof scheduleSave === "function") {
      var article = getArticle();
      if (article) scheduleSave(article.dataset.docId, article.innerHTML);
    }
    if (typeof updatePageCount === "function") updatePageCount();
  }
  NS.save = save;

  var seq = 0;
  function uid() { seq += 1; return "dt" + Date.now().toString(36) + seq; }
  NS.uid = uid;

  function children(el) {
    var out = [];
    if (!el || !el.childNodes) return out;
    for (var i = 0; i < el.childNodes.length; i++) {
      if (el.childNodes[i].nodeType === 1) out.push(el.childNodes[i]);
    }
    return out;
  }
  function isTag(el, tag) {
    return !!el && !!el.tagName && String(el.tagName).toLowerCase() === tag;
  }
  function direct(el, tag) {
    var all = children(el);
    for (var i = 0; i < all.length; i++) if (isTag(all[i], tag)) return all[i];
    return null;
  }
  function directAll(el, tags) {
    return children(el).filter(function (c) { return tags.indexOf(String(c.tagName || "").toLowerCase()) >= 0; });
  }
  function closestEl(node, tag) {
    while (node && (node.nodeType === 3 ? (node = node.parentNode) : node.nodeType === 1)) {
      if (isTag(node, tag)) return node;
      node = node.parentNode;
    }
    return null;
  }
  function ownCell(node) {
    while (node && (node.nodeType === 3 ? (node = node.parentNode) : node.nodeType === 1)) {
      if (isTag(node, "td") || isTag(node, "th")) return node;
      node = node.parentNode;
    }
    return null;
  }
  function ownCells(table) {
    if (!table) return [];
    var all = table.querySelectorAll ? table.querySelectorAll("td,th") : [];
    return Array.prototype.filter.call(all, function (cell) {
      return closestEl(cell, "table") === table;
    });
  }
  NS.ownCells = ownCells;
  NS.ownCell = ownCell;
  NS.closestEl = closestEl;

  function attrList(el, skip) {
    var out = [];
    var attrs = el && el.attributes;
    if (!attrs) return out;
    if (typeof attrs.length === "number") {
      for (var i = 0; i < attrs.length; i++) {
        if (skip.indexOf(attrs[i].name) < 0) out.push([attrs[i].name, attrs[i].value]);
      }
    } else {
      Object.keys(attrs).forEach(function (name) {
        if (skip.indexOf(name) < 0) out.push([name, attrs[name]]);
      });
    }
    return out;
  }
  function span(cell, name) {
    var value = cell && cell.getAttribute ? cell.getAttribute(name) : null;
    var n = parseInt(value, 10);
    return n > 0 ? n : 1;
  }
  function applyAttrs(el, attrs) {
    attrs.forEach(function (pair) { el.setAttribute(pair[0], pair[1]); });
  }
  function addClass(el, name) {
    var current = el.getAttribute("class") || "";
    if (current.split(/\s+/).indexOf(name) < 0) el.setAttribute("class", (current + " " + name).trim());
  }
  function removeClass(el, name) {
    var current = (el.getAttribute("class") || "").split(/\s+/).filter(function (c) { return c && c !== name; });
    el.setAttribute("class", current.join(" "));
  }
  function toggleClass(el, name, force) {
    var has = (el.getAttribute("class") || "").split(/\s+/).indexOf(name) >= 0;
    var want = force === undefined ? !has : !!force;
    if (want) addClass(el, name); else removeClass(el, name);
    return want;
  }
  NS.toggleClass = toggleClass;
  NS.STYLE_CLASSES = STYLE_CLASSES;
  NS.STYLE_PRESETS = STYLE_PRESETS;
  NS.STYLE_ORDER = STYLE_ORDER;

  function classesOf(table) {
    return String((table && table.getAttribute("class")) || "").split(/\s+/).filter(Boolean);
  }
  function styleOf(table) {
    if (!table) return "grid";
    var attr = table.getAttribute("data-docs-tbl-style");
    if (attr && STYLE_PRESETS[attr]) return attr;
    var list = classesOf(table);
    for (var i = 0; i < STYLE_ORDER.length; i++) {
      if (list.indexOf(STYLE_PRESETS[STYLE_ORDER[i]].className) >= 0) return STYLE_ORDER[i];
    }
    return "grid";
  }
  NS.styleOf = styleOf;
  function stylePreset(name) {
    var key = STYLE_PRESETS[name] ? name : String(name || "").replace(/^docs-tbl-style-/, "");
    return STYLE_PRESETS[key] || STYLE_PRESETS.grid;
  }
  NS.stylePreset = stylePreset;

  function booleanOverride(table, name) {
    var value = table && table.getAttribute ? table.getAttribute(name) : null;
    if (value === "1") return true;
    if (value === "0") return false;
    return null;
  }
  function resolveDesign(table) {
    var style = styleOf(table);
    var preset = STYLE_PRESETS[style];
    var list = classesOf(table);
    var bordersOverride = booleanOverride(table, "data-docs-tbl-borders");
    var bandedOverride = booleanOverride(table, "data-docs-tbl-banded");
    var borders = bordersOverride !== null
      ? bordersOverride
      : (list.indexOf("docs-tbl-noborders") >= 0 ? false : preset.borders);
    var banded = bandedOverride !== null
      ? bandedOverride
      : (list.indexOf("docs-tbl-banded") >= 0 || preset.banded);
    return {
      style: style,
      preset: preset,
      className: preset.className,
      borderMode: preset.borderMode,
      borders: !!borders,
      banded: !!banded,
      header: !!(table && direct(table, "thead")),
    };
  }
  NS.resolveDesign = resolveDesign;

  function setDesignState(table, changes) {
    if (!table) return null;
    var options = changes || {};
    var current = resolveDesign(table);
    var style = options.style !== undefined ? options.style : current.style;
    if (STYLE_PRESETS[style]) {
      if (options.style !== undefined) {
        STYLE_ORDER.forEach(function (name) {
          removeClass(table, STYLE_PRESETS[name].className);
        });
        addClass(table, STYLE_PRESETS[style].className);
        table.setAttribute("data-docs-tbl-style", style);
      }
      var preset = STYLE_PRESETS[style];
      var borders = options.borders !== undefined ? !!options.borders
        : (options.style !== undefined ? preset.borders : current.borders);
      var banded = options.banded !== undefined ? !!options.banded
        : (options.style !== undefined ? preset.banded : current.banded);
      if (options.style !== undefined || options.borders !== undefined) {
        table.setAttribute("data-docs-tbl-borders", borders ? "1" : "0");
        toggleClass(table, "docs-tbl-noborders", !borders);
        removeClass(table, "docs-tbl-borders");
      }
      if (options.style !== undefined || options.banded !== undefined) {
        table.setAttribute("data-docs-tbl-banded", banded ? "1" : "0");
        toggleClass(table, "docs-tbl-banded", banded);
      }
    }
    return resolveDesign(table);
  }
  NS.setDesignState = setDesignState;

  function blankRef(sectionTag) {
    return {
      tag: sectionTag === "thead" ? "th" : "td",
      html: "&nbsp;",
      originalHtml: null,
      scope: sectionTag === "thead" ? "col" : "",
      rowSpan: 1,
      colSpan: 1,
      sectionTag: sectionTag,
      attrs: [],
      el: null,
      _idx: -1,
    };
  }
  NS.blankRef = blankRef;

  function refFromCell(cell, sectionTag) {
    var html = cell.innerHTML || "&nbsp;";
    return {
      tag: isTag(cell, "th") ? "th" : "td",
      html: html,
      originalHtml: html,
      scope: cell.getAttribute("scope") || "",
      rowSpan: span(cell, "rowspan"),
      colSpan: span(cell, "colspan"),
      sectionTag: sectionTag,
      attrs: attrList(cell, ["rowspan", "colspan", "scope"]),
      el: cell,
      _idx: -1,
    };
  }

  function buildModel(table) {
    if (!table) return null;
    var model = {
      table: table,
      placements: [],
      sections: [],
      order: [],
      extras: [],
      rowSections: [],
      rowSectionIdx: [],
      rowAttrs: [],
      rowEls: [],
      sectionAttrs: { thead: [], tbody: [], tfoot: [] },
      cols: 0,
      rows: 0,
    };
    var cellEls = ownCells(table);
    var sectionTags = ["thead", "tbody", "tfoot"];
    var looseRows = [];
    children(table).forEach(function (child) {
      var tag = String(child.tagName || "").toLowerCase();
      if (sectionTags.indexOf(tag) >= 0) {
        var sec = { tag: tag, el: child, attrs: attrList(child, []), loose: false };
        model.order.push({ type: "section", index: model.sections.length });
        model.sections.push(sec);
        if (!model.sectionAttrs[tag].length) model.sectionAttrs[tag] = sec.attrs;
      } else if (tag === "tr") {
        looseRows.push(child);
      } else {
        model.extras.push({ tag: tag, attrs: attrList(child, []), html: child.innerHTML || "" });
        model.order.push({ type: "extra", index: model.extras.length - 1 });
      }
    });
    if (looseRows.length) {
      model.order.push({ type: "section", index: model.sections.length });
      model.sections.push({ tag: "tbody", el: null, attrs: [], loose: true });
    }
    var occ = [];
    var r = 0;
    var index = 0;
    model.sections.forEach(function (sec, sIdx) {
      var rows = sec.loose ? looseRows : directAll(sec.el, ["tr"]);
      rows.forEach(function (tr) {
        while (occ.length <= r) occ.push([]);
        model.rowSections.push(sec.tag);
        model.rowSectionIdx.push(sIdx);
        model.rowAttrs.push(attrList(tr, []));
        model.rowEls.push(tr);
        var c = 0;
        directAll(tr, ["td", "th"]).forEach(function (cell) {
          while (occ[r] && occ[r][c]) c++;
          var ref = refFromCell(cell, sec.tag);
          var domIndex = cellEls.indexOf(cell);
          ref._idx = domIndex >= 0 ? domIndex : index;
          index += 1;
          model.placements.push({ ref: ref, row: r, col: c });
          for (var dr = 0; dr < ref.rowSpan; dr++) {
            for (var dc = 0; dc < ref.colSpan; dc++) {
              while (occ.length <= r + dr) occ.push([]);
              occ[r + dr][c + dc] = { ref: ref, start: dr === 0 && dc === 0 };
            }
          }
          c += ref.colSpan;
        });
        r++;
      });
    });
    model.rows = r;
    model.cols = 0;
    occ.forEach(function (row) { model.cols = Math.max(model.cols, row.length); });
    return model;
  }
  NS.buildModel = buildModel;

  function layout(model) {
    var occ = [];
    var r;
    for (r = 0; r < model.rows; r++) {
      occ.push(new Array(model.cols));
    }
    model.placements.forEach(function (p) {
      var ref = p.ref;
      for (var dr = 0; dr < ref.rowSpan; dr++) {
        for (var dc = 0; dc < ref.colSpan; dc++) {
          var rr = p.row + dr;
          var cc = p.col + dc;
          if (rr >= 0 && rr < model.rows && cc >= 0 && cc < model.cols) {
            occ[rr][cc] = { ref: ref, start: dr === 0 && dc === 0, originRow: p.row, originCol: p.col };
          }
        }
      }
    });
    return occ;
  }
  NS.layout = layout;

  function placementOf(model, ref) {
    for (var i = 0; i < model.placements.length; i++) {
      if (model.placements[i].ref === ref) return model.placements[i];
    }
    return null;
  }

  function modelToTable(model) {
    var table = document.createElement("table");
    applyAttrs(table, attrList(model.table, []));
    addClass(table, "docs-table");
    if (!table.getAttribute("data-docs-tables-id")) {
      table.setAttribute("data-docs-tables-id", uid());
    }
    var occ = layout(model);
    var serialIndex = 0;
    function rowsForSection(sec, sIdx, fallbackTag) {
      var rows = [];
      for (var r = 0; r < model.rows; r++) {
        if (model.rowSectionIdx && model.rowSectionIdx.length) {
          if (model.rowSectionIdx[r] === sIdx) rows.push(r);
        } else if (model.rowSections[r] === fallbackTag) {
          rows.push(r);
        }
      }
      return rows;
    }
    function appendSection(sec, sIdx) {
      var tag = sec ? sec.tag : "tbody";
      var rows = rowsForSection(sec, sIdx, tag);
      if (!sec && !rows.length) return;
      var section = document.createElement(tag);
      var sectionAttrs = sec && sec.attrs ? sec.attrs : model.sectionAttrs[tag];
      if (sectionAttrs === model.sectionAttrs[tag]) {
        applyAttrs(section, model.sectionAttrs[tag]);
      } else if (sectionAttrs) {
        applyAttrs(section, sectionAttrs);
      }
      rows.forEach(function (r) {
        var tr = document.createElement("tr");
        applyAttrs(tr, model.rowAttrs[r] || []);
        for (var c = 0; c < model.cols; c++) {
          var entry = occ[r][c];
          if (!entry || !entry.start) continue;
          var ref = entry.ref;
          ref._idx = serialIndex++;
          var cell = document.createElement(ref.tag);
          applyAttrs(cell, ref.attrs);
          if (ref.rowSpan > 1) cell.setAttribute("rowspan", String(ref.rowSpan));
          if (ref.colSpan > 1) cell.setAttribute("colspan", String(ref.colSpan));
          if (ref.scope) cell.setAttribute("scope", ref.scope);
          cell.innerHTML = ref.html || "&nbsp;";
          tr.appendChild(cell);
        }
        section.appendChild(tr);
      });
      table.appendChild(section);
    }
    if (model.order && model.order.length) {
      model.order.forEach(function (slot) {
        if (slot.type === "extra") {
          var extra = model.extras[slot.index];
          if (!extra) return;
          var node = document.createElement(extra.tag);
          applyAttrs(node, extra.attrs || []);
          node.innerHTML = extra.html || "";
          table.appendChild(node);
        } else if (slot.type === "section") {
          appendSection(model.sections[slot.index], slot.index);
        }
      });
    } else if (model.sections && model.sections.length) {
      model.sections.forEach(function (sec, index) { appendSection(sec, index); });
    } else {
      ["thead", "tbody", "tfoot"].forEach(function (tag) {
        if (!rowsForSection(null, -1, tag).length) return;
        appendSection({ tag: tag, attrs: model.sectionAttrs[tag] }, -1);
      });
    }
    return table;
  }
  NS.modelToTable = modelToTable;

})(window);
