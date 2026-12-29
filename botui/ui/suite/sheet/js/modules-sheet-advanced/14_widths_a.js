"use strict";

(function () {
  const DEFAULT_COL = 96;
  const DEFAULT_ROW = 24;
  const TOUCH_ROW = 44;  
  const MAX_TOUCH_CANVAS = 24000000;
  const HEADER_W = 48;

  const TOUCH_MODE = (function () {
    try {
      return !!(window.matchMedia && (window.matchMedia("(pointer: coarse)").matches ||
        window.matchMedia("(max-width: 760px)").matches));
    } catch (e) { return false; }
  })();
  function defaultRow() { return TOUCH_MODE ? TOUCH_ROW : DEFAULT_ROW; }

  const CHAR_WIDTH_PX = 7;  
  const COL_PADDING_PX = 5;  
  const MIN_COL_PX = 28;
  const POINTS_TO_PX = 96 / 72;  
  const MIN_ROW_PX = 18;

  function charsToPx(chars) {
    const px = chars * CHAR_WIDTH_PX + COL_PADDING_PX;
    return Math.max(MIN_COL_PX, Math.round(px));
  }

  function colPxToChars(px) {
    return Math.round(((px - COL_PADDING_PX) / CHAR_WIDTH_PX) * 100) / 100;
  }

  function pointsToPx(points) {
    return Math.max(MIN_ROW_PX, Math.round(points * POINTS_TO_PX));
  }

  function rowPxToPoints(px) {
    return Math.round((px / POINTS_TO_PX) * 100) / 100;
  }


  let colWidths = null;
  let rowHeights = null;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function i18nText(key, fallback) {
    return window.SheetI18n && typeof window.SheetI18n.t === "function"
      ? window.SheetI18n.t(key, fallback)
      : fallback;
  }

  const wsIndex = window.SheetCore.wsIndex;

  function apply() {
    const sheet = window.__LOADED_SHEET;
    const g = grid();
    if (g && TOUCH_MODE) {
      const maxRows = Math.floor(MAX_TOUCH_CANVAS / defaultRow());
      if (g.totalRows > maxRows) g.totalRows = maxRows;
    }
    colWidths = {};
    rowHeights = {};
    if (sheet && sheet.worksheets && sheet.worksheets[wsIndex()]) {
      const ws = sheet.worksheets[wsIndex()];
      if (ws.column_widths) {
        for (const k in ws.column_widths) {
          const idx = parseInt(k, 10);
          const chars = Number(ws.column_widths[k]);
          if (!isNaN(idx) && isFinite(chars)) colWidths[idx] = charsToPx(chars);
        }
      }
      if (ws.row_heights) {
        for (const k in ws.row_heights) {
          const idx = parseInt(k, 10);
          const points = Number(ws.row_heights[k]);
          if (!isNaN(idx) && isFinite(points)) rowHeights[idx] = pointsToPx(points);
        }
      }
      // Hidden axes take no viewport space. Their user sizes remain in the
      // worksheet so revealing an axis restores its original geometry.
      (ws.hidden_columns || []).forEach(function (index) { colWidths[index] = 0; });
      (ws.hidden_rows || []).forEach(function (index) { rowHeights[index] = 0; });
    }
    if (g && g.bodyInner) {
      g.bodyInner.style.width = totalColWidth() + "px";
      g.bodyInner.style.height = totalBodyHeight(g) + "px";
    }
  }

  function colWidth(idx) {
    return colWidths && colWidths[idx] != null ? colWidths[idx] : DEFAULT_COL;
  }

  function rowHeight(idx) {
    return rowHeights && rowHeights[idx] != null ? rowHeights[idx] : defaultRow();
  }

  function totalBodyHeight(g) {
    const n = g ? g.totalRows : 1000;
    const base = defaultRow();
    let h = n * base;
    if (rowHeights) {
      for (const k in rowHeights) {
        const idx = parseInt(k, 10);
        if (!isNaN(idx) && idx < n) h += rowHeights[idx] - base;
      }
    }
    return h;
  }

  function rowTop(idx) {
    const n = Math.max(0, Math.floor(Number(idx) || 0));
    const base = defaultRow();
    let t = n * base;
    if (rowHeights) {
      for (const k in rowHeights) {
        const r = parseInt(k, 10);
        if (!isNaN(r) && r < n) t += rowHeights[r] - base;
      }
    }
    return t;
  }

  function rowAt(y) {
    const g = grid();
    const n = g ? g.totalRows : 1000;
    if (!rowHeights || Object.keys(rowHeights).length === 0) {
      const base = defaultRow();
      return Math.max(0, Math.min(Math.max(0, n - 1), Math.floor((Number(y) || 0) / base)));
    }
    let lo = 0, hi = n - 1, row = 0;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (rowTop(mid) <= y) { row = mid; lo = mid + 1; }
      else { hi = mid - 1; }
    }
    return row;
  }

  function colX(idx) {
    const n = Math.max(0, Math.floor(Number(idx) || 0));
    let x = HEADER_W + n * DEFAULT_COL;
    if (colWidths) {
      for (const k in colWidths) {
        const c = parseInt(k, 10);
        if (!isNaN(c) && c < n) x += colWidths[c] - DEFAULT_COL;
      }
    }
    return x;
  }

  function totalColWidth() {
    const g = grid();
    const n = g ? g.totalCols : 26;
    let w = HEADER_W + n * DEFAULT_COL;
    if (colWidths) {
      for (const k in colWidths) {
        const c = parseInt(k, 10);
        if (!isNaN(c) && c < n) w += colWidths[c] - DEFAULT_COL;
      }
    }
    return w;
  }

  function computeVisibleColRange(g) {
    const viewLeft = g.scrollLeft || 0;
    const viewRight = viewLeft + (g.viewportWidth || 0);
    const colXOf = g.colXOf || function (c) { return HEADER_W + c * colWidth(c); };
    const colWidthOf = g.colWidthOf || colWidth;
    let lo = 0;
    let hi = g.totalCols - 1;
    let start = 0;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (colXOf(mid) < viewLeft) { start = mid; lo = mid + 1; }
      else { hi = mid - 1; }
    }
    start = Math.max(0, start);
    let end = start + 1;
    for (let c = start; c < g.totalCols; c++) {
      const x = colXOf(c);
      const w = colWidthOf(c);
      if (x <= viewRight) end = c + 1;
      else break;
    }
    return { start: start, end: Math.min(g.totalCols, end) };
  }

  function patchRender() {
    const g = grid();
    if (!g || g.__widthsPatched) return;
    g.__widthsPatched = true;

    g.colWidth = function (idx) { return colWidth(idx); };
    g.rowHeight = function (idx) { return rowHeight(idx); };
    g.colX = function (idx) { return colX(idx); };

    const origIH = g.renderHeaders.bind(g);
    g.renderHeaders = function () {
      origIH();
      const h = g.headerRow;
      if (!h) return;
      h.innerHTML = "";
      const corner = document.createElement("div");
      corner.style.cssText = "width:" + HEADER_W + "px;flex-shrink:0;";
      h.appendChild(corner);
      const cols = g.visibleColRange ? g.visibleColRange() : { start: 0, end: g.totalCols };
      for (let c = cols.start; c < cols.end; c++) {
        if (colWidth(c) === 0) continue;
        const hd = document.createElement("div");
        hd.className = "ss-col-head";
        hd.dataset.col = c;
        hd.tabIndex = 0;
        hd.setAttribute("role", "columnheader");
        hd.setAttribute("aria-colindex", String(c + 1));
        hd.textContent = g.colName ? g.colName(c) : String.fromCharCode(65 + c);
        hd.title = i18nText("sheet-resize-grip-column", "Drag to resize column");
        hd.setAttribute("aria-label", hd.textContent + " — " + i18nText("sheet-resize-grip-column", "Drag to resize column"));
        hd.style.cssText =
          "position:absolute;left:" + colX(c) + "px;width:" + colWidth(c) + "px;background:var(--sheet-bg, var(--id-ink));color:var(--sheet-muted, var(--id-gray-400));text-align:center;line-height:" + defaultRow() + "px;font-size:var(--id-text-xs);" +
          "border-right:1px solid var(--sheet-border, var(--id-ink));flex-shrink:0;box-sizing:border-box;";
        h.appendChild(hd);
      }
      g.headerColPool = [];
      if (window.SheetSort && typeof window.SheetSort.refreshHandles === "function") {
        window.SheetSort.refreshHandles();
      }
      if (window.SheetFilter && typeof window.SheetFilter.renderHeads === "function") {
        window.SheetFilter.renderHeads();
      }
    };

    g.renderRow = function (row) {
      if (rowHeight(row) === 0) return;
      const cols = g.visibleColRange ? g.visibleColRange() : { start: 0, end: g.totalCols };
      for (let c = cols.start; c < cols.end; c++) {
        if (colWidth(c) === 0) continue;
        const ref = (g.colName ? g.colName(c) : String.fromCharCode(65 + c)) + (row + 1);
        const key = row + "," + c;
        const cellData = g.cells.get(key);
        const value = cellData && cellData.value !== null && cellData.value !== undefined
          ? String(cellData.value) : "";
        const formula = cellData ? (cellData.formula || "") : "";
        const node = g.getOrCreateNode();
        if (!node) continue;
        node.style.display = "block";
        node.dataset.ref = ref;
        node.dataset.row = row;
        node.dataset.col = c;
        node.dataset.formula = formula;
        node.textContent = value;
        window.SheetDefaults?.syncCellLines?.(node, value);
        node.style.left = (g.colX(c)) + "px";
        node.style.top = rowTop(row) + "px";
        node.style.width = colWidth(c) + "px";
        node.style.height = rowHeight(row) + "px";
        node.style.fontWeight = "";
        node.style.fontStyle = "";
        node.style.textDecoration = "";
        node.style.fontFamily = "";
        node.style.fontSize = TOUCH_MODE ? "var(--id-text-sm)" : "12px";
        node.style.color = "var(--sheet-fg, #f8fafc)";
        node.style.backgroundColor = "var(--sheet-bg, #0f172a)";
        if (g.applyCellStyle) g.applyCellStyle(node, cellData);
        var condStyle = g.conditionalStyleFor ? g.conditionalStyleFor(row, c, cellData) : null;
        if (condStyle && g.applyCellStyle) g.applyCellStyle(node, { style: condStyle });
        var fmtColor = g.formatColorFor ? g.formatColorFor(cellData, value) : null;
        if (fmtColor) node.style.color = fmtColor;
        if (g.editingCell !== node) {
          node.contentEditable = "false";
          node.style.outline = "none";
          node.style.zIndex = "1";
        }
        if (g.updateCellA11y) g.updateCellA11y(node, row, c, cellData);
      }
    };

  }

  // Require the server to acknowledge the edit before changing the grid.
  function unhideOptions(menu, makeButton, isColumn, index) {
    const sheet = window.__LOADED_SHEET;
    const tab = wsIndex();
    const ws = sheet && sheet.worksheets && sheet.worksheets[tab];
    if (!ws || !sheet.id) return;
    const field = isColumn ? "hidden_columns" : "hidden_rows";
    const hidden = ws[field];
    const protection = ws.protection;
    if (!Array.isArray(hidden) || !hidden.length) return;
    if (protection && protection.protected &&
        !(isColumn ? protection.allow_format_columns : protection.allow_format_rows)) return;
    const g = grid();
    [index - 1, index + 1].forEach(function (target) {
      if (target < 0 || !hidden.includes(target)) return;
      const label = isColumn ? i18nText("sheet-unhide-column", "Unhide column")
        : i18nText("sheet-unhide-row", "Unhide row");
      const name = isColumn && g && g.colName ? g.colName(target) : String(target + 1);
      menu.appendChild(makeButton(label + " " + name, async function () {
        if (window.__LOADED_SHEET !== sheet || wsIndex() !== tab || sheet.worksheets[tab] !== ws) return;
        const body = { sheet_id: sheet.id, worksheet_index: tab, unhide: true };
        body[isColumn ? "col" : "row"] = target;
        try {
          const send = window.GBSession && window.GBSession.fetch
            ? window.GBSession.fetch.bind(window.GBSession) : window.fetch.bind(window);
          const response = await send("/api/sheet/resize", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body)
          });
          if (!response.ok) throw new Error();
          const result = await response.json();
          if (result.success !== true || result.id !== sheet.id) throw new Error();
          if (window.__LOADED_SHEET !== sheet || sheet.worksheets[tab] !== ws) return;
          ws[field] = (ws[field] || []).filter(function (value) { return value !== target; });
          if (wsIndex() !== tab || grid() !== g) return;
          g.lastRenderedRange = null;
          g.lastSuccessRange = null;
          window.SheetWidths.apply();
          g.requestRange();
        } catch (_) {
          if (window.__LOADED_SHEET === sheet && window.sheetNotify) {
            window.sheetNotify(i18nText("sheet-unhide-failed", "Could not unhide this row or column."), true);
          }
        }
      }));
    });
  }

  var _I = window.__SheetWidths = window.__SheetWidths || {};
  _I.unhideOptions = unhideOptions;
  _I.grid = grid; _I.wsIndex = wsIndex; _I.apply = apply; _I.patchRender = patchRender;
  _I.colWidth = colWidth; _I.rowHeight = rowHeight; _I.colX = colX; _I.rowTop = rowTop; _I.rowAt = rowAt;
  _I.computeVisibleColRange = computeVisibleColRange;
  _I.totalColWidth = totalColWidth; _I.charsToPx = charsToPx; _I.pointsToPx = pointsToPx;
  _I.colPxToChars = colPxToChars; _I.rowPxToPoints = rowPxToPoints;
  _I.getColWidths = function(){return colWidths;}; _I.getRowHeights = function(){return rowHeights;};
})();
