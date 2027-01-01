"use strict";

// #4583 — Google Business Profile location picker. Discovers Business Profile
// accounts and locations with the Vault-stored Google token and persists the
// selected non-secret account/location ids through the connection control plane.

(function (namespace) {
    var state = {
        connectionId: "",
        accounts: [],
        locations: [],
        accountId: "",
        locationId: "",
        loading: false,
        saving: false,
        status: "",
        error: ""
    };

    function tr(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof window.gbT !== "function") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function escapeHtml(value) {
        if (typeof namespace.escapeHtml === "function") return namespace.escapeHtml(value);
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function resetFor(connectionId) {
        state.connectionId = connectionId || "";
        state.accounts = [];
        state.locations = [];
        state.accountId = "";
        state.locationId = "";
        state.loading = false;
        state.saving = false;
        state.status = "";
        state.error = "";
    }

    function connectionFor(root) {
        if (typeof namespace.getState !== "function") return null;
        var appState = namespace.getState(root);
        var rows = appState && Array.isArray(appState.connectors) ? appState.connectors : [];
        return rows.find(function (row) {
            return row && String(row.provider_slug || "").toLowerCase() === "google_business_profile" &&
                String(row.status || "active").toLowerCase() !== "revoked";
        }) || null;
    }

    function businessPath(connectionId, suffix) {
        var path = "";
        if (typeof namespace.connectionActionUrl === "function") {
            path = namespace.connectionActionUrl(connectionId, suffix);
        }
        if (path) return path;
        var botId = (namespace.context && namespace.context.botId) || "";
        if (!botId || !connectionId) return "";
        return "/api/bots/" + encodeURIComponent(botId) +
            "/integration-connections/" + encodeURIComponent(connectionId) + suffix;
    }

    function selectedText(config) {
        var locationId = config && config.location_id ? String(config.location_id) : "";
        if (!locationId) return "";
        var title = config && config.location_title ? String(config.location_title) : locationId;
        return tr("integrations-google-business-picker-selected", "Selected location: {location}", { location: title });
    }

    function options(items, selectedId, placeholderKey, placeholderFallback, labelFor) {
        return '<option value="">' + escapeHtml(tr(placeholderKey, placeholderFallback)) + '</option>' +
            (items || []).map(function (item) {
                var id = String(item && (item.id || item.location_id || item.account_id) || "");
                return '<option value="' + escapeHtml(id) + '"' + (id === selectedId ? " selected" : "") + '>' +
                    escapeHtml(labelFor(item)) + '</option>';
            }).join("");
    }

    function pickerHtml(connection, view) {
        var current = view || state;
        var section = '<section class="integrations-detail-section" data-google-business-picker="' +
            escapeHtml(connection && connection.id ? connection.id : "") + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(tr("integrations-google-business-picker-title", "Google Business Profile location")) +
            '</h4><span>Google Business Profile</span></div>';
        if (!connection) {
            return section + '<p class="integrations-connect-help">' +
                escapeHtml(tr("integrations-google-business-picker-connect-first", "Connect Google Business Profile with Google OAuth to choose an account and location.")) +
                '</p></section>';
        }
        var config = connection.configuration && typeof connection.configuration === "object"
            ? connection.configuration : {};
        var selected = selectedText(config);
        var accountOptions = options(current.accounts, current.accountId,
            "integrations-google-business-picker-select-account", "Select an account first.",
            function (account) {
                return String(account && (account.name || account.account_id || account.id) || "");
            });
        var locationOptions = options(current.locations, current.locationId,
            "integrations-google-business-picker-select-location", "Select a location to save.",
            function (location) {
                var title = String(location && (location.title || location.location_id || location.id) || "");
                var address = location && location.address ? " · " + location.address : "";
                return title + address;
            });
        var status = current.error
            ? '<p class="integrations-inline-error" data-gbp-status role="alert">' + escapeHtml(current.error) + '</p>'
            : (current.status ? '<p class="integrations-connect-help" data-gbp-status role="status">' + escapeHtml(current.status) + '</p>' : "");
        return section +
            '<p class="integrations-connect-help">' +
            escapeHtml(tr("integrations-google-business-picker-desc", "Discover accounts and locations with the stored Google token, then save the location used for local posts.")) +
            '</p>' +
            (selected ? '<p class="integrations-connect-help">' + escapeHtml(selected) + '</p>' : "") +
            '<div class="integrations-run-grid">' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-google-business-picker-account", "Account")) + '</span>' +
            '<select data-gbp-account="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' + accountOptions + '</select></label>' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-google-business-picker-location", "Location")) + '</span>' +
            '<select data-gbp-location="' + escapeHtml(connection.id) + '"' + (current.loading || !current.accountId ? " disabled" : "") + '>' + locationOptions + '</select></label>' +
            '</div><div class="integrations-connect-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-gbp-load="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-google-business-picker-load", "Load accounts")) + '</button>' +
            '<button class="integrations-button" type="button" data-gbp-save="' + escapeHtml(connection.id) + '"' +
            (current.saving || current.loading || !current.locationId ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-google-business-picker-save", "Save location")) + '</button>' +
            '</div>' + status + '</section>';
    }

    function injectPicker(root) {
        if (!namespace.getState) return;
        var appState = namespace.getState(root);
        if (!appState || !appState.providerMap) return;
        var provider = appState.providerMap.get(appState.selectedProviderId);
        if (!provider || String(provider.id || "").toLowerCase() !== "google_business_profile") return;
        var body = root.querySelector("[data-detail-body]");
        if (!body) return;
        var existing = body.querySelector("[data-google-business-picker]");
        if (existing) existing.remove();
        var connection = connectionFor(root);
        var connectionId = connection && connection.id ? String(connection.id) : "";
        if (state.connectionId !== connectionId) resetFor(connectionId);
        body.insertAdjacentHTML("beforeend", pickerHtml(connection));
    }

    function renderPicker(root) {
        if (typeof document === "undefined") return;
        var app = root || document.querySelector(".integrations-app[data-integrations-app]");
        if (app) injectPicker(app);
    }

    async function loadAccounts(root, connectionId) {
        var url = businessPath(connectionId, "/google-business/accounts");
        if (!url) {
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-google-business-picker-loading", "Loading Google Business Profile accounts and locations…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.accounts = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var config = connection && connection.configuration ? connection.configuration : {};
            var configured = payload.selected && payload.selected.account_id
                ? String(payload.selected.account_id) : String(config.account_id || "");
            var known = state.accounts.some(function (account) { return String(account.id || account.account_id) === configured; });
            if (known) state.accountId = configured;
            else if (state.accounts.length) state.accountId = String(state.accounts[0].id || state.accounts[0].account_id || "");
            state.loading = false;
            state.status = state.accounts.length
                ? ""
                : tr("integrations-google-business-picker-no-accounts", "No Business Profile accounts were returned for this Google account.");
            renderPicker(root);
            if (state.accountId) await loadLocations(root, connectionId, state.accountId);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
        }
    }

    async function loadLocations(root, connectionId, accountId) {
        state.accountId = accountId || "";
        state.locations = [];
        state.locationId = "";
        if (!state.accountId) {
            renderPicker(root);
            return;
        }
        var url = businessPath(connectionId, "/google-business/accounts/" + encodeURIComponent(state.accountId) + "/locations");
        if (!url) {
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-google-business-picker-loading", "Loading Google Business Profile accounts and locations…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.locations = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var configured = connection && connection.configuration ? String(connection.configuration.location_id || "") : "";
            if (payload.selected && payload.selected.location_id) configured = String(payload.selected.location_id);
            var known = state.locations.some(function (location) { return String(location.id || location.location_id) === configured; });
            if (known) state.locationId = configured;
            else if (state.locations.length) state.locationId = String(state.locations[0].id || state.locations[0].location_id || "");
            state.loading = false;
            state.status = state.locations.length
                ? ""
                : tr("integrations-google-business-picker-no-locations", "No locations were returned for this Business Profile account.");
            renderPicker(root);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
        }
    }

    async function saveLocation(root, connectionId) {
        if (!state.accountId) {
            state.error = tr("integrations-google-business-picker-select-account", "Select an account first.");
            renderPicker(root);
            return;
        }
        if (!state.locationId) {
            state.error = tr("integrations-google-business-picker-select-location", "Select a location to save.");
            renderPicker(root);
            return;
        }
        var url = businessPath(connectionId, "/google-business/location");
        if (!url) {
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
            return;
        }
        state.saving = true;
        state.error = "";
        state.status = tr("integrations-google-business-picker-saving", "Saving Google Business Profile location…");
        renderPicker(root);
        try {
            await namespace.fetchJson(url, {
                method: "POST",
                body: { account_id: state.accountId, location_id: state.locationId }
            });
            state.saving = false;
            state.status = tr("integrations-google-business-picker-saved", "Google Business Profile location saved.");
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.loadPublishing === "function") namespace.loadPublishing(root);
            renderPicker(root);
        } catch (error) {
            state.saving = false;
            state.error = tr("integrations-google-business-picker-error", "Google Business Profile account or location discovery failed.");
            renderPicker(root);
        }
    }

    function bindEvents() {
        if (typeof document === "undefined" || namespace.googleBusinessPickerEventsBound) return;
        namespace.googleBusinessPickerEventsBound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var load = target.closest("[data-gbp-load]");
            if (load) {
                event.preventDefault();
                loadAccounts(root, load.getAttribute("data-gbp-load"));
                return;
            }
            var save = target.closest("[data-gbp-save]");
            if (save) {
                event.preventDefault();
                saveLocation(root, save.getAttribute("data-gbp-save"));
            }
        });
        document.addEventListener("change", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var account = target.closest("[data-gbp-account]");
            if (account) {
                loadLocations(root, account.getAttribute("data-gbp-account"), account.value);
                return;
            }
            var location = target.closest("[data-gbp-location]");
            if (location) {
                state.locationId = location.value;
                renderPicker(root);
            }
        });
    }

    var baseRenderDetails = namespace.renderDetails;
    namespace.renderDetails = function (root) {
        if (typeof baseRenderDetails === "function") baseRenderDetails(root);
        injectPicker(root);
    };

    namespace.googleBusinessPickerState = state;
    namespace.googleBusinessConnectionPath = businessPath;
    namespace.googleBusinessPickerHtml = pickerHtml;
    namespace.renderGoogleBusinessPicker = renderPicker;
    namespace.loadGoogleBusinessAccounts = loadAccounts;
    namespace.loadGoogleBusinessLocations = loadLocations;
    namespace.saveGoogleBusinessLocation = saveLocation;

    bindEvents();
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
