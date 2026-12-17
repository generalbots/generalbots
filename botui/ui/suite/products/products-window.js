/* #4400 — window-instance ownership helpers shared by Products modules.
   Every Products callback binds to the mounted window root and registers one
   idempotent disposer with GBAppLifecycle for its exact owning instance. */
(function () {
    "use strict";

    function windowRootFor(node) {
        if (!node || node.nodeType !== 1 || !node.closest) return null;
        return node.closest(".window-element, .window-element-glass, .window");
    }

    function contentRootFor(node) {
        if (!node || node.nodeType !== 1 || !node.closest) return null;
        return node.closest(".gb-window-content");
    }

    function detectRoot() {
        var script = document.currentScript;
        var host = windowRootFor(script);
        if (host) return host;
        var content = contentRootFor(script);
        if (content) return content;
        var containers = document.querySelectorAll ? document.querySelectorAll(".products-container") : [];
        for (var i = containers.length - 1; i >= 0; i -= 1) {
            var container = containers[i];
            if (!container || container.isConnected === false) continue;
            var owner = windowRootFor(container) || contentRootFor(container);
            if (owner) return owner;
            if (container.parentElement) return container.parentElement;
            return container;
        }
        return document;
    }

    function rootForNode(node) {
        if (!node || node.nodeType === 9) return null;
        var el = node.nodeType === 1 ? node : node.parentElement;
        if (!el || !el.closest) return null;
        return windowRootFor(el) || contentRootFor(el);
    }

    function byId(root, id) {
        if (root && root !== document && typeof root.querySelector === "function") {
            var found = root.querySelector('[id="' + id + '"]');
            if (found) return found;
        }
        return document.getElementById ? document.getElementById(id) : null;
    }

    function isLiveRoot(root) {
        if (!root) return false;
        if (root.isConnected === false) return false;
        if (root.isConnected === true) return true;
        if (root === document || root === document.body || root === document.documentElement) return true;
        if (typeof document.contains === "function") return document.contains(root);
        return true;
    }

    function registerDispose(root, dispose) {
        var instance = "";
        if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
            instance = String(window.GBAppLifecycle.instanceId(root) || "");
        }
        if (!instance && root && root.id) instance = String(root.id).replace(/^window-/, "");
        if (!instance || !window.GBAppLifecycle || typeof window.GBAppLifecycle.onDispose !== "function") {
            return function () {};
        }
        var called = false;
        function wrapped() {
            if (called) return;
            called = true;
            dispose();
        }
        var off = window.GBAppLifecycle.onDispose(instance, wrapped);
        return function () {
            if (called) return;
            called = true;
            if (typeof off === "function") off();
        };
    }

    window.GBProductsWindow = {
        windowRootFor: windowRootFor,
        contentRootFor: contentRootFor,
        detectRoot: detectRoot,
        rootForNode: rootForNode,
        byId: byId,
        isLiveRoot: isLiveRoot,
        registerDispose: registerDispose
    };
})();
