"use strict";

// #4386 — read-only banking consent controls. Reuses the existing details
// panel, Connected row and revoke confirmation; only masked account labels
// and minimum metadata ever reach the DOM.
(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    var bankingIds = ["wise", "pluggy", "plaid", "truelayer"];
    namespace.bankingProviderIds = bankingIds;

    namespace.isBankingProvider = function (value) {
        var slug = String(value && typeof value === "object"
            ? (value.provider_slug || value.id || "")
            : (value || "")).trim().toLowerCase();
        return bankingIds.indexOf(slug) !== -1;
    };

    function consentOf(row) {
        return row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : null;
    }

    function latestOf(row) {
        return row && row.banking_authorization && typeof row.banking_authorization === "object"
            ? row.banking_authorization : null;
    }

    namespace.bankingEffectiveStatus = function (row) {
        var consent = consentOf(row);
        if (!consent) {
            var latest = latestOf(row);
            var latestStatus = latest ? String(latest.status || "").toLowerCase() : "";
            if (latestStatus === "pending" || latestStatus === "processing") return "pending";
            if (latestStatus === "denied") return "denied";
            if (latestStatus === "failed") return "failed";
            if (latestStatus === "expired") return "expired";
            return "none";
        }
        var status = String(consent.status || "").trim().toLowerCase();
        if (status === "active" && consent.expires_at) {
            var rawExpiry = consent.expires_at;
            var expiryDate = typeof rawExpiry === "number" || String(rawExpiry).length <= 10
                ? new Date(Number(rawExpiry) * 1000)
                : new Date(rawExpiry);
            if (!Number.isNaN(expiryDate.getTime()) && expiryDate.getTime() <= Date.now()) {
                return "expired";
            }
        }
        return status || "none";
    };

    namespace.bankingStatusLabel = function (status) {
        switch (String(status || "").toLowerCase()) {
        case "active":
            return t("integrations-banking-status-active", "Active");
        case "pending":
            return t("integrations-banking-status-pending", "Pending authorization");
        case "expired":
            return t("integrations-banking-status-expired", "Consent expired");
        case "revoked":
            return t("integrations-banking-status-revoked", "Revoked");
        case "denied":
            return t("integrations-banking-status-denied", "Denied or cancelled");
        case "failed":
            return t("integrations-banking-status-failed", "Authorization failed");
        default:
            return t("integrations-banking-status-none", "Not authorized");
        }
    };

    function detailFor(row) {
        var status = namespace.bankingEffectiveStatus(row);
        var consent = consentOf(row);
        if (consent && consent.provider_revocation_pending) {
            return t("integrations-banking-provider-revocation-pending", "Provider revocation cleanup is pending.");
        }
        if (status === "active") {
            return t("integrations-banking-active-detail", "Read-only access is active for the selected accounts.");
        }
        if (status === "pending") {
            return t("integrations-banking-pending-detail", "Authorization is waiting for the provider. Nothing is active until it completes.");
        }
        if (status === "denied") {
            return t("integrations-banking-denied-detail", "Authorization was cancelled or denied at the provider. No active grant was created.");
        }
        if (status === "failed") {
            return t("integrations-banking-failed-detail", "Authorization did not complete and no active grant was created. Try again.");
        }
        if (status === "expired") {
            return t("integrations-banking-expired-detail", "This consent expired. Renew or reconnect to authorize again.");
        }
        if (status === "revoked") {
            return t("integrations-banking-revoked-detail", "Access was revoked. Reconnect to grant read-only access again.");
        }
        return t("integrations-banking-connection-unavailable", "This connection has no active read-only consent. Authorize access to use it.");
    }
    namespace.bankingStatusDetail = detailFor;

    function formatExpiry(value) {
        if (!value) return "";
        var raw = String(value);
        var date = new Date(raw.length <= 10 ? Number(raw) * 1000 : raw);
        if (Number.isNaN(date.getTime())) return "";
        return typeof namespace.relativeDate === "function" && raw.length > 10
            ? namespace.relativeDate(raw) || raw
            : date.toLocaleString();
    }

    function maskedAccounts(row) {
        var consent = consentOf(row);
        var accounts = consent && Array.isArray(consent.masked_accounts)
            ? consent.masked_accounts.filter(function (value) { return typeof value === "string" && value.trim(); })
            : [];
        return accounts.length ? accounts.join(", ") : t("integrations-banking-no-account", "No authorized account");
    }

    function scopesText(row) {
        var consent = consentOf(row);
        var scopes = consent && Array.isArray(consent.granted_scopes)
            ? consent.granted_scopes.filter(function (value) { return typeof value === "string" && value.trim(); })
            : [];
        return scopes.length ? scopes.join(", ") : t("integrations-banking-no-scopes", "No permissions granted");
    }

    namespace.bankingConnectionActions = function (row) {
        if (!row || !namespace.isBankingProvider(row.provider_slug)) return "";
        var status = namespace.bankingEffectiveStatus(row);
        var id = namespace.escapeHtml(namespace.text(row.id, ""));
        if (!id) return "";
        var buttons = [];
        if (status === "active") {
            buttons.push('<button class="integrations-button integrations-button-subtle" type="button" data-action="start-banking-consent" data-banking-mode="renew" data-connection-id="' + id + '">' +
                namespace.escapeHtml(t("integrations-banking-renew", "Renew access")) + '</button>');
            buttons.push('<button class="integrations-button integrations-button-subtle" type="button" data-action="revoke-banking-consent" data-connection-id="' + id + '">' +
                namespace.escapeHtml(t("integrations-banking-revoke", "Revoke access")) + '</button>');
        } else {
            var label = (status === "revoked" || status === "expired")
                ? t("integrations-banking-reconnect", "Reconnect")
                : t("integrations-banking-authorize", "Authorize read-only access");
            buttons.push('<button class="integrations-button integrations-button-subtle" type="button" data-action="start-banking-consent" data-banking-mode="authorize" data-connection-id="' + id + '">' +
                namespace.escapeHtml(label) + '</button>');
            if (status === "revoked" || status === "pending") {
                buttons.push('<button class="integrations-button integrations-button-subtle" type="button" data-action="revoke-banking-consent" data-connection-id="' + id + '">' +
                    namespace.escapeHtml(t("integrations-banking-revoke", "Revoke access")) + '</button>');
            }
        }
        return '<div class="integrations-row-actions" data-banking-consent-actions>' + buttons.join("") + '</div>';
    };

    namespace.renderBankingConsentPanel = function (root, provider, state) {
        if (!provider || !namespace.isBankingProvider(provider.id)) return "";
        var rows = (state && Array.isArray(state.connectors) ? state.connectors : [])
            .filter(function (row) { return row.provider_slug === provider.id; });
        var row = rows.length ? rows[0] : null;
        if (!row) return "";
        var consent = consentOf(row);
        var status = namespace.bankingEffectiveStatus(row);
        var detail = detailFor(row);
        var expiry = consent && consent.expires_at ? formatExpiry(consent.expires_at) : "";
        var expiryText = expiry
            ? (status === "expired"
                ? t("integrations-banking-expired", "Consent expired { $when }", { when: expiry })
                : t("integrations-banking-expires", "Consent expires { $when }", { when: expiry }))
            : t("integrations-banking-not-specified", "Not specified");
        var institution = consent && (consent.institution_name || consent.institution_id)
            ? String(consent.institution_name || consent.institution_id)
            : t("integrations-banking-not-specified", "Not specified");
        var environment = consent && consent.environment
            ? String(consent.environment)
            : t("integrations-banking-not-specified", "Not specified");
        return '<section class="integrations-detail-section" data-banking-consent-section>' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-banking-consent-panel-title", "Banking consent")) + '</h4>' +
            '<span class="integrations-pill" data-banking-consent-state="' + namespace.escapeHtml(status) + '">' +
            namespace.escapeHtml(namespace.bankingStatusLabel(status)) + '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-institution", "Institution")) + '</dt><dd>' + namespace.escapeHtml(institution) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-environment", "Environment")) + '</dt><dd>' + namespace.escapeHtml(environment) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-affected-accounts", "Affected accounts")) + '</dt><dd>' + namespace.escapeHtml(maskedAccounts(row)) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-scopes", "Granted permissions")) + '</dt><dd>' + namespace.escapeHtml(scopesText(row)) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-permissions", "Read permissions")) + '</dt><dd>' + namespace.escapeHtml(expiryText) + '</dd></div>' +
            '</dl>' +
            '<p class="integrations-readonly-note">' +
            namespace.escapeHtml(t("integrations-banking-import-permission", "Read account balances, statements and transactions only. Transfers, payments and Pix are never allowed.")) + '</p>' +
            '<p class="integrations-readonly-note" data-banking-consent-status role="status" aria-live="polite">' +
            namespace.escapeHtml(detail) + '</p>' +
            namespace.bankingConnectionActions(row) +
            '</section>';
    };

    function errorMessage(error) {
        var status = error && typeof error.status === "number" ? error.status : 0;
        if (status === 503) {
            return t("integrations-banking-vault-unavailable", "Credential vault unavailable. Nothing was authorized; try again shortly.");
        }
        if (status === 403 || status === 401) {
            return t("integrations-banking-permission-denied", "You do not have permission to connect this banking workspace.");
        }
        return t("integrations-banking-start-failed", "Could not start authorization. No access was granted.");
    }

    namespace.startBankingConsent = async function (root, connectionId, mode, button) {
        var suffix = mode === "renew" ? "/banking/renew" : "/banking/consent";
        var url = namespace.connectionActionUrl(connectionId, suffix);
        if (!url) {
            namespace.announce(root, t("integrations-banking-workspace-context", "This action needs a workspace context."));
            return;
        }
        if (button) button.disabled = true;
        try {
            var consentBody = { accounts: [], scopes: [] };
            var state = typeof namespace.getState === "function" ? namespace.getState(root) : null;
            var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
            var currentRow = rows.find(function (row) {
                return String(row && row.id || "") === String(connectionId || "");
            }) || null;
            if (currentRow && String(currentRow.provider_slug || "").toLowerCase() === "truelayer" &&
                typeof namespace.checkBankingTruelayerEligibility === "function") {
                var selection = typeof namespace.bankingTruelayerSelectionPayload === "function"
                    ? namespace.bankingTruelayerSelectionPayload(currentRow, state) : null;
                if (selection) {
                    var report = await namespace.checkBankingTruelayerEligibility(root, connectionId, selection);
                    if (!report || report.ready !== true) {
                        namespace.announce(root, typeof namespace.bankingTruelayerEligibilitySummary === "function"
                            ? namespace.bankingTruelayerEligibilitySummary(report)
                            : t("integrations-availability-unavailable", "Unavailable"));
                        if (button) button.disabled = false;
                        return;
                    }
                    consentBody.country = selection.country || "";
                    consentBody.institution = selection.institution || null;
                    consentBody.account_metadata = Array.isArray(selection.accounts) ? selection.accounts : [];
                    consentBody.accounts = (Array.isArray(report.eligible_accounts) ? report.eligible_accounts : [])
                        .map(function (account) { return account && account.account_id; })
                        .filter(function (accountId) { return typeof accountId === "string" && accountId.trim(); });
                    consentBody.scopes = Array.isArray(selection.scopes) ? selection.scopes : [];
                    if (selection.institution && selection.institution.institution_id) {
                        consentBody.institution_id = selection.institution.institution_id;
                    }
                    if (selection.institution && selection.institution.display_name) {
                        consentBody.institution_name = selection.institution.display_name;
                    }
                }
            }
            var payload = await namespace.fetchJson(url, {
                method: "POST",
                body: consentBody
            });
            var target = namespace.safeUrl(payload && payload.authorization_url);
            if (!target) {
                throw new Error("Authorization URL unavailable");
            }
            namespace.announce(root, t("integrations-banking-redirect", "Redirecting to the provider authorization…"));
            window.location.assign(target);
        } catch (error) {
            namespace.announce(root, errorMessage(error));
            if (button) button.disabled = false;
        }
    };

    namespace.revokeBankingConsent = async function (root, connectionId) {
        var url = namespace.connectionActionUrl(connectionId, "/banking/revoke");
        if (!url) {
            namespace.announce(root, t("integrations-banking-workspace-context", "This action needs a workspace context."));
            return;
        }
        var confirmed = await new Promise(function (resolve) {
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                window.GBModal.confirm(
                    t("integrations-banking-revoke-confirm", "Revoke banking access? The read-only grant and stored credentials will be removed; confirmed payments and audit history are kept."),
                    t("integrations-banking-revoke-title", "Revoke banking access"),
                    function () { resolve(true); },
                    function () { resolve(false); }
                );
            } else {
                resolve(false);
            }
        });
        if (!confirmed) return;
        try {
            var payload = await namespace.fetchJson(url, { method: "POST", body: {} });
            var pending = payload && (payload.provider_revocation_pending === true ||
                /pending/i.test(String(payload.provider_revocation || "")));
            namespace.announce(root, pending
                ? t("integrations-banking-revoked-pending", "Local access revoked. Provider credential cleanup is pending.")
                : t("integrations-banking-revoked", "Banking access revoked."));
        } catch (error) {
            var status = error && typeof error.status === "number" ? error.status : 0;
            namespace.announce(root, status === 503
                ? t("integrations-banking-vault-unavailable", "Credential vault unavailable. Nothing was authorized; try again shortly.")
                : t("integrations-banking-revoke-failed", "Could not revoke banking access. Nothing was changed."));
        }
        if (typeof namespace.loadConnected === "function") {
            await namespace.loadConnected(root);
        }
        if (typeof namespace.renderDetails === "function") {
            namespace.renderDetails(root);
        }
    };

    var originalProviderConnection = namespace.providerConnection;
    if (typeof originalProviderConnection === "function") {
        namespace.providerConnection = function (provider, state) {
            var row = originalProviderConnection(provider, state);
            if (row && namespace.isBankingProvider(row.provider_slug)) {
                return namespace.bankingEffectiveStatus(row) === "active" ? row : null;
            }
            return row;
        };
    }
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
