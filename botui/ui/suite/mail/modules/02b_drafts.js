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
    var MAX_SNAPSHOT_BYTES = 2 * 1024 * 1024;
    var timer = null;
    var restoring = false;
    var discarding = false;
    var closingAfterDurableSave = false;
    var pendingOffer = null;
    var offerShown = false;
    var cachedAttachments = null;
    var serverSaved = false;
    var explicitSaving = false;
    var minimized = false;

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
        /* #3829 — an unsent-draft offer lives in this region. An autosave or
         * explicit-save status must never replace it, or the affordance
         * disappears before the reader can choose. Keep the offer and write
         * the status beside it. */
        if (offerShown) {
            var note = typeof region.querySelector === "function"
                ? region.querySelector(".mail-draft-note")
                : null;
            if (!note) {
                note = document.createElement("span");
                note.className = "mail-draft-note";
                region.appendChild(note);
            }
            note.textContent = message || "";
            note.dataset.kind = kind || "";
            region.dataset.kind = kind || "";
            return;
        }
        region.textContent = message || "";
        region.dataset.kind = kind || "";
    }

    /* #3763 — a quota/unavailable-storage failure is not a "kept" status.
     * Show the real state and a retry action that only succeeds when the
     * snapshot is actually written. The composer content is never touched. */
    function showLocalFailure() {
        status(mailT(
            "mail-draft-local-failed",
            "Draft not kept on this device: the browser storage write failed. Your text stays in this window."
        ), "error");
        var region = field("compose-draft-state");
        if (!region) return;
        var retry = document.createElement("button");
        retry.type = "button";
        retry.className = "btn-link";
        retry.setAttribute("data-mail-draft-retry", "1");
        retry.textContent = mailT("action-retry", "Retry");
        retry.addEventListener("click", retryLocalSave);
        region.appendChild(retry);
    }

    function reportLocal(result) {
        if (!result) return;
        // #4282 — an explicit server save owns the status while it is running,
        // and a persisted server draft must not be described as device-only.
        if (explicitSaving) return;
        if (result.stored) {
            if (serverSaved) {
                status(mailT("mail-draft-saved", "Draft saved"), "success");
            } else {
                status(mailT("mail-draft-kept", "Draft kept on this device"), "saved");
            }
        } else {
            showLocalFailure();
        }
    }

    function retryLocalSave() {
        persistLocal().then(reportLocal);
    }

    function committedTo() {
        var chips = window.GBRecipientChips;
        if (chips && typeof chips.valueFor === "function") return chips.valueFor("to");
        return (field("compose-to") || {}).value || "";
    }

    /* #3828 — the editable recipient model (chips + typed text) is kept by
     * 02e_drafts_recipients.js; `to`/`cc`/`bcc` stay the delivery projection. */

    function bodyHtml() {
        var body = field("compose-body");
        return body ? body.innerHTML : "";
    }

    function files() {
        return Array.isArray(window.__mailPendingAttachments) ? window.__mailPendingAttachments : [];
    }

    function ensureClientDraftKey() {
        var current = form();
        var key = current && typeof current.getAttribute === "function"
            ? current.getAttribute("data-client-draft-key") || "" : "";
        if (key) return key;
        try {
            if (window.crypto && typeof window.crypto.randomUUID === "function") {
                key = "cdk-" + window.crypto.randomUUID();
            }
        } catch (error) { key = ""; }
        if (!key) {
            key = "cdk-" + Date.now().toString(36) + "-" +
                Math.random().toString(36).slice(2, 12) + Math.random().toString(36).slice(2, 8);
        }
        if (current && typeof current.setAttribute === "function") {
            current.setAttribute("data-client-draft-key", key);
        }
        return key;
    }

    function textLength(node) {
        if (!node) return 0;
        if (node.nodeType === 3) return String(node.nodeValue || "").length;
        var list = node.childNodes || node.children || [];
        var total = 0;
        for (var i = 0; i < list.length; i += 1) total += textLength(list[i]);
        return total;
    }

    function offsetWithin(root, node, offset) {
        var total = 0;
        var found = false;
        function walk(current) {
            if (found || !current) return;
            if (current === node) {
                if (current.nodeType === 3) {
                    total += Math.min(Number(offset) || 0, String(current.nodeValue || "").length);
                } else {
                    var kids = current.childNodes || current.children || [];
                    var stop = Math.min(Number(offset) || 0, kids.length);
                    for (var i = 0; i < stop; i += 1) total += textLength(kids[i]);
                }
                found = true;
                return;
            }
            if (current.nodeType === 3) {
                total += String(current.nodeValue || "").length;
                return;
            }
            var list = current.childNodes || current.children || [];
            for (var j = 0; j < list.length; j += 1) walk(list[j]);
        }
        walk(root);
        return found ? total : -1;
    }

    function locateOffset(root, offset) {
        var remaining = Math.max(0, Number(offset) || 0);
        function walk(node) {
            if (!node) return null;
            if (node.nodeType === 3) {
                var len = String(node.nodeValue || "").length;
                if (remaining <= len) return { node: node, offset: remaining };
                remaining -= len;
                return null;
            }
            var list = node.childNodes || node.children || [];
            for (var i = 0; i < list.length; i += 1) {
                var found = walk(list[i]);
                if (found) return found;
            }
            return null;
        }
        return walk(root) || { node: root, offset: 0 };
    }

    function captureSelection() {
        var body = field("compose-body");
        if (!body) return { start: null, end: null };
        try {
            var selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            if (!selection || !selection.rangeCount) return { start: null, end: null };
            var range = selection.getRangeAt(0);
            if (!range || !body.contains(range.startContainer) || !body.contains(range.endContainer)) {
                return { start: null, end: null };
            }
            return {
                start: offsetWithin(body, range.startContainer, range.startOffset),
                end: offsetWithin(body, range.endContainer, range.endOffset)
            };
        } catch (error) {
            return { start: null, end: null };
        }
    }

    function restoreSelection(body, data) {
        if (!body || !data || typeof data.caretStart !== "number" ||
            typeof data.caretEnd !== "number") return false;
        try {
            var start = locateOffset(body, data.caretStart);
            var end = locateOffset(body, data.caretEnd);
            var range = document.createRange();
            range.setStart(start.node, start.offset);
            range.setEnd(end.node, end.offset);
            var selection = typeof window.getSelection === "function" ? window.getSelection() : null;
            if (!selection) return false;
            if (typeof selection.removeAllRanges === "function") selection.removeAllRanges();
            selection.addRange(range);
            return true;
        } catch (error) {
            return false;
        }
    }

    function captureFilters() {
        var filters = {};
        var ids = ["filter-unread", "filter-has-attachment", "filter-from", "filter-date"];
        ids.forEach(function (id) {
            var el = field(id);
            if (!el) return;
            filters[id] = el.type === "checkbox" ? !!el.checked : String(el.value || "");
        });
        if (window.GBMailSearch && typeof window.GBMailSearch.state === "function") {
            try { filters.search = window.GBMailSearch.state(); } catch (error) { /* ignore */ }
        }
        return filters;
    }

    function restoreFilters(filters) {
        if (!filters || typeof filters !== "object") return;
        ["filter-unread", "filter-has-attachment", "filter-from", "filter-date"].forEach(function (id) {
            var el = field(id);
            if (!el || !Object.prototype.hasOwnProperty.call(filters, id)) return;
            if (el.type === "checkbox") el.checked = !!filters[id];
            else el.value = String(filters[id] || "");
        });
    }

    function snapshotData(attachments) {
        var draft = window.GBMailDraftRecipients.capture();
        var heading = window.GBMailDraftRecipients.project(draft);
        var body = field("compose-body");
        var compose = field("compose-form");
        var selection = captureSelection();
        return {
            accountId: accountId(),
            // The delivery projection: valid committed chips only. The editable
            // state below is what a restored draft shows, not what Send uses.
            to: heading.to,
            cc: heading.cc,
            bcc: heading.bcc,
            recipients: draft,
            subject: (field("compose-subject") || {}).value || "",
            body: bodyHtml(),
            inReplyTo: (field("compose-in-reply-to") || {}).value || "",
            draftId: form() ? form().getAttribute("data-draft-id") || "" : "",
            clientDraftKey: ensureClientDraftKey(),
            caretStart: selection.start,
            caretEnd: selection.end,
            scrollTop: body ? Number(body.scrollTop) || 0 : 0,
            formScrollTop: compose ? Number(compose.scrollTop) || 0 : 0,
            filters: captureFilters(),
            updatedAt: new Date().toISOString(),
            attachments: attachments || []
        };
    }

    function limitAttachments(attachments) {
        var total = 0;
        return attachments.map(function (item) {
            if (!item.dataUrl) return item;
            total += item.dataUrl.length;
            if (total > MAX_SNAPSHOT_BYTES) return { name: item.name, type: item.type, size: item.size, dataUrl: "" };
            return item;
        });
    }

    /* #3828 — a pagehide, visibilitychange or rotation cannot wait for the
     * debounce nor for FileReader. Reuse the attachment bytes already read by
     * the last snapshot and never carry a file that is no longer pending. */
    function attachmentsSync() {
        var cached = Array.isArray(cachedAttachments) ? cachedAttachments : [];
        return files().map(function (item) {
            for (var i = 0; i < cached.length; i += 1) {
                var candidate = cached[i];
                if (candidate && candidate.name === item.name &&
                    Number(candidate.size || 0) === Number(item.size || 0)) {
                    return candidate;
                }
            }
            return { name: item.name || "", type: item.type || "", size: Number(item.size) || 0, dataUrl: "" };
        });
    }

    function snapshotSync() {
        return snapshotData(attachmentsSync());
    }

    function snapshot() {
        return window.GBMailDraftAttachments.meta().then(function (attachments) {
            var data = snapshotData(limitAttachments(attachments));
            cachedAttachments = data.attachments;
            return data;
        });
    }

    function writeLocal(data) {
        try {
            window.localStorage.setItem(draftKey(), JSON.stringify(data));
            return true;
        } catch (error) {
            // Callers must not treat the in-memory snapshot as a durable copy.
            console.debug("[gb-mail] draft snapshot not stored", error);
            return false;
        }
    }

    function persistLocal() {
        if (restoring || discarding) return Promise.resolve(null);
        return snapshot().then(function (data) {
            return { data: data, stored: writeLocal(data) };
        });
    }

    /* #3828 — rotation, backgrounding or a page hide cannot wait for the
     * debounce. This writes the exact current state (including the address
     * still being typed) before the page can go away. */
    function flushLocal() {
        if (restoring || discarding || offerPending()) return null;
        if (!composeIsOpen() && !composerHasWork()) return null;
        var data = snapshotSync();
        return { data: data, stored: writeLocal(data) };
    }

    function composeIsOpen() {
        var modal = field("compose-modal");
        if (!modal) return false;
        if (typeof modal.open === "boolean") return modal.open;
        return !!(modal.hasAttribute && modal.hasAttribute("open"));
    }

    /* #3829 — while an older unsent draft is offered, the composer may already
     * hold a reply. Autosaving it would rewrite the snapshot the offer points
     * at (and the recipient chips dispatch gb-recipients-changed as the reply
     * fills), so no local snapshot is written until the reader decides. */
    function offerPending() {
        return !!pendingOffer;
    }

    /* #3828 — the address still being typed is work too. Without it a composer
     * holding nothing but a partial address was treated as empty, so the
     * closing guard below could skip the snapshot that keeps that text. A chip
     * that is invalid (blur committed it) is also work: it needs correction. */
    function recipientWork() {
        var model = window.GBMailDraftRecipients;
        if (!model || typeof model.capture !== "function") return false;
        var state = model.capture() || {};
        if (typeof model.hasWork === "function") return !!model.hasWork(state);
        return ["to", "cc", "bcc"].some(function (name) {
            return String((state[name] || {}).pending || "").trim().length > 0;
        });
    }

    function composerHasWork() {
        var subject = field("compose-subject");
        var body = field("compose-body");
        var attachments = window.__mailPendingAttachments;
        return !!(
            recipientWork() ||
            (subject && String(subject.value || "").trim()) ||
            (body && String(body.innerHTML || "").trim()) ||
            (Array.isArray(attachments) && attachments.length)
        );
    }

    function scheduleLocalSave() {
        if (timer) clearTimeout(timer);
        timer = null;
        if (offerPending()) return;
        // The recipient chips dispatch gb-recipients-changed during page init;
        // a closed, empty composer must not overwrite a stored draft.
        if (!composeIsOpen() && !composerHasWork()) return;
        timer = setTimeout(function () {
            if (offerPending()) return;
            persistLocal().then(reportLocal);
        }, DEBOUNCE_MS);
    }

    function apply(data, offerRestore) {
        if (!data) return;
        restoring = true;
        window.GBMailDraftRecipients.restore(data);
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
        if (current && data.clientDraftKey) {
            current.setAttribute("data-client-draft-key", data.clientDraftKey);
        }
        serverSaved = !!(data.draftId && form() && form().getAttribute("data-draft-id"));
        var missing = (data.attachments || []).filter(function (item) {
            return item && item.name && !item.dataUrl;
        });
        // #3779 — reset so a stale attachment selection cannot be mailed with it.
        if (window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.reset === "function") {
            window.GBMailDraftAttachments.reset();
        }
        window.GBMailDraftAttachments.restore(data.attachments);
        restoring = false;
        minimized = false;
        hideDock();
        if (body) {
            try {
                body.scrollTop = Number(data.scrollTop) || 0;
                var compose = field("compose-form");
                if (compose) compose.scrollTop = Number(data.formScrollTop) || 0;
            } catch (error) { /* scroll is best-effort */ }
            restoreSelection(body, data);
        }
        restoreFilters(data.filters);
        // The choice was made: the offer no longer needs protecting, so the
        // next autosave may write this composer again.
        pendingOffer = null;
        offerShown = false;
        if (missing.length) {
            // The server keeps names, not bytes: ask to attach the file again.
            status(mailT("mail-draft-attachment-reattach", "Reattach {name}: the draft keeps the file name only.", {
                name: missing[0].name
            }), "warning");
        } else {
            status(mailT("mail-draft-restored", "Draft restored"), "success");
        }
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
        return !!data && !!(data.subject || data.body ||
            window.GBMailDraftRecipients.canRestore(data));
    }

    function offerUnsentDraft(data) {
        var region = field("compose-draft-state");
        if (!region) return;
        region.textContent = "";
        offerShown = true;
        var label = document.createElement("span");
        label.textContent = mailT("mail-draft-unsent", "An unsent draft is available.") + " ";
        var button = document.createElement("button");
        button.type = "button";
        button.className = "btn-link";
        button.textContent = mailT("mail-draft-restore-action", "Restore draft");
        // #3829 — the editor may hold a full reply by the time this is tapped.
        // 02b_drafts_restore.js asks before replacing it; declining keeps it.
        button.addEventListener("click", function () {
            var restore = window.GBMailDraftRestore;
            if (!restore || typeof restore.request !== "function") return;
            restore.request(data, function () {
                apply(data);
            });
        });
        region.appendChild(label);
        region.appendChild(button);
    }

    function begin() {
        pendingOffer = readLocal();
        restoring = false;
        discarding = false;
        setTimeout(function () {
            if (!canRestore(pendingOffer)) {
                // Nothing worth offering: do not keep autosave blocked.
                pendingOffer = null;
                return;
            }
            var hasIntent = committedTo() || recipientWork() ||
                (field("compose-subject") || {}).value || bodyHtml().trim();
            if (hasIntent) {
                offerUnsentDraft(pendingOffer);
                return;
            }
            apply(pendingOffer);
        }, 60);
    }

    function deleteServer(draftId) {
        return window.GBMailDraftsServer
            ? window.GBMailDraftsServer.remove(draftId)
            : Promise.resolve(true);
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
        var headers = window.GBMailDraftsServer
            ? window.GBMailDraftsServer.headers()
            : { "Content-Type": "application/json" };
        request("/api/email/draft/" + encodeURIComponent(draftId), {
            headers: headers,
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
                clientDraftKey: row.client_draft_key || "",
                attachments: Array.isArray(row.attachments) ? row.attachments : []
            });
            // The draft belongs to a mailbox; send/save must use that one even
            // when another account was selected after the list was rendered.
            var account = String(row.account_id || "");
            function selectAccount() {
                var select = field("compose-account");
                if (select && account) select.value = account;
            }
            selectAccount();
            if (account && typeof window.loadMailAccounts === "function") {
                window.loadMailAccounts().then(selectAccount);
            }
            var ccRow = document.querySelector("#compose-form .cc-bcc");
            if (ccRow && (row.cc || row.bcc)) ccRow.style.display = "flex";
        }).catch(function (error) {
            status(mailT("mail-draft-not-saved", "The draft was not saved ({error}). Your text is kept.", {
                error: error && error.status ? error.status : ""
            }), "error");
        });
    }

    function saveServer(data) {
        return window.GBMailDraftsServer ? window.GBMailDraftsServer.save(data) : Promise.reject({ status: 0 });
    }

    function saveOutcome(explicit) {
        var current = form();
        if (!current) return Promise.resolve({ localStored: false, serverSaved: false, durable: true });
        // #3828 — snapshot before committing, so typed text stays pending text
        // instead of disappearing from the valid-only delivery projection.
        return snapshot().then(function (data) {
            var localStored = writeLocal(data);
            var result = { localStored: localStored, serverSaved: false, durable: localStored };
            if (!data.accountId) {
                serverSaved = false;
                if (!localStored) {
                    showLocalFailure();
                } else if (explicit) {
                    status(mailT("mail-ui-no-account", "No mail account is selected."), "error");
                }
                return result;
            }
            return saveServer(data).then(function (saved) {
                result.serverSaved = true;
                serverSaved = true;
                // #3828 — the server row keeps committed recipients only, so a
                // successful POST is not a durable copy of the address being
                // typed. Without the device write the text lives nowhere but
                // this window: never call that durable, or Minimize closes and
                // drops it.
                result.durable = !(!localStored && window.GBMailDraftRecipients.hasPending(data));
                if (!result.durable) {
                    showLocalFailure();
                } else if (saved.copied) {
                    status(mailT("mail-draft-saved-copy", "Draft saved as a copy."), "success");
                } else {
                    status(mailT("mail-draft-saved", "Draft saved"), "success");
                }
                return result;
            }).catch(function (error) {
                serverSaved = false;
                if (!localStored) {
                    // Neither the device nor the server has a durable copy.
                    showLocalFailure();
                } else if (!error || !error.status) {
                    status(mailT("mail-draft-offline", "Could not reach the server. Your text is kept; try again."), "error");
                } else if (error.conflict) {
                    status(mailT("mail-draft-conflict", "This draft changed elsewhere. Your text is kept; save it as a copy."), "error");
                } else {
                    status(mailT("mail-draft-not-saved", "The draft was not saved ({error}). Your text is kept.", {
                        error: error.status
                    }), "error");
                }
                return result;
            });
        });
    }

    function setSavingBusy(busy) {
        var buttons = document.querySelectorAll ? document.querySelectorAll("#compose-form .compose-actions button[onclick*='saveDraft']") : [];
        for (var i = 0; i < buttons.length; i += 1) {
            buttons[i].disabled = !!busy;
            if (busy) buttons[i].setAttribute("aria-busy", "true");
            else buttons[i].removeAttribute("aria-busy");
        }
    }

    function save(explicit) {
        if (explicit) {
            explicitSaving = true;
            setSavingBusy(true);
            status(mailT("status-saving", "Saving..."), "saving");
        }
        return saveOutcome(explicit).then(function (result) {
            if (explicit) setSavingBusy(false);
            if (explicit) explicitSaving = false;
            return !!(result && result.serverSaved);
        }, function (error) {
            if (explicit) setSavingBusy(false);
            if (explicit) explicitSaving = false;
            throw error;
        });
    }

    function clear() {
        try {
            window.localStorage.removeItem(draftKey());
        } catch (error) {
            console.debug("[gb-mail] draft snapshot not cleared", error);
        }
        pendingOffer = null;
        offerShown = false;
        serverSaved = false;
        minimized = false;
        hideDock();
        status("");
    }

    function dockEl() {
        return document.getElementById("compose-minimized-dock");
    }

    function hideDock() {
        minimized = false;
        var dock = dockEl();
        if (dock && dock.parentNode) dock.parentNode.removeChild(dock);
    }

    function showDock(data) {
        if (!document.body && !form()) return;
        var dock = dockEl();
        if (!dock) {
            dock = document.createElement("button");
            dock.type = "button";
            dock.id = "compose-minimized-dock";
            dock.className = "compose-minimized-dock";
            dock.setAttribute("role", "status");
            dock.setAttribute("aria-live", "polite");
            dock.addEventListener("click", function (event) {
                if (event && typeof event.preventDefault === "function") event.preventDefault();
                if (typeof window.openCompose === "function") window.openCompose();
            });
            var modal = field("compose-modal");
            var host = modal && modal.parentNode ? modal.parentNode : document.body;
            if (host && typeof host.appendChild === "function") host.appendChild(dock);
        }
        var subject = String(data && data.subject || "").trim() ||
            mailT("mail-no-subject", "(No subject)");
        var to = String(data && data.to || "").trim();
        var label = mailT("mail-draft-minimized-label", "Draft minimized: {subject}", {
            subject: subject
        });
        dock.setAttribute("data-i18n-aria-label", "mail-draft-minimized-label");
        dock.setAttribute("aria-label", label);
        dock.textContent = label + (to ? " · " + to : "");
        dock.hidden = false;
        minimized = true;
    }

    function reopen() {
        if (!minimized) return false;
        var current = form();
        if (!current || !composerHasWork()) {
            hideDock();
            return false;
        }
        hideDock();
        return true;
    }

    function discard() {
        var current = form();
        var draftId = current ? current.getAttribute("data-draft-id") : "";
        discarding = true;
        clear();
        if (current) {
            current.removeAttribute("data-draft-id");
            current.removeAttribute("data-client-draft-key");
        }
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
        if (current) {
            current.removeAttribute("data-draft-id");
            current.removeAttribute("data-client-draft-key");
        }
        clear();
        return deleteServer(draftId);
    }

    function minimize() {
        return saveOutcome(false).then(function (result) {
            // #3763 — Minimize closes only with a durable copy of the text.
            if (!result || !result.durable) return result;
            var subject = (field("compose-subject") || {}).value || "";
            var to = (field("compose-to") || {}).value || "";
            if (typeof window.closeCompose === "function") {
                closingAfterDurableSave = true;
                window.closeCompose();
            }
            showDock({ subject: subject, to: to });
            return result;
        });
    }

    function bind() {
        var current = form();
        if (!current || current.dataset.draftBound === "1") return;
        current.dataset.draftBound = "1";
        current.addEventListener("input", scheduleLocalSave);
        current.addEventListener("gb-recipients-changed", scheduleLocalSave);
        /* #3828 — a phone interruption, a rotation or simply leaving the field
         * must capture the token exactly as typed, before any commit and
         * before the debounced save. */
        current.addEventListener("focusout", function () {
            flushLocal();
        });
        document.addEventListener("visibilitychange", function () {
            if (document.hidden) flushLocal();
        });
        document.addEventListener("pagehide", function () {
            flushLocal();
        });
        function rotationSave() {
            flushLocal();
            scheduleLocalSave();
        }
        document.addEventListener("orientationchange", rotationSave);
        if (typeof window.addEventListener === "function") {
            window.addEventListener("pagehide", function () {
                flushLocal();
            });
            window.addEventListener("orientationchange", rotationSave);
        }
        var modal = document.getElementById("compose-modal");
        if (modal) {
            modal.addEventListener("close", function () {
                if (discarding) return;
                // An undecided offer owns the stored snapshot: closing the
                // composer must not overwrite it with the reply (or an empty
                // form) before the reader chooses.
                if (offerPending()) return;
                if (closingAfterDurableSave) {
                    closingAfterDurableSave = false;
                    return;
                }
                persistLocal().then(function (result) {
                    if (result && !result.stored) showLocalFailure();
                });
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
        reopen: reopen,
        hideDock: hideDock,
        showDock: showDock,
        open: openServerDraft,
        persist: persistLocal,
        flush: flushLocal,
        selfTest: function () { return true; }
    };
    window.openMailDraft = openServerDraft;

    document.addEventListener("DOMContentLoaded", bind);
    document.addEventListener("htmx:afterSwap", bind);
    if (document.readyState !== "loading") bind();
})();
