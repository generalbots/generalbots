/*
 * #4159 — native text replacement for editable fields.
 *
 * input/textarea use setRangeText (one native undo step); contenteditable
 * surfaces restore the captured character offsets to a Range before
 * execCommand("insertText"), refusing silently when the range no longer maps.
 * The wizard and the clipboard bridge share this one implementation.
 */
(function (window, document) {
  "use strict";

  function fieldValue(field) {
    if (!field) return "";
    return typeof field.value === "string" ? field.value : String(field.textContent || "");
  }

  function selectionAt(field, start, end) {
    if (!document.createRange || !window.getSelection) return false;
    var walker = document.createTreeWalker ? document.createTreeWalker(field, 4, null) : null;
    if (!walker) return false;
    var node = walker.nextNode();
    var position = 0, startNode = null, endNode = null, startOffset = 0, endOffset = 0;
    while (node) {
      var length = String(node.nodeValue || "").length;
      if (!startNode && position + length >= start) { startNode = node; startOffset = start - position; }
      if (position + length >= end) { endNode = node; endOffset = end - position; break; }
      position += length;
      node = walker.nextNode();
    }
    if (!startNode || !endNode) return false;
    try {
      var range = document.createRange();
      range.setStart(startNode, Math.max(0, startOffset));
      range.setEnd(endNode, Math.max(0, endOffset));
      var selection = window.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return true;
    } catch (error) {
      return false;
    }
  }

  function applyText(field, scope, text) {
    var before = fieldValue(field);
    var kind = scope && scope.kind === "selection" ? "selection" : "field";
    var start = kind === "selection" ? Math.max(0, Number(scope.start) || 0) : 0;
    var end = kind === "selection" ? Math.min(before.length, Number(scope.end) || 0) : before.length;
    if (field && typeof field.setRangeText === "function" && typeof field.value === "string") {
      if (field.focus) field.focus();
      field.setRangeText(text, start, end, "select");
    } else if (field && typeof field.value === "string") {
      field.value = before.slice(0, start) + text + before.slice(end);
    } else if (document.execCommand && field && field.focus) {
      field.focus();
      selectionAt(field, start, end);
      document.execCommand("insertText", false, text);
    } else if (field) {
      field.textContent = before.slice(0, start) + text + before.slice(end);
    }
    if (field && field.dispatchEvent) {
      var event = document.createEvent ? document.createEvent("Event") : { type: "input", bubbles: true };
      if (event.initEvent) event.initEvent("input", true, true);
      (event).inputType = "insertReplacementText";
      field.dispatchEvent(event);
    }
    return { before: before, after: fieldValue(field) };
  }

  window.GBFieldEditor = { fieldValue: fieldValue, selectionAt: selectionAt, applyText: applyText };
})(window, document);
