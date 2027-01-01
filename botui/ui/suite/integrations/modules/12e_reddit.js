"use strict";

// #4588 — Reddit subreddit picker. Discovers subscribed subreddits with the
// Vault-stored OAuth token and persists the selected non-secret subreddit
// through the connection control plane. Video remains unsupported by Reddit.

(function (namespace) {
    var state = {
        connectionId: "",
        subreddits: [],
        subreddit: "",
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
        state.subreddits = [];
        state.subreddit = "";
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
            return row && String(row.provider_slug || "").toLowerCase() === "reddit" &&
                String(row.status || "active").toLowerCase() !== "revoked";
        }) || null;
    }

    function redditPath(connectionId, suffix) {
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

    function configuredSubreddit(config) {
        return config && config.subreddit ? String(config.subreddit).replace(/^\/?r\//i, "") : "";
    }

    function selectedText(subreddit) {
        if (!subreddit) return "";
        return tr("integrations-reddit-picker-selected", "Selected subreddit: {subreddit}", { subreddit: "r/" + subreddit });
    }

    function pickerHtml(connection, view) {
        var current = view || state;
        var section = '<section class="integrations-detail-section" data-reddit-picker="' +
            escapeHtml(connection && connection.id ? connection.id : "") + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(tr("integrations-reddit-picker-title", "Reddit subreddit")) +
            '</h4><span>Reddit</span></div>';
        if (!connection) {
            return section + '<p class="integrations-connect-help">' +
                escapeHtml(tr("integrations-reddit-picker-connect-first", "Connect Reddit with the identity, read, submit and mysubreddits scopes to discover subscribed subreddits.")) +
                '</p></section>';
        }
        var config = connection.configuration && typeof connection.configuration === "object"
            ? connection.configuration : {};
        var selected = configuredSubreddit(config);
        var options = '<option value="">' + escapeHtml(tr("integrations-reddit-picker-select", "Select a subreddit to save.")) + '</option>' +
            (current.subreddits || []).map(function (item) {
                var name = String(item && (item.name || item.id) || "");
                var title = item && item.title ? " · " + item.title : "";
                return '<option value="' + escapeHtml(name) + '"' + (name === current.subreddit ? " selected" : "") + '>' +
                    escapeHtml("r/" + name + title) + '</option>';
            }).join("");
        var status = current.error
            ? '<p class="integrations-inline-error" data-reddit-status role="alert">' + escapeHtml(current.error) + '</p>'
            : (current.status ? '<p class="integrations-connect-help" data-reddit-status role="status">' + escapeHtml(current.status) + '</p>' : "");
        return section +
            '<p class="integrations-connect-help">' +
            escapeHtml(tr("integrations-reddit-picker-desc", "Discover subscribed subreddits with the stored OAuth token, then save the target subreddit for publishing.")) +
            '</p>' +
            (selected ? '<p class="integrations-connect-help">' + escapeHtml(selectedText(selected)) + '</p>' : "") +
            '<div class="integrations-run-grid">' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-reddit-picker-subreddit", "Subreddit")) + '</span>' +
            '<select data-reddit-subreddit="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' + options + '</select></label>' +
            '</div><div class="integrations-connect-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-reddit-load="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-reddit-picker-load", "Load subreddits")) + '</button>' +
            '<button class="integrations-button" type="button" data-reddit-save="' + escapeHtml(connection.id) + '"' +
            (current.saving || current.loading || !current.subreddit ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-reddit-picker-save", "Save subreddit")) + '</button>' +
            '</div>' + status + '</section>';
    }

    function injectPicker(root) {
        if (!namespace.getState) return;
        var appState = namespace.getState(root);
        if (!appState || !appState.providerMap) return;
        var provider = appState.providerMap.get(appState.selectedProviderId);
        if (!provider || String(provider.id || "").toLowerCase() !== "reddit") return;
        var body = root.querySelector("[data-detail-body]");
        if (!body) return;
        var existing = body.querySelector("[data-reddit-picker]");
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

    async function loadSubreddits(root, connectionId) {
        var url = redditPath(connectionId, "/reddit/subreddits");
        if (!url) {
            state.error = tr("integrations-reddit-picker-error", "Reddit subreddit discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-reddit-picker-loading", "Loading Reddit subreddits…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.subreddits = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var selected = payload.selected && payload.selected.subreddit
                ? String(payload.selected.subreddit)
                : configuredSubreddit(connection && connection.configuration);
            var known = state.subreddits.some(function (item) {
                return String(item.name || item.id || "").toLowerCase() === selected.toLowerCase();
            });
            if (known) state.subreddit = selected.toLowerCase();
            else if (state.subreddits.length) state.subreddit = String(state.subreddits[0].name || state.subreddits[0].id || "");
            state.loading = false;
            state.status = state.subreddits.length
                ? ""
                : tr("integrations-reddit-picker-no-subreddits", "No subscribed subreddits were returned for this account.");
            renderPicker(root);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-reddit-picker-error", "Reddit subreddit discovery or selection failed.");
            renderPicker(root);
        }
    }

    async function saveSubreddit(root, connectionId) {
        var subreddit = String(state.subreddit || "").trim().replace(/^\/?r\//i, "");
        if (!subreddit) {
            state.error = tr("integrations-reddit-picker-select", "Select a subreddit to save.");
            renderPicker(root);
            return;
        }
        var url = redditPath(connectionId, "/reddit/subreddit");
        if (!url) {
            state.error = tr("integrations-reddit-picker-error", "Reddit subreddit discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.saving = true;
        state.error = "";
        state.status = tr("integrations-reddit-picker-saving", "Saving Reddit subreddit…");
        renderPicker(root);
        try {
            await namespace.fetchJson(url, { method: "POST", body: { subreddit: subreddit } });
            state.saving = false;
            state.status = tr("integrations-reddit-picker-saved", "Reddit subreddit saved.");
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.loadPublishing === "function") namespace.loadPublishing(root);
            renderPicker(root);
        } catch (error) {
            state.saving = false;
            state.error = tr("integrations-reddit-picker-error", "Reddit subreddit discovery or selection failed.");
            renderPicker(root);
        }
    }

    function bindEvents() {
        if (typeof document === "undefined" || namespace.redditPickerEventsBound) return;
        namespace.redditPickerEventsBound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var load = target.closest("[data-reddit-load]");
            if (load) {
                event.preventDefault();
                loadSubreddits(root, load.getAttribute("data-reddit-load"));
                return;
            }
            var save = target.closest("[data-reddit-save]");
            if (save) {
                event.preventDefault();
                saveSubreddit(root, save.getAttribute("data-reddit-save"));
            }
        });
        document.addEventListener("change", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var select = target.closest("[data-reddit-subreddit]");
            if (select) {
                state.subreddit = select.value;
                renderPicker(root);
            }
        });
    }

    var baseRenderDetails = namespace.renderDetails;
    namespace.renderDetails = function (root) {
        if (typeof baseRenderDetails === "function") baseRenderDetails(root);
        injectPicker(root);
    };

    namespace.redditPickerState = state;
    namespace.redditConnectionPath = redditPath;
    namespace.redditPickerHtml = pickerHtml;
    namespace.renderRedditPicker = renderPicker;
    namespace.loadRedditSubreddits = loadSubreddits;
    namespace.saveRedditSubreddit = saveSubreddit;

    bindEvents();
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
