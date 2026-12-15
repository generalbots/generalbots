(function () {
        const scope = window.__peopleScope;
        const state = scope.state;
        const apiFetch = scope.apiFetch;
        const normalizeContact = scope.normalizeContact;
        const escapeHtml = scope.escapeHtml;
        const escapeAttr = scope.escapeAttr;
        const getInitials = scope.getInitials;
        const getAvatarColor = scope.getAvatarColor;
        const toSnakeBody = scope.toSnakeBody;
        const loadContacts = scope.loadContacts;

        function setPeopleStatus(message) {
            const node = document.getElementById("people-status");
            if (node) node.textContent = message || "";
        }

        function formatPeopleDate(value) {
            if (!value) return "";
            const date = new Date(value);
            if (isNaN(date.getTime())) return "";
            try {
                return date.toLocaleString();
            } catch (error) {
                return date.toISOString().slice(0, 16).replace("T", " ");
            }
        }

        function showContact(id) {
            id = String(id);
            const contact = state.contacts.concat(state.directory || [], state.directoryAll || [],
                state.secondaryDirectoryAll || []).find((entry) => entry.id === id);
            if (!contact) return;
            state.currentContact = contact;
            state.lastContactId = id;
            setPeopleStatus("");
            const panel = document.getElementById("contact-panel");
            const detail = document.getElementById("contact-detail");
            if (!panel || !detail) return;
            const name = `${contact.firstName || ""} ${contact.lastName || ""}`.trim() || "(no name)";
            const tagList = Array.isArray(contact.tags) ? contact.tags : [];
            const tags = tagList.map((t) => `<span class="tag">${escapeHtml(t)}</span>`).join("");
            const initials = getInitials(contact.firstName, contact.lastName);
            const createdAt = formatPeopleDate(contact.createdAt);
            const updatedAt = formatPeopleDate(contact.updatedAt);
            detail.innerHTML = `
                <div class="contact-header">
                    <div class="contact-avatar large" style="background: ${getAvatarColor(name)}" aria-hidden="true">${escapeHtml(initials)}</div>
                    <h2 id="contact-detail-name">${escapeHtml(name)}</h2>
                    <p class="contact-title">${escapeHtml(contact.title || "")}</p>
                    <p class="contact-company">${escapeHtml(contact.company || "")}</p>
                    ${contact.status ? `<span class="badge contact-status">${escapeHtml(contact.status)}</span>` : ""}
                    ${contact.sharedEmail ? `<span class="shared-address-badge">${escapeHtml(peopleT("people-shared-address", "Shared email address"))}</span>` : ""}
                    ${typeof scope.contactKindLabel === "function"
                        ? `<span class="badge contact-kind-badge">${escapeHtml(scope.contactKindLabel(contact))}</span>`
                        : ""}
                </div>
                <div class="contact-fields">
                    <div class="field"><label>${escapeHtml(peopleT("attendant-channel-email", "Email"))}</label><p>${escapeHtml(contact.email || "—")}</p></div>
                    <div class="field"><label>${escapeHtml(peopleT("people-phone", "Phone"))}</label><p>${escapeHtml(contact.phone || contact.mobile || "—")}</p></div>
                    <div class="field"><label>${escapeHtml(peopleT("label-status", "Status"))}</label><p>${escapeHtml(contact.status || "—")}</p></div>
                    ${contact.source ? `<div class="field"><label>${escapeHtml(peopleT("attendant-source", "Source"))}</label><p>${escapeHtml(contact.source)}</p></div>` : ""}
                </div>
                ${(createdAt || updatedAt) ? `<div class="contact-activity">
                    <h3>${escapeHtml(peopleT("people-activity", "Activity"))}</h3>
                    <div class="contact-fields">
                        ${createdAt ? `<div class="field"><label>${escapeHtml(peopleT("label-created", "Created"))}</label><p>${escapeHtml(createdAt)}</p></div>` : ""}
                        ${updatedAt ? `<div class="field"><label>${escapeHtml(peopleT("label-updated", "Updated"))}</label><p>${escapeHtml(updatedAt)}</p></div>` : ""}
                    </div>
                </div>` : ""}
                <div class="people-history" data-relationship-history hidden></div>
                <div class="detail-duplicates" data-duplicates hidden></div>
                <div class="contact-quick-actions">
                    <button type="button" class="action-btn" data-action="refer-hr">${escapeHtml(peopleT("people-refer-hr", "Refer to HR"))}</button>
                    <button type="button" class="action-btn" data-action="merge-duplicate" hidden>${escapeHtml(peopleT("people-merge-duplicate", "Merge duplicate"))}</button>
                    <button type="button" class="action-btn" data-action="chat">${escapeHtml(peopleT("people-message-contact", "Message contact"))}</button>
                    <button type="button" class="action-btn" data-action="ask">${escapeHtml(peopleT("people-ask-profile", "Ask about profile"))}</button>
                    <button type="button" class="action-btn" data-gb-send-email data-to="${escapeAttr(contact.email || "")}" data-app="people" data-entity="contact" data-record-id="${escapeAttr(contact.id)}" data-record-label="${escapeAttr(name)}" ${contact.email ? "" : "hidden"}>${escapeHtml(peopleT("people-email-action", "Email"))}</button>
                </div>
                ${contact.notes ? `<div class="detail-notes">${escapeHtml(contact.notes)}</div>` : ""}
                ${tags ? `<div class="detail-tags">${tags}</div>` : ""}
            `;
            panel.classList.add("open");
            panel.setAttribute("aria-hidden", "false");
            if (typeof scope.renderRelationshipHistory === "function") scope.renderRelationshipHistory(contact);
            if (typeof scope.decorateProfile === "function") scope.decorateProfile(contact);
        }

        function closeContactPanel() {
            const panel = document.getElementById("contact-panel");
            if (panel) {
                panel.classList.remove("open");
                panel.setAttribute("aria-hidden", "true");
            }
            state.currentContact = null;
            setPeopleStatus("");
        }

        function openAddContact() {
            state.currentContact = null;
            setPeopleStatus("");
            const titleEl = document.getElementById("modal-title");
            if (titleEl) titleEl.textContent = peopleT("people-add-contact", "Add Contact");
            const form = document.getElementById("contact-form");
            if (form) form.reset();
            const modal = document.getElementById("contact-modal");
            if (modal && modal.showModal) modal.showModal();
        }

        function editContact() {
            if (!state.currentContact) return;
            const titleEl = document.getElementById("modal-title");
            if (titleEl) titleEl.textContent = peopleT("people-edit-contact", "Edit Contact");
            const form = document.getElementById("contact-form");
            if (!form) return;
            form.firstName.value = state.currentContact.firstName || "";
            form.lastName.value = state.currentContact.lastName || "";
            form.email.value = state.currentContact.email || "";
            form.phone.value = state.currentContact.phone || "";
            form.company.value = state.currentContact.company || "";
            const titleField = form.elements.namedItem("title");
            if (titleField) titleField.value = state.currentContact.title || "";
            form.notes.value = state.currentContact.notes || "";
            const modal = document.getElementById("contact-modal");
            if (modal && modal.showModal) modal.showModal();
        }

        function closeModal() {
            const modal = document.getElementById("contact-modal");
            if (modal && modal.close) modal.close();
        }

        function showPeopleNotice(message, kind) {
            if (window.GBToasts && typeof window.GBToasts.show === "function") {
                window.GBToasts.show("People", message, kind || "info");
            } else if (typeof showToast === "function") {
                showToast(message, kind || "info");
            } else {
                console[kind === "error" ? "error" : "info"](message);
            }
        }

        function confirmPeopleAction(message, title) {
            if (window.GBModal && typeof window.GBModal.confirm === "function") {
                return new Promise((resolve) => {
                    try {
                        window.GBModal.confirm(message, title || "Confirm", () => resolve(true), () => resolve(false));
                    } catch (e) {
                        console.error("GBModal.confirm failed", e);
                        resolve(false);
                    }
                });
            }
            return Promise.resolve(false);
        }

        async function saveContact(event) {
            event.preventDefault();
            const form = event.target;
            const titleField = form.elements.namedItem("title");
            const data = {
                firstName: form.firstName.value,
                lastName: form.lastName.value,
                email: form.email.value,
                phone: form.phone.value,
                company: form.company.value,
                title: titleField ? titleField.value : "",
                notes: form.notes.value,
            };

            const editingId = state.currentContact ? state.currentContact.id : null;
            try {
                const payload = toSnakeBody(data);
                let saved = null;
                let reused = false;
                if (editingId) {
                    saved = await apiFetch(`/${editingId}`, {
                        method: "PUT",
                        body: JSON.stringify(payload),
                    });
                } else {
                    const creation = await scope.createDirectoryContact(payload);
                    saved = creation.data;
                    reused = creation.status === 200;
                }
                closeModal();
                await loadContacts();
                const updated = saved && saved.id ? normalizeContact(saved) : null;
                if (editingId) {
                    // #3388 — keep the profile in sync with what the server
                    // stored instead of leaving the old values on screen.
                    const current = state.contacts.find((c) => c.id === editingId) || updated;
                    if (current) {
                        state.currentContact = current;
                        showContact(current.id);
                    }
                    setPeopleStatus(peopleT("people-saved", "Contact saved."));
                } else if (reused && updated) {
                    showContact(updated.id);
                    setPeopleStatus(peopleT("people-existing-contact", "Opened the existing matching contact."));
                } else {
                    setPeopleStatus(peopleT("people-created", "Contact added."));
                }
            } catch (error) {
                console.error("Failed to save contact:", error);
                setPeopleStatus(peopleT("people-save-failed", "Could not save this contact: {reason}", { reason: error.message }));
                showPeopleNotice(peopleT("people-save-failed", "Could not save this contact: {reason}", { reason: error.message }), "error");
            }
        }

        async function deleteContact() {
            if (!state.currentContact) return;
            const confirmed = await confirmPeopleAction(peopleT("people-delete-confirm", "Delete this contact?"), peopleT("admin-confirm", "Confirm"));
            if (!confirmed) return;

            try {
                await apiFetch(`/${state.currentContact.id}`, { method: "DELETE" });
                closeContactPanel();
                await loadContacts();
                setPeopleStatus(peopleT("people-deleted", "Contact deleted."));
            } catch (error) {
                console.error("Failed to delete contact:", error);
                setPeopleStatus(peopleT("people-delete-failed", "Could not delete this contact: {reason}", { reason: error.message }));
                showPeopleNotice(peopleT("people-delete-failed", "Could not delete this contact: {reason}", { reason: error.message }), "error");
            }
        }

        function peopleT(key, fallback, params) {
            return window.gbT ? window.gbT(key, fallback, params) : fallback;
        }

        function contactLabel(person) {
            return `${person.firstName || person.first_name || ""} ${person.lastName || person.last_name || ""}`
                .trim()
                .split(/\s+/)
                .join(" ");
        }

        function hasReadableToken() {
            try {
                if (window.GBSecurity && typeof window.GBSecurity.getToken === "function" && window.GBSecurity.getToken()) return true;
                return !!(localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token"));
            } catch (error) {
                return false;
            }
        }

        function chatAllowed() {
            if (window.__BOT_IS_PUBLIC__) return true;
            if (hasReadableToken()) return true;
            if (window.GBSession && typeof window.GBSession.isAuthenticated === "function") {
                return window.GBSession.isAuthenticated();
            }
            return true;
        }

        function startChat(contactId) {
            if (!contactId) return;
            const person = (state.contacts || []).concat(state.directory || [])
                .find((item) => item.id === contactId);
            if (!person) {
                showPeopleNotice(peopleT("people-chat-entity-missing",
                    "This contact is no longer in the directory. Refresh and try again."), "error");
                return;
            }
            const name = contactLabel(person);
            if (!name && !person.email) {
                showPeopleNotice(peopleT("people-chat-entity-missing",
                    "This contact is no longer in the directory. Refresh and try again."), "error");
                return;
            }
            const ready = window.GBSession && window.GBSession.ready
                ? window.GBSession.ready.catch(() => null)
                : Promise.resolve(true);
            ready.then(() => {
                if (!chatAllowed()) {
                    showPeopleNotice(peopleT("people-chat-signin",
                        "Sign in to start a Chat draft for this contact."), "error");
                    return;
                }
                // Two people can share a display name; the email keeps the
                // draft bound to the record the user actually clicked.
                const duplicates = (state.contacts || []).concat(state.directory || []).filter((item) =>
                    contactLabel(item).toLowerCase() === name.toLowerCase());
                let label = name || person.email;
                if (duplicates.length > 1) {
                    label = person.email ? `${label} <${person.email}>` : `${label} [${String(person.id).slice(0, 8)}]`;
                }
                const draftKey = `gb-chat-draft:person:${contactId}`;
                const draft = peopleT("people-message-draft", "Draft a message to {name} for my review. Do not send it.", { name: label }) + " ";

                function seedDraft() {
                    const input = document.getElementById("messageInput");
                    if (!input) return false;
                    // A draft belongs to the open Chat; never write person A's
                    // text into person B's key when the window is reused.
                    const switching = input.dataset.personDraftKey &&
                        input.dataset.personDraftKey !== draftKey;
                    if (input.dataset.personDraftKey !== draftKey) {
                        input.dataset.personDraftKey = draftKey;
                        if (!input.dataset.personDraftBound) {
                            input.dataset.personDraftBound = "1";
                            input.addEventListener("input", () => {
                                const key = input.dataset.personDraftKey;
                                if (key) sessionStorage.setItem(key, input.value);
                            });
                        }
                    }
                    // Existing text belongs to another draft; never overwrite it.
                    if (!input.value.trim()) {
                        const stored = sessionStorage.getItem(draftKey) || "";
                        input.value = stored || draft;
                        try { input.setSelectionRange(input.value.length, input.value.length); } catch (error) { /* no selection in some shells */ }
                    } else if (switching) {
                        // Keep the previous text but make the entity the user
                        // just clicked explicit in the same composer.
                        input.value = input.value.replace(/\s+$/, "") + "\n" + draft;
                    }
                    input.focus();
                    return true;
                }

                if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
                    window.WindowManager.openDeepLink("chat", { contact: contactId });
                    let tries = 0;
                    const timer = setInterval(() => {
                        tries += 1;
                        if (seedDraft() || tries > 20) clearInterval(timer);
                    }, 250);
                    return;
                }
                // No desktop shell: open Chat without putting the record id or
                // name in the URL. The draft is restored from sessionStorage.
                sessionStorage.setItem(draftKey, sessionStorage.getItem(draftKey) || draft);
                window.location.href = "/#chat";
            });
        }

        function sendEmail(email, contact) {
            const address = String(email || "").trim();
            if (!address) {
                showPeopleNotice(peopleT("mail-record-no-recipient", "This record has no email address"), "info");
                return;
            }
            if (!window.GBSendEmail || typeof window.GBSendEmail.compose !== "function") {
                showPeopleNotice(peopleT("people-email-disabled", "E-mail actions are disabled"), "info");
                return;
            }
            const person = contact || state.currentContact || {};
            window.GBSendEmail.compose({
                to: address,
                record: {
                    app: "people",
                    entity: "contact",
                    id: person.id || "",
                    label: contactLabel(person) || address
                }
            });
        }

        function scheduleMeeting(contactId) {
            window.location.href = `/#calendar?contact=${contactId}`;
        }

        Object.assign(window.__peopleScope, {
            showContact: showContact, closeContactPanel: closeContactPanel,
            openAddContact: openAddContact, editContact: editContact,
            closeModal: closeModal, saveContact: saveContact,
            deleteContact: deleteContact, startChat: startChat,
            sendEmail: sendEmail, scheduleMeeting: scheduleMeeting,
            setPeopleStatus: setPeopleStatus,
        });
    })();
