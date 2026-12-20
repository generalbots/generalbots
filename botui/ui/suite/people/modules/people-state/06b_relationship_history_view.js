/*
 * #4114 — relationship-history view, filters, paging and partial-source
 * coverage. Pure data logic lives in 06_relationship_history.js and is exposed
 * as window.GBPeopleHistory so the offline regression can exercise it.
 */
(function () {
    "use strict";
    const scope = window.__peopleScope;
    const engine = window.GBPeopleHistory;
    if (!scope || !engine) return;
    const state = scope.state;
    const PAGE_SIZE = 6;
    const STORAGE_PREFIX = "gb-people-relationship:";    const SOURCE_LABEL = {
        xrm: ["people-history-source-xrm", "CRM activities"],
        tickets: ["people-history-source-tickets", "Support cases"],
        calendar: ["people-history-source-calendar", "Calendar"],
        marketing: ["people-history-source-marketing", "Marketing touches"],
    };
    const HISTORY_KEYS = [
        "people-history-title", "people-history-subtitle", "people-history-latest", "people-history-next",
        "people-history-latest-none", "people-history-next-none", "people-history-filter-organization",
        "people-history-filter-source", "people-history-filter-outstanding", "people-history-all-organizations",
        "people-history-all-sources", "people-history-role-line", "people-history-role-only",
        "people-history-org-only", "people-history-no-role", "people-history-no-org",
        "people-history-undated", "people-history-concurrent", "people-history-role-unknown-undated",
        "people-history-kind-appointment", "people-history-kind-support", "people-history-kind-activity",
        "people-history-kind-email", "people-history-status-outstanding", "people-history-status-done",
        "people-history-mirror-note", "people-history-conflict-note", "people-history-source-link",
        "people-history-inspect-aria", "people-history-return", "people-history-load-more",
        "people-history-empty", "people-history-loading", "people-history-coverage-partial",
        "people-history-coverage-retry", "people-history-coverage-unlinked", "people-history-due",
        "people-history-count", "people-history-source-xrm", "people-history-source-tickets",
        "people-history-source-calendar", "people-history-source-marketing",
    ];
    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallbackWith(fallback, params);
    }
    function fallbackWith(fallback, params) {
        return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
            return params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
        });
    }
    function escapeHtml(value) {
        return typeof scope.escapeHtml === "function"
            ? scope.escapeHtml(value)
            : String(value || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }
    function formatDate(value) {
        if (value === null || value === undefined || value === "") {
            return t("people-history-undated", "Date not recorded");
        }
        try {
            return new Date(value).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
        } catch (error) {
            return new Date(value).toISOString().slice(0, 10);
        }
    }
    function kindLabel(entry) {
        const kind = String(entry.kind || entry.origin || "").toLowerCase();
        if (entry.origin === "calendar" || kind.indexOf("appointment") >= 0 || kind.indexOf("meeting") >= 0) {
            return t("people-history-kind-appointment", "Appointment");
        }
        if (entry.origin === "tickets" || kind.indexOf("ticket") >= 0) {
            return t("people-history-kind-support", "Support case");
        }
        if (entry.origin === "marketing" || kind.indexOf("email") >= 0 ||
            kind.indexOf("open") >= 0 || kind.indexOf("click") >= 0) {
            return t("people-history-kind-email", "Email");
        }
        return t("people-history-kind-activity", "Activity");
    }
    function roleLine(entry) {
        const role = entry.roleName || "";
        const org = entry.organizationName || "";
        if (entry.relationCode === "concurrent") {
            return t("people-history-concurrent", "Concurrent roles: { $roles }", {
                roles: role + (org ? " (" + org + ")" : ""),
            });
        }
        if (entry.at === null) {
            return t("people-history-role-unknown-undated", "Role not applied to an undated event");
        }
        if (role && org) {
            return t("people-history-role-line", "{ $role } at { $organization }", {
                role: role, organization: org,
            });
        }
        if (role) return t("people-history-role-only", "{ $role } (organization not recorded)", { role: role });
        if (org) return t("people-history-org-only", "{ $organization } (role not recorded)", { organization: org });
        return t("people-history-no-role", "No role recorded") + " · " +
            t("people-history-no-org", "Organization not recorded");
    }
    function statusLine(entry) {
        if (entry.outstanding) return t("people-history-status-outstanding", "Open commitment");
        if (entry.confirmed) return t("people-history-status-done", "Confirmed");
        return "";
    }
    function summaryFor(history) {
        const latest = history.latest
            ? formatDate(history.latest.at) + " · " + (history.latest.subject || kindLabel(history.latest))
            : t("people-history-latest-none", "No confirmed interaction yet");
        const next = history.next
            ? formatDate(history.next.dueAt === null ? history.next.at : history.next.dueAt) + " · " +
                (history.next.subject || kindLabel(history.next))
            : t("people-history-next-none", "No open commitment");
        return {
            latest: t("people-history-latest", "Latest confirmed interaction: { $value }", { value: latest }),
            next: t("people-history-next", "Next open commitment: { $value }", { value: next }),
        };
    }
    function sourceLabel(source) {
        const pair = SOURCE_LABEL[source] || [source, source];
        return t(pair[0], pair[1]);
    }
    function organizationName(entries, value) {
        const found = (entries || []).find(function (entry) {
            return (entry.organizationId || entry.organizationName) === value;
        });
        return found ? (found.organizationName || value) : value;
    }
    function entryMarkup(entry, view, latestKey) {
        const expanded = view.expandedId === entry.key;
        const detailId = "people-history-detail-" + String(entry.key).replace(/[^a-zA-Z0-9_-]/g, "-");
        const flag = statusLine(entry);
        const latest = !!latestKey && entry.key === latestKey;
        const flagClass = (entry.outstanding ? " is-outstanding" : (entry.confirmed ? " is-confirmed" : "")) +
            (latest ? " is-latest" : "");
        return '<li class="people-history-item' + flagClass + '" data-history-item="' + escapeHtml(entry.key) +
            '" data-history-latest="' + (latest ? "1" : "0") + '">' +
            '<button type="button" class="people-history-entry" data-history-entry="' + escapeHtml(entry.key) + '"' +
            ' aria-expanded="' + (expanded ? "true" : "false") + '" aria-controls="' + detailId + '"' +
            ' aria-label="' + escapeHtml(t("people-history-inspect-aria", "Details for { $value }", {
                value: entry.subject || kindLabel(entry),
            })) + '">' +
            '<span class="people-history-date">' + escapeHtml(formatDate(entry.at)) + "</span>" +
            '<span class="people-history-kind">' + escapeHtml(kindLabel(entry)) + "</span>" +
            '<span class="people-history-subject">' + escapeHtml(entry.subject || sourceLabel(entry.origin)) + "</span>" +
            '<span class="people-history-role">' + escapeHtml(roleLine(entry)) + "</span>" +
            (flag ? '<span class="people-history-flag">' + escapeHtml(flag) + "</span>" : "") +
            "</button>" +
            (expanded ? '<div class="people-history-detail" id="' + detailId + '" role="region" aria-label="' +
                escapeHtml(entry.subject || kindLabel(entry)) + '">' +
                (entry.description ? "<p>" + escapeHtml(entry.description) + "</p>" : "") +
                (entry.dueAt !== null && entry.outstanding
                    ? '<p class="people-history-due">' + escapeHtml(t("people-history-due", "Due { $date }", {
                        date: formatDate(entry.dueAt),
                    })) + "</p>" : "") +
                (entry.crossSource && entry.mirrors && entry.mirrors.length
                    ? '<p class="people-history-mirror">' + escapeHtml(t("people-history-mirror-note",
                        "Same record from { $count } sources; showing the authoritative one.",
                        { count: entry.mirrorCount || entry.mirrors.length + 1 })) + "</p>" : "") +
                (entry.conflict ? '<p class="people-history-conflict">' +
                    escapeHtml(t("people-history-conflict-note",
                        "Sources disagree; the authoritative record is shown.")) + "</p>" : "") +
                (entry.sourceUrl ? '<a class="people-history-link" href="' + escapeHtml(entry.sourceUrl) +
                    '" target="_blank" rel="noopener">' +
                    escapeHtml(t("people-history-source-link", "Open source record")) + "</a>" : "") +
                '<button type="button" class="people-history-return" data-history-return="' +
                escapeHtml(entry.key) + '">' + escapeHtml(t("people-history-return", "Return to timeline")) +
                "</button></div>" : "") +
            "</li>";
    }
    function render(history, view) {
        const active = view || {};
        const filters = active.filters || {};
        const entries = engine.filterEntries(history.entries, filters);
        const shown = Math.max(PAGE_SIZE, active.shown || PAGE_SIZE);
        const summary = summaryFor(history);
        const coverage = history.coverage || {};
        let coverageHtml = "";
        if (coverage.partial) {
            const names = (coverage.failed || []).map(sourceLabel).join(", ");
            coverageHtml = '<p class="people-history-coverage" role="status" aria-live="polite">' +
                escapeHtml(t("people-history-coverage-partial",
                    "Partial history: { $sources } could not be loaded.", { sources: names })) +
                ' <button type="button" class="people-history-retry" data-history-retry>' +
                escapeHtml(t("people-history-coverage-retry", "Retry")) + "</button></p>";
        }
        if (history.unlinked) {
            coverageHtml += '<p class="people-history-coverage" role="status" aria-live="polite">' +
                escapeHtml(t("people-history-coverage-unlinked",
                    "{ $count } records were not linked because they carry no explicit person identity.",
                    { count: history.unlinked })) + "</p>";
        }
        const organizationOptions = ['<option value="all">' +
            escapeHtml(t("people-history-all-organizations", "All organizations")) + "</option>"];
        (history.organizations || []).forEach(function (value) {
            organizationOptions.push('<option value="' + escapeHtml(value) + '"' +
                (filters.organization === value ? " selected" : "") + ">" +
                escapeHtml(organizationName(history.entries, value)) + "</option>");
        });
        if (history.entries.some(function (entry) { return !(entry.organizationId || entry.organizationName); })) {
            organizationOptions.push('<option value="__none__"' +
                (filters.organization === "__none__" ? " selected" : "") + ">" +
                escapeHtml(t("people-history-no-org", "Organization not recorded")) + "</option>");
        }
        const sourceOptions = ['<option value="all">' +
            escapeHtml(t("people-history-all-sources", "All sources")) + "</option>"];
        engine.SOURCE_ORDER.forEach(function (source) {
            if (!history.sources.some(function (item) { return item.id === source && item.count > 0; })) return;
            sourceOptions.push('<option value="' + source + '"' +
                (filters.source === source ? " selected" : "") + ">" + escapeHtml(sourceLabel(source)) + "</option>");
        });
        const list = entries.slice(0, shown).map(function (entry) {
            return entryMarkup(entry, active, history.latest && history.latest.key);
        }).join("");
        return '<section class="people-history-section" aria-labelledby="people-history-title">' +
            '<header class="people-history-head"><h3 id="people-history-title">' +
            escapeHtml(t("people-history-title", "Relationship history")) + "</h3>" +
            '<p class="people-history-subtitle">' + escapeHtml(t("people-history-subtitle",
                "Roles and commitments across organizations")) + "</p>" +
            '<p class="people-history-summary">' + escapeHtml(summary.latest) + "</p>" +
            '<p class="people-history-summary">' + escapeHtml(summary.next) + "</p></header>" +
            '<div class="people-history-filters" role="group" aria-label="' +
            escapeHtml(t("people-history-title", "Relationship history")) + '">' +
            '<label>' + escapeHtml(t("people-history-filter-organization", "Organization")) +
            '<select data-history-filter="organization">' + organizationOptions.join("") + "</select></label>" +
            '<label>' + escapeHtml(t("people-history-filter-source", "Source")) +
            '<select data-history-filter="source">' + sourceOptions.join("") + "</select></label>" +
            '<label class="people-history-check"><input type="checkbox" data-history-filter="outstanding"' +
            (filters.outstanding ? " checked" : "") + "> " +
            escapeHtml(t("people-history-filter-outstanding", "Outstanding only")) + "</label></div>" +
            coverageHtml +
            '<p class="people-history-count" role="status" aria-live="polite">' +
            escapeHtml(t("people-history-count", "{ $count } events", { count: entries.length })) + "</p>" +
            (list ? '<ol class="people-history-list">' + list + "</ol>" :
                '<p class="people-history-empty" role="status" aria-live="polite">' +
                escapeHtml(t("people-history-empty", "No relationship events for this person yet.")) + "</p>") +
            (entries.length > shown
                ? '<button type="button" class="people-history-more" data-history-more>' +
                    escapeHtml(t("people-history-load-more", "Load more")) + "</button>" : "") +
            "</section>";
    }

    function defaultView() {
        return {
            filters: { organization: "all", source: "all", outstanding: false },
            shown: PAGE_SIZE,
            expandedId: null,
            scrollTop: 0,
        };
    }

    function readView(contactId) {
        state.historyViews = state.historyViews || {};
        let saved = state.historyViews[contactId];
        if (!saved) {
            try {
                saved = JSON.parse(sessionStorage.getItem(STORAGE_PREFIX + contactId) || "null");
            } catch (error) {
                saved = null;
            }
        }
        const view = defaultView();
        if (saved && typeof saved === "object") {
            view.filters = Object.assign(view.filters, saved.filters || {});
            view.shown = Number(saved.shown) > 0 ? Number(saved.shown) : PAGE_SIZE;
            view.expandedId = saved.expandedId || null;
            view.scrollTop = Number(saved.scrollTop) || 0;
        }
        state.historyViews[contactId] = view;
        return view;
    }

    function writeView(contactId, view) {
        state.historyViews = state.historyViews || {};
        state.historyViews[contactId] = view;
        try {
            sessionStorage.setItem(STORAGE_PREFIX + contactId, JSON.stringify(view));
        } catch (error) {
            /* private mode: the in-memory view still preserves the filters */
        }
    }

    function mount() {
        return document.querySelector("[data-relationship-history]");
    }

    function paint(contact, history) {
        const node = mount();
        if (!node || !state.currentContact || state.currentContact.id !== contact.id) return;
        const view = readView(contact.id);
        node.innerHTML = render(history, view);
        node.hidden = false;
        const list = node.querySelector(".people-history-list");
        if (list && view.scrollTop) list.scrollTop = view.scrollTop;
        if (view.expandedId) {
            const trigger = node.querySelector('[data-history-entry="' + cssEscape(view.expandedId) + '"]');
            if (trigger) trigger.focus();
        }
    }

    function cssEscape(value) {
        return String(value).replace(/["\\]/g, "\\$&");
    }

    function listFrom(data, key) {
        if (Array.isArray(data)) return data;
        if (!data || typeof data !== "object") return [];
        if (Array.isArray(data[key])) return data[key];
        if (Array.isArray(data.items)) return data.items;
        if (Array.isArray(data.tickets)) return data.tickets;
        return [];
    }

    async function getJson(url) {
        if (typeof fetch !== "function") throw new Error("fetch unavailable");
        const response = await fetch(url, {
            headers: scope.authHeaders({ Accept: "application/json" }),
            credentials: "same-origin",
        });
        if (!response.ok) throw new Error("HTTP " + response.status);
        const type = response.headers && response.headers.get ? response.headers.get("content-type") || "" : "";
        if (type && type.indexOf("json") < 0) throw new Error("HTTP " + response.status + " (not JSON)");
        return response.json();
    }

    function sourceUrls(contact) {
        const id = encodeURIComponent(contact.id);
        return {
            xrm: "/api/xrm/activities?limit=200",
            tickets: "/api/tickets?limit=200",
            calendar: "/api/contacts/" + id + "/events?limit=100",
            marketing: "/api/xrm/revenue/contacts/" + id + "/timeline",
        };
    }

    async function loadHistory(contact, only) {
        const urls = sourceUrls(contact);
        const cached = state.historyCache && state.historyCache[contact.id];
        const records = (cached && cached.records) || {};
        const errors = Object.assign({}, (cached && cached.errors) || {});
        const targets = engine.SOURCE_ORDER.filter(function (source) { return !only || only.indexOf(source) >= 0; });
        targets.forEach(function (source) { delete errors[source]; });
        const results = await Promise.all(targets.map(function (source) {
            return getJson(urls[source]).then(function (data) {
                return { id: source, ok: true, data: data };
            }).catch(function (error) {
                return { id: source, ok: false, error: error };
            });
        }));
        results.forEach(function (result) {
            if (result.ok) {
                records[result.id] = listFrom(result.data, result.id);
                delete errors[result.id];
            } else {
                errors[result.id] = (result.error && result.error.message) || "error";
            }
        });
        state.historyCache = state.historyCache || {};
        state.historyCache[contact.id] = {
            records: records,
            errors: errors,
            history: engine.buildHistory({ contact: contact, records: records, errors: errors }),
        };
        paint(contact, state.historyCache[contact.id].history);
    }

    function renderRelationshipHistory(contact) {
        const node = mount();
        if (!node || !contact) return;
        bind();
        node.hidden = false;
        const cached = state.historyCache && state.historyCache[contact.id];
        if (cached) {
            cached.history = engine.buildHistory({ contact: contact, records: cached.records, errors: cached.errors });
            paint(contact, cached.history);
            return;
        }
        node.innerHTML = '<p class="people-history-loading" role="status" aria-live="polite">' +
            escapeHtml(t("people-history-loading", "Loading relationship history…")) + "</p>";
        loadHistory(contact);
    }

    function updateView(contactId, change) {
        const view = readView(contactId);
        change(view);
        writeView(contactId, view);
        const contact = state.currentContact;
        const cached = state.historyCache && state.historyCache[contactId];
        if (contact && contact.id === contactId && cached) paint(contact, cached.history);
        return view;
    }

    function bind() {
        if (window.__peopleHistoryBound) return;
        window.__peopleHistoryBound = true;
        document.addEventListener("change", function (event) {
            const filter = event.target && event.target.closest && event.target.closest("[data-history-filter]");
            const contact = state.currentContact;
            if (!filter || !contact) return;
            const name = filter.getAttribute("data-history-filter");
            const value = filter.type === "checkbox" ? !!filter.checked : filter.value;
            updateView(contact.id, function (view) {
                view.filters[name] = value;
                view.shown = PAGE_SIZE;
            });
            const fresh = mount();
            const control = fresh && fresh.querySelector('[data-history-filter="' + name + '"]');
            if (control) control.focus();
        });
        document.addEventListener("click", function (event) {
            const target = event.target;
            const contact = state.currentContact;
            if (!target || !target.closest || !contact) return;
            const entry = target.closest("[data-history-entry]");
            if (entry) {
                const key = entry.getAttribute("data-history-entry");
                updateView(contact.id, function (view) {
                    view.expandedId = view.expandedId === key ? null : key;
                    view.scrollTop = (entry.closest(".people-history-list") || {}).scrollTop || 0;
                });
                return;
            }
            const back = target.closest("[data-history-return]");
            if (back) {
                const key = back.getAttribute("data-history-return");
                updateView(contact.id, function (view) { view.expandedId = null; });
                const node = mount();
                const trigger = node && node.querySelector('[data-history-entry="' + cssEscape(key) + '"]');
                if (trigger) trigger.focus();
                return;
            }
            if (target.closest("[data-history-more]")) {
                updateView(contact.id, function (view) { view.shown += PAGE_SIZE; });
                return;
            }
            if (target.closest("[data-history-retry]")) {
                const cached = state.historyCache && state.historyCache[contact.id];
                const failed = cached ? Object.keys(cached.errors || {}) : [];
                loadHistory(contact, failed.length ? failed : null);
            }
        });
    }

    bind();
    window.GBPeopleHistoryView = {
        HISTORY_KEYS: HISTORY_KEYS,
        render: render,
        summaryFor: summaryFor,
        roleLine: roleLine,
        kindLabel: kindLabel,
        readView: readView,
        writeView: writeView,
        defaultView: defaultView,
        sourceUrls: sourceUrls,
    };
    scope.renderRelationshipHistory = renderRelationshipHistory;
})();
