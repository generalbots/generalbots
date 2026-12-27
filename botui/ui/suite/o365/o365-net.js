"use strict";
/*
 * Shared transport and translation helpers for the o365 app.
 *
 * The suite fetch interceptor is not installed on every standalone route, so
 * state-changing requests add the same-origin CSRF token explicitly. The
 * translation helper also fills `{ $name }` placeholders itself so a missing
 * catalog entry can never leave raw Fluent syntax on screen.
 */
(function (global) {
    function escapeHtml(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    function interpolate(text, params) {
        var out = String(text == null ? "" : text);
        if (!params || typeof params !== "object") return out;
        Object.keys(params).forEach(function (name) {
            var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
            var value = params[name] == null ? "" : String(params[name]);
            out = out.replace(
                new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"),
                function () { return value; }
            );
        });
        return out;
    }

    function t(key, fallback, params) {
        var value = null;
        if (typeof global.gbT === "function") {
            value = global.gbT(key, fallback, params || {});
        }
        if (value == null || value === key) value = fallback == null ? key : fallback;
        return interpolate(value, params);
    }

    function decode(value) {
        try { return decodeURIComponent(value); } catch (_) { return value; }
    }

    function csrfToken() {
        try {
            if (global.GBSecurity && typeof global.GBSecurity.getCsrfToken === "function") {
                var fromSecurity = global.GBSecurity.getCsrfToken();
                if (fromSecurity) return decode(String(fromSecurity));
            }
        } catch (_) { /* fall back to the readable cookie */ }
        var best = "";
        var bestIssued = -1;
        try {
            String(document.cookie || "").split(";").forEach(function (part) {
                var item = part.trim();
                if (item.indexOf("csrf_token=") !== 0) return;
                var value = item.substring("csrf_token=".length);
                var issued = parseInt(value.split(".")[1], 10);
                if (!isFinite(issued)) issued = 0;
                if (issued >= bestIssued) {
                    bestIssued = issued;
                    best = value;
                }
            });
        } catch (_) { return ""; }
        return best ? decode(best) : "";
    }

    function authToken() {
        try {
            if (global.GBSecurity && typeof global.GBSecurity.getToken === "function") {
                var token = global.GBSecurity.getToken();
                if (token) return token;
            }
            if (global.GBSession && typeof global.GBSession.token === "function") {
                var sessionToken = global.GBSession.token();
                if (sessionToken) return sessionToken;
            }
            if (global.GBAppKit && typeof global.GBAppKit.getAuthToken === "function") {
                return global.GBAppKit.getAuthToken();
            }
        } catch (_) { /* unauthenticated */ }
        return null;
    }

    function hasHeader(headers, name) {
        var lower = String(name).toLowerCase();
        return Object.keys(headers).some(function (key) {
            return key.toLowerCase() === lower;
        });
    }

    function buildHeaders(options, method) {
        var headers = Object.assign({ Accept: "application/json" }, (options && options.headers) || {});
        if (!hasHeader(headers, "authorization")) {
            var token = authToken();
            if (token) headers.Authorization = "Bearer " + token;
        }
        if (!hasHeader(headers, "x-session-id")) {
            try {
                var sessionId = global.GBSecurity && typeof global.GBSecurity.getSessionId === "function"
                    ? global.GBSecurity.getSessionId() : null;
                if (sessionId) headers["X-Session-ID"] = sessionId;
            } catch (_) { /* optional */ }
        }
        if (method !== "GET" && method !== "HEAD" && !hasHeader(headers, "x-csrf-token")) {
            var csrf = csrfToken();
            if (csrf) headers["X-CSRF-Token"] = csrf;
        }
        if (options && options.body && !hasHeader(headers, "content-type")
            && typeof options.body === "string") {
            headers["Content-Type"] = "application/json";
        }
        return headers;
    }

    function serverMessage(data, text) {
        if (data && typeof data === "object") {
            var value = data.error || data.message || data.detail || data.reason;
            if (value) return String(value).slice(0, 300);
        }
        if (typeof data === "string") return data.trim().slice(0, 300);
        if (typeof text === "string") return text.trim().slice(0, 300);
        return "";
    }

    function request(url, options) {
        var opts = Object.assign({}, options || {});
        var method = String(opts.method || "GET").toUpperCase();
        opts.method = method;
        opts.headers = buildHeaders(options, method);
        opts.credentials = opts.credentials || "same-origin";
        opts.mode = opts.mode || "same-origin";
        return fetch(url, opts).then(function (response) {
            return response.text().then(function (text) {
                var data = null;
                if (text) {
                    try { data = JSON.parse(text); } catch (_) { data = text; }
                }
                return {
                    ok: response.ok,
                    status: response.status,
                    data: response.ok ? data : null,
                    body: response.ok ? null : data,
                    message: response.ok ? "" : serverMessage(data, text),
                    error: response.ok ? "" : "HTTP " + response.status
                };
            });
        }).catch(function (error) {
            return {
                ok: false,
                status: 0,
                data: null,
                body: null,
                message: "",
                error: error && error.message ? String(error.message) : String(error)
            };
        });
    }

    global.O365Net = {
        escapeHtml: escapeHtml,
        interpolate: interpolate,
        t: t,
        csrfToken: csrfToken,
        request: request
    };
})(window);
