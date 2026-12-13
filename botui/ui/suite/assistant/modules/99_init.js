"use strict";

(function () {
    var A = window.GBAssistant;

    function signalBootReady() {
        if (window.__TAURI_INTERNALS__ || window.GBTAURI) {
            try { window.history.replaceState(null, "", "#gb-boot-ready"); }
            catch (e) {   }
        }
    }
    window.addEventListener("load", function () {
        window.setTimeout(signalBootReady, 6000);
    });

    function backgroundAuthRetry() {
        // #3363 — show the visible recovery banner while the retry loop runs so
        // the empty workspace is explained (and disappears when it succeeds).
        if (A.showReconnectBanner) A.showReconnectBanner(true);
        if (A.announce) {
            A.announce(A.t("assistant.auth-retry",
                "Reconnecting to your workspace. Retrying automatically — check your connection."));
        }
        var timer = setInterval(async function () {
            try {
                var d = await A.authenticate();
                if (!d) { return; }
                A._authReady = Boolean(A.sessionId && A.userId);
                if (!A._authReady) { return; }
                clearInterval(timer);
                if (A.showReconnectBanner) A.showReconnectBanner(false);
                A.connectWs();
                if (A.loadUserProfile) { await A.loadUserProfile(); }
                if (A.loadModels) { await A.loadModels().then(function () { if (A.renderModelPickers) { A.renderModelPickers(); } }); }
                if (A.loadSessions) { await A.loadSessions().then(function () { if (A.refreshSidebar) { A.refreshSidebar(); } }); }
                if (A.renderUser) { A.renderUser(); }
            } catch (e) {   }
        }, 8000);
    }

    document.addEventListener("DOMContentLoaded", async function () {
        A.initLocale();

        translatePage();
        A.initMantisShell();

        /* The suite catalogue arrives after the first paint (it is large);
           when it does, the page is translated again so keys missing from a
           partial bundled locale can use the server translation. */
        Promise.all([A.loadCatalog(A.locale), A.loadCatalog("en")]).then(function () {
            translatePage();
            if (A.currentView === "settings" && typeof A.renderSettings === "function") {
                A.renderSettings();
            }
        }).catch(function () {   });

        await A.loadProduct();
        if (typeof A.restoreAccent === "function") { A.restoreAccent(); }
        if (typeof A.bootPattern === "function") { A.bootPattern(); }

        var pathParts = window.location.pathname.split("/");
        var pathBot = pathParts[1] || "";
        if (pathBot === "suite" || pathBot === "auth" || pathBot === "") {
            pathBot = "default";
        }
        A.botName = window.__INITIAL_BOT_NAME__ || pathBot;

        if (window.__GB_SHELL_SESSION__) { await window.__GB_SHELL_SESSION__; }
        var noSecurity = A.productConfig && A.productConfig.no_security === true;
        if (!noSecurity) {
            var token = A.getToken();
            if (!token && !A.isAuthenticated()) { A.goToLogin(window.location.href); return; }
        }

        var authData = await A.authenticate();
        if (!authData) {
            var delays = [1000, 2000, 4000, 8000, 8000, 8000, 8000, 8000, 8000, 8000];
            for (var ri = 0; ri < delays.length; ri++) {
                await new Promise(function (r) { setTimeout(r, delays[ri]); });
                authData = await A.authenticate();
                if (authData) { break; }
            }
        }
        if (!authData) {
            console.warn("[assistant] auth failed after retries; proceeding without identity");
            backgroundAuthRetry();
        }

        await A.loadUserProfile();
        if (A.loadChatProfile) { await A.loadChatProfile(); }

        await A.loadModels();

        A.renderEdition();
        A.refreshMachineStatus();
        A.renderUser();
        A.renderGreeting();
        A.renderModelPickers();
        A.renderStatus();
        A.filterFeatures();

        A.initComposer();
        if (typeof A.initAgentToggle === "function") { A.initAgentToggle(); }
        A.initSidebarToggle();
        A.initSearch();
        A.initNavigation();
        A.initUserMenu();
        if (typeof A.initScroll === "function") { A.initScroll(); }
        if (typeof A.initExportActions === "function") { A.initExportActions(); }

        A._authReady = Boolean(A.sessionId && A.userId);
        A.connectWs();

        await A.loadSessions();
        if (typeof A.refreshSidebar === "function") { A.refreshSidebar(); }


        A.showEmptyState();
        A.renderGreeting();
        A.onSuggestions(A.suggestions);

        var input = document.getElementById("gbInputDock");
        if (input) { input.focus(); }

        if (window.__TAURI_INTERNALS__ || window.GBTAURI) {
            try { window.history.replaceState(null, "", "#gb-boot-ready"); }
            catch (e) {   }
        }
    });

    A.translatePage = translatePage;
    function translatePage() {
        var els = document.querySelectorAll("[data-i18n]");
        for (var i = 0; i < els.length; i++) {
            var key = els[i].getAttribute("data-i18n");
            var val = A.t(key, null);
            if (val && val !== key) { els[i].textContent = val; }
        }
        var phs = document.querySelectorAll("[data-i18n-placeholder]");
        for (var j = 0; j < phs.length; j++) {
            var pk = phs[j].getAttribute("data-i18n-placeholder");
            var pv = A.t(pk, null);
            if (pv && pv !== pk) { phs[j].placeholder = pv; }
        }
        var arias = document.querySelectorAll("[data-i18n-aria], [data-i18n-aria-label]");
        for (var a = 0; a < arias.length; a++) {
            var ak = arias[a].getAttribute("data-i18n-aria") || arias[a].getAttribute("data-i18n-aria-label");
            var av = A.t(ak, null);
            if (av && av !== ak) { arias[a].setAttribute("aria-label", av); }
        }
        var titles = document.querySelectorAll("[data-i18n-title]");
        for (var ti = 0; ti < titles.length; ti++) {
            var tk = titles[ti].getAttribute("data-i18n-title");
            var tv = A.t(tk, null);
            if (tv && tv !== tk) { titles[ti].setAttribute("title", tv); }
        }
    }
})();
