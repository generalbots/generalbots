"use strict";
/*
 * #4836 — bounded tabular-text decoder shared by Sheet paste and the Project
 * task-sheet paste. Mirrors botsheet-core/src/paste_text.rs:
 * tab-separated when a tab is present, otherwise comma-separated; doubled
 * quotes escape a quote; CRLF/LF/CR end rows; empty middle fields and a
 * trailing tab survive; one trailing all-empty row is ignored.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBTabularText = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_BYTES = 512 * 1024;
  var MAX_CELLS = 10000;
  var MAX_DIMENSION = 10000;

  function utf8Length(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text).length;
    var bytes = 0;
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      if (code < 128) bytes += 1;
      else if (code < 2048) bytes += 2;
      else if (code >= 0xD800 && code <= 0xDBFF && i + 1 < text.length &&
        text.charCodeAt(i + 1) >= 0xDC00 && text.charCodeAt(i + 1) <= 0xDFFF) {
        bytes += 4; i += 1;
      } else bytes += 3;
    }
    return bytes;
  }

  function refusal(code, message) {
    var error = new Error(message);
    error.code = code;
    return error;
  }

  function pushField(row, cellHolder, state) {
    row.push(cellHolder.value);
    cellHolder.value = "";
    state.total += 1;
    if (row.length > MAX_DIMENSION || state.total > MAX_CELLS) {
      throw refusal("over-budget", "Paste rectangle exceeds the " + MAX_CELLS + "-cell limit");
    }
  }

  function pushRow(rows, row) {
    rows.push(row.slice());
    row.length = 0;
    if (rows.length > MAX_DIMENSION || rows.length > MAX_CELLS) {
      throw refusal("over-budget", "Paste rectangle exceeds the " + MAX_CELLS + "-cell limit");
    }
  }

  function decode(text) {
    var input = text == null ? "" : String(text);
    if (utf8Length(input) > MAX_BYTES) {
      throw refusal("too-large", "Clipboard text exceeds the " + MAX_BYTES + "-byte limit");
    }
    var delimiter = input.indexOf("\t") >= 0 ? "\t" : ",";
    var rows = [];
    var row = [];
    var cell = { value: "" };
    var inQuotes = false;
    var state = { total: 0 };
    for (var i = 0; i < input.length; i += 1) {
      var ch = input.charAt(i);
      if (inQuotes) {
        if (ch === "\"") {
          if (input.charAt(i + 1) === "\"") {
            cell.value += "\"";
            i += 1;
          } else {
            inQuotes = false;
          }
        } else {
          cell.value += ch;
        }
      } else if (ch === "\"" && cell.value === "") {
        inQuotes = true;
      } else if (ch === delimiter) {
        pushField(row, cell, state);
      } else if (ch === "\n") {
        pushField(row, cell, state);
        pushRow(rows, row);
      } else if (ch === "\r") {
        if (input.charAt(i + 1) === "\n") i += 1;
        pushField(row, cell, state);
        pushRow(rows, row);
      } else {
        cell.value += ch;
      }
    }
    if (cell.value.length || row.length) {
      pushField(row, cell, state);
      pushRow(rows, row);
    }
    if (rows.length && rows[rows.length - 1].every(function (value) { return value === ""; })) {
      rows.pop();
    }
    return rows;
  }

  function decodeSafe(text) {
    try {
      return { ok: true, rows: decode(text), code: "", message: "" };
    } catch (error) {
      return {
        ok: false,
        rows: [],
        code: error && error.code ? error.code : "too-large",
        message: error && error.message ? error.message : "Clipboard text cannot be decoded"
      };
    }
  }

  return {
    MAX_BYTES: MAX_BYTES,
    MAX_CELLS: MAX_CELLS,
    MAX_DIMENSION: MAX_DIMENSION,
    decode: decode,
    decodeSafe: decodeSafe,
    utf8Length: utf8Length
  };
});
