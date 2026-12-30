"use strict";
/* Per-buffer selection, scrolling and model operations for the shared view. */
(function (window, document) {
    function normalizeSelection(buffer, selection) {
        var length = buffer && buffer.value != null ? String(buffer.value).length : 0;
        var start = selection && isFinite(selection.start) ? parseInt(selection.start, 10) : 0;
        var end = selection && isFinite(selection.end) ? parseInt(selection.end, 10) : start;
        if (!isFinite(start) || start < 0) start = 0;
        if (!isFinite(end) || end < start) end = start;
        return { start: Math.min(start, length), end: Math.min(end, length) };
    }
    function isActive(surface, buffer) {
        return surface.activeBuffer === buffer && !!surface.editor && !!buffer.model &&
            surface.editor.getModel() === buffer.model;
    }
    function createAdapter(surface, buffer, report, layout, hideHost) {
        function applyModelSelection(caret) {
            if (!isActive(surface, buffer)) return;
            var start = buffer.model.getPositionAt(caret.start);
            var end = buffer.model.getPositionAt(caret.end);
            surface.syncing = true;
            try {
                surface.editor.setSelection({
                    startLineNumber: start.lineNumber, startColumn: start.column,
                    endLineNumber: end.lineNumber, endColumn: end.column
                });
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
    window.GBEditorBufferAdapter = { createAdapter, normalizeSelection, isActive };
})(window, document);
