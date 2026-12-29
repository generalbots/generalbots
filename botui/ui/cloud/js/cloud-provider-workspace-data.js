/* #4239 — Provider workspace fetch/auth helpers shared by the controller. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBProviderWorkspaceData = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function tr(key, fallback, params) {
    var value = typeof window !== "undefined" && typeof window.gbT === "function"
      ? window.gbT(key, fallback, params)
      : fallback;
    if (params && typeof params === "object") {
      value = String(value == null ? "" : value);
      Object.keys(params).forEach(function (name) {
        value = value.split("{" + name + "}").join(String(params[name]));
      });
    }
    return value == null ? fallback : value;
  }

  function esc(value) {
    if (typeof window !== "undefined" && typeof window.escapeHtml === "function") {
      return window.escapeHtml(value == null ? "" : value);
    }
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function translateRoot(node) {
    if (typeof window === "undefined") return;
    if (window.i18n && typeof window.i18n.translatePage === "function") {
      try { window.i18n.translatePage(node); } catch (error) { if (window.gbLogError) window.gbLogError(error, "provider-i18n"); }
    } else if (typeof window.gbTranslate === "function") {
      try { window.gbTranslate(node); } catch (error) { if (window.gbLogError) window.gbLogError(error, "provider-gb-i18n"); }
    }
  }

  function authToken() {
    try {
      if (typeof window !== "undefined" && window.GBShared && window.GBShared.auth &&
          typeof window.GBShared.auth.token === "function") {
        var token = window.GBShared.auth.token({ management: true });
        if (token) return token;
      }
      if (typeof localStorage !== "undefined") {
        return localStorage.getItem("management_token") || localStorage.getItem("gb-access-token") || "";
      }
    } catch (error) {
      if (typeof console !== "undefined" && console.debug) console.debug("provider token", error);
    }
    return "";
  }

  function csrfToken() {
    if (typeof window !== "undefined" && window.GBSecurity && typeof window.GBSecurity.csrfToken === "function") {
      var live = window.GBSecurity.csrfToken();
      if (live) return live;
    }
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      if (typeof console !== "undefined" && console.debug) console.debug("provider csrf", error);
      return "";
    }
  }

  function createClient(getSignal) {
    var API = "/api/cloud/provider/workspaces";

    function requestController(existing) {
      if (existing) existing.abort();
      if (typeof AbortController === "undefined") return null;
      var controller = new AbortController();
      var parent = typeof getSignal === "function" ? getSignal() : null;
      if (parent) {
        if (parent.aborted) controller.abort();
        else parent.addEventListener("abort", function () { controller.abort(); }, { once: true });
      }
      return controller;
    }

    function request(path, options) {
      var opts = options || {};
      var method = (opts.method || "GET").toUpperCase();
      var headers = { "Accept": "application/json" };
      var token = authToken();
      if (token) headers.Authorization = "Bearer " + token;
      if (opts.body !== undefined) headers["Content-Type"] = "application/json";
      if (method !== "GET" && method !== "HEAD") {
        var csrf = csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
      }
      var init = { method: method, credentials: "same-origin", cache: "no-store", headers: headers };
      var signal = opts.signal || (getSignal && getSignal());
      if (signal) init.signal = signal;
      if (opts.body !== undefined) init.body = JSON.stringify(opts.body);
      return fetch(API + path, init).then(function (response) {
        return response.text().then(function (text) {
          var data = {};
          try { data = text ? JSON.parse(text) : {}; } catch (error) { data = { message: text }; }
          if (!response.ok) {
            var detail = data && data.error ? data.error : data;
            var failure = new Error((detail && detail.message) || ("HTTP " + response.status));
            failure.status = response.status;
            failure.code = detail && detail.code;
            throw failure;
          }
          return data;
        });
      });
    }

    return { request: request, requestController: requestController };
  }

  return {
    tr: tr,
    esc: esc,
    translateRoot: translateRoot,
    authToken: authToken,
    csrfToken: csrfToken,
    createClient: createClient
  };
});
