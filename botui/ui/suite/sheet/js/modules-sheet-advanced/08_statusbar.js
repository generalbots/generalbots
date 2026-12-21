"use strict";

(function () {
  let bar = null;

  function grid() {
    var D = window.SheetDefaults;
    var inst = D && D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    if (inst && inst.grid) return inst.grid;
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  const colName = window.SheetCore.colName;

  function host() {
    var D = window.SheetDefaults;
    var inst = D && D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    if (inst && inst.host) return inst.host;
    if (window.SheetCore && window.SheetCore.getHost) return window.SheetCore.getHost();
    return document.getElementById("sheet-content");
  }

  function ensureBar() {
    if (bar && bar.isConnected) return bar;
    const h = host();
    if (!h) return null;
    var existing = h.querySelector('.ss-status-bar');
    if (existing) { bar = existing; return bar; }
    bar = document.createElement("div");
    bar.className = "ss-status-bar";
    bar.style.cssText = "display:flex;align-items:center;gap:24px;padding:4px 16px;background:var(--sheet-bg, var(--id-ink));border-top:1px solid var(--sheet-border, var(--id-ink));flex-shrink:0;font-size: var(--id-text-xs);color:var(--sheet-muted, var(--id-gray-400));min-height:26px;";
    bar.innerHTML =
      '<span class="ss-status-range" style="font-family:monospace;font-weight:600;color:var(--sheet-fg, var(--id-gray-100));min-width:80px;"></span>' +
      '<span class="ss-status-sum">Σ = <b></b></span>' +
      '<span class="ss-status-avg">AVG = <b></b></span>' +
      '<span class="ss-status-count">COUNT = <b></b></span>' +
      '<span class="ss-status-hint" style="margin-left:auto;opacity:0.8;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:60%;"></span>';
    var hint = bar.querySelector(".ss-status-hint");
    var hintText = (window.SheetI18n && typeof window.SheetI18n.t === "function")
      ? window.SheetI18n.t("sheet-resize-hint", "Drag column or row borders to resize. Double-click a border to autofit. Right-click a header for more options.")
      : "Drag column or row borders to resize. Double-click a border to autofit. Right-click a header for more options.";
    hint.textContent = hintText;
    hint.title = hintText;
    h.appendChild(bar);
    return bar;
  }

  function num(v) {
    if (v == null || v === "") return null;
    const n = Number(v);
    return isNaN(n) ? null : n;
  }

  function fmt(n) {
    if (n == null) return "—";
    const num = Number(n);
    if (isNaN(num)) return String(n);
    return Number.isInteger(num) ? String(num) : num.toFixed(2);
  }

  function update() {
    const g = grid();
    const sel = window.SheetAdvanced ? window.SheetAdvanced.getSelection() : null;
    const b = ensureBar();
    if (!g || !sel || !b) return;
    const ref = colName(sel.startCol) + (sel.startRow + 1) + ":" + colName(sel.endCol) + (sel.endRow + 1);
    let sum = 0;
    let sumN = 0;
    let count = 0;
    for (let r = sel.startRow; r <= sel.endRow; r++) {
      for (let c = sel.startCol; c <= sel.endCol; c++) {
        const d = g.cells.get(r + "," + c);
        const v = d ? (d.value != null ? d.value : (d.formula || "")) : "";
        if (v === "" || String(v).indexOf("#") === 0) continue;
        count++;
        const n = num(v);
        if (n != null) {
          sum += n;
          sumN++;
        }
      }
    }
    b.querySelector(".ss-status-range").textContent = ref;
    b.querySelector(".ss-status-sum b").textContent = fmt(sumN ? sum : "—");
    b.querySelector(".ss-status-avg b").textContent = fmt(sumN ? sum / sumN : "—");
    b.querySelector(".ss-status-count b").textContent = String(count);
  }

  function wire() {
    document.addEventListener("gb-sheet-selection", update);
    document.addEventListener("gb-sheet-tab", function () { setTimeout(update, 50); });
    window.addEventListener("gb-sheet-locale", function () {
      var b = ensureBar();
      if (!b) return;
      var hint = b.querySelector(".ss-status-hint");
      if (!hint) return;
      var text = (window.SheetI18n && typeof window.SheetI18n.t === "function")
        ? window.SheetI18n.t("sheet-resize-hint", "Drag column or row borders to resize. Double-click a border to autofit. Right-click a header for more options.")
        : "Drag column or row borders to resize. Double-click a border to autofit. Right-click a header for more options.";
      hint.textContent = text;
      hint.title = text;
    });
    window.addEventListener("resize", update);
    setTimeout(update, 200);
  }

  window.SheetStatusBar = { update: update, wire: wire };

  setTimeout(wire, 0);
})();