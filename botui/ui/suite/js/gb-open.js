/*
 * GBOpen — the one place that owns opening things.
 *
 * Suite code must not call `window.open` directly (#3553, #3422): every raw
 * popup used to repeat its own `noopener` handling, its own Tauri fallback and
 * its own idea of whether an app route belongs in the window manager. This
 * module is the shared contract:
 *
 *   GBOpen.app(appId, params, opts)  open a suite app in the window manager
 *   GBOpen.route(url, opts)          map a suite route to an app, else external
 *   GBOpen.external(url, opts)       safe external tab (Tauri opener first)
 *   GBOpen.popup(url, name, features) blank/owned window handle for flows
 *                                     that navigate after resolving a URL
 *
 * `window.open` appears only here; scripts/check_native_dialogs.py enforces it.
 * Loaded by the desktop shell, the assistant shell, cloud pages, the wizard
 * and the server-rendered suite fragments.
 */
(function (window) {
  "use strict";

  if (window.GBOpen) return;

  function log(error, where) {
    if (typeof window.gbLogError === "function") {
      window.gbLogError(error, where || "GBOpen");
      return;
    }
    if (window.console && typeof window.console.error === "function") {
      window.console.error(where || "GBOpen", error);
    }
  }

  function tauriBridge() {
    var tauri = window.__TAURI_INTERNALS__ || (window.__TAURI__ && window.__TAURI__.core);
    if (tauri && typeof tauri.invoke === "function") return tauri;
    return null;
  }

  /* Walk up same-origin frames so a widget can use the desktop shell it lives
   * in instead of opening a second full page. */
  function manager() {
    var current = window;
    var depth = 0;
    while (current && depth < 10) {
      try {
        if (current.WindowManager) return current.WindowManager;
        if (!current.parent || current.parent === current) return null;
        current = current.parent;
      } catch (error) {
        return null;
      }
      depth += 1;
    }
    return null;
  }

  function isHttpUrl(value) {
    return /^https?:\/\//i.test(value) || /^mailto:/i.test(value);
  }

  function popup(url, name, features) {
    var target = url || "about:blank";
    var handle = window.open(target, name || "_blank", features || "");
    if (handle) {
      try {
        handle.opener = null;
      } catch (error) {
        log(error, "popup");
      }
    }
    return handle;
  }

  function external(url, opts) {
    opts = opts || {};
    var value = String(url == null ? "" : url);
    if (!value) return null;
    var name = opts.target || "_blank";
    var features = opts.features || "noopener,noreferrer";
    if (opts.tauri !== false && isHttpUrl(value)) {
      var bridge = tauriBridge();
      if (bridge) {
        try {
          var pending = bridge.invoke("plugin:opener|open_url", { url: value });
          if (pending && typeof pending.catch === "function") {
            pending.catch(function (error) {
              log(error, "external");
              popup(value, name, features);
            });
          }
          return null;
        } catch (error) {
          log(error, "external");
        }
      }
    }
    return popup(value, name, features);
  }

  function queryString(params) {
    var source = params || {};
    return Object.keys(source)
      .filter(function (key) {
        return source[key] != null && source[key] !== "";
      })
      .map(function (key) {
        return encodeURIComponent(key) + "=" + encodeURIComponent(String(source[key]));
      })
      .join("&");
  }

  function app(appId, params, opts) {
    if (!appId) return false;
    var target = manager();
    if (target && typeof target.openDeepLink === "function") {
      target.openDeepLink(appId, params || {}, opts || {});
      return true;
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink(appId, params || {}, opts || {});
      return true;
    }
    var qs = queryString(params);
    var route = "/suite/desktop.html?app=" + encodeURIComponent(appId) + (qs ? "&" + qs : "");
    external(route, { tauri: false });
    return false;
  }

  function route(url, opts) {
    var value = String(url == null ? "" : url);
    if (!value) return null;
    var parsed;
    try {
      parsed = new URL(value, window.location.href);
    } catch (error) {
      return external(value, opts);
    }
    if (parsed.origin !== window.location.origin) return external(parsed.href, opts);
    var appId = parsed.pathname === "/suite/desktop.html" ? parsed.searchParams.get("app") : null;
    if (!appId && parsed.pathname.indexOf("/suite/settings/") === 0) appId = "settings";
    if (appId) {
      var params = {};
      parsed.searchParams.forEach(function (paramValue, key) {
        if (key !== "app") params[key] = paramValue;
      });
      app(appId, params, opts);
      return null;
    }
    return external(parsed.href, opts);
  }

  window.GBOpen = {
    app: app,
    route: route,
    external: external,
    popup: popup,
    open: external,
    manager: manager,
  };
})(window);
