"use strict";

// #4393 — Wise read-only balance statements. Uses the existing Wise provider
// card, connection and consent. Only masked metadata is rendered; profile and
// balance selectors are populated through the read-only action registry and
// statement sync requires an explicit statement read scope on the consent.
(function (namespace) {
    var BANKS = ["wise", "pluggy", "plaid", "truelayer"];

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function isWise(provider) {
        return String(provider && (provider.id || provider) || "").trim().toLowerCase() === "wise";
    }

    function connectionFor(provider, state) {
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        return rows.find(function (row) {
            return String(row && row.provider_slug || "").trim().toLowerCase() === "wise";
        }) || null;
    }

    function consentOf(row) {
        return row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
    }

    function statementCapabilityEnabled(row) {
        if (row && row.statement_capability_enabled === false) return false;
        if (row && row.statement_capability === "disabled") return false;
        var config = row && row.configuration;
        if (!config || typeof config !== "object") return true;
        var flag = config.statement_capability;
        if (flag === false || flag === 0) return false;
        if (typeof flag === "string") {
            var normalized = flag.trim().toLowerCase();
            if (normalized && ["on", "true", "1", "yes", "enabled", "enable", "active"].indexOf(normalized) === -1) {
                return false;
            }
        }
        return true;
    }

    function formatPeriod(consent) {
        var period = namespace.text(consent && consent.last_verified_statement_period, "");
        if (period) return period;
        var start = namespace.text(consent && consent.last_verified_statement_start, "");
        var end = namespace.text(consent && consent.last_verified_statement_end, "");
        if (start || end) return (start || "?") + " – " + (end || "?");
        return "";
    }

    function outcomeKey(code) {
        var value = String(code || "").trim().toLowerCase();
        var map = {
            statement_permission_missing: ["integrations-banking-wise-permission-missing", "Missing statement permission: the Wise token or grant can read balances only. Prior verified history was kept."],
            statement_reauthorization_required: ["integrations-banking-wise-reauthorization-required", "Wise requires renewed authorization before statements can be read."],
            statement_access_unsupported: ["integrations-banking-wise-access-unsupported", "This Wise profile or balance does not support balance statements."],
            statement_response_partial: ["integrations-banking-wise-partial-response", "Wise returned an incomplete statement. Nothing was committed and the last verified period was kept."],
            statement_response_invalid: ["integrations-banking-wise-sync-failed", "The statement response could not be verified."],
            statement_capability_disabled: ["integrations-banking-wise-capability-disabled", "Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged."],
            banking_consent_required: ["integrations-banking-wise-consent-required", "Authorize read-only banking access, including statement read scope, before importing statements."],
            consent_inactive: ["integrations-banking-wise-consent-required", "Authorize read-only banking access, including statement read scope, before importing statements."],
            consent_revoked: ["integrations-banking-wise-consent-required", "Authorize read-only banking access, including statement read scope, before importing statements."],
            account_not_authorized: ["integrations-banking-wise-account-not-authorized", "The selected balance is not part of this connection's authorized balance set."],
            statement_access_denied: ["integrations-banking-wise-sync-failed", "The statement request failed."],
            statement_rate_limited: ["integrations-banking-wise-sync-failed", "Wise rate-limited the statement request. Try again shortly."],
            statement_provider_unavailable: ["integrations-banking-wise-sync-failed", "Wise statements are unavailable right now. Try again later."]
        };
        var entry = map[value] || ["integrations-banking-wise-sync-failed", "The statement request failed."];
        return { key: entry[0], label: t(entry[0], entry[1]) };
    }

    function defaultRange() {
        var end = new Date();
        var start = new Date(end.getTime() - 30 * 24 * 60 * 60 * 1000);
        function iso(value) {
            return value.toISOString().slice(0, 10);
        }
        return { start: iso(start), end: iso(end) };
    }

    function renderWiseSection(provider, state) {
        if (!isWise(provider)) return "";
        var row = connectionFor(provider, state);
        if (!row) return "";
        var consent = consentOf(row);
        var currency = namespace.text(
            consent.last_verified_currency || consent.last_verified_statement_currency,
            t("integrations-banking-wise-not-reported", "Not reported")
        );
        var period = formatPeriod(consent) || t("integrations-banking-wise-never-verified", "Not verified yet");
        var range = defaultRange();
        var capabilityEnabled = statementCapabilityEnabled(row);
        var capabilityStatus = capabilityEnabled ? "enabled" : "disabled";
        var capabilityWarning = capabilityEnabled ? "" :
            '<p class="integrations-inline-warning" data-wise-outcome="statement_capability_disabled" role="status" aria-live="polite">' +
                namespace.escapeHtml(t("integrations-banking-wise-capability-disabled", "Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged.")) +
            '</p>';
        var outcome = outcomeKey(consent.last_statement_error || consent.last_statement_outcome || "");
        var outcomeVisible = capabilityEnabled && (
            !!(consent.last_statement_error) ||
            (consent.last_statement_outcome && String(consent.last_statement_outcome).toLowerCase() !== "verified"));
        var warning = capabilityWarning || (outcomeVisible
            ? '<p class="integrations-inline-warning" data-wise-outcome role="status" aria-live="polite">' +
                namespace.escapeHtml(outcome.label) + '</p>'
            : "");
        var initialStatus = capabilityEnabled
            ? t("integrations-banking-wise-safety-note", "Only bounded read-only statement windows are requested for selected balances. Balances, fees and conversion rows are kept separate; transfers are never allowed.")
            : t("integrations-banking-wise-capability-disabled", "Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged.");
        var syncDisabled = capabilityEnabled ? "" : " disabled";
        var toggleLabel = capabilityEnabled
            ? t("integrations-banking-wise-capability-disable", "Disable statements")
            : t("integrations-banking-wise-capability-enable", "Enable statements");
        return '<section class="integrations-detail-section integrations-wise-statements" data-wise-statements ' +
            'data-wise-capability="' + capabilityStatus + '" ' +
            'data-connection-id="' + namespace.escapeHtml(row.id) + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-banking-wise-title", "Wise balance statements")) +
            '</h4><span>' + namespace.escapeHtml(t("integrations-banking-read-only", "Read-only")) + '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-wise-currency", "Selected currency")) +
            '</dt><dd data-wise-currency>' + namespace.escapeHtml(currency) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-wise-period", "Last verified statement period")) +
            '</dt><dd data-wise-period>' + namespace.escapeHtml(period) + '</dd></div>' +
            '</dl>' +
            '<div class="integrations-wise-grid">' +
            '<label class="integrations-files-field"><span>' +
            namespace.escapeHtml(t("integrations-banking-wise-profile", "Wise profile")) + '</span>' +
            '<select data-wise-profile aria-label="' +
            namespace.escapeHtml(t("integrations-banking-wise-profile", "Wise profile")) + '">' +
            '<option value="">' + namespace.escapeHtml(t("integrations-banking-wise-select-profile", "Select a profile")) + '</option>' +
            '</select></label>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="wise-load-profiles">' +
            namespace.escapeHtml(t("integrations-banking-wise-load-profiles", "Load profiles")) + '</button>' +
            '</div>' +
            '<div class="integrations-wise-grid">' +
            '<label class="integrations-files-field"><span>' +
            namespace.escapeHtml(t("integrations-banking-wise-balance", "Wise balances")) + '</span>' +
            '<select data-wise-balance multiple size="3" aria-label="' +
            namespace.escapeHtml(t("integrations-banking-wise-balance", "Wise balances")) + '"></select></label>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="wise-load-balances">' +
            namespace.escapeHtml(t("integrations-banking-wise-load-balances", "Load balances")) + '</button>' +
            '</div>' +
            '<div class="integrations-wise-grid">' +
            '<label class="integrations-files-field"><span>' +
            namespace.escapeHtml(t("integrations-banking-wise-period-start", "Statement start")) + '</span>' +
            '<input type="date" data-wise-start value="' + namespace.escapeHtml(range.start) + '"></label>' +
            '<label class="integrations-files-field"><span>' +
            namespace.escapeHtml(t("integrations-banking-wise-period-end", "Statement end")) + '</span>' +
            '<input type="date" data-wise-end value="' + namespace.escapeHtml(range.end) + '"></label>' +
            '</div>' +
            warning +
            '<p class="integrations-readonly-note" data-wise-status role="status" aria-live="polite">' +
            namespace.escapeHtml(initialStatus) +
            '</p>' +
            '<div class="integrations-banking-import-actions">' +
            '<button class="integrations-button" type="button" data-action="wise-sync-statements"' + syncDisabled + '>' +
            namespace.escapeHtml(t("integrations-banking-wise-sync", "Import statements")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="wise-toggle-capability" data-wise-enabled="' +
            (capabilityEnabled ? "true" : "false") + '">' +
            namespace.escapeHtml(toggleLabel) + '</button>' +
            '</div></section>';
    }

    function parseActionData(payload) {
        if (!payload || typeof payload !== "object") return null;
        if (payload.data !== undefined) return payload.data;
        if (payload.summary !== undefined) return payload.data;
        return payload;
    }

    function actionUrl() {
        var botId = (namespace.context && namespace.context.botId) || "";
        return botId ? "/api/bots/" + encodeURIComponent(botId) + "/integration-actions/invoke" : "";
    }

    function statusNode(root) {
        return root.querySelector("[data-wise-status]");
    }

    function setStatus(root, message) {
        var status = statusNode(root);
        if (status) status.textContent = message;
        namespace.announce(root, message);
    }

    function fillProfiles(root, payload) {
        var select = root.querySelector("[data-wise-profile]");
        var data = parseActionData(payload);
        var profiles = Array.isArray(data) ? data : (data && Array.isArray(data.profiles) ? data.profiles : []);
        if (!select) return;
        select.innerHTML = '<option value="">' +
            namespace.escapeHtml(t("integrations-banking-wise-select-profile", "Select a profile")) + '</option>' +
            profiles.map(function (profile) {
                var id = typeof profile === "object" ? namespace.text(profile.id, "") : namespace.text(profile, "");
                if (!id) return "";
                var label = typeof profile === "object"
                    ? namespace.text(profile.name || profile.fullName || profile.type, "") : "";
                var text = id + (label ? " · " + label : "");
                return '<option value="' + namespace.escapeHtml(id) + '">' +
                    namespace.escapeHtml(text) + '</option>';
            }).join("");
        if (!profiles.length) {
            setStatus(root, t("integrations-banking-wise-no-profiles", "No Wise profiles were reported for this token."));
        }
    }

    function fillBalances(root, payload) {
        var select = root.querySelector("[data-wise-balance]");
        var data = parseActionData(payload);
        var balances = Array.isArray(data) ? data : (data && Array.isArray(data.balances) ? data.balances : []);
        if (!select) return;
        select.innerHTML = balances.map(function (balance) {
            var id = typeof balance === "object" ? namespace.text(balance.id, "") : "";
            var currency = typeof balance === "object" ? namespace.text(balance.currency, "") : "";
            if (!id) return "";
            return '<option value="' + namespace.escapeHtml(id) + '" data-currency="' + namespace.escapeHtml(currency) + '">' +
                namespace.escapeHtml(id + (currency ? " · " + currency : "")) + '</option>';
        }).join("");
        if (!balances.length) {
            setStatus(root, t("integrations-banking-wise-no-balances", "No balances were reported for this Wise profile."));
        }
    }

    function selectedBalances(root) {
        var select = root.querySelector("[data-wise-balance]");
        if (!select) return [];
        return Array.from(select.options).filter(function (option) { return option.selected; }).map(function (option) {
            return { balance_id: option.value, currency: option.getAttribute("data-currency") || "USD" };
        });
    }

    async function loadProfiles(root, button) {
        var url = actionUrl();
        if (!url) { setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed.")); return; }
        button.disabled = true;
        try {
            var payload = await namespace.fetchJson(url, {
                method: "POST",
                body: { provider: "wise", action: "wise.accounts.list", params: {} }
            });
            fillProfiles(root, payload);
            setStatus(root, t("integrations-banking-wise-load-profiles", "Load profiles"));
        } catch (error) {
            setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed."));
        } finally {
            button.disabled = false;
        }
    }

    async function loadBalances(root, button) {
        var profile = root.querySelector("[data-wise-profile]");
        var profileId = profile ? String(profile.value || "").trim() : "";
        if (!profileId) { setStatus(root, t("integrations-banking-wise-select-profile", "Select a profile")); return; }
        var url = actionUrl();
        if (!url) { setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed.")); return; }
        button.disabled = true;
        try {
            var payload = await namespace.fetchJson(url, {
                method: "POST",
                body: { provider: "wise", action: "wise.balances.get", params: { profile_id: profileId } }
            });
            fillBalances(root, payload);
        } catch (error) {
            setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed."));
        } finally {
            button.disabled = false;
        }
    }

    async function syncStatements(root, button) {
        var section = button.closest("[data-wise-statements]");
        if (section && section.getAttribute("data-wise-capability") === "disabled") {
            setStatus(root, t("integrations-banking-wise-capability-disabled", "Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged."));
            return;
        }
        var connectionId = section && section.getAttribute("data-connection-id");
        var url = namespace.connectionActionUrl(connectionId, "/banking/wise/statements");
        var profile = root.querySelector("[data-wise-profile]");
        var profileId = profile ? String(profile.value || "").trim() : "";
        var balances = selectedBalances(root);
        var start = root.querySelector("[data-wise-start]");
        var end = root.querySelector("[data-wise-end]");
        if (!url) { setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed.")); return; }
        if (!profileId) { setStatus(root, t("integrations-banking-wise-select-profile", "Select a profile")); return; }
        if (!balances.length) { setStatus(root, t("integrations-banking-wise-select-balance", "Select at least one balance")); return; }
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        var message = t("integrations-banking-wise-syncing", "Importing Wise statements…");
        setStatus(root, message);
        try {
            var result = await namespace.fetchJson(url, {
                method: "POST",
                body: {
                    profile_id: profileId,
                    balances: balances,
                    interval_start: start ? start.value : "",
                    interval_end: end ? end.value : ""
                }
            });
            if (result && result.success === true) {
                message = t("integrations-banking-wise-verified", "Wise statements verified and imported.");
            } else {
                message = outcomeKey(result && (result.outcome || result.error_code)).label;
            }
            if (typeof namespace.loadConnected === "function") {
                await namespace.loadConnected(root);
            }
            if (typeof namespace.renderDetails === "function") {
                namespace.renderDetails(root);
            }
            var nextRoot = button.closest("[data-integrations-app]") || root;
            var nextStatus = nextRoot.querySelector("[data-wise-status]");
            if (nextStatus) nextStatus.textContent = message;
            namespace.announce(root, message);
        } catch (error) {
            var body = error && error.body && typeof error.body === "object" ? error.body : {};
            var detail = body.outcome || body.error_code || body.detail || body.error || "";
            var failure = outcomeKey(detail).label;
            setStatus(root, failure);
        } finally {
            var liveButton = root.querySelector('[data-action="wise-sync-statements"]');
            if (liveButton) {
                liveButton.disabled = false;
                liveButton.removeAttribute("aria-busy");
            } else {
                button.disabled = false;
                button.removeAttribute("aria-busy");
            }
        }
    }

    async function toggleCapability(root, button) {
        var section = button.closest("[data-wise-statements]");
        var connectionId = section && section.getAttribute("data-connection-id");
        var url = namespace.connectionActionUrl(connectionId, "/banking/wise/capability");
        if (!url) { setStatus(root, t("integrations-banking-wise-sync-failed", "The statement request failed.")); return; }
        var enable = button.getAttribute("data-wise-enabled") !== "true";
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        try {
            var result = await namespace.fetchJson(url, { method: "POST", body: { enabled: enable } });
            var enabled = !(result && result.statement_capability_enabled === false);
            var message = enabled
                ? t("integrations-banking-wise-capability-enabled", "Wise statement capability is enabled.")
                : t("integrations-banking-wise-capability-disabled", "Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged.");
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.renderDetails === "function") namespace.renderDetails(root);
            var nextRoot = button.closest("[data-integrations-app]") || root;
            var nextStatus = nextRoot.querySelector("[data-wise-status]");
            if (nextStatus) nextStatus.textContent = message;
            namespace.announce(root, message);
        } catch (error) {
            var body = error && error.body && typeof error.body === "object" ? error.body : {};
            var detail = body.outcome || body.error_code || body.detail || body.error || "";
            setStatus(root, outcomeKey(detail).label);
        } finally {
            var liveButton = root.querySelector('[data-action="wise-toggle-capability"]');
            if (liveButton) {
                liveButton.disabled = false;
                liveButton.removeAttribute("aria-busy");
            } else {
                button.disabled = false;
                button.removeAttribute("aria-busy");
            }
        }
    }

    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest
            ? event.target.closest('[data-action="wise-load-profiles"], [data-action="wise-load-balances"], [data-action="wise-sync-statements"], [data-action="wise-toggle-capability"]')
            : null;
        if (!button || button.disabled) return;
        var root = button.closest("[data-integrations-app]") || document.querySelector("[data-integrations-app]");
        if (!root) return;
        event.preventDefault();
        event.stopPropagation();
        var action = button.getAttribute("data-action");
        if (action === "wise-load-profiles") loadProfiles(root, button);
        else if (action === "wise-load-balances") loadBalances(root, button);
        else if (action === "wise-toggle-capability") toggleCapability(root, button);
        else syncStatements(root, button);
    });

    var helpers = namespace.detailsHelpers = namespace.detailsHelpers || {};
    var originalDetail = helpers.renderBankingConnectionDetail;
    helpers.renderBankingConnectionDetail = function (provider, state) {
        var base = typeof originalDetail === "function" ? originalDetail(provider, state) : "";
        return base + renderWiseSection(provider, state);
    };

    var originalMeta = namespace.bankingConnectionMeta;
    if (typeof originalMeta === "function") {
        namespace.bankingConnectionMeta = function (row) {
            var base = originalMeta(row);
            var slug = String(row && row.provider_slug || "").trim().toLowerCase();
            if (BANKS.indexOf(slug) === -1 || slug !== "wise") return base;
            var consent = row && row.banking_consent && typeof row.banking_consent === "object" ? row.banking_consent : {};
            var currency = namespace.text(
                consent.last_verified_currency || consent.last_verified_statement_currency,
                t("integrations-banking-wise-not-reported", "Not reported")
            );
            var period = formatPeriod(consent) || t("integrations-banking-wise-never-verified", "Not verified yet");
            var extra = t("integrations-banking-wise-currency", "Selected currency") + ": " + currency +
                " · " + t("integrations-banking-wise-period", "Last verified statement period") + ": " + period;
            return base + '<span class="integrations-cell-subtext" data-wise-statement-summary>' +
                namespace.escapeHtml(extra) + '</span>';
        };
    }
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
