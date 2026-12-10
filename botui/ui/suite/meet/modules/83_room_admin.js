/* Meet — persistent room surfaces (#3147).
 *
 * Discovery, join requests, invites, settings writes, ownership transfer,
 * archive and audit all live here because they share the same server contract:
 * `GET /discover` and the `/:id/{settings,members,invites,join-requests,
 * ownership,archive,audit}` routes under `/api/meet/conversations`.
 *
 * The UI is deliberately a thin client: it hides a control when the caller's
 * role cannot use it, but the server re-checks every action, so hiding is not
 * the security boundary.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    var NIL = "00000000-0000-0000-0000-000000000000";

    function t(key, fallback) {
        return MM.t(key, fallback);
    }

    function esc(value) {
        return MM.escape(value);
    }

    function canManage(room) {
        var role = MM.myRole ? MM.myRole(room) : "";
        return role === "owner" || role === "moderator";
    }

    function isOwner(room) {
        return MM.myRole ? MM.myRole(room) === "owner" : false;
    }

    function myId() {
        var me = MM.state.me;
        return me ? me.user_id || me.id || me.sub || "" : "";
    }

    function status(node, text) {
        if (node) node.textContent = text || "";
    }

    function node(tag, className, text) {
        var item = document.createElement(tag);
        if (className) item.className = className;
        if (text != null) item.textContent = text;
        return item;
    }

    function apiError(error) {
        return MM.errorText(error);
    }

    // ---------------------------------------------------------------------
    // Discovery
    // ---------------------------------------------------------------------

    function discoveryShell() {
        return (
            '<div class="mm-panel-head">' +
            '<strong class="mm-panel-title" data-i18n="meet-msg-discover">Discover rooms</strong>' +
            '<button type="button" class="mm-icon-btn" id="mm-discover-close" ' +
            'aria-label="' + esc(t("meet-msg-close", "Close")) + '">&times;</button>' +
            "</div>" +
            '<form class="mm-discover" id="mm-discover-form">' +
            '<label class="mm-create-row"><span data-i18n="meet-msg-search">Search</span>' +
            '<input type="search" id="mm-discover-query" autocomplete="off" ' +
            'placeholder="' + esc(t("meet-msg-search", "Search rooms")) + '" /></label>' +
            "</form>" +
            '<div class="mm-discover-results" id="mm-discover-results"></div>' +
            '<div class="mm-settings-section">' +
            '<label class="mm-settings-label" for="mm-invite-token">' +
            esc(t("meet-msg-invite-have", "Have an invite link?")) + "</label>" +
            '<input type="text" id="mm-invite-token" autocomplete="off" ' +
            'placeholder="' + esc(t("meet-msg-invite-token", "Paste invite token")) + '" />' +
            '<button type="button" class="mm-btn" id="mm-invite-accept">' +
            esc(t("meet-msg-invite-accept", "Accept invite")) + "</button>" +
            "</div>" +
            '<p class="mm-create-error" id="mm-discover-error" role="status" aria-live="polite"></p>'
        );
    }

    function discoveryEl() {
        return document.getElementById("mm-discover-slot");
    }

    function renderDiscover(rooms) {
        var list = document.getElementById("mm-discover-results");
        if (!list) return;
        list.innerHTML = "";
        if (!rooms.length) {
            list.appendChild(node("p", "mm-empty", t("meet-msg-no-rooms", "No public rooms found")));
            return;
        }
        rooms.forEach(function (room) {
            var row = node("div", "mm-discover-row");
            row.dataset.roomId = room.id;
            var main = node("div", "mm-member-main");
            main.appendChild(node("strong", "mm-member-name", room.name));
            var meta = [room.member_count + " " + t("meet-msg-members-label", "members")];
            if (room.join_policy === "request") meta.push(t("meet-msg-join-request", "Request to join"));
            if (room.join_policy === "invite") meta.push(t("meet-msg-join-invite", "Invite only"));
            if (room.description) meta.push(room.description);
            main.appendChild(node("span", "mm-member-joined", meta.join(" \u00B7 ")));
            row.appendChild(main);

            var action = node("button", "mm-btn");
            if (room.is_member) {
                action.textContent = t("meet-msg-open", "Open");
                action.addEventListener("click", function () {
                    MM.selectRoom(room.id);
                });
            } else if (room.request_pending) {
                action.textContent = t("meet-msg-request-pending", "Request pending");
                action.disabled = true;
            } else {
                action.textContent = room.join_policy === "request"
                    ? t("meet-msg-join-request", "Request to join")
                    : t("meet-msg-join", "Join");
                action.addEventListener("click", function () {
                    action.disabled = true;
                    MM.api("/" + room.id + "/join", {
                        method: "POST",
                        body: JSON.stringify({ user_id: NIL })
                    })
                        .then(function (result) {
                            var err = document.getElementById("mm-discover-error");
                            status(err, (result && result.message) || t("meet-msg-joined", "You joined the room"));
                            return MM.loadRooms();
                        })
                        .then(function () {
                            MM.selectRoom(room.id);
                            renderDiscover([]);
                        })                        .catch(function (error) {
                            action.disabled = false;
                            status(document.getElementById("mm-discover-error"), apiError(error));
                        });
                });
            }
            row.appendChild(action);
            list.appendChild(row);
        });
    }

    function loadDiscover(query) {
        var list = document.getElementById("mm-discover-results");
        if (list) list.setAttribute("aria-busy", "true");
        return MM.api("/discover?query=" + encodeURIComponent(query || ""))
            .then(function (rooms) {
                if (list) list.removeAttribute("aria-busy");
                renderDiscover(Array.isArray(rooms) ? rooms : []);
            })
            .catch(function (error) {
                if (list) list.removeAttribute("aria-busy");
                status(document.getElementById("mm-discover-error"), apiError(error));
            });
    }

    MM.toggleDiscover = function () {
        var slot = discoveryEl();
        if (!slot) return;
        if (slot.dataset.open === "1") {
            slot.dataset.open = "0";
            slot.innerHTML = "";
            return;
        }
        slot.dataset.open = "1";
        slot.innerHTML = discoveryShell();
        var close = document.getElementById("mm-discover-close");
        if (close) {
            close.addEventListener("click", function () {
                MM.toggleDiscover();
            });
        }
        var form = document.getElementById("mm-discover-form");
        if (form) {
            form.addEventListener("submit", function (event) {
                event.preventDefault();
                var input = document.getElementById("mm-discover-query");
                loadDiscover(input ? input.value.trim() : "");
            });
        }
        var accept = document.getElementById("mm-invite-accept");
        if (accept) {
            accept.addEventListener("click", function () {
                var input = document.getElementById("mm-invite-token");
                var token = input ? input.value.trim() : "";
                if (!token) return;
                accept.disabled = true;
                MM.api("/invites/" + encodeURIComponent(token) + "/accept", {
                    method: "POST",
                    body: "{}"
                })
                    .then(function (result) {
                        status(document.getElementById("mm-discover-error"),
                            t("meet-msg-joined", "You joined the room") + " " + result.name);
                        return MM.loadRooms();
                    })
                    .then(function () {
                        MM.toggleDiscover();
                    })
                    .catch(function (error) {
                        accept.disabled = false;
                        status(document.getElementById("mm-discover-error"), apiError(error));
                    });
            });
        }
        loadDiscover("");
    };

    // ---------------------------------------------------------------------
    // Settings / membership administration
    // ---------------------------------------------------------------------

    function settingsValue(value) {
        return value == null ? "" : String(value);
    }

    function adminShell(room) {
        var manage = canManage(room);
        var html =
            '<div id="mm-admin-sections">' +
            '<div class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + esc(t("meet-msg-settings-admin", "Room administration")) + "</strong>";
        if (!manage) {
            html += '<p class="mm-hint">' +
                esc(t("meet-msg-settings-readonly", "Only the owner or a moderator can change these settings.")) +
                "</p></div></div>";
            return html;
        }
        html +=
            '<form id="mm-settings-form" class="mm-settings-form">' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-name", "Name")) +
            '<input type="text" id="mm-set-name" maxlength="120" value="' + esc(settingsValue(room.name)) + '" /></label>' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-topic", "Topic")) +
            '<input type="text" id="mm-set-topic" maxlength="300" value="' + esc(settingsValue(room.description)) + '" /></label>' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-settings-visibility", "Visibility")) +
            '<select id="mm-set-visibility"><option value="public">' + esc(t("meet-msg-settings-visibility-public", "Public")) +
            '</option><option value="private">' + esc(t("meet-msg-private", "Private")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-join-policy", "Join policy")) +
            '<select id="mm-set-join"><option value="open">' + esc(t("meet-msg-join-open", "Open")) +
            '</option><option value="request">' + esc(t("meet-msg-join-request", "Request to join")) +
            '</option><option value="invite">' + esc(t("meet-msg-join-invite", "Invite only")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-who-post", "Who can post")) +
            '<select id="mm-set-post"><option value="everyone">' + esc(t("meet-msg-everyone", "Everyone")) +
            '</option><option value="moderator">' + esc(t("meet-msg-moderators", "Moderators only")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-who-invite", "Who can invite")) +
            '<select id="mm-set-invite"><option value="everyone">' + esc(t("meet-msg-everyone", "Everyone")) +
            '</option><option value="moderator">' + esc(t("meet-msg-moderators", "Moderators only")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-who-channels", "Who can create channels")) +
            '<select id="mm-set-channel"><option value="everyone">' + esc(t("meet-msg-everyone", "Everyone")) +
            '</option><option value="moderator">' + esc(t("meet-msg-moderators", "Moderators only")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-retention", "Retention (days, blank = keep)")) +
            '<input type="number" id="mm-set-retention" min="0" value="' +
            esc(room.retention_days == null ? "" : room.retention_days) + '" /></label>' +
            '<button type="submit" class="mm-btn">' + esc(t("meet-msg-save", "Save settings")) + "</button>" +
            "</form>" +
            '<p class="mm-settings-status" id="mm-settings-form-status" role="status" aria-live="polite"></p>' +
            "</div>";

        html +=
            '<div class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + esc(t("meet-msg-invites", "Invites")) + "</strong>" +
            '<div class="mm-settings-form">' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-role", "Role")) +
            '<select id="mm-invite-role"><option value="member">' + esc(t("meet-msg-role-member", "Member")) +
            '</option><option value="moderator">' + esc(t("meet-msg-role-moderator", "Moderator")) +
            '</option><option value="guest">' + esc(t("meet-msg-role-guest", "Guest")) + "</option></select></label>" +
            '<label class="mm-settings-label">' + esc(t("meet-msg-expires", "Expires in (seconds)")) +
            '<input type="number" id="mm-invite-expiry" min="1" value="3600" /></label>' +
            '<label class="mm-settings-label">' + esc(t("meet-msg-max-uses", "Maximum uses")) +
            '<input type="number" id="mm-invite-uses" min="1" value="1" /></label>' +
            '<button type="button" class="mm-btn" id="mm-invite-create">' +
            esc(t("meet-msg-invite-create", "Create invite link")) + "</button>" +
            "</div>" +
            '<div id="mm-invite-result"></div>' +
            '<ul class="mm-member-list" id="mm-invite-list"></ul>' +
            "</div>";

        html +=
            '<div class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + esc(t("meet-msg-join-requests", "Join requests")) + "</strong>" +
            '<button type="button" class="mm-btn-link" id="mm-join-load">' +
            esc(t("meet-msg-refresh", "Refresh")) + "</button>" +
            '<ul class="mm-member-list" id="mm-join-list"></ul>' +
            "</div>";

        if (isOwner(room)) {
            html +=
                '<div class="mm-settings-section">' +
                '<strong class="mm-panel-title">' + esc(t("meet-msg-ownership", "Ownership")) + "</strong>" +
                '<label class="mm-settings-label">' + esc(t("meet-msg-transfer-to", "Transfer to")) +
                '<select id="mm-transfer-user"></select></label>' +
                '<button type="button" class="mm-btn" id="mm-transfer-btn">' +
                esc(t("meet-msg-transfer", "Transfer ownership")) + "</button>" +
                '<button type="button" class="mm-btn mm-danger" id="mm-archive-btn">' +
                esc(t("meet-msg-archive", "Archive room")) + "</button>" +
                "</div>";
        }

        html +=
            '<div class="mm-settings-section">' +
            '<strong class="mm-panel-title">' + esc(t("meet-msg-audit", "Audit")) + "</strong>" +
            '<button type="button" class="mm-btn-link" id="mm-audit-load">' +
            esc(t("meet-msg-refresh", "Refresh")) + "</button>" +
            '<ul class="mm-member-list" id="mm-audit-list"></ul>' +
            "</div></div>";
        return html;
    }

    function setSelect(id, value) {
        var select = document.getElementById(id);
        if (select) select.value = value == null ? "" : String(value);
    }

    function bindSettings(room) {
        setSelect("mm-set-visibility", room.visibility || (room.is_private ? "private" : "public"));
        setSelect("mm-set-join", room.join_policy || "open");
        setSelect("mm-set-post", room.post_policy || "everyone");
        setSelect("mm-set-invite", room.invite_policy || "moderator");
        setSelect("mm-set-channel", room.channel_policy || "moderator");

        var form = document.getElementById("mm-settings-form");
        if (form) {
            form.addEventListener("submit", function (event) {
                event.preventDefault();
                var body = {
                    name: valueOf("mm-set-name"),
                    description: valueOf("mm-set-topic"),
                    visibility: valueOf("mm-set-visibility"),
                    join_policy: valueOf("mm-set-join"),
                    post_policy: valueOf("mm-set-post"),
                    invite_policy: valueOf("mm-set-invite"),
                    channel_policy: valueOf("mm-set-channel")
                };
                var retention = valueOf("mm-set-retention");
                if (retention === "") body.clear_retention = true;
                else body.retention_days = parseInt(retention, 10);
                MM.api("/" + room.id + "/settings", {
                    method: "PATCH",
                    body: JSON.stringify(body)
                })
                    .then(function (saved) {
                        replaceRoom(saved);
                        status(document.getElementById("mm-settings-form-status"),
                            t("meet-msg-settings-saved", "Settings saved"));
                        MM.openSettings();
                    })
                    .catch(function (error) {
                        status(document.getElementById("mm-settings-form-status"), apiError(error));
                    });
            });
        }

        bindInvites(room);
        bindJoinRequests(room);
        if (isOwner(room)) bindOwner(room);
        bindAudit(room);
    }

    function valueOf(id) {
        var input = document.getElementById(id);
        return input ? String(input.value || "").trim() : "";
    }

    function replaceRoom(saved) {
        if (!saved || !saved.id) return;
        var found = false;
        MM.state.rooms = (MM.state.rooms || []).map(function (room) {
            if (String(room.id) === String(saved.id)) {
                found = true;
                return saved;
            }
            return room;
        });
        if (!found) MM.state.rooms.push(saved);
    }

    function bindInvites(room) {
        var create = document.getElementById("mm-invite-create");
        if (create) {
            create.addEventListener("click", function () {
                create.disabled = true;
                var body = {
                    invite_type: "link",
                    role: valueOf("mm-invite-role") || "member",
                    expires_in_seconds: parseInt(valueOf("mm-invite-expiry") || "3600", 10),
                    max_uses: parseInt(valueOf("mm-invite-uses") || "1", 10)
                };
                MM.api("/" + room.id + "/invites", {
                    method: "POST",
                    body: JSON.stringify(body)
                })
                    .then(function (invite) {
                        var box = document.getElementById("mm-invite-result");
                        if (box) {
                            box.innerHTML = "";
                            box.appendChild(node("p", "mm-hint",
                                t("meet-msg-invite-created", "Invite link (copies as token)")));
                            var input = document.createElement("input");
                            input.type = "text";
                            input.readOnly = true;
                            input.value = invite.token;
                            input.id = "mm-new-invite-token";
                            box.appendChild(input);
                        }
                        loadInvites(room);
                    })
                    .catch(function (error) {
                        status(document.getElementById("mm-settings-form-status"), apiError(error));
                    })
                    .then(function () {
                        create.disabled = false;
                    });
            });
        }
        loadInvites(room);
    }

    function loadInvites(room) {
        var list = document.getElementById("mm-invite-list");
        if (!list) return;
        MM.api("/" + room.id + "/invites")
            .then(function (invites) {
                list.innerHTML = "";
                (invites || []).forEach(function (invite) {
                    var item = node("li", "mm-member-row");
                    var main = node("div", "mm-member-main");
                    main.appendChild(node("span", "mm-member-name",
                        invite.invite_type + " \u00B7 " + invite.role));
                    main.appendChild(node("span", "mm-member-joined",
                        (invite.uses || 0) + "/" + (invite.max_uses == null ? "\u221E" : invite.max_uses) +
                        (invite.revoked_at ? " \u00B7 " + t("meet-msg-revoked", "revoked") : "")));
                    item.appendChild(main);
                    if (!invite.revoked_at) {
                        var revoke = node("button", "mm-btn-link", t("meet-msg-revoke", "Revoke"));
                        revoke.addEventListener("click", function () {
                            MM.api("/" + room.id + "/invites/" + invite.id, { method: "DELETE" })
                                .then(function () { loadInvites(room); })
                                .catch(function (error) {
                                    status(document.getElementById("mm-settings-form-status"), apiError(error));
                                });
                        });
                        item.appendChild(revoke);
                    }
                    list.appendChild(item);
                });
            })
            .catch(function (error) {
                status(document.getElementById("mm-settings-form-status"), apiError(error));
            });
    }

    function bindJoinRequests(room) {
        var load = document.getElementById("mm-join-load");
        if (load) {
            load.addEventListener("click", function () {
                loadJoinRequests(room);
            });
        }
        loadJoinRequests(room);
    }

    function loadJoinRequests(room) {
        var list = document.getElementById("mm-join-list");
        if (!list) return;
        MM.api("/" + room.id + "/join-requests?status=pending")
            .then(function (requests) {
                list.innerHTML = "";
                if (!requests || !requests.length) {
                    list.appendChild(node("li", "mm-empty", t("meet-msg-no-requests", "No pending requests")));
                    return;
                }
                requests.forEach(function (request) {
                    var item = node("li", "mm-member-row");
                    var main = node("div", "mm-member-main");
                    main.appendChild(node("span", "mm-member-name",
                        request.display_name || request.email || request.user_id));
                    main.appendChild(node("span", "mm-member-joined", request.message || ""));
                    item.appendChild(main);
                    ["approve", "deny"].forEach(function (decision) {
                        var button = node("button", "mm-btn-link",
                            decision === "approve"
                                ? t("meet-msg-approve", "Approve")
                                : t("meet-msg-deny", "Deny"));
                        button.addEventListener("click", function () {
                            MM.api("/" + room.id + "/join-requests/" + request.id + "/" + decision, {
                                method: "POST",
                                body: "{}"
                            })
                                .then(function () {
                                    loadJoinRequests(room);
                                    return MM.loadRooms();
                                })
                                .catch(function (error) {
                                    status(document.getElementById("mm-settings-form-status"), apiError(error));
                                });
                        });
                        item.appendChild(button);
                    });
                    list.appendChild(item);
                });
            })
            .catch(function (error) {
                list.innerHTML = "";
                list.appendChild(node("li", "mm-empty", apiError(error)));
            });
    }

    function bindOwner(room) {
        var select = document.getElementById("mm-transfer-user");
        if (select) {
            (MM.state.members || []).forEach(function (member) {
                if (String(member.user_id) === String(myId())) return;
                var option = document.createElement("option");
                option.value = member.user_id;
                option.textContent = member.display_name || member.username || member.user_id;
                select.appendChild(option);
            });
        }
        var transfer = document.getElementById("mm-transfer-btn");
        if (transfer) {
            transfer.addEventListener("click", function () {
                var target = valueOf("mm-transfer-user");
                if (!target) return;
                transfer.disabled = true;
                MM.api("/" + room.id + "/ownership", {
                    method: "POST",
                    body: JSON.stringify({ user_id: target })
                })
                    .then(function () {
                        return MM.loadMembers();
                    })
                    .then(function () {
                        MM.openSettings();
                        MM.setStatus(t("meet-msg-transfer-done", "Ownership transferred"));
                    })
                    .catch(function (error) {
                        transfer.disabled = false;
                        status(document.getElementById("mm-settings-form-status"), apiError(error));
                    });
            });
        }
        var archive = document.getElementById("mm-archive-btn");
        if (archive) {
            archive.addEventListener("click", function () {
                if (archive.dataset.confirming !== "1") {
                    archive.dataset.confirming = "1";
                    archive.textContent = t("meet-msg-archive-confirm", "Click again to archive");
                    return;
                }
                MM.api("/" + room.id + "/archive", { method: "POST", body: "{}" })
                    .then(function () {
                        MM.state.rooms = (MM.state.rooms || []).filter(function (other) {
                            return other.id !== room.id;
                        });
                        MM.state.roomId = null;
                        MM.closeSettings();
                        MM.renderRooms();
                        MM.setStatus(t("meet-msg-archived", "Room archived; history is retained"));
                        if (MM.state.rooms.length) MM.selectRoom(MM.state.rooms[0].id);
                    })
                    .catch(function (error) {
                        status(document.getElementById("mm-settings-form-status"), apiError(error));
                    });
            });
        }
    }

    function bindAudit(room) {
        var load = document.getElementById("mm-audit-load");
        if (!load) return;
        load.addEventListener("click", function () {
            var list = document.getElementById("mm-audit-list");
            MM.api("/" + room.id + "/audit?limit=100")
                .then(function (entries) {
                    list.innerHTML = "";
                    (entries || []).forEach(function (entry) {
                        var item = node("li", "mm-member-row");
                        var main = node("div", "mm-member-main");
                        main.appendChild(node("span", "mm-member-name", entry.action));
                        main.appendChild(node("span", "mm-member-joined",
                            (entry.actor_id || "") + " \u2192 " + (entry.target_user_id || "")));
                        item.appendChild(main);
                        list.appendChild(item);
                    });
                })
                .catch(function (error) {
                    list.innerHTML = "";
                    list.appendChild(node("li", "mm-empty", apiError(error)));
                });
        });
    }

    var baseOpenSettings = MM.openSettings;
    MM.openSettings = function () {
        var result = baseOpenSettings.apply(MM, arguments);
        var panel = document.getElementById("mm-settings-panel");
        var room = MM.roomById(MM.state.roomId);
        if (!panel || !room || panel.hidden) return result;
        var old = document.getElementById("mm-admin-sections");
        if (old) old.remove();
        panel.insertAdjacentHTML("beforeend", adminShell(room));
        if (canManage(room)) bindSettings(room);
        return result;
    };

    // Opening another room must not leave the discovery panel over it.
    var baseSelectRoom = MM.selectRoom;
    MM.selectRoom = function () {
        var slot = discoveryEl();
        if (slot && slot.dataset.open === "1") {
            slot.dataset.open = "0";
            slot.innerHTML = "";
        }
        return baseSelectRoom.apply(MM, arguments);
    };
})();
