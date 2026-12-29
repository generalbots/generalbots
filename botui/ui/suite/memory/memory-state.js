"use strict";

/* #3493 — memory list/state. The module is re-executed when the app window is
 * reopened, so state is preserved on window.GBMemory and every DOM binding is
 * idempotent. The detail panel lives in memory-review.js. */

var MEM_KINDS = ["fact", "preference", "goal", "event"];
var MEM_SELECTION_KEY = "gb-memory-selected-id";
var MEM_STATE_DEFAULTS = {
    items: [], kinds: [], kindFilter: "", sourceFilter: "", dateFilter: "",
    query: "", searchTimer: null, offset: 0, limit: 100, hasMore: false,
    loading: false, loadingMore: false, filterVersion: 0, requestVersion: 0,
    loadingMoreVersion: 0,
    loadFailed: false, selectedId: null, pendingSelection: "",
    draft: "", forgetOpen: false, saving: false, forgetting: false, pinning: false,
    lastFocus: null, assistContext: "",
    saveRequests: {}, forgetRequests: {}, pinRequests: {},
    draftRevision: 0, appliedDraftRevision: 0, selectionRevision: 0
};
var MemState = window.GBMemory && window.GBMemory.state;
if (!MemState) MemState = {};
Object.keys(MEM_STATE_DEFAULTS).forEach(function (key) {
    if (!(key in MemState)) MemState[key] = MEM_STATE_DEFAULTS[key];
});

async function memApi(endpoint, options = {}) {
    const headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    const hasAuth = typeof window.GBSecurity?.buildAuthHeaders === "function";
    if (!hasAuth && endpoint.startsWith("/api/memory/") &&
        /^(POST|PUT|PATCH|DELETE)$/i.test(options.method) &&
        !Object.keys(headers).some(key => key.toLowerCase() === "x-csrf-token")) {
        // Direct page loads lack the shell. Match its newest-cookie rule.
        let cookies;
        try { cookies = document.cookie || ""; } catch { cookies = ""; }
        const tokens = cookies.split(/;\s*/).filter(c => c.startsWith("csrf_token=") && c.length > 11);
        const issued = token => parseInt(token.split(".")[1], 10) || 0;
        const latest = tokens.reduce((a, b) => issued(b) >= issued(a) ? b : a, "");
        if (latest) headers["X-CSRF-Token"] = latest.slice(11);
    }
    const authHeaders = hasAuth ? window.GBSecurity.buildAuthHeaders(headers) : headers;
    const init = { credentials: "same-origin", ...options, headers: authHeaders };
    const response = await (typeof window.GBSession?.fetch === "function" ? window.GBSession.fetch(endpoint, init) : fetch(endpoint, init));
    if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        const localized = memT("memory-request-failed", "Request failed ({status})", { status: response.status });
        const unavailable = [403, 404].includes(response.status) &&
            endpoint.startsWith("/api/memory/items/") && /^(PUT|PATCH|POST|DELETE)$/i.test(options.method);
        const error = new Error(unavailable
            ? memT("memory-write-unavailable", "This memory is unavailable or you cannot change it.")
            : body?.error || localized);
        error.status = response.status;
        throw error;
    }
    return response.json();
}

function memEsc(value) {
    const div = document.createElement("div");
    div.textContent = value == null ? "" : String(value);
    return div.innerHTML;
}

function memT(key, fallback, params) {
    const text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    return !params ? text : text.replace(/\{\s*\$?(\w+)\s*\}/g, (match, name) =>
        Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match);
}

function memKindLabel(kind) {
    const value = String(kind || "fact");
    if (MEM_KINDS.indexOf(value) === -1) return value;
    return memT("memory-kind-" + value, value);
}

function memContextKey() {
    const session = window.__GB_SESSION__ || window.GBSession && window.GBSession.getUser && window.GBSession.getUser() || {};
    const workspace = session.workspace_id || session.workspace || session.organization_id || session.org_id || "";
    const branch = session.branch_id || "";
    return String(workspace) + "|" + String(branch);
}

function memSetState(message, isError) {
    const el = document.getElementById("mem-state");
    if (!el) return;
    el.textContent = message || "";
    el.classList.toggle("error", !!isError);
}

function memDate(value) {
    const date = new Date(value || 0);
    if (!date || Number.isNaN(date.getTime())) return "";
    try {
        return date.toLocaleDateString();
    } catch (e) {
        return date.toISOString().slice(0, 10);
    }
}

function memDateInFilter(item, filter) {
    if (!filter) return true;
    const created = new Date(item.updated_at || item.created_at || 0);
    if (Number.isNaN(created.getTime())) return false;
    const now = new Date();
    if (filter === "today") return created.toDateString() === now.toDateString();
    const days = filter === "7d" ? 7 : 30;
    const age = now.getTime() - created.getTime();
    return age >= 0 && age <= days * 86400000;
}

