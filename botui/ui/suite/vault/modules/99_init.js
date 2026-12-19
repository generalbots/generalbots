"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  function boot() {
    Vault.fillFilters();
    Vault.bind();
    Vault.refresh();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
