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

  function freshGridState() {
    return {
      totalRows: D.DEFAULT_TOTAL_ROWS,
      totalCols: D.DEFAULT_TOTAL_COLS,
      scrollTop: 0,
      scrollLeft: 0,
      viewportHeight: 0,
      viewportWidth: 0,
      cells: new Map(),
      pool: [],
      usedCount: 0,
      root: null,
      headerRow: null,
      headerCol: null,
      body: null,
      requestSeq: 0,
      lastRenderedRange: null,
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

  VirtualGrid.requestRange = function (afterApply) {
    if (this.skipFirstRange) {
      this.skipFirstRange = false;
      return;
    }
    if (!this.viewportHeight) return;
    if (D.isSheetOpenPending && D.isSheetOpenPending(this.instance)) return;
    const range = this.visibleRowRange();
    const cols = this.visibleColRange();
    const rangeKey = range.start + ":" + range.end + "|" + cols.start + ":" + cols.end;
    if (this.lastRenderedRange === rangeKey) return;
    this.lastRenderedRange = rangeKey;

    this.renderRowHeaders(range);

    const inst = this.instance;
    const issuedId = boundSheetId(inst);
    const seq = ++this.requestSeq;
    var self = this;
    D.SheetAPI.getRange(range.start, cols.start, range.end - 1, cols.end - 1, this.instance || this)
      .then(function (data) {
        if (seq !== self.requestSeq) return;
        if (inst && boundSheetId(inst) !== issuedId) return;
        if (!inst) {
          var active = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
          if (active && boundSheetId(active) !== issuedId) return;
        }
        if (data.cells) {
          for (var k in data.cells) {
            self.cells.set(k, data.cells[k]);
          }
        }
        if (data.total_rows) self.totalRows = Math.max(self.totalRows, data.total_rows);
        if (data.total_cols) self.totalCols = Math.max(self.totalCols, data.total_cols);
        self.render();
        if (typeof afterApply === "function") afterApply();
      })
      .catch(function (err) {
        console.debug("[gb-sheet] Range fetch failed:", err);
      });
  };

  VirtualGrid.renderRowHeaders = function (range) {
    if (!this.headerColPool) this.headerColPool = [];
    let headerUsed = 0;
    for (let r = range.start; r < range.end; r++) {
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
