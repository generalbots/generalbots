"use strict";
/*
 * #4711 — bounded GBR1 envelope/response codec matching botooxml's
 * bridge_codec.rs, bridge_ops.rs and normalize_response(). The wire module
 * owns strict UTF-8/hex/opaque-id/focus validation. No WASM binary or worker
 * availability is assumed here.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(require("./office-botooxml-wire.js"));
  } else {
    root.GBBotooxmlBridgeCodec = factory(root.GBBotooxmlWire);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (wire) {
  "use strict";
  if (!wire) throw new Error("office-botooxml-bridge-codec requires office-botooxml-wire.js");
  var PROTOCOL_VERSION = wire.PROTOCOL_VERSION;
  var MAX_BRIDGE_MESSAGE_BYTES = wire.MAX_BRIDGE_MESSAGE_BYTES;
  var MAX_OUTPUT_BYTES = wire.MAX_OUTPUT_BYTES;
  var MAX_DOCUMENT_BYTES = wire.MAX_DOCUMENT_BYTES;
  var MAX_SAFE = wire.MAX_SAFE;
  var BridgeError = wire.BridgeError;
  var codeOf = wire.codeOf;
  var integer = wire.integer;
  var parseUint = wire.parseUint;
  var utf8Encode = wire.utf8Encode;
  var utf8Decode = wire.utf8Decode;
  var asBytes = wire.asBytes;
  var hexEncode = wire.hexEncode;
  var hexDecode = wire.hexDecode;
  var opaqueIdHex = wire.opaqueIdHex;
  var normalizeFocus = wire.normalizeFocus;
  var focusString = wire.focusString;
  var parseFocusString = wire.parseFocusString;

  function outcomeString(outcome) {
    if (!outcome || typeof outcome !== "object") throw new BridgeError("malformed-encoding");
    if (outcome.kind === "applied") {
      if (outcome.changed !== true && outcome.changed !== false) {
        throw new BridgeError("malformed-encoding");
      }
      return "applied:" + (outcome.changed ? "true" : "false");
    }
    if (outcome.kind === "rendered") return "rendered:" + integer(outcome.glyphCount, MAX_SAFE);
    if (outcome.kind === "duplicate") {
      if (outcome.alreadyApplied !== true && outcome.alreadyApplied !== false) {
        throw new BridgeError("malformed-encoding");
      }
      return "duplicate:" + (outcome.alreadyApplied ? "true" : "false");
    }
    if (outcome.kind === "duplicate-composition") {
      return "duplicate-composition:" + integer(outcome.compositionId, MAX_SAFE);
    }
    if (outcome.kind === "cancelled") return "cancelled";
    if (outcome.kind === "rejected") {
      var code = String(outcome.code || "");
      if (!/^[a-z0-9-]+$/.test(code)) throw new BridgeError("malformed-encoding");
      return "rejected:" + code;
    }
    throw new BridgeError("malformed-encoding");
  }

  function parseOutcome(text) {
    if (text === "applied:true") return { kind: "applied", changed: true };
    if (text === "applied:false") return { kind: "applied", changed: false };
    if (text === "duplicate:true") return { kind: "duplicate", alreadyApplied: true };
    if (text === "duplicate:false") return { kind: "duplicate", alreadyApplied: false };
    if (text === "cancelled") return { kind: "cancelled" };
    if (text.indexOf("rendered:") === 0) {
      return { kind: "rendered", glyphCount: parseUint(text.slice(9)) };
    }
    if (text.indexOf("duplicate-composition:") === 0) {
      return { kind: "duplicate-composition", compositionId: parseUint(text.slice(22)) };
    }
    if (text.indexOf("rejected:") === 0) {
      var code = text.slice(9);
      if (!/^[a-z0-9-]+$/.test(code)) throw new BridgeError("malformed-encoding");
      return { kind: "rejected", code: code };
    }
    throw new BridgeError("malformed-encoding");
  }

  function saveString(status) {
    if (!status || typeof status !== "object") throw new BridgeError("malformed-encoding");
    if (status.kind === "not-saved") return "not-saved";
    if (status.kind === "saved-verified") return "saved-verified";
    throw new BridgeError("malformed-encoding");
  }

  function parseSave(text) {
    if (text === "not-saved") return { kind: "not-saved" };
    if (text === "saved-verified") return { kind: "saved-verified" };
    throw new BridgeError("malformed-encoding");
  }

  function encodeEnvelopeText(envelope) {
    var source = envelope || {};
    var operation = source.operation;
    if (!operation || typeof operation !== "object") throw new BridgeError("malformed-encoding");
    var protocolVersion = source.protocolVersion === undefined
      ? PROTOCOL_VERSION : integer(source.protocolVersion, 0xffffffff);
    var id = opaqueIdHex(source.opaqueId);
    var revision = integer(source.documentRevision, MAX_SAFE);
    var sequence = integer(source.sequence, MAX_SAFE);
    var budget = source.maxMemoryBytes === undefined
      ? MAX_BRIDGE_MESSAGE_BYTES : integer(source.maxMemoryBytes, MAX_SAFE);
    var lines = [
      "GBR1", "version=" + protocolVersion, "id=" + id,
      "revision=" + revision, "sequence=" + sequence, "budget=" + budget
    ];
    if (operation.type === "edit") {
      var start = integer(operation.startByte, MAX_SAFE);
      var end = integer(operation.endByte, MAX_SAFE);
      if (typeof operation.replacement !== "string") throw new BridgeError("malformed-encoding");
      lines.push("op=edit", "range=" + start + ":" + end);
      lines.push("text=" + hexEncode(utf8Encode(operation.replacement)));
      if (operation.compositionId !== undefined && operation.compositionId !== null) {
        lines.push("composition=" + integer(operation.compositionId, MAX_SAFE));
      }
    } else if (operation.type === "undo") {
      lines.push("op=undo");
    } else if (operation.type === "rerender") {
      lines.push("op=rerender");
    } else {
      throw new BridgeError("unsupported-operation");
    }
    var text = lines.join("\n");
    if (utf8Encode(text).length > MAX_BRIDGE_MESSAGE_BYTES) throw new BridgeError("too-large");
    return text;
  }

  function encodeEnvelope(envelope) {
    return utf8Encode(encodeEnvelopeText(envelope));
  }

  function decodeEnvelope(input) {
    var bytes = asBytes(input);
    if (bytes.length > MAX_BRIDGE_MESSAGE_BYTES) throw new BridgeError("too-large");
    var lines = utf8Decode(bytes).split("\n");
    if (lines[0] !== "GBR1") throw new BridgeError("malformed-encoding");
    var index = 1;
    function next(prefix) {
      if (index >= lines.length) throw new BridgeError("malformed-encoding");
      var line = lines[index];
      index += 1;
      if (line.indexOf(prefix) !== 0) throw new BridgeError("malformed-encoding");
      return line.slice(prefix.length);
    }
    var version = parseUint(next("version="));
    if (version > 0xffffffff) throw new BridgeError("malformed-encoding");
    var idBytes = hexDecode(next("id="));
    if (idBytes.length !== 16) throw new BridgeError("invalid-opaque-id");
    var revision = parseUint(next("revision="));
    var sequence = parseUint(next("sequence="));
    var budget = parseUint(next("budget="));
    if (index >= lines.length) throw new BridgeError("malformed-encoding");
    var opLine = lines[index];
    index += 1;
    var operation;
    if (opLine === "op=undo") {
      operation = { type: "undo" };
    } else if (opLine === "op=rerender") {
      operation = { type: "rerender" };
    } else if (opLine === "op=edit") {
      var colon = next("range=").split(":");
      if (colon.length !== 2) throw new BridgeError("malformed-encoding");
      var start = parseUint(colon[0]);
      var end = parseUint(colon[1]);
      var replacement = utf8Decode(hexDecode(next("text=")));
      var compositionId = null;
      if (index < lines.length) {
        var line = lines[index];
        index += 1;
        if (line.indexOf("composition=") !== 0) throw new BridgeError("malformed-encoding");
        compositionId = parseUint(line.slice(12));
      }
      operation = {
        type: "edit", startByte: start, endByte: end,
        replacement: replacement, compositionId: compositionId
      };
    } else {
      throw new BridgeError("unsupported-operation");
    }
    if (index !== lines.length) throw new BridgeError("malformed-encoding");
    return {
      protocolVersion: version, opaqueId: hexEncode(idBytes), documentRevision: revision,
      sequence: sequence, maxMemoryBytes: budget, operation: operation
    };
  }

  function normalizeResponse(response) {
    var source = response || {};
    if (typeof source.text !== "string") throw new BridgeError("malformed-encoding");
    var line = [
      "GBR1", "id=" + opaqueIdHex(source.opaqueId),
      "seq=" + integer(source.sequence, MAX_SAFE),
      "rev=" + integer(source.documentRevision, MAX_SAFE),
      "outcome=" + outcomeString(source.outcome),
      "save=" + saveString(source.saveStatus),
      "focus=" + focusString(source.hostFocus),
      "text=" + hexEncode(utf8Encode(source.text))
    ].join("|");
    if (utf8Encode(line).length > MAX_OUTPUT_BYTES) throw new BridgeError("too-large");
    return line;
  }

  function decodeResponse(input) {
    var bytes = asBytes(input);
    if (bytes.length > MAX_OUTPUT_BYTES) throw new BridgeError("too-large");
    var parts = utf8Decode(bytes).split("|");
    if (parts.length !== 8 || parts[0] !== "GBR1") throw new BridgeError("malformed-encoding");
    function field(index, prefix) {
      if (parts[index].indexOf(prefix) !== 0) throw new BridgeError("malformed-encoding");
      return parts[index].slice(prefix.length);
    }
    var idBytes = hexDecode(field(1, "id="));
    if (idBytes.length !== 16) throw new BridgeError("invalid-opaque-id");
    var sequence = parseUint(field(2, "seq="));
    var revision = parseUint(field(3, "rev="));
    var outcome = parseOutcome(field(4, "outcome="));
    var saveStatus = parseSave(field(5, "save="));
    var hostFocus = parseFocusString(field(6, "focus="));
    var textBytes = hexDecode(field(7, "text="));
    if (textBytes.length > MAX_DOCUMENT_BYTES) throw new BridgeError("too-large");
    return {
      protocolVersion: PROTOCOL_VERSION, opaqueId: hexEncode(idBytes), sequence: sequence,
      documentRevision: revision, outcome: outcome, saveStatus: saveStatus,
      hostFocus: hostFocus, text: utf8Decode(textBytes)
    };
  }

  function isBoundary(bytes, offset) {
    return offset === bytes.length || (bytes[offset] & 0xc0) !== 0x80;
  }

  function applyTextEditToText(text, startByte, endByte, replacement) {
    var source = utf8Encode(text);
    if (startByte > endByte || endByte > source.length) {
      throw new BridgeError("invalid-text-range");
    }
    if (!isBoundary(source, startByte) || !isBoundary(source, endByte)) {
      throw new BridgeError("not-a-char-boundary");
    }
    var replacementBytes = utf8Encode(replacement);
    if (replacementBytes.length > MAX_DOCUMENT_BYTES) throw new BridgeError("too-large");
    var combined = new Uint8Array(startByte + replacementBytes.length + (source.length - endByte));
    combined.set(source.subarray(0, startByte), 0);
    combined.set(replacementBytes, startByte);
    combined.set(source.subarray(endByte), startByte + replacementBytes.length);
    return utf8Decode(combined);
  }

  function revalidateResponse(beforeText, envelope, response) {
    if (response.protocolVersion !== PROTOCOL_VERSION) {
      return { ok: false, code: "unsupported-protocol" };
    }
    if (opaqueIdHex(response.opaqueId) !== opaqueIdHex(envelope.opaqueId) ||
        response.sequence !== envelope.sequence) {
      return { ok: false, code: "stale-response" };
    }
    if (response.saveStatus && response.saveStatus.kind === "saved-verified") {
      return { ok: false, code: "revalidation-failed" };
    }
    var outcome = response.outcome;
    if (!outcome || typeof outcome !== "object") {
      return { ok: false, code: "revalidation-failed" };
    }
    if (outcome.kind === "rejected" || outcome.kind === "cancelled" ||
        outcome.kind === "duplicate-composition") {
      return { ok: true };
    }
    if (outcome.kind === "duplicate") {
      return outcome.alreadyApplied === true
        ? { ok: true } : { ok: false, code: "revalidation-failed" };
    }
    if (outcome.kind === "rendered") {
      return response.documentRevision === envelope.documentRevision &&
        response.text === beforeText
        ? { ok: true } : { ok: false, code: "revalidation-failed" };
    }
    if (outcome.kind !== "applied") return { ok: false, code: "revalidation-failed" };
    if (outcome.changed === false) {
      return response.documentRevision === envelope.documentRevision &&
        response.text === beforeText
        ? { ok: true } : { ok: false, code: "revalidation-failed" };
    }
    if (outcome.changed !== true) return { ok: false, code: "revalidation-failed" };
    if (response.documentRevision !== envelope.documentRevision + 1) {
      return { ok: false, code: "revalidation-failed" };
    }
    if (envelope.operation.type === "edit") {
      try {
        var expected = applyTextEditToText(
          beforeText, envelope.operation.startByte,
          envelope.operation.endByte, envelope.operation.replacement
        );
        return expected === response.text
          ? { ok: true } : { ok: false, code: "revalidation-failed" };
      } catch (error) {
        return { ok: false, code: codeOf(error) };
      }
    }
    if (envelope.operation.type === "undo") return { ok: true };
    return { ok: false, code: "revalidation-failed" };
  }

  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_BRIDGE_MESSAGE_BYTES: MAX_BRIDGE_MESSAGE_BYTES,
    MAX_OUTPUT_BYTES: MAX_OUTPUT_BYTES,
    MAX_DOCUMENT_BYTES: MAX_DOCUMENT_BYTES,
    MAX_BRIDGE_MEMORY_BYTES: wire.MAX_BRIDGE_MEMORY_BYTES,
    MAX_HISTORY_ENTRIES: wire.MAX_HISTORY_ENTRIES,
    BridgeError: BridgeError,
    hexEncode: hexEncode,
    hexDecode: hexDecode,
    utf8Encode: utf8Encode,
    utf8Decode: utf8Decode,
    opaqueIdHex: opaqueIdHex,
    normalizeFocus: normalizeFocus,
    encodeEnvelope: encodeEnvelope,
    encodeEnvelopeText: encodeEnvelopeText,
    decodeEnvelope: decodeEnvelope,
    normalizeResponse: normalizeResponse,
    decodeResponse: decodeResponse,
    applyTextEditToText: applyTextEditToText,
    revalidateResponse: revalidateResponse
  };
});
