"use strict";

// #4589 — Discord publishing destination picker. Bot-token connections can
// discover guilds and writable text/announcement channels and persist the
// selected target through the connection control plane. Webhook connections
// stay pinned to the webhook's fixed channel and show that rule explicitly.

(function (namespace) {
    var state = {
        connectionId: "",
        guilds: [],
        channels: [],
        guildId: "",
        channelId: "",
        loading: false,
        saving: false,
        status: "",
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

    function escapeHtml(value) {
        if (typeof namespace.escapeHtml === "function") return namespace.escapeHtml(value);
        return String(value === null || value === undefined ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function resetFor(connectionId) {
        state.connectionId = connectionId || "";
        state.guilds = [];
        state.channels = [];
        state.guildId = "";
        state.channelId = "";
        state.loading = false;
        state.saving = false;
        state.status = "";
        state.error = "";
    }

    function connectionFor(root) {
        if (typeof namespace.getState !== "function") return null;
        var appState = namespace.getState(root);
        var rows = appState && Array.isArray(appState.connectors) ? appState.connectors : [];
        return rows.find(function (row) {
            return row && String(row.provider_slug || "").toLowerCase() === "discord" &&
                String(row.status || "active").toLowerCase() !== "revoked";
        }) || null;
    }

    function discordPath(connectionId, suffix) {
        var path = "";
        if (typeof namespace.connectionActionUrl === "function") {
            path = namespace.connectionActionUrl(connectionId, suffix);
        }
        if (path) return path;
        var botId = (namespace.context && namespace.context.botId) || "";
        if (!botId || !connectionId) return "";
        return "/api/bots/" + encodeURIComponent(botId) +
            "/integration-connections/" + encodeURIComponent(connectionId) + suffix;
    }

    function selectedText(config) {
        var channelId = config && config.channel_id ? String(config.channel_id) : "";
        if (!channelId) return "";
        return tr("integrations-discord-picker-selected", "Selected channel: {channel}", { channel: channelId });
    }

    function optionList(items, selectedId, labelFor) {
        var html = '<option value="">' + escapeHtml(tr("integrations-discord-picker-select-channel", "Select a text or announcement channel to save.")) + '</option>';
        return html + (items || []).map(function (item) {
            var id = String(item && item.id || "");
            return '<option value="' + escapeHtml(id) + '"' + (id === selectedId ? " selected" : "") + '>' +
                escapeHtml(labelFor(item)) + '</option>';
        }).join("");
    }

    function pickerHtml(connection, view) {
        var current = view || state;
        var section = '<section class="integrations-detail-section" data-discord-picker="' +
            escapeHtml(connection && connection.id ? connection.id : "") + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(tr("integrations-discord-picker-title", "Discord channel")) +
            '</h4><span>Discord</span></div>';
        if (!connection) {
            return section + '<p class="integrations-connect-help">' +
                escapeHtml(tr("integrations-discord-picker-connect-first", "Connect a Discord bot token to discover guilds and choose a channel. Webhook connections post to the webhook's fixed channel.")) +
                '</p></section>';
        }
        var config = connection.configuration && typeof connection.configuration === "object"
            ? connection.configuration : {};
        var mode = String(config.auth_mode || "").toLowerCase();
        if (mode === "webhook") {
            return section +
                '<p class="integrations-connect-help" data-i18n="integrations-discord-picker-webhook-fixed">' +
                escapeHtml(tr("integrations-discord-picker-webhook-fixed", "This connection uses a webhook, which posts to the webhook's fixed channel. Rotate the webhook URL to change channels.")) +
                '</p>' +
                (selectedText(config) ? '<p class="integrations-connect-help">' + escapeHtml(selectedText(config)) + '</p>' : "") +
                '</section>';
        }
        var guildOptions = '<option value="">' + escapeHtml(tr("integrations-discord-picker-select-guild", "Select a guild first.")) + '</option>' +
            (current.guilds || []).map(function (guild) {
                var id = String(guild && guild.id || "");
                return '<option value="' + escapeHtml(id) + '"' + (id === current.guildId ? " selected" : "") + '>' +
                    escapeHtml(guild.name || id) + '</option>';
            }).join("");
        var channelOptions = optionList(current.channels || [], current.channelId, function (channel) {
            return "#" + (channel.name || channel.id);
        });
        var status = current.error
            ? '<p class="integrations-inline-error" data-discord-status role="alert">' + escapeHtml(current.error) + '</p>'
            : (current.status ? '<p class="integrations-connect-help" data-discord-status role="status">' + escapeHtml(current.status) + '</p>' : '');
        var selected = selectedText(config);
        return section +
            '<p class="integrations-connect-help">' + escapeHtml(tr("integrations-discord-picker-desc", "Discover guilds and writable channels with the stored bot token, then save the target channel for publishing.")) + '</p>' +
            (selected ? '<p class="integrations-connect-help">' + escapeHtml(selected) + '</p>' : "") +
            '<div class="integrations-run-grid">' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-discord-picker-guild", "Guild")) + '</span>' +
            '<select data-discord-guild="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' + guildOptions + '</select></label>' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-discord-picker-channel", "Channel")) + '</span>' +
            '<select data-discord-channel="' + escapeHtml(connection.id) + '"' + (current.loading || !current.guildId ? " disabled" : "") + '>' + channelOptions + '</select></label>' +
            '</div><div class="integrations-connect-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-discord-load="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-discord-picker-load", "Load guilds")) + '</button>' +
            '<button class="integrations-button" type="button" data-discord-save="' + escapeHtml(connection.id) + '"' +
            (current.saving || current.loading || !current.channelId ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-discord-picker-save", "Save channel")) + '</button>' +
            '</div>' + status + '</section>';
    }

    function injectPicker(root) {
        if (!namespace.getState) return;
        var appState = namespace.getState(root);
        if (!appState || !appState.providerMap) return;
        var provider = appState.providerMap.get(appState.selectedProviderId);
        if (!provider || String(provider.id || "").toLowerCase() !== "discord") return;
        var body = root.querySelector("[data-detail-body]");
        if (!body) return;
        var existing = body.querySelector("[data-discord-picker]");
        if (existing) existing.remove();
        var connection = connectionFor(root);
        var connectionId = connection && connection.id ? String(connection.id) : "";
        if (state.connectionId !== connectionId) resetFor(connectionId);
        body.insertAdjacentHTML("beforeend", pickerHtml(connection));
    }

    function renderPicker(root) {
        if (typeof document === "undefined") return;
        var app = root || document.querySelector(".integrations-app[data-integrations-app]");
        if (app) injectPicker(app);
    }

    async function loadGuilds(root, connectionId) {
        var url = discordPath(connectionId, "/discord/guilds");
        if (!url) {
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-discord-picker-loading", "Loading Discord guilds and channels…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.guilds = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var config = connection && connection.configuration ? connection.configuration : {};
            var selectedGuild = payload.selected && payload.selected.guild_id
                ? String(payload.selected.guild_id) : String(config.guild_id || "");
            var known = state.guilds.some(function (guild) { return String(guild.id) === selectedGuild; });
            if (known) state.guildId = selectedGuild;
            else if (state.guilds.length) state.guildId = String(state.guilds[0].id);
            state.loading = false;
            state.status = state.guilds.length
                ? ""
                : tr("integrations-discord-picker-no-guilds", "No guilds were returned for this bot token.");
            renderPicker(root);
            if (state.guildId) await loadChannels(root, connectionId, state.guildId);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
        }
    }

    async function loadChannels(root, connectionId, guildId) {
        state.guildId = guildId || "";
        state.channels = [];
        state.channelId = "";
        if (!state.guildId) {
            renderPicker(root);
            return;
        }
        var url = discordPath(connectionId, "/discord/guilds/" + encodeURIComponent(state.guildId) + "/channels");
        if (!url) {
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-discord-picker-loading", "Loading Discord guilds and channels…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.channels = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var configured = connection && connection.configuration ? String(connection.configuration.channel_id || "") : "";
            var known = state.channels.some(function (channel) { return String(channel.id) === configured; });
            if (known) state.channelId = configured;
            else if (state.channels.length) state.channelId = String(state.channels[0].id);
            state.loading = false;
            state.status = state.channels.length
                ? ""
                : tr("integrations-discord-picker-no-channels", "No writable text or announcement channels were returned for this guild.");
            renderPicker(root);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
        }
    }

    async function saveChannel(root, connectionId) {
        if (!state.guildId) {
            state.error = tr("integrations-discord-picker-select-guild", "Select a guild first.");
            renderPicker(root);
            return;
        }
        if (!state.channelId) {
            state.error = tr("integrations-discord-picker-select-channel", "Select a text or announcement channel to save.");
            renderPicker(root);
            return;
        }
        var url = discordPath(connectionId, "/discord/channel");
        if (!url) {
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.saving = true;
        state.error = "";
        state.status = tr("integrations-discord-picker-saving", "Saving Discord channel…");
        renderPicker(root);
        try {
            await namespace.fetchJson(url, {
                method: "POST",
                body: { guild_id: state.guildId, channel_id: state.channelId }
            });
            state.saving = false;
            state.status = tr("integrations-discord-picker-saved", "Discord channel saved.");
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.loadPublishing === "function") namespace.loadPublishing(root);
            renderPicker(root);
        } catch (error) {
            state.saving = false;
            state.error = tr("integrations-discord-picker-error", "Discord channel discovery or selection failed.");
            renderPicker(root);
        }
    }

    function bindEvents() {
        if (typeof document === "undefined" || namespace.discordPickerEventsBound) return;
        namespace.discordPickerEventsBound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var load = target.closest("[data-discord-load]");
            if (load) {
                event.preventDefault();
                loadGuilds(root, load.getAttribute("data-discord-load"));
                return;
            }
            var save = target.closest("[data-discord-save]");
            if (save) {
                event.preventDefault();
                saveChannel(root, save.getAttribute("data-discord-save"));
            }
        });
        document.addEventListener("change", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var guild = target.closest("[data-discord-guild]");
            if (guild) {
                loadChannels(root, guild.getAttribute("data-discord-guild"), guild.value);
                return;
            }
            var channel = target.closest("[data-discord-channel]");
            if (channel) {
                state.channelId = channel.value;
                renderPicker(root);
            }
        });
    }

    var baseRenderDetails = namespace.renderDetails;
    namespace.renderDetails = function (root) {
        if (typeof baseRenderDetails === "function") baseRenderDetails(root);
        injectPicker(root);
    };

    namespace.discordPickerState = state;
    namespace.discordConnectionPath = discordPath;
    namespace.discordPickerHtml = pickerHtml;
    namespace.renderDiscordPicker = renderPicker;
    namespace.loadDiscordGuilds = loadGuilds;
    namespace.loadDiscordChannels = loadChannels;
    namespace.saveDiscordChannel = saveChannel;

    bindEvents();
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
