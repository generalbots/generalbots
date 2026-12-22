(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    var HEARTBEAT_MS = 25000;
    var PRESENCE_POLL_MS = 5000;
    var NOTIFICATION_POLL_MS = 30000;
    var presenceTimer = null;
    var notificationTimer = null;

    var PRESENCE_FALLBACK = {
        online: "Online",
        away: "Away",
        busy: "Busy",
        "in-call": "In a call",
        offline: "Offline"
    };

    var KIND_FALLBACK = {
        mention: "mentioned you",
        reply: "replied to you",
        thread_reply: "replied in a thread you follow",
        message: "posted a message"
    };

    // Static key map instead of a concatenated key: the i18n gate (#2542) only
    // sees literal catalog keys, and a dynamic suffix renders a raw key when a
    // new kind appears.
    var KIND_KEYS = {
        mention: "meet-msg-notification-mention",
        reply: "meet-msg-notification-reply",
        thread_reply: "meet-msg-notification-thread-reply",
        message: "meet-msg-notification-message"
    };

    MM.state.presence = MM.state.presence || {};
    MM.state.notifications = MM.state.notifications || [];
    MM.state.notificationPref = MM.state.notificationPref || "mentions";
    MM.state.threads = MM.state.threads || [];

    MM.presenceFor = function (userId) {
        var entry = MM.state.presence[String(userId)];
        if (!entry) return "offline";
        var seen = entry.last_seen_at ? new Date(entry.last_seen_at).getTime() : 0;
        var stale = seen && Date.now() - seen > 60000;
        if (entry.state === "offline" || stale) return "offline";
        return entry.state;
    };

    MM.presenceLabel = function (state) {
        var key = "meet-msg-presence-" + state;
        var fallback = PRESENCE_FALLBACK[state] || PRESENCE_FALLBACK.offline;
        return MM.t(key, fallback);
    };

    MM.presenceDot = function (userId) {
        var state = MM.presenceFor(userId);
        var dot = document.createElement("span");
        dot.className = "mm-presence-dot is-" + state;
        dot.setAttribute("aria-hidden", "true");
        dot.title = MM.presenceLabel(state);
        return dot;
    };

    function renderMembers() {
        var strip = document.getElementById("mm-members");
        if (!strip) return;
        strip.innerHTML = "";
        (MM.state.members || []).forEach(function (member) {
            var state = MM.presenceFor(member.user_id);
            var chip = document.createElement("span");
            chip.className = "mm-member";
            chip.setAttribute("role", "listitem");
            chip.setAttribute("aria-label", member.username + " · " + MM.presenceLabel(state));
            var dot = document.createElement("span");
            dot.className = "mm-presence-dot is-" + state;
            dot.setAttribute("aria-hidden", "true");
            var name = document.createElement("span");
            name.className = "mm-member-name";
            name.textContent = member.display_name || member.username;
            var label = document.createElement("span");
            label.className = "mm-member-state";
            label.textContent = MM.presenceLabel(state);
            chip.appendChild(dot);
            chip.appendChild(name);
            chip.appendChild(label);
            strip.appendChild(chip);
        });
    }

    MM.loadPresence = function () {
        if (!MM.state.roomId) return Promise.resolve([]);
        return MM.api("/" + MM.state.roomId + "/presence")
            .then(function (entries) {
                var map = {};
                (Array.isArray(entries) ? entries : []).forEach(function (entry) {
                    map[String(entry.user_id)] = entry;
                });
                MM.state.presence = map;
                renderMembers();
                return entries;
            })
            .catch(function () {
                MM.state.presence = {};
                renderMembers();
                return [];
            });
    };

    MM.heartbeat = function (state) {
        if (!MM.state.roomId) return Promise.resolve();
        var status = state || (document.hidden ? "away" : "online");
        return MM.api("/" + MM.state.roomId + "/presence", {
            method: "POST",
            body: JSON.stringify({ state: status, visible: true })
        })
            .then(function (own) {
                if (own) MM.state.presence[String(own.user_id)] = own;
                return own;
            })
            .catch(function (error) {
                void error;
            });
    };

    MM.goOffline = function () {
        if (!MM.state.roomId) return;
        try {
            MM.request(MM.base + "/" + MM.state.roomId + "/presence", {
                method: "DELETE",
                keepalive: true
            }).catch(function (error) {
                void error;
            });
        } catch (error) {
            void error;
        }
    };

    MM.markRead = function () {
        if (!MM.state.roomId) return Promise.resolve(null);
        var roomId = MM.state.roomId;
        return MM.api("/" + roomId + "/read", {
            method: "POST",
            body: JSON.stringify({})
        })
            .then(function (readState) {
                var room = MM.roomById(roomId);
                if (room) {
                    room.unread_count = 0;
                    room.mention_count = 0;
                }
                renderRoomBadges();
                MM.loadNotifications();
                MM.jumpToUnread(readState);
                return readState;
            })
            .catch(function (error) {
                void error;
                return null;
            });
    };

    function renderRoomBadges() {
        if (typeof MM.loadRooms !== "function") return;
        var list = document.getElementById("mm-room-list");
        if (!list) return;
        (MM.state.rooms || []).forEach(function (room) {
            var button = list.querySelector('[data-room-id="' + room.id + '"]');
            if (!button) return;
            var badges = button.querySelectorAll(".mm-badge");
            Array.prototype.forEach.call(badges, function (badge) {
                badge.remove();
            });
            if (room.unread_count > 0) {
                var unread = document.createElement("span");
                unread.className = "mm-badge";
                unread.textContent = String(room.unread_count);
                unread.setAttribute(
                    "aria-label",
                    room.unread_count + " " + MM.t("meet-msg-unread", "unread")
                );
                button.appendChild(unread);
            }
            if (room.mention_count > 0) {
                var mention = document.createElement("span");
                mention.className = "mm-badge mm-badge-mention";
                mention.textContent = "@" + String(room.mention_count);
                button.appendChild(mention);
            }
        });
    }

    MM.jumpToUnread = function (readState) {
        if (!readState || !readState.first_unread_message_id) return;
        var list = document.getElementById("mm-messages");
        if (!list) return;
        var target = list.querySelector(
            '[data-message-id="' + readState.first_unread_message_id + '"]'
        );
        if (target) {
            target.scrollIntoView({ block: "center" });
            target.classList.add("is-highlighted");
        }
    };

    MM.loadNotifications = function () {
        var active = MM.sessionKey();
        return MM.request("/api/meet/notifications?unread=true")
            .then(function (response) {
                return response.ok ? response.json() : [];
            })
            .then(function (items) {
                if (active !== MM.sessionKey()) return [];
                MM.state.notifications = Array.isArray(items) ? items : [];
                renderNotificationBadge();
                var panel = document.getElementById("mm-mentions-panel");
                if (panel && !panel.hidden) renderNotifications();
                return MM.state.notifications;
            })
            .catch(function (error) {
                void error;
                return MM.state.notifications;
            });
    };

    // Kept for the existing callers in the message module.
    MM.loadMentionCount = function () {
        return MM.loadNotifications();
    };

    function renderNotificationBadge() {
        var badge = document.getElementById("mm-mentions-count");
        if (!badge) return;
        badge.textContent = String(MM.state.notifications.length);
        badge.hidden = MM.state.notifications.length === 0;
    }

    function renderNotifications() {
        var panel = document.getElementById("mm-mentions-panel");
        if (!panel) return;
        panel.innerHTML = "";
        panel.setAttribute("aria-live", "polite");
        if (!MM.state.notifications.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = MM.t("meet-msg-no-notifications", "No notifications");
            panel.appendChild(empty);
            return;
        }
        MM.state.notifications.forEach(function (item) {
            var row = document.createElement("button");
            row.type = "button";
            row.className = "mm-mention-row";
            var room = document.createElement("span");
            room.className = "mm-mention-room";
            room.textContent = item.conversation_name;
            var text = document.createElement("span");
            text.className = "mm-mention-text";
            var kindKey = KIND_KEYS[item.kind] || KIND_KEYS.message;
            var kindLabel = MM.t(
                kindKey,
                KIND_FALLBACK[item.kind] || KIND_FALLBACK.message
            );
            text.textContent = (item.sender_name || "") + " " + kindLabel;
            row.appendChild(room);
            row.appendChild(text);
            row.addEventListener("click", function () {
                MM.openNotification(item);
            });
            panel.appendChild(row);
        });
    }

    MM.openNotification = function (item) {
        if (!item || !item.conversation_id) return;
        MM.request(
            MM.base +
                "/" +
                item.conversation_id +
                "/notifications/" +
                encodeURIComponent(item.id) +
                "/read",
            {
                method: "POST",
                credentials: "same-origin",
                headers: { "Content-Type": "application/json" },
                body: "{}"
            }
        ).catch(function (error) {
            void error;
        });
        MM.state.notifications = MM.state.notifications.filter(function (other) {
            return other.id !== item.id;
        });
        renderNotificationBadge();
        MM.closeMentions();
        Promise.resolve(MM.selectRoom(item.conversation_id)).then(function () {
            if (item.thread_root_id) {
                MM.openThread(item.thread_root_id);
                return;
            }
            var list = document.getElementById("mm-messages");
            var target =
                list && list.querySelector('[data-message-id="' + item.message_id + '"]');
            if (target) {
                target.scrollIntoView({ block: "center" });
                target.classList.add("is-highlighted");
            }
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
        renderNotifications();
        MM.loadNotifications();
    };

    MM.loadNotificationPreference = function () {
        if (!MM.state.roomId) return Promise.resolve(MM.state.notificationPref);
        return MM.api("/" + MM.state.roomId + "/notification-preference")
            .then(function (response) {
                MM.state.notificationPref = response && response.mode ? response.mode : "mentions";
                var select = document.getElementById("mm-notification-pref");
                if (select) select.value = MM.state.notificationPref;
                return MM.state.notificationPref;
            })
            .catch(function (error) {
                void error;
                return MM.state.notificationPref;
            });
    };

    MM.setNotificationPreference = function (mode) {
        if (!MM.state.roomId || !mode) return Promise.resolve(null);
        return MM.api("/" + MM.state.roomId + "/notification-preference", {
            method: "PUT",
            body: JSON.stringify({ mode: mode })
        })
            .then(function (response) {
                MM.state.notificationPref = response && response.mode ? response.mode : mode;
                return MM.state.notificationPref;
            })
            .catch(function (error) {
                MM.setStatus(MM.errorText(error));
                return null;
            });
    };

    function bindPreference() {
        var select = document.getElementById("mm-notification-pref");
        if (!select || select.dataset.bound === "1") return;
        select.dataset.bound = "1";
        select.addEventListener("change", function () {
            MM.setNotificationPreference(select.value);
        });
    }

    function updateVisibility() {
        MM.heartbeat(document.hidden ? "away" : "online");
    }

    MM.startAttention = function () {
        bindPreference();
        MM.heartbeat("online");
        MM.loadPresence();
        MM.loadNotificationPreference();
        MM.loadNotifications();
        if (presenceTimer) window.clearInterval(presenceTimer);
        presenceTimer = window.setInterval(function () {
            MM.loadPresence();
        }, PRESENCE_POLL_MS);
        if (notificationTimer) window.clearInterval(notificationTimer);
        notificationTimer = window.setInterval(function () {
            MM.heartbeat();
            MM.loadNotifications();
        }, HEARTBEAT_MS);
        document.addEventListener("visibilitychange", updateVisibility);
        window.addEventListener("pagehide", MM.goOffline);
    };

    MM.stopAttention = function () {
        document.removeEventListener("visibilitychange", updateVisibility);
        window.removeEventListener("pagehide", MM.goOffline);
        if (presenceTimer) window.clearInterval(presenceTimer);
        if (notificationTimer) window.clearInterval(notificationTimer);
        presenceTimer = null;
        notificationTimer = null;
    };

    // Thread badges (#3150): a reply to a root raises that root's unread count,
    // which the server derives from the same read marker as the room badge.
    MM.threadUnread = function (rootId) {
        var count = 0;
        (MM.state.threads || []).forEach(function (thread) {
            if (thread.root_id === rootId) count = thread.unread_count || 0;
        });
        return count;
    };

    MM.loadThreads = function () {
        if (!MM.state.roomId) return Promise.resolve([]);
        return MM.api("/" + MM.state.roomId + "/threads")
            .then(function (threads) {
                MM.state.threads = Array.isArray(threads) ? threads : [];
                if (typeof MM.renderMessages === "function") MM.renderMessages();
                return MM.state.threads;
            })
            .catch(function (error) {
                void error;
                return MM.state.threads;
            });
    };

    var baseLoadMessages = MM.loadMessages;
    if (typeof baseLoadMessages === "function") {
        MM.loadMessages = function () {
            return baseLoadMessages.apply(MM, arguments).then(function (result) {
                MM.loadThreads();
                return result;
            });
        };
    }
})();
