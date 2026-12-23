(function (window, document) {
  "use strict";
  // #3670 — the only place that touches readable token storage. Loaded after
  // 01_tokens.js (which owns the public GBSecurity API) and before
  // 02_interceptors.js, so every transport asks the same resolver.
  var N = document.__gb_mod_security_bootstrap;
  if (!N) return;
  var S = N.s;
  var AUTH_KEYS = N.AUTH_KEYS;
  var GBSecurity = N.GBSecurity;

  var storage = (N.tokenStorage = {
    readAccessToken: function () {
      if (S._credentialVersion) return null;
      try {
        var stored =
          localStorage.getItem("gb-access-token") ||
          localStorage.getItem("gb-ws-token") ||
          localStorage.getItem("management_token") ||
          localStorage.getItem("token") ||
          localStorage.getItem("id_token") ||
          localStorage.getItem("gb_token") ||
          sessionStorage.getItem("gb-access-token") ||
          sessionStorage.getItem("token") ||
          null;
        if (stored) return stored;
      } catch (e) {
        /* blocked storage: fall through to the legacy cookie */
      }
      return storage.readManagementCookie();
    },

    readManagementCookie: function () {
      if (S._credentialVersion) return null;
      try {
        var match = String(document.cookie || "").match(
          /(?:^|;\s*)management_token=([^;]+)/,
        );
        if (match && match[1]) return decodeURIComponent(match[1]);
      } catch (e) {
        /* no readable cookie in a non-browser harness */
      }
      return null;
    },

    readSessionId: function () {
      if (S._credentialVersion) return null;
      try {
        return (
          localStorage.getItem(AUTH_KEYS.SESSION_ID) ||
          sessionStorage.getItem(AUTH_KEYS.SESSION_ID) ||
          null
        );
      } catch (e) {
        return null;
      }
    },

    clearKey: function (key) {
      try { sessionStorage.removeItem(key); } catch (e) { /* blocked */ }
      try { localStorage.removeItem(key); } catch (e) { /* blocked */ }
    },

    readRefreshToken: function () {
      if (S._credentialVersion) return null;
      try {
        return (
          sessionStorage.getItem(AUTH_KEYS.REFRESH_TOKEN) ||
          localStorage.getItem(AUTH_KEYS.REFRESH_TOKEN) ||
          null
        );
      } catch (e) {
        return null;
      }
    },

    clearReadable: function () {
      // The subset a transport-level 401 must drop. Full logout uses
      // GBSecurity.clearTokens(), which also clears identity/workspace state.
      [
        AUTH_KEYS.ACCESS_TOKEN,
        AUTH_KEYS.REFRESH_TOKEN,
        AUTH_KEYS.SESSION_ID,
        AUTH_KEYS.TOKEN_EXPIRES,
        "gb-ws-token",
        "management_token",
        "token",
        "id_token",
        "gb_token",
      ].forEach(storage.clearKey);
    },
  });

  Object.assign(GBSecurity, {
    getManagementToken: storage.readManagementCookie,

    getSessionId: function () {
      return S._sessionId || storage.readSessionId();
    },

    setSessionId: function (sessionId) {
      S._sessionId = sessionId || null;
      storage.clearKey(AUTH_KEYS.SESSION_ID);
    },

    clearReadableTokens: function () {
      S._credentialVersion++;
      storage.clearReadable();
      S._accessToken = null;
      S._refreshToken = null;
      S._tokenExpires = null;
      S._sessionId = null;
    },
  });
})(window, document);
