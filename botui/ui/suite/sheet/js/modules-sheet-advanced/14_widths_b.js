"use strict";
(function () {
  var _I = window.__SheetWidths || {};
  function grid(){return _I.grid?_I.grid():null;}
  var wsIndex=_I.wsIndex, apply=_I.apply, patchRender=_I.patchRender, colWidth=_I.colWidth, rowHeight=_I.rowHeight;
  var colX=_I.colX, rowTop=_I.rowTop, rowAt=_I.rowAt, computeVisibleColRange=_I.computeVisibleColRange;
  var totalColWidth=_I.totalColWidth, charsToPx=_I.charsToPx, pointsToPx=_I.pointsToPx, colPxToChars=_I.colPxToChars, rowPxToPoints=_I.rowPxToPoints;

  function wire() {
    const g = grid();
    if (!g) {
      setTimeout(wire, 100);
      return;
    }
    apply();
    patchRender();
    g.render();
    if (g.renderHeaders) g.renderHeaders();
    if (window.SheetSort && window.SheetSort.refreshHandles) window.SheetSort.refreshHandles();
    if (window.SheetFilter && window.SheetFilter.renderHeads) window.SheetFilter.renderHeads();
    wireDragResize();
  }

  function sheetId() {
    return (window.__SHEET_INITIAL_ID) || "current";
  }

  function persistResize(payload) {
    const body = Object.assign({ sheet_id: sheetId(), worksheet_index: wsIndex() }, payload);
    fetch("/api/sheet/resize", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).catch(function (err) {
      console.error("[gb-sheet] Failed to persist column width:", err);
    });
  }

  function setColWidth(idx, w) {
    if (!_I.getColWidths()) _I.apply();
    _I.getColWidths()[idx] = Math.max(24, Math.round(w));
    if (window.SheetWidths && window.SheetWidths.onResize) window.SheetWidths.onResize(idx, null);
    const g = grid();
    if (!g) return;
    if (g.bodyInner) g.bodyInner.style.width = totalColWidth() + "px";
    g.lastRenderedRange = null;
    if (g.render) g.render();
    if (g.renderHeaders) g.renderHeaders();
  }

  function setRowHeight(idx, h) {
    if (!_I.getRowHeights()) _I.apply();
    _I.getRowHeights()[idx] = Math.max(12, Math.round(h));
    if (window.SheetWidths && window.SheetWidths.onResize) window.SheetWidths.onResize(null, idx);
    const g = grid();
    if (!g) return;
    if (g.bodyInner) g.bodyInner.style.height = totalRowHeight() + "px";
    g.lastRenderedRange = null;
    if (g.render) g.render();
  }

  function totalRowHeight() {
    const g = grid();
    const n = g ? g.totalRows : 1000;
    let h = 0;
    for (let r = 0; r < n; r++) h += rowHeight(r);
    return h;
  }

  const RESIZE_GRIP = 8;

  function headerColIndex(el, x) {
    const g = grid();
    if (!g || !el) return -1;
    const headRect = g.headerRow.getBoundingClientRect();
    const headLeft = headRect.left;
    if (x < headLeft + colX(0)) return -1;
    const xLocal = x - headLeft;
    for (let c = 0; c < g.totalCols; c++) {
      const end = colX(c) + colWidth(c);
      if (Math.abs(xLocal - end) <= RESIZE_GRIP) return c;
    }
    return -1;
  }

  function rowHeaderIndex(el, y) {
    if (!el || !el.classList || !el.classList.contains("ss-row-header")) return -1;
    if (el.dataset.row === undefined) return -1;
    const r = parseInt(el.dataset.row, 10);
    if (isNaN(r)) return -1;
    const e = el.getBoundingClientRect();
    if (Math.abs(y - e.bottom) <= RESIZE_GRIP) return r;
    if (Math.abs(y - e.top) <= RESIZE_GRIP && r > 0) return r - 1;
    return -1;
  }

  function wireDragResize() {
    const g = grid();
    if (!g) { setTimeout(wireDragResize, 100); return; }
    if (g.__dragWired) return;
    if (!g.headerRow || !g.headerRow.addEventListener || !g.bodyInner || !g.bodyInner.addEventListener) {
      setTimeout(wireDragResize, 100);
      return;
    }
    g.__dragWired = true;

    const root = g.root || document;
    let mode = null;
    let startX = 0, startY = 0, startW = 0, startH = 0, index = -1;

    function endDrag(e) {
      e.preventDefault();
      document.removeEventListener("pointermove", onMove);
      document.removeEventListener("pointerup", endDrag);
      if (mode === "col" && index >= 0)
        persistResize({ col: index, width: colPxToChars(colWidth(index)) });
      if (mode === "row" && index >= 0)
        persistResize({ row: index, height: rowPxToPoints(rowHeight(index)) });
      window.__GB_SHEET_RESIZED_AT = Date.now();
      mode = null; index = -1;
    }

    function onMove(e) {
      e.preventDefault();
      if (mode === "col" && index >= 0) {
        setColWidth(index, startW + (e.clientX - startX));
      } else if (mode === "row" && index >= 0) {
        setRowHeight(index, startH + (e.clientY - startY));
      }
    }

    g.headerRow.addEventListener("pointerdown", function (e) {
      const col = headerColIndex(e.target, e.clientX);
      if (col < 0) return;
      e.preventDefault();
      e.stopPropagation();
      mode = "col"; index = col;
      startX = e.clientX; startW = colWidth(col);
      document.addEventListener("pointermove", onMove);
      document.addEventListener("pointerup", endDrag);
    });

    g.bodyInner.addEventListener("pointerdown", function (e) {
      const row = rowHeaderIndex(e.target, e.clientY);
      if (row < 0) return;
      e.preventDefault();
      e.stopPropagation();
      mode = "row"; index = row;
      startY = e.clientY; startH = rowHeight(row);
      document.addEventListener("pointermove", onMove);
      document.addEventListener("pointerup", endDrag);
    });

    g.headerRow.addEventListener("pointermove", function (e) {
      if (mode) return;
      const col = headerColIndex(e.target, e.clientX);
      g.headerRow.style.cursor = col >= 0 ? "col-resize" : "default";
    });
    g.headerRow.addEventListener("mouseleave", function () {
      g.headerRow.style.cursor = "default";
    });
    g.bodyInner.addEventListener("pointermove", function (e) {
      if (mode) return;
      const headers = g.bodyInner.querySelectorAll(".ss-row-header");
      headers.forEach(function (h) {
        const rp = parseInt(h.dataset.row, 10);
        if (isNaN(rp)) { h.style.cursor = "default"; return; }
        const rect = h.getBoundingClientRect();
        const near =
          Math.abs(e.clientY - rect.bottom) <= RESIZE_GRIP ||
          (Math.abs(e.clientY - rect.top) <= RESIZE_GRIP && rp > 0);
        h.style.cursor = near ? "row-resize" : "default";
      });
    });
    g.bodyInner.addEventListener("mouseleave", function () {
      const headers = g.bodyInner.querySelectorAll(".ss-row-header");
      headers.forEach(function (h) { h.style.cursor = "default"; });
      g.bodyInner.style.cursor = "default";
    });
  }

  _I.wireDragResize = wireDragResize;
  _I.setColWidth = setColWidth;
  _I.setRowHeight = setRowHeight;
  _I.persistResize = persistResize;

  window.SheetWidths = {
    apply: wire,
    colWidth: colWidth,
    rowHeight: rowHeight,
    colX: colX,
    rowTop: rowTop,
    rowAt: rowAt,
    computeVisibleColRange: computeVisibleColRange,
    resizeColumn: function (idx, w) { setColWidth(idx, w); persistResize({ col: idx, width: colPxToChars(colWidth(idx)) }); },
    resizeRow: function (idx, h) { setRowHeight(idx, h); persistResize({ row: idx, height: rowPxToPoints(rowHeight(idx)) }); },
    charsToPx: charsToPx,
    pointsToPx: pointsToPx,
    colPxToChars: colPxToChars,
    rowPxToPoints: rowPxToPoints,
  };

  if (window.SheetCore) {
    window.SheetCore.colWidth = function (idx) { return colWidth(idx); };
    window.SheetCore.rowHeight = function (idx) { return rowHeight(idx); };
    window.SheetCore.colX = function (idx) { return colX(idx); };
    window.SheetCore.rowTop = function (idx) { return rowTop(idx); };
    window.SheetCore.rowAt = function (y) { return rowAt(y); };
    window.SheetCore.refreshWidths = wire;
    window.SheetCore.computeVisibleColRange = computeVisibleColRange;
  }

  document.addEventListener("gb-sheet-tab", function () {
    setTimeout(wire, 50);
  });

  setTimeout(wire, 0);
})();