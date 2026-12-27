/* Terminal transport auth: cookie-session friendly headers, CSRF retry and
 * honest runtime availability messages shared by every terminal module. */
(function (window) {
    "use strict";
    if (window.GBTerminalAuth) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function readCookie(name) {
        try {
            var cookies = String(document.cookie || "").split(";");
            for (var i = 0; i < cookies.length; i++) {
                var item = cookies[i].trim();
                if (item.indexOf(name + "=") !== 0) continue;
                var value = item.substring(name.length + 1);
                try { return decodeURIComponent(value); } catch (e) { return value; }
            }
        } catch (e) { return ""; }
        return "";
    }

    function csrfToken() {
        try {
            var security = window.GBSecurity;
            if (security && typeof security.getCsrfToken === "function") {
                var token = security.getCsrfToken();
                if (token) return token;
            }
        } catch (e) { /* fall through to the readable double-submit cookie */ }
        return readCookie("csrf_token");
    }

    function hasHeader(headers, name) {
        var lower = String(name).toLowerCase();
        return Object.keys(headers).some(function (key) { return key.toLowerCase() === lower; });
    }

    function setHeader(headers, name, value) {
        var lower = String(name).toLowerCase();
        Object.keys(headers).forEach(function (key) {
            if (key.toLowerCase() === lower && key !== name) delete headers[key];
        });
        headers[name] = value;
    }

    function headers(json, existing) {
        var base = {};
        Object.keys(existing || {}).forEach(function (key) { base[key] = existing[key]; });
        try {
            var security = window.GBSecurity;
            if (security && typeof security.buildAuthHeaders === "function") {
                var built = security.buildAuthHeaders(base);
                Object.keys(built || {}).forEach(function (key) { base[key] = built[key]; });
            }
        } catch (e) { /* cookie-only session still sends the readable CSRF token */ }
        if (json && !hasHeader(base, "Content-Type")) setHeader(base, "Content-Type", "application/json");
        var csrf = csrfToken();
        if (csrf && !hasHeader(base, "X-CSRF-Token")) setHeader(base, "X-CSRF-Token", csrf);
        return base;
    }

    function refreshCsrf() {
        // Any authenticated GET passes through the CSRF cookie injector. A
        // missing/expired cookie is therefore repaired before retrying the POST.
        return fetch("/api/auth", {
            method: "GET",
            credentials: "same-origin",
            cache: "no-store"
        }).catch(function () { return null; });
    }

    function request(path, init, body) {
        var options = Object.assign({ credentials: "same-origin" }, init || {});
        var json = body !== undefined;
        options.headers = headers(json, options.headers);
        if (json) options.body = typeof body === "string" ? body : JSON.stringify(body);
        var method = String(options.method || "GET").toUpperCase();
        var send = typeof fetch === "function" ? fetch.bind(window) : null;
        if (!send) return Promise.reject(new Error("fetch unavailable"));
        return send(path, options).then(function (response) {
            if (method === "GET" || method === "HEAD" || response.status !== 403) return response;
            var reader = typeof response.clone === "function" ? response.clone() : response;
            return reader.json().catch(function () { return {}; }).then(function (payload) {
                if (!payload || payload.error !== "csrf_validation_failed") return response;
                return refreshCsrf().then(function () {
                    var retry = Object.assign({}, options, { headers: headers(json, options.headers) });
                    return send(path, retry);
                });
            });
        });
    }

    function getJson(path) {
        return request(path, { method: "GET" }).then(function (response) {
            return response.json().catch(function () { return {}; }).then(function (data) {
                return { ok: response.ok, status: response.status, data: data || {} };
            });
        });
    }

    function postJson(path, body) {
        return request(path, { method: "POST" }, body === undefined ? {} : body);
    }

    function runtimeMessage(status) {
        var cfg = window.productConfig || {};
        if (cfg.terminal_available === false) {
            return t("terminal-error-desktop-build", "Terminal requires the agent VM, which is not available in this desktop build.");
        }
        var reason = cfg.agent_backend_unavailable ||
            (status && (status.agent_backend_unavailable || status.reason));
        if (reason) {
            return t("terminal-runtime-unavailable", "Agent runtime unavailable: {reason}", { reason: reason });
        }
        var state = cfg.agent_runtime_state || (status && status.runtime_state);
        if (status && status.runtime_available === false) {
            return t("terminal-runtime-unavailable-generic", "Agent runtime unavailable on this host. Install Incus (DEPENDENCIES.sh) and reopen the terminal.");
        }
        if (state && state !== "ready" && state !== "unsupported") {
            return t("terminal-runtime-unavailable-generic", "Agent runtime unavailable on this host. Install Incus (DEPENDENCIES.sh) and reopen the terminal.");
        }
        return "";
    }

    window.GBTerminalAuth = {
        t: t,
        readCookie: readCookie,
        csrfToken: csrfToken,
        headers: headers,
        request: request,
        getJson: getJson,
        postJson: postJson,
        refreshCsrf: refreshCsrf,
        runtimeMessage: runtimeMessage
    };
})(window);
