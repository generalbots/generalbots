"use strict";
(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function clearFilters(root) {
        var state = namespace.getState(root);
        state.search = "";
        state.category = "all";
        state.statusFilter = "all";
        var search = root.querySelector("[data-search]");
        search.value = "";
        root.querySelectorAll("[data-status]").forEach(function (button) {
            button.setAttribute("aria-pressed", String(button.dataset.status === "all"));
        });
        namespace.renderExplore(root);
        search.focus();
    }

    function setCategory(root, value, focusTab) {
        var state = namespace.getState(root);
        state.category = value;
        state.exploreTouched = true;
        namespace.renderExplore(root);
        if (focusTab) {
            var selected = root.querySelector('[data-category][aria-selected="true"]');
            selected.focus();
            selected.scrollIntoView({ block: "nearest", inline: "nearest" });
        }
    }

    function handleAction(root, action, button) {
        var state = namespace.getState(root);
        if (action === "refresh") {
            if (state.activeTab === "connected") {
                namespace.loadConnected(root);
            } else {
                namespace.loadCatalog(root);
            }
        } else if (action === "refresh-connected" || action === "retry-connected") {
            namespace.loadConnected(root);
        } else if (action === "refresh-sources" || action === "retry-sources") {
            namespace.loadSources(root);
        } else if (action === "mcp-toggle" && button && button.dataset.mcpName) {
            namespace.toggleMcpServer(root, button.dataset.mcpName, button.dataset.mcpEnabled === "true");
        } else if (action === "mcp-remove" && button && button.dataset.mcpName) {
            if (typeof namespace.removeMcpServer === "function") {
                namespace.removeMcpServer(root, button.dataset.mcpName);
            }
        } else if (action === "retry-catalog") {
            namespace.loadCatalog(root);
        } else if (action === "show-all-providers") {
            namespace.showAllProviders(root);
        } else if (action === "clear-filters") {
            clearFilters(root);
        } else if (action === "show-explore") {
            namespace.setTab(root, "explore", true);
        } else if (action === "close-details") {
            namespace.closeDetails(root);
        } else if (action === "retry-detail" && state.selectedProviderId) {
            namespace.openDetails(root, state.selectedProviderId);
        } else if (action === "test-connection" && button && button.dataset.connectionId) {
            namespace.testConnection(root, button.dataset.connectionId, button);
        } else if (action === "rotate-connection" && button && button.dataset.connectionId) {
            if (typeof namespace.openRotateConnection === "function") {
                namespace.openRotateConnection(root, button.dataset.connectionId, button.dataset.providerSlug || "");
            } else {
                announce(root, "Rotate action is unavailable");
            }
        } else if (action === "revoke-connection" && button && button.dataset.connectionId) {
            namespace.revokeConnection(root, button.dataset.connectionId);
        } else if (action === "sync-connection" && button && button.dataset.connectionId) {
            namespace.syncConnection(root, button.dataset.connectionId, button);
        } else if (action === "start-banking-consent" && button && button.dataset.connectionId) {
            if (typeof namespace.startBankingConsent === "function") {
                namespace.startBankingConsent(root, button.dataset.connectionId, button.dataset.bankingMode || "authorize", button);
            }
        } else if (action === "revoke-banking-consent" && button && button.dataset.connectionId) {
            if (typeof namespace.revokeBankingConsent === "function") {
                namespace.revokeBankingConsent(root, button.dataset.connectionId);
            }
        } else if (action === "cancel-connect" && button) {
            var form = button.closest("[data-connect-form]");
            if (typeof namespace.cancelConnectForm === "function") {
                namespace.cancelConnectForm(root, form);
            }
        }
    }

    function handleClick(root, event) {
        var tab = event.target.closest("[data-tab]");
        if (tab && root.contains(tab)) {
            namespace.setTab(root, tab.dataset.tab, false);
            return;
        }
        var chip = event.target.closest("[data-source]");
        if (chip && root.contains(chip)) {
            namespace.setSource(root, chip.dataset.source);
            return;
        }
        var actionButton = event.target.closest("[data-action]");
        if (actionButton && root.contains(actionButton)) {
            handleAction(root, actionButton.dataset.action, actionButton);
            return;
        }
        var status = event.target.closest("[data-status]");
        if (status && root.contains(status)) {
            var statusState = namespace.getState(root);
            statusState.statusFilter = status.dataset.status;
            statusState.exploreTouched = true;
            root.querySelectorAll("[data-status]").forEach(function (button) {
                button.setAttribute("aria-pressed", String(button === status));
            });
            namespace.renderExplore(root);
            return;
        }
        var category = event.target.closest("[data-category]");
        if (category && root.contains(category)) {
            setCategory(root, category.dataset.category, true);
            return;
        }
        var view = event.target.closest("[data-view]");
        if (view && root.contains(view)) {
            var viewState = namespace.getState(root);
            viewState.view = view.dataset.view;
            root.querySelectorAll("[data-view]").forEach(function (button) {
                button.setAttribute("aria-pressed", String(button === view));
            });
            namespace.renderExplore(root);
            return;
        }
        var provider = event.target.closest("[data-provider-id]");
        if (provider && root.contains(provider)) {
            namespace.openDetails(root, provider.dataset.providerId);
            root.querySelector("[data-explore-notice]").innerHTML = "";
        }
    }

    function handleInput(root, event) {
        if (!event.target.matches("[data-search]")) {
            return;
        }
        var state = namespace.getState(root);
        state.search = event.target.value.trim();
        state.exploreTouched = true;
        namespace.renderExplore(root);
    }

    function handleTabKeys(root, event) {
        var current = event.target.closest("[data-tab]");
        if (!current || !root.contains(current)) {
            return;
        }
        var tabs = Array.from(root.querySelectorAll("[data-tab]"));
        var index = tabs.indexOf(current);
        var next = index;
        if (event.key === "ArrowRight") {
            next = (index + 1) % tabs.length;
        } else if (event.key === "ArrowLeft") {
            next = (index - 1 + tabs.length) % tabs.length;
        } else if (event.key === "Home") {
            next = 0;
        } else if (event.key === "End") {
            next = tabs.length - 1;
        } else {
            return;
        }
        event.preventDefault();
        namespace.setTab(root, tabs[next].dataset.tab, true);
    }

    function handleCategoryTabKeys(root, event) {
        var current = event.target.closest("[data-category]");
        if (!current || !root.contains(current)) {
            return;
        }
        var tabs = Array.from(root.querySelectorAll("[data-category]"));
        var index = tabs.indexOf(current);
        var next = index;
        if (event.key === "ArrowRight") {
            next = (index + 1) % tabs.length;
        } else if (event.key === "ArrowLeft") {
            next = (index - 1 + tabs.length) % tabs.length;
        } else if (event.key === "Home") {
            next = 0;
        } else if (event.key === "End") {
            next = tabs.length - 1;
        } else {
            return;
        }
        event.preventDefault();
        setCategory(root, tabs[next].dataset.category, true);
    }

    function configureAria(root, state) {
        var tabs = Array.from(root.querySelectorAll("[data-tab]"));
        var selected = tabs.find(function (tab) { return tab.dataset.tab === state.activeTab; }) || tabs[0];
        tabs.forEach(function (tab) {
            var name = tab.dataset.tab;
            var panel = root.querySelector('[data-panel="' + name + '"]');
            tab.id = state.uid + "-tab-" + name;
            tab.setAttribute("aria-selected", String(tab === selected));
            tab.tabIndex = tab === selected ? 0 : -1;
            if (!panel) {
                tab.removeAttribute("aria-controls");
                return;
            }
            panel.id = state.uid + "-panel-" + name;
            panel.setAttribute("role", "tabpanel");
            panel.setAttribute("aria-labelledby", tab.id);
            if (typeof panel.hasAttribute !== "function" || !panel.hasAttribute("tabindex")) {
                panel.setAttribute("tabindex", "0");
            }
            tab.setAttribute("aria-controls", panel.id);
        });
        var panelNames = Array.from(root.querySelectorAll("[data-panel]")).map(function (panel) {
            return panel.dataset.panel;
        });
        if (panelNames.indexOf(state.activeTab) === -1 && selected) {
            state.activeTab = selected.dataset.tab;
        }
        var categoryPanel = root.querySelector("[data-category-panel]");
        if (categoryPanel) {
            categoryPanel.id = state.uid + "-category-panel";
            categoryPanel.setAttribute("role", "tabpanel");
            if (typeof categoryPanel.hasAttribute !== "function" || !categoryPanel.hasAttribute("tabindex")) {
                categoryPanel.setAttribute("tabindex", "0");
            }
        }
        var title = root.querySelector("[data-detail-title]");
        var detail = root.querySelector("[data-detail-panel]");
        if (title && detail) {
            title.id = state.uid + "-detail-title";
            detail.setAttribute("aria-labelledby", title.id);
        }
    }
    namespace.configureAria = configureAria;

    // #4411 — every per-root listener belongs to the exact catalog root. The
    // controller is removable, registered with the owning window instance and
    // stored in a WeakMap so detached roots are never retained globally.
    var rootControllers = namespace.rootControllers || new WeakMap();
    namespace.rootControllers = rootControllers;

    function rootInstanceId(root) {
        if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
            var id = window.GBAppLifecycle.instanceId(root);
            if (id) return String(id);
        }
        var host = root && typeof root.closest === "function"
            ? root.closest(".window-element, .window-element-glass, .window") : null;
        return host && host.id ? String(host.id).replace(/^window-/, "") : "";
    }

    function rootController(root) {
        var existing = rootControllers.get(root);
        if (existing && !existing.disposed) return existing;
        var controller = {
            disposed: false,
            listeners: [],
            unsubscribe: null,
            listen: function (target, type, handler, options) {
                if (controller.disposed || !target || typeof target.addEventListener !== "function") return;
                target.addEventListener(type, handler, options);
                controller.listeners.push({ target: target, type: type, handler: handler, options: options });
            },
            dispose: function () {
                if (controller.disposed) return;
                controller.disposed = true;
                if (typeof controller.unsubscribe === "function") {
                    try { controller.unsubscribe(); } catch (ignore) { /* already removed */ }
                    controller.unsubscribe = null;
                }
                controller.listeners.splice(0).reverse().forEach(function (entry) {
                    try { entry.target.removeEventListener(entry.type, entry.handler, entry.options); } catch (ignore) { /* detached */ }
                });
                if (rootControllers.get(root) === controller) rootControllers.delete(root);
                if (namespace.states && typeof namespace.states.delete === "function") namespace.states.delete(root);
                if (root && root.dataset) {
                    delete root.dataset.integrationsReady;
                    delete root.dataset.providerSourceReady;
                    delete root.dataset.connectedControlsReady;
                    delete root.dataset.accessPanelReady;
                    delete root.dataset.etlPanelReady;
                    delete root.dataset.fixtureReady;
                }
            }
        };
        var instance = rootInstanceId(root);
        if (instance && window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
            try { controller.unsubscribe = window.GBAppLifecycle.onDispose(instance, controller.dispose); } catch (ignore) {
                controller.unsubscribe = null;
            }
        } else if (instance) {
            controller.listen(document, "gb-window-close", function (event) {
                if (event && event.detail && String(event.detail.id) === instance) controller.dispose();
            });
        }
        rootControllers.set(root, controller);
        return controller;
    }

    namespace.ensureRootController = rootController;
    namespace.listenRoot = function (root, target, type, handler, options) {
        var controller = rootController(root);
        if (controller) controller.listen(target, type, handler, options);
    };
    namespace.disposeRoot = function (root) {
        var controller = root && rootControllers.get(root);
        if (controller) controller.dispose();
    };
    namespace.disposeRootsWithin = function (scope) {
        if (!scope) return;
        var selector = ".integrations-app[data-integrations-app]";
        if (typeof scope.matches === "function" && scope.matches(selector)) namespace.disposeRoot(scope);
        if (typeof scope.querySelectorAll === "function") {
            Array.prototype.forEach.call(scope.querySelectorAll(selector), function (root) {
                namespace.disposeRoot(root);
            });
        }
    };
    function rootIsLive(root, state) {
        var controller = rootControllers.get(root);
        if (!controller || controller.disposed || namespace.getState(root) !== state) return false;
        if (!root.dataset || root.dataset.integrationsReady !== "true") return false;
        if (typeof root.isConnected === "boolean") return root.isConnected;
        if (typeof document !== "undefined") {
            if (typeof document.contains === "function") return document.contains(root);
            if (document.documentElement && typeof document.documentElement.contains === "function") {
                return document.documentElement.contains(root);
            }
        }
        return true;
    }

    namespace.initializeRoot = function (root) {
        if (!root || (root.dataset && root.dataset.integrationsReady === "true")) {
            return;
        }
        rootController(root);
        root.dataset.integrationsReady = "true";
        try {
            start(root);
        } catch (error) {
            console.error("[integrations] initialization failed", error);
            try {
                namespace.renderCatalogUnavailable(root, error);
            } catch (fallbackError) {
                console.error("[integrations] fallback state failed", fallbackError);
            }
        }
    };

    function oauthReturn(root, state) {
        var params;
        try {
            params = new URLSearchParams(window.location.search || "");
        } catch (ignore) {
            return;
        }
        var outcome = params.get("integration");
        if (!outcome) return;
        var provider = params.get("oauth_provider") || "";
        var resumed = params.get("resumed") === "1";
        var notice = root.querySelector("[data-oauth-notice]");
        var message = outcome === "connected"
            ? (resumed
                ? t("integrations-oauth-resumed", "Authorization succeeded and the existing connection was updated; no duplicate was created.")
                : t("integrations-oauth-connected", "Authorization succeeded. Test the connection before the first import."))
            : outcome === "partial"
                ? t("integrations-oauth-partial", "Authorization returned a partial grant. No access was expanded.")
                : outcome === "denied"
                    ? t("integrations-oauth-cancelled", "Authorization was cancelled. No connection was added.")
                    : t("integrations-oauth-failed", "Authorization did not complete. The catalog was left unchanged.");
        if (notice) {
            notice.hidden = false;
            notice.textContent = message;
            notice.classList.toggle("is-error", outcome === "denied" || outcome === "failed" || outcome === "partial");
        }
        namespace.announce(root, message);
        if (outcome === "connected" && provider) {
            state.oauthProvider = provider;
        }
        ["integration", "oauth_provider", "resumed"].forEach(function (key) {
            params.delete(key);
        });
        try {
            var query = params.toString();
            window.history.replaceState({}, "", window.location.pathname + (query ? "?" + query : ""));
        } catch (ignore) { /* no history API */ }
    }

    function start(root) {
        var controller = rootController(root);
        function listen(target, type, handler, options) {
            controller.listen(target, type, handler, options);
        }
        var state = namespace.createState(root);
        state.connectedStatus = "idle";
        state.rotateTarget = null;
        state.statusFilter = "all";
        oauthReturn(root, state);
        namespace.syncStatusButtons(root, state);
        listen(window, "gb-preview-changed", function () {
            if (!rootIsLive(root, state)) return;
            var next = namespace.preferredStatusFilter(state.providers);
            if (state.statusFilter === next) return;
            state.statusFilter = next;
            namespace.syncStatusButtons(root, state);
            namespace.renderExplore(root);
        });
        configureAria(root, state);
        listen(root, "click", function (event) { handleClick(root, event); });
        listen(root, "input", function (event) { handleInput(root, event); });
        listen(root, "submit", function (event) {
            if (event.target.matches("[data-connect-form]")) {
                event.preventDefault();
                namespace.submitConnectForm(root, event.target);
            } else if (event.target.matches("[data-oauth-client-form]")) {
                event.preventDefault();
                namespace.saveOAuthClient(root, event.target);
            }
        });
        listen(root, "keydown", function (event) {
            namespace.trapDetailFocus(root, event);
            handleTabKeys(root, event);
            handleCategoryTabKeys(root, event);
            if (event.key === "Escape" && event.target.matches("[data-search]") && event.target.value) {
                clearFilters(root);
            }
        });
        namespace.renderConnectedLoading(root);
        namespace.applyExploreDeepLink(root, state);
        namespace.installExploreDeepLink(root);
        if (typeof namespace.installAccessPanel === "function") namespace.installAccessPanel(root);
        if (typeof namespace.installEtlPanel === "function") namespace.installEtlPanel(root);
        if (typeof namespace.installFixture === "function") namespace.installFixture(root);
        namespace.loadCatalog(root);
        namespace.fetchContext(root).then(function () { namespace.loadConnected(root); });
    }
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
