"use strict";

/* People — activity timeline from GET /api/people/activity. The tab is built
 * here so people.html stays stable; every string goes through gbT. */
(function () {
    const scope = window.__peopleScope;
    if (!scope) return;
    const state = scope.state;
    const apiFetch = scope.apiFetch;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") fallback = window.gbT(key, fallback, params);
        let text = String(fallback == null ? "" : fallback);
        Object.keys(params || {}).forEach(function (name) {
            text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), () => String(params[name]));
        });
        return text;
    }

    function escapeHtml(value) {
        if (typeof scope.escapeHtml === "function") return scope.escapeHtml(value);
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    const TYPE_KEYS = {
        email: ["people-activity-type-email", "Email"],
        call: ["people-activity-type-call", "Call"],
        meeting: ["people-activity-type-meeting", "Meeting"],
        task: ["people-activity-type-task", "Task"],
        note: ["people-activity-type-note", "Note"],
    };

    function typeLabel(type) {
        const raw = String(type || "").toLowerCase();
        const pair = TYPE_KEYS[raw] || ["people-activity-type-other", "Activity"];
        return t(pair[0], pair[1]);
    }

    function formatDate(value) {
        if (!value) return "";
        const date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        try {
            return date.toLocaleString();
        } catch (error) {
            return date.toISOString().slice(0, 16).replace("T", " ");
        }
    }

    function injectTab() {
        const nav = document.querySelector(".tab-nav");
        const content = document.querySelector(".people-content");
        if (!nav || !content) return null;
        let button = nav.querySelector('[data-gb-view="activity"]');
        if (!button) {
            button = document.createElement("button");
            button.className = "tab-btn";
            button.setAttribute("role", "tab");
            button.setAttribute("aria-selected", "false");
            button.setAttribute("data-gb-view", "activity");
            button.innerHTML = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"></polyline></svg><span></span>';
            button.querySelector("span").textContent = t("people-tab-activity", "Activity");
            button.addEventListener("click", function () {
                if (typeof window.showTab === "function") window.showTab("activity", button);
            });
            nav.appendChild(button);
        }
        let panel = document.getElementById("activity-tab");
        if (!panel) {
            panel = document.createElement("div");
            panel.id = "activity-tab";
            panel.className = "tab-content";
            panel.innerHTML = '<div class="activity-timeline" id="activity-timeline" role="region" aria-live="polite"></div>';
            content.appendChild(panel);
        }
        return document.getElementById("activity-timeline");
    }

    function ensureData() {
        state.activity = state.activity || { items: [], loaded: false, filter: "all" };
        return state.activity;
    }

    function itemHtml(item) {
        const done = !!item.completed_at;
        const open = !done && (!!item.due_date || String(item.activity_type || "").toLowerCase() === "meeting");
        const statusClass = done ? "is-done" : (open ? "is-open" : "");
        const statusText = done
            ? t("people-activity-status-done", "Completed")
            : t("people-activity-status-open", "Open");
        const contact = item.contact_id
            ? '<button type="button" class="link-btn" data-activity-contact="' + escapeHtml(item.contact_id) + '">' +
              escapeHtml(item.contact_name || item.contact_email || t("people-activity-open-profile", "Open profile")) +
              "</button>"
            : "";
        const due = item.due_date
            ? t("people-activity-due", "Due {date}", { date: formatDate(item.due_date) })
            : (item.completed_at
                ? t("people-activity-completed", "Completed {date}", { date: formatDate(item.completed_at) })
                : "");
        return '<li class="activity-item" data-activity-id="' + escapeHtml(item.id) + '">' +
            '<div class="activity-item-head">' +
              '<span class="org-badge">' + escapeHtml(typeLabel(item.activity_type)) + "</span>" +
              '<span class="activity-item-subject">' + escapeHtml(item.subject || typeLabel(item.activity_type)) + "</span>" +
              '<span class="activity-item-status ' + statusClass + '">' + escapeHtml(statusText) + "</span>" +
            "</div>" +
            '<p class="activity-item-meta">' +
              [contact, escapeHtml(due), item.contact_email ? escapeHtml(item.contact_email) : ""]
                .filter(Boolean).join(" · ") +
            "</p>" +
            (item.description ? '<p class="activity-item-desc">' + escapeHtml(item.description) + "</p>" : "") +
            "</li>";
    }

    function render() {
        const host = document.getElementById("activity-timeline");
        if (!host) return;
        const data = ensureData();
        const contacts = [];
        const seen = new Set();
        data.items.forEach(function (item) {
            if (!item.contact_id || seen.has(item.contact_id)) return;
            seen.add(item.contact_id);
            contacts.push({ id: item.contact_id, name: item.contact_name || item.contact_email || item.contact_id });
        });
        const options = ['<option value="all"' + (data.filter === "all" ? " selected" : "") + ">" +
            escapeHtml(t("people-activity-all-contacts", "All contacts")) + "</option>"];
        contacts.forEach(function (contact) {
            options.push('<option value="' + escapeHtml(contact.id) + '"' +
                (data.filter === contact.id ? " selected" : "") + ">" + escapeHtml(contact.name) + "</option>");
        });
        const filtered = data.filter === "all"
            ? data.items
            : data.items.filter(function (item) { return String(item.contact_id || "") === data.filter; });
        const rows = filtered.map(itemHtml).join("");
        host.innerHTML = '<div class="activity-timeline-head"><h2>' +
            escapeHtml(t("people-activity-title", "Activity timeline")) + "</h2>" +
            '<label>' + escapeHtml(t("people-activity-filter-contact", "Contact")) +
            '<select data-activity-filter>' + options.join("") + "</select></label></div>" +
            '<p class="activity-count" role="status" aria-live="polite">' +
            escapeHtml(t("people-activity-count", "{count} events", { count: filtered.length })) + "</p>" +
            (rows
                ? '<ol class="activity-list">' + rows + "</ol>"
                : '<div class="empty-state" role="status" aria-live="polite"><p>' +
                  escapeHtml(t("people-activity-empty", "No activity yet")) + "</p></div>");
        const select = host.querySelector("[data-activity-filter]");
        if (select) {
            select.addEventListener("change", function () {
                data.filter = select.value;
                render();
            });
        }
        host.querySelectorAll("[data-activity-contact]").forEach(function (button) {
            button.addEventListener("click", function () {
                const id = button.getAttribute("data-activity-contact");
                if (typeof scope.openDeepLinkedContact === "function") scope.openDeepLinkedContact(id);
                else if (typeof scope.showContact === "function") scope.showContact(id);
            });
        });
    }

    async function loadActivity() {
        const host = injectTab();
        if (!host) return;
        const data = ensureData();
        if (!data.loaded) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' +
                escapeHtml(t("people-activity-loading", "Loading activity…")) + "</p></div>";
        }
        try {
            const items = await apiFetch("/api/people/activity?limit=100");
            if (!Array.isArray(items)) throw new TypeError("Invalid activity response");
            data.items = items;
            if (!items.some(item => item.contact_id && String(item.contact_id) === data.filter)) {
                data.filter = "all";
            }
            data.loaded = true;
            render();
        } catch (error) {
            data.loaded = false;
            data.items = [];
            host.innerHTML = '<div class="empty-state" role="alert"><p>' +
                escapeHtml(t(...scope.loadMessage(error?.status, "people-activity-error", "Could not load activity"))) + "</p>" +
                '<button type="button" class="btn btn-secondary" data-activity-retry>' +
                escapeHtml(t("people-activity-retry", "Retry")) + "</button></div>";
            const retry = host.querySelector("[data-activity-retry]");
            if (retry) retry.addEventListener("click", loadActivity);
        }
    }

    function addStylesheet() {
        if (document.querySelector('link[data-people-org-css]')) return;
        const link = document.createElement("link");
        link.rel = "stylesheet";
        link.href = "/suite/people/people-org.css?v=1";
        link.setAttribute("data-people-org-css", "1");
        document.head.appendChild(link);
    }

    function init() {
        addStylesheet();
        injectTab();
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();

    Object.assign(scope, { loadActivity: loadActivity, renderActivity: render });
})();
