"use strict";


(function () {
    var OPS_REFRESH_MS = 60000;
    var currentWindow = "60";
    var timer = null;

    function panels() {
        return Array.prototype.slice.call(
            document.querySelectorAll(".ops-panel-slot"),
        );
    }

    function isOperationsVisible() {
        var pane = document.getElementById("analytics-operations-pane");
        return !!pane && pane.classList.contains("active");
    }

    function urlFor(panel) {
        var base = panel.getAttribute("data-ops-url") || "";
        if (panel.getAttribute("data-ops-windowed") === "1") {
            return base + "?window=" + encodeURIComponent(currentWindow);
        }
        return base;
    }

    function loadPanels() {
        if (!window.htmx) return;
        panels().forEach(function (panel) {
            var url = urlFor(panel);
            panel.setAttribute("hx-get", url);
            htmx.ajax("GET", url, { target: panel, swap: "innerHTML" });
        });
    }

    window.setOpsWindow = function (value) {
        currentWindow = value || "60";
        if (isOperationsVisible()) loadPanels();
    };

    window.refreshOps = function () {
        if (isOperationsVisible()) loadPanels();
    };

    // #3363 — tabs are a real tablist: aria-selected and the roving tabindex
    // must follow the active tab, not just the CSS class.
    function syncTabs(target) {
        document.querySelectorAll(".analytics-tab").forEach(function (tab) {
            var active = tab.dataset.tab === target;
            tab.classList.toggle("active", active);
            tab.setAttribute("aria-selected", active ? "true" : "false");
            tab.tabIndex = active ? 0 : -1;
        });
    }

    function tabList() {
        var list = document.querySelector(".analytics-tabs");
        if (!list || list.dataset.gbKeyed === "1") return;
        list.dataset.gbKeyed = "1";
        list.addEventListener("keydown", function (event) {
            var tabs = Array.prototype.slice.call(list.querySelectorAll(".analytics-tab"));
            if (!tabs.length) return;
            var origin = event.target && typeof event.target.closest === "function"
                ? event.target.closest(".analytics-tab")
                : null;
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
            if (typeof window.showAnalyticsTab === "function") {
                window.showAnalyticsTab(next.dataset.tab);
            }
        });
    }

    window.showAnalyticsTab = function (name) {
        var target = name === "operations" ? "operations" : "product";
        syncTabs(target);
        tabList();
        var product = document.getElementById("analytics-product-pane");
        var operations = document.getElementById("analytics-operations-pane");
        if (product) product.classList.toggle("active", target === "product");
        if (operations) {
            operations.classList.toggle("active", target === "operations");
        }
        if (target === "operations") {
            loadPanels();
            startTimer();
        } else {
            stopTimer();
        }
    };

    window.showOpsPanel = function (panelId) {
        window.showAnalyticsTab("operations");
        var panel =
            document.getElementById(panelId + "-panel") ||
            document.getElementById(panelId);
        if (panel && panel.scrollIntoView) {
            panel.scrollIntoView({ behavior: "smooth", block: "start" });
        }
    };

    function startTimer() {
        stopTimer();
        timer = window.setInterval(function () {
            if (isOperationsVisible()) loadPanels();
        }, OPS_REFRESH_MS);
        window.__analyticsOpsTimer = timer;
    }

    function stopTimer() {
        if (timer !== null) {
            window.clearInterval(timer);
            timer = null;
        }
        window.__analyticsOpsTimer = null;
    }

    if (window.__analyticsOpsTimer) {
        window.clearInterval(window.__analyticsOpsTimer);
        window.__analyticsOpsTimer = null;
    }

    // #3363 — bind the tablist before the first click. Roving tabindex leaves
    // only the active tab in the tab order; without this listener the first
    // ArrowRight/Home/End press did nothing until a tab was clicked.
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", tabList);
    } else {
        tabList();
    }
})();
