"use strict";
/* #4505 — one repeatable Editor lifecycle per mounted window.
 * Every editor module scopes its state to its own root (the window body or the
 * standalone document), registers cleanup here, and reuses shared dependencies
 * (editor engine loader, diff/nav helpers). Closing a window disposes listeners,
 * timers, observers, drafts and editor instances for that root only. */
(function (window, document) {
    if (window.GBEditorRuntime) return;
    var entries = [];
    var activeRoot = null;

    function windowBodyOf(node) {
        if (!node || typeof node.closest !== "function") return null;
        return node.closest('[id^="window-body-"]');
    }

    function scriptRoot() {
        var script = document.currentScript;
        if (!script) return null;
        var body = windowBodyOf(script);
        if (body) return body;
        var container = script.closest ? script.closest(".editor-container") : null;
        return container ? (windowBodyOf(container) || container) : null;
    }

    function resolveRoot(el) {
        var node = el && el.nodeType ? el : (el && el.target ? el.target : null);
        var body = windowBodyOf(node);
        if (body) return body;
        if (node && typeof node.closest === "function") {
            var container = node.closest(".editor-container");
            if (container) return windowBodyOf(container) || container;
        }
        var activeBody = windowBodyOf(document.activeElement);
        if (activeBody) return activeBody;
        if (activeRoot) return activeRoot;
        var bodies = document.querySelectorAll('[id^="window-body-editor"]');
        if (bodies.length) return bodies[bodies.length - 1];
        var containers = document.querySelectorAll(".editor-container");
        if (containers.length) return containers[containers.length - 1];
        return document;
    }

    function windowIdOf(root) {
        if (!root) return "";
        if (root.id && root.id.indexOf("window-body-") === 0) {
            return root.id.slice("window-body-".length);
        }
        var host = root.closest ? root.closest('[id^="window-"]') : null;
        if (host && host.id && host.id.indexOf("window-") === 0) {
            return host.id.slice("window-".length);
        }
        return root.dataset && root.dataset.windowId ? String(root.dataset.windowId) : "";
    }

    function entryFor(root) {
        for (var i = 0; i < entries.length; i += 1) {
            if (entries[i].root === root) return entries[i];
        }
        return null;
    }

    function mount(root) {
        root = root || resolveRoot();
        var existing = entryFor(root);
        if (existing) {
            activeRoot = root;
            return existing;
        }
        var entry = {
            root: root,
            windowId: windowIdOf(root),
            cleanups: [],
            timers: [],
            intervals: [],
            disposed: false
        };
        entries.push(entry);
        activeRoot = root;
        return entry;
    }

    function ensureEntry(root) {
        var entry = entryFor(root);
        return entry || mount(root);
    }

    function onCleanup(root, fn) {
        if (typeof fn !== "function") return fn;
        ensureEntry(root || resolveRoot()).cleanups.push(fn);
        return fn;
    }

    function trackTimeout(root, id) {
        ensureEntry(root || resolveRoot()).timers.push(id);
        return id;
    }

    function untrackTimeout(root, id) {
        var entry = entryFor(root || resolveRoot());
        if (!entry) return;
        var index = entry.timers.indexOf(id);
        if (index !== -1) entry.timers.splice(index, 1);
    }

    function trackInterval(root, id) {
        ensureEntry(root || resolveRoot()).intervals.push(id);
        return id;
    }

    function listen(root, target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return handler;
        target.addEventListener(type, handler, options);
        onCleanup(root, function () {
            if (typeof target.removeEventListener === "function") {
                target.removeEventListener(type, handler, options);
            }
        });
        return handler;
    }

    function cleanupEntry(entry) {
        if (!entry || entry.disposed) return;
        entry.disposed = true;
        entry.timers.forEach(function (id) { window.clearTimeout(id); });
        entry.intervals.forEach(function (id) { window.clearInterval(id); });
        entry.timers.length = 0;
        entry.intervals.length = 0;
        var cleanups = entry.cleanups.slice().reverse();
        entry.cleanups.length = 0;
        cleanups.forEach(function (fn) {
            try { fn(); } catch (err) {
                if (window.gbLogError) window.gbLogError(err, "editor cleanup");
                else if (window.console && console.warn) console.warn("editor cleanup", err);
            }
        });
        entries = entries.filter(function (item) { return item !== entry; });
        if (activeRoot === entry.root) activeRoot = null;
    }

    function cleanupRoot(root) {
        if (!root) return false;
        var entry = entryFor(root);
        if (!entry) return false;
        cleanupEntry(entry);
        return true;
    }

    function cleanupWindow(id) {
        if (!id) return;
        entries.slice().forEach(function (entry) {
            if (entry.windowId === id || (entry.root && entry.root.id === "window-body-" + id)) {
                cleanupEntry(entry);
            }
        });
    }

    function isAlive(root) {
        if (!root) return false;
        if (root.isConnected === false) return false;
        var entry = entryFor(root);
        return !entry || !entry.disposed;
    }

    function setActiveRoot(root) {
        if (root && entryFor(root)) activeRoot = root;
    }

    function csrfToken() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
                var token = window.GBSecurity.getCsrfToken();
                if (token) return String(token);
            }
        } catch (err) { /* fall back to cookie */ }
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
    }

    function csrfHeaders(headers) {
        var out = Object.assign({}, headers || {});
        var has = Object.keys(out).some(function (key) { return key.toLowerCase() === "x-csrf-token"; });
        var token = csrfToken();
        if (!has && token) out["X-CSRF-Token"] = token;
        return out;
    }

    document.addEventListener("gb-window-close", function (event) {
        var id = event && event.detail ? event.detail.id : "";
        if (id) cleanupWindow(id);
    });
    document.addEventListener("gb-window-changed", function (event) {
        var detail = event && event.detail ? event.detail : {};
        if (detail.action === "close" && detail.id) cleanupWindow(detail.id);
    });
    document.addEventListener("focusin", function (event) {
        var body = windowBodyOf(event.target);
        if (body && entryFor(body)) activeRoot = body;
    }, true);
    document.addEventListener("pointerdown", function (event) {
        var body = windowBodyOf(event.target);
        if (body && entryFor(body)) activeRoot = body;
    }, true);

    window.gbEditorCsrfHeaders = csrfHeaders;
    window.GBEditorRuntime = {
        scriptRoot: scriptRoot,
        resolveRoot: resolveRoot,
        windowIdOf: windowIdOf,
        mount: mount,
        entryFor: entryFor,
        onCleanup: onCleanup,
        trackTimeout: trackTimeout,
        untrackTimeout: untrackTimeout,
        trackInterval: trackInterval,
        listen: listen,
        cleanupRoot: cleanupRoot,
        cleanupWindow: cleanupWindow,
        isAlive: isAlive,
        setActiveRoot: setActiveRoot,
        activeRoot: function () { return activeRoot || resolveRoot(); },
        csrfHeaders: csrfHeaders,
        list: function () { return entries.slice(); }
    };
})(window, document);
