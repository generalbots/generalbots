"use strict";

const MemState = {
    items: [],
    kinds: [],
    kindFilter: "",
    sourceFilter: "",
    dateFilter: "",
    query: "",
    searchTimer: null,
    offset: 0,
    limit: 100,
    hasMore: false,
    loading: false,
    loadFailed: false,
    selectedId: null,
    draft: "",
    forgetOpen: false,
    saving: false
};

function memToken() {
    return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
}

async function memApi(endpoint, options = {}) {
    const headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    const token = memToken();
    if (token) headers["Authorization"] = "Bearer " + token;
    const request = (window.GBSession && typeof window.GBSession.fetch === "function")
        ? window.GBSession.fetch(endpoint, Object.assign({}, options, { headers }))
        : fetch(endpoint, Object.assign({ credentials: "same-origin" }, options, { headers }));
    const response = await request;
    if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        throw new Error(body.error || "Request failed (" + response.status + ")");
    }
    return response.json();
}

function memEsc(value) {
    const div = document.createElement("div");
    div.textContent = value == null ? "" : String(value);
    return div.innerHTML;
}

function memT(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

function memSetState(message, isError) {
    const el = document.getElementById("mem-state");
    if (!el) return;
    el.textContent = message || "";
    el.classList.toggle("error", !!isError);
}

const MEM_KINDS = ["fact", "preference", "goal", "event"];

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
    return now.getTime() - created.getTime() <= days * 86400000;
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
            '" data-mem-kind="' + memEsc(kind) + '">' + memEsc(kind) + " (" + (counts[kind] || 0) + ")</button>";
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
        '<span class="mem-row-top"><span class="mem-kind-badge">' + memEsc(item.kind || "fact") + "</span>" +
        (item.pinned ? '<span class="mem-row-pin" aria-hidden="true">★</span>' : "") + "</span>" +
        '<span class="mem-row-text">' + memEsc(snippet) + "</span>" +
        '<span class="mem-row-meta"><span>' + memEsc(item.source || "") + "</span><span>" + memEsc(date) + "</span></span>" +
        "</button>";
}

function renderList() {
    const list = document.getElementById("mem-list");
    if (!list) return;
    const items = filteredItems();
    const count = document.getElementById("mem-count");
    if (count) count.textContent = MemState.items.length + " " + memT("memory-count-label", "memories");
    renderSourceOptions();
    renderKindChips();
    if (MemState.loadFailed && !MemState.items.length) {
        list.innerHTML = '<div class="mem-empty error">' +
            memEsc(memT("memory-load-failed", "Could not load memories. This is not an empty list; try again.")) + "</div>";
        return;
    }
    list.innerHTML = items.length
        ? items.map(memRowHtml).join("")
        : '<div class="mem-empty">' + memEsc(memT("memory-empty-filtered", "No memories match these filters.")) + "</div>";
    if (MemState.hasMore) {
        const more = document.createElement("button");
        more.type = "button";
        more.className = "mem-btn ghost mem-more";
        more.setAttribute("data-mem-more", "1");
        more.textContent = memT("memory-load-more", "Load more");
        list.appendChild(more);
    }
}

function updateCompare() {
    const compare = document.getElementById("mem-compare");
    if (!compare) return;
    const item = MemState.items.find(i => i.id === MemState.selectedId);
    if (!item) return;
    const original = String(item.content || "");
    const draft = String(MemState.draft || "");
    compare.hidden = original === draft;
    const before = compare.querySelector("[data-mem-before]");
    const after = compare.querySelector("[data-mem-after]");
    if (before) before.textContent = original;
    if (after) after.textContent = draft;
}

