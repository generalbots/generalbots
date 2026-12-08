"use strict";

window.GBAssistant = window.GBAssistant || {};

(function () {
    var A = window.GBAssistant;

    A.ws = null;
    A.wsConnected = false;
    A.reconnectAttempts = 0;
    A.reconnectTimer = null;

    A.userId = null;
    A.sessionId = null;
    A.botName = "default";
    A.botId = null;
    A.userName = null;
    A.userEmail = null;

    A.productConfig = null;
    A.compiledFeatures = [];
    A.apps = [];

    A.currentSessionId = null;
    A.sessions = [];
    A.isStreaming = false;
    A.streamingContent = "";
    A.streamingReasoning = "";
    A.streamingEl = null;
    A.lastCompletedContent = "";
    A.lastCompletedTime = 0;
    A.pendingFiles = [];

    A.tiers = [];
    A.defaultModel = null;
    A.selectedModel = null;
    A.destination = null;

    A.suggestions = [];

    A.agentEnabled = false;

    A.currentView = "chat";
    A.sidebarCollapsed = false;

    A.locale = "pt-BR";

    A.fmtBytes = function (bytes) {
        var n = Number(bytes);
        if (bytes == null || bytes === "" || !isFinite(n) || n < 0) { return ""; }
        if (n < 1024) { return Math.round(n) + " B"; }
        var units = ["KB", "MB", "GB", "TB"], v = n / 1024, i = 0;
        while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
        var digits = i === 0 ? 0 : 1;
        var opts = { minimumFractionDigits: digits, maximumFractionDigits: digits };
        var text = typeof window.gbFormatNumber === "function"
            ? window.gbFormatNumber(v, opts, A.locale || undefined) : v.toFixed(digits);
        return text + " " + units[i];
    };

    /* The shell reads the same catalogue as the suite: GET /api/i18n/{locale}
       (botlib/locales/*.ftl). The bundled catalogs (assistant/i18n/*.js) stay
       first, so the shell works offline; the server catalogue covers the
       locales the shell ships no file for (de, es, fr, ja, ko, zh-CN) and keeps
       a shared key worded exactly like the suite (issue #3293). */
    A.catalogDicts = {};
    A.catalogRequests = {};
    A.catalogLookup = {};

    /* A language subtag finds its regional catalog ("pt-PT" → "pt-BR",
       "en-GB" → "en"); a locale with no bundled catalog keeps its own code so
       dates and numbers stay regional — a selection is never silently replaced
       by another language. */
    A.catalogLocale = function (code) {
        var dicts = window.GBAssistantLocales || {};
        var value = String(code || "");
        if (dicts[value]) { return value; }
        var lang = value.split("-")[0];
        var codes = Object.keys(dicts);
        for (var i = 0; i < codes.length; i++) {
            if (codes[i].split("-")[0] === lang) { return codes[i]; }
        }
        return "";
    };

    A.initLocale = function () {
        var stored = null;
        try { stored = localStorage.getItem("gb-locale"); } catch (e) {   }
        if (!stored) {
            try { stored = localStorage.getItem("gb-language"); } catch (e) {   }
        }
        if (stored) {
            A.locale = stored;
        } else {
            var nav = (navigator.language || navigator.userLanguage || "pt-BR");
            A.locale = nav.toLowerCase().startsWith("pt") ? "pt-BR" : nav;
        }
        var catalog = A.catalogLocale(A.locale);
        if (catalog) { A.locale = catalog; }
    };

    /* Same resolution order as the suite (suite/js/i18n.js: t → tOr): active
       locale → English → the minimal map → the caller's English fallback → the
       key itself. Placeholders are filled from `params` with the suite's
       `{ $name }` / `{name}` forms. */
    var MINIMAL = {
        "label-loading": "Loading...",
        "status-error": "Error",
        "action-retry": "Retry"
    };

    function bundledDict(code) {
        var dicts = window.GBAssistantLocales || {};
        var catalog = A.catalogLocale(code);
        if (catalog && dicts[catalog]) { return dicts[catalog]; }
        var lang = String(code || "").split("-")[0];
        return dicts[lang] || {};
    }

    A.serverDict = function (code) {
        var dicts = A.catalogDicts || {};
        var value = String(code || "");
        if (A.catalogLookup[value]) { return A.catalogLookup[value]; }
        var found = dicts[value] || {};
        if (!dicts[value]) {
            var lang = value.split("-")[0];
            var codes = Object.keys(dicts);
            for (var i = 0; i < codes.length; i++) {
                if (codes[i].split("-")[0] === lang) { found = dicts[codes[i]]; break; }
            }
        }
        A.catalogLookup[value] = found;
        return found;
    };

    /* One request per locale per page load; a failure (offline sidecar) keeps
       the bundled catalogs and never blocks the boot. */
    A.loadCatalog = function (code) {
        var value = String(code || "");
        if (!value) { return Promise.resolve({}); }
        if (A.catalogDicts[value]) { return Promise.resolve(A.catalogDicts[value]); }
        if (A.catalogRequests[value]) { return A.catalogRequests[value]; }
        var path = "/api/i18n/" + encodeURIComponent(value);
        var request = Promise.resolve(
            typeof A.apiFetch === "function" ? A.apiFetch(path) : fetch(A.origin + path)
        ).then(function (response) {
            return response && response.ok ? response.json() : null;
        }).then(function (payload) {
            var translations = payload && payload.translations ? payload.translations : {};
            A.catalogDicts[value] = translations;
            A.catalogLookup = {};
            return translations;
        }).catch(function () {
            A.catalogDicts[value] = {};
            A.catalogLookup = {};
            return {};
        });
        A.catalogRequests[value] = request;
        return request;
    };

    A.fill = function (text, params) {
        if (typeof text !== "string" || !params || typeof params !== "object") { return text; }
        return text.replace(/\{\s*\$?([\w.-]+)\s*\}/g, function (token, name) {
            return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
        });
    };

    A.t = function (key, fallback, params) {
        var value = bundledDict(A.locale)[key];
        if (value === undefined) { value = A.serverDict(A.locale)[key]; }
        if (value === undefined) { value = bundledDict("en")[key]; }
        if (value === undefined) { value = A.serverDict("en")[key]; }
        if (value === undefined) { value = MINIMAL[key]; }
        if (value === undefined) {
            value = (fallback === undefined || fallback === null) ? key : fallback;
        }
        return A.fill(value, params);
    };

    if (typeof window.gbT !== "function") {
        window.gbT = function (key, fallback, params) { return A.t(key, fallback, params); };
    }


    A.getToken = function () {
        if (window.GBSecurity && window.GBSecurity.getToken) {
            return window.GBSecurity.getToken();
        }
        try {
            return (
                localStorage.getItem("gb-access-token") ||
                localStorage.getItem("management_token") ||
                sessionStorage.getItem("gb-access-token") ||
                null
            );
        } catch (e) {
            return null;
        }
    };

    A.origin = window.__GB_SERVER_ORIGIN__ || "";

    A.announce = function (text) {
        var el = document.getElementById("gbSrLive");
        if (el) {
            el.textContent = "";
            setTimeout(function () { el.textContent = text; }, 60);
        }
    };

    A.loginUrl = function () {
        return window.GB_LOGIN_URL || A.origin + "/suite/login.html";
    };

    A.goToLogin = function (redirect) {
        var url = A.loginUrl();
        if (redirect) {
            url += (url.indexOf("?") >= 0 ? "&" : "?") +
                   "redirect=" + encodeURIComponent(redirect);
        }
        window.location.href = url;
    };

    A.signOut = function () {
        try { sessionStorage.setItem("gb-signed-out", "true"); } catch (e) {   }
        try {
            fetch(A.origin + "/api/auth/logout", {
                method: "POST",
                headers: { "Authorization": "Bearer " + (A.getToken() || "") }
            }).catch(function () {   });
        } catch (e) {   }
        var keys = [
            "gb-access-token", "management_token", "management_email",
            "management_name", "management_is_admin", "gb_selected_bot",
            "gb-user-data"
        ];
        for (var i = 0; i < keys.length; i++) {
            try { localStorage.removeItem(keys[i]); } catch (e) {   }
        }
        try {
            Object.keys(localStorage).forEach(function (k) {
                if (k.indexOf("gb_chat_") === 0) {
                    localStorage.removeItem(k);
                }
            });
        } catch (e) {   }
        try { sessionStorage.removeItem("gb-access-token"); } catch (e) {   }
        A.goToLogin();
    };

    A.handle401 = function (url) {
        if (url && url.indexOf("/api/i18n/") !== -1) { return; }
        var isCritical = url && (
            url.indexOf("/api/auth") === 0 ||
            url.indexOf("/api/chat/history") === 0
        );
        if (isCritical) {
            var keys = ["gb-access-token", "management_token"];
            for (var i = 0; i < keys.length; i++) {
                try { localStorage.removeItem(keys[i]); } catch (e) {   }
            }
            try { sessionStorage.removeItem("gb-access-token"); } catch (e) {   }
            try { sessionStorage.setItem("gb-session-expired", "1"); } catch (e) {   }
            A.goToLogin(window.location.href);
            return;
        }
        if (A.getToken()) {
            console.warn("[assistant] 401 from " + (url || "unknown") + " (token present, not redirecting)");
            return;
        }
        A.goToLogin(window.location.href);
    };
})();
