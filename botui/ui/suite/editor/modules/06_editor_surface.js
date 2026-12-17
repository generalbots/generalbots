"use strict";
/* #4463 — one authoritative editor surface per open file buffer.
 * Each buffer keeps its textarea as the fallback. When Monaco becomes ready
 * it gets one model per buffer and one shared view; the active textarea is
 * hidden and removed from the tab order so only one editor is visible. */
(function (window, document) {
    if (window.GBEditorSurface) return;
    var api = null;
    var monacoApi = null;
    var editor = null;
    var host = null;
    var activeBuffer = null;
    var syncing = false;
    var unavailable = false;
    var resizeObserver = null;
    var boundRoots = [];
    var listenersBound = false;

    function report(err, where) {
        if (window.gbLogError) window.gbLogError(err, where);
        else if (window.console && console.warn) console.warn("editor surface", where, err);
    }
    function changes() {
        if (!api) api = window.GBEditorChanges || null;
        return api;
    }
    function projectMode() {
        var current = changes();
        return !!(current && typeof current.usesFileBuffers === "function" && current.usesFileBuffers());
    }
    function normalizeSelection(buffer, selection) {
        var length = buffer && buffer.value != null ? String(buffer.value).length : 0;
        var start = selection && isFinite(selection.start) ? parseInt(selection.start, 10) : 0;
        var end = selection && isFinite(selection.end) ? parseInt(selection.end, 10) : start;
        if (!isFinite(start) || start < 0) start = 0;
        if (!isFinite(end) || end < start) end = start;
        return { start: Math.min(start, length), end: Math.min(end, length) };
    }
    function languageFor(path) {
        var lower = String(path || "").toLowerCase();
        if (/\.(js|mjs|cjs|jsx)$/.test(lower)) return "javascript";
        if (/\.(ts|tsx)$/.test(lower)) return "typescript";
        if (/\.html?$/.test(lower)) return "html";
        if (lower.endsWith(".css")) return "css";
        if (lower.endsWith(".rs")) return "rust";
        if (lower.endsWith(".json")) return "json";
        if (lower.endsWith(".md")) return "markdown";
        return "plaintext";
    }
    function layout() {
        if (!editor || !host || host.hidden || typeof editor.layout !== "function") return;
        try { editor.layout(); } catch (err) { report(err, "layout"); }
    }
    function hideHost() { if (host) host.hidden = true; }
    function ensureHost() {
        var current = changes();
        var panes = current && typeof current.panesElement === "function" ? current.panesElement() : null;
        if (!panes) return null;
        if (host && host.parentNode === panes) return host;
        if (!host) {
            host = document.createElement("div");
            host.className = "editor-file-monaco";
            host.setAttribute("data-editor-monaco", "1");
        }
        panes.appendChild(host);
        host.hidden = true;
        if (typeof window.ResizeObserver === "function" && !resizeObserver) {
            try {
                resizeObserver = new window.ResizeObserver(layout);
                resizeObserver.observe(panes);
            } catch (err) { report(err, "resize observer"); resizeObserver = null; }
        }
        return host;
    }
    function rememberCaret(buffer, selection) {
        if (!buffer || !buffer.model) return;
        var range = selection;
        if (!range && editor && editor.getSelection) range = editor.getSelection();
        if (range && range.getStartPosition && range.getEndPosition) {
            buffer.caret = normalizeSelection(buffer, {
                start: buffer.model.getOffsetAt(range.getStartPosition()),
                end: buffer.model.getOffsetAt(range.getEndPosition())
            });
        }
    }
    function isActive(buffer) {
        return activeBuffer === buffer && !!editor && !!buffer.model &&
            editor.getModel() === buffer.model;
    }
    function bindCommands(instance) {
        if (!monacoApi.KeyMod || !monacoApi.KeyCode) return;
        var current = changes();
        var mod = monacoApi.KeyMod;
        var key = monacoApi.KeyCode;
        function register(combo, handler) {
            if (combo == null) return;
            try { instance.addCommand(combo, handler); } catch (err) { report(err, "command"); }
        }
        if (key.KeyS) register(mod.CtrlCmd | key.KeyS, function () {
            if (activeBuffer && current && typeof current.saveBuffer === "function") current.saveBuffer(activeBuffer, false);
        });
        if (key.ArrowDown) register(mod.Alt | key.ArrowDown, function () {
            if (current && typeof current.stepChange === "function") current.stepChange(1);
        });
        if (key.ArrowUp) register(mod.Alt | key.ArrowUp, function () {
            if (current && typeof current.stepChange === "function") current.stepChange(-1);
        });
        if (key.KeyC) register(mod.Alt | mod.Shift | key.KeyC, function () {
            if (current && typeof current.toggleCompare === "function") current.toggleCompare();
        });
    }
    function bindEditor(instance) {
        instance.onDidChangeModelContent(function () {
            if (syncing) return;
            var buffer = activeBuffer;
            if (!buffer || !buffer.model || instance.getModel() !== buffer.model) return;
            var current = changes();
            if (current && typeof current.applyBufferValue === "function") {
                current.applyBufferValue(buffer, instance.getValue(), { source: "surface" });
            }
        });
        instance.onDidChangeCursorSelection(function (event) {
            if (syncing || !activeBuffer || !instance.getModel() || instance.getModel() !== activeBuffer.model) return;
            rememberCaret(activeBuffer, event && event.selection);
            var current = changes();
            if (current && typeof current.updatePosition === "function") current.updatePosition(activeBuffer);
        });
        instance.onDidScrollChange(function () {
            if (syncing || !activeBuffer || !instance.getModel() || instance.getModel() !== activeBuffer.model) return;
            if (instance.getScrollTop) activeBuffer.scroll = instance.getScrollTop();
            var current = changes();
            if (current && typeof current.rememberPosition === "function") current.rememberPosition(activeBuffer);
        });
        bindCommands(instance);
    }
    function createEditor() {
        if (editor) return editor;
        if (!monacoApi || !monacoApi.editor || !ensureHost()) return null;
        try {
            editor = monacoApi.editor.create(host, {
                value: "", language: "plaintext", theme: "vs-dark", automaticLayout: true,
                minimap: { enabled: false }, fontSize: 13, scrollBeyondLastLine: false,
                fontFamily: "'JetBrains Mono','Fira Code','Cascadia Code','DejaVu Sans Mono','Ubuntu Mono',monospace"
            });
        } catch (err) {
            report(err, "create");
            editor = null;
            return null;
        }
        bindEditor(editor);
        return editor;
    }
    function createAdapter(buffer) {
        function applyModelSelection(caret) {
            if (!isActive(buffer)) return;
            var start = buffer.model.getPositionAt(caret.start);
            var end = buffer.model.getPositionAt(caret.end);
            syncing = true;
            try {
                if (typeof monacoApi.Selection === "function" && editor.setSelection) {
                    editor.setSelection(new monacoApi.Selection(start.lineNumber, start.column, end.lineNumber, end.column));
                } else if (editor.setPosition) {
                    editor.setPosition(start);
                }
            } catch (err) {
                report(err, "selection");
            } finally {
                syncing = false;
            }
        }
        var adapter = {
            isActive: function () { return isActive(buffer); },
            getSelection: function () {
                if (isActive(buffer) && editor.getSelection) {
                    var selection = editor.getSelection();
                    if (selection && selection.getStartPosition && selection.getEndPosition) {
                        return normalizeSelection(buffer, {
                            start: buffer.model.getOffsetAt(selection.getStartPosition()),
                            end: buffer.model.getOffsetAt(selection.getEndPosition())
                        });
                    }
                }
                return normalizeSelection(buffer, buffer.caret);
            },
            setSelection: function (start, end, focus) {
                var caret = normalizeSelection(buffer, { start: start, end: end });
                buffer.caret = caret;
                if (focus) adapter.focus();
                applyModelSelection(caret);
            },
            getScrollTop: function () {
                if (isActive(buffer) && editor.getScrollTop) return editor.getScrollTop();
                return typeof buffer.scroll === "number" ? buffer.scroll : 0;
            },
            setScrollTop: function (top) {
                buffer.scroll = Math.max(0, Number(top) || 0);
                if (!isActive(buffer)) return;
                var height = editor.getLayoutInfo ? editor.getLayoutInfo().height : 0;
                var content = editor.getScrollHeight ? editor.getScrollHeight() : 0;
                syncing = true;
                try {
                    if (editor.setScrollTop) editor.setScrollTop(Math.min(buffer.scroll, Math.max(0, content - height)));
                } catch (err) {
                    report(err, "scroll");
                } finally {
                    syncing = false;
                }
                if (editor.getScrollTop) buffer.scroll = editor.getScrollTop();
            },
            setValue: function (value) {
                if (!buffer.model) return;
                var text = String(value == null ? "" : value);
                if (buffer.model.getValue() === text) return;
                syncing = true;
                try { buffer.model.setValue(text); } catch (err) { report(err, "set value"); } finally { syncing = false; }
            },
            focus: function () { if (isActive(buffer) && editor.focus) editor.focus(); },
            isFocused: function () {
                if (!isActive(buffer)) return false;
                return editor.hasTextFocus ? !!editor.hasTextFocus() : document.activeElement === host;
            },
            undo: function () { if (isActive(buffer) && editor.trigger) editor.trigger("toolbar", "undo", null); },
            redo: function () { if (isActive(buffer) && editor.trigger) editor.trigger("toolbar", "redo", null); },
            gotoLine: function (line) {
                if (!isActive(buffer) || !buffer.model) return;
                var count = buffer.model.getLineCount ? buffer.model.getLineCount() : 1;
                var target = parseInt(line, 10);
                if (!isFinite(target) || target < 1) target = 1;
                if (target > count) target = count;
                var offset = buffer.model.getOffsetAt({ lineNumber: target, column: 1 });
                adapter.setSelection(offset, offset, true);
                if (editor.revealLineInCenter) editor.revealLineInCenter(target);
                else if (editor.revealLine) editor.revealLine(target);
                if (editor.getScrollTop) buffer.scroll = editor.getScrollTop();
            },
            layout: layout,
            dispose: function () {
                if (isActive(buffer) && editor.setModel) {
                    try { editor.setModel(null); } catch (err) { report(err, "detach model"); }
                }
                if (buffer.model) {
                    try { buffer.model.dispose(); } catch (err) { report(err, "dispose model"); }
                    buffer.model = null;
                }
                buffer.enhanced = null;
                if (activeBuffer === buffer) {
                    activeBuffer = null;
                    hideHost();
                }
            }
        };
        return adapter;
    }
    function attachBuffer(buffer) {
        if (!buffer || !editor || !monacoApi || unavailable || buffer.enhanced) return false;
        if (!buffer.model) {
            try {
                buffer.model = monacoApi.editor.createModel(
                    String(buffer.value == null ? "" : buffer.value), languageFor(buffer.path));
            } catch (err) {
                report(err, "create model");
                buffer.model = null;
                return false;
            }
            if (!buffer.model) return false;
            buffer.model.onDidChangeContent(function () {
                if (syncing || !buffer.model) return;
                var current = changes();
                if (current && typeof current.applyBufferValue === "function") {
                    current.applyBufferValue(buffer, buffer.model.getValue(), { source: "surface" });
                }
            });
        }
        var textarea = buffer.textarea;
        if (!buffer.caret && textarea) {
            buffer.caret = normalizeSelection(buffer, { start: textarea.selectionStart || 0, end: textarea.selectionEnd || 0 });
        }
        if (typeof buffer.scroll !== "number" && textarea) buffer.scroll = textarea.scrollTop || 0;
        if (textarea) {
            if (textarea.value !== buffer.value) textarea.value = buffer.value;
            textarea.hidden = true;
            textarea.setAttribute("tabindex", "-1");
            textarea.setAttribute("aria-hidden", "true");
        }
        buffer.enhanced = createAdapter(buffer);
        return true;
    }
    function activateBuffer(buffer) {
        if (!buffer) { hideHost(); return; }
        if (!editor) return;
        if (!buffer.enhanced) attachBuffer(buffer);
        if (!buffer.enhanced) {
            if (activeBuffer && activeBuffer !== buffer && editor.getSelection) rememberCaret(activeBuffer, editor.getSelection());
            activeBuffer = buffer;
            hideHost();
            return;
        }
        if (activeBuffer && activeBuffer !== buffer && editor) {
            if (editor.getSelection) rememberCaret(activeBuffer, editor.getSelection());
            if (editor.getScrollTop) activeBuffer.scroll = editor.getScrollTop();
        }
        activeBuffer = buffer;
        ensureHost();
        host.hidden = false;
        syncing = true;
        try { if (editor.getModel() !== buffer.model) editor.setModel(buffer.model); }
        catch (err) { report(err, "set model"); }
        finally { syncing = false; }
        var caret = normalizeSelection(buffer, buffer.caret);
        buffer.caret = caret;
        buffer.enhanced.setSelection(caret.start, caret.end, false);
        buffer.enhanced.setScrollTop(typeof buffer.scroll === "number" ? buffer.scroll : 0);
        layout();
    }
    function bufferCreated(buffer) { if (editor && projectMode()) attachBuffer(buffer); }
    function closeBuffer(buffer) {
        if (!buffer) return;
        if (buffer.enhanced && typeof buffer.enhanced.dispose === "function") {
            buffer.enhanced.dispose();
            return;
        }
        if (buffer.model) {
            try { buffer.model.dispose(); } catch (err) { report(err, "dispose model"); }
            buffer.model = null;
        }
    }
    function showFallback() {
        if (editor) return;
        var current = changes();
        if (!current || !current.buffers) return;
        Object.keys(current.buffers).forEach(function (path) {
            var buffer = current.buffers[path];
            if (!buffer || !buffer.textarea || buffer.enhanced) return;
            buffer.textarea.hidden = false;
            buffer.textarea.removeAttribute("tabindex");
            buffer.textarea.removeAttribute("aria-hidden");
        });
    }
    function markUnavailable() {
        unavailable = true;
        monacoApi = null;
        if (editor) {
            try { editor.setModel(null); } catch (err) { report(err, "detach model"); }
            try { editor.dispose(); } catch (err) { report(err, "dispose editor"); }
            editor = null;
        }
        hideHost();
        activeBuffer = null;
        var current = changes();
        if (!current || !current.buffers) return;
        Object.keys(current.buffers).forEach(function (path) {
            var buffer = current.buffers[path];
            if (!buffer) return;
            if (buffer.model) {
                try { buffer.model.dispose(); } catch (err) { report(err, "dispose model"); }
                buffer.model = null;
            }
            buffer.enhanced = null;
            if (!buffer.textarea) return;
            if (buffer.textarea.value !== buffer.value) buffer.textarea.value = buffer.value;
            buffer.textarea.hidden = false;
            buffer.textarea.removeAttribute("tabindex");
            buffer.textarea.removeAttribute("aria-hidden");
        });
    }
    function bindToolbar() {
        var current = changes();
        if (!current) return;
        var root = typeof current.rootElement === "function" ? current.rootElement() : null;
        if (root && boundRoots.indexOf(root) === -1) {
            boundRoots.push(root);
            var undo = root.querySelector("#editor-undo");
            var redo = root.querySelector("#editor-redo");
            function activeForToolbar() {
                if (!current.buffers || typeof current.activePath !== "function") return null;
                return current.buffers[current.activePath()] || null;
            }
            function legacyHistory(isRedo) {
                var instance = window.monacoEditorInstance;
                if (instance && instance.trigger) {
                    instance.trigger("toolbar", isRedo ? "redo" : "undo", null);
                    return;
                }
                var textarea = root.querySelector("#text-editor");
                if (!textarea) return;
                textarea.focus();
                if (typeof document.execCommand === "function") {
                    try { document.execCommand(isRedo ? "redo" : "undo"); } catch (err) { report(err, "legacy history"); }
                }
            }
            function runHistory(isRedo) {
                var buffer = activeForToolbar();
                if (!buffer) { legacyHistory(isRedo); return; }
                var method = isRedo ? current.redoBuffer : current.undoBuffer;
                if (typeof method === "function") method(buffer);
                if (typeof current.focusBuffer === "function") current.focusBuffer(buffer);
            }
            if (undo) undo.addEventListener("click", function (event) { event.preventDefault(); runHistory(false); });
            if (redo) redo.addEventListener("click", function (event) { event.preventDefault(); runHistory(true); });
        }
        if (!listenersBound) {
            listenersBound = true;
            window.addEventListener("resize", layout);
            window.addEventListener("gb:themechange", function () {
                if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(layout);
                else window.setTimeout(layout, 0);
            });
        }
    }
    function refreshBuffers() {
        if (!editor || !projectMode()) return;
        var current = changes();
        var buffers = current && current.buffers ? current.buffers : {};
        Object.keys(buffers).forEach(function (path) { attachBuffer(buffers[path]); });
        var active = current && typeof current.activePath === "function" ? buffers[current.activePath()] : null;
        if (active) activateBuffer(active);
    }
    function enhance(monaco) {
        if (!projectMode()) return false;
        if (!monaco || !monaco.editor) { unavailable = true; return false; }
        if (editor) return true;
        if (unavailable) return false;
        monacoApi = monaco;
        if (!ensureHost()) { unavailable = true; return false; }
        if (!createEditor()) { monacoApi = null; unavailable = true; hideHost(); return false; }
        refreshBuffers();
        bindToolbar();
        return true;
    }
    function onBoot() {
        bindToolbar();
        if (!projectMode()) return;
        if (!editor && !unavailable && window.monaco) enhance(window.monaco);
        refreshBuffers();
    }
    window.GBEditorSurface = {
        handlesProjectEditor: projectMode,
        enhance: enhance,
        bufferCreated: bufferCreated,
        activate: activateBuffer,
        closeBuffer: closeBuffer,
        onBoot: onBoot,
        showFallback: showFallback,
        markUnavailable: markUnavailable,
        layout: layout,
        isReady: function () { return !!editor; }
    };
})(window, document);
