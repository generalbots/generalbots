"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.buildStepUpForm = function (previousError) {
    var errorText = previousError
      ? Vault.errorMessage(previousError, "vault-error-stepup-failed",
        "The password is not correct. Try again.")
      : "";
    return "<h2>" + Vault.esc(Vault.t("vault-stepup-title", "Confirm it is you")) + "</h2>" +
      '<p class="vault-muted">' +
      Vault.esc(Vault.t("vault-stepup-password", "Confirm your password to continue")) + "</p>" +
      '<label class="vault-field"><span class="vault-label">' +
      Vault.esc(Vault.t("vault-field-secret-password", "Password")) + "</span>" +
      '<input name="stepup_password" type="password" autocomplete="current-password" /></label>' +
      '<p class="vault-dialog-error" data-vault-dialog-error>' + Vault.esc(errorText) + "</p>" +
      '<div class="vault-dialog-actions">' +
      '<button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(Vault.t("vault-stepup-confirm", "Confirm")) + "</button></div>";
  };

  Vault.promptStepUp = function (previousError) {
    var state = Vault.state;
    var inline = typeof document.querySelector === "function"
      ? document.querySelector('#vault-dialog-form [name="stepup_password"]')
      : null;
    // Rotate/re-entry already renders a step-up field inside its own native
    // dialog; never stack a second portal on top of it.
    if (inline && Vault.dialog && Vault.dialog.type !== "stepup" && Vault.dialog.node?.open) {
      var inlineValue = String(inline.value || "");
      if (!inlineValue) {
        var missing = new Error("step_up_password_required");
        missing.code = "step_up_password_required";
        return Promise.reject(missing);
      }
      return Promise.resolve(inlineValue);
    }
    if (typeof document.getElementById !== "function" || !document.getElementById("vault-dialog")) {
      var unavailable = new Error("step_up_unavailable");
      unavailable.code = "step_up_unavailable";
      return Promise.reject(unavailable);
    }
    state.passwordPrompt?.abort();
    var controller = state.passwordPrompt = new AbortController();
    return new Promise(function (resolve) {
      var settled = false;
      function cleanup() {
        if (state.passwordPrompt === controller) state.passwordPrompt = null;
        controller.signal.removeEventListener("abort", onAbort);
      }
      function closeOwnDialog() {
        if (!Vault.dialog || Vault.dialog.type !== "stepup") return;
        var node = Vault.dialog.node;
        if (node && node.open && typeof node.close === "function") {
          try { node.close(); } catch (error) { Vault.closeDialog(); }
        } else {
          Vault.closeDialog();
        }
      }
      function finish(value) {
        if (settled) return;
        settled = true;
        cleanup();
        closeOwnDialog();
        resolve(value);
      }
      function onAbort() {
        if (settled) return;
        settled = true;
        cleanup();
        closeOwnDialog();
        resolve(null);
      }
      controller.signal.addEventListener("abort", onAbort, { once: true });
      Vault.dialog = { type: "stepup", item: null, resolve: finish };
      Vault.openDialog(Vault.buildStepUpForm(previousError));
      var input = document.querySelector('#vault-dialog-form [name="stepup_password"]');
      if (input && typeof input.focus === "function") input.focus();
    });
  };

  function cancelled() {
    var error = new Error("step_up_cancelled");
    error.code = "step_up_cancelled";
    return error;
  }

  function inlineDialogOpen() {
    return !!(Vault.dialog && Vault.dialog.type !== "stepup" && Vault.dialog.node?.open);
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
    var previousError = null;
    while (true) {
      var password = await Vault.promptStepUp(previousError);
      if (!password || !current()) throw cancelled();
      try {
        var grant = await Vault.stepUp(password);
        if (!current()) throw cancelled();
        if (!grant || !grant.token) {
          var invalid = new Error("Invalid Vault confirmation");
          invalid.code = "invalid_request";
          throw invalid;
        }
        var expires = Date.parse(grant.expires_at);
        if (Number.isFinite(expires)) {
          if (expires <= Date.now()) throw cancelled();
          state.stepUp = {
            owner: owner,
            token: grant.token,
            expiresAt: Math.min(expires, Date.now() + 240000)
          };
        }
        return grant.token;
      } catch (error) {
        if (error && error.code === "step_up_failed") {
          state.stepUp = null;
          if (!current()) throw error;
          // The rotate form shows the error inline and keeps the entered
          // secret; only the standalone reveal dialog re-prompts.
          if (inlineDialogOpen()) throw error;
          previousError = error;
          continue;
        }
        throw error;
      }
    }
  };
})(window);
