"use strict";

/* #4746 — deterministic Integrations sample fixture loader.
 * Admin-only on the server; scoped to the selected bot's org/branch. Reruns
 * are idempotent. A button and `?fixture=1` both invoke the same route. */

(function (namespace) {
    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            return text.replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
                return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
            });
        }
        return text;
    }

    function wantsFixture() {
        try {
            if (/[?&]fixture=1(?:[&#]|$)/.test(String(window.location && window.location.search || ""))) return true;
            var params = window.__gbAppParams__;
            return !!(params && String(params.fixture) === "1");
        } catch (error) {
            return false;
        }
    }

    function setStatus(root, message, isError) {
        var node = root.querySelector("[data-integrations-fixture-status]");
        if (!node) return;
        node.hidden = !message;
        node.textContent = message || "";
        node.classList.toggle("is-error", !!isError);
    }

    async function loadFixture(root) {
        if (root.dataset.fixtureBusy === "true") return;
        root.dataset.fixtureBusy = "true";
        var button = root.querySelector("[data-integrations-fixture]");
        if (button) button.disabled = true;
        try {
            await namespace.fetchContext(root);
            if (namespace.context && namespace.context.error) {
                throw new Error(namespace.context.error);
            }
            var body = {};
            if (namespace.context && namespace.context.botId) body.bot_id = namespace.context.botId;
            var payload = await namespace.fetchJson("/api/user/integrations/fixture", { method: "POST", body: body });
            var total = payload && typeof payload.total_inserted === "number" ? payload.total_inserted : 0;
            var message = t("integrations-fixture-ready", "Sample integrations data is ready.");
            if (total > 0) {
                message += " " + t("integrations-fixture-inserted", "{ $count } sample rows were added.", { count: total });
            }
            setStatus(root, message, false);
            namespace.announce(root, message);
            if (typeof namespace.loadConnected === "function") namespace.loadConnected(root);
            if (typeof namespace.reloadAccessPanels === "function") namespace.reloadAccessPanels(root);
            if (typeof namespace.reloadEtlPanels === "function") namespace.reloadEtlPanels(root);
            if (typeof namespace.loadCatalog === "function") namespace.loadCatalog(root);
            if (typeof namespace.loadSources === "function") namespace.loadSources(root);
        } catch (error) {
            var status = error && typeof error.status === "number" ? error.status : 0;
            var code = error && error.code;
            var failure = t("integrations-fixture-failed", "Could not load the sample fixture: { $error }", {
                error: error && error.message ? error.message : String(status || "network")
            });
            if (status === 403 && (!code || code === "admin_required")) {
                failure = t("integrations-fixture-forbidden", "Administrator access is required to load the sample fixture.");
            } else {
                failure = namespace.requestFailure(error, failure);
            }
            setStatus(root, failure, true);
            namespace.announce(root, failure);
        } finally {
            root.dataset.fixtureBusy = "false";
            var current = root.querySelector("[data-integrations-fixture]");
            if (current) current.disabled = false;
        }
    }

    namespace.loadFixture = loadFixture;

    namespace.installFixture = function (root) {
        if (!root || root.dataset.fixtureReady === "true") return;
        root.dataset.fixtureReady = "true";
        var listen = typeof namespace.listenRoot === "function"
            ? function (type, handler) { namespace.listenRoot(root, root, type, handler); }
            : function (type, handler) { root.addEventListener(type, handler); };
        listen("click", function (event) {
            var trigger = event.target && event.target.closest ? event.target.closest("[data-integrations-fixture]") : null;
            if (!trigger || !root.contains(trigger)) return;
            event.preventDefault();
            loadFixture(root);
        });
        if (wantsFixture()) {
            loadFixture(root);
        }
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
