"use strict";

/* #3483 — attachment persistence shared with the draft snapshot.
 *
 * Files are kept as data URLs when they fit the snapshot budget, so closing or
 * reopening the composer restores the actual attachment, not just its name.
 * A file too large to store is named in the status region instead of silently
 * disappearing. */

(function () {
    var MAX_ATTACHMENT_BYTES = 1024 * 1024;

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function status(message, kind) {
        var region = document.getElementById("compose-draft-state");
        if (!region) return;
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    function files() {
        return Array.isArray(window.__mailPendingAttachments) ? window.__mailPendingAttachments : [];
    }

    function readDataUrl(file) {
        return new Promise(function (resolve) {
            if (!file || file.size > MAX_ATTACHMENT_BYTES) {
                resolve({ name: file ? file.name : "", type: file ? file.type : "", size: file ? file.size : 0, dataUrl: "" });
                return;
            }
            var reader = new FileReader();
            reader.onload = function () {
                resolve({ name: file.name, type: file.type, size: file.size, dataUrl: String(reader.result || "") });
            };
            reader.onerror = function () {
                resolve({ name: file.name, type: file.type, size: file.size, dataUrl: "" });
            };
            reader.readAsDataURL(file);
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

    function restore(items) {
        var pending = files();
        (items || []).forEach(function (item) {
            if (!item || !item.name) return;
            if (!item.dataUrl) {
                status(mailT("mail-draft-attachment-missing", "Reattach {name}: it was too large to keep.", { name: item.name }), "warning");
                return;
            }
            fetch(item.dataUrl)
                .then(function (response) { return response.blob(); })
                .then(function (blob) {
                    var file = new File([blob], item.name, { type: item.type || blob.type });
                    pending.push(file);
                    renderAttachmentChip(file);
                })
                .catch(function () {
                    status(mailT("mail-draft-attachment-missing", "Reattach {name}: it was too large to keep.", { name: item.name }), "warning");
                });
        });
    }


    window.GBMailDraftAttachments = {
        meta: attachmentMeta,
        restore: restore
    };
})();
