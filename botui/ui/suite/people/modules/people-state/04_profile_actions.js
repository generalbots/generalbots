/*
 * #3388 — People directory drill-down, de-duplication and HR handoff.
 *
 * The directory is a list of people, not a pile of records: exact duplicates
 * (same normalized email, or same name + phone) collapse into one row that
 * keeps the duplicate ids for an explicit merge. A profile opens from a real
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

    function identityKeys(contact) {
        if (!contact) return [];
        const email = String(contact.email || "").trim().toLowerCase();
        if (email) return ["email:" + email];
        const name = [contact.firstName, contact.lastName]
            .map((part) => String(part || "").trim().toLowerCase())
            .filter(Boolean)
            .join(" ");
        const phone = String(contact.phone || contact.mobile || "").replace(/[^0-9]/g, "");
        return name && phone ? ["person:" + name + "|" + phone] : [];
    }

    function filledFields(contact) {
        return ["firstName", "lastName", "email", "phone", "company", "title", "notes"]
            .filter((field) => String(contact[field] || "").trim()).length;
    }

    /// Collapse exact duplicates, keeping the richest record of each group.
    function dedupeContacts(list) {
        const groups = new Map();
        const order = [];
        (list || []).forEach((contact) => {
            if (!contact) return;
            const keys = identityKeys(contact);
            const key = keys.length ? keys[0] : "id:" + String(contact.id || "");
            if (!groups.has(key)) {
                groups.set(key, []);
                order.push(key);
            }
            groups.get(key).push(contact);
        });
        const items = [];
        const index = new Map();
        order.forEach((key) => {
            const group = groups.get(key) || [];
            if (!group.length) return;
            const primary = group.reduce((best, candidate) => (
                filledFields(candidate) > filledFields(best) ? candidate : best
            ), group[0]);
            const duplicates = group.filter((contact) => contact.id !== primary.id);
            if (duplicates.length) {
                primary.duplicateIds = duplicates.map((contact) => contact.id);
            }
            group.forEach((contact) => index.set(contact.id, primary.id));
            items.push(primary);
        });
        return { items: items, index: index };
    }

    function findContact(id) {
        return (state.directoryAll || []).concat(state.contacts || [])
            .find((contact) => contact.id === id) || null;
    }

    function duplicateRecords(contact) {
        const ids = Array.isArray(contact && contact.duplicateIds) ? contact.duplicateIds : [];
        return ids.map(findContact).filter(Boolean);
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
        const confirmed = await confirmAction(t("people-merge-confirm",
            "Merge {name} into {keep}? The duplicate record will be deleted.", {
                name: label(duplicate),
                keep: label(keep),
            }));
        if (!confirmed) return;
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
