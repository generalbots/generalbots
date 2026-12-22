
(function (window, document) {
  "use strict";
  var N = (document.__gb_mod_auth_service = {});
  const AUTH_STORAGE_KEYS = {
    ACCESS_TOKEN: "gb-access-token",
    REFRESH_TOKEN: "gb-refresh-token",
    TOKEN_EXPIRES: "gb-token-expires",
    USER_DATA: "gb-user-data",
    REMEMBER_ME: "gb-remember-me",
  };

  const AUTH_ENDPOINTS = {
    LOGIN: "/api/auth/login",
    LOGOUT: "/api/auth/logout",
    REFRESH: "/api/auth/refresh",
    CURRENT_USER: "/api/auth/me",
    VERIFY_2FA: "/api/auth/2fa/verify",
    RESEND_2FA: "/api/auth/2fa/resend",
  };

  const USER_ENDPOINTS = {
    LIST: "/api/directory/users/list",
    CREATE: "/api/directory/users/create",
    UPDATE: "/api/directory/users/:user_id/update",
    DELETE: "/api/directory/users/:user_id/delete",
    PROFILE: "/api/directory/users/:user_id/profile",
    ROLES: "/api/directory/users/:user_id/roles",
  };

  const GROUP_ENDPOINTS = {
    LIST: "/api/directory/groups/list",
    CREATE: "/api/directory/groups/create",
    UPDATE: "/api/directory/groups/:group_id/update",
    DELETE: "/api/directory/groups/:group_id/delete",
    MEMBERS: "/api/directory/groups/:group_id/members",
    ADD_MEMBER: "/api/directory/groups/:group_id/members/add",
    REMOVE_MEMBER: "/api/directory/groups/:group_id/members/remove",
  };
  class AuthService {
    constructor() {
      this.currentUser = null;
      this.tokenRefreshTimer = null;
      this.eventListeners = {};
      this.init();
    }

    init() {
      this.generation = 0;
      this.profileRequest = 0;
      window.addEventListener("gb:session:cleared", () => this.resetLocalSession());
      window.addEventListener("gb:session:ready", (event) => {
        if (window.AuthService !== this) return;
        const user = this.currentUser;
        const owner = user?.user_id || user?.id || user?.sub;
        if (!event.detail?.authenticated || (owner && owner !== event.detail.user?.user_id)) {
          this.profileRequest++;
          this.currentUser = null;
          document.body?.classList.remove("authenticated", "is-admin");
        }
      });
    }

    requestKey() {
      return JSON.stringify([this.generation, window.GBSession?.credentialVersion?.()]);
    }

    setupTokenRefresh(expiresIn) {
      clearTimeout(this.tokenRefreshTimer);
      this.tokenRefreshTimer = null;
      const ttl = Number(expiresIn) * 1000;
      if (!Number.isFinite(ttl) || ttl <= 0) return;
      const key = this.requestKey();
      const delay = Math.min(ttl - Math.min(ttl / 5, 300000), 2147483647);
      this.tokenRefreshTimer = setTimeout(() => {
        if (this.requestKey() === key) this.refreshToken();
      }, delay);
    }

    setupInterceptors() {
      gbLog.debug("[AuthService] Fetch interceptors delegated to GBSecurity");
    }

    async postAuthentication(endpoint, body) {
      const key = this.requestKey();
      const response = await fetch(endpoint, {
        method: "POST", credentials: "same-origin", mode: "same-origin",
        redirect: "error", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const data = await response.json();
      if (key !== this.requestKey()) throw new DOMException("Session changed", "AbortError");
      if (!response.ok) throw new Error(data.error || "Authentication failed");
      return data;
    }

    localRedirect(address) {
      try {
        const url = new URL(address || "/", window.location.href);
        if (url.origin !== window.location.origin || url.username || url.password ||
            url.pathname.startsWith("//")) return "/";
        const keys = ["token", "access_token", "refresh_token", "id_token", "gb_token", "management_token"];
        const hash = new URLSearchParams(url.hash.slice(1));
        for (const key of keys) url.searchParams.delete(key);
        if (keys.some((key) => hash.has(key))) url.hash = "";
        return url.pathname + url.search + url.hash;
      } catch (_) {
        return "/";
      }
    }

    async completeLogin(data, remember, attempt) {
      if (attempt !== this.loginAttempt) throw new DOMException("Sign-in replaced", "AbortError");
      if (!data.success || !data.access_token) throw new Error(data.message || "Login failed");
      this.resetLocalSession();
      this.storeTokens(data, remember);
      const key = this.requestKey();
      const check = () => {
        if (key !== this.requestKey() || this.loginAttempt !== attempt) {
          throw new DOMException("Session changed", "AbortError");
        }
      };
      if (window.GBSession?.probe) {
        await window.GBSession.probe(undefined, true);
        check();
      }
      await this.fetchCurrentUser();
      check();
      this.emit("login", this.currentUser);
      return { success: true, redirect: this.localRedirect(data.redirect) };
    }

    async login(email, password, remember) {
      const attempt = this.loginAttempt = {};
      const data = await this.postAuthentication(AUTH_ENDPOINTS.LOGIN, {
        email, password, remember: !!remember,
      });
      if (attempt !== this.loginAttempt) throw new DOMException("Sign-in replaced", "AbortError");
      if (data.requires_2fa) {
        return { success: false, requires_2fa: true, session_token: data.session_token };
      }
      return this.completeLogin(data, remember, attempt);
    }

    async verify2FA(sessionToken, code, trustDevice) {
      const attempt = this.loginAttempt = {};
      const data = await this.postAuthentication(AUTH_ENDPOINTS.VERIFY_2FA, {
        session_token: sessionToken, code, trust_device: !!trustDevice,
      });
      return this.completeLogin(data, false, attempt);
    }

    async resend2FA(sessionToken) {
      return this.postAuthentication(AUTH_ENDPOINTS.RESEND_2FA, { session_token: sessionToken });
    }
  }

  N.AUTH_STORAGE_KEYS = AUTH_STORAGE_KEYS;
  N.AUTH_ENDPOINTS = AUTH_ENDPOINTS;
  N.USER_ENDPOINTS = USER_ENDPOINTS;
  N.GROUP_ENDPOINTS = GROUP_ENDPOINTS;
  N.AuthService = AuthService;
})(window, document);
