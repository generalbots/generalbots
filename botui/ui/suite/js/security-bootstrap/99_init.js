(function (window, document) {
  "use strict";
  var N = document.__gb_mod_security_bootstrap;
  if (!N) return;
  var GBSecurity = N.GBSecurity;
  Object.assign(GBSecurity, {
    initXHRInterceptor: function () {
      var self = this;
      var originalOpen = XMLHttpRequest.prototype.open;
      var originalSend = XMLHttpRequest.prototype.send;
      var originalSetHeader = XMLHttpRequest.prototype.setRequestHeader;

      XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
        var sensitive = ["authorization", "x-session-id", "x-csrf-token", "x-gb-conversation-grant"];
        if (this._gbUrl && !self.isSameOrigin(this._gbUrl) &&
            sensitive.indexOf(String(name).toLowerCase()) !== -1) {
          return;
        }
        var result = originalSetHeader.apply(this, arguments);
        this._gbHeaders = this._gbHeaders || Object.create(null);
        this._gbHeaders[String(name).toLowerCase()] = true;
        return result;
      };

      XMLHttpRequest.prototype.open = function (method, url, async, user, password) {
        var target = new URL(url, document.baseURI || window.location.href);
        arguments[1] = target.href;
        this._gbUrl = self.isSameOrigin(target.href) ? target.origin + target.pathname : "about:blank";
        this._gbHeaders = Object.create(null);
        if (!this._gbListening) {
          this.addEventListener("load", function () {
            if (this.status === 401 && self.isSameOrigin(this._gbUrl)) {
              self.handleUnauthorized(this._gbUrl);
            }
          });
          this._gbListening = true;
        }
        return originalOpen.apply(this, arguments);
      };

      XMLHttpRequest.prototype.send = function (body) {
        if (!this._gbSkipAuth && self.isSameOrigin(this._gbUrl)) {
          var headers = this._gbHeaders || {};
          var auth = self.buildAuthHeaders({});
          var xhr = this;
          Object.keys(auth).forEach(function (name) {
            if (!headers[name.toLowerCase()]) xhr.setRequestHeader(name, auth[name]);
          });
        }
        return originalSend.apply(this, arguments);
      };

      gbLog.debug("[GBSecurity] XHR interceptor registered");
    },

    initAuthEventHandlers: function () {
      var self = this;

      self.isOnAuthPage = function () {
        return (
          window.location.pathname === "/login" ||
          window.location.pathname.startsWith("/auth/")
        );
      };

      window.addEventListener("gb:auth:unauthorized", function (event) {
        var isLoginPage =
          window.location.pathname.includes("/auth/") ||
          window.location.pathname === "/login" ||
          window.location.hash.includes("login");

        var isAuthEndpoint =
          event.detail &&
          event.detail.url &&
          (event.detail.url.includes("/api/auth/login") ||
            event.detail.url.includes("/api/auth/refresh"));

        if (isLoginPage || isAuthEndpoint) {
          return;
        }

        gbLog.debug(
          "[GBSecurity] Unauthorized response, dispatching expired event",
        );
        if (window.__BOT_IS_PUBLIC__ === false) {
        gbLog.debug("[GBSecurity] Private bot — suppressing auth:expired dispatch");
        return;
      }
      window.dispatchEvent(
          new CustomEvent("gb:auth:expired", {
            detail: { url: event.detail.url },
          }),
        );
      });

      var _expiredDebounce = false;

      window.addEventListener("gb:auth:expired", function (event) {
        if (self.isOnAuthPage()) {
          return;
        }

        if (window.__BOT_IS_PUBLIC__ === true) {
          gbLog.debug("[GBSecurity] Bot is public, skipping auth redirect");
          return;
        }
        if (window.__BOT_IS_PUBLIC__ === false) {
          gbLog.debug("[GBSecurity] Bot is private, skipping auth redirect (desktop handles auth)");
          return;
        }

        if (_expiredDebounce) {
          gbLog.debug("[GBSecurity] Expired event already queued, dropping duplicate");
          return;
        }
        _expiredDebounce = true;

        if (window.__BOT_IS_PUBLIC__ === undefined &&
            window.__checkBotPublicStatusPromise) {
          gbLog.debug(
            "[GBSecurity] Public status still loading, waiting...",
          );
          var timer = setTimeout(function () {
            if (window.__BOT_IS_PUBLIC__ === true || window.__BOT_IS_PUBLIC__ === false) return;
            self.clearTokens();
            sessionStorage.setItem('gb-signed-out', 'true');
            window.location.href =
              (window.GB_LOGIN_URL || "/login") + "?expired=1&redirect=" +
              encodeURIComponent(window.location.href);
          }, 5000);
          window.__checkBotPublicStatusPromise.then(function () {
            clearTimeout(timer);
            if (window.__BOT_IS_PUBLIC__ === true || window.__BOT_IS_PUBLIC__ === false) {
              gbLog.debug(
                "[GBSecurity] Bot public status resolved, skipping auth redirect",
              );
              return;
            }
            self.clearTokens();
            sessionStorage.setItem('gb-signed-out', 'true');
            window.location.href =
              (window.GB_LOGIN_URL || "/login") + "?expired=1&redirect=" +
              encodeURIComponent(window.location.href);
          });
          return;
        }

        if (window.__BOT_IS_PUBLIC__ === false) {
          gbLog.debug(
            "[GBSecurity] Bot is private, skipping expired redirect (desktop handles auth)",
          );
          return;
        }
        gbLog.debug(
          "[GBSecurity] Auth expired, clearing tokens and redirecting",
        );
        self.clearTokens();
        sessionStorage.setItem('gb-signed-out', 'true');
        window.location.href =
          (window.GB_LOGIN_URL || "/login") + "?expired=1&redirect=" +
          encodeURIComponent(window.location.href);
      });

      window.addEventListener("gb:auth:login", function (event) {
        var data = event.detail;
        if (data.accessToken) {
          self.setTokens(
            data.accessToken,
            data.refreshToken,
            data.expiresIn,
            data.persistent !== false,
          );
          gbLog.debug("[GBSecurity] Tokens stored after login");
        }
      });

      window.addEventListener("gb:auth:logout", function () {
        self.clearTokens();
        gbLog.debug("[GBSecurity] Tokens cleared after logout");
      });
    }
  });
  GBSecurity.init();

  window.GBSecurity = GBSecurity;

  // #3670 — legacy aliases only. Every readable credential lookup belongs to
  // GBSecurity.getToken()/getRefreshToken() (01_tokens.js); these wrappers keep
  // the historic global names for callers that still feature-detect them.
  window.getGBAccessToken = function () {
    return (window.GBSecurity && window.GBSecurity.getToken()) || null;
  };

  window.getGBRefreshToken = function () {
    return (window.GBSecurity && window.GBSecurity.getRefreshToken()) || null;
  };

  var LOGOUT_SIGNAL_KEY = "gb-logout-signal";
  var redirectingToLogin = false;

  function forceRedirectToLogin() {
    if (redirectingToLogin) return;
    redirectingToLogin = true;
    try { sessionStorage.setItem("gb-signed-out", "true"); } catch (_) { /* private mode */ }
    window.location.replace(window.GB_LOGIN_URL || "/login");
  }

  window.addEventListener("storage", function (event) {
    if (event.key === LOGOUT_SIGNAL_KEY && event.newValue) {
      gbLog.debug("[GBSecurity] Logout signal detected from another tab");
      GBSecurity.clearTokens();
      forceRedirectToLogin();
    }
  });

  GBSecurity.broadcastLogout = function () {
    try {
      localStorage.setItem(LOGOUT_SIGNAL_KEY, String(Date.now()));
    } catch (e) {
      console.warn("[GBSecurity] Failed to broadcast logout signal:", e);
    }
  };
  var logoutPending;
  GBSecurity.logoutSuite = function () {
    if (logoutPending) return logoutPending;
    var options = {
      method: "POST", credentials: "same-origin", mode: "same-origin",
      redirect: "error", cache: "no-store", headers: GBSecurity.buildAuthHeaders({})
    };
    if (window.AbortSignal?.timeout) options.signal = window.AbortSignal.timeout(15000);
    // Send the original credential once. Only the server can expire the HttpOnly cookie.
    var request;
    try {
      request = window.fetch("/api/auth/logout", options);
    } catch (_) {
      request = Promise.reject(new Error("Unable to send logout request"));
    }
    var version;
    logoutPending = request.catch(function () {
      gbLog.warn("[GBSecurity] Server logout could not be confirmed");
    }).then(function () {
      logoutPending = null;
      if (window.GBSecurity !== GBSecurity || N.GBSession.credentialVersion() !== version) return;
      GBSecurity.broadcastLogout();
      forceRedirectToLogin();
    });
    // Invalidate in-flight refreshes and remove private UI even on network failure.
    try { GBSecurity.clearTokens(); } finally {
      version = N.GBSession.credentialVersion();
      try { localStorage.removeItem("gb_selected_bot"); } catch (_) { /* private mode */ }
    }
    return logoutPending;
  };

  delete document.__gb_mod_security_bootstrap;
})(window, document);
