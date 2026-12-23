"use strict";

(function (window) {
  const KEYS = {
    TOKEN: "gb-access-token",
    REFRESH: "gb-refresh-token",
    EXPIRES: "gb-token-expires",
    USER: "gb-user-data"
  };

  function read(key) {
    try { return localStorage.getItem(key) || ""; } catch (_) { return ""; }
  }

  function getUser() {
    try {
      const raw = read(KEYS.USER);
      const owner = window.__GB_SESSION__?.user_id;
      const u = raw ? JSON.parse(raw) : window.__GB_SESSION__;
      if (owner && owner !== (u?.user_id || u?.id || u?.sub)) return null;
      if (!u || !(u.id || u.sub || u.user_id)) return null;
      return {
        id: u.user_id || u.id || u.sub,
        name: u.display_name || u.name || u.email || "User",
        email: u.email || "",
        color: u.color || (window.GBCollab && window.GBCollab.helpers ? window.GBCollab.helpers.pickColor(u.id || u.sub || u.user_id) : "#3b82f6")
      };
    } catch (_) { return null; }
  }

  function getToken() {
    try {
      if (window.GBSession?.token) return window.GBSession.token() || null;
      return window.GBSecurity?.getToken?.() || window.AuthService?.getAccessToken?.() || null;
    } catch (_) { return null; }
  }

  function isAuthenticated() {
    if (window.GBSession?.isAuthenticated) return window.GBSession.isAuthenticated() || !!getToken();
    return !!(window.__GB_COOKIE_SESSION__ || getToken());
  }

  function loginUrl(returnTo) {
    let path = "/";
    try {
      const url = new URL(returnTo || window.location.href, window.location.href);
      if (url.origin === window.location.origin && !url.pathname.startsWith("//")) {
        const keys = ["token", "gb_token", "access_token", "gb-access-token", "refresh_token", "id_token", "management_token"];
        const hash = new URLSearchParams(url.hash.slice(1));
        keys.forEach(function (key) { url.searchParams.delete(key); });
        if (keys.some(function (key) { return hash.has(key); })) url.hash = "";
        path = url.pathname + url.search + url.hash;
      }
    } catch (_) { /* invalid return address */ }
    return (window.GB_LOGIN_URL || "/login") + "?return_to=" + encodeURIComponent(path);
  }

  function require() {
    if (isAuthenticated()) {
      return Promise.resolve(Object.assign({ token: getToken() }, getUser(), window.__GB_SESSION__ || {}));
    }
    if (window.GBSuite && window.GBSuite.toast) {
      window.GBSuite.toast("Sessão expirada — faça login para continuar.", "warn");
    }
    window.location.href = loginUrl();
    return Promise.reject("unauthenticated");
  }

  function logout(returnTo) {
    if (window.GBSecurity?.logoutSuite && !returnTo) return window.GBSecurity.logoutSuite();
    // Capture the bearer before clearing storage: it lets logout revoke the
    // token even if the request does not carry the HttpOnly cookie.
    const token = getToken();
    const target = loginUrl(returnTo);
    const headers = window.GBSecurity?.buildAuthHeaders?.({}) || {};
    if (token) headers.Authorization = "Bearer " + token;
    const options = {
      method: "POST", credentials: "same-origin", mode: "same-origin", redirect: "error", cache: "no-store", headers
    };
    if (window.GBSecurity?.clearTokens) window.GBSecurity.clearTokens();
    else {
      Object.values(KEYS).forEach(function (key) {
        try { localStorage.removeItem(key); } catch (_) { /* private mode */ }
        try { sessionStorage.removeItem(key); } catch (_) { /* private mode */ }
      });
      window.__GB_SESSION__ = null;
      window.__GB_COOKIE_SESSION__ = false;
      window.GBSessionIsolation?.clearAll?.();
      window.dispatchEvent(new CustomEvent("gb:session:cleared"));
    }
    const version = window.GBSession?.credentialVersion?.();
    try { sessionStorage.setItem("gb-signed-out", "true"); } catch (_) { /* private mode */ }

    function leave() {
      if (version !== window.GBSession?.credentialVersion?.()) return;
      if (window.GBSecurity && window.GBSecurity.broadcastLogout) {
        window.GBSecurity.broadcastLogout();
      }
      window.location.href = target;
    }

    try {
      // Never navigate before the response: only this `Set-Cookie` can expire
      // the HttpOnly credential the server reads on /api/files/*.
      fetch("/api/auth/logout", options)
        .catch(function (error) {
          window.gbLogError ? gbLogError(error, "logout") : console.error("logout", error);
        })
        .then(leave);
    } catch (error) {
      window.gbLogError ? gbLogError(error, "logout") : console.error("logout", error);
      leave();
    }
  }

  function injectLoginButton(targetEl, opts) {
    if (!targetEl) return;
    if (targetEl.querySelector(".gb-login-btn")) return;
    const cfg = opts || {};
    const btnCls = cfg.cls || "gb-login-btn";
    const label = cfg.label || (isAuthenticated() ? "Conectado" : "Entrar");
    const btn = document.createElement("button");
    btn.className = btnCls;
    btn.type = "button";
    btn.style.cssText = "display:inline-flex;align-items:center;gap:6px;padding:6px 14px;border-radius:6px;border:1px solid #334155;background:#1e293b;color:#f8fafc;font-size:13px;font-weight:500;cursor:pointer;transition:background 0.15s;";
    if (isAuthenticated()) {
      const u = getUser();
      const dot = document.createElement("span");
      dot.style.cssText = "display:inline-block;width:8px;height:8px;border-radius:50%;background-color:#22c55e;";
      if (u?.color) dot.style.backgroundColor = u.color;
      btn.append(dot, document.createTextNode(u?.name || "Conectado"));
      btn.addEventListener("mouseenter", function () { btn.style.background = "#334155"; });
      btn.addEventListener("mouseleave", function () { btn.style.background = "#1e293b"; });
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        const session = window.GBSession;
        const version = session?.credentialVersion?.();
        const owner = window.__GB_SESSION__?.user_id;
        GBModal.confirm(window.gbT ? window.gbT("auth-logout-confirm", "Sign out of this session?") : "Sign out of this session?", function () {
          if (btn.isConnected && session === window.GBSession && version === session?.credentialVersion?.() &&
              owner === window.__GB_SESSION__?.user_id) logout();
        });
      });
    } else {
      btn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"></path><polyline points="10 17 15 12 10 7"></polyline><line x1="15" y1="12" x2="3" y2="12"></line></svg> Entrar';
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        window.location.href = loginUrl();
      });
    }
    targetEl.appendChild(btn);
  }

  window.GBAuthGuard = {
    require: require,
    getUser: getUser,
    getToken: getToken,
    isAuthenticated: isAuthenticated,
    logout: logout,
    loginUrl: loginUrl,
    injectLoginButton: injectLoginButton
  };
})(window);
