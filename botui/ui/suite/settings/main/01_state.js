(function (window) {
  "use strict";
  var S = (window.__GBSettingsMain = window.__GBSettingsMain || {});


var STORAGE_KEYS = {
  LOCALE: "gb-locale",
  DATE_FORMAT: "gb-date-format",
  TIME_FORMAT: "gb-time-format",
  THEME: "gb-theme",
  WALLPAPER: "gb-wallpaper",
  COMPACT_MODE: "gb-compact-mode",
  ANIMATIONS: "gb-animations",
};

var API_ENDPOINTS = {
  USERS_LIST: "/users/list",
  USERS_CREATE: "/users/create",
  USERS_UPDATE: "/users/:user_id/update",
  USERS_DELETE: "/users/:user_id/delete",
  USERS_PROFILE: "/users/:user_id/profile",
  USERS_ASSIGN_ORG: "/users/:user_id/organization",
  USERS_MEMBERSHIPS: "/users/:user_id/memberships",
  GROUPS_LIST: "/groups/list",
  GROUPS_CREATE: "/groups/create",
  GROUPS_UPDATE: "/groups/:group_id/update",
  GROUPS_DELETE: "/groups/:group_id/delete",
  GROUPS_MEMBERS: "/groups/:group_id/members",
  GROUPS_ADD_MEMBER: "/groups/:group_id/members/add",
  GROUPS_REMOVE_MEMBER: "/groups/:group_id/members/remove",
  ORGS_LIST: "/organizations/list",
  CURRENT_USER: "/api/auth/me",
  LOGOUT: "/api/auth/logout",
};

var organizationsData = [];

function getAuthToken() {
  try {
    if (window.GBSession && typeof window.GBSession.token === "function") {
      var live = window.GBSession.token();
      if (live) return live;
    }
    if (typeof window.getGBAccessToken === "function") {
      var fromShell = window.getGBAccessToken();
      if (fromShell) return fromShell;
    }
    return (
      localStorage.getItem("gb-access-token") ||
      sessionStorage.getItem("gb-access-token") ||
      localStorage.getItem("gb-ws-token") ||
      localStorage.getItem("gb_token") ||
      ""
    );
  } catch (e) {
    window.gbLogError ? gbLogError(e, "settings.getAuthToken") : console.error("settings.getAuthToken", e);
    return "";
  }
}

/* #SSO — a cookie-only session has no readable token; the standalone boot
 * probe sets `__GB_COOKIE_SESSION__`, and the core session wins when present. */
function isAuthenticated() {
  try {
    if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
        window.GBSession.isAuthenticated()) {
      return true;
    }
  } catch (e) { /* fall through */ }
  return !!(getAuthToken() || window.__GB_COOKIE_SESSION__);
}

function apiUrl(endpoint) {
  return "/api/directory" + endpoint;
}



function escapeHtml(text) {
  if (!text) return "";
  var d = document.createElement("div");
  d.textContent = text;
  return d.innerHTML;
}
function debounce(func, wait) {
  var timeout;
  return function () {
    var ctx = this,
      args = arguments;
    clearTimeout(timeout);
    timeout = setTimeout(function () {
      func.apply(ctx, args);
    }, wait);
  };
}

// #3668 — the document-wide `.toast` stack is gone. Settings shares the one
// announcement path: GBToasts owns the visible toast, dedupes identical
// messages and keeps errors on screen until dismissed.
function showToast(message, type) {
  type = type || "success";
  var kind = type === "danger" ? "error" : type;
  if (window.GBToasts && typeof window.GBToasts.show === "function") {
    var title = (typeof window.gbT === "function")
      ? window.gbT("settings-title", "Settings")
      : "Settings";
    window.GBToasts.show(title, String(message), kind);
    return;
  }
  if (window.console && typeof window.console.error === "function") {
    window.console.error("settings.showToast: GBToasts is unavailable", message);
  }
}

  S.STORAGE_KEYS = STORAGE_KEYS;
  S.API_ENDPOINTS = API_ENDPOINTS;
  S.getAuthToken = getAuthToken;
  S.isAuthenticated = isAuthenticated;
  S.apiUrl = apiUrl;
  S.escapeHtml = escapeHtml;
  S.debounce = debounce;
  S.showToast = showToast;
})(window);

window.downloadDataExport = async function downloadDataExport() {
  var token = (window.SettingsApp && SettingsApp.getAuthToken) ? SettingsApp.getAuthToken() : (localStorage.getItem('gb_token') || '');
  var notify = function (msg, type) {
    if (SettingsApp.showToast) { SettingsApp.showToast(msg, type); return; }
    if (window.showToast) { window.showToast(msg, type); return; }
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(type === "error" ? "Error" : "Notice", msg, type || "info");
    }
  };
  try {
    notify((typeof window.gbT === "function" ? window.gbT("settings-export-preparing", "Preparing export…") : "Preparing export…"));
    var res = await fetch('/api/user/data/export', {
      method: 'POST',
      headers: token ? { 'Authorization': 'Bearer ' + token } : {}
    });
    var ct = (res.headers.get('Content-Type') || '').toLowerCase();
    if (!res.ok || ct.indexOf('application/zip') === -1) {
      var msg = 'Export failed';
      try { var j = await res.json(); if (j && j.message) msg = j.message; } catch (e) { window.gbLogError ? gbLogError(e, "notify") : console.error("notify", e); }
      notify(msg, 'error');
      return;
    }
    var blob = await res.blob();
    var cd = res.headers.get('Content-Disposition') || '';
    var m = /filename="?([^";]+)"?/.exec(cd);
    var name = m ? m[1] : 'generalbots-export.zip';
    var a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = name;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(a.href);
    notify((typeof window.gbT === "function" ? window.gbT("settings-export-downloaded", "Export downloaded") : "Export downloaded"));
  } catch (e) {
    notify((typeof window.gbT === "function" ? window.gbT("browser-export-failed", "Export failed") : "Export failed"), 'error');
  }
};
