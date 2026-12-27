"use strict";

/* #4784 — explicit fixture path (`?fixture=1`): an administrator seeds the
 * deterministic metadata/share/audit fixture for their own organization. */
(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.wantsFixture = function () {
    try {
      if (/[?&]fixture=1(?:[&#]|$)/.test(String(window.location?.search || ""))) return true;
      var params = window.__gbAppParams__;
      return !!(params && String(params.fixture) === "1");
    } catch (ignore) {
      return false;
    }
  };

  Vault.runFixture = async function () {
    if (!Vault.wantsFixture()) return false;
    if (!Vault.isAdmin()) {
      Vault.notify(Vault.t("vault-error-forbidden", "Your role does not allow this action."), "error");
      return false;
    }
    try {
      var result = await Vault.seedFixture();
      Vault.notify(Vault.t("vault-fixture-seeded", "Sample fixture is ready."), "info");
      await Vault.refresh(true);
      return result;
    } catch (error) {
      Vault.notify(Vault.errorMessage(error, "vault-fixture-failed",
        "Could not load the sample fixture."), "error");
      return false;
    }
  };
})(window);
