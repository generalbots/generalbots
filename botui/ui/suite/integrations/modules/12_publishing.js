"use strict";

// #4577 — shared publishing contract exposure in Integrations: capability
// matrix per destination, sanitized connection health, reconnect and
// disconnect controls. Provider details and the Connected panel read the same
// `/api/apps/integrations/publishing/capabilities` and
// `/api/bots/:id/publishing/connections` endpoints that Campaign/Social/Video
// use for per-destination receipts.

(function (namespace) {
    var state = {
        capabilities: null,
        connections: [],
        status: "loading",
        error: ""
    };

    function tr(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof window.gbT !== "function") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function capabilityFor(providerId) {
        if (!state.capabilities || !Array.isArray(state.capabilities.providers)) return null;
        return state.capabilities.providers.find(function (row) {
            return row && row.provider_id === providerId;
        }) || null;
    }

    function connectionsFor(providerId) {
        return (state.connections || []).filter(function (row) {
            return row && row.provider === providerId;
        });
    }

    function mediaLabel(kind) {
        var labels = {
            text: tr("integrations-publishing-media-text", "Text"),
            image: tr("integrations-publishing-media-image", "Image"),
            video: tr("integrations-publishing-media-video", "Video"),
            link: tr("integrations-publishing-media-link", "Link")
        };
        return labels[kind] || kind;
    }

    function mediaList(capability) {
        var media = [];
        if (capability.supports_text) media.push("text");
        if (capability.supports_image) media.push("image");
        if (capability.supports_video) media.push("video");
        if (capability.supports_link) media.push("link");
        return media.map(function (kind) {
            return '<span class="integrations-publishing-chip">' + namespace.escapeHtml(mediaLabel(kind)) + '</span>';
        }).join("") || '<span class="integrations-publishing-muted">' + namespace.escapeHtml(tr("integrations-publishing-none", "None")) + '</span>';
    }

    function bytesLabel(value) {
        var bytes = Number(value) || 0;
        if (bytes >= 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + " MB";
        if (bytes >= 1024) return (bytes / 1024).toFixed(0) + " KB";
        return bytes + " B";
    }

    function aspectText(capability) {
        var min = Number(capability.min_image_aspect_ratio_milli) || 0;
        var max = Number(capability.max_image_aspect_ratio_milli) || 0;
        if (!min || !max) return "";
        return tr("integrations-publishing-aspect-range", "Aspect {min}–{max}", {
            min: min / 1000, max: max / 1000
        });
    }

    function limitsCell(capability) {
        var parts = [];
        parts.push('<span>' + namespace.escapeHtml(bytesLabel(capability.max_bytes)) + ' · ' +
            namespace.escapeHtml(tr("integrations-publishing-caption-limit", "{count} chars", { count: capability.max_caption_chars })) + '</span>');
        var details = [];
        if (capability.max_image_bytes) details.push(tr("integrations-publishing-image-limit", "Images up to {limit}", { limit: bytesLabel(capability.max_image_bytes) }));
        if (capability.max_video_bytes) details.push(tr("integrations-publishing-video-limit", "Video up to {limit}", { limit: bytesLabel(capability.max_video_bytes) }));
        if (capability.max_video_duration_secs) details.push(tr("integrations-publishing-video-duration-limit", "Video up to {seconds}s", { seconds: capability.max_video_duration_secs }));
        if (capability.max_text_chars) details.push(tr("integrations-publishing-text-limit", "Text up to {count} chars", { count: capability.max_text_chars }));
        if (Array.isArray(capability.image_mime_types) && capability.image_mime_types.length) {
            details.push(tr("integrations-publishing-image-types", "Image types: {types}", { types: capability.image_mime_types.join(", ") }));
        }
        if (Array.isArray(capability.video_mime_types) && capability.video_mime_types.length) {
            details.push(tr("integrations-publishing-video-types", "Video types: {types}", { types: capability.video_mime_types.join(", ") }));
        }
        if (capability.max_attachments) {
            details.push(tr("integrations-publishing-attachments-limit", "Up to {count} attachment(s) per post", { count: capability.max_attachments }));
        }
        var aspect = aspectText(capability);
        if (aspect) details.push(aspect);
        if (capability.supports_link) details.push(tr("integrations-publishing-link-facets", "Links + facets"));
        if (details.length) parts.push('<span class="integrations-cell-subtext">' + namespace.escapeHtml(details.join(" · ")) + '</span>');
        parts.push('<span class="integrations-cell-subtext">' + namespace.escapeHtml(capability.async_publish
            ? tr("integrations-publishing-async", "Async upload + polling")
            : tr("integrations-publishing-sync", "Synchronous publish")) + '</span>');
        return parts.join("");
    }

    function healthLabel(value) {
        var key = String(value || "unverified");
        var labels = {
            healthy: tr("integrations-publishing-health-healthy", "Healthy"),
            expiring_soon: tr("integrations-publishing-health-expiring", "Expiring soon"),
            unverified: tr("integrations-publishing-health-unverified", "Unverified"),
            error: tr("integrations-publishing-health-error", "Test failed"),
            expired: tr("integrations-publishing-health-expired", "Expired"),
            needs_reauth: tr("integrations-publishing-health-reauth", "Reconnect needed"),
            revoked: tr("integrations-publishing-health-revoked", "Revoked")
        };
        return labels[key] || namespace.titleCase(key, "Unknown");
    }

    function healthClass(value) {
        var key = String(value || "");
        if (key === "healthy") return "is-healthy";
        if (key === "expiring_soon" || key === "unverified") return "is-warning";
        return "is-error";
    }

    function oauthStartUrl(providerId) {
        var botId = (namespace.context && namespace.context.botId) || "";
        if (!botId || !providerId) return "";
        return "/api/bots/" + encodeURIComponent(botId) +
            "/integrations/oauth/" + encodeURIComponent(providerId) +
            "/start?return_to=/integrations";
    }

    function connectionActions(connection) {
        var providerId = namespace.text(connection.provider, "");
        var connectionId = namespace.text(connection.id, "");
        var parts = [];
        var capability = capabilityFor(providerId);
        var oauth = capability && String(capability.auth_kind || "").toLowerCase() === "oauth2";
        if (connection.reconnect_supported && oauth && oauthStartUrl(providerId)) {
            parts.push('<a class="integrations-button integrations-button-subtle" data-publishing-reconnect href="' +
                namespace.escapeHtml(oauthStartUrl(providerId)) + '">' +
                namespace.escapeHtml(tr("integrations-publishing-reconnect", "Reconnect")) + '</a>');
        } else if (connection.reconnect_required) {
            parts.push('<button class="integrations-button integrations-button-subtle" type="button" data-publishing-open-provider="' +
                namespace.escapeHtml(providerId) + '">' +
                namespace.escapeHtml(tr("integrations-publishing-reconnect", "Reconnect")) + '</button>');
        }
        parts.push('<button class="integrations-button integrations-button-subtle" type="button" data-publishing-disconnect="' +
            namespace.escapeHtml(connectionId) + '" data-publishing-provider="' + namespace.escapeHtml(providerId) + '">' +
            namespace.escapeHtml(tr("integrations-publishing-disconnect", "Disconnect")) + '</button>');
        return '<div class="integrations-publishing-actions">' + parts.join("") + '</div>';
    }

    function connectionSummary(connection) {
        var target = namespace.text(connection.selected_target, "");
        var scopes = Array.isArray(connection.granted_scopes) ? connection.granted_scopes.length : 0;
        var details = [];
        if (target) details.push(target);
        details.push(tr("integrations-publishing-scopes", "{count} scopes", { count: scopes }));
        if (connection.expires_at) {
            var when = typeof namespace.relativeDate === "function"
                ? namespace.relativeDate(connection.expires_at)
                : connection.expires_at;
            details.push(tr("integrations-publishing-expires", "Expires {when}", { when: when }));
        }
        return '<div class="integrations-publishing-connection">' +
            '<div><span class="integrations-connected-name">' + namespace.escapeHtml(namespace.text(connection.display_name, connection.provider)) + '</span>' +
            '<span class="integrations-health-badge ' + healthClass(connection.health) + '">' + namespace.escapeHtml(healthLabel(connection.health)) + '</span></div>' +
            '<span class="integrations-cell-subtext">' + namespace.escapeHtml(details.join(" · ")) + '</span>' +
            connectionActions(connection) + '</div>';
    }

    function connectionCell(capability) {
        var providerId = capability.provider_id;
        var rows = connectionsFor(providerId);
        if (rows.length) return rows.map(connectionSummary).join("");
        if (capability.requires_connection) {
            return '<div class="integrations-publishing-connection">' +
                '<span class="integrations-health-badge is-warning">' + namespace.escapeHtml(tr("integrations-publishing-not-connected", "Not connected")) + '</span>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-publishing-open-provider="' +
                namespace.escapeHtml(providerId) + '">' + namespace.escapeHtml(tr("integrations-publishing-connect", "Connect")) + '</button></div>';
        }
        return '<span class="integrations-publishing-muted">' + namespace.escapeHtml(tr("integrations-publishing-no-connection", "No connection required")) + '</span>';
    }

    function matrixRows() {
        if (!state.capabilities || !Array.isArray(state.capabilities.providers)) return "";
        return state.capabilities.providers.map(function (capability) {
            var targets = Array.isArray(capability.account_selection) && capability.account_selection.length
                ? capability.account_selection.join(", ")
                : tr("integrations-publishing-none", "None");
            return '<tr data-publishing-provider-row="' + namespace.escapeHtml(capability.provider_id) + '">' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-destination", "Destination")) + '">' +
                '<span class="integrations-connected-name">' + namespace.escapeHtml(capability.display_name || capability.provider_id) + '</span>' +
                '<span class="integrations-connected-type">' + namespace.escapeHtml(capability.provider_id) + '</span></td>' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-media", "Media")) + '">' + mediaList(capability) + '</td>' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-limits", "Limits")) + '">' +
                limitsCell(capability) + '</td>' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-auth", "Auth")) + '">' +
                '<span>' + namespace.escapeHtml(namespace.titleCase(capability.auth_kind, "Not specified")) + '</span>' +
                '<span class="integrations-cell-subtext">' + namespace.escapeHtml(capability.token_refresh
                    ? tr("integrations-publishing-refresh-supported", "Token refresh supported")
                    : tr("integrations-publishing-refresh-unsupported", "No token refresh")) + '</span></td>' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-targets", "Targets")) + '">' +
                namespace.escapeHtml(targets) + '</td>' +
                '<td data-label="' + namespace.escapeHtml(tr("integrations-publishing-col-connection", "Connection")) + '">' +
                connectionCell(capability) + '</td></tr>';
        }).join("");
    }

    function renderPanel(root) {
        var host = root.querySelector("[data-publishing-matrix]");
        if (!host) return;
        var status = root.querySelector("[data-publishing-status]");
        host.setAttribute("aria-busy", state.status === "loading" ? "true" : "false");
        if (status) {
            if (state.status === "loading") {
                status.textContent = tr("integrations-publishing-loading", "Loading publishing capabilities");
            } else if (state.status === "error") {
                status.textContent = tr("integrations-publishing-error", "Publishing capabilities are unavailable");
            } else {
                status.textContent = tr("integrations-publishing-loaded", "{count} publishing destinations", {
                    count: state.capabilities && Array.isArray(state.capabilities.providers)
                        ? state.capabilities.providers.length : 0
                });
            }
        }
        if (state.status === "error") {
            host.innerHTML = namespace.stateView("!", tr("integrations-publishing-error-title", "Publishing matrix unavailable"),
                state.error || tr("integrations-publishing-error-desc", "The shared publishing contract did not answer this request."),
                "refresh-publishing", tr("integrations-publishing-refresh", "Refresh publishing"), true);
            return;
        }
        if (!state.capabilities) {
            host.innerHTML = '<div class="integrations-skeleton-grid" aria-hidden="true">' + namespace.skeletonCards(3) + '</div>';
            return;
        }
        host.innerHTML = '<div class="integrations-table-wrap"><table class="integrations-connected-table integrations-publishing-table">' +
            '<caption class="integrations-visually-hidden">' + namespace.escapeHtml(tr("integrations-publishing-table-caption", "Destination capability matrix and connection health")) + '</caption>' +
            '<thead><tr>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-destination", "Destination")) + '</th>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-media", "Media")) + '</th>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-limits", "Limits")) + '</th>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-auth", "Auth")) + '</th>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-targets", "Targets")) + '</th>' +
            '<th scope="col">' + namespace.escapeHtml(tr("integrations-publishing-col-connection", "Connection")) + '</th>' +
            '</tr></thead><tbody>' + matrixRows() + '</tbody></table></div>';
    }

    function publishingNoteHtml(providerId) {
        var notes = {
            bluesky: ["integrations-bluesky-publishing-note", "Text, links with rich-text facets, images and MP4 video: media uploads are validated, and video jobs are polled until processing completes."],
            discord: ["integrations-discord-publishing-note", "Text up to 2000 characters, PNG/JPEG/GIF/WebP images and MP4/WebM video attachments up to 10 MiB. Permission, rate-limit, channel-type and file-size failures are reported per receipt without falling back to another channel."],
            telegram: ["integrations-telegram-publishing-note", "Text up to 4096 characters, photo and video captions up to 1024 characters, PNG/JPEG photos up to 10 MiB and MP4 video up to 50 MiB. Permission, chat, rate-limit and file-size failures are reported per receipt without falling back to another chat."],
            mastodon: ["integrations-mastodon-publishing-note", "Statuses up to 500 characters with visibility, spoiler/CW text, and one PNG/JPEG/GIF/WebP image or MP4/WebM/QuickTime video up to 16 MiB. Asynchronous media processing is polled before the status is created."],
            threads: ["integrations-threads-publishing-note", "Text up to 500 characters, JPEG/PNG images up to 8 MB, and MP4/MOV video up to 1 GB and 5 minutes. Threads containers are polled until processing finishes, then published with the returned post id and permalink."],
            linkedin_organic: ["integrations-linkedin-organic-publishing-note", "Text up to 3000 characters, PNG/JPEG/GIF images up to 10 MiB and MP4 video up to 5 GiB and 15 minutes. Member/page authors are discovered via LinkedIn, uploads use initializeUpload and every post sends the LinkedIn-Version header."],
            google_business_profile: ["integrations-google-business-publishing-note", "Text up to 1500 characters, one public HTTPS JPEG/PNG photo up to 5 MB and a call-to-action link. Video local posts are rejected explicitly; quota and API errors are reported per receipt."],
            reddit: ["integrations-reddit-publishing-note", "Text/self, link and PNG/JPEG/GIF image posts up to 20 MB with a 300-character title. Video is rejected because Reddit publishes no official public video-upload API; subreddit rules, rate limits and unsupported media fail per receipt."]
        };
        var note = notes[providerId];
        if (!note) return "";
        return '<p class="integrations-connect-help" data-i18n="' + note[0] + '">' +
            namespace.escapeHtml(tr(note[0], note[1])) + '</p>' +
            (providerId === "mastodon" ? '<p class="integrations-connect-help" data-mastodon-account role="status" hidden></p>' : "");
    }

    function detailSection(provider, capability) {
        var scopes = Array.isArray(capability.scopes) && capability.scopes.length
            ? capability.scopes.map(function (scope) {
                return '<code class="integrations-publishing-scope">' + namespace.escapeHtml(scope) + '</code>';
            }).join(" ")
            : '<span class="integrations-publishing-muted">' + namespace.escapeHtml(tr("integrations-publishing-none", "None")) + '</span>';
        var targets = Array.isArray(capability.account_selection) && capability.account_selection.length
            ? capability.account_selection.map(function (target) {
                return '<span class="integrations-publishing-chip">' + namespace.escapeHtml(target) + '</span>';
            }).join("")
            : '<span class="integrations-publishing-muted">' + namespace.escapeHtml(tr("integrations-publishing-none", "None")) + '</span>';
        return '<section class="integrations-detail-section" data-publishing-detail="' + namespace.escapeHtml(provider.id) + '">' +
            '<div class="integrations-detail-section-head"><h4>' + namespace.escapeHtml(tr("integrations-publishing-detail-title", "Publishing contract")) + '</h4>' +
            '<span>' + namespace.escapeHtml(tr("integrations-publishing-contract-version", "Contract v{version}", { version: state.capabilities.contract_version || 1 })) + '</span></div>' +
            '<dl class="integrations-publishing-detail-list">' +
            '<div><dt>' + namespace.escapeHtml(tr("integrations-publishing-col-media", "Media")) + '</dt><dd>' + mediaList(capability) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(tr("integrations-publishing-col-limits", "Limits")) + '</dt><dd>' +
            limitsCell(capability) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(tr("integrations-publishing-col-auth", "Auth")) + '</dt><dd>' +
            namespace.escapeHtml(namespace.titleCase(capability.auth_kind, "Not specified")) + ' · ' +
            namespace.escapeHtml(capability.token_refresh ? tr("integrations-publishing-refresh-supported", "Token refresh supported") : tr("integrations-publishing-refresh-unsupported", "No token refresh")) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(tr("integrations-publishing-col-targets", "Targets")) + '</dt><dd>' + targets + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(tr("integrations-publishing-scopes-label", "Scopes")) + '</dt><dd>' + scopes + '</dd></div>' +
            '</dl>' +
            publishingNoteHtml(String(provider.id || "").toLowerCase()) +
            '<div class="integrations-publishing-detail-connections">' + connectionCell(capability) + '</div>' +
            '</section>';
    }

    async function loadMastodonAccount(root, provider, capability) {
        if (String(provider && provider.id || "").toLowerCase() !== "mastodon") return;
        if (!capability || !namespace.context || !namespace.context.botId) return;
        var rows = connectionsFor("mastodon");
        if (!rows.length || !rows[0] || !rows[0].id) return;
        var body = root.querySelector("[data-detail-body]");
        var section = body ? body.querySelector('[data-publishing-detail="mastodon"]') : null;
        var holder = section ? section.querySelector("[data-mastodon-account]") : null;
        if (!holder || typeof namespace.fetchJson !== "function") return;
        try {
            var payload = await namespace.fetchJson(
                "/api/bots/" + encodeURIComponent(namespace.context.botId) +
                "/integration-connections/" + encodeURIComponent(rows[0].id) + "/mastodon/account"
            );
            var account = payload && payload.account ? payload.account : {};
            var label = account.acct || account.username || "";
            if (!label) return;
            holder.className = "integrations-connect-help";
            holder.textContent = tr("integrations-mastodon-account-label", "Authenticated account: {account}", { account: label });
            holder.removeAttribute("hidden");
        } catch (error) {
            holder.className = "integrations-inline-error";
            holder.textContent = tr("integrations-mastodon-account-error", "Could not verify the Mastodon account for this connection.");
        }
    }

    function injectDetail(root) {
        if (!state.capabilities || typeof namespace.getState !== "function") return;
        var appState = namespace.getState(root);
        if (!appState || !appState.providerMap) return;
        var provider = appState.providerMap.get(appState.selectedProviderId);
        var body = root.querySelector("[data-detail-body]");
        if (!provider || !body) return;
        var capability = capabilityFor(provider.id);
        var existing = body.querySelector("[data-publishing-detail]");
        if (!capability) {
            if (existing) existing.remove();
            return;
        }
        if (existing) existing.remove();
        body.insertAdjacentHTML("beforeend", detailSection(provider, capability));
        loadMastodonAccount(root, provider, capability);
    }

    function announce(root, message) {
        if (typeof namespace.announce === "function") namespace.announce(root, message);
    }

    async function loadPublishing(root) {
        state.status = "loading";
        renderPanel(root);
        try {
            if (typeof namespace.fetchContext === "function") {
                try { await namespace.fetchContext(root); } catch (ignore) { /* context errors are surfaced elsewhere */ }
            }
            var capabilities = await namespace.fetchJson("/api/apps/integrations/publishing/capabilities");
            var botId = namespace.context && namespace.context.botId;
            var connections = { items: [] };
            if (botId) {
                connections = await namespace.fetchJson("/api/bots/" + encodeURIComponent(botId) + "/publishing/connections");
            }
            state.capabilities = capabilities;
            state.connections = Array.isArray(connections.items) ? connections.items : [];
            state.status = "ready";
            state.error = "";
        } catch (error) {
            state.status = "error";
            state.error = error && error.message ? error.message : "";
        }
        renderPanel(root);
        injectDetail(root);
    }

    async function disconnect(root, connectionId, providerId) {
        if (!connectionId || !namespace.context || !namespace.context.botId) return;
        if (!window.GBModal || typeof window.GBModal.confirm !== "function") return;
        var confirmed = await window.GBModal.confirm(
            tr("integrations-publishing-disconnect-confirm",
                "Disconnect this publishing destination? You can reuse the credential in Vault after disconnecting."),
            { title: tr("integrations-publishing-disconnect", "Disconnect"), destructive: true }
        );
        if (!confirmed) return;
        var url = typeof namespace.connectionActionUrl === "function"
            ? namespace.connectionActionUrl(connectionId, "")
            : "/api/bots/" + encodeURIComponent(namespace.context.botId) +
                "/integration-connections/" + encodeURIComponent(connectionId);
        try {
            await namespace.fetchJson(url, { method: "DELETE" });
            announce(root, tr("integrations-publishing-disconnected", "Publishing connection disconnected"));
        } catch (error) {
            announce(root, tr("integrations-publishing-disconnect-failed", "Could not disconnect the publishing connection"));
        }
        await loadPublishing(root);
        if (typeof namespace.loadConnected === "function") namespace.loadConnected(root);
    }

    function openProvider(root, providerId) {
        if (typeof namespace.openDetails === "function") {
            namespace.openDetails(root, providerId);
        }
    }

    function installEvents() {
        if (namespace.publishingEventsBound) return;
        namespace.publishingEventsBound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var refresh = target.closest('[data-action="refresh-publishing"], [data-action="refresh-publishing"] *');
            if (refresh) {
                event.preventDefault();
                loadPublishing(root);
                return;
            }
            var disconnectButton = target.closest("[data-publishing-disconnect]");
            if (disconnectButton) {
                event.preventDefault();
                disconnect(root, disconnectButton.getAttribute("data-publishing-disconnect"),
                    disconnectButton.getAttribute("data-publishing-provider"));
                return;
            }
            var openButton = target.closest("[data-publishing-open-provider]");
            if (openButton) {
                event.preventDefault();
                var providerId = openButton.getAttribute("data-publishing-open-provider");
                var tab = root.querySelector('[data-tab="explore"]');
                if (tab && typeof tab.click === "function") tab.click();
                openProvider(root, providerId);
                return;
            }
            var connectedTab = target.closest('[data-tab="connected"]');
            if (connectedTab) {
                loadPublishing(root);
            }
        });
    }

    function initializePublishing() {
        installEvents();
        Array.from(document.querySelectorAll(".integrations-app[data-integrations-app]")).forEach(function (root) {
            loadPublishing(root);
        });
    }

    var baseRenderDetails = namespace.renderDetails;
    namespace.renderDetails = function (root) {
        if (typeof baseRenderDetails === "function") baseRenderDetails(root);
        injectDetail(root);
    };

    namespace.publishingState = state;
    namespace.loadPublishing = loadPublishing;
    namespace.renderPublishingPanel = renderPanel;
    namespace.loadMastodonAccount = loadMastodonAccount;

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", initializePublishing);
    } else {
        initializePublishing();
    }
    document.addEventListener("htmx:afterSwap", function () {
        Array.from(document.querySelectorAll(".integrations-app[data-integrations-app]")).forEach(function (root) {
            loadPublishing(root);
        });
    });
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
