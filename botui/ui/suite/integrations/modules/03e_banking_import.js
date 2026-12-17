"use strict";

(function (namespace) {
    var BANKING_PROVIDERS = ["wise", "pluggy", "plaid", "truelayer"];

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function isBanking(provider) {
        var id = String(provider && (provider.id || provider) || "").trim().toLowerCase();
        return BANKING_PROVIDERS.indexOf(id) !== -1;
    }

    function connectionFor(provider, state) {
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        var id = String(provider && provider.id || "").trim().toLowerCase();
        return rows.find(function (row) {
            return String(row && row.provider_slug || "").trim().toLowerCase() === id;
        }) || null;
    }

    function formatWhen(value) {
        if (!value) return t("integrations-banking-import-never", "Never");
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return String(value);
        return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(date);
    }

    function maskedAccounts(row) {
        var importState = row && row.banking_import && typeof row.banking_import === "object" ? row.banking_import : {};
        var consent = row && row.banking_consent && typeof row.banking_consent === "object" ? row.banking_consent : {};
        var raw = Array.isArray(importState.masked_accounts) ? importState.masked_accounts
            : (Array.isArray(consent.masked_accounts) ? consent.masked_accounts : []);
        return raw.map(function (entry) {
            if (typeof entry === "string") return entry;
            if (entry && typeof entry === "object" && typeof entry.masked_account === "string") {
                return entry.masked_account;
            }
            return "";
        }).filter(function (entry) { return entry.trim(); });
    }

    function stateLabel(state) {
        var value = String(state || "unknown").trim().toLowerCase();
        var labels = {
            verified: ["integrations-banking-import-state-verified", "Verified"],
            partial: ["integrations-banking-import-state-partial", "Partial"],
            failed: ["integrations-banking-import-state-failed", "Failed"],
            revoked: ["integrations-banking-import-state-revoked", "Revoked"],
            running: ["integrations-banking-import-state-running", "Running"],
            pending: ["integrations-banking-import-state-pending", "Pending"],
            unknown: ["integrations-banking-import-state-unknown", "Not run yet"]
        };
        var entry = labels[value] || labels.unknown;
        return t(entry[0], entry[1]);
    }

    function errorLabel(code) {
        var value = String(code || "").trim().toLowerCase();
        var reasons = {
            connector_unavailable: ["integrations-banking-import-error-connector-unavailable", "No read adapter is available for this provider yet."],
            no_provider_configured: ["integrations-banking-import-error-connector-unavailable", "No read adapter is available for this provider yet."],
            consent_inactive: ["integrations-banking-import-error-consent-inactive", "Banking consent is not active."],
            consent_revoked_before_commit: ["integrations-banking-import-error-consent-revoked-before-commit", "Access was revoked before the import committed."],
            provider_rate_limited: ["integrations-banking-import-error-provider-rate-limited", "The provider is rate limiting requests. Retry shortly."],
            provider_unavailable: ["integrations-banking-import-error-provider-unavailable", "The provider is unavailable. Retry later."]
        };
        var entry = reasons[value] || ["integrations-banking-import-error-generic", "The import failed."];
        return t(entry[0], entry[1]);
    }

    function runOf(row) {
        var importState = row && row.banking_import && typeof row.banking_import === "object" ? row.banking_import : {};
        return importState.run && typeof importState.run === "object" ? importState.run : {};
    }

    function renderImportSection(provider, state) {
        if (!isBanking(provider)) return "";
        var row = connectionFor(provider, state);
        if (!row) return "";
        var importState = row.banking_import && typeof row.banking_import === "object" ? row.banking_import : {};
        var run = runOf(row);
        var accounts = maskedAccounts(row);
        var accountText = accounts.length
            ? accounts.join(", ")
            : t("integrations-banking-no-account", "No authorized account");
        var runState = importState.state || run.state || "unknown";
        var revoked = String(runState).toLowerCase() === "revoked" ||
            String(importState.consent_state || (row.banking_consent && row.banking_consent.status) || "").toLowerCase() === "revoked";
        var counts = t("integrations-banking-import-counts",
            "Added { $added } · Updated { $updated } · Skipped { $skipped } · Failed { $failed }", {
                added: String(run.added || 0),
                updated: String(run.updated || 0),
                skipped: String(run.skipped || 0),
                failed: String(run.failed || 0)
            });
        var quarantined = Number(run.quarantined || 0);
        var errorCode = run.error_reason || "";
        var lastAttempt = importState.last_attempt || run.last_attempt || "";
        var lastSuccess = importState.last_success || "";
        var disabled = revoked ? ' disabled aria-disabled="true"' : "";
        var statusText = errorCode
            ? t("integrations-banking-import-refresh-failed", "Import could not run: { $reason }", {
                reason: errorLabel(errorCode)
            })
            : (run.run_id ? counts : t("integrations-banking-import-no-run", "No import has run yet."));
        return '<section class="integrations-detail-section integrations-banking-import" data-banking-import>' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-banking-import-title", "Bank transaction import")) +
            '</h4><span data-banking-import-state>' + namespace.escapeHtml(stateLabel(runState)) + '</span></div>' +
            '<dl class="integrations-detail-meta integrations-banking-import-meta">' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-masked-accounts", "Masked accounts")) +
            '</dt><dd data-banking-import-accounts>' + namespace.escapeHtml(accountText) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-import-last-attempt", "Last attempt")) +
            '</dt><dd data-banking-import-last-attempt>' + namespace.escapeHtml(formatWhen(lastAttempt)) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-import-last-success", "Last success")) +
            '</dt><dd data-banking-import-last-success>' + namespace.escapeHtml(formatWhen(lastSuccess)) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-import-run-state", "Run state")) +
            '</dt><dd>' + namespace.escapeHtml(stateLabel(runState)) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-import-counts-label", "This run")) +
            '</dt><dd data-banking-import-counts>' + namespace.escapeHtml(counts) + '</dd></div>' +
            '</dl>' +
            (quarantined > 0
                ? '<p class="integrations-readonly-note" data-banking-import-quarantined>' +
                    namespace.escapeHtml(t("integrations-banking-import-quarantined", "Quarantined for review: { $count }", { count: String(quarantined) })) + '</p>'
                : '') +
            '<p class="integrations-readonly-note integrations-banking-import-status" data-banking-import-status role="status" aria-live="polite">' +
            namespace.escapeHtml(statusText) + '</p>' +
            (revoked
                ? '<p class="integrations-readonly-note">' +
                    namespace.escapeHtml(t("integrations-banking-import-revoked-note", "Access is revoked. Reconnect the account before refreshing.")) + '</p>'
                : '') +
            '<div class="integrations-banking-import-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="refresh-banking-import" data-connection-id="' +
            namespace.escapeHtml(row.id) + '"' + disabled + '>' +
            namespace.escapeHtml(t("integrations-banking-import-refresh", "Refresh transactions")) + '</button>' +
            '</div></section>';
    }

    namespace.renderBankingImportSection = renderImportSection;

    var helpers = namespace.detailsHelpers = namespace.detailsHelpers || {};
    var originalDetail = helpers.renderBankingConnectionDetail;
    helpers.renderBankingConnectionDetail = function (provider, state) {
        var base = typeof originalDetail === "function" ? originalDetail(provider, state) : "";
        return base + renderImportSection(provider, state);
    };

    async function refreshImport(button, root) {
        var connectionId = button.getAttribute("data-connection-id");
        var url = namespace.connectionActionUrl(connectionId, "/refresh");
        var status = button.closest("[data-banking-import]") && button.closest("[data-banking-import]").querySelector("[data-banking-import-status]");
        if (!url) {
            if (status) status.textContent = t("integrations-banking-import-refresh-failed", "Import could not run: { $reason }", {
                reason: errorLabel("")
            });
            return;
        }
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        if (status) status.textContent = t("integrations-banking-import-refreshing", "Importing bank transactions…");
        try {
            var result = await namespace.fetchJson(url, { method: "POST", body: {} });
            var verified = result && result.verified === true;
            var message = verified
                ? t("integrations-banking-import-refresh-ok",
                    "Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }", {
                        added: String(result.added || 0), updated: String(result.updated || 0),
                        skipped: String(result.skipped || 0), failed: String(result.failed || 0)
                    })
                : t("integrations-banking-import-refresh-partial",
                    "Import completed with issues: failed { $failed }. Existing verified data was kept.", {
                        failed: String((result && result.failed) || 0)
                    });
            namespace.announce(root, message);
            await namespace.loadConnected(root);
            var state = namespace.getState(root);
            if (state && state.selectedProviderId && typeof namespace.renderDetails === "function") {
                namespace.renderDetails(root);
                var nextStatus = root.querySelector("[data-banking-import-status]");
                if (nextStatus) nextStatus.textContent = message;
            }
        } catch (error) {
            var detail = error && error.body && (error.body.detail || error.body.error || error.body.message);
            var reason = errorLabel(detail || (result && result.reason) || "");
            var failure = t("integrations-banking-import-refresh-failed", "Import could not run: { $reason }", {
                reason: reason
            });
            if (status) status.textContent = failure;
            namespace.announce(root, failure);
            button.disabled = false;
            button.removeAttribute("aria-busy");
        }
    }

    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest
            ? event.target.closest('[data-action="refresh-banking-import"]')
            : null;
        if (!button || button.disabled) return;
        var root = document.querySelector("[data-integrations-app]");
        if (!root) return;
        event.preventDefault();
        event.stopPropagation();
        refreshImport(button, root);
    });
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
