"use strict";
/* #3495 — changed-files view, next/previous change and in-place comparison.
 * Each open file owns its own textarea, so cursor, scroll, native undo and
 * dirty state survive switching tabs. */
(function (window, document) {
    if (window.__GB_EDITOR_CHANGES__) return;
    window.__GB_EDITOR_CHANGES__ = true;

    var buffers = {};
    var activePath = "";
    var panesEl = null;
    var tabsEl = null;
    var barEl = null;
    var listEl = null;
    var compareEl = null;
    var conflictEl = null;
    var recoveryEl = null;
    var contentEl = null;
    var booted = false;
    var pendingOpen = null;
    var visibleConflict = null;
    var compareState = { operations: [], offset: 0, pageSize: 800 };
    var draftTimers = {};
    var lineDiff = window.GBEditorDiff.lineDiff;
    var stats = window.GBEditorDiff.stats;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function token() {
        return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
    }

    function api(path, options) {
        var opts = Object.assign({ headers: { "Content-Type": "application/json" } }, options || {});
        var tok = token();
        if (tok) opts.headers.Authorization = "Bearer " + tok;
        return fetch(path, opts);
    }

    function projectId() {
        return window.vibeProjectId || window.__EDITOR_VIBE_PROJECT__ || "";
    }

    function draftKey(path, project) {
        return "editor:" + encodeURIComponent(project || projectId()) + ":" + encodeURIComponent(path);
    }

    function draftPrefix() {
        return "editor:" + encodeURIComponent(projectId()) + ":";
    }

    function draftStore() { return window.GBOfflineDraft || null; }

    function selectionOf(buffer) {
        if (!buffer) return { start: 0, end: 0 };
        if (buffer.enhanced && typeof buffer.enhanced.getSelection === "function") {
            return buffer.enhanced.getSelection();
        }
        var textarea = buffer.textarea;
        return {
            start: textarea && textarea.selectionStart || 0,
            end: textarea && textarea.selectionEnd || 0
        };
    }

    function scrollOf(buffer) {
        if (!buffer) return 0;
        if (buffer.enhanced && typeof buffer.enhanced.getScrollTop === "function") {
            return buffer.enhanced.getScrollTop();
        }
        return buffer.textarea && buffer.textarea.scrollTop || 0;
    }

    function setSelectionOf(buffer, start, end, focus) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.setSelection === "function") {
            buffer.enhanced.setSelection(start, end, focus);
            return;
        }
        var textarea = buffer.textarea;
        if (!textarea) return;
        if (focus) textarea.focus();
        if (typeof textarea.setSelectionRange === "function") {
            textarea.setSelectionRange(start, end);
        }
    }

    function setScrollOf(buffer, top) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.setScrollTop === "function") {
            buffer.enhanced.setScrollTop(top);
            return;
        }
        var textarea = buffer.textarea;
        if (!textarea) return;
        var maximum = Math.max(0,
            (textarea.scrollHeight || 0) - (textarea.clientHeight || 0));
        textarea.scrollTop = Math.max(0, Math.min(Number(top) || 0, maximum));
    }

    function focusOf(buffer) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.focus === "function") {
            buffer.enhanced.focus();
            return;
        }
        if (buffer.textarea) buffer.textarea.focus();
    }

    function isFocusedOf(buffer) {
        if (!buffer) return false;
        if (buffer.enhanced && typeof buffer.enhanced.isFocused === "function" &&
            buffer.enhanced.isFocused()) return true;
        return !!buffer.textarea && document.activeElement === buffer.textarea;
    }

    function setBufferContent(buffer, value) {
        if (!buffer) return;
        var text = String(value == null ? "" : value);
        buffer.value = text;
        if (buffer.textarea && buffer.textarea.value !== text) buffer.textarea.value = text;
        if (buffer.enhanced && typeof buffer.enhanced.setValue === "function") {
            buffer.enhanced.setValue(text);
        }
    }

    function applyBufferValue(buffer, value, options) {
        if (!buffer) return false;
        var text = String(value == null ? "" : value);
        if (text === buffer.value) return false;
        var source = options && options.source || "user";
        if (source === "user" && !buffer.enhanced) {
            var now = Date.now();
            if (!buffer.lastEditAt || now - buffer.lastEditAt > 600) {
                buffer.undoStack.push(buffer.value);
                if (buffer.undoStack.length > 200) buffer.undoStack.shift();
            }
            buffer.lastEditAt = now;
            buffer.redoStack.length = 0;
        }
        buffer.value = text;
        buffer.editRevision += 1;
        if (buffer.textarea && buffer.textarea.value !== text) buffer.textarea.value = text;
        updateTab(buffer.path);
        renderChangedList();
        updateBar();
        syncDirtyIndicator();
        persistDraft(buffer);
        if (buffer.path === activePath) window.vibeFilePath = buffer.path;
        return true;
    }

    function undoBuffer(buffer) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.undo === "function") {
            buffer.enhanced.undo();
            return;
        }
        if (!buffer.undoStack || !buffer.undoStack.length) return;
        var previous = buffer.undoStack.pop();
        buffer.redoStack.push(buffer.value);
        buffer.lastEditAt = 0;
        applyBufferValue(buffer, previous, { source: "history" });
    }

    function redoBuffer(buffer) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.redo === "function") {
            buffer.enhanced.redo();
            return;
        }
        if (!buffer.redoStack || !buffer.redoStack.length) return;
        var next = buffer.redoStack.pop();
        buffer.undoStack.push(buffer.value);
        buffer.lastEditAt = 0;
        applyBufferValue(buffer, next, { source: "history" });
    }

    function persistDraft(buffer, immediate) {
        var store = draftStore();
        if (!store || !buffer || !isDirty(buffer)) return false;
        if (draftTimers[buffer.path]) window.clearTimeout(draftTimers[buffer.path]);
        function write() {
            delete draftTimers[buffer.path];
            var selected = selectionOf(buffer);
            var kept = store.save(draftKey(buffer.path, buffer.project), buffer.value, {
                project: buffer.project, path: buffer.path,
                baseRevision: buffer.serverRevision || "",
                baseContent: buffer.saved,
                selectionStart: selected.start || 0,
                selectionEnd: selected.end || 0,
                scrollTop: scrollOf(buffer)
            });
            renderRecoveryList();
            return kept;
        }
        if (immediate) return write();
        draftTimers[buffer.path] = window.setTimeout(write, 450);
        return true;
    }

    function clearDraft(buffer) {
        var store = draftStore();
        if (!store || !buffer) return;
        if (draftTimers[buffer.path]) window.clearTimeout(draftTimers[buffer.path]);
        delete draftTimers[buffer.path];
        store.clear(draftKey(buffer.path, buffer.project));
        renderRecoveryList();
    }

    function fileUrl(path) {
        return "/api/vibe/projects/" + encodeURIComponent(projectId()) +
            "/files/content?path=" + encodeURIComponent(path);
    }

    function showState(text, error) {
        var el = document.getElementById("editor-change-state");
        if (!el) return;
        el.textContent = text || "";
        el.dataset.state = error ? "error" : "";
    }

    function isDirty(buffer) {
        return !!buffer && buffer.value !== buffer.saved;
    }

    function syncDirtyIndicator() {
        var indicator = document.getElementById("dirty-indicator");
        if (!indicator) return;
        var any = Object.keys(buffers).some(function (path) { return isDirty(buffers[path]); });
        indicator.style.display = any ? "inline-block" : "none";
        indicator.title = any ? t("editor-unsaved-changes", "Unsaved changes") : "";
    }

    function updateTab(path) {
        var tab = tabsEl && tabsEl.querySelector('[data-editor-tab="' + CSS.escape(path) + '"]');
        if (!tab) return;
        tab.classList.toggle("dirty", isDirty(buffers[path]));
        var name = tab.querySelector(".editor-tab-name");
        if (name) name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " •" : "");
    }

    function renderTabs() {
        if (!tabsEl) return;
        tabsEl.innerHTML = "";
        Object.keys(buffers).forEach(function (path) {
            var tab = document.createElement("div");
            tab.className = "editor-tab" + (path === activePath ? " active" : "") +
                (isDirty(buffers[path]) ? " dirty" : "") +
                (buffers[path].conflict ? " conflict" : "");
            tab.dataset.editorTab = path;
            tab.setAttribute("role", "tab");
            tab.setAttribute("aria-selected", path === activePath ? "true" : "false");
            tab.tabIndex = path === activePath ? 0 : -1;
            var name = document.createElement("span");
            name.className = "editor-tab-name";
            name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " •" : "") +
                (buffers[path].conflict ? " ⚠" : "");
            if (buffers[path].conflict) {
                tab.title = t("editor-background-conflict", "This file has a pending version conflict");
            }
            tab.appendChild(name);
            var close = document.createElement("button");
            close.type = "button";
            close.className = "editor-tab-close";
            close.textContent = "\u00d7";
            close.setAttribute("aria-label", t("editor-close-file", "Close file"));
            close.addEventListener("click", function (event) {
                event.stopPropagation();
                closeBuffer(path);
            });
            tab.appendChild(close);
            tab.addEventListener("click", function () { activate(path); });
            tab.addEventListener("keydown", function (event) {
                if (event.key === "Enter" || event.key === " ") { event.preventDefault(); activate(path); }
            });
            tabsEl.appendChild(tab);
        });
    }

    function renderChangedList() {
        if (!listEl) return;
        var dirty = Object.keys(buffers).filter(function (path) { return isDirty(buffers[path]); });
        var section = document.getElementById("editor-changed-section");
        if (section) section.hidden = !dirty.length;
        listEl.innerHTML = "";
        dirty.sort().forEach(function (path) {
            var info = stats(buffers[path]);
            var row = document.createElement("button");
            row.type = "button";
            row.className = "editor-changed-row" + (path === activePath ? " active" : "");
            row.innerHTML = '<span class="editor-changed-name">' + escapeHtml(path) + "</span>" +
                '<span class="editor-changed-stat"><span class="add">+' + info.added +
                '</span> <span class="del">−' + info.removed + "</span></span>";
            row.addEventListener("click", function () {
                activate(path, info.changed.length ? info.changed[0] : 1);
            });
            listEl.appendChild(row);
        });
        var count = document.getElementById("editor-changed-count");
        if (count) count.textContent = dirty.length ? String(dirty.length) : "";
    }

    function escapeHtml(value) {
        return String(value == null ? "" : value).replace(/&/g, "&amp;")
            .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function updateBar() {
        if (!barEl) return;
        var buffer = buffers[activePath];
        barEl.hidden = !buffer;
        if (!buffer) return;
        var info = stats(buffer);
        var pos = document.getElementById("editor-change-position");
        if (pos) {
            if (window.GBEditorChanges.updatePosition) {
                window.GBEditorChanges.updatePosition(buffer);
            } else {
                pos.textContent = info.changed.length
                    ? t("editor-change-count", "{count} changed line(s)", { count: info.changed.length })
                    : t("editor-no-changes", "No changes");
            }
        }
    }

    function redraw(buffer) {
        updateTab(buffer.path);
        renderChangedList();
        updateBar();
        syncDirtyIndicator();
    }

    function setActivePane(path) {
        var current = buffers[activePath];
        if (current && window.GBEditorChanges.rememberPosition) {
            window.GBEditorChanges.rememberPosition(current);
        }
        Object.keys(buffers).forEach(function (item) {
            buffers[item].pane.hidden = item !== path;
        });
    }

    function activate(path, line) {
        var buffer = buffers[path];
        if (!buffer) return;
        setActivePane(path);
        activePath = path;
        window.vibeFilePath = path;
        renderTabs();
        renderChangedList();
        updateBar();
        if (typeof window.vibeSetActiveFile === "function") window.vibeSetActiveFile(path);
        syncDirtyIndicator();
        if (buffer.conflict) showConflict(buffer);
        else if (conflictEl) conflictEl.hidden = true;
        if (window.GBEditorSurface) window.GBEditorSurface.activate(buffer);
        if (line && window.GBEditorChanges.gotoLine) window.GBEditorChanges.gotoLine(buffer, line);
        else if (window.GBEditorChanges.restorePosition) window.GBEditorChanges.restorePosition(buffer);
        else focusOf(buffer);
    }

    function toggleCompare() {
        var buffer = buffers[activePath];
        if (!buffer || !compareEl) return;
        if (!compareEl.hidden) {
            compareEl.hidden = true;
            if (window.GBEditorChanges.restorePosition) window.GBEditorChanges.restorePosition(buffer);
            else focusOf(buffer);
            return;
        }
        compareState.operations = lineDiff(buffer.saved, buffer.value).filter(function (op) {
            return op.type !== "same";
        });
        compareState.offset = 0;
        renderComparePage();
        compareEl.hidden = false;
    }

    function renderComparePage() {
        if (!compareEl) return;
        var operations = compareState.operations;
        var start = compareState.offset;
        var end = Math.min(start + compareState.pageSize, operations.length);
        var body = compareEl.querySelector("[data-editor-compare-body]");
        var summary = compareEl.querySelector("[data-editor-compare-summary]");
        var more = compareEl.querySelector("[data-editor-compare-more]");
        body.innerHTML = operations.slice(start, end).map(function (op) {
            var prefix = op.type === "add" ? "+" : (op.type === "del" ? "−" : " ");
            var line = op.newLine || op.oldLine || 1;
            return '<div class="editor-diff-line ' + op.type + '" data-line="' + line + '">' +
                '<span class="editor-diff-gutter">' +
                (op.type === "same" ? "" : line) + "</span>" +
                prefix + " " + escapeHtml(op.text) + "</div>";
        }).join("");
        if (summary) summary.textContent = operations.length
            ? t("editor-compare-page", "Showing changes {from}–{to} of {total}.", {
                from: start + 1, to: end, total: operations.length
            })
            : t("editor-compare-no-changes", "No changes.");
        if (more) {
            more.hidden = end >= operations.length;
            more.textContent = t("editor-compare-more", "Show more changes");
        }
    }

    function createPane(path, content) {
        var pane = document.createElement("div");
        pane.className = "editor-file-pane";
        pane.hidden = true;
        var textarea = document.createElement("textarea");
        textarea.className = "editor-file-textarea";
        textarea.value = content;
        textarea.setAttribute("spellcheck", "false");
        textarea.setAttribute("aria-label", path);
        pane.appendChild(textarea);
        panesEl.appendChild(pane);
        var buffer = {
            path: path, project: projectId(), pane: pane, textarea: textarea,
            value: content, saved: content, server: content, editRevision: 0,
            savePromise: null, conflict: null, enhanced: null, model: null,
            undoStack: [], redoStack: [], lastEditAt: 0
        };
        textarea.addEventListener("input", function () {
            applyBufferValue(buffer, textarea.value, { source: "user" });
        });
        function rememberCaret() {
            if (window.GBEditorChanges.rememberPosition) {
                window.GBEditorChanges.rememberPosition(buffer);
            }
            if (buffer.path === activePath && window.GBEditorChanges.updatePosition) {
                window.GBEditorChanges.updatePosition(buffer);
            }
        }
        textarea.addEventListener("keyup", rememberCaret);
        textarea.addEventListener("mouseup", rememberCaret);
        textarea.addEventListener("select", rememberCaret);
        textarea.addEventListener("blur", rememberCaret);
        textarea.addEventListener("scroll", function () {
            buffer.scroll = textarea.scrollTop;
            if (window.GBEditorChanges.rememberPosition) {
                window.GBEditorChanges.rememberPosition(buffer);
            }
        });
        buffers[path] = buffer;
        if (window.GBEditorSurface) window.GBEditorSurface.bufferCreated(buffer);
        if (window.GBEditorShared) buffer.shared = window.GBEditorShared.attach(window.GBEditorChanges, buffer);
        return buffer;
    }

    function findDraft(path) {
        var store = draftStore();
        if (!store) return null;
        var result = store.load(draftKey(path));
        return result && typeof result.c === "string" ? result : null;
    }

    function restoreDraft(path, record) {
        var buffer = buffers[path];
        if (!buffer || !record || typeof record.c !== "string") return;
        if (buffer.shared && buffer.shared.engaged()) {
            showState(t("editor-shared-leave-recovery", "Leave shared editing before restoring a local draft."), true);
            return;
        }
        setBufferContent(buffer, record.c);
        buffer.editRevision += 1;
        if (typeof record.selectionStart === "number") {
            var start = Math.min(record.selectionStart, record.c.length);
            var end = Math.max(start, Math.min(record.selectionEnd || record.selectionStart, record.c.length));
            setSelectionOf(buffer, start, end, false);
        }
        if (typeof record.scrollTop === "number") setScrollOf(buffer, record.scrollTop);
        updateTab(path); renderChangedList(); updateBar(); syncDirtyIndicator();
        activate(path);
        showState(t("editor-draft-restored", "Recovered as an unsaved draft. Review it before saving."), false);
        renderRecoveryList();
    }

    function discardDraft(path) {
        var store = draftStore();
        if (!store) return;
        store.clear(draftKey(path));
        renderRecoveryList();
    }

    function renderRecoveryList() {
        if (!recoveryEl) return;
        var store = draftStore();
        var result = store ? store.list(draftPrefix()) : { state: "unavailable", drafts: [] };
        recoveryEl.hidden = !result.drafts || !result.drafts.length;
        if (result.state === "unavailable") {
            recoveryEl.hidden = false;
            recoveryEl.textContent = t("editor-draft-unavailable", "Local recovery is unavailable; editing still works normally.");
            return;
        }
        var list = recoveryEl.querySelector("[data-editor-recovery-list]");
        if (!list) return;
        list.textContent = "";
        (result.drafts || []).forEach(function (record) {
            var path = record.path || "";
            if (!path) return;
            var row = document.createElement("div");
            row.className = "editor-recovery-row";
            var label = document.createElement("span");
            var serverState = record.changedOnServer
                ? t("editor-draft-server-changed", " · server changed") : "";
            var revision = record.baseRevision
                ? t("editor-draft-base-revision", " · base {revision}", { revision: record.baseRevision }) : "";
            label.textContent = path + " · " + new Date(Number(record.t || Date.now())).toLocaleString() +
                revision + serverState;
            row.appendChild(label);
            var restore = document.createElement("button");
            restore.type = "button"; restore.className = "btn btn-small";
            restore.textContent = t("editor-draft-restore", "Restore as unsaved");
            restore.addEventListener("click", function () {
                if (buffers[path]) restoreDraft(path, record);
                else openVibe(path).then(function () { restoreDraft(path, record); });
            });
            var discard = document.createElement("button");
            discard.type = "button"; discard.className = "btn btn-small";
            discard.textContent = t("editor-draft-discard", "Discard");
            discard.addEventListener("click", function () { discardDraft(path); });
            row.appendChild(restore); row.appendChild(discard); list.appendChild(row);
        });
    }

    var pendingOpens = {};
    var openNavigation = 0;

    function openVibe(path, line) {
        if (!projectId() || !path) return;
        if (buffers[path]) { activate(path, line); return; }
        // #3929 — keep one pending read per project + path and only let the
        // latest navigation create a pane. A slow duplicate must never add a
        // second textarea or replace the buffer tracked by Save.
        var key = String(projectId()) + "\u0000" + String(path);
        if (pendingOpens[key]) {
            pendingOpens[key].line = line;
            return pendingOpens[key].promise;
        }
        var navigation = ++openNavigation;
        var entry = { line: line };
        entry.promise = (async function () {
            var response = await api(fileUrl(path));
            if (navigation !== openNavigation) return;
            if (!response.ok) {
                showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }), true);
                return;
            }
            var data = await response.json();
            if (navigation !== openNavigation) return;
            if (buffers[path]) { activate(path, entry.line); return; }
            var content = data && typeof data.content === "string" ? data.content : "";
            var buffer = createPane(path, content);
            buffer.serverRevision = data && (data.revision || data.etag) || "";
            activate(path, entry.line);
            var draft = findDraft(path);
            if (draft && draft.c !== content) {
                draft.changedOnServer = typeof draft.baseContent === "string" && draft.baseContent !== content;
                showState(t("editor-draft-available", "A local draft is available in Recovery. It will not replace the server file automatically."), false);
                renderRecoveryList();
            }
        })();
        pendingOpens[key] = entry;
        entry.promise.finally(function () {
            if (pendingOpens[key] === entry) delete pendingOpens[key];
        });
        return entry.promise;
    }

    function closeBuffer(path) {
        var buffer = buffers[path];
        if (!buffer) return;
        if (isDirty(buffer)) {
            showState(t("editor-save-before-close", "Save or discard your changes before closing this file."), true);
            return;
        }
        if (buffer.shared && buffer.shared.engaged()) buffer.shared.leave();
        if (window.GBEditorSurface) window.GBEditorSurface.closeBuffer(buffer);
        buffer.pane.remove();
        if (draftTimers[path]) window.clearTimeout(draftTimers[path]);
        delete draftTimers[path];
        delete buffers[path];
        if (activePath === path) {
            var next = Object.keys(buffers)[0] || "";
            activePath = "";
            if (next) activate(next);
            else {
                renderTabs(); renderChangedList(); updateBar(); syncDirtyIndicator();
            }
        } else {
            renderTabs(); renderChangedList();
        }
    }

    function showConflict(buffer) {
        if (!conflictEl) return;
        buffer.conflict = {
            project: projectId(),
            path: buffer.path,
            buffer: buffer,
            revision: buffer.serverRevision || 0,
            localRevision: buffer.editRevision || 0,
            disk: buffer.server,
            local: buffer.value
        };
        visibleConflict = buffer.conflict;
        renderConflict(buffer);
        renderTabs();
    }

    function renderConflict(buffer) {
        if (!conflictEl || !buffer || !buffer.conflict) return;
        if (activePath !== buffer.path) {
            conflictEl.hidden = true;
            return;
        }
        conflictEl.querySelector("[data-editor-disk]").textContent = buffer.conflict.disk;
        conflictEl.querySelector("[data-editor-mine]").textContent = buffer.conflict.local;
        conflictEl.hidden = false;
        compareEl.hidden = true;
    }

    function clearConflict(buffer) {
        if (!buffer) return;
        buffer.conflict = null;
        if (visibleConflict && visibleConflict.buffer === buffer) {
            visibleConflict = null;
            if (conflictEl) conflictEl.hidden = true;
        }
        renderTabs();
    }

    function resolveConflict(choice) {
        var record = visibleConflict;
        var buffer = record && buffers[record.path];
        if (!record || !buffer || buffer !== record.buffer || buffer.conflict !== record ||
            record.project !== projectId() || buffer.editRevision !== record.localRevision ||
            buffer.value !== record.local || buffer.server !== record.disk) {
            if (buffer && window.GBEditorChanges.saveBuffer) {
                showState(t("editor-conflict-recheck", "This conflict changed while it was open. Checking the latest version again."), true);
                window.GBEditorChanges.saveBuffer(buffer, false);
            }
            return;
        }
        if (choice === "disk") {
            setBufferContent(buffer, record.disk);
            buffer.saved = record.disk;
            buffer.server = record.disk;
            buffer.editRevision += 1;
            clearConflict(buffer);
            renderChangedList(); updateBar(); syncDirtyIndicator();
            return;
        }
        if (choice === "mine") {
            if (window.GBEditorChanges.saveBuffer) window.GBEditorChanges.saveBuffer(buffer, true);
            return;
        }
        visibleConflict = null;
        conflictEl.hidden = true;
        showState(t("editor-conflict-postponed", "Conflict postponed. The warning remains on its file tab."), true);
    }

    function saveActive(force) {
        if (window.GBEditorChanges && typeof window.GBEditorChanges.saveBuffer === "function") {
            return window.GBEditorChanges.saveBuffer(buffers[activePath], force);
        }
        return undefined;
    }

    function buildUi() {
        var main = document.querySelector(".editor-main-col");
        var sidebar = document.getElementById("editor-sidebar");
        var tree = document.getElementById("editor-tree");
        if (!main || !panesEl) return;
        barEl = document.createElement("div");
        barEl.className = "editor-change-bar";
        barEl.hidden = true;
        barEl.innerHTML = '<button type="button" class="btn btn-small" data-editor-prev>' +
            '<span data-icon="chevronUp" aria-hidden="true"></span> ' +
            escapeHtml(t("editor-previous-change", "Previous change")) + "</button>" +
            '<span id="editor-change-position" role="status" aria-live="polite"></span>' +
            '<button type="button" class="btn btn-small" data-editor-next>' +
            '<span data-icon="chevronDown" aria-hidden="true"></span> ' +
            escapeHtml(t("editor-next-change", "Next change")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-compare>' +
            '<span data-icon="files" aria-hidden="true"></span> ' +
            escapeHtml(t("editor-compare", "Compare")) + "</button>" +
            '<span id="editor-change-state" class="editor-change-state" role="status" aria-live="polite"></span>';
        main.insertBefore(barEl, main.firstChild);
        barEl.querySelector("[data-editor-prev]").setAttribute("aria-keyshortcuts", "Alt+ArrowUp");
        barEl.querySelector("[data-editor-next]").setAttribute("aria-keyshortcuts", "Alt+ArrowDown");
        barEl.querySelector("[data-editor-prev]").addEventListener("click", function () {
            if (window.GBEditorChanges.stepChange) window.GBEditorChanges.stepChange(-1);
        });
        barEl.querySelector("[data-editor-next]").addEventListener("click", function () {
            if (window.GBEditorChanges.stepChange) window.GBEditorChanges.stepChange(1);
        });
        barEl.querySelector("[data-editor-compare]").setAttribute("aria-keyshortcuts", "Alt+Shift+C");
        barEl.querySelector("[data-editor-compare]").addEventListener("click", toggleCompare);

        compareEl = document.createElement("div");
        compareEl.className = "editor-compare";
        compareEl.hidden = true;
        compareEl.innerHTML = '<header class="editor-overlay-head"><span>' +
            escapeHtml(t("editor-compare-title", "Saved version vs current buffer")) + "</span>" +
            '<button type="button" class="btn btn-small" data-editor-compare-close>' +
            escapeHtml(t("action-close", "Close")) + "</button></header>" +
            '<p class="editor-compare-summary" data-editor-compare-summary role="status" aria-live="polite"></p>' +
            '<div class="editor-diff" data-editor-compare-body></div>' +
            '<button type="button" class="btn btn-small" data-editor-compare-more></button>';
        panesEl.appendChild(compareEl);
        compareEl.querySelector("[data-editor-compare-close]").addEventListener("click", toggleCompare);
        compareEl.querySelector("[data-editor-compare-more]").addEventListener("click", function () {
            compareState.offset += compareState.pageSize;
            renderComparePage();
        });
        var compareBody = compareEl.querySelector("[data-editor-compare-body]");
        compareBody.addEventListener("click", function (event) {
            var row = event.target && event.target.closest
                ? event.target.closest(".editor-diff-line") : null;
            if (!row) return;
            var line = parseInt(row.getAttribute("data-line"), 10);
            var buffer = buffers[activePath];
            if (!line || !buffer) return;
            compareEl.hidden = true;
            if (window.GBEditorChanges.gotoLine) window.GBEditorChanges.gotoLine(buffer, line);
        });

        conflictEl = document.createElement("div");
        conflictEl.className = "editor-conflict";
        conflictEl.hidden = true;
        conflictEl.innerHTML = '<header class="editor-overlay-head"><span>' +
            escapeHtml(t("editor-conflict-title", "The file changed on disk")) + "</span></header>" +
            '<div class="editor-conflict-cols"><div><h4>' +
            escapeHtml(t("editor-disk-version", "Saved on disk")) + '</h4><pre data-editor-disk></pre></div>' +
            '<div><h4>' + escapeHtml(t("editor-my-version", "Your version")) +
            '</h4><pre data-editor-mine></pre></div></div>' +
            '<footer class="editor-conflict-actions">' +
            '<button type="button" class="btn btn-small" data-editor-use-disk>' +
            escapeHtml(t("editor-use-disk", "Use the disk version")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-keep-mine>' +
            escapeHtml(t("editor-keep-mine", "Keep my version")) + "</button>" +
            '<button type="button" class="btn btn-small" data-editor-later>' +
            escapeHtml(t("editor-decide-later", "Decide later")) + "</button></footer>";
        panesEl.appendChild(conflictEl);
        conflictEl.querySelector("[data-editor-use-disk]").addEventListener("click", function () {
            resolveConflict("disk");
        });
        conflictEl.querySelector("[data-editor-keep-mine]").addEventListener("click", function () {
            resolveConflict("mine");
        });
        conflictEl.querySelector("[data-editor-later]").addEventListener("click", function () {
            resolveConflict("later");
        });

        if (sidebar && tree) {
            var section = document.createElement("div");
            section.className = "editor-changed-section";
            section.id = "editor-changed-section";
            section.hidden = true;
            section.innerHTML = '<div class="editor-sidebar-head"><span>' +
                escapeHtml(t("editor-changed-files", "CHANGED FILES")) +
                ' <span id="editor-changed-count" class="editor-changed-count"></span></span></div>' +
                '<div class="editor-changed-list" id="editor-changed-list"></div>';
            tree.insertAdjacentElement("afterend", section);
            listEl = section.querySelector("#editor-changed-list");
        }
        recoveryEl = document.createElement("section");
        recoveryEl.className = "editor-recovery";
        recoveryEl.hidden = true;
        recoveryEl.innerHTML = '<div class="editor-sidebar-head">' +
            escapeHtml(t("editor-recovery-title", "RECOVERY")) +
            '</div><div data-editor-recovery-list></div>';
        main.insertBefore(recoveryEl, main.firstChild);
        renderRecoveryList();
    }

    function openFile(path, line) {
        if (!projectId() || !path) return false;
        if (!booted) {
            pendingOpen = { path: path, line: line };
            return true;
        }
        if (typeof window.vibeOpenFile === "function") {
            window.vibeOpenFile(path, line);
            return true;
        }
        return false;
    }

    function boot() {
        var root = document.querySelector(".editor-container");
        if (!root) return;
        var main = document.querySelector(".editor-main-col");
        if (!main) return;
        tabsEl = document.createElement("div");
        tabsEl.className = "editor-tabstrip";
        tabsEl.id = "editor-tabstrip";
        tabsEl.setAttribute("role", "tablist");
        tabsEl.hidden = true;
        panesEl = document.createElement("div");
        panesEl.className = "editor-tab-panes";
        panesEl.id = "editor-tab-panes";
        panesEl.hidden = true;
        contentEl = document.getElementById("editor-content");
        main.insertBefore(tabsEl, contentEl);
        main.insertBefore(panesEl, contentEl);
        buildUi();
        if (projectId() && contentEl) contentEl.hidden = true;
        var originalOpen = window.vibeOpenFile;
        window.vibeOpenFile = function (path, line) {
            if (!projectId()) {
                if (typeof originalOpen === "function") return originalOpen.apply(this, arguments);
                return;
            }
            tabsEl.hidden = false;
            panesEl.hidden = false;
            if (contentEl) contentEl.hidden = true;
            Promise.resolve(openVibe(path, line)).catch(function (err) {
                showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }) + " " + (err.message || ""), true);
            });
        };
        booted = true;
        if (window.GBEditorSurface) window.GBEditorSurface.onBoot();
        var queued = pendingOpen || (window.__EDITOR_VIBE_PENDING__
            ? { path: window.__EDITOR_VIBE_PENDING__, line: 0 } : null);
        if (window.__EDITOR_VIBE_PENDING__) delete window.__EDITOR_VIBE_PENDING__;
        pendingOpen = null;
        if (queued) openFile(queued.path, queued.line);
    }

    window.GBEditorChanges = {
        boot: boot,
        buffers: buffers,
        activePath: function () { return activePath; },
        api: api,
        projectId: projectId,
        fileUrl: fileUrl,
        showState: showState,
        showConflict: showConflict,
        hideConflict: function (buffer) {
            var target = buffer || (visibleConflict && visibleConflict.buffer);
            clearConflict(target);
            if (!target && conflictEl) conflictEl.hidden = true;
        },
        renderTabs: renderTabs,
        renderChangedList: renderChangedList,
        updateBar: updateBar,
        syncDirtyIndicator: syncDirtyIndicator,
        redraw: redraw,
        toggleCompare: toggleCompare,
        persistDraft: persistDraft,
        clearDraft: clearDraft,
        usesFileBuffers: function () { return !!projectId(); },
        openFile: openFile,
        panesElement: function () { return panesEl; },
        rootElement: function () { return document.querySelector(".editor-container"); },
        selectionOf: selectionOf,
        scrollOf: scrollOf,
        setSelection: setSelectionOf,
        setScroll: setScrollOf,
        focusBuffer: focusOf,
        isBufferFocused: isFocusedOf,
        setBufferValue: setBufferContent,
        applyBufferValue: applyBufferValue,
        undoBuffer: undoBuffer,
        redoBuffer: redoBuffer,
        saveBuffer: null
    };
})(window, document);
