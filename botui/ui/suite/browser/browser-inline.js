(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var winId = root.id ? root.id.replace("window-body-", "") : ("browser-" + Date.now());
    var API_BASE = "/api/browser";
    var MAX_TABS = 10;
    var LOAD_TIMEOUT_MS = 20000;
    var registry = window.__GBBrowserRegistry || (window.__GBBrowserRegistry = {
        instances: {},
        active: null
    });
    var state = {
        pages: [],
        activePage: 0,
        contextLabel: null,
        contextDetail: "",
        contextKind: "view",
        contextControl: null,
        contextEmbedKind: null,
        assistHandle: null,
        disposers: []
    };
    var tabs = null;

    function q(id) {
        return root === document ? document.getElementById(id) : root.querySelector("#" + id);
    }

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function activePage() {
        return state.pages[state.activePage] || null;
    }

    function pageEl(index) {
        return root.querySelector('.browser-page[data-page="' + index + '"]');
    }

    var urlInput = q("browser-url");

    function updateTabs() {
        if (tabs) tabs.updateTabs();
    }

    function focusTab(index) {
        if (tabs) tabs.focusTab(index);
    }

    function onActivated(page) {
        core.renderActivePage(page);
        nav.syncHistory();
    }

    function isOwned() {
        var active = document.activeElement;
        if (active && active !== document.body && active !== document.documentElement) {
            return !!(root.contains && root.contains(active));
        }
        return registry.active === api;
    }

    function disposePage(page) {
        if (!page) return;
        nav.cancelPage(page);
        if (page.pageEl && page.pageEl.remove) page.pageEl.remove();
    }

    var core = window.GBBrowserCore ? window.GBBrowserCore.create({
        root: root,
        state: state,
        q: q,
        t: t,
        getApi: function () { return api; },
        getNav: function () { return nav; }
    }) : null;
    var nav = window.GBBrowserNav ? window.GBBrowserNav.create({
        root: root,
        state: state,
        q: q,
        t: t,
        core: core,
        apiBase: API_BASE,
        timeoutMs: LOAD_TIMEOUT_MS,
        updateTabs: updateTabs
    }) : null;
    if (!core || !nav) return;

    var api = {
        root: root,
        go: nav.navigateTo,
        back: nav.goBack,
        forward: nav.goForward,
        reload: nav.reload,
        stop: nav.stop,
        home: nav.goHome,
        navigateSearch: function () {
            var input = q("browser-search");
            var value = input ? input.value.trim() : "";
            if (value) nav.navigateTo(value);
        },
        focusAddress: function () {
            if (!urlInput) return;
            urlInput.focus();
            try { urlInput.select(); } catch (error) { void error; }
        },
        addTab: function () { if (tabs) tabs.addTab(); },
        closeTab: function (index) { if (tabs) tabs.closeTab(index); },
        switchTab: function (index, options) { if (tabs) tabs.switchTab(index, options); },
        tabCount: function () { return state.pages.length; },
        activeTab: function () { return state.activePage; },
        isLoading: function () { var page = activePage(); return !!(page && page.loading); },
        screenshot: function () {
            if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
                core.setBrowserStatus(t("browser-screenshot-unsupported", "Screenshots are not supported here"), "warn");
                return;
            }
            navigator.mediaDevices.getDisplayMedia({ video: true }).then(function (stream) {
                var track = stream.getVideoTracks()[0];
                var video = document.createElement("video");
                video.srcObject = stream;
                video.play();
                video.onloadedmetadata = function () {
                    var canvas = document.createElement("canvas");
                    canvas.width = video.videoWidth;
                    canvas.height = video.videoHeight;
                    var context = canvas.getContext("2d");
                    if (!context) {
                        track.stop();
                        core.setBrowserStatus(t("browser-screenshot-unsupported", "Screenshots are not supported here"), "warn");
                        return;
                    }
                    context.drawImage(video, 0, 0);
                    track.stop();
                    var link = document.createElement("a");
                    link.href = canvas.toDataURL("image/png");
                    link.download = "gb-browser-screenshot-" + Date.now() + ".png";
                    link.click();
                    core.setBrowserStatus(t("browser-screenshot-saved", "Screenshot saved"), "success");
                };
            }).catch(function () {
                core.setBrowserStatus(t("browser-screenshot-cancelled", "Screenshot cancelled"), "warn");
            });
        },
        bookmark: function () {
            var url = urlInput ? (urlInput.value || "").trim() : "";
            if (!url) {
                core.setBrowserStatus(t("browser-nothing-to-bookmark", "Nothing to bookmark"), "warn");
                return;
            }
            var key = "gb-browser-bookmarks";
            var list = [];
            try { list = JSON.parse(window.localStorage.getItem(key) || "[]"); } catch (error) { list = []; }
            if (list.indexOf(url) === -1) list.push(url);
            try { window.localStorage.setItem(key, JSON.stringify(list)); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.bookmark"); }
            core.setBrowserStatus(t("browser-bookmarked", "Bookmarked") + " " + url, "success");
        },
        setActive: function () { registry.active = api; },
        isOwned: isOwned,
        setControlContext: function (id, label) {
            core.setContext(t("browser-control-context", "Control: {control}", { control: label }), "control: " + id, "control", id);
        },
        setViewContext: core.defaultContext,
        assistContext: function () { return state.contextLabel || t("browser-navigation", "Browser navigation"); },
        openAssist: function () {},
        __hasAssist: false,
        setAssistHandle: function (handle) {
            state.assistHandle = handle || null;
            api.__hasAssist = !!handle;
        },
        clearNotice: function () {
            var page = activePage();
            if (page) core.clearNotice(pageEl(state.activePage));
        },
        recheckAssist: function () {
            if (!root.isConnected) return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
            if (state.contextKind === "control") {
                var control = state.contextControl ? q(state.contextControl) : null;
                if (!control || !control.isConnected) {
                    return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
                }
            }
            if (state.contextKind === "error") {
                var page = activePage();
                if (!page || page.embedKind !== state.contextEmbedKind) {
                    return { allowed: false, message: t("browser-context-unavailable", "That control or error is no longer on screen. Choose it again.") };
                }
            }
            return { allowed: true };
        },
        onDispose: function (callback) { if (typeof callback === "function") state.disposers.push(callback); }
    };

    state.pages.push({
        title: t("browser-new-tab", "New Tab"), url: "", pageEl: pageEl(0), history: [], historyIndex: -1,
        loading: false, statusText: t("status-ready", "Ready"), statusState: "ready", info: "", embedKind: null,
        abort: null, timer: null, loadToken: 0
    });

    tabs = window.GBBrowserTabs ? window.GBBrowserTabs.create({
        root: root,
        state: state,
        q: q,
        t: t,
        activePage: activePage,
        pageEl: pageEl,
        createPageContent: core.createPageContent,
        cancelPage: nav.cancelPage,
        onActivated: onActivated,
        tabLimit: function () {
            core.setBrowserStatus(t("browser-tab-limit", "You can keep up to {count} tabs open.", { count: MAX_TABS }), "warn");
        },
        lastTab: function () {
            core.setBrowserStatus(t("browser-last-tab", "The last tab stays open. Open another tab first."), "warn");
        }
    }) : null;

    updateTabs();
    core.defaultContext();
    core.syncLoading();
    core.setBrowserStatus(t("status-ready", "Ready"), "ready");

    function onRootActivate() { registry.active = api; }
    root.addEventListener("pointerdown", onRootActivate, true);
    root.addEventListener("focusin", onRootActivate, true);
    root.__gbBrowserApi = api;

    if (registry.instances[winId] && registry.instances[winId] !== api) {
        registry.instances[winId].dispose();
    }
    registry.instances[winId] = api;
    registry.active = api;

    if (!window.GBBrowser || !window.GBBrowser.__dispatcher) {
        window.GBBrowser = {
            __dispatcher: true,
            resolve: function () { return registry.active || api; }
        };
        ["go", "stop", "back", "forward", "reload", "home", "navigateSearch", "addTab", "closeTab", "switchTab",
            "screenshot", "bookmark", "setActive", "focusAddress", "openAssist", "setControlContext",
            "tabCount", "activeTab", "isLoading", "isOwned", "recheckAssist"].forEach(function (name) {
            window.GBBrowser[name] = function () {
                var target = window.GBBrowser.resolve();
                if (!target || typeof target[name] !== "function") return undefined;
                return target[name].apply(target, arguments);
            };
        });
    }

    document.addEventListener("gb:deep-link", onDeepLink);

    function onDeepLink(event) {
        var detail = event.detail || {};
        if (detail.appId !== "browser" || !detail.params || !detail.params.url) return;
        if (registry.active !== api) return;
        nav.navigateTo(String(detail.params.url));
    }

    api.dispose = function () {
        root.removeEventListener("pointerdown", onRootActivate, true);
        root.removeEventListener("focusin", onRootActivate, true);
        document.removeEventListener("gb:deep-link", onDeepLink);
        state.pages.forEach(disposePage);
        state.disposers.forEach(function (callback) {
            try { callback(); } catch (error) { window.gbLogError && window.gbLogError(error, "browser.dispose"); }
        });
        state.disposers = [];
        if (registry.instances[winId] === api) delete registry.instances[winId];
    };

    var startUrl = deepLinkUrl();
    if (startUrl) nav.navigateTo(startUrl);

    function deepLinkUrl() {
        var params = window.__gbAppParams__ || {};
        if (params.url) return String(params.url);
        try { return new URLSearchParams(window.location.search).get("url") || ""; } catch (error) { return ""; }
    }
})();
