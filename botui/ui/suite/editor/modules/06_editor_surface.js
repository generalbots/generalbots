"use strict";
/* #4463 / #4505 — one authoritative editor surface per open file buffer and per
 * mounted Editor window. The local engine stays a shared dependency; each window
 * owns its view, models, observers and listeners, all disposed on close. */
(function (window, document) {
    if (window.GBEditorSurface) return;
    var RT = window.GBEditorRuntime || null;
    var surfaces = [];
    var adapter = window.GBEditorBufferAdapter;
    if (!adapter) return;
    var normalizeSelection = adapter.normalizeSelection;
    var isActive = adapter.isActive;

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
            scope: scope, engineApi: null, editor: null, host: null, activeBuffer: null,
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
            surface.host.className = "editor-file-surface";
            surface.host.setAttribute("data-editor-surface", "1");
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
    function bindCommands(surface, instance) {
        function register(binding, handler) {
            try {
                var disposable = instance.addCommand(binding, handler);
                if (disposable && typeof disposable.dispose === "function") {
                    surface.editorDisposables.push(disposable);
                }
            } catch (err) { report(err, "command"); }
        }
        register("CtrlCmd+S", function () {
            var current = changes();
            if (surface.activeBuffer && current && typeof current.saveBuffer === "function") {
                current.saveBuffer(surface.activeBuffer, false);
            }
        });
        register("Alt+ArrowDown", function () {
            var current = changes();
            if (current && typeof current.stepChange === "function") current.stepChange(1);
        });
        register("Alt+ArrowUp", function () {
            var current = changes();
            if (current && typeof current.stepChange === "function") current.stepChange(-1);
        });
        register("Alt+Shift+C", function () {
            var current = changes();
            if (current && typeof current.toggleCompare === "function") current.toggleCompare();
        });
    }
    function bindEditor(surface, instance) {
        surface.editorDisposables.push(instance.onDidChangeContent(function () {
            if (surface.syncing) return;
            var buffer = surface.activeBuffer;
            if (!buffer || !buffer.model || instance.getModel() !== buffer.model) return;
            if (buffer.owner && typeof buffer.owner.applyBufferValue === "function") {
                buffer.owner.applyBufferValue(buffer, instance.getValue(), { source: "surface" });
            }
        }));
        surface.editorDisposables.push(instance.onDidChangeSelection(function (event) {
            if (surface.syncing || !surface.activeBuffer || !instance.getModel() ||
                instance.getModel() !== surface.activeBuffer.model) return;
            rememberCaret(surface, surface.activeBuffer, event && event.selection);
            var owner = surface.activeBuffer.owner;
            if (owner && typeof owner.updatePosition === "function") owner.updatePosition(surface.activeBuffer);
        }));
        surface.editorDisposables.push(instance.onDidScroll(function () {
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
        if (!surface.engineApi || !surface.engineApi.editor || !ensureHost(surface)) return null;
        var wasHidden = surface.host.hidden;
        surface.host.hidden = false;
        try {
            surface.editor = surface.engineApi.editor.create(surface.host, {
                value: "", language: "plaintext", theme: "default", automaticLayout: true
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
    function attachBuffer(surface, buffer) {
        if (!buffer || !surface.editor || !surface.engineApi || surface.unavailable || buffer.enhanced) return false;
        if (!buffer.model) {
            try {
                buffer.model = surface.engineApi.editor.createModel(
                    String(buffer.value == null ? "" : buffer.value), surface.engineApi.languageForPath(buffer.path));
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
        buffer.enhanced = adapter.createAdapter(surface, buffer, report, layout, hideHost);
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
        surface.engineApi = null;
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
    function enhance(engine, scopeArg) {
        var scope = scopeOf(scopeArg);
        if (!scope || !projectModeFor(scope)) return false;
        var surface = ensureSurface(scope);
        if (!engine || !engine.editor) { surface.unavailable = true; return false; }
        if (surface.editor) return true;
        if (surface.unavailable) return false;
        surface.engineApi = engine;
        if (!ensureHost(surface)) { surface.unavailable = true; return false; }
        if (!createEditor(surface)) {
            surface.engineApi = null;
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
        if (!surface.editor && !surface.unavailable && window.GBEditorEngine) enhance(window.GBEditorEngine, scope);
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
