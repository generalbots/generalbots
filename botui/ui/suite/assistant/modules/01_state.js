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

    /* The shipped catalogs (assistant/i18n/*.js) are the only ones that can
       translate the shell. A language subtag finds its regional catalog
       ("pt-PT" → "pt-BR", "en-GB" → "en"); a locale with no catalog at all
       keeps its own code so dates and numbers stay regional and A.t falls back
       to English — a selection is never silently replaced by another language. */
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

    A.t = function (key, fallback) {
        var dicts = window.GBAssistantLocales || {};
        var lang = String(A.locale || "").split("-")[0];
        var dict = dicts[A.catalogLocale(A.locale)] || dicts[lang] || dicts["en"] || {};
        return dict[key] || fallback || key;
    };

    if (typeof window.gbT !== "function") {
        window.gbT = function (key, fallback) { return A.t(key, fallback); };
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
