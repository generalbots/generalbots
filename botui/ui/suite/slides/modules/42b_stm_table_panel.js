"use strict";
(function () {
  var STM = window.SlidesTableMedia = window.SlidesTableMedia || {};

  STM.syncTablePanel = function () {
    var state = STM.tableState;
    var panel = state && state.panel;
    if (!panel) return;
    var options = state.options || STM.tableDefaults();
    panel.headerInput.checked = !!options.header;
    panel.bandedInput.checked = !!options.banded;
    panel.bordersInput.checked = !!options.borders;
    panel.paddingInput.value = String(options.padding === undefined ? 4 : options.padding);
    panel.alignSelect.value = options.align || "left";
    panel.styleSelect.value = options.style || "plain";
    panel.widths.innerHTML = "";
    var widths = options.widths || [];
    var model = state.model;
    for (var i = 0; i < (model ? model.cols : 0); i++) {
      var input = document.createElement("input");
      input.type = "number";
      input.min = "0";
      input.step = "10";
      input.value = String(widths[i] || "");
      STM.labelled(input, "data-i18n-aria-label", "slides-stm-table-width", "Column width");
      input.addEventListener("change", function () {
        var current = STM.tableById(state.activeId);
        if (!current) return;
        var before = { model: STM.cloneTable(state.model), options: STM.cloneTable(state.options) };
        var all = Array.prototype.slice.call(panel.widths.querySelectorAll("input"));
        var nextOptions = STM.tableWidths(state.model, state.options, all.map(function (node) { return node.value; }));
        STM.tableCommit(current, before, { model: STM.cloneTable(state.model), options: nextOptions },
          "slides-stm-table-widths-saved", "Column widths updated");
      });
      panel.widths.appendChild(input);
    }
  };

  var boundaryToken = 0;

  function renderBoundaryHint(info) {
    var state = STM.tableState;
    var panel = state && state.panel;
    if (!panel || !panel.rowBoundaryHint || !info) return;
    panel.rowBoundaryHint.removeAttribute("data-i18n");
    var text;
    if (info.allowed === true) {
      text = STM.tr("slides-stm-table-row-boundary-valid",
        "Row insertion here keeps merged cells intact.");
      panel.rowBoundaryHint.classList.remove("stm-boundary-hint-blocked");
    } else if (info.allowed === false) {
      var reason = STM.boundaryRefusalKey(info.code);
      text = STM.tr("slides-stm-table-row-boundary-blocked",
        "Row insertion blocked: { $reason }",
        { reason: STM.tr(reason[0], reason[1]) });
      panel.rowBoundaryHint.classList.add("stm-boundary-hint-blocked");
    } else {
      text = STM.tr("slides-stm-table-row-boundary-unavailable",
        "Row insertion check unavailable; the server will validate the edit.");
      panel.rowBoundaryHint.classList.remove("stm-boundary-hint-blocked");
    }
    panel.rowBoundaryHint.textContent = text;
  }

  STM.renderTableBoundaryHint = renderBoundaryHint;

  STM.showTableBoundaryError = function (info) {
    if (!info) return;
    var reason = STM.boundaryRefusalKey(info.code);
    STM.status("slides-stm-table-row-boundary-blocked",
      "Row insertion blocked: { $reason }",
      { reason: STM.tr(reason[0], reason[1]) });
    renderBoundaryHint(info);
  };

  STM.syncTableBoundaryHint = function () {
    var state = STM.tableState;
    var panel = state && state.panel;
    if (!panel || !state.model || typeof STM.tableRowInsertBoundary !== "function") return;
    var canvas = STM.canvas();
    var selected = canvas && canvas.querySelector
      ? canvas.querySelector('[data-stm-r][data-stm-c][data-stm-selected="1"]') : null;
    var row = 0;
    if (selected) {
      row = parseInt(selected.getAttribute("data-stm-r"), 10) || 0;
    } else if (state.cell && typeof state.cell.getAttribute === "function") {
      row = parseInt(state.cell.getAttribute("data-stm-r"), 10) || 0;
    }
    var rows = state.model.grid.length;
    var above = STM.tableRowInsertBoundary(state.model, Math.max(0, Math.min(rows, row)));
    var below = STM.tableRowInsertBoundary(state.model, Math.max(0, Math.min(rows, row + 1)));
    var chosen = above.allowed === false ? above : (below.allowed === false ? below : above);
    boundaryToken += 1;
    var token = boundaryToken;
    renderBoundaryHint(chosen);
    if (typeof STM.previewTableRowBoundary === "function") {
      STM.previewTableRowBoundary(state.model, chosen.before, function (info) {
        if (token !== boundaryToken) return;
        renderBoundaryHint(info);
      });
    }
  };
})();