function memStoredSelection() {
    try { return sessionStorage.getItem(MEM_SELECTION_KEY) || ""; } catch (e) { return ""; }
}

function memStoreSelection(id) {
    try {
        if (id) sessionStorage.setItem(MEM_SELECTION_KEY, String(id));
        else sessionStorage.removeItem(MEM_SELECTION_KEY);
    } catch (e) { /* private mode */ }
}

function filteredItems() {
    return MemState.items.filter(function (item) {
        if (MemState.kindFilter && item.kind !== MemState.kindFilter) return false;
        if (MemState.sourceFilter && String(item.source || "") !== MemState.sourceFilter) return false;
        if (!memDateInFilter(item, MemState.dateFilter)) return false;
        if (MemState.query) {
            const q = MemState.query.toLowerCase();
            if (!String(item.content || "").toLowerCase().includes(q)) return false;
        }
        return true;
    }).sort(function (a, b) {
        if (!!b.pinned !== !!a.pinned) return b.pinned ? 1 : -1;
        return new Date(b.updated_at || b.created_at) - new Date(a.updated_at || a.created_at);
    });
}

function renderSourceOptions() {
    const select = document.getElementById("mem-source-filter");
    if (!select) return;
    const sources = [...new Set(MemState.items.map(i => String(i.source || "")).filter(Boolean))].sort();
    const current = MemState.sourceFilter && sources.indexOf(MemState.sourceFilter) !== -1
        ? MemState.sourceFilter : "";
    if (current !== MemState.sourceFilter) MemState.sourceFilter = current;
    let html = '<option value="">' + memEsc(memT("memory-filter-all-sources", "All sources")) + "</option>";
    sources.forEach(function (source) {
        html += '<option value="' + memEsc(source) + '"' + (source === current ? " selected" : "") + ">" +
            memEsc(source) + "</option>";
    });
    select.innerHTML = html;
    select.value = current;
}

function renderKindChips() {
    const row = document.getElementById("mem-kind-chips");
    if (!row) return;
    const counts = {};
    for (const item of MemState.items) counts[item.kind] = (counts[item.kind] || 0) + 1;
    const kinds = [...new Set(MEM_KINDS.concat(MemState.kinds))].filter(k => k !== "");
    let html = '<button type="button" class="mem-chip' + (MemState.kindFilter === "" ? " active" : "") +
        '" data-mem-kind="">' + memEsc(memT("memory-filter-all-kinds", "All")) + " (" + MemState.items.length + ")</button>";
    for (const kind of kinds) {
        html += '<button type="button" class="mem-chip' + (MemState.kindFilter === kind ? " active" : "") +
            '" data-mem-kind="' + memEsc(kind) + '">' + memEsc(memKindLabel(kind)) + " (" + (counts[kind] || 0) + ")</button>";
    }
    row.innerHTML = html;
}

function memRowHtml(item) {
    const selected = item.id === MemState.selectedId;
    const snippet = String(item.content || "").replace(/\s+/g, " ").slice(0, 140);
    const date = memDate(item.updated_at || item.created_at);
    return '<button type="button" class="mem-row' + (selected ? " selected" : "") +
        '" role="option" aria-selected="' + (selected ? "true" : "false") +
        '" data-mem-row="' + memEsc(item.id) + '">' +
        '<span class="mem-row-top"><span class="mem-kind-badge">' + memEsc(memKindLabel(item.kind || "fact")) + "</span>" +
        (item.pinned ? '<span class="mem-row-pin" aria-hidden="true">★</span>' : "") + "</span>" +
        '<span class="mem-row-text">' + memEsc(snippet) + "</span>" +
        '<span class="mem-row-meta"><span>' + memEsc(item.source || "") + "</span><span>" + memEsc(date) + "</span></span>" +
        "</button>";
}

function renderList() {
    const list = document.getElementById("mem-list");
    if (!list) return;
    renderSourceOptions();
    const items = filteredItems();
    const count = document.getElementById("mem-count");
    if (count) count.textContent = items.length + " " + memT("memory-count-label", "memories");
    renderKindChips();
    list.setAttribute("aria-busy", MemState.loading || MemState.loadingMore ? "true" : "false");
    if (MemState.loading) {
        list.innerHTML = '<div class="mem-empty" role="status">' +
            memEsc(memT("label-loading", "Loading…")) + "</div>";
        return;
    }
    if (MemState.loadFailed && !MemState.items.length) {
        list.innerHTML = '<div class="mem-empty error" role="status">' +
            memEsc(memT("memory-load-failed", "Could not load memories. This is not an empty list; try again.")) + "</div>";
        return;
    }
    if (!items.length) {
        const message = MemState.items.length || MemState.query || MemState.kindFilter || MemState.dateFilter
            ? memT("memory-empty-filtered", "No memories match these filters.")
            : memT("memory-empty", "Nothing remembered yet. The assistant adds facts as you chat; search or filter above.");
        list.innerHTML = '<div class="mem-empty" role="status">' + memEsc(message) + "</div>";
    } else {
        list.innerHTML = items.map(memRowHtml).join("");
    }
    if (MemState.hasMore) {
        const more = document.createElement("button");
        more.type = "button";
        more.className = "mem-btn ghost mem-more";
        more.setAttribute("data-mem-more", "1");
        more.textContent = memT("memory-load-more", "Load more");
        list.appendChild(more);
    }
}

