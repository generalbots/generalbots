(function () {
    "use strict";

    var EXTENSION_NAME = "json-enc";
    var RETRY_MS = 25;
    var MAX_RETRIES = 400; // ~10s, then give up silently
    var retries = 0;

    function extensionDefinition() {
        return {
            onEvent: function (name, evt) {
                if (name === "htmx:configRequest") {
                    evt.detail.headers['Content-Type'] = "application/json";
                }
            },

            encodeParameters: function (xhr, parameters, elt) {
                xhr.overrideMimeType('text/json');
                return (JSON.stringify(parameters));
            }
        };
    }

    // Registers only when htmx is actually available. Some pages (e.g. the
    // sheet window) inject htmx.min.js dynamically after this script runs, so
    // referencing a bare `htmx` here would throw ReferenceError.
    function register(candidate) {
        if (window.__gbJsonEncRegistered) return true;
        if (!candidate || typeof candidate.defineExtension !== "function") return false;
        candidate.defineExtension(EXTENSION_NAME, extensionDefinition());
        window.__gbJsonEncRegistered = true;
        return true;
    }

    if (register(window.htmx)) return;

    function poll() {
        if (register(window.htmx)) return;
        if (++retries >= MAX_RETRIES) return;
        setTimeout(poll, RETRY_MS);
    }

    if (typeof window.addEventListener === "function") {
        window.addEventListener("load", function () { register(window.htmx); });
    }
    if (typeof document !== "undefined" && document.addEventListener) {
        document.addEventListener("DOMContentLoaded", function () { register(window.htmx); });
        document.addEventListener("gb:htmx-ready", function () { register(window.htmx); });
    }
    setTimeout(poll, 0);
})();
