(function (window, document) {
  "use strict";
  var N = document.__gb_mod_auth_service;
  if (!N) return;
  var AuthService = N.AuthService;
  var AUTH_STORAGE_KEYS = N.AUTH_STORAGE_KEYS;
  var AUTH_ENDPOINTS = N.AUTH_ENDPOINTS;
  var USER_ENDPOINTS = N.USER_ENDPOINTS;
  // Standalone hosts without the shared bootstrap retain credentials only in memory.
  const transient = new WeakMap();

  Object.assign(AuthService.prototype, {
    async logout() {
      if (window.GBSecurity?.logoutSuite) {
        const pending = window.GBSecurity.logoutSuite();
        this.emit("logout");
        return pending;
      }
      const token = this.getAccessToken();
      const headers = window.GBSecurity?.buildAuthHeaders?.({}) || {};
      if (token) headers.Authorization = "Bearer " + token;
      this.clearAuth();
      const key = this.requestKey();
      try {
        await fetch(AUTH_ENDPOINTS.LOGOUT, {
          method: "POST", credentials: "same-origin", mode: "same-origin",
          cache: "no-store", redirect: "error", headers,
        });
      } catch (_) {
        console.warn("Server logout could not be confirmed");
      }
      if (this.requestKey() !== key) return;
      window.GBSecurity?.broadcastLogout?.();
      this.emit("logout");
      window.location.replace(window.GB_LOGIN_URL || "/login");
    },

    async fetchCurrentUser() {
      if (!this.isAuthenticated()) return null;
      const key = this.requestKey();
      const request = ++this.profileRequest;
      const owner = window.__GB_SESSION__?.user_id;
      const current = () => key === this.requestKey() && request === this.profileRequest &&
        owner === window.__GB_SESSION__?.user_id;
      try {
        const token = this.getAccessToken();
        const response = await fetch(AUTH_ENDPOINTS.CURRENT_USER, {
          credentials: "same-origin", mode: "same-origin", redirect: "error", cache: "no-store",
          headers: token ? { Authorization: "Bearer " + token } : {},
        });
        if (!current()) return null;
        if (!response.ok) {
          if (response.status === 401) this.clearAuth();
          return null;
        }
        const userData = await response.json();
        const id = userData?.user_id || userData?.id || userData?.sub;
        if (!current() || !id || (owner && id !== owner)) return null;
        if (window.GBSessionIsolation?.applyIdentity) {
          window.GBSessionIsolation.applyIdentity(userData);
        }
        this.currentUser = userData;
        document.body?.classList.add("authenticated");
        document.body?.classList.toggle("is-admin", this.isAdmin());
        this.emit("userUpdated", userData);
        return userData;
      } catch (_) {
        console.warn("Could not load the active profile");
        return null;
      }
    },

    async refreshToken() {
      const refreshToken = window.GBSecurity?.getRefreshToken
        ? window.GBSecurity.getRefreshToken() : transient.get(this)?.refresh;
      if (!refreshToken) return false;
      const key = this.requestKey();
      try {
        const response = await fetch(AUTH_ENDPOINTS.REFRESH, {
          method: "POST", credentials: "same-origin", mode: "same-origin",
          redirect: "error", cache: "no-store",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ refresh_token: refreshToken }),
        });
        if (key !== this.requestKey()) return false;
        if (!response.ok) {
          if (response.status === 401) this.handleTokenExpired();
          return false;
        }
        const data = await response.json();
        if (key !== this.requestKey() || !data.access_token) return false;
        this.storeTokens(data, this.remember);
        return true;
      } catch (_) {
        gbLog.warn("[AuthService] Token refresh unavailable");
        return false;
      }
    },

    removeLegacyKeys() {
      Object.values(AUTH_STORAGE_KEYS).forEach((key) => {
        try { localStorage.removeItem(key); } catch (_) { /* private mode */ }
        try { sessionStorage.removeItem(key); } catch (_) { /* private mode */ }
      });
    },

    storeTokens(data, remember) {
      this.generation++;
      this.remember = !!remember;
      this.removeLegacyKeys();
      transient.delete(this);
      if (window.GBSecurity?.setTokens) {
        window.GBSecurity.setTokens(data.access_token, data.refresh_token, data.expires_in, this.remember);
      } else {
        transient.set(this, {
          access: data.access_token, refresh: data.refresh_token,
          expires: data.expires_in ? Date.now() + Number(data.expires_in) * 1000 : Infinity
        });
      }
      this.setupTokenRefresh(data.expires_in);
    },

    resetLocalSession() {
      this.generation++;
      clearTimeout(this.tokenRefreshTimer);
      this.tokenRefreshTimer = null;
      this.remember = false;
      transient.delete(this);
      this.removeLegacyKeys();
      this.currentUser = null;
      document.body?.classList.remove("authenticated", "is-admin");
    },

    clearAuth() {
      if (window.GBSecurity?.clearTokens) {
        window.GBSecurity.clearTokens();
        return;
      }
      window.__GB_SESSION__ = null;
      window.__GB_COOKIE_SESSION__ = false;
      window.GBSessionIsolation?.clearAll?.();
      window.dispatchEvent(new CustomEvent("gb:session:cleared"));
    },

    handleTokenExpired() {
      if (
        window.location.pathname === "/login" ||
        window.location.pathname.startsWith("/auth/")
      ) {
        return;
      }
      this.clearAuth();
      this.emit("tokenExpired");

      if (!window.location.pathname.startsWith("/auth/")) {
        window.location.href =
          (window.GB_LOGIN_URL || "/login") + "?expired=1&redirect=" +
          encodeURIComponent(this.localRedirect(window.location.href.split("#")[0]));
      }
    },

    getAccessToken() {
      if (window.GBSession?.token) return window.GBSession.token();
      if (window.GBSecurity?.getToken) return window.GBSecurity.getToken();
      const credentials = transient.get(this);
      return credentials && Date.now() < credentials.expires ? credentials.access : null;
    },

    isAuthenticated() {
      return !!(this.getAccessToken() || window.GBSession?.isAuthenticated?.() || window.__GB_COOKIE_SESSION__);
    },

    getCurrentUser() {
      return this.currentUser;
    },

    hasRole(role) {
      const roles = this.currentUser?.roles;
      return this.isAuthenticated() && Array.isArray(roles) && roles.includes(role);
    },

    hasAnyRole(roles) {
      return roles.some((role) => this.hasRole(role));
    },

    isAdmin() {
      return this.hasAnyRole(["admin", "super_admin", "superadmin"]);
    },

    on(event, callback) {
      if (!this.eventListeners[event]) {
        this.eventListeners[event] = [];
      }
      this.eventListeners[event].push(callback);
    },

    off(event, callback) {
      if (!this.eventListeners[event]) {
        return;
      }
      this.eventListeners[event] = this.eventListeners[event].filter(
        (cb) => cb !== callback,
      );
    },

    emit(event, data) {
      if (!this.eventListeners[event]) {
        return;
      }
      this.eventListeners[event].forEach((callback) => {
        try {
          callback(data);
        } catch (e) {
          console.error("Event listener error:", e);
        }
      });
    },
  });

  class UserService {
    constructor(authService) {
      this.authService = authService;
    }

    async listUsers(page, perPage, search) {
      const params = new URLSearchParams();
      if (page) params.append("page", page);
      if (perPage) params.append("per_page", perPage);
      if (search) params.append("search", search);

      const url =
        USER_ENDPOINTS.LIST +
        (params.toString() ? "?" + params.toString() : "");

      const response = await fetch(url);
      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to list users");
      }
      return response.json();
    }

    async createUser(userData) {
      const response = await fetch(USER_ENDPOINTS.CREATE, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
        },
        body: JSON.stringify(userData),
      });

      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to create user");
      }
      return response.json();
    }

    async updateUser(userId, userData) {
      const url = USER_ENDPOINTS.UPDATE.replace(":user_id", userId);
      const response = await fetch(url, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
        },
        body: JSON.stringify(userData),
      });

      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to update user");
      }
      return response.json();
    }

    async deleteUser(userId) {
      const url = USER_ENDPOINTS.DELETE.replace(":user_id", userId);
      const response = await fetch(url, {
        method: "DELETE",
      });

      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to delete user");
      }
      return response.json();
    }

    async getUserProfile(userId) {
      const url = USER_ENDPOINTS.PROFILE.replace(":user_id", userId);
      const response = await fetch(url);

      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to get user profile");
      }
      return response.json();
    }

    async getUserRoles(userId) {
      const url = USER_ENDPOINTS.ROLES.replace(":user_id", userId);
      const response = await fetch(url);

      if (!response.ok) {
        const error = await response.json();
        throw new Error(error.error || "Failed to get user roles");
      }
      return response.json();
    }
  }

  N.UserService = UserService;
})(window, document);
