"use strict";
/* Reconcile disjoint changes against an acknowledged revision. Ambiguous or
 * overlapping edits are reviewed by the user instead of replacing either one. */
(function (window) {
    if (window.GBEditorSharedMerge) return;

    function lowSurrogate(value, index) {
        var unit = value.charCodeAt(index);
        return unit >= 0xDC00 && unit <= 0xDFFF;
    }

    function splice(before, after) {
        var start = 0;
        while (start < before.length && start < after.length && before[start] === after[start]) start += 1;
        if (start && (lowSurrogate(before, start) || lowSurrogate(after, start))) start -= 1;
        var end = before.length;
        var next = after.length;
        while (end > start && next > start && before[end - 1] === after[next - 1]) {
            end -= 1;
            next -= 1;
        }
        if (lowSurrogate(before, end) || lowSurrogate(after, next)) {
            end += 1;
            next += 1;
        }
        return { start: start, end: end, insert: after.slice(start, next) };
    }

    function overlaps(a, b) {
        if (a.start === a.end && b.start === b.end) return a.start === b.start;
        return a.start < b.end && b.start < a.end;
    }

    function order(a, b) {
        return a.start - b.start || a.end - b.end;
    }

    function applySplices(base, edits) {
        return edits.sort(order).reverse().reduce(function (current, edit) {
            return current.slice(0, edit.start) + edit.insert + current.slice(edit.end);
        }, base);
    }

    function lineEdits(base, next) {
        var result = [];
        var index = 0;
        var edit = null;
        window.GBEditorDiff.lineDiff(base, next).forEach(function (op) {
            if (op.type === "same") {
                edit = null;
                index += 1;
                return;
            }
            if (!edit) {
                edit = { start: index, end: index, insert: [] };
                result.push(edit);
            }
            if (op.type === "del") {
                index += 1;
                edit.end = index;
            } else {
                edit.insert.push(op.text);
            }
        });
        return result;
    }

    function sameHunk(a, b) {
        return a.start === b.start && a.end === b.end && a.insert.length === b.insert.length &&
            a.insert.every(function (line, index) { return line === b.insert[index]; });
    }

    function merge(base, local, remote) {
        if (local === base || local === remote) return remote;
        if (remote === base) return local;
        var localTextEdit = splice(base, local);
        var remoteTextEdit = splice(base, remote);
        if (!overlaps(localTextEdit, remoteTextEdit)) {
            return applySplices(base, [localTextEdit, remoteTextEdit]);
        }

        var localHunks = lineEdits(base, local);
        var remoteHunks = lineEdits(base, remote);
        var accepted = localHunks.slice();
        for (var i = 0, j = 0; i < remoteHunks.length; i += 1) {
            var remoteHunk = remoteHunks[i];
            while (j < localHunks.length && localHunks[j].end < remoteHunk.start) j += 1;
            var duplicate = false;
            for (var k = j; k < localHunks.length && localHunks[k].start <= remoteHunk.end; k += 1) {
                var localHunk = localHunks[k];
                if (!overlaps(localHunk, remoteHunk)) continue;
                if (!sameHunk(localHunk, remoteHunk)) return null;
                duplicate = true;
            }
            if (!duplicate) accepted.push(remoteHunk);
        }
        var lines = base.split("\n");
        accepted.sort(order).reverse().forEach(function (edit) {
            lines = lines.slice(0, edit.start).concat(edit.insert, lines.slice(edit.end));
        });
        return lines.join("\n");
    }

    function mapOffset(oldValue, newValue, offset) {
        if (oldValue === newValue) return offset;
        var edit = splice(oldValue, newValue);
        if (offset < edit.start) return offset;
        if (offset >= edit.end) return offset + edit.insert.length - (edit.end - edit.start);
        return edit.start + Math.min(offset - edit.start, edit.insert.length);
    }

    window.GBEditorSharedMerge = { splice: splice, merge: merge, mapOffset: mapOffset };
})(window);
