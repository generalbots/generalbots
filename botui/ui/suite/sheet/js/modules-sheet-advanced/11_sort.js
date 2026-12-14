"use strict";

(function () {
  let menu = null;

  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function api() {
    if (window.SheetCore && window.SheetCore.api) return window.SheetCore.api();
    return window.SheetAPI || null;
  }

  function currentSheetId() {
    if (window.SheetCore && window.SheetCore.currentSheetId) return window.SheetCore.currentSheetId();
    return window.__SHEET_INITIAL_ID || "current";
  }

  function wsIndex() {
    if (window.SheetCore && window.SheetCore.wsIndex) return window.SheetCore.wsIndex();
    try {
      const v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function sortRangeModule() {
    return window.SheetSortRange || null;
  }

  function resolveSortRange(col) {
    const ranges = sortRangeModule();
    return ranges && ranges.resolve ? ranges.resolve(col) : null;
  }

  function rangeLabel(range) {
    const ranges = sortRangeModule();
    return ranges && ranges.rangeLabel ? ranges.rangeLabel(range) : "";
  }

  // Deterministic total order shared with the server sort (#3767): typed
  // numbers come first ascending, then numeric-looking text ordered by its
  // numeric value, then non-numeric text in code-point order, then empty cells.
  // Equal values tie-break on the display text and finally on the row's current
  // position. Descending is the exact reverse of this comparator, so ascending
  // and descending produce inverse orders and the displayed order always
  // matches the server sort.
  function cellSortText(cell) {
    return cell && cell.value != null ? String(cell.value) : "";
  }

  function cellTypedNumber(cell) {
    const typed = cell && cell.typed;
    if (!typed || typeof typed !== "object" || typed.t !== "number") return null;
    const n = Number(typed.v);
    return isFinite(n) ? n : null;
  }

  function numericText(text) {
    const trimmed = String(text == null ? "" : text).trim();
    if (trimmed === "") return null;
    if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(trimmed)) return null;
    const n = Number(trimmed);
    return isFinite(n) ? n : null;
  }

  function sortKey(cell) {
    const text = cellSortText(cell);
    const typed = cellTypedNumber(cell);
    if (typed !== null) return { rank: 0, number: typed, text: text };
    const numeric = numericText(text);
    if (numeric !== null) return { rank: 1, number: numeric, text: text };
    if (text.trim() === "") return { rank: 3, number: null, text: text };
    return { rank: 2, number: null, text: text };
  }

  // Rust's `String::cmp` compares code points, so compare text by code point
  // instead of UTF-16 code units to keep both sorts byte-for-byte compatible.
  function compareText(a, b) {
    let i = 0;
    let j = 0;
    while (i < a.length && j < b.length) {
      const ca = a.codePointAt(i);
      const cb = b.codePointAt(j);
      if (ca !== cb) return ca < cb ? -1 : 1;
      i += ca > 0xffff ? 2 : 1;
      j += cb > 0xffff ? 2 : 1;
    }
    if (i < a.length) return 1;
    if (j < b.length) return -1;
    return 0;
  }

  function compareCells(a, b) {
    const ka = sortKey(a);
    const kb = sortKey(b);
    if (ka.rank !== kb.rank) return ka.rank - kb.rank;
    if (ka.number !== null && kb.number !== null && ka.number !== kb.number) {
      return ka.number < kb.number ? -1 : 1;
    }
    return compareText(ka.text, kb.text);
  }

  function sortRows(rows, sortIndex, ascending) {
    const decorated = rows.map(function (row, index) { return { row: row, index: index }; });
    decorated.sort(function (a, b) {
      const cmp = compareCells(a.row[sortIndex], b.row[sortIndex]) || (a.index - b.index);
      return ascending ? cmp : -cmp;
    });
    return decorated.map(function (entry) { return entry.row; });
  }

  function buildRequest(range, sortCol, ascending) {
    return {
      sheet_id: currentSheetId(),
      worksheet_index: wsIndex(),
      start_row: range.start_row,
      start_col: range.start_col,
      end_row: range.end_row,
      end_col: range.end_col,
      sort_col: sortCol,
      ascending: ascending,
    };
  }

  function sortRange(col, ascending, options) {
    const resolved = resolveSortRange(col);
    if (!resolved) return Promise.resolve(null);
    let range = resolved.range;
    if (options && options.scope === "selection" && options.allowPartial === true && resolved.selection) {
      range = resolved.selection;
    }
    if (col < range.start_col || col > range.end_col) return Promise.resolve(null);
    const payload = buildRequest(range, col, ascending);
    return fetch("/api/sheet/sort", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    })
      .then(function (r) { return r.json(); })
      .then(function (j) {
        reloadFromServer();
        return j;
      })
      .catch(function () { return null; });
  }

  function reloadFromServer() {
    const g = grid();
    const a = api();
    if (!g || !a) return;
    a.load(currentSheetId()).then(function (sheet) {
      if (sheet) {
        window.__LOADED_SHEET = sheet;
        window.__SHEET_INITIAL_ID = sheet.id;
      }
      if (window.SheetCore && window.SheetCore.rehydrateGrid) {
        window.SheetCore.rehydrateGrid();
      } else {
        g.lastRenderedRange = null;
        g.requestRange();
      }
    });
  }

  function openMenu(col, anchor) {
    closeMenu();
    const g = grid();
    if (!g) return;
    const scope = resolveSortRange(col);
    const suffix = scope ? " · " + rangeLabel(scope.range) : "";
    menu = document.createElement("div");
    menu.className = "ss-sort-menu";
    menu.style.cssText =
      "position:absolute;z-index:60;background:var(--sheet-bg-elevated, var(--id-ink));border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);" +
      "box-shadow:0 8px 24px color-mix(in srgb, var(--id-ink) 40%, transparent);min-width:180px;overflow:hidden;";
    const item = function (label, fn) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.style.cssText =
        "display:block;width:100%;padding:8px 14px;background:none;border:none;color:var(--sheet-fg, var(--id-gray-100));" +
        "text-align:left;font-size: var(--id-text-xs);cursor:pointer;";
      b.addEventListener("mouseover", function () { b.style.background = "var(--sheet-border, #334155)"; });
      b.addEventListener("mouseout", function () { b.style.background = "none"; });
      b.addEventListener("click", function () { closeMenu(); fn(); });
      return b;
    };
    menu.appendChild(item("Sort A → Z" + suffix, function () { sortRange(col, true); }));
    menu.appendChild(item("Sort Z → A" + suffix, function () { sortRange(col, false); }));
    menu.appendChild(item("Clear filters", function () { clearFilters(); }));
    g.bodyInner.appendChild(menu);
    const rect = g.bodyInner.getBoundingClientRect();
    const anchorRect = anchor.getBoundingClientRect();
    let left = anchorRect.left - rect.left;
    let top = anchorRect.bottom - rect.top + 2;
    if (left + 190 > rect.width) left = Math.max(0, rect.width - 190);
    if (top + 120 > rect.height) top = Math.max(0, anchorRect.top - rect.top - 124);
    menu.style.left = left + "px";
    menu.style.top = top + "px";
  }

  function clearFilters() {
    return fetch("/api/sheet/filter/clear", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sheet_id: currentSheetId(), worksheet_index: wsIndex(), col: null }),
    })
      .then(function () { reloadFromServer(); })
      .catch(function (err) {
        console.error("[gb-sheet] Clear filters failed:", err);
      });
  }

  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }

  function onHeaderClick(e) {
    const h = e.target.closest(".ss-sort-head");
    if (!h) return;
    e.preventDefault();
    e.stopPropagation();
    const col = parseInt(h.dataset.col, 10);
    if (isNaN(col)) return;
    openMenu(col, h);
  }

  function wire() {
    const g = grid();
    if (!g || !g.headerRow) {
      setTimeout(wire, 100);
      return;
    }
    if (g.headerRow.__sortBound) return;
    g.headerRow.__sortBound = true;
    g.headerRow.addEventListener("pointerdown", onHeaderClick, true);
    document.addEventListener("pointerdown", function (e) {
      if (menu && !menu.contains(e.target)) closeMenu();
    }, true);
    setTimeout(addSortHandles, 200);
  }

  function addSortHandles() {
    const g = grid();
    if (!g || !g.headerRow) return;
    g.headerRow.querySelectorAll(".ss-sort-head").forEach(function (el) { el.remove(); });
    g.headerRow.style.position = "relative";
    const cols = g.visibleColRange ? g.visibleColRange() : { start: 0, end: g.totalCols };
    const tableCols = window.SheetCore && window.SheetCore.filterColumns
      ? window.SheetCore.filterColumns()
      : new Set();
    for (let c = cols.start; c < cols.end; c++) {
      if (!tableCols.has(c)) continue;
      const baseX = window.SheetCore && window.SheetCore.colX ? window.SheetCore.colX(c) : 0;
      const w = window.SheetCore && window.SheetCore.colWidth ? window.SheetCore.colWidth(c) : 96;
      if (w < 56) continue;
      const head = document.createElement("div");
      head.className = "ss-sort-head";
      head.dataset.col = c;
      head.style.cssText =
        "position:absolute;left:" + (baseX + w - 36) +
        "px;top:2px;width:16px;height:16px;color:var(--id-muted);" +
        "cursor:pointer;z-index:6;font-size: var(--id-text-xs);line-height:16px;text-align:center;";
      head.textContent = "⤨";
      head.title = "Sort";
      g.headerRow.appendChild(head);
    }
  }

  window.SheetSort = {
    sortRange: sortRange,
    resolveRange: resolveSortRange,
    buildRequest: buildRequest,
    rangeLabel: rangeLabel,
    compareCells: compareCells,
    sortRows: sortRows,
    openMenu: openMenu,
    closeMenu: closeMenu,
    reload: reloadFromServer,
    refreshHandles: addSortHandles,
  };

  if (window.SheetCore) {
    window.SheetCore.sort = sortRange;
  }

  setTimeout(wire, 0);
})();
