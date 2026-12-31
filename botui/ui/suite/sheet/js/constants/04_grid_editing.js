"use strict";

(function () {
  var D = window.SheetDefaults;
  var COL_WIDTH = D.COL_WIDTH;
  var HEADER_WIDTH = D.HEADER_WIDTH;
  var colName = D.colName;
  var rTop = D.rTop;
  var rH = D.rH;
  var parseCellRef = D.parseCellRef;
  const VirtualGrid = D.virtualGrid;

  function tr(key, fallback) {
    return typeof window.gbT === "function" ? (window.gbT(key, fallback) || fallback) : fallback;
  }

  function announce(grid, message) {
    if (grid && typeof grid.announce === "function") {
      grid.announce(message, true);
      return;
    }
    const live = grid && grid.a11yLive
      ? grid.a11yLive
      : document.querySelector(".sheet-a11y-live");
    if (live) live.textContent = message;
  }

  function positionSelectionOverlay(row, col) {
    var grid = this && this.selectionOverlay ? this : ((D.getActiveSheetInstance && D.getActiveSheetInstance() && D.getActiveSheetInstance().grid) || VirtualGrid);
    if (!grid.selectionOverlay) return;
    const cwFn = (window.SheetCore && window.SheetCore.colWidth) ? window.SheetCore.colWidth : function () { return COL_WIDTH; };
    const cxFn = (window.SheetCore && window.SheetCore.colX) ? window.SheetCore.colX : function (c) { return HEADER_WIDTH + c * COL_WIDTH; };
    grid.selectionOverlay.style.display = "block";
    grid.selectionOverlay.style.left = (cxFn(col) - 1) + "px";
    grid.selectionOverlay.style.top = (rTop(row) - 1) + "px";
    grid.selectionOverlay.style.width = (cwFn(col) + 2) + "px";
    grid.selectionOverlay.style.height = (rH(row) + 2) + "px";
  }

  function qInGrid(grid, selector) {
    if (grid && grid.windowBody) return grid.windowBody.querySelector(selector);
    return document.querySelector(selector);
  }

  function updateFormulaBar(grid) {
    grid = grid || (D.getActiveSheetInstance && D.getActiveSheetInstance() && D.getActiveSheetInstance().grid) || VirtualGrid;
    const addrEl = qInGrid(grid, "#cellAddress");
    const formulaEl = qInGrid(grid, "#formulaInput");
    if (!addrEl) return;
    if (grid.selectedRow == null || grid.selectedCol == null) {
      addrEl.value = "";
      if (formulaEl) formulaEl.value = "";
      return;
    }
    const ref = colName(grid.selectedCol) + (grid.selectedRow + 1);
    addrEl.value = ref;
    if (formulaEl) {
      const key = grid.selectedRow + "," + grid.selectedCol;
      const cellData = grid.cells.get(key);
      const formula = cellData && cellData.formula ? cellData.formula : "";
      const val = cellData && cellData.value ? cellData.value : "";
      formulaEl.value = formula ? formula : val;
    }
  }

  VirtualGrid.onCellMouseDown = function (e) {
    if (e.button !== 0) return;
    var row = parseInt(e.target.dataset.row, 10);
    var col = parseInt(e.target.dataset.col, 10);
    if (!isNaN(row) && !isNaN(col)) {
      this.selectCell(row, col);
    }
  };

  VirtualGrid.selectCell = function (row, col, preventScroll, suppressCursor) {
    if (D.setActiveSheetInstance && this.instance) D.setActiveSheetInstance(this.instance);
    this.selectedRow = row;
    this.selectedCol = col;
    if (window.SheetFormatUndo && typeof window.SheetFormatUndo.syncButtons === "function") {
      window.SheetFormatUndo.syncButtons();
    }
    positionSelectionOverlay.call(this, row, col);
    updateFormulaBar(this);
    if (!preventScroll) this.ensureVisible(row, col);
    var cellEl = this.bodyInner.querySelector('[data-row="' + row + '"][data-col="' + col + '"]');
    if (cellEl) cellEl.focus({preventScroll: true});
    if (!suppressCursor && window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      var wsIndex = (this.instance && typeof this.instance.worksheetIndex === "number")
        ? this.instance.worksheetIndex : (D.WORKSHEET_INDEX || 0);
      window.GBCollab.send("cursor", { row: row, col: col, worksheet_index: wsIndex });
    }
    if (this.bodyInner && (this.__blurWiredFor !== this.bodyInner)) {
      this.__blurWiredFor = this.bodyInner;
      var grid = this;
      grid.bodyInner.addEventListener('focusout', function (event) {
        var next = event.relatedTarget;
        if (next && grid.bodyInner.contains(next)) return;
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.sendCursor(null);
        }
      });
    }
  };

  VirtualGrid.ensureVisible = function (row, col) {
    var viewTop = this.scrollTop;
    var viewBottom = viewTop + this.viewportHeight;
    var viewLeft = this.scrollLeft;
    var viewRight = viewLeft + this.viewportWidth;
    var cellTop = rTop(row);
    var cellBottom = cellTop + rH(row);
    var cellLeft = this.colXOf(col);
    var cellRight = cellLeft + this.colWidthOf(col);
    if (cellTop < viewTop) this.scrollArea.scrollTop = cellTop - 10;
    else if (cellBottom > viewBottom) this.scrollArea.scrollTop = cellBottom - this.viewportHeight + 10;
    if (cellLeft < viewLeft + HEADER_WIDTH) this.scrollArea.scrollLeft = cellLeft - HEADER_WIDTH - 10;
    else if (cellRight > viewRight) this.scrollArea.scrollLeft = cellRight - this.viewportWidth + 10;
  };

  VirtualGrid.onCellDblClick = function (e) {
    var cell = e.target;
    cell.contentEditable = "true";
    this.editingCell = cell;
    cell.dataset.origVal = cell.textContent || "";
    if (cell.dataset.formula) {
      cell.textContent = cell.dataset.formula;
    }
    var range = document.createRange();
    var sel = window.getSelection();
    range.selectNodeContents(cell);
    range.collapse(false);
    sel.removeAllRanges();
    sel.addRange(range);
    cell.focus();
  };

  D.updateFormulaBar = updateFormulaBar;

  function cellKeyOf(ref) {
    var p = parseCellRef(ref);
    return p ? p.row + "," + p.col : null;
  }

  function cellNodeFor(grid, row, col) {
    if (!grid || !grid.bodyInner || typeof grid.bodyInner.querySelector !== "function") return null;
    return grid.bodyInner.querySelector('[data-row="' + row + '"][data-col="' + col + '"]');
  }

  // #3705 — after a conflict resolution or remote op lands, repaint the live
  // cell/row and formula bar immediately and force an authoritative range read.
  // A plain requestRange() deduped against lastSuccessRange and left the old
  // DOM node on screen until reload.
  function redrawResolved(grid, cell, pos, next) {
    var display = next.value === null || next.value === undefined ? "" : String(next.value);
    var formula = next.formula ? String(next.formula) : "";
    var node = cellNodeFor(grid, pos.row, pos.col) || cell;
    if (node) {
      node.textContent = display;
      if (node.dataset) node.dataset.formula = formula;
      D.syncCellLines?.(node, display);
    }
    if (typeof grid.render === "function") grid.render();
    else if (typeof grid.renderRow === "function") grid.renderRow(pos.row);
    if (grid.selectedRow === pos.row && grid.selectedCol === pos.col) {
      updateFormulaBar(grid);
    }
    grid.lastRenderedRange = null;
    grid.lastSuccessRange = null;
    if (grid.requestRange) {
      grid.requestRange(typeof D.markSheetRecalc === "function" ? D.markSheetRecalc : undefined, { force: true });
    }
  }

  function applyResolvedValue(grid, cell, ref, value, meta) {
    var pos = parseCellRef(ref);
    var key = cellKeyOf(ref);
    if (!key || !pos) return;
    var existing = grid.cells.get(key) || {};
    var next = Object.assign({}, existing);
    var text = value === null || value === undefined ? "" : String(value);
    var formula = meta && meta.formula !== undefined ? meta.formula : null;
    var display = meta && meta.display_value !== undefined ? meta.display_value : null;
    if (display !== null) {
      next.value = display === null || display === undefined ? "" : String(display);
      if (formula) next.formula = String(formula);
      else delete next.formula;
    } else if (formula) {
      next.formula = String(formula);
    } else if (text.charAt(0) === "=") {
      next.formula = text;
      if (next.value === undefined || next.value === null || String(next.value) === text) next.value = "";
    } else {
      next.value = text;
      delete next.formula;
    }
    if (grid.cells && typeof grid.cells.applyServer === "function") grid.cells.applyServer(key, next);
    else grid.cells.set(key, next);
    redrawResolved(grid, cell, pos, next);
  }

  // #3208 — a rejected (stale) write keeps the user's text on screen and offers
  // a resolution instead of silently reverting it.
  function showStaleWrite(grid, cell, ref, mine, conflict) {
    var sheetId = D.currentSheetId(grid.instance || grid);
    var SV = window.SheetVersion;
    var key = cellKeyOf(ref);
    if (!SV || typeof SV.showConflict !== "function") {
      if (cell) cell.textContent = cell.dataset.origVal || "";
      D.syncCellLines?.(cell);
      var fallback = tr("sheet-conflict-unavailable", "The cell changed; reload before editing it again.");
      if (window.sheetNotify) window.sheetNotify(fallback, true);
      announce(grid, fallback);
      return;
    }
    SV.showConflict({
      docId: sheetId,
      ref: ref,
      mine: mine,
      conflict: conflict,
      onResolve: function (kind, value) {
        if (kind === "take") {
          if (key && typeof conflict.current_seq === "number") {
            SV.markApplied(sheetId, key, conflict.current_seq);
            SV.observe(sheetId, conflict.current_seq);
          }
          applyResolvedValue(grid, cell, ref, value);
          SV.announce(tr("sheet-conflict-took-theirs", "Kept the other author's value."));
          return;
        }
        // keep / merge: rebase the write on the version the conflict reported,
        // then resend it through the normal stamped write path.
        if (typeof conflict.current_seq === "number") {
          if (key) SV.markApplied(sheetId, key, conflict.current_seq);
          SV.observe(sheetId, conflict.current_seq);
        }
        D.SheetAPI.updateCell(ref, value, grid.instance || grid)
          .then(function (res) {
            if (res && res.stale) {
              showStaleWrite(grid, cell, ref, value, res.conflict);
              return;
            }
            if (res && res.success !== false) {
              applyResolvedValue(grid, cell, ref, value, {
                formula: res.formula !== undefined ? res.formula : (String(value || "").charAt(0) === "=" ? String(value) : null),
                display_value: res.display_value !== undefined ? res.display_value : null
              });
              SV.announce(tr("sheet-conflict-resolved", "Resolved — your edit was saved."));
              return;
            }
            if (cell) cell.textContent = value;
            D.syncCellLines?.(cell, value);
            SV.announce((res && res.error) || tr("status-error", "Error"));
          });
      }
    });
  }

  VirtualGrid.onCellBlur = function (e) {
    var self = this;
    var cell = e.target;
    if (self.editingCell !== cell) return;
    self.editingCell = null;
    cell.contentEditable = "false";
    cell.style.outline = "none";
    cell.style.zIndex = "1";

    const ref = cell.dataset.ref;
    const val = cell.textContent || "";
    D.syncCellLines?.(cell, val);
    const origVal = cell.dataset.origVal || "";

    if (val === origVal) {
      if (cell.dataset.formula) {
        const key = cell.dataset.row + "," + cell.dataset.col;
        const cellData = self.cells.get(key);
        cell.textContent = cellData && cellData.value !== null && cellData.value !== undefined
          ? String(cellData.value) : "";
        D.syncCellLines?.(cell);
      }
      return;
    }

    // #3705 — keep the edited value in the grid model immediately so a
    // repaint (selection move, remote cursor, undo preview) cannot flash the
    // old value while the write is in flight. Rejections roll it back.
    var cellKey = cell.dataset.row + "," + cell.dataset.col;
    var previousCell = self.cells ? self.cells.get(cellKey) : null;
    var previousSnapshot = previousCell ? Object.assign({}, previousCell) : null;
    var optimisticCell = null;
    function restoreCellModel() {
      if (!self.cells || !optimisticCell || self.cells.get(cellKey) !== optimisticCell) return;
      if (previousSnapshot) self.cells.set(cellKey, previousSnapshot);
      else if (typeof self.cells.delete === "function") self.cells.delete(cellKey);
      else self.cells.set(cellKey, {});
    }
    if (self.cells && typeof self.cells.set === "function" && !isNaN(parseInt(cell.dataset.row, 10)) &&
        !isNaN(parseInt(cell.dataset.col, 10))) {
      optimisticCell = Object.assign({}, previousSnapshot || {});
      if (val.charAt(0) === "=") {
        optimisticCell.formula = val;
        optimisticCell.value = previousSnapshot && previousSnapshot.value != null &&
          !previousSnapshot.formula ? String(previousSnapshot.value) : "";
      } else {
        optimisticCell.value = val;
        optimisticCell.formula = undefined;
      }
      self.cells.set(cellKey, optimisticCell);
      cell.dataset.formula = optimisticCell.formula || "";
      self.lastRenderedRange = null;
    }
    D.SheetAPI.updateCell(ref, val, self.instance || self).then(function (res) {
      if (res && res.stale) {
        // Keep the user's text on screen; the conflict bar resolves it.
        showStaleWrite(self, cell, ref, val, res.conflict);
        return;
      }
      if (res && res.success) {
        self.lastRenderedRange = null;
        self.requestRange(D.markSheetRecalc);
        if (typeof self.onCellValueChanged === "function") {
          var dstRow = parseInt(cell.dataset.row, 10);
          var dstCol = parseInt(cell.dataset.col, 10);
          if (!isNaN(dstRow) && !isNaN(dstCol)) self.onCellValueChanged(dstRow, dstCol, val);
        }
        return;
      }
      if (res && res.queued) return;
      restoreCellModel();
      cell.textContent = origVal;
      D.syncCellLines?.(cell, origVal);
      const message = (res && res.error) || tr("status-error", "Error");
      if (window.sheetNotify) window.sheetNotify(message, true);
      announce(self, message);
    });

    // The REST write above is the single write path: it broadcasts the stamped
    // `cell_update` to peers. Sending the same edit over the socket too applied
    // one edit twice (#3208).
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      window.GBCollab.sendTypingStop();
    }
  };

  VirtualGrid.onCellKeyDown = function (e) {
    if (typeof this.handleGridKeyDown === "function") {
      return this.handleGridKeyDown(e, this);
    }
    var cell = e.target;
    var row = parseInt(cell.dataset.row, 10);
    var col = parseInt(cell.dataset.col, 10);
    if (isNaN(row) || isNaN(col)) return;
    if (e.key === "ArrowDown") { e.preventDefault(); this.selectCell(row + 1, col); }
    else if (e.key === "ArrowUp" && row > 0) { e.preventDefault(); this.selectCell(row - 1, col); }
    else if (e.key === "ArrowRight") { e.preventDefault(); this.selectCell(row, col + 1); }
    else if (e.key === "ArrowLeft" && col > 0) { e.preventDefault(); this.selectCell(row, col - 1); }
  };

  VirtualGrid.startEditingCell = function (cell) {
    if (!cell) return;
    cell.contentEditable = "true";
    this.editingCell = cell;
    cell.dataset.origVal = cell.textContent || "";
    if (cell.dataset.formula) {
      cell.textContent = cell.dataset.formula;
    }
    cell.focus();
    var range = document.createRange();
    var sel = window.getSelection();
    range.selectNodeContents(cell);
    range.collapse(false);
    sel.removeAllRanges();
    sel.addRange(range);
  };

  VirtualGrid.formatSelectedCell = function (styleProps) {
    var row = this.selectedRow;
    var col = this.selectedCol;
    if (row == null || col == null) return Promise.resolve(null);
    var self = this;
    var inst = self.instance || (D.getActiveSheetInstance && D.getActiveSheetInstance());
    var startRow = row;
    var startCol = col;
    var endRow = row;
    var endCol = col;
    try {
      var adv = window.SheetAdvanced;
      var sel = adv && typeof adv.getSelection === "function" ? adv.getSelection() : null;
      if (sel && typeof sel.startRow === "number" && typeof sel.startCol === "number") {
        startRow = Math.min(sel.startRow, row);
        startCol = Math.min(sel.startCol, col);
        endRow = Math.max(typeof sel.endRow === "number" ? sel.endRow : row, row);
        endCol = Math.max(typeof sel.endCol === "number" ? sel.endCol : col, col);
      }
    } catch (e) {   }
    var spanRows = Math.max(endRow - startRow + 1, 1);
    var spanCols = Math.max(endCol - startCol + 1, 1);
    var sheetId = D.currentSheetId(inst);
    var keys = [];
    for (var rk = startRow; rk <= endRow; rk++) {
      for (var ck = startCol; ck <= endCol; ck++) keys.push(rk + "," + ck);
    }
    var undo = window.SheetUndo;
    var before = undo && typeof undo.formatSnapshot === "function" ? undo.formatSnapshot(keys) : null;
    return D.SheetAPI.format({
        sheet_id: sheetId,
        worksheet_index: inst && typeof inst.worksheetIndex === "number" ? inst.worksheetIndex : D.WORKSHEET_INDEX,
        start_row: startRow,
        start_col: startCol,
        end_row: endRow,
        end_col: endCol,
        style: styleProps
    }).then(function () {
      if (sheetId !== D.currentSheetId(inst)) return;
      for (var r2 = startRow; r2 <= endRow; r2++) {
        for (var c2 = startCol; c2 <= endCol; c2++) {
          var key = r2 + "," + c2;
          var existing = self.cells.get(key) || {};
          var mergedStyle = Object.assign({}, existing.style || {}, styleProps);
          existing.style = mergedStyle;
          self.cells.set(key, existing);
          var node = self.bodyInner.querySelector('[data-row="' + r2 + '"][data-col="' + c2 + '"]');
          if (node) self.applyCellStyle(node, existing);
        }
      }
      if (typeof self.render === "function" && (spanRows > 1 || spanCols > 1)) self.render();
      if (undo && before && typeof undo.recordFormat === "function") {
        undo.recordFormat("Format", before, undo.formatSnapshot(keys));
        if (undo.updateButtons) undo.updateButtons();
      }
      if (window.SheetFormatUndo && typeof window.SheetFormatUndo.syncButtons === "function") {
        window.SheetFormatUndo.syncButtons();
      }
    }).catch(function (err) {
      if (window.sheetNotify) window.sheetNotify(err.message, true);
      return null;
    });
  };

  var D2 = window.SheetDefaults;
  for (var _k4 in VirtualGrid) {
    if (typeof VirtualGrid[_k4] === "function") D2.GridProto[_k4] = VirtualGrid[_k4];
  }
})();
