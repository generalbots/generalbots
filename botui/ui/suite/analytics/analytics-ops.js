"use strict";
(function (window, document) {     // #4437 — one coordinator for every mounted Analytics dashboard. State is
    // kept per root (and in this closure), never in shared window globals, so
    // closing or switching one window never affects another Operations pane.
    if (window.GBAnalyticsOps && typeof window.GBAnalyticsOps.mount === "function") {         window.GBAnalyticsOps.mount();
        return; }
    var OPS_REFRESH_MS = 60000;
    var ROOT_SELECTOR = "[data-gb-app=analytics]";
    var PANEL_SELECTOR = ".ops-panel-slot";
    var CONTROLLER_KEY = "__gbAnalyticsOpsController";
    var lastRoot = null;
    function logError(error, where) {         if (window.gbLogError) window.gbLogError(error, where);
        else if (window.console && typeof window.console.error === "function") window.console.error(where, error); }
    function connected(node) {         if (!node || node.isConnected === false) return false;
        if (node.isConnected === true) return true;
        return typeof document.contains === "function" ? document.contains(node) : true; }
    function rootFromNode(node) {         if (!node) return null;
        return node.matches && node.matches(ROOT_SELECTOR) ? node : (node.closest ? node.closest(ROOT_SELECTOR) : null); }
    function rootsInDocument() { return Array.prototype.slice.call((document.querySelectorAll && document.querySelectorAll(ROOT_SELECTOR)) || []); }
    function ancestorWindowId(root) {         var node = root;
        while (node && node.nodeType === 1) {             var id = typeof node.id === "string" && node.id ? node.id
                : (node.getAttribute ? node.getAttribute("id") || "" : "");
            if (id.indexOf("window-body-") === 0) return id.slice("window-body-".length);
            if (id.indexOf("window-") === 0) return id.slice("window-".length);
            node = node.parentNode; }
        return ""; }
    function instanceKeyFor(root) {         var key = "";
        if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") { key = window.GBAppLifecycle.instanceId(root) || ""; }
        if (!key) key = ancestorWindowId(root);
        if (!key && root && root.id) key = String(root.id);
        return key; }
    function byId(scope, id) { return scope && scope.querySelector ? scope.querySelector('[id="' + String(id).replace(/"/g, '\\"') + '"]') : null; }
    function paneOf(ctrl) {         if (ctrl.pane && ctrl.root.contains && ctrl.root.contains(ctrl.pane)) return ctrl.pane;
        ctrl.pane = ctrl.root.querySelector ? ctrl.root.querySelector("#analytics-operations-pane") : null;
        return ctrl.pane; }
    function panels(ctrl) {         var scope = paneOf(ctrl) || ctrl.root;
        return scope && scope.querySelectorAll ? Array.prototype.slice.call(scope.querySelectorAll(PANEL_SELECTOR)) : []; }
    function isPanelVisible(panel) {         if (!panel || !connected(panel) || panel.hidden === true) return false;
        return !(panel.hasAttribute && panel.hasAttribute("hidden")); }
    function isOperationsVisible(ctrl) { var pane = paneOf(ctrl); return !!pane && pane.classList.contains("active"); }
    function isAlive(ctrl) { return !!ctrl && !ctrl.disposed && connected(ctrl.root); }
    function isOperationsActive(ctrl) { return isAlive(ctrl) && ctrl.active && isOperationsVisible(ctrl); }
    function panelBelongs(ctrl, panel) {         if (!ctrl || !panel) return false;
        var root = rootFromNode(panel);
        if (root) return root === ctrl.root;
        var pane = paneOf(ctrl);
        if (pane && pane.contains && pane.contains(panel)) return true;
        return !!(ctrl.root && ctrl.root.contains && ctrl.root.contains(panel)); }
    function viableWindow(value) { return value === null || value === undefined || value === "" ? "60" : String(value); }
    function urlFor(ctrl, panel) {         var base = panel.getAttribute("data-ops-url") || "";
        if (panel.getAttribute("data-ops-windowed") !== "1") return base;
        return base + (base.indexOf("?") === -1 ? "?" : "&") + "window=" + encodeURIComponent(ctrl.windowValue); }
    function rememberRoot(root) { if (root && root[CONTROLLER_KEY]) lastRoot = root; }
    function pendingFor(ctrl, panel) {         for (var i = 0; i < ctrl.pending.length; i += 1) if (ctrl.pending[i].panel === panel) return ctrl.pending[i];
        return null; }
    function requestByXhr(ctrl, xhr) {         if (!xhr) return null;
        for (var i = 0; i < ctrl.requests.length; i += 1) if (ctrl.requests[i].xhr === xhr) return ctrl.requests[i];
        return null; }
    function latestForPanel(ctrl, panel) {         for (var i = ctrl.requests.length - 1; i >= 0; i -= 1) {             if (ctrl.requests[i].panel === panel && !ctrl.requests[i].settled) return ctrl.requests[i]; }
        return null; }
    function unboundForPanel(ctrl, panel) {         for (var i = ctrl.requests.length - 1; i >= 0; i -= 1) {             var req = ctrl.requests[i];
            if (req.panel === panel && !req.xhr && !req.settled) return req; }
        return null; }
    function panelForEvent(ctrl, event) {         var detail = event && event.detail ? event.detail : {};
        var elt = detail.elt || detail.target || (event && event.target);
        if (elt && elt.nodeType !== 1 && elt.parentElement) elt = elt.parentElement;
        if (!elt || elt.nodeType !== 1) return null;
        var panel = elt.matches && elt.matches(PANEL_SELECTOR) ? elt
            : (elt.closest ? elt.closest(PANEL_SELECTOR) : null);
        return panel && panelBelongs(ctrl, panel) ? panel : null; }
    function stripWindowParam(path) {         var hashIndex = path.indexOf("#");
        var base = hashIndex === -1 ? path : path.slice(0, hashIndex);
        var hash = hashIndex === -1 ? "" : path.slice(hashIndex);
        var queryIndex = base.indexOf("?");
        if (queryIndex === -1) return path;
        var query = base.slice(queryIndex + 1).split("&").filter(function (part) {             return !!part && part.split("=")[0] !== "window";
        });
        var result = base.slice(0, queryIndex);
        return (query.length ? result + "?" + query.join("&") : result) + hash; }
    function createRequest(ctrl, panel, windowValue) {         ctrl.requestSeq += 1;
        return {             panel: panel, panelId: panel.id || "", baseUrl: panel.getAttribute("data-ops-url") || "",
            window: viableWindow(windowValue), generation: ctrl.generation, token: ctrl.requestSeq,
            xhr: null, invalidated: false, settled: false,
        }; }
    function removePending(ctrl, req) {         var index = ctrl.pending.indexOf(req);
        if (index !== -1) ctrl.pending.splice(index, 1); }
    function cleanupBusy(ctrl, req) {         if (req && req.panel && !pendingFor(ctrl, req.panel) && req.panel.removeAttribute) { req.panel.removeAttribute("aria-busy"); } }
    function removeRequest(ctrl, req) {         if (!req) return;
        removePending(ctrl, req);
        var index = ctrl.requests.indexOf(req);
        if (index !== -1) ctrl.requests.splice(index, 1);
        cleanupBusy(ctrl, req); }
    function responseMatches(ctrl, req) {         if (!req || req.invalidated || req.settled || !ctrl || ctrl.disposed) return false;
        if (!connected(ctrl.root) || !ctrl.active || !isOperationsVisible(ctrl)) return false;
        if (req.generation !== ctrl.generation || req.window !== ctrl.windowValue) return false;
        if (latestForPanel(ctrl, req.panel) !== req || !panelBelongs(ctrl, req.panel)) return false;
        if ((req.panel.getAttribute("data-ops-url") || "") !== req.baseUrl) return false;
        return (req.panel.id || "") === req.panelId; }
    function invalidateRequests(ctrl) {         ctrl.generation += 1;
        var pending = ctrl.pending.slice();
        ctrl.pending = [];
        ctrl.requests.forEach(function (req) { if (!req.settled) req.invalidated = true; });
        pending.forEach(function (req) {             req.invalidated = true;
            if (req.xhr && typeof req.xhr.abort === "function") {                 try { req.xhr.abort(); } catch (error) { logError(error, "analytics-ops.abort"); } }
            cleanupBusy(ctrl, req);
        }); }
    function startPanelRequest(ctrl, panel) {         if (!window.htmx || typeof window.htmx.ajax !== "function" || !panel.getAttribute("data-ops-url")) return;
        var req = createRequest(ctrl, panel, ctrl.windowValue);
        ctrl.pending.push(req);
        ctrl.requests.push(req);
        var url = urlFor(ctrl, panel);
        panel.setAttribute("hx-get", url);
        panel.setAttribute("aria-busy", "true");
        var result;
        // HTMX queues requests by source. Using the default body here drops
        // intermediate panels and mixes the queues of independent windows.
        try { result = window.htmx.ajax("GET", url, { source: panel, target: panel, swap: "innerHTML" }); }
        catch (error) { logError(error, "analytics-ops.request"); removeRequest(ctrl, req); return; }
        if (result && typeof result.then === "function") {             var clearUnbound = function (error) {                 if (error) logError(error, "analytics-ops.request");
                if (!req.xhr && !req.settled) removeRequest(ctrl, req);
            };
            result.then(function () { clearUnbound(null); }, clearUnbound); } }
    function loadPanels(ctrl) {         if (!isOperationsActive(ctrl) || !window.htmx || typeof window.htmx.ajax !== "function") return;
        panels(ctrl).forEach(function (panel) {             if (isPanelVisible(panel) && !pendingFor(ctrl, panel)) startPanelRequest(ctrl, panel);
        }); }
    function stopTimer(ctrl) {         if (ctrl.timer === null || ctrl.timer === undefined) return;
        var clear = typeof window.clearInterval === "function" ? window.clearInterval
            : (typeof clearInterval === "function" ? clearInterval : null);
        if (clear) clear(ctrl.timer);
        ctrl.timer = null; }
    function startTimer(ctrl) {         if (!isAlive(ctrl) || ctrl.timer !== null) return;
        var schedule = typeof window.setInterval === "function" ? window.setInterval
            : (typeof setInterval === "function" ? setInterval : null);
        if (!schedule) return;
        ctrl.timer = schedule(function () {             if (!isAlive(ctrl)) { disposeController(ctrl); return; }
            if (!isOperationsActive(ctrl)) { stopTimer(ctrl); return; }
            loadPanels(ctrl);
        }, OPS_REFRESH_MS); }
    function setWindow(ctrl, value) {         if (!ctrl || ctrl.disposed) return;
        if (!isAlive(ctrl)) { disposeController(ctrl); return; }
        rememberRoot(ctrl.root);
        var next = viableWindow(value);
        var pane = paneOf(ctrl);
        var select = pane ? byId(pane, "opsWindow") : null;
        if (select && select.value !== next) select.value = next;
        if (next === ctrl.windowValue) { if (ctrl.active) loadPanels(ctrl); return; }
        ctrl.windowValue = next;
        invalidateRequests(ctrl);
        if (ctrl.active) loadPanels(ctrl); }
    function refresh(ctrl) {         if (!ctrl || ctrl.disposed) return;
        if (!isAlive(ctrl)) { disposeController(ctrl); return; }
        rememberRoot(ctrl.root);
        if (isOperationsActive(ctrl)) loadPanels(ctrl); }
    // #3363 — tabs are a real tablist: aria-selected and the roving tabindex
    // must follow the active tab, not just the CSS class.
    function syncTabs(ctrl, target) {         var tabs = ctrl.root.querySelectorAll ? ctrl.root.querySelectorAll(".analytics-tab") : [];
        Array.prototype.forEach.call(tabs, function (tab) {             var active = tab.dataset.tab === target;
            tab.classList.toggle("active", active);
            tab.setAttribute("aria-selected", active ? "true" : "false");
            tab.tabIndex = active ? 0 : -1;
        }); }
    function listen(ctrl, target, type, handler, capture) {         if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, capture);
        ctrl.listeners.push({ target: target, type: type, handler: handler, capture: capture }); }
    function bindTabs(ctrl) {         if (ctrl.tabList) return;
        var list = ctrl.root.querySelector ? ctrl.root.querySelector(".analytics-tabs") : null;
        if (!list || (list.dataset && list.dataset.gbKeyed === "1")) return;
        if (list.dataset) list.dataset.gbKeyed = "1";
        ctrl.tabList = list;
        ctrl.tabHandler = function (event) {             var tabs = Array.prototype.slice.call(list.querySelectorAll(".analytics-tab"));
            if (!tabs.length) return;
            var origin = event.target && typeof event.target.closest === "function"
                ? event.target.closest(".analytics-tab") : null;
            var index = tabs.indexOf(origin);
            if (index === -1) return;
            var next = null;
            if (event.key === "ArrowRight") next = tabs[(index + 1) % tabs.length];
            else if (event.key === "ArrowLeft") next = tabs[(index - 1 + tabs.length) % tabs.length];
            else if (event.key === "Home") next = tabs[0];
            else if (event.key === "End") next = tabs[tabs.length - 1];
            if (!next) return;
            event.preventDefault();
            next.focus();
            rememberRoot(ctrl.root);
            if (typeof window.showAnalyticsTab === "function") { window.showAnalyticsTab(next.dataset.tab); }
        };
        listen(ctrl, list, "keydown", ctrl.tabHandler, false); }
    function showTab(ctrl, name) {         if (!ctrl || ctrl.disposed) return;
        if (!isAlive(ctrl)) { disposeController(ctrl); return; }
        rememberRoot(ctrl.root);
        var target = name === "operations" ? "operations" : "product";
        syncTabs(ctrl, target);
        bindTabs(ctrl);
        var product = byId(ctrl.root, "analytics-product-pane");
        var operations = paneOf(ctrl);
        if (product) product.classList.toggle("active", target === "product");
        if (operations) operations.classList.toggle("active", target === "operations");
        if (target === "operations") {             if (!ctrl.active) { ctrl.active = true; loadPanels(ctrl); }
            startTimer(ctrl);
        } else {             if (ctrl.active) { ctrl.active = false; invalidateRequests(ctrl); }
            stopTimer(ctrl); } }
    function showOpsPanelFor(ctrl, panelId) {         if (!ctrl || !panelId) return;
        showTab(ctrl, "operations");
        if (ctrl.disposed) return;
        var scope = paneOf(ctrl) || ctrl.root;
        var panel = byId(scope, panelId + "-panel") || byId(scope, panelId);
        if (panel && panel.scrollIntoView) panel.scrollIntoView({ behavior: "smooth", block: "start" }); }
    function onRootClick(ctrl, event) {         if (!ctrl || ctrl.disposed) return;
        if (!isAlive(ctrl)) { disposeController(ctrl); return; }
        var target = event && event.target;
        if (target && target.nodeType !== 1 && target.parentElement) target = target.parentElement;
        if (!target || typeof target.closest !== "function") return;
        rememberRoot(ctrl.root);
        var tab = target.closest(".analytics-tab");
        if (tab && ctrl.root.contains && ctrl.root.contains(tab)) { showTab(ctrl, tab.dataset.tab); return; }
        if (target.closest(".ops-toolbar .btn-refresh")) {             if (typeof event.preventDefault === "function") event.preventDefault();
            refresh(ctrl);
            return; }
        var panelLink = target.closest(".ops-panel-link");
        if (!panelLink) return;
        var href = panelLink.getAttribute("href") || "";
        var id = href.charAt(0) === "#" ? href.slice(1) : "";
        if (!id) {             var match = /showOpsPanel\('([^']+)'/.exec(panelLink.getAttribute("onclick") || "");
            if (match) id = match[1]; }
        if (id) {             if (typeof event.preventDefault === "function") event.preventDefault();
            showOpsPanelFor(ctrl, id); } }
    function onRootChange(ctrl, event) {         if (!ctrl || ctrl.disposed) return;
        if (!isAlive(ctrl)) { disposeController(ctrl); return; }
        var target = event && event.target;
        if (!target || target.nodeType !== 1) return;
        rememberRoot(ctrl.root);
        var picker = target.closest ? target.closest("#opsWindow") : null;
        if (!picker && target.closest && target.closest(".ops-toolbar")
            && target.tagName && target.tagName.toLowerCase() === "select") picker = target;
        if (picker) setWindow(ctrl, picker.value); }
    function onConfigRequest(ctrl, event) {         var panel = panelForEvent(ctrl, event);
        if (!panel || !event.detail || panel.getAttribute("data-ops-windowed") !== "1") return;
        var req = pendingFor(ctrl, panel) || latestForPanel(ctrl, panel);
        var win = req ? req.window : ctrl.windowValue;
        if (event.detail.parameters) event.detail.parameters.window = win;
        if (typeof event.detail.path === "string" && event.detail.path.indexOf("window=") !== -1) { event.detail.path = stripWindowParam(event.detail.path); } }
    function onBeforeRequest(ctrl, event) {         var panel = panelForEvent(ctrl, event);
        if (!panel) return;
        var detail = event.detail || {};
        var xhr = detail.xhr || null;
        var req = pendingFor(ctrl, panel) || unboundForPanel(ctrl, panel);
        if (!req) {             var params = detail.requestConfig && detail.requestConfig.parameters
                ? detail.requestConfig.parameters : (detail.parameters || {});
            req = createRequest(ctrl, panel, params.window || ctrl.windowValue);
            ctrl.pending.push(req);
            ctrl.requests.push(req); }
        if (xhr) req.xhr = xhr;
        panel.setAttribute("aria-busy", "true"); }
    function onBeforeSwap(ctrl, event) {         var detail = event.detail || {};
        var xhr = detail.xhr || null;
        var req = requestByXhr(ctrl, xhr);
        if (!req && xhr) {             var panel = panelForEvent(ctrl, event);
            var pending = panel ? pendingFor(ctrl, panel) : null;
            if (pending && !pending.xhr) { pending.xhr = xhr; req = pending; }
            else if (pending && pending.xhr && pending.xhr !== xhr) {                 detail.shouldSwap = false;
                if (typeof event.preventDefault === "function") event.preventDefault();
                return; } }
        if (!req) {             if (xhr && panelForEvent(ctrl, event) && !pendingFor(ctrl, panelForEvent(ctrl, event))) {                 if (event.detail) event.detail.shouldSwap = false;
                if (typeof event.preventDefault === "function") event.preventDefault(); }
            return; }
        if (!responseMatches(ctrl, req)) {             if (event.detail) event.detail.shouldSwap = false;
            if (typeof event.preventDefault === "function") event.preventDefault(); } }
    function onAfterSwap(ctrl, event) {         var req = requestByXhr(ctrl, (event.detail || {}).xhr || null);
        if (!req || !responseMatches(ctrl, req)) return;
        req.settled = true;
        removePending(ctrl, req);
        cleanupBusy(ctrl, req); }
    function onAfterRequest(ctrl, event) {         var req = requestByXhr(ctrl, (event.detail || {}).xhr || null);
        if (!req) {             var panel = panelForEvent(ctrl, event);
            var pending = panel ? pendingFor(ctrl, panel) : null;
            if (pending && !pending.xhr) req = pending; }
        if (req) removeRequest(ctrl, req); }
    function onRequestError(ctrl, event) {         var req = requestByXhr(ctrl, (event.detail || {}).xhr || null);
        if (!req) {             var panel = panelForEvent(ctrl, event);
            req = panel ? pendingFor(ctrl, panel) : null; }
        if (req) removeRequest(ctrl, req); }
    function onWindowClose(ctrl, event) {         var id = event && event.detail && event.detail.id ? String(event.detail.id) : "";
        if (!id) return;
        if ((ctrl.disposeKey && id === ctrl.disposeKey)
            || (!ctrl.disposeKey && (id === "analytics" || id === "analytics-app"))) disposeController(ctrl); }
    function disposeController(ctrl) {         if (!ctrl || ctrl.disposed) return;
        ctrl.disposed = true;
        ctrl.active = false;
        stopTimer(ctrl);
        invalidateRequests(ctrl);
        ctrl.listeners.forEach(function (item) {             try { item.target.removeEventListener(item.type, item.handler, item.capture); }
            catch (error) { logError(error, "analytics-ops.unlisten"); }
        });
        ctrl.listeners = [];
        if (ctrl.tabList && ctrl.tabList.dataset) {             try { delete ctrl.tabList.dataset.gbKeyed; }
            catch (error) { logError(error, "analytics-ops.tabs"); } }
        if (ctrl.observer && typeof ctrl.observer.disconnect === "function") {             ctrl.observer.disconnect();
            ctrl.observer = null; }
        if (typeof ctrl.unregisterDispose === "function") {             try {                 if (window.GBAppLifecycle && typeof window.GBAppLifecycle.offDispose === "function"
                    && ctrl.disposeHandler) {                     window.GBAppLifecycle.offDispose(ctrl.disposeKey, ctrl.disposeHandler);
                } else ctrl.unregisterDispose();
            } catch (error) { logError(error, "analytics-ops.dispose"); }
            ctrl.unregisterDispose = null;
            ctrl.disposeHandler = null; }
        if (ctrl.root && ctrl.root[CONTROLLER_KEY] === ctrl) {             try { delete ctrl.root[CONTROLLER_KEY]; }
            catch (error) { logError(error, "analytics-ops.detach"); } }
        if (lastRoot === ctrl.root) lastRoot = null;
        ctrl.pending = [];
        ctrl.requests = [];
        ctrl.pane = null;
        ctrl.tabList = null;
        ctrl.tabHandler = null; }
    function createController(root) {         if (root[CONTROLLER_KEY]) return root[CONTROLLER_KEY];
        var ctrl = {             root: root, pane: null, active: false, windowValue: "60", timer: null,
            pending: [], requests: [], requestSeq: 0, generation: 0, disposed: false,
            listeners: [], tabList: null, tabHandler: null, observer: null,
            disposeKey: instanceKeyFor(root), disposeHandler: null, unregisterDispose: null,
        };
        root[CONTROLLER_KEY] = ctrl;
        var pane = paneOf(ctrl);
        var select = pane ? byId(pane, "opsWindow") : null;
        if (select && select.value) ctrl.windowValue = viableWindow(select.value);
        var bind = function (target, type, handler, capture) {             listen(ctrl, target, type, function (event) { handler(ctrl, event); }, capture);
        };
        bind(document, "htmx:configRequest", onConfigRequest, false);
        bind(document, "htmx:beforeRequest", onBeforeRequest, false);
        bind(document, "htmx:beforeSwap", onBeforeSwap, false);
        bind(document, "htmx:afterSwap", onAfterSwap, false);
        bind(document, "htmx:afterRequest", onAfterRequest, false);
        bind(document, "htmx:sendError", onRequestError, false);
        bind(document, "htmx:timeout", onRequestError, false);
        bind(document, "htmx:sendAbort", onRequestError, false);
        bind(document, "gb-window-close", onWindowClose, false);
        bind(root, "click", onRootClick, true);
        bind(root, "change", onRootChange, false);
        bindTabs(ctrl);
        if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function" && ctrl.disposeKey) {             ctrl.disposeHandler = function () { disposeController(ctrl); };
            ctrl.unregisterDispose = window.GBAppLifecycle.onDispose(ctrl.disposeKey, ctrl.disposeHandler); }
        if (typeof window.MutationObserver === "function") {             try {                 ctrl.observer = new window.MutationObserver(function () {                     if (!connected(ctrl.root)) disposeController(ctrl);
                });
                var observeTarget = document.body || document.documentElement;
                if (observeTarget) ctrl.observer.observe(observeTarget, { childList: true, subtree: true });
            } catch (error) {                 ctrl.observer = null;
                logError(error, "analytics-ops.observe"); } }
        return ctrl; }
    function ensureController(root) {         if (!root) return null;
        var existing = root[CONTROLLER_KEY];
        return existing && !existing.disposed ? existing : createController(root); }
    function explicitRoot(context) {         if (!context || context === window) return null;
        if (context === document) return document.body && document.body[CONTROLLER_KEY] ? document.body : null;
        if (context.nodeType === 1) {             if (context.matches && context.matches(ROOT_SELECTOR)) return context;
            if (context.closest) {                 var found = context.closest(ROOT_SELECTOR);
                if (found) return found; }
            if (context[CONTROLLER_KEY]) return context; }
        return null; }
    function resolveRoot(context) {         var explicit = explicitRoot(context);
        if (explicit) return explicit;
        var activeRoot = rootFromNode(document.activeElement);
        if (activeRoot) return activeRoot;
        if (lastRoot && lastRoot[CONTROLLER_KEY] && !lastRoot[CONTROLLER_KEY].disposed) return lastRoot;
        var roots = rootsInDocument();
        if (roots.length === 1) return roots[0];
        if (roots.length > 1) {             for (var i = 0; i < roots.length; i += 1) {                 var pane = roots[i].querySelector ? roots[i].querySelector("#analytics-operations-pane") : null;
                if (pane && pane.classList.contains("active")) return roots[i]; }
            return roots[0]; }
        return document.body && document.body[CONTROLLER_KEY] ? document.body : null; }
    function controllerFor(context) {         var root = resolveRoot(context);
        return root ? ensureController(root) : null; }
    function mount() {         var roots = rootsInDocument();
        if (roots.length) {             roots.forEach(function (root) { ensureController(root); });
            var body = document.body;
            if (body && body[CONTROLLER_KEY] && roots.indexOf(body) === -1) disposeController(body[CONTROLLER_KEY]);
            return; }
        var scriptRoot = document.currentScript ? rootFromNode(document.currentScript) : null;
        if (scriptRoot) { ensureController(scriptRoot); return; }
        var hasControls = document.querySelector
            && (document.querySelector("#analytics-operations-pane")
                || document.querySelector(".analytics-tabs")
                || document.querySelector(PANEL_SELECTOR));
        if (hasControls) {             var fallback = document.body || document.documentElement;
            if (fallback) ensureController(fallback); } }
    window.GBAnalyticsOps = {         mount: mount, resolveRoot: resolveRoot, controllerFor: controllerFor,
        dispose: function (context) { var ctrl = controllerFor(context); if (ctrl) disposeController(ctrl); },
        setWindow: function (value, context) { var ctrl = controllerFor(context); if (ctrl) setWindow(ctrl, value); },
        refresh: function (context) { var ctrl = controllerFor(context); if (ctrl) refresh(ctrl); },
        showTab: function (name, context) { var ctrl = controllerFor(context); if (ctrl) showTab(ctrl, name); },
    };
    window.setOpsWindow = function (value, context) {         var ctrl = controllerFor(context);
        if (ctrl) setWindow(ctrl, value);
    };
    window.refreshOps = function (context) {         var ctrl = controllerFor(context);
        if (ctrl) refresh(ctrl);
    };
    window.showAnalyticsTab = function (name, context) {         var ctrl = controllerFor(context);
        if (ctrl) showTab(ctrl, name);
    };
    window.showOpsPanel = function (panelId, context) {         var ctrl = controllerFor(context);
        if (ctrl) showOpsPanelFor(ctrl, panelId);
    };
    mount();
})(window, document);
