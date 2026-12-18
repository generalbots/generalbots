"use strict";
/* #4463 / #4505 — one authoritative editor surface per open file buffer and per
 * mounted Editor window. Monaco stays a shared dependency; each window owns its
 * view, models, observers and listeners, all disposed when that window closes. */
(function (window, document) {
    if (window.GBEditorSurface) return;
    var RT = window.GBEditorRuntime || null;
    var surfaces = [];

    function report(err, where) {
        if (window.gbLogError) window.gbLogError(err, where);
        else if (window.console && console.warn) console.warn("editor surface", where, err);
    }
    function changes() { return window.GBEditorChanges || null; }
    function scopeOf(arg) {
        if (RT) return RT.resolveRoot(arg);
        var node = arg && arg.nodeType ? arg : (arg && arg.scope ? arg.scope : null);
        if (node && node.closest) {
            return node.closest('[id^="window-body-"]') || node.closest(".editor-container") || node;
        }
        return null;
    }
    function instanceFor(scope) {
        var E = changes();
        if (!E || typeof E.instanceFor !== "function") return null;
        return E.instanceFor(scope);
    }
    function projectModeFor(scope) {
        var E = changes();
        if (!E) return false;
        var instance = instanceFor(scope);
        if (instance && typeof instance.usesFileBuffers === "function") return !!instance.usesFileBuffers();
        if (!scope && typeof E.usesFileBuffers === "function") return !!E.usesFileBuffers();
        return false;
    }
    function findSurface(scope) {
        if (!scope) return null;
        for (var i = 0; i < surfaces.length; i += 1) {
            if (surfaces[i].scope === scope) return surfaces[i];
        }
        return null;
    }
    function surfaceForBuffer(buffer) {
        if (!buffer) return null;
        return findSurface(buffer.scope) || findSurface(scopeOf(buffer.root || buffer.textarea));
    }
    function addListener(surface, target, type, handler, options) {
        if (!target || typeof target.addEventListener !== "function") return;
        target.addEventListener(type, handler, options);
        surface.cleanups.push(function () {
            if (typeof target.removeEventListener === "function") {
                target.removeEventListener(type, handler, options);
            }
        });
    }
    function createSurface(scope) {
        var surface = {
            scope: scope, monacoApi: null, editor: null, host: null, activeBuffer: null,
            syncing: false, unavailable: false, disposed: false, resizeObserver: null,
            boundRoots: [], cleanups: [], editorDisposables: []
        };
        surfaces.push(surface);
        if (RT) RT.onCleanup(scope, function () { disposeSurface(surface); });
        return surface;
    }
    function ensureSurface(scope) {
        return findSurface(scope) || createSurface(scope);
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
    function layout(surface) {
        if (!surface || !surface.editor || !surface.host || surface.host.hidden ||
            typeof surface.editor.layout !== "function") return;
        try { surface.editor.layout(); } catch (err) { report(err, "layout"); }
    }
    function hideHost(surface) { if (surface.host) surface.host.hidden = true; }
    function ensureHost(surface) {
        var instance = instanceFor(surface.scope);
        var panes = instance && typeof instance.panesElement === "function" ? instance.panesElement() : null;
        if (!panes) return null;
        if (surface.host && surface.host.parentNode === panes) return surface.host;
        if (!surface.host) {
            surface.host = document.createElement("div");
            surface.host.className = "editor-file-monaco";
            surface.host.setAttribute("data-editor-monaco", "1");
        }
        panes.appendChild(surface.host);
        surface.host.hidden = true;
        if (typeof window.ResizeObserver === "function" && !surface.resizeObserver) {
            try {
                surface.resizeObserver = new window.ResizeObserver(function () { layout(surface); });
                surface.resizeObserver.observe(panes);
            } catch (err) {
                report(err, "resize observer");
                surface.resizeObserver = null;
            }
        }
        return surface.host;
    }
    function rememberCaret(surface, buffer, selection) {
        if (!buffer || !buffer.model) return;
        var range = selection;
        if (!range && surface.editor && surface.editor.getSelection) range = surface.editor.getSelection();
        if (range && range.getStartPosition && range.getEndPosition) {
            buffer.caret = normalizeSelection(buffer, {
                start: buffer.model.getOffsetAt(range.getStartPosition()),
                end: buffer.model.getOffsetAt(range.getEndPosition())
            });
        }
    }
    function isActive(surface, buffer) {
        return surface.activeBuffer === buffer && !!surface.editor && !!buffer.model &&
            surface.editor.getModel() === buffer.model;
    }
    function bindCommands(surface, instance) {
        var monacoApi = surface.monacoApi;
        if (!monacoApi.KeyMod || !monacoApi.KeyCode) return;
        var mod = monacoApi.KeyMod;
        var key = monacoApi.KeyCode;
        function register(combo, handler) {
            if (combo == null) return;
            try {
                var disposable = instance.addCommand(combo, handler);
                if (disposable && typeof disposable.dispose === "function") {
                    surface.editorDisposables.push(disposable);
                }
            } catch (err) { report(err, "command"); }
        }
        if (key.KeyS) register(mod.CtrlCmd | key.KeyS, function () {
            var current = changes();
            if (surface.activeBuffer && current && typeof current.saveBuffer === "function") {
                current.saveBuffer(surface.activeBuffer, false);
            }
        });
        if (key.ArrowDown) register(mod.Alt | key.ArrowDown, function () {
            var current = changes();
            if (current && typeof current.stepChange === "function") current.stepChange(1);
        });
        if (key.ArrowUp) register(mod.Alt | key.ArrowUp, function () {
            var current = changes();
            if (current && typeof current.stepChange === "function") current.stepChange(-1);
        });
        if (key.KeyC) register(mod.Alt | mod.Shift | key.KeyC, function () {
            var current = changes();
            if (current && typeof current.toggleCompare === "function") current.toggleCompare();
        });
    }
    function bindEditor(surface, instance) {
        surface.editorDisposables.push(instance.onDidChangeModelContent(function () {
            if (surface.syncing) return;
            var buffer = surface.activeBuffer;
            if (!buffer || !buffer.model || instance.getModel() !== buffer.model) return;
            if (buffer.owner && typeof buffer.owner.applyBufferValue === "function") {
                buffer.owner.applyBufferValue(buffer, instance.getValue(), { source: "surface" });
            }
        }));
        surface.editorDisposables.push(instance.onDidChangeCursorSelection(function (event) {
            if (surface.syncing || !surface.activeBuffer || !instance.getModel() ||
                instance.getModel() !== surface.activeBuffer.model) return;
            rememberCaret(surface, surface.activeBuffer, event && event.selection);
            var owner = surface.activeBuffer.owner;
            if (owner && typeof owner.updatePosition === "function") owner.updatePosition(surface.activeBuffer);
        }));
        surface.editorDisposables.push(instance.onDidScrollChange(function () {
            if (surface.syncing || !surface.activeBuffer || !instance.getModel() ||
                instance.getModel() !== surface.activeBuffer.model) return;
            if (instance.getScrollTop) surface.activeBuffer.scroll = instance.getScrollTop();
            var owner = surface.activeBuffer.owner;
            if (owner && typeof owner.rememberPosition === "function") owner.rememberPosition(surface.activeBuffer);
        }));
        bindCommands(surface, instance);
    }
    function createEditor(surface) {
        if (surface.editor) return surface.editor;
        if (!surface.monacoApi || !surface.monacoApi.editor || !ensureHost(surface)) return null;
        var wasHidden = surface.host.hidden;
        surface.host.hidden = false;
        try {
            surface.editor = surface.monacoApi.editor.create(surface.host, {
                value: "", language: "plaintext", theme: "vs-dark", automaticLayout: true,
                minimap: { enabled: false }, fontSize: 13, scrollBeyondLastLine: false,
                fontFamily: "'JetBrains Mono','Fira Code','Cascadia Code','DejaVu Sans Mono','Ubuntu Mono',monospace"
            });
            if (typeof surface.editor.layout === "function") surface.editor.layout();
        } catch (err) {
            report(err, "create");
            surface.editor = null;
            return null;
        } finally {
            surface.host.hidden = wasHidden;
        }
        bindEditor(surface, surface.editor);
        return surface.editor;
    }
    function createAdapter(surface, buffer) {
        function applyModelSelection(caret) {
            if (!isActive(surface, buffer)) return;
            var start = buffer.model.getPositionAt(caret.start);
            var end = buffer.model.getPositionAt(caret.end);
            surface.syncing = true;
            try {
                if (typeof surface.monacoApi.Selection === "function" && surface.editor.setSelection) {
                    surface.editor.setSelection(new surface.monacoApi.Selection(start.lineNumber, start.column, end.lineNumber, end.column));
                } else if (surface.editor.setPosition) {
                    surface.editor.setPosition(start);
                }
            } catch (err) { report(err, "selection"); } finally { surface.syncing = false; }
        }
        var adapter = {
            isActive: function () { return isActive(surface, buffer); },
            getSelection: function () {
                if (isActive(surface, buffer) && surface.editor.getSelection) {
                    var selection = surface.editor.getSelection();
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
                if (isActive(surface, buffer) && surface.editor.getScrollTop) return surface.editor.getScrollTop();
                return typeof buffer.scroll === "number" ? buffer.scroll : 0;
            },
            setScrollTop: function (top) {
                buffer.scroll = Math.max(0, Number(top) || 0);
                if (!isActive(surface, buffer)) return;
                var height = surface.editor.getLayoutInfo ? surface.editor.getLayoutInfo().height : 0;
                var content = surface.editor.getScrollHeight ? surface.editor.getScrollHeight() : 0;
                surface.syncing = true;
                try {
                    if (surface.editor.setScrollTop) surface.editor.setScrollTop(Math.min(buffer.scroll, Math.max(0, content - height)));
                } catch (err) { report(err, "scroll"); } finally { surface.syncing = false; }
                if (surface.editor.getScrollTop) buffer.scroll = surface.editor.getScrollTop();
            },
            setValue: function (value) {
                if (!buffer.model) return;
                var text = String(value == null ? "" : value);
                if (buffer.model.getValue() === text) return;
                surface.syncing = true;
                try { buffer.model.setValue(text); } catch (err) { report(err, "set value"); }
                finally { surface.syncing = false; }
            },
            focus: function () { if (isActive(surface, buffer) && surface.editor.focus) surface.editor.focus(); },
            isFocused: function () {
                if (!isActive(surface, buffer)) return false;
                return surface.editor.hasTextFocus ? !!surface.editor.hasTextFocus() : document.activeElement === surface.host;
            },
            undo: function () { if (isActive(surface, buffer) && surface.editor.trigger) surface.editor.trigger("toolbar", "undo", null); },
            redo: function () { if (isActive(surface, buffer) && surface.editor.trigger) surface.editor.trigger("toolbar", "redo", null); },
            gotoLine: function (line) {
                if (!isActive(surface, buffer) || !buffer.model) return;
                var count = buffer.model.getLineCount ? buffer.model.getLineCount() : 1;
                var target = parseInt(line, 10);
                if (!isFinite(target) || target < 1) target = 1;
                if (target > count) target = count;
                var offset = buffer.model.getOffsetAt({ lineNumber: target, column: 1 });
                var caret = normalizeSelection(buffer, { start: offset, end: offset });
                buffer.caret = caret;
                applyModelSelection(caret);
                if (surface.editor.revealLineInCenter) surface.editor.revealLineInCenter(target);
                else if (surface.editor.revealLine) surface.editor.revealLine(target);
                if (surface.editor.getScrollTop) buffer.scroll = surface.editor.getScrollTop();
            },
            layout: function () { layout(surface); },
            dispose: function () {
                if (isActive(surface, buffer) && surface.editor && surface.editor.setModel) {
                    try { surface.editor.setModel(null); } catch (err) { report(err, "detach model"); }
                }
                if (buffer.modelDisposable && typeof buffer.modelDisposable.dispose === "function") {
                    try { buffer.modelDisposable.dispose(); } catch (err) { report(err, "dispose model listener"); }
                    buffer.modelDisposable = null;
                }
                if (buffer.model) {
                    try { buffer.model.dispose(); } catch (err) { report(err, "dispose model"); }
                    buffer.model = null;
                }
                buffer.enhanced = null;
                if (surface.activeBuffer === buffer) {
                    surface.activeBuffer = null;
                    hideHost(surface);
                }
            }
        };
        return adapter;
    }
    function attachBuffer(surface, buffer) {
        if (!buffer || !surface.editor || !surface.monacoApi || surface.unavailable || buffer.enhanced) return false;
        if (!buffer.model) {
            try {
                buffer.model = surface.monacoApi.editor.createModel(
                    String(buffer.value == null ? "" : buffer.value), languageFor(buffer.path));
            } catch (err) {
                report(err, "create model");
                buffer.model = null;
                return false;
            }
            if (!buffer.model) return false;
            buffer.modelDisposable = buffer.model.onDidChangeContent(function () {
                if (surface.syncing || !buffer.model) return;
                if (buffer.owner && typeof buffer.owner.applyBufferValue === "function") {
                    buffer.owner.applyBufferValue(buffer, buffer.model.getValue(), { source: "surface" });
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
        buffer.enhanced = createAdapter(surface, buffer);
        return true;
    }
    function activateBuffer(surface, buffer) {
        if (!buffer) { hideHost(surface); return; }
        if (!surface.editor) return;
        if (!buffer.enhanced) attachBuffer(surface, buffer);
        if (!buffer.enhanced) {
            if (surface.activeBuffer && surface.activeBuffer !== buffer && surface.editor.getSelection) {
                rememberCaret(surface, surface.activeBuffer, surface.editor.getSelection());
            }
            surface.activeBuffer = buffer;
            hideHost(surface);
            return;
        }
        if (surface.activeBuffer && surface.activeBuffer !== buffer && surface.editor) {
            if (surface.editor.getSelection) rememberCaret(surface, surface.activeBuffer, surface.editor.getSelection());
            if (surface.editor.getScrollTop) surface.activeBuffer.scroll = surface.editor.getScrollTop();
        }
        surface.activeBuffer = buffer;
        ensureHost(surface);
        surface.host.hidden = false;
        surface.syncing = true;
        try {
            if (surface.editor.getModel() !== buffer.model) surface.editor.setModel(buffer.model);
        } catch (err) { report(err, "set model"); } finally { surface.syncing = false; }
        var caret = normalizeSelection(buffer, buffer.caret);
        buffer.caret = caret;
        buffer.enhanced.setSelection(caret.start, caret.end, false);
        buffer.enhanced.setScrollTop(typeof buffer.scroll === "number" ? buffer.scroll : 0);
        layout(surface);
        if (typeof window.requestAnimationFrame === "function") {
            window.requestAnimationFrame(function () { layout(surface); });
        }
    }
    function closeBuffer(buffer) {
        if (!buffer) return;
        var surface = surfaceForBuffer(buffer);
        if (buffer.enhanced && typeof buffer.enhanced.dispose === "function") {
            buffer.enhanced.dispose();
            return;
        }
        if (buffer.modelDisposable && typeof buffer.modelDisposable.dispose === "function") {
            try { buffer.modelDisposable.dispose(); } catch (err) { report(err, "dispose model listener"); }
            buffer.modelDisposable = null;
        }
        if (buffer.model) {
            try { buffer.model.dispose(); } catch (err) { report(err, "dispose model"); }
            buffer.model = null;
        }
        if (surface && surface.activeBuffer === buffer) {
            surface.activeBuffer = null;
            hideHost(surface);
        }
    }
    function showFallback(scopeArg) {
        var scope = scopeArg ? scopeOf(scopeArg) : (RT ? RT.activeRoot() : null);
        var surface = findSurface(scope);
        if (surface && surface.editor) return;
        var instance = instanceFor(scope);
        var buffers = instance && instance.buffers ? instance.buffers : (changes() && changes().buffers);
        if (!buffers) return;
        Object.keys(buffers).forEach(function (path) {
            var buffer = buffers[path];
            if (!buffer || !buffer.textarea || buffer.enhanced) return;
            buffer.textarea.hidden = false;
            buffer.textarea.removeAttribute("tabindex");
            buffer.textarea.removeAttribute("aria-hidden");
        });
    }
    function markUnavailable(scopeArg) {
        var scope = scopeArg ? scopeOf(scopeArg) : (RT ? RT.activeRoot() : null);
        var surface = findSurface(scope);
        if (!surface) return;
        surface.unavailable = true;
        surface.monacoApi = null;
        if (surface.editor) {
            try { surface.editor.setModel(null); } catch (err) { report(err, "detach model"); }
            try { surface.editor.dispose(); } catch (err) { report(err, "dispose editor"); }
            surface.editor = null;
        }
        hideHost(surface);
        surface.activeBuffer = null;
        var instance = instanceFor(scope);
        var buffers = instance && instance.buffers ? instance.buffers : {};
        Object.keys(buffers).forEach(function (path) {
            var buffer = buffers[path];
            if (!buffer) return;
            if (buffer.modelDisposable && typeof buffer.modelDisposable.dispose === "function") {
                try { buffer.modelDisposable.dispose(); } catch (err) { report(err, "dispose model listener"); }
                buffer.modelDisposable = null;
            }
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
    function bindToolbar(surface) {
        var instance = instanceFor(surface.scope);
        if (!instance) return;
        var root = typeof instance.rootElement === "function" ? instance.rootElement() : null;
        if (root && surface.boundRoots.indexOf(root) === -1) {
            surface.boundRoots.push(root);
            var undo = root.querySelector("#editor-undo");
            var redo = root.querySelector("#editor-redo");
            function runHistory(isRedo) {
                var buffer = surface.activeBuffer;
                if (!buffer) return;
                var method = isRedo ? instance.redoBuffer : instance.undoBuffer;
                if (typeof method === "function") method(buffer);
                if (typeof instance.focusBuffer === "function") instance.focusBuffer(buffer);
            }
            if (undo) addListener(surface, undo, "click", function (event) { event.preventDefault(); runHistory(false); });
            if (redo) addListener(surface, redo, "click", function (event) { event.preventDefault(); runHistory(true); });
        }
        if (!surface.resizeBound) {
            surface.resizeBound = true;
            addListener(surface, window, "resize", function () { layout(surface); });
            addListener(surface, window, "gb:themechange", function () {
                if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(function () { layout(surface); });
                else window.setTimeout(function () { layout(surface); }, 0);
            });
        }
    }
    function refreshBuffers(surface) {
        if (!surface.editor || !projectModeFor(surface.scope)) return;
        var instance = instanceFor(surface.scope);
        var buffers = instance && instance.buffers ? instance.buffers : {};
        Object.keys(buffers).forEach(function (path) { attachBuffer(surface, buffers[path]); });
        var active = instance && typeof instance.activePath === "function" ? buffers[instance.activePath()] : null;
        if (active) activateBuffer(surface, active);
    }
    function enhance(monaco, scopeArg) {
        var scope = scopeOf(scopeArg);
        if (!scope || !projectModeFor(scope)) return false;
        var surface = ensureSurface(scope);
        if (!monaco || !monaco.editor) { surface.unavailable = true; return false; }
        if (surface.editor) return true;
        if (surface.unavailable) return false;
        surface.monacoApi = monaco;
        if (!ensureHost(surface)) { surface.unavailable = true; return false; }
        if (!createEditor(surface)) {
            surface.monacoApi = null;
            surface.unavailable = true;
            hideHost(surface);
            return false;
        }
        refreshBuffers(surface);
        bindToolbar(surface);
        return true;
    }
    function onBoot(scopeArg) {
        var scope = scopeOf(scopeArg);
        if (!scope) return;
        var surface = ensureSurface(scope);
        bindToolbar(surface);
        if (!projectModeFor(scope)) return;
        if (!surface.editor && !surface.unavailable && window.monaco) enhance(window.monaco, scope);
        refreshBuffers(surface);
    }
    function disposeSurface(surface) {
        if (!surface || surface.disposed) return;
        surface.disposed = true;
        surface.cleanups.splice(0).reverse().forEach(function (fn) {
            try { fn(); } catch (err) { report(err, "cleanup"); }
        });
        if (surface.resizeObserver) {
            try { surface.resizeObserver.disconnect(); } catch (err) { report(err, "resize disconnect"); }
            surface.resizeObserver = null;
        }
        surface.editorDisposables.splice(0).forEach(function (disposable) {
            try { if (disposable && disposable.dispose) disposable.dispose(); } catch (err) { report(err, "dispose editor listener"); }
        });
        if (surface.editor) {
            try { surface.editor.setModel(null); } catch (err) { report(err, "detach model"); }
            try { surface.editor.dispose(); } catch (err) { report(err, "dispose editor"); }
            surface.editor = null;
        }
        if (surface.host && surface.host.remove) surface.host.remove();
        surface.host = null;
        surface.activeBuffer = null;
        surfaces = surfaces.filter(function (item) { return item !== surface; });
    }

    window.GBEditorSurface = {
        handlesProjectEditor: function (rootArg) { return projectModeFor(scopeOf(rootArg)); },
        enhance: enhance,
        bufferCreated: function (buffer) {
            if (!buffer) return;
            var surface = surfaceForBuffer(buffer);
            if (surface && surface.editor && projectModeFor(surface.scope)) attachBuffer(surface, buffer);
        },
        activate: function (buffer) {
            var surface = surfaceForBuffer(buffer);
            if (surface) activateBuffer(surface, buffer);
        },
        closeBuffer: closeBuffer,
        onBoot: onBoot,
        showFallback: showFallback,
        markUnavailable: markUnavailable,
        layout: function (rootArg) {
            if (rootArg) {
                var surface = findSurface(scopeOf(rootArg));
                if (surface) layout(surface);
                return;
            }
            surfaces.forEach(layout);
        },
        dispose: function (rootArg) {
            var surface = findSurface(scopeOf(rootArg));
            if (surface) disposeSurface(surface);
        },
        isReady: function (rootArg) {
            var surface = rootArg ? findSurface(scopeOf(rootArg)) : surfaces[0];
            return !!(surface && surface.editor);
        }
    };
})(window, document);
