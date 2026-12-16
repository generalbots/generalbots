"use strict";

/* #3493 — the review half of Memory: one selected row, a detail panel, a
 * before/after comparison, a confirmed Forget and the Chat return context.
 * State and list rendering stay in memory-state.js; both modules are loaded in
 * that order and share the preserved MemState object. */

var MEM_RETURN_KEY = "gb-chat-return-context";

function memSelectedItem() {
    return MemState.items.find(function (item) { return item.id === MemState.selectedId; });
}

function memDetailText() {
    return document.getElementById("mem-detail-text");
}

function memFocusText() {
    const text = memDetailText();
    if (text && typeof text.focus === "function") text.focus();
}

function memRowElement(id) {
    const list = document.getElementById("mem-list");
    if (!list || !list.querySelectorAll || !id) return null;
    const rows = list.querySelectorAll("[data-mem-row]");
    for (let index = 0; index < rows.length; index += 1) {
        if (rows[index].getAttribute("data-mem-row") === String(id)) return rows[index];
    }
    return null;
}

function memFocusRow(id) {
    const row = memRowElement(id);
    if (row && typeof row.focus === "function") row.focus();
    else memFocusText();
}

function memFocusList() {
    const search = document.getElementById("mem-search");
    if (search && typeof search.focus === "function") search.focus();
}

function memRememberReturn(item) {
    const selected = item || memSelectedItem();
    if (!selected) return;
    try {
        sessionStorage.setItem(MEM_RETURN_KEY, JSON.stringify({
            app: "memory",
            params: { id: selected.id }
        }));
    } catch (e) { /* private mode */ }
}

function memIcon(name) {
    return window.GBIcons && typeof window.GBIcons.html === "function"
        ? window.GBIcons.html(name, 14)
        : "";
}

function updateCompare() {
    const compare = document.getElementById("mem-compare");
    if (!compare) return;
    const item = memSelectedItem();
    if (!item) return;
    const original = String(item.content || "");
    const draft = String(MemState.draft || "");
    const changed = original !== draft;
    compare.hidden = !changed;
    compare.dataset.changed = changed ? "true" : "false";
    const before = compare.querySelector("[data-mem-before]");
    const after = compare.querySelector("[data-mem-after]");
    if (before) before.textContent = original;
    if (after) after.textContent = draft;
}

function renderDetail() {
    const detail = document.getElementById("mem-detail");
    if (!detail) return;
    const item = memSelectedItem();
    if (!item) {
        detail.dataset.state = "empty";
        detail.innerHTML = '<div class="mem-detail-empty" role="status">' +
            memEsc(memT("memory-detail-empty", "Select a memory to review it.")) + "</div>";
        if (MemState.memAssist && MemState.assistContext) {
            MemState.memAssist.setContext("");
            MemState.assistContext = "";
        }
        return;
    }
    const busy = MemState.saving || MemState.forgetting;
    detail.dataset.state = MemState.forgetting ? "forgetting" : MemState.saving ? "saving" : "ready";
    const disabled = busy ? " disabled" : "";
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
        '<button type="button" class="mem-btn ghost" data-mem-cancel' + disabled + '>' +
        memIcon("close") + "<span>" + memEsc(memT("action-cancel", "Cancel")) + "</span></button>" +
        '<button type="button" class="mem-btn primary" data-mem-save' + disabled +
        ' aria-keyshortcuts="Control+S Meta+S"' + (MemState.saving ? ' aria-busy="true"' : "") + '>' +
        memIcon("check") + "<span>" + memEsc(memT("action-save", "Save")) + "</span></button>" +
        '<span class="mem-spacer"></span>' +
        '<button type="button" class="mem-btn danger" data-mem-forget' + disabled + '>' +
        memIcon("trash") + "<span>" + memEsc(memT("memory-forget", "Forget")) + "</span></button></div>" +
        '<div class="mem-forget-confirm" data-mem-forget-box hidden>' +
        '<p>' + memEsc(memT("memory-forget-explain", "Forget removes this memory permanently. Other memories and your files are not affected.")) + "</p>" +
        '<div class="mem-detail-actions"><button type="button" class="mem-btn ghost" data-mem-forget-cancel' + disabled + '>' +
        memEsc(memT("action-cancel", "Cancel")) + "</button>" +
        '<button type="button" class="mem-btn danger" data-mem-forget-confirm' + disabled + '>' +
        memEsc(memT("memory-forget-confirm", "Forget this memory")) + "</button></div></div>";
    const forgotBox = detail.querySelector("[data-mem-forget-box]");
    if (forgotBox) forgotBox.hidden = !MemState.forgetOpen;
    updateCompare();
    const nextContext = memAssistContext(item);
    if (MemState.memAssist && nextContext !== MemState.assistContext) {
        MemState.memAssist.setContext(nextContext);
        MemState.assistContext = nextContext;
    }
    memRememberReturn(item);
}

