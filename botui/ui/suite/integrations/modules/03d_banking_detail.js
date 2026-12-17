"use strict";

(function (namespace) {
    var BANKING_PROVIDERS = ["wise", "pluggy", "plaid", "truelayer"];
    var STALE_AFTER_MS = 24 * 60 * 60 * 1000;

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function isBankingProvider(provider) {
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

    function consentOf(row) {
        return row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
    }

    function maskedAccounts(row) {
        var consent = consentOf(row);
        var raw = Array.isArray(consent.masked_accounts) ? consent.masked_accounts
            : (Array.isArray(consent.accounts) ? consent.accounts : []);
        return raw.filter(function (account) {
            return typeof account === "string" && account.trim();
        });
    }

    function consentStatus(row) {
        var consent = consentOf(row);
        return String(consent.status || consent.consent_condition || row && row.status || "")
            .trim().toLowerCase();
    }

    namespace.bankingFreshness = function (row) {
        var status = consentStatus(row);
        if (status === "revoked") {
            return { key: "revoked", label: t("integrations-banking-freshness-revoked", "Access revoked") };
        }
        if (status === "expired") {
            return { key: "expired", label: t("integrations-banking-freshness-expired", "Consent expired") };
        }
        if (status === "pending") {
            return { key: "pending", label: t("integrations-banking-freshness-pending", "Pending verification") };
        }
        var consent = consentOf(row);
        var verified = row && (row.last_verified_sync || row.last_verified_sync_at);
        verified = verified || consent.last_verified_sync || consent.last_verified_sync_at || "";
        if (!verified) {
            return { key: "never", label: t("integrations-banking-freshness-never", "Not verified yet") };
        }
        var parsed = Date.parse(verified);
        if (Number.isNaN(parsed)) {
            return { key: "pending", label: t("integrations-banking-freshness-pending", "Pending verification") };
        }
        if (Date.now() - parsed > STALE_AFTER_MS) {
            return { key: "stale", label: t("integrations-banking-freshness-stale", "Stale — refresh needed") };
        }
        return { key: "fresh", label: t("integrations-banking-freshness-fresh", "Fresh") };
    };

    namespace.bankingNextAction = function (row) {
        var status = consentStatus(row);
        var consent = consentOf(row);
        var accounts = maskedAccounts(row);
        var accountCount = Number(consent.account_count) || accounts.length;
        if (status === "revoked") {
            return { key: "reconnect", label: t("integrations-banking-action-reconnect", "Reconnect account") };
        }
        if (status === "expired") {
            return { key: "renew", label: t("integrations-banking-action-renew", "Renew access") };
        }
        if (status === "pending" || accountCount <= 0) {
            return { key: "select_accounts", label: t("integrations-banking-action-select-accounts", "Select accounts") };
        }
        var freshness = namespace.bankingFreshness(row);
        if (freshness.key === "never" || freshness.key === "stale") {
            return { key: "sync", label: t("integrations-banking-action-sync", "Refresh data") };
        }
        return { key: "none", label: t("integrations-banking-action-none", "No action needed") };
    };

    namespace.renderBankingConnectionDetail = function (provider, state) {
        if (!isBankingProvider(provider)) {
            return "";
        }
        var row = connectionFor(provider, state);
        var consent = consentOf(row);
        var institution = namespace.text(
            consent.institution || consent.institution_name || consent.institution_id,
            t("integrations-banking-not-specified", "Not specified")
        );
        var accounts = maskedAccounts(row);
        var accountText = accounts.length
            ? accounts.join(", ")
            : t("integrations-banking-no-account", "No authorized account");
        var status = consentStatus(row) || "pending";
        var statusText = namespace.titleCase(
            status,
            t("integrations-availability-unavailable", "Unavailable")
        );
        var freshness = namespace.bankingFreshness(row);
        var next = namespace.bankingNextAction(row);
        var outcomeKey = String((row && row.last_sync_outcome) || consent.last_sync_outcome || "").trim().toLowerCase();
        var outcomeLocaleKey = outcomeKey.replace(/_/g, "-");
        var outcomeText = outcomeKey
            ? t("integrations-banking-sync-" + outcomeLocaleKey,
                namespace.titleCase(outcomeKey, t("integrations-availability-unavailable", "Unavailable")))
            : "";
        var outcomeLine = outcomeText
            ? '<p class="integrations-readonly-note" data-banking-sync-outcome="' +
                namespace.escapeHtml(outcomeKey) + '">' +
                namespace.escapeHtml(t("integrations-banking-sync-state", "Sync: { $state }", { state: outcomeText })) +
                '</p>'
            : "";
        var missingReason = namespace.text(
            consent.missing_reason || consent.blocked_reason || consent.limitation ||
                consent.unsupported_reason || (row && (row.last_sync_error || row.sync_error)),
            ""
        );
        var reasonLine = missingReason
            ? '<p class="integrations-readonly-note" data-banking-reason role="status" aria-live="polite">' +
                namespace.escapeHtml(t("integrations-banking-ineligible", "Not eligible for import: { $reason }", { reason: missingReason })) +
                '</p>'
            : "";
        var botId = (namespace.context && namespace.context.botId) || "";
        var needsGrant = next.key === "renew" || next.key === "reconnect" || next.key === "select_accounts";
        var nextAction = "";
        if (needsGrant && row && row.id && typeof namespace.isBankingProvider === "function") {
            var mode = next.key === "renew" ? "renew" : "authorize";
            nextAction = '<button class="integrations-button integrations-button-subtle" type="button" ' +
                'data-action="start-banking-consent" data-banking-mode="' + mode + '" ' +
                'data-connection-id="' + namespace.escapeHtml(row.id) + '">' +
                namespace.escapeHtml(next.key === "renew" && typeof namespace.bankingStatusLabel === "function"
                    ? t("integrations-banking-renew", "Renew access") : next.label) + '</button>';
        } else if (needsGrant && botId) {
            var oauthHref = "/api/bots/" + encodeURIComponent(botId) + "/integrations/oauth/" +
                encodeURIComponent(provider.id) + "/start?return_to=/integrations";
            nextAction = '<a class="integrations-button integrations-button-subtle" href="' +
                namespace.escapeHtml(oauthHref) + '" data-banking-next-link>' +
                namespace.escapeHtml(next.label) + '</a>';
        } else {
            nextAction = '<span data-banking-next-label>' + namespace.escapeHtml(next.label) + '</span>';
        }
        return '<section class="integrations-detail-section" data-banking-connection>' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-banking-connection-title", "Bank connection")) +
            '</h4><span>' + namespace.escapeHtml(t("integrations-banking-read-only", "Read-only")) +
            '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-institution", "Institution")) +
            '</dt><dd data-banking-institution>' + namespace.escapeHtml(institution) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-masked-accounts", "Masked accounts")) +
            '</dt><dd data-banking-accounts>' + namespace.escapeHtml(accountText) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-consent-condition", "Consent condition")) +
            '</dt><dd data-banking-consent-condition>' + namespace.escapeHtml(statusText) + '</dd></div>' +
            '</dl>' +
            '<p class="integrations-readonly-note" data-banking-freshness role="status" aria-live="polite">' +
            namespace.escapeHtml(t("integrations-banking-data-freshness", "Data freshness") + ": " + freshness.label) +
            '</p>' + outcomeLine + reasonLine +
            '<p class="integrations-readonly-note" data-banking-next-action>' +
            namespace.escapeHtml(t("integrations-banking-next-action", "Next action") + ": ") + nextAction +
            '</p></section>';
    };

    namespace.detailsHelpers = namespace.detailsHelpers || {};
    namespace.detailsHelpers.renderBankingConnectionDetail = namespace.renderBankingConnectionDetail;
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
