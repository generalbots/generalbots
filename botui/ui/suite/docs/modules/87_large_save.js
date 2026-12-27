"use strict";
(function (window) {
  var NS = window.DocsLarge;
  if (!NS) return;
  var S = (NS.Save = NS.Save || {});
  S.OP_OVERHEAD = 48;

  function opBytes(textLen) { return S.OP_OVERHEAD + Math.max(0, Math.floor(Number(textLen) || 0)); }
  S.opBytes = opBytes;

  function enqueue(state, blockId, textLen) {
    var op = { blockId: String(blockId || ""), bytes: opBytes(textLen) };
    var queue = Array.isArray(state.queue) ? state.queue.slice() : [];
    var found = -1;
    for (var i = 0; i < queue.length; i += 1) {
      if (queue[i].blockId === op.blockId) { found = i; break; }
    }
    if (found >= 0) queue[found] = op;
    else queue.push(op);
    state.queue = queue;
    return op;
  }
  S.enqueue = enqueue;

  function incrementalBytes(state) {
    return (state.queue || []).reduce(function (sum, op) { return sum + (Number(op.bytes) || 0); }, 0);
  }
  S.incrementalBytes = incrementalBytes;

  function setMode(state, mode) { state.mode = mode === "manual" ? "manual" : "automatic"; return state.mode; }
  S.setMode = setMode;
  function toggleMode(state) { return setMode(state, state.mode === "manual" ? "automatic" : "manual"); }
  S.toggleMode = toggleMode;

  function plan(state) {
    var queued = Array.isArray(state.queue) ? state.queue.length : 0;
    var kind = queued > 0 ? "incremental" : "full";
    var bytes = kind === "incremental" ? incrementalBytes(state) : Math.max(0, Number(state.fullBytes) || 0);
    var stale = String(state.etagSent) !== String(state.etag);
    var overCeiling = bytes > NS.CEILING_BYTES;
    var result = {
      kind: kind,
      bytes: bytes,
      queued: queued,
      stale: stale,
      overCeiling: overCeiling,
      ok: true,
      success: true,
      status: 200,
      code: null,
      // The large path is a local preview, never a Drive/package write.
      fidelity: "model_only",
      messageKey: "docs-large-save-ok",
      fallback: "Saved { $n } bytes"
    };
    if (stale) {
      result.ok = false;
      result.success = false;
      result.status = 409;
      result.code = "doc_save_conflict";
      result.fidelity = "not_written";
      result.messageKey = "docs-large-save-stale";
      result.fallback = "Stale save rejected — ETag mismatch, no data lost";
    } else if (overCeiling && kind === "full") {
      result.ok = false;
      result.success = false;
      result.status = 413;
      result.code = "office_payload_too_large";
      result.fidelity = "not_written";
      result.messageKey = "docs-large-save-413";
      result.fallback = "Document too large for full save — use incremental / split";
    } else if (overCeiling && kind === "incremental") {
      result.ok = false;
      result.success = false;
      result.status = 413;
      result.code = "office_payload_too_large";
      result.fidelity = "not_written";
      result.messageKey = "docs-large-save-inc-413";
      result.fallback = "Change batch too large — split it; nothing lost";
    }
    return result;
  }
  S.plan = plan;

  function commit(state, result) {
    if (!result || !result.ok) {
      return { ok: false, lostData: false, queueDepth: (state.queue || []).length, etag: state.etag };
    }
    if (result.kind === "incremental") state.queue = [];
    state.etag = NS.bumpEtag(state.etag);
    state.etagSent = state.etag;
    return { ok: true, lostData: false, queueDepth: (state.queue || []).length, etag: state.etag };
  }
  S.commit = commit;

  S.message = function (result) { return NS.tr(result.messageKey, result.fallback, { n: result.bytes }); };

  // #4685 — expose the same response shape the Docs/Office save routes emit so
  // large-save outcomes pass through the shared normalizer (including typed
  // refusal codes and recovery semantics) instead of inventing a private one.
  S.policyResponse = function (result) {
    var response = {
      id: typeof NS.docId === "function" ? NS.docId() : null,
      success: !!result.ok,
      status: result.status,
      fidelity: result.fidelity || (result.ok ? "model_only" : "not_written"),
      message: S.message(result)
    };
    if (result.code) response.code = result.code;
    return response;
  };

  S.outcome = function (result) {
    var response = S.policyResponse(result);
    var shared = window.GBOfficeOutcome;
    if (shared && typeof shared.normalize === "function") {
      var normalized = shared.normalize(response, { app: "docs" });
      normalized.status = result.status;
      normalized.largeKind = result.kind;
      normalized.degraded = typeof shared.isDegraded === "function"
        ? shared.isDegraded(normalized)
        : !normalized.ok;
      return normalized;
    }
    var fallbackReasons = {
      doc_save_conflict: "source_conflict",
      doc_save_version_conflict: "source_conflict",
      office_payload_too_large: "resource_limit"
    };
    return {
      kind: "save",
      ok: !!result.ok,
      id: response.id,
      target: null,
      fidelity: response.fidelity,
      reason: result.code ? fallbackReasons[result.code] || null : null,
      preserved: null,
      reemitted: null,
      warningCount: 0,
      warnings: [],
      patch: null,
      untouched: null,
      classification: null,
      message: response.message,
      filename: null,
      app: "docs",
      code: result.code || null,
      writeBackCode: null,
      calculation: null,
      status: result.status,
      largeKind: result.kind,
      degraded: !result.ok
    };
  };
})(typeof window !== "undefined" ? window : globalThis);
