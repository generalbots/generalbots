"use strict";
/* General Bots editor text model (in-house, MIT): value, positions,
 * change listeners and undo/redo history shared by editor surfaces. */
(function (window) {
    if (window.GBEditorModel) return;

    function positionAt(text, offset) {
        var limit = Math.max(0, Math.min(Number(offset) || 0, text.length));
        var line = 1;
        var column = 1;
        for (var i = 0; i < limit; i += 1) {
            if (text.charCodeAt(i) === 10) { line += 1; column = 1; }
            else column += 1;
        }
        return { lineNumber: line, column: column };
    }

    function offsetAt(text, pos) {
        var line = Math.max(1, parseInt(pos && pos.lineNumber, 10) || 1);
        var column = Math.max(1, parseInt(pos && pos.column, 10) || 1);
        var offset = 0;
        var current = 1;
        while (current < line && offset < text.length) {
            var next = text.indexOf("\n", offset);
            if (next === -1) return text.length;
            offset = next + 1;
            current += 1;
        }
        var lineEnd = text.indexOf("\n", offset);
        if (lineEnd === -1) lineEnd = text.length;
        return Math.min(offset + column - 1, lineEnd);
    }

    function makeSelection(startLine, startColumn, endLine, endColumn) {
        return {
            startLineNumber: startLine, startColumn: startColumn,
            endLineNumber: endLine, endColumn: endColumn,
            getStartPosition: function () { return { lineNumber: this.startLineNumber, column: this.startColumn }; },
            getEndPosition: function () { return { lineNumber: this.endLineNumber, column: this.endColumn }; },
            isEmpty: function () {
                return this.startLineNumber === this.endLineNumber && this.startColumn === this.endColumn;
            }
        };
    }

    function createModel(value, language, uri) {
        return {
            _value: String(value == null ? "" : value),
            _language: String(language || "plaintext"),
            _listeners: [],
            _undo: [],
            _redo: [],
            _lastEditAt: 0,
            _disposed: false,
            uri: uri == null ? "" : uri,
            getValue: function () { return this._value; },
            setValue: function (next) {
                var text = String(next == null ? "" : next);
                if (text === this._value) return;
                this._undo.length = 0;
                this._redo.length = 0;
                this._lastEditAt = 0;
                this._value = text;
                this._emit("content", { source: "setValue" });
            },
            getLanguageId: function () { return this._language; },
            setLanguage: function (language) {
                var next = String(language || "plaintext");
                if (next === this._language) return;
                this._language = next;
                this._emit("content", { source: "language" });
            },
            getLineCount: function () { return this._value.split("\n").length; },
            getLineContent: function (line) {
                var lines = this._value.split("\n");
                var index = Math.max(1, parseInt(line, 10) || 1) - 1;
                return index < lines.length ? lines[index] : "";
            },
            getOffsetAt: function (pos) { return offsetAt(this._value, pos); },
            getPositionAt: function (offset) { return positionAt(this._value, offset); },
            onDidChangeContent: function (cb) { return this._on("content", cb); },
            _on: function (type, cb) {
                if (typeof cb !== "function") return { dispose: function () {} };
                var entry = { type: type, cb: cb, disposed: false };
                this._listeners.push(entry);
                var self = this;
                return {
                    dispose: function () {
                        if (entry.disposed) return;
                        entry.disposed = true;
                        var index = self._listeners.indexOf(entry);
                        if (index !== -1) self._listeners.splice(index, 1);
                    }
                };
            },
            _emit: function (type, payload) {
                if (this._disposed) return;
                this._listeners.slice().forEach(function (entry) {
                    if (entry.disposed || entry.type !== type) return;
                    try { entry.cb(payload); }
                    catch (err) {
                        if (window.gbLogError) window.gbLogError(err, "editor model listener");
                        else if (window.console && console.error) console.error(err);
                    }
                });
            },
            _applyUserValue: function (next) {
                var text = String(next == null ? "" : next);
                if (text === this._value) return false;
                var now = Date.now();
                if (!this._lastEditAt || now - this._lastEditAt > 600) {
                    this._undo.push(this._value);
                    if (this._undo.length > 200) this._undo.shift();
                }
                this._lastEditAt = now;
                this._redo.length = 0;
                this._value = text;
                this._emit("content", { source: "user" });
                return true;
            },
            undo: function () {
                if (!this._undo.length) return false;
                this._redo.push(this._value);
                this._value = this._undo.pop();
                this._lastEditAt = 0;
                this._emit("content", { source: "undo" });
                return true;
            },
            redo: function () {
                if (!this._redo.length) return false;
                this._undo.push(this._value);
                this._value = this._redo.pop();
                this._lastEditAt = 0;
                this._emit("content", { source: "redo" });
                return true;
            },
            dispose: function () {
                this._disposed = true;
                this._listeners.forEach(function (entry) { entry.disposed = true; });
                this._listeners.length = 0;
                this._undo.length = 0;
                this._redo.length = 0;
            }
        };
    }

    window.GBEditorModel = {
        createModel: createModel,
        positionAt: positionAt,
        offsetAt: offsetAt,
        makeSelection: makeSelection
    };
})(window);
