"use strict";

/**
 * Recalculation report (#3309).
 *
 * The per-edit recalculation cap does not refuse the edit: the cells the pass
 * did not reach keep their previous value, and `POST /api/sheet/cell` answers
 * `success: true` with `recalc.skipped` naming every one of them and why
 * (`cap` or `cycle`). Nothing read that field, so a person could lose a
 * recalculated formula without being told. This module renders the report as a
 * warning strip above the grid and clears it on the next complete pass.
 *
 * Wire contract: botserver/crates/botsheet-core/src/types/requests/cells.rs
 * (`RecalcReport { evaluated, hit_cap, skipped: [{key,row,col,sheet,reason}] }`).
 */
(function () {
  var MAX_NAMED_CELLS = 8;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params) || fallback;
    return fallback;
  }

  function colName(idx) {
    var n = idx + 1;
    var s = "";
    while (n > 0) {
      var r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

  function refOf(cell) {
    var ref = colName(cell.col) + (cell.row + 1);
    return cell.sheet ? cell.sheet + "!" + ref : ref;
  }

  function cellList(skipped) {
    var named = skipped.slice(0, MAX_NAMED_CELLS).map(refOf).join(", ");
    if (skipped.length <= MAX_NAMED_CELLS) return named;
    return named + " " + t("sheet-recalc-warning-more", "and { $count } more", {
      count: skipped.length - MAX_NAMED_CELLS,
    });
  }

  function countOf(skipped, reason) {
    var total = 0;
    for (var i = 0; i < skipped.length; i += 1) {
      if (skipped[i] && skipped[i].reason === reason) total += 1;
    }
    return total;
  }

  function host() {
    // One page can host several sheets in windows; the active instance knows
    // which #sheet-content belongs to the grid the edit went to.
    var defaults = window.SheetDefaults;
    var inst = defaults && defaults.getActiveSheetInstance ? defaults.getActiveSheetInstance() : null;
    if (inst && inst.host) return inst.host;
    return document.getElementById("sheet-content");
  }

  function clear() {
    var existing = document.getElementById("sheet-recalc-warning");
    if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
  }

  function line(cls, text) {
    var node = document.createElement("div");
    node.className = cls;
    node.textContent = text;
    return node;
  }

  function render(recalc) {
    var skipped = recalc.skipped;
    var hostNode = host() || document.body || null;
    if (!hostNode) return null;
    clear();
    var bar = document.createElement("div");
    bar.id = "sheet-recalc-warning";
    bar.className = "sheet-recalc-warning";
    bar.setAttribute("role", "status");
    bar.setAttribute("aria-live", "polite");
    if (hostNode === document.body) bar.className += " is-floating";

    var body = document.createElement("div");
    body.className = "sheet-recalc-warning-body";
    body.appendChild(line("sheet-recalc-warning-title",
      t("sheet-recalc-warning-title", "Recalculation stopped early")));
    body.appendChild(line("sheet-recalc-warning-cells", t(
      "sheet-recalc-warning-body",
      "{ $count } cell(s) kept their previous value: { $cells }.",
      { count: skipped.length, cells: cellList(skipped) },
    )));

    var cap = countOf(skipped, "cap");
    var cycle = countOf(skipped, "cycle");
    if (cap > 0) {
      body.appendChild(line("sheet-recalc-warning-hint", t(
        "sheet-recalc-warning-cap",
        "The recalculation cap was reached; raise BOTSHEET_MAX_RECALC_CELLS to recalculate them.",
      )));
    }
    if (cycle > 0) {
      body.appendChild(line("sheet-recalc-warning-hint", t(
        "sheet-recalc-warning-cycle",
        "{ $count } of them sit in a reference cycle and cannot be calculated.",
        { count: cycle },
      )));
    }
    bar.appendChild(body);

    var dismiss = document.createElement("button");
    dismiss.type = "button";
    dismiss.className = "sheet-recalc-warning-dismiss";
    dismiss.textContent = t("sheet-recalc-warning-dismiss", "Dismiss");
    dismiss.addEventListener("click", clear);
    bar.appendChild(dismiss);

    if (hostNode.insertBefore) hostNode.insertBefore(bar, hostNode.firstChild || null);
    else hostNode.appendChild(bar);
    return bar;
  }

  /**
   * Reads the report off a cell-update reply. A reply without `recalc` (a
   * refusal, an offline queue entry) leaves the last known warning in place —
   * it describes the last pass the server actually completed.
   */
  function report(response) {
    var recalc = response && response.recalc;
    if (!recalc || !Array.isArray(recalc.skipped)) return null;
    if (recalc.skipped.length === 0) {
      clear();
      return null;
    }
    return render(recalc);
  }

  window.SheetRecalcWarning = {
    report: report,
    clear: clear,
    refOf: refOf,
  };
})();
