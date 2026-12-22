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
      const token = this.getAccessToken();
      const headers = {};
      if (token) headers.Authorization = "Bearer " + token;
      try {
        // Always call the endpoint: an HttpOnly cookie-only session has no
        // token here, and only the logout response can expire that cookie.
        await fetch(AUTH_ENDPOINTS.LOGOUT, {
          method: "POST",
          credentials: "same-origin",
          headers: headers,
        });
      } catch (error) {
        console.warn("Logout API call failed:", error);
      } finally {
        this.clearAuth();
        try {
          if (window.GBSecurity && window.GBSecurity.broadcastLogout) {
            window.GBSecurity.broadcastLogout();
          }
        } catch (error) {
          console.warn("Logout broadcast failed:", error);
        }
        this.emit("logout");
        window.location.href = window.GB_LOGIN_URL || "/login";
      }
    },

    async fetchCurrentUser() {
      try {
        const token = this.getAccessToken();
        if (!this.isAuthenticated()) {
          return null;
        }

        const headers = {};
        if (token) headers.Authorization = "Bearer " + token;
        const response = await fetch(AUTH_ENDPOINTS.CURRENT_USER, {
          credentials: "same-origin",
          headers: headers,
        });

        if (!response.ok) {
          if (response.status === 401) {
            gbLog.debug(
              "[AuthService] fetchCurrentUser got 401, clearing auth (no redirect)",
            );
            this.clearAuth();
          }
          return null;
        }

        const userData = await response.json();
        // #3572 — switching account or workspace must not leave the previous
        // identity's caches/tokens readable to the new one.
        if (window.GBSessionIsolation &&
            typeof window.GBSessionIsolation.applyIdentity === "function") {
          window.GBSessionIsolation.applyIdentity(userData);
        }
        this.currentUser = userData;
        localStorage.setItem(
          AUTH_STORAGE_KEYS.USER_DATA,
          JSON.stringify(userData),
        );
        this.emit("userUpdated", userData);
        return userData;
      } catch (error) {
        console.error("Failed to fetch current user:", error);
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
          encodeURIComponent(window.location.href);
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
      if (!this.currentUser || !this.currentUser.roles) {
        return false;
      }
      return this.currentUser.roles.includes(role);
    },

    hasAnyRole(roles) {
      if (!this.currentUser || !this.currentUser.roles) {
        return false;
      }
      return roles.some((role) => this.currentUser.roles.includes(role));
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