function renderAll() {
    renderList();
    if (window.GBMemoryReview && typeof window.GBMemoryReview.render === "function") {
        window.GBMemoryReview.render();
    }
}

/* Chooses the current row without dropping a meaningful selection when a
 * refresh, a reopen or a Chat return lands on a page that still contains it. */
function memResolveSelection(items, current, preferred) {
    const has = function (id) { return items.some(function (item) { return item.id === id; }); };
    if (preferred && has(preferred)) return preferred;
    if (current && has(current)) return current;
    return items.length ? items[0].id : null;
}

function memAssistContext(item) {
    return item
        ? String(item.kind || "fact") + ": " + String(item.content || "").replace(/\s+/g, " ").slice(0, 100)
        : "";
}

function memRecheck() {
    if (!MemState.selectedId) return Promise.resolve(false);
    return memApi("/api/memory/items/" + encodeURIComponent(MemState.selectedId))
        .then(function (data) { return !!(data && data.memory); })
        .catch(function () { return false; });
}

async function loadItems(reset) {
    const replace = reset !== false;
    if (!replace && (MemState.loading || MemState.loadingMore)) return;
    const filterVersion = MemState.filterVersion;
    const requestVersion = replace ? MemState.requestVersion + 1 : MemState.requestVersion;
    if (replace) {
        MemState.requestVersion = requestVersion;
        MemState.loading = true;
        MemState.loadingMore = false;
        MemState.loadingMoreVersion = 0;
        MemState.loadFailed = false;
        renderAll();
    } else {
        MemState.loadingMore = true;
        MemState.loadingMoreVersion = requestVersion;
    }
    const query = MemState.query;
    const kind = MemState.kindFilter;
    const offset = replace ? 0 : MemState.offset;
    const isCurrentRequest = function () {
        return requestVersion === MemState.requestVersion && filterVersion === MemState.filterVersion;
    };
    try {
        const params = new URLSearchParams();
        if (kind) params.set("kind", kind);
        if (query) params.set("q", query);
        if (offset > 0) params.set("offset", String(offset));
        const qs = params.toString();
        const data = await memApi("/api/memory/items" + (qs ? "?" + qs : ""));
        if (!isCurrentRequest()) return;
        const page = data.items || [];
        MemState.items = replace ? page : MemState.items.concat(page);
        MemState.limit = data.limit || MemState.limit;
        MemState.offset = offset + page.length;
        MemState.hasMore = page.length > 0 && page.length >= MemState.limit;
        MemState.kinds = [...new Set(MemState.items.map(i => i.kind).filter(Boolean))];
        const preferred = MemState.pendingSelection || memStoredSelection();
        const previousSelection = MemState.selectedId;
        MemState.selectedId = memResolveSelection(MemState.items, MemState.selectedId, preferred);
        if (previousSelection !== MemState.selectedId) {
            MemState.forgetOpen = false;
            MemState.selectionRevision += 1;
        }
        MemState.pendingSelection = MemState.selectedId === preferred ? "" : MemState.pendingSelection;
        memStoreSelection(MemState.selectedId);
        const selected = MemState.items.find(i => i.id === MemState.selectedId);
        const keepDirtyDraft = selected && selected.id === previousSelection &&
            MemState.draftRevision !== MemState.appliedDraftRevision;
        if (!keepDirtyDraft) {
            MemState.draft = selected ? String(selected.content || "") : "";
            MemState.appliedDraftRevision = MemState.draftRevision;
        }
        if (selected && window.GBMemoryReview) window.GBMemoryReview.rememberReturn(selected);
        MemState.loadFailed = false;
        if (replace) MemState.loading = false;
        else MemState.loadingMore = false;
        memSetState("");
        renderAll();
    } catch (err) {
        if (!isCurrentRequest()) return;
        if (replace) MemState.loading = false;
        else MemState.loadingMore = false;
        MemState.loadFailed = true;
        memSetState(memT("memory-load-error", "Failed to load memories: {error}", { error: err.message }), true);
        renderAll();
    } finally {
        if (replace && isCurrentRequest()) MemState.loading = false;
        if (!replace && isCurrentRequest() && MemState.loadingMoreVersion === requestVersion) {
            MemState.loadingMore = false;
            MemState.loadingMoreVersion = 0;
        }
    }
}

