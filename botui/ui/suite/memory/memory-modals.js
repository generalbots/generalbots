"use strict";

/* #3493 — add/import dialogs. The module is re-executed with the app window, so
 * its state is preserved, bindings are idempotent and closing a dialog returns
 * focus to the control that opened it. */

var memImportGeneration = 0;

function memCloseModals() {
    memImportGeneration += 1;
    document.querySelectorAll(".mem-modal.open").forEach(m => m.classList.remove("open"));
    const previous = MemState && MemState.lastFocus;
    if (previous && previous.isConnected && typeof previous.focus === "function") {
        previous.focus();
    }
}

function memOpenAddModal() {
    const modal = document.getElementById("mem-modal");
    if (!modal) return;
    MemState.lastFocus = document.activeElement;
    const form = document.getElementById("mem-form");
    if (form && typeof form.reset === "function") form.reset();
    modal.classList.add("open");
    const content = document.getElementById("mem-f-content");
    if (content && typeof content.focus === "function") content.focus();
}

async function memSaveNewItem() {
    const contentEl = document.getElementById("mem-f-content");
    const kindEl = document.getElementById("mem-f-kind");
    const content = contentEl ? contentEl.value.trim() : "";
    const kind = kindEl ? kindEl.value : "fact";
    if (!content) {
        memSetState(memT("memory-content-required", "Content is required."), true);
        if (contentEl && contentEl.focus) contentEl.focus();
        return;
    }
    const submit = document.getElementById("mem-save-item");
    if (submit && submit.disabled) return;
    if (submit) submit.disabled = true;
    try {
        const data = await memApi("/api/memory/items", {
            method: "POST",
            body: JSON.stringify({ kind: kind, content: content })
        });
        memCloseModals();
        const created = data && data.memory;
        if (created && created.id) {
            MemState.pendingSelection = created.id;
        }
        await loadItems();
    } catch (err) {
        memSetState(memT("memory-save-failed", "Save failed: {error}", { error: err.message }), true);
        if (contentEl && contentEl.focus) contentEl.focus();
    } finally {
        if (submit) submit.disabled = false;
    }
}

async function exportMemories() {
    try {
        const data = await memApi("/api/memory/export");
        const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = "memories-export-" + new Date().toISOString().slice(0, 10) + ".json";
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(url); }, 2000);
    } catch (err) {
        memSetState(memT("memory-export-failed", "Export failed: {error}", { error: err.message }), true);
    }
}

function memNormalizeImportItems(parsed) {
    if (Array.isArray(parsed)) return parsed;
    if (parsed && Array.isArray(parsed.items)) return parsed.items;
    if (parsed && Array.isArray(parsed.memories)) return parsed.memories;
    return null;
}

function renderImportReport(report, isDryRun) {
    const box = document.getElementById("mem-import-report");
    if (!box) return;
    box.classList.remove("mem-report-error");
    const created = isDryRun ? (report.would_create ?? report.created ?? 0) : (report.created ?? report.inserted ?? 0);
    const updated = report.superseded ?? report.updated ?? 0;
    const skipped = report.skipped != null ? report.skipped : 0;
    const errors = Array.isArray(report.errors) ? report.errors : [];
    const title = isDryRun
        ? memT("memory-import-dry-run-complete", "Dry run complete — nothing was written.")
        : memT("memory-import-complete", "Import complete.");
    let html = "<strong>" + memEsc(title) + "</strong>";
    html += '<ul><li>' + memEsc(memT("memory-import-created", "Created: {count}", { count: created })) +
        "</li><li>" + memEsc(memT("memory-import-updated", "Updated: {count}", { count: updated })) +
        "</li><li>" + memEsc(memT("memory-import-skipped", "Skipped: {count}", { count: skipped })) +
        "</li></ul>";
    if (errors.length) {
        html += '<div class="mem-report-error"><strong>' +
            memEsc(memT("memory-import-errors", "Errors ({count}):", { count: errors.length })) +
            "</strong><ul>" +
            errors.slice(0, 10).map(e => "<li>" + memEsc(typeof e === "string" ? e : JSON.stringify(e)) + "</li>").join("") +
            "</ul></div>";
    }
    box.innerHTML = html;
    box.classList.remove("hidden");
}

