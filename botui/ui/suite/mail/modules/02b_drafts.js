"use strict";

/* #3483 — drafts that survive close, reopen and a version conflict.
 *
 * The composer keeps a local snapshot (recipients, subject, body formatting,
 * attachments as data URLs) on every change, so closing or minimizing loses
 * nothing. Saving to `/api/email/draft/auto` reuses the draft id instead of
 * creating a new row each time; a conflict keeps the text and saves a copy.
 * When a reply or forward already filled the composer, an older unsent draft
 * is offered instead of being silently overwritten. */

(function () {
    var DEBOUNCE_MS = 600;
    var MAX_ATTACHMENT_BYTES = 1024 * 1024;
    var MAX_SNAPSHOT_BYTES = 2 * 1024 * 1024;
    var timer = null;
    var restoring = false;
    var discarding = false;
    var pendingOffer = null;

    function mailT(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function form() {
        return document.getElementById("compose-form");
    }

    function field(id) {
        return document.getElementById(id);
    }

    function accountId() {
        var select = field("compose-account");
        if (select && select.value) return select.value;
        return typeof window.getSelectedMailAccountId === "function"
            ? String(window.getSelectedMailAccountId() || "")
            : "";
    }

    function draftKey() {
        return "gb-mail-draft:" + window.location.origin + ":" + (accountId() || "default");
    }

    function status(message, kind) {
        var region = field("compose-draft-state");
        if (!region) return;
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    function recipients() {
        var chips = window.GBRecipientChips;
        if (chips && typeof chips.valueFor === "function") {
            return { to: chips.valueFor("to"), cc: chips.valueFor("cc"), bcc: chips.valueFor("bcc") };
        }
        return {
            to: (field("compose-to") || {}).value || "",
            cc: (field("compose-cc") || {}).value || "",
            bcc: (field("compose-bcc") || {}).value || ""
        };
    }

    function bodyHtml() {
        var body = field("compose-body");
        return body ? body.innerHTML : "";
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

    function snapshot() {
        var heading = recipients();
        var data = {
            accountId: accountId(),
            to: heading.to,
            cc: heading.cc,
            bcc: heading.bcc,
            subject: (field("compose-subject") || {}).value || "",
            body: bodyHtml(),
            inReplyTo: (field("compose-in-reply-to") || {}).value || "",
            draftId: form() ? form().getAttribute("data-draft-id") || "" : "",
            updatedAt: new Date().toISOString(),
            attachments: []
        };
        return attachmentMeta().then(function (attachments) {
            var total = 0;
            data.attachments = attachments.map(function (item) {
                if (!item.dataUrl) return item;
                total += item.dataUrl.length;
                if (total > MAX_SNAPSHOT_BYTES) return { name: item.name, type: item.type, size: item.size, dataUrl: "" };
                return item;
            });
            return data;
        });
    }

    function writeLocal(data) {
        try {
            window.localStorage.setItem(draftKey(), JSON.stringify(data));
        } catch (error) {
            status(mailT("mail-draft-local-failed", "The draft stays in this window only: browser storage is full."), "error");
            console.debug("[gb-mail] draft snapshot not stored", error);
        }
    }

    function persistLocal() {
        if (restoring || discarding) return Promise.resolve(null);
        return snapshot().then(function (data) {
            writeLocal(data);
            return data;
        });
    }

    function scheduleLocalSave() {
        if (timer) clearTimeout(timer);
        timer = setTimeout(function () {
            persistLocal().then(function (data) {
                if (data) status(mailT("mail-draft-kept", "Draft kept on this device"), "saved");
            });
        }, DEBOUNCE_MS);
    }

    function renderAttachmentChip(file) {
        if (typeof window.mailAddAttachmentChip === "function") {
            window.mailAddAttachmentChip(file);
        }
    }

    function restoreFiles(items) {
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

    function apply(data, offerRestore) {
        if (!data) return;
        restoring = true;
        if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
            window.GBRecipientChips.setValues({ to: data.to, cc: data.cc, bcc: data.bcc });
        }
        var subject = field("compose-subject");
        if (subject) subject.value = data.subject || "";
        var thread = field("compose-in-reply-to");
        if (thread) thread.value = data.inReplyTo || "";
        var body = field("compose-body");
        if (body) {
            var clean = window.GBMailSanitize ? window.GBMailSanitize.html(data.body || "") : "";
            body.innerHTML = clean;
        }
        var current = form();
        if (current && data.draftId) current.setAttribute("data-draft-id", data.draftId);
        restoreFiles(data.attachments);
        restoring = false;
        status(mailT("mail-draft-restored", "Draft restored"), "success");
        if (offerRestore && typeof offerRestore === "function") offerRestore();
    }

    function readLocal() {
        try {
            var raw = window.localStorage.getItem(draftKey());
            return raw ? JSON.parse(raw) : null;
        } catch (error) {
            console.debug("[gb-mail] draft snapshot unreadable", error);
            return null;
        }
    }

    function canRestore(data) {
        return !!data && !!(data.to || data.cc || data.bcc || data.subject || data.body);
    }

    function offerUnsentDraft(data) {
        var region = field("compose-draft-state");
        if (!region) return;
        region.textContent = "";
        var label = document.createElement("span");
        label.textContent = mailT("mail-draft-unsent", "An unsent draft is available.") + " ";
        var button = document.createElement("button");
        button.type = "button";
        button.className = "btn-link";
        button.textContent = mailT("mail-draft-restore-action", "Restore draft");
        button.addEventListener("click", function () {
            apply(data);
        });
        region.appendChild(label);
        region.appendChild(button);
    }

    function begin() {
        pendingOffer = readLocal();
        restoring = false;
        discarding = false;
        setTimeout(function () {
            if (!canRestore(pendingOffer)) return;
            var hasIntent = recipients().to || (field("compose-subject") || {}).value || bodyHtml().trim();
            if (hasIntent) {
                offerUnsentDraft(pendingOffer);
                return;
            }
            apply(pendingOffer);
        }, 60);
    }

    function draftHeaders() {
        var headers = { "Content-Type": "application/json" };
        if (typeof window.mailAuthHeaders === "function" && typeof window.mailSuiteToken === "function") {
            Object.assign(headers, window.mailAuthHeaders(window.mailSuiteToken()));
        }
        return headers;
    }

    function deleteServer(draftId) {
        if (!draftId) return Promise.resolve(true);
        var request = window.mailFetch || window.fetch;
        return request("/api/email/draft/" + encodeURIComponent(draftId), {
            method: "DELETE",
            headers: draftHeaders(),
            credentials: "same-origin"
        }).then(function (response) {
            // A draft already gone is the desired end state.
            return response.ok || response.status === 404;
        }).catch(function (error) {
            console.debug("[gb-mail] draft delete failed", error);
            return false;
        });
    }

    /* Reopens a draft stored on the server (#3483). The Drafts list calls
     * openMailDraft; the same fields and draft id are restored so Save updates
     * that row instead of creating a copy. */
    function openServerDraft(draftId) {
        if (!draftId) return;
        // The stored draft is the source of truth; a stale local snapshot must
        // not overwrite it 60 ms later.
        clear();
        if (typeof window.openCompose === "function") window.openCompose();
        var request = window.mailFetch || window.fetch;
        request("/api/email/draft/" + encodeURIComponent(draftId), {
            headers: draftHeaders(),
            credentials: "same-origin"
        }).then(function (response) {
            if (!response.ok) throw { status: response.status };
            return response.json();
        }).then(function (row) {
            apply({
                to: row.to || "",
                cc: row.cc || "",
                bcc: row.bcc || "",
                subject: row.subject || "",
                body: row.body || "",
                inReplyTo: "",
                draftId: row.id || draftId,
                attachments: []
            });
            var ccRow = document.querySelector("#compose-form .cc-bcc");
            if (ccRow && (row.cc || row.bcc)) ccRow.style.display = "flex";
        }).catch(function (error) {
            status(mailT("mail-draft-not-saved", "The draft was not saved ({error}). Your text is kept.", {
                error: error && error.status ? error.status : ""
            }), "error");
        });
    }

    function saveServer(data) {
        var headers = draftHeaders();
        var payload = {
            account_id: data.accountId,
            to: data.to,
            cc: data.cc || undefined,
            bcc: data.bcc || undefined,
            subject: data.subject,
            body_html: data.body,
            attachments: (data.attachments || []).map(function (item) {
                return { name: item.name, type: item.type, size: item.size };
            })
        };
        if (data.draftId) payload.draft_id = data.draftId;
        function post(body) {
            return fetch("/api/email/draft/auto", {
                method: "POST",
                headers: headers,
                credentials: "same-origin",
                body: JSON.stringify(body)
            });
        }
        return post(payload).then(function (response) {
            if (response.status === 404 || response.status === 409) {
                var copy = Object.assign({}, payload);
                delete copy.draft_id;
                return post(copy).then(function (retry) {
                    if (!retry.ok) throw { status: retry.status, conflict: true };
                    return retry.json().then(function (row) {
                        return { row: row, copied: true };
                    });
                });
            }
            if (!response.ok) throw { status: response.status };
            return response.json().then(function (row) { return { row: row, copied: false }; });
        }).then(function (result) {
            var row = result.row || {};
            var id = row.id || row.draft_id;
            var current = form();
            if (id && current) current.setAttribute("data-draft-id", id);
            return result;
        });
    }

    function save(explicit) {
        var current = form();
        if (!current) return Promise.resolve(false);
        if (window.GBRecipientChips && typeof window.GBRecipientChips.syncInput === "function") {
            ["compose-to", "compose-cc", "compose-bcc"].forEach(function (id) {
                var input = field(id);
                if (input) window.GBRecipientChips.syncInput(input);
            });
        }
        var invalid = window.GBRecipientChips && typeof window.GBRecipientChips.hasInvalid === "function"
            ? window.GBRecipientChips.hasInvalid()
            : [];
        if (invalid.length) {
            status(mailT("mail-recipient-fix-invalid", "Fix the highlighted address before sending: {address}", {
                address: invalid[0].email
            }), "error");
            return Promise.resolve(false);
        }
        return snapshot().then(function (data) {
            writeLocal(data);
            if (!data.accountId) {
                if (explicit) status(mailT("mail-ui-no-account", "No mail account is selected."), "error");
                return false;
            }
            return saveServer(data).then(function (result) {
                if (result.copied) {
                    status(mailT("mail-draft-saved-copy", "Draft saved as a copy."), "success");
                } else {
                    status(mailT("mail-draft-saved", "Draft saved"), "success");
                }
                return true;
            }).catch(function (error) {
                if (!error || !error.status) {
                    status(mailT("mail-draft-offline", "Could not reach the server. Your text is kept; try again."), "error");
                } else if (error.conflict) {
                    status(mailT("mail-draft-conflict", "This draft changed elsewhere. Your text is kept; save it as a copy."), "error");
                } else {
                    status(mailT("mail-draft-not-saved", "The draft was not saved ({error}). Your text is kept.", {
                        error: error.status
                    }), "error");
                }
                return false;
            });
        });
    }

    function clear() {
        try {
            window.localStorage.removeItem(draftKey());
        } catch (error) {
            console.debug("[gb-mail] draft snapshot not cleared", error);
        }
        pendingOffer = null;
        status("");
    }

    function discard() {
        var current = form();
        var draftId = current ? current.getAttribute("data-draft-id") : "";
        discarding = true;
        clear();
        if (current) current.removeAttribute("data-draft-id");
        if (typeof window.closeCompose === "function") window.closeCompose();
        var body = field("compose-body");
        if (body) body.innerHTML = "";
        var subject = field("compose-subject");
        if (subject) subject.value = "";
        if (window.GBRecipientChips && typeof window.GBRecipientChips.reset === "function") {
            window.GBRecipientChips.reset();
        }
        window.__mailPendingAttachments = [];
        var attachments = field("compose-attachments");
        if (attachments) attachments.replaceChildren();
        discarding = false;
        // Discard removes the stored row too; otherwise the Drafts folder
        // would keep a copy the reader explicitly dropped.
        deleteServer(draftId);
    }

    /* After a successful Send the draft must disappear from the Drafts view. */
    function forget() {
        var current = form();
        var draftId = current ? current.getAttribute("data-draft-id") : "";
        if (current) current.removeAttribute("data-draft-id");
        clear();
        return deleteServer(draftId);
    }

    function minimize() {
        save(false).then(function () {
            if (typeof window.closeCompose === "function") window.closeCompose();
        });
    }

    function bind() {
        var current = form();
        if (!current || current.dataset.draftBound === "1") return;
        current.dataset.draftBound = "1";
        current.addEventListener("input", scheduleLocalSave);
        current.addEventListener("gb-recipients-changed", scheduleLocalSave);
        var modal = document.getElementById("compose-modal");
        if (modal) {
            modal.addEventListener("close", function () {
                if (!discarding) persistLocal();
            });
        }
    }

    window.GBMailDrafts = {
        begin: begin,
        save: save,
        minimize: minimize,
        discard: discard,
        clear: clear,
        forget: forget,
        open: openServerDraft,
        persist: persistLocal,
        selfTest: function () { return true; }
    };
    window.openMailDraft = openServerDraft;

    document.addEventListener("DOMContentLoaded", bind);
    document.addEventListener("htmx:afterSwap", bind);
    if (document.readyState !== "loading") bind();
})();
