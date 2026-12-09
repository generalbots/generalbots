"use strict";

/* Migration cutover — mount and wiring (#3139).
 *
 * Adds the fifth view at run time, exactly like the execution console does, so
 * this issue lands without editing the shell markup. Loading is lazy: the
 * document is fetched the first time the tab is opened, never on boot. Writes
 * go through 08g2_cutover_actions.js.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;
  var state = M.state;

  var TAB = "cutover";
  var TIMER = null;

  function q(selector, root) {
    return (root || document).querySelector(selector);
  }

  function panel() {
    return q('[data-panel="' + TAB + '"]');
  }

  function isVisible() {
    var node = panel();
    return !!node && node.hidden === false;
  }

  function render() {
    if (M.cutoverGates) M.cutoverGates.render();
    if (M.cutoverOps) M.cutoverOps.render();
    if (M.cutoverSafety) M.cutoverSafety.render();
    banner(state.cutover.error);
    syncControls();
  }

  /* Every engine-owned button is disabled with the reason as its title: the
   * console never pretends an action was recorded locally. */
  function syncControls() {
    var gates = {
      approve: "approve",
      freeze: "freeze",
      "final-delta": "freeze",
      switch: "switch",
      verify: "verify",
      "verify-report": "verify",
      rollback: "rollback",
      decommission: "decommission"
    };
    Object.keys(gates).forEach(function (name) {
      var button = q('[data-cutover-action="' + name + '"]');
      if (!button) return;
      var reason = C.whyDisabled(gates[name]);
      button.disabled = reason !== "";
      button.setAttribute("title", reason || "");
      if (reason) button.setAttribute("aria-disabled", "true");
      else button.removeAttribute("aria-disabled");
      if (state.cutover.busy === name) button.setAttribute("aria-busy", "true");
      else button.removeAttribute("aria-busy");
    });
  }

  function banner(error) {
    var node = q("[data-cutover-banner]");
    if (!node) return;
    if (state.source === "preview") {
      node.hidden = false;
      node.setAttribute("data-tone", "info");
      node.textContent = M.t("migration-cutover-preview-banner",
        "Preview data: this panel renders a local fixture for review. No job exists and nothing is recorded.");
      return;
    }
    if (!error) {
      node.hidden = true;
      node.textContent = "";
      node.removeAttribute("data-tone");
      return;
    }
    node.hidden = false;
    node.setAttribute("data-tone", error.code === "engine_unavailable" ? "danger" : "warn");
    node.textContent = M.cutoverApi.describe(error);
  }

  function wire(root) {
    var handlers = M.cutoverActions.actions();
    root.addEventListener("click", function (event) {
      var button = event.target.closest ? event.target.closest("[data-cutover-action]") : null;
      if (!button) return;
      var handler = handlers[button.getAttribute("data-cutover-action")];
      if (handler) handler();
    });
    root.addEventListener("input", function (event) {
      var target = event.target;
      if (target.matches("[data-cutover-approval-note]")) {
        state.cutover.approvalNote = target.value;
        return;
      }
      if (target.matches("[data-cutover-cutoff]")) {
        state.cutover.freezeDraft = target.value;
        if (M.cutoverOps) M.cutoverOps.renderCountdown();
        return;
      }
      if (target.matches("[data-cutover-rollback-reason]")) {
        state.cutover.rollbackReason = target.value.trim();
        return;
      }
      if (target.matches("[data-cutover-rollback-confirm]")) {
        state.cutover.rollbackConfirm = target.value.trim();
        return;
      }
      if (target.matches("[data-cutover-archive-confirm]")) {
        state.cutover.archiveConfirm = target.value.trim();
      }
    });
  }

  /* One tick a second, only while the panel is the visible one. */
  function startTimer() {
    if (TIMER) return;
    TIMER = window.setInterval(function () {
      if (!isVisible()) {
        stopTimer();
        return;
      }
      if (M.cutoverOps) M.cutoverOps.renderCountdown();
    }, 1000);
  }

  function stopTimer() {
    if (!TIMER) return;
    window.clearInterval(TIMER);
    TIMER = null;
  }

  /* --- markup ---------------------------------------------------------- */

  function buildTab() {
    var nav = q("[data-migration-app] .gb-mig-tabs");
    if (!nav || q('[data-tab="' + TAB + '"]')) return;
    var tab = document.createElement("button");
    tab.className = "gb-mig-tab";
    tab.type = "button";
    tab.id = "migTabCutover";
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", "migPanelCutover");
    tab.setAttribute("aria-selected", "false");
    tab.tabIndex = -1;
    tab.setAttribute("data-tab", TAB);
    tab.setAttribute("data-i18n", "migration-cutover-tab");
    tab.textContent = M.t("migration-cutover-tab", "Cutover");
    nav.appendChild(tab);
  }

  function buildPanel() {
    var main = q("[data-migration-app] .gb-mig-main");
    if (!main || panel()) return;
    var section = document.createElement("section");
    section.className = "gb-mig-panel";
    section.id = "migPanelCutover";
    section.setAttribute("role", "tabpanel");
    section.setAttribute("aria-labelledby", "migTabCutover");
    section.setAttribute("data-panel", TAB);
    section.hidden = true;
    section.innerHTML = '<div class="gb-mig-banner" data-cutover-banner role="status" aria-live="polite" hidden></div>\n' +
      (M.cutoverTemplate || "");
    main.appendChild(section);
    if (window.__gbI18nShared && typeof window.__gbI18nShared.translatePage === "function") {
      window.__gbI18nShared.translatePage(section);
    }
    wire(section);
    render();
  }

  function activate() {
    if (M.events && typeof M.events.selectTab === "function") {
      /* The bridge below starts the timer and loads the document, so keyboard
       * and pointer navigation take exactly the same path. */
      M.events.selectTab(TAB);
      return;
    }
    Array.prototype.forEach.call(document.querySelectorAll("[data-tab]"), function (tab) {
      var active = tab.getAttribute("data-tab") === TAB;
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
    });
    Array.prototype.forEach.call(document.querySelectorAll("[data-panel]"), function (node) {
      node.hidden = node.getAttribute("data-panel") !== TAB;
    });
    startTimer();
    if (state.cutover.status === "idle") M.cutoverActions.load();
    else render();
  }

  /* 06_events owns tab state and its own keydown handler calls selectTab
   * directly, so wrapping selectTab is the only way to notice a keyboard
   * switch to this panel. */
  function bridgeSelectTab() {
    if (M._cutoverTabBridged || !M.events || typeof M.events.selectTab !== "function") return;
    M._cutoverTabBridged = true;
    var original = M.events.selectTab;
    M.events.selectTab = function (name) {
      var result = original.apply(M.events, arguments);
      if (name === TAB) {
        startTimer();
        if (state.cutover.status === "idle") M.cutoverActions.load();
        else render();
      } else {
        stopTimer();
      }
      return result;
    };
  }

  function onDocumentClick(event) {
    var tab = event.target.closest ? event.target.closest("[data-tab]") : null;
    if (!tab) return;
    if (tab.getAttribute("data-tab") === TAB) activate();
    else stopTimer();
  }

  /* 06_events' own keydown handler calls its private selectTab, so a keyboard
   * switch never reaches the document click listener. Focus moving onto this
   * tab is the one signal both pointer and keyboard navigation produce. */
  function onFocusIn(event) {
    var tab = event.target.closest ? event.target.closest("[data-tab]") : null;
    if (!tab || tab.getAttribute("data-tab") !== TAB) return;
    activate();
  }

  function onLocaleChanged() {
    var section = panel();
    if (section && window.__gbI18nShared && window.__gbI18nShared.translatePage) {
      window.__gbI18nShared.translatePage(section);
    }
    render();
  }

  function boot() {
    if (!q("[data-migration-app]")) return;
    buildTab();
    buildPanel();
    bridgeSelectTab();
    if (!M._cutoverWired) {
      M._cutoverWired = true;
      document.addEventListener("click", onDocumentClick);
      document.addEventListener("focusin", onFocusIn);
      window.addEventListener("pagehide", stopTimer);
      window.addEventListener("localeChanged", onLocaleChanged);
    }
    render();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }

  M.cutoverMount = { boot: boot, activate: activate, render: render, panel: panel };
})(window.GBMigration = window.GBMigration || {});
