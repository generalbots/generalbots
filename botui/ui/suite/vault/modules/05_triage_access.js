/* #3524 — triage without exposing values: status summary, triage filters,
 * masked inspector, guided re-entry and defensive masking on blur/close. */
(function (window) {
  "use strict";
  var Vault = window.Vault;
  if (!Vault) return;

  var REVIEW_WINDOW_MS = 14 * 24 * 60 * 60 * 1000;
  var TRIAGE = ["missing", "review", "available", "inaccessible"];

  function t(key, fallback) {
    return Vault.t ? Vault.t(key, fallback) : fallback;
  }

  function state() {
    return Vault.state || (Vault.state = {});
  }

  function statusSelect() {
    return document.getElementById("vault-status");
  }

  function currentItem(id) {
    return (state().items || []).filter(function (item) {
      return item && item.id === id;
    })[0] || null;
  }

  function rowSelector(id) {
    var value = String(id == null ? "" : id);
    if (window.CSS && typeof window.CSS.escape === "function") {
      value = window.CSS.escape(value);
    } else {
      value = value.replace(/["\\]/g, "\\$&");
    }
    return 'tr[data-id="' + value + '"]';
  }

  function labelFor(kind) {
    return t("vault-state-" + kind, kind);
  }

  /** A record needs review when it lost its secret or is no longer fresh.
   *  The classification uses metadata only; no secret field is read here. */
  Vault.triage = function (item) {
    if (!item) return "inaccessible";
    if (!item.secret_present) return "missing";
    if (item.status === "expired" || item.status === "archived") return "review";
    if (item.expires_at) {
      var expires = Date.parse(item.expires_at);
      if (!isNaN(expires) && expires <= Date.now() + REVIEW_WINDOW_MS) return "review";
    }
    if (item.can_reveal || item.can_manage) return "available";
    return "inaccessible";
  };

  function reviewOnly() {
    var select = statusSelect();
    return !!(select && select.value === "review");
  }

  function activeTriage() {
    return state().triageFilter || (reviewOnly() ? "review" : "");
  }

  var baseFillFilters = Vault.fillFilters;
  Vault.fillFilters = function () {
    if (typeof baseFillFilters === "function") baseFillFilters();
    var select = statusSelect();
    if (!select || select.querySelector('option[value="review"]')) return;
    var option = document.createElement("option");
    option.value = "review";
    option.textContent = t("vault-filter-review", "Review required");
    select.appendChild(option);
  };

  var baseFilterValues = Vault.filterValues;
  Vault.filterValues = function () {
    var filters = typeof baseFilterValues === "function" ? baseFilterValues() : {};
    // The server knows active/archived/expired only; triage is computed here
    // from the metadata the caller is already allowed to see.
    if (filters.status === "review") filters.status = "";
    return filters;
  };

  function renderSummary() {
    var counts = { missing: 0, review: 0, available: 0, inaccessible: 0 };
    (state().items || []).forEach(function (item) {
      counts[Vault.triage(item)] += 1;
    });
    var filter = activeTriage();
    var nodes = document.querySelectorAll("[data-vault-summary]");
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      var kind = node.getAttribute("data-vault-summary");
      var value = node.querySelector("strong");
      if (value) value.textContent = String(counts[kind] || 0);
      node.setAttribute("aria-pressed", kind === filter ? "true" : "false");
      if (node.classList) node.classList.toggle("is-active", kind === filter);
    }
  }

  function decorateRows(items) {
    (items || []).forEach(function (item) {
      var row = document.querySelector(rowSelector(item.id));
      if (!row) return;
      var triage = Vault.triage(item);
      row.setAttribute("data-triage", triage);
      row.setAttribute("data-vault-triage", triage);
      var cell = row.querySelector("td");
      if (cell) {
        var chip = cell.querySelector("[data-vault-triage-label]");
        if (!chip) {
          chip = document.createElement("span");
          chip.className = "vault-triage-label";
          chip.setAttribute("data-vault-triage-label", triage);
          cell.appendChild(chip);
        } else {
          chip.setAttribute("data-vault-triage-label", triage);
        }
        chip.textContent = labelFor(triage);
      }
      if (state().pendingUpdate === item.id) {
        row.classList.add("is-pending-update");
        row.setAttribute("title", t("vault-update-pending",
          "Update pending. The saved value is unchanged."));
      }
    });
  }

  var baseRenderList = Vault.renderList;
  Vault.renderList = function () {
    var all = state().items || [];
    var filter = activeTriage();
    var filtered = filter
      ? all.filter(function (item) { return Vault.triage(item) === filter; })
      : all;
    if (filter && state().selectedId && !filtered.some(function (item) { return item.id === state().selectedId; })) {
      state().selectedId = null;
      Vault.clearReveal();
    }
    if (filtered.length !== all.length) {
      state().items = filtered;
      if (typeof baseRenderList === "function") baseRenderList();
      state().items = all;
    } else if (typeof baseRenderList === "function") {
      baseRenderList();
    }
    decorateRows(filtered);
    renderSummary();
  };

  function setTriageFilter(kind) {
    var next = activeTriage() === kind ? "" : kind;
    state().triageFilter = next;
    var select = statusSelect();
    var hadServerFilter = select && select.value && select.value !== "review";
    if (select) select.value = next === "review" ? "review" : "";
    if (hadServerFilter) Vault.refresh();
    else Vault.renderList();
  }

  function appendReentry() {
    var drawer = document.getElementById("vault-drawer");
    var item = currentItem(state().selectedId);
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
    if (typeof baseRenderDrawer === "function") baseRenderDrawer();
    appendReentry();
    var box = document.querySelector(".vault-secret-box");
    if (box) box.setAttribute("data-masked", "false");
  };

  function hideNow() {
    if (!state().revealed) {
      state().revealGeneration += 1;
      return;
    }
    Vault.clearReveal();
    Vault.notify(t("vault-reveal-hidden", "Revealed values were hidden."), "info");
  }

  function bindMasking() {
    window.addEventListener("blur", hideNow);
    var drawer = document.getElementById("vault-drawer");
    if (!drawer) return;
    drawer.addEventListener("focusout", function (event) {
      if (!event.target.closest || !event.target.closest(".vault-secret-box")) return;
      var next = event.relatedTarget;
      if (next && next.closest && next.closest(".vault-secret-box")) return;
      hideNow();
    });
    drawer.addEventListener("click", function (event) {
      var reentry = event.target.closest && event.target.closest('[data-vault-action="reentry"]');
      if (!reentry) return;
      var item = currentItem(reentry.getAttribute("data-id"));
      if (!item || typeof Vault.openRotate !== "function") return;
      Vault.openRotate(item);
      var heading = document.querySelector("#vault-dialog-form h2");
      if (heading) heading.textContent = t("vault-reentry-title", "Guided secret re-entry");
      var submit = document.querySelector("#vault-dialog-form [data-vault-dialog-submit]");
      if (submit) submit.textContent = t("vault-reentry-submit", "Store new value");
      var hint = document.querySelector("#vault-dialog-form .vault-muted");
      if (hint) hint.textContent = t("vault-reentry-hint",
        "Verify your identity, then enter the new value. It hides again on blur, timeout or close.");
    });
  }

  function bindSummary() {
    var summary = document.getElementById("vault-summary");
    if (!summary) return;
    summary.addEventListener("click", function (event) {
      var item = event.target.closest ? event.target.closest("[data-vault-summary]") : null;
      if (!item) return;
      var kind = item.getAttribute("data-vault-summary");
      if (TRIAGE.indexOf(kind) === -1) return;
      setTriageFilter(kind);
    });
  }

  function bindFilters() {
    var select = statusSelect();
    if (!select) return;
    select.addEventListener("change", function () {
      // A status picked by hand replaces the summary's triage filter.
      state().triageFilter = "";
      renderSummary();
    });
  }

  var baseUpdate = Vault.update;
  Vault.update = async function (id, body) {
    if (typeof baseUpdate !== "function") throw new Error("vault update unavailable");
    try {
      var result = await baseUpdate(id, body);
      state().pendingUpdate = null;
      return result;
    } catch (error) {
      if (error?.name === "AbortError") throw error;
      state().pendingUpdate = id;
      Vault.notify(t("vault-update-failed",
        "The update failed and stays pending; no false save is shown."), "error");
      Vault.renderList();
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
        context: state().selectedId ? t("vault-chat-context", "Vault review") : "",
        question: t("vault-chat-question", "How do I complete this review step?"),
        recheck: function () {
          return Vault.refresh(true);
        }
      });
      var field = host.querySelector(".gb-entity-question");
      if (field) field.focus();
    });
  }

  function boot() {
    bindMasking();
    bindSummary();
    bindFilters();
    bindChat();
    renderSummary();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window);
