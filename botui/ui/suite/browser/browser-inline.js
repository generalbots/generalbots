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
        closedTabs: [],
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
        if (api && api.syncFind) api.syncFind();
    }

    var COLLECTION_KEY = "gb-browser-collections";

    function storageList(key) {
        try {
            var value = JSON.parse(window.localStorage.getItem(key) || "[]");
            return Array.isArray(value) ? value : [];
        } catch (error) {
            return null;
        }
    }

    function renderCollectionTabs() {
        var host = q("browser-collection-tab-list");
        if (!host) return;
        host.textContent = "";
        state.pages.forEach(function (page, index) {
            if (!page.url) return;
            var label = document.createElement("label");
            label.className = "browser-collection-tab-choice";
            var check = document.createElement("input");
            check.type = "checkbox";
            check.checked = true;
            check.dataset.collectionTab = String(index);
            var text = document.createElement("span");
            text.textContent = page.title || page.url;
            label.appendChild(check);
            label.appendChild(text);
            host.appendChild(label);
        });
    }

    function normalizeCollections(value) {
        if (!Array.isArray(value)) return [];
        return value.filter(function (collection) {
            return collection && typeof collection === "object" && !Array.isArray(collection) &&
                Array.isArray(collection.entries);
        }).map(function (collection) {
            var entries = collection.entries.filter(function (entry) {
                return entry && typeof entry === "object" && !Array.isArray(entry) &&
                    typeof entry.url === "string" && entry.url.trim();
            }).map(function (entry) {
                return {
                    title: typeof entry.title === "string" ? entry.title : "",
                    url: entry.url.trim(),
                    note: typeof entry.note === "string" ? entry.note : ""
                };
            });
            return {
                id: typeof collection.id === "string" ? collection.id : "",
                title: typeof collection.title === "string" ? collection.title : "",
                note: typeof collection.note === "string" ? collection.note : "",
                entries: entries
            };
        }).filter(function (collection) {
            return collection.title && collection.entries.length > 0;
        });
    }

    function collectionItems() {
        return normalizeCollections(storageList(COLLECTION_KEY));
    }

    function saveCollections(items) {
        try {
            window.localStorage.setItem(COLLECTION_KEY, JSON.stringify(items));
            return true;
        } catch (error) {
            return false;
        }
    }

    function openCollection(collection, selected) {
        var entries = selected || collection.entries || [];
        entries.forEach(function (entry, index) {
            if (!entry || !entry.url) return;
            if (index > 0) api.addTab();
            api.go(entry.url);
        });
    }

    function renderCollections() {
        var host = q("browser-collections-list");
        if (!host) return;
        host.textContent = "";
        collectionItems().forEach(function (collection, index) {
            var item = document.createElement("div");
            item.className = "browser-collection-item";
            var details = document.createElement("div");
            var title = document.createElement("strong");
            title.textContent = collection.title;
            details.appendChild(title);
            var note = document.createElement("div");
            note.textContent = collection.note || (collection.entries.length + " tabs");
            details.appendChild(note);
            var actions = document.createElement("div");
            var open = document.createElement("button");
            open.type = "button";
            open.textContent = t("browser-collection-open", "Open");
            open.addEventListener("click", function () { openCollection(collection); });
            var remove = document.createElement("button");
            remove.type = "button";
            remove.textContent = t("action-delete", "Delete");
            remove.addEventListener("click", function () {
                var items = collectionItems();
                items.splice(index, 1);
                saveCollections(items);
                renderCollections();
            });
            actions.appendChild(open);
            actions.appendChild(remove);
            item.appendChild(details);
            item.appendChild(actions);
            host.appendChild(item);
        });
    }

    function openCollections() {
        var panel = q("browser-collections-panel");
        if (!panel) return;
        panel.hidden = false;
        renderCollectionTabs();
        renderCollections();
    }

    function closeCollections() {
        var panel = q("browser-collections-panel");
        if (panel) panel.hidden = true;
    }

    function saveCollection() {
        var name = q("browser-collection-name");
        var note = q("browser-collection-note");
        var selected = Array.prototype.slice.call(root.querySelectorAll("[data-collection-tab]:checked"));
        var entries = selected.map(function (check) {
            var page = state.pages[Number(check.dataset.collectionTab)];
            return page && page.url ? { title: page.title || page.url, url: page.url, note: "" } : null;
        }).filter(Boolean);
        var title = name ? name.value.trim() : "";
        if (!title || !entries.length) {
            core.setBrowserStatus(t("browser-collection-needs-name", "Choose a name and at least one tab."), "warn");
            return;
        }
        var items = collectionItems();
        items.unshift({ id: "collection-" + Date.now(), title: title, note: note ? note.value.trim() : "", entries: entries });
        if (!saveCollections(items)) {
            core.setBrowserStatus(t("browser-collection-save-failed", "The collection could not be saved."), "error");
            return;
        }
        if (name) name.value = "";
        if (note) note.value = "";
        renderCollections();
        core.setBrowserStatus(t("browser-collection-saved", "Collection saved"), "success");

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
        updateTabs: updateTabs,
        onVisited: function (url, title) {
            if (api && typeof api.recordVisit === "function") api.recordVisit(url, title);
        },
        onTabClosed: function (snapshot) {
            if (!snapshot || (!snapshot.url && !(snapshot.history && snapshot.history.length))) return;
            state.closedTabs.push(snapshot);
            if (state.closedTabs.length > 10) state.closedTabs.shift();
        },
        onPageCancelled: function (page) { if (api && api.clearFindForPage) api.clearFindForPage(page); }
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
        pageAt: function (index) { return state.pages[index] || null; },
        reopenTab: function () {
            var snapshot = state.closedTabs.pop();
            if (!snapshot) {
                core.setBrowserStatus(t("browser-reopen-empty", "No closed tab to reopen."), "warn");
                return;
            }
            if (state.pages.length >= MAX_TABS) {
                state.closedTabs.push(snapshot);
                core.setBrowserStatus(t("browser-tab-limit", "You can keep up to {count} tabs open.", { count: MAX_TABS }), "warn");
                return;
            }
            if (tabs) tabs.addTab();
            if (snapshot.url) api.go(snapshot.url);
        },
        isLoading: function () { var page = activePage(); return !!(page && page.loading); },
        setBrowserStatus: function (text, status) { core.setBrowserStatus(text, status || "ready"); },
        openFind: function () {},
        closeFind: function () {},
        findNext: function () {},
        findPrevious: function () {},
        findInput: function () {},
        openCollections: openCollections,
        closeCollections: closeCollections,
        saveCollection: saveCollection,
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
        abort: null, timer: null, loadToken: 0, find: { query: "", count: 0 }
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

    var collectionClose = q("browser-collections-close");
    if (collectionClose) collectionClose.addEventListener("click", closeCollections);
    var collectionSave = q("browser-collection-save");
    if (collectionSave) collectionSave.addEventListener("click", saveCollection);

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
            "reopenTab", "screenshot", "bookmark", "setActive", "focusAddress", "openAssist", "setControlContext",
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
