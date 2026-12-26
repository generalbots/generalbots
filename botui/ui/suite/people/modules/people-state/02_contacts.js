(function () {
        const scope = window.__peopleScope;
        const state = scope.state;
        const apiFetch = scope.apiFetch;
        const normalizeContact = scope.normalizeContact;
        const applyFilters = scope.applyFilters;
        const applyLetter = scope.applyLetter;
        const escapeHtml = scope.escapeHtml;
        const escapeAttr = scope.escapeAttr;
        const groupByLetter = scope.groupByLetter;
        const getInitials = scope.getInitials;
        const getAvatarColor = scope.getAvatarColor;

        function peopleT(key, fallback, params) {
            return window.gbT ? window.gbT(key, fallback, params) : fallback;
        }

        let loadRevision = 0;
        let loadState = "idle";
        async function loadContacts() {
            const revision = ++loadRevision;
            const host = document.getElementById("contacts-list");
            loadState = "loading";
            if (host && window.gbStates) {
                window.gbStates.skeleton(host, "list");
            } else if (host) {
                host.innerHTML = `<div class="loading-state" role="status"><div class="spinner" aria-hidden="true"></div><p data-i18n="people-loading">${escapeHtml(peopleT("people-loading", "Loading contacts..."))}</p></div>`;
            }
            try {
                const params = scope.contactsQuery();
                params.set("limit", "200");
                const data = await apiFetch(`/api/people/directory?${params.toString()}`);
                if (revision !== loadRevision) return;
                const list = Array.isArray(data) ? data : data.items || data.contacts || [];
                const normalized = list.map(normalizeContact).filter(Boolean);
                // #4082 — a shared mailbox is not enough to group identities.
                const deduped = typeof scope.dedupeContacts === "function"
                    ? scope.dedupeContacts(normalized)
                    : { items: normalized, index: new Map() };
                state.directoryAll = normalized;
                state.duplicateIndex = deduped.index || new Map();
                state.contacts = deduped.items;
                loadState = "loaded";
                renderContacts(applyLetter(applyFilters(state.contacts)));
            } catch (error) {
                if (revision !== loadRevision) return;
                console.error("Failed to load contacts:", error);
                state.contacts = [];
                state.directoryAll = [];
                state.duplicateIndex = new Map();
                loadState = "error";
                renderContactsError();
            }
        }

        function renderContactsError() {
            const container = document.getElementById("contacts-list");
            if (!container) return;
            if (window.gbStates) {
                window.gbStates.error(container, {
                    errorTitleKey: "people-load-error-title",
                    errorTitleFallback: "Contacts could not be loaded",
                    errorDescKey: "people-load-error-desc",
                    errorDescFallback: "The contacts service did not answer. Check your connection and try again.",
                    shape: "list",
                    retry: loadContacts,
                });
                return;
            }
            container.innerHTML = `
                <div class="empty-state" role="status">
                    <h3 data-i18n="people-load-error-title">${escapeHtml(peopleT("people-load-error-title", "Contacts could not be loaded"))}</h3>
                    <p data-i18n="people-load-error-desc">${escapeHtml(peopleT("people-load-error-desc", "The contacts service did not answer. Check your connection and try again."))}</p>
                    <button type="button" class="btn btn-primary" data-contacts-retry data-i18n="gb-state-retry">${escapeHtml(peopleT("gb-state-retry", "Try again"))}</button>
                </div>`;
            container.querySelector("[data-contacts-retry]").addEventListener("click", loadContacts);
        }


        function renderContacts(contactsList) {
            const container = document.getElementById("contacts-list");
            if (!container || loadState === "loading") return;
            if (loadState === "error") {
                renderContactsError();
                return;
            }
            if (!contactsList || contactsList.length === 0) {
                renderEmptyState();
                return;
            }
            // Returning from a profile must land on the same scroll position.
            const scroller = document.getElementById("contacts-tab");
            const scrollTop = scroller ? scroller.scrollTop : 0;
            const grouped = groupByLetter(contactsList);
            let html = "";
            for (const [letter, group] of Object.entries(grouped)) {
                html += `<div class="contact-group" data-letter="${escapeAttr(letter)}">
            <div class="group-header">${escapeHtml(letter)}</div>
            <div class="group-contacts">`;
                for (const contact of group) {
                    html += renderContactCard(contact);
                }
                html += "</div></div>";
            }
            container.innerHTML = html;
            if (scroller) scroller.scrollTop = scrollTop;
        }

        function renderContactCard(contact) {
            const initials = getInitials(contact.firstName, contact.lastName);
            const name = `${contact.firstName || ""} ${contact.lastName || ""}`.trim() || "(no name)";
            const duplicates = Array.isArray(contact.duplicateIds) ? contact.duplicateIds.length : 0;
            const badge = duplicates
                ? `<span class="duplicate-badge">${escapeHtml(peopleT("people-duplicate-badge", "Duplicate"))}</span>`
                : "";
            const kindLabel = typeof scope.contactKindLabel === "function"
                ? scope.contactKindLabel(contact)
                : "";
            const kindBadge = kindLabel
                ? `<span class="contact-kind-badge">${escapeHtml(kindLabel)}</span>`
                : "";
            const subtitle = [contact.title, contact.company].filter(Boolean).join(" · ");
            const sharedAddress = contact.sharedEmail
                ? `<span class="shared-address-badge">${escapeHtml(peopleT("people-shared-address", "Shared email address"))}</span>`
                : "";
            const contactDetails = [contact.email, contact.sharedEmail || !contact.email ? contact.phone || contact.mobile : ""]
                .filter(Boolean).join(" · ");
            const status = contact.status
                ? `<span class="contact-status-mini">${escapeHtml(contact.status)}</span>`
                : "";

            return `<div class="contact-card${state.lastContactId === contact.id ? " selected" : ""}" data-contact-id="${escapeAttr(contact.id)}">
        <button type="button" class="contact-open" data-open-contact="${escapeAttr(contact.id)}"
            aria-label="${escapeAttr(peopleT("people-open-profile", "Open profile") + ": " + name)}">
            <span class="contact-avatar" style="background: ${getAvatarColor(name)}" aria-hidden="true">${escapeHtml(initials)}</span>
            <span class="contact-info">
                <span class="contact-name">${escapeHtml(name)}</span>
                <span class="contact-detail">${escapeHtml(contactDetails)}</span>
                ${subtitle ? `<span class="contact-sub">${escapeHtml(subtitle)}</span>` : ""}
                ${status}
                ${kindBadge}
                ${badge}
                ${sharedAddress}
            </span>
        </button>
        <div class="contact-actions">
            <button class="icon-btn small" onclick="event.stopPropagation(); window.startChat('${escapeAttr(contact.id)}')" title="${escapeAttr(peopleT("people-chat", "Chat"))}" aria-label="${escapeAttr(peopleT("people-chat", "Chat"))}">
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                </svg>
            </button>
            <button class="icon-btn small" data-gb-send-email data-to="${escapeAttr(contact.email || "")}" data-app="people" data-entity="contact" data-record-id="${escapeAttr(contact.id)}" data-record-label="${escapeAttr(name)}" ${contact.email ? "" : "hidden"} title="${escapeAttr(peopleT("people-email-action", "Email"))}" aria-label="${escapeAttr(peopleT("people-email-action", "Email"))}">
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                    <path d="M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z"/>
                    <polyline points="22,6 12,13 2,6"/>
                </svg>
            </button>
        </div>
    </div>`;
        }

        function renderEmptyState() {
            const container = document.getElementById("contacts-list");
            if (!container) return;
            const hasSearch = Object.values(state.filters || {}).some((value) => String(value ?? "").trim());
            const hasLetter = state.activeLetter && state.activeLetter !== "all";
            if (hasSearch || hasLetter) {
                const key = hasSearch ? "contacts-empty-search" : "contacts-empty-filter";
                const fallback = hasSearch ? "No contacts match your search" : "No contacts match the selected filter";
                container.innerHTML = `<div class="empty-state" role="status" aria-live="polite">
                    <h3 data-i18n="${key}">${escapeHtml(peopleT(key, fallback))}</h3>
                </div>`;
                return;
            }
            container.innerHTML = `
        <div class="empty-state" role="status" aria-live="polite">
            <svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
                <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
                <circle cx="9" cy="7" r="4"/>
                <path d="M23 21v-2a4 4 0 0 0-3-3.87"/>
                <path d="M16 3.13a4 4 0 0 1 0 7.75"/>
            </svg>
            <h3 data-i18n="people-empty-title">${escapeHtml(peopleT("people-empty-title", "No contacts yet"))}</h3>
            <p data-i18n="people-empty-desc">${escapeHtml(peopleT("people-empty-desc", "Add your first contact to get started"))}</p>
            <button class="btn btn-primary" onclick="window.openAddContact()">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                    <line x1="12" y1="5" x2="12" y2="19"/>
                    <line x1="5" y1="12" x2="19" y2="12"/>
                </svg>
                <span data-i18n="people-add">${escapeHtml(peopleT("people-add", "Add Contact"))}</span>
            </button>
        </div>
    `;
        }

        Object.assign(window.__peopleScope, {
            loadContacts: loadContacts, renderContacts: renderContacts,
            renderContactCard: renderContactCard, renderEmptyState: renderEmptyState,
        });
    })();
