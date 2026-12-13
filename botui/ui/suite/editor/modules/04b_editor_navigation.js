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
        if (!buffer || !buffer.textarea) return;
        buffer.caret = {
            start: buffer.textarea.selectionStart || 0,
            end: buffer.textarea.selectionEnd || 0
        };
        buffer.scroll = buffer.textarea.scrollTop || 0;
    }

    function restorePosition(buffer) {
        if (!buffer || !buffer.textarea) return;
        var textarea = buffer.textarea;
        var caret = N.normalizeCaret(buffer.value, buffer.caret);
        textarea.focus();
        if (typeof textarea.setSelectionRange === "function") {
            textarea.setSelectionRange(caret.start, caret.end);
        }
        var maximum = Math.max(0,
            (textarea.scrollHeight || 0) - (textarea.clientHeight || 0));
        textarea.scrollTop = Math.max(0, Math.min(parseInt(buffer.scroll, 10) || 0, maximum));
        buffer.caret = caret;
        updatePosition(buffer);
    }

    function gotoLine(buffer, line) {
        if (!buffer || !buffer.textarea) return;
        var exact = N.clampLine(buffer.value, line);
        var range = N.selectionForLine(buffer.value, exact);
        var textarea = buffer.textarea;
        textarea.focus();
        if (typeof textarea.setSelectionRange === "function") {
            textarea.setSelectionRange(range.start, range.start);
        }
        var style = typeof window.getComputedStyle === "function"
            ? window.getComputedStyle(textarea) : null;
        var lineHeight = style ? parseFloat(style.lineHeight) : 18;
        buffer.caret = { start: range.start, end: range.start };
        buffer.scroll = N.scrollTopForLine(exact, lineHeight,
            textarea.clientHeight || 0, textarea.scrollHeight || 0);
        textarea.scrollTop = buffer.scroll;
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
        var current = N.lineAtOffset(buffer.value, buffer.textarea.selectionStart);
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
        var current = N.lineAtOffset(buffer.value, buffer.textarea.selectionStart);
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
        if (!buffer || document.activeElement !== buffer.textarea) return;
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
