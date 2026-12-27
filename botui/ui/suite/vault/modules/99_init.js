"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.detachSession?.();
  var root = document.querySelector('.gb-app[data-gb-app="vault"]');
  var owner;
  var bound = false;
  function identity() {
    var user = window.__GB_SESSION__;
    return JSON.stringify([user?.user_id, user?.bot_id, user?.session_id]);
  }

  function endLogin() {
    owner = null;
    var previous = Vault.state;
    Vault.state = Vault.emptyState();
    Vault.state.locked = true;
    previous.requests?.abort();
    previous.passwordPrompt?.abort();
    if (previous.hideTimer) clearTimeout(previous.hideTimer);
    previous.stepUp = previous.revealed = previous.reviewPlans = null;
    previous.items.length = 0;
    if (!root?.isConnected) return;
    Vault.closeDialog();
    root.querySelectorAll("input,textarea").forEach(function (node) { node.value = ""; });
    ["vault-list-body", "vault-summary", "vault-drawer", "vault-review-agenda",
      "vault-review-workspace", "vault-review-summary", "vault-review-status",
      "vault-review-error", "vault-chat-host", "vault-alert", "vault-live", "vault-banner"]
      .forEach(function (id) { root.querySelector("#" + id)?.replaceChildren(); });
    root.querySelector("#vault-drawer").hidden = true;
    root.querySelector("#vault-review-panel").hidden = true;
    root.querySelector("#vault-review-open").setAttribute("aria-expanded", "false");
  }

  function mount() {
    if (!root?.isConnected) return;
    owner = identity();
    Vault.state.locked = false;
    Vault.fillFilters();
    if (!bound) {
      bound = true;
      Vault.bind();
    }
    Vault.refresh();
    if (typeof Vault.wantsFixture === "function" && Vault.wantsFixture() &&
        typeof Vault.runFixture === "function") {
      Vault.runFixture();
    }
  }

  function sessionReady(event) {
    if (!event.detail?.authenticated) {
      endLogin();
      return;
    }
    if (owner === identity()) return;
    if (owner) endLogin();
    mount();
  }

  window.addEventListener("gb:session:ready", sessionReady);
  window.addEventListener("gb:session:cleared", endLogin);
  window.addEventListener("gb:auth:logout", endLogin);
  Vault.detachSession = function () {
    window.removeEventListener("gb:session:ready", sessionReady);
    window.removeEventListener("gb:session:cleared", endLogin);
    window.removeEventListener("gb:auth:logout", endLogin);
  };

  async function boot() {
    var state = Vault.state;
    await window.GBSession?.ready;
    if (state === Vault.state && !owner && !state.locked) mount();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
