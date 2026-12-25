/*
 * Selection/context extraction and DOM mutation helpers for the office
 * assistant (#4798). Reads the current selection only when called by a user
 * action; never reads the clipboard or logs document content.
 */
(function (global) {
  "use strict";

  var core = global.GBOffice;
  var app = core ? core.detectApp(location.href) : null;
  if (!core || !app) return;

  function insideOwnUi(node) {
    if (!node) return false;
    var element = node.nodeType === 3 ? node.parentNode : node;
    if (!element || !element.closest) return false;
    return Boolean(element.closest("#gb-office-root"));
  }

  function docIdFromUrl() {
    var match = location.pathname.match(/\/document\/d\/([^/]+)/);
    if (match) return match[1];
    var params;
    try { params = new URL(location.href).searchParams; } catch (error) { params = null; }
    return (params && (params.get("id") || params.get("doc_id"))) || "";
  }

  function editableAncestor(node) {
    var element = node && node.nodeType === 3 ? node.parentNode : node;
    if (!element || !element.closest) return null;
    var editable = element.closest(
      '[contenteditable="true"], [contenteditable=""], [contenteditable="plaintext-only"]'
    );
    if (!editable || insideOwnUi(editable)) return null;
    return editable;
  }

  function capture() {
    var context = { text: "", editable: false };
    var target = null;
    var active = document.activeElement;
    if (active && insideOwnUi(active)) active = null;
    if (active && (active.tagName === "TEXTAREA" || active.tagName === "INPUT")) {
      if (!active.disabled && !active.readOnly &&
          typeof active.selectionStart === "number" &&
          active.selectionStart !== active.selectionEnd) {
        var start = active.selectionStart;
        var end = active.selectionEnd;
        context.text = String(active.value || "").slice(start, end);
        context.editable = true;
        target = { kind: "field", element: active, start: start, end: end };
      }
    }
    var selection = null;
    try { selection = window.getSelection(); } catch (error) { selection = null; }
    if (!context.text && selection && selection.rangeCount > 0 && !selection.isCollapsed) {
      var range = selection.getRangeAt(0);
      if (!insideOwnUi(range.commonAncestorContainer)) {
        var selected = "";
        try { selected = range.toString(); } catch (error) { selected = ""; }
        if (selected) {
          context.text = selected;
          var editable = editableAncestor(range.commonAncestorContainer);
          if (editable) {
            context.editable = true;
            target = {
              kind: "range",
              element: editable,
              range: range.cloneRange(),
              text: selected
            };
          }
        }
      }
    }

    if (app === "docs") {
      var docId = docIdFromUrl();
      if (docId) context.docId = docId;
    } else if (app === "sheets") {
      var sheet = core.collectSheetSelection(window, core.MAX_SHEET_CELLS);
      if (sheet) {
        context.sheetId = sheet.sheetId;
        context.range = sheet.range;
        context.activeCell = sheet.activeCell;
        context.sheetSelection = sheet.sheetSelection;
        if (!context.text) context.text = sheet.text;
      }
    } else if (app === "slides") {
      var slide = core.collectSlidesContext(document, window);
      if (slide) {
        context.presentationId = slide.presentationId;
        context.slideIndex = slide.slideIndex;
        context.slideTitle = slide.slideTitle;
        context.slideContent = slide.slideContent;
      }
    }
    return { context: context, target: target };
  }

  function apply(target, text) {
    if (!target || !target.element) return false;
    var element = target.element;
    if (target.kind === "field") {
      if (!element.value && element.value !== "") return false;
      if (typeof element.setRangeText === "function") {
        element.focus();
        element.setRangeText(text, target.start, target.end, "select");
      } else {
        element.value = element.value.slice(0, target.start) + text + element.value.slice(target.end);
      }
      var event;
      try {
        event = new InputEvent("input", {
          bubbles: true,
          inputType: "insertReplacementText",
          data: text
        });
      } catch (error) {
        event = document.createEvent("Event");
        event.initEvent("input", true, false);
      }
      element.dispatchEvent(event);
      return element.value.indexOf(text) >= 0;
    }
    if (target.kind === "range") {
      if (!element || !element.isConnected) return false;
      var selection = window.getSelection();
      if (!selection) return false;
      try {
        selection.removeAllRanges();
        selection.addRange(target.range);
        element.focus();
      } catch (error) {
        return false;
      }
      var inserted = false;
      try {
        inserted = typeof document.execCommand === "function" &&
          document.execCommand("insertText", false, text);
      } catch (error) {
        inserted = false;
      }
      if (!inserted) {
        try {
          target.range.deleteContents();
          target.range.insertNode(document.createTextNode(text));
          inserted = true;
        } catch (error) {
          inserted = false;
        }
      }
      if (inserted) {
        try {
          element.dispatchEvent(new InputEvent("input", {
            bubbles: true, inputType: "insertText", data: text
          }));
        } catch (error) {
          var fallback = document.createEvent("Event");
          fallback.initEvent("input", true, false);
          element.dispatchEvent(fallback);
        }
      }
      return inserted;
    }
    return false;
  }

  global.GBOfficePage = {
    app: app,
    insideOwnUi: insideOwnUi,
    capture: capture,
    apply: apply
  };
})(globalThis);
