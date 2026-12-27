"use strict";
/*
 * #3535 — what the o365 app can honestly say about a service.
 *
 * The previous bar called a list a "connection" and dated "Last Sync" from the
 * browser clock. Here the state, the stored row count and the timestamp all
 * come from `/api/o365/services`, which reads the same connection rows the sync
 * engine writes. Services without a pipeline are labelled as such instead of
 * looking like an empty connected account.
 */
(function () {
    function t(key, fallback, params) {
        var value = null;
        if (typeof window.gbT === "function") {
            value = window.gbT(key, fallback, params || {});
        }
        if (value == null || value === key) value = fallback == null ? key : fallback;
        var out = String(value);
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) {
                var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
                var replacement = params[name] == null ? "" : String(params[name]);
                out = out.replace(
                    new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"),
                    function () { return replacement; }
                );
            });
        }
        return out;
    }

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    var META = {
        loading: ["o365-status-loading", "Loading…", "idle"],
        connected: ["o365-status-connected", "Connected", "ok"],
        not_connected: ["o365-status-not-connected", "Not connected", "idle"],
        not_configured: ["o365-status-not-configured", "Not configured on this deployment", "idle"],
        reconnect_required: ["o365-status-reconnect", "Reconnect required", "error"],
        error: ["o365-status-error", "Could not load", "error"],
        not_synced: ["o365-status-not-synced", "Not synced by this deployment", "idle"],
        denied: ["o365-status-denied", "Permission denied", "error"],
        unavailable: ["o365-status-unavailable", "Unavailable", "error"],
        unknown: ["o365-status-unknown", "Status unavailable", "idle"],
        uninitialized: ["o365-status-uninitialized", "Not checked yet", "idle"]
    };

    var HINTS = {
        not_configured: ["o365-not-configured-hint",
            "No Microsoft OAuth client is registered for this deployment. Ask an administrator."],
        not_connected: ["o365-connect-hint",
            "Connect the Microsoft account in Settings to sync this service."],
        not_connected_sharepoint: ["o365-connect-hint-sharepoint",
            "Connect SharePoint from Drive › External; the Sites read grant is requested there."],
        reconnect_required: ["o365-reconnect-hint",
            "The Microsoft grant expired or was revoked. Reconnect the account to resume syncing."],
        error: ["o365-sync-error-hint",
            "The last sync did not finish. Try again, or reconnect the account."],
        denied: ["o365-permission-hint",
            "Check that the workspace connection grants access to this service, then try again."],
        not_synced: ["o365-sync-not-supported",
            "This deployment does not sync this service. Only rows imported or created here are shown."]
    };

    function meta(state) {
        return META[state] || META.unknown;
    }

    function copy(state) {
        var entry = meta(state);
        return t(entry[0], entry[1]);
    }

    function tone(state) {
        return meta(state)[2];
    }

    function serviceOf(state, id) {
        return state && state.services ? state.services[id] || null : null;
    }

    function lastSyncOf(service) {
        if (!service) return null;
        if (!service.last_sync) return service.last_item_at || null;
        if (!service.last_item_at) return service.last_sync;
        return new Date(service.last_sync) >= new Date(service.last_item_at)
            ? service.last_sync
            : service.last_item_at;
    }

    function formatWhen(iso) {
        if (!iso) return t("o365-never", "Never");
        var date = new Date(iso);
        if (isNaN(date.getTime())) return t("o365-never", "Never");
        return typeof window.gbFormatDateTime === "function"
            ? window.gbFormatDateTime(date)
            : date.toLocaleString();
    }

    function itemsText(service) {
        if (!service || typeof service.items !== "number") return "";
        return t("o365-items-count", "{ $count } items", { count: service.items });
    }

    function hintKey(state, service) {
        if (state === "not_connected" && service && service.service === "sharepoint") {
            return "not_connected_sharepoint";
        }
        return state;
    }

    function infoFor(state, id) {
        var service = serviceOf(state, id);
        var local = (state && state.status && state.status[id]) || {};
        if (local.status === "loading") return { state: "loading", service: service };
        if (local.status === "error") return { state: "error", service: service };
        if (!service) {
            return { state: local.status === "connected" ? "connected" : "unknown", service: null };
        }
        return { state: service.state || "unknown", service: service };
    }

    function renderBar(state, id) {
        var panel = document.getElementById("panel-" + id);
        if (!panel) return;
        var bar = document.getElementById("o365-conn-" + id);
        if (!bar) {
            bar = document.createElement("div");
            bar.id = "o365-conn-" + id;
            bar.className = "o365-conn";
            bar.setAttribute("role", "status");
            bar.setAttribute("aria-live", "polite");
            panel.insertBefore(bar, panel.firstChild);
        }
        var info = infoFor(state, id);
        var service = info.service;
        var mark = tone(info.state) === "error" ? " is-error"
            : tone(info.state) === "ok" ? " is-ok" : "";
        var markup = '<span class="o365-conn-dot' + mark + '" aria-hidden="true"></span>'
            + '<span class="o365-conn-text">' + esc(copy(info.state)) + '</span>';
        if (service) {
            markup += '<span class="o365-conn-items">' + esc(itemsText(service)) + '</span>'
                + '<span class="o365-conn-sync">' + esc(t("o365-last-sync", "Last Sync"))
                + ": " + esc(formatWhen(lastSyncOf(service))) + '</span>';
        } else {
            markup += '<span class="o365-conn-sync">' + esc(t("o365-last-sync", "Last Sync"))
                + ": " + esc(t("o365-never", "Never")) + '</span>';
        }
        markup += '<button type="button" class="o365-btn o365-conn-refresh" data-o365-refresh="'
            + esc(id) + '">' + esc(t("o365-refresh-scope", "Refresh this tab")) + '</button>';
        bar.innerHTML = markup;
        var hint = HINTS[hintKey(info.state, service)];
        if (hint) {
            var note = document.createElement("span");
            note.className = "o365-conn-hint";
            note.textContent = t(hint[0], hint[1]);
            bar.appendChild(note);
        }
    }

    function syncModeText(mode) {
        if (mode === "change_feed") return t("o365-sync-mode-change-feed", "Change feed");
        if (mode === "on_demand") return t("o365-sync-mode-on-demand", "On demand");
        if (mode === "none") return t("o365-sync-mode-none", "No scheduled sync");
        return mode ? String(mode) : "";
    }

    function renderServices(state, containerId) {
        var host = document.getElementById(containerId);
        if (!host) return;
        if (!state || !state.servicesLoaded || !state.services
            || Object.keys(state.services).length === 0) {
            host.innerHTML = '<div class="o365-empty">'
                + esc(t("o365-status-unknown", "Status unavailable")) + '</div>';
            return;
        }
        var order = ["onedrive", "sharepoint", "calendar", "teams"];
        host.innerHTML = order.map(function (id) {
            var service = serviceOf(state, id);
            if (!service) return "";
            var badge = tone(service.state) === "ok" ? "o365-badge-connected"
                : tone(service.state) === "error" ? "o365-badge-error" : "o365-badge-disconnected";
            var detail = [];
            if (service.account) detail.push(esc(service.account));
            if (typeof service.items === "number") detail.push(esc(itemsText(service)));
            if (service.sync_mode) detail.push(esc(syncModeText(service.sync_mode)));
            detail.push(esc(t("o365-last-sync", "Last Sync")) + ": " + esc(formatWhen(lastSyncOf(service))));
            var hint = HINTS[hintKey(service.state || "unknown", service)];
            var hintHtml = hint
                ? '<div class="o365-settings-desc o365-service-hint">' + esc(t(hint[0], hint[1])) + '</div>'
                : "";
            return '<div class="o365-settings-row o365-service-row"><div>'
                + '<div class="o365-settings-label">' + esc(service.label || id)
                + ' <span class="o365-badge ' + badge + '">' + esc(copy(service.state)) + '</span></div>'
                + '<div class="o365-settings-desc">' + detail.join(" · ") + '</div>'
                + hintHtml
                + '</div></div>';
        }).join("");
    }

    function statValue(state, id, fallback) {
        var service = serviceOf(state, id);
        if (service && typeof service.items === "number") return String(service.items);
        if (state && state.servicesLoaded) return "—";
        if (typeof fallback === "number") return String(fallback);
        return "—";
    }

    window.O365Status = {
        copy: copy,
        lastSyncOf: lastSyncOf,
        renderBar: renderBar,
        renderServices: renderServices,
        statValue: statValue
    };
})();
