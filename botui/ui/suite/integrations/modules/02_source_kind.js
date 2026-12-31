"use strict";

(function (namespace) {
    namespace.providersUrl = "/api/apps/integrations/providers";

    function tr(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            return text.replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
                return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
            });
        }
        return text;
    }

    namespace.categoryKey = function (value) {
        return "integrations-category-" + String(value || "").trim().toLowerCase().replace(/_/g, "-");
    };

    namespace.categoryLabel = function (value, fallback) {
        var id = String(value || "").trim();
        var label = namespace.text(fallback, namespace.titleCase(id, "Other"));
        return typeof window.gbT === "function"
            ? window.gbT(namespace.categoryKey(id), label)
            : label;
    };

    namespace.providerIsAvailable = function (provider) {
        var status = String(provider && provider.status || "").toLowerCase();
        if (status === "unsupported" || status === "planned") return false;
        var implemented = (provider && Array.isArray(provider.actions) ? provider.actions : [])
            .filter(function (action) { return action && action.implemented === true; }).length;
        return implemented > 0 || provider.llm_available === true;
    };

    namespace.availability = function (provider) {
        var actions = provider && Array.isArray(provider.actions) ? provider.actions : [];
        var implemented = actions.filter(function (action) { return action && action.implemented === true; }).length;
        var total = Math.max(actions.length, Number(provider && provider.action_count) || 0);
        var status = String(provider && provider.status || "").toLowerCase();
        var method = String(provider && provider.auth && provider.auth.method || "").toLowerCase();
        if (status === "unsupported" || method === "unsupported") {
            return { label: tr("integrations-availability-unsupported", "Unsupported"), className: "is-unavailable" };
        }
        if (status === "planned" || (implemented === 0 && !provider.llm_available && provider.module === "Core")) {
            return { label: tr("integrations-availability-unavailable", "Unavailable"), className: "is-planned" };
        }
        if (provider.llm_available || implemented > 0) {
            if (total > 0 && implemented < total) {
                return {
                    label: tr("integrations-availability-partial", "Partial: { $implemented } of { $total } actions implemented", {
                        implemented: implemented, total: total
                    }),
                    className: "is-partial"
                };
            }
            return { label: tr("integrations-availability-ready", "Available to assistants"), className: "is-ready" };
        }
        return { label: tr("integrations-availability-unconfigured", "Not configured"), className: "is-planned" };
    };

    namespace.bankingConnectionMeta = function (row) {
        var providerSlug = String(row && row.provider_slug || "").trim().toLowerCase();
        var isBanking = ["wise", "pluggy", "plaid", "truelayer"].indexOf(providerSlug) !== -1;
        if (!isBanking) return "";
        var consent = row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
        var status = typeof namespace.bankingEffectiveStatus === "function"
            ? namespace.bankingEffectiveStatus(row)
            : (consent.status ? String(consent.status).toLowerCase() : "none");
        var rawAccounts = Array.isArray(consent.masked_accounts) ? consent.masked_accounts
            : (Array.isArray(consent.accounts) ? consent.accounts : []);
        var accounts = rawAccounts.filter(function (account) { return typeof account === "string" && account.trim(); });
        var accountText = accounts.length
            ? accounts.join(", ")
            : tr("integrations-banking-no-account", "No authorized account");
        var statusLabel = typeof namespace.bankingStatusLabel === "function"
            ? namespace.bankingStatusLabel(status)
            : namespace.titleCase(status, tr("integrations-availability-unavailable", "Unavailable"));
        var consentState = tr("integrations-banking-consent-status", "Consent: { $status }", {
            status: statusLabel
        });
        var institution = namespace.text(
            consent.institution || consent.institution_name || consent.institution_id,
            tr("integrations-banking-not-specified", "Not specified")
        );
        var verifiedAt = row.last_verified_sync || row.last_verified_sync_at ||
            consent.last_verified_sync || consent.last_verified_sync_at || "";
        var lastVerified = verifiedAt
            ? tr("integrations-banking-last-verified", "Last verified sync: { $when }", { when: verifiedAt })
            : tr("integrations-banking-never-verified", "Not verified yet");
        var outcomeKey = String(row.last_sync_outcome || consent.last_sync_outcome || "").trim().toLowerCase();
        var outcomeLocaleKey = outcomeKey.replace(/_/g, "-");
        var outcomeLabel = outcomeKey
            ? " · " + tr("integrations-banking-sync-state", "Sync: { $state }", {
                state: tr("integrations-banking-sync-" + outcomeLocaleKey,
                    namespace.titleCase(outcomeKey, tr("integrations-availability-unavailable", "Unavailable")))
            })
            : "";
        var freshness = typeof namespace.bankingFreshness === "function"
            ? namespace.bankingFreshness(row) : null;
        var next = typeof namespace.bankingNextAction === "function"
            ? namespace.bankingNextAction(row) : null;
        var parts = [
            tr("integrations-banking-institution", "Institution") + ": " + institution,
            tr("integrations-banking-masked-accounts", "Masked accounts") + ": " + accountText,
            consentState,
            lastVerified
        ];
        var missingReason = namespace.text(
            consent.missing_reason || consent.blocked_reason || consent.limitation || consent.unsupported_reason,
            ""
        );
        if (missingReason) {
            parts.push(tr("integrations-banking-ineligible", "Not eligible for import: { $reason }", { reason: missingReason }));
        }
        if (consent.reauthorization_required === true) {
            parts.push(tr("integrations-banking-reauth-required", "Reauthorization is required before transactions can refresh."));
        }
        if (freshness) {
            parts.push(tr("integrations-banking-data-freshness", "Data freshness") + ": " + freshness.label);
        }
        if (next) {
            parts.push(tr("integrations-banking-next-action", "Next action") + ": " + next.label);
        }
        var detail = typeof namespace.bankingStatusDetail === "function"
            ? namespace.bankingStatusDetail(row) : "";
        return '<span class="integrations-cell-subtext" data-banking-consent role="status" aria-live="polite" data-banking-state="' +
            namespace.escapeHtml(status) + '" data-banking-sync-outcome="' +
            namespace.escapeHtml(outcomeKey) + '">' +
            namespace.escapeHtml(parts.join(" · ") + outcomeLabel) +
            (detail ? '<span class="integrations-cell-subtext">' + namespace.escapeHtml(detail) + '</span>' : '') +
            '</span>';
    };

    namespace.sourceKind = function (value) {
        var kind = String(value === null || value === undefined ? "" : value).trim().toLowerCase();
        if (kind === "seeded:hardcoded" || kind === "seeded" || kind === "hardcoded" || kind === "seed") {
            return "seeded:hardcoded";
        }
        if (kind === "operator" || kind === "seeded:operator") {
            return "operator";
        }
        if (kind === "community" || kind === "seeded:community") {
            return "community";
        }
        return kind || "seeded:hardcoded";
    };

    namespace.installSourceEnrichment = function () {
        if (namespace.sourceEnrichmentInstalled === true) {
            return;
        }
        namespace.sourceEnrichmentInstalled = true;

        var normalizeProvider = namespace.normalizeProvider;
        namespace.normalizeProvider = function (provider) {
            var normalized = normalizeProvider(provider);
            var source = provider && typeof provider === "object" ? provider : {};
            normalized.source = namespace.sourceKind(source.source || source.provenance);
            normalized.actions = Array.isArray(normalized.actions) ? normalized.actions.map(function (action) {
                return Object.assign({}, action, { source: namespace.sourceKind(action.source || action.provenance) });
            }) : [];
            return normalized;
        };

        var createState = namespace.createState;
        namespace.createState = function (root) {
            var state = createState(root);
            state.providerSourceStatus = "idle";
            state.providerSourceRequest = 0;
            state.providerDefinitions = [];
            state.providerSourceEditable = false;
            state.providerSourceMessage = "";
            state.editingProviderId = "";
            state.editingProviderOriginal = null;
            return state;
        };
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
