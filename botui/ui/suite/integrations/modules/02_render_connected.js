"use strict";

(function (namespace) {
    function tr(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        return params ? text.replace("{ $cause }", function () { return params.cause; }) : text;
    }

    function setStatusText(root, value) {
        namespace.query(root, "[data-connected-status]").textContent = value;
    }

    function formatDate(value) {
        if (!value) return "Never";
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return "Not reported";
        return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(date);
    }

    function relativeDate(value) {
        var rel = typeof namespace.relativeDate === "function" ? namespace.relativeDate(value) : "";
        return rel || formatDate(value);
    }

    function expiryState(value) {
        return typeof namespace.expiryState === "function" ? namespace.expiryState(value) : "";
    }

    function credentialAuditCell(row) {
        var version = "Credential v" + namespace.escapeHtml(String(row.credential_version));
        var parts = [];
        if (row.rotated_at || row.rotated_by) {
            var when = relativeDate(row.rotated_at) || formatDate(row.rotated_at);
            var who = namespace.text(row.rotated_by, "");
            parts.push("Rotated " + when + (who ? " by " + who : ""));
        } else if (row.updated_at || row.created_at) {
            var activity = relativeDate(row.updated_at || row.created_at) || formatDate(row.updated_at || row.created_at);
            parts.push("Updated " + activity);
        } else {
            parts.push("Rotation audit not recorded");
        }
        var state = expiryState(row.expires_at);
        if (row.expires_at) {
            var expiry = relativeDate(row.expires_at) || formatDate(row.expires_at);
            parts.push(state === "expired" ? "Expired " + expiry : "Expires " + expiry);
        }
        return '<span class="integrations-connected-name">' + version + '</span>' +
            '<span class="integrations-cell-subtext">' + namespace.escapeHtml(parts.join(" · ")) + '</span>';
    }

    function statusBadge(value) {
        var key = String(value).toLowerCase();
        var className = ["active", "healthy", "ok", "connected"].indexOf(key) !== -1 ? "is-healthy" :
            (["revoked", "failed", "error", "unhealthy", "expired"].indexOf(key) !== -1 ? "is-error" : "is-warning");
        return '<span class="integrations-health-badge ' + className + '">' + namespace.escapeHtml(namespace.titleCase(value, "Unknown")) + '</span>';
    }

    namespace.renderConnectedLoading = function (root) {
        var view = namespace.query(root, "[data-connected-view]");
        setStatusText(root, tr("integrations-loading-connected-services", "Loading connected services"));
        view.setAttribute("aria-busy", "true");
        view.innerHTML = '<div class="integrations-skeleton-grid" aria-hidden="true">' + namespace.skeletonCards(3) + '</div>';
    };

    function testCell(row) {
        return namespace.buildTestCell(row, {
            statusBadge: statusBadge,
            relativeDate: relativeDate,
            formatDate: formatDate,
            expiryState: expiryState
        });
    }
    function connectionRow(row) {
        var name = row.display_name || namespace.titleCase(row.provider_slug, "Connection");
        var expState = expiryState(row.expires_at);
        var expires = row.expires_at ? ((expState === "expired" ? "Expired " : "Expires ") + (relativeDate(row.expires_at) || formatDate(row.expires_at))) : "No expiry";
        var testLabel = row.last_test_status ? "Retest" : "Test";
        var bankingActions = typeof namespace.bankingConnectionActions === "function"
            ? namespace.bankingConnectionActions(row) : "";
        var actions = bankingActions || ('<div class="integrations-row-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="test-connection" data-connection-id="' + namespace.escapeHtml(row.id) + '" data-provider-slug="' + namespace.escapeHtml(row.provider_slug) + '">' + testLabel + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="sync-connection" data-connection-id="' + namespace.escapeHtml(row.id) + '" data-provider-slug="' + namespace.escapeHtml(row.provider_slug) + '">' + tr("integrations-connector-sync", "Sync") + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="rotate-connection" data-connection-id="' + namespace.escapeHtml(row.id) + '" data-provider-slug="' + namespace.escapeHtml(row.provider_slug) + '">Rotate</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="revoke-connection" data-connection-id="' + namespace.escapeHtml(row.id) + '">Revoke</button>' +
            '</div>');
        var rowStatus = String(row.status || "").toLowerCase();
        if (typeof namespace.isBankingProvider === "function" && namespace.isBankingProvider(row.provider_slug) &&
            typeof namespace.bankingEffectiveStatus === "function") {
            rowStatus = namespace.bankingEffectiveStatus(row);
        }
        var expClass = expState === "expired" ? ' class="is-expired"' : (expState === "soon" ? ' class="is-expiring-soon"' : '');
        return '<tr><td data-label="Service"><span class="integrations-connected-name">' + namespace.escapeHtml(name) + '</span>' +
            '<span class="integrations-connected-type">' + namespace.escapeHtml(namespace.titleCase(row.provider_slug, "Provider")) + ' / ' + namespace.escapeHtml(namespace.titleCase(row.auth_kind, "Auth")) + '</span>' +
            (typeof namespace.bankingConnectionMeta === "function" ? namespace.bankingConnectionMeta(row) : "") + '</td>' +
            '<td data-label="Status">' + statusBadge(rowStatus) + '</td>' +
            '<td data-label="Shared">' + namespace.sharedCell(row) + '</td>' +
            '<td data-label="Last test">' + testCell(row) + '</td>' +
            '<td data-label="Credential">' + credentialAuditCell(row) + '</td>' +
            '<td data-label="Expires"' + expClass + '><span>' + namespace.escapeHtml(expires) + '</span>' +
            (expState === "soon" ? '<span class="integrations-cell-subtext integrations-expiry-warning">Renew soon</span>' : '') +
            (expState === "expired" ? '<span class="integrations-cell-subtext integrations-expiry-warning">Credential expired</span>' : '') +
            '</td>' +
            '<td data-label="Actions">' + actions + '</td></tr>';
    }

    namespace.renderConnected = function (root) {
        var state = namespace.getState(root);
        var view = namespace.query(root, "[data-connected-view]");
        namespace.query(root, "[data-connected-status]").textContent = state.connectors.length + " connected service" + (state.connectors.length === 1 ? "" : "s");
        view.setAttribute("aria-busy", "false");
        if (!state.connectors.length) {
            view.innerHTML = namespace.stateView("0", "No connected services yet", "Open an available provider in Explore and use Connect to store its credentials in the secure vault.", "show-explore", "Explore providers", false);
            return;
        }
        var rows = state.connectors.map(connectionRow).join("");
        view.innerHTML = '<div class="integrations-table-wrap"><table class="integrations-connected-table">' +
            '<thead><tr><th>Service</th><th>Status</th><th>Shared</th><th>Last test</th><th>Credential</th><th>Expires</th><th>Actions</th></tr></thead>' +
            '<tbody>' + rows + '</tbody></table></div>' +
            '<p class="integrations-readonly-note">Credentials stay in the server-side vault; this inventory only shows sanitized metadata.</p>';
    };

    namespace.renderConnectedUnavailable = function (root) {
        var view = namespace.query(root, "[data-connected-view]");
        setStatusText(root, tr("o365-status-unknown", "Status unavailable"));
        view.setAttribute("aria-busy", "false");
        view.innerHTML = namespace.stateView("!", "Status unavailable", "The workspace context service did not answer, so connections cannot be listed right now. This is a status check failure, not a disconnected account. The provider catalog in Explore remains available.", "retry-connected", "Check again", true);
    };

    namespace.renderConnectedError = function (root, reason) {
        var view = namespace.query(root, "[data-connected-view]");
        setStatusText(root, tr("o365-status-unknown", "Status unavailable"));
        view.setAttribute("aria-busy", "false");
        var copy = tr("integrations-connected-refresh-failed",
            "The connection service did not answer this request, so the list cannot be shown. This is a status check failure, not a disconnected account.");
        if (reason) {
            copy += " " + tr("integrations-connected-refresh-cause", "Reported cause: { $cause }.", { cause: reason });
        }
        view.innerHTML = namespace.stateView("!", "Status unavailable", copy, "retry-connected", "Check again", true);
    };

    namespace.renderConnectedNoContext = function (root) {
        var view = namespace.query(root, "[data-connected-view]");
        setStatusText(root, tr("settings-ai-no-active-bot", "No active bot/workspace context"));
        view.setAttribute("aria-busy", "false");
        view.innerHTML = namespace.stateView("0", "No active bot/workspace context",
            "Connections belong to a bot. This installation has no active bot yet, so there is nothing to list; the provider catalog in Explore is still available.",
            "retry-connected", "Check again", false);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
