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
 * never attached. */

(function () {
    var MAX_ATTACHMENT_BYTES = 1024 * 1024;
    var UNAVAILABLE_ATTRIBUTE = "data-mail-attachment-unavailable";

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function status(message, kind) {
        var region = document.getElementById("compose-draft-state");
        if (!region) return;
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    /* The composer owns one list. A caller that reads or restores before
     * 02_panels_compose has initialised it must get the same array, never a
     * detached copy (#3779). */
    function files() {
        if (!Array.isArray(window.__mailPendingAttachments)) {
            window.__mailPendingAttachments = [];
        }
        return window.__mailPendingAttachments;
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
        return Promise.all(files().map(readDataUrl));
    }

    function renderAttachmentChip(file) {
        if (typeof window.mailAddAttachmentChip === "function") {
            window.mailAddAttachmentChip(file);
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
        var pending = files();
        var index = pendingIndex(pending, item);
        if (index < 0) {
            pending.push(unavailablePlaceholder(item));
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
        var pending = files();
        (items || []).forEach(function (item) {
            if (!item || !item.name) return;
            var index = pendingIndex(pending, item);
            if (index >= 0) {
                if (pending[index].__unavailable && item.dataUrl) {
                    var upgraded = fileFromItem(item);
                    if (upgraded) {
                        pending[index] = upgraded;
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
            pending.push(file);
            renderAttachmentChip(file);
        });
    }

    /* A draft being restored replaces the composer it lands in: stale pending
     * files from the abandoned draft must not travel with it. */
    function resetAttachments() {
        window.__mailPendingAttachments = [];
        var container = document.getElementById("compose-attachments");
        if (container && typeof container.replaceChildren === "function") {
            container.replaceChildren();
        } else if (container) {
            while (container.firstChild) container.removeChild(container.firstChild);
        }
    }

    window.GBMailDraftAttachments = {
        meta: attachmentMeta,
        restore: restore,
        reset: resetAttachments
    };
})();
