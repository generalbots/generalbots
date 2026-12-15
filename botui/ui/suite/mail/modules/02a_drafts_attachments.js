"use strict";

/* #3483 — attachment persistence shared with the draft snapshot.
 *
 * Files are kept as data URLs when they fit the snapshot budget, so closing or
 * reopening the composer restores the actual attachment, not just its name.
 * A file too large to store is named in the status region instead of silently
 * disappearing.
 *
 * #3779 — a restored chip and the outgoing payload must be the same list.
 * The bytes in the saved data URL are decoded synchronously, so the pending
 * list holds a real File the moment the chip appears; no fetch/debounce window
 * can drop it before Send or the next save. When the draft kept only the file
 * name (server metadata, or a file too large for the snapshot), the chip is
 * rendered as unavailable and a durable placeholder stays in the pending list:
 * Send refuses it by name instead of mailing a message whose visible chip was
 * never attached.
 *
 * #3826 — every composer lifetime owns one attachment collection. Files are
 * stamped with the session and the conversation they were selected for, so a
 * minimized draft can never hand its document to a reply for someone else.
 * A collection from an older session is dropped (with an explicit status)
 * before it can reach the outgoing payload. */

(function () {
    var MAX_ATTACHMENT_BYTES = 1024 * 1024;
    var UNAVAILABLE_ATTRIBUTE = "data-mail-attachment-unavailable";
    var SESSION_GLOBAL = "__mailAttachmentSession";
    var sessionCounter = 0;

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function status(message, kind) {
        var region = document.getElementById("compose-draft-state");
        if (!region) return;
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    /* The status lives in two places: the draft line is durable (a draft save
     * does not overwrite it) and the send line is what the reader sees while
     * the composer is open. */
    function announce(message) {
        status(message, "warning");
        var region = document.getElementById("compose-status");
        if (region) region.textContent = message;
        // A successful send clears the composer status; the notification keeps
        // the explanation visible after the file has been dropped.
        if (typeof window.showNotification === "function") {
            window.showNotification(message, "warning");
        }
    }

    function newSessionId() {
        sessionCounter += 1;
        return "compose-" + Date.now().toString(36) + "-" + sessionCounter;
    }

    function conversationId() {
        var thread = document.getElementById("compose-in-reply-to");
        return thread ? String(thread.value || "").trim() : "";
    }

    function dropMessage(names) {
        var name = names && names.length ? String(names[0] || "") : "";
        return name
            ? mailT(
                "mail-draft-attachment-other-conversation-name",
                "A file from another conversation was not added. Reattach {name} if this message needs it.",
                { name: name }
            )
            : mailT(
                "mail-draft-attachment-other-conversation",
                "A file from another conversation was not added. Reattach the files this message needs."
            );
    }

    function makeSession(existing) {
        var session = {
            id: newSessionId(),
            conversation: conversationId(),
            files: Array.isArray(existing) ? existing : []
        };
        window[SESSION_GLOBAL] = session;
        window.__mailPendingAttachments = session.files;
        return session;
    }

    /* The composer owns one list. A caller that reads or restores before
     * 02_panels_compose has initialised it must get the same array, never a
     * detached copy (#3779). A global array replaced after this session began
     * is not adopted: those entries belong to another lifetime. */
    function activeSession() {
        var session = window[SESSION_GLOBAL];
        if (!session || typeof session !== "object" || !Array.isArray(session.files)) {
            session = makeSession(
                Array.isArray(window.__mailPendingAttachments)
                    ? window.__mailPendingAttachments
                    : []
            );
        }
        if (window.__mailPendingAttachments !== session.files) {
            if (Array.isArray(window.__mailPendingAttachments) &&
                window.__mailPendingAttachments.length === 0) {
                // An explicit reset outside this module starts a fresh list.
                session = makeSession(window.__mailPendingAttachments);
            } else {
                window.__mailPendingAttachments = session.files;
            }
        }
        return session;
    }

    function files() {
        return activeSession().files;
    }

    function stamp(file, session, conversation) {
        if (!file) return file;
        file.__mailAttachmentSession = session.id;
        file.__mailConversation = conversation == null
            ? conversationId()
            : String(conversation);
        return file;
    }

    function removeChip(file) {
        if (file && file.__mailChip && typeof file.__mailChip.remove === "function") {
            file.__mailChip.remove();
        }
    }

    /* Returns only the files this composer may send. A stamped file from a
     * different session or conversation is removed from both the collection and
     * the chip list, and the reader is told why. */
    function claim() {
        var session = activeSession();
        var conversation = conversationId();
        var kept = [];
        var dropped = [];
        session.files.forEach(function (file) {
            if (!file) return;
            var owner = file.__mailAttachmentSession;
            var source = file.__mailConversation;
            if (owner && owner !== session.id) {
                dropped.push(file);
                return;
            }
            if (source !== undefined && String(source) !== conversation) {
                dropped.push(file);
                return;
            }
            kept.push(file);
        });
        if (dropped.length) {
            session.files.length = 0;
            kept.forEach(function (file) { session.files.push(file); });
            dropped.forEach(removeChip);
            announce(dropMessage(dropped.map(function (file) {
                return file && file.name;
            })));
        }
        return session.files.slice();
    }

    function add(items) {
        var session = activeSession();
        var conversation = conversationId();
        session.conversation = conversation;
        (items || []).forEach(function (file) {
            if (!file) return;
            stamp(file, session, conversation);
            session.files.push(file);
            renderAttachmentChip(file);
        });
        return session.files;
    }

    function readDataUrl(file) {
        return new Promise(function (resolve) {
            function describe(dataUrl) {
                resolve({
                    name: file ? file.name : "",
                    type: file ? file.type : "",
                    size: file ? file.size : 0,
                    dataUrl: dataUrl || ""
                });
            }
            if (!file || file.__unavailable || file.size > MAX_ATTACHMENT_BYTES) {
                describe("");
                return;
            }
            var reader = new FileReader();
            reader.onload = function () {
                describe(String(reader.result || ""));
            };
            reader.onerror = function () {
                describe("");
            };
            try {
                reader.readAsDataURL(file);
            } catch (error) {
                // Not a Blob (an unavailable placeholder): its name is kept,
                // the bytes are honestly absent.
                describe("");
            }
        });
    }

    function attachmentMeta() {
        var session = activeSession();
        return Promise.all(claim().map(function (file) {
            return readDataUrl(file).then(function (item) {
                // The snapshot remembers which conversation selected the file;
                // a later restore can refuse to carry it somewhere else.
                item.conversation = file.__mailConversation !== undefined
                    ? String(file.__mailConversation)
                    : conversationId();
                item.session = file.__mailAttachmentSession || session.id;
                return item;
            });
        }));
    }

    function renderAttachmentChip(file) {
        if (typeof window.mailAddAttachmentChip === "function") {
            var chip = window.mailAddAttachmentChip(file);
            if (chip) file.__mailChip = chip;
        }
    }

    function dataUrlMime(dataUrl) {
        var match = /^data:([^;,]+)[;,]/.exec(String(dataUrl || ""));
        return match ? match[1] : "";
    }

    function decodeDataUrl(dataUrl) {
        var source = String(dataUrl || "");
        var comma = source.indexOf(",");
        if (comma < 0) return null;
        var header = source.slice(0, comma);
        var body = source.slice(comma + 1);
        var binary;
        try {
            if (header.indexOf(";base64") >= 0) {
                if (typeof window.atob !== "function") return null;
                binary = window.atob(body);
            } else {
                binary = decodeURIComponent(body);
            }
        } catch (error) {
            return null;
        }
        if (binary == null) return null;
        var bytes = new Uint8Array(binary.length);
        for (var i = 0; i < binary.length; i += 1) {
            bytes[i] = binary.charCodeAt(i) & 0xff;
        }
        return bytes;
    }

    /* data URL -> real File, synchronously. The restored attachment is in the
     * pending list before anything can render, save or send. */
    function fileFromItem(item) {
        var bytes = decodeDataUrl(item.dataUrl);
        if (!bytes) return null;
        if (typeof window.Blob !== "function" || typeof window.File !== "function") return null;
        var type = item.type || dataUrlMime(item.dataUrl) || "application/octet-stream";
        var blob = new window.Blob([bytes], { type: type });
        return new window.File([blob], item.name, { type: type });
    }

    function pendingIndex(pending, item) {
        for (var i = 0; i < pending.length; i += 1) {
            var file = pending[i];
            if (!file || file.name !== item.name) continue;
            var sameSize = Number(file.size || 0) === Number(item.size || 0);
            // Server metadata may omit the byte length; name + either zero is
            // still the same attachment, not a second file.
            if (sameSize || !file.size || !item.size) return i;
        }
        return -1;
    }

    function unavailablePlaceholder(item) {
        return {
            name: item.name,
            type: item.type || "application/octet-stream",
            size: Number(item.size) || 0,
            __unavailable: true
        };
    }

    function removeUnavailableChip(name) {
        var container = document.getElementById("compose-attachments");
        if (!container || !container.children) return;
        Array.prototype.slice.call(container.children).forEach(function (chip) {
            if (chip && chip.dataset && chip.dataset.mailAttachmentUnavailable === name) {
                chip.remove();
            }
        });
    }

    function unavailableChipExists(item) {
        var container = document.getElementById("compose-attachments");
        if (!container || !container.children) return false;
        return Array.prototype.some.call(container.children, function (chip) {
            return chip && chip.dataset &&
                chip.dataset.mailAttachmentUnavailable === item.name;
        });
    }

    /* Explicit UI: the chip itself says the file must be reattached, so the
     * reader never sees a normal-looking chip that Send cannot mail. */
    function renderUnavailableChip(item) {
        if (unavailableChipExists(item)) return;
        var container = document.getElementById("compose-attachments");
        if (!container) return;
        var chip = document.createElement("div");
        chip.className = "attachment-chip is-unavailable";
        chip.setAttribute(UNAVAILABLE_ATTRIBUTE, "1");
        chip.dataset.mailAttachmentUnavailable = item.name;
        var remove = document.createElement("button");
        remove.type = "button";
        remove.textContent = "\u00d7";
        remove.setAttribute(
            "aria-label",
            mailT("mail-remove-attachment", "Remove attachment")
        );
        remove.onclick = function () {
            var pending = files();
            for (var i = pending.length - 1; i >= 0; i -= 1) {
                if (pending[i] && pending[i].name === item.name && pending[i].__unavailable) {
                    pending.splice(i, 1);
                }
            }
            chip.remove();
        };
        var label = document.createElement("span");
        label.textContent = mailT(
            "mail-draft-attachment-reattach",
            "Reattach {name}: the draft keeps the file name only.",
            { name: item.name }
        );
        chip.appendChild(label);
        chip.appendChild(remove);
        container.appendChild(chip);
    }

    function markUnavailable(item) {
        var session = activeSession();
        var pending = session.files;
        var index = pendingIndex(pending, item);
        if (index < 0) {
            pending.push(stamp(unavailablePlaceholder(item), session));
        } else if (!pending[index].__unavailable) {
            // Real bytes are already pending: they win over name-only metadata.
            return;
        }
        renderUnavailableChip(item);
        status(mailT(
            "mail-draft-attachment-reattach",
            "Reattach {name}: the draft keeps the file name only.",
            { name: item.name }
        ), "warning");
    }

    function restore(items) {
        var session = activeSession();
        var pending = session.files;
        var conversation = conversationId();
        var dropped = [];
        (items || []).forEach(function (item) {
            if (!item || !item.name) return;
            // A draft saved for another conversation never contributes its
            // files here. Only an explicit restore of the matching draft (or a
            // server row without conversation metadata) may rehydrate bytes.
            if (item.conversation !== undefined &&
                String(item.conversation) !== conversation) {
                dropped.push(String(item.name));
                return;
            }
            var index = pendingIndex(pending, item);
            if (index >= 0) {
                if (pending[index].__unavailable && item.dataUrl) {
                    var upgraded = fileFromItem(item);
                    if (upgraded) {
                        pending[index] = stamp(upgraded, session, conversation);
                        removeUnavailableChip(item.name);
                        renderAttachmentChip(upgraded);
                    }
                }
                return;
            }
            var file = item.dataUrl ? fileFromItem(item) : null;
            if (!file) {
                markUnavailable(item);
                return;
            }
            pending.push(stamp(file, session, conversation));
            renderAttachmentChip(file);
        });
        if (dropped.length) announce(dropMessage(dropped));
        return { dropped: dropped };
    }

    /* A draft being restored replaces the composer it lands in: stale pending
     * files from the abandoned draft must not travel with it. The new session
     * id makes late reads from the previous composer harmless. */
    function resetAttachments() {
        makeSession([]);
        var container = document.getElementById("compose-attachments");
        if (container && typeof container.replaceChildren === "function") {
            container.replaceChildren();
        } else if (container) {
            while (container.firstChild) container.removeChild(container.firstChild);
        }
        return window[SESSION_GLOBAL].id;
    }

    window.GBMailDraftAttachments = {
        meta: attachmentMeta,
        restore: restore,
        reset: resetAttachments,
        add: add,
        files: files,
        claim: claim,
        sessionId: function () { return activeSession().id; },
        conversation: conversationId
    };
})();
