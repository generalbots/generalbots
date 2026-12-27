(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var api = root.__gbBrowserApi || window.GBBrowser;
    if (!api || root.__gbBrowserControlsBound) return;
    root.__gbBrowserControlsBound = true;

    function q(id) {
        return root === document ? document.getElementById(id) : root.querySelector("#" + id);
    }

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function control(id, label, help) {
        return { id: id, label: label, help: help };
    }

    var CONTROLS = [
        control("btn-back", t("action-back", "Back"), t("browser-help-back", "Go back in this window")),
        control("btn-forward", t("action-forward", "Forward"), t("browser-help-forward", "Go forward in this window")),
        control("btn-refresh", t("action-refresh", "Refresh"), t("browser-help-reload", "Reload or stop the current page")),
        control("btn-home", t("nav-home", "Home"), t("browser-help-home", "Return to the start page")),
        control("browser-url", t("browser-address-bar", "Address bar"), t("browser-help-url", "Enter a URL or search the web")),
        control("btn-go", t("browser-go", "Go"), t("browser-help-go", "Open the address in this window")),
        control("btn-screenshot", t("browser-action-screenshot", "Screenshot"), t("browser-help-screenshot", "Take a screenshot of this window")),
        control("btn-bookmark", t("browser-action-bookmark", "Bookmark"), t("browser-help-bookmark", "Bookmark this address")),
        control("btn-library", t("browser-library", "Bookmarks and history"), t("browser-help-library", "Open saved bookmarks and visited pages")),
        control("btn-find", t("browser-find-in-page", "Find in page"), t("browser-help-find", "Find text without leaving this page")),
        control("btn-collections", t("browser-collections", "Collections"), t("browser-help-collections", "Save and reopen selected tabs")),
        control("btn-agentic", t("browser-action-agentic", "Agent"), t("browser-help-agentic", "Open browsing memory and the browser driver")),
        control("btn-assist", t("browser-assist-open", "Ask about the Browser"), t("browser-help-assist", "Ask for help with the selected control or error"))
    ];

    function wire(control) {
        var element = q(control.id);
        if (!element) return;
        if (window.GBStatus && typeof window.GBStatus.registerHelp === "function") {
            window.GBStatus.registerHelp(element, control.help);
        }
        element.addEventListener("focus", function () { api.setControlContext(control.id, control.label); });
    }

    CONTROLS.forEach(wire);

    var back = q("btn-back");
    if (back) back.addEventListener("click", function () { api.back(); });
    var forward = q("btn-forward");
    if (forward) forward.addEventListener("click", function () { api.forward(); });
    var refresh = q("btn-refresh");
    if (refresh) refresh.addEventListener("click", function () { api.reload(); });
    var home = q("btn-home");
    if (home) home.addEventListener("click", function () { api.home(); });
    var go = q("btn-go");
    if (go) go.addEventListener("click", function () { api.go(q("browser-url") ? q("browser-url").value.trim() : ""); });
    var screenshot = q("btn-screenshot");
    if (screenshot) screenshot.addEventListener("click", function () { api.screenshot(); });
    var find = q("btn-find");
    if (find) find.addEventListener("click", function () { if (api.openFind) api.openFind(); });
    var bookmark = q("btn-bookmark");
    if (bookmark) bookmark.addEventListener("click", function () { api.bookmark(); });
    var library = q("btn-library");
    if (library) library.addEventListener("click", function () { if (api.openLibrary) api.openLibrary(); });
    var collections = q("btn-collections");
    if (collections) collections.addEventListener("click", function () { api.openCollections(); });

    var urlInput = q("browser-url");
    if (urlInput) {
        urlInput.addEventListener("keydown", function (event) {
            if (event.key !== "Enter") return;
            event.preventDefault();
            api.go(urlInput.value.trim());
        });
    }
    var search = q("browser-search");
    if (search) {
        search.addEventListener("keydown", function (event) {
            if (event.key !== "Enter") return;
            event.preventDefault();
            api.navigateSearch();
        });
    }

    function switchBy(offset) {
        var count = api.tabCount ? api.tabCount() : 0;
        if (count < 2) return false;
        var next = (api.activeTab() + offset + count) % count;
        api.switchTab(next, { focus: true });
        return true;
    }

    function onKeyDown(event) {
        if (event.defaultPrevented || event.isComposing) return;
        if (typeof api.isOwned === "function" && !api.isOwned()) return;
        var key = String(event.key || "");
        var lower = key.toLowerCase();
        var command = event.ctrlKey || event.metaKey;
        var alt = event.altKey;
        if (alt && key === "ArrowLeft") { event.preventDefault(); api.back(); return; }
        if (alt && key === "ArrowRight") { event.preventDefault(); api.forward(); return; }
        if (alt && key === "Home") { event.preventDefault(); api.home(); return; }
        if (command && lower === "r") { event.preventDefault(); api.reload(); return; }
        if (command && lower === "f") { event.preventDefault(); if (api.openFind) api.openFind(); return; }
        if (command && lower === "l") { event.preventDefault(); api.focusAddress(); return; }
        if (command && lower === "t") {
            event.preventDefault();
            if (event.shiftKey && api.reopenTab) api.reopenTab();
            else api.addTab();
            return;
        }
        if (command && lower === "w") {
            if (api.tabCount() > 1) { event.preventDefault(); api.closeTab(api.activeTab()); }
            return;
        }
        if (command && key === "Tab") {
            event.preventDefault();
            switchBy(event.shiftKey ? -1 : 1);
            return;
        }
        if (command && lower === "h" && api.openLibrary) {
            event.preventDefault();
            api.openLibrary();
            return;
        }
        if (command && (key === "PageDown" || key === "PageUp")) {
            event.preventDefault();
            switchBy(key === "PageDown" ? 1 : -1);
            return;
        }
        if (command && /^[1-9]$/.test(key)) {
            var count = api.tabCount();
            var index = key === "9" ? count - 1 : Number(key) - 1;
            if (index >= 0 && index < count) { event.preventDefault(); api.switchTab(index, { focus: true }); }
            return;
        }
        if (alt && lower === "c") {
            if (!api.__hasAssist) return;
            event.preventDefault();
            api.openAssist();
            return;
        }
        if (key === "Escape" && api.findVisible && api.findVisible()) {
            event.preventDefault();
            api.closeFind();
            return;
        }
        if (key === "Escape" && api.isLoading && api.isLoading()) {
            event.preventDefault();
            api.stop();
            return;
        }
        if (key === "Escape") {
            var findbar = q("browser-findbar");
            if (findbar && !findbar.hidden) {
                event.preventDefault();
                api.closeFind();
            }
        }
    }

    document.addEventListener("keydown", onKeyDown);

    if (typeof api.onDispose === "function") {
        api.onDispose(function () {
            document.removeEventListener("keydown", onKeyDown);
        });
    }
})();
