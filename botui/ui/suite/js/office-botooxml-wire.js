"use strict";
/*
 * #4711 — shared bounded encoding primitives for the botooxml browser bridge.
 * Strict UTF-8/hex/opaque-id/focus validation matching botooxml's bridge types;
 * numeric fields are bounded to JS safe integers. No WASM or network access.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBBotooxmlWire = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var PROTOCOL_VERSION = 1;
  var MAX_BRIDGE_MESSAGE_BYTES = 1048576;
  var MAX_OUTPUT_BYTES = MAX_BRIDGE_MESSAGE_BYTES * 2;
  var MAX_DOCUMENT_BYTES = 1048576;
  var MAX_BRIDGE_MEMORY_BYTES = 8388608;
  var MAX_HISTORY_ENTRIES = 64;
  var MAX_SAFE = 9007199254740991;
  var HEX = "0123456789abcdef";

  function BridgeError(code) {
    this.name = "BridgeError";
    this.code = code || "malformed-encoding";
    this.message = this.code;
    if (Error.captureStackTrace) Error.captureStackTrace(this, BridgeError);
  }
  BridgeError.prototype = Object.create(Error.prototype);
  BridgeError.prototype.constructor = BridgeError;

  function codeOf(error) {
    return error && /^[a-z0-9-]+$/.test(String(error.code || ""))
      ? String(error.code) : "malformed-encoding";
  }

  function integer(value, max) {
    if (typeof value !== "number" || !isFinite(value) || Math.floor(value) !== value ||
        value < 0 || value > max) {
      throw new BridgeError("malformed-encoding");
    }
    return value;
  }

  function parseUint(text) {
    if (typeof text !== "string" || !/^[0-9]+$/.test(text)) {
      throw new BridgeError("malformed-encoding");
    }
    var value = Number(text);
    if (!isFinite(value) || Math.floor(value) !== value || value > MAX_SAFE) {
      throw new BridgeError("malformed-encoding");
    }
    return value;
  }

  function utf8Encode(text) {
    var str = String(text);
    var out = [];
    for (var i = 0; i < str.length; i += 1) {
      var code = str.charCodeAt(i);
      if (code >= 0xd800 && code <= 0xdbff) {
        if (i + 1 >= str.length) throw new BridgeError("malformed-encoding");
        var low = str.charCodeAt(i + 1);
        if (low < 0xdc00 || low > 0xdfff) throw new BridgeError("malformed-encoding");
        code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
        i += 1;
      } else if (code >= 0xdc00 && code <= 0xdfff) {
        throw new BridgeError("malformed-encoding");
      }
      if (code < 0x80) out.push(code);
      else if (code < 0x800) out.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
      else if (code < 0x10000) {
        out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
      } else {
        out.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 0x3f),
          0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
      }
    }
    return new Uint8Array(out);
  }

  function utf8Decode(bytes) {
    var out = "";
    var i = 0;
    var len = bytes.length;
    function next() {
      if (i >= len || (bytes[i] & 0xc0) !== 0x80) {
        throw new BridgeError("malformed-encoding");
      }
      var value = bytes[i] & 0x3f;
      i += 1;
      return value;
    }
    while (i < len) {
      var first = bytes[i];
      i += 1;
      var cp;
      if (first < 0x80) cp = first;
      else if (first >= 0xc2 && first <= 0xdf) cp = ((first & 0x1f) << 6) | next();
      else if (first >= 0xe0 && first <= 0xef) {
        var b1 = next();
        var b2 = next();
        cp = ((first & 0x0f) << 12) | (b1 << 6) | b2;
        if (cp < 0x800 || (cp >= 0xd800 && cp <= 0xdfff)) {
          throw new BridgeError("malformed-encoding");
        }
      } else if (first >= 0xf0 && first <= 0xf4) {
        var c1 = next();
        var c2 = next();
        var c3 = next();
        cp = ((first & 0x07) << 18) | (c1 << 12) | (c2 << 6) | c3;
        if (cp < 0x10000 || cp > 0x10ffff) throw new BridgeError("malformed-encoding");
      } else {
        throw new BridgeError("malformed-encoding");
      }
      if (cp > 0xffff) {
        cp -= 0x10000;
        out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
      } else {
        out += String.fromCharCode(cp);
      }
    }
    return out;
  }

  function asBytes(input) {
    if (typeof input === "string") return utf8Encode(input);
    if (input && typeof input === "object") {
      if (typeof ArrayBuffer !== "undefined" && input instanceof ArrayBuffer) {
        return new Uint8Array(input);
      }
      if (typeof ArrayBuffer !== "undefined" && ArrayBuffer.isView &&
          ArrayBuffer.isView(input)) {
        return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
      }
      if (Array.isArray(input)) {
        var out = new Uint8Array(input.length);
        for (var i = 0; i < input.length; i += 1) {
          if (!Number.isInteger(input[i]) || input[i] < 0 || input[i] > 255) {
            throw new BridgeError("malformed-encoding");
          }
          out[i] = input[i];
        }
        return out;
      }
    }
    throw new BridgeError("malformed-encoding");
  }

  function nibble(code) {
    if (code >= 48 && code <= 57) return code - 48;
    if (code >= 97 && code <= 102) return code - 87;
    if (code >= 65 && code <= 70) return code - 55;
    throw new BridgeError("malformed-encoding");
  }

  function hexEncode(bytes) {
    var out = "";
    for (var i = 0; i < bytes.length; i += 1) {
      out += HEX.charAt(bytes[i] >> 4) + HEX.charAt(bytes[i] & 0x0f);
    }
    return out;
  }

  function hexDecode(text) {
    if (typeof text !== "string" || text.length % 2 !== 0) {
      throw new BridgeError("malformed-encoding");
    }
    var out = new Uint8Array(text.length / 2);
    for (var i = 0; i < out.length; i += 1) {
      out[i] = (nibble(text.charCodeAt(i * 2)) << 4) | nibble(text.charCodeAt(i * 2 + 1));
    }
    return out;
  }

  function opaqueIdHex(value) {
    if (typeof value === "string") {
      var textBytes = hexDecode(value);
      if (textBytes.length !== 16) throw new BridgeError("invalid-opaque-id");
      return hexEncode(textBytes);
    }
    if (value && typeof value.length === "number") {
      if (value.length !== 16) throw new BridgeError("invalid-opaque-id");
      var bytes = new Uint8Array(16);
      for (var i = 0; i < 16; i += 1) {
        var b = value[i];
        if (typeof b !== "number" || Math.floor(b) !== b || b < 0 || b > 255) {
          throw new BridgeError("invalid-opaque-id");
        }
        bytes[i] = b;
      }
      return hexEncode(bytes);
    }
    throw new BridgeError("invalid-opaque-id");
  }

  function normalizeFocus(value) {
    var focus = value || {};
    var nodeId = focus.nodeId === undefined ? 0 : integer(focus.nodeId, 0xffffffff);
    var start = focus.selectionStart === undefined ? 0 : integer(focus.selectionStart, MAX_SAFE);
    var end = focus.selectionEnd === undefined ? 0 : integer(focus.selectionEnd, MAX_SAFE);
    if (end < start) throw new BridgeError("invalid-text-range");
    var ime = focus.imeComposing === undefined ? false : focus.imeComposing;
    if (typeof ime !== "boolean") throw new BridgeError("malformed-encoding");
    return { nodeId: nodeId, selectionStart: start, selectionEnd: end, imeComposing: ime };
  }

  function copyFocus(focus) {
    return {
      nodeId: focus.nodeId,
      selectionStart: focus.selectionStart,
      selectionEnd: focus.selectionEnd,
      imeComposing: focus.imeComposing
    };
  }

  function focusString(value) {
    var focus = normalizeFocus(value);
    return focus.nodeId + ":" + focus.selectionStart + "-" + focus.selectionEnd + ":" +
      (focus.imeComposing ? "true" : "false");
  }

  function parseFocusString(text) {
    var first = text.indexOf(":");
    if (first < 0) throw new BridgeError("malformed-encoding");
    var node = parseUint(text.slice(0, first));
    if (node > 0xffffffff) throw new BridgeError("malformed-encoding");
    var rest = text.slice(first + 1);
    var dash = rest.indexOf("-");
    if (dash < 0) throw new BridgeError("malformed-encoding");
    var start = parseUint(rest.slice(0, dash));
    var tail = rest.slice(dash + 1);
    var colon = tail.indexOf(":");
    if (colon < 0) throw new BridgeError("malformed-encoding");
    var end = parseUint(tail.slice(0, colon));
    var flag = tail.slice(colon + 1);
    if (flag !== "true" && flag !== "false") throw new BridgeError("malformed-encoding");
    if (end < start) throw new BridgeError("malformed-encoding");
    return { nodeId: node, selectionStart: start, selectionEnd: end, imeComposing: flag === "true" };
  }

  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    MAX_BRIDGE_MESSAGE_BYTES: MAX_BRIDGE_MESSAGE_BYTES,
    MAX_OUTPUT_BYTES: MAX_OUTPUT_BYTES,
    MAX_DOCUMENT_BYTES: MAX_DOCUMENT_BYTES,
    MAX_BRIDGE_MEMORY_BYTES: MAX_BRIDGE_MEMORY_BYTES,
    MAX_HISTORY_ENTRIES: MAX_HISTORY_ENTRIES,
    MAX_SAFE: MAX_SAFE,
    BridgeError: BridgeError,
    codeOf: codeOf,
    integer: integer,
    parseUint: parseUint,
    utf8Encode: utf8Encode,
    utf8Decode: utf8Decode,
    asBytes: asBytes,
    hexEncode: hexEncode,
    hexDecode: hexDecode,
    opaqueIdHex: opaqueIdHex,
    normalizeFocus: normalizeFocus,
    copyFocus: copyFocus,
    focusString: focusString,
    parseFocusString: parseFocusString
  };
});
