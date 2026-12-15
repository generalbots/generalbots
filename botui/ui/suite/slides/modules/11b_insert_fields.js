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
