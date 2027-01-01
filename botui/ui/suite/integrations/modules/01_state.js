"use strict";

(function (namespace) {
    namespace.catalogUrl = "/api/apps/integrations/catalog";
    namespace.contextUrl = "/api/apps/integrations/context";
    namespace.context = namespace.context || { botId: "", botName: "", loaded: false, error: "", reason: "" };
    namespace.allowedAuthKinds = ["api_key", "basic", "token", "access_key", "oauth2", "protocol"];
    namespace.states = namespace.states || new WeakMap();
    namespace.instanceCount = namespace.instanceCount || 0;
    namespace.testDetails = namespace.testDetails || {};
    namespace.categoryOrder = [
        "featured",
        "llm",
        "productivity",
        "developer",
        "startups",
        "small_business",
        "finance",
        "banking",
        "social_messaging",
        "lifestyle"
    ];

    namespace.escapeHtml = function (value) {
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    };

    namespace.text = function (value, fallback) {
        if (typeof value === "string" && value.trim()) {
            return value.trim();
        }
        if (typeof value === "number" && Number.isFinite(value)) {
            return String(value);
        }
        return fallback || "";
    };

    namespace.titleCase = function (value, fallback) {
        var text = namespace.text(value, fallback || "Unknown");
        return text.replace(/[-_]+/g, " ").replace(/\b\w/g, function (letter) {
            return letter.toUpperCase();
        });
    };

    namespace.safeUrl = function (value) {
        if (typeof value !== "string" || !value.trim()) {
            return "";
        }
        try {
            var url = new URL(value, window.location.origin);
            return url.protocol === "http:" || url.protocol === "https:" ? url.href : "";
        } catch (error) {
            return "";
        }
    };

    namespace.currentToken = function () {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
                return window.GBSecurity.getToken() || "";
            }
        } catch (ignore) {   }
        return "";
    };

    namespace.hasSession = function () {
        try {
            if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
                window.GBSession.isAuthenticated()) {
                return true;
            }
        } catch (ignore) {   }
        return !!namespace.currentToken() || window.__GB_COOKIE_SESSION__ === true;
    };

    namespace.authHeaders = function (extra) {
        var headers = Object.assign({ "Accept": "application/json" },
            extra && typeof extra === "object" ? extra : {});
        var security = window.GBSecurity;
        return security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders(headers) : headers;
    };

    namespace.csrfToken = function () {
        var token = "";
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
                token = window.GBSecurity.getCsrfToken() || "";
            }
        } catch (ignore) {   }
        if (!token && typeof document !== "undefined") {
            try {
                var cookies = String(document.cookie || "").split(";");
                for (var index = 0; index < cookies.length; index += 1) {
                    var item = cookies[index].trim();
                    if (item.indexOf("csrf_token=") === 0) {
                        token = decodeURIComponent(item.substring("csrf_token=".length));
                        break;
                    }
                }
            } catch (ignore) {   }
        }
        return token || "";
    };

    namespace.waitForToken = function () {
        if (namespace.hasSession()) return Promise.resolve(true);
        return new Promise(function (resolve) {
            var done = false;
            function finish(value) {
                if (done) return;
                done = true;
                window.removeEventListener("gb:security:ready", onReady);
                resolve(value);
            }
            function onReady() { finish(namespace.hasSession()); }
            window.addEventListener("gb:security:ready", onReady);
            setTimeout(function () { finish(namespace.hasSession()); }, 1500);
        });
    };

    namespace.requestFailure = function (error, fallback) {
        var translate = typeof window.gbT === "function" ? window.gbT : function (_, text) { return text; };
        if (error && error.status === 503 && error.code === "vault_unavailable") {
            return translate("vault-error-vault-unavailable", "Vault is unavailable. Metadata is still readable; secret actions are disabled.");
        }
        if (error && error.code === "sample_scope_required") {
            return translate("integrations-fixture-scope", "Select the sample workspace and bot to load sample data.");
        }
        if (error && error.status === 403) {
            return translate("integrations-request-denied", "You do not have permission for this action.");
        }
        if (error && error.status === 429) {
            return translate("integrations-request-limit", "Request limit reached. Check your workspace quota or try again later.");
        }
        return fallback;
    };

    namespace.fetchJson = async function (url, options) {
        var config = options && typeof options === "object" ? options : {};
        var method = String(config.method || "GET").toUpperCase();
        var headers = namespace.authHeaders(config.headers);
        if (config.body !== undefined) {
            headers["Content-Type"] = "application/json";
        }
        if (["POST", "PUT", "DELETE", "PATCH"].indexOf(method) !== -1) {
            var csrf = namespace.csrfToken();
            if (!csrf) {
                var missing = new Error("CSRF token is missing. Reload the page and try again.");
                missing.code = "CSRF_MISSING";
                throw missing;
            }
            headers["X-CSRF-Token"] = csrf;
        }
        var response = await fetch(url, {
            method: method,
            credentials: "same-origin",
            headers: headers,
            body: config.body === undefined ? undefined : JSON.stringify(config.body)
        });
        if (!response.ok) {
            if (response.status === 401 && !config.__retried) {
                var waited = await namespace.waitForToken();
                if (waited || namespace.hasSession()) {
                    return namespace.fetchJson(url, Object.assign({}, config, { __retried: true }));
                }
            }
            var failure = new Error("Request failed with status " + response.status);
            failure.status = response.status;
            if (response.status === 403 || response.status === 503) {
                var reason = await response.json().catch(function () { return null; });
                if (reason && reason.code) failure.code = reason.code;
            }
            throw failure;
        }
        if (response.status === 204) {
            return {};
        }
        var payload = await response.json();
        if (!payload || typeof payload !== "object") {
            throw new Error("Invalid response payload");
        }
        return payload;
    };

    namespace.normalizeProvider = function (provider) {
        var source = provider && typeof provider === "object" ? provider : {};
        var auth = source.auth && typeof source.auth === "object" ? source.auth : {};
        var actions = Array.isArray(source.actions) ? source.actions.filter(function (action) {
            return action && typeof action === "object";
        }) : [];
        var count = Number(source.action_count);
        return {
            id: namespace.text(source.id, namespace.text(source.name, "provider")),
            name: namespace.text(source.name, namespace.titleCase(source.id, "Provider")),
            category: namespace.text(source.category, "Other"),
            strategy: namespace.text(source.strategy, "Review capabilities and setup guidance."),
            status: namespace.text(source.status, "planned"),
            priority: namespace.text(source.priority, "standard"),
            module: namespace.text(source.module, "Core"),
            official_docs: namespace.text(source.official_docs, ""),
            credentials_url: namespace.text(source.credentials_url, ""),
            auth: auth,
            actions: actions,
            action_count: Number.isFinite(count) ? count : actions.length,
            llm_available: source.llm_available === true,
            adapter_present: source.adapter_present === true,
            adapter_action_count: Number(source.adapter_action_count) || 0,
            banking: source.banking && typeof source.banking === "object" ? source.banking : null
        };
    };

    function normalizeCategories(rawCategories, providers) {
        var values = [];
        if (Array.isArray(rawCategories)) {
            values = rawCategories;
        } else if (rawCategories && typeof rawCategories === "object") {
            values = Object.keys(rawCategories).map(function (key) {
                var entry = rawCategories[key];
                return entry && typeof entry === "object" ? Object.assign({ id: key }, entry) : key;
            });
        }
        if (!values.length) {
            values = providers.map(function (provider) { return provider.category; });
        }
        var seen = new Set();
        return values.reduce(function (categories, category) {
            var value = typeof category === "string" ? category : namespace.text(
                category.id || category.value || category.slug || category.name,
                "Other"
            );
            var key = value.toLowerCase();
            if (!seen.has(key)) {
                seen.add(key);
                var providerCount = providers.filter(function (provider) {
                    return provider.category.toLowerCase() === key;
                }).length;
                categories.push({
                    value: value,
                    label: typeof category === "string" ? namespace.titleCase(category) : namespace.text(category.label || category.name, namespace.titleCase(value)),
                    count: providerCount
                });
            }
            return categories;
        }, []).sort(function (a, b) {
            var aIndex = namespace.categoryOrder.indexOf(a.value.toLowerCase());
            var bIndex = namespace.categoryOrder.indexOf(b.value.toLowerCase());
            aIndex = aIndex === -1 ? namespace.categoryOrder.length : aIndex;
            bIndex = bIndex === -1 ? namespace.categoryOrder.length : bIndex;
            return aIndex === bIndex ? a.label.localeCompare(b.label) : aIndex - bIndex;
        });
    }

    namespace.hasMustProviders = function (providers) {
        return Array.isArray(providers) && providers.some(function (provider) {
            return String(provider && provider.priority).toLowerCase() === "must";
        });
    };

    namespace.preferredStatusFilter = function (providers) {
        var previewOff = !!(window.GBPreviewMode && !window.GBPreviewMode.isOn());
        return previewOff && namespace.hasMustProviders(providers) ? "must" : "all";
    };

    namespace.normalizeCatalog = function (payload) {
        if (!Array.isArray(payload.providers)) {
            throw new Error("Catalog providers are unavailable");
        }
        var byId = {};
        payload.providers.map(namespace.normalizeProvider).forEach(function (provider) {
            byId[provider.id.toLowerCase()] = provider;
        });
        var providers = Object.keys(byId).map(function (key) { return byId[key]; });
        return {
            providers: providers,
            categories: normalizeCategories(payload.categories, providers),
            totals: payload.totals && typeof payload.totals === "object" ? payload.totals : {}
        };
    };

    namespace.normalizeConnections = function (payload) {
        var items = Array.isArray(payload.items) ? payload.items : [];
        return items.filter(function (item) { return item && typeof item === "object"; })
            .map(function (record) {
                var version = Number(record.credential_version);
                var id = namespace.text(record.id, "");
                var overlay = namespace.testDetails && id ? namespace.testDetails[id] : null;
                var status = namespace.text(record.last_test_status, "");
                var detail = namespace.text(record.last_test_detail || record.outcome_detail || "", "");
                if (overlay && overlay.detail && (!detail || overlay.outcome === status || !status)) {
                    detail = overlay.detail;
                }
                return {
                    id: id, provider_slug: namespace.text(record.provider_slug, ""),
                    display_name: namespace.text(record.display_name, ""), auth_kind: namespace.text(record.auth_kind, ""),
                    status: namespace.text(record.status, ""), credential_version: Number.isFinite(version) ? version : 0,
                    last_test_status: status, last_tested_at: namespace.text(record.last_tested_at, ""),
                    expires_at: namespace.text(record.expires_at, ""), rotated_at: namespace.text(record.rotated_at || record.credential_rotated_at, ""),
                    rotated_by: namespace.text(record.rotated_by || record.credential_rotated_by, ""),
                    updated_at: namespace.text(record.updated_at, ""), created_at: namespace.text(record.created_at, ""),
                    last_test_detail: detail,
                    granted_scopes: Array.isArray(record.granted_scopes) ? record.granted_scopes.filter(function (scope) { return typeof scope === "string"; }) : [],
                    visibility: namespace.text(record.visibility, ""),
                    banking_consent: record.banking_consent && typeof record.banking_consent === "object" ? record.banking_consent : null,
                    banking_authorization: record.banking_authorization && typeof record.banking_authorization === "object" ? record.banking_authorization : null,
                    banking_import: record.banking_import && typeof record.banking_import === "object" ? record.banking_import : null,
                    last_verified_sync: namespace.text(record.last_verified_sync || record.last_verified_sync_at || (record.banking_consent && (record.banking_consent.last_verified_sync || record.banking_consent.last_verified_sync_at)), ""),
                    last_sync_attempt_at: namespace.text(record.last_sync_attempt_at || (record.banking_consent && record.banking_consent.last_sync_attempt_at), ""),
                    last_sync_outcome: namespace.text(record.last_sync_outcome || (record.banking_consent && record.banking_consent.last_sync_outcome), ""),
                    last_sync_error: namespace.text(record.last_sync_error || (record.banking_consent && record.banking_consent.last_sync_error), "")
                };
            })
            .filter(function (row) { return row.id; });
    };

    namespace.announce = function (root, message) {
        var live = root.querySelector("[data-global-live]");
        if (!live) {
            return;
        }
        live.textContent = "";
        window.requestAnimationFrame(function () { live.textContent = message; });
    };

    namespace.relativeDate = function (value) {
        if (!value) return "";
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return "";
        var diffMs = Date.now() - date.getTime();
        var future = diffMs < 0;
        var abs = Math.abs(diffMs);
        var minute = 60000, hour = 60 * minute, day = 24 * hour;
        var label;
        if (abs < hour) label = Math.max(1, Math.round(abs / minute)) + " min";
        else if (abs < day) label = Math.round(abs / hour) + " hr";
        else if (abs < 30 * day) label = Math.round(abs / day) + " days";
        else return "";
        return future ? "in " + label : label + " ago";
    };

    namespace.expiryState = function (value) {
        if (!value) return "";
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return "";
        var diff = date.getTime() - Date.now();
        if (diff < 0) return "expired";
        if (diff <= 30 * 24 * 60 * 60 * 1000) return "soon";
        return "ok";
    };

    namespace.createState = function (root) {
        namespace.instanceCount += 1;
        var state = {
            uid: "integrations-" + namespace.instanceCount,
            root: root,
            activeTab: "explore",
            providers: [],
            providerMap: new Map(),
            categories: [],
            totals: {},
            connectors: [],
            catalogStatus: "loading",
            connectedStatus: "loading",
            contextStatus: "idle",
            search: "",
            category: "all",
            statusFilter: "all",
            view: "grid",
            exploreTouched: false,
            selectedProviderId: "",
            detailStatus: "idle",
            detailRequest: 0,
            catalogRequest: 0,
            connectedRequest: 0,
            oauthProvider: "",
            sourcesStatus: "idle",
            sourcesRequest: 0,
            activeSource: "mcp",
            mcpServers: [],
            sourcesHtml: "",
            tabScroll: {},
            lastFocus: null,
            lastFocusProviderId: ""
        };
        namespace.states.set(root, state);
        return state;
    };

    namespace.getState = function (root) {
        return namespace.states.get(root);
    };

    // #3523 — one active connection per provider backs the card's connected
    // state. The catalog filter and the setup pane read the same row.
    namespace.providerConnection = function (provider, state) {
        if (!provider || !state || !Array.isArray(state.connectors)) {
            return null;
        }
        var id = provider.id || provider;
        return state.connectors.find(function (row) {
            if (row.provider_slug !== id) return false;
            var status = String(row.status || "").trim().toLowerCase();
            if (["active", "connected", "healthy", "ok", "ready"].indexOf(status) === -1) return false;
            var consent = row.banking_consent;
            if (consent) {
                var consentState = String(consent.status || "").trim().toLowerCase();
                if (consentState && ["active", "connected", "granted", "authorized", "ok", "ready"].indexOf(consentState) === -1) {
                    return false;
                }
                var blocked = String(consent.blocked_reason || consent.missing_reason || consent.limitation || consent.unsupported_reason || "").trim();
                if (consent.eligible === false || blocked) {
                    return false;
                }
            }
            return true;
        }) || null;
    };

    // The first sync is verified by the same external-drive surface that the
    // server maps in `setup::transfer_provider`; keep both lists aligned so a
    // connector without a file sync never shows a destination step.
    namespace.firstSyncProviders = [
        "drive", "gdrive", "google_drive", "google-drive",
        "onedrive", "microsoft_drive", "microsoft-drive", "sharepoint"
    ];
    namespace.providerSupportsFirstSync = function (provider) {
        var id = String(provider && (provider.id || provider) || "").trim().toLowerCase();
        return namespace.firstSyncProviders.indexOf(id) !== -1;
    };

    // Concurrent callers (the Files tab and the page bootstrap) share one
    // request: returning `context` while it was still loading made a caller
    // proceed with an empty bot name and resolve the wrong Drive bucket.
    namespace.fetchContext = function (root) {
        var state = namespace.getState(root);
        if (!state) {
            return Promise.resolve(namespace.context);
        }
        if (state.contextStatus === "ready" || state.contextStatus === "error") {
            return Promise.resolve(namespace.context);
        }
        if (state.contextPromise) {
            return state.contextPromise;
        }
        state.contextStatus = "loading";
        state.contextPromise = (async function () {
            try {
                var payload = await namespace.fetchJson(namespace.contextUrl);
                namespace.context.botId = namespace.text(payload.bot_id, "");
                namespace.context.botName = namespace.text(payload.bot_name, "");
                namespace.context.loaded = !!namespace.context.botId;
                namespace.context.reason = namespace.text(payload.reason, "");
                namespace.context.error = "";
                state.contextStatus = "ready";
            } catch (error) {
                namespace.context.botId = "";
                namespace.context.botName = "";
                namespace.context.loaded = false;
                namespace.context.reason = "";
                namespace.context.error = error && error.message ? error.message : "context unavailable";
                state.contextStatus = "error";
            }
            return namespace.context;
        })();
        return state.contextPromise;
    };

    namespace.connectionsUrl = function () {
        var botId = namespace.text(namespace.context.botId, "");
        return botId ? "/api/bots/" + encodeURIComponent(botId) + "/integration-connections" : "";
    };

    namespace.connectionActionUrl = function (connectionId, suffix) {
        var base = namespace.connectionsUrl();
        var id = namespace.text(connectionId, "");
        return base && id ? base + "/" + encodeURIComponent(id) + (suffix || "") : "";
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
