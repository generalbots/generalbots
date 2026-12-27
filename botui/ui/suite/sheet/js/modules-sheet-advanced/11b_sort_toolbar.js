"use strict";

// #4774 — toolbar sort entry point. It shares the header menu's range
// resolution so a workbook without a table/autofilter still exposes a visible,
// keyboard-reachable sort control for the active column.
(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function activeColumn() {
    const adv = window.SheetAdvanced;
    const sel = adv && typeof adv.getSelection === "function" ? adv.getSelection() : null;
    if (sel && typeof sel.startCol === "number") return sel.startCol;
    const g = grid();
    return g && typeof g.selectedCol === "number" ? g.selectedCol : 0;
  }

  function openForSelection(anchor) {
    const sort = window.SheetSort;
    const g = grid();
    if (!sort || typeof sort.openMenu !== "function" || !g || !g.bodyInner) return false;
    const col = activeColumn();
    let target = anchor || null;
    if (g.headerRow && g.headerRow.querySelector) {
      const head = g.headerRow.querySelector('.ss-col-head[data-col="' + col + '"]');
      if (head) target = head;
    }
    if (!target) target = g.headerRow || g.bodyInner;
    sort.openMenu(col, target);
    return true;
  }

  function wire() {
    const button = document.getElementById("sheetSortMenuBtn");
    if (button && !button.dataset.sortWired) {
      button.dataset.sortWired = "1";
      button.addEventListener("click", function (event) {
        openForSelection(event.currentTarget || button);
      });
    }
  }

  if (window.SheetSort) {
    window.SheetSort.openForSelection = openForSelection;
    window.SheetSort.activeColumn = activeColumn;
  }
  document.addEventListener("gb-sheet-tab", function () { setTimeout(wire, 60); });
  setTimeout(wire, 0);
})();
