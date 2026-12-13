"use strict";
/* Session tab bar with connection state (#3491), split from terminal.js. */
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
            node.setAttribute("role", "tab");
            node.setAttribute("aria-selected", index === app.active ? "true" : "false");
            node.tabIndex = index === app.active ? 0 : -1;
            node.dataset.tab = String(index);
            node.title = tab.label + " — " + stateText(tab.state);
            var dot = document.createElement("span");
            dot.className = "botcoder-term-state-dot";
            dot.setAttribute("aria-hidden", "true");
            node.appendChild(dot);
            var label = document.createElement("span");
            label.className = "botcoder-term-tab-label";
            label.textContent = tab.label;
            node.appendChild(label);
            var close = document.createElement("button");
            close.type = "button";
            close.className = "botcoder-term-tab-close";
            close.textContent = "\u00d7";
            close.setAttribute("aria-label", t("terminal-close-tab", "Close tab"));
            close.setAttribute("data-i18n-aria-label", "terminal-close-tab");
            close.addEventListener("click", function (event) {
                event.stopPropagation();
                app.closeTab(index);
            });
            node.appendChild(close);
            node.addEventListener("click", function () { app.switchTab(index); });
            node.addEventListener("keydown", function (event) {
                if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    app.switchTab(index);
                } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
                    event.preventDefault();
                    app.switchTab(Math.max(0, Math.min(app.tabs.length - 1,
                        index + (event.key === "ArrowRight" ? 1 : -1))));
                }
            });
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
            add.textContent = "+";
            add.addEventListener("click", function () { app.addTab(); });
            tabsEl.appendChild(add);
        }
    }

    window.GBTerminalTabsView = { render: render, stateText: stateText };
})(window);
