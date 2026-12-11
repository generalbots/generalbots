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

  function mailSessionReady() {
    var session = window.GBSession;
    if (session && session.ready && typeof session.ready.then === "function") {
      return session.ready;
    }
    return Promise.resolve(null);
  }

  function mailFetch(url, options) {
    var opts = Object.assign({}, options || {});
    var headers = Object.assign({}, opts.headers || {});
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
    var headers = { "Content-Type": "application/json" };
    if (token) headers["Authorization"] = "Bearer " + token;
    var locale = window.gbI18n && typeof window.gbI18n.getLocale === "function"
      ? window.gbI18n.getLocale()
      : "";
    if (locale) headers["X-Locale"] = locale;
    return headers;
  }
