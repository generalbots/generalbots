/*
 * Selection/context extraction and DOM mutation helpers for the office
 * assistant (#4798/#4800). Reads the current selection only when called by a
 * user action; never reads the clipboard or logs document content.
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

  function activeElementFrom(doc, depth) {
    if (!doc || depth > 4) return null;
    var active = doc.activeElement || null;
    if (!active) return null;
    if ((active.tagName === "IFRAME" || active.tagName === "FRAME") && depth < 4) {
      try {
        var inner = active.contentDocument;
        if (inner) {
          var nested = activeElementFrom(inner, depth + 1);
          if (nested && nested !== inner.body) return nested;
        }
      } catch (error) {
        // cross-origin frame: keep the frame element itself
      }
    }
    return active;
  }

  function editorFrameDocument(doc) {
    if (!doc || typeof doc.querySelectorAll !== "function") return null;
    var frames = null;
    try { frames = doc.querySelectorAll("iframe"); } catch (error) { frames = null; }
    if (!frames) return null;
    for (var i = 0; i < frames.length; i += 1) {
      var frame = frames[i];
      var marker = String(frame.className || "") + " " +
        String(frame.id || "") + " " + String(frame.name || "");
      if (!/docs-texteventtarget/i.test(marker)) continue;
      try {
        if (frame.contentDocument) return frame.contentDocument;
      } catch (error) {
        // cross-origin frame: ignore
      }
    }
    return null;
  }

  function selectionWindows(active) {
    var windows = [];
    function add(win) {
      if (!win || typeof win.getSelection !== "function") return;
      for (var i = 0; i < windows.length; i += 1) {
        if (windows[i] === win) return;
      }
      windows.push(win);
    }
    if (active && active.ownerDocument && active.ownerDocument.defaultView) {
      add(active.ownerDocument.defaultView);
    }
    try { add(window); } catch (error) { /* ignore */ }
    if (app === "docs") {
      var frameDoc = editorFrameDocument(document);
      if (frameDoc && frameDoc.defaultView) add(frameDoc.defaultView);
    }
    return windows;
  }

  function inputEventCtor(element) {
    try {
      var doc = element && element.ownerDocument;
      var win = doc && doc.defaultView;
      if (win && typeof win.InputEvent === "function") return win.InputEvent;
    } catch (error) { /* fall through */ }
    if (typeof globalThis.InputEvent === "function") return globalThis.InputEvent;
    return null;
  }

  function dispatchInput(element, inputType, text) {
    if (!element || typeof element.dispatchEvent !== "function") return;
    var Ctor = inputEventCtor(element);
    var event = null;
    if (Ctor) {
      try {
        event = new Ctor("input", {
          bubbles: true,
          inputType: inputType,
          data: text
        });
      } catch (error) {
        event = null;
      }
    }
    if (!event) {
      var doc = (element && element.ownerDocument) || document;
      if (doc && typeof doc.createEvent === "function") {
        event = doc.createEvent("Event");
        event.initEvent("input", true, false);
      } else if (typeof globalThis.Event === "function") {
        event = new globalThis.Event("input", { bubbles: true });
      }
    }
    if (event) element.dispatchEvent(event);
  }

  function capture(options) {
    var opts = options || {};
    var allowCollapsed = opts.allowCollapsed === true;
    var context = { text: "", editable: false };
    var target = null;
    var active = activeElementFrom(document, 0);
    if (active && insideOwnUi(active)) active = null;
    if (active && (active.tagName === "TEXTAREA" || active.tagName === "INPUT")) {
      if (!active.disabled && !active.readOnly &&
          typeof active.selectionStart === "number" &&
          (allowCollapsed || active.selectionStart !== active.selectionEnd)) {
        var start = active.selectionStart;
        var end = active.selectionEnd;
        context.text = String(active.value || "").slice(start, end);
        context.editable = true;
        target = { kind: "field", element: active, start: start, end: end };
      }
    }
    var windows = selectionWindows(active);
    for (var w = 0; w < windows.length && !target; w += 1) {
      var selection = null;
      try { selection = windows[w].getSelection(); } catch (error) { selection = null; }
      if (!selection || !selection.rangeCount) continue;
      if (!allowCollapsed && selection.isCollapsed) continue;
      var range = selection.getRangeAt(0);
      if (insideOwnUi(range.commonAncestorContainer)) continue;
      var selected = "";
      try { selected = range.toString(); } catch (error) { selected = ""; }
      if (!selected && !allowCollapsed) continue;
      if (!context.text && selected) context.text = selected;
      var editable = editableAncestor(range.commonAncestorContainer);
      if (editable) {
        context.editable = true;
        target = {
          kind: "range",
          element: editable,
          range: range.cloneRange(),
          text: selected
        };
        if (selected) break;
      } else if (selected) {
        break;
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
      dispatchInput(element, "insertReplacementText", text);
      return element.value.indexOf(text) >= 0;
    }
    if (target.kind === "range") {
      if (!element || !element.isConnected) return false;
      var ownerDoc = element.ownerDocument || document;
      var ownerWin = ownerDoc.defaultView || window;
      var selection = null;
      try {
        selection = ownerWin && typeof ownerWin.getSelection === "function"
          ? ownerWin.getSelection()
          : window.getSelection();
      } catch (error) {
        selection = null;
      }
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
        inserted = typeof ownerDoc.execCommand === "function" &&
          ownerDoc.execCommand("insertText", false, text);
      } catch (error) {
        inserted = false;
      }
      if (!inserted) {
        try {
          target.range.deleteContents();
          target.range.insertNode(ownerDoc.createTextNode(text));
          inserted = true;
        } catch (error) {
          inserted = false;
        }
      }
      if (inserted) dispatchInput(element, "insertText", text);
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
