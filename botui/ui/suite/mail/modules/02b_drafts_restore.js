"use strict";

/* #3829 — the unsent-draft offer is created when the composer already has
 * content, but the reply keeps changing while the offer waits. Clicking
 * "Restore draft" therefore checked no state and replaced a live answer in one
 * tap. This module owns the click-time decision: an empty composer restores
 * immediately, a reply in progress asks through the one suite confirmation
 * dialog, and declining leaves every field untouched. */
(function () {
    function field(id) {
        return document.getElementById(id);
    }

    function tr(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
        var text = String(fallback == null ? key : fallback);
        if (params && typeof params === "object") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function bodyContent() {
        var body = field("compose-body");
        if (!body) return "";
        return String(body.innerHTML || "").trim() + String(body.textContent || "").trim();
    }

    function recipientsInProgress() {
        var recipients = window.GBMailDraftRecipients;
        if (!recipients || typeof recipients.capture !== "function") return false;
        var state = recipients.capture() || {};
        return ["to", "cc", "bcc"].some(function (name) {
            var entry = state[name] || {};
            return !!String(entry.pending || "").trim() ||
                !!(Array.isArray(entry.tokens) && entry.tokens.length);
        });
    }

    function inProgress() {
        var thread = field("compose-in-reply-to");
        if (thread && String(thread.value || "").trim()) return true;
        var subject = field("compose-subject");
        if (subject && String(subject.value || "").trim()) return true;
        if (bodyContent()) return true;
        if (recipientsInProgress()) return true;
        var files = window.__mailPendingAttachments;
        return !!(Array.isArray(files) && files.length);
    }

    function confirmReplace(data) {
        var modal = window.GBModal;
        if (!modal || typeof modal.confirm !== "function") return Promise.resolve(false);
        var subject = String((data && data.subject) || "").trim() ||
            tr("mail-no-subject", "(No subject)");
        var question = tr(
            "mail-draft-replace-message",
            "Restore “{subject}”? It replaces the recipient, subject and text in this composer. Your reply stays if you keep writing.",
            { subject: subject }
        );
        try {
            return Promise.resolve(modal.confirm(question, {
                title: tr("mail-draft-replace-title", "Replace the reply you are writing?"),
                confirmLabel: tr("mail-draft-replace-confirm", "Replace with draft"),
                cancelLabel: tr("mail-draft-replace-cancel", "Keep writing reply"),
                destructive: true
            })).then(function (confirmed) {
                return confirmed === true;
            }, function () {
                return false;
            });
        } catch (error) {
            console.debug("[gb-mail] draft restore confirmation unavailable", error);
            return Promise.resolve(false);
        }
    }

    /* `restore` runs only when the composer is empty or the choice was
     * explicit. No modal means no explicit choice, so the reply is kept. */
    function request(data, restore) {
        if (typeof restore !== "function") return;
        if (!inProgress()) {
            restore();
            return;
        }
        confirmReplace(data).then(function (confirmed) {
            if (confirmed) restore();
        });
    }

    window.GBMailDraftRestore = {
        inProgress: inProgress,
        confirm: confirmReplace,
        request: request
    };
})();
