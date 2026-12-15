(function () {
    "use strict";

    var MM = window.GBMeetMessaging;
    var boxes = new Map();

    function id() {
        return window.crypto && typeof window.crypto.randomUUID === "function"
            ? window.crypto.randomUUID() : String(Date.now()) + "-" + Math.random().toString(16).slice(2);
    }

    function scope(threadRoot) {
        if (!MM.state.roomId || (threadRoot && MM.state.threadRoot !== threadRoot)) return null;
        // The room composer and its eventual default channel are the same
        // draft, including sends started before the channel list arrives.
        var channel = MM.state.channelId || null;
        if (channel === MM.state.defaultChannelId) channel = null;
        return {
            room: MM.state.roomId,
            thread: threadRoot || null,
            channel: channel || null,
            key: "meet:composer:" + JSON.stringify([MM.state.roomId, threadRoot || null, channel || null])
        };
    }

    function persist(box) {
        try {
            if (box.text || box.attachments.length || box.retry) {
                window.localStorage.setItem(box.scope.key, JSON.stringify({
                    text: box.text, revision: box.revision, attachments: box.attachments, retry: box.retry
                }));
            } else {
                window.localStorage.removeItem(box.scope.key);
            }
            return true;
        } catch (error) {
            return false;
        }
    }

    function currentBox(threadRoot) {
        var address = scope(threadRoot);
        if (!address) return null;
        if (boxes.has(address.key)) return boxes.get(address.key);
        var box = {
            scope: address, text: "", revision: "", attachments: [], retry: null,
            inFlight: false, status: "", attachmentStatus: ""
        };
        try {
            var saved = JSON.parse(window.localStorage.getItem(address.key) || "null");
            if (saved) {
                box.text = typeof saved.text === "string" ? saved.text : "";
                box.revision = typeof saved.revision === "string" ? saved.revision : "";
                box.attachments = Array.isArray(saved.attachments) ? saved.attachments : [];
                if (saved.retry && saved.retry.payload && saved.retry.payload.client_message_id) box.retry = saved.retry;
            } else if (!address.channel) {
                box.text = MM.loadDraft(address.room, address.thread);
                if (box.text && persist(box)) MM.clearDraft(address.room, address.thread);
            }
        } catch (error) {
            void error;
        }
        boxes.set(address.key, box);
        return box;
    }

    function elements(isThread) {
        var prefix = isThread ? "mm-thread-" : "mm-";
        return {
            input: document.getElementById(prefix + "input"),
            status: document.getElementById(prefix + "send-status"),
            attachmentStatus: !isThread && document.getElementById("mm-attachment-status"),
            retry: document.getElementById(prefix + "retry-send"),
            discard: document.getElementById(prefix + "discard-send")
        };
    }

    function active(box) {
        var address = scope(box.scope.thread);
        return address && address.key === box.scope.key;
    }

    function paint(box) {
        if (!box || !active(box)) return;
        var view = elements(!!box.scope.thread);
        var canRetry = !!box.retry && !box.inFlight;
        var message = box.status || (canRetry
            ? MM.t("meet-msg-send-unconfirmed", "The last send was not confirmed. Retry it or dismiss it to continue.")
            : "");
        if (view.status && view.status.textContent !== message) view.status.textContent = message;
        var attachmentStatus = box.attachmentStatus || (box.attachments.length
            ? box.attachments.length + " " + MM.t("meet-msg-attachments-ready", "attachment(s) ready") : "");
        if (view.attachmentStatus && view.attachmentStatus.textContent !== attachmentStatus) {
            view.attachmentStatus.textContent = attachmentStatus;
        }
        if (view.retry) view.retry.hidden = !canRetry;
        if (view.discard) view.discard.hidden = !canRetry;
    }

    MM.restoreComposer = function (threadRoot) {
        var box = currentBox(threadRoot);
        if (!box) return;
        var view = elements(!!threadRoot);
        if (view.input) view.input.value = box.text;
        paint(box);
    };

    MM.updateComposerDraft = function (input, threadRoot) {
        var box = currentBox(threadRoot);
        if (!box || box.text === input.value) return;
        box.text = input.value;
        box.revision = id();
        if (!box.inFlight && !box.retry) box.status = "";
        persist(box);
        paint(box);
    };

    function refresh(box) {
        if (!active(box)) return;
        if (typeof MM.loadMentionCount === "function") MM.loadMentionCount();
        var reload = box.scope.thread ? MM.refreshThread().then(function () {
            if (active(box)) return MM.loadMessages();
        }) : MM.loadMessages();
        // A failed reload is not a failed send.
        Promise.resolve(reload).catch(function (error) {
            if (active(box)) MM.setStatus(MM.errorText(error));
        });
    }

    async function deliver(box) {
        if (!box.retry || box.inFlight) return;
        var pending = box.retry;
        box.inFlight = true;
        box.status = MM.t("meet-msg-sending", "Sending…");
        persist(box);
        paint(box);
        try {
            await MM.api("/" + box.scope.room + "/messages", {
                method: "POST",
                body: JSON.stringify(pending.payload)
            });
        } catch (error) {
            box.status = MM.t("meet-msg-send-unconfirmed", "The last send was not confirmed. Retry it or dismiss it to continue.");
            box.inFlight = false;
            paint(box);
            return;
        }

        // Clear only the exact revision accepted by the server. New edits
        // and attachments survive even if the editor switched rooms meanwhile.
        var view = active(box) ? elements(!!box.scope.thread) : null;
        if (view && view.input && view.input.value !== box.text) MM.updateComposerDraft(view.input, box.scope.thread);
        if (box.revision === pending.revision && box.text === pending.text &&
            (!view || !view.input || view.input.value === pending.text)) {
            box.text = "";
            if (view && view.input) view.input.value = "";
        }
        box.attachments = box.attachments.filter(function (reference) {
            return pending.payload.attachments.indexOf(reference) === -1;
        });
        box.retry = null;
        box.inFlight = false;
        box.status = MM.t("meet-msg-sent", "Message sent");
        persist(box);
        paint(box);
        refresh(box);
    }

    MM.submitComposer = function (input, threadRoot) {
        var box = currentBox(threadRoot);
        if (!box) return;
        MM.updateComposerDraft(input, threadRoot);
        if (box.inFlight) {
            box.status = MM.t("meet-msg-send-wait", "Still sending the previous message. This draft stays here.");
            paint(box);
            return;
        }
        if (box.retry) {
            if (box.retry.revision === box.revision) return deliver(box);
            paint(box);
            return;
        }
        var content = box.text.trim();
        if (!content && !box.attachments.length) {
            box.status = MM.t("meet-error-empty-body", "Write a message first");
            paint(box);
            return;
        }
        box.retry = {
            text: box.text,
            revision: box.revision,
            payload: {
                content: content,
                attachments: box.attachments.slice(),
                channel_id: MM.state.channelId || null,
                client_message_id: id(),
                reply_to: box.scope.thread,
                thread_root_id: box.scope.thread
            }
        };
        return deliver(box);
    };

    MM.retryComposer = function (threadRoot) {
        var box = currentBox(threadRoot);
        if (box) return deliver(box);
    };

    MM.dismissComposerRetry = function (threadRoot) {
        var box = currentBox(threadRoot);
        if (!box || box.inFlight) return;
        box.retry = null;
        box.status = "";
        persist(box);
        paint(box);
    };

    MM.uploadFiles = function (files) {
        var box = currentBox(null);
        if (!files || !files.length || !box) return Promise.resolve();
        box.attachmentStatus = MM.t("meet-msg-attachment-uploading", "Uploading…");
        paint(box);
        var bot = window.__INITIAL_BOT_NAME__ || window.__BOT_NAME__ || "default";
        var bucket = bot + ".gbai";
        var jobs = Array.prototype.map.call(files, async function (file) {
            var encoded = await MM.readBase64(file);
            var name = String(file.name || "file").replace(/[^\w.\-]+/g, "_");
            var path = "meet/" + box.scope.room + "/" + id() + "-" + name;
            var response = await fetch("/api/files/write", {
                method: "POST",
                credentials: "same-origin",
                headers: MM.authHeaders({ "Content-Type": "application/json" }),
                body: JSON.stringify({ bucket: bucket, path: path, content: encoded })
            });
            if (!response.ok) throw new Error("upload_refused");
            box.attachments.push(bucket + "/" + path);
            persist(box);
        });
        return Promise.allSettled(jobs).then(function (outcomes) {
            box.attachmentStatus = outcomes.some(function (outcome) { return outcome.status === "rejected"; })
                ? MM.t("meet-msg-attachment-failed", "Upload failed") : "";
            paint(box);
        });
    };
})();
