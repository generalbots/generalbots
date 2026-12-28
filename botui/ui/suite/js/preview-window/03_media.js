"use strict";
/* Text/CSV preview bodies (#3492), split from the renderer. */
(function (window, document) {
  var N = document.__gb_mod_preview_window;
  if (!N) return;

  function csvPreview(text) {
    var rows = text.split(/\r?\n/).filter(function (line, i) {
      return i < 500 && line.length > 0;
    });
    var table = document.createElement("table");
    table.className = "gb-preview-table";
    rows.forEach(function (line, index) {
      var tr = document.createElement("tr");
      line.split(",").forEach(function (cell) {
        var node = document.createElement(index === 0 ? "th" : "td");
        node.textContent = cell.replace(/^"|"$/g, "");
        tr.appendChild(node);
      });
      table.appendChild(tr);
    });
    return table;
  }

  function textPreview(bytes, mime) {
    var limit = 256 * 1024;
    var slice = bytes.length > limit ? bytes.slice(0, limit) : bytes;
    var text = new TextDecoder("utf-8", { fatal: false }).decode(slice).replace(/\u0000/g, "");
    var suffix = bytes.length > limit ? "\n\n… (truncated)" : "";
    if (mime === "text/csv") return csvPreview(text);
    var pre = document.createElement("pre");
    pre.className = "gb-preview-text";
    pre.textContent = text + suffix;
    return pre;
  }

  function signatureOf(bytes) {
    // Same-size revisions can change a single byte anywhere in the artifact.
    var sum = 0;
    for (var i = 0; i < bytes.length; i++) sum = (sum + bytes[i] * (i + 1)) % 2147483647;
    return bytes.length + ":" + sum;
  }

  N.textPreview = textPreview;
  N.csvPreview = csvPreview;
  N.signatureOf = signatureOf;
})(window, document);
