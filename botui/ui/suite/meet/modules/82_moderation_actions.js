/* Meet — moderation action on other people's messages (#3152).
 *
 * The delete route already allows `author || can_moderate()`
 * (`botmeet/src/conversation_messages.rs:354`), but the message action row only
 * offered Delete to the author (`72_messages.js` `isMine`). This module adds the
 * moderator path: when the caller is owner or moderator of the room (role read
 * from `GET /:id/members` by `79_members.js`) a message written by someone else
 * gains a two-step Remove button. The server is still the gate: a refusal
 * answers 403 with `error_code = not_author`
 * (`conversation_errors.rs:92,132-136`) and the UI shows that refusal instead of
 * pretending the action worked.
 *
 * There is no reason field on the delete route (the handler takes no body) and
 * no audit read route, so the confirmation, the action and the tombstone are all
 * the surface can offer today.
 */
(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    function isMine(message) {
        var me = MM.state.me || null;
        var id = me ? me.user_id || me.id || me.sub : "";
        return !!id && message && String(message.sender_id) === String(id);
    }

    /** Moderator delete of a message written by somebody else. */
    MM.removeForeignMessage = function (message) {
        if (!message || !MM.state.roomId) return Promise.resolve();
        return new Promise(function (resolve) {
            window.GBModal.prompt(
                MM.t("meet-msg-mod-reason", "Reason for removing this message"),
                "",
                function (reason) {
                    if (reason === null) { resolve(); return; }
                    resolve(MM.api("/" + MM.state.roomId + "/messages/" + message.id + "/delete", {
                        method: "POST",
                        body: JSON.stringify({ reason: reason || "moderation" })
                    })
                        .then(function (result) {
                            var files = result && result.retained_attachments;
                            var text = files && files.length
                                ? MM.t("meet-msg-files-retained", "Files kept in Drive after the delete")
                                : MM.t("meet-msg-mod-removed-ok", "Message removed");
                            // The panel is rebuilt from the reloaded messages, so the status
                            // is written after the reload instead of being wiped by it.
                            return MM.loadMessages().then(function () {
                                if (typeof MM.setModerationStatus === "function") {
                                    MM.setModerationStatus(text);
                                }
                                MM.setStatus(text);
                            });
                        })
                        .catch(function (error) {
                            var text = error && error.status === 403
                                ? MM.t(
                                    "meet-error-mod-refused",
                                    "Only the room owner or a moderator can remove someone else's message"
                                )
                                : MM.errorText(error);
                            if (typeof MM.setModerationStatus === "function") MM.setModerationStatus(text);
                            MM.setStatus(text);
                        }));
                }
            );
        });
    };

    function removeAction(message) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "mm-btn-link mm-danger mm-mod-remove";
        button.textContent = MM.t("meet-msg-mod-remove", "Remove");
        button.addEventListener("click", function () {
            if (button.dataset.armed !== "1") {
                button.dataset.armed = "1";
                button.textContent = MM.t("meet-msg-mod-remove-confirm", "Remove for everyone?");
                return;
            }
            button.disabled = true;
            MM.removeForeignMessage(message);
        });
        return button;
    }

    var baseMessageItem = MM.messageItem;
    if (typeof baseMessageItem === "function") {
        MM.messageItem = function (message) {
            var item = baseMessageItem.apply(MM, arguments);
            if (!message || message.is_deleted || isMine(message)) return item;
            if (typeof MM.canModerate !== "function" || !MM.canModerate()) return item;
            var actions = item.querySelector(".mm-actions");
            if (!actions) return item;
            actions.appendChild(removeAction(message));
            return item;
        };
    }
})();
