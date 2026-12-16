"use strict";

/*
 * #3674 — thin Retail adapter over the shared suite state renderer.
 * Retail keeps its own text keys and retry callbacks while js/gb-states.js
 * owns the markup, roles and skeleton shapes.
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
        if (global.gbStates) return global.gbStates.skeleton(host, shape || "list");
        host.innerHTML = '<div class="retail-empty" role="status" aria-live="polite">' +
            escapeHtml(label("xrm-loading", "Loading…")) + "</div>";
        return null;
    }

    function empty(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates) return global.gbStates.empty(host, options);
        host.innerHTML = '<div class="retail-empty" role="status" aria-live="polite">' +
            escapeHtml(label(options.titleKey, options.titleFallback)) + "</div>";
        return null;
    }

    function filtered(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates && typeof global.gbStates.filtered === "function") {
            return global.gbStates.filtered(host, options);
        }
        host.innerHTML = '<div class="retail-empty" role="status" aria-live="polite">' +
            escapeHtml(label(options.titleKey || "gb-state-filtered-title", options.titleFallback || "No matching results")) + "</div>";
        return null;
    }

    function error(host, retry, shape, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        options.shape = shape || "list";
        options.retry = retry;
        if (global.gbStates) return global.gbStates.error(host, options);
        host.innerHTML = '<div class="retail-empty" role="alert" aria-live="assertive">' +
            escapeHtml(label(options.errorTitleKey || "gb-state-error-title",
                options.errorTitleFallback || "Could not load this content")) + "</div>";
        return null;
    }

    function denied(host, retry, shape) {
        return error(host, retry, shape, {
            errorTitleKey: "retail-branches-denied",
            errorTitleFallback: "Branch access was denied. The filter stays empty instead of showing every branch.",
            errorDescKey: "retail-branches-unavailable",
            errorDescFallback: "Branches are unavailable right now. No branch options are shown.",
        });
    }

    global.GBRetailStates = { loading: loading, empty: empty, filtered: filtered, error: error, denied: denied, reset: reset };
})(typeof window !== "undefined" ? window : this);
