"use strict";
// Shared helpers for issue_4711_botooxml_bridge_offline.js.
const assert = require("assert");
const path = require("path");
const B = require(path.join(__dirname, "..", "..", "js", "office-botooxml-bridge.js"));

function id(seed) {
  return ("0" + seed.toString(16)).slice(-2).repeat(16);
}
function focus(nodeId, start, end, ime) {
  return { nodeId: nodeId, selectionStart: start, selectionEnd: end, imeComposing: ime };
}
function errorCode(fn) {
  try {
    fn();
  } catch (error) {
    return error.code;
  }
  return null;
}
function normalize(envelope, outcome, responseFocus, text, revision) {
  return B.normalizeResponse({
    opaqueId: envelope.opaqueId,
    sequence: envelope.sequence,
    documentRevision: revision === undefined ? envelope.documentRevision : revision,
    outcome: outcome,
    saveStatus: { kind: "not-saved" },
    hostFocus: responseFocus,
    text: text
  });
}
function fakeWorker(handler) {
  const calls = [];
  return {
    calls: calls,
    transport: {
      process: function (bytes, sentFocus) {
        assert.ok(bytes && typeof bytes.length === "number", "transport receives bounded bytes");
        const envelope = B.decodeEnvelope(bytes);
        calls.push({ envelope: envelope, focus: sentFocus, bytes: bytes });
        return handler(envelope, sentFocus, bytes, calls.length);
      }
    }
  };
}

module.exports = {
  id: id, focus: focus, errorCode: errorCode, normalize: normalize, fakeWorker: fakeWorker
};
