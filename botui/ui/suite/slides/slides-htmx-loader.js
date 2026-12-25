
if (typeof htmx === 'undefined') {
    var s = document.createElement('script');
    s.src = '/suite/js/vendor/htmx.min.js';
    document.body.appendChild(s);
}
// #3055 — direct Slides navigation skips desktop.html, and even with the
// standalone security bootstrap loaded, htmx may arrive after GBSecurity.init
// ran (so its configRequest interceptor was skipped). Read the live
// double-submit token on every request so title blur/rename POST
// /api/slides/save carries X-CSRF-Token instead of answering 403.
(function (window, document) {
    if (window.__GB_SLIDES_HTMX_CSRF__) return;
    window.__GB_SLIDES_HTMX_CSRF__ = true;
    function cookieCsrf() {
        var best = null, bestIssued = -1, parts;
        try { parts = document.cookie.split(';'); } catch (error) { return null; }
        for (var i = 0; i < parts.length; i++) {
            var item = parts[i].trim();
            if (item.indexOf('csrf_token=') !== 0) continue;
            var value = item.substring('csrf_token='.length);
            var issued = parseInt(value.split('.')[1], 10);
            if (!Number.isFinite(issued)) issued = 0;
            if (issued >= bestIssued) { bestIssued = issued; best = value; }
        }
        if (!best) return null;
        try { return decodeURIComponent(best); } catch (error) { return best; }
    }
    function csrfToken() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === 'function') {
                var fromSecurity = window.GBSecurity.getCsrfToken();
                if (fromSecurity) return fromSecurity;
            }
        } catch (error) { /* fall back to the readable cookie */ }
        return cookieCsrf();
    }
    document.addEventListener('htmx:configRequest', function (event) {
        try {
            var detail = event.detail;
            if (!detail || typeof detail.path !== 'string' || !detail.path) return;
            var url = new URL(detail.path, document.baseURI || window.location.href);
            if (url.origin !== window.location.origin) return;
            detail.headers = detail.headers || {};
            var present = Object.keys(detail.headers).some(function (name) {
                return name.toLowerCase() === 'x-csrf-token';
            });
            if (present) return;
            var token = csrfToken();
            if (token) detail.headers['X-CSRF-Token'] = token;
        } catch (error) { /* the request still reaches the server unmodified */ }
    });
})(window, document);
// #4628 — late fragment swaps must never insert into a detached target.
if (typeof document !== 'undefined' && !window.__gbSlidesHtmxTargetGuard) {
    window.__gbSlidesHtmxTargetGuard = true;
    document.addEventListener('htmx:beforeSwap', function (event) {
        var detail = event.detail || {};
        var target = detail.target;
        var live = !!target && (typeof target.isConnected === 'boolean'
            ? target.isConnected
            : !!(document.body && document.body.contains(target)));
        if (!live) detail.shouldSwap = false;
    });
}
