"use strict";
/*
 * #4845 — browser-side mirror of the shared Rust `replace_formatted_range`
 * rule (botooxml.wasm) and its bounded `GBFR1` text protocol.
 *
 * The Rust function is the authority and compiles for native and
 * wasm32-unknown-unknown. This dependency-free script is the worker fallback
 * and implements the exact same checked UTF-16 boundaries, protected target
 * refusals, splice planning and style-preserving fragments. A preview never
 * reports a saved edit.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBSlidesFormattedRangeRules = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var MAX_BYTES = 1048576;
  var MAX_RUNS = 512;
  var HEADER = "GBFR1";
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
    for (var i = 0; i < bytes.length; i += 1) hex += ("0" + bytes[i].toString(16)).slice(-2);
    return hex;
  }
  function hexDecode(text) {
    if (typeof text !== "string" || text.length % 2 !== 0 || !/^[0-9a-f]*$/.test(text)) {
      throw refused("invalid-encoding");
    }
    var out = new Uint8Array(text.length / 2);
    for (var i = 0; i < out.length; i += 1) {
      out[i] = parseInt(text.slice(i * 2, i * 2 + 2), 16);
    }
    return out;
  }
  function hexText(text) { return hexEncode(utf8Encode(text)); }
  function unhexText(hex) { return utf8Decode(hexDecode(hex)); }

  function refusal(code) {
    return { status: "refused", refusal: { code: code } };
  }
  function refused(code) {
    var error = new Error(code);
    error.code = code;
    return error;
  }
  function isInteger(value) {
    return typeof value === "number" && isFinite(value) && Math.floor(value) === value && value >= 0;
  }
  function flags(run) {
    return (run.field ? "1" : "0") + (run.link ? "1" : "0") +
      (run.line_break_before ? "1" : "0");
  }
  function parseFlags(value) {
    if (typeof value !== "string" || !/^[01]{3}$/.test(value)) throw refused("invalid-encoding");
    return {
      field: value.charAt(0) === "1",
      link: value.charAt(1) === "1",
      line_break_before: value.charAt(2) === "1"
    };
  }
  function revisionText(value) {
    return isInteger(value) ? String(value) : "-";
  }
  function parseRevision(value) {
    if (value === "-") return null;
    if (!/^\d+$/.test(value)) throw refused("invalid-encoding");
    var number = Number(value);
    if (!isInteger(number) || number > Number.MAX_SAFE_INTEGER) throw refused("invalid-encoding");
    return number;
  }
  function parseIndex(value) {
    if (!/^\d+$/.test(value)) throw refused("invalid-encoding");
    var number = Number(value);
    if (!isInteger(number) || number > Number.MAX_SAFE_INTEGER) throw refused("invalid-encoding");
    return number;
  }

  function requiredIndex(source, key) {
    if (!isInteger(source[key])) throw refused("invalid-encoding");
    return source[key];
  }

  function encodeRequest(request) {
    var source = request || {};
    var runs = Array.isArray(source.runs) ? source.runs : [];
    if (runs.length > MAX_RUNS) throw refused("too-large");
    if (source.replacement !== undefined && typeof source.replacement !== "string") {
      throw refused("invalid-encoding");
    }
    var lines = [
      HEADER,
      "selection=" + requiredIndex(source, "start_run") + ":" +
        requiredIndex(source, "end_run") + ":" +
        requiredIndex(source, "start_utf16") + ":" +
        requiredIndex(source, "end_utf16"),
      "revision=" + revisionText(source.expected_revision) + ":" + revisionText(source.current_revision),
      "replacement=" + hexText(source.replacement || "")
    ];
    for (var i = 0; i < runs.length; i += 1) {
      var run = runs[i];
      if (!run || !isInteger(run.run_id) || typeof run.text !== "string") {
        throw refused("invalid-encoding");
      }
      lines.push("run=" + run.run_id + "," + flags(run) + "," +
        hexText(typeof run.style_id === "string" ? run.style_id : "") + "," +
        hexText(run.text));
    }
    var text = lines.join("\n") + "\n";
    if (utf8Encode(text).length > MAX_BYTES) throw refused("too-large");
    return text;
  }

  function decodeRequest(input) {
    var text = typeof input === "string" ? input : utf8Decode(input);
    if (utf8Encode(text).length > MAX_BYTES) throw refused("too-large");
    var lines = text.replace(/\n$/, "").split("\n");
    if (lines[0] !== HEADER) throw refused("invalid-encoding");
    var selection = null;
    var revision = null;
    var replacement = null;
    var runs = [];
    for (var i = 1; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var eq = line.indexOf("=");
      if (eq <= 0) throw refused("invalid-encoding");
      var kind = line.slice(0, eq);
      var value = line.slice(eq + 1);
      if (kind === "selection") {
        if (selection) throw refused("invalid-encoding");
        var parts = value.split(":");
        if (parts.length !== 4) throw refused("invalid-encoding");
        selection = [parseIndex(parts[0]), parseIndex(parts[1]), parseIndex(parts[2]), parseIndex(parts[3])];
      } else if (kind === "revision") {
        if (revision) throw refused("invalid-encoding");
        var rev = value.split(":");
        if (rev.length !== 2) throw refused("invalid-encoding");
        revision = [parseRevision(rev[0]), parseRevision(rev[1])];
      } else if (kind === "replacement") {
        if (replacement !== null) throw refused("invalid-encoding");
        replacement = unhexText(value);
      } else if (kind === "run") {
        var fields = value.split(",");
        if (fields.length !== 4) throw refused("invalid-encoding");
        var parsed = parseFlags(fields[1]);
        runs.push({
          run_id: parseIndex(fields[0]),
          style_id: unhexText(fields[2]),
          text: unhexText(fields[3]),
          field: parsed.field,
          link: parsed.link,
          line_break_before: parsed.line_break_before
        });
      } else {
        throw refused("invalid-encoding");
      }
    }
    if (!selection || !revision || replacement === null) throw refused("invalid-encoding");
    if (runs.length > MAX_RUNS) throw refused("too-large");
    return {
      runs: runs,
      start_run: selection[0],
      end_run: selection[1],
      start_utf16: selection[2],
      end_utf16: selection[3],
      replacement: replacement,
      expected_revision: revision[0],
      current_revision: revision[1]
    };
  }

  function isSplitSurrogate(text, offset) {
    if (offset <= 0 || offset >= text.length) return false;
    var previous = text.charCodeAt(offset - 1);
    var next = text.charCodeAt(offset);
    return previous >= 0xd800 && previous <= 0xdbff &&
      next >= 0xdc00 && next <= 0xdfff;
  }

  function replaceFormattedRange(request) {
    var source = request || {};
    var runs = Array.isArray(source.runs) ? source.runs : [];
    if (!runs.length) return refusal("no-runs");
    if (runs.length > MAX_RUNS) return refusal("too-large");
    if (isInteger(source.expected_revision) && isInteger(source.current_revision) &&
        source.expected_revision !== source.current_revision) {
      return refusal("stale-revision");
    }
    if (!isInteger(source.start_run) || !isInteger(source.end_run) ||
        !isInteger(source.start_utf16) || !isInteger(source.end_utf16) ||
        typeof (source.replacement === undefined ? "" : source.replacement) !== "string") {
      return refusal("invalid-encoding");
    }
    var total = utf8Encode(source.replacement || "").length;
    var combined = "";
    var seen = {};
    var i;
    for (i = 0; i < runs.length; i += 1) {
      var run = runs[i];
      if (!run || !isInteger(run.run_id) || typeof run.text !== "string") {
        return refusal("invalid-encoding");
      }
      if (Object.prototype.hasOwnProperty.call(seen, String(run.run_id))) {
        return refusal("invalid-run-id");
      }
      seen[String(run.run_id)] = true;
      total += utf8Encode(run.text).length;
      if (total > MAX_BYTES) return refusal("too-large");
      combined += run.text;
    }
    var startIndex = -1;
    var endIndex = -1;
    for (i = 0; i < runs.length; i += 1) {
      if (runs[i].run_id === source.start_run) startIndex = i;
      if (runs[i].run_id === source.end_run) endIndex = i;
    }
    if (startIndex < 0 || endIndex < 0) return refusal("invalid-run-id");
    if (endIndex < startIndex) return refusal("run-mismatch");
    if (endIndex > startIndex + 1) return refusal("non-adjacent-runs");
    if (source.start_utf16 > source.end_utf16) return refusal("selection-out-of-range");
    if (source.end_utf16 > combined.length) return refusal("selection-out-of-range");
    if (isSplitSurrogate(combined, source.start_utf16) ||
        isSplitSurrogate(combined, source.end_utf16)) {
      return refusal("split-surrogate");
    }
    var ranges = [];
    var cursor = 0;
    for (i = 0; i < runs.length; i += 1) {
      ranges.push([cursor, cursor + runs[i].text.length]);
      cursor += runs[i].text.length;
    }
    var startBegin = ranges[startIndex][0];
    var startEnd = ranges[startIndex][1];
    var endBegin = ranges[endIndex][0];
    var endEnd = ranges[endIndex][1];
    var crosses = endIndex > startIndex;
    var selected = runs.slice(startIndex, endIndex + 1);
    for (i = 0; i < selected.length; i += 1) {
      if (selected[i].field) return refusal("protected-field");
    }
    if (crosses) {
      for (i = 0; i < selected.length; i += 1) {
        if (selected[i].link) return refusal("protected-link");
        if (selected[i].line_break_before) return refusal("protected-line-break");
      }
      if (source.start_utf16 < startBegin || source.start_utf16 >= startEnd) {
        return refusal("run-mismatch");
      }
      if (source.end_utf16 <= endBegin || source.end_utf16 > endEnd) return refusal("run-mismatch");
    } else if (source.start_utf16 < startBegin || source.end_utf16 > startEnd) {
      return refusal("run-mismatch");
    }
    var fragments = [];
    for (i = 0; i < runs.length; i += 1) {
      fragments.push({
        run_id: runs[i].run_id,
        style_id: runs[i].style_id || "",
        text: runs[i].text
      });
    }
    if (crosses) {
      var leading = runs[startIndex];
      var trailing = runs[endIndex];
      fragments[startIndex].text = leading.text.slice(0, source.start_utf16 - startBegin) +
        (source.replacement || "");
      fragments[endIndex].text = trailing.text.slice(source.end_utf16 - endBegin);
    } else {
      var single = runs[startIndex];
      var prefix = single.text.slice(0, source.start_utf16 - startBegin);
      var suffix = single.text.slice(source.end_utf16 - startBegin);
      fragments[startIndex].text = prefix + (source.replacement || "") + suffix;
    }
    var combinedText = fragments.map(function (fragment) { return fragment.text; }).join("");
    return { status: "ok", result: { fragments: fragments, combined_text: combinedText } };
  }

  function encodeResult(result) {
    var lines = [HEADER, "status=ok", "combined=" + hexText(result.combined_text)];
    (result.fragments || []).forEach(function (fragment) {
      lines.push("fragment=" + fragment.run_id + "," +
        hexText(fragment.style_id || "") + "," + hexText(fragment.text || ""));
    });
    return lines.join("\n") + "\n";
  }
  function encodeError(code) {
    return HEADER + "\nstatus=error\ncode=" + String(code || "invalid-encoding") + "\n";
  }
  function encodeOutcome(outcome) {
    if (outcome && outcome.status === "ok" && outcome.result) return encodeResult(outcome.result);
    var code = outcome && outcome.refusal && outcome.refusal.code ?
      outcome.refusal.code : "invalid-encoding";
    return encodeError(code);
  }
  function planText(input) {
    try {
      var request = decodeRequest(input);
      return encodeOutcome(replaceFormattedRange(request));
    } catch (error) {
      return encodeError(error && error.code ? error.code : "invalid-encoding");
    }
  }
  function decodeResult(input) {
    var text = typeof input === "string" ? input : utf8Decode(input);
    if (utf8Encode(text).length > MAX_BYTES * 2) throw refused("too-large");
    var lines = text.replace(/\n$/, "").split("\n");
    if (lines[0] !== HEADER) throw refused("invalid-encoding");
    if (lines[1] === "status=error") {
      if (lines.length !== 3 || !lines[2] || !/^code=[a-z0-9-]+$/.test(lines[2])) {
        throw refused("invalid-encoding");
      }
      return { ok: false, code: lines[2].slice(5) };
    }
    if (lines[1] !== "status=ok" || !lines[2] || lines[2].indexOf("combined=") !== 0) {
      throw refused("invalid-encoding");
    }
    var result = {
      ok: true,
      fragments: [],
      combined_text: unhexText(lines[2].slice(9))
    };
    for (var i = 3; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      if (line.indexOf("fragment=") !== 0) throw refused("invalid-encoding");
      var parts = line.slice(9).split(",");
      if (parts.length !== 3) throw refused("invalid-encoding");
      result.fragments.push({
        run_id: parseIndex(parts[0]),
        style_id: unhexText(parts[1]),
        text: unhexText(parts[2])
      });
    }
    var assembled = result.fragments.map(function (fragment) {
      return fragment.text;
    }).join("");
    if (assembled !== result.combined_text) throw refused("invalid-encoding");
    return result;
  }
  function outcomeFromText(text) {
    try {
      var decoded = decodeResult(text);
      if (!decoded.ok) return refusal(decoded.code);
      return { status: "ok", result: { fragments: decoded.fragments, combined_text: decoded.combined_text } };
    } catch (error) {
      return refusal(error && error.code ? error.code : "invalid-encoding");
    }
  }

  return {
    MAX_BYTES: MAX_BYTES,
    MAX_RUNS: MAX_RUNS,
    utf8Encode: utf8Encode,
    utf8Decode: utf8Decode,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    replaceFormattedRange: replaceFormattedRange,
    encodeOutcome: encodeOutcome,
    planText: planText,
    decodeResult: decodeResult,
    outcomeFromText: outcomeFromText
  };
});