function renderDetail() {
    const detail = document.getElementById("mem-detail");
    if (!detail) return;
    const item = MemState.items.find(i => i.id === MemState.selectedId);
    if (!item) {
        detail.innerHTML = '<div class="mem-detail-empty">' +
            memEsc(memT("memory-detail-empty", "Select a memory to review it.")) + "</div>";
        return;
    }
    detail.innerHTML =
        '<header class="mem-detail-head">' +
        '<span class="mem-kind-badge">' + memEsc(item.kind || "fact") + "</span>" +
        '<span class="mem-detail-meta">' + memEsc(item.source || "") + " · " +
        memEsc(memDate(item.updated_at || item.created_at)) + "</span>" +
        '<button type="button" class="mem-pin-btn' + (item.pinned ? " pinned" : "") +
        '" data-mem-pin="' + memEsc(item.id) + '" aria-pressed="' + (!!item.pinned) +
        '" aria-label="' + memEsc(memT(item.pinned ? "memory-unpin" : "memory-pin", item.pinned ? "Unpin memory" : "Pin memory")) + '">' +
        (item.pinned ? "★" : "☆") + "</button></header>" +
        '<label class="mem-detail-field"><span>' + memEsc(memT("dashboards-content", "Content")) + "</span>" +
        '<textarea id="mem-detail-text" rows="5" aria-label="' + memEsc(memT("memory-detail-content-label", "Memory content")) + '">' +
        memEsc(String(MemState.draft || "")) + "</textarea></label>" +
        '<div class="mem-compare" id="mem-compare" hidden>' +
        '<div class="mem-compare-col"><span>' + memEsc(memT("memory-before", "Before")) + "</span><pre data-mem-before></pre></div>" +
        '<div class="mem-compare-col"><span>' + memEsc(memT("memory-after", "After")) + "</span><pre data-mem-after></pre></div></div>" +
        '<div class="mem-detail-actions">' +
        '<button type="button" class="mem-btn ghost" data-mem-cancel>' + memEsc(memT("action-cancel", "Cancel")) + "</button>" +
        '<button type="button" class="mem-btn primary" data-mem-save>' + memEsc(memT("action-save", "Save")) + "</button>" +
        '<span class="mem-spacer"></span>' +
        '<button type="button" class="mem-btn danger" data-mem-forget>' + memEsc(memT("memory-forget", "Forget")) + "</button></div>" +
        '<div class="mem-forget-confirm" data-mem-forget-box hidden>' +
        '<p>' + memEsc(memT("memory-forget-explain", "Forget removes this memory permanently. Other memories and your files are not affected.")) + "</p>" +
        '<div class="mem-detail-actions"><button type="button" class="mem-btn ghost" data-mem-forget-cancel>' +
        memEsc(memT("action-cancel", "Cancel")) + "</button>" +
        '<button type="button" class="mem-btn danger" data-mem-forget-confirm>' +
        memEsc(memT("memory-forget-confirm", "Forget this memory")) + "</button></div></div>";
    const forgotBox = detail.querySelector("[data-mem-forget-box]");
    if (forgotBox) forgotBox.hidden = !MemState.forgetOpen;
    updateCompare();
    if (window.GBAppAssist && MemState.memAssist) {
        MemState.memAssist.setContext(String(item.kind || "fact") + ": " +
            String(item.content || "").replace(/\s+/g, " ").slice(0, 100));
    }
}

function renderAll() {
    renderList();
    renderDetail();
}

async function loadItems(reset) {
    if (MemState.loading) return;
    const replace = reset !== false;
    const offset = replace ? 0 : MemState.offset;
    MemState.loading = true;
    try {
        const params = new URLSearchParams();
        if (MemState.kindFilter) params.set("kind", MemState.kindFilter);
        if (MemState.query) params.set("q", MemState.query);
        if (offset > 0) params.set("offset", String(offset));
        const qs = params.toString();
        const data = await memApi("/api/memory/items" + (qs ? "?" + qs : ""));
        const page = data.items || [];
        MemState.items = replace ? page : MemState.items.concat(page);
        MemState.limit = data.limit || MemState.limit;
        MemState.offset = offset + page.length;
        MemState.hasMore = page.length > 0 && page.length >= MemState.limit;
        MemState.kinds = [...new Set(MemState.items.map(i => i.kind).filter(Boolean))];
        MemState.loadFailed = false;
        if (MemState.selectedId && !MemState.items.some(i => i.id === MemState.selectedId)) {
            MemState.selectedId = MemState.items.length ? MemState.items[0].id : null;
        }
        if (!MemState.selectedId && MemState.items.length) MemState.selectedId = MemState.items[0].id;
        const selected = MemState.items.find(i => i.id === MemState.selectedId);
        MemState.draft = selected ? String(selected.content || "") : "";
        memSetState("");
        renderAll();
    } catch (err) {
        MemState.loadFailed = true;
        memSetState(memT("memory-load-error", "Failed to load memories: {error}", { error: err.message }), true);
        renderAll();
    } finally {
        MemState.loading = false;
    }
}

function loadMoreItems() {
    if (!MemState.hasMore) return;
    loadItems(false);
}

function memSelect(id) {
    const item = MemState.items.find(i => i.id === id);
    if (!item) return;
    MemState.selectedId = id;
    MemState.draft = String(item.content || "");
    MemState.forgetOpen = false;
    renderAll();
    const text = document.getElementById("mem-detail-text");
    if (text) text.focus();
}

async function memSaveDraft() {
    const item = MemState.items.find(i => i.id === MemState.selectedId);
    if (!item || MemState.saving) return;
    const next = String(MemState.draft || "").trim();
    if (!next) {
        memSetState(memT("memory-content-required", "Content is required."), true);
        return;
    }
    MemState.saving = true;
    try {
        await memApi("/api/memory/items/" + encodeURIComponent(item.id), {
            method: "PUT",
            body: JSON.stringify({ content: next })
        });
        item.content = next;
        MemState.draft = next;
        memSetState(memT("memory-saved", "Memory saved."), false);
    } catch (err) {
        memSetState(memT("memory-save-failed", "Save failed: {error}", { error: err.message }), true);
        MemState.saving = false;
        renderDetail();
        return;
    }
    MemState.saving = false;
    renderAll();
}

