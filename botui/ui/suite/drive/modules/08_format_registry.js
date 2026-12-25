"use strict";

/* #4661 — Core registry data access, byte readers, text detection and extension lookup. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (E.available) return;
  if (typeof root.GB_DRIVE_FORMAT_REGISTRY_V1 === "undefined") { E.available = false; return; }
  var DATA = root.GB_DRIVE_FORMAT_REGISTRY_V1;
  if (!DATA) {
    root.DriveFormatRegistry = {
      version: "unavailable",
      available: false,
      error: "format_registry_data_missing",
      detectFormat: function () { return { catalogued: false, format: null }; },
      extractMetadata: function () { return null; },
      extractMetadataAsync: function () { return Promise.resolve(null); },
      keyFacts: function () { return []; },
      badgeForName: function () { return { label: "FILE", tone: "neutral", icon: "file", format: null }; },
      describeName: function () { return null; }
    };
    return;
  }

  var FORMATS = DATA.formats || [];
  var BY_ID = {};
  var EXTENSION_INDEX = {};
  var LIMITS = DATA.limits || {};
  var MAX_METADATA_BYTES = LIMITS.maxMetadataBytes || 8388608;
  var MAX_ARCHIVE_ENTRIES = LIMITS.maxArchiveEntries || 2000;
  var MAX_TOP_LEVEL_NAMES = LIMITS.maxTopLevelNames || 100;
  var MAX_TEXT_BYTES = LIMITS.maxTextBytes || 1048576;
  var MAX_TAR_SCAN_BYTES = LIMITS.maxTarScanBytes || 16777216;

  /* Longest extension first so ".tar.gz" wins over ".gz". */
  var EXTENSIONS = [];
  FORMATS.forEach(function (format) {
    BY_ID[format.id] = format;
    (format.extensions || []).forEach(function (ext) {
      var key = String(ext).toLowerCase();
      EXTENSIONS.push({ ext: key, format: format });
      if (!EXTENSION_INDEX[key]) EXTENSION_INDEX[key] = format;
    });
  });
  EXTENSIONS.sort(function (a, b) { return b.ext.length - a.ext.length; });

  var HEX_CACHE = {};
  function hexBytes(hex) {
    if (HEX_CACHE[hex]) return HEX_CACHE[hex];
    var clean = String(hex || "").replace(/\s+/g, "");
    var out = new Uint8Array(Math.floor(clean.length / 2));
    for (var i = 0; i < out.length; i++) {
      out[i] = parseInt(clean.substr(i * 2, 2), 16);
    }
    HEX_CACHE[hex] = out;
    return out;
  }

  function toBytes(input) {
    if (!input) return new Uint8Array(0);
    if (input instanceof Uint8Array) return input;
    if (input instanceof ArrayBuffer) return new Uint8Array(input);
    if (ArrayBuffer.isView && ArrayBuffer.isView(input)) {
      return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
    }
    if (typeof input.length === "number") return new Uint8Array(input);
    return new Uint8Array(0);
  }

  function hexMatches(bytes, offset, hex) {
    if (offset < 0 || !hex) return false;
    var expected = hexBytes(hex);
    if (offset + expected.length > bytes.length) return false;
    for (var i = 0; i < expected.length; i++) {
      if (bytes[offset + i] !== expected[i]) return false;
    }
    return true;
  }

  function indexOfBytes(bytes, needle, start, end) {
    var target = typeof needle === "string" ? asciiBytes(needle) : needle;
    if (!target.length) return -1;
    var from = Math.max(0, start || 0);
    var to = Math.min(bytes.length, end === undefined ? bytes.length : end);
    var first = target[0];
    for (var i = from; i <= to - target.length; i++) {
      if (bytes[i] !== first) continue;
      var ok = true;
      for (var j = 1; j < target.length; j++) {
        if (bytes[i + j] !== target[j]) { ok = false; break; }
      }
      if (ok) return i;
    }
    return -1;
  }

  function asciiBytes(text) {
    var out = new Uint8Array(text.length);
    for (var i = 0; i < text.length; i++) out[i] = text.charCodeAt(i) & 0xff;
    return out;
  }

  function ascii(bytes, offset, length) {
    var end = Math.min(bytes.length, offset + length);
    if (offset < 0 || offset >= bytes.length) return "";
    var result = "";
    for (var i = offset; i < end; i++) {
      var c = bytes[i];
      if (c === 0) break;
      result += String.fromCharCode(c);
    }
    return result;
  }

  function decodeUtf8(bytes, start, end) {
    var view = bytes.subarray(Math.max(0, start || 0), Math.min(bytes.length, end === undefined ? bytes.length : end));
    if (typeof TextDecoder !== "undefined") {
      try {
        return new TextDecoder("utf-8", { fatal: false }).decode(view);
      } catch (error) { /* fall through */ }
    }
    var out = "";
    for (var i = 0; i < view.length; i++) out += String.fromCharCode(view[i]);
    return out;
  }

  function decodeText(bytes, limit) {
    var end = Math.min(bytes.length, limit === undefined ? MAX_TEXT_BYTES : limit);
    if (end >= 3 && bytes[0] === 0xEF && bytes[1] === 0xBB && bytes[2] === 0xBF) {
      return { text: decodeUtf8(bytes, 3, end), encoding: "UTF-8 (BOM)" };
    }
    if (end >= 2 && bytes[0] === 0xFF && bytes[1] === 0xFE) {
      return { text: decodeUtf16(bytes, 2, end, true), encoding: "UTF-16LE" };
    }
    if (end >= 2 && bytes[0] === 0xFE && bytes[1] === 0xFF) {
      return { text: decodeUtf16(bytes, 2, end, false), encoding: "UTF-16BE" };
    }
    if (isValidUtf8(bytes, end)) {
      return { text: decodeUtf8(bytes, 0, end), encoding: "UTF-8" };
    }
    var latin = "";
    for (var i = 0; i < end; i++) latin += String.fromCharCode(bytes[i]);
    return { text: latin, encoding: "latin-1" };
  }

  function decodeUtf16(bytes, start, end, little) {
    var out = "";
    for (var i = start; i + 1 < end; i += 2) {
      var code = little ? bytes[i] | (bytes[i + 1] << 8) : (bytes[i] << 8) | bytes[i + 1];
      out += String.fromCharCode(code);
    }
    return out;
  }

  function isValidUtf8(bytes, end) {
    var limit = Math.min(bytes.length, end || bytes.length, 8192);
    var i = 0;
    while (i < limit) {
      var b = bytes[i];
      if (b < 0x80) { i++; continue; }
      var need = 0;
      if ((b & 0xE0) === 0xC0) need = 1;
      else if ((b & 0xF0) === 0xE0) need = 2;
      else if ((b & 0xF8) === 0xF0) need = 3;
      else return false;
      if (i + need >= limit) return true; // split multi-byte sequence at the sample edge
      for (var j = 1; j <= need; j++) {
        if ((bytes[i + j] & 0xC0) !== 0x80) return false;
      }
      i += need + 1;
    }
    return true;
  }

  function looksLikeText(bytes) {
    if (!bytes.length) return false;
    var sample = bytes.subarray(0, Math.min(bytes.length, 8192));
    var i = 0;
    if (sample.length >= 2 &&
        ((sample[0] === 0xFF && sample[1] === 0xFE) || (sample[0] === 0xFE && sample[1] === 0xFF))) {
      return true;
    }
    if (!isValidUtf8(sample, sample.length)) return false;
    var text = decodeUtf8(sample, 0, sample.length);
    var control = 0;
    for (var c = 0; c < text.length; c++) {
      var code = text.charCodeAt(c);
      if (code === 0) return false;
      if (code < 32 && code !== 9 && code !== 10 && code !== 13) control++;
    }
    return control <= Math.max(0, Math.floor(text.length * 0.02));
  }

  function u16le(bytes, offset) {
    return (bytes[offset] | (bytes[offset + 1] << 8)) >>> 0;
  }
  function u16be(bytes, offset) {
    return ((bytes[offset] << 8) | bytes[offset + 1]) >>> 0;
  }
  function u32le(bytes, offset) {
    return (bytes[offset] | (bytes[offset + 1] << 8) | (bytes[offset + 2] << 16) |
      (bytes[offset + 3] << 24)) >>> 0;
  }
  function u32be(bytes, offset) {
    return ((bytes[offset] << 24) | (bytes[offset + 1] << 16) |
      (bytes[offset + 2] << 8) | bytes[offset + 3]) >>> 0;
  }
  function u64le(bytes, offset) {
    var low = u32le(bytes, offset);
    var high = u32le(bytes, offset + 4);
    return high * 4294967296 + low;
  }

  function safeRatio(compressed, uncompressed) {
    if (!uncompressed || !isFinite(uncompressed)) return null;
    if (!compressed || compressed === 0) return null;
    return Math.round((uncompressed / compressed) * 100) / 100;
  }

  function dosTime(time, date) {
    if (!date) return null;
    var year = 1980 + ((date >> 9) & 0x7f);
    var month = (date >> 5) & 0x0f;
    var day = date & 0x1f;
    var hour = (time >> 11) & 0x1f;
    var minute = (time >> 5) & 0x3f;
    var second = (time & 0x1f) * 2;
    if (!month || !day) return null;
    function pad(n) { return n < 10 ? "0" + n : String(n); }
    return year + "-" + pad(month) + "-" + pad(day) + "T" + pad(hour) + ":" +
      pad(minute) + ":" + pad(second);
  }

  function extensionForName(name) {
    var lower = String(name || "").toLowerCase();
    var base = lower.split("/").pop().split("\\").pop();
    var best = null;
    for (var i = 0; i < EXTENSIONS.length; i++) {
      var ext = EXTENSIONS[i].ext;
      if (base.length > ext.length + 1 && base.slice(-(ext.length + 1)) === "." + ext) {
        var candidate = EXTENSIONS[i].format;
        if (!best) {
          best = { extension: ext, format: candidate };
          continue;
        }
        if (ext.length !== best.extension.length) break;
        // Ambiguous extension (.ts = TypeScript source or MPEG-TS): prefer the
        // text/code entry for extension lookup; sniffing still promotes a
        // binary MPEG-TS payload to its real format.
        var media = function (f) { return f.category === "video" || f.category === "audio"; };
        if (media(best.format) && !media(candidate)) {
          best = { extension: ext, format: candidate };
        }
      }
    }
    if (best) return best;
    var dot = base.lastIndexOf(".");
    if (dot > 0 && dot < base.length - 1) {
      var last = base.slice(dot + 1);
      return EXTENSION_INDEX[last] ? { extension: last, format: EXTENSION_INDEX[last] }
        : { extension: last, format: null };
    }
    return { extension: "", format: null };
  }

  function formatById(id) {
    return BY_ID[id] || null;
  }

  function formatByName(name) {
    var info = extensionForName(name);
    return info ? info.format : null;
  }

  function isTextEntry(entry) {
    if (!entry) return false;
    if (entry.sniff === "text") return true;
    return entry.renderer === "text" || entry.renderer === "rich-text" ||
      entry.category === "text" || entry.category === "config" ||
      entry.category === "email" || entry.category === "calendar" || entry.category === "contact";
  }

  function textFormatAllowed(entry, bytes) {
    if (!entry || !isTextEntry(entry)) return false;
    if (entry.id === "rtf") return hexMatches(bytes, 0, "7B5C727466");
    return true;
  }

  E.BY_ID = BY_ID;
  E.DATA = DATA;
  E.EXTENSIONS = EXTENSIONS;
  E.EXTENSION_INDEX = EXTENSION_INDEX;
  E.FORMATS = FORMATS;
  E.HEX_CACHE = HEX_CACHE;
  E.LIMITS = LIMITS;
  E.MAX_ARCHIVE_ENTRIES = MAX_ARCHIVE_ENTRIES;
  E.MAX_METADATA_BYTES = MAX_METADATA_BYTES;
  E.MAX_TAR_SCAN_BYTES = MAX_TAR_SCAN_BYTES;
  E.MAX_TEXT_BYTES = MAX_TEXT_BYTES;
  E.MAX_TOP_LEVEL_NAMES = MAX_TOP_LEVEL_NAMES;
  E.ascii = ascii;
  E.asciiBytes = asciiBytes;
  E.decodeText = decodeText;
  E.decodeUtf16 = decodeUtf16;
  E.decodeUtf8 = decodeUtf8;
  E.dosTime = dosTime;
  E.extensionForName = extensionForName;
  E.formatById = formatById;
  E.formatByName = formatByName;
  E.hexBytes = hexBytes;
  E.hexMatches = hexMatches;
  E.indexOfBytes = indexOfBytes;
  E.isTextEntry = isTextEntry;
  E.isValidUtf8 = isValidUtf8;
  E.looksLikeText = looksLikeText;
  E.safeRatio = safeRatio;
  E.textFormatAllowed = textFormatAllowed;
  E.toBytes = toBytes;
  E.u16be = u16be;
  E.u16le = u16le;
  E.u32be = u32be;
  E.u32le = u32le;
  E.u64le = u64le;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
