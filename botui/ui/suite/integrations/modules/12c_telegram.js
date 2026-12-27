"use strict";

// #4582 — Telegram publishing destination picker. Bot-token connections can
// discover channels/groups where the bot can post and persist the selected
// target through the connection control plane. A manual @channel / numeric
// chat id fallback covers bots with an active webhook.

(function (namespace) {
    var state = {
        connectionId: "",
        chats: [],
        chatId: "",
        manual: "",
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
        state.chats = [];
        state.chatId = "";
        state.manual = "";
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
            return row && String(row.provider_slug || "").toLowerCase() === "telegram" &&
                String(row.status || "active").toLowerCase() !== "revoked";
        }) || null;
    }

    function telegramPath(connectionId, suffix) {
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

    function configuredChat(config) {
        if (!config) return "";
        return String(config.chat_id || config.channel_id || "");
    }

    function selectedText(config) {
        var chatId = configuredChat(config);
        if (!chatId) return "";
        return tr("integrations-telegram-picker-selected", "Selected chat: {chat}", { chat: chatId });
    }

    function chatLabel(chat) {
        var title = chat && chat.title
            ? String(chat.title)
            : (chat && chat.username ? "@" + chat.username : String(chat && chat.id || ""));
        var id = chat && chat.id ? " (" + chat.id + ")" : "";
        return title + id;
    }

    function pickerHtml(connection, view) {
        var current = view || state;
        var section = '<section class="integrations-detail-section" data-telegram-picker="' +
            escapeHtml(connection && connection.id ? connection.id : "") + '">' +
            '<div class="integrations-detail-section-head"><h4>' +
            escapeHtml(tr("integrations-telegram-picker-title", "Telegram channel")) +
            '</h4><span>Telegram</span></div>';
        if (!connection) {
            return section + '<p class="integrations-connect-help">' +
                escapeHtml(tr("integrations-telegram-picker-connect-first", "Connect a Telegram bot token to discover channels and groups where the bot can post.")) +
                '</p></section>';
        }
        var config = connection.configuration && typeof connection.configuration === "object"
            ? connection.configuration : {};
        var chatOptions = '<option value="">' +
            escapeHtml(tr("integrations-telegram-picker-select-chat", "Select a channel or group to save.")) + '</option>' +
            (current.chats || []).map(function (chat) {
                var id = String(chat && chat.id || "");
                return '<option value="' + escapeHtml(id) + '"' + (id === current.chatId ? " selected" : "") + '>' +
                    escapeHtml(chatLabel(chat)) + '</option>';
            }).join("");
        var status = current.error
            ? '<p class="integrations-inline-error" data-telegram-status role="alert">' + escapeHtml(current.error) + '</p>'
            : (current.status ? '<p class="integrations-connect-help" data-telegram-status role="status">' + escapeHtml(current.status) + '</p>' : '');
        var selected = selectedText(config);
        return section +
            '<p class="integrations-connect-help">' + escapeHtml(tr("integrations-telegram-picker-desc", "Discover channels and groups with the stored bot token, then save the target chat for publishing.")) + '</p>' +
            (selected ? '<p class="integrations-connect-help">' + escapeHtml(selected) + '</p>' : "") +
            '<div class="integrations-run-grid">' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-telegram-picker-chat", "Channel or group")) + '</span>' +
            '<select data-telegram-chat="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' + chatOptions + '</select></label>' +
            '<label class="integrations-run-field"><span>' + escapeHtml(tr("integrations-telegram-picker-chat-id", "Chat ID or @channel")) + '</span>' +
            '<input type="text" data-telegram-chat-input="' + escapeHtml(connection.id) + '" value="' + escapeHtml(current.manual || "") + '" placeholder="' + escapeHtml(tr("integrations-telegram-picker-chat-id", "Chat ID or @channel")) + '"' + (current.loading ? " disabled" : "") + '></label>' +
            '</div><div class="integrations-connect-actions">' +
            '<button class="integrations-button integrations-button-subtle" type="button" data-telegram-load="' + escapeHtml(connection.id) + '"' + (current.loading ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-telegram-picker-load", "Load chats")) + '</button>' +
            '<button class="integrations-button" type="button" data-telegram-save="' + escapeHtml(connection.id) + '"' +
            (current.saving || current.loading ? " disabled" : "") + '>' +
            escapeHtml(tr("integrations-telegram-picker-save", "Save chat")) + '</button>' +
            '</div>' + status + '</section>';
    }

    function injectPicker(root) {
        if (!namespace.getState) return;
        var appState = namespace.getState(root);
        if (!appState || !appState.providerMap) return;
        var provider = appState.providerMap.get(appState.selectedProviderId);
        if (!provider || String(provider.id || "").toLowerCase() !== "telegram") return;
        var body = root.querySelector("[data-detail-body]");
        if (!body) return;
        var existing = body.querySelector("[data-telegram-picker]");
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

    async function loadChats(root, connectionId) {
        var url = telegramPath(connectionId, "/telegram/chats");
        if (!url) {
            state.error = tr("integrations-telegram-picker-error", "Telegram chat discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.loading = true;
        state.error = "";
        state.status = tr("integrations-telegram-picker-loading", "Loading Telegram chats…");
        renderPicker(root);
        try {
            var payload = await namespace.fetchJson(url);
            state.chats = Array.isArray(payload.items) ? payload.items : [];
            var connection = connectionFor(root);
            var selected = payload.selected && payload.selected.chat_id
                ? String(payload.selected.chat_id)
                : configuredChat(connection && connection.configuration);
            var known = state.chats.some(function (chat) { return String(chat.id) === selected; });
            if (known) state.chatId = selected;
            else if (state.chats.length) state.chatId = String(state.chats[0].id);
            state.loading = false;
            state.status = state.chats.length
                ? ""
                : tr("integrations-telegram-picker-no-chats", "No eligible channels or groups were returned for this bot token. Enter a chat ID or @channel manually.");
            renderPicker(root);
        } catch (error) {
            state.loading = false;
            state.error = tr("integrations-telegram-picker-error", "Telegram chat discovery or selection failed.");
            renderPicker(root);
        }
    }

    async function saveChat(root, connectionId) {
        var chatId = String(state.manual || state.chatId || "").trim();
        if (!chatId) {
            state.error = tr("integrations-telegram-picker-select-chat", "Select a channel or group to save.");
            renderPicker(root);
            return;
        }
        var url = telegramPath(connectionId, "/telegram/chat");
        if (!url) {
            state.error = tr("integrations-telegram-picker-error", "Telegram chat discovery or selection failed.");
            renderPicker(root);
            return;
        }
        state.saving = true;
        state.error = "";
        state.status = tr("integrations-telegram-picker-saving", "Saving Telegram chat…");
        renderPicker(root);
        try {
            await namespace.fetchJson(url, { method: "POST", body: { chat_id: chatId } });
            state.saving = false;
            state.manual = "";
            state.status = tr("integrations-telegram-picker-saved", "Telegram chat saved.");
            if (typeof namespace.loadConnected === "function") await namespace.loadConnected(root);
            if (typeof namespace.loadPublishing === "function") namespace.loadPublishing(root);
            renderPicker(root);
        } catch (error) {
            state.saving = false;
            state.error = tr("integrations-telegram-picker-error", "Telegram chat discovery or selection failed.");
            renderPicker(root);
        }
    }

    function bindEvents() {
        if (typeof document === "undefined" || namespace.telegramPickerEventsBound) return;
        namespace.telegramPickerEventsBound = true;
        document.addEventListener("click", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var load = target.closest("[data-telegram-load]");
            if (load) {
                event.preventDefault();
                loadChats(root, load.getAttribute("data-telegram-load"));
                return;
            }
            var save = target.closest("[data-telegram-save]");
            if (save) {
                event.preventDefault();
                saveChat(root, save.getAttribute("data-telegram-save"));
            }
        });
        document.addEventListener("change", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var select = target.closest("[data-telegram-chat]");
            if (select) {
                state.chatId = select.value;
                state.manual = "";
                renderPicker(root);
            }
        });
        document.addEventListener("input", function (event) {
            var target = event.target;
            if (!target || typeof target.closest !== "function") return;
            var root = target.closest(".integrations-app[data-integrations-app]");
            if (!root) return;
            var input = target.closest("[data-telegram-chat-input]");
            if (input) {
                state.manual = String(input.value || "").trim();
            }
        });
    }

    var baseRenderDetails = namespace.renderDetails;
    namespace.renderDetails = function (root) {
        if (typeof baseRenderDetails === "function") baseRenderDetails(root);
        injectPicker(root);
    };

    namespace.telegramPickerState = state;
    namespace.telegramConnectionPath = telegramPath;
    namespace.telegramPickerHtml = pickerHtml;
    namespace.renderTelegramPicker = renderPicker;
    namespace.loadTelegramChats = loadChats;
    namespace.saveTelegramChat = saveChat;

    bindEvents();
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