async function memForgetSelected() {
    const item = MemState.items.find(i => i.id === MemState.selectedId);
    if (!item) return;
    try {
        await memApi("/api/memory/items/" + encodeURIComponent(item.id), { method: "DELETE" });
        MemState.items = MemState.items.filter(i => i.id !== item.id);
        MemState.selectedId = MemState.items.length ? MemState.items[0].id : null;
        const next = MemState.items.find(i => i.id === MemState.selectedId);
        MemState.draft = next ? String(next.content || "") : "";
        MemState.forgetOpen = false;
        memSetState(memT("memory-forgotten", "Memory forgotten."), false);
        renderAll();
    } catch (err) {
        memSetState(memT("memory-forget-failed", "Could not forget this memory: {error}", { error: err.message }), true);
        MemState.forgetOpen = true;
        renderDetail();
    }
}

async function togglePin(itemId) {
    const item = MemState.items.find(i => i.id === itemId);
    if (!item) return;
    try {
        await memApi("/api/memory/items/" + encodeURIComponent(itemId), {
            method: "PUT",
            body: JSON.stringify({ pinned: !item.pinned })
        });
        item.pinned = !item.pinned;
        renderAll();
    } catch (err) {
        memSetState(memT("memory-pin-failed", "Pin failed: {error}", { error: err.message }), true);
    }
}

function openAddModal() {
    const modal = document.getElementById("mem-modal");
    document.getElementById("mem-form").reset();
    modal.classList.add("open");
    document.getElementById("mem-f-content").focus();
}

async function saveNewItem() {
    const content = document.getElementById("mem-f-content").value.trim();
    const kind = document.getElementById("mem-f-kind").value;
    if (!content) {
        memSetState(memT("memory-content-required", "Content is required."), true);
        return;
    }
    try {
        await memApi("/api/memory/items", { method: "POST", body: JSON.stringify({ kind: kind, content: content }) });
        document.getElementById("mem-modal").classList.remove("open");
        await loadItems();
    } catch (err) {
        memSetState(memT("memory-save-failed", "Save failed: {error}", { error: err.message }), true);
    }
}

function memRecheck() {
    if (!MemState.selectedId) return Promise.resolve(false);
    return memApi("/api/memory/items?limit=100").then(function (data) {
        return (data.items || []).some(function (item) { return item.id === MemState.selectedId; });
    }).catch(function () { return false; });
}

function memMountAssistant() {
    if (!window.GBAppAssist) return;
    const root = document.getElementById("memory-app");
    const button = document.getElementById("mem-ask");
    if (!root || !button) return;
    const selected = MemState.items.find(i => i.id === MemState.selectedId);
    MemState.memAssist = window.GBAppAssist.mount(root, {
        app: "memory",
        appName: memT("app-memory-name", "Memory"),
        button: button,
        context: selected ? String(selected.kind || "fact") + ": " +
            String(selected.content || "").replace(/\s+/g, " ").slice(0, 100) : "",
        question: memT("memory-ask-question", "What can I do with the memory controls?"),
        optIn: true,
        optInLabel: memT("memory-use-item-context", "Use the selected memory as context"),
        recheck: memRecheck
    });
}

(function initMemoryApp() {
    const root = document.getElementById("memory-app");
    if (!root) return;
    if (window.GBAppAssist) memMountAssistant();
    document.getElementById("mem-add").addEventListener("click", openAddModal);
    document.getElementById("mem-save-item").addEventListener("click", saveNewItem);
    const search = document.getElementById("mem-search");
    search.addEventListener("input", function () {
        clearTimeout(MemState.searchTimer);
        MemState.searchTimer = setTimeout(function () {
            MemState.query = search.value.trim();
            loadItems();
        }, 350);
    });
    const source = document.getElementById("mem-source-filter");
    source.addEventListener("change", function () {
        MemState.sourceFilter = source.value;
        renderAll();
    });
    const date = document.getElementById("mem-date-filter");
    date.addEventListener("change", function () {
        MemState.dateFilter = date.value;
        renderAll();
    });
    document.addEventListener("click", function (event) {
        const row = event.target.closest("[data-mem-row]");
        if (row) { memSelect(row.getAttribute("data-mem-row")); return; }
        if (event.target.closest("[data-mem-save]")) { memSaveDraft(); return; }
        if (event.target.closest("[data-mem-cancel]")) {
            const item = MemState.items.find(i => i.id === MemState.selectedId);
            MemState.draft = item ? String(item.content || "") : "";
            memSetState("");
            renderDetail();
            return;
        }
        if (event.target.closest("[data-mem-forget-confirm]")) { memForgetSelected(); return; }
        if (event.target.closest("[data-mem-forget]")) {
            MemState.forgetOpen = true;
            renderDetail();
            return;
        }
        if (event.target.closest("[data-mem-forget-cancel]")) {
            MemState.forgetOpen = false;
            renderDetail();
        }
    });
    document.addEventListener("input", function (event) {
        if (event.target && event.target.id === "mem-detail-text") {
            MemState.draft = event.target.value;
            updateCompare();
        }
    });
    loadItems();
})();
