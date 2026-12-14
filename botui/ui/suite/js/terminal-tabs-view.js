"use strict";
/* Session tab bar with connection state (#3491), split from terminal.js.
 * #3597 — the tab selector and its close button are siblings, never nested. */
(function (window) {
    if (window.GBTerminalTabsView) return;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function stateText(state) {
        if (state === "connected") return t("terminal-state-connected", "Connected");
        if (state === "connecting") return t("terminal-state-connecting", "Connecting");
        if (state === "disconnected") return t("terminal-state-disconnected", "Disconnected");
        if (state === "unavailable") return t("terminal-state-unavailable", "Unavailable");
        return t("terminal-state-error", "Error");
    }

    function render(app) {
        var tabsEl = app.tabsEl;
        if (!tabsEl) return;
        tabsEl.innerHTML = "";
        app.tabs.forEach(function (tab, index) {
            var node = document.createElement("div");
            node.className = "botcoder-term-tab" + (index === app.active ? " active" : "") + " state-" + tab.state;
            node.setAttribute("role", "presentation");
            node.dataset.tab = String(index);
            var select = document.createElement("button");
            select.type = "button";
            select.className = "botcoder-term-tab-select";
            select.setAttribute("role", "tab");
            select.setAttribute("aria-selected", index === app.active ? "true" : "false");
            select.tabIndex = index === app.active ? 0 : -1;
            select.dataset.select = String(index);
            select.setAttribute("aria-keyshortcuts", "ArrowLeft ArrowRight Home End");
            select.title = tab.label + " — " + stateText(tab.state);
            var dot = document.createElement("span");
            dot.className = "botcoder-term-state-dot";
            dot.setAttribute("aria-hidden", "true");
            select.appendChild(dot);
            var label = document.createElement("span");
            label.className = "botcoder-term-tab-label";
            label.textContent = tab.label;
            select.appendChild(label);
            select.addEventListener("click", function () { app.switchTab(index); });
            select.addEventListener("keydown", function (event) {
                var next = null;
                if (event.key === "ArrowRight") next = Math.min(app.tabs.length - 1, index + 1);
                else if (event.key === "ArrowLeft") next = Math.max(0, index - 1);
                else if (event.key === "Home") next = 0;
                else if (event.key === "End") next = app.tabs.length - 1;
                if (next === null) return;
                event.preventDefault();
                app.switchTab(next, false);
                app.focusTab(next);
            });
            node.appendChild(select);
            var close = document.createElement("button");
            close.type = "button";
            close.className = "botcoder-term-tab-close";
            close.textContent = "\u00d7";
            close.setAttribute("aria-keyshortcuts", "Control+W");
            close.setAttribute("aria-label",
                t("terminal-end-session", "End session and close tab") + " " + (index + 1));
            close.title = t("terminal-end-session", "End session and close tab") + " " + (index + 1);
            close.addEventListener("click", function (event) {
                event.stopPropagation();
                app.closeTab(index);
            });
            node.appendChild(close);
            tabsEl.appendChild(node);
        });
        if (app.tabs.length < app.maxTabs) {
            var add = document.createElement("button");
            add.type = "button";
            add.className = "botcoder-term-tab-add";
            add.id = "termNewTab";
            add.title = t("terminal-new-tab-shortcut", "New terminal (Ctrl+T)");
            add.setAttribute("aria-label", t("terminal-new-tab", "New tab"));
            add.setAttribute("data-i18n-aria-label", "terminal-new-tab");
            add.setAttribute("aria-keyshortcuts", "Control+T");
            add.textContent = "+";
            add.addEventListener("click", function () { app.addTab(); });
            tabsEl.appendChild(add);
        }
    }

    window.GBTerminalTabsView = { render: render, stateText: stateText };
})(window);
