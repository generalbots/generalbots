"use strict";


(function (app) {
  function bindConverter(box) {
    var category = box.querySelector("#gb-calc-conv-cat");
    var amount = box.querySelector("#gb-calc-conv-amt");
    var from = box.querySelector("#gb-calc-conv-from");
    var to = box.querySelector("#gb-calc-conv-to");
    var swap = box.querySelector("#gb-calc-conv-swap");
    if (!category || !amount || !from || !to || !swap) return;
    category.addEventListener("change", app.onConverterCategory);
    amount.addEventListener("input", app.computeConverter);
    from.addEventListener("change", app.computeConverter);
    to.addEventListener("change", app.computeConverter);
    swap.addEventListener("click", function () {
      var previous = from.value;
      from.value = to.value;
      to.value = previous;
      app.computeConverter();
    });
  }

  function init() {
    var box = document.getElementById("gb-calc-root") ||
      (document.currentScript ? document.currentScript.closest(".gb-calc") : null);
    if (!box || box.dataset.calcInit === "1") return;
    box.dataset.calcInit = "1";

    app.loadState();
    app.renderPads();
    app.renderTabs();
    app.renderAngle();
    app.renderMemory();
    app.renderHistory();
    app.renderScreen();
    app.renderModeHint();

    var exprInput = box.querySelector("#gb-calc-expr");
    if (exprInput) exprInput.focus();

    app.bindEvents();
    bindConverter(box);

    if (typeof ResizeObserver === "function") {
      var focusObserver = new ResizeObserver(function () {
        if (!box.isConnected) {
          focusObserver.disconnect();
          return;
        }
        var focused = document.activeElement;
        if (app.state.historyOpen && box.contains(focused) && focused.getClientRects().length) {
          focused.scrollIntoView({ block: "nearest", inline: "nearest" });
        }
      });
      focusObserver.observe(box);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})(window.GBCalc);
