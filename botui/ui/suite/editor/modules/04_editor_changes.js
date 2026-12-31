"use strict";
/* #4505 — per-window Editor buffer manager. Each mounted editor window gets
 * its own buffers, tabs, overlays, recovery timers and pending requests; the
 * manager keeps the historical active-instance API for toolbars and hooks. */
(function (window, document) {
    if (window.__GB_EDITOR_CHANGES__) return;
    window.__GB_EDITOR_CHANGES__ = true;
    var RT = window.GBEditorRuntime || null;
    var lineDiff = window.GBEditorDiff.lineDiff;
    var stats = window.GBEditorDiff.stats;
    var instances = [];
    var instanceHooks = [];
    var globalFallbackBuffers = {};

    function scopeFor(el) {
        if (RT) return RT.resolveRoot(el);
        var node = el && el.nodeType ? el : (el && el.target ? el.target : null);
        if (node && node.closest) {
            var body = node.closest('[id^="window-body-"]');
            if (body) return body;
            var container = node.closest(".editor-container");
            if (container) return container;
        }
        return null;
    }

    function instanceForScope(scope) {
        if (!scope) return null;
        for (var i = 0; i < instances.length; i += 1) {
            if (instances[i].scope === scope || instances[i].root === scope) return instances[i];
        }
        return null;
    }

    function findInstance(arg) {
        if (!arg) return null;
        if (arg.owner && arg.owner.root && typeof arg.owner.projectId === "function") return arg.owner;
        if (arg.__editorInstance && arg.__editorInstance.root) return arg.__editorInstance;
        var exact = instanceForScope(arg);
        if (exact) return exact;
        var scope = scopeFor(arg);
        if (scope) {
            exact = instanceForScope(scope);
            if (exact) return exact;
        }
        if (arg.nodeType && arg.contains) {
            for (var i = 0; i < instances.length; i += 1) {
                if (instances[i].root === arg || (instances[i].root.contains && instances[i].root.contains(arg))) {
                    return instances[i];
                }
            }
        }
        return null;
    }

    function activeInstance() {
        if (RT) {
            var activeRoot = RT.activeRoot();
            var fromActive = instanceForScope(activeRoot);
            if (fromActive && fromActive.isAlive()) return fromActive;
        }
        for (var i = instances.length - 1; i >= 0; i -= 1) {
            if (instances[i].isAlive()) return instances[i];
        }
        return instances.length ? instances[instances.length - 1] : null;
    }

    function resolveInstance(args) {
        if (args) {
            for (var i = 0; i < args.length; i += 1) {
                var found = findInstance(args[i]);
                if (found) return found;
            }
        }
        return activeInstance();
    }

    function createInstance(scope, root) {
        var bufferMap = new Map();
        var activeBufferRef = null;
        var buffers = new Proxy({}, {
            get: function (_target, prop) {
                if (typeof prop !== "string") return undefined;
                return bufferMap.get(identityKey(projectId(), prop));
            },
            set: function (_target, prop, value) {
                if (typeof prop !== "string" || !value) return false;
                var project = value.project != null ? value.project : projectId();
                var path = value.path != null ? value.path : prop;
                bufferMap.set(identityKey(project, path), value);
                return true;
            },
            has: function (_target, prop) {
                return typeof prop === "string" &&
                    bufferMap.has(identityKey(projectId(), prop));
            },
            deleteProperty: function (_target, prop) {
                if (typeof prop !== "string") return true;
                return bufferMap.delete(identityKey(projectId(), prop));
            },
            ownKeys: function () {
                var prefix = normalizeProject(projectId()) + "\u0000";
                var keys = [];
                bufferMap.forEach(function (_value, key) {
                    if (key.indexOf(prefix) === 0) keys.push(key.slice(prefix.length));
                });
                return keys;
            },
            getOwnPropertyDescriptor: function (_target, prop) {
                if (typeof prop !== "string") return undefined;
                var value = bufferMap.get(identityKey(projectId(), prop));
                if (value === undefined) return undefined;
                return { configurable: true, enumerable: true, writable: true, value: value };
            }
        });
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
        var disposed = false;
        var pendingOpen = null;
        var visibleConflict = null;
        var compareState = { operations: [], offset: 0, pageSize: 800 };
        var draftTimers = {};
        var pendingOpens = {};
        var openNavigation = 0;
        var appHook = null;

        function alive() {
            if (disposed) return false;
            if (RT) return RT.isAlive(scope);
            return true;
        }

        function q(selector) {
            if (root && typeof root.querySelector === "function") return root.querySelector(selector);
            return document.querySelector(selector);
        }

        function qa(selector) {
            if (root && typeof root.querySelectorAll === "function") {
                return Array.prototype.slice.call(root.querySelectorAll(selector));
            }
            return Array.prototype.slice.call(document.querySelectorAll(selector));
        }

        function t(key, fallback, params) {
            var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
            text = text == null ? "" : String(text);
            Object.keys(params || {}).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        }

        function api(path, options) {
            var opts = Object.assign({ headers: { "Content-Type": "application/json" } }, options, {
                mode: "same-origin", credentials: "same-origin", cache: "no-store", redirect: "error"
            });
            if (typeof window.gbEditorCsrfHeaders === "function") {
                opts.headers = window.gbEditorCsrfHeaders(opts.headers);
            }
            return window.GBSession?.fetch ? window.GBSession.fetch(path, opts) : fetch(path, opts);
        }

        function projectId() {
            if (scope && Object.prototype.hasOwnProperty.call(scope, "__vibeProjectId")) {
                return String(scope.__vibeProjectId || "");
            }
            if (root && root !== scope && Object.prototype.hasOwnProperty.call(root, "__vibeProjectId")) {
                return String(root.__vibeProjectId || "");
            }
            return window.vibeProjectId || window.__EDITOR_VIBE_PROJECT__ || "";
        }

        function normalizeProject(project) {
            return String(project == null ? projectId() : project);
        }

        function identityKey(project, path) {
            return normalizeProject(project) + "\u0000" + String(path == null ? "" : path);
        }

        function identityOf(buffer) {
            if (!buffer) return null;
            if (buffer.identity && buffer.identity.project && buffer.identity.path) {
                return buffer.identity;
            }
            if (buffer.project && buffer.path) {
                return Object.freeze({
                    project: String(buffer.project),
                    path: String(buffer.path)
                });
            }
            return null;
        }

        function bufferFor(project, path) {
            return bufferMap.get(identityKey(project, path));
        }

        function ownsBuffer(buffer) {
            var identity = identityOf(buffer);
            return !!identity && bufferMap.get(identityKey(identity.project, identity.path)) === buffer;
        }

        function isActiveBuffer(buffer) {
            if (!buffer || !ownsBuffer(buffer)) return false;
            var identity = identityOf(buffer);
            return activeBufferRef === buffer && activePath === identity.path &&
                normalizeProject() === identity.project;
        }

        function draftKey(path, project) {
            var pid = project == null ? projectId() : project;
            return "editor:" + encodeURIComponent(pid) + ":" + encodeURIComponent(path);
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
            if (typeof textarea.setSelectionRange === "function") textarea.setSelectionRange(start, end);
        }

        function setScrollOf(buffer, top) {
            if (!buffer) return;
            if (buffer.enhanced && typeof buffer.enhanced.setScrollTop === "function") {
                buffer.enhanced.setScrollTop(top);
                return;
            }
            var textarea = buffer.textarea;
            if (!textarea) return;
            var maximum = Math.max(0, (textarea.scrollHeight || 0) - (textarea.clientHeight || 0));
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
            if (buffer.enhanced && typeof buffer.enhanced.setValue === "function") buffer.enhanced.setValue(text);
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
            if (isDirty(buffer)) {
                persistDraft(buffer);
            } else {
                // Returning to the saved contents clears this buffer's pending
                // draft timer/store entry and its failed-save notice, without
                // touching another buffer's draft.
                clearDraft(buffer);
                clearSaveFailureNotice(buffer);
            }
            if (buffer === activeBufferRef) {
                if (scope) scope.__vibeFilePath = buffer.path;
                if (!RT || RT.activeRoot() === scope) window.vibeFilePath = buffer.path;
            }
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
            var identity = identityOf(buffer);
            if (!store || !buffer || !identity || !isDirty(buffer)) return false;
            var timerKey = identityKey(identity.project, identity.path);
            if (draftTimers[timerKey]) {
                window.clearTimeout(draftTimers[timerKey]);
                delete draftTimers[timerKey];
            }
            function write() {
                delete draftTimers[timerKey];
                if (!alive()) return false;
                if (bufferMap.get(timerKey) !== buffer) return false;
                var selected = selectionOf(buffer);
                var kept = store.save(draftKey(buffer.path, identity.project), buffer.value, {
                    project: identity.project, path: identity.path,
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
            draftTimers[timerKey] = window.setTimeout(write, 450);
            return true;
        }

        function clearDraft(buffer) {
            var store = draftStore();
            var identity = identityOf(buffer);
            if (!buffer || !identity) return;
            var timerKey = identityKey(identity.project, identity.path);
            if (draftTimers[timerKey]) {
                window.clearTimeout(draftTimers[timerKey]);
                delete draftTimers[timerKey];
            }
            if (store) store.clear(draftKey(buffer.path, identity.project));
            renderRecoveryList();
        }

        function clearSaveFailureNotice(buffer) {
            if (!buffer) return false;
            var hadError = !!buffer.saveError;
            delete buffer.saveError;
            if (!isActiveBuffer(buffer)) return hadError;
            var notification = q("#notification") || document.getElementById("notification");
            if (notification && String(notification.className || "").split(/\s+/).indexOf("error") !== -1) {
                notification.classList.remove("show");
            }
            var stateEl = q("#editor-change-state") || document.getElementById("editor-change-state");
            if (stateEl && stateEl.dataset && stateEl.dataset.state === "error") {
                showState("", false);
            }
            return hadError;
        }

        function fileUrl(path, project) {
            return "/api/vibe/projects/" + encodeURIComponent(project == null ? projectId() : project) +
                "/files/content?path=" + encodeURIComponent(path);
        }

        function showState(text, error) {
            var el = q("#editor-change-state");
            if (!el) return;
            el.textContent = text || "";
            el.dataset.state = error ? "error" : "";
        }

        function isDirty(buffer) {
            return !!buffer && buffer.value !== buffer.saved;
        }

        function syncDirtyIndicator() {
            var indicator = q("#dirty-indicator");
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
            if (name) name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " \u2022" : "");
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
                name.textContent = path.split("/").pop() + (isDirty(buffers[path]) ? " \u2022" : "") +
                    (buffers[path].conflict ? " \u26a0" : "");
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
            var section = q("#editor-changed-section");
            if (section) section.hidden = !dirty.length;
            listEl.innerHTML = "";
            dirty.sort().forEach(function (path) {
                var info = stats(buffers[path]);
                var row = document.createElement("button");
                row.type = "button";
                row.className = "editor-changed-row" + (path === activePath ? " active" : "");
                row.innerHTML = '<span class="editor-changed-name">' + escapeHtml(path) + "</span>" +
                    '<span class="editor-changed-stat"><span class="add">+' + info.added +
                    '</span> <span class="del">\u2212' + info.removed + "</span></span>";
                row.addEventListener("click", function () {
                    activate(path, info.changed.length ? info.changed[0] : 1);
                });
                listEl.appendChild(row);
            });
            var count = q("#editor-changed-count");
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
            var pos = q("#editor-change-position");
            if (pos) {
                if (typeof instance.updatePosition === "function") {
                    instance.updatePosition(buffer);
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
            var target = buffers[path];
            if (activeBufferRef && typeof instance.rememberPosition === "function") {
                instance.rememberPosition(activeBufferRef);
            }
            bufferMap.forEach(function (item) {
                item.pane.hidden = item !== target;
            });
        }

        function activate(path, line) {
            var buffer = buffers[path];
            if (!buffer) return;
            setActivePane(path);
            activePath = path;
            activeBufferRef = buffer;
            if (scope) scope.__vibeFilePath = path;
            if (!RT || RT.activeRoot() === scope) window.vibeFilePath = path;
            renderTabs();
            renderChangedList();
            updateBar();
            if (scope && typeof scope.__vibeSetActiveFile === "function") {
                scope.__vibeSetActiveFile(path);
            } else if (typeof window.vibeSetActiveFile === "function") {
                window.vibeSetActiveFile(path);
            }
            syncDirtyIndicator();
            if (buffer.conflict) showConflict(buffer);
            else {
                visibleConflict = null;
                if (conflictEl) conflictEl.hidden = true;
            }
            if (window.GBEditorSurface) window.GBEditorSurface.activate(buffer);
            if (line && typeof instance.gotoLine === "function") instance.gotoLine(buffer, line);
            else if (typeof instance.restorePosition === "function") instance.restorePosition(buffer);
            else focusOf(buffer);
        }

        function toggleCompare() {
            var buffer = buffers[activePath];
            if (!buffer || !compareEl) return;
            if (!compareEl.hidden) {
                compareEl.hidden = true;
                if (typeof instance.restorePosition === "function") instance.restorePosition(buffer);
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
            if (!body) return;
            body.innerHTML = operations.slice(start, end).map(function (op) {
                var prefix = op.type === "add" ? "+" : (op.type === "del" ? "\u2212" : " ");
                var line = op.newLine || op.oldLine || 1;
                return '<div class="editor-diff-line ' + op.type + '" data-line="' + line + '">' +
                    '<span class="editor-diff-gutter">' + (op.type === "same" ? "" : line) + "</span>" +
                    prefix + " " + escapeHtml(op.text) + "</div>";
            }).join("");
            if (summary) {
                summary.textContent = operations.length
                    ? t("editor-compare-page", "Showing changes {from}\u2013{to} of {total}.", {
                        from: start + 1, to: end, total: operations.length
                    })
                    : t("editor-compare-no-changes", "No changes.");
            }
            if (more) {
                more.hidden = end >= operations.length;
                more.textContent = t("editor-compare-more", "Show more changes");
            }
        }

        function rememberCaretFor(buffer) {
            if (typeof instance.rememberPosition === "function") instance.rememberPosition(buffer);
            if (buffer && buffer.path === activePath && typeof instance.updatePosition === "function") {
                instance.updatePosition(buffer);
            }
        }

        function createPane(path, content, project) {
            var projectName = normalizeProject(project);
            var pathName = String(path == null ? "" : path);
            var identity = Object.freeze({ project: projectName, path: pathName });
            var pane = document.createElement("div");
            pane.className = "editor-file-pane";
            pane.hidden = true;
            var textarea = document.createElement("textarea");
            textarea.className = "editor-file-textarea";
            textarea.value = content;
            textarea.setAttribute("spellcheck", "false");
            textarea.setAttribute("aria-label", pathName);
            pane.appendChild(textarea);
            panesEl.appendChild(pane);
            var buffer = {
                path: pathName, project: projectName, identity: identity,
                pane: pane, textarea: textarea,
                value: content, saved: content, server: content, editRevision: 0,
                savePromise: null, conflict: null, enhanced: null, model: null,
                undoStack: [], redoStack: [], lastEditAt: 0,
                root: root, scope: scope, owner: instance
            };
            textarea.addEventListener("input", function () {
                applyBufferValue(buffer, textarea.value, { source: "user" });
            });
            textarea.addEventListener("keyup", function () { rememberCaretFor(buffer); });
            textarea.addEventListener("mouseup", function () { rememberCaretFor(buffer); });
            textarea.addEventListener("select", function () { rememberCaretFor(buffer); });
            textarea.addEventListener("blur", function () { rememberCaretFor(buffer); });
            textarea.addEventListener("scroll", function () {
                buffer.scroll = textarea.scrollTop;
                rememberCaretFor(buffer);
            });
            bufferMap.set(identityKey(identity.project, identity.path), buffer);
            if (window.GBEditorSurface) window.GBEditorSurface.bufferCreated(buffer);
            if (window.GBEditorShared) buffer.shared = window.GBEditorShared.attach(window.GBEditorChanges, buffer);
            return buffer;
        }

        function findDraft(path, project) {
            var store = draftStore();
            if (!store) return null;
            var result = store.load(draftKey(path, project));
            return result && typeof result.c === "string" ? result : null;
        }

        function restoreDraft(path, record) {
            var buffer = buffers[path];
            if (!buffer || !record || typeof record.c !== "string") return;
            if (record.project != null && String(record.project) !== buffer.project) return;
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
                    ? t("editor-draft-server-changed", " \u00b7 server changed") : "";
                var revision = record.baseRevision
                    ? t("editor-draft-base-revision", " \u00b7 base {revision}", { revision: record.baseRevision }) : "";
                label.textContent = path + " \u00b7 " + new Date(Number(record.t || Date.now())).toLocaleString() +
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

        function openVibe(path, line) {
            var requestedProject = normalizeProject();
            if (!requestedProject || !path) return Promise.resolve();
            if (buffers[path]) { activate(path, line); return Promise.resolve(); }
            // #3929 — keep one pending read per project + path and only let the
            // latest navigation create a pane. A slow duplicate must never add a
            // second textarea or replace the buffer tracked by Save.
            var key = String(projectId()) + "\u0000" + String(path);
            if (pendingOpens[key]) {
                pendingOpens[key].line = line;
                pendingOpens[key].navigation = ++openNavigation;
                return pendingOpens[key].promise;
            }
            var entry = { line: line, navigation: ++openNavigation };
            entry.promise = (async function () {
                try {
                    var response = await api(fileUrl(path, requestedProject));
                    if (entry.navigation !== openNavigation || !alive() ||
                        normalizeProject() !== requestedProject) return;
                    if (!response.ok) {
                        showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }), true);
                        return;
                    }
                    var data = await response.json();
                    if (entry.navigation !== openNavigation || !alive() ||
                        normalizeProject() !== requestedProject) return;
                    if (buffers[path]) { activate(path, entry.line); return; }
                    if (!data || data.success === false) {
                        showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }) +
                            (data && data.error ? " " + data.error : ""), true);
                        return;
                    }
                    var content = typeof data.content === "string" ? data.content : "";
                    var buffer = createPane(path, content, requestedProject);
                    buffer.serverRevision = data && (data.revision || data.etag) || "";
                    activate(path, entry.line);
                    var draft = findDraft(path, requestedProject);
                    if (draft && draft.c !== content) {
                        draft.changedOnServer = typeof draft.baseContent === "string" && draft.baseContent !== content;
                        showState(t("editor-draft-available", "A local draft is available in Recovery. It will not replace the server file automatically."), false);
                        renderRecoveryList();
                    }
                } catch (err) {
                    if (!alive() || normalizeProject() !== requestedProject) return;
                    showState(t("editor-file-load-failed", "Could not open {path}.", { path: path }) +
                        " " + (err && err.message || ""), true);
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
            if (isDirty(buffer) || buffer.savePromise) {
                showState(t("editor-save-before-close", "Save or discard your changes before closing this file."), true);
                return;
            }
            if (buffer.shared && buffer.shared.engaged()) buffer.shared.leave();
            if (window.GBEditorSurface) window.GBEditorSurface.closeBuffer(buffer);
            if (buffer.model) {
                try { buffer.model.dispose(); } catch (err) { /* already disposed */ }
                buffer.model = null;
            }
            buffer.pane.remove();
            clearDraft(buffer);
            var identity = identityOf(buffer);
            if (identity) {
                bufferMap.delete(identityKey(identity.project, identity.path));
            } else {
                delete buffers[path];
            }
            if (activeBufferRef === buffer) activeBufferRef = null;
            if (activePath === path) {
                var next = Object.keys(buffers)[0] || "";
                activePath = "";
                if (next) activate(next);
                else { renderTabs(); renderChangedList(); updateBar(); syncDirtyIndicator(); }
            } else {
                renderTabs(); renderChangedList();
            }
        }

        function showConflict(buffer) {
            if (!conflictEl || !buffer) return;
            var identity = identityOf(buffer);
            if (!identity) return;
            buffer.conflict = {
                project: identity.project,
                path: identity.path,
                buffer: buffer,
                revision: buffer.serverRevision || "",
                localRevision: buffer.editRevision || 0,
                disk: buffer.server,
                local: buffer.value
            };
            if (isActiveBuffer(buffer)) visibleConflict = buffer.conflict;
            renderConflict(buffer);
            renderTabs();
        }

        function renderConflict(buffer) {
            if (!conflictEl || !buffer || !buffer.conflict) return;
            if (!isActiveBuffer(buffer)) return;
            var diskEl = conflictEl.querySelector("[data-editor-disk]");
            var mineEl = conflictEl.querySelector("[data-editor-mine]");
            if (diskEl) diskEl.textContent = buffer.conflict.disk;
            if (mineEl) mineEl.textContent = buffer.conflict.local;
            conflictEl.hidden = false;
            if (compareEl) compareEl.hidden = true;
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
            var buffer = record && record.buffer;
            var identity = identityOf(buffer);
            var valid = !!record && !!buffer && !!identity &&
                identity.project === record.project &&
                identity.path === record.path &&
                ownsBuffer(buffer) &&
                normalizeProject() === record.project &&
                buffer === record.buffer && buffer.conflict === record &&
                buffer.editRevision === record.localRevision &&
                buffer.value === record.local && buffer.server === record.disk;
            if (!valid) {
                if (buffer && ownsBuffer(buffer)) {
                    persistDraft(buffer, true);
                    if (record && record.project === normalizeProject() &&
                        isActiveBuffer(buffer) && window.GBEditorChanges.saveBuffer) {
                        showState(t("editor-conflict-recheck", "This conflict changed while it was open. Checking the latest version again."), true);
                        window.GBEditorChanges.saveBuffer(buffer, false);
                    }
                }
                return;
            }
            if (choice === "disk") {
                setBufferContent(buffer, record.disk);
                buffer.saved = record.disk;
                buffer.server = record.disk;
                if (record.revision) buffer.serverRevision = record.revision;
                buffer.editRevision += 1;
                clearConflict(buffer);
                clearDraft(buffer);
                delete buffer.saveError;
                renderChangedList(); updateBar(); syncDirtyIndicator();
                return;
            }
            if (choice === "mine") {
                if (window.GBEditorChanges.saveBuffer) window.GBEditorChanges.saveBuffer(buffer, true);
                return;
            }
            visibleConflict = null;
            if (conflictEl) conflictEl.hidden = true;
            if (isActiveBuffer(buffer)) {
                showState(t("editor-conflict-postponed", "Conflict postponed. The warning remains on its file tab."), true);
            }
        }

        function buildUi() {
            var main = q(".editor-main-col");
            var sidebar = q("#editor-sidebar");
            var tree = q("#editor-tree");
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
                if (typeof instance.stepChange === "function") instance.stepChange(-1);
            });
            barEl.querySelector("[data-editor-next]").addEventListener("click", function () {
                if (typeof instance.stepChange === "function") instance.stepChange(1);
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
                if (typeof instance.gotoLine === "function") instance.gotoLine(buffer, line);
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
            conflictEl.querySelector("[data-editor-use-disk]").addEventListener("click", function () { resolveConflict("disk"); });
            conflictEl.querySelector("[data-editor-keep-mine]").addEventListener("click", function () { resolveConflict("mine"); });
            conflictEl.querySelector("[data-editor-later]").addEventListener("click", function () { resolveConflict("later"); });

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
            if (tabsEl) tabsEl.hidden = false;
            if (panesEl) panesEl.hidden = false;
            if (contentEl) contentEl.hidden = true;
            openVibe(path, line);
            return true;
        }

        function setProjectId(pid) {
            var next = pid == null ? "" : String(pid);
            if (scope && typeof scope === "object") scope.__vibeProjectId = next;
            if (root && root !== scope && typeof root === "object") root.__vibeProjectId = next;
            if (booted && next) {
                if (contentEl) contentEl.hidden = true;
                if (tabsEl) tabsEl.hidden = false;
                if (panesEl) panesEl.hidden = false;
            }
        }

        function boot() {
            if (booted || disposed) return;
            if (!root || !root.querySelector) return;
            var main = q(".editor-main-col");
            if (!main) return;
            var existingTabs = q("#editor-tabstrip");
            if (existingTabs && existingTabs.parentNode) existingTabs.remove();
            var existingPanes = q("#editor-tab-panes");
            if (existingPanes && existingPanes.parentNode) existingPanes.remove();
            tabsEl = document.createElement("div");
            tabsEl.className = "editor-tabstrip";
            tabsEl.id = "editor-tabstrip";
            tabsEl.setAttribute("role", "tablist");
            tabsEl.hidden = true;
            panesEl = document.createElement("div");
            panesEl.className = "editor-tab-panes";
            panesEl.id = "editor-tab-panes";
            panesEl.hidden = true;
            contentEl = q("#editor-content");
            if (contentEl && contentEl.parentNode === main) {
                main.insertBefore(tabsEl, contentEl);
                main.insertBefore(panesEl, contentEl);
            } else {
                main.appendChild(tabsEl);
                main.appendChild(panesEl);
            }
            panesEl.style.display = "";
            buildUi();
            if (projectId() && contentEl) contentEl.hidden = true;
            booted = true;
            if (window.GBEditorSurface) window.GBEditorSurface.onBoot(scope);
            var app = (root && root.matches && root.matches(".gb-app")) ? root : (q(".gb-app") || q("[data-gb-app]"));
            if (app && window.WindowManager) {
                appHook = function () {
                    flushDrafts();
                    return Promise.resolve(true);
                };
                app.gbBeforeClose = appHook;
            }
            var queued = pendingOpen || (scope && scope.__gbEditorPendingPath
                ? { path: scope.__gbEditorPendingPath, line: 0 } : null) ||
                (window.__EDITOR_VIBE_PENDING__ ? { path: window.__EDITOR_VIBE_PENDING__, line: 0 } : null);
            if (scope && scope.__gbEditorPendingPath) delete scope.__gbEditorPendingPath;
            if (window.__EDITOR_VIBE_PENDING__) delete window.__EDITOR_VIBE_PENDING__;
            pendingOpen = null;
            if (queued) openFile(queued.path, queued.line);
        }

        function flushDrafts() {
            bufferMap.forEach(function (buffer) {
                if (isDirty(buffer)) persistDraft(buffer, true);
            });
        }

        function dispose() {
            if (disposed) return;
            flushDrafts();
            disposed = true;
            openNavigation += 1;
            pendingOpens = {};
            pendingOpen = null;
            Object.keys(draftTimers).forEach(function (path) {
                window.clearTimeout(draftTimers[path]);
                delete draftTimers[path];
            });
            bufferMap.forEach(function (buffer) {
                if (window.GBEditorSurface) window.GBEditorSurface.closeBuffer(buffer);
                if (buffer.model) {
                    try { buffer.model.dispose(); } catch (err) { /* already disposed */ }
                    buffer.model = null;
                }
                if (buffer.pane && buffer.pane.remove) buffer.pane.remove();
            });
            bufferMap.clear();
            activeBufferRef = null;
            activePath = "";
            if (appHook) {
                var app = (root && root.matches && root.matches(".gb-app")) ? root : (q(".gb-app") || q("[data-gb-app]"));
                if (app && app.gbBeforeClose === appHook) delete app.gbBeforeClose;
                appHook = null;
            }
            instances = instances.filter(function (item) { return item !== instance; });
        }

        var instance = {
            scope: scope, root: root, buffers: buffers,
            projectId: projectId,
            setProjectId: setProjectId,
            api: api,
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
            clearSaveFailureNotice: clearSaveFailureNotice,
            identityOf: identityOf,
            ownsBuffer: ownsBuffer,
            isActiveBuffer: isActiveBuffer,
            bufferFor: bufferFor,
            usesFileBuffers: function () { return !!projectId(); },
            openFile: openFile,
            openVibe: openVibe,
            closeBuffer: closeBuffer,
            activeBuffer: function () {
                if (isActiveBuffer(activeBufferRef)) return activeBufferRef;
                return buffers[activePath] || null;
            },
            activePath: function () { return activePath; },
            panesElement: function () { return panesEl; },
            rootElement: function () { return root; },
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
            saveBuffer: null,
            boot: boot,
            dispose: dispose,
            queryElement: q,
            isAlive: alive,
            isBooted: function () { return booted; }
        };
        if (RT) RT.onCleanup(scope, dispose);
        return instance;
    }

    function ensureInstance(scope, root) {
        var existing = instanceForScope(scope);
        if (existing && existing.root === root) return existing;
        if (existing && existing.root !== root) {
            existing.dispose();
        }
        var instance = createInstance(scope || root, root);
        instances.push(instance);
        instanceHooks.slice().forEach(function (hook) {
            try { hook(instance); } catch (err) {
                if (window.gbLogError) window.gbLogError(err, "editor instance hook");
            }
        });
        return instance;
    }

    function boot(rootArg) {
        var scope = rootArg || null;
        var container = null;
        if (rootArg && rootArg.classList && rootArg.classList.contains("editor-container")) {
            container = rootArg;
        } else if (rootArg && rootArg.querySelector) {
            container = rootArg.querySelector(".editor-container");
        }
        if (!scope) scope = RT ? RT.resolveRoot() : null;
        if (!container && scope && scope.querySelector) container = scope.querySelector(".editor-container");
        if (!container && document.querySelector) container = document.querySelector(".editor-container");
        if (!container) return null;
        if (!scope) scope = scopeFor(container) || container;
        if (RT && scope !== document && !RT.entryFor(scope)) RT.mount(scope);
        var instance = ensureInstance(scope, container);
        instance.boot();
        installGlobalOpen();
        return instance;
    }

    function installGlobalOpen() {
        if (window.__gbEditorOpenInstalled) return;
        window.__gbEditorOpenInstalled = true;
        var originalOpen = window.vibeOpenFile;
        window.vibeOpenFile = function (path, line, rootArg) {
            var instance = rootArg ? findInstance(rootArg) : activeInstance();
            if (!instance) {
                if (typeof originalOpen === "function") return originalOpen.apply(this, arguments);
                return false;
            }
            if (instance.usesFileBuffers()) return instance.openFile(path, line);
            if (typeof originalOpen === "function") return originalOpen.apply(this, arguments);
            return instance.openFile(path, line);
        };
    }

    function forArgs(args) {
        return function (name) {
            var instance = resolveInstance(args);
            if (!instance || typeof instance[name] !== "function") return undefined;
            return instance[name].apply(instance, args);
        };
    }

    function method(name) {
        return function () {
            var args = arguments;
            var instance = resolveInstance(args);
            if (!instance || typeof instance[name] !== "function") return undefined;
            return instance[name].apply(instance, args);
        };
    }

    var manager = {
        boot: boot,
        instanceFor: function (rootArg) { return findInstance(rootArg) || activeInstance(); },
        instances: function () { return instances.slice(); },
        onInstance: function (hook) {
            if (typeof hook !== "function") return;
            instanceHooks.push(hook);
            instances.slice().forEach(function (instance) { hook(instance); });
        },
        openFileForRoot: function (rootArg, path, line) {
            var instance = findInstance(rootArg);
            if (!instance && rootArg) instance = boot(rootArg);
            if (!instance) return false;
            return instance.openFile(path, line);
        },
        setProjectIdForRoot: function (rootArg, pid) {
            var instance = findInstance(rootArg);
            if (instance) instance.setProjectId(pid);
        },
        saveEditorForRoot: function (rootArg) {
            var instance = findInstance(rootArg) || activeInstance();
            if (!instance || !instance.usesFileBuffers()) return false;
            var buffer = instance.activeBuffer();
            if (!buffer) return false;
            if (typeof manager.saveBuffer === "function") {
                manager.saveBuffer(buffer, false);
                return true;
            }
            return false;
        },
        api: function () { return resolveInstance(arguments).api.apply(null, arguments); },
        projectId: method("projectId"),
        fileUrl: method("fileUrl"),
        showState: method("showState"),
        showConflict: method("showConflict"),
        hideConflict: method("hideConflict"),
        renderTabs: method("renderTabs"),
        renderChangedList: method("renderChangedList"),
        updateBar: method("updateBar"),
        syncDirtyIndicator: method("syncDirtyIndicator"),
        redraw: method("redraw"),
        toggleCompare: method("toggleCompare"),
        persistDraft: method("persistDraft"),
        clearDraft: method("clearDraft"),
        clearSaveFailureNotice: method("clearSaveFailureNotice"),
        identityOf: method("identityOf"),
        ownsBuffer: method("ownsBuffer"),
        isActiveBuffer: method("isActiveBuffer"),
        bufferFor: method("bufferFor"),
        activeBuffer: method("activeBuffer"),
        usesFileBuffers: method("usesFileBuffers"),
        openFile: method("openFile"),
        closeBuffer: method("closeBuffer"),
        panesElement: method("panesElement"),
        rootElement: method("rootElement"),
        selectionOf: method("selectionOf"),
        scrollOf: method("scrollOf"),
        setSelection: method("setSelection"),
        setScroll: method("setScroll"),
        focusBuffer: method("focusBuffer"),
        isBufferFocused: method("isBufferFocused"),
        setBufferValue: method("setBufferValue"),
        applyBufferValue: method("applyBufferValue"),
        undoBuffer: method("undoBuffer"),
        redoBuffer: method("redoBuffer"),
        saveBuffer: null
    };
    Object.defineProperty(manager, "buffers", {
        enumerable: true,
        get: function () {
            var instance = activeInstance();
            return instance ? instance.buffers : globalFallbackBuffers;
        }
    });
    ["rememberPosition", "restorePosition", "gotoLine", "updatePosition", "stepChange"].forEach(function (name) {
        manager[name] = function () {
            var args = arguments;
            var instance = resolveInstance(args);
            if (instance && typeof instance[name] === "function") {
                return instance[name].apply(instance, args);
            }
            return undefined;
        };
    });
    manager._forArgs = forArgs;
    window.GBEditorChanges = manager;
})(window, document);
