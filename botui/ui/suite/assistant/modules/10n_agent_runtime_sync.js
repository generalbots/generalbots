"use strict";
/**
 * 10n_agent_runtime_sync.js - The page follows the Virtual Machine's state.
 *
 * The server answers /api/product with the runtime's state on every call;
 * the page read it once, when it loaded. After Settings > Modo Agente
 * finishes an install (or a removal) this module reads it again, for up to
 * about 40 s (the server keeps the chat turn's own view for 30 s), and draws
 * again what depends on it: the Agent switch, the engine menu, the Virtual
 * Machine line of the rail and its view, and Settings > Modelo when open.
 * If the app says the install is ready and the server still does not after
 * that time, Settings > Modo Agente asks for a restart of the app.
 */
(function () {
    var A = window.GBAssistant;
    var TRIES = 10, EVERY_MS = 4000;
    var waiting = null;

    function tr(pt, en) { return (A.locale || "").startsWith("pt") ? pt : en; }
    function esc(s) { return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;"); }
    function bridge() {
        var b = window.__TAURI_INTERNALS__ || (window.__TAURI__ && window.__TAURI__.core) || null;
        return b && typeof b.invoke === "function" ? b : null;
    }
    function serverReady() {
        var cfg = A.productConfig;
        return !!cfg && (cfg.agent_backend_unavailable === null || cfg.agent_backend_unavailable === undefined);
    }
    function call(name) {
        if (typeof A[name] !== "function") { return null; }
        try { return A[name].apply(A, [].slice.call(arguments, 1)); } catch (e) { return null; }
    }

    /* The state the page knows before Settings > Modo Agente is opened. */
    function noteServerState() {
        var map = A._artServerState || {}, cfg = A.productConfig || {};
        if (A.agentRuntimeState === undefined && map[cfg.agent_runtime_state]) {
            A.agentRuntimeState = map[cfg.agent_runtime_state];
        }
    }

    function redraw() {
        call("syncAgentToggle");
        call("renderModelPickers");
        call("refreshMachineStatus", A.currentView === "machine", true);
        if (serverReady()) { call("wakeRailCpu"); }
        var panel = document.getElementById("gbSetPanel");
        if (A.currentView === "settings" && panel && panel.dataset.section === "model") { call("openSettings", "model"); }
    }

    /** Reads /api/product again and draws what depends on it. With
     *  `onlyOnChange`, it draws only when the server's answer changed, so a
     *  repeated read does not redraw a Settings form someone is filling in. */
    A.refreshAgentRuntime = function (onlyOnChange) {
        var before = serverReady();
        return Promise.resolve(call("loadProduct")).then(function () {
            noteServerState();
            var ready = serverReady();
            if (!onlyOnChange || ready !== before) { redraw(); }
            return ready;
        });
    };

    /** Reads until the server agrees with `wantReady` (about 40 s at most). */
    A.awaitAgentRuntime = function (wantReady) {
        if (waiting && waiting.want === wantReady) { return waiting.done; }
        var job = { want: wantReady };
        waiting = job;
        job.done = new Promise(function (resolve) {
            var left = TRIES;
            function step() {
                if (waiting !== job) { resolve(null); return; }
                A.refreshAgentRuntime(left < TRIES).then(function (ready) {
                    if (ready === wantReady || --left <= 0) {
                        waiting = null;
                        A.agentRestartNeeded = !!wantReady && ready !== true && A.agentRuntimeState === "ready";
                        resolve(ready === wantReady);
                        return;
                    }
                    setTimeout(step, EVERY_MS);
                });
            }
            step();
        });
        return job.done;
    };

    /* ---- the restart notice in Settings > Modo Agente ---- */

    A.artRestartNotice = function () {
        if (!A.agentRestartNeeded) { return ""; }
        var shell = !!bridge();
        return '<div class="gb-art-restart" role="status"><p class="gb-set-desc gb-art-note gb-art-strong" data-role="restart-text">' +
            esc(shell ? tr("Para terminar, reinicie o General Bots Lite.", "To finish, restart General Bots Lite.")
                      : tr("Feche e abra o General Bots Lite.", "Close and open General Bots Lite.")) + '</p>' +
            (shell ? '<button type="button" class="gb-set-btn-sm gb-set-btn-accent" id="gbArtRestart">' +
                esc(tr("Reiniciar agora", "Restart now")) + '</button>' : '') + '</div>';
    };

    A.bindArtRestart = function (panel) {
        var btn = panel.querySelector("#gbArtRestart");
        if (!btn) { return; }
        btn.addEventListener("click", function () {
            btn.disabled = true;
            Promise.resolve().then(function () { return bridge().invoke("restart_app"); }).catch(function () {
                var text = panel.querySelector('[data-role="restart-text"]');
                if (text) { text.textContent = tr("Feche e abra o General Bots Lite.", "Close and open General Bots Lite."); }
                btn.remove();
            });
        });
    };

    /* The page's first read of /api/product also sets the runtime state. */
    var load = A.loadProduct;
    if (typeof load === "function") {
        A.loadProduct = function () {
            return load.apply(A, arguments).then(function (data) { noteServerState(); return data; });
        };
    }
})();
