"use strict";
(function () {
  const COL_WIDTH = 96;
  const ROW_HEIGHT = 24;
  const HEADER_WIDTH = 48;
  let hostEl = null;
  let grid = null;
  let sel = null;
  let anchor = null;
  let dragging = false;
  let fillDragging = false;
  let fillMode = "series";
  let fillTooltip = null;
  let rangeBox = null;
  let fillHandle = null;
  let tabBar = null;
  let multiRanges = [];
  let multiBoxes = [];
  function colName(idx) {
    let n = idx + 1;
    let s = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }
  function tr(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    var text = window.gbT(key, fallback, params || {});
    return text == null ? fallback : String(text);
  }
  function currentSheetId() {
    var D = window.SheetDefaults;
    if (D && D.currentSheetId) return D.currentSheetId();
    var inst = D && D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    if (inst) {
      if (inst.loadedSheet && inst.loadedSheet.id) return inst.loadedSheet.id;
      if (inst.sheetId) return inst.sheetId;
    }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return window.__LOADED_SHEET.id;
    if (window.__SHEET_INITIAL_ID) return window.__SHEET_INITIAL_ID;
    return "current";
  }

  function colIdx(name) {
    let n = 0;
    const text = String(name || "").toUpperCase();
    for (let i = 0; i < text.length; i++) n = n * 26 + (text.charCodeAt(i) - 64);
    return n - 1;
  }

  function filterColumns() {
    const columns = new Set();
    const sheet = window.__LOADED_SHEET;
    const ws = sheet && sheet.worksheets && sheet.worksheets[wsIndex()];
    if (!ws) return columns;
    const addRange = function (range) {
      const m = String(range || "").match(/^([A-Za-z]+)(\d+)?(?::([A-Za-z]+)(\d+)?)?$/);
      if (!m) return;
      const first = colIdx(m[1]);
      const last = m[3] ? colIdx(m[3]) : first;
      for (let c = Math.min(first, last); c <= Math.max(first, last); c++) columns.add(c);
    };
    addRange(ws.autofilter);
    (ws.tables || []).forEach(function (table) {
      const first = Number(table.start_col);
      const last = Number(table.end_col);
      if (!isFinite(first) || !isFinite(last)) return;
      for (let c = Math.min(first, last); c <= Math.max(first, last); c++) columns.add(c);
    });
    if (!columns.size && window.SheetColumnFallback) {
      const grid = _I && typeof _I.grid === "function" ? _I.grid() : window.SheetVirtualGrid;
      window.SheetColumnFallback.columns(columns, grid, ws);
    }
    return columns;
  }
  function api() {
    return window.SheetAPI || null;
  }

  function wsIndex() {
    try {
      const v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function normalize(r1, c1, r2, c2) {
    return {
      startRow: Math.min(r1, r2),
      startCol: Math.min(c1, c2),
      endRow: Math.max(r1, r2),
      endCol: Math.max(c1, c2),
    };
  }

  function setSelection(r1, c1, r2, c2) {
    sel = normalize(r1, c1, r2, c2);
    positionRangeBox();
    positionFillHandle();
    document.dispatchEvent(new CustomEvent("gb-sheet-selection", { detail: sel, bubbles: true }));
  }

  function rangeKey(r1, c1, r2, c2) {
    return [r1, c1, r2, c2].join(",");
  }

  function addMultiRange(r1, c1, r2, c2) {
    const norm = normalize(r1, c1, r2, c2);
    const key = rangeKey(norm.startRow, norm.startCol, norm.endRow, norm.endCol);
    const existing = multiRanges.findIndex(function (r) {
      return rangeKey(r.startRow, r.startCol, r.endRow, r.endCol) === key;
    });
    if (existing >= 0) {
      multiRanges.splice(existing, 1);
    } else {
      multiRanges.push(norm);
    }
    positionMultiOverlays();
    clearSelectionOnly();
  }

  function positionMultiOverlays() {
    if (!grid || !grid.bodyInner) return;
    ensureOverlays();
    while (multiBoxes.length < multiRanges.length) {
      const box = document.createElement("div");
      box.className = "ss-range-box";
      box.style.cssText = "position:absolute;border:1px solid #38bdf8;background:color-mix(in srgb, var(--id-accent) 8%, transparent);pointer-events:none;z-index:10;display:none;";
      grid.bodyInner.appendChild(box);
      multiBoxes.push(box);
    }
    for (let i = 0; i < multiBoxes.length; i++) {
      const box = multiBoxes[i];
      const r = multiRanges[i];
      if (!r) { box.style.display = "none"; continue; }
      box.style.display = "block";
      box.style.left = (cx(r.startCol) - 1) + "px";
      box.style.top = (rTop(r.startRow) - 1) + "px";
      box.style.width = (cx(r.endCol) + cw(r.endCol) - cx(r.startCol) + 2) + "px";
      box.style.height = ((rTop(r.endRow + 1) - rTop(r.startRow)) + 2) + "px";
    }
  }

  function clearSelectionOnly() {
    sel = null;
    if (rangeBox) rangeBox.style.display = "none";
    if (fillHandle) fillHandle.style.display = "none";
  }
  function clearMultiSelection() {
    multiRanges = [];
    if (multiBoxes) {
      for (const box of multiBoxes) { if (box.isConnected) box.remove(); }
      multiBoxes = [];
    }
  }
  function clearSelection() {
    clearSelectionOnly();
    clearMultiSelection();
  }

  window.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && multiRanges.length > 0 && !e.ctrlKey && !e.metaKey) {
      clearMultiSelection();
      document.dispatchEvent(new CustomEvent("gb-sheet-multirange", { detail: [], bubbles: true }));
    }
  });

  function cellValue(r, c) {
    const d = grid.cells.get(r + "," + c);
    if (!d) return "";
    return d.value != null ? String(d.value) : d.formula || "";
  }

  function cw(idx) {
    if (window.SheetCore && window.SheetCore.colWidth) return window.SheetCore.colWidth(idx);
    return COL_WIDTH;
  }

  function cx(idx) {
    if (window.SheetCore && window.SheetCore.colX) return window.SheetCore.colX(idx);
    return HEADER_WIDTH + idx * COL_WIDTH;
  }

  function rTop(idx) {
    if (window.SheetCore && window.SheetCore.rowTop) return window.SheetCore.rowTop(idx);
    return idx * ROW_HEIGHT;
  }
  function rH(idx) {
    if (window.SheetCore && window.SheetCore.rowHeight) return window.SheetCore.rowHeight(idx);
    return ROW_HEIGHT;
  }
  function rowAt(y) {
    if (window.SheetCore && window.SheetCore.rowAt) return window.SheetCore.rowAt(y);
    return Math.max(0, Math.floor(y / ROW_HEIGHT));
  }

  function cellFromEvent(e) {
    if (!grid || !grid.bodyInner) return null;
    let p = e;
    if (e.changedTouches && e.changedTouches.length) p = e.changedTouches[0];
    else if (e.touches && e.touches.length) p = e.touches[0];
    const rect = grid.bodyInner.getBoundingClientRect();
    const xAbs = p.clientX - rect.left;
    const y = p.clientY - rect.top;
    let lo = 0;
    let hi = grid.totalCols - 1;
    let col = 0;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (cx(mid) <= xAbs) { col = mid; lo = mid + 1; }
      else { hi = mid - 1; }
    }
    const row = rowAt(y);
    if (row < 0 || col < 0) return null;
    return { row: Math.min(row, grid.totalRows - 1), col: Math.min(col, grid.totalCols - 1) };
  }

  function positionRangeBox() {
    if (!rangeBox || !sel) return;
    rangeBox.style.display = "block";
    rangeBox.style.left = (cx(sel.startCol) - 1) + "px";
    rangeBox.style.top = (rTop(sel.startRow) - 1) + "px";
    rangeBox.style.width = (cx(sel.endCol) + cw(sel.endCol) - cx(sel.startCol) + 2) + "px";
    rangeBox.style.height = ((rTop(sel.endRow + 1) - rTop(sel.startRow)) + 2) + "px";
  }

  function positionFillHandle() {
    if (!fillHandle || !sel) return;
    fillHandle.style.display = "block";
    fillHandle.style.left = (cx(sel.endCol) + cw(sel.endCol) - 5) + "px";
    fillHandle.style.top = (rTop(sel.endRow + 1) - 5) + "px";
  }

  function ensureOverlays() {
    if (!grid || !grid.bodyInner) return;
    if (!rangeBox || !rangeBox.isConnected) {
      rangeBox = document.createElement("div");
      rangeBox.className = "ss-range-box";
      rangeBox.style.cssText = "position:absolute;border:2px solid var(--id-accent);background:color-mix(in srgb, var(--id-accent) 10%, transparent);pointer-events:none;z-index:11;display:none;";
      grid.bodyInner.appendChild(rangeBox);
    }
    if (!fillHandle || !fillHandle.isConnected) {
      fillHandle = document.createElement("div");
      fillHandle.className = "ss-fill-handle";
      fillHandle.style.cssText = "position:absolute;width:9px;height:9px;background:var(--id-accent);border:1px solid var(--id-surface-solid);cursor:crosshair;z-index:14;display:none;";
      grid.bodyInner.appendChild(fillHandle);
      fillHandle.addEventListener("pointerdown", onFillStart);
      fillHandle.addEventListener("touchstart", onFillStart);
    }
  }

  function onCellMDown(e) {
    const t = e.target;
    if (!t || !t.classList || !t.classList.contains("vg-cell")) return;
    const r = parseInt(t.dataset.row, 10);
    const c = parseInt(t.dataset.col, 10);
    if (isNaN(r) || isNaN(c)) return;
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      addMultiRange(r, c, r, c);
      setSelection(r, c, r, c);
      document.dispatchEvent(new CustomEvent("gb-sheet-multirange", { detail: multiRanges.slice(), bubbles: true }));
      return;
    }
    if (e.shiftKey && sel) {
      setSelection(sel.startRow, sel.startCol, r, c);
    } else {
      if (window.SheetSelect && window.SheetSelect.clearRowHeaderHighlight) {
        window.SheetSelect.clearRowHeaderHighlight();
      }
      anchor = { row: r, col: c };
      setSelection(r, c, r, c);
    }
    dragging = true;
    document.addEventListener("mousemove", onDrag, true);
    document.addEventListener("mouseup", onDragEnd, true);
    document.addEventListener("pointermove", onDrag, true);
    document.addEventListener("pointerup", onDragEnd, true);
  }

  function onDrag(e) {
    if (!dragging || !anchor) return;
    const pt = cellFromEvent(e);
    if (pt) {
      if (e.ctrlKey || e.metaKey) {
        addMultiRange(anchor.row, anchor.col, pt.row, pt.col);
        document.dispatchEvent(new CustomEvent("gb-sheet-multirange", { detail: multiRanges.slice(), bubbles: true }));
      } else {
        setSelection(anchor.row, anchor.col, pt.row, pt.col);
      }
    }
  }

  function onDragEnd() {
    if (!dragging) return;
    dragging = false;
    document.removeEventListener("mousemove", onDrag, true);
    document.removeEventListener("mouseup", onDragEnd, true);
    document.removeEventListener("pointermove", onDrag, true);
    document.removeEventListener("pointerup", onDragEnd, true);
    if (grid && sel) grid.selectCell(sel.endRow, sel.endCol, false, true);
  }

  function onFillStart(e) {
    if (fillDragging) return;
    e.preventDefault();
    e.stopPropagation();
    fillDragging = true;
    document.addEventListener("mousemove", onFillDrag, true);
    document.addEventListener("mouseup", onFillEnd, true);
    document.addEventListener("pointermove", onFillDrag, true);
    document.addEventListener("pointerup", onFillEnd, true);
    document.addEventListener("touchmove", onFillDrag, true);
    document.addEventListener("touchend", onFillEnd, true);
  }

  function onFillDrag(e) {
    if (!fillDragging || !sel) return;
    const pt = cellFromEvent(e);
    if (!pt) return;
    fillMode = e.shiftKey ? "copy" : "series";
    const r = Math.max(sel.endRow, pt.row);
    const c = Math.max(sel.endCol, pt.col);
    highlightFillPreview(r, c);
    showFillTooltip(r, c);
  }

  function showFillTooltip(r, c) {
    if (!fillTooltip) return;
    var plan = window.SheetClipboard && window.SheetClipboard.previewFill
      ? window.SheetClipboard.previewFill(r, c, fillMode)
      : null;
    var mode = fillMode === "copy"
      ? tr("sheet-fill-copy", "Copy")
      : tr("sheet-fill-series", "Series");
    fillTooltip.style.display = "block";
    fillTooltip.style.left = (cx(sel.endCol) + 14) + "px";
    fillTooltip.style.top = (rTop(sel.endRow) + 18) + "px";
    fillTooltip.textContent = window.SheetClipboard && window.SheetClipboard.describeFillPreview
      ? window.SheetClipboard.describeFillPreview(fillMode, plan)
      : mode;
  }

  function highlightFillPreview(r, c) {
    const preview = document.getElementById("ss-fill-preview");
    if (preview) {
      preview.style.display = "block";
      preview.style.left = (cx(sel.endCol) - 1) + "px";
      preview.style.top = (rTop(sel.endRow) - 1) + "px";
      preview.style.width = (cx(c) + cw(c) - cx(sel.endCol) + 2) + "px";
      preview.style.height = ((rTop(r + 1) - rTop(sel.endRow)) + 2) + "px";
    }
  }

  function onFillEnd(e) {
    if (!fillDragging) return;
    fillDragging = false;
    document.removeEventListener("mousemove", onFillDrag, true);
    document.removeEventListener("mouseup", onFillEnd, true);
    document.removeEventListener("pointermove", onFillDrag, true);
    document.removeEventListener("pointerup", onFillEnd, true);
    document.removeEventListener("touchmove", onFillDrag, true);
    document.removeEventListener("touchend", onFillEnd, true);
    const preview = document.getElementById("ss-fill-preview");
    if (preview) preview.style.display = "none";
    if (fillTooltip) fillTooltip.style.display = "none";
    const pt = cellFromEvent(e);
    if (!pt || !sel) return;
    if (window.SheetCore && window.SheetCore.applyFill) {
      window.SheetCore.applyFill(pt.row, pt.col, e.shiftKey ? "copy" : "series");
    }
  }

  function ensureFillPreview() {
    if (!document.getElementById("ss-fill-preview")) {
      const p = document.createElement("div");
      p.id = "ss-fill-preview";
      p.style.cssText = "position:absolute;border:2px dashed var(--id-accent);pointer-events:none;z-index:13;display:none;";
      if (grid && grid.bodyInner) grid.bodyInner.appendChild(p);
    }
    if (!fillTooltip || !fillTooltip.isConnected) {
      fillTooltip = document.createElement("div");
      fillTooltip.id = "ss-fill-tooltip";
      fillTooltip.setAttribute("role", "status");
      fillTooltip.setAttribute("aria-live", "polite");
      fillTooltip.style.cssText = "position:absolute;pointer-events:none;z-index:15;display:none;padding:2px 6px;border-radius: var(--id-radius-sm);background:var(--id-ink);color:var(--id-paper);font-size:var(--text-2xs);white-space:nowrap;";
      if (grid && grid.bodyInner) grid.bodyInner.appendChild(fillTooltip);
    }
  }

  function bindGridEvents() {
    if (!grid || !grid.bodyInner) return;
    if (grid.bodyInner.__saBound) return;
    grid.bodyInner.__saBound = true;
    grid.bodyInner.addEventListener("pointerdown", onCellMDown, true);
  }

  function wire() {
    grid = window.SheetVirtualGrid;
    if (!grid || !grid.bodyInner) {
      setTimeout(wire, 100);
      return;
    }
    if (!hostEl) {
    var inst = window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance ? window.SheetDefaults.getActiveSheetInstance() : null;
    hostEl = (inst && inst.host) || document.querySelector("#sheet-content");
  }
    ensureOverlays();
    ensureFillPreview();
    bindGridEvents();
    if (hostEl) {
      if (!tabBar || !tabBar.isConnected) {
        tabBar = document.createElement("div");
        tabBar.className = "ss-tab-bar";
        tabBar.style.cssText = "display:flex;gap:4px;align-items:center;padding:6px 12px;background:var(--sheet-bg, var(--id-ink));border-top:1px solid var(--sheet-border, var(--id-ink));flex-shrink:0;overflow-x:auto;";
        hostEl.appendChild(tabBar);
      }
    }
    if (window.SheetCore) {
      window.SheetCore.setTabBar(tabBar);
      if (window.SheetCore.renderTabBar) window.SheetCore.renderTabBar();
    }
  }

  var _I = window.__SheetCore01 = window.__SheetCore01 || {};
  _I.grid = function () { return grid; };
  _I.getGrid = function () { return grid; };
  _I.setGrid = function (g) { grid = g; };
  _I.getHost = function () { return hostEl; };
  _I.setHost = function (h) { hostEl = h; };
  _I.getTabBar = function () { return tabBar; };
  _I.setTabBar = function (t) { tabBar = t; };
  _I.sel = function () { return sel; };
  _I.multiRanges = function () { return multiRanges.slice(); };
  _I.setSelection = setSelection;
  _I.clearSelection = clearSelection;
  _I.addMultiRange = addMultiRange;
  _I.wire = wire;
  _I.currentSheetId = currentSheetId;
  _I.colName = colName;
  _I.cellValue = cellValue;
  _I.api = api;
  _I.wsIndex = wsIndex;
  _I.filterColumns = filterColumns;
})();