function memSetDetailBusy(mode) {
    const detail = document.getElementById("mem-detail");
    if (!detail || !detail.querySelector) return;
    const busy = !!mode;
    detail.dataset.state = mode || "ready";
    ["[data-mem-save]", "[data-mem-cancel]", "[data-mem-forget]",
        "[data-mem-forget-confirm]", "[data-mem-forget-cancel]"].forEach(function (selector) {
        const el = detail.querySelector(selector);
        if (!el) return;
        el.disabled = busy;
        if (selector === "[data-mem-save]") el.setAttribute("aria-busy", busy ? "true" : "false");
    });
}

function memSelect(id) {
    const item = MemState.items.find(function (entry) { return entry.id === id; });
    if (!item) return;
    MemState.selectedId = id;
    MemState.draft = String(item.content || "");
    MemState.forgetOpen = false;
    memStoreSelection(id);
    memRememberReturn(item);
    renderAll();
    memFocusText();
}

async function memSelectUnlisted(id) {
    if (!id) return;
    // A Chat reference always resolves against the current workspace through
    // the single-item route. A cached row may have been removed or belong to
    // an older workspace, so it is never shown without that confirmation.
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(id));
        const item = data && data.memory;
        if (!item || item.id == null) throw new Error("Memory not found");
        const index = MemState.items.findIndex(function (entry) {
            return String(entry.id) === String(item.id);
        });
        if (index >= 0) MemState.items[index] = item;
        else MemState.items = MemState.items.concat([item]);
        if (MemState.pendingSelection === id) MemState.pendingSelection = "";
        memSelect(item.id);
    } catch (e) {
        if (e && e.status === 404) {
            MemState.items = MemState.items.filter(function (entry) {
                return String(entry.id) !== String(id);
            });
            if (MemState.selectedId != null && String(MemState.selectedId) === String(id)) {
                MemState.selectedId = null;
                MemState.draft = "";
                MemState.forgetOpen = false;
                memStoreSelection(null);
            }
            renderAll();
        }
        if (MemState.pendingSelection === id) MemState.pendingSelection = "";
    }
}

async function memSaveDraft() {
    const item = memSelectedItem();
    if (!item || MemState.saving) return;
    const next = String(MemState.draft || "").trim();
    if (!next) {
        memSetState(memT("memory-content-required", "Content is required."), true);
        memFocusText();
        return;
    }
    if (next === String(item.content || "").trim()) {
        MemState.draft = String(item.content || "");
        memSetState("");
        renderDetail();
        memFocusText();
        return;
    }
    MemState.saving = true;
    memSetDetailBusy("saving");
    memSetState(memT("memory-saving", "Saving…"), false);
    const itemId = item.id;
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(item.id), {
            method: "PUT",
            body: JSON.stringify({ content: next })
        });
        if (data && data.memory) Object.assign(item, data.memory);
        else item.content = next;
        MemState.saving = false;
        if (MemState.selectedId === itemId) {
            MemState.draft = String(item.content || next);
        }
        memSetState(memT("memory-saved", "Memory saved."), false);
        renderAll();
        if (MemState.selectedId === itemId) memFocusText();
    } catch (err) {
        MemState.saving = false;
        memSetState(memT("memory-save-failed", "Save failed: {error}", { error: err.message }), true);
        renderDetail();
        if (MemState.selectedId === itemId) memFocusText();
    }
}

function memCancelDraft() {
    const item = memSelectedItem();
    if (!item) return;
    MemState.draft = String(item.content || "");
    MemState.forgetOpen = false;
    memSetState("");
    renderDetail();
    memFocusRow(item.id);
}

function memOpenForget() {
    if (!memSelectedItem() || MemState.forgetting) return;
    MemState.forgetOpen = true;
    renderDetail();
    const confirm = document.querySelector("[data-mem-forget-confirm]");
    if (confirm && typeof confirm.focus === "function") confirm.focus();
}

function memCancelForget() {
    MemState.forgetOpen = false;
    renderDetail();
    const forget = document.querySelector("[data-mem-forget]");
    if (forget && typeof forget.focus === "function") forget.focus();
}

