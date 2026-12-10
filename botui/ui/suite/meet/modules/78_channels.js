/* Meet — room grouping, create dialog, topic header and pins (#3148).
 *
 * The server stores every messaging room as one `meet_conversations` row with a
 * `conversation_type` (`channel`, `group`, `direct`), a `description` used as
 * the topic, `is_private` and one `is_pinned` flag per message. There is no
 * separate channel table or room → channel hierarchy yet, so this module only
 * groups what the list route really returns and never invents an endpoint.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    MM.state.pinnedOpen = false;

    var KIND_ORDER = ["channel", "group", "direct"];

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function kindOf(room) {
        var type = room && room.conversation_type ? String(room.conversation_type) : "group";
        return KIND_ORDER.indexOf(type) >= 0 ? type : "group";
    }

    function kindHeading(kind) {
        if (kind === "channel") return t("meet-msg-kind-channels", "Channels");
        if (kind === "direct") return t("meet-msg-kind-direct", "Direct messages");
        return t("meet-msg-kind-groups", "Groups");
    }

    function kindName(kind) {
        if (kind === "channel") return t("meet-msg-kind-channel", "Channel");
        if (kind === "direct") return t("meet-msg-kind-dm", "Direct message");
        return t("meet-msg-kind-group", "Group");
    }

    function roleLabel(role) {
        if (role === "owner") return t("meet-msg-role-owner", "Owner");
        if (role === "moderator" || role === "admin") {
            return t("meet-msg-role-moderator", "Moderator");
        }
        if (role === "member") return t("meet-msg-role-member", "Member");
        return "";
    }

    function myRole() {
        var me = MM.state.me;
        var id = me && (me.user_id || me.id || me.sub);
        if (!id) return "";
        var role = "";
        (MM.state.members || []).forEach(function (member) {
            if (String(member.user_id) === String(id)) role = member.role || "";
        });
        return role;
    }

    /* Sidebar: one heading per kind, then the same rows the flat list used. */
    MM.renderChannelList = function (list) {
        list.innerHTML = "";
        if (!MM.state.rooms.length) {
            var empty = document.createElement("li");
            empty.className = "mm-room-empty";
            empty.textContent = t("meet-msg-empty-rooms", "No rooms yet");
            list.appendChild(empty);
            return;
        }
        var buckets = { channel: [], group: [], direct: [] };
        MM.state.rooms.forEach(function (room) {
            buckets[kindOf(room)].push(room);
        });
        KIND_ORDER.forEach(function (kind) {
            if (!buckets[kind].length) return;
            var heading = document.createElement("li");
            heading.className = "mm-room-group";
            heading.textContent = kindHeading(kind);
            list.appendChild(heading);
            buckets[kind].forEach(function (room) {
                var item = document.createElement("li");
                item.appendChild(MM.roomItem(room));
                list.appendChild(item);
            });
        });
    };

    /* Header: name, topic (`description`), kind, member count, privacy, role. */
    MM.updateChannelHeader = function (room) {
        var title = document.getElementById("mm-room-title");
        var topic = document.getElementById("mm-room-topic");
        var meta = document.getElementById("mm-room-meta");
        if (title) title.textContent = room ? room.name : "";
        if (topic) {
            var text = room && room.description ? String(room.description) : "";
            topic.textContent = text;
            topic.hidden = text === "";
        }
        if (meta) {
            var parts = [];
            if (room) parts.push(kindName(kindOf(room)));
            if (room && room.participant_count > 0) {
                parts.push(room.participant_count + " " + t("meet-msg-members-label", "members"));
            }
            if (room && room.is_private) parts.push(t("meet-msg-private-badge", "private"));
            var role = roleLabel(myRole());
            if (role) parts.push(role);
            meta.textContent = parts.join(" \u00B7 ");
        }
        MM.refreshPins();
    };

    /* Create dialog: name, topic, kind and privacy, all real create fields. */
    function setCreateError(text) {
        var node = document.getElementById("mm-create-error");
        if (node) node.textContent = text || "";
    }

    function ensureCreateDialog() {
        var existing = document.getElementById("mm-create-dialog");
        if (existing) return existing;
        var slot = document.getElementById("mm-create-slot");
        if (!slot) return null;
        slot.innerHTML =
            '<form class="mm-create-dialog" id="mm-create-dialog" hidden ' +
            'data-i18n-aria-label="meet-msg-create-title" aria-label="New channel">' +
            '<h3 data-i18n="meet-msg-create-title">New channel</h3>' +
            '<label class="mm-create-row"><span data-i18n="meet-msg-name">Name</span>' +
            '<input type="text" id="mm-create-name" maxlength="120" required ' +
            'data-i18n-placeholder="meet-msg-room-name" placeholder="Room name" /></label>' +
            '<label class="mm-create-row"><span data-i18n="meet-msg-topic">Topic</span>' +
            '<input type="text" id="mm-create-topic" maxlength="200" ' +
            'data-i18n-placeholder="meet-msg-topic-placeholder" /></label>' +
            '<label class="mm-create-row"><span data-i18n="meet-msg-kind">Kind</span>' +
            '<select id="mm-create-kind">' +
            '<option value="channel" data-i18n="meet-msg-kind-channel">Channel</option>' +
            '<option value="group" data-i18n="meet-msg-kind-group">Group</option>' +
            "</select></label>" +
            '<label class="mm-create-row"><span data-i18n="meet-msg-settings-visibility">Visibility</span>' +
            '<select id="mm-create-visibility">' +
            '<option value="public" data-i18n="meet-msg-settings-visibility-public">Public</option>' +
            '<option value="private" data-i18n="meet-msg-private">Private</option>' +
            "</select></label>" +
            '<label class="mm-create-row"><span data-i18n="meet-msg-join-policy">Join policy</span>' +
            '<select id="mm-create-join">' +
            '<option value="open" data-i18n="meet-msg-join-open">Open</option>' +
            '<option value="request" data-i18n="meet-msg-join-request">Request to join</option>' +
            '<option value="invite" data-i18n="meet-msg-join-invite">Invite only</option>' +
            "</select></label>" +
            '<p class="mm-create-hint" data-i18n="meet-msg-private-hint">' +
            "Only invited members can see a private room</p>" +
            '<div class="mm-create-actions">' +
            '<button type="button" class="mm-btn-link" id="mm-create-cancel" ' +
            'data-i18n="meet-msg-cancel">Cancel</button>' +
            '<button type="submit" class="mm-btn" data-i18n="meet-msg-create">Create</button>' +
            "</div>" +
            '<p class="mm-create-error" id="mm-create-error" role="status" aria-live="polite"></p>' +
            "</form>";
        var dialog = document.getElementById("mm-create-dialog");
        if (!dialog) return null;
        dialog.addEventListener("submit", submitCreate);
        dialog.addEventListener("keydown", function (event) {
            if (event.key === "Escape") MM.closeCreateDialog();
        });
        var cancel = document.getElementById("mm-create-cancel");
        if (cancel) cancel.addEventListener("click", MM.closeCreateDialog);
        if (window.__gbI18nShared && window.__gbI18nShared.translatePage) {
            window.__gbI18nShared.translatePage(dialog);
        }
        return dialog;
    }

    MM.openCreateDialog = function () {
        var dialog = ensureCreateDialog();
        if (!dialog) return;
        var name = document.getElementById("mm-create-name");
        var topic = document.getElementById("mm-create-topic");
        var kind = document.getElementById("mm-create-kind");
        var visibility = document.getElementById("mm-create-visibility");
        var join = document.getElementById("mm-create-join");
        if (name) name.value = "";
        if (topic) topic.value = "";
        if (kind) kind.value = "channel";
        if (visibility) visibility.value = "public";
        if (join) join.value = "open";
        setCreateError("");
        dialog.hidden = false;
        if (name) name.focus();
    };

    MM.closeCreateDialog = function () {
        var dialog = document.getElementById("mm-create-dialog");
        if (dialog) dialog.hidden = true;
        setCreateError("");
    };

    function submitCreate(event) {
        event.preventDefault();
        var nameInput = document.getElementById("mm-create-name");
        var topicInput = document.getElementById("mm-create-topic");
        var kindInput = document.getElementById("mm-create-kind");
        var visibilityInput = document.getElementById("mm-create-visibility");
        var joinInput = document.getElementById("mm-create-join");
        var name = nameInput ? nameInput.value.trim() : "";
        if (!name) {
            setCreateError(t("meet-error-empty-name", "Give the room a name"));
            if (nameInput) nameInput.focus();
            return;
        }
        var topic = topicInput ? topicInput.value.trim() : "";
        var visibility = visibilityInput && visibilityInput.value ? visibilityInput.value : "public";
        var joinPolicy = joinInput && joinInput.value ? joinInput.value : "open";
        var payload = {
            name: name,
            description: topic ? topic : null,
            conversation_type: kindInput && kindInput.value ? kindInput.value : "channel",
            visibility: visibility,
            join_policy: joinPolicy,
            is_private: visibility === "private",
            participants: []
        };
        setCreateError("");
        MM.api("/create", { method: "POST", body: JSON.stringify(payload) })
            .then(function (room) {
                MM.closeCreateDialog();
                if (!room || !room.id) return;
                MM.state.rooms.unshift(room);
                MM.renderRooms();
                MM.selectRoom(room.id);
            })
            .catch(function (error) {
                setCreateError(MM.errorText(error));
            });
    }

    /* Pins: the pin route exists per message; the list is read from the loaded
       channel page because no server-side pin listing route exists yet. */
    function pinnedMessages() {
        return (MM.state.messages || []).filter(function (message) {
            return message.is_pinned && !message.is_deleted;
        });
    }

    MM.pinnedChip = function (message) {
        if (!message || !message.is_pinned || message.is_deleted) return null;
        var chip = document.createElement("span");
        chip.className = "mm-pinned-chip";
        chip.textContent = t("meet-msg-pinned", "Pinned");
        return chip;
    };

    MM.jumpToMessage = function (messageId) {
        var node = document.querySelector('[data-message-id="' + messageId + '"]');
        if (!node) return;
        node.classList.add("is-highlighted");
        if (typeof node.scrollIntoView === "function") {
            node.scrollIntoView({ block: "center", behavior: "smooth" });
        }
        window.setTimeout(function () {
            node.classList.remove("is-highlighted");
        }, 2400);
    };

    MM.renderPins = function () {
        var panel = document.getElementById("mm-pins-panel");
        if (!panel) return;
        var pins = pinnedMessages();
        panel.innerHTML = "";
        var head = document.createElement("div");
        head.className = "mm-pins-head";
        var title = document.createElement("strong");
        title.textContent = t("meet-msg-pinned", "Pinned");
        head.appendChild(title);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "mm-icon-btn";
        close.textContent = "\u00D7";
        close.setAttribute("aria-label", t("meet-msg-close", "Close"));
        close.addEventListener("click", MM.closePins);
        head.appendChild(close);
        panel.appendChild(head);
        if (!pins.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = t("meet-msg-no-pins", "No pinned messages");
            panel.appendChild(empty);
            return;
        }
        var list = document.createElement("ol");
        list.className = "mm-pins-list";
        pins.forEach(function (message) {
            var item = document.createElement("li");
            item.className = "mm-pin";
            var author = document.createElement("span");
            author.className = "mm-pin-author";
            author.textContent = message.sender_name || "";
            var body = document.createElement("span");
            body.className = "mm-pin-body";
            body.textContent = String(message.content || "").slice(0, 180);
            item.appendChild(author);
            item.appendChild(body);
            item.addEventListener("click", function () {
                MM.jumpToMessage(message.id);
            });
            list.appendChild(item);
        });
        panel.appendChild(list);
    };

    MM.refreshPins = function () {
        var button = document.getElementById("mm-pins-btn");
        var count = document.getElementById("mm-pins-count");
        var total = pinnedMessages().length;
        if (button) button.hidden = total === 0;
        if (count) {
            count.textContent = String(total);
            count.hidden = total === 0;
        }
        var panel = document.getElementById("mm-pins-panel");
        if (panel && !panel.hidden) MM.renderPins();
    };

    MM.togglePins = function () {
        var panel = document.getElementById("mm-pins-panel");
        if (!panel) return;
        if (!panel.hidden) {
            MM.closePins();
            return;
        }
        panel.hidden = false;
        MM.state.pinnedOpen = true;
        MM.renderPins();
    };

    MM.closePins = function () {
        var panel = document.getElementById("mm-pins-panel");
        if (panel) panel.hidden = true;
        MM.state.pinnedOpen = false;
    };

    MM.pinAction = function (message) {
        if (!message || message.is_pinned || message.is_deleted) return null;
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-btn-link";
        button.textContent = t("meet-msg-pin", "Pin");
        button.addEventListener("click", function () {
            MM.api("/" + MM.state.roomId + "/messages/" + message.id + "/pin", {
                method: "POST",
                body: "{}"
            })
                .then(function () {
                    MM.setStatus(t("meet-msg-pin-done", "Message pinned"));
                    return MM.loadMessages();
                })
                .catch(function (error) {
                    MM.setStatus(MM.errorText(error));
                });
        });
        return button;
    };

    function bindHeader() {
        if (MM.state.pinsBound) return;
        var pins = document.getElementById("mm-pins-btn");
        if (!pins) return;
        pins.addEventListener("click", MM.togglePins);
        MM.state.pinsBound = true;
    }

    var baseMount = MM.mount;
    MM.mount = function () {
        baseMount.apply(MM, arguments);
        bindHeader();
    };

    var baseLoadMessages = MM.loadMessages;
    if (typeof baseLoadMessages === "function") {
        MM.loadMessages = function () {
            return baseLoadMessages.apply(MM, arguments).then(function (result) {
                MM.refreshPins();
                return result;
            });
        };
    }
})();
