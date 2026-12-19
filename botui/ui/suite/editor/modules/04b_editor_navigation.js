"use strict";
/* #3495 / #4505 — exact-line navigation for the editor buffers. Each window's
 * instance owns its caret/scroll memory; one shared keydown listener routes to
 * the focused Editor window without stacking listeners on reopen. */
(function (window, document) {
    var E = window.GBEditorChanges;
    var N = window.GBEditorNav;
    if (!E || !N || window.__GB_EDITOR_NAV_INSTALLED__) return;
    window.__GB_EDITOR_NAV_INSTALLED__ = true;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function install(instance) {
        if (!instance || instance.__gbNavInstalled) return;
        instance.__gbNavInstalled = true;

        function activeBuffer() {
            return instance.buffers[instance.activePath()];
        }

        function updatePosition(buffer) {
            var position = typeof instance.queryElement === "function"
                ? instance.queryElement("#editor-change-position")
                : document.getElementById("editor-change-position");
            if (!position) return;
            buffer = buffer || activeBuffer();
            if (!buffer) {
                position.textContent = "";
                return;
            }
            var info = window.GBEditorDiff.stats(buffer);
            var selection = instance.selectionOf ? instance.selectionOf(buffer) : null;
            var caretStart = selection ? selection.start
                : (buffer.textarea ? buffer.textarea.selectionStart : 0);
            var current = N.lineAtOffset(buffer.value, caretStart);
            var lineLabel = t("editor-change-line", "Line {line}", { line: current });
            if (!info.changed.length) {
                position.textContent = lineLabel + " \u00b7 " + t("editor-no-changes", "No changes");
                return;
            }
            var index = N.changeIndex(info.changed, current);
            position.textContent = index
                ? lineLabel + " \u00b7 " + t("editor-change-index", "change {index} of {count}",
                    { index: index, count: info.changed.length })
                : lineLabel + " \u00b7 " + t("editor-change-count", "{count} changed line(s)",
                    { count: info.changed.length });
        }

        function rememberPosition(buffer) {
            if (!buffer) return;
            var selection = instance.selectionOf ? instance.selectionOf(buffer) : null;
            if (!selection) {
                if (!buffer.textarea) return;
                selection = {
                    start: buffer.textarea.selectionStart || 0,
                    end: buffer.textarea.selectionEnd || 0
                };
            }
            buffer.caret = { start: selection.start, end: selection.end };
            buffer.scroll = instance.scrollOf ? instance.scrollOf(buffer)
                : (buffer.textarea ? buffer.textarea.scrollTop || 0 : 0);
        }

        function restorePosition(buffer) {
            if (!buffer) return;
            var caret = N.normalizeCaret(buffer.value, buffer.caret);
            if (instance.setSelection && instance.setScroll) {
                instance.setSelection(buffer, caret.start, caret.end, true);
                instance.setScroll(buffer, parseInt(buffer.scroll, 10) || 0);
            } else if (buffer.textarea) {
                var textarea = buffer.textarea;
                textarea.focus();
                if (typeof textarea.setSelectionRange === "function") {
                    textarea.setSelectionRange(caret.start, caret.end);
                }
                var maximum = Math.max(0, (textarea.scrollHeight || 0) - (textarea.clientHeight || 0));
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
            if (instance.setSelection) instance.setSelection(buffer, range.start, range.start, true);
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
            if (instance.setScroll) instance.setScroll(buffer, buffer.scroll);
            else textarea.scrollTop = buffer.scroll;
            updatePosition(buffer);
        }

        function stepChange(delta) {
            var buffer = activeBuffer();
            if (!buffer) return;
            var info = window.GBEditorDiff.stats(buffer);
            if (!info.changed.length) {
                instance.showState(t("editor-no-changes", "No changes"), false);
                updatePosition(buffer);
                return;
            }
            var selection = instance.selectionOf ? instance.selectionOf(buffer) : null;
            var caretStart = selection ? selection.start
                : (buffer.textarea ? buffer.textarea.selectionStart : 0);
            var current = N.lineAtOffset(buffer.value, caretStart);
            gotoLine(buffer, N.nextChangeLine(info.changed, current, delta));
            instance.showState("", false);
        }

        instance.rememberPosition = rememberPosition;
        instance.restorePosition = restorePosition;
        instance.gotoLine = gotoLine;
        instance.updatePosition = updatePosition;
        instance.stepChange = stepChange;
    }

    if (typeof E.onInstance === "function") E.onInstance(install);
    else install(E);

    document.addEventListener("keydown", function (event) {
        var instance = null;
        if (typeof E.instanceFor === "function") {
            instance = E.instanceFor(document.activeElement) || E.instanceFor(event && event.target);
            if (E.instanceFor() && (!instance || !instance.buffers)) instance = E.instanceFor();
        }
        if (!instance || !instance.buffers) return;
        var buffer = instance.buffers[instance.activePath()];
        if (!buffer) return;
        var focused = instance.isBufferFocused ? instance.isBufferFocused(buffer)
            : document.activeElement === buffer.textarea;
        if (!focused) return;
        if (buffer.enhanced) return;
        if ((event.ctrlKey || event.metaKey) && !event.altKey) {
            var shortcut = String(event.key).toLowerCase();
            if (shortcut === "z") {
                event.preventDefault();
                if (event.shiftKey) {
                    if (instance.redoBuffer) instance.redoBuffer(buffer);
                } else if (instance.undoBuffer) {
                    instance.undoBuffer(buffer);
                }
                return;
            }
            if (shortcut === "y") {
                event.preventDefault();
                if (instance.redoBuffer) instance.redoBuffer(buffer);
                return;
            }
            if (shortcut === "s") {
                event.preventDefault();
                if (typeof E.saveBuffer === "function") E.saveBuffer(buffer, false);
                return;
            }
        }
        if (event.altKey && event.shiftKey && String(event.key).toLowerCase() === "c") {
            event.preventDefault();
            if (typeof instance.toggleCompare === "function") instance.toggleCompare();
            return;
        }
        if (!event.altKey || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) return;
        event.preventDefault();
        if (typeof instance.stepChange === "function") instance.stepChange(event.key === "ArrowDown" ? 1 : -1);
    });
})(window, document);
