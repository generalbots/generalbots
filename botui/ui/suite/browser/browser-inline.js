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
        bookmarkFailureUrl: "",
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

    var BOOKMARK_KEY = "gb-browser-bookmarks";
    var COLLECTION_KEY = "gb-browser-collections";

    function storageList(key) {
        try {
            var value = JSON.parse(window.localStorage.getItem(key) || "[]");
            return Array.isArray(value) ? value : [];
        } catch (error) {
            return null;
        }
    }

    function bookmarkRecovery(hidden) {
        var box = q("browser-bookmark-recovery");
        if (box) box.hidden = hidden !== false;
    }

    function copyAddress(url) {
        var done = function () {
            core.setBrowserStatus(t("browser-address-copied", "Address copied"), "success");
        };
        if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(url).then(done).catch(function () {
                core.setBrowserStatus(t("browser-copy-address-failed", "Could not copy the address"), "error");
            });
            return;
        }
        core.setBrowserStatus(t("browser-copy-address-failed", "Could not copy the address"), "error");
    }

    function retryBookmark() {
        var url = state.bookmarkFailureUrl;
        if (!url) return;
        api.bookmark(url);
    }

    function findFrame(page) {
        var index = state.pages.indexOf(page);
        var host = index === -1 ? null : pageEl(index);
        return host ? host.querySelector("iframe.browser-canvas") : null;
    }

    function countFindMatches(text, query) {
        var source = String(text || "").toLocaleLowerCase();
        var needle = String(query || "").toLocaleLowerCase();
        if (!needle) return 0;
        var count = 0;
        var at = 0;
        while ((at = source.indexOf(needle, at)) !== -1) {
            count += 1;
            at += needle.length;
        }
        return count;
    }

    function syncFindBar() {
        var input = q("browser-find-input");
        var count = q("browser-find-count");
        var page = activePage();
        if (!input || !count) return;
        input.value = page && page.find ? page.find.query : "";
        var total = page && page.find ? page.find.count : 0;
        count.textContent = total ? t("browser-find-count", "{count} matches", { count: total }) : "";
    }

    function findInPage(backwards) {
        var page = activePage();
        var input = q("browser-find-input");
        var count = q("browser-find-count");
        var frame = findFrame(page);
        if (!page || !input || !frame) return;
        var query = input.value.trim();
        page.find = page.find || { query: "", count: 0 };
        page.find.query = query;
        page.find.count = 0;
        if (!query) {
            syncFindBar();
            return;
        }
        try {
            var doc = frame.contentDocument;
            if (!doc || !doc.body || !frame.contentWindow || typeof frame.contentWindow.find !== "function") {
                throw new Error("find_unavailable");
            }
            page.find.count = countFindMatches(doc.body.innerText || doc.body.textContent, query);
            if (!page.find.count) {
                count.textContent = t("browser-find-no-results", "No matches");
                return;
            }
            frame.contentWindow.find(query, false, !!backwards, true, false, false, false);
            count.textContent = t("browser-find-count", "{count} matches", { count: page.find.count });
        } catch (error) {
            page.find.count = 0;
            count.textContent = t("browser-find-unavailable", "Find is unavailable for this page");
        }
    }

    function openFind() {
        var bar = q("browser-findbar");
        var input = q("browser-find-input");
        if (!bar || !input) return;
        bar.hidden = false;
        syncFindBar();
        input.focus();
        try { input.select(); } catch (error) { void error; }
    }

    function closeFind() {
        var bar = q("browser-findbar");
        if (bar) bar.hidden = true;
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
        bookmark: function (requestedUrl) {
            var url = requestedUrl || (urlInput ? (urlInput.value || "").trim() : "");
            if (!url) {
                core.setBrowserStatus(t("browser-nothing-to-bookmark", "Nothing to bookmark"), "warn");
                return;
            }
            var list = storageList(BOOKMARK_KEY);
            if (!list) {
                state.bookmarkFailureUrl = url;
                bookmarkRecovery(false);
                core.setBrowserStatus(t("browser-bookmark-not-saved", "Bookmark was not saved. Retry or copy the address."), "error");
                return;
            }
            if (list.indexOf(url) === -1) list.push(url);
            try {
                window.localStorage.setItem(BOOKMARK_KEY, JSON.stringify(list));
            } catch (error) {
                state.bookmarkFailureUrl = url;
                bookmarkRecovery(false);
                window.gbLogError && window.gbLogError(error, "browser.bookmark");
                core.setBrowserStatus(t("browser-bookmark-not-saved", "Bookmark was not saved. Retry or copy the address."), "error");
                return;
            }
            state.bookmarkFailureUrl = "";
            bookmarkRecovery(true);
            core.setBrowserStatus(t("browser-bookmarked", "Bookmarked") + " " + url, "success");
        },
        openFind: openFind,
        closeFind: closeFind,
        findNext: function () { findInPage(false); },
        findPrevious: function () { findInPage(true); },
        findInput: function () { findInPage(false); },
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

    var bookmarkRetry = q("browser-bookmark-retry");
    if (bookmarkRetry) bookmarkRetry.addEventListener("click", retryBookmark);
    var bookmarkCopy = q("browser-bookmark-copy");
    if (bookmarkCopy) bookmarkCopy.addEventListener("click", function () {
        if (state.bookmarkFailureUrl) copyAddress(state.bookmarkFailureUrl);
    });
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
