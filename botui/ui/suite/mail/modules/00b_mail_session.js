"use strict";

/* Mail session helpers shared by every module: the HttpOnly cookie is the
 * credential, so a cookie-only session must not be mistaken for a signed-out
 * one. The readable token remains the legacy path for hosts outside the SSO
 * cookie domain. */

  function mailStoredToken(key) {
    try {
      return (
        window.localStorage.getItem(key) ||
        window.sessionStorage.getItem(key) ||
        ""
      );
    } catch (e) {
      return "";
    }
  }

  function mailSuiteToken() {
    if (typeof window.getGBAccessToken === "function") {
      var canonical = window.getGBAccessToken() || "";
      if (canonical) return canonical;
    }
    return mailStoredToken("gb-access-token");
  }

  function mailHasSession() {
    if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
        window.GBSession.isAuthenticated()) {
      return true;
    }
    if (window.__GB_COOKIE_SESSION__ === true) return true;
    return !!mailSuiteToken();
  }

  var mailSessionProbe = null;

  /* The standalone Mail page has no suite security-bootstrap, so nothing has
   * told it that an HttpOnly cookie session exists. Probe `/api/auth` once:
   * a cookie-only session is authenticated even though no readable token
   * exists, and every caller must wait for this before deciding to sign out. */
  function mailProbeSession() {
    if (window.__GB_COOKIE_SESSION__ === true) return Promise.resolve(true);
    if (mailSuiteToken()) return Promise.resolve(true);
    if (!mailSessionProbe) {
      mailSessionProbe = fetch("/api/auth", { credentials: "same-origin" })
        .then(function (response) { return response.ok ? response.json() : null; })
        .then(function (auth) {
          window.__GB_COOKIE_SESSION__ = !!(auth && auth.is_authenticated === true);
          return window.__GB_COOKIE_SESSION__;
        })
        .catch(function () { return false; });
    }
    return mailSessionProbe;
  }

  function mailSessionReady() {
    var session = window.GBSession;
    if (session && session.ready && typeof session.ready.then === "function") {
      return session.ready.then(function (state) {
        if (state && state.is_authenticated === true) {
          window.__GB_COOKIE_SESSION__ = true;
        }
        return mailProbeSession();
      });
    }
    return mailProbeSession();
  }

  /* Double-submit nonce: same-origin JS can read it, the session token cannot. */
  function mailCsrfToken() {
    try {
      var parts = String(document.cookie || "").split(";");
      for (var i = 0; i < parts.length; i++) {
        var c = parts[i].trim();
        if (c.indexOf("csrf_token=") === 0) {
          return decodeURIComponent(c.substring("csrf_token=".length));
        }
      }
    } catch (e) {
      return "";
    }
    return "";
  }

  function mailWithCsrf(headers) {
    if (!headers["X-CSRF-Token"]) {
      var csrf = mailCsrfToken();
      if (csrf) headers["X-CSRF-Token"] = csrf;
    }
    return headers;
  }

  function mailFetch(url, options) {
    var opts = Object.assign({}, options || {});
    var headers = mailWithCsrf(Object.assign({}, opts.headers || {}));
    var token = mailSuiteToken();
    if (token && !headers.Authorization) headers.Authorization = "Bearer " + token;
    opts.headers = headers;
    if (window.GBSession && typeof window.GBSession.fetch === "function") {
      return window.GBSession.fetch(url, opts);
    }
    opts.credentials = "same-origin";
    return fetch(url, opts);
  }

  function mailAccessToken() {
    var jwt = mailStoredToken("gb-ws-token");
    if (jwt.indexOf("eyJ") === 0) return jwt;
    return mailSuiteToken();
  }

  function mailAuthHeaders(token) {
    var headers = mailWithCsrf({ "Content-Type": "application/json" });
    if (token) headers["Authorization"] = "Bearer " + token;
    var locale = window.gbI18n && typeof window.gbI18n.getLocale === "function"
      ? window.gbI18n.getLocale()
      : "";
    if (locale) headers["X-Locale"] = locale;
    return headers;
  }
