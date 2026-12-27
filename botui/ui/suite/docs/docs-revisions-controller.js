"use strict";
/*
 * #4830 — preview/write controller for pending DOCX text revisions.
 * Preview views run through the shipped Worker + botooxml.wasm; when the
 * worker is disabled or unavailable the controller uses the authorized server
 * preview endpoint. Preview results never report a successful save, and a
 * late response is ignored when the selection or revision snapshot moved on.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory(root);
  else root.GBDocsRevisionsController = factory(root);
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  function codec() {
    return root.GBDocsRevisionsCodec ||
      (typeof require === "function" ? require("./docs-revisions-codec.js") : null);
  }
  function createController(options) {
    var config = options || {};
    var network = root.GBDocsRevisionsNetwork ||
      (typeof require === "function" ? require("./docs-revisions-network.js") : null) || {};
    var fetchJson = config.fetchJson || network.defaultFetchJson;
    var workerFactory = config.workerFactory === undefined
      ? network.defaultWorkerFactory : config.workerFactory;
    var timeoutMs = config.timeoutMs || 4000;
    var docId = String(config.docId || "");
    var state = {
      docId: docId, version: 0, view: config.view || "markup", document: null,
      preview: { originalText: "", finalText: "", runs: [], pendingRevisions: [], droppedRevisions: [] },
      status: docId ? "idle" : "no-document", errorCode: null, workerState: "idle",
      fallback: false, saveStatus: "not-saved", selection: config.selection || { paragraph: 0, start: 0, end: 0 },
      serial: 0, revisionToken: 0, lastIgnoredLate: false, inputsPreserved: true, pendingWrite: false
    };
    var worker = null;
    var pending = Object.create(null);
    var nextRequest = 1;
    var listeners = [];

    function snapshot() {
      return {
        docId: state.docId, version: state.version, view: state.view, status: state.status,
        errorCode: state.errorCode, workerState: state.workerState, fallback: state.fallback,
        saveStatus: state.saveStatus, selection: Object.assign({}, state.selection),
        preview: {
          originalText: state.preview.originalText, finalText: state.preview.finalText,
          runs: state.preview.runs.slice(), pendingRevisions: state.preview.pendingRevisions.slice(),
          droppedRevisions: state.preview.droppedRevisions.slice()
        },
        document: state.document, serial: state.serial, revisionToken: state.revisionToken,
        lastIgnoredLate: state.lastIgnoredLate, inputsPreserved: state.inputsPreserved,
        pendingWrite: state.pendingWrite
      };
    }
    function notify() {
      var value = snapshot();
      listeners.forEach(function (listener) { try { listener(value); } catch (_) {} });
      if (typeof config.onChange === "function") { try { config.onChange(value); } catch (_) {} }
    }
    function subscribe(listener) {
      if (typeof listener !== "function") return function () {};
      listeners.push(listener);
      return function () {
        listeners = listeners.filter(function (item) { return item !== listener; });
      };
    }
    function currentToken() {
      var sel = state.selection;
      return [state.docId, state.version, state.view, state.revisionToken,
        sel.paragraph, sel.start, sel.end].join("|");
    }
    function workerReject(reason) {
      var error = new Error(reason || "worker-unavailable");
      if (worker && typeof worker.terminate === "function") {
        try { worker.terminate(); } catch (_) {}
      }
      worker = null;
      Object.keys(pending).forEach(function (key) {
        var entry = pending[key];
        delete pending[key];
        if (entry.timer) clearTimeout(entry.timer);
        try { entry.reject(error); } catch (_) {}
      });
      state.workerState = "failed";
      state.errorCode = reason || "worker-unavailable";
    }
    function onWorkerMessage(event) {
      var data = event && event.data !== undefined ? event.data : event;
      if (!data || typeof data !== "object") return;
      var entry = pending[data.requestId];
      if (!entry) return;
      delete pending[data.requestId];
      if (entry.timer) clearTimeout(entry.timer);
      if (data.type === "gb-revision-init-ok") {
        state.workerState = "ready";
        entry.resolve(true);
      } else if (data.type === "gb-revision-error") {
        entry.reject(new Error(data.code || "worker-unavailable"));
      } else if (data.type === "gb-revision-result") {
        entry.resolve(data.output);
      }
    }
    function requestWorker(message, kind) {
      var requestId = "gr-" + nextRequest;
      nextRequest += 1;
      return new Promise(function (resolve, reject) {
        var timer = setTimeout(function () {
          var entry = pending[requestId];
          if (!entry) return;
          delete pending[requestId];
          reject(new Error("worker-timeout"));
        }, timeoutMs);
        pending[requestId] = { resolve: resolve, reject: reject, timer: timer, kind: kind };
        try {
          if (!worker) throw new Error("worker-unavailable");
          worker.postMessage(Object.assign({ requestId: requestId }, message));
        } catch (error) {
          delete pending[requestId];
          clearTimeout(timer);
          reject(error);
        }
      });
    }
    function ensureWorker() {
      if (state.workerState === "ready" && worker) return Promise.resolve(true);
      if (state.workerState === "disabled") return Promise.reject(new Error("worker-disabled"));
      if (!worker) {
        var created = null;
        try { created = workerFactory ? workerFactory() : null; } catch (_) { created = null; }
        if (!created || typeof created.postMessage !== "function") {
          state.workerState = "unavailable";
          state.errorCode = "worker-unavailable";
          return Promise.reject(new Error("worker-unavailable"));
        }
        worker = created;
        if (typeof worker.addEventListener === "function") {
          worker.addEventListener("message", onWorkerMessage);
        } else {
          worker.onmessage = onWorkerMessage;
        }
      }
      state.workerState = "initializing";
      return requestWorker({ type: "gb-revision-init", wasmUrl: config.wasmUrl }, "init")
        .then(function () { return true; }, function (error) {
          workerReject(error && error.message ? error.message : "worker-unavailable");
          throw error;
        });
    }
    function disableWorker() {
      workerReject("worker-disabled");
      state.workerState = "disabled";
      state.errorCode = null;
      state.serial += 1;
    }
    function applyPreviewResult(result, token, serial) {
      if (serial !== state.serial || token !== currentToken()) {
        state.lastIgnoredLate = true;
        notify();
        return false;
      }
      state.preview = {
        originalText: result.originalText,
        finalText: result.finalText,
        runs: result.runs || [],
        pendingRevisions: result.pendingRevisions || [],
        droppedRevisions: result.droppedRevisions || []
      };
      state.status = "preview-ready";
      state.errorCode = null;
      state.saveStatus = "not-saved";
      notify();
      return true;
    }
    function paragraphFor(selection) {
      var model = state.document;
      if (!model || !Array.isArray(model.paragraphs) || !model.paragraphs.length) return null;
      var index = selection && typeof selection.paragraph === "number" ? selection.paragraph : 0;
      if (!model.paragraphs[index]) index = 0;
      return model.paragraphs[index];
    }
    function resolveWithServer(view, serial) {
      if (!state.docId) {
        state.status = "no-document";
        notify();
        return Promise.resolve(snapshot());
      }
      return fetchJson("GET", "/api/docs/" + encodeURIComponent(state.docId) +
        "/revisions?view=" + encodeURIComponent(view)).then(function (payload) {
        if (serial !== state.serial) {
          state.lastIgnoredLate = true;
          notify();
          return snapshot();
        }
        if (payload && typeof payload.version === "number") state.version = payload.version;
        var revisions = payload && payload.revisions ? payload.revisions : null;
        if (revisions) {
          state.preview = {
            originalText: String(revisions.original_text || ""),
            finalText: String(revisions.final_text || ""),
            runs: [],
            pendingRevisions: (revisions.pending || []).map(function (item) { return item.revision_id; }),
            droppedRevisions: []
          };
          if (!state.document || view === "markup") {
            state.document = Object.assign({}, revisions);
          } else {
            state.document = Object.assign({}, state.document, {
              pending: revisions.pending || state.document.pending
            });
          }
        }
        state.fallback = true;
        state.status = "preview-server";
        state.errorCode = null;
        state.saveStatus = "not-saved";
        notify();
        return snapshot();
      }).catch(function (error) {
        if (serial !== state.serial) {
          state.lastIgnoredLate = true;
          notify();
          return snapshot();
        }
        state.status = "unavailable";
        state.errorCode = error && error.message ? error.message : "preview-unavailable";
        state.saveStatus = "not-saved";
        state.inputsPreserved = true;
        notify();
        return snapshot();
      });
    }
    function workerPreview(request, serial, token) {
      return ensureWorker().then(function () {
        return requestWorker({ type: "gb-revision-resolve", input: request, wasmUrl: config.wasmUrl }, "resolve");
      }).then(function (output) {
        if (serial !== state.serial || token !== currentToken()) {
          state.lastIgnoredLate = true;
          notify();
          return { stale: true };
        }
        return { decoded: codec().decodeResult(output) };
      }, function (error) {
        if (state.workerState !== "disabled" && state.workerState !== "unavailable") {
          state.workerState = "failed";
        }
        state.errorCode = error && error.message ? error.message : "worker-unavailable";
        return { error: state.errorCode };
      });
    }
    function resolveView(view, selection) {
      if (view) state.view = view;
      if (selection) state.selection = Object.assign({}, state.selection, selection);
      state.serial += 1;
      var serial = state.serial;
      var token = currentToken();
      var paragraph = paragraphFor(state.selection);
      var c = codec();
      if (!paragraph || !c || typeof paragraph.markup_text !== "string") {
        return resolveWithServer(state.view, serial);
      }
      var request;
      try {
        request = c.encodeRequest({
          runs: paragraph.runs || [],
          selectionStart: state.selection.start || 0,
          selectionEnd: state.selection.end || 0,
          action: { type: "view", view: state.view }
        });
      } catch (_) {
        return resolveWithServer(state.view, serial);
      }
      return workerPreview(request, serial, token).then(function (outcome) {
        if (outcome.error || (outcome.decoded && !outcome.decoded.ok)) {
          return resolveWithServer(state.view, serial);
        }
        if (outcome.stale) return snapshot();
        state.fallback = false;
        applyPreviewResult(outcome.decoded, token, serial);
        return snapshot();
      });
    }
    function resolveDecision(revisionId, kind, decision, selection) {
      if (!state.docId || !revisionId) return Promise.resolve({ ok: false, error: "invalid-state" });
      state.serial += 1;
      var serial = state.serial;
      var token = currentToken();
      var paragraph = paragraphFor(selection || state.selection);
      var c = codec();
      if (!paragraph || !c) return Promise.resolve({ ok: false, error: "worker-unavailable" });
      var request;
      try {
        request = c.encodeRequest({
          runs: paragraph.runs || [],
          selectionStart: (selection && selection.start) || 0,
          selectionEnd: (selection && selection.end) || 0,
          action: { type: "decide", kind: kind, decision: decision, revisionId: String(revisionId) }
        });
      } catch (_) {
        return Promise.resolve({ ok: false, error: "invalid-encoding" });
      }
      return workerPreview(request, serial, token).then(function (outcome) {
        if (outcome.stale) return { ok: false, error: "stale-response" };
        if (outcome.error || !outcome.decoded) {
          state.status = "unavailable";
          state.saveStatus = "not-saved";
          state.errorCode = outcome.error || "worker-unavailable";
          notify();
          return { ok: false, error: state.errorCode };
        }
        var decoded = outcome.decoded;
        if (!decoded.ok) {
          state.errorCode = decoded.error;
          state.status = "refused";
          state.saveStatus = "not-saved";
          notify();
          return { ok: false, error: decoded.error };
        }
        state.preview = {
          originalText: decoded.originalText,
          finalText: decoded.finalText,
          runs: decoded.runs || [],
          pendingRevisions: decoded.pendingRevisions || [],
          droppedRevisions: decoded.droppedRevisions || []
        };
        state.status = "decision-preview";
        state.errorCode = null;
        state.saveStatus = "not-saved";
        notify();
        return { ok: true, dropped: decoded.droppedRevisions.slice(), pending: decoded.pendingRevisions.slice(), saveStatus: "not-saved" };
      });
    }
    function load(view) {
      if (!state.docId) {
        state.status = "no-document";
        notify();
        return Promise.resolve(snapshot());
      }
      state.status = "loading";
      notify();
      return fetchJson("GET", "/api/docs/" + encodeURIComponent(state.docId) +
        "/revisions?view=markup").then(function (payload) {
        var revisions = payload && payload.revisions ? payload.revisions : null;
        if (!revisions) throw new Error("invalid-response");
        state.version = typeof payload.version === "number" ? payload.version : 0;
        state.document = revisions;
        state.revisionToken += 1;
        state.status = "loaded";
        notify();
        return resolveView(view || state.view, state.selection);
      }).catch(function (error) {
        state.status = "unavailable";
        state.errorCode = error && error.message ? error.message : "load-failed";
        state.saveStatus = "not-saved";
        state.inputsPreserved = true;
        notify();
        return snapshot();
      });
    }
    function applyWriteResponse(response) {
      if (!response || response.id !== state.docId) return false;
      if (typeof response.version === "number") state.version = response.version;
      if (response.revisions) {
        state.document = response.revisions;
        state.revisionToken += 1;
      }
      state.saveStatus = response.changed ? "saved" : "not-saved";
      state.status = response.changed ? "saved" : "unchanged";
      state.errorCode = null;
      notify();
      return true;
    }
    function decide(revisionId, kind, decision, selection) {
      if (!state.docId || !revisionId || state.pendingWrite) {
        return Promise.resolve({ ok: false, error: "invalid-state" });
      }
      state.pendingWrite = true;
      state.saveStatus = "not-saved";
      notify();
      var body = {
        revision_id: String(revisionId),
        kind: String(kind),
        decision: String(decision),
        expected_version: state.version
      };
      if (selection && selection.valid) {
        body.selection_start = selection.start;
        body.selection_end = selection.end;
      }
      return fetchJson("POST", "/api/docs/" + encodeURIComponent(state.docId) +
        "/revisions/decide", body).then(function (response) {
        state.pendingWrite = false;
        var applied = applyWriteResponse(response);
        return { ok: applied, changed: !!(response && response.changed), version: state.version };
      }).catch(function (error) {
        state.pendingWrite = false;
        state.saveStatus = "not-saved";
        state.status = "refused";
        state.errorCode = error && error.message ? error.message : "not-saved";
        state.inputsPreserved = true;
        notify();
        return { ok: false, error: state.errorCode };
      });
    }
    function track(paragraph, start, end, replacement) {
      if (!state.docId || state.pendingWrite) {
        return Promise.resolve({ ok: false, error: "invalid-state" });
      }
      state.pendingWrite = true;
      state.saveStatus = "not-saved";
      notify();
      return fetchJson("POST", "/api/docs/" + encodeURIComponent(state.docId) +
        "/revisions/track", {
        paragraph: paragraph, start: start, end: end,
        replacement: String(replacement), expected_version: state.version
      }).then(function (response) {
        state.pendingWrite = false;
        var applied = applyWriteResponse(response);
        return { ok: applied, changed: !!(response && response.changed), version: state.version };
      }).catch(function (error) {
        state.pendingWrite = false;
        state.saveStatus = "not-saved";
        state.status = "refused";
        state.errorCode = error && error.message ? error.message : "not-saved";
        state.inputsPreserved = true;
        notify();
        return { ok: false, error: state.errorCode };
      });
    }
    function dispose() {
      disableWorker();
      listeners = [];
    }
    return {
      state: snapshot, subscribe: subscribe, load: load, resolveView: resolveView,
      resolveDecision: resolveDecision, decide: decide, track: track,
      disableWorker: disableWorker, dispose: dispose,
      token: currentToken, _notify: notify, _applyPreviewResult: applyPreviewResult
    };
  }
  return { createController: createController };
});
