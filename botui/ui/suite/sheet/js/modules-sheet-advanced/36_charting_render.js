"use strict";
/* Advanced charting overlays are local-only: no XLSX chart-part round trip. */

(function () {
  const S = window.SheetChartingSvg;
  const registry = window.SheetChartingTypes.renderers;

  function t(key, fallback, params) {
    let text = fallback;
    if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    else if (window.SheetI18n && typeof window.SheetI18n.t === "function") text = window.SheetI18n.t(key, fallback, params);
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function wsIndex() {
    if (window.SheetCore && window.SheetCore.wsIndex) return window.SheetCore.wsIndex();
    try {
      const value = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(value) || value < 0 ? 0 : value;
    } catch (_) {
      return 0;
    }
  }

  function sheetId() {
    if (window.__SHEET_INITIAL_ID) return window.__SHEET_INITIAL_ID;
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return window.__LOADED_SHEET.id;
    return "current";
  }

  function contextKey() {
    return sheetId() + ":" + wsIndex();
  }

  function store() {
    if (!window.__SHEET_CHARTING_LOCAL__) window.__SHEET_CHARTING_LOCAL__ = {};
    const key = contextKey();
    if (!window.__SHEET_CHARTING_LOCAL__[key]) window.__SHEET_CHARTING_LOCAL__[key] = [];
    return window.__SHEET_CHARTING_LOCAL__[key];
  }

  function isAdvanced(type) {
    return Object.prototype.hasOwnProperty.call(registry, type || "");
  }

  function typeKey(type) {
    return "sheet-charting" + "-type-" + (type || "");
  }

  function typeLabel(type) {
    return t(typeKey(type), type);
  }

  function titleOf(def, type) {
    return def && def.title ? def.title : typeLabel(type);
  }

  function altOf(def, model, type) {
    const source = model.range ? t("sheet-charting-alt-source", " from {range}", { range: model.range }) : "";
    return t("sheet-charting-alt", "{title}: {type} chart with {count} values{source}.", {
      title: titleOf(def, type),
      type: typeLabel(type),
      count: model.values.length,
      source: source,
    });
  }

  function legendPlacement(def) {
    const options = (def && def.options) || {};
    if (options.legend != null && String(options.legend).trim() !== "") return String(options.legend).toLowerCase();
    if (options.show_legend === false) return "none";
    const raw = def && def.definition && def.definition.legend_position;
    if (raw) {
      const map = { r: "right", l: "left", t: "top", b: "bottom", tr: "top", br: "bottom", tl: "top", bl: "bottom" };
      return map[String(raw).toLowerCase()] || "auto";
    }
    return "auto";
  }
  const NO_SERIES_LEGEND = { histogram: true, pareto: true, heatmap: true, treemap: true, sunburst: true };

  function renderSvg(definition, width, height) {
    const rawDef = definition || {};
    const def = Object.assign({}, rawDef, {
      analysis: rawDef.analysis || (rawDef.options && rawDef.options.analysis) || {},
    });
    const type = def.chart_type || "";
    const model = window.SheetChartRefresh?.model(def) || window.SheetChartingData.model(def);
    const colors = window.SheetChartingPalette.colors(model.series, def.options && def.options.palette);
    const geo = S.geometry(width, height);
    const ctx = {
      def: def, model: model, colors: colors, geo: geo, w: width, h: height, t: t,
      scale: S.verticalScale(0, Math.max(1, model.max * 1.1), geo, 4),
    };
    const renderer = registry[type];
    const parts = renderer ? renderer(ctx) : [];
    if (renderer && ctx.scale) {
      const map = {
        x: function (index) { return geo.x(index, Math.max(1, model.labels.length)); },
        y: function (value) { return ctx.scale.y(value); },
        left: geo.pad.l,
        right: geo.pad.l + geo.plotW,
        top: geo.pad.t,
        lastX: geo.pad.l + geo.plotW,
      };
      window.SheetChartingOverlays.apply(ctx, parts, map);
    }
    const legendMode = legendPlacement(def);
    if (renderer && !NO_SERIES_LEGEND[type] && legendMode !== "none" && model.series.length) {
      const entries = model.series.map(function (series, index) {
        return {
          label: series.label || t("sheet-charting-value", "Value"),
          color: series.color || colors[index] || "var(--id-accent)",
        };
      });
      S.legend(parts, geo, width, entries, legendMode);
    }
    return S.frame(width, height, titleOf(def, type), altOf(def, model, type), parts);
  }

  function gridBody() {
    const grid = window.SheetCore && window.SheetCore.getGrid ? window.SheetCore.getGrid() : window.SheetVirtualGrid;
    return grid && grid.bodyInner ? grid.bodyInner : null;
  }

  function storedCharts() {
    const sheet = window.__LOADED_SHEET;
    const ws = sheet && sheet.worksheets && sheet.worksheets[wsIndex()];
    return (ws && ws.charts) || [];
  }

  function localCharts() {
    return store();
  }

  function addLocal(definition) {
    const def = definition || {};
    def.id = def.id || "local-" + Date.now() + "-" + Math.floor(Math.random() * 1000);
    def.localOnly = true;
    store().push(def);
    applyAll();
    return def;
  }

  function dataTable(def, model) {
    const table = document.createElement("table");
    table.className = "ss-charting-table";
    const caption = document.createElement("caption");
    caption.textContent = t("sheet-charting-data-table", "Chart data");
    caption.setAttribute("data-i18n", "sheet-charting-data-table");
    table.appendChild(caption);
    const head = document.createElement("thead");
    const headRow = document.createElement("tr");
    const labelHead = document.createElement("th");
    labelHead.scope = "col";
    labelHead.textContent = t("sheet-charting-column-label", "Label");
    labelHead.setAttribute("data-i18n", "sheet-charting-column-label");
    headRow.appendChild(labelHead);
    model.series.forEach(function (series) {
      const cell = document.createElement("th");
      cell.scope = "col";
      cell.textContent = series.label || t("sheet-charting-value", "Value");
      headRow.appendChild(cell);
    });
    head.appendChild(headRow);
    table.appendChild(head);
    const body = document.createElement("tbody");
    model.labels.forEach(function (label, index) {
      const row = document.createElement("tr");
      const name = document.createElement("th");
      name.scope = "row";
      name.textContent = label;
      row.appendChild(name);
      model.series.forEach(function (series) {
        const cell = document.createElement("td");
        const value = series.data[index];
        cell.textContent = value == null ? "" : S.fmt(value);
        row.appendChild(cell);
      });
      body.appendChild(row);
    });
    table.appendChild(body);
    table.style.display = "none";
    return table;
  }

  function decorate(layer, def, local, id) {
    const width = layer.offsetWidth || (def.position && def.position.width) || 300;
    const height = layer.offsetHeight || (def.position && def.position.height) || 180;
    const model = window.SheetChartRefresh?.model(def) || window.SheetChartingData.model(def);
    const handle = layer.querySelector(".ss-chart-resize");
    layer.innerHTML = "";

    const wrapper = document.createElement("div");
    wrapper.className = "ss-charting-svg";
    wrapper.innerHTML = renderSvg(def, width, height);
    layer.appendChild(wrapper);

    const localOnly = Boolean(local || def.localOnly);
    layer.tabIndex = 0;
    layer.setAttribute("role", "group");
    layer.setAttribute("aria-label", def.title || t("sheet-charting-default-title", "Chart"));
    layer.setAttribute("data-ss-charting-backing", localOnly ? "local" : "workbook");
    if (localOnly) {
      const badge = document.createElement("span");
      badge.className = "ss-charting-badge";
      badge.textContent = t("sheet-charting-local-only", "Local only");
      badge.setAttribute("data-i18n", "sheet-charting-local-only");
      badge.setAttribute("data-i18n-title", "sheet-charting-local-note");
      badge.setAttribute("role", "note");
      layer.appendChild(badge);
    }

    let table = dataTable(def, model);
    layer.appendChild(table);
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "ss-charting-table-toggle";
    let showing = false;
    function setToggle(visible) {
      showing = visible;
      table.style.display = visible ? "block" : "none";
      toggle.textContent = visible
        ? t("sheet-charting-hide-table", "Hide data table")
        : t("sheet-charting-show-table", "Show data table");
      toggle.setAttribute("data-i18n", visible ? "sheet-charting-hide-table" : "sheet-charting-show-table");
      toggle.setAttribute("aria-expanded", visible ? "true" : "false");
    }
    setToggle(false);
    toggle.addEventListener("click", function (event) {
      event.stopPropagation();
      setToggle(!showing);
    });
    layer.appendChild(toggle);
    if (handle) layer.appendChild(handle);
    layer.__sheetChart = def;
    layer.__redrawSheetChart = function () {
      const current = window.SheetChartRefresh?.model(def) || window.SheetChartingData.model(def);
      wrapper.innerHTML = renderSvg(def, layer.offsetWidth || width, layer.offsetHeight || height);
      const next = dataTable(def, current);
      table.replaceWith(next);
      table = next;
      setToggle(showing);
    };

    layer.setAttribute("data-ss-charting", def.chart_type);
    layer.setAttribute("data-ss-charting-id", id);
    layer.setAttribute("title", localOnly
      ? t("sheet-charting-edit-hint", "Double-click to edit this local chart")
      : t("sheet-charting-edit-hint-basic", "Double-click to edit"));
    const openEditor = function (event) {
      event.preventDefault();
      if (event.stopImmediatePropagation) event.stopImmediatePropagation();
      event.stopPropagation();
      if (window.SheetChartingPicker) window.SheetChartingPicker.open(def, layer);
    };
    layer.addEventListener("dblclick", openEditor, true);
    layer.addEventListener("keydown", function (event) {
      if (event.target !== layer) return;
      if (event.key !== "Enter" && event.key !== " " && event.key !== "F2") return;
      openEditor(event);
    });
    return layer;
  }

  function advancedLayer(def) {
    const body = gridBody();
    if (!body) return null;
    const pos = def.position || { row: 0, col: 0, width: 300, height: 180 };
    const w = pos.width || 300;
    const h = pos.height || 180;
    const left = window.SheetCore && typeof window.SheetCore.colX === "function"
      ? window.SheetCore.colX(pos.col)
      : 48 + (Number(pos.col) || 0) * 96;
    let top = 0;
    for (let i = 0; i < (Number(pos.row) || 0); i++) {
      top += window.SheetCore && typeof window.SheetCore.rowHeight === "function"
        ? window.SheetCore.rowHeight(i)
        : 24;
    }
    const layer = document.createElement("div");
    layer.className = "ss-chart-float";
    layer.style.cssText =
      "position:absolute;left:" + left + "px;top:" + top + "px;width:" + w + "px;height:" + h + "px;" +
      "z-index:12;overflow:hidden;border:1px solid var(--sheet-border, var(--id-line));border-radius: var(--id-radius-sm);background:var(--sheet-bg, var(--id-surface-solid));box-shadow:var(--id-shadow-float);pointer-events:auto;";
    const handle = document.createElement("div");
    handle.className = "ss-chart-resize";
    handle.style.cssText =
      "position:absolute;right:0;bottom:0;width:14px;height:14px;cursor:nwse-resize;" +
      "background:linear-gradient(135deg,transparent 50%,var(--sheet-muted, var(--id-muted)) 50%);" +
      "border-bottom-right-radius: var(--id-radius-sm);";
    layer.appendChild(handle);
    body.appendChild(layer);
    return layer;
  }

  function makeLayer(def, local, id) {
    if (!window.SheetChartsRender || typeof window.SheetChartsRender.renderChart !== "function") return null;
    const body = gridBody();
    const before = body ? Array.from(body.querySelectorAll(".ss-chart-float")) : [];
    let layer = null;
    try {
      layer = window.SheetChartsRender.renderChart(def);
    } catch (error) {
      layer = null;
    }
    if (!layer) layer = advancedLayer(def);
    if (!layer && body) {
      layer = Array.from(body.querySelectorAll(".ss-chart-float")).find(function (el) {
        return before.indexOf(el) < 0;
      }) || null;
    }
    if (!layer) return null;
    return decorate(layer, def, local, id);
  }

  let busy = false;
  function applyAll() {
    if (busy) return;
    const body = gridBody();
    if (!body) return;
    if (!window.SheetChartsRender || typeof window.SheetChartsRender.renderChart !== "function") return;
    busy = true;
    try {
      body.querySelectorAll(".ss-chart-float").forEach(function (el) { el.remove(); });
      const stored = storedCharts();
      stored.forEach(function (chart, index) {
        if (isAdvanced(chart.chart_type)) makeLayer(chart, false, "stored-" + index);
        else window.SheetChartsRender.renderChart(chart);
      });
      localCharts().forEach(function (chart) { makeLayer(chart, true, "local-" + chart.id); });
    } finally {
      busy = false;
    }
  }

  function needsApply() {
    const body = gridBody();
    if (!body) return false;
    const present = {};
    body.querySelectorAll("[data-ss-charting-id]").forEach(function (el) {
      present[el.getAttribute("data-ss-charting-id")] = true;
    });
    const stored = storedCharts();
    for (let i = 0; i < stored.length; i++) {
      const id = "stored-" + i;
      if (isAdvanced(stored[i].chart_type) && !present[id]) return true;
    }
    const local = localCharts();
    for (let i = 0; i < local.length; i++) {
      if (!present["local-" + local[i].id]) return true;
    }
    return false;
  }

  function schedule() {
    setTimeout(applyAll, 80);
  }

  window.SheetCharting = {
    renderSvg: renderSvg,
    renderAll: applyAll,
    addLocal: addLocal,
    localCharts: localCharts,
    isAdvanced: isAdvanced,
    types: registry,
    t: t,
  };

  ["gb-sheet-tab", "gb-sheet-selection", "gb-sheet-locale"].forEach(function (name) {
    document.addEventListener(name, schedule);
  });
  document.body.addEventListener("htmx:afterSwap", schedule);

  let observedBody = null;
  let observeTimer = null;
  let observeRetries = 0;
  function observe() {
    const body = gridBody();
    if (!body) {
      if (observeTimer || observeRetries >= 200) return;
      observeRetries += 1;
      observeTimer = setTimeout(function () { observeTimer = null; observe(); }, 50);
      return;
    }
    observeRetries = 0;
    if (observedBody === body) return;
    observedBody = body;
    if (window.MutationObserver) {
      const observer = new MutationObserver(function () {
        if (!busy && needsApply()) setTimeout(applyAll, 0);
      });
      observer.observe(body, { childList: true });
    }
    applyAll();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", observe);
  else observe();
  setTimeout(applyAll, 0);
})();
