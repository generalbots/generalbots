/* #4003 — Vision → Drive: what may be written.
 *
 * Deterministic, DOM-free: exact UTF-8 bytes, the available formats for a
 * selected run, and the conflict-safe filename. The plain-text export carries
 * only the reviewed text (never the server record); JSON carries the technical
 * record and the original/reviewed hashes side by side. The source bytes are
 * read, never rewritten.
 */
(function (global) {
  "use strict";

  var VERSION = 1;
  var MAX_NAME = 120;

  var FORMATS = {
    txt: { extension: "txt", mime: "text/plain;charset=utf-8" },
    md: { extension: "md", mime: "text/markdown;charset=utf-8" },
    json: { extension: "json", mime: "application/json;charset=utf-8" }
  };

  function normalizeNewlines(value) {
    return String(value == null ? "" : value).replace(/\r\n?/g, "\n");
  }

  function utf8Bytes(value) {
    var text = String(value == null ? "" : value);
    if (global.TextEncoder) return new global.TextEncoder().encode(text);
    var out = [];
    for (var index = 0; index < text.length; index += 1) {
      var code = text.charCodeAt(index);
      if (code >= 0xd800 && code <= 0xdbff && index + 1 < text.length) {
        var low = text.charCodeAt(index + 1);
        if (low >= 0xdc00 && low <= 0xdfff) {
          code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
          index += 1;
        }
      }
      if (code < 0x80) out.push(code);
      else if (code < 0x800) out.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
      else if (code < 0x10000) out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
      else out.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 0x3f), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
    }
    return new global.Uint8Array(out);
  }

  var BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

  function bytesToBase64(bytes) {
    var out = "";
    for (var index = 0; index < bytes.length; index += 3) {
      var first = bytes[index];
      var second = index + 1 < bytes.length ? bytes[index + 1] : -1;
      var third = index + 2 < bytes.length ? bytes[index + 2] : -1;
      out += BASE64.charAt(first >> 2);
      out += BASE64.charAt(((first & 3) << 4) | (second < 0 ? 0 : second >> 4));
      out += second < 0 ? "=" : BASE64.charAt(((second & 15) << 2) | (third < 0 ? 0 : third >> 6));
      out += third < 0 ? "=" : BASE64.charAt(third & 63);
    }
    return out;
  }

  /* FNV-1a: a stable, dependency-free content fingerprint, used to recognise
   * our own earlier write during recovery. The server's SHA-256 stays the
   * evidence hash shown to the reviewer. */
  function checksum(bytes) {
    var hash = 0x811c9dc5;
    for (var index = 0; index < bytes.length; index += 1) {
      hash ^= bytes[index];
      hash = (hash + ((hash << 1) + (hash << 4) + (hash << 7) + (hash << 8) + (hash << 24))) >>> 0;
    }
    return ("00000000" + hash.toString(16)).slice(-8);
  }

  function textOf(record) {
    if (!record || typeof record !== "object") return "";
    if (typeof record.text === "string") return normalizeNewlines(record.text);
    if (record.evidence && typeof record.evidence.ocr_text === "string") {
      return normalizeNewlines(record.evidence.ocr_text);
    }
    return "";
  }

  function markdownOf(record) {
    if (!record || typeof record !== "object") return "";
    var outputs = record.outputs || record.output || null;
    if (outputs && typeof outputs.markdown === "string") return normalizeNewlines(outputs.markdown);
    if (typeof record.markdown === "string") return normalizeNewlines(record.markdown);
    if (record.layout && typeof record.layout.markdown === "string") {
      return normalizeNewlines(record.layout.markdown);
    }
    return "";
  }

  function reviewedText(record, edited) {
    return normalizeNewlines(edited != null ? edited : textOf(record));
  }

  function sourceName(record) {
    return String(
      (record && record.parameters && record.parameters.filename) ||
      (record && (record.filename || record.name)) || "vision-result"
    );
  }

  function safeBase(value) {
    var text = String(value == null ? "" : value)
      .replace(/\.[A-Za-z0-9]{1,8}$/, "")
      .replace(/[\u0000-\u001f\u007f\\/:*?"<>|]+/g, "-")
      .replace(/\s+/g, " ")
      .replace(/^[\s.-]+|[\s.-]+$/g, "");
    if (!text) text = "vision-result";
    return text.slice(0, MAX_NAME);
  }

  function withExtension(fileName, extension) {
    return safeBase(fileName) + "." + extension;
  }

  function folderOf(path) {
    var value = String(path == null ? "" : path).replace(/^\/+|\/+$/g, "");
    var cut = value.lastIndexOf("/");
    return cut < 0 ? "" : value.slice(0, cut);
  }

  function fileNameOf(path) {
    var value = String(path == null ? "" : path).replace(/\/+$/g, "");
    var cut = value.lastIndexOf("/");
    return cut < 0 ? value : value.slice(cut + 1);
  }

  function joinPath(folder, fileName) {
    var dir = String(folder == null ? "" : folder).replace(/^\/+|\/+$/g, "");
    var name = String(fileName == null ? "" : fileName).replace(/^\/+/g, "");
    return dir ? dir + "/" + name : name;
  }

  function existsIn(existing, fileName) {
    var wanted = String(fileName == null ? "" : fileName).toLowerCase();
    return (Array.isArray(existing) ? existing : []).some(function (entry) {
      return String(entry == null ? "" : entry).toLowerCase() === wanted;
    });
  }

  /* Default to a new name, never the source name. A collision adds a counter
   * without touching the existing output. */
  function uniqueFileName(record, extension, existing, preferred) {
    var base = safeBase(preferred || safeBase(sourceName(record)) + " - reviewed");
    var candidate = withExtension(base, extension);
    if (!existsIn(existing, candidate)) return candidate;
    for (var counter = 2; counter < 1000; counter += 1) {
      candidate = withExtension(base + " (" + counter + ")", extension);
      if (!existsIn(existing, candidate)) return candidate;
    }
    return withExtension(base + " (" + Date.now() + ")", extension);
  }

  function formatsFor(record) {
    var formats = [];
    if (reviewedText(record, null).trim()) {
      formats.push("txt");
      if (markdownOf(record).trim()) formats.push("md");
    }
    if (record && typeof record === "object") formats.push("json");
    return formats;
  }

  function recordSubset(record) {
    var copy = {};
    ["id", "kind", "status", "capability", "engine", "evidence", "parameters", "created_at"]
      .forEach(function (key) {
        if (record && record[key] != null) copy[key] = record[key];
      });
    return copy;
  }

  function buildSnapshot(record, input) {
    var options = input || {};
    var formats = formatsFor(record);
    var format = options.format ? String(options.format) : (formats[0] || "json");
    return {
      version: VERSION,
      runId: record && record.id != null ? String(record.id) : "",
      kind: record && record.kind ? String(record.kind) : "",
      sourceName: sourceName(record),
      sourceSha256: record && record.evidence && record.evidence.sha256
        ? String(record.evidence.sha256) : "",
      folder: String(options.folder == null ? "" : options.folder).replace(/^\/+|\/+$/g, ""),
      bucket: String(options.bucket == null ? "" : options.bucket),
      fileName: String(options.fileName == null ? "" : options.fileName),
      format: format
    };
  }

  /* Serialize the reviewed result. Returns `{ ok:false, error }` instead of
   * throwing so a caller keeps the reviewer's text on every failure path. */
  function serialize(record, input) {
    var options = input || {};
    var snapshot = buildSnapshot(record, options);
    var meta = FORMATS[snapshot.format];
    if (!meta) return { ok: false, error: "unsupported_format", snapshot: snapshot };
    if (formatsFor(record).indexOf(snapshot.format) < 0) {
      return { ok: false, error: "unsupported_format", snapshot: snapshot };
    }
    var reviewed = reviewedText(record, options.reviewedText);
    var original = textOf(record);
    var text = "";
    if (snapshot.format === "txt") {
      if (!reviewed.trim()) return { ok: false, error: "empty_text", snapshot: snapshot };
      text = reviewed;
    } else if (snapshot.format === "md") {
      text = markdownOf(record);
      if (!text.trim()) return { ok: false, error: "empty_text", snapshot: snapshot };
    } else {
      /* The revision names the reviewed content, not the final file bytes:
       * a document containing its own byte hash would be self-referential. */
      snapshot.revision = checksum(utf8Bytes([
        snapshot.runId, snapshot.format, snapshot.sourceSha256,
        checksum(utf8Bytes(reviewed))
      ].join(":")));
      text = JSON.stringify({
        version: VERSION,
        run: {
          id: snapshot.runId,
          kind: snapshot.kind,
          status: record && record.status ? record.status : "",
          created_at: record && record.created_at ? record.created_at : null
        },
        revision: snapshot.revision,
        source: { file_name: snapshot.sourceName, sha256: snapshot.sourceSha256 },
        result: {
          reviewed_text: reviewed,
          original_text: original,
          original_checksum: checksum(utf8Bytes(original)),
          reviewed_checksum: checksum(utf8Bytes(reviewed))
        },
        record: recordSubset(record)
      }, null, 2) + "\n";
    }
    var bytes = utf8Bytes(text);
    if (!snapshot.revision) snapshot.revision = checksum(bytes);
    var fileName = snapshot.fileName
      ? withExtension(snapshot.fileName, meta.extension)
      : uniqueFileName(record, meta.extension, options.existingNames, null);
    snapshot.fileName = fileName;
    snapshot.path = joinPath(snapshot.folder, fileName);
    var output = {
      ok: true,
      snapshot: snapshot,
      format: snapshot.format,
      fileName: fileName,
      path: snapshot.path,
      mime: meta.mime,
      extension: meta.extension,
      text: text,
      bytes: bytes,
      checksum: checksum(bytes),
      idempotencyKey: ""
    };
    output.idempotencyKey = checksum(utf8Bytes([
      "vision-drive", VERSION, snapshot.runId, snapshot.revision,
      snapshot.folder, fileName, snapshot.format, output.checksum
    ].join(":")));
    snapshot.idempotencyKey = output.idempotencyKey;
    output.snapshot = snapshot;
    return output;
  }

  global.GBVisionDriveFormat = {
    VERSION: VERSION,
    FORMATS: FORMATS,
    normalizeNewlines: normalizeNewlines,
    utf8Bytes: utf8Bytes,
    bytesToBase64: bytesToBase64,
    checksum: checksum,
    textOf: textOf,
    markdownOf: markdownOf,
    reviewedText: reviewedText,
    sourceName: sourceName,
    safeBase: safeBase,
    withExtension: withExtension,
    folderOf: folderOf,
    fileNameOf: fileNameOf,
    joinPath: joinPath,
    existsIn: existsIn,
    uniqueFileName: uniqueFileName,
    formatsFor: formatsFor,
    buildSnapshot: buildSnapshot,
    serialize: serialize
  };
})(typeof window !== "undefined" ? window : globalThis);
