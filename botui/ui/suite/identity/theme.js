"use strict";
(function () {
    var STORAGE_KEY = "gb-theme";
    var SYSTEM = "system";
    var DEFAULT_ID = "default";
    var DARK_ID = "carbon";
    var LIGHT_ID = "light";
    var THEME_ID = /^[a-z0-9-]+$/;
    var mql = null;

    /* #3656 — one theme-state resolution for every surface.
       A stored value is "system" or a named theme id. Scheme and accent are
       separate axes: a named id selects the accent; the resolved scheme says
       whether that accent paints on paper or ink. Legacy "light"/"dark"
       values stay valid so existing installs keep their choice. */
    function preference(value) {
        var id = value === null || value === undefined ? "" : String(value).trim().toLowerCase();
        if (!id) { return DEFAULT_ID; }
        if (id === SYSTEM) { return SYSTEM; }
        return THEME_ID.test(id) ? id : DEFAULT_ID;
    }

    function osDark() {
        try {
            if (!mql) { mql = window.matchMedia("(prefers-color-scheme: dark)"); }
            return !!(mql && mql.matches);
        } catch (e) {
            return false;
        }
    }

    function scheme(value, dark) {
        var pref = preference(value);
        var isDark = dark === undefined ? osDark() : !!dark;
        if (pref === SYSTEM) { return isDark ? "dark" : "light"; }
        if (pref === "dark") { return "dark"; }
        return "light";
    }

    function resolve(value, dark) {
        var pref = preference(value);
        var isDark = dark === undefined ? osDark() : !!dark;
        var schemeId = scheme(pref, isDark);
        var themeId = pref;
        if (pref === SYSTEM) { themeId = isDark ? DARK_ID : LIGHT_ID; }
        else if (pref === "dark") { themeId = DARK_ID; }
        return {
            preference: pref,
            themeId: themeId,
            scheme: schemeId,
            accent: themeId
        };
    }

    function stored() {
        try {
            var value = localStorage.getItem(STORAGE_KEY);
            if (value) { return preference(value); }
        } catch (e) {   }
        return DEFAULT_ID;
    }

    function themeOwner() {
        if (window.ThemeManager && typeof window.ThemeManager.set === "function") {
            return window.ThemeManager;
        }
        return null;
    }

    function applyTheme(pref) {
        var state = resolve(pref);
        var effective = state.scheme;
        var owner = themeOwner();
        if (owner && typeof owner.set === "function") {
            owner.set(pref);
            return;
        }
        document.documentElement.setAttribute("data-color-scheme", effective);
        if (window.GBIdentity) {
            var hex = null;
            try { hex = localStorage.getItem("gb-accent"); } catch (e) {   }
            if (typeof window.GBIdentity.reapply === "function" && window.GBIdentity.reapply()) {
                return;
            }
            if (hex) { window.GBIdentity.apply(hex); }
        }
    }

    function set(pref) {
        var value = preference(pref);
        try { localStorage.setItem(STORAGE_KEY, value); } catch (e) {   }
        applyTheme(value);
    }

    function get() { return stored(); }
    function current() { return resolve(stored()).themeId; }
    function currentScheme() { return resolve(stored()).scheme; }
    function state() { return resolve(stored()); }

    window.GBThemeState = {
        STORAGE_KEY: STORAGE_KEY,
        SYSTEM: SYSTEM,
        DEFAULT_ID: DEFAULT_ID,
        DARK_ID: DARK_ID,
        LIGHT_ID: LIGHT_ID,
        preference: preference,
        resolve: resolve,
        scheme: scheme,
        osDark: osDark,
        stored: stored,
        current: current,
        currentScheme: currentScheme,
        state: state
    };

    applyTheme(stored());

    try {
        if (!mql) { mql = window.matchMedia("(prefers-color-scheme: dark)"); }
        mql.addEventListener("change", function () {
            if (stored() === SYSTEM) { applyTheme(SYSTEM); }
        });
    } catch (e) {   }

    window.GBTheme = {
        set: set,
        get: get,
        current: current,
        currentScheme: currentScheme,
        state: state,
        resolve: function (pref) { return scheme(pref); },
        scheme: scheme
    };
})();