async function memForgetSelected() {
    const item = memSelectedItem();
    if (!item || MemState.forgetting) return;
    const index = MemState.items.findIndex(function (entry) { return entry.id === item.id; });
    MemState.forgetting = true;
    memSetDetailBusy("forgetting");
    memSetState(memT("memory-forgetting", "Removing…"), false);
    try {
        await memApi("/api/memory/items/" + encodeURIComponent(item.id), { method: "DELETE" });
        MemState.items = MemState.items.filter(function (entry) { return entry.id !== item.id; });
        const next = MemState.items.length
            ? MemState.items[Math.min(Math.max(index, 0), MemState.items.length - 1)]
            : null;
        MemState.selectedId = next ? next.id : null;
        MemState.draft = next ? String(next.content || "") : "";
        MemState.forgetOpen = false;
        MemState.forgetting = false;
        memStoreSelection(MemState.selectedId);
        if (next) memRememberReturn(next);
        memSetState(memT("memory-forgotten", "Memory forgotten."), false);
        renderAll();
        if (next) memFocusRow(next.id);
        else memFocusList();
    } catch (err) {
        MemState.forgetting = false;
        memSetState(memT("memory-forget-failed", "Could not forget this memory: {error}", { error: err.message }), true);
        MemState.forgetOpen = true;
        renderDetail();
        const confirm = document.querySelector("[data-mem-forget-confirm]");
        if (confirm && typeof confirm.focus === "function") confirm.focus();
    }
}

async function togglePin(itemId) {
    const item = MemState.items.find(function (entry) { return entry.id === itemId; });
    if (!item || MemState.pinning) return;
    MemState.pinning = true;
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(itemId), {
            method: "PUT",
            body: JSON.stringify({ pinned: !item.pinned })
        });
        if (data && data.memory) Object.assign(item, data.memory);
        else item.pinned = !item.pinned;
        renderAll();
        const button = document.querySelector('[data-mem-pin="' + String(itemId).replace(/"/g, "") + '"]');
        if (button && typeof button.focus === "function") button.focus();
    } catch (err) {
        memSetState(memT("memory-pin-failed", "Pin failed: {error}", { error: err.message }), true);
    } finally {
        MemState.pinning = false;
    }
}

function memReviewInput(event) {
    if (!event || !event.target || event.target.id !== "mem-detail-text") return;
    MemState.draft = event.target.value;
    updateCompare();
}

function memReviewKeydown(event) {
    const root = document.getElementById("memory-app");
    if (!root || !event || !event.target || !root.contains || !root.contains(event.target)) return;
    if (document.querySelector && document.querySelector(".mem-modal.open")) return;
    const modifier = event.ctrlKey || event.metaKey;
    if (modifier && String(event.key).toLowerCase() === "s") {
        event.preventDefault();
        memSaveDraft();
        return;
    }
    if (modifier && event.key === "Enter") {
        event.preventDefault();
        memSaveDraft();
        return;
    }
    if (event.key !== "Escape") return;
    if (MemState.forgetOpen) {
        event.preventDefault();
        event.stopPropagation();
        memCancelForget();
        return;
    }
    const item = memSelectedItem();
    if (item && String(MemState.draft || "") !== String(item.content || "")) {
        event.preventDefault();
        event.stopPropagation();
        memCancelDraft();
    }
}

function memReviewDeepLink(event) {
    const detail = event && event.detail ? event.detail : {};
    const appId = String(detail.appId || "");
    if (appId.indexOf("memory") !== 0) return;
    const params = detail.params || {};
    const id = params.id ? String(params.id) : "";
    if (!id) return;
    MemState.pendingSelection = id;
    memSelectUnlisted(id);
}

function memReviewAttach() {
    if (!document.getElementById("memory-app")) return;
    renderDetail();
}

window.GBMemoryReview = {
    version: 3493,
    render: renderDetail,
    attach: memReviewAttach,
    select: memSelect,
    selectUnlisted: memSelectUnlisted,
    save: memSaveDraft,
    cancel: memCancelDraft,
    forget: memForgetSelected,
    openForget: memOpenForget,
    cancelForget: memCancelForget,
    rememberReturn: memRememberReturn,
    compare: updateCompare
};

if (!window.__GBMemoryReviewBound) {
    window.__GBMemoryReviewBound = true;
    document.addEventListener("input", function (event) { memReviewInput(event); });
    document.addEventListener("keydown", function (event) { memReviewKeydown(event); });
    document.addEventListener("gb:deep-link", function (event) { memReviewDeepLink(event); });
}

memReviewAttach();
