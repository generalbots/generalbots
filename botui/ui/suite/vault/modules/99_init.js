"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  function boot() {
    Vault.fillFilters();
    if (!Vault.isAdmin()) {
      var importButton = document.getElementById("vault-import-open");
      if (importButton) importButton.hidden = true;
    }
    Vault.bind();
    Vault.refresh();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
