"use strict";
/* #3495 — line diff shared by the change bar, changed-files list and compare view. */
(function (window) {
    if (window.GBEditorDiff) return;

    function prefixSuffixDiff(oldLines, newLines) {
        var prefix = 0;
        while (prefix < oldLines.length && prefix < newLines.length && oldLines[prefix] === newLines[prefix]) prefix += 1;
        var suffix = 0;
        while (suffix < oldLines.length - prefix && suffix < newLines.length - prefix &&
            oldLines[oldLines.length - 1 - suffix] === newLines[newLines.length - 1 - suffix]) suffix += 1;
        var ops = [];
        for (var p = 0; p < prefix; p++) ops.push({ type: "same", text: oldLines[p], oldLine: p + 1, newLine: p + 1 });
        for (var d = prefix; d < oldLines.length - suffix; d++) {
            ops.push({ type: "del", text: oldLines[d], oldLine: d + 1, newLine: prefix + 1 });
        }
        for (var a = prefix; a < newLines.length - suffix; a++) {
            ops.push({ type: "add", text: newLines[a], oldLine: oldLines.length - suffix + 1, newLine: a + 1 });
        }
        for (var s = suffix; s > 0; s--) {
            ops.push({
                type: "same",
                text: oldLines[oldLines.length - s],
                oldLine: oldLines.length - s + 1,
                newLine: newLines.length - s + 1
            });
        }
        return ops;
    }

    function lineDiff(oldText, newText) {
        var oldLines = String(oldText || "").split("\n");
        var newLines = String(newText || "").split("\n");
        if (oldLines.length * newLines.length > 360000) return prefixSuffixDiff(oldLines, newLines);
        var rows = oldLines.length + 1;
        var cols = newLines.length + 1;
        var lcs = new Uint16Array(rows * cols);
        for (var i = oldLines.length - 1; i >= 0; i--) {
            for (var j = newLines.length - 1; j >= 0; j--) {
                lcs[i * cols + j] = oldLines[i] === newLines[j]
                    ? lcs[(i + 1) * cols + j + 1] + 1
                    : Math.max(lcs[(i + 1) * cols + j], lcs[i * cols + j + 1]);
            }
        }
        var ops = [];
        var a = 0;
        var b = 0;
        while (a < oldLines.length && b < newLines.length) {
            if (oldLines[a] === newLines[b]) {
                ops.push({ type: "same", text: oldLines[a], oldLine: a + 1, newLine: b + 1 });
                a += 1;
                b += 1;
            } else if (lcs[(a + 1) * cols + b] >= lcs[a * cols + b + 1]) {
                ops.push({ type: "del", text: oldLines[a], oldLine: a + 1, newLine: b + 1 });
                a += 1;
            } else {
                ops.push({ type: "add", text: newLines[b], oldLine: a + 1, newLine: b + 1 });
                b += 1;
            }
        }
        while (a < oldLines.length) {
            ops.push({ type: "del", text: oldLines[a], oldLine: a + 1, newLine: b + 1 });
            a += 1;
        }
        while (b < newLines.length) {
            ops.push({ type: "add", text: newLines[b], oldLine: a + 1, newLine: b + 1 });
            b += 1;
        }
        return ops;
    }

    function stats(buffer) {
        var ops = lineDiff(buffer.saved, buffer.value);
        var added = 0;
        var removed = 0;
        var changed = [];
        ops.forEach(function (op) {
            if (op.type === "add") { added += 1; changed.push(op.newLine); }
            if (op.type === "del") { removed += 1; changed.push(op.newLine); }
        });
        changed.sort(function (a, b) { return a - b; });
        var unique = changed.filter(function (line, index) {
            return index === 0 || line !== changed[index - 1];
        });
        return { added: added, removed: removed, changed: unique };
    }

    window.GBEditorDiff = { lineDiff: lineDiff, stats: stats };
})(window);
