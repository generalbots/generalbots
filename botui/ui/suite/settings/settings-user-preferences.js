"use strict";

/* Settings account preferences (#4773): theme, wallpaper and regional formats
   live in user_preferences so they survive a reload or a new browser. The
   server validates every key; this module applies the stored values on load
   and writes changes back without overriding the local picker. */
(function () {
  var API = "/api/user/preferences";
  var applying = false;
  var loaded = false;
  var loading = false;
  var edits = Object.create(null);
  var pending = Object.create(null);
  var lastStatus = null;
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
    lastStatus = [key, fallback, isError, params];
    var nodes = document.querySelectorAll(".settings-pref-status");
    nodes.forEach(function (node) {
      node.setAttribute("role", isError ? "alert" : "status");
      node.setAttribute("aria-live", isError ? "assertive" : "polite");
      node.textContent = key ? t(key, fallback, params) : "";
      node.dataset.state = isError ? "error" : "info";
    });
  }

  function preferencesOf(body) {
    var prefs = body && body.preferences;
    if (!prefs || typeof prefs !== "object" || Array.isArray(prefs)) throw new Error("Invalid preferences");
    return prefs;
  }

  // Serialize writes to the same field. A slow initial GET or an earlier PUT
  // must never replace a newer picker choice during a partial remount.
  function save(partial) {
    var key = Object.keys(partial)[0];
    edits[key] = remote[key] = partial[key];
    var previous = pending[key] || Promise.resolve();
    var next = previous.then(function () { return write(partial, key); });
    pending[key] = next;
    return next;
  }

  async function write(partial, key) {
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
      if (body.success !== true || !Object.hasOwn(preferencesOf(body), key)) throw new Error("Unconfirmed save");
      if (edits[key] !== partial[key]) return;
      setStatus("settings-preferences-saved", "Saved to your account.", false);
    } catch (error) {
      if (edits[key] !== partial[key]) return;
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
    remote = Object.assign({}, prefs, edits);
    applying = true;
    try {
      applySelects();
      if (!edits.wallpaper && typeof remote.wallpaper === "string" && remote.wallpaper) {
        try { localStorage.setItem("gb-wallpaper", remote.wallpaper); } catch (e) { /* storage disabled */ }
        var main = window.__GBSettingsMain;
        if (main && typeof main.applyWallpaper === "function") {
          main.applyWallpaper(remote.wallpaper);
        } else {
          document.body.setAttribute("data-wallpaper", remote.wallpaper);
        }
      }
      if (!edits.theme && remote.theme && window.GBThemeState && typeof window.GBThemeState.set === "function") {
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
      if (!edits.locale && typeof remote.locale === "string" && remote.locale) {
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
    if (loaded || loading) return;
    loading = true;
    try {
      var response = await fetch(API, {
        credentials: "same-origin",
        cache: "no-store",
        headers: headers(),
      });
      if (!response.ok) throw new Error("HTTP " + response.status);
      var body = await response.json().catch(function () { return {}; });
      await applyPreferences(preferencesOf(body));
      loaded = true;
    } catch (error) {
      setStatus("settings-preferences-load-failed", "Saved preferences could not be loaded; this browser's choices are kept.", true);
    } finally {
      loading = false;
    }
  }

  window.addEventListener("gb:appearance-saved", function () {
    if (applying || !window.GBThemeState || typeof window.GBThemeState.saved !== "function") return;
    var saved = window.GBThemeState.saved();
    if (!saved || !saved.scheme || !saved.accent) return;
    save({ theme: { scheme: saved.scheme, accent: saved.accent, custom: saved.custom || null } });
  });

  window.addEventListener("gb-wallpaper-changed", function (event) {
    var name = event && event.detail && event.detail.name;
    if (typeof name === "string" && name) save({ wallpaper: name });
  });

  document.addEventListener("change", function (event) {
    var target = event.target;
    if (!target || !Object.hasOwn(SELECT_KEYS, target.id)) return;
    var pair = SELECT_KEYS[target.id];
    if (!pair || !target.value) return;
    var partial = {};
    partial[pair[0]] = target.value;
    save(partial);
  });

  window.GBSettingsSaveLocale = function (locale) {
    return save({ locale: locale });
  };

  function mounted() {
    if (loaded) applySelects();
    if (lastStatus) setStatus.apply(null, lastStatus);
  }
  document.addEventListener("htmx:afterSwap", mounted);
  document.addEventListener("htmx:load", mounted);

  window.addEventListener("gb:security:ready", function () { load(); });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", load);
  } else {
    load();
  }
})();
