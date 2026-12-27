"use strict";

/* #3493 — the review half of Memory: one selected row, a detail panel, a
 * before/after comparison, a confirmed Forget and the Chat return context.
 * State and list rendering stay in memory-state.js; both modules are loaded in
 * that order and share the preserved MemState object. */

var MEM_RETURN_KEY = "gb-chat-return-context";
var MEM_REVIEW_INSTANCE = Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
var memTokenSequence = 0;
var memDeepLinkSequence = 0;

function memEnsureMaps() {
    if (!MemState.saveRequests) MemState.saveRequests = {};
    if (!MemState.forgetRequests) MemState.forgetRequests = {};
    if (!MemState.pinRequests) MemState.pinRequests = {};
}
memEnsureMaps();

function memContext() {
    return window.GBMemory && typeof window.GBMemory.contextKey === "function" ? window.GBMemory.contextKey() : "";
}

function memTokenKind(kind, itemId, revision) {
    memTokenSequence += 1;
    return [kind, memContext(), MEM_REVIEW_INSTANCE, String(itemId), String(revision || 0), String(memTokenSequence)].join("|");
}

function memOwns(map, itemId, token, context) {
    return Boolean(map && map[itemId] === token && memContext() === context);
}

function memSyncBusy() {
    memEnsureMaps();
    const id = MemState.selectedId;
    MemState.saving = Boolean(id != null && MemState.saveRequests[id]);
    MemState.forgetting = Boolean(id != null && MemState.forgetRequests[id]);
    MemState.pinning = Boolean(id != null && MemState.pinRequests[id]);
}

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

function memSelectionIsIdle() {
    memEnsureMaps();
    const id = MemState.selectedId;
    if (id == null) return true;
    return !MemState.saveRequests[id] && !MemState.forgetRequests[id] && !MemState.pinRequests[id];
}

function memRefreshListOnly() {
    if (typeof renderList === "function") renderList();
    else if (MemState.selectedId == null) renderAll();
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
    memSyncBusy();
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
    memEnsureMaps();
    const savingItem = Boolean(MemState.saveRequests[item.id]);
    const forgettingItem = Boolean(MemState.forgetRequests[item.id]);
    const pinningItem = Boolean(MemState.pinRequests[item.id]);
    const busy = savingItem || forgettingItem || pinningItem;
    detail.dataset.state = forgettingItem ? "forgetting" : savingItem ? "saving" : pinningItem ? "pinning" : "ready";
    const disabled = busy ? " disabled" : "";
    detail.innerHTML =
        '<header class="mem-detail-head">' +
        '<span class="mem-kind-badge">' + memEsc(typeof memKindLabel === "function" ? memKindLabel(item.kind || "fact") : (item.kind || "fact")) + "</span>" +
        '<span class="mem-detail-meta">' + memEsc(item.source || "") + " · " +
        memEsc(memDate(item.updated_at || item.created_at)) + "</span>" +
        '<button type="button" class="mem-pin-btn' + (item.pinned ? " pinned" : "") +
        '" data-mem-pin="' + memEsc(item.id) + '"' + disabled + ' aria-pressed="' + (!!item.pinned) +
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
        ' aria-keyshortcuts="Control+S Meta+S"' + (savingItem ? ' aria-busy="true"' : "") + '>' +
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
    memEnsureMaps();
    const item = memSelectedItem();
    const busy = Boolean(mode && item && (MemState.saveRequests[item.id] ||
        MemState.forgetRequests[item.id] || MemState.pinRequests[item.id]));
    detail.dataset.state = mode || "ready";
    ["[data-mem-save]", "[data-mem-cancel]", "[data-mem-forget]",
        "[data-mem-forget-confirm]", "[data-mem-forget-cancel]", "[data-mem-pin]"].forEach(function (selector) {
        const el = detail.querySelector(selector);
        if (!el) return;
        el.disabled = busy;
        if (selector === "[data-mem-save]") el.setAttribute("aria-busy", busy ? "true" : "false");
    });
}

