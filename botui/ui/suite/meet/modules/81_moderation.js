/* Meet — moderation and compliance panel (#3152).
 *
 * Every row below is a gate that really exists in `botserver/crates/botmeet`:
 *  - read / post: membership is proven per request (`conversation_access.rs`
 *    `require_member`; `conversation_message_handlers.rs:110-129`);
 *  - edit own: author only, 15 minute window (`conversation_messages.rs:291-312`);
 *  - delete own / delete anyone's: `is author || can_moderate()`
 *    (`conversation_messages.rs:354`), roles in `conversation_access.rs:36-42`;
 *  - `@channel`: `can_mention_channel` (`conversation_access.rs:36-42`) answers
 *    `MentionForbidden` for a plain member;
 *  - pin: membership only (`conversation_message_handlers.rs:193`);
 *  - start a call: membership (`call_room/routes.rs:113-135`);
 *  - admit from the waiting room / record: the call host
 *    (`call_room/types.rs:114-119`, `call_room/routes_recording.rs:66`), and a
 *    host is the call's starter or a moderator (`call_room/types.rs:83-89`).
 *
 * The tombstone log reads `is_deleted` + `updated_at` from the real message
 * payload (`conversation_types.rs:153-176`). The row stores `deleted_by`
 * (`migrations/6.9.18-meet-message-threads/up.sql:20-22`) but the payload does
 * not return it and there is no reason column, so the panel states that limit
 * instead of inventing an actor.
 *
 * Retention, legal hold, purge, export and policy changes are owner/admin
 * routes (`configure.rs:213-233`, `governance_store.rs:404-418`); audit,
 * mute/suspend, slow mode and bot members are moderator routes. Only
 * attachment content scanning has no server route and is listed as unavailable.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    MM.state.modPanelOpen = false;
    MM.state.modStatus = "";

    var ROLE_COLUMNS = [
        { role: "owner", key: "meet-msg-role-owner", fallback: "Owner" },
        { role: "moderator", key: "meet-msg-role-moderator", fallback: "Moderator" },
        { role: "member", key: "meet-msg-role-member", fallback: "Member" }
    ];

    var EVERYONE = ["owner", "moderator", "member"];
    var MODERATORS = ["owner", "moderator"];
    // Retention, legal hold, purge, export and policy changes are owner/admin
    // only (`governance_store::update_room_policy`, `governance_handlers::purge`
    // and `export_room`); audit and moderation need the moderator role.
    var OWNER = ["owner"];

    var MATRIX = [
        { key: "meet-msg-mod-op-read", fallback: "Read the room", roles: EVERYONE },
        { key: "meet-msg-mod-op-post", fallback: "Post messages", roles: EVERYONE },
        { key: "meet-msg-mod-op-edit-own", fallback: "Edit my message (15 min)", roles: EVERYONE },
        { key: "meet-msg-mod-op-delete-own", fallback: "Delete my message", roles: EVERYONE },
        { key: "meet-msg-mod-op-delete-any", fallback: "Delete anyone's message", roles: MODERATORS },
        { key: "meet-msg-mod-op-mention", fallback: "@channel mention", roles: MODERATORS },
        { key: "meet-msg-mod-op-pin", fallback: "Pin a message", roles: EVERYONE },
        { key: "meet-msg-mod-op-call", fallback: "Start a call", roles: EVERYONE },
        { key: "meet-msg-mod-op-admit", fallback: "Admit from the waiting room (call host)", roles: EVERYONE },
        {
            key: "meet-msg-mod-op-record",
            fallback: "Record the call (call host)",
            roles: EVERYONE
        },
        { key: "meet-msg-mod-op-mute", fallback: "Mute or suspend a member", roles: MODERATORS },
        { key: "meet-msg-mod-op-slow", fallback: "Slow mode for everyone", roles: MODERATORS },
        { key: "meet-msg-mod-op-bot", fallback: "Add a bot or app member", roles: MODERATORS },
        { key: "meet-msg-mod-op-audit", fallback: "Audit trail of roles and membership", roles: MODERATORS },
        { key: "meet-msg-mod-op-retention", fallback: "Set message retention", roles: OWNER },
        { key: "meet-msg-mod-op-hold", fallback: "Place a legal hold", roles: OWNER },
        { key: "meet-msg-mod-op-purge", fallback: "Purge the room history", roles: OWNER },
        { key: "meet-msg-mod-op-export", fallback: "Export the room", roles: OWNER }
    ];

    // Only a capability the server genuinely cannot perform belongs here.
    var GAPS = [
        { key: "meet-msg-mod-gap-scan", fallback: "Attachment content scanning" }
    ];

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function panelEl() {
        return document.getElementById("mm-moderation-panel");
    }

    function currentRoom() {
        return typeof MM.roomById === "function"
            ? MM.roomById(MM.state.roomId)
            : null;
    }

    /** Owner or moderator of the selected room, from the real member list. */
    MM.canModerate = function () {
        var role = typeof MM.myRole === "function" ? MM.myRole(currentRoom()) : "";
        return role === "owner" || role === "moderator";
    };

    function myRoleKey() {
        var role = typeof MM.myRole === "function" ? MM.myRole(currentRoom()) : "";
        return role || "";
    }

    function cell(allowed) {
        var td = document.createElement("td");
        td.className = "mm-mod-cell" + (allowed ? " is-yes" : " is-no");
        td.textContent = allowed ? "\u2713" : "\u2014";
        td.setAttribute(
            "aria-label",
            allowed
                ? t("meet-msg-mod-allowed", "allowed")
                : t("meet-msg-mod-denied", "not allowed")
        );
        td.title = td.getAttribute("aria-label");
        return td;
    }

    function matrix() {
        var table = document.createElement("table");
        table.className = "mm-mod-matrix";
        var head = document.createElement("thead");
        var headRow = document.createElement("tr");
        var blank = document.createElement("th");
        blank.scope = "col";
        blank.textContent = t("meet-msg-mod-op-column", "Operation");
        headRow.appendChild(blank);
        ROLE_COLUMNS.forEach(function (column) {
            var th = document.createElement("th");
            th.scope = "col";
            th.textContent = t(column.key, column.fallback);
            headRow.appendChild(th);
        });
        head.appendChild(headRow);
        table.appendChild(head);
        var body = document.createElement("tbody");
        MATRIX.forEach(function (row) {
            var tr = document.createElement("tr");
            var label = document.createElement("th");
            label.scope = "row";
            label.textContent = t(row.key, row.fallback);
            tr.appendChild(label);
            ROLE_COLUMNS.forEach(function (column) {
                tr.appendChild(cell(row.roles.indexOf(column.role) >= 0));
            });
            body.appendChild(tr);
        });
        table.appendChild(body);
        return table;
    }

    function roleLine() {
        var line = document.createElement("p");
        line.className = "mm-mod-you";
        var label = document.createElement("span");
        label.textContent =
            t("meet-msg-settings-your-role", "Your role") + ": ";
        line.appendChild(label);
        var role = myRoleKey();
        var badge = document.createElement("span");
        badge.className = "mm-role-badge" + (role ? " is-" + role : "");
        badge.textContent = role
            ? (typeof MM.roleLabel === "function" ? MM.roleLabel(role) : role)
            : "\u2014";
        line.appendChild(badge);
        return line;
    }

    function removedMessages() {
        return (MM.state.messages || []).filter(function (message) {
            return message && message.is_deleted;
        });
    }

    function logSection() {
        var removed = removedMessages();
        var wrap = document.createElement("section");
        wrap.className = "mm-mod-section";
        var title = document.createElement("h4");
        title.className = "mm-mod-section-title";
        title.textContent =
            t("meet-msg-mod-log-title", "Removed messages") + " \u00B7 " + removed.length;
        wrap.appendChild(title);
        if (!removed.length) {
            var empty = document.createElement("p");
            empty.className = "mm-empty";
            empty.textContent = t(
                "meet-msg-mod-log-empty",
                "No message has been removed in this room"
            );
            wrap.appendChild(empty);
        } else {
            var list = document.createElement("ul");
            list.className = "mm-mod-log";
            removed.forEach(function (message) {
                var item = document.createElement("li");
                item.className = "mm-mod-log-row";
                var author = document.createElement("span");
                author.className = "mm-mod-log-author";
                author.textContent = message.sender_name || "\u2014";
                item.appendChild(author);
                var when = document.createElement("time");
                when.dateTime = message.updated_at || "";
                when.textContent =
                    (typeof MM.formatDay === "function" ? MM.formatDay(message.updated_at) : "") +
                    " " +
                    (typeof MM.formatTime === "function"
                        ? MM.formatTime(message.updated_at)
                        : "");
                item.appendChild(when);
                list.appendChild(item);
            });
            wrap.appendChild(list);
        }
        var note = document.createElement("p");
        note.className = "mm-hint";
        note.textContent = t(
            "meet-msg-mod-log-note",
            "The server stores who removed a message, but the message payload only returns " +
                "the tombstone, so this log cannot name the moderator or the reason yet."
        );
        wrap.appendChild(note);
        return wrap;
    }

    function gapSection() {
        var wrap = document.createElement("section");
        wrap.className = "mm-mod-section";
        var title = document.createElement("h4");
        title.className = "mm-mod-section-title";
        title.textContent = t("meet-msg-mod-gap-title", "Not available yet");
        wrap.appendChild(title);
        var list = document.createElement("ul");
        list.className = "mm-mod-gaps";
        GAPS.forEach(function (gap) {
            var item = document.createElement("li");
            item.textContent = t(gap.key, gap.fallback);
            list.appendChild(item);
        });
        wrap.appendChild(list);
        var note = document.createElement("p");
        note.className = "mm-hint";
        note.textContent = t(
            "meet-msg-mod-gap-note",
            "No server route exists for these yet, so this panel does not offer them."
        );
        wrap.appendChild(note);
        return wrap;
    }

    function ensurePanel() {
        var panel = panelEl();
        if (panel) return panel;
        var main = document.querySelector("#meet-messaging .mm-main");
        if (!main) return null;
        panel = document.createElement("div");
        panel.id = "mm-moderation-panel";
        panel.className = "mm-moderation-panel";
        panel.hidden = true;
        panel.setAttribute("role", "region");
        panel.setAttribute("aria-label", t("meet-msg-mod-title", "Moderation and compliance"));
        var anchor = document.getElementById("mm-members-panel");
        if (anchor && anchor.parentNode === main) main.insertBefore(panel, anchor);
        else main.appendChild(panel);
        return panel;
    }

    function panelHead() {
        var head = document.createElement("div");
        head.className = "mm-panel-head";
        var title = document.createElement("strong");
        title.className = "mm-panel-title";
        title.textContent = t("meet-msg-mod-title", "Moderation and compliance");
        head.appendChild(title);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "mm-icon-btn";
        close.textContent = "\u00D7";
        close.setAttribute("aria-label", t("meet-msg-close", "Close"));
        close.addEventListener("click", MM.closeModeration);
        head.appendChild(close);
        return head;
    }

    MM.renderModeration = function () {
        var panel = panelEl();
        if (!panel || panel.hidden) return;
        panel.innerHTML = "";
        panel.appendChild(panelHead());
        panel.appendChild(roleLine());

        var matrixTitle = document.createElement("h4");
        matrixTitle.className = "mm-mod-section-title";
        matrixTitle.textContent = t("meet-msg-mod-matrix-title", "What the server enforces");
        panel.appendChild(matrixTitle);
        panel.appendChild(matrix());
        var hostNote = document.createElement("p");
        hostNote.className = "mm-hint";
        hostNote.textContent = t(
            "meet-msg-mod-host-note",
            "A call's host is the member who started it or a moderator."
        );
        panel.appendChild(hostNote);

        panel.appendChild(logSection());
        panel.appendChild(gapSection());

        var status = document.createElement("p");
        status.className = "mm-mod-status";
        status.id = "mm-mod-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        // Kept in state so a later re-render (threads load re-renders messages)
        // does not wipe the last moderation result.
        status.textContent = MM.state.modStatus || "";
        panel.appendChild(status);
    };

    MM.setModerationStatus = function (text) {
        MM.state.modStatus = text || "";
        var status = document.getElementById("mm-mod-status");
        if (status) status.textContent = MM.state.modStatus;
    };

    MM.openModeration = function () {
        var panel = ensurePanel();
        if (!panel || !MM.state.roomId) return;
        if (typeof MM.closeMembersPanel === "function") MM.closeMembersPanel();
        if (typeof MM.closeSettings === "function") MM.closeSettings();
        if (typeof MM.closePins === "function") MM.closePins();
        panel.hidden = false;
        MM.state.modPanelOpen = true;
        MM.state.modStatus = "";
        MM.renderModeration();
    };

    MM.closeModeration = function () {
        var panel = panelEl();
        if (panel) panel.hidden = true;
        MM.state.modPanelOpen = false;
        MM.state.modStatus = "";
    };

    MM.toggleModeration = function () {
        var panel = panelEl();
        if (panel && !panel.hidden) {
            MM.closeModeration();
            return;
        }
        MM.openModeration();
    };

    function moderationButton() {
        if (document.getElementById("mm-moderation-btn")) return;
        var head = document.querySelector("#meet-messaging .mm-head");
        if (!head) return;
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-btn-link";
        button.id = "mm-moderation-btn";
        button.setAttribute("aria-label", t("meet-msg-moderation", "Moderation"));
        button.title = button.getAttribute("aria-label");
        var icon = document.createElement("span");
        icon.setAttribute("aria-hidden", "true");
        icon.textContent = "\u{1F6E1}";
        button.appendChild(icon);
        button.hidden = !MM.state.roomId;
        var settings = document.getElementById("mm-settings-btn");
        if (settings && settings.parentNode === head) head.insertBefore(button, settings);
        else head.appendChild(button);
        button.addEventListener("click", MM.toggleModeration);
    }

    function syncButton() {
        var button = document.getElementById("mm-moderation-btn");
        if (button) button.hidden = !MM.state.roomId;
    }

    var baseRenderMessages = MM.renderMessages;
    if (typeof baseRenderMessages === "function") {
        MM.renderMessages = function () {
            var result = baseRenderMessages.apply(MM, arguments);
            if (MM.state.modPanelOpen) MM.renderModeration();
            return result;
        };
    }

    var baseLoadMembers = MM.loadMembers;
    if (typeof baseLoadMembers === "function") {
        MM.loadMembers = function () {
            return baseLoadMembers.apply(MM, arguments).then(function (members) {
                syncButton();
                if (MM.state.modPanelOpen) MM.renderModeration();
                return members;
            });
        };
    }

    var baseSelectRoom = MM.selectRoom;
    MM.selectRoom = function () {
        MM.closeModeration();
        var result = baseSelectRoom.apply(MM, arguments);
        syncButton();
        return result;
    };

    var baseMount = MM.mount;
    MM.mount = function () {
        baseMount.apply(MM, arguments);
        moderationButton();
        ensurePanel();
        syncButton();
    };
})();
