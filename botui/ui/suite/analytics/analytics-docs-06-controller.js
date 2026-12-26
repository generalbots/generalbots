"use strict";

(function () {
    var ns = window.AnalyticsDocs;
    if (!ns) return;

    var previousShowTab = window.showAnalyticsTab;
    var timer = null;
    var ticks = 0;
    var loading = false;
    var statusKind = "empty";

    function rootFor(context) {
        if (window.GBAnalyticsOps && typeof window.GBAnalyticsOps.resolveRoot === "function") {
            var resolved = window.GBAnalyticsOps.resolveRoot(context);
            if (resolved) return resolved;
        }
        if (context && context.closest) {
            var fromContext = context.closest("[data-gb-app=analytics]");
            if (fromContext) return fromContext;
        }
        var active = document.activeElement;
        if (active && active.closest) {
            var fromActive = active.closest("[data-gb-app=analytics]");
            if (fromActive) return fromActive;
        }
        return document;
    }

    function pane() {
        return document.getElementById("analytics-documents-pane");
    }

    function isVisible() {
        var element = pane();
        return !!element && element.classList.contains("active");
    }
    ns.isVisible = isVisible;

    function encode(value) {
        return encodeURIComponent(String(value == null ? "" : value));
    }

    function queryString() {
        var select = document.getElementById("timeRange");
        var range = select && ns.RANGES[select.value] ? select.value : "24h";
        var to = new Date();
        var from = new Date(to.getTime() - ns.RANGES[range] * 3600000);
        var parts = [
            "from=" + encode(from.toISOString()),
            "to=" + encode(to.toISOString()),
            "range=" + encode(range),
        ];
        ns.SCOPE_FIELDS.forEach(function (field) {
            var element = document.getElementById(field.id);
            if (element && element.value) parts.push(encode(field.param) + "=" + encode(element.value));
        });
        return parts.join("&");
    }

    function clearData() {
        ns.lastDisplay = {};
        ns.lastModel = null;
        ns.renderFreshness(null);
    }

    function showStatus(kind) {
        statusKind = kind;
        ns.setStatus(kind);
        ns.markAllTables(kind);
    }

    function load() {
        if (loading || !isVisible()) return;
        loading = true;
        showStatus("loading");

        fetch(ns.ENDPOINT + "?" + queryString(), {
            headers: { Accept: "application/json" },
            credentials: "same-origin",
        })
            .then(function (response) {
                if (response.status === 204) return null;
                if (!response.ok) throw new Error("analytics request failed");
                return response.json();
            })
            .then(function (payload) {
                var model = ns.normalize(payload);
                if (!model) {
                    clearData();
                    showStatus("empty");
                    return;
                }
                ns.render(model);
                statusKind = "ready";
            })
            .catch(function () {
                clearData();
                showStatus("error");
            })
            .then(function () {
                loading = false;
            });
    }
    ns.load = load;

    function stopTimer() {
        if (timer !== null) window.clearInterval(timer);
        timer = null;
        ticks = 0;
    }

    function startTimer() {
        stopTimer();
        timer = window.setInterval(function () {
            if (!isVisible()) {
                stopTimer();
                return;
            }
            ns.renderFreshness(ns.lastModel ? ns.lastModel.generatedAt : null);
            ticks += 1;
            if (ticks % 5 === 0) load();
        }, 60000);
    }

    function activate() {
        load();
        startTimer();
    }
    ns.activate = activate;

    function showTab(name, context) {
        var target = name === "documents" ? "documents" : name;
        var root = rootFor(context);
        var baseContext = context || (root && root !== document ? root : null);
        if (typeof previousShowTab === "function") {
            previousShowTab(target === "documents" ? "product" : target, baseContext);
        }
        var scope = root && root.querySelectorAll ? root : document;
        Array.prototype.forEach.call(scope.querySelectorAll(".analytics-tab"), function (tab) {
            var active = tab.getAttribute("data-tab") === target;
            tab.classList.toggle("active", active);
            tab.setAttribute("aria-selected", active ? "true" : "false");
            // #3363 — roving tabindex keeps the tablist keyboard-reachable.
            tab.tabIndex = active ? 0 : -1;
        });
        ["product", "operations", "documents"].forEach(function (id) {
            var element = scope.querySelector
                ? scope.querySelector("#analytics-" + id + "-pane")
                : document.getElementById("analytics-" + id + "-pane");
            if (element) element.classList.toggle("active", id === target);
        });
        if (target === "documents") activate();
        else stopTimer();
    }
    if (!window.__gbAnalyticsDocsTabBridge) {
        window.__gbAnalyticsDocsTabBridge = true;
        window.showAnalyticsTab = showTab;
    }

    function bindEvents() {
        if (window.__analyticsDocsBound) return;
        window.__analyticsDocsBound = true;

        document.addEventListener("change", function (event) {
            var target = event.target;
            if (!target) return;
            if (target.id === "timeRange" || target.getAttribute("data-docs-scope")) {
                if (isVisible()) load();
            }
        });

        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            if (target.closest("#docsRefresh") && isVisible()) load();
            if (target.closest("#docsExport") && isVisible()) ns.exportCsv();
        });

        window.addEventListener("localeChanged", function () {
            if (!isVisible()) return;
            if (statusKind === "ready" && ns.lastModel) ns.render(ns.lastModel);
            else showStatus(statusKind);
        });
    }

    function init() {
        bindEvents();
        if (isVisible()) activate();
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})();
