"use strict";

// #4388 — Pluggy Open Finance pilot controls for Brazilian business accounts.
// This module renders the Pluggy detail section and shared helpers; the click
// actions live in 03d_banking_pluggy_actions.js. Only masked account labels
// and minimum consent metadata reach the DOM; environment, support matrix,
// discovery, account selection, consent activation and cursor imports are
// explicit user actions.
(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function escapeHtml(value) {
        return namespace.escapeHtml(value === null || value === undefined ? "" : String(value));
    }

    function isPluggy(provider) {
        var id = String(provider && (provider.id || provider) || "").trim().toLowerCase();
        return id === "pluggy";
    }

    function connectionFor(provider, state) {
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        return rows.find(function (row) {
            return String(row && row.provider_slug || "").trim().toLowerCase() === "pluggy";
        }) || null;
    }

    function consentOf(row) {
        return row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
    }

    function formatWhen(value) {
        if (value === null || value === undefined || value === "") {
            return t("integrations-banking-not-specified", "Not specified");
        }
        var raw = String(value);
        var date = new Date(/^\d+$/.test(raw) && raw.length <= 10 ? Number(raw) * 1000 : raw);
        if (Number.isNaN(date.getTime())) return raw;
        return date.toLocaleString();
    }

    function environmentLabel(value) {
        var key = String(value || "sandbox").trim().toLowerCase();
        if (key === "production" || key === "live") {
            return t("integrations-banking-pluggy-env-production", "Production (pending verification)");
        }
        return t("integrations-banking-pluggy-env-sandbox", "Sandbox");
    }

    function accountTypeLabel(value) {
        var key = String(value || "").trim().toLowerCase();
        if (key === "business_checking") {
            return t("integrations-banking-pluggy-account-type-checking", "Business checking");
        }
        if (key === "business_savings") {
            return t("integrations-banking-pluggy-account-type-savings", "Business savings (unsupported)");
        }
        return t("integrations-banking-pluggy-account-type-unsupported", "Unsupported account type");
    }

    function limitationLabel(code) {
        var key = String(code || "").trim().toLowerCase();
        var keys = {
            pending_authorization: ["integrations-banking-pluggy-limitation-pending-authorization", "Authorization is waiting for the provider."],
            pending_approval: ["integrations-banking-pluggy-limitation-pending-approval", "Additional provider approval is required."],
            consent_revoked: ["integrations-banking-pluggy-limitation-consent-revoked", "Access was revoked at the provider."],
            consent_expired: ["integrations-banking-pluggy-limitation-consent-expired", "Consent expired at the provider."],
            unsupported_account_type: ["integrations-banking-pluggy-limitation-unsupported-account-type", "Account type is not supported for the pilot."],
            unsupported_currency: ["integrations-banking-pluggy-limitation-unsupported-currency", "Only BRL business accounts are supported."],
            production_permissions_pending: ["integrations-banking-pluggy-limitation-production-permissions-pending", "Production permissions are pending provider confirmation."],
            transactions_not_verified: ["integrations-banking-pluggy-limitation-transactions-not-verified", "Transaction capability is not verified for this institution."],
            connector_not_reported: ["integrations-banking-pluggy-limitation-connector-not-reported", "Provider connector identifier was not reported."],
            authorization_failed: ["integrations-banking-pluggy-limitation-authorization-failed", "Provider authorization failed or was rejected."]
        };
        var entry = keys[key] || ["integrations-banking-pluggy-limitation-generic", "Provider limitation reported."];
        return t(entry[0], entry[1]);
    }

    function errorMessage(error) {
        var status = error && typeof error.status === "number" ? error.status : 0;
        if (status === 403) {
            return t("integrations-banking-pluggy-pilot-denied", "This workspace is not enabled for the Pluggy pilot or you lack permission.");
        }
        if (status === 400) {
            return t("integrations-banking-pluggy-invalid-request", "The request was not accepted. Check provider identifiers and the account selection.");
        }
        if (status === 502) {
            return t("integrations-banking-pluggy-provider-unavailable", "Pluggy is unavailable right now. Try again later.");
        }
        return t("integrations-banking-pluggy-failed", "The Pluggy request failed. Nothing was changed.");
    }

    function renderPluggySection(provider, state) {
        if (!isPluggy(provider)) return "";
        var row = connectionFor(provider, state);
        if (!row) return "";
        var consent = consentOf(row);
        var status = typeof namespace.bankingEffectiveStatus === "function"
            ? namespace.bankingEffectiveStatus(row)
            : String(consent.status || "none");
        var statusText = typeof namespace.bankingStatusLabel === "function"
            ? namespace.bankingStatusLabel(status)
            : String(status || "");
        var environment = String(consent.environment || "sandbox").toLowerCase();
        var environmentText = environmentLabel(environment);
        var institution = namespace.text(
            consent.institution_name || consent.institution_id,
            t("integrations-banking-not-specified", "Not specified")
        );
        var accounts = Array.isArray(consent.masked_accounts)
            ? consent.masked_accounts.filter(function (value) { return typeof value === "string" && value.trim(); })
            : [];
        var accountText = accounts.length
            ? accounts.join(", ")
            : t("integrations-banking-no-account", "No authorized account");
        var pending = consent.pending_approval === true;
        var pendingText = pending
            ? t("integrations-banking-pluggy-approval-pending", "Additional approval pending")
            : t("integrations-banking-pluggy-approval-complete", "No additional approval pending");
        var expiryText = consent.expires_at
            ? t("integrations-banking-pluggy-expires", "Consent expires { $when }", { when: formatWhen(consent.expires_at) })
            : t("integrations-banking-not-specified", "Not specified");
        var revokedText = consent.revoked_at
            ? t("integrations-banking-pluggy-revoked-at", "Revoked { $when }", { when: formatWhen(consent.revoked_at) })
            : t("integrations-banking-not-specified", "Not specified");
        var limitation = consent.limitation
            ? limitationLabel(consent.limitation)
            : t("integrations-banking-pluggy-limitation-generic", "Provider limitation reported.");
        var productionOption = environment === "production" || environment === "live"
            ? '<option value="production" selected disabled>' + escapeHtml(environmentLabel("production")) + '</option>'
            : '<option value="production" disabled>' + escapeHtml(environmentLabel("production")) + '</option>';
        var connectionId = escapeHtml(row.id);
        return '<section class="integrations-detail-section integrations-pluggy-pilot" data-pluggy-pilot ' +
            'data-connection-id="' + connectionId + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(t("integrations-banking-pluggy-title", "Pluggy Open Finance pilot")) + '</h4>' +
            '<span>' + escapeHtml(t("integrations-banking-read-only", "Read-only")) + '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + escapeHtml(t("integrations-banking-environment", "Environment")) + '</dt><dd data-pluggy-env-label>' + escapeHtml(environmentText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-institution", "Institution")) + '</dt><dd>' + escapeHtml(institution) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-consent-status", "Consent status")) + '</dt><dd data-pluggy-status-label>' + escapeHtml(statusText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-pluggy-pending-approval", "Pending approval")) + '</dt><dd data-pluggy-pending-approval>' + escapeHtml(pendingText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-pluggy-expiry", "Consent expiry")) + '</dt><dd>' + escapeHtml(expiryText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-pluggy-revoked-at", "Revocation")) + '</dt><dd>' + escapeHtml(revokedText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-masked-accounts", "Masked accounts")) + '</dt><dd>' + escapeHtml(accountText) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-pluggy-account-types", "Supported account types")) + '</dt><dd>' +
            escapeHtml(accountTypeLabel("business_checking") + ", " + accountTypeLabel("business_savings")) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-pluggy-limitation", "Limitation")) + '</dt><dd>' + escapeHtml(limitation) + '</dd></div>' +
            '</dl>' +
            '<p class="integrations-readonly-note">' + escapeHtml(t("integrations-banking-pluggy-read-only-note", "Read account balances and transactions for selected Brazilian business accounts only. Transfers, payments and Pix initiation are never requested.")) + '</p>' +
            '<p class="integrations-readonly-note">' + escapeHtml(t("integrations-banking-pluggy-production-pending", "Production stays disabled until the contracted Pluggy permissions are confirmed; the pilot uses the sandbox environment.")) + '</p>' +
            '<p class="integrations-readonly-note integrations-pluggy-status" data-pluggy-status role="status" aria-live="polite"></p>' +
            '<div class="integrations-detail-meta">' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-environment", "Environment")) + '</span></span>' +
            '<select data-pluggy-environment>' +
            '<option value="sandbox"' + (environment === "sandbox" ? ' selected' : '') + '>' + escapeHtml(environmentLabel("sandbox")) + '</option>' +
            productionOption + '</select></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-pluggy-item-id", "Pluggy item ID")) + '</span></span>' +
            '<input type="text" data-pluggy-item-id maxlength="128" autocomplete="off" value="' + escapeHtml(consent.item_id || "") + '" aria-label="' + escapeHtml(t("integrations-banking-pluggy-item-id", "Pluggy item ID")) + '"></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-pluggy-connector-id", "Connector ID")) + '</span></span>' +
            '<input type="text" data-pluggy-connector-id maxlength="128" autocomplete="off" value="' + escapeHtml(consent.connector_id || "") + '" aria-label="' + escapeHtml(t("integrations-banking-pluggy-connector-id", "Connector ID")) + '"></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-pluggy-consent-id", "Consent ID")) + '</span></span>' +
            '<input type="text" data-pluggy-consent-id maxlength="128" autocomplete="off" value="' + escapeHtml(consent.consent_id || "") + '" aria-label="' + escapeHtml(t("integrations-banking-pluggy-consent-id", "Consent ID")) + '"></label>' +
            '</div>' +
            '<div class="integrations-detail-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-load-matrix">' + escapeHtml(t("integrations-banking-pluggy-load-matrix", "Load support matrix")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-discover-institutions">' + escapeHtml(t("integrations-banking-pluggy-discover-institutions", "Discover institutions")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-check-status">' + escapeHtml(t("integrations-banking-pluggy-check-status", "Check provider status")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-load-accounts">' + escapeHtml(t("integrations-banking-pluggy-load-accounts", "Load eligible accounts")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-activate">' + escapeHtml(t("integrations-banking-pluggy-activate", "Activate read-only consent")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-refresh">' + escapeHtml(t("integrations-banking-pluggy-refresh", "Refresh consent status")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="pluggy-sync">' + escapeHtml(t("integrations-banking-pluggy-sync", "Import transactions")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="revoke-banking-consent" data-connection-id="' + connectionId + '">' + escapeHtml(t("integrations-banking-pluggy-revoke", "Revoke Pluggy access")) + '</button>' +
            '</div>' +
            '<div class="integrations-readonly-note" data-pluggy-institutions hidden></div>' +
            '<div class="integrations-readonly-note" data-pluggy-accounts hidden></div>' +
            '<div class="integrations-readonly-note" data-pluggy-matrix hidden></div>' +
            '</section>';
    }

    var helpers = namespace.detailsHelpers = namespace.detailsHelpers || {};
    var originalDetail = helpers.renderBankingConnectionDetail;
    helpers.renderBankingConnectionDetail = function (provider, state) {
        var base = typeof originalDetail === "function" ? originalDetail(provider, state) : "";
        return base + renderPluggySection(provider, state);
    };

    function sectionFor(button) {
        return button && button.closest ? button.closest("[data-pluggy-pilot]") : null;
    }

    function rootOf(button) {
        return (button && button.closest && button.closest("[data-integrations-app]")) ||
            document.querySelector("[data-integrations-app]");
    }

    function endpoint(section, suffix) {
        var connectionId = section && section.getAttribute("data-connection-id");
        return namespace.connectionActionUrl(connectionId, "/banking/pluggy" + suffix);
    }

    function fieldValue(section, selector) {
        var input = section && section.querySelector(selector);
        return input ? String(input.value || "").trim() : "";
    }

    function requestBody(section) {
        return {
            item_id: fieldValue(section, "[data-pluggy-item-id]"),
            connector_id: fieldValue(section, "[data-pluggy-connector-id]"),
            consent_id: fieldValue(section, "[data-pluggy-consent-id]") || undefined,
            environment: fieldValue(section, "[data-pluggy-environment]") || "sandbox"
        };
    }

    function setStatus(section, message) {
        var status = section && section.querySelector("[data-pluggy-status]");
        if (status) status.textContent = message;
        return message;
    }

    function announce(root, message) {
        if (root && typeof namespace.announce === "function") {
            namespace.announce(root, message);
        }
    }

    function currentSection(root, connectionId) {
        var sections = root ? Array.prototype.slice.call(root.querySelectorAll("[data-pluggy-pilot]")) : [];
        return sections.find(function (section) {
            return !connectionId || section.getAttribute("data-connection-id") === connectionId;
        }) || sections[0] || null;
    }

    async function refreshAfterAction(root, section, message) {
        var connectionId = section && section.getAttribute("data-connection-id");
        if (typeof namespace.loadConnected === "function") {
            await namespace.loadConnected(root);
        }
        if (typeof namespace.renderDetails === "function") {
            namespace.renderDetails(root);
        }
        var next = currentSection(root, connectionId);
        setStatus(next, message);
        announce(root, message);
        return next;
    }

    function renderMatrix(section, data) {
        var box = section.querySelector("[data-pluggy-matrix]");
        if (!box) return;
        var rows = Array.isArray(data.matrix) ? data.matrix : [];
        var html = '<p>' + escapeHtml(t("integrations-banking-pluggy-matrix-title", "Support matrix")) + '</p>';
        if (data.production_pending) {
            html += '<p>' + escapeHtml(t("integrations-banking-pluggy-production-pending", "Production stays disabled until the contracted Pluggy permissions are confirmed; the pilot uses the sandbox environment.")) + '</p>';
        }
        if (!rows.length) {
            html += '<p>' + escapeHtml(t("integrations-banking-pluggy-account-type-unsupported", "Unsupported account type")) + '</p>';
        } else {
            html += rows.map(function (entry) {
                var enabled = entry.enabled === true;
                var statusText = enabled
                    ? t("integrations-banking-pluggy-enabled", "Enabled")
                    : t("integrations-banking-pluggy-disabled", "Disabled") + " — " + limitationLabel(entry.limitation);
                return '<p data-pluggy-matrix-row>' + escapeHtml(entry.institution_name || entry.institution || "") +
                    ' · ' + escapeHtml(accountTypeLabel(entry.account_type)) +
                    ' · ' + escapeHtml(environmentLabel(entry.environment)) +
                    ' · ' + escapeHtml(statusText) + '</p>';
            }).join("");
        }
        box.innerHTML = html;
        box.hidden = false;
    }

    function renderInstitutions(section, data) {
        var box = section.querySelector("[data-pluggy-institutions]");
        if (!box) return;
        var list = Array.isArray(data.institutions) ? data.institutions : [];
        var selectLabel = t("integrations-banking-pluggy-institution-select", "Select institution");
        var html = '<label class="integrations-field"><span class="integrations-field-label"><span>' +
            escapeHtml(selectLabel) + '</span></span>' +
            '<select data-pluggy-institution><option value="">' +
            escapeHtml(selectLabel) + '</option>';
        list.forEach(function (institution) {
            var enabled = institution.enabled === true && institution.connector_id;
            var label = String(institution.name || institution.slug || "");
            if (!enabled) label += " — " + limitationLabel(institution.limitation);
            html += '<option value="' + escapeHtml(enabled ? String(institution.connector_id) : "") + '"' +
                (enabled ? "" : " disabled") +
                ' data-slug="' + escapeHtml(institution.slug || "") +
                '" data-name="' + escapeHtml(institution.name || "") + '">' +
                escapeHtml(label) + '</option>';
        });
        html += '</select></label>';
        box.innerHTML = html;
        box.hidden = false;
    }

    function renderAccounts(section, data) {
        var box = section.querySelector("[data-pluggy-accounts]");
        if (!box) return;
        var accounts = Array.isArray(data.accounts) ? data.accounts : [];
        var html = '<p>' + escapeHtml(t("integrations-banking-pluggy-accounts-title", "Eligible business accounts")) + '</p>';
        if (!accounts.length) {
            html += '<p>' + escapeHtml(t("integrations-banking-pluggy-no-accounts", "No eligible BRL business accounts were reported for this item.")) + '</p>';
        } else {
            html += accounts.map(function (account) {
                var eligible = account.eligible === true;
                var label = String(account.masked_label || "") + " · " + accountTypeLabel(account.account_type);
                if (!eligible) label += " — " + limitationLabel(account.limitation);
                return '<label class="integrations-field"><span class="integrations-field-label">' +
                    '<input type="checkbox" data-pluggy-account value="' + escapeHtml(account.account_id || "") + '"' +
                    (account.selected ? " checked" : "") + (eligible ? "" : " disabled") + '> ' +
                    escapeHtml(label) + '</span></label>';
            }).join("");
        }
        box.innerHTML = html;
        box.hidden = false;
    }

    function selectedAccounts(section) {
        return Array.prototype.slice.call(section.querySelectorAll("[data-pluggy-account]:checked"))
            .map(function (input) { return String(input.value || "").trim(); })
            .filter(function (value) { return !!value; });
    }

    namespace.pluggyPilot = {
        t: t,
        escapeHtml: escapeHtml,
        environmentLabel: environmentLabel,
        accountTypeLabel: accountTypeLabel,
        limitationLabel: limitationLabel,
        errorMessage: errorMessage,
        sectionFor: sectionFor,
        rootOf: rootOf,
        endpoint: endpoint,
        fieldValue: fieldValue,
        requestBody: requestBody,
        setStatus: setStatus,
        announce: announce,
        currentSection: currentSection,
        refreshAfterAction: refreshAfterAction,
        renderMatrix: renderMatrix,
        renderInstitutions: renderInstitutions,
        renderAccounts: renderAccounts,
        selectedAccounts: selectedAccounts
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
