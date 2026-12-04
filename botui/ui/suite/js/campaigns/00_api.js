"use strict";

// Suite auth token resolution (same order as the shared modules):
// window.getGBAccessToken() first, then the storage keys the suite
// login/SSO flows write, legacy gb_token last.
function campaignsAccessToken() {
    try {
        if (typeof window.getGBAccessToken === 'function') {
            var sessionToken = window.getGBAccessToken();
            if (sessionToken) return sessionToken;
        }
    } catch (err) {
        console.error('campaignsAccessToken:', err);
    }
    var keys = ['gb-access-token', 'gb-ws-token', 'token', 'id_token', 'gb_token'];
    var stores = [window.localStorage, window.sessionStorage];
    for (var s = 0; s < stores.length; s++) {
        for (var k = 0; k < keys.length; k++) {
            var value = stores[s].getItem(keys[k]);
            if (value) return value;
        }
    }
    return '';
}

window.campaignsAccessToken = campaignsAccessToken;

function apiFetch(path, opts) {
    // The suite's shared auth helper is the canonical source of the bearer
    // header (it resolves the runtime accessor, both storage areas and the
    // management token). The local accessor stays as the standalone fallback.
    var headers = { 'Content-Type': 'application/json' };
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === 'function') {
        headers = window.GBShared.auth.headers(headers);
    } else {
        var token = campaignsAccessToken();
        if (token) headers['Authorization'] = 'Bearer ' + token;
    }
    var init = Object.assign({ credentials: 'include' }, opts || {});
    init.headers = Object.assign(headers, init.headers || {});
    return fetch(path, init).then(function (res) {
        if (!res.ok) throw new Error('API error: ' + res.status);
        return res.status === 204 ? null : res.json();
    });
}

// #3186 — htmx injects the fragment's external scripts asynchronously, so the
// inline bootstrap in campaigns.html can run before this file has executed.
// The helper must therefore be published on `window`, which also settles the
// contract the Campaigns-adjacent apps were told to reuse (#3100, #3095), and
// `campaignsApi()` in the fragment waits for it instead of throwing.
window.apiFetch = apiFetch;