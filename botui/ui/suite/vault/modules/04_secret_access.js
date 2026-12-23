"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.promptStepUp = async function () {
    if (!window.GBModal?.password) return "";
    var state = Vault.state;
    state.passwordPrompt?.abort();
    var controller = state.passwordPrompt = new AbortController();
    try {
      return await window.GBModal.password(
        Vault.t("vault-stepup-password", "Confirm your password to continue"),
        Vault.t("vault-stepup-title", "Confirm it is you"), controller.signal);
    } finally {
      if (state.passwordPrompt === controller) state.passwordPrompt = null;
    }
  };

  function cancelled() {
    var error = new Error("step_up_cancelled");
    error.code = "step_up_cancelled";
    return error;
  }

  Vault.ensureStepUp = async function (isCurrent) {
    var state = Vault.state;
    var owner = Vault.sessionKey();
    var generation = state.revealGeneration;
    function current() {
      return state === Vault.state && owner === Vault.sessionKey() &&
        generation === state.revealGeneration && !document.hidden && (!isCurrent || isCurrent());
    }
    if (!current()) throw cancelled();
    var cached = state.stepUp;
    if (cached && cached.owner === owner && cached.token && cached.expiresAt > Date.now() + 5000) {
      return cached.token;
    }
    state.stepUp = null;
    var password = await Vault.promptStepUp();
    if (!password || !current()) throw cancelled();
    var grant = await Vault.stepUp(password);
    if (!current()) throw cancelled();
    if (!grant || !grant.token) throw new Error("Invalid Vault confirmation");
    var expires = Date.parse(grant.expires_at);
    if (Number.isFinite(expires)) {
      if (expires <= Date.now()) throw cancelled();
      state.stepUp = { owner: owner, token: grant.token, expiresAt: Math.min(expires, Date.now() + 240000) };
    }
    return grant.token;
  };
})(window);
