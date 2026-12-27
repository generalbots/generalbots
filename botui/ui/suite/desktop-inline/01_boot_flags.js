            if (!window.GB_LOGIN_URL) {
                var __gbAssetOrigin =
                    window.location.protocol === "tauri:" ||
                    window.location.protocol === "asset:" ||
                    window.location.hostname === "tauri.localhost";
                window.__GB_SERVER_ORIGIN__ = __gbAssetOrigin ? "http://127.0.0.1:8080" : "";
                window.GB_LOGIN_URL = __gbAssetOrigin
                    ? window.__GB_SERVER_ORIGIN__ + "/suite/login.html"
                    : "/suite/login.html";
            }
            window.GB_SSO_STATE = (function () {
                var KEY = "gb_sso_state";
                function create() {
                    var state = (window.crypto && crypto.getRandomValues)
                        ? Array.prototype.map.call(crypto.getRandomValues(new Uint8Array(12)), function (x) { return ("0" + x.toString(16)).slice(-2); }).join("")
                        : String(Date.now()) + "-" + String(Math.random()).slice(2);
                    var ts = Date.now();
                    try { sessionStorage.setItem(KEY, state + "." + ts); } catch (e) {}
                    return { state: state, ts: ts };
                }
                function consume(state, ts) {
                    var raw = null;
                    try { raw = sessionStorage.getItem(KEY); sessionStorage.removeItem(KEY); } catch (e) {}
                    if (!raw || !state || !/^\d{10,15}$/.test(String(ts))) return false;
                    var t = Number(ts), now = Date.now();
                    if (now - t > 60000 || t - now > 5000) return false;
                    var p = raw.split(".");
                    return p.length === 2 && p[0] === state && p[1] === String(ts);
                }
                function fromUrl() {
                    var q = new URLSearchParams(window.location.search);
                    var f = new URLSearchParams(window.location.hash.replace(/^#/, ""));
                    return { state: f.get("gb_state") || q.get("gb_state") || q.get("state"),
                             ts: f.get("gb_ts") || q.get("gb_ts") || q.get("ts") };
                }
                return { create: create, consume: consume, fromUrl: fromUrl };
            })();
            try {
                var __rp = new URLSearchParams(window.location.search);
                var __rh = window.location.hash ? new URLSearchParams(window.location.hash.replace(/^#/, "")) : null;
                if (__rp.has("state") || __rp.has("gb_state") || (__rh && (__rh.has("state") || __rh.has("gb_state")))) {
                    var __rs = window.GB_SSO_STATE.fromUrl();
                    if (!window.GB_SSO_STATE.consume(__rs.state, __rs.ts)) {
                        localStorage.removeItem("gb-access-token");
                        sessionStorage.removeItem("gb-access-token");
                    }
                    var __ru = new URL(window.location.href);
                    ["state", "ts", "gb_state", "gb_ts"].forEach(function (k) {
                        __rp.delete(k);
                        if (__rh) __rh.delete(k);
                    });
                    __ru.search = __rp.toString();
                    if (__rh) {
                        var __rhs = __rh.toString();
                        __ru.hash = __rhs ? "#" + __rhs : "";
                    }
                    window.history.replaceState({}, "", __ru.pathname + __ru.search + __ru.hash);
                }
            } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
            try {
                var __cmParams = new URLSearchParams(window.location.search);
                if (
                    __cmParams.get("gb_debug_context_menu") === "1" ||
                    localStorage.getItem("gb-debug-context-menu") === "1"
                ) {
                    window.gbDebugContextMenu = true;
                }
            } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
            window.__GB_IS_SPLASH__ = /(^|\/)splash\.html$/.test(window.location.pathname);
            window.__BOT_IS_PUBLIC__ = false;
            // #1806 — apply global density/animations preferences before the
            // first paint so the desktop shell never flashes the wrong density.
            try {
                if (localStorage.getItem('gb-compact-mode') === 'true') {
                    document.documentElement.classList.add('compact-mode');
                }
                if (localStorage.getItem('gb-animations') === 'false') {
                    document.documentElement.classList.add('no-animations');
                }
            } catch (e) {}
            document.documentElement.classList.add('gb-auth-gate');
            setTimeout(function() {
                if (!document.body) return;
                document.body.style.pointerEvents = 'auto';
                document.body.style.overflow = 'auto';
            }, 8000);
        