async function runImport(dryRun) {
    const fileInput = document.getElementById("mem-import-file");
    const reportBox = document.getElementById("mem-import-report");
    const btn = document.getElementById("mem-import-run");
    if (!reportBox || !btn || btn.disabled) return;
    const file = fileInput && fileInput.files && fileInput.files[0];
    if (!file) {
        reportBox.textContent = memT("memory-import-select-file", "Select a JSON file first.");
        reportBox.classList.remove("hidden");
        return;
    }
    const generation = ++memImportGeneration;
    const current = () => generation === memImportGeneration && fileInput.files[0] === file;
    btn.disabled = true;
    try {
        let items;
        try {
            const text = await file.text();
            if (!current()) return;
            const parsed = JSON.parse(text);
            items = memNormalizeImportItems(parsed);
            if (!items) throw new Error(memT("memory-import-invalid-shape",
                "Expected a JSON array or an object with an items array."));
        } catch (err) {
            if (!current()) return;
            reportBox.textContent = memT("memory-import-invalid-file", "Invalid file: {error}", { error: err.message });
            reportBox.classList.add("mem-report-error");
            reportBox.classList.remove("hidden");
            return;
        }
        const data = await memApi("/api/memory/import", {
            method: "POST",
            body: JSON.stringify({ dry_run: dryRun, items: items })
        });
        const report = data.report || data.result || data;
        if (current()) renderImportReport(report, dryRun);
        if (!dryRun) await loadItems();
    } catch (err) {
        if (!current()) return;
        reportBox.textContent = memT("memory-import-failed", "Import failed: {error}", { error: err.message });
        reportBox.classList.add("mem-report-error");
        reportBox.classList.remove("hidden");
    } finally {
        btn.disabled = false;
    }
}

function memModalsClick(event) {
    const target = event && event.target && event.target.closest
        ? event.target.closest("[data-mem-close],[data-mem-pin],[data-mem-kind],[data-mem-more]")
        : null;
    if (!target) return;
    if (target.hasAttribute("data-mem-close")) { memCloseModals(); return; }
    if (target.hasAttribute("data-mem-pin")) { togglePin(target.getAttribute("data-mem-pin")); return; }
    if (target.hasAttribute("data-mem-more")) { loadMoreItems(); return; }
    if (target.hasAttribute("data-mem-kind")) {
        MemState.kindFilter = target.getAttribute("data-mem-kind");
        memInvalidateFilter();
        loadItems();
    }
}

function memModalsKeydown(event) {
    if (!event || event.key !== "Escape") return;
    if (!document.querySelector || !document.querySelector(".mem-modal.open")) return;
    event.preventDefault();
    event.stopPropagation();
    memCloseModals();
}

function memModalsAttach() {
    const root = document.getElementById("memory-app");
    if (!root) return;
    memBind(document.getElementById("mem-add"), "click", memOpenAddModal);
    memBind(document.getElementById("mem-save-item"), "click", memSaveNewItem);
    memBind(document.getElementById("mem-import-file"), "change", function () {
        memImportGeneration += 1;
        document.getElementById("mem-import-report")?.classList.add("hidden");
    });
    memBind(document.getElementById("mem-export"), "click", exportMemories);
    memBind(document.getElementById("mem-import"), "click", function () {
        MemState.lastFocus = document.activeElement;
        const report = document.getElementById("mem-import-report");
        const modal = document.getElementById("mem-import-modal");
        if (report) report.classList.add("hidden");
        if (modal) modal.classList.add("open");
        const file = document.getElementById("mem-import-file");
        if (file) file.value = "";
        const dry = document.getElementById("mem-dry-run");
        if (dry) dry.checked = true;
        if (file && typeof file.focus === "function") file.focus();
    });
    memBind(document.getElementById("mem-import-run"), "click", function () {
        const dry = document.getElementById("mem-dry-run");
        runImport(dry ? dry.checked : false);
    });
}

window.GBMemoryModals = {
    attach: memModalsAttach,
    close: memCloseModals,
    exportAll: exportMemories,
    runImport: runImport,
    normalizeImportItems: memNormalizeImportItems
};

if (!window.__GBMemoryModalsBound) {
    window.__GBMemoryModalsBound = true;
    document.addEventListener("click", function (event) { memModalsClick(event); });
    document.addEventListener("keydown", function (event) { memModalsKeydown(event); });
}

memModalsAttach();
