/* Meet — room settings and joining a room by id (#3147).
 *
 * Only settings the server can actually store are offered:
 *  - the room's own facts (name, topic, kind, visibility, owner, created,
 *    member count) read from the list payload (conversation_store.rs:188-250);
 *  - the caller's notification mode, the one writable per-room setting
 *    (`GET/PUT /:id/notification-preference`, configure.rs:182-187);
 *  - leave the room (`POST /:id/leave`, conversations.rs:96-109).
 *
 * There is no route to rename a room, change visibility, invite someone,
 * transfer ownership or archive it, so this dialog does not pretend to offer
 * them: they live in the issue's remainder list, not in the UI.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    // `LeaveConversationRequest.user_id` is a required field in the serde
    // struct, but the handler overwrites it with the authenticated caller
    // (conversations.rs:103-104). The value is never used as supplied.
    var PLACEHOLDER_USER_ID = "00000000-0000-0000-0000-000000000000";

    var ROOM_ID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

    var KIND_KEYS = {
        channel: "meet-msg-kind-channel",
        group: "meet-msg-kind-group",
        direct: "meet-msg-kind-dm"
    };

    var KIND_FALLBACK = {
        channel: "Channel",
        group: "Group",
        direct: "Direct message"
    };

    var SETTINGS_TEMPLATE =
        '<div class="mm-panel-head">' +
        '<strong class="mm-panel-title" data-i18n="meet-msg-settings-title">Room settings</strong>' +
        '<button type="button" class="mm-icon-btn" id="mm-settings-close" ' +
        'data-i18n-title="meet-msg-close" data-i18n-aria-label="meet-msg-close">' +
        '<span aria-hidden="true">&times;</span></button>' +
        "</div>" +
        '<dl class="mm-facts">' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-name">Name</dt>' +
        '<dd id="mm-fact-name"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-topic">Topic</dt>' +
        '<dd id="mm-fact-topic"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-kind">Kind</dt>' +
        '<dd id="mm-fact-kind"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-settings-visibility">Visibility</dt>' +
        '<dd id="mm-fact-visibility"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-role-owner">Owner</dt>' +
        '<dd id="mm-fact-owner"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-members">Members</dt>' +
        '<dd id="mm-fact-members"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-settings-created">Created</dt>' +
        '<dd id="mm-fact-created"></dd></div>' +
        '<div class="mm-fact"><dt data-i18n="meet-msg-settings-your-role">Your role</dt>' +
        '<dd id="mm-fact-role"></dd></div>' +
        "</dl>" +
        '<div class="mm-settings-section">' +
        '<label class="mm-settings-label" for="mm-settings-notif" ' +
        'data-i18n="meet-msg-notifications">Notifications</label>' +
        '<select id="mm-settings-notif">' +
        '<option value="all" data-i18n="meet-msg-notif-all">All messages</option>' +
        '<option value="mentions" data-i18n="meet-msg-notif-mentions">Mentions only</option>' +
        '<option value="muted" data-i18n="meet-msg-notif-muted">Muted</option>' +
        "</select>" +
        '<p class="mm-hint" data-i18n="meet-msg-settings-notify-hint">' +
        "Only you see this choice</p>" +
        "</div>" +
        '<div class="mm-settings-actions">' +
        '<button type="button" class="mm-btn mm-danger" id="mm-leave-room" ' +
        'data-i18n="meet-msg-leave">Leave room</button>' +
        '<p class="mm-hint" id="mm-leave-note"></p>' +
        "</div>" +
        '<p class="mm-settings-status" id="mm-settings-status" ' +
        'role="status" aria-live="polite"></p>';

    var DISCOVER_TEMPLATE =
        '<form class="mm-discover" id="mm-discover" hidden ' +
        'data-i18n-aria-label="meet-msg-discover">' +
        '<div class="mm-panel-head">' +
        '<strong class="mm-panel-title" data-i18n="meet-msg-discover">Join a room</strong>' +
        '<button type="button" class="mm-icon-btn" id="mm-discover-close" ' +
        'data-i18n-title="meet-msg-close" data-i18n-aria-label="meet-msg-close">' +
        '<span aria-hidden="true">&times;</span></button>' +
        "</div>" +
        '<label class="mm-create-row"><span data-i18n="meet-msg-room-id">Room ID</span>' +
        '<input type="text" id="mm-discover-id" maxlength="36" autocomplete="off" ' +
        'data-i18n-placeholder="meet-msg-room-id-placeholder" placeholder="Paste the room ID" />' +
        "</label>" +
        '<p class="mm-hint" data-i18n="meet-msg-discover-hint">' +
        "Only public rooms can be joined here. Ask the owner for the ID.</p>" +
        '<div class="mm-create-actions">' +
        '<button type="submit" class="mm-btn" data-i18n="meet-msg-join">Join</button>' +
        "</div>" +
        '<p class="mm-create-error" id="mm-discover-error" ' +
        'role="status" aria-live="polite"></p>' +
        "</form>";

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function translate(node) {
        if (window.__gbI18nShared && window.__gbI18nShared.translatePage) {
            window.__gbI18nShared.translatePage(node);
        }
    }

    function settingsPanel() {
        return document.getElementById("mm-settings-panel");
    }

    function setSettingsStatus(text) {
        var node = document.getElementById("mm-settings-status");
        if (node) node.textContent = text || "";
    }

    function setText(id, text) {
        var node = document.getElementById(id);
        if (node) node.textContent = text == null ? "" : String(text);
    }

    function kindLabel(room) {
        var type = room && room.conversation_type ? String(room.conversation_type) : "group";
        var key = KIND_KEYS[type] || KIND_KEYS.group;
        return t(key, KIND_FALLBACK[type] || KIND_FALLBACK.group);
    }

    function ownerName(room) {
        var found = "";
        (MM.state.members || []).forEach(function (member) {
            var role = String(member.role || "").toLowerCase();
            if (role === "owner" && !found) {
                found = member.display_name || member.username || String(member.user_id);
            }
        });
        if (found) return found;
        if (room && room.created_by) return String(room.created_by).slice(0, 8);
        return "\u2014";
    }

    function ensureSettings() {
        var panel = settingsPanel();
        if (!panel || panel.dataset.ready === "1") return panel;
        panel.innerHTML = SETTINGS_TEMPLATE;
        panel.dataset.ready = "1";
        translate(panel);
        var close = document.getElementById("mm-settings-close");
        if (close) close.addEventListener("click", MM.closeSettings);
        var leave = document.getElementById("mm-leave-room");
        if (leave) {
            leave.addEventListener("click", function () {
                MM.confirmLeave();
            });
        }
        var notif = document.getElementById("mm-settings-notif");
        if (notif) {
            notif.addEventListener("change", function () {
                MM.setNotificationPreference(notif.value).then(function (mode) {
                    var header = document.getElementById("mm-notification-pref");
                    if (header && mode) header.value = mode;
                    if (mode) {
                        setSettingsStatus(t("meet-msg-notif-saved", "Notification setting saved"));
                    }
                });
            });
        }
        return panel;
    }

    function fillFacts(room) {
        if (!room) return;
        setText("mm-fact-name", room.name);
        setText("mm-fact-topic", room.description || "\u2014");
        setText("mm-fact-kind", kindLabel(room));
        setText(
            "mm-fact-visibility",
            room.is_private
                ? t("meet-msg-private", "Private")
                : t("meet-msg-settings-visibility-public", "Public")
        );
        setText("mm-fact-owner", ownerName(room));
        setText("mm-fact-members", room.participant_count || (MM.state.members || []).length);
        setText("mm-fact-created", MM.formatDay(room.created_at) || "\u2014");
        var role = MM.myRole ? MM.myRole(room) : "";
        setText("mm-fact-role", role ? MM.roleLabel(role) : "\u2014");
    }

    function syncLeave(room) {
        var button = document.getElementById("mm-leave-room");
        var note = document.getElementById("mm-leave-note");
        if (!button) return;
        button.dataset.confirming = "";
        button.disabled = false;
        button.textContent = t("meet-msg-leave", "Leave room");
        var owner = MM.myRole && MM.myRole(room) === "owner";
        // The store lets an owner walk out of their own room and leaves it
        // ownerless (conversation_store.rs:278-299); until ownership can be
        // transferred the owner keeps the room instead of orphaning it.
        button.disabled = owner;
        if (note) note.textContent = owner
            ? t("meet-msg-leave-owner", "The owner cannot leave until ownership can be transferred")
            : "";
    }

    function syncNotif() {
        var select = document.getElementById("mm-settings-notif");
        if (select) select.value = MM.state.notificationPref || "mentions";
    }

    MM.openSettings = function () {
        var panel = settingsPanel();
        var room = MM.roomById(MM.state.roomId);
        if (!panel || !room) return;
        if (typeof MM.closeMembersPanel === "function") MM.closeMembersPanel();
        ensureSettings();
        panel.hidden = false;
        setSettingsStatus("");
        fillFacts(room);
        syncLeave(room);
        syncNotif();
        if (typeof MM.loadNotificationPreference === "function") {
            MM.loadNotificationPreference().then(syncNotif);
        }
    };

    MM.closeSettings = function () {
        var panel = settingsPanel();
        if (panel) panel.hidden = true;
        setSettingsStatus("");
        var button = document.getElementById("mm-leave-room");
        if (button) {
            button.dataset.confirming = "";
            button.textContent = t("meet-msg-leave", "Leave room");
        }
    };

    MM.toggleSettings = function () {
        var panel = settingsPanel();
        if (panel && !panel.hidden) {
            MM.closeSettings();
            return;
        }
        MM.openSettings();
    };

    /** Two-step confirm: the first click asks, the second one leaves. */
    MM.confirmLeave = function () {
        var button = document.getElementById("mm-leave-room");
        var room = MM.roomById(MM.state.roomId);
        if (!button || !room || button.disabled) return;
        if (button.dataset.confirming !== "1") {
            button.dataset.confirming = "1";
            button.textContent = t("meet-msg-leave-confirm", "Click again to leave");
            setSettingsStatus(t("meet-msg-leave-confirm", "Click again to leave"));
            return;
        }
        button.disabled = true;
        MM.api("/" + room.id + "/leave", {
            method: "POST",
            body: JSON.stringify({ user_id: PLACEHOLDER_USER_ID })
        })
            .then(function () {
                MM.state.rooms = (MM.state.rooms || []).filter(function (other) {
                    return other.id !== room.id;
                });
                MM.state.roomId = null;
                MM.state.members = [];
                MM.closeSettings();
                MM.renderRooms();
                MM.setStatus(t("meet-msg-left", "You left the room"));
                if (MM.state.rooms.length) {
                    MM.selectRoom(MM.state.rooms[0].id);
                } else {
                    var title = document.getElementById("mm-room-title");
                    if (title) title.textContent = "";
                    var meta = document.getElementById("mm-room-meta");
                    if (meta) meta.textContent = "";
                }
            })
            .catch(function (error) {
                button.disabled = false;
                button.dataset.confirming = "";
                button.textContent = t("meet-msg-leave", "Leave room");
                setSettingsStatus(MM.errorText(error));
            });
    };

    function discoverForm() {
        return document.getElementById("mm-discover");
    }

    function ensureDiscover() {
        var slot = document.getElementById("mm-discover-slot");
        if (!slot) return null;
        var form = discoverForm();
        if (form) return form;
        slot.innerHTML = DISCOVER_TEMPLATE;
        form = discoverForm();
        if (form) {
            translate(form);
            form.addEventListener("submit", submitJoin);
            var close = document.getElementById("mm-discover-close");
            if (close) close.addEventListener("click", MM.closeDiscover);
        }
        return form || slot.querySelector("form");
    }

    function setDiscoverError(text) {
        var node = document.getElementById("mm-discover-error");
        if (node) node.textContent = text || "";
    }

    MM.toggleDiscover = function () {
        var form = discoverForm() || ensureDiscover();
        if (!form) return;
        form.hidden = !form.hidden;
        setDiscoverError("");
        if (!form.hidden) {
            var input = document.getElementById("mm-discover-id");
            if (input) input.focus();
        }
    };

    MM.closeDiscover = function () {
        var form = discoverForm();
        if (form) form.hidden = true;
        setDiscoverError("");
    };

    function submitJoin(event) {
        if (event) event.preventDefault();
        var input = document.getElementById("mm-discover-id");
        var raw = input ? input.value.trim() : "";
        if (!ROOM_ID_RE.test(raw)) {
            setDiscoverError(t("meet-error-invalid-room-id", "That is not a valid room ID"));
            toFocus(input);
            return;
        }
        setDiscoverError("");
        MM.api("/" + raw.toLowerCase() + "/join", {
            method: "POST",
            body: JSON.stringify({ user_id: PLACEHOLDER_USER_ID })
        })
            .then(function () {
                MM.closeDiscover();
                if (input) input.value = "";
                MM.setStatus(t("meet-msg-joined", "You joined the room"));
                return MM.loadRooms().then(function () {
                    MM.selectRoom(raw.toLowerCase());
                });
            })
            .catch(function (error) {
                setDiscoverError(MM.errorText(error));
            });
    }

    function toFocus(node) {
        if (node && typeof node.focus === "function") node.focus();
    }

    var baseSelectRoom = MM.selectRoom;
    MM.selectRoom = function () {
        MM.closeSettings();
        MM.closeDiscover();
        return baseSelectRoom.apply(MM, arguments);
    };

    // The header select and the settings select are the same server value; keep
    // the dialog in step when the header changes it while the dialog is open.
    var baseSetPreference = MM.setNotificationPreference;
    if (typeof baseSetPreference === "function") {
        MM.setNotificationPreference = function (mode) {
            return baseSetPreference.apply(MM, arguments).then(function (saved) {
                syncNotif();
                return saved;
            });
        };
    }

    var baseMount = MM.mount;
    MM.mount = function () {
        baseMount.apply(MM, arguments);
        var settings = document.getElementById("mm-settings-btn");
        if (settings && settings.dataset.bound !== "1") {
            settings.dataset.bound = "1";
            settings.addEventListener("click", MM.toggleSettings);
        }
        var discover = document.getElementById("mm-discover-btn");
        if (discover && discover.dataset.bound !== "1") {
            discover.dataset.bound = "1";
            discover.addEventListener("click", MM.toggleDiscover);
        }
    };
})();
