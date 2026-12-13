(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    if (!MM) return;

    var POLL_MS = 15000;
    var state = {
        call: null,
        waiting: [],
        timer: null,
        poll: null,
        busy: false,
        link: null
    };
    MM.callState = state;

    function el(id) {
        return document.getElementById(id);
    }
    function t(key, fallback) {
        return MM.t(key, fallback);
    }
    function meId() {
        var me = MM.state.me;
        if (!me) return "";
        return String(me.user_id || me.id || me.sub || "");
    }

    MM.callPath = function (suffix) {
        return "/" + MM.state.roomId + "/calls" + suffix;
    };
    MM.callStatus = function (text, isError) {
        var node = el("mm-call-status");
        if (!node) return;
        node.textContent = text || "";
        node.classList.toggle("is-error", !!isError);
    };

    function isParticipant() {
        var call = state.call;
        if (!call) return false;
        var mine = meId();
        return (call.participants || []).some(function (participant) {
            return String(participant.user_id) === mine && participant.status === "joined";
        });
    }
    function roomModerator() {
        var mine = meId();
        return (MM.state.members || []).some(function (member) {
            return (
                String(member.user_id) === mine &&
                (member.role === "owner" || member.role === "moderator" || member.role === "admin")
            );
        });
    }
    MM.callIsHost = function () {
        if (!state.call) return false;
        return String(state.call.host_id) === meId() || roomModerator();
    };

    MM.callTemplate = function () {
        return (
            '<div class="mm-call-head">' +
            '<span class="mm-call-dot" id="mm-call-dot" aria-hidden="true"></span>' +
            '<span id="mm-call-title" data-i18n="meet-call-title">Call</span>' +
            '<span class="mm-call-timer" id="mm-call-timer" hidden></span>' +
            "</div>" +
            '<div class="mm-call-actions">' +
            '<select id="mm-call-policy" class="mm-call-policy" data-i18n-aria-label="meet-call-policy">' +
            '<option value="open" data-i18n="meet-call-policy-open">Open</option>' +
            '<option value="invite" data-i18n="meet-call-policy-invite">Invite only</option>' +
            '<option value="waiting_room" data-i18n="meet-call-policy-waiting">Waiting room</option>' +
            "</select>" +
            '<button type="button" class="mm-btn" id="mm-call-start" data-i18n="meet-call-start">Start call</button>' +
            '<button type="button" class="mm-btn" id="mm-call-join" data-i18n="meet-call-join" hidden>Join</button>' +
            '<button type="button" class="mm-btn" id="mm-call-leave" data-i18n="meet-call-leave" hidden>Leave</button>' +
            '<button type="button" class="mm-btn" id="mm-call-end" data-i18n="meet-call-end" hidden>End for all</button>' +
            '<button type="button" class="mm-btn-link" id="mm-call-link" data-i18n="meet-call-link" hidden>Copy join link</button>' +
            '<label class="mm-call-consent" id="mm-call-consent-wrap" hidden>' +
            '<input type="checkbox" id="mm-call-consent" />' +
            '<span data-i18n="meet-call-recording-consent">Everyone is informed this call is recorded</span>' +
            "</label>" +
            '<button type="button" class="mm-btn-link" id="mm-call-record" data-i18n="meet-call-recording-start" hidden>Record</button>' +
            '<button type="button" class="mm-btn-link" id="mm-call-transcript" data-i18n="meet-call-transcript" hidden>Transcript</button>' +
            "</div>" +
            '<input type="text" class="mm-call-link-field" id="mm-call-link-field" readonly hidden />' +
            '<div class="mm-call-waiting" id="mm-call-waiting" hidden></div>' +
            '<p class="mm-call-status" id="mm-call-status" role="status" aria-live="polite"></p>'
        );
    };

    MM.initCallBar = function () {
        if (el("mm-call")) return;
        var messages = el("mm-messages");
        if (!messages || !messages.parentNode) return;
        var section = document.createElement("section");
        section.className = "mm-call";
        section.id = "mm-call";
        section.setAttribute("aria-label", t("meet-call-title", "Call"));
        section.setAttribute("data-i18n-aria-label", "meet-call-title");
        section.innerHTML = MM.callTemplate();
        messages.parentNode.insertBefore(section, messages);
        if (window.__gbI18nShared && window.__gbI18nShared.translatePage) {
            window.__gbI18nShared.translatePage(section);
        }
        bindLifecycle();
        if (typeof MM.bindCallMedia === "function") MM.bindCallMedia();
        startPolling();
    };

    function on(id, handler) {
        var node = el(id);
        if (node) node.addEventListener("click", handler);
    }
    function bindLifecycle() {
        on("mm-call-start", startCall);
        on("mm-call-join", joinCall);
        on("mm-call-leave", leaveCall);
        on("mm-call-end", endCall);
    }

    MM.loadCall = function () {
        if (!MM.state.roomId || !el("mm-call")) return Promise.resolve(null);
        var roomId = MM.state.roomId;
        return MM.api("/" + roomId + "/calls/active")
            .then(function (call) {
                if (roomId !== MM.state.roomId) return null;
                state.call = call || null;
                MM.callRender();
                return typeof MM.loadWaiting === "function" ? MM.loadWaiting() : [];
            })
            .catch(function (error) {
                state.call = null;
                MM.callRender();
                MM.callStatus(MM.errorText(error), true);
                return null;
            });
    };

    MM.callRender = function () {
        var call = state.call;
        var start = el("mm-call-start");
        if (!start) return;
        var host = MM.callIsHost();
        var participant = isParticipant();
        var policy = el("mm-call-policy");
        start.hidden = !!call;
        if (policy) policy.hidden = !!call;
        var join = el("mm-call-join");
        var leave = el("mm-call-leave");
        var end = el("mm-call-end");
        var link = el("mm-call-link");
        if (join) join.hidden = !call || participant;
        if (leave) leave.hidden = !call || !participant;
        if (end) end.hidden = !call || !host;
        if (link) link.hidden = !call;
        var dot = el("mm-call-dot");
        if (dot) {
            var recordingLive = call && call.recording && call.recording.status === "recording";
            dot.classList.toggle("is-live", !!call && !recordingLive);
            dot.classList.toggle("is-recording", !!recordingLive);
        }
        var title = el("mm-call-title");
        if (title) {
            title.textContent = call
                ? t("meet-call-active", "Call in progress")
                : t("meet-call-none", "No call in progress");
        }
        if (typeof MM.renderCallMedia === "function") MM.renderCallMedia();
        if (typeof MM.renderWaiting === "function") MM.renderWaiting();
        if (typeof MM.runCallTimer === "function") MM.runCallTimer();
    };

    function startCall() {
        if (!MM.state.roomId || state.busy) return;
        state.busy = true;
        MM.callStatus(t("meet-call-joining", "Starting the call…"));
        var policy = el("mm-call-policy");
        MM.api("/" + MM.state.roomId + "/calls/start", {
            method: "POST",
            body: JSON.stringify({ join_policy: policy ? policy.value : "open" })
        })
            .then(function () {
                return joinCall();
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
            })
            .then(function () {
                state.busy = false;
            });
    }

    function joinCall() {
        if (!MM.state.roomId) return Promise.resolve(null);
        var pending = pendingLink();
        var body = pending.token ? { link: pending.token } : {};
        return MM.api("/" + MM.state.roomId + "/calls/join", {
            method: "POST",
            body: JSON.stringify(body)
        })
            .then(function (view) {
                MM.callStatus(
                    view && view.outcome === "waiting"
                        ? t("meet-call-waiting", "Waiting for the host to admit you")
                        : t("meet-call-joined", "You joined the call")
                );
                return MM.loadCall();
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
                return null;
            });
    }

    function leaveCall() {
        if (!MM.state.roomId) return;
        MM.api("/" + MM.state.roomId + "/calls/leave", { method: "POST", body: "{}" })
            .then(function () {
                MM.callStatus(t("meet-call-left", "You left the call"));
                return MM.loadCall();
            })
            .catch(function (error) {
                MM.callStatus(MM.errorText(error), true);
            });
    }

    function endCall() {
        var call = state.call;
        if (!call) return;
        var question = t("meet-call-end-confirm", "End the call for everyone?");
        var asked = (window.GBModal && typeof window.GBModal.confirm === "function")
            ? window.GBModal.confirm(question, { destructive: true })
            : Promise.resolve(window.confirm(question));
        asked.then(function (confirmed) {
            if (!confirmed) return;
            MM.api(MM.callPath("/" + call.id + "/end"), { method: "POST", body: "{}" })
                .then(function () {
                    MM.callStatus(t("meet-call-ended", "Call ended"));
                    return MM.loadCall();
                })
                .catch(function (error) {
                    MM.callStatus(MM.errorText(error), true);
                });
        });
    }

    function pendingLink() {
        try {
            var params = new URLSearchParams(window.location.search);
            return {
                room: params.get("room"),
                call: params.get("call"),
                token: params.get("callLink")
            };
        } catch (error) {
            void error;
            return { room: null, call: null, token: null };
        }
    }

    MM.redeemPendingLink = function () {
        var pending = pendingLink();
        if (!pending.token || !pending.room) return Promise.resolve(null);
        if (!MM.roomById(pending.room)) {
            MM.callStatus(t("meet-error-unknown-room", "Room not found"), true);
            return Promise.resolve(null);
        }
        return MM.selectRoom(pending.room).then(function () {
            return joinCall();
        });
    };

    function startPolling() {
        if (state.poll) clearInterval(state.poll);
        state.poll = setInterval(function () {
            if (document.hidden || !MM.state.roomId) return;
            MM.loadCall();
        }, POLL_MS);
    }

    var originalSelect = MM.selectRoom;
    MM.selectRoom = function (roomId) {
        var result = originalSelect.apply(this, arguments);
        if (el("mm-call")) {
            state.call = null;
            state.link = null;
            state.waiting = [];
            MM.callRender();
            // Members load after the messages, and the host badge depends on
            // the caller's room role, so the call bar refreshes once the room
            // selection settled.
            if (result && typeof result.then === "function") {
                result.then(function () {
                    return MM.loadCall();
                });
            } else {
                MM.loadCall();
            }
        }
        return result;
    };
})();
