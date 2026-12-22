(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    var lastFailedSend = null;
    var revision = 0;
    var uploads = new Set();

    MM.composerKey = function () {
        return JSON.stringify([revision, MM.sessionKey(), MM.state.roomId, MM.state.channelId,
            window.__INITIAL_BOT_NAME__ || window.__BOT_NAME__]);
    };

    MM.clearStagedFiles = function () {
        revision++;
        uploads.forEach(function (controller) { controller.abort(); });
        uploads.clear();
        MM.state.pendingAttachments = [];
        var file = document.getElementById("mm-file");
        if (file) file.value = "";
    };

    MM.clearPendingSend = function () {
        lastFailedSend = null;
        MM.clearStagedFiles();
    };

    function sameReferences(left, right) {
        if (left.length !== right.length) return false;
        for (var i = 0; i < left.length; i += 1) {
            if (left[i] !== right[i]) return false;
        }
        return true;
    }

    function restoreFailedText(roomId, threadRoot, content) {
        if (roomId !== MM.state.roomId) return;
        if (threadRoot && MM.state.threadRoot !== threadRoot) return;
        var input = document.getElementById(threadRoot ? "mm-thread-input" : "mm-input");
        if (!input || input.value) return;
        input.value = content;
        input.focus();
    }

    /**
     * Submits one explicit send. Returns whether the submission was accepted;
     * an in-flight send never consumes the next draft and a failed send can be
     * retried under the same client id, so no message is lost or duplicated.
     */
    MM.send = function (text, threadRoot, replyTo) {
        var content = (text || "").trim();
        var attachments = threadRoot ? [] : MM.state.pendingAttachments.slice();
        var draftThread = threadRoot || null;
        if (!content && !attachments.length) {
            MM.setStatus(MM.t("meet-error-empty-body", "Write a message first"));
            return Promise.resolve(false);
        }
        if (MM.state.sending) {
            MM.setStatus(
                MM.t(
                    "meet-msg-send-wait",
                    "Still sending the previous message. This draft stays here."
                )
            );
            return Promise.resolve(false);
        }
        var roomId = MM.state.roomId;
        var channel = MM.state.channelId || null;
        var account = MM.sessionKey();
        var submittedDraft = MM.loadDraft(roomId, draftThread, channel);
        var retrying =
            lastFailedSend &&
            lastFailedSend.roomId === roomId &&
            lastFailedSend.account === account && lastFailedSend.payload.channel_id === channel &&
            lastFailedSend.payload.reply_to === (replyTo || null) &&
            lastFailedSend.threadRoot === draftThread &&
            lastFailedSend.payload.content === content &&
            sameReferences(lastFailedSend.payload.attachments, attachments);
        var payload = {
            content: content,
            attachments: attachments,
            channel_id: MM.state.channelId || null,
            client_message_id: retrying
                ? lastFailedSend.payload.client_message_id
                : makeClientId(),
            reply_to: replyTo || null,
            thread_root_id: threadRoot || null
        };
        var send = {};
        MM.state.inFlightSend = send;
        MM.state.sending = true;
        MM.setStatus(MM.t("meet-msg-sending", "Sending…"));
        return MM.api("/" + roomId + "/messages", {
            method: "POST",
            body: JSON.stringify(payload)
        })
            .then(function () {
                if (account !== MM.sessionKey()) return false;
                lastFailedSend = null;
                if (MM.loadDraft(roomId, draftThread, channel) === submittedDraft) {
                    MM.clearDraft(roomId, draftThread, channel);
                }
                if (roomId !== MM.state.roomId) return null;
                if (channel !== (MM.state.channelId || null)) return null;
                MM.state.pendingAttachments = MM.state.pendingAttachments.filter(
                    function (reference) { return attachments.indexOf(reference) === -1; }
                );
                MM.setStatus(MM.t("meet-msg-sent", "Message sent"));
                MM.loadMentionCount();
                var active = MM.composerKey();
                var reload = threadRoot && MM.state.threadRoot === threadRoot
                    ? MM.refreshThread() : Promise.resolve();
                // A failed list refresh cannot turn an accepted post into a retry.
                return reload.then(function () {
                    if (active === MM.composerKey()) return MM.loadMessages();
                }).catch(function (error) {
                    if (active === MM.composerKey()) MM.setStatus(MM.errorText(error));
                });
            }, function (error) {
                if (account !== MM.sessionKey()) return false;
                if (MM.loadDraft(roomId, draftThread, channel) === submittedDraft) {
                    MM.saveDraft(roomId, draftThread, content, channel);
                }
                lastFailedSend = {
                    account: account, roomId: roomId, threadRoot: draftThread, payload: payload
                };
                if (roomId === MM.state.roomId && channel === (MM.state.channelId || null)) {
                    restoreFailedText(roomId, draftThread, content);
                    MM.setStatus(MM.errorText(error));
                }
                return false;
            })
            .then(function (accepted) { return accepted !== false; })
            .finally(function () {
                if (MM.state.inFlightSend !== send) return;
                MM.state.inFlightSend = null;
                MM.state.sending = false;
            });
    };

    function makeClientId() {
        if (window.crypto && typeof window.crypto.randomUUID === "function") {
            return window.crypto.randomUUID();
        }
        return String(Date.now()) + "-" + Math.random().toString(16).slice(2);
    }

    MM.uploadFiles = function (files) {
        if (!files || !files.length || !MM.state.roomId) return Promise.resolve();
        var active = MM.composerKey();
        var room = MM.state.roomId;
        var controller = new AbortController();
        uploads.add(controller);
        MM.setStatus(MM.t("meet-msg-attachment-uploading", "Uploading…"));
        var bot = window.__INITIAL_BOT_NAME__ || window.__BOT_NAME__ || "default";
        var bucket = bot + ".gbai";
        var jobs = Array.prototype.map.call(files, function (file) {
            return MM.readBase64(file).then(function (encoded) {
                if (active !== MM.composerKey()) return;
                var safeName = String(file.name || "file").replace(/[^\w.\-]+/g, "_");
                var path = "meet/" + room + "/" + makeClientId() + "-" + safeName;
                return MM.request("/api/files/write", {
                    method: "POST", signal: controller.signal,
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify({ bucket: bucket, path: path, content: encoded })
                }).then(function (response) {
                    if (!response.ok) throw new Error("upload_refused");
                    if (active === MM.composerKey()) MM.state.pendingAttachments.push(bucket + "/" + path);
                });
            });
        });
        return Promise.allSettled(jobs)
            .then(function (results) {
                if (active !== MM.composerKey()) return;
                if (results.some(function (result) { return result.status === "rejected"; })) {
                    MM.setStatus(MM.t("meet-msg-attachment-failed", "Upload failed"));
                    return;
                }
                MM.setStatus(
                    MM.state.pendingAttachments.length +
                        " " +
                        MM.t("meet-msg-attachments-ready", "attachment(s) ready")
                );
            })
            .finally(function () { uploads.delete(controller); });
    };
})();
