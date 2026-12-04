
    (function () {
        if (window.top !== window.self) return;  
        var files = [];
        if (!window.htmx) files.push("/suite/js/vendor/htmx.min.js");
        if (!window.GBSecurity) {
            files.push(
                "/suite/js/security-bootstrap/01_tokens.js?v=7",
                "/suite/js/security-bootstrap/02_interceptors.js?v=7",
                "/suite/js/security-bootstrap/99_init.js?v=7"
            );
        }
        if (!window.GBToasts) files.push("/suite/js/gb-toasts.js?v=3");
        if (!window.__GB_HTMX_ERRORS_INSTALLED__) files.push("/suite/js/base/03_htmx_errors.js?v=3");
        (function loadNext(index) {
            if (index >= files.length) return;
            var script = document.createElement("script");
            script.src = files[index];
            script.onload = function () { loadNext(index + 1); };
            script.onerror = function () {
                console.error("settings: failed to load " + files[index]);
                loadNext(index + 1);
            };
            document.head.appendChild(script);
        })(0);
    })();
