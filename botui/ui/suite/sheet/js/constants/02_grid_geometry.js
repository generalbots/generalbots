"use strict";

(function () {
  var D = window.SheetDefaults;
  var ROW_HEIGHT = D.ROW_HEIGHT;
  var COL_WIDTH = D.COL_WIDTH;
  var HEADER_WIDTH = D.HEADER_WIDTH;
  var OVERSCAN = D.OVERSCAN;
  var rTop = D.rTop;
  var rH = D.rH;
  var rowIdx = D.rowIdx;

  D.GridProto = D.GridProto || {};

  function markSheetRecalc() {
    if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "recalc");
  }
  D.markSheetRecalc = markSheetRecalc;

  function makeCellCache() {
    return typeof D.createCellCache === "function" ? D.createCellCache() : new Map();
  }

  function freshGridState() {
    return {
      totalRows: D.DEFAULT_TOTAL_ROWS,
      totalCols: D.DEFAULT_TOTAL_COLS,
      scrollTop: 0,
      scrollLeft: 0,
      viewportHeight: 0,
      viewportWidth: 0,
      cells: makeCellCache(),
      pool: [],
      usedCount: 0,
      root: null,
      headerRow: null,
      headerCol: null,
      body: null,
      requestSeq: 0,
      lastRenderedRange: null,
      rangeInFlight: null,
      lastSuccessRange: null,
      failedRange: null,
      rangeFailureNode: null,
      rangeFailureText: null,
      rangeFailureButton: null,
      __cacheScope: null,
      selectedRow: 0,
      selectedCol: 0,
      editingCell: null,
      selectionOverlay: null,
      scrollArea: null,
      midRow: null,
      bodyInner: null,
      headerColPool: [],
      __totalColsWidth: 0,
      host: null,
      instance: null,
      a11yRowGroup: null,
      a11yRowPool: [],
      a11yLive: null,
      a11yAnnounceTimer: 0,
      a11yGridId: null,
      a11yLastSelectionKey: null,
    };
  }

  D.createVirtualGrid = function () {
    var g = freshGridState();
    var src = D.virtualGrid || {};
    for (var k in src) {
      if (typeof src[k] === "function") g[k] = src[k];
    }
    var p = D.GridProto || {};
    for (var k2 in p) {
      if (typeof p[k2] === "function" && !g[k2]) g[k2] = p[k2];
    }
    return g;
  };

  const VirtualGrid = D.createVirtualGrid();

  VirtualGrid.updateViewport = function () {
    this.viewportHeight = this.scrollArea.clientHeight;
    this.viewportWidth = this.scrollArea.clientWidth;
  };

  VirtualGrid.onScroll = function () {
    this.scrollTop = this.scrollArea.scrollTop;
    this.scrollLeft = this.scrollArea.scrollLeft;
    this.headerRow.style.transform = "translateX(" + (-this.scrollLeft) + "px)";
    (this.headerColPool || []).forEach(function (node) {
      if (node && node.style.display !== "none") node.style.left = this.scrollLeft + "px";
    }, this);
    this.renderHeaders();
    this.requestRange();
  };

  // Row-header nodes normally live inside the scrollable bodyInner. That
  // container is null until init() runs (and on freshly created grids), so
  // resolve/create a host lazily instead of dereferencing bodyInner.
  VirtualGrid.headerColContainer = function () {
    var inner = this.bodyInner;
    if (inner && typeof inner.appendChild === "function") return inner;
    if (!this.headerColHost || typeof this.headerColHost.appendChild !== "function") {
      this.headerColHost = document.createElement("div");
      this.headerColHost.className = "vg-header-col-host";
      this.headerColHost.style.cssText = "position:absolute;top:0;left:0;width:0;height:0;pointer-events:none;z-index:5;";
    }
    var parent = this.body || this.scrollArea || this.root;
    if (parent && typeof parent.appendChild === "function" && this.headerColHost.parentNode !== parent) {
      parent.appendChild(this.headerColHost);
    }
    return this.headerColHost;
  };

  VirtualGrid.getOrCreateHeaderColNode = function (idx) {
    if (!this.headerColPool) this.headerColPool = [];
    let node;
    if (idx >= 0 && idx < this.headerColPool.length) {
      node = this.headerColPool[idx];
    }
    if (!node) {
      node = document.createElement("div");
      node.className = "ss-row-header";
      node.tabIndex = -1;
      node.title = (window.SheetI18n && typeof window.SheetI18n.t === "function")
        ? window.SheetI18n.t("sheet-resize-grip-row", "Drag to resize row")
        : "Drag to resize row";
      node.style.cssText = "position:absolute;width:" + HEADER_WIDTH + "px;height:" + ROW_HEIGHT + "px;background:var(--sheet-bg, var(--id-ink));color:var(--sheet-muted, var(--id-gray-400));text-align:center;line-height:" + ROW_HEIGHT + "px;font-size: var(--id-text-xs);border-bottom:1px solid var(--sheet-border, var(--id-ink));border-right:1px solid var(--sheet-border, var(--id-ink));box-sizing:border-box;z-index:5;";
      this.headerColContainer().appendChild(node);
      if (idx >= 0 && idx < this.headerColPool.length) this.headerColPool[idx] = node;
      else this.headerColPool.push(node);
    }
    return node;
  };

  VirtualGrid.visibleRowRange = function () {
    const start = Math.max(0, rowIdx(this.scrollTop) - OVERSCAN);
    let end = start;
    let h = 0;
    for (let r = start; r < this.totalRows && h < this.viewportHeight; r++, end = r + 1) {
      h += rH(r);
    }
    end = Math.min(this.totalRows, end + OVERSCAN);
    return { start: start, end: end };
  };

  VirtualGrid.colWidthOf = function (c) {
    if (window.SheetCore && window.SheetCore.colWidth) return window.SheetCore.colWidth(c);
    return COL_WIDTH;
  };

  VirtualGrid.rowHeightOf = function (r) {
    if (window.SheetCore && window.SheetCore.rowHeight) return window.SheetCore.rowHeight(r);
    return ROW_HEIGHT;
  };

  VirtualGrid.colXOf = function (c) {
    if (window.SheetCore && window.SheetCore.colX) return window.SheetCore.colX(c);
    return HEADER_WIDTH + c * COL_WIDTH;
  };

  VirtualGrid.totalColsWidth = function () {
    if (!this.__totalColsWidth) {
      this.__totalColsWidth = HEADER_WIDTH + this.totalCols * COL_WIDTH;
    }
    return this.__totalColsWidth;
  };

  VirtualGrid.visibleColRange = function () {
    if (window.SheetCore && window.SheetCore.computeVisibleColRange) {
      return window.SheetCore.computeVisibleColRange({
        scrollLeft: this.scrollLeft,
        viewportWidth: this.viewportWidth,
        totalCols: this.totalCols,
        colXOf: this.colXOf.bind(this),
        colWidthOf: this.colWidthOf.bind(this),
      });
    }
    const viewLeft = this.scrollLeft + HEADER_WIDTH;
    const viewRight = viewLeft + this.viewportWidth;
    let lo = 0;
    let hi = this.totalCols - 1;
    let start = 0;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (this.colXOf(mid) < viewLeft) { start = mid; lo = mid + 1; }
      else { hi = mid - 1; }
    }
    start = Math.max(0, start);
    let end = start + 1;
    for (let c = start; c < this.totalCols; c++) {
      if (this.colXOf(c) <= viewRight) end = c + 1;
      else break;
    }
    return { start: start, end: Math.min(this.totalCols, end) };
  };

  function boundSheetId(inst) {
    if (!inst) return "";
    var shellReader = D.boundSheetId;
    if (typeof shellReader === "function" && shellReader !== boundSheetId) {
      return shellReader(inst);
    }
    return (inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId || "";
  }
  D.boundSheetId = boundSheetId;

  VirtualGrid.currentCacheScope = function () {
    var inst = this.instance || null;
    var ws = inst && typeof inst.worksheetIndex === "number"
      ? inst.worksheetIndex
      : (typeof D.WORKSHEET_INDEX === "number" ? D.WORKSHEET_INDEX : 0);
    var sessionScope = D.cellCacheSessionScope ? D.cellCacheSessionScope() : "";
    return JSON.stringify([sessionScope, boundSheetId(inst), ws]);
  };

  // Switching workbook or worksheet is a new scope: no cell from the previous
  // scope can be trusted, and a pending local value must not leak across it.
  VirtualGrid.resetCellCache = function () {
    this.requestSeq++;
    this.cells = makeCellCache();
    this.rangeInFlight = null;
    this.lastSuccessRange = null;
    this.failedRange = null;
    this.pendingRange = null;
    this.lastRenderedRange = null;
    this.hideRangeFailure();
    if (window.SheetViewportGeometry &&
        typeof window.SheetViewportGeometry.clear === "function") {
      window.SheetViewportGeometry.clear(this);
    }
  };

  // A remote edit, structural change or explicit clear invalidates the affected
  // clean tiles. The next requestRange re-fetches instead of deduplicating.
  VirtualGrid.invalidateCell = function (row, col) {
    this.requestSeq++;
    var key = String(row) + "," + String(col);
    if (this.cells && typeof this.cells.delete === "function") this.cells.delete(key);
    this.rangeInFlight = null;
    this.failedRange = null;
    this.pendingRange = null;
    this.hideRangeFailure();
    this.lastSuccessRange = null;
    this.lastRenderedRange = null;
  };

  VirtualGrid.invalidateAllCells = function () {
    this.requestSeq++;
    if (this.cells && typeof this.cells.clear === "function") this.cells.clear();
    this.rangeInFlight = null;
    this.lastSuccessRange = null;
    this.failedRange = null;
    this.pendingRange = null;
    this.lastRenderedRange = null;
    this.hideRangeFailure();
  };

  VirtualGrid.showRangeFailure = function (message) {
    var label = message || D.a11yT("gb-state-error-title", "Could not load this content");
    this.rangeFailureMessage = label;
    var host = this.root || this.body;
    if (!host || typeof document === "undefined" || typeof document.createElement !== "function") return;
    if (!this.rangeFailureNode) {
      var node = document.createElement("div");
      node.className = "vg-range-failure";
      node.setAttribute("role", "status");
      node.setAttribute("aria-live", "polite");
      node.style.cssText = "position:absolute;left:var(--id-space-2,8px);top:var(--id-space-2,8px);right:var(--id-space-2,8px);z-index:20;display:flex;align-items:center;gap:var(--id-space-2,8px);padding:var(--id-space-2,8px) var(--id-space-3,12px);border-radius:var(--id-radius-panel,6px);background:var(--id-surface,var(--sheet-bg));color:var(--sheet-fg);border:1px solid var(--sheet-border);font-size:var(--id-text-xs);";
      var text = document.createElement("span");
      text.className = "vg-range-failure-text";
      node.appendChild(text);
      var button = document.createElement("button");
      button.type = "button";
      button.className = "vg-range-failure-retry";
      button.style.cssText = "margin-left:auto;padding:var(--id-space-1,4px) var(--id-space-3,12px);border-radius:var(--id-radius-sm,4px);border:1px solid var(--id-accent,var(--sheet-border));background:transparent;color:var(--id-accent,var(--sheet-fg));cursor:pointer;";
      button.addEventListener("click", this.retryFailedRange.bind(this));
      node.appendChild(button);
      host.appendChild(node);
      this.rangeFailureNode = node;
      this.rangeFailureText = text;
      this.rangeFailureButton = button;
    }
    if (this.rangeFailureText) this.rangeFailureText.textContent = label;
    if (this.rangeFailureButton) this.rangeFailureButton.textContent = D.a11yT("action-retry", "Retry");
    this.rangeFailureNode.style.display = "flex";
  };

  VirtualGrid.hideRangeFailure = function () {
    if (this.rangeFailureNode) this.rangeFailureNode.style.display = "none";
  };

  // Retry the viewport currently on screen without requiring a scroll that
  // changes the visible range. A failed request never stays deduplicated.
  VirtualGrid.retryFailedRange = function () {
    if (!this.failedRange) return false;
    this.failedRange = null;
    this.hideRangeFailure();
    this.lastSuccessRange = null;
    this.lastRenderedRange = null;
    this.requestRange(null, { force: true });
    return true;
  };

  VirtualGrid.requestRange = function (afterApply, options) {
    if (this.skipFirstRange) {
      this.skipFirstRange = false;
      return;
    }
    if (!this.viewportHeight) return;
    if (D.isSheetOpenPending && D.isSheetOpenPending(this.instance)) return;
    var force = options === true || !!(options && options.force);
    if (typeof this.currentCacheScope === "function") {
      var scope = this.currentCacheScope();
      if (this.__cacheScope !== scope) {
        // First request adopts the scope without discarding edits made before
        // it; only a real scope change drops the previous sheet's cache.
        if (this.__cacheScope !== null) this.resetCellCache();
        this.__cacheScope = scope;
      }
    }
    const range = this.visibleRowRange();
    const cols = this.visibleColRange();
    const rangeKey = range.start + ":" + range.end + "|" + cols.start + ":" + cols.end;
    const inst = this.instance;
    const issuedId = boundSheetId(inst);
    const writeRevision = D.dirtyRevisions && D.dirtyRevisions.get(issuedId) || 0;
    const pendingWrites = D.pendingWrites && D.pendingWrites.has(issuedId);
    if (this.lastSuccessRange === rangeKey && this.lastSuccessWriteRevision !== writeRevision) {
      this.lastSuccessRange = null;
      this.lastRenderedRange = null;
    }
    if (!force) {
      if (this.rangeInFlight === rangeKey) return;
      if (this.lastSuccessRange === rangeKey) { this.lastRenderedRange = rangeKey; return; }
      if (this.failedRange && this.failedRange.key === rangeKey) {
        if (typeof this.showRangeFailure === "function") this.showRangeFailure();
        return;
      }
      if (this.lastRenderedRange === rangeKey) return;
    }
    this.lastRenderedRange = rangeKey;
    this.rangeInFlight = rangeKey;

    this.renderRowHeaders(range);

    const issuedScope = scope;
    const seq = ++this.requestSeq;
    var self = this;
    D.SheetAPI.getRange(range.start, cols.start, range.end - 1, cols.end - 1, this.instance || this)
      .then(function (data) {
        if (seq !== self.requestSeq || (issuedScope !== undefined && self.currentCacheScope() !== issuedScope)) return;
        if (inst && boundSheetId(inst) !== issuedId) return;
        if (!inst) {
          var active = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
          if (active && boundSheetId(active) !== issuedId) return;
        }
        if (self.rangeInFlight === rangeKey) self.rangeInFlight = null;
        var pendingResponse = !!(data && (data.pending === true || data.status === "pending"));
        if (pendingResponse) {
          // The server stopped on a scan budget before finishing this
          // rectangle. Keep the cells it did return, but never mark the range
          // complete or deduplicate a retry over an incomplete blank area.
          self.lastSuccessRange = null;
          self.lastRenderedRange = null;
          self.pendingRange = {
            key: rangeKey,
            range: range,
            cols: cols,
            continuation: data.continuation || null,
            status: "pending"
          };
        } else {
          self.lastSuccessRange = rangeKey;
          self.lastSuccessWriteRevision = writeRevision;
          self.pendingRange = null;
        }
        self.failedRange = null;
        if (!pendingResponse && typeof self.hideRangeFailure === "function") self.hideRangeFailure();
        if (data && data.cells) {
          if (self.cells && typeof self.cells.applyServerBatch === "function") {
            // Insert the whole reply first: evicting cell by cell would drop
            // the start of a viewport larger than the cache budget.
            var undo = window.GBUndoEngine;
            var queuedOffline = undo && typeof undo.queueSize === "function" && undo.queueSize() > 0;
            var keepLocal = pendingWrites || (D.pendingWrites && D.pendingWrites.has(issuedId)) ||
              (D.dirtyRevisions && (D.dirtyRevisions.get(issuedId) || 0) !== writeRevision) || queuedOffline;
            self.cells.applyServerBatch(data.cells, keepLocal);
          } else {
            for (var k in data.cells) {
              if (self.cells && typeof self.cells.applyServer === "function") {
                self.cells.applyServer(k, data.cells[k]);
              } else if (self.cells && typeof self.cells.set === "function") {
                self.cells.set(k, data.cells[k]);
              }
            }
          }
        }
        if (data && data.total_rows) self.totalRows = Math.max(self.totalRows, data.total_rows);
        if (data && data.total_cols) self.totalCols = Math.max(self.totalCols, data.total_cols);
        self.render();
        if (typeof afterApply === "function") afterApply();
      })
      .catch(function (err) {
        if (seq !== self.requestSeq || (issuedScope !== undefined && self.currentCacheScope() !== issuedScope)) return;
        if (inst && boundSheetId(inst) !== issuedId) return;
        // Clear only this request's reservation: an older successful window
        // stays valid and a newer in-flight window keeps its own key.
        if (self.rangeInFlight === rangeKey) self.rangeInFlight = null;
        if (self.lastRenderedRange === rangeKey) self.lastRenderedRange = null;
        if (self.lastSuccessRange === rangeKey) self.lastSuccessRange = null;
        self.failedRange = { key: rangeKey, range: range, cols: cols, error: err };
        if (typeof self.showRangeFailure === "function") self.showRangeFailure();
        console.debug("[gb-sheet] Range fetch failed:", err);
      });
  };

  VirtualGrid.renderRowHeaders = function (range) {
    if (!this.headerColPool) this.headerColPool = [];
    let headerUsed = 0;
    for (let r = range.start; r < range.end; r++) {
      if (rH(r) === 0) continue;
      const node = this.getOrCreateHeaderColNode(headerUsed++);
      if (!node) continue;
      node.textContent = r + 1;
      node.style.display = "block";
      node.style.left = (this.scrollLeft || 0) + "px";
      node.style.top = rTop(r) + "px";
      node.style.height = rH(r) + "px";
      node.style.lineHeight = rH(r) + "px";
      node.dataset.row = r;
    }
    for (let i = headerUsed; i < this.headerColPool.length; i++) {
      this.headerColPool[i].style.display = "none";
    }
  };

  D.virtualGrid = VirtualGrid;
  for (var _k in VirtualGrid) {
    if (typeof VirtualGrid[_k] === "function") D.GridProto[_k] = VirtualGrid[_k];
  }
})();
