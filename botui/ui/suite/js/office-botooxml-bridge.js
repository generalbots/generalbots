"use strict";
/*
 * #4711 — browser-side host shell for the bounded botooxml bridge protocol.
 *
 * Wire codec and validation live in office-botooxml-bridge-codec.js (backed by
 * office-botooxml-wire.js) and match botserver/crates/botooxml/src/bridge*.rs.
 * No WASM binary is fetched or assumed: callers inject a transport
 *   { process(requestBytes, focus) -> normalized GBR1 response }
 * around the worker/WASM ABI. A missing, throwing or malformed transport fails
 * closed: local text/revision/focus stay unchanged and save=not-saved.
 *
 * Host guards: opaque ids and per-id sequence, revision preflight, cancellation,
 * idempotent composition commits, duplicate envelope replay, host-owned focus
 * echo checks, stale-response rejection and server_revalidate_response parity.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(
      root,
      require("./office-botooxml-wire.js"),
      require("./office-botooxml-bridge-codec.js")
    );
  } else {
    root.GBBotooxmlBridge = factory(root, root.GBBotooxmlWire, root.GBBotooxmlBridgeCodec);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root, wire, codec) {
  "use strict";
  if (!wire || !codec) {
    throw new Error("office-botooxml-bridge requires office-botooxml-wire.js and office-botooxml-bridge-codec.js");
  }
  var PROTOCOL_VERSION = codec.PROTOCOL_VERSION;
  var MAX_BRIDGE_MESSAGE_BYTES = codec.MAX_BRIDGE_MESSAGE_BYTES;
  var MAX_DOCUMENT_BYTES = codec.MAX_DOCUMENT_BYTES;
  var MAX_SAFE = wire.MAX_SAFE;
  var MAX_PROCESSED = 256;
  var BridgeError = codec.BridgeError;
  var integer = wire.integer;
  var utf8Encode = codec.utf8Encode;
  var hexEncode = codec.hexEncode;
  var opaqueIdHex = codec.opaqueIdHex;
  var normalizeFocus = codec.normalizeFocus;
  var copyFocus = wire.copyFocus;
  var codeOf = wire.codeOf;

  function createClient(options) {
    var config = options || {};
    var transport = config.transport || config.worker || null;
    var text = config.text === undefined ? "" : String(config.text);
    if (utf8Encode(text).length > MAX_DOCUMENT_BYTES) throw new BridgeError("too-large");
    var revision = config.revision === undefined ? 0 : integer(config.revision, MAX_SAFE);
    var focus = normalizeFocus(config.focus);
    var defaultBudget = config.maxMemoryBytes === undefined
      ? MAX_BRIDGE_MESSAGE_BYTES
      : integer(config.maxMemoryBytes, MAX_SAFE);
    var lastSequence = Object.create(null);
    var processed = Object.create(null);
    var processedOrder = [];
    var cancelled = Object.create(null);
    var committedCompositions = Object.create(null);
    var needsReconcile = false;
    var queue = Promise.resolve();

    function remember(envelope, appliedChanged) {
      var key = envelope.opaqueId + "|" + envelope.sequence;
      if (!processed[key]) {
        processedOrder.push(key);
        if (processedOrder.length > MAX_PROCESSED) delete processed[processedOrder.shift()];
      }
      processed[key] = { appliedChanged: appliedChanged === true };
    }

    function response(envelope, outcome, responseFocus, responseText, responseRevision) {
      return {
        protocolVersion: PROTOCOL_VERSION,
        opaqueId: envelope.opaqueId,
        sequence: envelope.sequence,
        documentRevision: responseRevision,
        outcome: outcome,
        saveStatus: { kind: "not-saved" },
        hostFocus: copyFocus(responseFocus),
        text: responseText
      };
    }

    function rejected(envelope, code, responseFocus) {
      return response(
        envelope,
        { kind: "rejected", code: code },
        responseFocus || focus,
        text,
        revision
      );
    }

    function newOpaqueId() {
      if (typeof config.createOpaqueId === "function") {
        return opaqueIdHex(config.createOpaqueId());
      }
      if (root && root.crypto && typeof root.crypto.getRandomValues === "function") {
        var bytes = new Uint8Array(16);
        root.crypto.getRandomValues(bytes);
        return hexEncode(bytes);
      }
      throw new BridgeError("invalid-opaque-id");
    }

    function prepare(operation, opts) {
      var id = opaqueIdHex(opts.opaqueId === undefined ? newOpaqueId() : opts.opaqueId);
      var previousLast = lastSequence[id];
      var sequence;
      if (opts.sequence !== undefined) sequence = integer(opts.sequence, MAX_SAFE);
      else sequence = previousLast === undefined ? 1 : previousLast + 1;
      if (sequence > MAX_SAFE) throw new BridgeError("malformed-encoding");
      var envelope = {
        protocolVersion: opts.protocolVersion === undefined ? PROTOCOL_VERSION : opts.protocolVersion,
        opaqueId: id,
        documentRevision: revision,
        sequence: sequence,
        maxMemoryBytes: opts.maxMemoryBytes === undefined ? defaultBudget : opts.maxMemoryBytes,
        operation: operation
      };
      var bytes = utf8Encode(codec.encodeEnvelopeText(envelope));
      if (previousLast === undefined || sequence > previousLast) lastSequence[id] = sequence;
      return { envelope: envelope, bytes: bytes, previousLast: previousLast };
    }

    function execute(prepared, sentFocus) {
      var envelope = prepared.envelope;
      if (envelope.protocolVersion !== PROTOCOL_VERSION) {
        return rejected(envelope, "unsupported-protocol", sentFocus);
      }
      if (envelope.maxMemoryBytes === 0) {
        return rejected(envelope, "invalid-memory-budget", sentFocus);
      }
      if (cancelled[envelope.opaqueId]) {
        return response(envelope, { kind: "cancelled" }, sentFocus, text, revision);
      }
      if (prepared.previousLast !== undefined && envelope.sequence < prepared.previousLast) {
        return rejected(envelope, "stale-sequence", sentFocus);
      }
      var key = envelope.opaqueId + "|" + envelope.sequence;
      if (processed[key]) {
        return response(
          envelope,
          { kind: "duplicate", alreadyApplied: processed[key].appliedChanged },
          sentFocus,
          text,
          revision
        );
      }
      if (envelope.documentRevision !== revision) {
        return rejected(envelope, "stale-revision", sentFocus);
      }
      var operation = envelope.operation;
      if (operation.type === "edit" && operation.compositionId !== null &&
          committedCompositions[String(operation.compositionId)]) {
        var duplicate = { kind: "duplicate-composition", compositionId: operation.compositionId };
        remember(envelope, false);
        return response(envelope, duplicate, sentFocus, text, revision);
      }
      if (!transport || typeof transport.process !== "function") {
        return rejected(envelope, "worker-unavailable", sentFocus);
      }
      var beforeText = text;
      var beforeRevision = revision;
      var processCall = Promise.resolve();
      if (needsReconcile && typeof transport.reconcile === "function") {
        processCall = processCall.then(function () {
          return transport.reconcile(text, revision);
        }).then(function () { needsReconcile = false; });
      }
      return processCall.then(function () {
        return transport.process(prepared.bytes, copyFocus(sentFocus));
      }).then(function (raw) {
        if (cancelled[envelope.opaqueId]) {
          return response(envelope, { kind: "cancelled" }, sentFocus, text, revision);
        }
        var decoded;
        try {
          decoded = codec.decodeResponse(raw);
        } catch (error) {
          return rejected(envelope, "revalidation-failed", sentFocus);
        }
        var checked = codec.revalidateResponse(beforeText, envelope, decoded);
        if (!checked.ok) return rejected(envelope, checked.code, sentFocus);
        if (text !== beforeText || revision !== beforeRevision) {
          return rejected(envelope, "stale-response", sentFocus);
        }
        var echo = decoded.hostFocus;
        if (echo.nodeId !== sentFocus.nodeId ||
            echo.selectionStart !== sentFocus.selectionStart ||
            echo.selectionEnd !== sentFocus.selectionEnd ||
            echo.imeComposing !== sentFocus.imeComposing) {
          return rejected(envelope, "revalidation-failed", sentFocus);
        }
        var applying = decoded.outcome.kind === "applied" && decoded.outcome.changed === true;
        if (!applying && (decoded.text !== beforeText || decoded.documentRevision !== beforeRevision)) {
          return rejected(envelope, "revalidation-failed", sentFocus);
        }
        if (applying) {
          text = decoded.text;
          revision = decoded.documentRevision;
          if (operation.type === "edit" && operation.compositionId !== null) {
            committedCompositions[String(operation.compositionId)] = true;
          }
        }
        if (decoded.outcome.kind === "applied" ||
            decoded.outcome.kind === "rendered" ||
            decoded.outcome.kind === "duplicate-composition" ||
            (decoded.outcome.kind === "rejected" &&
             ["malformed-encoding", "unsupported-operation", "memory-limit", "too-large",
              "invalid-text-range", "not-a-char-boundary", "nothing-to-undo"]
               .indexOf(decoded.outcome.code) >= 0)) {
          remember(envelope, applying);
        }
        return {
          protocolVersion: PROTOCOL_VERSION,
          opaqueId: envelope.opaqueId,
          sequence: envelope.sequence,
          documentRevision: decoded.documentRevision,
          outcome: decoded.outcome,
          saveStatus: { kind: "not-saved" },
          hostFocus: copyFocus(sentFocus),
          text: decoded.text
        };
      }, function () {
        if (cancelled[envelope.opaqueId]) {
          return response(envelope, { kind: "cancelled" }, sentFocus, text, revision);
        }
        return rejected(envelope, "worker-unavailable", sentFocus);
      });
    }

    function dispatch(operation, options) {
      var opts = options || {};
      var sentFocus = focus;
      try {
        if (opts.focus !== undefined) focus = normalizeFocus(opts.focus);
        sentFocus = copyFocus(focus);
        var prepared = prepare(operation, opts);
        var run = queue.then(function () {
          try {
            return execute(prepared, sentFocus);
          } catch (error) {
            return rejected(prepared.envelope, codeOf(error), sentFocus);
          }
        });
        queue = run.then(function () {}, function () {});
        return run;
      } catch (error) {
        var fallbackId = "00000000000000000000000000000000";
        var fallbackSequence = 0;
        try { fallbackId = opaqueIdHex(opts.opaqueId); } catch (_) {}
        try { fallbackSequence = integer(opts.sequence, MAX_SAFE); } catch (_) {}
        return Promise.resolve(response(
          { opaqueId: fallbackId, sequence: fallbackSequence },
          { kind: "rejected", code: codeOf(error) },
          sentFocus,
          text,
          revision
        ));
      }
    }

    return {
      edit: function (options) {
        var opts = options || {};
        return dispatch({
          type: "edit",
          startByte: opts.startByte,
          endByte: opts.endByte,
          replacement: opts.replacement,
          compositionId: opts.compositionId === undefined ? null : opts.compositionId
        }, opts);
      },
      undo: function (options) { return dispatch({ type: "undo" }, options || {}); },
      rerender: function (options) { return dispatch({ type: "rerender" }, options || {}); },
      cancel: function (opaqueId) {
        var id = opaqueIdHex(opaqueId);
        cancelled[id] = true;
        needsReconcile = true;
        if (transport && typeof transport.cancel === "function") {
          try { transport.cancel(id); } catch (_) {}
        }
        return id;
      },
      snapshot: function () {
        return { text: text, revision: revision, focus: copyFocus(focus) };
      },
      isWorkerAvailable: function () {
        return !!(transport && typeof transport.process === "function");
      }
    };
  }

  var api = {};
  Object.keys(wire).forEach(function (key) { api[key] = wire[key]; });
  Object.keys(codec).forEach(function (key) { api[key] = codec[key]; });
  api.createClient = createClient;
  api.createHost = createClient;
  return api;
});
