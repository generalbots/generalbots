
(function (window, document) {
  "use strict";
  // Standalone app fragments can reload this bundle after Fetch is intercepted.
  // Keep the original browser transport for cookie-only requests.
  var nativeFetch = document.__gbNativeSessionFetch || window.fetch;
  document.__gbNativeSessionFetch = nativeFetch;
  var N = (document.__gb_mod_security_bootstrap = {});
  var S = (N.s = { _accessToken: null, _refreshToken: null, _tokenExpires: null, _sessionId: null, _userData: null });
  // #3087 — this bundle can be the first script on a standalone page (the
  // settings route), and the shared logger (js/gb-shared_b.js:197) loads after
  // it: the bare gbLog.debug below then threw ReferenceError, so the security
  // interceptors never installed and the page's own API calls answered 401.
  // A no-op stub keeps the bootstrap running; gb-shared_b replaces it with the
  // real logger when it loads.
  if (!window.gbLog) {
    window.gbLog = {
      debug: function () {},
      info: function () {},
      warn: function () {},
      error: function () {},
    };
  }
   gbLog.debug("[GBSecurity] Loading...");


  var AUTH_KEYS = {
    ACCESS_TOKEN: "gb-access-token",
    REFRESH_TOKEN: "gb-refresh-token",
    SESSION_ID: "gb-session-id",
    TOKEN_EXPIRES: "gb-token-expires",
    USER_DATA: "gb-user-data",
  };

  N.AUTH_KEYS = AUTH_KEYS;

  var GBSecurity = (N.GBSecurity = {});
  Object.assign(GBSecurity, {
    initialized: false,

    // #3670 — the one resolver for the whole suite. The actual storage reads
    // (including the legacy `gb-ws-token`, `management_token`, `token`,
    // `id_token`, `gb_token` keys) live in 01a_token_storage.js; a transport
    // module that reads them on its own is an independent credential source
    // again (see issue_3670_transport_offline.js).
    getToken: function () {
      if (S._accessToken) return S._accessToken;
      return N.tokenStorage ? N.tokenStorage.readAccessToken() : null;
    },

    getSessionId: function () {
      return S._sessionId;
    },

    getRefreshToken: function () {
      return S._refreshToken || sessionStorage.getItem(AUTH_KEYS.REFRESH_TOKEN) || null;
    },

    isAuthenticated: function () {
      if (S._accessToken && !(S._tokenExpires && Date.now() > S._tokenExpires)) {
        return true;
      }
      return !!(
        N.GBSession &&
        typeof N.GBSession.isAuthenticated === "function" &&
        N.GBSession.isAuthenticated()
      );
    },

    getCsrfToken: function () {
      // A host and a parent domain can both hold `csrf_token`; the server
      // rotates the pair independently. The token format carries its issue
      // timestamp, so pick the newest one instead of whichever cookie the
      // browser happens to list first.
      var cookies = document.cookie.split(';');
      var best = null;
      var bestIssued = -1;
      for (var i = 0; i < cookies.length; i++) {
        var c = cookies[i].trim();
        if (c.indexOf('csrf_token=') !== 0) continue;
        var value = c.substring('csrf_token='.length, c.length);
        var parts = value.split('.');
        var issued = parseInt(parts[1], 10);
        if (!Number.isFinite(issued)) issued = 0;
        if (issued >= bestIssued) {
          bestIssued = issued;
          best = value;
        }
      }
      return best;
    },

    setTokens: function (accessToken, refreshToken, expiresIn, persistent) {
      S._accessToken = accessToken || null;
      S._refreshToken = refreshToken || null;
      if (expiresIn) {
        S._tokenExpires = Date.now() + expiresIn * 1000;
      } else {
        S._tokenExpires = null;
      }
      if (accessToken) {
        sessionStorage.setItem(AUTH_KEYS.ACCESS_TOKEN, accessToken);
      } else {
        sessionStorage.removeItem(AUTH_KEYS.ACCESS_TOKEN);
      }
      if (refreshToken) {
        sessionStorage.setItem(AUTH_KEYS.REFRESH_TOKEN, refreshToken);
      } else {
        sessionStorage.removeItem(AUTH_KEYS.REFRESH_TOKEN);
      }
      if (persistent) {
        sessionStorage.setItem("gb-persistent", "1");
      } else {
        sessionStorage.removeItem("gb-persistent");
      }
    },

    refreshTokenFromStorage: async function () {
      var refreshToken = S._refreshToken || sessionStorage.getItem(AUTH_KEYS.REFRESH_TOKEN);
      if (!refreshToken) {
        gbLog.debug("[GBSecurity] No refresh token found, skipping refresh");
        return false;
      }
      try {
        var response = await fetch("/api/auth/refresh", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ refresh_token: refreshToken }),
        });
        if (!response.ok) {
          console.warn("[GBSecurity] Token refresh failed:", response.status);
          if (response.status === 401) {
            this.clearTokens();
          }
          return false;
        }
        var data = await response.json();
        if (data.access_token) {
          this.setTokens(
            data.access_token,
            data.refresh_token || null,
            data.expires_in || null,
            true,
          );
          gbLog.debug("[GBSecurity] Token refreshed successfully after page load");
          return true;
        }
        console.warn("[GBSecurity] Refresh response missing access_token");
        return false;
      } catch (e) {
        console.warn("[GBSecurity] Token refresh error:", e);
        return false;
      }
    },

    clearTokens: function () {
      S._accessToken = null;
      S._refreshToken = null;
      S._tokenExpires = null;
      S._sessionId = null;
      S._userData = null;
      if (N.GBSession) {
        N.GBSession.auth = null;
        N.GBSession._probe = null;
        N.GBSession._probeBot = "";
      }
      try {
        window.__GB_COOKIE_SESSION__ = false;
        window.__GB_SESSION__ = null;
        window.dispatchEvent(new CustomEvent("gb:session:cleared"));
      } catch (e) { /* no window in a non-browser harness */ }
      Object.keys(AUTH_KEYS).forEach(function (key) {
        sessionStorage.removeItem(AUTH_KEYS[key]);
        // #3572 — a legacy profile may still hold the token in localStorage;
        // clearing only sessionStorage left it readable after logout.
        localStorage.removeItem(AUTH_KEYS[key]);
      });
      if (window.GBSessionIsolation && typeof window.GBSessionIsolation.clearAll === "function") {
        window.GBSessionIsolation.clearAll();
      }
      sessionStorage.removeItem("gb-persistent");
      localStorage.removeItem("management_token");
      localStorage.removeItem("management_email");
      localStorage.removeItem("management_name");
      localStorage.removeItem("management_is_admin");
      var i = 0, keys = [];
      for (i = 0; i < localStorage.length; i++) {
        var k = localStorage.key(i);
        if (k && k.indexOf("gb_chat_") === 0) keys.push(k);
      }
      keys.forEach(function (k) { localStorage.removeItem(k); });
    },

    buildAuthHeaders: function (existingHeaders) {
      var headers = existingHeaders || {};
      var token = this.getToken();
      var sessionId = this.getSessionId();

      // Header names are case-insensitive. A `Headers` instance flattened by
      // the fetch interceptor yields lowercase keys (`x-csrf-token`), so a
      // canonical-case lookup would miss it and add a second header; the
      // server then sees `token, token` and rejects the pair as invalid.
      function headerKey(name) {
        var lower = String(name).toLowerCase();
        if (typeof headers.has === "function" && headers.has(name)) return name;
        if (typeof headers.get === "function") {
          return headers.get(name) != null ? name : null;
        }
        var keys = Object.keys(headers);
        for (var i = 0; i < keys.length; i++) {
          if (keys[i].toLowerCase() === lower) return keys[i];
        }
        return null;
      }
      function setHeader(name, value) {
        if (typeof headers.set === "function") {
          headers.set(name, value);
          return;
        }
        var existing = headerKey(name);
        if (existing && existing !== name) delete headers[existing];
        Object.keys(headers).forEach(function (key) {
          if (key.toLowerCase() === name.toLowerCase() && key !== name) {
            delete headers[key];
          }
        });
        headers[name] = value;
      }

      if (token && !headerKey("Authorization")) {
        setHeader("Authorization", "Bearer " + token);
      }
      if (sessionId && !headerKey("X-Session-ID")) {
        setHeader("X-Session-ID", sessionId);
      }

      var csrfToken = this.getCsrfToken();
      if (csrfToken && !headerKey("X-CSRF-Token")) {
        setHeader("X-CSRF-Token", csrfToken);
      }

      return headers;
    },

    isPublicEndpoint: function (url) {
      if (typeof url !== "string") return false;
      return (
        /\/api\/bot\/public/.test(url) ||
        /\/api\/catalog\/products/.test(url) ||
        /\/api\/catalog\/prices/.test(url) ||
        /\/api\/news\.xml/.test(url) ||
        /\/api\/product/.test(url)
      );
    },

    isSameOrigin: function (url) {
      if (typeof url !== "string" || url.length === 0) return false;
      try {
        return new URL(url, window.location.href).origin === window.location.origin;
      } catch (e) {
        return false;
      }
    },

    handleUnauthorized: function (url) {
      if (window.__BOT_IS_PUBLIC__) return;
      console.warn("[GBSecurity] Unauthorized response from:", url);

      var hasCookieSession =
        N.GBSession &&
        typeof N.GBSession.isAuthenticated === "function" &&
        N.GBSession.isAuthenticated();
      if (!this.getToken() && !hasCookieSession) {
        gbLog.debug("[GBSecurity] No token anywhere — skipping 401 (fresh visit)");
        return;
      }

      if (
        typeof url === "string" &&
        (/\/api\/apps\/catalog/.test(url) ||
          /\/api\/cloud\/bots/.test(url) ||
          /\/api\/chat\/history/.test(url) ||
          /\/api\/files\/recent/.test(url) ||
          /\/api\/bots\/list/.test(url) ||
          /\/api\/system\/usage/.test(url) ||
          /\/api\/setup\/status/.test(url) ||
          /\/api\/product/.test(url) ||
          /\/api\/bot\/public/.test(url))
      ) {
        gbLog.debug("[GBSecurity] Skipping 401 redirect for cosmetic endpoint:", url);
        return;
      }

      window.dispatchEvent(
        new CustomEvent("gb:auth:unauthorized", {
          detail: { url: url },
        }),
      );
    }
  });

  // #SSO — the one cookie-capable session facade every app may call.
  //
  // The login domain authenticates the suite with the HttpOnly
  // `gb-access-token` cookie, so a page that only looks at localStorage would
  // see a signed-in person as anonymous. This object asks `/api/auth` once at
  // boot (the server is the only authority on an HttpOnly credential), exposes
  // that answer synchronously afterwards, and keeps the legacy readable-token
  // path for hosts outside the cookie domain.
  var GBSession = (N.GBSession = {
    auth: null,
    ready: null,
    _probe: null,
    _probeBot: "",

    botName: function () {
      try {
        return (
          window.__INITIAL_BOT_NAME__ ||
          window.__SELECTED_BOT_NAME__ ||
          new URLSearchParams(window.location.search).get("bot") ||
          "default"
        );
      } catch (e) {
        return "default";
      }
    },

    probe: function (botName, force) {
      var bot = String(botName || this.botName() || "default");
      if (!force && this.auth && this._probeBot === bot) {
        return Promise.resolve(this.auth);
      }
      if (!force && this._probe && this._probeBot === bot) {
        return this._probe;
      }
      var self = this;
      this._probeBot = bot;
      var pending = fetch(
        "/api/auth?bot_name=" + encodeURIComponent(bot),
        { credentials: "same-origin" },
      )
        .then(function (response) {
          return response.ok ? response.json() : null;
        })
        .then(function (auth) {
          if (self._probe !== pending) return self.auth;
          self.auth = auth || null;
          var authenticated = !!(
            auth &&
            (auth.is_authenticated === true || auth.status === "authenticated")
          );
          var readable = null;
          try {
            readable = GBSecurity.getToken();
          } catch (e) {
            readable = null;
          }
          window.__GB_COOKIE_SESSION__ = authenticated && !readable;
          if (authenticated) {
            window.__GB_SESSION__ = {
              user_id: auth.user_id || "",
              session_id: auth.session_id || "",
              bot_id: auth.bot_id || "",
              bot_name: auth.bot_name || bot,
              role: auth.role || "",
              is_authenticated: true,
              cookie: !readable,
            };
          } else {
            window.__GB_SESSION__ = null;
          }
          try {
            window.dispatchEvent(
              new CustomEvent("gb:session:ready", {
                detail: {
                  authenticated: authenticated,
                  cookie: window.__GB_COOKIE_SESSION__ === true,
                  user: window.__GB_SESSION__,
                },
              }),
            );
          } catch (e) { /* no CustomEvent in a non-browser harness */ }
          return self.auth;
        })
        .catch(function () {
          if (self._probe !== pending) return self.auth;
          self.auth = null;
          window.__GB_COOKIE_SESSION__ = false;
          window.__GB_SESSION__ = null;
          window.dispatchEvent(new CustomEvent("gb:session:cleared"));
          return null;
        })
        .then(function (auth) {
          if (self._probe === pending) self._probe = null;
          return auth;
        });
      this._probe = pending;
      return pending;
    },

    isAuthenticated: function () {
      return !!(
        this.auth &&
        (this.auth.is_authenticated === true ||
          this.auth.status === "authenticated")
      );
    },

    // Only a token that really exists in a readable store; a cookie session
    // has none and must never be given a fabricated one.
    token: function () {
      try {
        return GBSecurity.getToken() || null;
      } catch (e) {
        return null;
      }
    },

    // Cookie-authenticated callers must not pass through the legacy Bearer interceptor.
    fetchCookie: async function (path, init) {
      var url = new URL(path, window.location.origin);
      if (url.origin !== window.location.origin || url.username || url.password) {
        throw new TypeError("Expected a same-origin session request");
      }
      var options = Object.assign({}, init, { credentials: "same-origin", redirect: "error" });
      var headers = new Headers(options.headers || {});
      headers.delete("Authorization");
      headers.delete("X-Session-ID");
      headers.delete("X-CSRF-Token");
      var csrf = GBSecurity.getCsrfToken();
      if (csrf) headers.set("X-CSRF-Token", csrf);
      options.headers = headers;
      return nativeFetch.call(window, url.href, options);
    },

    fetch: function (input, init) {
      var self = this;
      var request = typeof Request !== "undefined" && input instanceof Request;
      try {
        var url = new URL(request ? input.url : input, document.baseURI || window.location.href);
        if (url.origin !== window.location.origin || url.username || url.password) {
          return Promise.reject(new TypeError("Expected a same-origin session request"));
        }
        // Resolve relative URLs once, including across an asynchronous retry.
        if (!request) input = url.href;
      } catch (e) {
        return Promise.reject(new TypeError("Invalid session request URL"));
      }
      var options = Object.assign({}, init || {});
      options.credentials = "same-origin";
      options.mode = "same-origin";
      var headers = new Headers(options.headers || (request ? input.headers : {}));
      var token = this.token();
      if (token && !headers.has("Authorization")) {
        headers.set("Authorization", "Bearer " + token);
      }
      // Cookie-only sessions carry no Bearer token, so CSRF is enforced
      // through the double-submit pair: echo the readable nonce cookie.
      var csrf = GBSecurity.getCsrfToken();
      if (csrf && !headers.has("X-CSRF-Token")) {
        headers.set("X-CSRF-Token", csrf);
      }
      options.headers = headers;
      return window.fetch(input, options).then(function (response) {
        // Fetch consumes a Request body or an explicit ReadableStream once.
        if (response.status !== 401 || (request && input.bodyUsed) ||
            (options.body && typeof options.body.getReader === "function")) return response;
        return self.probe(null, true).then(function () {
          var retry = Object.assign({}, options);
          var retryHeaders = new Headers(headers);
          var fresh = self.token();
          if (fresh) retryHeaders.set("Authorization", "Bearer " + fresh);
          else retryHeaders.delete("Authorization");
          var freshCsrf = GBSecurity.getCsrfToken();
          if (freshCsrf) retryHeaders.set("X-CSRF-Token", freshCsrf);
          else retryHeaders.delete("X-CSRF-Token");
          retry.headers = retryHeaders;
          retry.credentials = "same-origin";
          return window.fetch(input, retry);
        });
      });
    },
  });

  window.GBSession = GBSession;
  GBSession.ready = GBSession.probe();
})(window, document);
