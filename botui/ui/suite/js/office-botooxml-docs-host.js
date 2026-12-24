"use strict";
/*
 * #4711 — Docs shell host adapter for the bounded botooxml Worker bridge.
 * DOM editing, IME, selection, keyboard, clipboard and accessibility stay
 * host-owned. With a WASM URL configured (window.GB_BOTOOXML_WASM_URL or
 * <meta name="gb-botooxml-wasm-url">), it starts the real Worker transport and
 * exposes a fail-closed shadow bridge client. Without configuration or when
 * modules/Worker/WebAssembly are unavailable it stays inert and never touches
 * editor text, selection or save status.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory(root);
  else root.GBBotooxmlDocsHost = factory(root);
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";
  var MAX_URL_CHARS = 2048;
  function bridgeApi() { return root && root.GBBotooxmlBridge ? root.GBBotooxmlBridge : null; }
  function transportApi() { return root && root.GBBotooxmlWorkerTransport ? root.GBBotooxmlWorkerTransport : null; }
  function codeOf(error) {
    return error && typeof error.code === "string" && /^[a-z0-9-]+$/.test(error.code)
      ? error.code : "worker-unavailable";
  }
  function validWasmUrl(value) {
    return typeof value === "string" && value.length > 0 && value.length <= MAX_URL_CHARS &&
      !/[\u0000-\u001f]/.test(value);
  }
  function configuredWasmUrl(doc, options) {
    if (options && options.wasmUrl !== undefined && options.wasmUrl !== null) {
      return validWasmUrl(options.wasmUrl) ? options.wasmUrl : "";
    }
    if (validWasmUrl(root && root.GB_BOTOOXML_WASM_URL)) return root.GB_BOTOOXML_WASM_URL;
    try {
      var meta = doc && doc.querySelector ? doc.querySelector('meta[name="gb-botooxml-wasm-url"]') : null;
      var content = meta && typeof meta.getAttribute === "function" ? meta.getAttribute("content") : "";
      return validWasmUrl(content) ? content : "";
    } catch (_) { return ""; }
  }
  function plainText(article) {
    return article && typeof article.textContent === "string" ? article.textContent : "";
  }
  function selectionOffsets(article) {
    if (!article) return { start: 0, end: 0 };
    if (typeof root.getSelectionCharacterOffsets === "function") {
      try {
        var existing = root.getSelectionCharacterOffsets(article);
        if (existing && typeof existing.start === "number" && typeof existing.end === "number") {
          return { start: existing.start, end: existing.end };
        }
      } catch (_) {}
    }
    try {
      var doc = article.ownerDocument || (root && root.document);
      var win = doc && doc.defaultView;
      var sel = win && typeof win.getSelection === "function" ? win.getSelection() : null;
      if (!sel || sel.rangeCount === 0) return { start: 0, end: 0 };
      var range = sel.getRangeAt(0);
      if (!article.contains(range.startContainer) || !article.contains(range.endContainer)) {
        return { start: 0, end: 0 };
      }
      var pre = doc.createRange();
      pre.selectNodeContents(article);
      pre.setEnd(range.startContainer, range.startOffset);
      var start = pre.toString().length;
      pre.setEnd(range.endContainer, range.endOffset);
      return { start: start, end: pre.toString().length };
    } catch (_) { return { start: 0, end: 0 }; }
  }
  function copyFocus(focus) {
    return {
      nodeId: focus.nodeId, selectionStart: focus.selectionStart,
      selectionEnd: focus.selectionEnd, imeComposing: focus.imeComposing
    };
  }
  function sameFocus(left, right) {
    return !!left && !!right && left.nodeId === right.nodeId &&
      left.selectionStart === right.selectionStart &&
      left.selectionEnd === right.selectionEnd &&
      left.imeComposing === right.imeComposing;
  }
  function createHost(options) {
    var config = options || {};
    var doc = config.document || (root && root.document) || null;
    var win = config.window || root || {};
    var wasmUrl = configuredWasmUrl(doc, config);
    var state = {
      status: "disabled", errorCode: null, article: null, transport: null, client: null,
      imeComposing: false, lastKey: null, lastInputType: "", lastClipboard: "",
      lastFocus: { nodeId: 1, selectionStart: 0, selectionEnd: 0, imeComposing: false },
      counts: {}, articleCleanups: [], rootCleanups: [], disposed: false
    };
    var observer = null;
    function record(kind) { state.counts[kind] = (state.counts[kind] || 0) + 1; }
    function article() {
      if (state.article && state.article.isConnected !== false) return state.article;
      return doc && doc.querySelector ? doc.querySelector("article[contenteditable]") : null;
    }
    function captureFocus() {
      var offsets = selectionOffsets(article());
      var focus = {
        nodeId: 1, selectionStart: offsets.start,
        selectionEnd: offsets.end, imeComposing: state.imeComposing === true
      };
      state.lastFocus = copyFocus(focus);
      return focus;
    }
    function on(target, type, handler, bucket) {
      if (!target || typeof target.addEventListener !== "function") return;
      target.addEventListener(type, handler, false);
      bucket.push(function () {
        try { target.removeEventListener(type, handler, false); } catch (_) {}
      });
    }
    function runCleanups(cleanups) {
      for (var i = 0; i < cleanups.length; i += 1) {
        try { cleanups[i](); } catch (_) {}
      }
      cleanups.length = 0;
    }
    function snapshotFocus() {
      return article() ? captureFocus() : copyFocus(state.lastFocus);
    }
    function bindArticleEvents(target) {
      function bind(type, handler) { on(target, type, handler, state.articleCleanups); }
      bind("compositionstart", function () {
        state.imeComposing = true; record("compositionstart"); captureFocus();
      });
      bind("compositionupdate", function () { record("compositionupdate"); captureFocus(); });
      bind("compositionend", function () {
        state.imeComposing = false; record("compositionend"); captureFocus();
      });
      bind("beforeinput", function (event) {
        state.lastInputType = event && event.inputType ? String(event.inputType) : "";
        record("beforeinput"); captureFocus();
      });
      bind("input", function () { record("input"); captureFocus(); });
      bind("keydown", function (event) {
        state.lastKey = {
          key: event && event.key ? String(event.key) : "",
          code: event && event.code ? String(event.code) : "",
          ctrlKey: !!(event && event.ctrlKey), metaKey: !!(event && event.metaKey),
          altKey: !!(event && event.altKey), shiftKey: !!(event && event.shiftKey)
        };
        record("keydown"); captureFocus();
      });
      ["keyup", "focus", "blur", "select"].forEach(function (type) {
        bind(type, function () { record(type); captureFocus(); });
      });
      ["copy", "cut", "paste"].forEach(function (type) {
        bind(type, function () { state.lastClipboard = type; record(type); });
      });
    }
    function disposeBridge() {
      if (state.transport && typeof state.transport.dispose === "function") {
        try { state.transport.dispose(); } catch (_) {}
      }
      state.transport = null;
      state.client = null;
    }
    function detachArticle() {
      runCleanups(state.articleCleanups);
      disposeBridge();
      state.article = null;
    }
    function initBridge(target) {
      disposeBridge();
      state.errorCode = null;
      if (!wasmUrl) { state.status = "disabled"; return Promise.resolve(state.status); }
      var B = bridgeApi();
      var WT = transportApi();
      if (!B || typeof B.createClient !== "function" ||
          !WT || typeof WT.createWorkerTransport !== "function" ||
          typeof win.Worker !== "function" || typeof win.WebAssembly === "undefined") {
        state.status = "unavailable"; state.errorCode = "worker-unavailable";
        return Promise.resolve(state.status);
      }
      state.status = "initializing";
      var transport;
      try {
        var worker = new win.Worker("/suite/js/office-botooxml-worker.js");
        transport = WT.createWorkerTransport(worker, { timeoutMs: 8000 });
      } catch (error) {
        state.status = "failed"; state.errorCode = codeOf(error);
        return Promise.resolve(state.status);
      }
      state.transport = transport;
      var initialFocus = captureFocus();
      return transport.init({ wasmUrl: wasmUrl, text: plainText(target) }).then(function (initial) {
        if (state.disposed || state.article !== target) return "disposed";
        state.client = B.createClient({
          transport: transport, text: initial.text,
          revision: initial.revision, focus: initialFocus
        });
        state.status = "ready"; record("ready");
        return "ready";
      }, function (error) {
        if (state.disposed || state.article !== target) return "disposed";
        state.status = "failed"; state.errorCode = codeOf(error); record("failed");
        disposeBridge();
        return "failed";
      });
    }
    function attach(target) {
      if (!target || state.disposed || state.article === target) return;
      if (state.article) detachArticle();
      state.article = target;
      state.imeComposing = false;
      record("attach");
      bindArticleEvents(target);
      initBridge(target);
    }
    function rejectedResponse(reason) {
      var out = {
        protocolVersion: 1, opaqueId: "00000000000000000000000000000000",
        sequence: 0, documentRevision: 0,
        outcome: { kind: "rejected", code: reason || "worker-unavailable" },
        saveStatus: { kind: "not-saved" },
        hostFocus: snapshotFocus(), text: plainText(article())
      };
      if (state.client && typeof state.client.snapshot === "function") {
        var snap = state.client.snapshot();
        out.documentRevision = snap.revision;
        out.text = snap.text;
      }
      return out;
    }
    function dispatch(operation, opts) {
      var options = opts || {};
      if (!state.client || state.status !== "ready") {
        return Promise.resolve(rejectedResponse("worker-unavailable"));
      }
      var focus = captureFocus();
      var request = { focus: focus };
      if (operation === "edit") {
        request.startByte = options.startByte;
        request.endByte = options.endByte;
        request.replacement = options.replacement;
        if (options.compositionId !== undefined) request.compositionId = options.compositionId;
      }
      ["opaqueId", "sequence", "maxMemoryBytes"].forEach(function (key) {
        if (options[key] !== undefined) request[key] = options[key];
      });
      var call = operation === "edit" ? state.client.edit(request)
        : operation === "undo" ? state.client.undo(request) : state.client.rerender(request);
      return Promise.resolve(call).then(function (response) {
        if (response && sameFocus(response.hostFocus, focus) === false) {
          return rejectedResponse("revalidation-failed");
        }
        return response;
      }, function (error) { return rejectedResponse(codeOf(error)); });
    }
    function snapshot() {
      var current = article();
      var a11y = current ? {
        contenteditable: current.getAttribute("contenteditable"),
        ariaLabel: current.getAttribute("aria-label") || "",
        docId: current.dataset ? String(current.dataset.docId || "") : "",
        field: current.getAttribute("data-gb-field") || ""
      } : null;
      var bridge = null;
      if (state.client && typeof state.client.snapshot === "function") {
        var bridgeSnapshot = state.client.snapshot();
        bridge = {
          text: bridgeSnapshot.text, revision: bridgeSnapshot.revision,
          focus: copyFocus(bridgeSnapshot.focus)
        };
      }
      return {
        status: state.status, configured: !!wasmUrl, wasmUrl: wasmUrl,
        workerAvailable: !!(state.transport && typeof state.transport.process === "function"),
        errorCode: state.errorCode, focus: snapshotFocus(),
        lastFocus: copyFocus(state.lastFocus), imeComposing: state.imeComposing === true,
        lastKey: state.lastKey ? Object.assign({}, state.lastKey) : null,
        lastInputType: state.lastInputType, lastClipboard: state.lastClipboard,
        counts: Object.assign({}, state.counts), a11y: a11y, bridge: bridge
      };
    }
    function boot() {
      if (!doc || state.disposed) return;
      var target = article();
      if (target) attach(target);
      if (!observer && typeof win.MutationObserver === "function") {
        observer = new win.MutationObserver(function () {
          var found = article();
          if (found && found !== state.article) attach(found);
        });
        try { observer.observe(doc.documentElement || doc, { childList: true, subtree: true }); }
        catch (_) {}
      }
      on(doc, "selectionchange", function () {
        if (!article()) return;
        record("selectionchange"); captureFocus();
      }, state.rootCleanups);
      on(doc, "htmx:afterSwap", function (event) {
        var host = event && event.target;
        var found = host && host.querySelector
          ? host.querySelector("article[contenteditable]") : article();
        if (found) attach(found);
      }, state.rootCleanups);
      on(doc, "gb:deep-link", function () {
        var found = article();
        if (found) attach(found);
      }, state.rootCleanups);
    }
    function start() {
      if (!doc) return Promise.resolve("disabled");
      if (!wasmUrl) {
        state.status = "disabled";
        return Promise.resolve(state.status);
      }
      if (doc.readyState === "loading") on(doc, "DOMContentLoaded", boot, state.rootCleanups);
      else boot();
      return Promise.resolve(state.status);
    }
    function dispose() {
      state.disposed = true;
      if (observer && typeof observer.disconnect === "function") {
        try { observer.disconnect(); } catch (_) {}
      }
      observer = null;
      runCleanups(state.rootCleanups);
      runCleanups(state.articleCleanups);
      disposeBridge();
      state.article = null;
      state.status = "disposed";
    }
    return {
      start: start, attach: attach, dispose: dispose, snapshot: snapshot,
      captureFocus: captureFocus,
      edit: function (opts) { return dispatch("edit", opts); },
      undo: function (opts) { return dispatch("undo", opts); },
      rerender: function (opts) { return dispatch("rerender", opts); }
    };
  }
  var singleton = null;
  var exported = {
    createHost: createHost,
    get current() { return singleton; },
    snapshot: function () { return singleton ? singleton.snapshot() : null; },
    captureFocus: function () { return singleton ? singleton.captureFocus() : null; },
    edit: function (opts) {
      return singleton ? singleton.edit(opts) : Promise.resolve({
        outcome: { kind: "rejected", code: "worker-unavailable" },
        saveStatus: { kind: "not-saved" }
      });
    },
    boot: function (options) {
      if (singleton) return singleton;
      singleton = createHost(options);
      singleton.start();
      return singleton;
    }
  };
  if (typeof root.document !== "undefined" && root.document &&
      !root.GBBOTOXML_DOCS_HOST_NO_AUTOBOOT) {
    if (root.document.readyState === "loading") {
      root.document.addEventListener("DOMContentLoaded", function () {
        if (!singleton) exported.boot();
      });
    } else if (!singleton) exported.boot();
  }
  return exported;
});
