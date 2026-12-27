(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var api = root.__gbBrowserApi || window.GBBrowser;
    if (!api || root.__gbBrowserLibraryBound) return;
    root.__gbBrowserLibraryBound = true;

    var BOOKMARK_KEY = "gb-browser-bookmarks";
    var HISTORY_KEY = "gb-browser-history";
    var MAX_HISTORY = 100;
    var bookmarks = [];
    var history = [];
    var failureUrl = "";
    var serverLoaded = false;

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
        if (typeof api.pageAt !== "function" || typeof api.activeTab !== "function") return null;
        return api.pageAt(api.activeTab());
    }

    function normalizeUrl(raw) {
        return String(raw == null ? "" : raw).trim();
    }

    function titleFor(url, title) {
        var trimmed = String(title == null ? "" : title).trim();
        return trimmed || url;
    }

    function readList(key) {
        try {
            var parsed = JSON.parse(window.localStorage.getItem(key) || "[]");
            if (!Array.isArray(parsed)) return null;
            return parsed.map(function (item) {
                if (typeof item === "string") return { url: normalizeUrl(item), title: normalizeUrl(item) };
                if (!item || !item.url) return null;
                return {
                    url: normalizeUrl(item.url),
                    title: titleFor(item.url, item.title),
                    visitedAt: item.visited_at || item.visitedAt || "",
                    serverId: item.id || item.serverId || ""
                };
            }).filter(function (item) { return item && item.url; });
        } catch (error) {
            return null;
        }
    }

    function writeList(key, list) {
        try {
            window.localStorage.setItem(key, JSON.stringify(list));
            return true;
        } catch (error) {
            return false;
        }
    }

    function authHeaders() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
                return window.GBSecurity.buildAuthHeaders({}) || {};
            }
            if (window.GBSession && typeof window.GBSession.token === "function") {
                var token = window.GBSession.token();
                if (token) return { Authorization: "Bearer " + token };
            }
        } catch (error) { void error; }
        return {};
    }

    function request(path, options) {
        var opts = options || {};
        opts.credentials = "same-origin";
        opts.headers = Object.assign({}, opts.headers || {}, authHeaders());
        if (opts.body && !opts.headers["Content-Type"]) {
            opts.headers["Content-Type"] = "application/json";
        }
        return fetch("/api/browser" + path, opts);
    }

    function syncWrite(path, method, body, onDone) {
        if (typeof fetch !== "function") return;
        try {
            request(path, { method: method, body: body ? JSON.stringify(body) : undefined })
                .then(function (response) {
                    if (!response.ok) throw new Error("sync");
                    return response.json();
                })
                .then(function (data) { if (typeof onDone === "function") onDone(data); })
                .catch(function () { if (typeof onDone === "function") onDone(null); });
        } catch (error) { void error; }
    }

    function sortHistory() {
        history.sort(function (left, right) {
            return String(right.visitedAt || "").localeCompare(String(left.visitedAt || ""));
        });
    }

    function mergeEntries(target, incoming, keyName) {
        (incoming || []).forEach(function (entry) {
            if (!entry || !entry.url) return;
            var url = normalizeUrl(entry.url);
            if (!url) return;
            var exists = target.some(function (item) { return item.url === url; });
            if (exists) return;
            var item = { url: url, title: titleFor(url, entry.title), visitedAt: entry.visited_at || entry.visitedAt || "" };
            if (entry.id) item.serverId = entry.id;
            if (keyName === "bookmarks") target.push(item);
            else target.unshift(item);
        });
    }

    function renderSuggestions() {
        var list = q("browser-url-suggestions");
        if (!list) return;
        list.textContent = "";
        var seen = {};
        var entries = bookmarks.concat(history);
        entries.forEach(function (entry) {
            if (!entry || !entry.url || seen[entry.url]) return;
            seen[entry.url] = true;
            var option = document.createElement("option");
            option.value = entry.url;
            option.label = entry.title || entry.url;
            option.textContent = entry.title || entry.url;
            list.appendChild(option);
        });
    }

    function libraryButton(label, className, handler) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = className;
        button.textContent = label;
        button.addEventListener("click", handler);
        return button;
    }

    function renderList(hostId, entries, options) {
        var host = q(hostId);
        if (!host) return;
        host.textContent = "";
        if (!entries.length) {
            var empty = document.createElement("p");
            empty.className = "browser-library-empty";
            empty.textContent = options.empty;
            host.appendChild(empty);
            return;
        }
        entries.forEach(function (entry) {
            var row = document.createElement("div");
            row.className = "browser-library-item";
            row.setAttribute("role", "listitem");
            var open = document.createElement("button");
            open.type = "button";
            open.className = "browser-library-open";
            var title = document.createElement("span");
            title.className = "browser-library-title";
            title.textContent = entry.title || entry.url;
            var url = document.createElement("span");
            url.className = "browser-library-url";
            url.textContent = entry.url;
            open.appendChild(title);
            open.appendChild(url);
            open.addEventListener("click", function () {
                closeLibrary();
                api.go(entry.url);
            });
            row.appendChild(open);
            row.appendChild(libraryButton(options.removeLabel, "browser-library-remove", function () {
                options.onRemove(entry);
            }));
            host.appendChild(row);
        });
    }

    function render() {
        renderList("browser-bookmarks-list", bookmarks, {
            empty: t("browser-bookmarks-empty", "No bookmarks yet."),
            removeLabel: t("action-delete", "Delete"),
            onRemove: function (entry) { removeBookmark(entry.url); }
        });
        renderList("browser-history-list", history, {
            empty: t("browser-history-empty", "No pages visited yet."),
            removeLabel: t("action-delete", "Delete"),
            onRemove: function (entry) { removeHistory(entry.url); }
        });
        var clear = q("browser-history-clear");
        if (clear) clear.disabled = history.length === 0;
        renderSuggestions();
    }

    function bookmarkRecovery(hidden) {
        var box = q("browser-bookmark-recovery");
        if (box) box.hidden = hidden !== false;
    }

    function showStatus(text, status) {
        if (typeof api.setBrowserStatus === "function") api.setBrowserStatus(text, status);
    }

    function copyAddress(url) {
        function done() {
            showStatus(t("browser-address-copied", "Address copied"), "success");
        }
        if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard.writeText(url).then(done).catch(function () {
                showStatus(t("browser-copy-address-failed", "Could not copy the address"), "error");
            });
            return;
        }
        showStatus(t("browser-copy-address-failed", "Could not copy the address"), "error");
    }

    function retryBookmark() {
        if (!failureUrl) return;
        addBookmark(failureUrl);
    }

    function addBookmark(requestedUrl) {
        var page = activePage();
        var url = normalizeUrl(requestedUrl ||
            (page && page.url) ||
            (q("browser-url") ? q("browser-url").value : ""));
        if (!url) {
            showStatus(t("browser-nothing-to-bookmark", "Nothing to bookmark"), "warn");
            return;
        }
        var title = titleFor(url, page && page.url === url ? page.title : url);
        var existing = bookmarks.some(function (item) { return item.url === url; });
        if (!existing) bookmarks.unshift({ url: url, title: title, serverId: "" });
        if (!writeList(BOOKMARK_KEY, bookmarks)) {
            failureUrl = url;
            bookmarkRecovery(false);
            showStatus(t("browser-bookmark-not-saved",
                "Bookmark was not saved. Retry or copy the address."), "error");
            return;
        }
        failureUrl = "";
        bookmarkRecovery(true);
        render();
        showStatus(t("browser-bookmarked", "Bookmarked"), "success");
        if (!existing) {
            syncWrite("/bookmarks", "POST", { url: url, title: title }, function (data) {
                if (!data || !data.bookmark) return;
                bookmarks.forEach(function (item) {
                    if (item.url === url) item.serverId = data.bookmark.id;
                });
                writeList(BOOKMARK_KEY, bookmarks);
            });
        }
    }

    function removeBookmark(url) {
        var target = null;
        bookmarks = bookmarks.filter(function (item) {
            if (item.url === url) { target = item; return false; }
            return true;
        });
        writeList(BOOKMARK_KEY, bookmarks);
        render();
        showStatus(t("browser-bookmark-removed", "Bookmark removed"), "success");
        if (target && target.serverId) {
            syncWrite("/bookmarks/" + encodeURIComponent(target.serverId), "DELETE", null);
        }
    }

    function recordVisit(url, title) {
        url = normalizeUrl(url);
        if (!url || url === "about:blank" || !/^https?:\/\//i.test(url)) return;
        history = history.filter(function (item) { return item.url !== url; });
        history.unshift({ url: url, title: titleFor(url, title), visitedAt: new Date().toISOString() });
        history = history.slice(0, MAX_HISTORY);
        sortHistory();
        writeList(HISTORY_KEY, history);
        render();
        syncWrite("/history", "POST", { url: url, title: titleFor(url, title) }, function (data) {
            if (!data || !data.entry) return;
            history.forEach(function (item) {
                if (item.url === url) item.serverId = data.entry.id;
            });
            writeList(HISTORY_KEY, history);
        });
    }

    function removeHistory(url) {
        var target = null;
        history = history.filter(function (item) {
            if (item.url === url) { target = item; return false; }
            return true;
        });
        writeList(HISTORY_KEY, history);
        render();
        showStatus(t("browser-history-removed", "Removed from history"), "success");
        if (target && target.serverId) {
            syncWrite("/history/" + encodeURIComponent(target.serverId), "DELETE", null);
        }
    }

    function clearHistory() {
        history = [];
        writeList(HISTORY_KEY, history);
        render();
        showStatus(t("browser-history-cleared", "History cleared."), "success");
        syncWrite("/history", "DELETE", null);
    }

    function loadFromServer() {
        if (serverLoaded || typeof fetch !== "function") return;
        serverLoaded = true;
        request("/bookmarks", { method: "GET" }).then(function (response) {
            if (!response.ok) throw new Error("bookmarks");
            return response.json();
        }).then(function (data) {
            mergeEntries(bookmarks, data && data.bookmarks, "bookmarks");
            writeList(BOOKMARK_KEY, bookmarks);
            return request("/history", { method: "GET" });
        }).then(function (response) {
            if (!response.ok) throw new Error("history");
            return response.json();
        }).then(function (data) {
            mergeEntries(history, data && data.history, "history");
            sortHistory();
            history = history.slice(0, MAX_HISTORY);
            writeList(HISTORY_KEY, history);
            render();
        }).catch(function () {
            serverLoaded = false;
            render();
        });
    }

    function loadFixture() {
        if (typeof fetch !== "function") return;
        request("/fixtures/seed", { method: "POST", body: "{}" }).then(function (response) {
            if (!response.ok) throw new Error("fixture");
            return response.json();
        }).then(function (data) {
            mergeEntries(bookmarks, data && data.bookmarks, "bookmarks");
            mergeEntries(history, data && data.history, "history");
            sortHistory();
            history = history.slice(0, MAX_HISTORY);
            writeList(BOOKMARK_KEY, bookmarks);
            writeList(HISTORY_KEY, history);
            serverLoaded = true;
            render();
            showStatus(t("browser-fixture-ready", "Sample browser data is ready."), "success");
        }).catch(function () {
            serverLoaded = false;
            showStatus(t("browser-fixture-failed", "Could not load the sample data."), "error");
        });
    }

    function openLibrary() {
        var panel = q("browser-library-panel");
        if (!panel) return;
        panel.hidden = false;
        render();
        loadFromServer();
    }

    function closeLibrary() {
        var panel = q("browser-library-panel");
        if (panel) panel.hidden = true;
    }

    bookmarks = readList(BOOKMARK_KEY) || [];
    history = readList(HISTORY_KEY) || [];
    render();

    api.bookmark = addBookmark;
    api.recordVisit = recordVisit;
    api.removeBookmark = removeBookmark;
    api.removeHistory = removeHistory;
    api.clearHistory = clearHistory;
    api.openLibrary = openLibrary;
    api.closeLibrary = closeLibrary;
    api.loadFixture = loadFixture;

    function bind() {
        var close = q("browser-library-close");
        if (close) close.addEventListener("click", closeLibrary);
        var clear = q("browser-history-clear");
        if (clear) clear.addEventListener("click", clearHistory);
        var fixture = q("browser-fixture-load");
        if (fixture) fixture.addEventListener("click", loadFixture);
        var retry = q("browser-bookmark-retry");
        if (retry) retry.addEventListener("click", retryBookmark);
        var copy = q("browser-bookmark-copy");
        if (copy) copy.addEventListener("click", function () {
            if (failureUrl) copyAddress(failureUrl);
        });
    }

    bind();

    if (window.GBBrowser && !window.GBBrowser.openLibrary) {
        ["openLibrary", "closeLibrary", "loadFixture", "recordVisit", "removeBookmark", "removeHistory", "clearHistory"].forEach(function (name) {
            window.GBBrowser[name] = function () {
                var target = (window.GBBrowser && typeof window.GBBrowser.resolve === "function")
                    ? window.GBBrowser.resolve() : api;
                if (!target || typeof target[name] !== "function") return undefined;
                return target[name].apply(target, arguments);
            };
        });
    }

    var params = window.__gbAppParams__ || {};
    var fixtureRequested = String(params.fixture || "") === "1";
    try {
        fixtureRequested = fixtureRequested ||
            new URLSearchParams(window.location.search).get("fixture") === "1";
    } catch (error) { void error; }
    if (fixtureRequested) loadFixture();
})();
