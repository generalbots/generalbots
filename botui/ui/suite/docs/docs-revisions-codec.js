"use strict";
/*
 * #4830 — bounded GBRV1 codec shared by the Docs revision worker, the Docs UI
 * module and offline Node tests. Matches botooxml/src/text_revision_codec.rs:
 * UTF-8 byte offsets, hex-encoded text/IDs, four flag bits per run.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBDocsRevisionsCodec = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var MAX_BYTES = 1048576;
  var encoder = typeof TextEncoder === "function" ? new TextEncoder() : null;
  var decoder = typeof TextDecoder === "function" ? new TextDecoder("utf-8", { fatal: true }) : null;

  function utf8Encode(text) {
    if (encoder) return encoder.encode(String(text));
    var escaped = unescape(encodeURIComponent(String(text)));
    var out = new Uint8Array(escaped.length);
    for (var i = 0; i < escaped.length; i += 1) out[i] = escaped.charCodeAt(i);
    return out;
  }

  function utf8Decode(bytes) {
    if (decoder) return decoder.decode(bytes);
    var raw = "";
    for (var i = 0; i < bytes.length; i += 1) raw += String.fromCharCode(bytes[i]);
    return decodeURIComponent(escape(raw));
  }

  function hexEncode(bytes) {
    var hex = "";
    for (var i = 0; i < bytes.length; i += 1) {
      hex += ("0" + bytes[i].toString(16)).slice(-2);
    }
    return hex;
  }

  function hexDecode(text) {
    if (typeof text !== "string" || text.length % 2 !== 0 || !/^[0-9a-f]*$/.test(text)) {
      throw new Error("invalid-encoding");
    }
    var out = new Uint8Array(text.length / 2);
    for (var i = 0; i < out.length; i += 1) {
      out[i] = parseInt(text.slice(i * 2, i * 2 + 2), 16);
    }
    return out;
  }

  function hexText(text) { return hexEncode(utf8Encode(text)); }
  function unhexText(hex) { return utf8Decode(hexDecode(hex)); }

  function flags(run) {
    return (run.bold ? "1" : "0") + (run.italic ? "1" : "0") +
      (run.underline ? "1" : "0") + (run.protected ? "1" : "0");
  }

  function parseFlags(value) {
    if (typeof value !== "string" || value.length !== 4 || !/^[01]{4}$/.test(value)) {
      throw new Error("invalid-encoding");
    }
    return {
      bold: value.charAt(0) === "1",
      italic: value.charAt(1) === "1",
      underline: value.charAt(2) === "1",
      protectedField: value.charAt(3) === "1"
    };
  }

  function encodeRequest(request) {
    var source = request || {};
    var action = source.action || { type: "view", view: "markup" };
    var lines = ["GBRV1", "selection=" + source.selectionStart + ":" + source.selectionEnd];
    if (action.type === "decide") {
      lines.push("action=decide");
      lines.push("kind=" + action.kind);
      lines.push("decision=" + action.decision);
      lines.push("revision=" + hexText(action.revisionId));
    } else {
      lines.push("action=view");
      lines.push("view=" + (action.view || "markup"));
    }
    var runs = source.runs || [];
    for (var i = 0; i < runs.length; i += 1) {
      var run = runs[i];
      var mark = "p";
      var revision = "";
      if (run.mark) {
        mark = run.mark.kind === "insert" ? "i" : "d";
        revision = hexText(run.mark.id);
      }
      lines.push("run=" + flags(run) + "," + mark + "," + revision + "," + hexText(run.text || ""));
    }
    var text = lines.join("\n") + "\n";
    if (utf8Encode(text).length > MAX_BYTES) throw new Error("too-large");
    return text;
  }

  function decodeResult(input) {
    var text = typeof input === "string" ? input : utf8Decode(input);
    if (utf8Encode(text).length > MAX_BYTES * 2) throw new Error("too-large");
    var lines = text.replace(/\n$/, "").split("\n");
    if (lines[0] !== "GBRV1") throw new Error("invalid-encoding");
    if (lines[1] === "status=error") {
      var codeLine = lines[2] || "";
      if (codeLine.indexOf("code=") !== 0) throw new Error("invalid-encoding");
      return { ok: false, error: codeLine.slice(5) };
    }
    if (lines[1] !== "status=ok") throw new Error("invalid-encoding");
    if (lines[2].indexOf("original=") !== 0 || lines[3].indexOf("final=") !== 0) {
      throw new Error("invalid-encoding");
    }
    var result = {
      ok: true,
      originalText: unhexText(lines[2].slice(9)),
      finalText: unhexText(lines[3].slice(6)),
      droppedRevisions: [],
      pendingRevisions: [],
      runs: []
    };
    for (var i = 4; i < lines.length; i += 1) {
      var line = lines[i];
      if (line.indexOf("dropped=") === 0) {
        result.droppedRevisions.push(unhexText(line.slice(8)));
      } else if (line.indexOf("pending=") === 0) {
        result.pendingRevisions.push(unhexText(line.slice(8)));
      } else if (line.indexOf("run=") === 0) {
        var parts = line.slice(4).split(",");
        if (parts.length !== 4) throw new Error("invalid-encoding");
        var style = parseFlags(parts[0]);
        var markToken = parts[1];
        var revisionHex = parts[2];
        var mark = null;
        if (markToken === "i" || markToken === "d") {
          if (!revisionHex) throw new Error("invalid-encoding");
          mark = { kind: markToken === "i" ? "insert" : "delete", id: unhexText(revisionHex) };
        } else if (markToken !== "p" || revisionHex) {
          throw new Error("invalid-encoding");
        }
        result.runs.push({
          text: unhexText(parts[3]),
          bold: style.bold,
          italic: style.italic,
          underline: style.underline,
          protectedField: style.protectedField,
          mark: mark
        });
      } else {
        throw new Error("invalid-encoding");
      }
    }
    result.text = result.runs.map(function (run) { return run.text; }).join("");
    return result;
  }

  function jsOffsetToUtf8ByteOffset(text, jsOffset) {
    var bounded = Math.max(0, Math.min(String(text).length, jsOffset));
    return utf8Encode(String(text).slice(0, bounded)).length;
  }

  function utf8ByteOffsetToJsOffset(text, byteOffset) {
    var source = String(text);
    var bytes = 0;
    var i = 0;
    while (i < source.length && bytes < byteOffset) {
      var code = source.charCodeAt(i);
      var step = (code >= 0xd800 && code <= 0xdbff) ? 2 : 1;
      var width = code < 0x80 ? 1 : (code < 0x800 ? 2 : (step === 2 || code >= 0x10000 ? 4 : 3));
      if (bytes + width > byteOffset) break;
      bytes += width;
      i += step;
    }
    return i;
  }

  return {
    MAX_BYTES: MAX_BYTES,
    utf8Encode: utf8Encode,
    utf8Decode: utf8Decode,
    hexEncode: hexEncode,
    hexDecode: hexDecode,
    encodeRequest: encodeRequest,
    decodeResult: decodeResult,
    jsOffsetToUtf8ByteOffset: jsOffsetToUtf8ByteOffset,
    utf8ByteOffsetToJsOffset: utf8ByteOffsetToJsOffset
  };
});
