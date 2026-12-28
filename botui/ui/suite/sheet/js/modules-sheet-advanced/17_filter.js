"use strict";

(function () {

  function t(key, fallback, params) {
    let text = fallback;
    if (typeof window.gbT === "function") {
      const value = window.gbT(key, fallback, params || {});
      if (value != null && value !== "" && value !== key) text = String(value);
    }
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        const replace = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
        text = text.replace(replace, String(params[name] == null ? "" : params[name]));
      });
    }
    return text;
  }
  let hiddenRows = new Set();
  let wrapped = false;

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

  function currentFilters() {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || !sheet.worksheets[wsIndex()]) return {};
    return sheet.worksheets[wsIndex()].filters || {};
  }

  function distinctValues(col) {
    const g = grid();
    const seen = [];
    const map = {};
    if (!g) return [];
    g.cells.forEach(function (data, key) {
      const parts = key.split(",");
      if (parseInt(parts[1], 10) !== col) return;
      const v = data && data.value != null ? String(data.value) : "";
      if (v === "") return;
      if (!map[v]) {
        map[v] = true;
        seen.push(v);
      }
    });
    return seen.sort();
  }

  function rowValue(g, row, col) {
    const d = g.cells.get(row + "," + col);
    return d ? (d.value != null ? String(d.value) : "") : "";
  }

  function isNum(v) {
    if (v == null || v === "") return false;
    return !isNaN(Number(v));
  }

  function matchesFilter(value, f) {
    if (!f) return true;
    const n = Number(value);
    if (f.values && f.values.length) {
      if (f.values.indexOf(value) >= 0) return true;
      return false;
    }
    if (f.condition) {
      const cond = f.condition.trim();
      if (cond.indexOf("contains:") === 0) return value.toLowerCase().indexOf(cond.slice(9).toLowerCase()) >= 0;
      const m = cond.match(/^(>=|<=|<>|>|<|=)\s*(.+)$/);
      if (m) {
        const rhs = Number(m[2]);
        if (!isNaN(rhs) && !isNaN(n)) {
          switch (m[1]) {
            case ">": return n > rhs;
            case "<": return n < rhs;
            case ">=": return n >= rhs;
            case "<=": return n <= rhs;
            case "=": return n === rhs;
            case "<>": return n !== rhs;
          }
        }
        return String(value) === m[2];
      }
      return String(value).toLowerCase().indexOf(cond.toLowerCase()) >= 0;
    }
    if (f.value1 != null && f.value1 !== "") {
      const v1 = Number(f.value1);
      if (f.value2 != null && f.value2 !== "") {
        const v2 = Number(f.value2);
        if (!isNaN(v1) && !isNaN(v2) && !isNaN(n)) return n >= v1 && n <= v2;
      }
      return value === f.value1;
    }
    return true;
  }

  function computeHiddenRows() {
    const g = grid();
    const filters = currentFilters();
    const hidden = new Set();
    if (!g || !Object.keys(filters).length) {
      hiddenRows = hidden;
      return hidden;
    }
    const cols = Object.keys(filters).map(Number);
    for (let r = 0; r < g.totalRows; r++) {
      let keep = true;
      for (let ci = 0; ci < cols.length; ci++) {
        const col = cols[ci];
        const f = filters[col];
        if (!f) continue;
        const v = rowValue(g, r, col);
        if (!matchesFilter(v, f)) { keep = false; break; }
      }
      if (!keep) hidden.add(r);
    }
    hiddenRows = hidden;
    return hidden;
  }

  function hideRowsPass() {
    const g = grid();
    if (!g) return;
    computeHiddenRows();
    if (!hiddenRows.size) return;
    const visible = g.visibleRowRange();
    for (let r = visible.start; r < visible.end; r++) {
      if (!hiddenRows.has(r)) continue;
      const els = g.bodyInner.querySelectorAll('[data-row="' + r + '"]');
      for (let i = 0; i < els.length; i++) els[i].style.display = "none";
    }
  }

  function wrapRender() {
    const g = grid();
    if (!g || wrapped) return;
    wrapped = true;
    const orig = g.render.bind(g);
    g.render = function () {
      orig();
      hideRowsPass();
    };
  }

  function persistFilter(col, payload) {
    const body = {
      sheet_id: currentSheetId(),
      worksheet_index: wsIndex(),
      col: col,
      filter_type: payload.filter_type || "text",
      values: payload.values || [],
      condition: payload.condition || null,
      value1: payload.value1 || null,
      value2: payload.value2 || null,
    };
    return fetch("/api/sheet/filter", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }).then(function (r) { return r.json(); }).catch(function () { return null; });
  }

  function clearFilter(col) {
    return fetch("/api/sheet/filter/clear", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sheet_id: currentSheetId(), worksheet_index: wsIndex(), col: col }),
    }).then(function (r) { return r.json(); }).catch(function () { return null; });
  }

  function reloadLocal() {
    const a = api();
    if (!a) return;
    a.load(currentSheetId()).then(function (sheet) {
      if (sheet) {
        window.__LOADED_SHEET = sheet;
        window.__SHEET_INITIAL_ID = sheet.id;
      }
      if (window.SheetCore && window.SheetCore.rehydrateGrid) window.SheetCore.rehydrateGrid();
      if (window.SheetCore && window.SheetCore.refreshFrozen) window.SheetCore.refreshFrozen();
    });
  }

  function showFilterMenu(col, anchor) {
    if (isNaN(col) || col < 0) return;
    const host = window.SheetFilterMenu;
    if (!host || typeof host.open !== "function") return;
    const g = grid();
    const columnName = g && g.colName
      ? g.colName(col)
      : (window.SheetCore && window.SheetCore.colName ? window.SheetCore.colName(col) : "");
    host.open({
      col: col,
      anchor: anchor,
      values: distinctValues(col),
      current: currentFilters()[col],
      columnName: columnName,
      persist: persistFilter,
      clear: clearFilter,
      reload: reloadLocal,
    });
  }

  function activeColumn() {
    const adv = window.SheetAdvanced;
    const sel = adv && typeof adv.getSelection === "function" ? adv.getSelection() : null;
    if (sel && typeof sel.startCol === "number") return sel.startCol;
    const g = grid();
    return g && typeof g.selectedCol === "number" ? g.selectedCol : 0;
  }

  // #4774 — the toolbar and header buttons share one entry point so filter is
  // reachable on a workbook with no table/autofilter.
  function openForSelection(anchor) {
    const col = activeColumn();
    const g = grid();
    let target = anchor || null;
    if (!target && g && g.headerRow && g.headerRow.querySelector) {
      target = g.headerRow.querySelector('.ss-filter-head[data-col="' + col + '"]') || g.headerRow;
    }
    if (!target) return false;
    showFilterMenu(col, target);
    return true;
  }

  function closeMenu() {
    if (window.SheetFilterMenu && typeof window.SheetFilterMenu.close === "function") {
      window.SheetFilterMenu.close();
    }
  }

  let documentBound = false;

  function wire() {
    const g = grid();
    if (!g) {
      setTimeout(wire, 100);
      return;
    }
    wrapRender();
    if (g.headerRow && !g.headerRow.__filterBound) {
      g.headerRow.__filterBound = true;
      g.headerRow.addEventListener("pointerdown", function (e) {
        const h = e.target && e.target.closest ? e.target.closest(".ss-filter-head") : null;
        if (!h) return;
        e.preventDefault();
        e.stopPropagation();
        showFilterMenu(parseInt(h.dataset.col, 10), h);
      }, true);
    }
    if (!documentBound) {
      documentBound = true;
      document.addEventListener("pointerdown", function (e) {
        const host = window.SheetFilterMenu;
        if (host && typeof host.contains === "function" && !host.contains(e.target)) closeMenu();
      }, true);
      const button = document.getElementById("sheetFilterMenuBtn");
      if (button && !button.dataset.filterWired) {
        button.dataset.filterWired = "1";
        button.addEventListener("click", function (event) {
          openForSelection(event.currentTarget || button);
        });
      }
    }
    renderFilterHeads();
  }

  function renderFilterHeads() {
    const g = grid();
    if (!g || !g.headerRow) return;
    g.headerRow.querySelectorAll(".ss-filter-head").forEach(function (el) { el.remove(); });
    const HEADER_WIDTH = 48;
    const COL_WIDTH = 96;
    const active = currentFilters();
    const cols = g.visibleColRange ? g.visibleColRange() : { start: 0, end: g.totalCols };
    const tableCols = window.SheetCore && window.SheetCore.filterColumns
      ? window.SheetCore.filterColumns()
      : new Set();
    for (let c = cols.start; c < cols.end; c++) {
      if (!tableCols.has(c)) continue;
      const baseX = window.SheetCore && window.SheetCore.colX ? window.SheetCore.colX(c) : HEADER_WIDTH + c * COL_WIDTH;
      const w = window.SheetCore && window.SheetCore.colWidth ? window.SheetCore.colWidth(c) : COL_WIDTH;
      if (w < 56) continue;
      const columnName = g.colName
        ? g.colName(c)
        : (window.SheetCore && window.SheetCore.colName ? window.SheetCore.colName(c) : "");
      const label = t("sheet-filter-title", "Filter column {column}", { column: columnName });
      const head = document.createElement("div");
      head.className = "ss-filter-head";
      head.dataset.col = c;
      head.setAttribute("role", "button");
      head.setAttribute("tabindex", "0");
      head.setAttribute("aria-label", label);
      head.title = label;
      head.style.cssText =
        "position:absolute;left:" + (baseX + w - 18) + "px;top:2px;width:16px;height:16px;color:" +
        (active[c] ? "var(--id-accent)" : "var(--sheet-muted, var(--id-gray-400))") +
        ";cursor:pointer;z-index:6;font-size: var(--id-text-xs);line-height:16px;text-align:center;";
      head.textContent = "▾";
      head.addEventListener("keydown", function (event) {
        if (event.key !== "Enter" && event.key !== " " && event.key !== "Spacebar") return;
        event.preventDefault();
        event.stopPropagation();
        showFilterMenu(parseInt(head.dataset.col, 10), head);
      });
      g.headerRow.appendChild(head);
    }
  }

  window.SheetFilter = {
    matchesFilter: matchesFilter,
    computeHidden: computeHiddenRows,
    applyFilter: persistFilter,
    clearFilter: clearFilter,
    hidePass: hideRowsPass,
    renderHeads: renderFilterHeads,
    openMenu: showFilterMenu,
    openForSelection: openForSelection,
    activeColumn: activeColumn,
  };

  document.addEventListener("gb-sheet-tab", function () { setTimeout(wire, 60); });
  setTimeout(wire, 0);
})();