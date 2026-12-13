(() => {
    "use strict";
    const root = document.querySelector(".people-container:not([data-people-bound])");
    if (!root) return;
    root.dataset.peopleBound = "true";
    const find = selector => root.querySelector(selector);
    const t = (key, fallback, args) => window.gbT?.(key, fallback, args) || fallback;
    const API_BASE = "/api/xrm/contacts";
    const state = { view: "directory", offset: 0, search: "", filters: {}, rows: [], selected: null };
    const el = (tag, text, className) => {
        const node = document.createElement(tag);
        if (text != null) node.textContent = text;
        if (className) node.className = className;
        return node;
    };
    const button = (label, onClick, className) => {
        const node = el("button", label, className);
        node.type = "button";
        node.onclick = onClick;
        return node;
    };
    const personName = row => [row.first_name, row.last_name].filter(Boolean).join(" ").trim();
    const displayName = row => personName(row) || row.name || row.company || row.email || t("label-unknown", "Unknown");
    const isContacts = () => state.view === "contacts";
    const profileType = () => isContacts() ? "contact" : "person";
    const endpoint = type => type === "contact" ? API_BASE : type === "group" ? "/api/people/teams" : "/api/people";
    function contactsQuery() {
        const params = new URLSearchParams(state.filters);
        if (state.search) params.set("search", state.search);
        return params;
    }
    function request(url, options = {}) {
        const headers = new Headers(options.headers);
        if (options.method && options.method !== "GET") {
            const match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (match) headers.set("X-CSRF-Token", decodeURIComponent(match[1]));
            if (options.body && !headers.has("Content-Type")) headers.set("Content-Type", "application/json");
        }
        const init = { ...options, headers, credentials: "same-origin" };
        return window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init);
    }
    async function api(url, options) {
        const response = await request(url, options);
        if (!response.ok || response.redirected) throw Object.assign(new Error(), { status: response.status });
        if (response.status === 204 || options?.method === "DELETE") return { data: null };
        const data = await response.json();
        return {
            data, total: Number(response.headers.get("X-Total-Count") ?? data.length),
            canManage: response.headers.get("X-People-Manage") === "true"
        };
    }
    function notice(message) {
        find(".pp-notice").textContent = message;
        if (state.selected) find(".pp-profile-notice").textContent = message;
    }
    function openChat(row, type) {
        if (!window.GBEntityChat?.open) return notice(t("app-service-unavailable", "Service unavailable"));
        window.GBEntityChat.open({ type, id: row.id, name: personName(row) || t("people-title", "People") });
    }
    const avatar = row => el("span", [row.first_name, row.last_name].map(part => part?.trim()[0] || "")
        .join("").toUpperCase() || displayName(row).slice(0, 1).toUpperCase(), "pp-avatar");
    window.__peopleScope = { state, root, find, t, el, button, displayName, avatar, isContacts, profileType,
        endpoint, contactsQuery, request, api, notice, openChat };
})();
