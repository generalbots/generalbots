if (typeof htmx === 'undefined') {
    var s = document.createElement('script');
    s.src = '/suite/js/vendor/htmx.min.js';
    document.body.appendChild(s);
}
(function (window, document) {
    if (window.__GB_DOCS_HTMX_CSRF__) return;
    window.__GB_DOCS_HTMX_CSRF__ = true;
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
        return best ? decodeURIComponent(best) : null;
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
