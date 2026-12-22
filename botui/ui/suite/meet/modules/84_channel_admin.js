/* Meet — channels inside rooms (#3148).
 *
 * The room is still the persistent space; this module adds its channel strip,
 * channel-scoped message/read calls, channel pin lookup and the channel admin
 * panel (create, rename, topic, posting policy, private membership, reorder,
 * archive). Every control is re-checked by the server role matrix.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    MM.state.channels = MM.state.channels || [];
    MM.state.channelId = MM.state.channelId || null;

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function esc(value) {
        return MM.escape(value);
    }

    function room() {
        return MM.roomById(MM.state.roomId);
    }

    function currentChannel() {
        var found = null;
        (MM.state.channels || []).forEach(function (channel) {
            if (String(channel.id) === String(MM.state.channelId)) found = channel;
        });
        return found;
    }

    function canManage() {
        var role = MM.myRole ? MM.myRole(room()) : "";
        return role === "owner" || role === "moderator";
    }

    function channelApi(path, options) {
        return MM.api("/" + MM.state.roomId + "/channels" + path, options);
    }

    function loadChannels(includeArchived) {
        if (!MM.state.roomId) {
            MM.state.channels = [];
            return Promise.resolve([]);
        }
        var active = MM.composerKey();
        var suffix = includeArchived || canManage() ? "?include_archived=true" : "";
        return channelApi(suffix)
            .then(function (channels) {
                if (active !== MM.composerKey()) return [];
                MM.state.channels = Array.isArray(channels) ? channels : [];
                MM.renderRooms();
                renderChannelAdmin();
                return MM.state.channels;
            })
            .catch(function (error) {
                if (active !== MM.composerKey()) return [];
                MM.state.channels = [];
                MM.setStatus(MM.errorText(error));
                return [];
            });
    }

    function channelRow(channel) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-room mm-channel" +
            (String(channel.id) === String(MM.state.channelId) ? " is-active" : "");
        button.dataset.channelId = channel.id;
        var name = document.createElement("span");
        name.className = "mm-room-name";
        name.textContent = "# " + channel.name + (channel.archived_at ? " \u00B7 archived" : "");
        button.appendChild(name);
        if (channel.is_private) {
            var lock = document.createElement("span");
            lock.className = "mm-room-lock";
            lock.textContent = "\u{1F512}";
            lock.setAttribute("aria-hidden", "true");
            button.appendChild(lock);
        }
        if (channel.unread_count > 0) {
            var badge = document.createElement("span");
            badge.className = "mm-badge";
            badge.textContent = String(channel.unread_count);
            button.appendChild(badge);
        }
        button.addEventListener("click", function () {
            selectChannel(channel.id);
        });
        return button;
    }

    var baseRenderChannelList = MM.renderChannelList;
    MM.renderChannelList = function (list) {
        if (typeof baseRenderChannelList === "function") {
            baseRenderChannelList.call(MM, list);
        }
        for (var i = 0; i < list.children.length; i += 1) {
            var item = list.children[i];
            var roomButton = item.querySelector ? item.querySelector("[data-room-id]") : null;
            if (!roomButton || String(roomButton.dataset.roomId) !== String(MM.state.roomId)) continue;
            var nested = document.createElement("ul");
            nested.className = "mm-channel-list";
            (MM.state.channels || []).forEach(function (channel) {
                var row = document.createElement("li");
                row.appendChild(channelRow(channel));
                nested.appendChild(row);
            });
            if (canManage()) {
                var add = document.createElement("li");
                var button = document.createElement("button");
                button.type = "button";
                button.className = "mm-btn-link mm-channel-add";
                button.textContent = "+ " + t("meet-msg-new-channel", "New channel");
                button.addEventListener("click", function () {
                    MM.openSettings();
                    var target = document.getElementById("mm-channel-name");
                    if (target) target.focus();
                });
                add.appendChild(button);
                nested.appendChild(add);
            }
            item.appendChild(nested);
        }
    };

    function updateHeader(channel) {
        if (!channel) return;
        var title = document.getElementById("mm-room-title");
        var topic = document.getElementById("mm-room-topic");
        var meta = document.getElementById("mm-room-meta");
        if (title) title.textContent = "# " + channel.name;
        if (topic) {
            topic.textContent = channel.topic || "";
            topic.hidden = !channel.topic;
        }
        if (meta) {
            var parts = [];
            parts.push(channel.posting_policy === "moderator"
                ? t("meet-msg-moderators-only", "Moderators only")
                : t("meet-msg-everyone-can-post", "Everyone can post"));
            if (channel.member_count > 0) {
                parts.push(channel.member_count + " " + t("meet-msg-members-label", "members"));
            }
            if (channel.is_private) parts.push(t("meet-msg-private", "Private"));
            if (channel.archived_at) parts.push(t("meet-msg-archived", "Archived"));
            meta.textContent = parts.join(" \u00B7 ");
        }
    }

    function selectChannel(channelId) {
        if (channelId !== MM.state.channelId) {
            MM.saveComposerDrafts();
            MM.clearStagedFiles();
            MM.closeThread();
            MM.state.channelId = channelId;
            MM.restoreComposerDraft(MM.state.roomId);
            MM.state.messages = [];
            MM.renderMessages();
        }
        MM.renderRooms();
        updateHeader(currentChannel());
        var chain = Promise.resolve();
        if (typeof MM.loadMessages === "function") chain = chain.then(MM.loadMessages);
        if (typeof MM.markRead === "function") chain = chain.then(MM.markRead);
        if (typeof MM.refreshPins === "function") chain = chain.then(MM.refreshPins);
        return chain.catch(function (error) {
            MM.setStatus(MM.errorText(error));
        });
    }

    var baseSelectRoom = MM.selectRoom;
    MM.selectRoom = function (roomId) {
        MM.state.channels = [];
        var result = baseSelectRoom.apply(MM, arguments);
        var active = MM.composerKey();
        return Promise.resolve(result)
            .then(function () { return active === MM.composerKey() ? loadChannels(false) : []; })
            .then(function (channels) {
                if (active !== MM.composerKey()) return;
                var chosen = null;
                channels.forEach(function (channel) {
                    if (channel.is_default) chosen = channel;
                });
                if (!chosen && channels.length) chosen = channels[0];
                if (chosen) return selectChannel(chosen.id);
            });
    };

    var channelRequest = 0;
    var baseLoadMessages = MM.loadMessages;
    MM.loadMessages = function () {
        if (!MM.state.channelId) return baseLoadMessages.apply(MM, arguments);
        var active = MM.composerKey(), request = ++channelRequest;
        return MM.api("/" + MM.state.roomId + "/messages?channel_id=" +
            encodeURIComponent(MM.state.channelId))
            .then(function (messages) {
                if (active !== MM.composerKey() || request !== channelRequest) return;
                MM.state.messages = Array.isArray(messages) ? messages : [];
                if (typeof MM.renderMessages === "function") MM.renderMessages();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
                throw error;
            });
    };

    var baseMarkRead = MM.markRead;
    MM.markRead = function () {
        if (!MM.state.channelId) return baseMarkRead.apply(MM, arguments);
        var active = MM.composerKey();
        return MM.api("/" + MM.state.roomId + "/channels/" +
            encodeURIComponent(MM.state.channelId) + "/read", { method: "POST", body: "{}" })
            .then(function () {
                (MM.state.channels || []).forEach(function (channel) {
                    if (active === MM.composerKey() && String(channel.id) === String(MM.state.channelId)) channel.unread_count = 0;
                });
                MM.renderRooms();
                return null;
            });
    };

    function channelAdminShell() {
        var html = '<div id="mm-channel-sections" class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + esc(t("meet-msg-channels", "Channels")) + "</strong>";
        if (!canManage()) {
            return html + '<p class="mm-hint">' +
                esc(t("meet-msg-channels-readonly", "Only the owner or a moderator can manage channels.")) +
                "</p></div>";
        }
        html +=
            '<form id="mm-channel-create" class="mm-settings-form">' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-name", "Name")) +
            '<input type="text" id="mm-channel-name" maxlength="120" /></label>' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-topic", "Topic")) +
            '<input type="text" id="mm-channel-topic" maxlength="300" /></label>' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-posting-policy", "Posting policy")) +
            '<select id="mm-channel-policy"><option value="everyone">' +
            esc(t("meet-msg-everyone", "Everyone")) + '</option><option value="moderator">' +
            esc(t("meet-msg-moderators", "Moderators only")) + "</option></select></label>" +
            '<label class="mm-settings-label"><input type="checkbox" id="mm-channel-private" /> ' +
            esc(t("meet-msg-private", "Private")) + "</label>" +
            '<button type="submit" class="mm-btn">' + esc(t("meet-msg-create", "Create")) + "</button>" +
            "</form>" +
            '<p class="mm-settings-status" id="mm-channel-status" role="status" aria-live="polite"></p>' +
            '<ul class="mm-member-list" id="mm-channel-admin-list"></ul>' +
            "</div>";
        return html;
    }

    function renderChannelAdmin() {
        var list = document.getElementById("mm-channel-admin-list");
        if (!list) return;
        list.innerHTML = "";
        (MM.state.channels || []).forEach(function (channel) {
            var item = document.createElement("li");
            item.className = "mm-member-row";
            item.dataset.channelId = channel.id;
            var main = document.createElement("div");
            main.className = "mm-member-main";
            main.appendChild(document.createElement("strong")).textContent = "# " + channel.name;
            var detail = document.createElement("span");
            detail.className = "mm-member-joined";
            detail.textContent = (channel.is_private ? "private \u00B7 " : "") +
                channel.posting_policy + (channel.archived_at ? " \u00B7 archived" : "") +
                (channel.is_default ? " \u00B7 default" : "");
            main.appendChild(detail);
            item.appendChild(main);

            var rename = document.createElement("button");
            rename.type = "button";
            rename.className = "mm-btn-link";
            rename.textContent = t("meet-msg-rename", "Rename");
            rename.addEventListener("click", function () {
                var asked = (window.GBModal && typeof window.GBModal.prompt === "function")
                    ? window.GBModal.prompt(t("meet-msg-rename", "Rename"), channel.name)
                    : Promise.resolve(null);
                asked.then(function (name) {
                    if (!name) return;
                    return channelApi("/" + channel.id, {
                        method: "POST",
                        body: JSON.stringify({ name: name })
                    })
                        .then(function () { return loadChannels(true); })
                        .catch(function (error) {
                            setStatus(MM.errorText(error));
                        });
                });
            });
            item.appendChild(rename);

            var policy = document.createElement("select");
            policy.className = "mm-member-role";
            ["everyone", "moderator"].forEach(function (value) {
                var option = document.createElement("option");
                option.value = value;
                option.textContent = value;
                if (channel.posting_policy === value) option.selected = true;
                policy.appendChild(option);
            });
            policy.addEventListener("change", function () {
                channelApi("/" + channel.id, {
                    method: "POST",
                    body: JSON.stringify({ posting_policy: policy.value })
                })
                    .then(function () { return loadChannels(true); })
                    .catch(function (error) { setStatus(MM.errorText(error)); });
            });
            item.appendChild(policy);

            ["up", "down"].forEach(function (direction) {
                var move = document.createElement("button");
                move.type = "button";
                move.className = "mm-btn-link";
                move.textContent = direction === "up" ? "\u2191" : "\u2193";
                move.addEventListener("click", function () {
                    var ids = (MM.state.channels || []).map(function (c) { return c.id; });
                    var index = ids.indexOf(channel.id);
                    var target = direction === "up" ? index - 1 : index + 1;
                    if (index < 0 || target < 0 || target >= ids.length) return;
                    ids[index] = ids[target];
                    ids[target] = channel.id;
                    channelApi("/reorder", {
                        method: "POST",
                        body: JSON.stringify({ channel_ids: ids })
                    })
                        .then(function () { return loadChannels(true); })
                        .catch(function (error) { setStatus(MM.errorText(error)); });
                });
                item.appendChild(move);
            });

            if (channel.is_private) {
                var addMember = document.createElement("button");
                addMember.type = "button";
                addMember.className = "mm-btn-link";
                addMember.textContent = t("meet-msg-add-member", "Add member");
                addMember.addEventListener("click", function () {
                    var asked = (window.GBModal && typeof window.GBModal.prompt === "function")
                        ? window.GBModal.prompt(t("meet-msg-user-id-or-email", "User id or email"))
                        : Promise.resolve(null);
                    asked.then(function (input) {
                        if (!input) return;
                        var body = { role: "member" };
                        if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(input)) {
                            body.user_id = input;
                        } else {
                            body.email = input;
                        }
                        return channelApi("/" + channel.id + "/members", {
                            method: "POST",
                            body: JSON.stringify(body)
                        })
                            .then(function () { return loadChannels(true); })
                            .catch(function (error) { setStatus(MM.errorText(error)); });
                    });
                });
                item.appendChild(addMember);
            }

            if (!channel.is_default) {
                var archive = document.createElement("button");
                archive.type = "button";
                archive.className = "mm-btn-link";
                archive.textContent = channel.archived_at
                    ? t("meet-msg-unarchive", "Unarchive")
                    : t("meet-msg-archive", "Archive");
                archive.addEventListener("click", function () {
                    channelApi("/" + channel.id + "/archive", {
                        method: "POST",
                        body: JSON.stringify({ archived: !channel.archived_at })
                    })
                        .then(function () { return loadChannels(true); })
                        .catch(function (error) { setStatus(MM.errorText(error)); });
                });
                item.appendChild(archive);
            }
            list.appendChild(item);
        });
    }

    function setStatus(text) {
        var node = document.getElementById("mm-channel-status");
        if (node) node.textContent = text || "";
    }

    function bindChannelAdmin(panel) {
        var form = document.getElementById("mm-channel-create");
        if (!form || form.dataset.bound === "1") return;
        form.dataset.bound = "1";
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            var name = (document.getElementById("mm-channel-name") || {}).value || "";
            var topic = (document.getElementById("mm-channel-topic") || {}).value || "";
            var policy = (document.getElementById("mm-channel-policy") || {}).value || "everyone";
            var priv = document.getElementById("mm-channel-private");
            channelApi("", {
                method: "POST",
                body: JSON.stringify({
                    name: name.trim(),
                    topic: topic.trim() || null,
                    posting_policy: policy,
                    is_private: !!(priv && priv.checked)
                })
            })
                .then(function (channel) {
                    setStatus(t("meet-msg-channel-created", "Channel created"));
                    return loadChannels(true).then(function () {
                        if (channel && channel.id) selectChannel(channel.id);
                    });
                })
                .catch(function (error) { setStatus(MM.errorText(error)); });
        });
    }

    var baseOpenSettings = MM.openSettings;
    MM.openSettings = function () {
        var result = baseOpenSettings.apply(MM, arguments);
        var panel = document.getElementById("mm-settings-panel");
        if (!panel || panel.hidden || !MM.state.roomId) return result;
        var old = document.getElementById("mm-channel-sections");
        if (old) old.remove();
        panel.insertAdjacentHTML("beforeend", channelAdminShell());
        renderChannelAdmin();
        bindChannelAdmin(panel);
        return result;
    };

    // Initial channel list when the page opens with a room already selected.
    var baseLoadRooms = MM.loadRooms;
    MM.loadRooms = function () {
        return baseLoadRooms.apply(MM, arguments).then(function () {
            if (MM.state.roomId) return loadChannels(false);
        });
    };
})();
