"use strict";
/*
 * #4833 — browser-side mirror of the shared Rust block-delta normalizer.
 *
 * The Rust `normalize_block_delta` function is the authority and compiles to
 * WASM (botdocs/block-delta-wasm). This dependency-free planner implements the
 * same validation, actor/base-bound coalescing, ordering, covered sequences and
 * `gb-docs-block-delta-v1` text protocol. It is the worker fallback and the
 * offline parity fixture; it never reports a saved write.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBDocsBlockDeltaPlan = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var REQUEST_HEADER = "gb-docs-block-delta-v1";
  var RESPONSE_HEADER = "gb-docs-block-delta-response-v1";
  var PROTOCOL_VERSION = 1;
  var MAX_ENTRIES = 1024;
  var MAX_BLOCK_ID_BYTES = 256;
  var MAX_ACTOR_BYTES = 128;
  var MAX_BLOCK_HTML_BYTES = 2 * 1024 * 1024;
  var MAX_TOTAL_HTML_BYTES = 2 * 1024 * 1024;
  var MAX_DETAIL_BYTES = 256;
  var MAX_INPUT_CHARS = 2 * 1024 * 1024;
  var MAX_OUTPUT_BYTES = 4 * 1024 * 1024;

  function utf8Bytes(text) {
    var value = String(text == null ? "" : text);
    if (typeof TextEncoder === "function") return new TextEncoder().encode(value).length;
    var bytes = 0;
    for (var i = 0; i < value.length; i += 1) {
      var code = value.charCodeAt(i);
      if (code <= 0x7f) bytes += 1;
      else if (code <= 0x7ff) bytes += 2;
      else if (code >= 0xd800 && code <= 0xdbff && i + 1 < value.length &&
          value.charCodeAt(i + 1) >= 0xdc00 && value.charCodeAt(i + 1) <= 0xdfff) {
        bytes += 4;
        i += 1;
      } else bytes += 3;
    }
    return bytes;
  }
  function isWhitespaceCodePoint(code) {
    return (code >= 0x09 && code <= 0x0d) || code === 0x20 || code === 0x85 ||
      code === 0xa0 || code === 0x1680 || (code >= 0x2000 && code <= 0x200a) ||
      code === 0x2028 || code === 0x2029 || code === 0x202f || code === 0x205f ||
      code === 0x3000;
  }
  function isBlank(value) {
    var text = String(value == null ? "" : value);
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
        var low = text.charCodeAt(i + 1);
        if (low >= 0xdc00 && low <= 0xdfff) {
          code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
          i += 1;
        }
      }
      if (!isWhitespaceCodePoint(code)) return false;
    }
    return true;
  }
  function truncateUtf8(value, maxBytes) {
    var text = String(value == null ? "" : value);
    var out = "";
    var bytes = 0;
    for (var i = 0; i < text.length; i += 1) {
      var code = text.charCodeAt(i);
      var size = 1;
      var units = 1;
      if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
        var low = text.charCodeAt(i + 1);
        if (low >= 0xdc00 && low <= 0xdfff) {
          size = 4;
          units = 2;
        } else size = 3;
      } else if (code <= 0x7f) size = 1;
      else if (code <= 0x7ff) size = 2;
      else size = 3;
      if (bytes + size > maxBytes) break;
      out += text.slice(i, i + units);
      bytes += size;
      i += units - 1;
    }
    return out;
  }
  function compareCodePoints(a, b) {
    var left = String(a);
    var right = String(b);
    var i = 0;
    var j = 0;
    while (i < left.length && j < right.length) {
      var ac = left.codePointAt(i);
      var bc = right.codePointAt(j);
      if (ac !== bc) return ac < bc ? -1 : 1;
      i += ac > 0xffff ? 2 : 1;
      j += bc > 0xffff ? 2 : 1;
    }
    if (i < left.length) return 1;
    if (j < right.length) return -1;
    return 0;
  }
  function escapeField(value) {
    return String(value == null ? "" : value).replace(/\\/g, "\\\\")
      .replace(/\t/g, "\\t").replace(/\n/g, "\\n").replace(/\r/g, "\\r");
  }
  function unescapeField(value) {
    var text = String(value == null ? "" : value);
    var out = "";
    for (var i = 0; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (ch !== "\\") { out += ch; continue; }
      i += 1;
      var next = text.charAt(i);
      if (next === "\\") out += "\\";
      else if (next === "t") out += "\t";
      else if (next === "n") out += "\n";
      else if (next === "r") out += "\r";
      else throw new Error("malformed-encoding");
    }
    return out;
  }
  function parseU64(raw) {
    if (!/^\d+$/.test(String(raw))) throw new Error("malformed-encoding");
    var value = Number(raw);
    if (!Number.isSafeInteger(value) || value < 0) throw new Error("malformed-encoding");
    return value;
  }
  function domainNumber(value, low) {
    var number = Number(value);
    return Number.isSafeInteger(number) && number >= low ? number : null;
  }
  function detail(value) {
    return truncateUtf8(value, MAX_DETAIL_BYTES);
  }
  function refused(actor, baseVersion, code, text) {
    return {
      ok: false, code: code, detail: detail(text),
      actor: String(actor == null ? "" : actor),
      base_version: Number(baseVersion) || 0,
      delta: [], covered: [], rejected: []
    };
  }
  function normalizeRequest(raw) {
    var source = raw || {};
    var actor = source.actor == null ? "" : String(source.actor);
    var baseVersion = domainNumber(source.base_version == null ? 0 : source.base_version, 0);
    if (baseVersion === null) baseVersion = 0;
    var entries = Array.isArray(source.entries) ? source.entries.map(function (item) {
      var entry = item || {};
      return {
        block_id: entry.block_id == null ? "" : String(entry.block_id),
        actor: entry.actor == null ? actor : String(entry.actor),
        base_version: entry.base_version == null ? baseVersion : Number(entry.base_version),
        seq: Number(entry.seq),
        html: entry.html == null ? "" : String(entry.html)
      };
    }) : [];
    return { actor: actor, base_version: baseVersion, entries: entries };
  }
  function validEntry(entry, request) {
    if (isBlank(entry.block_id) || utf8Bytes(entry.block_id) > MAX_BLOCK_ID_BYTES) {
      return { code: "invalid-block-id", detail: "Block id must be non-empty and within the byte limit" };
    }
    if (isBlank(entry.actor) || utf8Bytes(entry.actor) > MAX_ACTOR_BYTES) {
      return { code: "invalid-actor", detail: "Actor must be non-empty and within the byte limit" };
    }
    if (!Number.isSafeInteger(entry.seq) || entry.seq < 1) {
      return { code: "invalid-sequence", detail: "Sequence numbers start at 1" };
    }
    if (!Number.isSafeInteger(entry.base_version) || entry.base_version < 0 ||
        entry.base_version !== request.base_version) {
      return { code: "base-mismatch", detail: "Entry base version does not match the batch base" };
    }
    if (!isBlank(request.actor) && entry.actor !== request.actor) {
      return { code: "actor-mismatch", detail: "Entry actor does not match the batch actor" };
    }
    if (utf8Bytes(entry.html) > MAX_BLOCK_HTML_BYTES) {
      return { code: "too-large", detail: "Replacement block exceeds the per-block bound" };
    }
    return null;
  }
  function normalizeBlockDelta(raw) {
    var request = normalizeRequest(raw);
    if (!request.entries.length) {
      return refused(request.actor, request.base_version, "empty-batch",
        "No pending block replacements were supplied");
    }
    if (request.entries.length > MAX_ENTRIES) {
      return refused(request.actor, request.base_version, "too-large",
        "Pending block batch exceeds the entry limit");
    }
    var total = 0;
    for (var i = 0; i < request.entries.length; i += 1) {
      var length = utf8Bytes(request.entries[i].html);
      if (length > MAX_BLOCK_HTML_BYTES || total + length > MAX_TOTAL_HTML_BYTES) {
        return refused(request.actor, request.base_version, "too-large",
          "Pending block batch exceeds the HTML byte limit");
      }
      total += length;
    }
    var groups = [];
    var byId = Object.create(null);
    var rejected = [];
    request.entries.forEach(function (entry) {
      var problem = validEntry(entry, request);
      if (problem) {
        rejected.push({
          block_id: truncateUtf8(entry.block_id, MAX_BLOCK_ID_BYTES),
          seq: Number.isSafeInteger(entry.seq) ? entry.seq : 0,
          code: problem.code, detail: detail(problem.detail)
        });
        return;
      }
      if (Object.prototype.hasOwnProperty.call(byId, entry.block_id)) {
        var group = groups[byId[entry.block_id]];
        if (entry.actor !== group.actor) {
          rejected.push({ block_id: entry.block_id, seq: entry.seq,
            code: "actor-mismatch", detail: "Same block edited by another actor" });
          return;
        }
        if (entry.base_version !== group.base_version) {
          rejected.push({ block_id: entry.block_id, seq: entry.seq,
            code: "base-mismatch", detail: "Same block edited from another base revision" });
          return;
        }
        if (group.entries.some(function (pair) { return pair.seq === entry.seq; })) {
          rejected.push({ block_id: entry.block_id, seq: entry.seq,
            code: "duplicate-sequence", detail: "Duplicate sequence for this block" });
          return;
        }
        group.entries.push({ seq: entry.seq, html: entry.html });
        return;
      }
      byId[entry.block_id] = groups.length;
      groups.push({
        block_id: entry.block_id, actor: entry.actor, base_version: entry.base_version,
        entries: [{ seq: entry.seq, html: entry.html }]
      });
    });
    var delta = groups.map(function (group) {
      group.entries.sort(function (a, b) { return a.seq - b.seq; });
      var latest = group.entries[group.entries.length - 1];
      return {
        block_id: group.block_id, actor: group.actor, base_version: group.base_version,
        seq: latest.seq, html: latest.html,
        covered_sequences: group.entries.map(function (pair) { return pair.seq; })
      };
    });
    delta.sort(function (a, b) {
      var bySeq = a.covered_sequences[0] - b.covered_sequences[0];
      if (bySeq !== 0) return bySeq;
      return compareCodePoints(a.block_id, b.block_id);
    });
    var covered = [];
    var seen = Object.create(null);
    delta.forEach(function (entry) {
      entry.covered_sequences.forEach(function (seq) {
        if (!seen[seq]) { seen[seq] = true; covered.push(seq); }
      });
    });
    covered.sort(function (a, b) { return a - b; });
    return {
      ok: true, code: "", detail: "", actor: request.actor,
      base_version: request.base_version, delta: delta, covered: covered, rejected: rejected
    };
  }
  function acknowledgeBlockDelta(pending, blockId, seq) {
    var list = Array.isArray(pending) ? pending : [];
    if (Array.isArray(blockId) || (blockId && typeof blockId === "object")) {
      var acks = Array.isArray(blockId) ? blockId : [blockId];
      return list.filter(function (item) {
        var id = Array.isArray(item) ? item[0] : (item && (item.block_id != null ? item.block_id : item.id));
        var itemSeq = Array.isArray(item) ? item[1] : (item && (item.seq != null ? item.seq : item.sequence));
        return !acks.some(function (ack) {
          var ackId = Array.isArray(ack) ? ack[0] : (ack && (ack.block_id != null ? ack.block_id : ack.id));
          var ackSeq = Array.isArray(ack) ? ack[1] : (ack && (ack.seq != null ? ack.seq : ack.sequence));
          return String(id) === String(ackId) && itemSeq <= ackSeq;
        });
      });
    }
    return list.filter(function (item) {
      var id = Array.isArray(item) ? item[0] : (item && (item.block_id != null ? item.block_id : item.id));
      var itemSeq = Array.isArray(item) ? item[1] : (item && (item.seq != null ? item.seq : item.sequence));
      return !(String(id) === String(blockId) && itemSeq <= seq);
    });
  }
  function encodeRequest(raw) {
    var req = normalizeRequest(raw);
    var lines = [REQUEST_HEADER, "META\t" + escapeField(req.actor) + "\t" +
      req.base_version + "\t" + req.entries.length];
    req.entries.forEach(function (entry) {
      lines.push("ENTRY\t" + escapeField(entry.block_id) + "\t" + escapeField(entry.actor) +
        "\t" + entry.base_version + "\t" + entry.seq + "\t" + escapeField(entry.html));
    });
    return lines.join("\n") + "\n";
  }
  function decodeRequest(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines.shift() !== REQUEST_HEADER) throw new Error("malformed-encoding");
    var meta = null;
    var entries = [];
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "META") {
        if (fields.length !== 4 || meta) throw new Error("malformed-encoding");
        meta = { actor: unescapeField(fields[1]), base_version: parseU64(fields[2]),
          count: parseU64(fields[3]) };
      } else if (fields[0] === "ENTRY") {
        if (fields.length !== 6) throw new Error("malformed-encoding");
        entries.push({
          block_id: unescapeField(fields[1]), actor: unescapeField(fields[2]),
          base_version: parseU64(fields[3]), seq: parseU64(fields[4]),
          html: unescapeField(fields[5])
        });
      } else {
        throw new Error("malformed-encoding");
      }
    });
    if (!meta || entries.length !== meta.count) throw new Error("malformed-encoding");
    return { actor: meta.actor, base_version: meta.base_version, entries: entries };
  }
  function encodeResponse(result) {
    var lines = [RESPONSE_HEADER];
    if (result && result.ok) {
      lines.push("STATUS\tok\t" + escapeField(result.actor) + "\t" + result.base_version);
      (result.delta || []).forEach(function (entry) {
        lines.push("DELTA\t" + escapeField(entry.block_id) + "\t" + entry.seq + "\t" +
          escapeField(entry.actor) + "\t" + entry.base_version + "\t" +
          escapeField(entry.html) + "\t" + (entry.covered_sequences || []).join(","));
      });
      (result.covered || []).forEach(function (seq) { lines.push("COVERED\t" + seq); });
      (result.rejected || []).forEach(function (item) {
        lines.push("REJECTED\t" + escapeField(item.block_id) + "\t" + item.seq + "\t" +
          item.code + "\t" + escapeField(item.detail));
      });
    } else {
      var refusal = result || {};
      lines.push("STATUS\trefused\t" + String(refusal.code || "malformed-encoding") + "\t" +
        escapeField(detail(refusal.detail || "")));
    }
    return lines.join("\n") + "\n";
  }
  function decodeResponse(input) {
    var lines = String(input == null ? "" : input).split(/\r?\n/);
    if (lines.shift() !== RESPONSE_HEADER) throw new Error("malformed-encoding");
    var result = { ok: false, code: "", detail: "", actor: "", base_version: 0,
      delta: [], covered: [], rejected: [] };
    var statusSeen = false;
    lines.forEach(function (line) {
      if (!line) return;
      var fields = line.split("\t");
      if (fields[0] === "STATUS") {
        if (statusSeen) throw new Error("malformed-encoding");
        statusSeen = true;
        if (fields[1] === "ok" && fields.length === 4) {
          result.ok = true;
          result.actor = unescapeField(fields[2]);
          result.base_version = parseU64(fields[3]);
        } else if (fields[1] === "refused" && fields.length === 4) {
          result.ok = false;
          result.code = fields[2];
          result.detail = unescapeField(fields[3]);
          return;
        } else {
          throw new Error("malformed-encoding");
        }
      } else if (fields[0] === "DELTA") {
        if (fields.length !== 7) throw new Error("malformed-encoding");
        result.delta.push({
          block_id: unescapeField(fields[1]), seq: parseU64(fields[2]),
          actor: unescapeField(fields[3]), base_version: parseU64(fields[4]),
          html: unescapeField(fields[5]),
          covered_sequences: fields[6] ? fields[6].split(",").map(parseU64) : []
        });
      } else if (fields[0] === "COVERED") {
        if (fields.length !== 2) throw new Error("malformed-encoding");
        result.covered.push(parseU64(fields[1]));
      } else if (fields[0] === "REJECTED") {
        if (fields.length !== 5) throw new Error("malformed-encoding");
        result.rejected.push({
          block_id: unescapeField(fields[1]), seq: parseU64(fields[2]),
          code: fields[3], detail: unescapeField(fields[4])
        });
      } else {
        throw new Error("malformed-encoding");
      }
    });
    if (!statusSeen) throw new Error("malformed-encoding");
    return result;
  }
  function normalizeBlockDeltaText(input) {
    return encodeResponse(normalizeBlockDelta(decodeRequest(input)));
  }

  return {
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    MAX_ENTRIES: MAX_ENTRIES,
    MAX_INPUT_CHARS: MAX_INPUT_CHARS,
    MAX_OUTPUT_BYTES: MAX_OUTPUT_BYTES,
    MAX_TOTAL_HTML_BYTES: MAX_TOTAL_HTML_BYTES,
    utf8Bytes: utf8Bytes,
    escapeField: escapeField,
    unescapeField: unescapeField,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeResponse: encodeResponse,
    decodeResponse: decodeResponse,
    normalizeBlockDelta: normalizeBlockDelta,
    normalizeBlockDeltaText: normalizeBlockDeltaText,
    acknowledgeBlockDelta: acknowledgeBlockDelta,
    acknowledged: acknowledgeBlockDelta
  };
});
