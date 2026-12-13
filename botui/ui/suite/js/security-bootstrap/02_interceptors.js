(function (window, document) {
  "use strict";
  var N = document.__gb_mod_security_bootstrap;
  if (!N) return;
  var S = N.s;
  var GBSecurity = N.GBSecurity;
  var AUTH_KEYS = N.AUTH_KEYS;

  var NO_SESSION_PUBLIC = [
    "/api/product",
    "/api/i18n/",
    "/api/auth",
    "/api/client-errors",
  ];

  var NO_SESSION_PRIVATE = ["/api/i18n/preference"];

  function sessionToken() {
    try {
      if (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) {
        return window.getGBAccessToken();
      }
      if (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) {
        return window.GBSecurity.getToken();
      }
      return localStorage.getItem("gb-ws-token")
        || localStorage.getItem("gb-access-token")
        || "";
    } catch (e) {
      return "";
    }
  }

  function hasCookieSession() {
    return !!(
      window.GBSession &&
      typeof window.GBSession.isAuthenticated === "function" &&
      window.GBSession.isAuthenticated()
    );
  }

  function hasSession() {
    return !!sessionToken() || hasCookieSession();
  }

  // #3313 — a missing token is a STATE, never an HTTP response.
  //
  // The old interceptor answered every private same-origin API call with a
  // hand-built 401-shaped object and never touched the network. That made
  // a broken auth path indistinguishable from a working one (nothing in the
  // Network panel), indicted the server for a client decision, and cost a whole
  // debugging session. Pages now get a typed state they can render, and the
  // request is always issued so the server's real answer is observable.
  function signInState() {
    if (hasCookieSession()) {
      return { signedIn: true, reason: null, source: "cookie" };
    }
    return hasSession()
      ? { signedIn: true, reason: null, source: "store" }
      : { signedIn: false, reason: "no-token", source: "store" };
  }

  var announced = {};

  function announceNotSignedIn(url) {
    var key = String(url || "");
    if (announced[key]) return;
    announced[key] = true;
    try {
      window.dispatchEvent(
        new CustomEvent("gb:security:not-signed-in", {
          detail: { url: url, reason: "no-token", source: "store" },
        }),
      );
    } catch (e) {
      gbLog.warn("[GBSecurity] could not announce the signed-out state:", e);
    }
  }

  function isApiPath(url) {
    try {
      return new URL(url, window.location.href).pathname.indexOf("/api/") === 0;
    } catch (e) {
      return url.indexOf("/api/") === 0;
    }
  }

  function isPublicNoSessionPath(url) {
    if (typeof url !== "string") return false;
    var path = url;
    try {
      path = new URL(url, window.location.href).pathname;
    } catch (e) {
    }
    for (var p = 0; p < NO_SESSION_PRIVATE.length; p++) {
      var priv = NO_SESSION_PRIVATE[p];
      if (path === priv || path.indexOf(priv + "?") === 0 || path.indexOf(priv + "/") === 0) {
        return false;
      }
    }
    for (var i = 0; i < NO_SESSION_PUBLIC.length; i++) {
      var prefix = NO_SESSION_PUBLIC[i];
      var suffix = prefix.charAt(prefix.length - 1) === "/" ? "" : "/";
      if (
        path === prefix ||
        path.indexOf(prefix + suffix) === 0 ||
        path.indexOf(prefix + "?") === 0
      ) {
        return true;
      }
    }
    return false;
  }

  // True when the request needs a session this page does not have.
  function needsMissingSession(url, self) {
    return (
      isApiPath(url) &&
      self.isSameOrigin(url) &&
      !self.isPublicEndpoint(url) &&
      !isPublicNoSessionPath(url) &&
      !hasSession()
    );
  }

  Object.assign(GBSecurity, {
    // #3313 — the single, typed answer to "may this page act as a signed-in
    // user?". A page renders its signed-out surface from this, instead of a
    // fabricated 401 surfacing as if it came from the server.
    getSignInState: signInState,

    isSignedIn: function () {
      return signInState().signedIn;
    },

    init: function () {
      if (this.initialized) {
        console.warn("[GBSecurity] Already initialized");
        return;
      }

      var self = this;

      var storedAccess =
        localStorage.getItem(AUTH_KEYS.ACCESS_TOKEN) ||
        sessionStorage.getItem(AUTH_KEYS.ACCESS_TOKEN) ||
        localStorage.getItem("management_token") || null;
      if (storedAccess) {
        S._accessToken = storedAccess;
        gbLog.debug("[GBSecurity] Access token restored from sessionStorage/localStorage");
      }
      var storedRefresh = sessionStorage.getItem(AUTH_KEYS.REFRESH_TOKEN);
      if (storedRefresh) {
        S._refreshToken = storedRefresh;
      }
      var localToken = localStorage.getItem(AUTH_KEYS.ACCESS_TOKEN);
      if (localToken && localToken !== storedAccess) {
        S._accessToken = localToken;
        gbLog.debug("[GBSecurity] Promoted localStorage token over stale sessionStorage copy");
      }
      var storedExpires = sessionStorage.getItem(AUTH_KEYS.TOKEN_EXPIRES);
      if (storedExpires) {
        var expires = parseInt(storedExpires, 10);
        if (!isNaN(expires)) {
          S._tokenExpires = expires;
          if (Date.now() > expires) {
            S._accessToken = null;
            gbLog.debug("[GBSecurity] Stored token expired, will refresh");
          }
        }
      }

      this.initHTMXInterceptor();
      this.initFetchInterceptor();
      this.initXHRInterceptor();
      this.initAuthEventHandlers();

      this.initialized = true;
      gbLog.debug("[GBSecurity] Security bootstrap initialized");
      gbLog.debug(
        "[GBSecurity] Token in memory:",
        S._accessToken ? S._accessToken.substring(0, 20) + "..." : "NONE",
      );

      window.dispatchEvent(new CustomEvent("gb:security:ready"));

      if (S._refreshToken && !S._accessToken) {
        gbLog.debug("[GBSecurity] No access token, attempting refresh...");
        setTimeout(function () {
          self.refreshTokenFromStorage();
        }, 100);
      } else if (S._refreshToken && S._accessToken) {
        setTimeout(function () {
          self.refreshTokenFromStorage();
        }, 1000);
      }
    },

    initHTMXInterceptor: function () {
      var self = this;

      if (typeof htmx === "undefined") {
        console.warn("[GBSecurity] HTMX not found, skipping HTMX interceptor");
        return;
      }

      document.addEventListener("htmx:configRequest", function (event) {
        // #3313 — the request is never cancelled here any more. Cancelling it
        // hid both the diagnostic and the server's real answer; the page is
        // told it has no session and the request goes out, so the Network panel
        // shows what really happened (cookie-only sessions are a legitimate
        // server-side identity — the page cannot see an HttpOnly cookie, so it
        // must not decide the caller is signed out).
        if (needsMissingSession(event.detail.path, self)) {
          announceNotSignedIn(event.detail.path);
        }
        var token = self.getToken();
        var sessionId = self.getSessionId();

        gbLog.debug(
          "[GBSecurity] htmx:configRequest for:",
          event.detail.path,
          "token:",
          token ? token.substring(0, 20) + "..." : "NONE",
        );

        var sameOrigin = self.isSameOrigin(event.detail.path);
        if (!token) {
          console.warn(
            "[GBSecurity] NO TOKEN - request will be unauthenticated",
          );
        } else if (!sameOrigin) {
          gbLog.debug("[GBSecurity] Authorization header skipped for cross-origin request");
        } else if (!event.detail.headers["Authorization"]) {
          event.detail.headers["Authorization"] = "Bearer " + token;
          gbLog.debug("[GBSecurity] Authorization header added");
        } else {
          gbLog.debug("[GBSecurity] Authorization header already present");
        }
        if (sessionId && sameOrigin) {
          event.detail.headers["X-Session-ID"] = sessionId;
        }
        // Cookie-only sessions still need the CSRF double-submit header on
        // HTMX requests; the server rejects every state-changing request
        // without it (#3354).
        var csrf = self.getCsrfToken && self.getCsrfToken();
        if (csrf && sameOrigin && !event.detail.headers["X-CSRF-Token"]) {
          event.detail.headers["X-CSRF-Token"] = csrf;
        }
      });

      document.addEventListener("htmx:responseError", function (event) {
        if (event.detail.xhr && event.detail.xhr.status === 401) {
          self.handleUnauthorized(event.detail.pathInfo.requestPath);
        }
      });

      gbLog.debug("[GBSecurity] HTMX interceptor registered");
    },

    initFetchInterceptor: function () {
      var self = this;
      var originalFetch = window.fetch;

      window.fetch = function (input, init) {
        var url = typeof input === "string" ? input : input.url;
        init = init || {};
        init.headers = init.headers || {};

        // #3313 — announce the signed-out state, then send the request anyway.
        // Nothing here may synthesise an HTTP response: a page that cannot see
        // the HttpOnly `gb-access-token` cookie is not authoritative about
        // whether the caller is signed in, and a request that never leaves the
        // browser is invisible in the Network panel — the exact reason the
        // earlier debugging session blamed the server for a client decision.
        if (needsMissingSession(url, self)) {
          announceNotSignedIn(url);
        }

        gbLog.debug(
          "[GBSecurity] fetch intercepted:",
          url,
          "token:",
          self.getToken() ? "EXISTS" : "NONE",
        );

        if (typeof init.headers.entries === "function") {
          var headerObj = {};
          init.headers.forEach(function (value, key) {
            headerObj[key] = value;
          });
          init.headers = headerObj;
        }

        if (init.headers instanceof Headers) {
          var headerObj = {};
          init.headers.forEach(function (value, key) {
            headerObj[key] = value;
          });
          init.headers = headerObj;
        }

        var resolvedUrl = typeof input === "string" ? input : input.url;
        if (!self.isSameOrigin(resolvedUrl)) {
          ["Authorization", "authorization", "X-Session-ID", "x-session-id",
            "X-CSRF-Token", "x-csrf-token"].forEach(function (name) {
            delete init.headers[name];
          });
        } else if (!self.isPublicEndpoint(resolvedUrl)) {
          init.headers = self.buildAuthHeaders(init.headers);
        }

        return originalFetch
          .call(window, input, init)
          .then(function (response) {
            var url = typeof input === "string" ? input : input.url;

            if (response.status === 401) {
              self.handleUnauthorized(url);
            } else if (!response.ok && window.ErrorReporter && window.ErrorReporter.reportNetworkError) {
              window.ErrorReporter.reportNetworkError(url, response.status, response.statusText);
            }

            return response;
          });
      };

      gbLog.debug("[GBSecurity] Fetch interceptor registered");
    }
  });
})(window, document);
