/* Meet — members panel: who is in the room, with what role (#3147).
 *
 * Every value comes from a route that exists: `GET /:id/members` returns
 * `user_id`, `display_name`, `role`, `status`, `joined_at`
 * (conversation_store.rs:315-342) and `GET /:id/presence` returns each member's
 * presence (conversation_attention_handlers.rs `list_presence`). The role set is
 * the one the server enforces: owner, moderator (also stored as `admin`) and
 * member (conversation_access.rs:20-43). `guest` has no server support yet, so a
 * row only ever carries it if the store already holds that value.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    MM.state.membersPanelOpen = false;
    MM.state.membersLoading = false;

    var ROLE_KEYS = {
        owner: "meet-msg-role-owner",
        moderator: "meet-msg-role-moderator",
        member: "meet-msg-role-member",
        guest: "meet-msg-role-guest"
    };

    var ROLE_FALLBACK = {
        owner: "Owner",
        moderator: "Moderator",
        member: "Member",
        guest: "Guest"
    };

    var ROLE_ORDER = ["owner", "moderator", "member", "guest"];

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function roleKey(role) {
        var raw = String(role || "member").toLowerCase();
        if (raw === "admin") raw = "moderator";
        return ROLE_KEYS[raw] ? raw : "member";
    }

    MM.roleLabel = function (role) {
        var key = roleKey(role);
        return t(ROLE_KEYS[key], ROLE_FALLBACK[key]);
    };

    MM.formatDay = function (iso) {
        if (!iso) return "";
        var date = new Date(iso);
        if (isNaN(date.getTime())) return "";
        return date.toLocaleDateString();
    };

    function meId() {
        var me = MM.state.me;
        return me ? me.user_id || me.id || me.sub || "" : "";
    }

    function isMe(member) {
        var me = MM.state.me;
        if (!me || !member) return false;
        var id = me.user_id || me.id || me.sub || "";
        if (id && String(member.user_id) === String(id)) return true;
        // `/api/auth/me` exposes the directory account id, while room members
        // carry the internal UUID. The joined display name is the account
        // handle, so compare it too instead of losing the caller's role.
        var handle = String(me.username || "").toLowerCase();
        var email = String(me.email || "").toLowerCase();
        var local = email.indexOf("@") >= 0 ? email.split("@")[0] : "";
        var name = String(member.display_name || member.username || "").toLowerCase();
        return !!name && (name === handle || (local && name === local));
    }

    /** The caller's role in the selected room, from the member list. */
    MM.myRole = function (room) {
        var own = "";
        (MM.state.members || []).forEach(function (member) {
            if (isMe(member)) own = member.role || "";
        });
        if (own) return roleKey(own);
        var id = meId();
        if (room && id && String(room.created_by) === String(id)) return "owner";
        return "";
    };

    function onlineCount() {
        var total = 0;
        (MM.state.members || []).forEach(function (member) {
            if (typeof MM.presenceFor === "function" &&
                MM.presenceFor(member.user_id) === "online") {
                total += 1;
            }
        });
        return total;
    }

    function panelEl() {
        return document.getElementById("mm-members-panel");
    }

    function canManage() {
        var room = MM.roomById(MM.state.roomId);
        var role = MM.myRole ? MM.myRole(room) : "";
        return role === "owner" || role === "moderator";
    }

    function memberRow(member) {
        var item = document.createElement("li");
        item.className = "mm-member-row";
        item.dataset.userId = member.user_id;
        if (typeof MM.presenceDot === "function") {
            item.appendChild(MM.presenceDot(member.user_id));
        }

        var main = document.createElement("div");
        main.className = "mm-member-main";
        var name = document.createElement("span");
        name.className = "mm-member-name";
        var label = member.display_name || member.username || String(member.user_id || "");
        if (isMe(member)) label += " (" + t("meet-msg-member-you", "you") + ")";
        name.textContent = label;
        main.appendChild(name);

        var joined = document.createElement("span");
        joined.className = "mm-member-joined";
        var day = MM.formatDay(member.joined_at);
        joined.textContent = day
            ? t("meet-msg-member-joined", "Joined") + " " + day
            : "";
        main.appendChild(joined);
        item.appendChild(main);

        var role = document.createElement("span");
        role.className = "mm-role-badge is-" + roleKey(member.role);
        role.textContent = MM.roleLabel(member.role);
        item.appendChild(role);

        if (canManage() && !isMe(member) && roleKey(member.role) !== "owner") {
            var select = document.createElement("select");
            select.className = "mm-member-role";
            ["moderator", "member", "guest"].forEach(function (value) {
                var option = document.createElement("option");
                option.value = value;
                option.textContent = MM.roleLabel(value);
                if (value === roleKey(member.role)) option.selected = true;
                select.appendChild(option);
            });
            select.addEventListener("change", function () {
                MM.api("/" + MM.state.roomId + "/members/" + member.user_id + "/role", {
                    method: "POST",
                    body: JSON.stringify({ role: select.value })
                })
                    .then(function () {
                        MM.setStatus(t("meet-msg-role-saved", "Role updated"));
                        return MM.loadMembers();
                    })
                    .catch(function (error) {
                        MM.setStatus(MM.errorText(error));
                    });
            });
            item.appendChild(select);

            var remove = document.createElement("button");
            remove.type = "button";
            remove.className = "mm-btn-link";
            remove.textContent = t("meet-msg-remove", "Remove");
            remove.addEventListener("click", function () {
                MM.api("/" + MM.state.roomId + "/members/" + member.user_id, {
                    method: "DELETE",
                    body: "{}"
                })
                    .then(function () {
                        MM.setStatus(t("meet-msg-member-removed", "Member removed"));
                        return MM.loadMembers();
                    })
                    .catch(function (error) {
                        MM.setStatus(MM.errorText(error));
                    });
            });
            item.appendChild(remove);
        }
        return item;
    }

    function sortedMembers() {
        var members = (MM.state.members || []).slice();
        members.sort(function (left, right) {
            var rankLeft = ROLE_ORDER.indexOf(roleKey(left.role));
            var rankRight = ROLE_ORDER.indexOf(roleKey(right.role));
            if (rankLeft !== rankRight) return rankLeft - rankRight;
            var nameLeft = left.display_name || left.username || "";
            var nameRight = right.display_name || right.username || "";
            return String(nameLeft).localeCompare(String(nameRight));
        });
        return members;
    }

    function panelHead(titleText) {
        var head = document.createElement("div");
        head.className = "mm-panel-head";
        var title = document.createElement("strong");
        title.className = "mm-panel-title";
        title.textContent = titleText;
        head.appendChild(title);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "mm-icon-btn";
        close.textContent = "\u00D7";
        close.setAttribute("aria-label", t("meet-msg-close", "Close"));
        close.addEventListener("click", MM.closeMembersPanel);
        head.appendChild(close);
        return head;
    }

    function emptyNote(text) {
        var note = document.createElement("p");
        note.className = "mm-empty";
        note.textContent = text;
        return note;
    }

    MM.renderMembersPanel = function () {
        var panel = panelEl();
        if (!panel || panel.hidden) return;
        var members = sortedMembers();
        var online = onlineCount();
        var title = t("meet-msg-members", "Members") + " \u00B7 " + members.length;
        if (online > 0) {
            title += " \u00B7 " + online + " " + t("meet-msg-online", "online");
        }
        panel.innerHTML = "";
        panel.appendChild(panelHead(title));

        if (MM.state.membersLoading) {
            panel.appendChild(emptyNote(t("meet-msg-members-loading", "Loading members\u2026")));
            return;
        }
        if (!members.length) {
            panel.appendChild(emptyNote(t("meet-msg-members-empty", "No members yet")));
        } else {
            var list = document.createElement("ul");
            list.className = "mm-member-list";
            members.forEach(function (member) {
                list.appendChild(memberRow(member));
            });
            panel.appendChild(list);
        }
        if (canManage()) panel.appendChild(memberAddForm());
    };

    function memberAddForm() {
        var form = document.createElement("form");
        form.className = "mm-settings-form";
        form.innerHTML =
            '<label class="mm-settings-label">' + t("meet-msg-add-member", "Add member") +
            '<input type="text" id="mm-add-member" autocomplete="off" ' +
            'placeholder="' + t("meet-msg-user-id-or-email", "User id or email") + '" /></label>' +
            '<label class="mm-settings-label">' + t("meet-msg-role", "Role") +
            '<select id="mm-add-role">' +
            '<option value="member">' + MM.roleLabel("member") + "</option>" +
            '<option value="moderator">' + MM.roleLabel("moderator") + "</option>" +
            '<option value="guest">' + MM.roleLabel("guest") + "</option>" +
            "</select></label>" +
            '<button type="submit" class="mm-btn">' + t("meet-msg-add", "Add") + "</button>";
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            var input = document.getElementById("mm-add-member");
            var role = document.getElementById("mm-add-role");
            var raw = input ? input.value.trim() : "";
            if (!raw) return;
            var body = { role: role ? role.value : "member" };
            if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(raw)) {
                body.user_id = raw;
            } else {
                body.email = raw;
            }
            MM.api("/" + MM.state.roomId + "/members", {
                method: "POST",
                body: JSON.stringify(body)
            })
                .then(function () {
                    if (input) input.value = "";
                    MM.setStatus(t("meet-msg-member-added", "Member added"));
                    return MM.loadMembers();
                })
                .catch(function (error) {
                    MM.setStatus(MM.errorText(error));
                });
        });
        return form;
    }

    function updateCount() {
        var badge = document.getElementById("mm-members-count");
        var button = document.getElementById("mm-members-btn");
        if (!badge || !button) return;
        var total = (MM.state.members || []).length;
        badge.textContent = String(total);
        badge.hidden = total === 0 || !MM.state.roomId;
        button.hidden = !MM.state.roomId;
    }

    MM.openMembersPanel = function () {
        var panel = panelEl();
        if (!panel) return;
        if (typeof MM.closeSettings === "function") MM.closeSettings();
        panel.hidden = false;
        MM.state.membersPanelOpen = true;
        MM.renderMembersPanel();
        if (MM.state.roomId) MM.loadMembers();
    };

    MM.closeMembersPanel = function () {
        var panel = panelEl();
        if (panel) panel.hidden = true;
        MM.state.membersPanelOpen = false;
    };

    MM.toggleMembersPanel = function () {
        if (MM.state.membersPanelOpen) {
            MM.closeMembersPanel();
            return;
        }
        MM.openMembersPanel();
    };

    var baseLoadMembers = MM.loadMembers;
    if (typeof baseLoadMembers === "function") {
        MM.loadMembers = function () {
            if (!MM.state.roomId) {
                MM.state.members = [];
                updateCount();
                return Promise.resolve([]);
            }
            MM.state.membersLoading = true;
            var panel = panelEl();
            if (panel && !panel.hidden) MM.renderMembersPanel();
            return baseLoadMembers.apply(MM, arguments).then(function (members) {
                MM.state.membersLoading = false;
                updateCount();
                MM.renderMembersPanel();
                return members;
            });
        };
    }

    var baseLoadPresence = MM.loadPresence;
    if (typeof baseLoadPresence === "function") {
        MM.loadPresence = function () {
            return baseLoadPresence.apply(MM, arguments).then(function (entries) {
                MM.renderMembersPanel();
                return entries;
            });
        };
    }

    var baseSelectRoom = MM.selectRoom;
    MM.selectRoom = function () {
        MM.closeMembersPanel();
        MM.state.membersLoading = false;
        return baseSelectRoom.apply(MM, arguments);
    };

    var baseMount = MM.mount;
    MM.mount = function () {
        baseMount.apply(MM, arguments);
        var button = document.getElementById("mm-members-btn");
        if (button && button.dataset.bound !== "1") {
            button.dataset.bound = "1";
            button.addEventListener("click", MM.toggleMembersPanel);
        }
        updateCount();
    };
})();
