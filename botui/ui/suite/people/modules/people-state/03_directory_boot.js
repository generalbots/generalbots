(() => {
    "use strict";
    const scope = window.__peopleScope;
    const { root, state, t, el, find, button, displayName, avatar, api, isContacts, profileType, contactsQuery,
        showProfile, closeProfile, openChat, notice } = scope;
    const pageSize = 30;
    const list = find(".pp-list");
    const count = find(".pp-count");
    const prev = find('[data-action="prev"]');
    const next = find('[data-action="next"]');
    const search = find("#people-search");
    const status = find("#people-status");
    const filters = find("#people-filters");
    const filterButton = find('[data-action="filter"]');
    const add = find('[data-action="add"]');
    let pending;
    let timer;
    let contacts;

    function rowNode(row) {
        const type = state.view === "groups" ? "group" : profileType();
        const item = el("div", null, "pp-row");
        item.dataset.id = row.id;
        if (row.id === state.selected) item.setAttribute("aria-current", "true");
        const profile = button(null, () => showProfile(type, row.id), "pp-profile");
        if (type === "contact") profile.dataset.openContact = row.id;
        const identity = el("span", null, "pp-who");
        identity.append(el("strong", displayName(row)));
        const summary = type === "group" ? row.description : [row.job_title, row.department || row.company].filter(Boolean).join(" · ");
        if (summary) identity.append(el("small", summary));
        if (type === "contact") {
            if (row.status) identity.append(el("small", row.status));
            if (row.duplicateIds?.length) identity.append(el("small", t("people-duplicate-badge", "Possible duplicate"), "pp-duplicate"));
        }
        profile.append(avatar(row), identity);
        if (row.email) profile.append(el("span", row.email, "pp-email"));
        if (row.is_active === false) profile.append(el("small", t("label-inactive", "Inactive"), "pp-inactive"));
        item.append(profile);
        if (type !== "group") {
            const label = t("entity-chat-open", "Open in Chat");
            const chat = button(label, () => openChat(row, type), "pp-chat");
            chat.setAttribute("aria-label", label + " · " + displayName(row));
            item.append(chat);
        }
        return item;
    }

    // Keep server offsets separate from displayed rows. A duplicate may be on
    // the next API page, so retain the raw contacts while paging one search.
    async function contactPage(params, signal, paging) {
        const query = params.toString();
        if (!paging || contacts?.query !== query) {
            contacts = { query, raw: [], items: [], remaining: Infinity };
        }
        const page = contacts;
        while (page.items.length < state.offset + pageSize && page.remaining > 0) {
            params.set("limit", 200);
            params.set("offset", page.raw.length);
            const result = await api("/api/people/directory?" + params, { signal });
            if (signal.aborted || !root.isConnected) return;
            if (!Array.isArray(result.data)) throw new Error();
            page.raw.push(...result.data);
            page.remaining = result.data.length ? Math.max(0, result.total - page.raw.length) : 0;
            page.canManage = result.canManage;
            page.items = scope.dedupeContacts(page.raw).items;
        }
        state.directoryAll = page.raw;
        return {
            data: page.items.slice(state.offset, state.offset + pageSize),
            total: page.items.length + page.remaining, canManage: page.canManage
        };
    }

    async function load(reset = false, paging = false) {
        clearTimeout(timer);
        pending?.abort();
        pending = new AbortController();
        const { signal } = pending;
        if (reset) state.offset = 0;
        state.search = search.value.trim();
        prev.disabled = next.disabled = true;
        count.textContent = t("label-loading", "Loading…");
        list.setAttribute("aria-busy", "true");
        const scrollTop = reset || paging ? 0 : list.scrollTop;
        list.replaceChildren();
        root.querySelectorAll("[data-export]").forEach(item => { item.hidden = true; });
        try {
            const groups = state.view === "groups";
            const params = isContacts() ? contactsQuery() : new URLSearchParams();
            if (state.search) params.set("search", state.search);
            if (state.view === "recent") params.set("recent", "true");
            if (!status.hidden && status.value) params.set("is_active", status.value);
            let response;
            if (isContacts() && scope.dedupeContacts) {
                response = await contactPage(params, signal, paging);
            } else {
                params.set("limit", pageSize);
                params.set("offset", state.offset);
                const url = groups ? "/api/people/teams" : (isContacts() ? "/api/people/directory?" : "/api/people?") + params;
                response = await api(url, { signal });
            }
            if (signal.aborted || !root.isConnected) return;
            let { data, total } = response;
            add.hidden = groups || (!isContacts() && !response.canManage);
            root.querySelectorAll("[data-export]").forEach(item => { item.hidden = !response.canManage; });
            if (!Array.isArray(data)) throw new Error();
            if (groups) {
                const key = state.search.toLocaleLowerCase();
                const matches = data.filter(row => [row.name, row.description].join(" ").toLocaleLowerCase().includes(key));
                total = matches.length;
                data = matches.slice(state.offset, state.offset + pageSize);
            }
            if (!data.length && state.offset) return load(true);
            state.rows = data;
            if (data.length) {
                list.replaceChildren(...data.map(rowNode));
                list.scrollTop = scrollTop;
            } else {
                list.append(el("p", t("label-no-results", "No results found"), "pp-placeholder"));
            }
            count.textContent = total ? (state.offset + 1) + "–" + (state.offset + data.length) + " / " + total : "0";
            prev.disabled = state.offset === 0;
            next.disabled = state.offset + data.length >= total;
        } catch {
            if (signal.aborted) return;
            count.textContent = "";
            const retry = button(t("action-retry", "Retry"), () => load());
            list.replaceChildren(el("p", t("xrm-load-failed", "Could not load records"), "pp-placeholder"), retry);
        } finally {
            if (!signal.aborted) list.removeAttribute("aria-busy");
        }
    }

    function toggleFilter(show) {
        filters.hidden = !show;
        filterButton.setAttribute("aria-expanded", String(show));
    }
    function selectView(view) {
        if (state.selected) closeProfile();
        state.view = view;
        root.querySelectorAll(".pp-tabs button").forEach(tab => tab.setAttribute("aria-pressed", String(tab.dataset.view === view)));
        const contacts = isContacts();
        state.directoryAll = [];
        if (!contacts) find("#people-import-review").hidden = true;
        filterButton.hidden = !contacts;
        toggleFilter(contacts && Object.keys(state.filters).length > 0);
        status.hidden = contacts || view === "groups";
        add.hidden = !contacts;
        add.dataset.i18n = contacts ? "people-add" : "people-workspace-add";
        add.textContent = contacts ? t("people-add", "Add contact") : t("people-workspace-add", "Add person");
        search.placeholder = contacts ? t("people-search", "Search contacts…") : view === "groups" ?
            t("people-tab-groups", "Groups") : t("people-workspace-search", "Search by name, role, department or email");
        search.value = "";
        notice("");
        return load(true);
    }
    search.oninput = () => {
        pending?.abort();
        clearTimeout(timer);
        timer = setTimeout(() => load(true), 220);
    };
    root.addEventListener("keydown", event => {
        if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || find("dialog[open]")) return;
        if (event.key === "/" && !event.target.matches("input, textarea, select") && !event.target.isContentEditable) {
            event.preventDefault();
            search.focus();
            search.select();
        }
    });
    search.onkeydown = event => {
        if (event.key === "Enter") load(true);
        if (event.key === "Escape" && !state.selected) {
            event.preventDefault();
            status.value = "";
            filters.reset();
        }
    };
    status.onchange = () => load(true);
    prev.onclick = () => { state.offset = Math.max(0, state.offset - pageSize); load(false, true); };
    next.onclick = () => { state.offset += pageSize; load(false, true); };
    find('[data-action="reload"]').onclick = () => load();
    root.querySelectorAll(".pp-tabs button").forEach(tab => { tab.onclick = () => selectView(tab.dataset.view); });
    filterButton.onclick = () => toggleFilter(filters.hidden);
    for (const letter of "ABCDEFGHIJKLMNOPQRSTUVWXYZ#") filters.elements.letter.add(new Option(letter, letter));
    filters.onsubmit = event => {
        event.preventDefault();
        state.filters = Object.fromEntries([...new FormData(filters)].filter(([, value]) => value.trim()));
        load(true);
    };
    filters.onreset = () => {
        state.filters = {};
        search.value = "";
        load(true);
    };
    scope.load = load;
    const params = window.__gbAppParams__ || {};
    // Existing person_id links in the suite target XRM contacts.
    const contact = params.contact_id || params.person_id;
    selectView(contact ? "contacts" : "directory").then(() => {
        if (!root.isConnected || state.selected) return;
        if (contact && isContacts()) showProfile("contact", contact);
        else if (params.employee_id && state.view === "directory") showProfile("person", params.employee_id);
    });
})();
