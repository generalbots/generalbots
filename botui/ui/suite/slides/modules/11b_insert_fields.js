"use strict";

// #3822 — fields and validation for the Insert hub. Kept beside the dialog
// module so the option pane, the reveal step and the readiness rules can be
// reasoned about together without growing 11_insert_dialog.js past its cap.

SlidesInsertHub.optionValue = function (name) {
  var field = this.options.querySelector('[data-si-name="' + name + '"]');
  return field ? field.value : "";
};

// #3822 — on a narrow sheet the options pane sits above the item grid, so the
// tap that selects a card can leave the freshly rendered fields above the
// scrollport. The body is the only scroll owner: bring the pane's top into
// view, but only when it actually scrolls (desktop keeps its own two panes).
SlidesInsertHub.revealOptions = function () {
  if (!this.dialog || !this.options) return;
  var body = this.dialog.querySelector(".sl-insert-body");
  if (!body || typeof body.getBoundingClientRect !== "function") return;
  if (typeof body.scrollHeight !== "number" || body.scrollHeight <= body.clientHeight) return;
  if (this.shell && !this.shell.classList.contains("sl-insert-has-fields")) return;
  var rect = this.options.getBoundingClientRect();
  // No fields means the pane is collapsed: never scroll on an empty selection.
  if (!rect.height) return;
  var delta = rect.top - body.getBoundingClientRect().top;
  var top = Math.max(0, body.scrollTop + delta - 8);
  var max = body.scrollHeight - body.clientHeight;
  body.scrollTop = Math.min(top, Math.max(0, max));
};

SlidesInsertHub.tableDimensions = function () {
  var rows = this.options.querySelector('[data-si-name="rows"]');
  var cols = this.options.querySelector('[data-si-name="cols"]');
  if (!rows || !cols) return null;
  var whole = function (value) {
    var number = Number(value);
    return isFinite(number) && Math.floor(number) === number ? number : null;
  };
  var rowCount = whole(rows.value);
  var colCount = whole(cols.value);
  if (rowCount === null || colCount === null) return null;
  var minRows = Number(rows.min) || 1;
  var maxRows = Number(rows.max) || 20;
  var minCols = Number(cols.min) || 1;
  var maxCols = Number(cols.max) || 10;
  if (rowCount < minRows || rowCount > maxRows) return null;
  if (colCount < minCols || colCount > maxCols) return null;
  return { rows: rowCount, cols: colCount };
};

// #3822 — nothing is inserted by substitution: a cleared row/column field
// disables Insert and explains the expected value instead of silently falling
// back to the 3 x 3 default the user no longer sees.
SlidesInsertHub.validation = function (item) {
  if (!item) return null;
  if (item.kind === "table" && !this.tableDimensions()) {
    return ["slides-insert-table-invalid", "Enter 1–20 rows and 1–10 columns."];
  }
  return null;
};

SlidesInsertHub.selectedStatus = function (item) {
  return siT("slides-insert-status-selected", "{name} selected", {
    name: item.kind === "reuse" ? siT(item.key, item.fallback) : siLabel(item),
  });
};

SlidesInsertHub.resetMedia = function () {
  this.optionCache = null;
  this.mediaGeneration += 1;
  this.mediaSourceChoice = "";
  this._invalidStatus = false;
  if (this.preview) this.preview.textContent = "";
  if (this.insertBtn) this.insertBtn.disabled = true;
};

// #3881 — the grid and the selection are one state. A category switch or a
// search that no longer lists the chosen item must take its preview, fields,
// highlight and armed Insert with it; otherwise the next commit inserts the
// hidden item the user cannot see any more.
SlidesInsertHub.listedItem = function (items, id) {
  if (!id) return null;
  for (var i = 0; i < items.length; i += 1) {
    if (items[i].id === id) return items[i];
  }
  return null;
};

SlidesInsertHub.visibleItem = function (items) {
  return this.listedItem(items, this.selectedId);
};

SlidesInsertHub.clearSelection = function () {
  this.resetMedia();
  this.selectedId = null;
  this.markSelected(null);
  if (this.options) this.options.textContent = "";
  if (this.shell) this.shell.classList.remove("sl-insert-has-fields");
};

SlidesInsertHub.reconcileSelection = function (items) {
  // A card dragged from a list that no longer exists must not survive as the
  // canvas drop fallback either.
  var drag = this._dragPayload;
  if (drag && drag.kind === "insert" && !this.listedItem(items, drag.id)) this.clearDrag();
  if (this.selectedId) {
    if (this.visibleItem(items)) {
      this.markSelected(this.selectedId);
      return;
    }
    this.clearSelection();
  }
  this.setStatus(items.length
    ? siT("slides-insert-status-ready", "Choose an item to preview")
    : siT("slides-insert-empty", "No matches. Try a different search."));
};
