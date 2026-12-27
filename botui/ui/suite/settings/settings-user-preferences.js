"use strict";

/* Settings account preferences (#4773): theme, wallpaper and regional formats
   live in user_preferences so they survive a reload or a new browser. The
   server validates every key; this module applies the stored values on load
   and writes changes back without overriding the local picker. */
(function () {
  var API = "/api/user/preferences";
  var applying = false;
  var loaded = false;
  var remote = {};
  var SELECT_KEYS = {
    "date-format-select": ["date_format", "gb-date-format"],
    "time-format-select": ["time_format", "gb-time-format"],
    "first-day-select": ["first_day", "gb-first-day"],
  };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function headers(extra) {
    var out = extra ? Object.assign({}, extra) : {};
    var value = token();
    if (value) out.Authorization = "Bearer " + value;
    return out;
  }

  function setStatus(key, fallback, isError, params) {
    var nodes = document.querySelectorAll(".settings-pref-status");
    nodes.forEach(function (node) {
      node.setAttribute("role", isError ? "alert" : "status");
      node.setAttribute("aria-live", isError ? "assertive" : "polite");
      node.textContent = key ? t(key, fallback, params) : "";
      node.dataset.state = isError ? "error" : "info";
    });
  }

  async function save(partial) {
    try {
      var response = await fetch(API, {
        method: "PUT",
        credentials: "same-origin",
        cache: "no-store",
        headers: headers({ "Content-Type": "application/json" }),
        body: JSON.stringify(partial),
      });
      var body = await response.json().catch(function () { return {}; });
      if (!response.ok) {
        var error = new Error(body.error || ("HTTP " + response.status));
        error.status = response.status;
        throw error;
      }
      if (body && body.preferences && typeof body.preferences === "object") {
        Object.assign(remote, body.preferences);
      }
      setStatus("settings-preferences-saved", "Saved to your account.", false);
    } catch (error) {
      if (error && error.status === 401) return;
      setStatus("settings-preferences-save-failed", "Could not save your preferences. Try again.", true);
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(
          t("settings-title", "Settings"),
          t("settings-preferences-save-failed", "Could not save your preferences. Try again."),
          "error"
        );
      }
    }
  }

  function applySelects() {
    Object.keys(SELECT_KEYS).forEach(function (id) {
      var pair = SELECT_KEYS[id];
      var value = remote[pair[0]];
      if (typeof value !== "string" || !value) return;
      try { localStorage.setItem(pair[1], value); } catch (e) { /* storage disabled */ }
      var select = document.getElementById(id);
      if (select) select.value = value;
    });
  }

  async function applyPreferences(prefs) {
    remote = prefs && typeof prefs === "object" ? prefs : {};
    applying = true;
    try {
      applySelects();
      if (typeof remote.wallpaper === "string" && remote.wallpaper) {
        try { localStorage.setItem("gb-wallpaper", remote.wallpaper); } catch (e) { /* storage disabled */ }
        var main = window.__GBSettingsMain;
        if (main && typeof main.applyWallpaper === "function") {
          main.applyWallpaper(remote.wallpaper);
        } else {
          document.body.setAttribute("data-wallpaper", remote.wallpaper);
        }
      }
      if (remote.theme && window.GBThemeState && typeof window.GBThemeState.set === "function") {
        var state = window.GBThemeState;
        var target = typeof state.resolve === "function" ? state.resolve(remote.theme) : remote.theme;
        var saved = typeof state.saved === "function" ? state.saved() : null;
        var changed = !saved || !target ||
          saved.scheme !== target.scheme ||
          saved.accent !== target.accent ||
          (saved.custom || null) !== (target.custom || null);
        if (changed && target) {
          try { await state.set(remote.theme); } catch (e) { /* keep the local theme */ }
        }
      }
      if (typeof remote.locale === "string" && remote.locale) {
        var current = "";
        try { current = localStorage.getItem("gb-locale") || ""; } catch (e) { /* storage disabled */ }
        if (remote.locale !== current) {
          try { localStorage.setItem("gb-locale", remote.locale); } catch (e) { /* storage disabled */ }
          if (window.i18n && typeof window.i18n.setLocale === "function") {
            try { await window.i18n.setLocale(remote.locale); } catch (e) { /* keep the page locale */ }
          } else {
            document.documentElement.lang = remote.locale;
          }
        }
      }
    } finally {
      applying = false;
    }
  }

  async function load() {
    if (loaded) return;
    try {
      var response = await fetch(API, {
        credentials: "same-origin",
        cache: "no-store",
        headers: headers(),
      });
      if (response.status === 401) return;
      if (!response.ok) throw new Error("HTTP " + response.status);
      var body = await response.json().catch(function () { return {}; });
      loaded = true;
      await applyPreferences(body.preferences || {});
    } catch (error) {
      setStatus("settings-preferences-load-failed", "Saved preferences could not be loaded; this browser's choices are kept.", false);
    }
  }

  window.addEventListener("gb:appearance-saved", function () {
    if (applying || !window.GBThemeState || typeof window.GBThemeState.saved !== "function") return;
    var saved = window.GBThemeState.saved();
    if (!saved || !saved.scheme || !saved.accent) return;
    save({ theme: { scheme: saved.scheme, accent: saved.accent, custom: saved.custom || null } });
  });

  window.addEventListener("gb-wallpaper-changed", function (event) {
    if (applying) return;
    var name = event && event.detail && event.detail.name;
    if (typeof name === "string" && name) save({ wallpaper: name });
  });

  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target || !target.id || applying) return;
    var pair = SELECT_KEYS[target.id];
    if (!pair || !target.value) return;
    remote[pair[0]] = target.value;
    var partial = {};
    partial[pair[0]] = target.value;
    save(partial);
  });

  document.addEventListener("htmx:afterSwap", function () {
    if (loaded) applySelects();
  });
  document.addEventListener("htmx:load", function () {
    if (loaded) applySelects();
  });

  window.addEventListener("gb:security:ready", function () { load(); });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", load);
  } else {
    load();
  }
})();
