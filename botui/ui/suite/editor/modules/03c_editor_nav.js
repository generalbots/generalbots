"use strict";
/* #3495 — pure line/offset helpers shared by the change navigation and the
 * per-tab caret memory. Kept free of DOM access so it can be tested offline. */
(function (window) {
    if (window.GBEditorNav) return;

    function textOf(value) {
        return String(value == null ? "" : value);
    }

    function lineCount(value) {
        return textOf(value).split("\n").length;
    }

    function clampLine(value, line) {
        var total = lineCount(value);
        var target = parseInt(line, 10);
        if (!isFinite(target) || target < 1) target = 1;
        if (target > total) target = total;
        return target;
    }

    function lineOffset(value, line) {
        var text = textOf(value);
        var target = clampLine(text, line);
        if (target === 1) return 0;
        var offset = 0;
        for (var current = 1; current < target; current++) {
            var next = text.indexOf("\n", offset);
            if (next === -1) return text.length;
            offset = next + 1;
        }
        return offset;
    }

    function lineEndOffset(value, line) {
        var text = textOf(value);
        var start = lineOffset(text, line);
        var end = text.indexOf("\n", start);
        return end === -1 ? text.length : end;
    }

    function lineAtOffset(value, offset) {
        var text = textOf(value);
        var limit = parseInt(offset, 10);
        if (!isFinite(limit) || limit < 0) limit = 0;
        if (limit > text.length) limit = text.length;
        var line = 1;
        for (var index = 0; index < limit; index++) {
            if (text.charAt(index) === "\n") line += 1;
        }
        return line;
    }

    function selectionForLine(value, line) {
        return { start: lineOffset(value, line), end: lineEndOffset(value, line) };
    }

    function normalizeCaret(value, caret) {
        var maximum = textOf(value).length;
        var start = caret ? parseInt(caret.start, 10) : 0;
        var end = caret ? parseInt(caret.end, 10) : start;
        if (!isFinite(start) || start < 0) start = 0;
        if (!isFinite(end) || end < 0) end = start;
        if (start > maximum) start = maximum;
        if (end > maximum) end = maximum;
        if (end < start) end = start;
        return { start: start, end: end };
    }

    function changeIndex(changes, line) {
        var list = changes || [];
        for (var index = 0; index < list.length; index++) {
            if (list[index] === line) return index + 1;
        }
        return 0;
    }

    function nextChangeLine(changes, current, delta) {
        var list = (changes || []).slice().sort(function (a, b) { return a - b; });
        var unique = [];
        list.forEach(function (line) {
            if (unique.indexOf(line) === -1) unique.push(line);
        });
        if (!unique.length) return 0;
        var line = parseInt(current, 10);
        if (!isFinite(line) || line < 1) line = 1;
        if (delta < 0) {
            var before = unique.filter(function (item) { return item < line; });
            return before.length ? before[before.length - 1] : unique[unique.length - 1];
        }
        var after = unique.filter(function (item) { return item > line; });
        return after.length ? after[0] : unique[0];
    }

    function scrollTopForLine(line, lineHeight, viewport, contentHeight) {
        var target = parseInt(line, 10);
        if (!isFinite(target) || target < 1) target = 1;
        var height = lineHeight > 0 ? lineHeight : 18;
        var visible = viewport > 0 ? viewport : 0;
        var content = contentHeight > 0 ? contentHeight : 0;
        var centred = (target - 1) * height - (visible - height) / 2;
        var maximum = Math.max(0, content - visible);
        return Math.max(0, Math.min(centred, maximum));
    }

    window.GBEditorNav = {
        lineCount: lineCount,
        clampLine: clampLine,
        lineOffset: lineOffset,
        lineEndOffset: lineEndOffset,
        lineAtOffset: lineAtOffset,
        selectionForLine: selectionForLine,
        normalizeCaret: normalizeCaret,
        changeIndex: changeIndex,
        nextChangeLine: nextChangeLine,
        scrollTopForLine: scrollTopForLine
    };
})(window);
