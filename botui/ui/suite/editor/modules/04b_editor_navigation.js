"use strict";
/* #3495 — exact-line navigation for the editor buffers. Each tab remembers the
 * caret and scroll it had when the user left it, the change bar steps through
 * the real changed lines and a diff row jumps straight back to its source line. */
(function (window, document) {
    var E = window.GBEditorChanges;
    var N = window.GBEditorNav;
    if (!E || !N || E.stepChange) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function activeBuffer() {
        return E.buffers[E.activePath()];
    }

    function rememberPosition(buffer) {
        if (!buffer) return;
        var selection = E.selectionOf ? E.selectionOf(buffer) : null;
        if (!selection) {
            if (!buffer.textarea) return;
            selection = {
                start: buffer.textarea.selectionStart || 0,
                end: buffer.textarea.selectionEnd || 0
            };
        }
        buffer.caret = { start: selection.start, end: selection.end };
        buffer.scroll = E.scrollOf ? E.scrollOf(buffer)
            : (buffer.textarea ? buffer.textarea.scrollTop || 0 : 0);
    }

    function restorePosition(buffer) {
        if (!buffer) return;
        var caret = N.normalizeCaret(buffer.value, buffer.caret);
        if (E.setSelection && E.setScroll) {
            E.setSelection(buffer, caret.start, caret.end, true);
            E.setScroll(buffer, parseInt(buffer.scroll, 10) || 0);
        } else if (buffer.textarea) {
            var textarea = buffer.textarea;
            textarea.focus();
            if (typeof textarea.setSelectionRange === "function") {
                textarea.setSelectionRange(caret.start, caret.end);
            }
            var maximum = Math.max(0,
                (textarea.scrollHeight || 0) - (textarea.clientHeight || 0));
            textarea.scrollTop = Math.max(0, Math.min(parseInt(buffer.scroll, 10) || 0, maximum));
        }
        buffer.caret = caret;
        updatePosition(buffer);
    }

    function gotoLine(buffer, line) {
        if (!buffer) return;
        var exact = N.clampLine(buffer.value, line);
        if (buffer.enhanced && typeof buffer.enhanced.gotoLine === "function") {
            buffer.enhanced.gotoLine(exact);
            var offset = N.lineOffset(buffer.value, exact);
            buffer.caret = { start: offset, end: offset };
            updatePosition(buffer);
            return;
        }
        var range = N.selectionForLine(buffer.value, exact);
        var textarea = buffer.textarea;
        if (!textarea) return;
        if (E.setSelection) E.setSelection(buffer, range.start, range.start, true);
        else {
            textarea.focus();
            if (typeof textarea.setSelectionRange === "function") {
                textarea.setSelectionRange(range.start, range.start);
            }
        }
        var style = typeof window.getComputedStyle === "function"
            ? window.getComputedStyle(textarea) : null;
        var lineHeight = style ? parseFloat(style.lineHeight) : 18;
        buffer.caret = { start: range.start, end: range.start };
        buffer.scroll = N.scrollTopForLine(exact, lineHeight,
            textarea.clientHeight || 0, textarea.scrollHeight || 0);
        if (E.setScroll) E.setScroll(buffer, buffer.scroll);
        else textarea.scrollTop = buffer.scroll;
        updatePosition(buffer);
    }

    function updatePosition(buffer) {
        var position = document.getElementById("editor-change-position");
        if (!position) return;
        buffer = buffer || activeBuffer();
        if (!buffer) {
            position.textContent = "";
            return;
        }
        var info = window.GBEditorDiff.stats(buffer);
        var selection = E.selectionOf ? E.selectionOf(buffer) : null;
        var caretStart = selection ? selection.start
            : (buffer.textarea ? buffer.textarea.selectionStart : 0);
        var current = N.lineAtOffset(buffer.value, caretStart);
        var lineLabel = t("editor-change-line", "Line {line}", { line: current });
        if (!info.changed.length) {
            position.textContent = lineLabel + " · " + t("editor-no-changes", "No changes");
            return;
        }
        var index = N.changeIndex(info.changed, current);
        position.textContent = index
            ? lineLabel + " · " + t("editor-change-index", "change {index} of {count}",
                { index: index, count: info.changed.length })
            : lineLabel + " · " + t("editor-change-count", "{count} changed line(s)",
                { count: info.changed.length });
    }

    function stepChange(delta) {
        var buffer = activeBuffer();
        if (!buffer) return;
        var info = window.GBEditorDiff.stats(buffer);
        if (!info.changed.length) {
            E.showState(t("editor-no-changes", "No changes"), false);
            updatePosition(buffer);
            return;
        }
        var selection = E.selectionOf ? E.selectionOf(buffer) : null;
        var caretStart = selection ? selection.start
            : (buffer.textarea ? buffer.textarea.selectionStart : 0);
        var current = N.lineAtOffset(buffer.value, caretStart);
        gotoLine(buffer, N.nextChangeLine(info.changed, current, delta));
        E.showState("", false);
    }

    E.rememberPosition = rememberPosition;
    E.restorePosition = restorePosition;
    E.gotoLine = gotoLine;
    E.updatePosition = updatePosition;
    E.stepChange = stepChange;

    document.addEventListener("keydown", function (event) {
        var buffer = activeBuffer();
        if (!buffer) return;
        var focused = E.isBufferFocused ? E.isBufferFocused(buffer)
            : document.activeElement === buffer.textarea;
        if (!focused) return;
        if (buffer.enhanced) return;
        if ((event.ctrlKey || event.metaKey) && !event.altKey) {
            var shortcut = String(event.key).toLowerCase();
            if (shortcut === "z") {
                event.preventDefault();
                if (event.shiftKey) {
                    if (E.redoBuffer) E.redoBuffer(buffer);
                } else if (E.undoBuffer) {
                    E.undoBuffer(buffer);
                }
                return;
            }
            if (shortcut === "y") {
                event.preventDefault();
                if (E.redoBuffer) E.redoBuffer(buffer);
                return;
            }
            if (shortcut === "s") {
                event.preventDefault();
                if (E.saveBuffer) E.saveBuffer(buffer, false);
                return;
            }
        }
        if (event.altKey && event.shiftKey && String(event.key).toLowerCase() === "c") {
            event.preventDefault();
            E.toggleCompare();
            return;
        }
        if (!event.altKey || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
        event.preventDefault();
        stepChange(event.key === "ArrowDown" ? 1 : -1);
    });
})(window, document);
