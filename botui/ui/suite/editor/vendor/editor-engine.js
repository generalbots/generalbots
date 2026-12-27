"use strict";
/* General Bots lightweight code editor surface (in-house, MIT).
 * Textarea-backed editing with a syntax highlight overlay, models,
 * selections, undo/redo and keyboard commands. No build step or CDN. */
(function (window, document) {
    if (window.GBEditorEngine) return;
    var H = window.GBEditorHighlight;
    var M = window.GBEditorModel;
    if (!H || !M) return;

    var CSS_ID = "gb-editor-engine-css";
    var CSS_HREF = "/suite/editor/vendor/editor-engine.css?v=1";
    var highlight = H.highlight;
    var languageForPath = H.languageForPath;
    var esc = H.escapeHtml;
    var createModel = M.createModel;
    var makeSelection = M.makeSelection;

    function ensureStylesheet() {
        if (!document.head || document.getElementById(CSS_ID)) return;
        var link = document.createElement("link");
        link.id = CSS_ID;
        link.rel = "stylesheet";
        link.href = CSS_HREF;
        document.head.appendChild(link);
    }

    function parseBinding(binding) {
        var parts = String(binding || "").split("+");
        var key = String(parts.pop() || "").toLowerCase();
        var mods = { ctrlCmd: false, shift: false, alt: false };
        parts.forEach(function (part) {
            var token = String(part).toLowerCase();
            if (token === "ctrlcmd" || token === "ctrl" || token === "cmd" || token === "meta") mods.ctrlCmd = true;
            else if (token === "shift") mods.shift = true;
            else if (token === "alt" || token === "option") mods.alt = true;
        });
        return { key: key, ctrlCmd: mods.ctrlCmd, shift: mods.shift, alt: mods.alt };
    }

    function matchesBinding(event, binding) {
        var key = String(event.key || "").toLowerCase();
        if (key === "spacebar") key = " ";
        if (key !== binding.key) return false;
        if (binding.ctrlCmd !== !!(event.ctrlKey || event.metaKey)) return false;
        if (binding.shift !== !!event.shiftKey) return false;
        if (binding.alt !== !!event.altKey) return false;
        return true;
    }

    function create(container, options) {
        options = options || {};
        ensureStylesheet();
        if (!container || typeof container.appendChild !== "function") {
            throw new Error("GBEditorEngine: editor container is required");
        }
        var root = document.createElement("div");
        root.className = "gb-editor-surface";
        root.setAttribute("data-gb-editor", "1");
        var pre = document.createElement("pre");
        pre.className = "gb-editor-highlight";
        pre.setAttribute("aria-hidden", "true");
        var code = document.createElement("code");
        pre.appendChild(code);
        var ta = document.createElement("textarea");
        ta.className = "gb-editor-input";
        ta.spellcheck = false;
        ta.setAttribute("wrap", "off");
        ta.setAttribute("autocapitalize", "off");
        ta.setAttribute("autocomplete", "off");
        ta.setAttribute("autocorrect", "off");
        ta.setAttribute("aria-label", options.ariaLabel || options.language || "");
        if (options.value != null) ta.value = String(options.value);
        root.appendChild(pre);
        root.appendChild(ta);
        container.appendChild(root);

        var model = null;
        var modelDisposable = null;
        var contentListeners = [];
        var selectionListeners = [];
        var scrollListeners = [];
        var commands = [];
        var cleanups = [];
        var disposed = false;
        var resizeObserver = null;
        var editor = {};

        function report(err, where) {
            if (window.gbLogError) window.gbLogError(err, "editor engine " + where);
            else if (window.console && console.warn) console.warn("editor engine", where, err);
        }

        function addListener(list, cb) {
            if (typeof cb !== "function") return { dispose: function () {} };
            var entry = { cb: cb, disposed: false };
            list.push(entry);
            return {
                dispose: function () {
                    if (entry.disposed) return;
                    entry.disposed = true;
                    var index = list.indexOf(entry);
                    if (index !== -1) list.splice(index, 1);
                }
            };
        }

        function emit(list, payload) {
            list.slice().forEach(function (entry) {
                if (entry.disposed) return;
                try { entry.cb(payload); } catch (err) { report(err, "listener"); }
            });
        }

        function bind(target, type, handler, capture) {
            if (!target || typeof target.addEventListener !== "function") return;
            target.addEventListener(type, handler, capture);
            cleanups.push(function () {
                if (typeof target.removeEventListener === "function") target.removeEventListener(type, handler, capture);
            });
        }

        function renderHighlight() {
            var text = model ? model.getValue() : "";
            var language = model ? model.getLanguageId() : "plaintext";
            code.innerHTML = highlight(text, language);
        }

        function syncScroll() {
            code.style.transform = "translate(" + (-(ta.scrollLeft || 0)) + "px," + (-(ta.scrollTop || 0)) + "px)";
        }

        function selectionOf() {
            var value = model ? model.getValue() : "";
            var start = Math.max(0, Math.min(parseInt(ta.selectionStart, 10) || 0, value.length));
            var end = Math.max(0, Math.min(parseInt(ta.selectionEnd, 10) || 0, value.length));
            if (end < start) { var swap = start; start = end; end = swap; }
            var startPos = model ? model.getPositionAt(start) : { lineNumber: 1, column: 1 };
            var endPos = model ? model.getPositionAt(end) : { lineNumber: 1, column: 1 };
            return makeSelection(startPos.lineNumber, startPos.column, endPos.lineNumber, endPos.column);
        }

        function emitSelection() { emit(selectionListeners, { selection: selectionOf() }); }

        function syncTextarea() {
            if (disposed) return;
            var text = model ? model.getValue() : "";
            if (ta.value !== text) ta.value = text;
            renderHighlight();
            syncScroll();
        }

        function bindModel(next) {
            if (modelDisposable) { modelDisposable.dispose(); modelDisposable = null; }
            model = next || null;
            if (model && typeof model.onDidChangeContent === "function") {
                modelDisposable = model.onDidChangeContent(function () {
                    syncTextarea();
                    emit(contentListeners, {});
                    emitSelection();
                });
            }
            syncTextarea();
            emitSelection();
        }

        function applySelection(selection) {
            if (!model) return;
            var startLine = selection && selection.startLineNumber != null ? selection.startLineNumber : 1;
            var startColumn = selection && selection.startColumn != null ? selection.startColumn : 1;
            var endLine = selection && selection.endLineNumber != null ? selection.endLineNumber : startLine;
            var endColumn = selection && selection.endColumn != null ? selection.endColumn : startColumn;
            if (selection && typeof selection.getStartPosition === "function") {
                var sp = selection.getStartPosition();
                var ep = selection.getEndPosition();
                startLine = sp.lineNumber; startColumn = sp.column;
                endLine = ep.lineNumber; endColumn = ep.column;
            }
            var start = model.getOffsetAt({ lineNumber: startLine, column: startColumn });
            var end = model.getOffsetAt({ lineNumber: endLine, column: endColumn });
            if (end < start) { var swap = start; start = end; end = swap; }
            try { ta.setSelectionRange(start, end); } catch (err) { report(err, "selection"); }
        }

        function insertText(text) {
            if (!model) return;
            var value = model.getValue();
            var start = Math.max(0, Math.min(parseInt(ta.selectionStart, 10) || 0, value.length));
            var end = Math.max(start, Math.min(parseInt(ta.selectionEnd, 10) || 0, value.length));
            var next = value.slice(0, start) + text + value.slice(end);
            ta.value = next;
            var caret = start + text.length;
            try { ta.setSelectionRange(caret, caret); } catch (err) { report(err, "caret"); }
            if (!model._applyUserValue(next)) renderHighlight();
        }

        function undo() { if (model && typeof model.undo === "function") model.undo(); }
        function redo() { if (model && typeof model.redo === "function") model.redo(); }

        function addCommand(binding, handler) {
            if (typeof handler !== "function") return { dispose: function () {} };
            var entry = { binding: parseBinding(binding), handler: handler, disposed: false };
            commands.push(entry);
            return {
                dispose: function () {
                    if (entry.disposed) return;
                    entry.disposed = true;
                    var index = commands.indexOf(entry);
                    if (index !== -1) commands.splice(index, 1);
                }
            };
        }

        function lineHeight() {
            var style = typeof window.getComputedStyle === "function" ? window.getComputedStyle(ta) : null;
            var height = style ? parseFloat(style.lineHeight) : 0;
            return height > 0 ? height : 20;
        }

        function revealLine(line, center) {
            var target = Math.max(1, parseInt(line, 10) || 1);
            var height = lineHeight();
            var top = (target - 1) * height;
            if (center) top -= Math.max(0, ((ta.clientHeight || 0) - height) / 2);
            ta.scrollTop = Math.max(0, top);
            syncScroll();
            emit(scrollListeners, {});
        }

        editor = {
            getValue: function () { return model ? model.getValue() : ""; },
            setValue: function (value) {
                if (!model) return;
                model.setValue(String(value == null ? "" : value));
            },
            getModel: function () { return model; },
            setModel: function (next) { bindModel(next); },
            getPosition: function () {
                var value = model ? model.getValue() : "";
                var offset = Math.max(0, Math.min(parseInt(ta.selectionEnd, 10) || 0, value.length));
                return model ? model.getPositionAt(offset) : { lineNumber: 1, column: 1 };
            },
            setPosition: function (pos) {
                var line = pos && pos.lineNumber != null ? pos.lineNumber : 1;
                var column = pos && pos.column != null ? pos.column : 1;
                editor.setSelection({ startLineNumber: line, startColumn: column, endLineNumber: line, endColumn: column });
            },
            getSelection: function () { return selectionOf(); },
            setSelection: function (selection) {
                applySelection(selection);
                emitSelection();
            },
            onDidChangeContent: function (cb) { return addListener(contentListeners, cb); },
            onDidChangeSelection: function (cb) { return addListener(selectionListeners, cb); },
            onDidScroll: function (cb) { return addListener(scrollListeners, cb); },
            addCommand: addCommand,
            trigger: function (_source, action) {
                if (action === "undo") { undo(); return true; }
                if (action === "redo") { redo(); return true; }
                if (action === "focus") { editor.focus(); return true; }
                return false;
            },
            focus: function () { try { ta.focus(); } catch (err) { report(err, "focus"); } },
            hasTextFocus: function () { return document.activeElement === ta; },
            layout: function () { syncScroll(); },
            getLayoutInfo: function () {
                return { width: ta.clientWidth || root.clientWidth || 0, height: ta.clientHeight || root.clientHeight || 0 };
            },
            getScrollTop: function () { return ta.scrollTop || 0; },
            setScrollTop: function (top) {
                var value = Number(top);
                ta.scrollTop = Math.max(0, isFinite(value) ? value : 0);
                syncScroll();
                emit(scrollListeners, {});
            },
            getScrollHeight: function () { return ta.scrollHeight || 0; },
            revealLineInCenter: function (line) { revealLine(line, true); },
            revealLine: function (line) { revealLine(line, false); },
            updateOptions: function (opts) {
                if (opts && opts.language && model && typeof model.setLanguage === "function") model.setLanguage(opts.language);
            },
            dispose: function () {
                if (disposed) return;
                disposed = true;
                cleanups.splice(0).forEach(function (fn) {
                    try { fn(); } catch (err) { report(err, "cleanup"); }
                });
                if (resizeObserver) {
                    try { resizeObserver.disconnect(); } catch (err) { report(err, "resize"); }
                    resizeObserver = null;
                }
                if (modelDisposable) { modelDisposable.dispose(); modelDisposable = null; }
                commands.length = 0;
                contentListeners.length = 0;
                selectionListeners.length = 0;
                scrollListeners.length = 0;
                model = null;
                if (root.parentNode) root.parentNode.removeChild(root);
            }
        };

        addCommand("CtrlCmd+Z", undo);
        addCommand("CtrlCmd+Shift+Z", redo);
        addCommand("CtrlCmd+Y", redo);

        bind(ta, "input", function () {
            if (!model) return;
            var next = ta.value;
            if (next === model.getValue()) { renderHighlight(); return; }
            if (!model._applyUserValue(next)) renderHighlight();
        });
        bind(ta, "scroll", function () {
            syncScroll();
            emit(scrollListeners, {});
        });
        bind(ta, "select", emitSelection);
        bind(ta, "keyup", emitSelection);
        bind(ta, "mouseup", emitSelection);
        bind(ta, "focus", emitSelection);
        bind(document, "selectionchange", function () {
            if (document.activeElement === ta) emitSelection();
        });
        bind(ta, "keydown", function (event) {
            if (disposed || event.isComposing) return;
            if (event.key === "Tab" && !event.ctrlKey && !event.metaKey && !event.altKey) {
                event.preventDefault();
                insertText("    ");
                return;
            }
            for (var i = commands.length - 1; i >= 0; i -= 1) {
                var command = commands[i];
                if (command.disposed || !matchesBinding(event, command.binding)) continue;
                event.preventDefault();
                try { command.handler(event); } catch (err) { report(err, "command"); }
                return;
            }
        });

        if (typeof window.ResizeObserver === "function") {
            try {
                resizeObserver = new window.ResizeObserver(function () { editor.layout(); });
                resizeObserver.observe(root);
            } catch (err) {
                report(err, "resize observer");
                resizeObserver = null;
            }
        }

        var initialModel = options.model || createModel(
            options.value == null ? "" : options.value,
            options.language || "plaintext",
            options.uri || ""
        );
        bindModel(initialModel);
        return editor;
    }

    window.GBEditorEngine = {
        version: "1.0.0",
        editor: { create: create, createModel: createModel },
        languageForPath: languageForPath,
        highlight: highlight,
        escapeHtml: esc
    };
})(window, document);
