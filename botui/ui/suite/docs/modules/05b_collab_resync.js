"use strict";
/*
 * #3716 — reconnect and explicit-resync catch-up for Docs.
 *
 * Live edits are deltas on the collaboration socket, so a client that was
 * offline (or whose socket lagged behind the room buffer) never receives the
 * deltas it missed. On reconnect and on the server's explicit `resync` frame
 * we read the authoritative body once and fold it into the editor:
 *  - unchanged local body adopts the remote body;
 *  - local edits are three-way merged with the conflict guard before painting;
 *  - both views stay intact because a conflicting block keeps both revisions.
 */
(function (window) {
  var inFlight = null;
  var inFlightId = "";

  function usableId(id) {
    return typeof id === "string" && id !== "" && id !== "current" &&
      /^[A-Za-z0-9_.-]+$/.test(id);
  }

  function authHeaders() {
    var headers = {};
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      return window.GBSecurity.buildAuthHeaders(headers);
    }
    var token = "";
    try {
      if (window.GBSession && typeof window.GBSession.token === "function") {
        token = window.GBSession.token() || "";
      }
    } catch (_) { token = ""; }
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function loadRemoteDoc(id) {
    var request = typeof window.docsWriteRequest === "function"
      ? window.docsWriteRequest
      : (typeof window.fetch === "function" ? window.fetch.bind(window) : null);
    if (!request) return Promise.resolve(null);
    var url = "/api/docs/load?id=" + encodeURIComponent(id);
    return Promise.resolve(request(url, {
      method: "GET",
      headers: authHeaders(),
      credentials: "same-origin"
    })).then(function (response) {
      return response && response.ok ? response.json() : null;
    }).catch(function () { return null; });
  }

  function sanitize(html) {
    if (typeof window.docsSanitizeHtml === "function") return window.docsSanitizeHtml(html);
    if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
    return String(html == null ? "" : html);
  }

  function articleFor(id) {
    var article = document.querySelector("article[contenteditable]");
    if (!article || !article.dataset) return null;
    var mounted = String(article.dataset.docId || "");
    if (!mounted || mounted !== String(id)) return null;
    if (typeof window.docsIsBlankDocUnsaved === "function" &&
        window.docsIsBlankDocUnsaved(article)) return null;
    return article;
  }

  function applyBody(article, html) {
    var before = String(article.innerHTML == null ? "" : article.innerHTML);
    var next = sanitize(html);
    if (next === before) return false;
    var caret = typeof getCaretCharacterOffsetWithin === "function"
      ? getCaretCharacterOffsetWithin(article)
      : 0;
    article.dataset.suppressRemote = "1";
    try {
      article.innerHTML = next;
      try {
        if (typeof setCaretPosition === "function") {
          setCaretPosition(article, Math.min(caret, String(article.textContent || "").length));
        }
      } catch (_) { /* caret restoration is best effort */ }
      if (typeof docsNoteTextLength === "function") {
        docsNoteTextLength(article, String(article.textContent || "").length);
      }
    } finally {
      article.dataset.suppressRemote = "";
    }
    if (typeof updatePageCount === "function") updatePageCount();
    if (window.DocsNav && typeof window.DocsNav.markEditorStale === "function") {
      window.DocsNav.markEditorStale("remote-resync");
    }
    return true;
  }

  function applyTitle(id, title) {
    if (typeof title !== "string" || !title.trim()) return;
    var writes = window.docsWrites;
    var pending = writes && typeof writes.get === "function" ? writes.get(id) : null;
    if (pending && pending.title !== undefined) return;
    if (typeof window.docsApplyDocumentTitle === "function") {
      window.docsApplyDocumentTitle(title, id);
    }
  }

  function mergeState(id, article, localBody, doc) {
    var guard = window.DocsConflictGuard;
    if (!guard || typeof guard.reconcile !== "function" || typeof guard.state !== "function") {
      // Without the conflict guard we cannot prove what was local-only. Paint
      // the authoritative body only when the editor holds no independent base.
      if (article.dataset.serverBase !== "1") return Promise.resolve({
        body: localBody,
        expectedVersion: null,
        merged: false,
        conflicts: []
      });
      return Promise.resolve({
        body: String(doc.content == null ? "" : doc.content),
        expectedVersion: typeof doc.version === "number" ? doc.version : null,
        merged: true,
        conflicts: []
      });
    }
    var state = guard.state(id);
    if ((state.baseVersion === null || state.baseVersion === undefined) &&
        article.dataset.serverVersion !== undefined && article.dataset.serverVersion !== "") {
      var parsed = Number(article.dataset.serverVersion);
      if (isFinite(parsed) && parsed >= 0) state.baseVersion = parsed;
    }
    if (!state.baseContent && article.dataset.serverBase === "1" &&
        localBody === String(article.innerHTML || "") && !(window.docsWrites && window.docsWrites.get(id))) {
      state.baseContent = localBody;
    }
    return Promise.resolve(guard.reconcile(
      id,
      {},
      localBody,
      function () { return Promise.resolve(doc); },
      { preflight: true }
    ));
  }

  function catchUp(id) {
    if (!usableId(id)) return Promise.resolve({ ok: false, skipped: "invalid" });
    if (inFlight && inFlightId === id) return inFlight;
    var article = articleFor(id);
    if (!article) return Promise.resolve({ ok: false, skipped: "no-article" });
    var promise = loadRemoteDoc(id).then(function (doc) {
      if (!doc) return { ok: false, skipped: "no-doc" };
      if (doc.doc && typeof doc.doc === "object") doc = doc.doc;
      if (typeof doc.content !== "string") return { ok: false, skipped: "no-content" };
      var current = articleFor(id);
      if (!current) return { ok: false, skipped: "stale" };
      var localBody = String(current.innerHTML == null ? "" : current.innerHTML);
      return mergeState(id, current, localBody, doc).then(function (prepared) {
        if (!prepared) return { ok: false };
        var body = prepared.body !== undefined ? prepared.body : localBody;
        var changed = applyBody(current, body);
        if (typeof doc.version === "number") {
          current.dataset.serverVersion = String(doc.version);
          current.dataset.serverBase = "1";
        }
        applyTitle(id, doc.title);
        return {
          ok: true,
          changed: changed,
          merged: !!prepared.merged,
          conflicts: prepared.conflicts ? prepared.conflicts.length : 0
        };
      });
    }).catch(function () { return { ok: false }; });
    inFlight = promise;
    inFlightId = id;
    promise.then(function () {
      if (inFlight === promise) {
        inFlight = null;
        inFlightId = "";
      }
    }, function () {
      if (inFlight === promise) {
        inFlight = null;
        inFlightId = "";
      }
    });
    return promise;
  }

  window.DocsCollabResync = {
    catchUp: catchUp,
    loadRemoteDoc: loadRemoteDoc,
    applyBody: applyBody
  };
  window.docsCollabCatchUp = catchUp;
})(typeof window !== "undefined" ? window : globalThis);
