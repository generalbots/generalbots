"use strict";
/* Light/dark/System adapter for pages that load no theme manager.
 * ThemeManager is the one writer of `data-theme`; this file hands it the
 * preference, or paints the `data-color-scheme` axis that identity-tokens.css
 * keys dark on. One key (gb-theme). MUST run before first paint.
 */
(function () {
    var STORAGE_KEY = "gb-theme";
    var VALID = { light: 1, dark: 1, system: 1 };
    var mql = null;

    function stored() {
        try {
            var v = localStorage.getItem(STORAGE_KEY);
            if (v && VALID[v]) { return v; }
        } catch (e) { /* storage unavailable */ }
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

    /* Resolved per call: a page may load the manager after this adapter. */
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
        /* Re-derive the accent against the new paper; the last applied wins,
           the stored choice is the fallback. */
        if (window.GBIdentity) {
            var hex = null;
            try { hex = localStorage.getItem("gb-accent"); } catch (e) { /* */ }
            if (typeof window.GBIdentity.reapply === "function" && window.GBIdentity.reapply()) {
                return;
            }
            if (hex) { window.GBIdentity.apply(hex); }
        }
    }

    function set(pref) {
        if (!VALID[pref]) { pref = "system"; }
        try { localStorage.setItem(STORAGE_KEY, pref); } catch (e) { /* */ }
        applyTheme(pref);
    }

    function get() { return stored(); }

    function current() { return resolve(stored()); }

    /* Apply immediately so the first paint matches. */
    applyTheme(stored());

    try {
        if (!mql) { mql = window.matchMedia("(prefers-color-scheme: dark)"); }
        mql.addEventListener("change", function () {
            if (stored() === "system") { applyTheme("system"); }
        });
    } catch (e) { /* matchMedia or addEventListener not supported */ }

    window.GBTheme = {
        set: set,
        get: get,
        current: current,
        resolve: resolve
    };
})();
