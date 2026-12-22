(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    function shell() {
        return (
            '<section class="mm-app" id="meet-messaging" data-gb-app="meet-messaging">' +
            '<aside class="mm-rooms" aria-label="' + MM.escape(MM.t("meet-msg-title", "Messages")) + '">' +
            '<div class="mm-rooms-head">' +
            '<h2 data-i18n="meet-msg-title">Messages</h2>' +
            '<button type="button" class="mm-icon-btn" id="mm-discover-btn" ' +
            'data-i18n-title="meet-msg-discover-rooms" data-i18n-aria-label="meet-msg-discover-rooms">' +
            '<span aria-hidden="true">&#128269;</span></button>' +
            '<button type="button" class="mm-icon-btn" id="mm-new-room" ' +
            'data-i18n-title="meet-msg-new-room" data-i18n-aria-label="meet-msg-new-room">+</button>' +
            '<button type="button" class="mm-btn-link" id="mm-discover-rooms" ' +
            'data-i18n="meet-msg-discover-rooms">Discover</button>' +
            "</div>" +
            '<div class="mm-create-slot" id="mm-create-slot"></div>' +
            '<div class="mm-discover-slot" id="mm-discover-slot"></div>' +
            '<ul class="mm-room-list" id="mm-room-list"></ul>' +
            '<button type="button" class="mm-mentions" id="mm-mentions-btn">' +
            '<span aria-hidden="true">&#128276;</span> ' +
            '<span data-i18n="meet-msg-notifications">Notifications</span> ' +
            '<span class="mm-badge" id="mm-mentions-count" hidden>0</span>' +
            "</button>" +
            "</aside>" +
            '<div class="mm-main">' +
            '<header class="mm-head">' +
            '<div class="mm-head-titles">' +
            '<h3 id="mm-room-title"></h3>' +
            '<p class="mm-room-topic" id="mm-room-topic" hidden></p>' +
            "</div>" +
            '<span class="mm-room-meta" id="mm-room-meta"></span>' +
            '<button type="button" class="mm-btn-link" id="mm-members-btn" ' +
            'data-i18n-title="meet-msg-members" data-i18n-aria-label="meet-msg-members" ' +
            'aria-label="Members">' +
            '<span aria-hidden="true">&#128101;</span> ' +
            '<span class="mm-badge" id="mm-members-count" hidden>0</span></button>' +
            '<button type="button" class="mm-btn-link" id="mm-settings-btn" ' +
            'data-i18n-title="meet-msg-settings" data-i18n-aria-label="meet-msg-settings" ' +
            'aria-label="Settings">' +
            '<span aria-hidden="true">&#9881;</span></button>' +
            '<button type="button" class="mm-btn-link mm-pins-toggle" id="mm-pins-btn" hidden>' +
            '<span data-i18n="meet-msg-pinned">Pinned</span> ' +
            '<span class="mm-badge" id="mm-pins-count" hidden>0</span>' +
            "</button>" +
            '<label class="mm-pref"><span data-i18n="meet-msg-notif-pref">Notify</span>' +
            '<select id="mm-notification-pref">' +
            '<option value="all" data-i18n="meet-msg-notif-all">All messages</option>' +
            '<option value="mentions" data-i18n="meet-msg-notif-mentions">Mentions only</option>' +
            '<option value="muted" data-i18n="meet-msg-notif-muted">Muted</option>' +
            "</select></label>" +
            '<input type="search" id="mm-search" data-i18n-placeholder="meet-msg-search" ' +
            'data-i18n-aria-label="meet-msg-search" placeholder="Search messages" />' +
            '<button type="button" class="mm-icon-btn" id="mm-close-search" ' +
            'data-i18n-title="meet-msg-close" data-i18n-aria-label="meet-msg-close" hidden>' +
            '<span aria-hidden="true">&times;</span></button>' +
            "</header>" +
            '<div class="mm-search-results" id="mm-search-results" hidden></div>' +
            '<div class="mm-pins-panel" id="mm-pins-panel" hidden></div>' +
            '<div class="mm-members-panel" id="mm-members-panel" hidden></div>' +
            '<div class="mm-settings-panel" id="mm-settings-panel" hidden></div>' +
            '<div class="mm-members" id="mm-members" role="list" ' +
            'data-i18n-aria-label="meet-msg-members"></div>' +
            '<ol class="mm-messages" id="mm-messages" aria-live="polite"></ol>' +
            '<p class="mm-status" id="mm-status" role="status" aria-live="polite"></p>' +
            '<form class="mm-composer" id="mm-composer">' +
            '<textarea id="mm-input" rows="2" data-i18n-placeholder="meet-msg-placeholder" ' +
            'data-i18n-aria-label="meet-msg-placeholder" placeholder="Write a message"></textarea>' +
            '<div class="mm-composer-actions">' +
            '<input type="file" id="mm-file" multiple hidden />' +
            '<button type="button" class="mm-icon-btn" id="mm-attach" ' +
            'data-i18n-title="meet-msg-attach" data-i18n-aria-label="meet-msg-attach">' +
            '<span aria-hidden="true">&#128206;</span></button>' +
            '<button type="submit" class="mm-btn mm-send" id="mm-send" data-i18n="meet-msg-send">Send</button>' +
            "</div>" +
            '<div class="mm-mention-menu" id="mm-mention-menu" hidden></div>' +
            "</form>" +
            "</div>" +
            '<aside class="mm-thread" id="mm-thread" hidden ' +
            'aria-label="' + MM.escape(MM.t("meet-msg-thread", "Thread")) + '">' +
            '<header class="mm-thread-head">' +
            '<h4 data-i18n="meet-msg-thread">Thread</h4>' +
            '<button type="button" class="mm-icon-btn" id="mm-thread-close" ' +
            'data-i18n-title="meet-msg-close" data-i18n-aria-label="meet-msg-close">' +
            '<span aria-hidden="true">&times;</span></button>' +
            "</header>" +
            '<div class="mm-thread-tools">' +
            '<button type="button" class="mm-btn-link" id="mm-thread-follow"></button>' +
            '<button type="button" class="mm-btn-link" id="mm-thread-mute"></button>' +
            "</div>" +
            '<div class="mm-thread-list" id="mm-thread-list"></div>' +
            '<form class="mm-thread-composer" id="mm-thread-composer">' +
            '<textarea id="mm-thread-input" rows="2" data-i18n-placeholder="meet-msg-reply" ' +
            'data-i18n-aria-label="meet-msg-reply" placeholder="Reply in thread"></textarea>' +
            '<button type="submit" class="mm-btn" data-i18n="meet-msg-send">Send</button>' +
            "</form>" +
            "</aside>" +
            '<aside class="mm-mentions-panel" id="mm-mentions-panel" hidden ' +
            'aria-label="' + MM.escape(MM.t("meet-msg-notifications", "Notifications")) + '" ' +
            'data-i18n-aria-label="meet-msg-notifications" aria-live="polite"></aside>' +
            "</section>"
        );
    }

    MM.mount = function () {
        if (MM.state.mounted) return;
        var root = document.getElementById("meet-messaging-root");
        if (!root) return;
        root.innerHTML = shell();
        var app = document.getElementById("meet-app");
        if (app) {
            var main = app.querySelector("main.meet-main");
            if (main && main.parentNode) main.parentNode.insertBefore(root, main);
        }
        root.hidden = false;
        MM.state.mounted = true;
        var translated = document.getElementById("meet-messaging");
        if (window.__gbI18nShared && translated) {
            window.__gbI18nShared.translatePage(translated);
        }
        bindRoomEvents();
    };

    function bindRoomEvents() {
        var newRoom = document.getElementById("mm-new-room");
        if (newRoom) {
            newRoom.addEventListener("click", function () {
                if (typeof MM.openCreateDialog === "function") {
                    MM.openCreateDialog();
                    return;
                }
                var slot = document.getElementById("mm-create-slot");
                if (slot) slot.hidden = !slot.hidden;
            });
        }
        var mentions = document.getElementById("mm-mentions-btn");
        if (mentions) mentions.addEventListener("click", MM.toggleMentions);
        var discover = document.getElementById("mm-discover-rooms");
        if (discover) discover.addEventListener("click", loadDiscoverableRooms);
    }

    function loadDiscoverableRooms() {
        MM.api("/discover").then(function (rooms) {
            var list = document.getElementById("mm-room-list");
            if (!list) return;
            list.innerHTML = "";
            (Array.isArray(rooms) ? rooms : []).forEach(function (room) {
                var item = document.createElement("li");
                var button = document.createElement("button");
                button.type = "button";
                button.className = "mm-room";
                button.textContent = room.name + " · " + room.participant_count;
                button.addEventListener("click", function () {
                    MM.api("/" + encodeURIComponent(room.id) + "/join", {
                        method: "POST",
                        body: JSON.stringify({ user_id: "00000000-0000-0000-0000-000000000000" })
                    })
                        .then(function () { return MM.loadRooms(); })
                        .catch(function (error) { MM.setStatus(MM.errorText(error)); });
                });
                item.appendChild(button);
                list.appendChild(item);
            });
            if (!rooms.length) {
                var empty = document.createElement("li");
                empty.className = "mm-room-empty";
                empty.textContent = MM.t("meet-msg-empty-rooms", "No rooms yet");
                list.appendChild(empty);
            }
        }).catch(function (error) {
            MM.setStatus(MM.errorText(error));
        });
    }

    function renderRoomsState(key, fallback) {
        var list = document.getElementById("mm-room-list");
        if (!list) return;
        list.innerHTML = "";
        var item = document.createElement("li");
        item.className = "mm-room-state";
        item.textContent = MM.t(key, fallback);
        list.appendChild(item);
    }

    MM.loadRooms = function () {
        var list = document.getElementById("mm-room-list");
        if (list) list.setAttribute("aria-busy", "true");
        renderRoomsState("meet-msg-rooms-loading", "Loading rooms\u2026");
        return MM.api("")
            .then(function (rooms) {
                if (list) list.removeAttribute("aria-busy");
                MM.state.rooms = Array.isArray(rooms) ? rooms : [];
                renderRooms();
                if (!MM.state.roomId && MM.state.rooms.length) {
                    MM.selectRoom(MM.state.rooms[0].id);
                }
            })
            .catch(function (error) {
                if (list) list.removeAttribute("aria-busy");
                renderRoomsState("meet-msg-rooms-error", "Could not load rooms");
                MM.setStatus(MM.errorText(error));
            });
    };

    /**
     * One room row. Exposed so the channel module can group the same row under
     * its kind heading without duplicating badge logic.
     */
    MM.roomItem = function (room) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-room" + (room.id === MM.state.roomId ? " is-active" : "");
        button.dataset.roomId = room.id;
        if (room.is_private) button.className += " is-private";
        var name = document.createElement("span");
        name.className = "mm-room-name";
        name.textContent = room.name;
        button.appendChild(name);
        if (room.is_private) {
            var lock = document.createElement("span");
            lock.className = "mm-room-lock";
            lock.textContent = "\u{1F512}";
            lock.setAttribute("aria-hidden", "true");
            button.appendChild(lock);
        }
        if (room.unread_count > 0) {
            var badge = document.createElement("span");
            badge.className = "mm-badge";
            badge.textContent = String(room.unread_count);
            badge.setAttribute(
                "aria-label",
                room.unread_count + " " + MM.t("meet-msg-unread", "unread")
            );
            button.appendChild(badge);
        }
        if (room.mention_count > 0) {
            var mentionBadge = document.createElement("span");
            mentionBadge.className = "mm-badge mm-badge-mention";
            mentionBadge.textContent = "@" + String(room.mention_count);
            mentionBadge.setAttribute(
                "aria-label",
                room.mention_count + " " + MM.t("meet-msg-mentions", "mentions")
            );
            button.appendChild(mentionBadge);
        }
        button.addEventListener("click", function () {
            MM.selectRoom(room.id);
        });
        return button;
    };

    function renderRooms() {
        var list = document.getElementById("mm-room-list");
        if (!list) return;
        // The channel module groups rows under their kind heading; the flat
        // list is the fallback when that module is absent.
        if (typeof MM.renderChannelList === "function") {
            MM.renderChannelList(list);
            return;
        }
        list.innerHTML = "";
        if (!MM.state.rooms.length) {
            var empty = document.createElement("li");
            empty.className = "mm-room-empty";
            empty.textContent = MM.t("meet-msg-empty-rooms", "No rooms yet");
            list.appendChild(empty);
            return;
        }
        MM.state.rooms.forEach(function (room) {
            var item = document.createElement("li");
            item.appendChild(MM.roomItem(room));
            list.appendChild(item);
        });
    }

    MM.renderRooms = renderRooms;

    /**
     * Switching conversations keeps each room's own unsent text. The outgoing
     * room stores whatever the composer currently holds; the destination room
     * gets its saved draft back, so a background acknowledgment in another
     * room can neither delete it nor make it look sent.
     */
    function saveComposerDrafts() {
        var roomId = MM.state.roomId;
        if (!roomId) return;
        // An empty composer never erases a stored draft: the draft may belong
        // to a submission that is still awaiting acknowledgment.
        var main = document.getElementById("mm-input");
        if (main && main.value) MM.saveDraft(roomId, null, main.value);
        if (MM.state.threadRoot) {
            var thread = document.getElementById("mm-thread-input");
            if (thread && thread.value) MM.saveDraft(roomId, MM.state.threadRoot, thread.value);
        }
    }

    function restoreComposerDraft(roomId) {
        var main = document.getElementById("mm-input");
        if (main) main.value = MM.loadDraft(roomId, null);
        var thread = document.getElementById("mm-thread-input");
        if (thread) thread.value = "";
    }

    MM.saveComposerDrafts = saveComposerDrafts;
    MM.restoreComposerDraft = restoreComposerDraft;
    MM.selectRoom = function (roomId) {
        if (!roomId) return;
        saveComposerDrafts();
        if (MM.state.roomId !== roomId || MM.state.channelId) MM.clearStagedFiles();
        MM.state.channelId = null;
        MM.state.roomId = roomId;
        MM.state.threadRoot = null;
        MM.closeThread();
        MM.closeSearch();
        MM.closeMentions();
        if (typeof MM.closePins === "function") MM.closePins();
        restoreComposerDraft(roomId);
        renderRooms();
        var room = MM.roomById(roomId);
        if (typeof MM.updateChannelHeader === "function") {
            MM.updateChannelHeader(room);
        } else {
            var title = document.getElementById("mm-room-title");
            if (title) title.textContent = room ? room.name : "";
        }
        return MM.loadMembers()
            .then(function () {
                if (typeof MM.updateChannelHeader === "function") {
                    MM.updateChannelHeader(MM.roomById(roomId));
                }
                return MM.loadMessages();
            })
            .then(function () {
                MM.markRead();
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
            });
    };

    MM.loadMembers = function () {
        if (!MM.state.roomId) return Promise.resolve([]);
        return MM.api("/" + MM.state.roomId + "/members")
            .then(function (members) {
                MM.state.members = Array.isArray(members) ? members : [];
                if (typeof MM.loadPresence === "function") MM.loadPresence();
                if (typeof MM.heartbeat === "function") MM.heartbeat("online");
                return MM.state.members;
            })
            .catch(function () {
                MM.state.members = [];
                return [];
            });
    };

    MM.markRead = function () {
        if (!MM.state.roomId) return;
        MM.api("/" + MM.state.roomId + "/read", {
            method: "POST",
            body: JSON.stringify({})
        })
            .then(function () {
                var room = MM.roomById(MM.state.roomId);
                if (room) room.unread_count = 0;
                renderRooms();
            })
            .catch(function (error) {
                void error;
            });
    };

    MM.loadMentionCount = function () {
        fetch("/api/meet/mentions?unread=true", {
            credentials: "same-origin",
            headers: MM.authHeaders()
        })
            .then(function (response) {
                return response.ok ? response.json() : [];
            })
            .then(function (items) {
                MM.state.mentions = Array.isArray(items) ? items : [];
                var badge = document.getElementById("mm-mentions-count");
                if (!badge) return;
                badge.textContent = String(MM.state.mentions.length);
                badge.hidden = MM.state.mentions.length === 0;
            })
            .catch(function (error) {
                void error;
            });
    };

    MM.toggleMentions = function () {
        var panel = document.getElementById("mm-mentions-panel");
        if (!panel) return;
        if (!panel.hidden) {
            MM.closeMentions();
            return;
        }
        panel.hidden = false;
        panel.innerHTML = "";
        if (!MM.state.mentions.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = MM.t("meet-msg-no-mentions", "No mentions");
            panel.appendChild(empty);
            return;
        }
        MM.state.mentions.forEach(function (item) {
            var row = document.createElement("button");
            row.type = "button";
            row.className = "mm-mention-row";
            row.innerHTML =
                '<span class="mm-mention-room">' +
                MM.escape(item.conversation_name) +
                "</span><span class=\"mm-mention-text\">" +
                MM.escape(item.content || "") +
                "</span>";
            row.addEventListener("click", function () {
                fetch("/api/meet/mentions/" + encodeURIComponent(item.id) + "/read", {
                    method: "POST",
                    credentials: "same-origin",
                    headers: MM.authHeaders({ "Content-Type": "application/json" }),
                    body: "{}"
                }).catch(function (error) {
                    void error;
                });
                MM.state.mentions = MM.state.mentions.filter(function (other) {
                    return other.id !== item.id;
                });
                var badge = document.getElementById("mm-mentions-count");
                if (badge) {
                    badge.textContent = String(MM.state.mentions.length);
                    badge.hidden = MM.state.mentions.length === 0;
                }
                MM.selectRoom(item.conversation_id);
            });
            panel.appendChild(row);
        });
    };

    MM.closeMentions = function () {
        var panel = document.getElementById("mm-mentions-panel");
        if (panel) panel.hidden = true;
    };
})();
