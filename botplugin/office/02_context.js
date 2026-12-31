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

  var PROVIDER_TIMEOUT_MS = 200;
  var requestSeq = 0;
  var cachedProvider = null;

  function isGoogleOfficeHost() {
    try {
      var host = new URL(location.href).hostname.toLowerCase();
      return host === "docs.google.com" || host === "sheets.google.com" ||
        host === "slides.google.com";
    } catch (error) {
      return false;
    }
  }

  function nextRequestId() {
    requestSeq += 1;
    return "gb-office-ctx-" + Date.now().toString(36) + "-" + requestSeq;
  }

  function requestSuiteProviderContext(targetApp, timeoutMs) {
    return new Promise(function (resolve) {
      var unavailable = { available: false, context: null };
      if (targetApp !== "sheets" && targetApp !== "slides") {
        resolve(unavailable);
        return;
      }
      if (!core.isSuiteUrl(location.href) || typeof window === "undefined" ||
          typeof window.postMessage !== "function" ||
          typeof window.addEventListener !== "function") {
        resolve(unavailable);
        return;
      }
      var requestId = nextRequestId();
      var settled = false;
      var timer = null;
      function finish(result) {
        if (settled) return;
        settled = true;
        if (timer) clearTimeout(timer);
        try { window.removeEventListener("message", onMessage); } catch (error) { /* ignore */ }
        resolve(result);
      }
      function onMessage(event) {
        if (!event || event.origin !== location.origin || event.source !== window) return;
        var data = event.data;
        if (!data || typeof data !== "object") return;
        if (data.type !== "GB_OFFICE_CONTEXT_RESPONSE") return;
        if (data.requestId !== requestId || data.app !== targetApp) return;
        if (data.ok !== true) {
          finish({ available: false, context: null });
          return;
        }
        if (data.context === null || data.context === undefined) {
          finish({ available: true, context: null });
          return;
        }
        var context = core.sanitizeSuiteContext
          ? core.sanitizeSuiteContext(targetApp, data.context)
          : null;
        if (!context) {
          finish({ available: false, context: null });
          return;
        }
        finish({ available: true, context: context });
      }
      try {
        window.addEventListener("message", onMessage);
      } catch (error) {
        resolve(unavailable);
        return;
      }
      var wait = typeof timeoutMs === "number" && timeoutMs >= 0
        ? timeoutMs : PROVIDER_TIMEOUT_MS;
      timer = setTimeout(function () { finish(unavailable); }, wait);
      try {
        window.postMessage({
          type: "GB_OFFICE_CONTEXT_REQUEST",
          requestId: requestId,
          app: targetApp
        }, location.origin);
      } catch (error) {
        finish(unavailable);
      }
    });
  }

  function applyProviderContext(context, raw) {
    if (!raw || typeof raw !== "object") return;
    if (app === "sheets") {
      if (raw.sheetId) context.sheetId = raw.sheetId;
      if (raw.range) context.range = raw.range;
      if (raw.activeCell) context.activeCell = raw.activeCell;
      if (raw.sheetSelection) context.sheetSelection = raw.sheetSelection;
      if (!context.text && raw.text) context.text = raw.text;
    } else if (app === "slides") {
      if (raw.presentationId) context.presentationId = raw.presentationId;
      if (Number.isInteger(raw.slideIndex)) context.slideIndex = raw.slideIndex;
      if (raw.slideTitle) context.slideTitle = raw.slideTitle;
      if (raw.slideContent) context.slideContent = raw.slideContent;
      if (!context.text && raw.text) context.text = raw.text;
    }
  }

  function markSelectionUnavailable(context, providerAvailable) {
    if (context.text && context.text.trim()) return;
    if (app === "sheets" && (context.sheetSelection || context.activeCell)) return;
    if (app === "slides" && (context.slideTitle || context.slideContent)) return;
    if (app === "docs") {
      if (isGoogleOfficeHost()) context.selectionUnavailable = true;
      return;
    }
    if (isGoogleOfficeHost() || !providerAvailable) context.selectionUnavailable = true;
  }

  function insideOwnUi(node) {
    if (!node) return false;
    var element = node.nodeType === 3 ? node.parentNode : node;
    if (!element || !element.closest) return false;
    return Boolean(element.closest("#gb-office-root"));
  }

  function hiddenTarget(node) {
    var element = node && node.nodeType === 3 ? node.parentNode : node;
    if (!element) return false;
    try {
      if (element.hidden === true) return true;
      if (element.getAttribute && element.getAttribute("aria-hidden") === "true") return true;
      var marker = String(element.className || "") + " " +
        String(element.id || "") + " " + String(element.name || "");
      if (/docs-texteventtarget/i.test(marker)) return true;
      var style = element.style;
      if (style && (style.display === "none" || style.visibility === "hidden" ||
          (style.opacity !== "" && style.opacity != null && Number(style.opacity) === 0))) {
        return true;
      }
      if (typeof element.getBoundingClientRect === "function") {
        var rect = element.getBoundingClientRect();
        if (rect && rect.width === 0 && rect.height === 0) return true;
      }
      var parent = element.parentNode;
      while (parent && parent.nodeType === 1) {
        if (parent.hidden === true ||
            (parent.getAttribute && parent.getAttribute("aria-hidden") === "true")) {
          return true;
        }
        parent = parent.parentNode;
      }
    } catch (error) {
      return false;
    }
    return false;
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
    var providerAvailable = opts.providerAvailable;
    var providerContext = opts.providerContext;
    if (providerAvailable === undefined && cachedProvider && cachedProvider.app === app) {
      providerAvailable = cachedProvider.available;
      providerContext = cachedProvider.context;
    }
    var context = { text: "", editable: false };
    var target = null;
    var active = activeElementFrom(document, 0);
    if (active && insideOwnUi(active)) active = null;
    if (active && (active.tagName === "TEXTAREA" || active.tagName === "INPUT")) {
      if (!hiddenTarget(active) && !active.disabled && !active.readOnly &&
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
      if (editable && hiddenTarget(editable)) editable = null;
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
      if (providerAvailable && providerContext) applyProviderContext(context, providerContext);
    } else if (app === "slides") {
      if (providerAvailable && providerContext) applyProviderContext(context, providerContext);
    }
    if (app === "sheets" || app === "slides") {
      markSelectionUnavailable(context, providerAvailable);
    } else if (app === "docs") {
      markSelectionUnavailable(context, false);
    }
    return { context: context, target: target };
  }

  function ensureSuiteProvider(targetApp) {
    var transport = global.GBOfficeTransport;
    if (!transport || typeof transport.ensureSuiteProvider !== "function") {
      return Promise.resolve(false);
    }
    return transport.ensureSuiteProvider(targetApp);
  }

  async function captureAsync(options) {
    var opts = options || {};
    if (app === "sheets" || app === "slides") {
      var result = await requestSuiteProviderContext(app, opts.timeoutMs);
      if (!result.available && core.isSuiteUrl(location.href)) {
        var ensured = await ensureSuiteProvider(app);
        if (ensured) result = await requestSuiteProviderContext(app, opts.timeoutMs);
      }
      cachedProvider = { app: app, available: result.available, context: result.context };
      return capture(Object.assign({}, opts, {
        providerAvailable: result.available,
        providerContext: result.context
      }));
    }
    return capture(opts);
  }

  function applyDetailed(target, text) {
    if (!target || !target.element) return { ok: false, reason: "invalid_target" };
    var element = target.element;
    if (hiddenTarget(element)) return { ok: false, reason: "invalid_target" };
    if (target.kind === "field") {
      if (!element.value && element.value !== "") return { ok: false, reason: "invalid_target" };
      if (typeof element.setRangeText !== "function") {
        return { ok: false, reason: "non_undoable" };
      }
      element.focus();
      element.setRangeText(text, target.start, target.end, "select");
      dispatchInput(element, "insertReplacementText", text);
      return element.value.indexOf(text) >= 0
        ? { ok: true, undoable: true }
        : { ok: false, reason: "apply_failed" };
    }
    if (target.kind === "range") {
      if (!element || !element.isConnected) return { ok: false, reason: "invalid_target" };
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
      if (!selection) return { ok: false, reason: "invalid_target" };
      try {
        selection.removeAllRanges();
        selection.addRange(target.range);
        element.focus();
      } catch (error) {
        return { ok: false, reason: "invalid_target" };
      }
      if (text === "") {
        var deleted = false;
        try { deleted = typeof ownerDoc.execCommand === "function" && ownerDoc.execCommand("delete", false, null); } catch (error) { deleted = false; }
        if (!deleted) {
          try {
            target.range.deleteContents();
            selection.removeAllRanges(); selection.addRange(target.range);
            deleted = true;
          } catch (error) { deleted = false; }
        }
        if (!deleted) return { ok: false, reason: "non_undoable" };
        dispatchInput(element, "deleteByCut", null);
        return { ok: true, undoable: true };
      }
      var inserted = false;
      try {
        inserted = typeof ownerDoc.execCommand === "function" &&
          ownerDoc.execCommand("insertText", false, text);
      } catch (error) {
        inserted = false;
      }
      if (!inserted) {
        return { ok: false, reason: "non_undoable" };
      }
      dispatchInput(element, "insertText", text);
      return { ok: true, undoable: true };
    }
    return { ok: false, reason: "invalid_target" };
  }

  function apply(target, text) {
    return applyDetailed(target, text).ok;
  }

  global.GBOfficePage = {
    app: app,
    insideOwnUi: insideOwnUi,
    capture: capture,
    captureAsync: captureAsync,
    apply: apply,
    applyDetailed: applyDetailed
  };
})(globalThis);
