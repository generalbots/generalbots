"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.promptStepUp = function () {
    return new Promise(function (resolve) {
      var dialog = document.getElementById("vault-stepup");
      if (!dialog || dialog.open || !dialog.showModal) return resolve("");
      var input = dialog.querySelector("input");
      dialog.returnValue = "";
      input.value = "";
      dialog.querySelector("button").onclick = function () { dialog.close("cancel"); };
      dialog.addEventListener("close", function () {
        var value = dialog.returnValue === "confirm" ? input.value : "";
        input.value = "";
        resolve(value);
      }, { once: true });
      dialog.showModal();
    });
  };

  Vault.ensureStepUp = async function () {
    var state = Vault.state;
    var request = state.revealId;
    var current = state.stepUp;
    if (current && current.token && current.expiresAt > Date.now() + 5000) {
      return current.token;
    }
    var password = await Vault.promptStepUp();
    if (!password || state !== Vault.state || request !== state.revealId || document.hidden) {
      var cancelled = new Error("step_up_cancelled");
      cancelled.code = "step_up_cancelled";
      throw cancelled;
    }
    var grant = await Vault.stepUp(password);
    if (state !== Vault.state || request !== state.revealId || document.hidden) {
      var stale = new Error("step_up_cancelled");
      stale.code = "step_up_cancelled";
      throw stale;
    }
    state.stepUp = {
      token: grant.token,
      expiresAt: Date.parse(grant.expires_at) || (Date.now() + 240000)
    };
    return grant.token;
  };

  Vault.revealItem = async function (item) {
    if (!item || !item.can_reveal || !item.secret_present) {
      Vault.notify(Vault.deniedMessage(), "error");
      return;
    }
    if (!Vault.state.healthy) return;
    var state = Vault.state;
    var request = ++state.revealId;
    var drawer = document.getElementById("vault-drawer");
    function current() {
      return request === state.revealId && state.selectedId === item.id && drawer.isConnected && !document.hidden;
    }
    try {
      var token = await Vault.ensureStepUp();
      if (!current()) return;
      var result = await Vault.reveal(item.id, token);
      if (!current()) return;
      Vault.state.revealed = {
        itemId: item.id,
        fields: result.fields || {},
        version: result.version || item.credential_version || 1
      };
      Vault.renderDrawer();
      if (Vault.state.hideTimer) clearTimeout(Vault.state.hideTimer);
      Vault.state.hideTimer = setTimeout(function () {
        Vault.clearReveal();
        Vault.notify(Vault.t("vault-reveal-hidden", "Revealed values were hidden."), "info");
      }, 30000);
      Vault.notify(Vault.t("vault-toast-revealed", "Secret revealed. It hides in 30 seconds."), "info");
    } catch (error) {
      if (error.code === "step_up_cancelled" || !current()) return;
      state.stepUp = null;
      var denied = (error.status === 401 || error.status === 403) &&
        error.code !== "step_up_failed" && error.code !== "step_up_required";
      Vault.notify(denied ? Vault.deniedMessage()
        : Vault.t("vault-error-reveal", "Could not reveal this credential."), "error");
    }
  };

})(window);
