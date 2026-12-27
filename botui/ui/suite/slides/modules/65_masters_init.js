"use strict";
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var bound = false;

  function render() {
    var api = M.openDialog({
      onBuild: function (dialog) {
        var state = M.init();
        dialog.body.appendChild(M.localNote());
        dialog.body.appendChild(M.buildThemePanel(dialog, state));
        dialog.body.appendChild(M.buildInheritPanel(dialog, state));
        dialog.body.appendChild(M.buildApplyPanel(dialog, state));
        dialog.body.appendChild(M.buildLayoutPanel(dialog, state));
        dialog.body.appendChild(M.buildBrandPanel(dialog, state));
        dialog.body.appendChild(M.buildReviewPanel(dialog, state));
        dialog.body.appendChild(M.buildTemplatesPanel(dialog, state));
      }
    });
    M.emit("open", api);
    return api;
  }
  M.open = function () {
    if (typeof M.loadThemeSource !== "function") return Promise.resolve(render());
    return M.loadThemeSource().then(render, function () { return render(); });
  };

  function bind() {
    if (bound) return;
    var button = document.getElementById("slMastersBtn");
    if (!button) return;
    bound = true;
    button.addEventListener("click", function () { M.open(); });
  }

  M.initUI = function () {
    M.init();
    bind();
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", M.initUI);
  } else {
    M.initUI();
  }
})(typeof window !== "undefined" ? window : globalThis);
