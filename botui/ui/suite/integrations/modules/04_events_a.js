"use strict";

(function (namespace) {
    function announce(root, message) {
        namespace.announce(root, message);
    }

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    // #3523 — after an OAuth return the setup guide is the next step, but the
    // detail panel can only show the connected four-step guide once both the
    // catalog and the connection list have arrived. Whichever request finishes
    // last consumes the pending provider, so the panel never renders the
    // disconnected guide for an account that is already connected.
    function openAfterOauth(root, state) {
        if (!state || !state.oauthProvider || state.catalogStatus !== "ready" ||
            state.connectedStatus !== "ready") {
            return;
        }
        var provider = state.oauthProvider;
        state.oauthProvider = "";
        if (typeof namespace.openDetails === "function") {
            namespace.openDetails(root, provider);
        }
    }

    function syncStatusButtons(root, state) {
        root.querySelectorAll("[data-status]").forEach(function (button) {
            button.setAttribute("aria-pressed", String(button.dataset.status === state.statusFilter));
        });
    }
    namespace.syncStatusButtons = syncStatusButtons;
    namespace.setTab = setTab;
    namespace.showAllProviders = showAllProviders;

    function showAllProviders(root) {
        var state = namespace.getState(root);
        state.statusFilter = "all";
        state.exploreTouched = true;
        syncStatusButtons(root, state);
        namespace.renderExplore(root);
        announce(root, "Showing all " + state.providers.length + " providers");
    }
    function csrfMessage(error) {
        if (error && (error.code === "CSRF_MISSING" || /CSRF token/i.test(String(error.message || "")))) {
            return "Security token missing. Reload this page and try again.";
        }
        return "";
    }

    function testFailureMessage(error) {
        var csrf = csrfMessage(error);
        if (csrf) return "Connection test failed: " + csrf;
        var status = error && typeof error.status === "number" ? error.status : 0;
        if (status === 503) return "Connection test failed: credential vault unavailable";
        if (status === 404) return "Connection test failed: connection no longer exists";
        return "Connection test failed";
    }
    function revokeFailureMessage(error) {
        var csrf = csrfMessage(error);
        if (csrf) return "Revoke failed: " + csrf;
        var status = error && typeof error.status === "number" ? error.status : 0;
        if (status === 503) return "Revoke incomplete: credential vault unavailable";
        if (status === 404) return "Revoke skipped: connection no longer exists";
        return "Revoke failed; the connection was left unchanged";
    }

    namespace.loadConnected = async function (root) {
        var state = namespace.getState(root);
        state.connectedRequest += 1;
        var requestId = state.connectedRequest;
        state.connectedStatus = "loading";
        namespace.renderConnectedLoading(root);
        await namespace.fetchContext(root);
        var url = namespace.connectionsUrl();
        if (requestId !== state.connectedRequest) {
            return;
        }
        if (!url) {
            state.connectors = [];
            if (namespace.context.error) {
                state.connectedStatus = "error";
                namespace.renderConnectedError(root, namespace.context.error);
            } else {
                state.connectedStatus = "empty";
                namespace.renderConnectedNoContext(root);
            }
            return;
        }
        try {
            var payload = await namespace.fetchJson(url);
            if (requestId !== state.connectedRequest) {
                return;
            }
            state.connectors = namespace.normalizeConnections(payload);
            state.connectedStatus = "ready";
            namespace.renderConnected(root);
            if (state.catalogStatus === "ready") namespace.renderExplore(root);
            if (state.selectedProviderId && typeof namespace.renderDetails === "function") {
                namespace.renderDetails(root);
            }
            openAfterOauth(root, state);
        } catch (error) {
            if (requestId === state.connectedRequest) {
                state.connectedStatus = "error";
                var status = error && typeof error.status === "number" ? " HTTP " + error.status : "";
                console.warn("[integrations] connected status request failed:" + status + " " + url, error);
                namespace.renderConnectedError(root, status ? "the endpoint answered" + status : "");
            }
        }
    };

    namespace.testConnection = async function (root, connectionId, button) {
        var url = namespace.connectionActionUrl(connectionId, "/test");
        if (!url) return announce(root, "Connection test needs a workspace context");
        if (button) { button.disabled = true; button.textContent = t("integrations-testing", "Testing…"); button.setAttribute("aria-busy", "true"); }
        var state = namespace.getState(root);
        var clock = window.performance && typeof window.performance.now === "function" ? window.performance : Date;
        var startedAt = clock.now();
        try {
            var outcome = await namespace.fetchJson(url, { method: "POST", body: {} });
            var status = namespace.text(outcome.outcome || outcome.status, "unknown");
            var detail = namespace.text(outcome.detail || outcome.outcome_detail || outcome.message, "");
            var testedAt = new Date().toISOString();
            var latencyMs = Math.max(0, Math.round(clock.now() - startedAt));
            if (typeof namespace.saveTestDiagnostic === "function") {
                namespace.saveTestDiagnostic(connectionId, {
                    outcome: status, detail: detail, testedAt: testedAt, latencyMs: latencyMs
                });
            }
            namespace.testDetails[connectionId] = { outcome: status, detail: detail, testedAt: testedAt };
            if (state && Array.isArray(state.connectors)) {
                state.connectors = state.connectors.map(function (row) {
                    if (row.id !== connectionId) return row;
                    return Object.assign({}, row, {
                        last_test_status: status,
                        last_tested_at: testedAt,
                        last_test_detail: detail,
                        latency_ms: latencyMs
                    });
                });
                state.connectedStatus = "ready";
                namespace.renderConnected(root);
            }
            var parts = ["Connection test: " + namespace.titleCase(status, "Unknown")];
            if (detail) parts.push(detail);
            announce(root, parts.join(" — "));
            if (button && button.isConnected) { button.textContent = t("integrations-retest", "Retest"); }
        } catch (error) {
            var errDetail = namespace.text(error && (error.detail || error.outcome_detail), "");
            var failureDetail = errDetail || testFailureMessage(error);
            var failureAt = new Date().toISOString();
            var failureLatency = Math.max(0, Math.round(clock.now() - startedAt));
            if (typeof namespace.saveTestDiagnostic === "function") {
                namespace.saveTestDiagnostic(connectionId, {
                    outcome: "failed", detail: failureDetail, testedAt: failureAt, latencyMs: failureLatency
                });
            }
            namespace.testDetails[connectionId] = { outcome: "failed", detail: failureDetail, testedAt: failureAt };
            if (state && Array.isArray(state.connectors)) {
                state.connectors = state.connectors.map(function (row) {
                    if (row.id !== connectionId) return row;
                    return Object.assign({}, row, {
                        last_test_status: "failed",
                        last_tested_at: failureAt,
                        last_test_detail: failureDetail,
                        latency_ms: failureLatency
                    });
                });
                namespace.renderConnected(root);
            }
            announce(root, testFailureMessage(error));
        } finally {
            if (button && button.isConnected) { button.disabled = false; button.removeAttribute("aria-busy"); }
            if (namespace.setupStatus) delete namespace.setupStatus[connectionId];
            if (namespace.setupRequests) delete namespace.setupRequests[connectionId];
            namespace.loadConnected(root);
            if (state && state.selectedProviderId && typeof namespace.renderDetails === "function") {
                namespace.renderDetails(root);
            }
        }
    };

    namespace.syncConnection = async function (root, connectionId, button) {
        var url = namespace.connectionActionUrl(connectionId, "/sync");
        if (!url) return announce(root, t("integrations-sync-needs-context", "Sync needs a workspace context"));
        if (button) { button.disabled = true; button.textContent = t("integrations-connector-syncing", "Syncing…"); button.setAttribute("aria-busy", "true"); }
        var state = namespace.getState(root);
        try {
            var outcome = await namespace.fetchJson(url, { method: "POST", body: {} });
            var detail = namespace.text(outcome.detail, t("integrations-sync-ready", "Connection is ready for its next sync."));
            if (state && Array.isArray(state.connectors)) {
                state.connectors = state.connectors.map(function (row) {
                    if (row.id !== connectionId) return row;
                    return Object.assign({}, row, { last_sync_at: new Date().toISOString(), last_sync_detail: detail });
                });
                namespace.renderConnected(root);
            }
            announce(root, t("integrations-sync-completed", "Sync completed: { $detail }", { detail: detail }));
        } catch (error) {
            announce(root, t("integrations-sync-failed", "Sync failed. Check the stored credentials and try again."));
        } finally {
            if (button && button.isConnected) { button.disabled = false; button.removeAttribute("aria-busy"); }
            if (button && button.isConnected) { button.textContent = t("integrations-connector-sync", "Sync"); }
            namespace.loadConnected(root);
        }
    };

    namespace.revokeConnection = async function (root, connectionId) {
        var url = namespace.connectionActionUrl(connectionId, "");
        if (!url) {
            announce(root, "Revoke needs a workspace context");
            return;
        }
        var message = t("integrations-revoke-confirm", "Revoke this connection? It detaches from its Vault credential; the Vault item is kept for reuse and rotation.");
        if (typeof namespace.revokeImpactText === "function") {
            var impact = namespace.revokeImpactText(root, connectionId);
            if (impact) {
                message += " " + impact;
            }
        }
        var title = t("integrations-revoke-title", "Revoke connection");
        var confirmed = await new Promise(function (resolve) {
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                window.GBModal.confirm(message, title, function () { resolve(true); }, function () { resolve(false); });
            } else {
                resolve(false);
            }
        });
        if (!confirmed) return;
        try {
            await namespace.fetchJson(url, { method: "DELETE" });
            announce(root, "Connection revoked");
        } catch (error) {
            announce(root, revokeFailureMessage(error));
        }
        namespace.loadConnected(root);
    };

    function providerByDeepLink(state, providerId) {
        var needle = String(providerId || "").trim().toLowerCase();
        if (!needle || !state || !state.providerMap) return "";
        var found = "";
        state.providerMap.forEach(function (provider, id) {
            if (!found && (String(id).toLowerCase() === needle || String(provider && provider.id || "").toLowerCase() === needle)) {
                found = provider && provider.id ? provider.id : id;
            }
        });
        return found;
    }

    namespace.applyExploreDeepLink = function (root, state) {
        var app = window.__gbAppParams__ || {};
        var category = "", provider = "", tab = "", job = "";
        try {
            var url = new URLSearchParams(window.location.search || "");
            category = url.get("category") || "";
            provider = url.get("provider") || "";
            tab = url.get("tab") || "";
            job = url.get("job") || "";
        } catch (ignore) { /* no URL API */ }
        category = String(category || app.category || "").trim();
        if (category) {
            state.category = category;
            state.exploreTouched = true;
        }
        provider = String(provider || app.provider || "").trim();
        if (provider) {
            state.deepLinkProvider = provider;
        }
        tab = tab || app.tab || "";
        job = job || app.job || "";
        if (tab === "files" || provider === "gdrive" || provider === "onedrive" || provider === "sharepoint") {
            setTab(root, "files", false);
        } else if (tab === "jobs" || job) {
            setTab(root, "jobs", false);
        } else if (tab === "access" || tab === "etl" || tab === "connected" || tab === "automations" || tab === "sources") {
            setTab(root, tab, false);
        } else if (url.get("provider")) {
            setTab(root, "explore", false);
        }
    };

    namespace.openDeepLinkProvider = function (root, state) {
        var provider = state.deepLinkProvider;
        if (!provider) return;
        var resolved = providerByDeepLink(state, provider);
        if (!resolved) return;
        state.deepLinkProvider = "";
        if (typeof namespace.openDetails === "function") {
            namespace.openDetails(root, resolved);
        }
    };

    namespace.installExploreDeepLink = function (root) {
        function onDeepLink(event) {
            var detail = event && event.detail ? event.detail : {};
            var appId = String(detail.appId || "");
            if (appId && appId !== "integrations" && appId.indexOf("integrations-") !== 0) return;
            var params = detail.params && typeof detail.params === "object" ? detail.params : {};
            var state = namespace.getState(root);
            if (!state) return;
            if (params.category) {
                state.category = String(params.category).trim();
                state.exploreTouched = true;
                namespace.renderExplore(root);
            }
            if (params.provider) {
                state.deepLinkProvider = String(params.provider).trim();
                namespace.openDeepLinkProvider(root, state);
            }
        }
        if (typeof namespace.listenRoot === "function") {
            namespace.listenRoot(root, document, "gb:deep-link", onDeepLink);
        } else {
            document.addEventListener("gb:deep-link", onDeepLink);
        }
    };

    namespace.loadCatalog = async function (root) {
        var state = namespace.getState(root);
        state.catalogRequest += 1;
        var requestId = state.catalogRequest;
        state.catalogStatus = "loading";
        namespace.renderCatalogLoading(root);
        try {
            var payload = await namespace.fetchJson(namespace.catalogUrl);
            if (requestId !== state.catalogRequest) {
                return;
            }
            var catalog = namespace.normalizeCatalog(payload);
            state.providers = catalog.providers;
            state.providerMap = new Map(catalog.providers.map(function (provider) { return [provider.id, provider]; }));
            state.categories = catalog.categories;
            if (state.category !== "all" && !state.categories.some(function (category) {
                return category.value.toLowerCase() === state.category.toLowerCase();
            })) {
                state.category = "all";
            }
            state.totals = catalog.totals;
            state.catalogStatus = "ready";
            if (!state.exploreTouched) {
                state.statusFilter = namespace.preferredStatusFilter(state.providers);
                syncStatusButtons(root, state);
            }
            namespace.renderExplore(root);
            announce(root, "Integration catalog loaded");
            namespace.openDeepLinkProvider(root, state);
            openAfterOauth(root, state);
        } catch (error) {
            if (requestId === state.catalogRequest) {
                state.catalogStatus = "error";
                namespace.renderCatalogError(root, error);
                announce(root, "Integration catalog could not be loaded");
            }
        }
    };

    function setTab(root, name, focusTab) {
        var state = namespace.getState(root);
        var tabs = Array.from(root.querySelectorAll("[data-tab]"));
        var panels = Array.from(root.querySelectorAll("[data-panel]"));
        var target = tabs.find(function (tab) { return tab.dataset.tab === name; });
        if (!target || !panels.some(function (panel) { return panel.dataset.panel === name; })) {
            return;
        }
        var shell = root.querySelector(".integrations-shell");
        if (shell && state.activeTab && state.activeTab !== name) {
            state.tabScroll[state.activeTab] = shell.scrollTop || 0;
        }
        state.activeTab = name;
        tabs.forEach(function (tab) {
            var selected = tab === target;
            tab.setAttribute("aria-selected", String(selected));
            tab.tabIndex = selected ? 0 : -1;
        });
        panels.forEach(function (panel) { panel.hidden = panel.dataset.panel !== name; });
        if (shell && Object.prototype.hasOwnProperty.call(state.tabScroll, name)) {
            shell.scrollTop = state.tabScroll[name];
        }
        if (target && (focusTab === true || (focusTab && focusTab.focus === true))) {
            target.focus();
        }
        if (name === "connected" && state.connectedStatus === "idle") {
            namespace.loadConnected(root);
        }
        if (name === "sources" && state.sourcesStatus === "idle") {
            var sourceFilters = root.querySelector("[data-source-filters]");
            if (sourceFilters && !sourceFilters.childElementCount) {
                sourceFilters.innerHTML = namespace.sourceChips(state.activeSource);
            }
            namespace.loadSources(root);
        }
        if (name === "provider-source" && state.providerSourceStatus === "idle" &&
            typeof namespace.loadProviderDefinitions === "function") {
            namespace.loadProviderDefinitions(root);
        }
        if (name === "files" && typeof namespace.filesActivate === "function") {
            namespace.filesActivate(root);
        }
        if (name === "jobs" && typeof namespace.jobsActivate === "function") {
            namespace.jobsActivate(root);
        }
        if (name === "access" && typeof namespace.activateAccessPanel === "function") {
            namespace.activateAccessPanel(root);
        }
        if (name === "etl" && typeof namespace.activateEtlPanel === "function") {
            namespace.activateEtlPanel(root);
        }
    }

    // Async responses can finish after the user has moved to another tab. A
    // late handler must render its own (hidden) panel, never activate that tab.
    namespace.activeTabIs = function (root, name) {
        var state = namespace.getState(root);
        return !!state && state.activeTab === name;
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
