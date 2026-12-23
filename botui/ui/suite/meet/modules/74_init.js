(function () {
    "use strict";

    var MM = window.GBMeetMessaging;

    /**
     * One submission path for Enter, Send and both composers. The editor is
     * cleared only for the snapshot that was actually accepted; an Enter that
     * arrives while the previous message is in flight keeps the new text.
     */
    function bindComposer(isThread) {
        var prefix = isThread ? "mm-thread-" : "mm-";
        var form = document.getElementById(prefix + "composer");
        var input = document.getElementById(prefix + "input");
        if (!form || !input) return;
        function thread() {
            return isThread ? MM.state.threadRoot : null;
        }
        function submit(event) {
            if (event) event.preventDefault();
            if (isThread && !thread()) return;
            if (MM.state.sending) {
                MM.setStatus(
                    MM.t(
                        "meet-msg-send-wait",
                        "Still sending the previous message. This draft stays here."
                    )
                );
                input.focus();
                return;
            }
            var text = input.value;
            if (!MM.state.roomId || (!(text || "").trim() && (isThread || !MM.state.pendingAttachments.length))) {
                MM.setStatus(MM.t("meet-error-empty-body", "Write a message first"));
                return;
            }
            input.value = "";
            MM.send(text, thread(), thread());
        }
        form.addEventListener("submit", submit);
        input.addEventListener("input", function () {
            if (isThread && !thread()) return;
            MM.saveDraft(MM.state.roomId, thread(), input.value);
            if (!isThread) MM.suggestMentions(input);
        });
        input.addEventListener("keydown", function (event) {
            if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
            event.preventDefault();
            if (event.repeat) return;
            submit(event);
        });
    }

    function bindAttachments() {
        var file = document.getElementById("mm-file");
        var attach = document.getElementById("mm-attach");
        if (!attach || !file) return;
        var picker = null;
        attach.addEventListener("click", function () {
            if (!MM.state.roomId) return;
            picker = MM.composerKey();
            file.click();
        });
        file.addEventListener("change", function () {
            if (picker === MM.composerKey()) MM.uploadFiles(file.files);
            picker = null;
            file.value = "";
        });
    }

    function bindSearch() {
        var input = document.getElementById("mm-search");
        var close = document.getElementById("mm-close-search");
        if (input) {
            input.addEventListener("keydown", function (event) {
                if (event.key === "Enter") {
                    event.preventDefault();
                    MM.runSearch(input.value);
                }
                if (event.key === "Escape") MM.closeSearch();
            });
        }
        if (close) close.addEventListener("click", MM.closeSearch);
    }

    function hideMentionMenu(event) {
        var menu = document.getElementById("mm-mention-menu");
        var input = document.getElementById("mm-input");
        if (!menu || menu.hidden) return;
        if (menu.contains(event.target) || event.target === input) return;
        menu.hidden = true;
    }

    function applyMailFollowupPayload(payload) {
        if (!payload || !payload.fromMail) return;
        var token = String(payload.actionId || payload.fromMail) + ":" + String(payload.title || "");
        if (window.__gbMeetFollowupApplied === token) return;
        window.__gbMeetFollowupApplied = token;
        var active = MM.sessionKey();
        var target = document.getElementById("create-modal");
        window.setTimeout(function () {
            if (!target || active !== MM.sessionKey() || target !== document.getElementById("create-modal")) return;
            if (typeof window.showModal === "function") window.showModal("create-modal");
            var modal = document.getElementById("create-modal");
            if (!modal) return;
            var title = document.getElementById("meeting-title");
            if (title) title.value = payload.title || "Follow-up from email";
            var desc = document.getElementById("meeting-description");
            if (desc && window.GBMailFollowup && typeof window.GBMailFollowup.contextDescription === "function") {
                desc.value = window.GBMailFollowup.contextDescription(payload);
            }
            var form = modal.querySelector("form");
            if (form && window.GBMailFollowup && typeof window.GBMailFollowup.attachReview === "function") {
                window.GBMailFollowup.attachReview(form, payload, "meet");
            }
        }, 160);
    }
    window.__gbMeetApplyMailFollowup = applyMailFollowupPayload;
    if (window.GBMailFollowup && typeof window.GBMailFollowup.onReady === "function") {
        window.GBMailFollowup.onReady("meet", applyMailFollowupPayload);
    }

    var root = document.getElementById("meet-messaging-root");
    var owner;
    function currentOwner() {
        return JSON.stringify([window.__GB_SESSION__?.user_id, window.__GB_SESSION__?.bot_id]);
    }

    function start() {
        if (!root || root !== document.getElementById("meet-messaging-root") || MM.state.mounted) return;
        owner = currentOwner();
        MM.mount();
        if (!document.getElementById("meet-messaging")) return;
        if (typeof MM.initCallBar === "function") MM.initCallBar();
        bindComposer(false);
        bindComposer(true);
        bindAttachments();
        var close = document.getElementById("mm-thread-close");
        if (close) close.addEventListener("click", MM.closeThread);
        bindSearch();
        document.addEventListener("click", hideMentionMenu);
        var active = MM.sessionKey();
        MM.loadIdentity()
            .then(function () {
                if (active !== MM.sessionKey()) return;
                return MM.loadRooms();
            })
            .then(function () {
                if (active !== MM.sessionKey()) return;
                MM.loadMentionCount();
                if (typeof MM.startAttention === "function") MM.startAttention();
                if (typeof MM.redeemPendingLink === "function") MM.redeemPendingLink();
            })
            .catch(function (error) {
                if (active === MM.sessionKey() && root.isConnected) MM.setStatus(MM.errorText(error));
            });
    }

    MM.detachMenu?.();
    MM.detachMenu = function () { document.removeEventListener("click", hideMentionMenu); };
    if (MM.onSessionReady) window.removeEventListener("gb:session:ready", MM.onSessionReady);
    var onReady = MM.onSessionReady = function (event) {
        if (!root?.isConnected || root !== document.getElementById("meet-messaging-root")) {
            window.removeEventListener("gb:session:ready", onReady);
            document.removeEventListener("click", hideMentionMenu);
            return;
        }
        if (MM.state.mounted && (owner !== currentOwner() || !event.detail?.authenticated)) MM.endLogin();
        if (event.detail?.authenticated) start();
    };
    window.addEventListener("gb:session:ready", onReady);
    var generation = MM.loginGeneration;
    Promise.resolve(window.GBSession?.ready).then(function () {
        if (MM.onSessionReady === onReady && generation === MM.loginGeneration) start();
    });
})();
