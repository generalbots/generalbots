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

  // A shared session can outlive its browser nonce. Only retry an explicit
  // pre-handler CSRF rejection, never a permissions error or uncertain write.
  var sessionRefresh;
  var sessionWritePath = /^\/api\/(files\/(download-inline|download-binary|open|write|share|archive\/compress|archive\/extract|archive\/extract-entry|archive\/move|archive\/restore)$|goals\/growth-plan|tasks|autotask|collab\/comments|automations|conversation-autotasks)(\/|$)/;
  var offerWritePath = /^\/api\/products\/cloud-offers(?:\/(?:preview|publish|retire))?$/;
  var publishingWritePath = /^\/api\/bots\/[a-fA-F0-9]{8}(?:-[a-fA-F0-9]{4}){3}-[a-fA-F0-9]{12}\/publishing\/outbox(?:\/[a-fA-F0-9]{8}(?:-[a-fA-F0-9]{4}){3}-[a-fA-F0-9]{12}\/retry)?$/;
  async function retrySessionWrite(send, url, init, response, auth, version) {
    var session = window.GBSession;
    var sent = init.headers.get("X-CSRF-Token");
    if (!auth || !auth.user_id || !sent || response.redirected ||
        init.credentials === "omit" || init.headers.has("Authorization") ||
        !/^(POST|PATCH|DELETE|PUT)$/i.test(init.method || "") ||
        (init.body != null && typeof init.body !== "string")) return response;
    function unchanged() {
      return version === S._credentialVersion && session === window.GBSession &&
        session.auth === auth && !(init.signal && init.signal.aborted);
    }
    try {
      var error = await response.clone().json();
      if (error.error !== "csrf_validation_failed" || error.message !== "CSRF token invalid" ||
          !unchanged()) return response;
      if (!sessionRefresh) {
        if (GBSecurity.getCsrfToken() !== sent) return response;
        document.cookie = "csrf_token=; Path=/; Max-Age=0; SameSite=Lax";
        sessionRefresh = send.call(window, "/api/auth/me", {
          mode: "same-origin", credentials: "same-origin", cache: "no-store", redirect: "error"
        }).then(function (r) { return r.ok ? r.json() : null; })
          .finally(function () { sessionRefresh = null; });
      }
      var me = await sessionRefresh;
      // Chromium can resolve the response before exposing its Set-Cookie
      // through document.cookie. Wait for the replacement before one retry.
      var fresh = GBSecurity.getCsrfToken();
      for (var i = 0; me && unchanged() && (!fresh || fresh === sent) && i < 5; i++) {
        await new Promise(function (resolve) { window.setTimeout(resolve, 40); });
        fresh = GBSecurity.getCsrfToken();
      }
      if (!me || me.id !== auth.user_id || !fresh || fresh === sent || !unchanged() ||
          (auth.organization_id && auth.organization_id !== me.organization_id)) return response;
      var headers = new Headers(init.headers);
      headers.set("X-CSRF-Token", fresh);
    } catch (_) { return response; }
    return send.call(window, url, Object.assign({}, init, { headers: headers, redirect: "error" }));
  }

  function sessionToken() {
    try {
      return (
        (window.GBSecurity &&
          typeof window.GBSecurity.getToken === "function" &&
          window.GBSecurity.getToken()) ||
        ""
      );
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
    url = String(url || "").split(/[?#]/, 1)[0];
    var key = url;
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

      var storedAccess = this.getToken();
      if (storedAccess) {
        S._accessToken = storedAccess;
        gbLog.debug("[GBSecurity] Access token restored from sessionStorage/localStorage");
      }
      var storedRefresh = this.getRefreshToken();
      if (storedRefresh) {
        S._refreshToken = storedRefresh;
      }
      var storedExpires;
      try { storedExpires = sessionStorage.getItem(AUTH_KEYS.TOKEN_EXPIRES); }
      catch (e) { /* cookie sessions also work with storage disabled */ }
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
        !!S._accessToken,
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
        if (!event.detail || !self.isSameOrigin(event.detail.path)) return;
        if (needsMissingSession(event.detail.path, self)) {
          announceNotSignedIn(event.detail.path);
        }
        var token = self.getToken();
        var sessionId = self.getSessionId();

        event.detail.headers = event.detail.headers || {};
        var names = Object.keys(event.detail.headers).map(function (key) { return key.toLowerCase(); });
        if (token && !names.includes("authorization")) {
          event.detail.headers["Authorization"] = "Bearer " + token;
        }
        if (sessionId && !names.includes("x-session-id")) {
          event.detail.headers["X-Session-ID"] = sessionId;
        }
        // Cookie-only sessions still need the CSRF double-submit header on
        // HTMX requests; the server rejects every state-changing request
        // without it (#3354).
        var csrf = self.getCsrfToken && self.getCsrfToken();
        if (csrf && !names.includes("x-csrf-token")) {
          event.detail.headers["X-CSRF-Token"] = csrf;
        }
      });

      document.addEventListener("htmx:responseError", function (event) {
        var xhr = event.detail?.xhr;
        var path = event.detail?.pathInfo?.requestPath;
        if (xhr?.status === 401 && self.isSameOrigin(path) &&
            (!xhr.responseURL || self.isSameOrigin(xhr.responseURL))) {
          self.handleUnauthorized(path);
        }
      });

      gbLog.debug("[GBSecurity] HTMX interceptor registered");
    },

    initFetchInterceptor: function () {
      var self = this;
      var originalFetch = window.fetch;

      window.fetch = function (input, init) {
        var request = typeof Request !== "undefined" && input instanceof Request;
        var url;
        try {
          url = new URL(request ? input.url : input, document.baseURI || window.location.href).href;
          if (!request) input = url;
          init = Object.assign({}, init || {});
          init.headers = new Headers(init.headers || (request ? input.headers : {}));
        } catch (error) {
          return Promise.reject(error);
        }

        // #3313 — announce the signed-out state, then send the request anyway.
        // Nothing here may synthesise an HTTP response: a page that cannot see
        // the HttpOnly `gb-access-token` cookie is not authoritative about
        // whether the caller is signed in, and a request that never leaves the
        // browser is invisible in the Network panel — the exact reason the
        // earlier debugging session blamed the server for a client decision.
        if (needsMissingSession(url, self)) {
          announceNotSignedIn(url);
        }

        // Headers handles every casing and all RequestInit header formats.
        // Do not edit the caller's headers or carry suite credentials through
        // a redirect to another origin.
        var sameOrigin = self.isSameOrigin(url);
        if (!sameOrigin) {
          init.headers.delete("Authorization");
          init.headers.delete("X-Session-ID");
          init.headers.delete("X-CSRF-Token");
          init.headers.delete("X-GB-Conversation-Grant");
        } else {
          if (!self.isPublicEndpoint(new URL(url).pathname)) {
            self.buildAuthHeaders(init.headers);
          }
          if (init.headers.has("Authorization") || init.headers.has("X-Session-ID") ||
              init.headers.has("X-CSRF-Token") || init.headers.has("X-GB-Conversation-Grant")) {
            init.mode = "same-origin";
          }
        }

        var auth = window.GBSession && window.GBSession.auth;
        var version = S._credentialVersion;
        return originalFetch
          .call(window, input, init)
          .then(function (response) {
            if (sameOrigin && !request && response.status === 403 &&
                (sessionWritePath.test(new URL(url).pathname) || publishingWritePath.test(new URL(url).pathname) ||
                 offerWritePath.test(new URL(url).pathname) ||
                 (init.method === "POST" && new URL(url).pathname === "/api/hr/recruitment"))) {
              return retrySessionWrite(originalFetch, url, init, response, auth, version);
            }
            if (sameOrigin && response.status === 401) {
              self.handleUnauthorized(url);
            } else if (!response.ok && window.ErrorReporter && window.ErrorReporter.reportNetworkError) {
              window.ErrorReporter.reportNetworkError(new URL(url).pathname, response.status, "");
            }

            return response;
          });
      };

      gbLog.debug("[GBSecurity] Fetch interceptor registered");
    }
  });
})(window, document);
