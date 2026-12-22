"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  async function boot() {
    var state = Vault.state;
    await window.GBSession?.ready;
    if (state !== Vault.state || !document.getElementById("vault-dialog")) return;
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
