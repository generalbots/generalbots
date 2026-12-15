"use strict";

/*
 * #3674 — thin Anti-Fraud adapter over the shared suite state renderer.
 * The review queue and the four tables keep their own copy keys and retry
 * callbacks while js/gb-states.js owns markup, roles and skeleton shapes.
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
        host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><span>' +
            escapeHtml(label("gb-state-loading", "Loading…")) + "</span></div>";
        return null;
    }

    function empty(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates) return global.gbStates.empty(host, options);
        host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><span>' +
            escapeHtml(label(options.titleKey, options.titleFallback)) + "</span></div>";
        return null;
    }

    function filtered(host, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        if (global.gbStates && typeof global.gbStates.filtered === "function") {
            return global.gbStates.filtered(host, options);
        }
        host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><span>' +
            escapeHtml(label(options.titleKey || "gb-state-filtered-title",
                options.titleFallback || "No matching results")) + "</span></div>";
        return null;
    }

    function error(host, retry, shape, spec) {
        if (!host) return null;
        var options = spec || {};
        reset(host);
        options.shape = shape || "list";
        options.retry = retry;
        if (global.gbStates) return global.gbStates.error(host, options);
        host.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><span>' +
            escapeHtml(label(options.errorTitleKey || "gb-state-error-title",
                options.errorTitleFallback || "Could not load this content")) + "</span></div>";
        return null;
    }

    function denied(host, retry, shape) {
        return error(host, retry, shape, {
            errorTitleKey: "fraud-access-denied",
            errorTitleFallback: "You do not have permission to view this fraud data.",
            errorDescKey: "fraud-access-denied-desc",
            errorDescFallback: "Ask an administrator for fraud access, then try again.",
        });
    }

    global.GBFraudStates = { loading: loading, empty: empty, filtered: filtered, error: error, denied: denied, reset: reset };
})(typeof window !== "undefined" ? window : this);
