"use strict";

// #4392 — TrueLayer regional eligibility stays inside the existing Banking
// connection detail. Only masked account labels and sanitized limitations are
// rendered; no raw account number or provider token enters the DOM.
(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function isTruelayer(provider) {
        var id = String(provider && (provider.id || provider) || "").trim().toLowerCase();
        return id === "truelayer";
    }

    namespace.bankingTruelayerEligibilitySummary = function (report) {
        var data = report && typeof report === "object" ? report : {};
        if (data.ready === true) {
            var eligible = Array.isArray(data.eligible_accounts) ? data.eligible_accounts.length : 0;
            return t("integrations-banking-truelayer-eligible",
                "Eligible for read-only import: { $count } account(s)", { count: String(eligible) });
        }
        var reason = data.actionable_reason || data.missing_permission || "";
        if (!reason && data.institution && typeof data.institution === "object") {
            reason = data.institution.limitation || data.institution.reason_code || "";
        }
        if (!reason && Array.isArray(data.accounts)) {
            var blocked = data.accounts.find(function (account) {
                return account && account.eligible === false && (account.limitation || account.reason_code);
            });
            if (blocked) reason = blocked.limitation || blocked.reason_code;
        }
        return t("integrations-banking-truelayer-not-eligible",
            "Not eligible for import: { $reason }",
            { reason: namespace.text(reason, t("integrations-availability-unavailable", "Unavailable")) });
    };

    namespace.checkBankingTruelayerEligibility = async function (root, connectionId, request) {
        var url = namespace.connectionActionUrl(connectionId, "/banking/truelayer/eligibility");
        if (!url) {
            throw new Error("This action needs a workspace context.");
        }
        var report = await namespace.fetchJson(url, {
            method: "POST",
            body: request && typeof request === "object" ? request : {}
        });
        var summary = namespace.bankingTruelayerEligibilitySummary(report);
        var status = root && typeof root.querySelector === "function"
            ? root.querySelector("[data-banking-truelayer-eligibility]") : null;
        if (status) status.textContent = summary;
        namespace.announce(root, summary);
        return report;
    };

    function renderEligibilitySection(provider, state) {
        if (!isTruelayer(provider)) return "";
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        var row = rows.find(function (candidate) {
            return String(candidate && candidate.provider_slug || "").trim().toLowerCase() === "truelayer";
        });
        if (!row || !row.id) return "";
        var consent = row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
        var initial = consent.limitation || consent.missing_reason || "";
        var initialText = initial
            ? t("integrations-banking-truelayer-not-eligible",
                "Not eligible for import: { $reason }", { reason: initial })
            : t("integrations-banking-truelayer-needs-selection",
                "Select a supported institution and business accounts before checking eligibility.");
        return '<section class="integrations-detail-section" data-banking-truelayer-eligibility-section>' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-banking-truelayer-eligibility-title",
                "TrueLayer account eligibility")) +
            '</h4><span>' + namespace.escapeHtml(t("integrations-banking-read-only", "Read-only")) +
            '</span></div>' +
            '<p class="integrations-readonly-note" data-banking-truelayer-eligibility role="status" aria-live="polite">' +
            namespace.escapeHtml(initialText) + '</p>' +
            '<button class="integrations-button integrations-button-subtle" type="button" ' +
            'data-action="check-banking-truelayer-eligibility" data-connection-id="' +
            namespace.escapeHtml(row.id) + '">' +
            namespace.escapeHtml(t("integrations-banking-truelayer-check-eligibility", "Check eligibility")) +
            '</button></section>';
    }

    namespace.bankingTruelayerSelectionPayload = function (row, state) {
        if (row && row.banking_truelayer_selection && typeof row.banking_truelayer_selection === "object") {
            return Object.assign({}, row.banking_truelayer_selection);
        }
        if (state && state.bankingTruelayerSelection && typeof state.bankingTruelayerSelection === "object") {
            return Object.assign({}, state.bankingTruelayerSelection);
        }
        return null;
    };

    var helpers = namespace.detailsHelpers = namespace.detailsHelpers || {};
    var originalDetail = helpers.renderBankingConnectionDetail;
    helpers.renderBankingConnectionDetail = function (provider, state) {
        var base = typeof originalDetail === "function" ? originalDetail(provider, state) : "";
        return base + renderEligibilitySection(provider, state);
    };

    document.addEventListener("click", async function (event) {
        var button = event.target && event.target.closest
            ? event.target.closest('[data-action="check-banking-truelayer-eligibility"]') : null;
        if (!button || button.disabled) return;
        var connectionId = button.getAttribute("data-connection-id");
        var root = document.querySelector("[data-integrations-app]");
        if (!connectionId || !root) return;
        event.preventDefault();
        event.stopPropagation();
        var state = typeof namespace.getState === "function" ? namespace.getState(root) : null;
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        var row = rows.find(function (candidate) {
            return String(candidate && candidate.id || "") === String(connectionId);
        }) || null;
        var payload = namespace.bankingTruelayerSelectionPayload(row, state);
        if (!payload) {
            var consent = row && row.banking_consent && typeof row.banking_consent === "object"
                ? row.banking_consent : {};
            payload = {
                country: "",
                institution: {
                    institution_id: consent.institution_id || "",
                    display_name: consent.institution_name || ""
                },
                accounts: [],
                granted_accounts: [],
                scopes: ["accounts", "balance", "transactions"],
                business: true
            };
        }
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        try {
            await namespace.checkBankingTruelayerEligibility(root, connectionId, payload);
        } catch (error) {
            var status = root.querySelector("[data-banking-truelayer-eligibility]");
            var failure = t("integrations-banking-truelayer-not-eligible",
                "Not eligible for import: { $reason }",
                { reason: t("integrations-banking-import-error-generic", "The import failed.") });
            if (status) status.textContent = failure;
            namespace.announce(root, failure);
        } finally {
            button.disabled = false;
            button.removeAttribute("aria-busy");
        }
    });
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
