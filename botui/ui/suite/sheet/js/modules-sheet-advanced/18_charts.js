"use strict";

(function () {
  const HEADER_W = 48;
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }
  const wsIndex = window.SheetCore.wsIndex;
  function cw(idx) {
    if (window.SheetCore && window.SheetCore.colWidth) return window.SheetCore.colWidth(idx);
    return 96;
  }
  function cx(idx) {
    if (window.SheetCore && window.SheetCore.colX) return window.SheetCore.colX(idx);
    return HEADER_W + idx * 96;
  }
  function rh(idx) {
    if (window.SheetCore && window.SheetCore.rowHeight) return window.SheetCore.rowHeight(idx);
    return 24;
  }
  function chartRowTop(row) {
    let y = 0;
    for (let i = 0; i < row; i++) y += rh(i);
    return y;
  }
  function charts() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || !sheet.worksheets[wsIndex()]) return [];
    return sheet.worksheets[wsIndex()].charts || [];
  }
  function escapeXml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&apos;");
  }
  function chartDomain(c) {
    let min = 0, max = 0;
    c.datasets.forEach(function (d) {
      (d.data || []).forEach(function (v) {
        const n = Number(v);
        if (!Number.isFinite(n)) return;
        if (n < min) min = n; if (n > max) max = n;
      });
    });
    const low = min < 0 ? min * 1.1 : 0, high = max > 0 ? max * 1.1 : 1;
    return { min: low, max: high > low ? high : low + 1 };
  }
  function fmtTick(v) {
    const n = Number(v) || 0;
    const opts = { maximumFractionDigits: Math.abs(n) >= 1000 ? 1 : 2 };
    if (typeof window.gbFormatNumber === "function") return window.gbFormatNumber(n, opts);
    return new Intl.NumberFormat(undefined, opts).format(n);
  }
  const LABEL_FILL = "var(--sheet-fg, var(--id-ink))";
  function chartText(key, fallback, params) {
    let text = fallback;
    if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    else if (window.SheetI18n && typeof window.SheetI18n.t === "function") text = window.SheetI18n.t(key, fallback, params);
    if (params && typeof params === "object" && text === fallback) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function optionEnabled(c, key, fallback) {
    const options = c.options || {};
    return options[key] === undefined ? fallback : Boolean(options[key]);
  }
  function legendEnabled(c) {
    const options = c.options || {};
    return options.legend !== "none" && options.legend !== "hidden" && optionEnabled(c, "show_legend", true);
  }
  function gridEnabled(c) { return optionEnabled(c, "show_grid", true); }
  function svgOpen(c, w, h) {
    const label = escapeXml(c.title || chartText("sheet-charting-default-title", "Chart"));
    return '<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h + '" viewBox="0 0 ' + w + ' ' + h + '" role="img" aria-label="' + label + '">';
  }
  function drawYAxis(svgParts, pad, plotH, domain, w, showGrid) {
    const ticks = 4, span = domain.max - domain.min;
    for (let i = 0; i <= ticks; i++) {
      const val = domain.min + (span / ticks) * i, y = pad.t + plotH - (i / ticks) * plotH;
      if (showGrid) svgParts.push('<line x1="' + pad.l + '" y1="' + y + '" x2="' + (w - pad.r) + '" y2="' + y + '" style="stroke:var(--sheet-border, var(--id-line))" stroke-width="0.5"/>');
      svgParts.push('<text x="' + (pad.l - 4) + '" y="' + (y + 3) + '" style="fill:' + LABEL_FILL + '" font-size="10" text-anchor="end">' + escapeXml(fmtTick(val)) + '</text>');
    }
  }
  function drawLegend(svgParts, c, w, y) {
    const sets = c.datasets || [];
    if (!sets.length) return;
    let x = 40;
    for (let i = 0; i < sets.length; i++) {
      const d = sets[i];
      const label = d.label || chartText("sheet-charting-series-number", "Series {n}", { n: i + 1 });
      svgParts.push('<rect x="' + x + '" y="' + (y - 8) + '" width="10" height="10" style="fill:' + escapeXml(d.color || "var(--id-accent)") + '"/>');
      svgParts.push('<text x="' + (x + 14) + '" y="' + y + '" style="fill:' + LABEL_FILL + '" font-size="10">' + escapeXml(label) + '</text>');
      x += 14 + label.length * 6.5 + 14;
      if (x > w - 20) break;
    }
  }
  function barChart(c, w, h) {
    const domain = chartDomain(c), span = domain.max - domain.min;
    const labels = c.labels && c.labels.length ? c.labels : (c.datasets[0] && c.datasets[0].data ? c.datasets[0].data.map(function (_, i) { return String(i + 1); }) : []);
    const pad = { l: 42, r: 10, t: 22, b: 34 };
    const plotW = Math.max(10, w - pad.l - pad.r), plotH = Math.max(10, h - pad.t - pad.b);
    const parts = [svgOpen(c, w, h), '<rect width="100%" height="100%" style="fill:var(--sheet-bg, var(--id-surface-solid))" rx="5"/>'];
    parts.push('<text x="' + (w / 2) + '" y="15" style="fill:' + LABEL_FILL + '" font-size="12" font-weight="600" text-anchor="middle" font-family="sans-serif">' + escapeXml(c.title || chartText("sheet-charting-default-title", "Chart")) + '</text>');
    drawYAxis(parts, pad, plotH, domain, w, gridEnabled(c));
    const zeroY = pad.t + plotH - ((0 - domain.min) / span) * plotH;
    const count = Math.max(labels.length, 1);
    const series = c.datasets.length || 1;
    const groupW = plotW / count;
    const barW = (groupW * 0.7) / series;
    for (let i = 0; i < count; i++) {
      for (let sIdx = 0; sIdx < c.datasets.length; sIdx++) {
        const d = c.datasets[sIdx];
        const v = Number((d.data || [])[i] || 0);
        const valueY = pad.t + plotH - ((v - domain.min) / span) * plotH;
        const y = Math.min(zeroY, valueY);
        const bh = Math.abs(zeroY - valueY);
        const x = pad.l + i * groupW + (groupW * 0.15) + sIdx * barW;
        parts.push('<rect x="' + x + '" y="' + y + '" width="' + Math.max(1, barW - 1) + '" height="' + bh + '" style="fill:' + escapeXml(d.color || "var(--id-accent)") + '"/>');
      }
      if (labels[i] != null) {
        parts.push('<text x="' + (pad.l + i * groupW + groupW / 2) + '" y="' + (pad.t + plotH + 13) + '" style="fill:' + LABEL_FILL + '" font-size="10" text-anchor="middle">' + escapeXml(String(labels[i])) + '</text>');
      }
    }
    if (legendEnabled(c)) drawLegend(parts, c, w, h - 4);
    parts.push('</svg>');
    return parts.join("");
  }
  function lineChart(c, w, h) {
    const domain = chartDomain(c), span = domain.max - domain.min;
    const labels = c.labels && c.labels.length ? c.labels : (c.datasets[0] && c.datasets[0].data ? c.datasets[0].data.map(function (_, i) { return String(i + 1); }) : []);
    const pad = { l: 42, r: 10, t: 22, b: 34 };
    const plotW = Math.max(10, w - pad.l - pad.r), plotH = Math.max(10, h - pad.t - pad.b);
    const parts = [svgOpen(c, w, h), '<rect width="100%" height="100%" style="fill:var(--sheet-bg, var(--id-surface-solid))" rx="5"/>'];
    parts.push('<text x="' + (w / 2) + '" y="15" style="fill:' + LABEL_FILL + '" font-size="12" font-weight="600" text-anchor="middle">' + escapeXml(c.title || chartText("sheet-charting-default-title", "Chart")) + '</text>');
    drawYAxis(parts, pad, plotH, domain, w, gridEnabled(c));
    const count = Math.max(labels.length, 1);
    for (let sIdx = 0; sIdx < c.datasets.length; sIdx++) {
      const d = c.datasets[sIdx];
      const data = d.data || [];
      let pts = [];
      for (let i = 0; i < data.length; i++) {
        const x = pad.l + (data.length === 1 ? plotW / 2 : (i / (count - 1 || 1)) * plotW);
        const y = pad.t + plotH - ((((Number(data[i]) || 0) - domain.min) / span) * plotH);
        pts.push(x + "," + y);
      }
      parts.push('<polyline points="' + pts.join(" ") + '" fill="none" style="stroke:' + escapeXml(d.color || "var(--id-accent)") + '" stroke-width="2"/>');
    }
    for (let i = 0; i < labels.length; i++) {
      const x = pad.l + (count === 1 ? plotW / 2 : (i / (count - 1 || 1)) * plotW);
      parts.push('<text x="' + x + '" y="' + (pad.t + plotH + 13) + '" style="fill:' + LABEL_FILL + '" font-size="10" text-anchor="middle">' + escapeXml(String(labels[i])) + '</text>');
    }
    if (legendEnabled(c)) drawLegend(parts, c, w, h - 4);
    parts.push('</svg>');
    return parts.join("");
  }

  function pieChart(c, w, h) {
    const total = c.datasets.reduce(function (m, d) { return m + (d.data || []).reduce(function (x, v) { return x + (Number(v) || 0); }, 0); }, 0) || 1;
    const cx2 = w / 2, cy2 = h / 2 + 8, r = Math.max(20, Math.min(w, h) / 2 - 34);
    const parts = [svgOpen(c, w, h), '<rect width="100%" height="100%" style="fill:var(--sheet-bg, var(--id-surface-solid))" rx="5"/>'];
    parts.push('<text x="' + (w / 2) + '" y="15" style="fill:' + LABEL_FILL + '" font-size="12" font-weight="600" text-anchor="middle">' + escapeXml(c.title || chartText("sheet-charting-default-title", "Chart")) + '</text>');
    const colors = ["var(--id-accent)", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#06b6d4", "#f97316", "#ec4899"];
    const labels = c.labels && c.labels.length ? c.labels : [];
    let a0 = -Math.PI / 2;
    const slices = [];
    c.datasets.forEach(function (d, s) {
      (d.data || []).forEach(function (v, i) {
        const val = Number(v) || 0;
        if (val <= 0) return;
        const a1 = a0 + (val / total) * 2 * Math.PI;
        const x0 = cx2 + r * Math.cos(a0);
        const y0 = cy2 + r * Math.sin(a0);
        const x1 = cx2 + r * Math.cos(a1);
        const y1 = cy2 + r * Math.sin(a1);
        const large = a1 - a0 > Math.PI ? 1 : 0;
        const color = colors[(s + i) % colors.length];
        parts.push('<path d="M' + cx2 + ',' + cy2 + ' L' + x0 + ',' + y0 + ' A' + r + ',' + r + ' 0 ' + large + ' 1 ' + x1 + ',' + y1 + ' Z" style="fill:' + color + '"/>');
        slices.push({ label: labels[i] || d.label || chartText("sheet-charting-item-number", "Item {n}", { n: i + 1 }), color: color });
        a0 = a1;
      });
    });
    let lx = 10;
    const ly = h - 8;
    for (let i = 0; legendEnabled(c) && i < slices.length && i < 6; i++) {
      parts.push('<rect x="' + lx + '" y="' + (ly - 8) + '" width="8" height="8" style="fill:' + slices[i].color + '"/>');
      parts.push('<text x="' + (lx + 11) + '" y="' + ly + '" style="fill:' + LABEL_FILL + '" font-size="10">' + escapeXml(String(slices[i].label)) + '</text>');
      lx += 11 + String(slices[i].label).length * 6.5 + 10;
      if (lx > w - 20) break;
    }
    parts.push('</svg>');
    return parts.join("");
  }

  function isRealId(value) {
    var text = String(value == null ? "" : value).trim();
    return text !== "" && text !== "current" && text !== "loading";
  }

  function liveSheetId() {
    var inst = null;
    try {
      var D = window.SheetDefaults || {};
      inst = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    } catch (_) {
      inst = null;
    }
    if (inst && inst.loadedSheet && isRealId(inst.loadedSheet.id)) return String(inst.loadedSheet.id);
    if (inst && isRealId(inst.sheetId)) return String(inst.sheetId);
    if (window.SheetCharts && typeof window.SheetCharts.currentSheetId === "function") {
      var current = window.SheetCharts.currentSheetId();
      if (isRealId(current)) return String(current);
    }
    if (window.__LOADED_SHEET && isRealId(window.__LOADED_SHEET.id)) return String(window.__LOADED_SHEET.id);
    try {
      var stored = sessionStorage.getItem("sheet_active_id");
      if (isRealId(stored)) return String(stored);
    } catch (_) {}
    if (isRealId(window.__SHEET_INITIAL_ID)) return String(window.__SHEET_INITIAL_ID);
    return "current";
  }

  function sheetId() {
    return liveSheetId();
  }

  function persistPosition(chart) {
    try {
      return fetch("/api/sheet/chart/position", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: chartSheetId(),
          worksheet_index: wsIndex(),
          chart_id: chart.id,
          position: chart.position,
        }),
      }).catch(function () { return null; });
    } catch (_) {
      return Promise.resolve(null);
    }
  }

  function rowAtY(y) {
    let acc = 0;
    const rows = (grid() && grid().totalRows) || 1000;
    for (let i = 0; i < rows; i++) {
      const h = rh(i);
      if (y < acc + h) return i;
      acc += h;
    }
    return Math.max(0, rows - 1);
  }

  function colAtX(x) {
    let acc = HEADER_W;
    const cols = (grid() && grid().totalCols) || 64;
    for (let i = 0; i < cols; i++) {
      const w = cw(i);
      if (x < acc + w) return i;
      acc += w;
    }
    return Math.max(0, cols - 1);
  }

  function chartSheetId() {
    return liveSheetId();
  }

  function reloadWorkbook() {
    return fetch("/api/sheet/load?id=" + encodeURIComponent(chartSheetId()), { credentials: "same-origin" })
      .then(function (r) { return r.json(); })
      .then(function (sheet) {
        if (sheet && !sheet.error) window.__LOADED_SHEET = sheet;
        (window.SheetCharting && window.SheetCharting.renderAll ? window.SheetCharting.renderAll : renderAll)();
        return sheet;
      })
      .catch(function () { return null; });
  }

  function updateChart(chart, changes) {
    const payload = {
      sheet_id: chartSheetId(),
      worksheet_index: wsIndex(),
      chart_id: chart.id,
    };
    if (changes.chart_type) payload.chart_type = changes.chart_type;
    if (changes.title != null) payload.title = changes.title;
    if (changes.data_range != null) payload.data_range = changes.data_range;
    if (changes.label_range != null) payload.label_range = changes.label_range;
    return fetch("/api/sheet/chart/update", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    })
      .then(function (r) { return r.json(); })
      .then(function (res) {
        if (!res || !res.success) throw new Error((res && res.error) || "update rejected");
        return reloadWorkbook();
      })
      .catch(function (e) {
        if (window.sheetNotify) window.sheetNotify(chartText("sheet-charting-error-update", "Could not update the chart: {error}", { error: e.message }), true);
        return null;
      });
  }

  function makeInteractable(layer, chart) {
    layer.style.pointerEvents = "auto";
    layer.style.cursor = "move";
    layer.tabIndex = 0; layer.setAttribute("role", "group");
    layer.setAttribute("aria-label", chart.title || chartText("sheet-charting-default-title", "Chart"));

    const handle = document.createElement("div");
    handle.className = "ss-chart-resize";
    handle.style.cssText =
      "position:absolute;right:0;bottom:0;width:14px;height:14px;cursor:nwse-resize;" +
      "background:linear-gradient(135deg,transparent 50%,var(--sheet-muted, var(--id-muted)) 50%);" +
      "border-bottom-right-radius: var(--id-radius-sm);";
    layer.appendChild(handle);

    function beginDrag(event, mode) {
      event.preventDefault();
      event.stopPropagation();
      const startX = event.clientX;
      const startY = event.clientY;
      const startLeft = layer.offsetLeft;
      const startTop = layer.offsetTop;
      const startW = layer.offsetWidth;
      const startH = layer.offsetHeight;
      const move = function (ev) {
        const dx = ev.clientX - startX;
        const dy = ev.clientY - startY;
        if (mode === "resize") {
          layer.style.width = Math.max(160, startW + dx) + "px";
          layer.style.height = Math.max(120, startH + dy) + "px";
        } else {
          layer.style.left = Math.max(0, startLeft + dx) + "px";
          layer.style.top = Math.max(0, startTop + dy) + "px";
        }
      };
      const end = function () {
        document.removeEventListener("pointermove", move);
        document.removeEventListener("pointerup", end);
        chart.position = {
          row: rowAtY(layer.offsetTop),
          col: colAtX(layer.offsetLeft),
          width: layer.offsetWidth,
          height: layer.offsetHeight,
        };
        persistPosition(chart);
      };
      document.addEventListener("pointermove", move);
      document.addEventListener("pointerup", end, { once: true });
    }

    layer.addEventListener("pointerdown", function (event) {
      if (event.target === handle) return;
      beginDrag(event, "move");
    });
    handle.addEventListener("pointerdown", function (event) {
      beginDrag(event, "resize");
    });
    layer.title = chartText("sheet-charting-edit-hint-basic", "Double-click to edit");
    const openEditor = function (event) {
      event.preventDefault(); event.stopPropagation();
      if (!window.SheetChartEditor) return;
      window.SheetChartEditor.open(chart, layer, function (changes) { updateChart(chart, changes); });
    };
    layer.addEventListener("dblclick", openEditor);
    layer.addEventListener("keydown", function (event) {
      if (event.target !== layer || ["Enter", " ", "F2"].indexOf(event.key) === -1) return;
      openEditor(event);
    });
  }

  function dataTable(data) {
    const table = document.createElement("table"), caption = document.createElement("caption");
    table.className = "ss-charting-table"; table.style.display = "none";
    caption.textContent = chartText("sheet-charting-data-table", "Chart data"); table.appendChild(caption);
    const head = document.createElement("thead"), headRow = document.createElement("tr"), labelHead = document.createElement("th");
    labelHead.textContent = chartText("sheet-charting-column-label", "Label"); headRow.appendChild(labelHead);
    (data.datasets || []).forEach(function (dataset) {
      const th = document.createElement("th");
      th.textContent = dataset.label || chartText("sheet-charting-value", "Value"); headRow.appendChild(th);
    });
    head.appendChild(headRow); table.appendChild(head);
    const body = document.createElement("tbody");
    (data.labels || []).forEach(function (label, index) {
      const row = document.createElement("tr"), name = document.createElement("th");
      name.textContent = label == null ? String(index + 1) : String(label); row.appendChild(name);
      (data.datasets || []).forEach(function (dataset) {
        const td = document.createElement("td"), value = (dataset.data || [])[index];
        td.textContent = value == null ? "" : String(value); row.appendChild(td);
      });
      body.appendChild(row);
    });
    table.appendChild(body); return table;
  }
  function appendDataTable(layer, data) {
    let table = dataTable(data);
    const toggle = document.createElement("button");
    toggle.type = "button"; toggle.className = "ss-charting-table-toggle";
    let showing = false;
    function sync(visible) {
      showing = visible; table.style.display = visible ? "block" : "none";
      toggle.textContent = chartText(visible ? "sheet-charting-hide-table" : "sheet-charting-show-table", visible ? "Hide data table" : "Show data table");
      toggle.setAttribute("aria-expanded", visible ? "true" : "false");
    }
    sync(false); layer.appendChild(table);
    toggle.addEventListener("click", function (event) { event.stopPropagation(); sync(!showing); });
    layer.appendChild(toggle);
    return function (nextData) { const next = dataTable(nextData); table.replaceWith(next); table = next; sync(showing); };
  }
  function renderChart(c) {
    const g = grid();
    if (!g || !g.bodyInner) return;
    const pos = c.position || { row: 0, col: 0, width: 300, height: 180 };
    const w = pos.width || 300;
    const h = pos.height || 180;
    const layer = document.createElement("div");
    layer.className = "ss-chart-float";
    layer.style.cssText =
      "position:absolute;left:" + cx(pos.col) + "px;top:" + chartRowTop(pos.row) + "px;width:" + w + "px;height:" + h + "px;" +
      "z-index:12;overflow:hidden;border:1px solid var(--sheet-border, var(--id-line));border-radius: var(--id-radius-sm);background:var(--sheet-bg, var(--id-surface-solid));box-shadow:var(--id-shadow-float);pointer-events:none;";
    function chartData() {
      const model = window.SheetChartRefresh?.model(c) || (window.SheetChartingData && typeof window.SheetChartingData.model === "function" ? window.SheetChartingData.model(c) : null);
      return model ? { ...c, labels: model.labels, datasets: model.series } : c;
    }
    function plot(width, height) {
      const data = chartData();
      return c.chart_type === "pie" ? pieChart(data, width, height) : c.chart_type === "line" ? lineChart(data, width, height) : barChart(data, width, height);
    }
    layer.innerHTML = plot(w, h);
    layer.__sheetChart = c;
    const replaceTable = appendDataTable(layer, chartData());
    layer.__redrawSheetChart = function () {
      const svg = layer.querySelector("svg");
      if (svg) svg.outerHTML = plot(layer.offsetWidth || w, layer.offsetHeight || h);
      replaceTable(chartData());
    };
    g.bodyInner.appendChild(layer);
    makeInteractable(layer, c);
    return layer;
  }

  function renderAll() {
    const g = grid();
    if (!g || !g.bodyInner) return;
    g.bodyInner.querySelectorAll(".ss-chart-float").forEach(function (el) {
      const chart = el.__sheetChart;
      const adv = chart && window.SheetCharting && window.SheetCharting.isAdvanced && window.SheetCharting.isAdvanced(chart.chart_type);
      if (adv && el.getAttribute("data-ss-charting-id")) return;
      el.remove();
    });
    const cs = charts();
    for (let i = 0; i < cs.length; i++) {
      if (window.SheetCharting && window.SheetCharting.isAdvanced && window.SheetCharting.isAdvanced(cs[i].chart_type)) continue;
      renderChart(cs[i]);
    }
  }

  function wire() {
    const g = grid();
    if (!g) {
      setTimeout(wire, 100);
      return;
    }
    renderAll();
  }

  window.SheetChartsRender = {
    renderAll: renderAll,
    renderChart: renderChart,
  };

  document.addEventListener("gb-sheet-tab", function () { setTimeout(renderAll, 60); });
  document.addEventListener("gb-sheet-selection", function () { setTimeout(renderAll, 60); });

  document.body.addEventListener("htmx:afterSwap", function (event) {
    const target = event.detail && event.detail.target;
    if (!target || !target.querySelectorAll) return;
    const inputs = target.querySelectorAll('input[name="data_range"]');
    for (let i = 0; i < inputs.length; i++) {
      if (inputs[i].value) continue;
      const range = window.SheetCharts && window.SheetCharts.currentRange
        ? window.SheetCharts.currentRange()
        : null;
      if (range) inputs[i].value = range;
    }
  });

  setTimeout(wire, 0);
})();