function memSelect(id) {
    const item = MemState.items.find(function (entry) { return entry.id === id; });
    if (!item) return;
    MemState.pendingSelection = "";
    memDeepLinkSequence += 1;
    MemState.selectedId = id;
    MemState.draft = String(item.content || "");
    MemState.draftRevision = (MemState.draftRevision || 0) + 1;
    MemState.appliedDraftRevision = MemState.draftRevision;
    MemState.selectionRevision = (MemState.selectionRevision || 0) + 1;
    MemState.forgetOpen = false;
    memSetState("");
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
    const context = memContext();
    const sequence = ++memDeepLinkSequence;
    MemState.pendingSelection = id;
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(id));
        if (sequence !== memDeepLinkSequence || memContext() !== context || MemState.pendingSelection !== id) return;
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
        if (sequence !== memDeepLinkSequence || memContext() !== context) return;
        if (e && e.status === 404) {
            MemState.requestVersion = (MemState.requestVersion || 0) + 1;
            MemState.loading = false;
            MemState.loadingMore = false;
            MemState.items = MemState.items.filter(function (entry) {
                return String(entry.id) !== String(id);
            });
            if (MemState.selectedId != null && String(MemState.selectedId) === String(id)) {
                MemState.selectedId = null;
                MemState.draft = "";
                MemState.draftRevision = (MemState.draftRevision || 0) + 1;
                MemState.selectionRevision = (MemState.selectionRevision || 0) + 1;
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
    if (!item) return;
    memEnsureMaps();
    const itemId = item.id;
    if (MemState.saveRequests[itemId]) return;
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
    const context = memContext();
    const revision = MemState.draftRevision || 0;
    const selectionRevision = MemState.selectionRevision || 0;
    const token = memTokenKind("save", itemId, revision);
    MemState.saveRequests[itemId] = token;
    memSyncBusy();
    memSetDetailBusy("saving");
    memSetState(memT("memory-saving", "Saving…"), false);
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(item.id), {
            method: "PUT",
            body: JSON.stringify({ content: next })
        });
        if (!memOwns(MemState.saveRequests, itemId, token, context)) return;
        delete MemState.saveRequests[itemId];
        if (data && data.memory) Object.assign(item, data.memory);
        else item.content = next;
        const stillOwns = MemState.selectedId === itemId &&
            (MemState.draftRevision || 0) === revision &&
            (MemState.selectionRevision || 0) === selectionRevision;
        if (stillOwns) {
            MemState.draft = String(item.content || next);
            MemState.appliedDraftRevision = MemState.draftRevision;
            memSetState(memT("memory-saved", "Memory saved."), false);
        }
        memSyncBusy();
        if (stillOwns) {
            renderAll();
            memFocusText();
        } else {
            if (memSelectionIsIdle()) memSetState("");
            memRefreshListOnly();
        }
    } catch (err) {
        if (!memOwns(MemState.saveRequests, itemId, token, context)) return;
        delete MemState.saveRequests[itemId];
        const stillOwns = MemState.selectedId === itemId &&
            (MemState.draftRevision || 0) === revision &&
            (MemState.selectionRevision || 0) === selectionRevision;
        memSyncBusy();
        if (stillOwns) {
            memSetState(memT("memory-save-failed", "Save failed: {error}", { error: err.message }), true);
            renderDetail();
            memFocusText();
        } else {
            if (memSelectionIsIdle()) memSetState("");
            memRefreshListOnly();
        }
    }
}

function memCancelDraft() {
    const item = memSelectedItem();
    if (!item) return;
    MemState.draft = String(item.content || "");
    MemState.draftRevision = (MemState.draftRevision || 0) + 1;
    MemState.appliedDraftRevision = MemState.draftRevision;
    MemState.forgetOpen = false;
    memSetState("");
    renderDetail();
    memFocusRow(item.id);
}

