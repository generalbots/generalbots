/* #3524 — triage without exposing values: status summary, review filter,
 * masked inspector, guided re-entry and defensive masking on blur/close. */
(function (window) {
  "use strict";
  var Vault = window.Vault;
  if (!Vault) return;

  function t(key, fallback) {
    return Vault.t ? Vault.t(key, fallback) : fallback;
  }

  Vault.triage = function (item) {
    if (!item) return "inaccessible";
    if (!item.secret_present) return "missing";
    if (item.status === "expired" || item.status === "archived") return "review";
    if (item.can_reveal) return "available";
    return "inaccessible";
  };

  function reviewOnly() {
    var status = document.getElementById("vault-status");
    return !!(status && status.value === "review");
  }

  var baseFillFilters = Vault.fillFilters;
  Vault.fillFilters = function () {
    if (typeof baseFillFilters === "function") baseFillFilters();
    var select = document.getElementById("vault-status");
    if (!select || select.querySelector('option[value="review"]')) return;
    var option = document.createElement("option");
    option.value = "review";
    option.textContent = t("vault-filter-review", "Review required");
    select.appendChild(option);
  };

  var baseFilterValues = Vault.filterValues;
  Vault.filterValues = function () {
    var filters = typeof baseFilterValues === "function" ? baseFilterValues() : {};
    if (filters.status === "review") filters.status = "";
    return filters;
  };

  function renderSummary() {
    var counts = { missing: 0, review: 0, available: 0, inaccessible: 0 };
    (Vault.state.items || []).forEach(function (item) {
      counts[Vault.triage(item)] += 1;
    });
    Object.keys(counts).forEach(function (key) {
      var node = document.querySelector('[data-vault-summary="' + key + '"] strong');
      if (node) node.textContent = String(counts[key]);
    });
  }

  var baseRenderList = Vault.renderList;
  Vault.renderList = function () {
    if (reviewOnly()) {
      var all = Vault.state.items;
      Vault.state.items = all.filter(function (item) { return Vault.triage(item) === "review"; });
      baseRenderList();
      Vault.state.items = all;
    } else {
      baseRenderList();
    }
    renderSummary();
    (Vault.state.items || []).forEach(function (item) {
      var row = document.querySelector('tr[data-id="' + String(item.id).replace(/"/g, "") + '"]');
      if (!row) return;
      row.setAttribute("data-triage", Vault.triage(item));
      if (Vault.state.pendingUpdate === item.id) row.classList.add("is-pending-update");
    });
  };

  function appendReentry() {
    var drawer = document.getElementById("vault-drawer");
    var item = (Vault.state.items || []).filter(function (row) {
      return row.id === Vault.state.selectedId;
    })[0];
    if (!drawer || !item || !item.can_manage || item.secret_present) return;
    var actions = drawer.querySelector(".vault-drawer-actions");
    if (!actions || actions.querySelector('[data-vault-action="reentry"]')) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "vault-btn";
    button.setAttribute("data-vault-action", "reentry");
    button.setAttribute("data-id", item.id);
    button.textContent = t("vault-reentry", "Re-enter secret");
    actions.insertBefore(button, actions.firstChild);
  }

  var baseRenderDrawer = Vault.renderDrawer;
  Vault.renderDrawer = function () {
    baseRenderDrawer();
    appendReentry();
    var box = document.querySelector(".vault-secret-box");
    if (box) {
      box.setAttribute("data-masked", "false");
      var hint = box.querySelector(".vault-secret-hint");
      if (hint) hint.textContent = t("vault-reentry-hint",
        "Verify your identity, then enter the new value. It hides again on blur, timeout or close.");
    }
  };

  function hideNow(message) {
    if (!Vault.state.revealed) return;
    Vault.clearReveal();
    Vault.notify(message || t("vault-mask-now", "Values hidden."), "info");
  }

  function bindMasking() {
    window.addEventListener("blur", function () { hideNow(); });
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) hideNow();
    });
    var drawer = document.getElementById("vault-drawer");
    if (drawer) {
      drawer.addEventListener("focusout", function (event) {
        if (!event.target.closest(".vault-secret-box")) return;
        var next = event.relatedTarget;
        if (next && next.closest && next.closest(".vault-secret-box")) return;
        hideNow();
      });
      drawer.addEventListener("click", function (event) {
        var reentry = event.target.closest && event.target.closest('[data-vault-action="reentry"]');
        if (!reentry) return;
        var item = (Vault.state.items || []).filter(function (row) {
          return row.id === reentry.getAttribute("data-id");
        })[0];
        if (item && typeof Vault.openRotate === "function") {
          Vault.openRotate(item);
          var heading = document.querySelector("#vault-dialog-form h2");
          if (heading) heading.textContent = t("vault-reentry-title", "Guided secret re-entry");
        }
      });
    }
  }

  var baseUpdate = Vault.update;
  Vault.update = async function (id, body) {
    try {
      var result = await baseUpdate(id, body);
      Vault.state.pendingUpdate = null;
      return result;
    } catch (error) {
      Vault.state.pendingUpdate = id;
      Vault.notify(t("vault-update-failed",
        "The update failed and stays pending; no false save is shown."), "error");
      throw error;
    }
  };

  function bindChat() {
    var button = document.getElementById("vault-ask-chat");
    var host = document.getElementById("vault-chat-host");
    if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") return;
    button.addEventListener("click", function () {
      window.GBEntityChat.attach(host, {
        id: "vault",
        entity: { type: "app", id: "vault", name: t("vault-chat-context", "Vault review") },
        context: Vault.state.selectedId ? t("vault-chat-context", "Vault review") : "",
        question: t("vault-chat-question", "How do I complete this review step?"),
        recheck: function () {
          return Vault.loadItems({})
            .then(function () { return true; })
            .catch(function () { return false; });
        }
      });
      var field = host.querySelector(".gb-entity-question");
      if (field) field.focus();
    });
  }

  function boot() {
    bindMasking();
    bindChat();
    renderSummary();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window);
