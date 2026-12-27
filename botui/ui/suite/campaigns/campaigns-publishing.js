"use strict";

// #4577 — Campaign Studio destination publishing through the shared
// provider-neutral contract: capability matrix, per-destination checkboxes,
// idempotency keys, durable receipts and retry-only-failed. The legacy
// recipient-list fan-out in doPublish stays untouched for email/WhatsApp.

(function () {
    var studio = window.CampStudio = window.CampStudio || {};
    var state = {
        botId: "",
        capabilities: null,
        connections: [],
        receipts: [],
        localErrors: {},
        keys: {},
        sourceId: "",
        loading: false
    };
    studio.publishing = state;

    function tr(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function esc(value) {
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function csrfToken() {
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
                var token = window.GBSecurity.getCsrfToken();
                if (token) return token;
            }
        } catch (ignore) { /* optional security bridge */ }
        var meta = document.querySelector('meta[name="csrf-token"]');
        return meta ? meta.getAttribute("content") || "" : "";
    }

    function authHeaders(extra) {
        var headers = Object.assign({}, extra || {});
        if (studio.authHeaders) return studio.authHeaders(headers);
        var token = typeof window.campaignsAccessToken === "function" ? window.campaignsAccessToken() : "";
        if (token) headers.Authorization = "Bearer " + token;
        return headers;
    }

    async function requestJson(url, options) {
        var config = Object.assign({ credentials: "same-origin" }, options || {});
        var method = String(config.method || "GET").toUpperCase();
        config.headers = authHeaders(Object.assign({ Accept: "application/json" }, config.headers || {}));
        if (config.body !== undefined) config.headers["Content-Type"] = "application/json";
        if (method !== "GET" && method !== "HEAD") {
            var csrf = csrfToken();
            if (csrf) config.headers["X-CSRF-Token"] = csrf;
        }
        var response = await fetch(url, config);
        var payload = null;
        try {
            payload = response.status === 204 ? {} : await response.json();
        } catch (ignore) { payload = null; }
        if (!response.ok) {
            var detail = payload && (payload.message || payload.error || payload.detail);
            var error = new Error(detail || tr("campaigns-publishing-failed-http", "Request failed ({status})", { status: response.status }));
            error.status = response.status;
            error.payload = payload;
            throw error;
        }
        return payload || {};
    }

    function botSubmitUrl(suffix) {
        return "/api/bots/" + encodeURIComponent(state.botId) + "/publishing/" + suffix;
    }

    function randomKey() {
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                return window.crypto.randomUUID();
            }
        } catch (ignore) { /* fallback below */ }
        return "camp-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 12);
    }

    function campaignFor(id) {
        var campaigns = studio.state && Array.isArray(studio.state.campaigns) ? studio.state.campaigns : [];
        return campaigns.find(function (campaign) {
            return String(campaign.id) === String(id);
        }) || null;
    }

    function stripHtml(html) {
        if (!html) return "";
        var holder = document.createElement("div");
        holder.innerHTML = String(html);
        return String(holder.textContent || "").replace(/\s+/g, " ").trim();
    }

    function captionFor(campaign) {
        if (!campaign || !campaign.metrics) return "";
        var subject = stripHtml(campaign.metrics.subject || "");
        var body = stripHtml(campaign.metrics.body || "");
        var combined = subject && body && subject !== body ? subject + "\n\n" + body : (subject || body);
        return combined || String(campaign.name || "");
    }

    function imageUrlFor(campaign) {
        var images = campaign && campaign.metrics ? campaign.metrics.images : null;
        if (!images || typeof images !== "object") return "";
        var candidates = [];
        Object.keys(images).forEach(function (channel) {
            var value = images[channel];
            if (Array.isArray(value)) candidates = candidates.concat(value);
            else if (typeof value === "string") candidates.push(value);
            else if (value && typeof value === "object") {
                if (typeof value.url === "string") candidates.push(value.url);
                if (Array.isArray(value.urls)) candidates = candidates.concat(value.urls);
            }
        });
        return candidates.find(function (url) {
            return typeof url === "string" && /^https?:\/\//.test(url.trim());
        }) || "";
    }

    function mediaKindFor(campaign) {
        return imageUrlFor(campaign) ? "image" : "text";
    }

    function capabilityFor(providerId) {
        var items = state.capabilities && Array.isArray(state.capabilities.providers)
            ? state.capabilities.providers : [];
        return items.find(function (row) { return row.provider_id === providerId; }) || null;
    }

    function connectionFor(providerId) {
        return state.connections.find(function (row) { return row.provider === providerId; }) || null;
    }

    function destinationKey(providerId, sourceId, content) {
        var cacheKey = providerId + "|" + sourceId + "|" + content;
        if (!state.keys[cacheKey]) state.keys[cacheKey] = randomKey();
        return state.keys[cacheKey];
    }

    function ensureSection() {
        var dialog = document.getElementById("studio-publish-dialog");
        if (!dialog) return null;
        var existing = document.getElementById("studio-publish-destinations");
        if (existing) return existing;
        var content = dialog.querySelector(".xrm-modal-content");
        if (!content) return null;
        var actions = content.querySelector(".xrm-form-actions");
        var section = document.createElement("section");
        section.id = "studio-publish-destinations";
        section.className = "studio-publishing-destinations";
        section.innerHTML =
            '<div class="studio-publishing-head"><h3>' + esc(tr("campaigns-publishing-destinations-title", "Publish to destinations")) + '</h3>' +
            '<span class="studio-publishing-hint">' + esc(tr("campaigns-publishing-destinations-hint", "No contact list required; each destination gets its own receipt.")) + '</span></div>' +
            '<div class="studio-publishing-list" data-campaign-publishing-list role="group" aria-label="' +
            esc(tr("campaigns-publishing-destinations-title", "Publish to destinations")) + '"></div>' +
            '<div class="studio-publishing-actions">' +
            '<button type="button" class="btn-secondary" data-campaign-publishing-submit>' +
            esc(tr("campaigns-publishing-submit", "Publish to selected destinations")) + '</button>' +
            '<button type="button" class="btn-secondary" data-campaign-publishing-refresh>' +
            esc(tr("campaigns-publishing-refresh", "Refresh receipts")) + '</button></div>' +
            '<p class="studio-ai-status" id="studio-publishing-status" role="status" aria-live="polite"></p>' +
            '<div class="studio-publishing-receipts" data-campaign-publishing-receipts aria-live="polite"></div>';
        if (actions) content.insertBefore(section, actions);
        else content.appendChild(section);
        return section;
    }

    function renderDestinations() {
        var host = document.querySelector("[data-campaign-publishing-list]");
        if (!host) return;
        if (!state.capabilities) {
            host.innerHTML = '<p class="studio-publishing-hint">' + esc(tr("campaigns-publishing-loading", "Loading destinations…")) + '</p>';
            return;
        }
        var providers = Array.isArray(state.capabilities.providers) ? state.capabilities.providers : [];
        host.innerHTML = providers.map(function (capability) {
            var connection = connectionFor(capability.provider_id);
            var healthy = connection && connection.can_publish;
            var media = [];
            if (capability.supports_text) media.push(tr("campaigns-publishing-media-text", "text"));
            if (capability.supports_image) media.push(tr("campaigns-publishing-media-image", "image"));
            if (capability.supports_video) media.push(tr("campaigns-publishing-media-video", "video"));
            if (capability.supports_link) media.push(tr("campaigns-publishing-media-link", "link"));
            var health = !capability.requires_connection
                ? tr("campaigns-publishing-double", "Offline double")
                : connection
                    ? (healthy ? tr("campaigns-publishing-connected", "Connected") : tr("campaigns-publishing-reconnect-needed", "Reconnect needed"))
                    : tr("campaigns-publishing-not-connected", "Not connected");
            return '<label class="studio-check studio-publishing-destination">' +
                '<input type="checkbox" data-campaign-publishing-destination value="' + esc(capability.provider_id) + '"' +
                (healthy ? " checked" : "") + '>' +
                '<span class="studio-publishing-destination-name">' + esc(capability.display_name || capability.provider_id) + '</span>' +
                '<span class="studio-publishing-meta">' + esc(media.join(" / ")) + ' · ' + esc(health) + '</span></label>';
        }).join("");
    }

    function receiptRow(receipt) {
        var status = String(receipt.status || "");
        var statusClass = status === "published" ? "is-published" : (status === "failed" ? "is-failed" : "is-pending");
        var statusLabel = {
            published: tr("campaigns-publishing-status-published", "Published"),
            failed: tr("campaigns-publishing-status-failed", "Failed"),
            queued: tr("campaigns-publishing-status-queued", "Queued"),
            in_progress: tr("campaigns-publishing-status-in-progress", "In progress"),
            skipped: tr("campaigns-publishing-status-skipped", "Skipped")
        }[status] || status;
        var reference = receipt.permalink
            ? '<a href="' + esc(receipt.permalink) + '" target="_blank" rel="noopener noreferrer">' + esc(receipt.remote_id || receipt.permalink) + '</a>'
            : esc(receipt.remote_id || "");
        var retry = status === "failed" && receipt.id
            ? '<button type="button" class="btn-secondary" data-campaign-publishing-retry="' + esc(receipt.id) + '">' +
              esc(tr("campaigns-publishing-retry", "Retry")) + '</button>'
            : "";
        return '<tr><td>' + esc(receipt.destination || "") + '</td>' +
            '<td><span class="studio-publishing-status ' + statusClass + '">' + esc(statusLabel) + '</span></td>' +
            '<td>' + esc(receipt.attempts === undefined ? "1" : receipt.attempts) + '</td>' +
            '<td>' + reference + '</td>' +
            '<td>' + esc(receipt.error || "") + '</td>' +
            '<td>' + retry + '</td></tr>';
    }

    function renderReceipts() {
        var host = document.querySelector("[data-campaign-publishing-receipts]");
        if (!host) return;
        var local = Object.keys(state.localErrors).map(function (destination) {
            return {
                destination: destination,
                status: "failed",
                attempts: 0,
                error: state.localErrors[destination]
            };
        });
        var rows = local.concat(state.receipts || []);
        if (!rows.length) {
            host.innerHTML = '<p class="studio-publishing-hint">' + esc(tr("campaigns-publishing-no-receipts", "No receipts yet for this campaign.")) + '</p>';
            return;
        }
        host.innerHTML = '<div class="studio-publishing-table-wrap"><table class="studio-publishing-table">' +
            '<caption>' + esc(tr("campaigns-publishing-receipts-caption", "Per-destination publishing receipts")) + '</caption>' +
            '<thead><tr>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-destination", "Destination")) + '</th>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-status", "Status")) + '</th>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-attempts", "Attempts")) + '</th>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-reference", "Remote id / link")) + '</th>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-error", "Error")) + '</th>' +
            '<th scope="col">' + esc(tr("campaigns-publishing-col-action", "Action")) + '</th>' +
            '</tr></thead><tbody>' + rows.map(receiptRow).join("") + '</tbody></table></div>';
    }

    function setStatus(message) {
        var node = document.getElementById("studio-publishing-status");
        if (node) node.textContent = message || "";
    }

    async function loadReceipts() {
        if (!state.botId || !state.sourceId) return;
        var query = "?source_kind=campaign&source_id=" + encodeURIComponent(state.sourceId);
        var payload = await requestJson(botSubmitUrl("outbox" + query));
        state.receipts = Array.isArray(payload.items) ? payload.items : [];
        renderReceipts();
    }

    async function preparePublishing(sourceId) {
        state.sourceId = sourceId;
        state.localErrors = {};
        ensureSection();
        state.loading = true;
        renderDestinations();
        renderReceipts();
        try {
            var context = await requestJson("/api/apps/integrations/context");
            state.botId = context && context.bot_id ? String(context.bot_id) : "";
            if (!state.botId) {
                setStatus(tr("campaigns-publishing-no-workspace", "No active workspace for publishing destinations."));
                state.loading = false;
                return;
            }
            var results = await Promise.all([
                requestJson("/api/apps/integrations/publishing/capabilities"),
                requestJson(botSubmitUrl("connections"))
            ]);
            state.capabilities = results[0];
            state.connections = Array.isArray(results[1].items) ? results[1].items : [];
            await loadReceipts();
            setStatus(tr("campaigns-publishing-ready", "Pick destinations; each gets its own receipt."));
            renderDestinations();
        } catch (error) {
            setStatus(error.message || tr("campaigns-publishing-load-error", "Could not load publishing destinations."));
        }
        state.loading = false;
    }

    async function submitDestinations() {
        if (state.loading || !state.botId) return;
        var checked = Array.from(document.querySelectorAll("[data-campaign-publishing-destination]:checked"))
            .map(function (input) { return input.value; });
        if (!checked.length) {
            setStatus(tr("campaigns-publishing-pick-destination", "Pick at least one publishing destination."));
            return;
        }
        var campaign = campaignFor(state.sourceId);
        var caption = captionFor(campaign);
        var imageUrl = imageUrlFor(campaign);
        var mediaKind = mediaKindFor(campaign);
        state.localErrors = {};
        state.loading = true;
        setStatus(tr("campaigns-publishing-sending", "Publishing to destinations…"));
        for (var i = 0; i < checked.length; i += 1) {
            var destination = checked[i];
            var capability = capabilityFor(destination);
            var connection = connectionFor(destination);
            var limit = capability && capability.max_caption_chars ? capability.max_caption_chars : caption.length;
            var body = {
                source_id: state.sourceId,
                source_kind: "campaign",
                destination: destination,
                media_kind: mediaKind,
                asset_url: mediaKind === "image" && imageUrl ? imageUrl : null,
                caption: caption.slice(0, limit) || null,
                target_account: connection && connection.target ? connection.target.account_id || null : null,
                target_page: connection && connection.target ? connection.target.page_id || null : null,
                metadata: { campaign_id: String(state.sourceId) },
                idempotency_key: destinationKey(destination, state.sourceId, caption + "|" + imageUrl)
            };
            try {
                var result = await requestJson(botSubmitUrl("outbox"), {
                    method: "POST",
                    body: JSON.stringify(body)
                });
                if (result && result.receipt) {
                    state.receipts = state.receipts.filter(function (row) {
                        return row.id !== result.receipt.id;
                    });
                    state.receipts.unshift(result.receipt);
                }
            } catch (error) {
                state.localErrors[destination] = error.message || tr("campaigns-publishing-failed", "Publishing failed.");
            }
        }
        try {
            await loadReceipts();
        } catch (ignore) { renderReceipts(); }
        setStatus(tr("campaigns-publishing-done", "Publishing finished; review each destination receipt."));
        state.loading = false;
    }

    async function retryReceipt(receiptId) {
        if (!receiptId || !state.botId || state.loading) return;
        state.loading = true;
        setStatus(tr("campaigns-publishing-retrying", "Retrying failed destination…"));
        try {
            await requestJson(botSubmitUrl("outbox/" + encodeURIComponent(receiptId) + "/retry"), {
                method: "POST",
                body: "{}"
            });
            await loadReceipts();
            setStatus(tr("campaigns-publishing-retried", "Retry recorded for the failed destination only."));
        } catch (error) {
            setStatus(error.message || tr("campaigns-publishing-retry-error", "Could not retry this receipt."));
        }
        state.loading = false;
    }

    document.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || typeof target.closest !== "function") return;
        if (target.closest("[data-campaign-publishing-submit]")) {
            event.preventDefault();
            submitDestinations();
        } else if (target.closest("[data-campaign-publishing-refresh]")) {
            event.preventDefault();
            loadReceipts().catch(function (error) { setStatus(error.message || ""); });
        } else if (target.closest("[data-campaign-publishing-retry]")) {
            event.preventDefault();
            retryReceipt(target.closest("[data-campaign-publishing-retry]").getAttribute("data-campaign-publishing-retry"));
        }
    });

    var actions = studio.actions || (studio.actions = {});
    var originalOpen = actions.openPublish;
    if (typeof originalOpen === "function") {
        actions.openPublish = async function (id) {
            var result = await originalOpen.apply(this, arguments);
            await preparePublishing(decodeURIComponent(String(id || "")));
            return result;
        };
    }
})();
