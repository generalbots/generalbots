"use strict";
(function () {
    var KEY = "gb-app-zoom", MIN = 80, MAX = 150, STEP = 10, DEF = 100;
    var root = document.documentElement;
    var native = false;

    function clamp(value) {
        var n = Math.round(Number(value) / STEP) * STEP;
        if (!isFinite(n)) { return DEF; }
        return Math.min(MAX, Math.max(MIN, n));
    }

    function stored() {
        try {
            var v = localStorage.getItem(KEY);
            if (v !== null) { return clamp(parseInt(v, 10)); }
        } catch (e) {   }
        return DEF;
    }

    function cssZoom(pct) {
        root.style.zoom = pct === DEF ? "" : String(pct / 100);
        if (pct === DEF) { root.style.removeProperty("--gb-zoom"); } else { root.style.setProperty("--gb-zoom", String(pct / 100)); }
    }

    function factor() { return native ? 1 : stored() / 100; }

    function ipc() {
        var internals = window.__TAURI_INTERNALS__;
        return internals && typeof internals.invoke === "function" ? internals : null;
    }

    function webviewZoom(internals, pct) {
        var meta = internals.metadata && internals.metadata.currentWebview;
        var args = { value: pct / 100 };
        if (meta && meta.label) { args.label = meta.label; }
        return internals.invoke("plugin:webview|set_webview_zoom", args);
    }

    function apply(pct) {
        var internals = ipc();
        if (!internals) { cssZoom(pct); return; }
        native = true;
        cssZoom(DEF);
        Promise.resolve().then(function () { return webviewZoom(internals, pct); }).catch(function () {
            native = false;
            cssZoom(pct);
            window.dispatchEvent(new CustomEvent("gb-zoom-change", { detail: { value: pct } }));
        });
    }

    function set(value) {
        var pct = clamp(value);
        try { localStorage.setItem(KEY, String(pct)); } catch (e) {   }
        apply(pct);
        window.dispatchEvent(new CustomEvent("gb-zoom-change", { detail: { value: pct } }));
        return pct;
    }

    function step(direction) {
        return set(stored() + direction * STEP);
    }

    function mode() { return native ? "webview" : "css"; }

    apply(stored());

    window.GBZoom = { get: stored, set: set, step: step, reset: function () { return set(DEF); },
        mode: mode, factor: factor, min: MIN, max: MAX, increment: STEP, def: DEF };
})();