function memOpenForget() {
    const item = memSelectedItem();
    memEnsureMaps();
    if (!item || MemState.forgetRequests[item.id]) return;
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
    if (!item) return;
    memEnsureMaps();
    const itemId = item.id;
    if (MemState.forgetRequests[itemId]) return;
    const index = MemState.items.findIndex(function (entry) { return entry.id === itemId; });
    const context = memContext();
    const revision = MemState.draftRevision || 0;
    const selectionRevision = MemState.selectionRevision || 0;
    const token = memTokenKind("forget", itemId, revision);
    MemState.forgetRequests[itemId] = token;
    memSyncBusy();
    memSetDetailBusy("forgetting");
    memSetState(memT("memory-forgetting", "Removing…"), false);
    try {
        await memApi("/api/memory/items/" + encodeURIComponent(item.id), { method: "DELETE" });
        if (!memOwns(MemState.forgetRequests, itemId, token, context)) return;
        delete MemState.forgetRequests[itemId];
        MemState.requestVersion = (MemState.requestVersion || 0) + 1;
        MemState.loading = false;
        MemState.loadingMore = false;
        MemState.items = MemState.items.filter(function (entry) { return entry.id !== itemId; });
        const stillOwns = MemState.selectedId === itemId &&
            (MemState.draftRevision || 0) === revision &&
            (MemState.selectionRevision || 0) === selectionRevision;
        if (stillOwns) {
            const next = MemState.items.length
                ? MemState.items[Math.min(Math.max(index, 0), MemState.items.length - 1)]
                : null;
            MemState.selectedId = next ? next.id : null;
            MemState.draft = next ? String(next.content || "") : "";
            MemState.draftRevision = (MemState.draftRevision || 0) + 1;
            MemState.appliedDraftRevision = MemState.draftRevision;
            MemState.selectionRevision = (MemState.selectionRevision || 0) + 1;
            MemState.forgetOpen = false;
            memStoreSelection(MemState.selectedId);
            if (next) memRememberReturn(next);
            memSyncBusy();
            memSetState(memT("memory-forgotten", "Memory forgotten."), false);
            renderAll();
            if (next) memFocusRow(next.id);
            else memFocusList();
        } else {
            memSyncBusy();
            if (memSelectionIsIdle()) memSetState("");
            memRefreshListOnly();
        }
    } catch (err) {
        if (!memOwns(MemState.forgetRequests, itemId, token, context)) return;
        delete MemState.forgetRequests[itemId];
        const stillOwns = MemState.selectedId === itemId &&
            (MemState.draftRevision || 0) === revision &&
            (MemState.selectionRevision || 0) === selectionRevision;
        memSyncBusy();
        if (stillOwns) {
            MemState.forgetOpen = true;
            memSetState(memT("memory-forget-failed", "Could not forget this memory: {error}", { error: err.message }), true);
            renderDetail();
            const confirm = document.querySelector("[data-mem-forget-confirm]");
            if (confirm && typeof confirm.focus === "function") confirm.focus();
        } else {
            if (memSelectionIsIdle()) memSetState("");
            memRefreshListOnly();
        }
    }
}

async function togglePin(itemId) {
    const item = MemState.items.find(function (entry) { return entry.id === itemId; });
    memEnsureMaps();
    if (!item || MemState.pinRequests[itemId]) return;
    const context = memContext();
    const selectionRevision = MemState.selectionRevision || 0;
    const token = memTokenKind("pin", itemId, 0);
    const wasSelected = MemState.selectedId === itemId;
    MemState.pinRequests[itemId] = token;
    memSyncBusy();
    memSetDetailBusy("pinning");
    try {
        const data = await memApi("/api/memory/items/" + encodeURIComponent(itemId), {
            method: "PUT",
            body: JSON.stringify({ pinned: !item.pinned })
        });
        if (!memOwns(MemState.pinRequests, itemId, token, context)) return;
        delete MemState.pinRequests[itemId];
        if (data && data.memory) Object.assign(item, data.memory);
        else item.pinned = !item.pinned;
        memSyncBusy();
        renderAll();
        if (wasSelected && MemState.selectedId === itemId && (MemState.selectionRevision || 0) === selectionRevision) {
            const button = document.querySelector('[data-mem-pin="' + String(itemId).replace(/"/g, "") + '"]');
            if (button && typeof button.focus === "function") button.focus();
        }
    } catch (err) {
        if (!memOwns(MemState.pinRequests, itemId, token, context)) return;
        delete MemState.pinRequests[itemId];
        memSyncBusy();
        if (MemState.selectedId === itemId && (MemState.selectionRevision || 0) === selectionRevision) {
            memSetState(memT("memory-pin-failed", "Pin failed: {error}", { error: err.message }), true);
        }
        renderDetail();
    }
}

function memReviewInput(event) {
    if (!event || !event.target || event.target.id !== "mem-detail-text") return;
    MemState.draft = event.target.value;
    MemState.draftRevision = (MemState.draftRevision || 0) + 1;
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
