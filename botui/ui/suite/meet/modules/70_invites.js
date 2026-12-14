(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    var byId = function (id) { return document.getElementById(id); };
    var link = byId("meeting-link");
    var share = byId("meet-invite-share");
    var result = byId("meet-invite-created");
    var dialog = byId("invite-modal");
    var error = byId("meet-invite-error");
    if (!link || !dialog) return;

    function room() {
        return byId("room-id-input").value;
    }

    function inviteUrl(key, value) {
        var url = new URL(location.pathname, location.origin);
        url.searchParams.set("app", "meet");
        url.hash = key + "=" + encodeURIComponent(value);
        return url.href;
    }

    function message(err) {
        if (err.code) return MM.errorText(err) + " (" + err.code + ")";
        return MM.t("meet-invite-failed", "Could not create an invitation. Please retry.");
    }

    function clearLink() {
        result.hidden = true;
        share.value = "";
        link.value = room() ? inviteUrl("meetRoom", room()) : "";
    }

    window.clearMeetingInvite = clearLink;

    var list = byId("meet-invite-list");
    async function loadInvites(id) {
        list.replaceChildren();
        try {
            var invites = await MM.api("/" + encodeURIComponent(id) + "/invites");
            if (id !== room()) return;
            list.replaceChildren();
            invites.forEach(function (entry) {
                if (entry.revoked_at || (entry.expires_at && Date.parse(entry.expires_at) <= Date.now()) ||
                    (entry.max_uses != null && entry.uses >= entry.max_uses)) return;
                var item = document.createElement("div");
                item.textContent = entry.role + " · " + entry.uses + "/" + (entry.max_uses || "∞") + " ";
                var revoke = document.createElement("button");
                revoke.type = "button";
                revoke.className = "btn-secondary";
                revoke.textContent = MM.t("meet-msg-revoke", "Revoke");
                revoke.onclick = async function () {
                    revoke.disabled = true;
                    try {
                        await MM.api("/" + encodeURIComponent(id) + "/invites/" + encodeURIComponent(entry.id), { method: "DELETE" });
                        if (id !== room()) return;
                        if (share.dataset.invite === entry.id) clearLink();
                        item.remove();
                    } catch (err) {
                        error.textContent = message(err);
                        revoke.disabled = false;
                    }
                };
                item.appendChild(revoke);
                list.appendChild(item);
            });
        } catch (err) {
            // Live meetings get a messaging room on the owner's first invite.
            if (id === room() && err.status !== 404) list.textContent = message(err);
        }
    }

    window.prepareInviteModal = function () {
        error.textContent = "";
        if (share.dataset.room !== room() || Date.parse(share.dataset.expires) <= Date.now()) clearLink();
        if (room()) loadInvites(room());
    };

    window.copyMeetingLink = async function () {
        if (share.dataset.room !== room()) clearLink();
        if (!link.value) return;
        try {
            await navigator.clipboard.writeText(link.value);
            if (window.showToast) window.showToast(MM.t("meet-link-copied", "Link copied"));
        } catch (err) {
            if (!dialog.open) dialog.showModal();
            link.select();
            error.textContent = MM.t("meet-copy-manually", "Copy the selected link manually.");
        }
    };

    window.sendMeetingInvite = async function () {
        var id = room();
        var button = dialog.querySelector('button[type="submit"]');
        if (button.disabled) return;
        if (!id) {
            error.textContent = MM.t("meet-join-room-first", "Join a room first");
            return;
        }
        error.textContent = "";
        button.disabled = true;
        try {
            var invite = await MM.api("/" + encodeURIComponent(id) + "/invites", {
                method: "POST",
                body: JSON.stringify({
                    invite_type: "link",
                    role: byId("meet-invite-role").value,
                    expires_in_seconds: Number(byId("meet-invite-expiry").value),
                    max_uses: Number(byId("meet-invite-uses").value)
                })
            });
            if (!invite || !invite.token || invite.conversation_id !== id) throw new Error();
            if (id !== room()) return;
            share.dataset.room = id;
            share.dataset.invite = invite.id;
            share.dataset.expires = invite.expires_at;
            link.value = share.value = inviteUrl("meetInvite", invite.token);
            result.hidden = false;
            dialog.close();
            if (window.showToast) window.showToast(MM.t("meet-invite-created", "Invite created"));
        } catch (err) {
            error.textContent = message(err);
        } finally {
            button.disabled = false;
        }
    };

    // A shared URL opens the existing join prompt. Redeem only on explicit
    // submit so a preview or a cancelled dialog cannot consume a one-use link.
    var params = new URLSearchParams(location.hash.slice(1));
    var token = params.get("meetInvite");
    var code = byId("meeting-code");
    if (!code || !(token || params.get("meetRoom"))) return;
    history.replaceState(history.state, "", location.pathname + location.search);
    code.value = token ? MM.t("meet-invitation", "Invitation") : params.get("meetRoom");
    code.readOnly = !!token;
    var join = byId("join-modal");
    join.showModal();
    if (!token) return;
    function reset() {
        token = null;
        code.value = "";
        code.readOnly = false;
        byId("meet-join-error").textContent = "";
    }
    join.addEventListener("close", reset, { once: true });
    code.form.addEventListener("submit", async function (event) {
        if (!token) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        var submit = code.form.querySelector('button[type="submit"]');
        if (submit.disabled) return;
        submit.disabled = true;
        try {
            var accepted = await MM.api("/invites/accept", {
                method: "POST", body: JSON.stringify({ token: token })
            });
            if (!accepted || !accepted.conversation_id) throw new Error();
            if (!join.open || !token) return;
            reset();
            code.value = accepted.conversation_id;
            code.form.requestSubmit();
        } catch (err) {
            byId("meet-join-error").textContent = message(err);
        } finally {
            submit.disabled = false;
        }
    }, true);
})();
