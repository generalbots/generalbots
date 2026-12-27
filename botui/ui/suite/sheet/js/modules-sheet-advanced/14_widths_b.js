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
    // /api/sheet/resize stores integer character/point sizes; keep the wire
    // payload integer so drag/autofit/reset persist instead of returning 422.
    const normalized = Object.assign({}, payload);
    if (normalized.width != null) normalized.width = Math.max(1, Math.round(Number(normalized.width)));
    if (normalized.height != null) normalized.height = Math.max(1, Math.round(Number(normalized.height)));
    const body = Object.assign({ sheet_id: sheetId(), worksheet_index: wsIndex() }, normalized);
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

  const RESIZE_GRIP = 10;
  const DEFAULT_COL_PX = 96;
  const DEFAULT_ROW_PX = 24;
  let headerMenu = null;
  let headerMenuAnchor = null;

  function t(key, fallback) {
    return window.SheetI18n && typeof window.SheetI18n.t === "function"
      ? window.SheetI18n.t(key, fallback)
      : fallback;
  }

  function closeHeaderMenu(restoreFocus) {
    if (headerMenu && headerMenu.parentNode) headerMenu.parentNode.removeChild(headerMenu);
    headerMenu = null;
    if (restoreFocus && headerMenuAnchor && headerMenuAnchor.focus) {
      try { headerMenuAnchor.focus(); } catch (e) { /* ignore */ }
    }
    headerMenuAnchor = null;
  }

  function menuButton(label, action) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "menuitem");
    b.textContent = label;
    b.style.cssText = "display:block;width:100%;text-align:left;padding:8px 12px;border:0;background:transparent;color:var(--id-ink, var(--sheet-fg, inherit));font:inherit;font-size:12px;cursor:pointer;white-space:nowrap;";
    b.addEventListener("mouseenter", function () { b.style.background = "var(--id-accent-soft, rgba(127,127,127,0.18))"; });
    b.addEventListener("mouseleave", function () { b.style.background = "transparent"; });
    b.addEventListener("click", function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      closeHeaderMenu(false);
      action();
    });
    return b;
  }

  function clampWidth(px) { return Math.max(28, Math.min(600, Math.round(Number(px) || 0))); }
  function clampHeight(px) { return Math.max(18, Math.min(400, Math.round(Number(px) || 0))); }

  function applyColumnWidth(idx, px) {
    const width = clampWidth(px);
    setColWidth(idx, width);
    persistResize({ col: idx, width: colPxToChars(width) });
  }

  function applyRowHeight(idx, px) {
    const height = clampHeight(px);
    setRowHeight(idx, height);
    persistResize({ row: idx, height: rowPxToPoints(height) });
  }

  function autofitColumn(idx) {
    const g = grid();
    if (!g || idx < 0) return;
    let longest = 0;
    if (g.cells && typeof g.cells.forEach === "function") {
      g.cells.forEach(function (cell, key) {
        if (!cell) return;
        const parts = String(key).split(",");
        if (parts.length !== 2 || parseInt(parts[1], 10) !== idx) return;
        const raw = cell.value !== null && cell.value !== undefined && cell.value !== ""
          ? cell.value
          : (cell.formula || "");
        const text = String(raw);
        const lines = text.split(/\r?\n/);
        lines.forEach(function (line) { if (line.length > longest) longest = line.length; });
      });
    }
    applyColumnWidth(idx, charsToPx(longest + 1));
  }

  function autofitRow(idx) {
    const g = grid();
    if (!g || idx < 0) return;
    let linesNeeded = 1;
    if (g.cells && typeof g.cells.forEach === "function") {
      g.cells.forEach(function (cell, key) {
        if (!cell) return;
        const parts = String(key).split(",");
        if (parts.length !== 2 || parseInt(parts[0], 10) !== idx) return;
        const raw = cell.value !== null && cell.value !== undefined && cell.value !== ""
          ? cell.value
          : (cell.formula || "");
        const text = String(raw);
        const innerWidth = Math.max(20, colWidth(parseInt(parts[1], 10)) - 8);
        const charsPerLine = Math.max(1, Math.floor(innerWidth / 7));
        let lines = 0;
        text.split(/\r?\n/).forEach(function (line) {
          lines += Math.max(1, Math.ceil(line.length / charsPerLine));
        });
        if (lines > linesNeeded) linesNeeded = lines;
      });
    }
    applyRowHeight(idx, 6 + linesNeeded * 16);
  }

  function showHeaderMenu(kind, idx, clientX, clientY, anchor) {
    closeHeaderMenu(false);
    const isColumn = kind === "column";
    headerMenuAnchor = anchor || null;
    headerMenu = document.createElement("div");
    headerMenu.className = "ss-header-menu";
    headerMenu.setAttribute("role", "menu");
    headerMenu.setAttribute("aria-label", t("sheet-resize-menu-label", "Resize options"));
    headerMenu.style.cssText = "position:fixed;z-index:10050;min-width:190px;max-width:calc(100vw - 16px);padding:4px 0;box-sizing:border-box;background:var(--id-surface-solid, var(--sheet-bg, #111827));color:var(--id-ink, var(--sheet-fg, #f8fafc));border:1px solid var(--id-line, var(--sheet-border, #334155));border-radius:var(--id-radius-sm, 8px);box-shadow:0 8px 28px rgba(0,0,0,0.28);";
    headerMenu.appendChild(menuButton(
      t(isColumn ? "sheet-resize-column" : "sheet-resize-row", isColumn ? "Resize column…" : "Resize row…"),
      function () {
        const current = Math.round(isColumn ? colWidth(idx) : rowHeight(idx));
        const label = t(
          isColumn ? "sheet-resize-prompt-column" : "sheet-resize-prompt-row",
          isColumn ? "Column width in pixels:" : "Row height in pixels:"
        );
        const value = window.prompt(label, String(current));
        if (value === null) return;
        const number = parseInt(value, 10);
        if (!isFinite(number)) return;
        if (isColumn) applyColumnWidth(idx, number);
        else applyRowHeight(idx, number);
      }
    ));
    headerMenu.appendChild(menuButton(
      t(isColumn ? "sheet-autofit-column" : "sheet-autofit-row", isColumn ? "Autofit column" : "Autofit row"),
      function () { if (isColumn) autofitColumn(idx); else autofitRow(idx); }
    ));
    headerMenu.appendChild(menuButton(
      t(isColumn ? "sheet-reset-column" : "sheet-reset-row", isColumn ? "Reset column width" : "Reset row height"),
      function () {
        if (isColumn) applyColumnWidth(idx, DEFAULT_COL_PX);
        else applyRowHeight(idx, DEFAULT_ROW_PX);
      }
    ));
    if (_I.unhideOptions) _I.unhideOptions(headerMenu, menuButton, isColumn, idx);
    headerMenu.addEventListener("keydown", function (ev) {
      const items = Array.prototype.slice.call(headerMenu.querySelectorAll('[role="menuitem"]'));
      const current = items.indexOf(document.activeElement);
      if (ev.key === "Escape") {
        ev.preventDefault();
        closeHeaderMenu(true);
      } else if (ev.key === "ArrowDown") {
        ev.preventDefault();
        items[(current + 1 + items.length) % items.length].focus();
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        items[(current - 1 + items.length) % items.length].focus();
      } else if (ev.key === "Tab") {
        closeHeaderMenu(false);
      }
    });
    document.body.appendChild(headerMenu);
    const rect = headerMenu.getBoundingClientRect();
    let left = clientX;
    let top = clientY;
    if (left + rect.width > window.innerWidth - 8) left = Math.max(8, window.innerWidth - rect.width - 8);
    if (top + rect.height > window.innerHeight - 8) top = Math.max(8, window.innerHeight - rect.height - 8);
    headerMenu.style.left = Math.max(8, left) + "px";
    headerMenu.style.top = Math.max(8, top) + "px";
    const first = headerMenu.querySelector('[role="menuitem"]');
    if (first && first.focus) first.focus();
    setTimeout(function () {
      const outside = function (ev) {
        if (headerMenu && !headerMenu.contains(ev.target)) {
          closeHeaderMenu(false);
          document.removeEventListener("pointerdown", outside, true);
        } else if (!headerMenu) {
          document.removeEventListener("pointerdown", outside, true);
        }
      };
      document.addEventListener("pointerdown", outside, true);
    }, 0);
  }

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
    if (!g.headerRow || !g.headerRow.addEventListener || !g.bodyInner || !g.bodyInner.addEventListener) {
      setTimeout(wireDragResize, 100);
      return;
    }
    // #4621 — grid.init() creates fresh header/body nodes when a workbook is
    // opened in a suite window; keep the flag on the current header nodes so a
    // re-opened workbook re-wires resize hover/drag/menu after the node swap.
    if (g.headerRow.__gbDragResizeWired === true) return;
    g.headerRow.__gbDragResizeWired = true;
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
      const heads = g.headerRow.querySelectorAll(".ss-col-head");
      heads.forEach(function (head) {
        head.classList.toggle("ss-resize-hover", parseInt(head.dataset.col, 10) === col);
      });
    });
    g.headerRow.addEventListener("mouseleave", function () {
      g.headerRow.style.cursor = "default";
      g.headerRow.querySelectorAll(".ss-col-head.ss-resize-hover").forEach(function (head) {
        head.classList.remove("ss-resize-hover");
      });
    });
    g.bodyInner.addEventListener("pointermove", function (e) {
      if (mode) return;
      const headers = g.bodyInner.querySelectorAll(".ss-row-header");
      let hoverRow = -1;
      headers.forEach(function (h) {
        const rp = parseInt(h.dataset.row, 10);
        if (isNaN(rp)) { h.style.cursor = "default"; }
        const rect = h.getBoundingClientRect();
        const near =
          Math.abs(e.clientY - rect.bottom) <= RESIZE_GRIP ||
          (Math.abs(e.clientY - rect.top) <= RESIZE_GRIP && rp > 0);
        if (near) hoverRow = rp;
        h.style.cursor = near ? "row-resize" : "default";
        h.classList.toggle("ss-resize-hover", near);
      });
      g.__resizeHoverRow = hoverRow;
    });
    g.bodyInner.addEventListener("mouseleave", function () {
      const headers = g.bodyInner.querySelectorAll(".ss-row-header");
      headers.forEach(function (h) { h.style.cursor = "default"; h.classList.remove("ss-resize-hover"); });
      g.bodyInner.style.cursor = "default";
      g.__resizeHoverRow = -1;
    });

    // Visible header affordance: double-clicking a border autofits; right-click
    // (or Shift+F10 / Context Menu key on a focused header) opens the resize menu.
    g.headerRow.addEventListener("dblclick", function (e) {
      const col = headerColIndex(e.target, e.clientX);
      if (col < 0) return;
      e.preventDefault();
      e.stopPropagation();
      autofitColumn(col);
    });
    g.bodyInner.addEventListener("dblclick", function (e) {
      const row = rowHeaderIndex(e.target, e.clientY);
      if (row < 0) return;
      e.preventDefault();
      e.stopPropagation();
      autofitRow(row);
    });
    g.headerRow.addEventListener("contextmenu", function (e) {
      const head = e.target.closest ? e.target.closest(".ss-col-head") : null;
      const nearCol = headerColIndex(e.target, e.clientX);
      const col = nearCol >= 0 ? nearCol : (head ? parseInt(head.dataset.col, 10) : -1);
      if (col < 0 || isNaN(col)) return;
      e.preventDefault();
      e.stopPropagation();
      showHeaderMenu("column", col, e.clientX, e.clientY, head);
    });
    g.bodyInner.addEventListener("contextmenu", function (e) {
      const head = e.target.closest ? e.target.closest(".ss-row-header") : null;
      const nearRow = rowHeaderIndex(e.target, e.clientY);
      let row = nearRow;
      if (row < 0 && head) {
        const rp = parseInt(head.dataset.row, 10);
        if (!isNaN(rp)) row = Math.abs(e.clientY - head.getBoundingClientRect().bottom) <= 14 ? rp : rp;
      }
      if (row < 0 || isNaN(row)) return;
      e.preventDefault();
      e.stopPropagation();
      showHeaderMenu("row", row, e.clientX, e.clientY, head);
    });
    function openHeaderMenuFromKeyboard(e, kind, idx, anchor) {
      if (!(e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) return;
      if (idx < 0 || isNaN(idx)) return;
      const rect = anchor && anchor.getBoundingClientRect ? anchor.getBoundingClientRect() : g.root.getBoundingClientRect();
      e.preventDefault();
      e.stopPropagation();
      showHeaderMenu(kind, idx, rect.left + 8, rect.bottom, anchor);
    }
    g.headerRow.addEventListener("keydown", function (e) {
      const head = e.target.closest ? e.target.closest(".ss-col-head") : null;
      if (!head) return;
      openHeaderMenuFromKeyboard(e, "column", parseInt(head.dataset.col, 10), head);
    });
    g.bodyInner.addEventListener("keydown", function (e) {
      const head = e.target.closest ? e.target.closest(".ss-row-header") : null;
      if (!head) return;
      openHeaderMenuFromKeyboard(e, "row", parseInt(head.dataset.row, 10), head);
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
    autofitColumn: autofitColumn,
    autofitRow: autofitRow,
    openHeaderMenu: showHeaderMenu,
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
