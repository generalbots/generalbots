"use strict";

/*
 * #3674 — thin Learn adapter over the shared suite state renderer.
 * Learn keeps its own copy keys and retry callbacks while js/gb-states.js
 * owns the markup, roles and skeleton shapes. The legacy markup stays as a
 * fallback so a missing renderer never leaves a blank panel.
 */
(function (global) {
    function label(key, fallback) {
        return typeof global.gbT === "function" ? global.gbT(key, fallback) : fallback;
    }

    function escapeHtml(value) {
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function reset(host) {
        if (host) host.innerHTML = "";
    }

    function loading(host, shape) {
        if (!host) return null;
        reset(host);
        if (global.gbStates) return global.gbStates.skeleton(host, shape || "cards");
        host.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><p>' +
            escapeHtml(label("gb-state-loading", "Loading…")) + "</p></div>";
        return null;
    }

    function empty(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates) return global.gbStates.empty(host, options);
        host.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><h3>' +
            escapeHtml(label(options.titleKey, options.titleFallback)) + "</h3></div>";
        return null;
    }

    function filtered(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates && typeof global.gbStates.filtered === "function") {
            return global.gbStates.filtered(host, options);
        }
        host.innerHTML = '<div class="learn-app-empty" role="status" aria-live="polite"><h3>' +
            escapeHtml(label(options.titleKey || "gb-state-filtered-title",
                options.titleFallback || "No matching results")) + "</h3></div>";
        return null;
    }

    function error(host, retry, shape, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        options.shape = shape || "cards";
        options.retry = retry;
        if (global.gbStates) return global.gbStates.error(host, options);
        host.innerHTML = '<div class="learn-app-empty" role="alert" aria-live="assertive"><h3>' +
            escapeHtml(label(options.errorTitleKey || "gb-state-error-title",
                options.errorTitleFallback || "Could not load this content")) + "</h3></div>";
        return null;
    }

    function denied(host, retry, shape, status) {
        return error(host, retry, shape, {
            errorTitleKey: "learn-app-unavailable",
            errorTitleFallback: "Learn content unavailable",
            errorDescKey: status === 401 ? "error-http-401" : "error-permission-denied",
            errorDescFallback: status === 401 ? "Authentication required. Please log in."
                : "You do not have permission to perform this action.",
        });
    }

    global.GBLearnStates = { loading: loading, empty: empty, filtered: filtered, error: error, denied: denied, reset: reset };
})(typeof window !== "undefined" ? window : this);
