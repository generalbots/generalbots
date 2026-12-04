"use strict";
(function () {
    var STORAGE_KEY = "gb-theme";
    var VALID = { light: 1, dark: 1, system: 1 };
    var mql = null;

    function stored() {
        try {
            var v = localStorage.getItem(STORAGE_KEY);
            if (v && VALID[v]) { return v; }
        } catch (e) {   }
        return "system";
    }

    function osDark() {
        if (!mql) { mql = window.matchMedia("(prefers-color-scheme: dark)"); }
        return mql.matches;
    }

    function resolve(pref) {
        if (pref === "system") { return osDark() ? "dark" : "light"; }
        return pref;
    }

    function themeOwner() {
        if (window.ThemeManager && typeof window.ThemeManager.set === "function") {
            return window.ThemeManager;
        }
        return null;
    }

    function applyTheme(pref) {
        var effective = resolve(pref);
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
        if (!VALID[pref]) { pref = "system"; }
        try { localStorage.setItem(STORAGE_KEY, pref); } catch (e) {   }
        applyTheme(pref);
    }

    function get() { return stored(); }

    function current() { return resolve(stored()); }

    applyTheme(stored());

    try {
        if (!mql) { mql = window.matchMedia("(prefers-color-scheme: dark)"); }
        mql.addEventListener("change", function () {
            if (stored() === "system") { applyTheme("system"); }
        });
    } catch (e) {   }

    window.GBTheme = {
        set: set,
        get: get,
        current: current,
        resolve: resolve
    };
})();
