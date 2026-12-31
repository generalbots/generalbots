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

  const wsIndex = window.SheetCore.wsIndex;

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

  function t(key, fallback, params) {
    if (typeof window.gbT !== "function") {
      return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
        return params && Object.prototype.hasOwnProperty.call(params, name)
          ? String(params[name])
          : token;
      });
    }
    const text = window.gbT(key, fallback, params || {});
    return text == null ? fallback : String(text);
  }

  const colName = window.SheetCore.colName;

  function sameRange(a, b) {
    return !!a && !!b && a.start_row === b.start_row && a.start_col === b.start_col &&
      a.end_row === b.end_row && a.end_col === b.end_col;
  }

  // #3743 — the rendered range may be larger than the selection (e.g. the
  // amount column B2:B4 expands to the records A2:C4). Offer the selection-only
  // sort explicitly, with a warning, instead of silently moving the whole
  // record. A single cell or a selection outside the resolved range is not a
  // partial record and gets no choice.
  function partialSelection(scope, col) {
    const sel = scope && scope.selection;
    const range = scope && scope.range;
    if (!sel || !range || !scope.expanded) return null;
    if (sameRange(sel, range)) return null;
    if (col < sel.start_col || col > sel.end_col) return null;
    if (sel.start_row < range.start_row || sel.end_row > range.end_row) return null;
    if (sel.start_col < range.start_col || sel.end_col > range.end_col) return null;
    if (sel.start_row === sel.end_row && sel.start_col === sel.end_col) return null;
    return sel;
  }

  // Deterministic total order shared with the server sort (#3767): typed
  // numbers come first ascending, then numeric-looking text ordered by its
  // numeric value, then non-numeric text in code-point order, then empty cells.
  // Equal keys tie-break on the row's original position, in BOTH directions, so
  // a descending sort is the inverse key order with stable ties.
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
      // Reverse only the key comparison for descending; equal keys keep their
      // original row order in both directions (#3767).
      const key = compareCells(a.row[sortIndex], b.row[sortIndex]);
      if (key !== 0) return ascending ? key : -key;
      return a.index - b.index;
    });
    return decorated.map(function (entry) { return entry.row; });
  }

  function followReferencesFor(options) {
    if (typeof options === "boolean") return options;
    if (options && Object.prototype.hasOwnProperty.call(options, "follow_references")) {
      return !!options.follow_references;
    }
    if (options && Object.prototype.hasOwnProperty.call(options, "followReferences")) {
      return !!options.followReferences;
    }
    const ranges = sortRangeModule();
    return !!(ranges && ranges.followReferences && ranges.followReferences());
  }

  function buildRequest(range, sortCol, ascending, options) {
    return {
      sheet_id: currentSheetId(),
      worksheet_index: wsIndex(),
      start_row: range.start_row,
      start_col: range.start_col,
      end_row: range.end_row,
      end_col: range.end_col,
      sort_col: sortCol,
      ascending: ascending,
      follow_references: followReferencesFor(options),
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
    const followReferences = followReferencesFor(options);
    const payload = buildRequest(range, col, ascending, followReferences);
    if (window.SheetSortPreview && typeof window.SheetSortPreview.preview === "function") {
      window.SheetSortPreview.preview(range, col, ascending, payload.follow_references);
    }
    return fetch("/api/sheet/sort", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    })
      .then(function (r) { return r.json(); })
      .then(function (j) {
        if (j && (j.code || j.success === false)) {
          if (typeof window.sheetNotify === "function") {
            window.sheetNotify(t("sheet-sort-preview-refused", "Sort refused: {reason}",
              { reason: j.error || j.code || "" }), true);
          }
          return j;
        }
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
    if (!g || !g.bodyInner) return;
    const scope = resolveSortRange(col);
    const label = scope ? " · " + rangeLabel(scope.range) : "";
    menu = document.createElement("div");
    menu.className = "ss-sort-menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", t("sheet-sort-menu-label", "Sort options"));

    const resolved = document.createElement("div");
    resolved.className = "ss-sort-scope";
    resolved.setAttribute("role", "status");
    resolved.setAttribute("aria-live", "polite");
    resolved.textContent = scope
      ? t("sheet-sort-resolved-range", "Sort range: {range}", { range: rangeLabel(scope.range) })
      : t("sheet-sort-no-range", "Select a cell in the records to sort.");
    menu.appendChild(resolved);

    const item = function (text, fn, extraClass) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "ss-sort-item" + (extraClass ? " " + extraClass : "");
      b.setAttribute("role", "menuitem");
      b.textContent = text;
      b.addEventListener("click", function (e) {
        e.stopPropagation();
        closeMenu();
        fn();
      });
      return b;
    };

    menu.appendChild(item(t("sheet-sort-ascending", "Sort A → Z") + label, function () {
      sortRange(col, true);
    }));
    menu.appendChild(item(t("sheet-sort-descending", "Sort Z → A") + label, function () {
      sortRange(col, false);
    }));

    let previewStatus = null;
    const preview = window.SheetSortPreview;
    if (preview && typeof preview.appendFollowControls === "function") {
      previewStatus = preview.appendFollowControls(menu, item, t, function () {
        openMenu(col, anchor);
      });
      if (typeof preview.preview === "function") {
        preview.preview(scope && scope.range, col, true,
          !!(sortRangeModule() && sortRangeModule().followReferences && sortRangeModule().followReferences()),
          function (record) {
            if (previewStatus && typeof preview.describePreview === "function") {
              previewStatus.textContent = preview.describePreview(record, t);
            }
          });
      }
    }

    const partial = partialSelection(scope, col);
    if (partial) {
      const warning = document.createElement("div");
      warning.className = "ss-sort-warning";
      warning.textContent = t("sheet-sort-partial-warning",
        "Only the selected rows will move; other rows keep their position.");
      menu.appendChild(warning);
      menu.appendChild(item(t("sheet-sort-partial-ascending",
        "Sort selected rows only, A → Z ({range})", { range: rangeLabel(partial) }), function () {
        sortRange(col, true, { scope: "selection", allowPartial: true });
      }, "ss-sort-partial"));
      menu.appendChild(item(t("sheet-sort-partial-descending",
        "Sort selected rows only, Z → A ({range})", { range: rangeLabel(partial) }), function () {
        sortRange(col, false, { scope: "selection", allowPartial: true });
      }, "ss-sort-partial"));
    }

    menu.appendChild(item(t("sheet-sort-clear-filters", "Clear filters"), clearFilters));
    menu.appendChild(item(t("action-cancel", "Cancel"), function () {}));

    g.bodyInner.appendChild(menu);
    const rect = g.bodyInner.getBoundingClientRect();
    const anchorRect = anchor.getBoundingClientRect();
    let left = anchorRect.left - rect.left;
    let top = anchorRect.bottom - rect.top + 2;
    if (left + 210 > rect.width) left = Math.max(0, rect.width - 210);
    if (top + 160 > rect.height) top = Math.max(0, anchorRect.top - rect.top - 164);
    menu.style.left = left + "px";
    menu.style.top = top + "px";
    const first = menu.querySelector("button");
    if (first && typeof first.focus === "function") first.focus();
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

  function handleFor(e) {
    return e.target && typeof e.target.closest === "function"
      ? e.target.closest(".ss-sort-head")
      : null;
  }

  function openForHandle(h) {
    const col = parseInt(h.dataset.col, 10);
    if (isNaN(col)) return false;
    openMenu(col, h);
    return true;
  }

  function onHeaderClick(e) {
    const h = handleFor(e);
    if (h) {
      e.preventDefault();
      e.stopPropagation();
      openForHandle(h);
      return;
    }
    if (menu && !menu.contains(e.target)) closeMenu();
  }

  function onHeaderKey(e) {
    if (e.key === "Escape" && menu) {
      e.preventDefault();
      closeMenu();
      return;
    }
    if (e.key !== "Enter" && e.key !== " " && e.key !== "Spacebar") return;
    const h = handleFor(e);
    if (!h) return;
    e.preventDefault();
    e.stopPropagation();
    openForHandle(h);
  }

  let delegated = false;

  // #3743 — one document-level delegation survives every grid rehydrate. The
  // old handler lived on a single headerRow, so a sheet load replaced that row
  // and left the new sort header inert.
  function bindDelegation() {
    if (delegated) return;
    delegated = true;
    document.addEventListener("click", onHeaderClick, true);
    document.addEventListener("keydown", onHeaderKey, true);
  }

  function wire() {
    bindDelegation();
    const g = grid();
    if (!g || !g.headerRow) {
      setTimeout(wire, 100);
      return;
    }
    addSortHandles();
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
      const head = document.createElement("button");
      head.type = "button";
      head.className = "ss-sort-head";
      head.dataset.col = String(c);
      head.setAttribute("role", "button");
      head.setAttribute("tabindex", "0");
      const label = t("sheet-sort-column", "Sort column {column}", { column: colName(c) });
      head.setAttribute("aria-label", label);
      head.title = label;
      head.textContent = "⇅";
      head.style.left = (baseX + w - 52) + "px";
      head.style.top = "0";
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
