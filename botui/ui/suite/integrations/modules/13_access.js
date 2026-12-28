"use strict";

/* API keys and webhooks panel (#4746). Consumes the app-owned JSON routes
 * under /api/user/integrations/* (hashed keys, Vault-backed webhook secrets)
 * and the existing signed test-delivery route. */

(function (namespace) {
    var KEY_BASE = "/api/user/integrations/api-keys";
    var WEBHOOK_BASE = "/api/user/integrations/webhooks";

    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            return text.replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
                return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
            });
        }
        return text;
    }

    function accessState(root) {
        var state = namespace.getState(root);
        if (!state) return null;
        state.access = state.access || {
            apiKeysStatus: "idle",
            webhooksStatus: "idle",
            apiKeys: [],
            webhooks: [],
            selectedWebhookId: "",
            deliveriesStatus: "idle",
            deliveries: [],
            request: 0
        };
        return state.access;
    }

    function formatTime(value) {
        if (!value) return t("integrations-never", "never");
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return String(value);
        try {
            return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(date);
        } catch (error) {
            return String(value);
        }
    }

    function statusBadge(status) {
        var key = String(status || "").toLowerCase();
        var tone = key === "active" || key === "success" ? " is-healthy" : (key === "failed" || key === "revoked" || key === "expired" ? " is-error" : " is-warning");
        var label = key === "disabled" ? t("integrations-access-disabled", "Disabled")
            : key === "active" ? t("integrations-apikeys-status-active", "Active")
            : key === "revoked" ? t("integrations-apikeys-status-revoked", "Revoked")
                : key === "expired" ? t("integrations-apikeys-status-expired", "Expired")
                    : namespace.titleCase(status, "Unknown");
        return '<span class="integrations-health-badge' + tone + '">' + namespace.escapeHtml(label) + '</span>';
    }

    function showSecret(root, selector, messageKey, messageFallback, secret) {
        var node = root.querySelector(selector);
        if (!node) return;
        node.hidden = false;
        node.innerHTML = '<p>' + namespace.escapeHtml(t(messageKey, messageFallback)) + '</p>' +
            '<code>' + namespace.escapeHtml(secret) + '</code>' +
            namespace.copyButton(secret, t("integrations-copy-secret", "Copy secret"));
    }

    function clearSecret(root, selector) {
        var node = root.querySelector(selector);
        if (!node) return;
        node.hidden = true;
        node.innerHTML = "";
    }

    function renderApiKeys(root) {
        var access = accessState(root);
        if (!access) return;
        var status = root.querySelector("[data-apikey-status]");
        var list = root.querySelector("[data-apikey-list]");
        if (!list) return;
        if (status) status.textContent = access.apiKeys.length
            ? t("integrations-apikeys-count", "{ $count } API keys", { count: access.apiKeys.length })
            : t("integrations-apikeys-empty", "No API keys yet.");
        list.setAttribute("aria-busy", "false");
        if (!access.apiKeys.length) {
            list.innerHTML = '<div class="integrations-access-empty">' +
                namespace.escapeHtml(t("integrations-apikeys-empty", "No API keys yet.")) + '</div>';
            return;
        }
        list.innerHTML = access.apiKeys.map(function (key) {
            var scopes = Array.isArray(key.scopes) ? key.scopes.join(", ") : String(key.scopes || "user");
            var meta = t("integrations-apikeys-scopes-label", "Scopes: { $scopes }", { scopes: scopes }) +
                " · " + t("integrations-apikeys-last-used", "Last used: { $when }", { when: formatTime(key.last_used_at) }) +
                " · " + t("integrations-apikeys-expires", "Expires: { $when }", { when: formatTime(key.expires_at) });
            var actions = key.is_active ? '<div class="integrations-access-card-actions">' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="access-apikey-rotate" data-key-id="' + namespace.escapeHtml(key.id) + '">' +
                namespace.escapeHtml(t("integrations-apikeys-rotate", "Rotate")) + '</button>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="access-apikey-revoke" data-key-id="' + namespace.escapeHtml(key.id) + '">' +
                namespace.escapeHtml(t("integrations-apikeys-revoke", "Revoke")) + '</button></div>' : "";
            return '<article class="integrations-access-card" data-api-key-id="' + namespace.escapeHtml(key.id) + '">' +
                '<div class="integrations-access-card-head"><span class="integrations-access-card-title">' +
                namespace.escapeHtml(key.name) + '</span>' + statusBadge(key.status) + '</div>' +
                '<div class="integrations-access-card-meta"><code>' + namespace.escapeHtml(key.key_prefix) + '…</code></div>' +
                '<div class="integrations-access-card-meta">' + namespace.escapeHtml(meta) + '</div>' + actions + '</article>';
        }).join("");
    }

    function renderWebhooks(root) {
        var access = accessState(root);
        if (!access) return;
        var status = root.querySelector("[data-webhook-status]");
        var list = root.querySelector("[data-webhook-list]");
        if (!list) return;
        if (status) status.textContent = access.webhooks.length
            ? t("integrations-webhooks-count", "{ $count } webhooks", { count: access.webhooks.length })
            : t("integrations-webhooks-empty", "No webhooks yet.");
        list.setAttribute("aria-busy", "false");
        if (!access.webhooks.length) {
            list.innerHTML = '<div class="integrations-access-empty">' +
                namespace.escapeHtml(t("integrations-webhooks-empty", "No webhooks yet.")) + '</div>';
            return;
        }
        list.innerHTML = access.webhooks.map(function (hook) {
            var events = Array.isArray(hook.events) ? hook.events.join(", ") : String(hook.events || "*");
            var selected = hook.id === access.selectedWebhookId;
            return '<article class="integrations-access-card' + (selected ? ' is-selected' : '') + '" data-webhook-id="' + namespace.escapeHtml(hook.id) + '">' +
                '<div class="integrations-access-card-head"><span class="integrations-access-card-title">' +
                namespace.escapeHtml(hook.url) + '</span>' + statusBadge(hook.status) + '</div>' +
                '<div class="integrations-access-card-meta">' +
                namespace.escapeHtml(t("integrations-webhooks-events-label", "Events: { $events }", { events: events })) + '</div>' +
                '<div class="integrations-access-card-actions">' +
                (hook.is_active ? '<button class="integrations-button integrations-button-subtle" type="button" data-action="access-webhook-test" data-webhook-id="' + namespace.escapeHtml(hook.id) + '">' +
                namespace.escapeHtml(t("integrations-webhooks-test", "Send test")) + '</button>' : "") +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="access-webhook-deliveries" data-webhook-id="' + namespace.escapeHtml(hook.id) + '">' +
                namespace.escapeHtml(t("integrations-webhooks-deliveries-title", "Webhook deliveries")) + '</button>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="access-webhook-delete" data-webhook-id="' + namespace.escapeHtml(hook.id) + '">' +
                namespace.escapeHtml(t("integrations-webhooks-delete", "Remove")) + '</button></div></article>';
        }).join("");
    }

    function renderDeliveries(root) {
        var access = accessState(root);
        if (!access) return;
        var status = root.querySelector("[data-deliveries-status]");
        var view = root.querySelector("[data-deliveries-view]");
        if (!view) return;
        if (!access.selectedWebhookId) {
            if (status) status.textContent = "";
            view.innerHTML = "";
            return;
        }
        if (access.deliveriesStatus === "loading") {
            if (status) status.textContent = t("integrations-webhooks-deliveries-loading", "Loading deliveries…");
            view.innerHTML = "";
            return;
        }
        if (!access.deliveries.length) {
            if (status) status.textContent = t("integrations-webhooks-deliveries-empty", "No deliveries recorded for this webhook.");
            view.innerHTML = "";
            return;
        }
        if (status) status.textContent = t("integrations-webhooks-deliveries-count", "{ $count } deliveries", { count: access.deliveries.length });
        var rows = access.deliveries.map(function (entry) {
            return '<tr><td>' + namespace.escapeHtml(entry.event) + '</td><td>' + statusBadge(entry.status) + '</td>' +
                '<td>' + namespace.escapeHtml(entry.response_code === null || entry.response_code === undefined ? "—" : String(entry.response_code)) + '</td>' +
                '<td>' + namespace.escapeHtml(String(entry.attempt || 0) + " / " + String(entry.max_attempts || 0)) + '</td>' +
                '<td>' + namespace.escapeHtml(formatTime(entry.created_at)) + '</td>' +
                '<td>' + namespace.escapeHtml(entry.error || "") + '</td></tr>';
        }).join("");
        view.innerHTML = '<div class="integrations-access-table-wrap"><table class="integrations-access-table">' +
            '<thead><tr><th>' + namespace.escapeHtml(t("integrations-webhooks-col-event", "Event")) + '</th>' +
            '<th>' + namespace.escapeHtml(t("integrations-webhooks-col-status", "Status")) + '</th>' +
            '<th>' + namespace.escapeHtml(t("integrations-webhooks-col-code", "Code")) + '</th>' +
            '<th>' + namespace.escapeHtml(t("integrations-webhooks-col-attempt", "Attempt")) + '</th>' +
            '<th>' + namespace.escapeHtml(t("integrations-webhooks-col-created", "Created")) + '</th>' +
            '<th>' + namespace.escapeHtml(t("integrations-webhooks-col-error", "Error")) + '</th></tr></thead>' +
            '<tbody>' + rows + '</tbody></table></div>';
    }

    function setError(root, selector, message) {
        var node = root.querySelector(selector);
        if (!node) return;
        node.textContent = message || "";
        node.hidden = !message;
    }

    async function loadApiKeys(root) {
        var access = accessState(root);
        if (!access) return;
        access.apiKeysStatus = "loading";
        var status = root.querySelector("[data-apikey-status]");
        if (status) status.textContent = t("integrations-apikeys-loading", "Loading API keys…");
        try {
            var payload = await namespace.fetchJson(KEY_BASE);
            access.apiKeys = Array.isArray(payload.items) ? payload.items : [];
            access.apiKeysStatus = "ready";
        } catch (error) {
            access.apiKeysStatus = "error";
            if (status) status.textContent = namespace.requestFailure(error, t("integrations-apikeys-failed", "Could not complete the API key request."));
            return;
        }
        renderApiKeys(root);
    }

    async function loadWebhooks(root) {
        var access = accessState(root);
        if (!access) return;
        access.webhooksStatus = "loading";
        var status = root.querySelector("[data-webhook-status]");
        if (status) status.textContent = t("integrations-webhooks-loading", "Loading webhooks…");
        try {
            var payload = await namespace.fetchJson(WEBHOOK_BASE);
            access.webhooks = Array.isArray(payload.items) ? payload.items : [];
            access.webhooksStatus = "ready";
        } catch (error) {
            access.webhooksStatus = "error";
            if (status) status.textContent = namespace.requestFailure(error, t("integrations-webhooks-failed", "Could not complete the webhook request."));
            return;
        }
        if (access.selectedWebhookId && !access.webhooks.some(function (hook) { return hook.id === access.selectedWebhookId; })) {
            access.selectedWebhookId = "";
            access.deliveries = [];
        }
        renderWebhooks(root);
    }

    async function loadDeliveries(root, webhookId) {
        var access = accessState(root);
        if (!access || !webhookId) return;
        access.selectedWebhookId = webhookId;
        access.deliveriesStatus = "loading";
        renderWebhooks(root);
        renderDeliveries(root);
        try {
            var payload = await namespace.fetchJson(WEBHOOK_BASE + "/" + encodeURIComponent(webhookId) + "/deliveries");
            if (access.selectedWebhookId !== webhookId) return;
            access.deliveries = Array.isArray(payload.items) ? payload.items : [];
            access.deliveriesStatus = "ready";
        } catch (error) {
            access.deliveriesStatus = "error";
            var status = root.querySelector("[data-deliveries-status]");
            if (status) status.textContent = namespace.requestFailure(error, t("integrations-webhooks-failed", "Could not complete the webhook request."));
            return;
        }
        renderDeliveries(root);
    }

    async function postWebhookTest(root, webhookId) {
        var csrf = namespace.csrfToken();
        if (!csrf) {
            namespace.announce(root, t("integrations-webhooks-failed", "Could not complete the webhook request."));
            return;
        }
        try {
            var headers = namespace.authHeaders({ "X-CSRF-Token": csrf });
            var response = await fetch("/api/user/webhooks/" + encodeURIComponent(webhookId) + "/test", {
                method: "POST",
                credentials: "same-origin",
                headers: headers
            });
            if (!response.ok) throw new Error("HTTP " + response.status);
            namespace.announce(root, t("integrations-webhooks-test-sent", "Test event queued. Refresh the delivery log to see the result."));
            await loadDeliveries(root, webhookId);
        } catch (error) {
            namespace.announce(root, namespace.requestFailure(error, t("integrations-webhooks-failed", "Could not complete the webhook request.")));
        }
    }

    async function submitApiKey(root, form) {
        var access = accessState(root);
        if (!access) return;
        var nameInput = form.querySelector('[name="name"]');
        var name = nameInput ? String(nameInput.value || "").trim() : "";
        if (!name) {
            setError(root, "[data-apikey-error]", t("integrations-apikeys-name-required", "Enter a name for the API key."));
            if (nameInput) nameInput.focus();
            return;
        }
        setError(root, "[data-apikey-error]", "");
        clearSecret(root, "[data-apikey-secret]");
        var scopesInput = form.querySelector('[name="scopes"]');
        var expiryInput = form.querySelector('[name="expires_in_days"]');
        var body = { name: name, scopes: scopesInput ? scopesInput.value : "user" };
        var expiry = expiryInput ? Number(expiryInput.value) : 0;
        if (Number.isFinite(expiry) && expiry > 0) body.expires_in_days = Math.round(expiry);
        var submit = form.querySelector('button[type="submit"]');
        if (submit) submit.disabled = true;
        try {
            var payload = await namespace.fetchJson(KEY_BASE, { method: "POST", body: body });
            showSecret(root, "[data-apikey-secret]", "integrations-apikeys-created", "API key created. Copy it now; it won't be shown again.", payload.secret);
            form.reset();
            if (scopesInput) scopesInput.value = "user";
            await loadApiKeys(root);
            namespace.announce(root, t("integrations-apikeys-created", "API key created. Copy it now; it won't be shown again."));
        } catch (error) {
            setError(root, "[data-apikey-error]", namespace.requestFailure(error, t("integrations-apikeys-failed", "Could not complete the API key request.")));
        } finally {
            if (submit) submit.disabled = false;
        }
    }

    async function submitWebhook(root, form) {
        var access = accessState(root);
        if (!access) return;
        var urlInput = form.querySelector('[name="url"]');
        var url = urlInput ? String(urlInput.value || "").trim() : "";
        if (!url) {
            setError(root, "[data-webhook-error]", t("integrations-webhooks-url-required", "Enter an HTTPS endpoint URL."));
            if (urlInput) urlInput.focus();
            return;
        }
        setError(root, "[data-webhook-error]", "");
        clearSecret(root, "[data-webhook-secret]");
        var eventsInput = form.querySelector('[name="events"]');
        var submit = form.querySelector('button[type="submit"]');
        if (submit) submit.disabled = true;
        try {
            var payload = await namespace.fetchJson(WEBHOOK_BASE, {
                method: "POST",
                body: { url: url, events: eventsInput ? String(eventsInput.value || "") : "" }
            });
            showSecret(root, "[data-webhook-secret]", "integrations-webhooks-created", "Webhook registered. Copy the signing secret now; it won't be shown again.", payload.secret);
            form.reset();
            await loadWebhooks(root);
            namespace.announce(root, t("integrations-webhooks-created", "Webhook registered. Copy the signing secret now; it won't be shown again."));
        } catch (error) {
            setError(root, "[data-webhook-error]", namespace.requestFailure(error, t("integrations-webhooks-failed", "Could not complete the webhook request.")));
        } finally {
            if (submit) submit.disabled = false;
        }
    }

    async function rotateApiKey(root, keyId) {
        try {
            var payload = await namespace.fetchJson(KEY_BASE + "/" + encodeURIComponent(keyId) + "/rotate", { method: "POST", body: {} });
            showSecret(root, "[data-apikey-secret]", "integrations-apikeys-rotated", "API key rotated. Copy the new secret now.", payload.secret);
            await loadApiKeys(root);
            namespace.announce(root, t("integrations-apikeys-rotated", "API key rotated. Copy the new secret now."));
        } catch (error) {
            setError(root, "[data-apikey-error]", namespace.requestFailure(error, t("integrations-apikeys-failed", "Could not complete the API key request.")));
        }
    }

    async function revokeApiKey(root, keyId) {
        try {
            await namespace.fetchJson(KEY_BASE + "/" + encodeURIComponent(keyId), { method: "DELETE" });
            await loadApiKeys(root);
            namespace.announce(root, t("integrations-apikeys-revoked", "API key revoked."));
        } catch (error) {
            setError(root, "[data-apikey-error]", namespace.requestFailure(error, t("integrations-apikeys-failed", "Could not complete the API key request.")));
        }
    }

    async function deleteWebhook(root, webhookId) {
        try {
            await namespace.fetchJson(WEBHOOK_BASE + "/" + encodeURIComponent(webhookId), { method: "DELETE" });
            var access = accessState(root);
            if (access && access.selectedWebhookId === webhookId) {
                access.selectedWebhookId = "";
                access.deliveries = [];
                renderDeliveries(root);
            }
            await loadWebhooks(root);
            namespace.announce(root, t("integrations-webhooks-deleted", "Webhook removed."));
        } catch (error) {
            setError(root, "[data-webhook-error]", namespace.requestFailure(error, t("integrations-webhooks-failed", "Could not complete the webhook request.")));
        }
    }

    function handleClick(root, event) {
        var button = event.target && event.target.closest ? event.target.closest("[data-action]") : null;
        if (!button || !root.contains(button)) return;
        var action = button.getAttribute("data-action");
        if (action === "access-apikeys-refresh") loadApiKeys(root);
        else if (action === "access-webhooks-refresh") loadWebhooks(root);
        else if (action === "access-apikey-rotate" && button.dataset.keyId) rotateApiKey(root, button.dataset.keyId);
        else if (action === "access-apikey-revoke" && button.dataset.keyId) revokeApiKey(root, button.dataset.keyId);
        else if (action === "access-webhook-test" && button.dataset.webhookId) postWebhookTest(root, button.dataset.webhookId);
        else if (action === "access-webhook-deliveries" && button.dataset.webhookId) loadDeliveries(root, button.dataset.webhookId);
        else if (action === "access-webhook-delete" && button.dataset.webhookId) deleteWebhook(root, button.dataset.webhookId);
    }

    function handleSubmit(root, event) {
        var form = event.target;
        if (!form || !form.matches) return;
        if (form.matches("[data-apikey-form]")) {
            event.preventDefault();
            submitApiKey(root, form);
        } else if (form.matches("[data-webhook-form]")) {
            event.preventDefault();
            submitWebhook(root, form);
        }
    }

    namespace.installAccessPanel = function (root) {
        if (!root || root.dataset.accessPanelReady === "true") return;
        root.dataset.accessPanelReady = "true";
        var listen = typeof namespace.listenRoot === "function"
            ? function (type, handler) { namespace.listenRoot(root, root, type, handler); }
            : function (type, handler) { root.addEventListener(type, handler); };
        listen("click", function (event) { handleClick(root, event); });
        listen("submit", function (event) { handleSubmit(root, event); });
    };

    namespace.activateAccessPanel = function (root) {
        namespace.installAccessPanel(root);
        var access = accessState(root);
        if (!access) return;
        if (access.apiKeysStatus === "idle") loadApiKeys(root);
        if (access.webhooksStatus === "idle") loadWebhooks(root);
        renderDeliveries(root);
    };

    namespace.reloadAccessPanels = function (root) {
        if (!root) return;
        accessState(root);
        loadApiKeys(root);
        loadWebhooks(root);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
