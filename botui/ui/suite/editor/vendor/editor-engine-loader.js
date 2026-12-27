"use strict";
/* Loads the local editor engine pieces in order and exposes a shared waiter
 * API so Editor and Vibe dialogs never inject duplicate scripts. */
(function (window, document) {
    if (window.gbLoadEditorEngine) return;
    var BASE = "/suite/editor/vendor/";
    var FILES = ["editor-engine-highlight.js", "editor-engine-model.js", "editor-engine.js"];
    var loader = window.__gbEditorEngineLoader || (window.__gbEditorEngineLoader = {
        state: "loading",
        waiters: []
    });

    function notify(ok) {
        loader.state = ok ? "ready" : "failed";
        var waiters = loader.waiters.splice(0);
        waiters.forEach(function (cb) {
            if (typeof cb !== "function") return;
            try { cb(ok); }
            catch (err) {
                if (window.gbLogError) window.gbLogError(err, "editor engine ready");
                else if (window.console && console.error) console.error(err);
            }
        });
    }

    window.gbLoadEditorEngine = function (cb) {
        if (window.GBEditorEngine) {
            if (typeof cb === "function") cb(true);
            return;
        }
        if (loader.state === "failed") {
            if (typeof cb === "function") cb(false);
            return;
        }
        if (typeof cb === "function") loader.waiters.push(cb);
        if (loader.state === "ready") notify(true);
    };

    function loadFile(index) {
        if (index >= FILES.length) {
            notify(!!window.GBEditorEngine);
            return;
        }
        var script = document.createElement("script");
        script.src = BASE + FILES[index];
        script.onload = function () { loadFile(index + 1); };
        script.onerror = function () { notify(false); };
        (document.head || document.documentElement).appendChild(script);
    }

    if (window.GBEditorEngine) {
        loader.state = "ready";
        notify(true);
        return;
    }
    if (loader.state === "loading") loadFile(0);
})(window, document);
