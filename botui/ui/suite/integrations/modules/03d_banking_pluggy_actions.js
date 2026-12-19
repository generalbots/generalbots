"use strict";

// #4388 — Pluggy Open Finance pilot actions. Every action is explicit and
// reuses the connection-scoped endpoints mounted under /banking/pluggy.
(function (namespace) {
    function ui() {
        return namespace.pluggyPilot || {};
    }

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    async function loadMatrix(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/matrix");
        if (!url) return;
        button.disabled = true;
        try {
            var environment = encodeURIComponent(u.fieldValue(section, "[data-pluggy-environment]") || "sandbox");
            var data = await namespace.fetchJson(url + "?environment=" + environment);
            u.renderMatrix(section, data);
            u.announce(root, t("integrations-banking-pluggy-matrix-title", "Support matrix"));
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            button.disabled = false;
        }
    }

    async function discoverInstitutions(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/institutions");
        if (!url) return;
        button.disabled = true;
        try {
            var environment = encodeURIComponent(u.fieldValue(section, "[data-pluggy-environment]") || "sandbox");
            var data = await namespace.fetchJson(url + "?environment=" + environment);
            u.renderInstitutions(section, data);
            u.announce(root, t("integrations-banking-pluggy-discover-institutions", "Discover institutions"));
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            button.disabled = false;
        }
    }

    async function checkStatus(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/pending");
        if (!url) return;
        button.disabled = true;
        try {
            var data = await namespace.fetchJson(url, { method: "POST", body: u.requestBody(section) });
            var message = data.connected === true
                ? t("integrations-banking-pluggy-status-checked", "Provider authorization status checked.")
                : u.limitationLabel(data.limitation || (data.pending_approval ? "pending_approval" : "pending_authorization"));
            await u.refreshAfterAction(root, section, message);
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            var live = u.currentSection(root, section.getAttribute("data-connection-id"));
            var liveButton = live && live.querySelector('[data-action="pluggy-check-status"]');
            if (liveButton) liveButton.disabled = false;
        }
    }

    async function loadAccounts(root, section, button) {
        var u = ui();
        var itemId = u.fieldValue(section, "[data-pluggy-item-id]");
        var url = u.endpoint(section, "/accounts");
        if (!url) return;
        if (!itemId) {
            u.setStatus(section, t("integrations-banking-pluggy-item-required", "Enter or discover a Pluggy item ID first."));
            return;
        }
        button.disabled = true;
        try {
            var environment = encodeURIComponent(u.fieldValue(section, "[data-pluggy-environment]") || "sandbox");
            var data = await namespace.fetchJson(url + "?item_id=" + encodeURIComponent(itemId) + "&environment=" + environment);
            u.renderAccounts(section, data);
            u.announce(root, t("integrations-banking-pluggy-load-accounts", "Load eligible accounts"));
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            button.disabled = false;
        }
    }

    async function activateConsent(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/activate");
        if (!url) return;
        var accounts = u.selectedAccounts(section);
        if (!accounts.length) {
            u.setStatus(section, t("integrations-banking-pluggy-select-account", "Select at least one eligible business account."));
            return;
        }
        var selectedInstitution = section.querySelector("[data-pluggy-institution]");
        var chosen = selectedInstitution && selectedInstitution.options[selectedInstitution.selectedIndex];
        var body = u.requestBody(section);
        body.accounts = accounts;
        if (chosen && chosen.value) {
            body.institution_id = chosen.getAttribute("data-slug") || "";
            body.institution_name = chosen.getAttribute("data-name") || "";
        }
        button.disabled = true;
        try {
            var data = await namespace.fetchJson(url, { method: "POST", body: body });
            var message = data.connected === true
                ? t("integrations-banking-pluggy-activated", "Read-only consent activated for the selected accounts.")
                : u.limitationLabel(data.limitation || (data.pending_approval ? "pending_approval" : "pending_authorization"));
            await u.refreshAfterAction(root, section, message);
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            var live = u.currentSection(root, section.getAttribute("data-connection-id"));
            var liveButton = live && live.querySelector('[data-action="pluggy-activate"]');
            if (liveButton) liveButton.disabled = false;
        }
    }

    async function refreshConsent(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/refresh");
        if (!url) return;
        button.disabled = true;
        try {
            var data = await namespace.fetchJson(url, { method: "POST", body: {} });
            var message = data.connected === true
                ? t("integrations-banking-pluggy-refreshed", "Consent status refreshed.")
                : u.limitationLabel(data.limitation || "pending_authorization");
            await u.refreshAfterAction(root, section, message);
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            var live = u.currentSection(root, section.getAttribute("data-connection-id"));
            var liveButton = live && live.querySelector('[data-action="pluggy-refresh"]');
            if (liveButton) liveButton.disabled = false;
        }
    }

    async function syncTransactions(root, section, button) {
        var u = ui();
        var url = u.endpoint(section, "/sync");
        if (!url) return;
        button.disabled = true;
        button.setAttribute("aria-busy", "true");
        u.setStatus(section, t("integrations-banking-pluggy-syncing", "Importing Pluggy transactions…"));
        try {
            var data = await namespace.fetchJson(url, { method: "POST", body: {} });
            var message = data && data.verified === true
                ? t("integrations-banking-pluggy-sync-verified", "Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }", {
                    added: String(data.added || 0), updated: String(data.updated || 0),
                    skipped: String(data.skipped || 0), failed: String(data.failed || 0)
                })
                : t("integrations-banking-pluggy-sync-partial", "Import completed with issues: failed { $failed }. Existing verified data was kept.", {
                    failed: String((data && data.failed) || 0)
                });
            await u.refreshAfterAction(root, section, message);
        } catch (error) {
            u.setStatus(section, u.errorMessage(error));
        } finally {
            var live = u.currentSection(root, section.getAttribute("data-connection-id"));
            var liveButton = live && live.querySelector('[data-action="pluggy-sync"]');
            if (liveButton) {
                liveButton.disabled = false;
                liveButton.removeAttribute("aria-busy");
            }
        }
    }

    document.addEventListener("change", function (event) {
        var select = event.target && event.target.closest ? event.target.closest("[data-pluggy-institution]") : null;
        if (!select) return;
        var section = select.closest("[data-pluggy-pilot]");
        var connector = section && section.querySelector("[data-pluggy-connector-id]");
        if (connector && select.value) connector.value = select.value;
    });

    document.addEventListener("click", function (event) {
        var button = event.target && event.target.closest
            ? event.target.closest('[data-action^="pluggy-"]')
            : null;
        if (!button || button.disabled) return;
        var u = ui();
        var section = u.sectionFor(button);
        var root = u.rootOf(button);
        if (!section || !root) return;
        event.preventDefault();
        event.stopPropagation();
        var action = button.getAttribute("data-action");
        if (action === "pluggy-load-matrix") loadMatrix(root, section, button);
        else if (action === "pluggy-discover-institutions") discoverInstitutions(root, section, button);
        else if (action === "pluggy-check-status") checkStatus(root, section, button);
        else if (action === "pluggy-load-accounts") loadAccounts(root, section, button);
        else if (action === "pluggy-activate") activateConsent(root, section, button);
        else if (action === "pluggy-refresh") refreshConsent(root, section, button);
        else if (action === "pluggy-sync") syncTransactions(root, section, button);
    });
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
