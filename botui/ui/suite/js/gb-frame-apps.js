"use strict";
/*
 * General Bots — app opt-ins for the shared frame (#3658). See js/gb-frame.js.
 *
 * Each app keeps its own markup, activation function and state; this module
 * only names the slot selectors so the same frame (6px inset/gap, identity
 * border, panel radius, 264/48px rail, one compact select below 900px) applies
 * to XRM, People, HR and Settings.
 *
 * A root opts in with data-gb-frame="<id>"; Settings opts in through its
 * existing .settings-layout root because its boot document is shared work.
 */
(function (global) {
  if (!global.GBFrame || global.GBFrameApps) return;

  function scopeOf(root) {
    return root && typeof root.querySelector === "function" ? root : global.document;
  }

  function peopleTab(view, root) {
    var scope = scopeOf(root);
    var button = scope ? scope.querySelector('.tab-btn[data-gb-view="' + view + '"]') : null;
    if (typeof global.showTab === "function") global.showTab(view, button);
  }

  function settingsSection(view, root) {
    var scope = scopeOf(root);
    var anchor = scope ? scope.querySelector('.settings-nav a[href="#' + view + '"]') : null;
    if (anchor && typeof anchor.click === "function") {
      anchor.click();
      return;
    }
    if (typeof global.GBSettingsActivateSection === "function") {
      global.GBSettingsActivateSection(view);
      return;
    }
    if (typeof global.showSection === "function") global.showSection(view, anchor);
  }

  var SPECS = {
    xrm: {
      rail: ".xrm-tabs",
      header: ".xrm-header",
      views: ".xrm-view",
      select: ".xrm-mobile-nav",
      itemSelector: ".xrm-tab",
      persist: "xrm",
      activate: function (view) {
        if (typeof global.openXrmView === "function") global.openXrmView(view);
      },
    },
    people: {
      rail: ".tab-nav",
      header: ".people-header",
      content: ".people-content",
      itemSelector: ".tab-btn",
      persist: "people",
      activate: peopleTab,
    },
    hr: {
      rail: ".tab-bar",
      header: ".app-header",
      content: ".hr-frame-content",
      itemSelector: ".tab",
      persist: "hr",
      activate: function (view) {
        if (typeof global.openHrTab === "function") global.openHrTab(view);
      },
    },
    settings: {
      rail: ".settings-sidebar",
      header: ".settings-frame-header",
      headerFallback: true,
      content: ".settings-main",
      commands: ".settings-find",
      itemSelector: ".settings-nav .nav-item[href^='#']:not([data-nav-window]):not([hidden])",
      persist: "settings",
      activate: settingsSection,
    },
  };

  function unique(nodes) {
    var seen = [];
    nodes.forEach(function (node) {
      if (node && seen.indexOf(node) < 0) seen.push(node);
    });
    return seen;
  }

  function roots(scope) {
    var doc = scope || global.document;
    if (!doc || typeof doc.querySelectorAll !== "function") return [];
    return unique(
      Array.prototype.slice.call(doc.querySelectorAll("[data-gb-frame]"))
        .concat(Array.prototype.slice.call(doc.querySelectorAll("[data-gb-app='settings'].gb-app")))
    );
  }

  function autoInit(scope) {
    roots(scope).forEach(function (root) {
      var id = root.getAttribute("data-gb-frame") || root.getAttribute("data-gb-app");
      var spec = SPECS[id];
      if (!spec) return;
      global.GBFrame.adopt(root, spec);
    });
  }

  global.GBFrameApps = { specs: SPECS, autoInit: autoInit };
  global.GBFrame.apps = SPECS;
  global.GBFrame.autoInit = autoInit;

  var doc = global.document;
  if (!doc || typeof doc.addEventListener !== "function") return;
  function boot() {
    autoInit();
  }
  if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", boot, { once: true });
  else boot();
  // Fragments (XRM, People, HR, the Settings sidebar) swap in after boot.
  doc.addEventListener("htmx:afterSwap", boot);
  doc.addEventListener("htmx:afterSettle", boot);
})(window);