function loadMoreItems() {
    if (!MemState.hasMore) return;
    loadItems(false);
}

function memInvalidateFilter() {
    MemState.filterVersion += 1;
    MemState.loading = true;
    MemState.loadingMore = false;
    MemState.loadingMoreVersion = 0;
    MemState.loadFailed = false;
    renderAll();
}

function memMountAssistant() {
    if (!window.GBAppAssist) return;
    const root = document.getElementById("memory-app");
    const button = document.getElementById("mem-ask");
    if (!root || !button) return;
    if (root.querySelector && root.querySelector(".gb-assist-panel")) return;
    const selected = MemState.items.find(i => i.id === MemState.selectedId);
    MemState.memAssist = window.GBAppAssist.mount(root, {
        app: "memory",
        appName: memT("app-memory-name", "Memory"),
        button: button,
        context: memAssistContext(selected),
        question: memT("memory-ask-question", "What can I do with the memory controls?"),
        optIn: true,
        optInLabel: memT("memory-use-item-context", "Use the selected memory as context"),
        recheck: memRecheck,
        onOpen: function () {
            if (window.GBMemoryReview) window.GBMemoryReview.rememberReturn();
        }
    });
}

function memApplyIcons(root) {
    if (!root || !root.querySelectorAll) return;
    root.querySelectorAll("[data-mem-icon]").forEach(function (el) {
        if (el.getAttribute("data-mem-icon-done")) return;
        const name = el.getAttribute("data-mem-icon");
        if (window.GBIcons && typeof window.GBIcons.html === "function") {
            el.innerHTML = window.GBIcons.html(name, 15);
        }
        el.setAttribute("data-mem-icon-done", "1");
    });
}

function memBind(el, type, handler) {
    if (!el || !el.addEventListener) return;
    const flag = "memBound" + type;
    if (el[flag]) return;
    el[flag] = true;
    el.addEventListener(type, handler);
}

function memDocumentClick(event) {
    const target = event && event.target;
    if (!target || typeof target.closest !== "function") return;
    const review = window.GBMemoryReview;
    if (!review) return;
    const row = target.closest("[data-mem-row]");
    if (row) {
        const id = row.getAttribute("data-mem-row");
        if (id !== MemState.selectedId) review.select(id);
        else document.getElementById("mem-detail-text")?.focus();
        return;
    }
    if (target.closest("[data-mem-save]")) { review.save(); return; }
    if (target.closest("[data-mem-cancel]")) { review.cancel(); return; }
    if (target.closest("[data-mem-forget-confirm]")) { review.forget(); return; }
    if (target.closest("[data-mem-forget]")) { review.openForget(); return; }
    if (target.closest("[data-mem-forget-cancel]")) { review.cancelForget(); }
}

function memAttach() {
    const root = document.getElementById("memory-app");
    if (!root) return;
    memApplyIcons(root);
    const search = document.getElementById("mem-search");
    memBind(search, "input", function () {
        clearTimeout(MemState.searchTimer);
        MemState.query = search.value.trim();
        memInvalidateFilter();
        MemState.searchTimer = setTimeout(function () {
            loadItems();
        }, 350);
    });
    const source = document.getElementById("mem-source-filter");
    memBind(source, "change", function () {
        MemState.sourceFilter = source.value;
        renderAll();
    });
    const date = document.getElementById("mem-date-filter");
    memBind(date, "change", function () {
        MemState.dateFilter = date.value;
        renderAll();
    });
    if (window.GBMemoryModals) window.GBMemoryModals.attach();
    if (window.GBMemoryReview) window.GBMemoryReview.attach();
    if (window.GBAppAssist) memMountAssistant();
    loadItems();
}

window.GBMemory = {
    version: 3493,
    state: MemState,
    api: memApi,
    esc: memEsc,
    t: memT,
    contextKey: memContextKey,
    setState: memSetState,
    render: renderAll,
    renderList: renderList,
    load: loadItems,
    filteredItems: filteredItems,
    dateInFilter: memDateInFilter,
    kindLabel: memKindLabel,
    rowHtml: memRowHtml,
    resolveSelection: memResolveSelection,
    assistContext: memAssistContext,
    recheck: memRecheck,
    storedSelection: memStoredSelection,
    storeSelection: memStoreSelection,
    attach: memAttach
};

if (!window.__GBMemoryClickBound) {
    window.__GBMemoryClickBound = true;
    document.addEventListener("click", function (event) { memDocumentClick(event); });
}

memAttach();
