"use strict";
(function() {
    var root = document.currentScript?.closest(".gb-brazil-app") || document.querySelector(".gb-brazil-app");
    if (!root) return;
    function getTabs() {
        return Array.prototype.slice.call(root.querySelectorAll('#tax-tabs [data-tab-trigger]'));
    }
    function activateTab(btn) {
        var tabs = getTabs();
        tabs.forEach(function(b) {
            var isActive = b === btn;
            b.classList.toggle("active", isActive);
            b.setAttribute("aria-selected", isActive ? "true" : "false");
            b.tabIndex = isActive ? 0 : -1;
        });
        var panel = btn.getAttribute("data-panel");
        var main = root.querySelector("#gb-brazil-content");
        var validators = root.querySelector("#gb-validators");
        if (panel === "validators") {
            if (main) main.hidden = true;
            if (validators) {
                validators.hidden = false;
                validators.setAttribute("aria-labelledby", btn.id || "tax-tabs");
            }
        } else {
            if (main) {
                main.hidden = false;
                if (btn.id) main.setAttribute("aria-labelledby", btn.id);
            }
            if (validators) validators.hidden = true;
        }
        var strip = btn.parentElement;
        var item = btn.getBoundingClientRect();
        var bounds = strip.getBoundingClientRect();
        if (item.left < bounds.left) strip.scrollLeft += item.left - bounds.left - 3;
        else if (item.right > bounds.right) strip.scrollLeft += item.right - bounds.right + 3;
    }
    root.addEventListener("click", function(e) {
        var t = e.target.closest("#tax-tabs [data-tab-trigger]");
        if (t) activateTab(t);
    });
    root.addEventListener("keydown", function(e) {
        var current = e.target.closest("#tax-tabs [data-tab-trigger]");
        if (!current) return;
        var tabs = getTabs();
        var idx = tabs.indexOf(current);
        if (idx === -1) return;
        var next = null;
        if (e.key === "ArrowRight") next = tabs[(idx + 1) % tabs.length];
        else if (e.key === "ArrowLeft") next = tabs[(idx - 1 + tabs.length) % tabs.length];
        else if (e.key === "Home") next = tabs[0];
        else if (e.key === "End") next = tabs[tabs.length - 1];
        if (next) {
            e.preventDefault();
            next.click();
            next.focus({ preventScroll: true });
        }
    });

    // #3363 — fragment fetches that fail used to leave the previous tab body
    // (or the initial "Loading…") on screen with no explanation. Name the
    // failure in the content region and offer a retry that re-issues the
    // active tab's request.
    function tr(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function activeTabHx() {
        var active = getTabs().filter(function (b) { return b.classList.contains("active"); })[0];
        return active ? active.getAttribute("hx-get") : "/suite/brazil/fragments/dashboard";
    }

    function staleRequest(detail) {
        var path = detail?.requestConfig?.path;
        return path && path.startsWith("/suite/brazil/fragments/") && path !== activeTabHx();
    }

    root.addEventListener("htmx:beforeSwap", function (event) {
        var detail = event.detail;
        if (detail?.target?.id === "gb-brazil-content" && staleRequest(detail)) {
            detail.shouldSwap = false;
        }
    });

    function showServiceError() {
        var main = root.querySelector("#gb-brazil-content");
        if (!main) return;
        main.innerHTML = "";
        var box = document.createElement("div");
        box.className = "gb-empty";
        box.setAttribute("role", "status");
        box.setAttribute("aria-live", "polite");
        var text = document.createElement("p");
        text.textContent = tr("brazil-service-unavailable", "The tax service did not answer. Nothing was submitted.");
        var retry = document.createElement("button");
        retry.type = "button";
        retry.className = "gb-btn gb-btn-primary";
        retry.textContent = tr("action-retry", "Try again");
        retry.addEventListener("click", function () {
            var url = activeTabHx();
            if (window.htmx && typeof window.htmx.ajax === "function") {
                window.htmx.ajax("GET", url, { target: "#gb-brazil-content", swap: "innerHTML" });
            }
        });
        box.appendChild(text);
        box.appendChild(retry);
        main.appendChild(box);
    }

    root.addEventListener("htmx:responseError", function (event) {
        var target = event.detail && event.detail.target;
        if (target && target.id === "gb-brazil-content" && !staleRequest(event.detail)) showServiceError();
    });
    root.addEventListener("htmx:sendError", function (event) {
        var target = event.detail && event.detail.target;
        if (target && target.id === "gb-brazil-content" && !staleRequest(event.detail)) showServiceError();
    });

    (function init() {
        var tabs = getTabs();
        if (!tabs.length) return;
        var active = tabs.filter(function(b){ return b.classList.contains('active') || b.getAttribute('aria-selected') === 'true'; })[0] || tabs[0];
        activateTab(active);
    })();
})();
