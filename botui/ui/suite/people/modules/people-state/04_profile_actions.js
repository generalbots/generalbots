/*
 * #3388 — People directory drill-down, de-duplication and HR handoff.
 *
 * Matching identity evidence can group records for explicit duplicate review.
 * People with a shared address or conflicting phone details stay separate. A profile opens from a real
 * button (Enter/Space work), offers a Back control on phones and a
 * "Refer to HR" action that records an advance decision through the HR queue —
 * referral is a review, never an automatic reclassification.
 */
(function () {
    "use strict";

    const scope = window.__peopleScope;
    if (!scope) return;
    const state = scope.state;
    const apiFetch = scope.apiFetch;
    const toSnakeBody = scope.toSnakeBody;
    const escapeHtml = scope.escapeHtml;

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function label(contact) {
        if (!contact) return "";
        const name = `${contact.firstName || ""} ${contact.lastName || ""}`.trim();
        return name || contact.email || String(contact.id || "");
    }

    function clean(value) {
        return String(value ?? "").trim().replace(/\s+/g, " ").toLowerCase();
    }

    function mailbox(contact) {
        return String(contact.email ?? "").trim().toLowerCase();
    }

    function identityKey(contact) {
        const first = clean(contact.firstName);
        const last = clean(contact.lastName);
        const email = mailbox(contact);
        const phones = Array.from(new Set([contact.phone, contact.mobile]
            .map((phone) => String(phone ?? "").replace(/[^0-9]/g, ""))
            .filter(Boolean))).sort();
        if ((!first && !last) || (!email && !phones.length)) return null;
        // Use the complete identity signature so missing phone evidence cannot
        // join two contradictory records transitively through a shared inbox.
        return JSON.stringify([first, last, email, phones]);
    }

    function filledFields(contact) {
        return ["firstName", "lastName", "email", "phone", "mobile", "company", "title", "notes"]
            .filter((field) => String(contact[field] || "").trim()).length;
    }

    function preferred(left, right) {
        const difference = filledFields(right) - filledFields(left);
        if (difference > 0 || (difference === 0 && String(right.id) < String(left.id))) {
            return right;
        }
        return left;
    }

    function dedupeContacts(list) {
        const records = new Map();
        (list || []).forEach((contact) => {
            if (!contact || contact.id == null || contact.id === "") return;
            const previous = records.get(contact.id);
            records.set(contact.id, previous ? preferred(previous, contact) : contact);
        });
        const groups = new Map();
        records.forEach((contact) => {
            const key = identityKey(contact) || contact;
            const group = groups.get(key);
            if (group) group.push(contact);
            else groups.set(key, [contact]);
        });
        const items = [];
        const index = new Map();
        const mailboxCounts = new Map();
        groups.forEach((group) => {
            const primary = group.reduce(preferred);
            const duplicateIds = group.filter((record) => record.id !== primary.id)
                .map((record) => record.id).sort();
            group.forEach((record) => index.set(record.id, primary.id));
            // Keep the raw directory immutable and recompute derived badges.
            items.push({ ...primary, duplicateIds });
            const email = mailbox(primary);
            if (email) mailboxCounts.set(email, (mailboxCounts.get(email) || 0) + 1);
        });
        items.forEach((contact) => {
            contact.sharedEmail = (mailboxCounts.get(mailbox(contact)) || 0) > 1;
        });
        return { items, index };
    }

    function findContact(id) {
        return (state.directoryAll || []).concat(state.secondaryDirectoryAll || [], state.contacts || [])
            .find((contact) => contact.id === id) || null;
    }

    function duplicateRecords(contact) {
        const ids = Array.isArray(contact && contact.duplicateIds) ? contact.duplicateIds : [];
        const key = contact && identityKey(contact);
        return key ? ids.map(findContact).filter((record) => record && identityKey(record) === key) : [];
    }

    /// Called by showContact after the profile HTML is in the DOM.
    function decorateProfile(contact) {
        const detail = document.getElementById("contact-detail");
        if (!detail || !contact) return;
        const duplicates = duplicateRecords(contact);
        const merge = detail.querySelector('[data-action="merge-duplicate"]');
        if (merge) {
            merge.hidden = duplicates.length === 0;
        }
        const refer = detail.querySelector('[data-action="refer-hr"]');
        if (refer && contact.hrReview) {
            refer.textContent = t("people-referred-badge", "Referred to HR");
            refer.disabled = true;
        }
        const host = detail.querySelector("[data-duplicates]");
        if (!host) return;
        if (!duplicates.length) {
            host.hidden = true;
            host.textContent = "";
            return;
        }
        host.replaceChildren();
        const text = document.createElement("p");
        text.textContent = t("people-duplicate-of", "Possible duplicate of {names}", {
            names: duplicates.map(label).join(", "),
        });
        const list = document.createElement("ul");
        duplicates.forEach((record) => {
            const item = document.createElement("li");
            item.textContent = [label(record), record.email || record.phone || ""]
                .filter(Boolean).join(" · ");
            list.append(item);
        });
        host.append(text, list);
        host.hidden = false;
    }

    function setPanelStatus(message) {
        if (typeof scope.setPeopleStatus === "function") {
            scope.setPeopleStatus(message);
            return;
        }
        const node = document.getElementById("people-status");
        if (node) node.textContent = message || "";
    }

    function csrfHeader() {
        try {
            const match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            return match ? decodeURIComponent(match[1]) : "";
        } catch (error) {
            return "";
        }
    }

    function confirmAction(message) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return new Promise((resolve) => {
                try {
                    window.GBModal.confirm(message, t("admin-confirm", "Confirm"),
                        () => resolve(true), () => resolve(false));
                } catch (error) {
                    resolve(false);
                }
            });
        }
        return Promise.resolve(false);
    }

    async function mergeRecords(keep, duplicate) {
        if (!keep || !duplicate || keep.id === duplicate.id) return;
        const key = identityKey(keep);
        if (!key || identityKey(duplicate) !== key) return;
        const confirmed = await confirmAction(t("people-merge-confirm",
            "Merge {name} into {keep}? The duplicate record will be deleted.", {
                name: label(duplicate),
                keep: label(keep),
            }));
        if (!confirmed) return;
        keep = findContact(keep.id);
        duplicate = findContact(duplicate.id);
        if (!keep || !duplicate || identityKey(keep) !== key || identityKey(duplicate) !== key) return;
        const merged = {};
        ["firstName", "lastName", "email", "phone", "company", "title", "notes"].forEach((field) => {
            merged[field] = keep[field] || duplicate[field] || "";
        });
        const tags = (keep.tags || []).concat(duplicate.tags || []);
        merged.tags = tags.filter((tag, index) => tag && tags.indexOf(tag) === index);
        try {
            await apiFetch(`/${keep.id}`, {
                method: "PUT",
                body: JSON.stringify(toSnakeBody(merged)),
            });
            await apiFetch(`/${duplicate.id}`, { method: "DELETE" });
            await scope.loadContacts();
            const refreshed = (state.contacts || []).find((contact) => contact.id === keep.id);
            if (refreshed) {
                state.currentContact = refreshed;
                if (typeof scope.showContact === "function") scope.showContact(refreshed.id);
            } else if (typeof scope.closeContactPanel === "function") {
                scope.closeContactPanel();
            }
            setPanelStatus(t("people-merge-done", "Duplicate merged."));
        } catch (error) {
            const message = t("people-merge-failed", "Could not merge the duplicate ({reason}).",
                { reason: error.message });
            setPanelStatus(message);
            if (window.GBToasts && typeof window.GBToasts.show === "function") {
                window.GBToasts.show("People", message, "error");
            }
        }
    }

    async function mergeDuplicate() {
        const contact = state.currentContact;
        const duplicates = duplicateRecords(contact);
        if (!contact || !duplicates.length) return;
        await mergeRecords(contact, duplicates[0]);
    }

    async function mergeContacts(id1, id2) {
        await mergeRecords(findContact(id1), findContact(id2));
    }

    function fillVacancies(items) {
        const select = document.getElementById("hr-refer-vacancy");
        if (!select) return [];
        select.replaceChildren();
        const options = (items || []).filter((job) => job && job.id);
        options.forEach((job) => {
            const option = document.createElement("option");
            option.value = String(job.id);
            option.textContent = [job.position, job.department].filter(Boolean).join(" — ") || String(job.id);
            select.append(option);
        });
        return options;
    }

    async function openReferDialog() {
        const contact = state.currentContact;
        const dialog = document.getElementById("hr-refer-modal");
        if (!contact || !dialog || !dialog.showModal) return;
        const who = document.getElementById("hr-refer-contact");
        const note = document.getElementById("hr-refer-note");
        const status = document.getElementById("hr-refer-status");
        const submit = document.getElementById("hr-refer-submit");
        const select = document.getElementById("hr-refer-vacancy");
        if (who) who.textContent = label(contact);
        if (note) note.value = "";
        if (status) status.textContent = t("people-refer-loading", "Loading vacancies…");
        if (submit) submit.disabled = true;
        if (select) select.replaceChildren();
        dialog.showModal();
        try {
            const data = await apiFetch("/api/hr/recruitment");
            const items = Array.isArray(data) ? data : (data.items || []);
            const open = fillVacancies(items);
            if (status) {
                status.textContent = open.length
                    ? ""
                    : t("people-refer-no-vacancy", "Open a vacancy before referring a candidate.");
            }
            if (submit) submit.disabled = open.length === 0;
            if (open.length && select) select.focus();
        } catch (error) {
            const denied = /HTTP (401|403)/.test(String(error && error.message));
            if (status) {
                status.textContent = denied
                    ? t("people-refer-restricted", "HR access is required to refer a candidate.")
                    : t("people-refer-failed", "Could not record the referral ({reason}).",
                        { reason: error.message });
            }
        }
    }

    async function submitReferral(event) {
        event.preventDefault();
        const contact = state.currentContact;
        const status = document.getElementById("hr-refer-status");
        const submit = document.getElementById("hr-refer-submit");
        const select = document.getElementById("hr-refer-vacancy");
        const noteField = document.getElementById("hr-refer-note");
        if (!contact) return;
        const vacancyId = select ? select.value : "";
        const note = noteField ? noteField.value.trim() : "";
        if (!vacancyId) {
            if (status) status.textContent = t("people-refer-no-vacancy",
                "Open a vacancy before referring a candidate.");
            return;
        }
        if (!note) {
            if (status) status.textContent = t("people-refer-note-required",
                "Add a reason for this referral.");
            if (noteField) noteField.focus();
            return;
        }
        if (submit) submit.disabled = true;
        try {
            await apiFetch("/api/hr/candidates/" + encodeURIComponent(contact.id), {
                method: "POST",
                headers: {
                    "Content-Type": "application/json",
                    "X-CSRF-Token": csrfHeader(),
                },
                body: JSON.stringify({
                    disposition: "advance",
                    reason: note,
                    vacancy_id: vacancyId,
                }),
            });
            const selected = select && select.options[select.selectedIndex];
            const vacancy = selected ? selected.textContent : "";
            contact.hrReview = { disposition: "advance", vacancy_position: vacancy };
            if (typeof scope.decorateProfile === "function") scope.decorateProfile(contact);
            if (status) {
                status.textContent = t("people-refer-success",
                    "Referral recorded for {vacancy}.", { vacancy: vacancy });
            }
            setPanelStatus(t("people-referred-badge", "Referred to HR"));
        } catch (error) {
            const denied = /HTTP (401|403)/.test(String(error && error.message));
            if (status) {
                status.textContent = denied
                    ? t("people-refer-restricted", "HR access is required to refer a candidate.")
                    : t("people-refer-failed", "Could not record the referral ({reason}).",
                        { reason: error.message });
            }
        } finally {
            if (submit) submit.disabled = false;
        }
    }

    function bindProfileActions() {
        const detail = document.getElementById("contact-detail");
        if (!detail) return;
        detail.addEventListener("click", (event) => {
            const action = event.target.closest("[data-action]");
            if (!action) return;
            const name = action.getAttribute("data-action");
            const contact = state.currentContact;
            if (name === "refer-hr") {
                openReferDialog();
            } else if (name === "merge-duplicate") {
                mergeDuplicate();
            } else if (name === "chat" && contact) {
                if (typeof scope.startChat === "function") scope.startChat(contact.id);
            }
        });
    }

    function bindReferDialog() {
        const form = document.getElementById("hr-refer-form");
        if (form) form.addEventListener("submit", submitReferral);
        const close = document.getElementById("hr-refer-close");
        const cancel = document.getElementById("hr-refer-cancel");
        const modal = document.getElementById("hr-refer-modal");
        const closeDialog = () => {
            if (modal && modal.close) modal.close();
        };
        if (close) close.addEventListener("click", closeDialog);
        if (cancel) cancel.addEventListener("click", closeDialog);
    }

    function init() {
        bindProfileActions();
        bindReferDialog();
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();

    Object.assign(scope, {
        dedupeContacts: dedupeContacts,
        contactIdentityKey: identityKey,
        decorateProfile: decorateProfile,
        mergeDuplicate: mergeDuplicate,
        mergeContacts: mergeContacts,
        openReferDialog: openReferDialog,
    });

    // #3514 — load the profile Chat handoff as its own module so this file and
    // people.html stay inside the size budget. The CSS comes from the shared
    // contextual-Chat component.
    (function loadProfileHandoff() {
        function addOnce(tag, attrs) {
            if (document.querySelector(attrs.selector)) return;
            const node = document.createElement(tag);
            if (tag === "script") node.async = false;
            Object.keys(attrs).forEach(function (key) {
                if (key !== "selector") node.setAttribute(key, attrs[key]);
            });
            document.head.append(node);
        }
        addOnce("link", { selector: 'link[data-people-entity-chat]', rel: "stylesheet", href: "/suite/css/entity-chat.css", "data-people-entity-chat": "1" });
        addOnce("link", { selector: 'link[data-people-entity-panel]', rel: "stylesheet", href: "/suite/js/entity-chat.css", "data-people-entity-panel": "1" });
        addOnce("script", { selector: 'script[data-people-entity-chat]', src: "/suite/js/entity-chat.js?v=1", "data-people-entity-chat": "1" });
        addOnce("script", { selector: 'script[data-people-handoff]', src: "/suite/people/modules/people-state/05_profile_handoff.js?v=1", "data-people-handoff": "1" });
    })();
})();
