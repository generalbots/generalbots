"use strict";

/* #4766 — the standalone Plugins page loads HTMX directly; add the same
 * same-origin CSRF header the suite shell sends so reload/toggle/remove are
 * not rejected with 403 before their handlers run. */
(function (window, document) {
    if (window.__GB_PLUGINS_HTMX_CSRF__) return;
    window.__GB_PLUGINS_HTMX_CSRF__ = true;

    function cookieCsrf() {
        var best = null, bestIssued = -1, parts;
        try { parts = document.cookie.split(';'); } catch (error) { return null; }
        for (var i = 0; i < parts.length; i += 1) {
            var item = parts[i].trim();
            if (item.indexOf('csrf_token=') !== 0) continue;
            var value = item.substring('csrf_token='.length);
            var issued = parseInt(value.split('.')[1], 10);
            if (!Number.isFinite(issued)) issued = 0;
            if (issued >= bestIssued) { bestIssued = issued; best = value; }
        }
        return best ? decodeURIComponent(best) : null;
    }

    function csrfToken() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === 'function') {
                var live = window.GBSecurity.getCsrfToken();
                if (live) return live;
            }
        } catch (error) { /* fall back to the readable cookie */ }
        return cookieCsrf();
    }

    function csrfHeaders(headers) {
        var out = {};
        var source = headers || {};
        Object.keys(source).forEach(function (name) { out[name] = source[name]; });
        var present = Object.keys(out).some(function (name) {
            return name.toLowerCase() === 'x-csrf-token';
        });
        if (!present) {
            var token = csrfToken();
            if (token) out['X-CSRF-Token'] = token;
        }
        return out;
    }

    document.addEventListener('htmx:configRequest', function (event) {
        try {
            var detail = event.detail;
            if (!detail || typeof detail.path !== 'string' || !detail.path) return;
            var url = new URL(detail.path, document.baseURI || window.location.href);
            if (url.origin !== window.location.origin) return;
            detail.headers = csrfHeaders(detail.headers || {});
        } catch (error) { /* the request still reaches the server unmodified */ }
    });

    window.GBPluginTransport = { csrfToken: csrfToken, csrfHeaders: csrfHeaders };
})(window, document);
