"use strict";

/* #3138 — mounts the scope panel into the Migration app.
 *
 * The app shell (06_events.js) wires every `[data-tab]` / `[data-panel]` it can
 * see, so this module only has to add one tab and one panel; it never edits the
 * shared shell. The tab is appended at load time (or on the DOMContentLoaded /
 * HTMX injection that creates the app root) and re-translated on localeChanged.
 *
 * Probes are lazy: opening the tab or pressing the button asks each scope's
 * real route once. In the preview rig (window.GB_MIGRATION_PREVIEW) there is no
 * server, so probing is refused instead of painting red pills.
 */

(function (namespace) {
  var M = namespace;
  var TAB_NAME = "scopes";
  var TAB_ID = "migTabScopes";
  var PANEL_ID = "migPanelScopes";
  var mounted = false;
  var activated = false;
  var hooked = false;
  var observer = null;

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function selectTab(name) {
    if (M.events && typeof M.events.selectTab === "function") {
      M.events.selectTab(name);
      return;
    }
    Array.prototype.forEach.call(document.querySelectorAll("[data-tab]"), function (tab) {
      var active = tab.getAttribute("data-tab") === name;
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
    });
    Array.prototype.forEach.call(document.querySelectorAll("[data-panel]"), function (panel) {
      panel.hidden = panel.getAttribute("data-panel") !== name;
    });
  }

  function renderTab(tab) {
    tab.textContent = t("migration-scope-tab", "Where assets land");
  }

  function button(labelKey, fallback) {
    var node = document.createElement("button");
    node.type = "button";
    node.className = "gb-mig-btn";
    node.textContent = t(labelKey, fallback);
    return node;
  }

  function note(text) {
    var node = document.createElement("p");
    node.className = "gb-mig-note";
    node.textContent = text;
    return node;
  }

  function buildPanel() {
    var panel = document.createElement("section");
    panel.className = "gb-mig-panel";
    panel.id = PANEL_ID;
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", TAB_ID);
    panel.setAttribute("data-panel", TAB_NAME);
    panel.hidden = true;
    return panel;
  }

  function fillPanel(panel) {
    panel.textContent = "";

    var toolbar = document.createElement("div");
    toolbar.className = "gb-mig-toolbar";
    var actions = document.createElement("div");
    actions.className = "gb-mig-actions";
    var probe = button("migration-scope-probe", "Probe targets");
    probe.setAttribute("data-scope-action", "probe");
    probe.addEventListener("click", function () {
      runProbe(probe);
    });
    actions.appendChild(probe);
    toolbar.appendChild(actions);
    var spacer = document.createElement("div");
    spacer.className = "gb-mig-toolbar-spacer";
    toolbar.appendChild(spacer);
    var state = document.createElement("span");
    state.className = "gb-mig-pill";
    state.setAttribute("data-scope-probe-state", "");
    state.setAttribute("role", "status");
    state.setAttribute("aria-live", "polite");
    state.textContent = t("migration-scope-probe-unprobed", "Not probed yet");
    toolbar.appendChild(state);
    panel.appendChild(toolbar);

    var summary = document.createElement("div");
    summary.className = "gb-mig-stats";
    summary.setAttribute("data-scope-summary", "");
    panel.appendChild(summary);

    var list = document.createElement("div");
    list.className = "gb-mig-split";
    list.setAttribute("data-scope-list", "");
    list.setAttribute("role", "group");
    list.setAttribute("aria-label", t("migration-scope-source-aria-label", "Migration scope list"));
    panel.appendChild(list);

    panel.appendChild(note(t("migration-scope-probe-note",
      "A probe is a read-only request with your token: 200 means the surface answers, 403 means it exists but your role cannot read it, 404 means the route does not exist in this build.")));
    panel.appendChild(note(t("migration-scope-note",
      "Counts come from the inventory snapshot; paths and line numbers come from the working tree. This view writes nothing.")));
  }

  function runProbe(probeButton) {
    if (!M.scopes || !M.scopes.probe) return;
    if (M.state.source === "preview") {
      M.status(t("migration-scope-probe-preview",
        "Preview data has no server, so the target routes cannot be probed here."), "info");
      return;
    }
    var pill = document.querySelector("[data-scope-probe-state]");
    if (probeButton) probeButton.disabled = true;
    if (pill) pill.textContent = t("migration-scope-probe-busy", "Probing target routes…");
    M.scopes.probe.all().then(function () {
      if (probeButton) probeButton.disabled = false;
      if (M.scopes.view) M.scopes.view.render();
      var answered = 0;
      var total = 0;
      (M.scopes.LIST || []).forEach(function (scope) {
        if (!scope.probe) return;
        total += 1;
        if (M.scopes.probe.resultFor(scope.id).state === "ok") answered += 1;
      });
      M.status(t("migration-scope-probe-done", "{answered} of {total} targets answered.", {
        answered: M.fmtInt(answered),
        total: M.fmtInt(total)
      }), "ok");
    });
  }

  function activate() {
    activated = true;
    selectTab(TAB_NAME);
    if (M.scopes.view) M.scopes.view.render();
    if (!M.scopes.probe) return;
    if (!M.scopes.probe.lastRun() && M.state.source !== "preview") runProbe(null);
  }

  function onKeydown(event) {
    if (event.defaultPrevented) return;
    var tabs = Array.prototype.slice.call(document.querySelectorAll("[data-tab]"));
    var index = tabs.indexOf(event.currentTarget);
    if (index === -1) return;
    var next = null;
    if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
    else if (event.key === "ArrowLeft") next = (index - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = tabs.length - 1;
    if (next === null) return;
    event.preventDefault();
    var target = tabs[next];
    target.focus();
    if (target.getAttribute("data-tab") === TAB_NAME) activate();
    else selectTab(target.getAttribute("data-tab"));
  }

  function mount() {
    var root = document.querySelector("[data-migration-app]");
    if (!root) return false;
    if (document.getElementById(TAB_ID)) {
      mounted = true;
      return true;
    }
    var tabs = root.querySelector(".gb-mig-tabs");
    var main = root.querySelector(".gb-mig-main");
    if (!tabs || !main) return false;

    var tab = document.createElement("button");
    tab.type = "button";
    tab.className = "gb-mig-tab";
    tab.id = TAB_ID;
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", PANEL_ID);
    tab.setAttribute("aria-selected", "false");
    tab.tabIndex = -1;
    tab.setAttribute("data-tab", TAB_NAME);
    renderTab(tab);
    tab.addEventListener("click", activate);
    tab.addEventListener("keydown", onKeydown);
    tabs.appendChild(tab);

    var panel = buildPanel();
    fillPanel(panel);
    main.appendChild(panel);
    mounted = true;
    if (observer) {
      observer.disconnect();
      observer = null;
    }
    if (M.scopes.view) M.scopes.view.render();
    return true;
  }

  function hookInventory() {
    if (hooked || !M.inventory || typeof M.inventory.load !== "function") return;
    var load = M.inventory.load;
    M.inventory.load = function (snapshotId) {
      return load.call(M.inventory, snapshotId).then(function (payload) {
        if (mounted && M.scopes.view) M.scopes.view.render();
        return payload;
      });
    };
    hooked = true;
  }

  function boot() {
    hookInventory();
    if (mount()) return;
    if (typeof MutationObserver === "function") {
      observer = new MutationObserver(function () {
        if (mount()) return;
      });
      observer.observe(document.body, { childList: true, subtree: true });
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }

  window.addEventListener("localeChanged", function () {
    var tab = document.getElementById(TAB_ID);
    if (tab) renderTab(tab);
    var panel = document.getElementById(PANEL_ID);
    if (panel) fillPanel(panel);
    if (M.scopes.view) M.scopes.view.render();
  });

  M.scopes = M.scopes || {};
  M.scopes.mount = mount;
  M.scopes.activate = activate;
  M.scopes.isMounted = function () {
    return mounted;
  };
  M.scopes.wasActivated = function () {
    return activated;
  };
})(window.GBMigration = window.GBMigration || {});
