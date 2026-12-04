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
        var sensitive = ["authorization", "x-session-id", "x-csrf-token"];
        if (this._gbUrl && !self.isSameOrigin(this._gbUrl) &&
            sensitive.indexOf(String(name).toLowerCase()) !== -1) {
          return;
        }
        this._gbHeaders = this._gbHeaders || {};
        this._gbHeaders[String(name).toLowerCase()] = value;
        return originalSetHeader.apply(this, arguments);
      };

      XMLHttpRequest.prototype.open = function (method, url, async, user, password) {
        this._gbUrl = url;
        this._gbMethod = method;
        return originalOpen.apply(this, arguments);
      };

      XMLHttpRequest.prototype.send = function (body) {
        var xhr = this;
        var token = self.getToken();
        var sessionId = self.getSessionId();
        var headers = xhr._gbHeaders || {};
        var sameOrigin = self.isSameOrigin(xhr._gbUrl);

        if (sameOrigin && token && !this._gbSkipAuth && !headers["authorization"]) {
          try {
            this.setRequestHeader("Authorization", "Bearer " + token);
          } catch (e) { window.gbLogError ? gbLogError(e, "send") : console.error("send", e); }
        }
        if (sameOrigin && sessionId && !this._gbSkipAuth && !headers["x-session-id"]) {
          try {
            this.setRequestHeader("X-Session-ID", sessionId);
          } catch (e) { window.gbLogError ? gbLogError(e, "send") : console.error("send", e); }
        }

        this.addEventListener("load", function () {
          if (xhr.status === 401) {
            self.handleUnauthorized(xhr._gbUrl);
          }
        });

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

  window.getGBAccessToken = function () {
    var t = window.GBSecurity && window.GBSecurity.getToken();
    if (t) return t;
    t = localStorage.getItem("gb-access-token");
    if (t) return t;
    t = localStorage.getItem("token") || localStorage.getItem("id_token") || localStorage.getItem("gb_token");
    if (t) return t;
    t = localStorage.getItem("management_token");
    if (t) return t;
    return sessionStorage.getItem("gb-access-token") || sessionStorage.getItem("token") || null;
  };

  (function normalizeLegacyToken() {
    if (localStorage.getItem("gb-access-token")) return;
    var t =
      (window.GBSecurity && window.GBSecurity.getToken()) ||
      localStorage.getItem("token") ||
      localStorage.getItem("id_token") ||
      localStorage.getItem("gb_token") ||
      localStorage.getItem("management_token") ||
      sessionStorage.getItem("gb-access-token") ||
      sessionStorage.getItem("token");
    if (t) {
      try {
        localStorage.setItem("gb-access-token", t);
      } catch (e) {
      }
    }
  })();

  window.getGBRefreshToken = function () {
    var t = window.GBSecurity && window.GBSecurity.getRefreshToken();
    if (t) return t;
    t = sessionStorage.getItem("gb-refresh-token");
    if (t) return t;
    return localStorage.getItem("gb-refresh-token") || null;
  };

  var LOGOUT_SIGNAL_KEY = "gb-logout-signal";
  var redirectingToLogin = false;

  function forceRedirectToLogin() {
    if (redirectingToLogin) return;
    redirectingToLogin = true;
    sessionStorage.setItem("gb-signed-out", "true");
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
  delete document.__gb_mod_security_bootstrap;
})(window, document);
