"use strict";

/*
 * #3541 — the App Store previews an app before anything is installed, so it
 * must say whether opening the app would actually work. The server publishes
 * `openable` with a machine-readable `open_blocker`; this module normalizes the
 * verdict and turns the blocker into text. Older catalogs that predate the
 * contract fall back to the flags the store already receives.
 */
(function () {
  if (window.GBStoreOpenability) return;

  function t(key, fallback) {
    if (typeof window.gbT !== "function") return fallback;
    var text = window.gbT(key, fallback);
    return text == null ? fallback : String(text);
  }

  function hasRoute(url) {
    var route = String(url == null ? "" : url).trim();
    if (!route || route.charAt(0) === "#") return false;
    try {
      var resolved = new URL(route, window.location.href);
      return (resolved.protocol === "http:" || resolved.protocol === "https:") &&
        resolved.origin === window.location.origin;
    } catch (error) {
      return false;
    }
  }

  function verdict(app) {
    var blocker = app && app.open_blocker ? String(app.open_blocker) : "";
    if (!blocker && app) {
      if (!app.compiled) blocker = "not_compiled";
      else if (!app.available) blocker = "missing_component";
      else if (!hasRoute(app.url)) blocker = "no_route";
    }
    if (app && app.openable === false && !blocker) blocker = "blocked";
    return {
      openable: !!app && !blocker && app.openable !== false,
      blocker: blocker,
    };
  }

  function label(app, result) {
    var blocker = result && result.blocker ? result.blocker : "";
    if (blocker === "not_compiled") {
      return t("store-open-not-compiled", "This build does not include the app.");
    }
    if (blocker === "missing_component") {
      return (
        (app && app.unavailable_reason) ||
        t("store-open-missing-component", "This deployment installs no component the app needs.")
      );
    }
    if (blocker === "no_route") {
      return t("store-open-unavailable", "This app has no launch route in the current deployment.");
    }
    return (
      (app && app.unavailable_reason) ||
      t("store-unavailable-hint", "This app cannot run in the current deployment.")
    );
  }

  window.GBStoreOpenability = { verdict: verdict, label: label };
})();
