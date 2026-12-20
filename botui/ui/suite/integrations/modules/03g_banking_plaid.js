"use strict";

// #4391 — Plaid read-only feed controls for supported US and Canadian
// business accounts. All selection, hosted Link token, exchange, sync and
// disconnect actions call the connection-scoped Plaid endpoints; only masked
// account metadata reaches the DOM.
(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function escapeHtml(value) {
        return namespace.escapeHtml(value === null || value === undefined ? "" : String(value));
    }

    function isPlaid(provider) {
        var id = String(provider && (provider.id || provider) || "").trim().toLowerCase();
        return id === "plaid";
    }

    function connectionFor(provider, state) {
        var rows = state && Array.isArray(state.connectors) ? state.connectors : [];
        return rows.find(function (row) {
            return String(row && row.provider_slug || "").trim().toLowerCase() === "plaid";
        }) || null;
    }

    function consentOf(row) {
        return row && row.banking_consent && typeof row.banking_consent === "object"
            ? row.banking_consent : {};
    }

    function parseAccounts(raw) {
        var text = String(raw || "").trim();
        if (!text) return [];
        if (text.charAt(0) === "[") {
            try {
                var parsed = JSON.parse(text);
                return Array.isArray(parsed) ? parsed : [];
            } catch (error) {
                return [];
            }
        }
        return text.split(/\n+/).map(function (line) {
            var parts = line.split("|").map(function (part) { return part.trim(); });
            if (!parts[0]) return null;
            return {
                account_id: parts[0],
                type: "depository",
                subtype: parts[1] || "checking",
                iso_currency_code: (parts[2] || "USD").toUpperCase(),
                country: (parts[3] || "US").toUpperCase(),
                mask: parts[4] || "0000",
                name: "Business account"
            };
        }).filter(function (entry) { return !!entry; });
    }

    function institutionFrom(section, country) {
        return {
            institution_id: fieldValue(section, "[data-plaid-institution-id]"),
            name: fieldValue(section, "[data-plaid-institution-name]"),
            country_codes: [country],
            products: section.querySelector("[data-plaid-transactions]") &&
                section.querySelector("[data-plaid-transactions]").checked ? ["transactions"] : [],
            supports_business_accounts: section.querySelector("[data-plaid-business]")
                ? section.querySelector("[data-plaid-business]").checked : true
        };
    }

    function fieldValue(section, selector) {
        var input = section && section.querySelector(selector);
        return input ? String(input.value || "").trim() : "";
    }

    function setStatus(section, message) {
        var status = section && section.querySelector("[data-plaid-status]");
        if (status) status.textContent = message;
        return message;
    }

    function announce(root, message) {
        if (root && typeof namespace.announce === "function") namespace.announce(root, message);
    }

    function endpoint(section, suffix) {
        var connectionId = section && section.getAttribute("data-connection-id");
        return namespace.connectionActionUrl(connectionId, "/banking/plaid" + suffix);
    }

    function selectedIds(section) {
        return fieldValue(section, "[data-plaid-granted-accounts]")
            .split(",").map(function (value) { return value.trim(); })
            .filter(function (value) { return !!value; });
    }

    function renderPlaidSection(provider, state) {
        if (!isPlaid(provider)) return "";
        var row = connectionFor(provider, state);
        if (!row) return "";
        var consent = consentOf(row);
        var status = String(consent.status || "none").toLowerCase();
        var connectionId = escapeHtml(row.id);
        var country = String(consent.environment_country || (row.configuration && row.configuration.country) || "US").toUpperCase();
        var institution = namespace.text(
            consent.institution_name || consent.institution_id || (row.configuration && row.configuration.institution_name),
            t("integrations-banking-not-specified", "Not specified")
        );
        return '<section class="integrations-detail-section integrations-plaid-feed" data-plaid-feed ' +
            'data-connection-id="' + connectionId + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(t("integrations-banking-plaid-panel-title", "Plaid read-only feed")) + '</h4>' +
            '<span>' + escapeHtml(t("integrations-banking-read-only", "Read-only")) + '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + escapeHtml(t("integrations-banking-institution", "Institution")) + '</dt><dd data-plaid-institution>' + escapeHtml(institution) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-consent-status", "Consent status")) + '</dt><dd data-plaid-consent-state>' + escapeHtml(status) + '</dd></div>' +
            '<div><dt>' + escapeHtml(t("integrations-banking-masked-accounts", "Masked accounts")) + '</dt><dd>' +
            escapeHtml((Array.isArray(consent.masked_accounts) ? consent.masked_accounts.join(", ") : "") || t("integrations-banking-no-account", "No authorized account")) + '</dd></div>' +
            '</dl>' +
            '<div class="integrations-detail-meta">' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-country", "Country (US or CA)")) + '</span></span>' +
            '<select data-plaid-country><option value="US"' + (country === "US" ? ' selected' : '') + '>US</option><option value="CA"' + (country === "CA" ? ' selected' : '') + '>CA</option></select></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-institution-id", "Institution ID")) + '</span></span>' +
            '<input type="text" data-plaid-institution-id maxlength="128" autocomplete="off" value="' + escapeHtml(consent.institution_id || "") + '"></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-institution-name", "Institution name")) + '</span></span>' +
            '<input type="text" data-plaid-institution-name maxlength="128" autocomplete="off" value="' + escapeHtml(consent.institution_name || "") + '"></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-granted-accounts", "Selected account IDs (comma separated)")) + '</span></span>' +
            '<input type="text" data-plaid-granted-accounts maxlength="1024" autocomplete="off" value=""></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-accounts", "Account metadata (JSON or lines: id|subtype|currency|country|mask)")) + '</span></span>' +
            '<textarea data-plaid-accounts rows="2" maxlength="4096" spellcheck="false"></textarea></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-business", "Business account")) + '</span></span>' +
            '<input type="checkbox" data-plaid-business checked></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-transactions-product", "Transactions product available")) + '</span></span>' +
            '<input type="checkbox" data-plaid-transactions checked></label>' +
            '<label class="integrations-field"><span class="integrations-field-label"><span>' + escapeHtml(t("integrations-banking-plaid-public-token", "Link public token")) + '</span></span>' +
            '<input type="text" data-plaid-public-token maxlength="256" autocomplete="off"></label>' +
            '</div>' +
            '<div class="integrations-detail-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="plaid-check-eligibility">' + escapeHtml(t("integrations-banking-plaid-check-eligibility", "Check eligibility")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="plaid-link">' + escapeHtml(t("integrations-banking-plaid-link", "Continue to Plaid Link")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="plaid-exchange">' + escapeHtml(t("integrations-banking-plaid-exchange", "Exchange and connect")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="plaid-sync">' + escapeHtml(t("integrations-banking-plaid-sync", "Refresh Plaid transactions")) + '</button>' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-action="plaid-disconnect">' + escapeHtml(t("integrations-banking-plaid-disconnect", "Disconnect Plaid")) + '</button>' +
            '</div>' +
            '<p class="integrations-readonly-note" data-plaid-status role="status" aria-live="polite"></p>' +
            '<div class="integrations-readonly-note" data-plaid-report role="status" aria-live="polite" hidden></div>' +
            '</section>';
    }

    function renderReport(section, data) {
        var box = section && section.querySelector("[data-plaid-report]");
        if (!box) return;
        var institution = data && data.institution ? data.institution : {};
        var accounts = data && Array.isArray(data.accounts) ? data.accounts : [];
        var html = '<p>' + escapeHtml(institution.eligible
            ? t("integrations-banking-plaid-ready", "Eligible for import")
            : t("integrations-banking-plaid-not-ready", "Not eligible for import")) +
            (institution.limitation ? ' — ' + escapeHtml(institution.limitation) : '') + '</p>';
        html += accounts.map(function (account) {
            var line = String(account.masked_account || account.account_id || "") + ' · ' +
                String(account.institution_id || "") + ' · ' + String(account.country || "") +
                ' · ' + String(account.currency || "") + ' · ' + String(account.account_type || "");
            if (account.eligible === false) {
                line += ' — ' + String(account.limitation || account.reason_code || t("integrations-banking-ineligible", "Not eligible for import: { $reason }", { reason: account.reason_code || "" }));
            }
            return '<p data-plaid-account-row>' + escapeHtml(line) + '</p>';
        }).join("");
        box.innerHTML = html;
        box.hidden = false;
    }

    function payload(section) {
        var country = fieldValue(section, "[data-plaid-country]") || "US";
        return {
            country: country,
            institution: institutionFrom(section, country),
            accounts: parseAccounts(fieldValue(section, "[data-plaid-accounts]")),
            granted_accounts: selectedIds(section),
            scopes: ["accounts.read", "balances.read", "transactions.read"],
            business: section.querySelector("[data-plaid-business]") ?
                section.querySelector("[data-plaid-business]").checked : true,
            provider_enabled: true
        };
    }

    async function runAction(action, root, section, button) {
        var body = payload(section);
        if (action === "check-eligibility") {
            var url = endpoint(section, "/eligibility");
            if (!url) return;
            var report = await namespace.fetchJson(url, { method: "POST", body: body });
            renderReport(section, report);
            setStatus(section, report && report.ready
                ? t("integrations-banking-plaid-ready", "Eligible for import")
                : String((report && report.actionable_reason) || t("integrations-banking-plaid-not-ready", "Not eligible for import")));
            return;
        }
        if (action === "link") {
            var linkUrl = endpoint(section, "/link-token");
            if (!linkUrl) return;
            var linkBody = { country: body.country };
            var origin = window.location && window.location.origin ? window.location.origin : "";
            if (origin) {
                linkBody.webhook = origin + "/api/integrations/plaid/webhook";
                linkBody.redirect_uri = origin + "/integrations";
            }
            var link = await namespace.fetchJson(linkUrl, { method: "POST", body: linkBody });
            var target = namespace.safeUrl(link && link.hosted_link_url);
            if (!target) throw new Error("Hosted Link URL unavailable");
            setStatus(section, t("integrations-banking-plaid-link", "Continue to Plaid Link"));
            window.location.assign(target);
            return;
        }
        if (action === "exchange") {
            var exchangeUrl = endpoint(section, "/exchange");
            if (!exchangeUrl) return;
            body.public_token = fieldValue(section, "[data-plaid-public-token]");
            var result = await namespace.fetchJson(exchangeUrl, { method: "POST", body: body });
            setStatus(section, t("integrations-banking-plaid-exchange", "Exchange and connect") +
                " · " + String(result && result.selected_accounts || 0));
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.renderDetails === "function") namespace.renderDetails(root);
            return;
        }
        if (action === "sync") {
            var syncUrl = endpoint(section, "/sync");
            if (!syncUrl) return;
            var synced = await namespace.fetchJson(syncUrl, { method: "POST", body: {} });
            setStatus(section, synced && synced.verified === true
                ? t("integrations-banking-plaid-sync-result", "Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }", {
                    added: String(synced.added || 0), updated: String(synced.updated || 0),
                    skipped: String(synced.skipped || 0), failed: String(synced.failed || 0)
                })
                : String((synced && synced.error) || t("integrations-banking-pending-review", "A changed or removed confirmed entry needs review before it is applied again.")));
            return;
        }
        if (action === "disconnect") {
            var disconnectUrl = endpoint(section, "/disconnect");
            if (!disconnectUrl) return;
            await namespace.fetchJson(disconnectUrl, { method: "POST", body: {} });
            setStatus(section, t("integrations-banking-revoked", "Banking access revoked."));
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.renderDetails === "function") namespace.renderDetails(root);
        }
    }

    var helpers = namespace.detailsHelpers = namespace.detailsHelpers || {};
    var originalDetail = helpers.renderBankingConnectionDetail;
    helpers.renderBankingConnectionDetail = function (provider, state) {
        var base = typeof originalDetail === "function" ? originalDetail(provider, state) : "";
        return base + renderPlaidSection(provider, state);
    };

    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest
            ? event.target.closest('[data-action^="plaid-"]')
            : null;
        if (!button || button.disabled) return;
        var section = button.closest("[data-plaid-feed]");
        var root = (button.closest && button.closest("[data-integrations-app]")) ||
            document.querySelector("[data-integrations-app]");
        if (!section || !root) return;
        event.preventDefault();
        event.stopPropagation();
        var action = String(button.getAttribute("data-action") || "").replace(/^plaid-/, "");
        button.disabled = true;
        runAction(action, root, section, button).catch(function () {
            setStatus(section, t("integrations-banking-rate-limited", "The provider rate-limited the refresh; try again shortly."));
        }).finally(function () {
            var live = root.querySelector('[data-plaid-feed][data-connection-id="' +
                String(section.getAttribute("data-connection-id") || "") + '"]');
            var liveButton = live && live.querySelector('[data-action="plaid-' + action + '"]');
            if (liveButton) liveButton.disabled = false;
        });
    });

    namespace.plaidFeed = { t: t, parseAccounts: parseAccounts, payload: payload };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
