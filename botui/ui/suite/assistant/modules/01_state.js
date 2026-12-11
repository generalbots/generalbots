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
       (botlib/locales/*.ftl). The four hand-authored catalogs (assistant/i18n/
       {en,it,pt-BR,ru}.js) stay first, so those locales open offline; the other
       six (de, es, fr, ja, ko, zh-CN) have no bundled file at all and read the
       suite catalogue, which also keeps shared keys worded like the suite
       (issue #3293). An English alias in the bundled directory would answer for
       every key and hide the server catalogue — that is why the six stubs were
       removed instead of translated. */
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
            resetSettingsIndex();
            return translations;
        }).catch(function () {
            A.catalogDicts[value] = {};
            A.catalogLookup = {};
            resetSettingsIndex();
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

    /* Shared catalogue entries whose value was the English word in the six
       locales without a bundled file (`shell-conversations` → "Conversations",
       `drive.folders` → "Folders"). The assistant shell reads its own entries
       instead, so the sidebar and the panels are translated there too. */
    var SHELL_ALIAS = {
        "shell-conversations": "assistant-shell-conversations",
        "shell-machine": "assistant-shell-machine",
        "shell-close": "assistant-shell-close",
        "drive.close": "assistant-drive-close",
        "drive.folders": "assistant-drive-folders"
    };

    /* A Fluent message id carries only lowercase letters, digits and hyphens,
       while the shell asks for its strings with the keys it already had
       (`assistant.new-chat`, `assistant.vm-wants-file_read`). The catalogue
       spelling is therefore derived: `.` and `_` become `-`. A key that is not
       a shell key is unchanged, so catalogue ids keep resolving as written.
       The bundled dictionaries above keep the original spelling. */
    A.catalogKey = function (key) {
        if (Object.prototype.hasOwnProperty.call(SHELL_ALIAS, key)) {
            return SHELL_ALIAS[key];
        }
        return String(key).replace(/[._]/g, "-");
    };

    A.t = function (key, fallback, params) {
        var catalogKey = A.catalogKey(key);
        var value = bundledDict(A.locale)[key];
        if (value === undefined) { value = A.serverDict(A.locale)[catalogKey]; }
        if (value === undefined) { value = bundledDict("en")[key]; }
        if (value === undefined) { value = A.serverDict("en")[catalogKey]; }
        if (value === undefined) { value = MINIMAL[key]; }
        if (value === undefined) {
            value = (fallback === undefined || fallback === null) ? key : fallback;
        }
        return A.fill(value, params);
    };

    /* Settings pages were written before the catalogue existed: they call
       `A.settingsText(pt, en)` with the text they paint instead of a key, so
       518 strings across 21 modules could never read in a locale other than
       pt-BR/en (#3293). Rather than key every call site by hand, the shell
       indexes the loaded English catalogue by value once. Auto keys are
       skipped, and a value carried by two different keys is skipped too: the
       same English may mean two things, and a wrong translation is worse than
       English. The few common words that fall in that hole are listed in
       SETTINGS_OVERRIDES with their own key. */
    var SETTINGS_OVERRIDES = {
        "Account": "settings-account-title",
        "Name": "settings-account-name",
        "Email": "settings-account-email",
        "Preview": "settings-account-preview",
        "User": "settings-account-role-user"
    };
    var SETTINGS_INDEX = null;

    function resetSettingsIndex() { SETTINGS_INDEX = null; }

    A.settingsKeyFor = function (text) {
        if (typeof text !== "string" || !text) { return ""; }
        if (Object.prototype.hasOwnProperty.call(SETTINGS_OVERRIDES, text)) {
            return SETTINGS_OVERRIDES[text];
        }
        if (SETTINGS_INDEX === null) {
            SETTINGS_INDEX = {};
            /* The server dictionary goes first: it carries every locale, while
               a bundled key only covers the four hand-authored catalogs. */
            var dicts = [A.serverDict("en"), bundledDict("en")];
            for (var d = 0; d < dicts.length; d++) {
                var dict = dicts[d] || {};
                for (var key in dict) {
                    if (!Object.prototype.hasOwnProperty.call(dict, key)) { continue; }
                    if (key.indexOf("auto-") === 0 || key.indexOf(".") >= 0) { continue; }
                    var value = dict[key];
                    if (typeof value !== "string" || !value || value.indexOf("{") >= 0) { continue; }
                    if (SETTINGS_INDEX[value] === undefined) { SETTINGS_INDEX[value] = key; }
                    else if (SETTINGS_INDEX[value] !== key) { SETTINGS_INDEX[value] = ""; }
                }
            }
        }
        var found = SETTINGS_INDEX[text];
        return typeof found === "string" ? found : "";
    };

    if (typeof window.gbT !== "function") {
        window.gbT = function (key, fallback, params) { return A.t(key, fallback, params); };
    }


    A.getToken = function () {
        if (window.GBSession && typeof window.GBSession.token === "function") {
            try {
                var sessionToken = window.GBSession.token();
                if (sessionToken) return sessionToken;
            } catch (e) { /* core session unavailable */ }
        }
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

    /* #SSO — the HttpOnly cookie is a session even when no token is readable. */
    A.isAuthenticated = function () {
        if (window.GBSession && typeof window.GBSession.isAuthenticated === "function") {
            try { if (window.GBSession.isAuthenticated()) return true; } catch (e) { /* fall through */ }
        }
        return !!(A.getToken() || window.__GB_COOKIE_SESSION__);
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
        var token = A.getToken && A.getToken();
        var options = { method: "POST", credentials: "same-origin" };
        if (token) options.headers = { "Authorization": "Bearer " + token };
        var leave = function () {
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
            try {
                window.__GB_SESSION__ = null;
                window.__GB_COOKIE_SESSION__ = false;
            } catch (e) {   }
            A.goToLogin();
        };
        // The HttpOnly cookie is only expired by the logout response, so
        // redirect after it (or after a network failure), never before.
        try {
            fetch(A.origin + "/api/auth/logout", options)
                .catch(function () {   })
                .then(leave);
        } catch (e) {
            leave();
        }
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
        if (A.isAuthenticated()) {
            console.warn("[assistant] 401 from " + (url || "unknown") + " (session present, not redirecting)");
            return;
        }
        A.goToLogin(window.location.href);
    };
})();
