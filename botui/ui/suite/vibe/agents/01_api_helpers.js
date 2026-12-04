
"use strict";

function authHeaders(extra) {
    if (window.GBShared && window.GBShared.auth) return window.GBShared.auth.headers(extra, { legacy: true });
    var headers = Object.assign({}, extra || {});
    var token =
        (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) ||
        localStorage.getItem("token") ||
        localStorage.getItem("id_token") ||
        localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        "";
    if (token) headers["Authorization"] = "Bearer " + token;
    return headers;
}

function vibeApi(path, options) {
    options = options || {};
    options.headers = authHeaders(options.headers || {});
    if (options.body && typeof options.body !== "string") {
        options.headers["Content-Type"] = "application/json";
        options.body = JSON.stringify(options.body);
    }
    return fetch(path, options).then(function (r) {
        return r.json().catch(function () {
            return { success: false, error: "HTTP " + r.status };
        });
    });
}

function esc(s) {
    var d = document.createElement("div");
    d.textContent = s == null ? "" : String(s);
    return d.innerHTML;
}
