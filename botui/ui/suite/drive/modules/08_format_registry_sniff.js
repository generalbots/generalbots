"use strict";

/* #4661 — Magic-byte signature matching and format detection precedence/spoofing. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var BY_ID = E.BY_ID,
    DATA = E.DATA,
    EXTENSIONS = E.EXTENSIONS,
    EXTENSION_INDEX = E.EXTENSION_INDEX,
    FORMATS = E.FORMATS,
    HEX_CACHE = E.HEX_CACHE,
    LIMITS = E.LIMITS,
    MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    MAX_METADATA_BYTES = E.MAX_METADATA_BYTES,
    MAX_TAR_SCAN_BYTES = E.MAX_TAR_SCAN_BYTES,
    MAX_TEXT_BYTES = E.MAX_TEXT_BYTES,
    MAX_TOP_LEVEL_NAMES = E.MAX_TOP_LEVEL_NAMES,
    ascii = E.ascii,
    asciiBytes = E.asciiBytes,
    decodeText = E.decodeText,
    decodeUtf16 = E.decodeUtf16,
    decodeUtf8 = E.decodeUtf8,
    dosTime = E.dosTime,
    extensionForName = E.extensionForName,
    formatById = E.formatById,
    formatByName = E.formatByName,
    hexBytes = E.hexBytes,
    hexMatches = E.hexMatches,
    indexOfBytes = E.indexOfBytes,
    isTextEntry = E.isTextEntry,
    isValidUtf8 = E.isValidUtf8,
    looksLikeText = E.looksLikeText,
    safeRatio = E.safeRatio,
    textFormatAllowed = E.textFormatAllowed,
    toBytes = E.toBytes,
    u16be = E.u16be,
    u16le = E.u16le,
    u32be = E.u32be,
    u32le = E.u32le,
    u64le = E.u64le,
    archiveResultBase = E.archiveResultBase,
    extract7zArchive = E.extract7zArchive,
    extractArArchive = E.extractArArchive,
    extractGzipArchive = E.extractGzipArchive,
    extractIsoFacts = E.extractIsoFacts,
    extractRarArchive = E.extractRarArchive,
    extractTarArchive = E.extractTarArchive,
    parseZipEntries = E.parseZipEntries,
    readVint = E.readVint,
    topLevelNames = E.topLevelNames,
    zipHasMarker = E.zipHasMarker;
  function signatureMatches(entry, sig, bytes, ctx) {
    var offset = sig.offset === "footer" ? bytes.length - 512 : Number(sig.offset || 0);
    if (!hexMatches(bytes, offset, sig.hex)) return false;
    if (sig.andHex) {
      var aoff = Number(sig.andOffset || 0);
      if (!hexMatches(bytes, aoff, sig.andHex)) return false;
    }
    if (sig.ftypBrands && sig.ftypBrands.length) {
      var brand = ascii(bytes, 8, 4);
      if (brand.length < 4) return false;
      var matched = false;
      for (var i = 0; i < sig.ftypBrands.length; i++) {
        if (brand.toLowerCase() === String(sig.ftypBrands[i]).toLowerCase()) { matched = true; break; }
      }
      if (!matched) return false;
    }
    if (sig.zipMarkers && sig.zipMarkers.length) {
      var zip = parseZipEntries(bytes, ctx);
      if (!zip.entries.length && !zip.entryCount) return false;
      for (var m = 0; m < sig.zipMarkers.length; m++) {
        if (zipHasMarker(zip, sig.zipMarkers[m], bytes)) return true;
      }
      return false;
    }
    return true;
  }

  function hasSignatureMatch(entry, bytes, ctx) {
    if (!entry || !entry.signatures) return false;
    for (var i = 0; i < entry.signatures.length; i++) {
      if (signatureMatches(entry, entry.signatures[i], bytes, ctx)) return true;
    }
    return false;
  }

  function sniffMatches(entry, bytes, ctx) {
    if (!entry || !entry.sniff) return false;
    if (entry.sniff === "text") return looksLikeText(bytes);
    if (entry.sniff === "svg") {
      if (!looksLikeText(bytes)) return false;
      var head = decodeUtf8(bytes, 0, Math.min(bytes.length, 4096)).toLowerCase();
      return head.indexOf("<svg") !== -1;
    }
    if (entry.sniff === "stl") {
      if (looksLikeText(bytes)) {
        var trimmed = decodeUtf8(bytes, 0, Math.min(bytes.length, 512)).replace(/^\s+/, "").toLowerCase();
        return trimmed.indexOf("solid") === 0;
      }
      return bytes.length >= 84 && (bytes.length - 84) % 50 === 0;
    }
    if (entry.sniff === "binary") return false;
    if (entry.sniff === "riff-webp" || entry.sniff === "riff-wav" ||
        entry.sniff === "riff-avi") return hasSignatureMatch(entry, bytes, ctx);
    return false;
  }

  function entryMatches(entry, bytes, ctx) {
    if (!entry) return false;
    if (entry.signatures && entry.signatures.length) {
      return hasSignatureMatch(entry, bytes, ctx);
    }
    if (entry.sniff === "binary") return false;
    return sniffMatches(entry, bytes, ctx);
  }

  function specificity(entry) {
    var score = 0;
    if (entry.zipMarkers && entry.zipMarkers.length) score += 4;
    (entry.signatures || []).forEach(function (sig) {
      if (sig.ftypBrands && sig.ftypBrands.length) score += 3;
      if (sig.andHex) score += 2;
      if (sig.offset === "footer") score += 2;
      if (sig.hex && sig.hex.length >= 12) score += 1;
    });
    if (entry.sniff) score += 1;
    if (entry.generic) score -= 1;
    return score;
  }

  function detectionResult(format, method, confidence, extra) {
    return Object.assign({
      method: method,
      confidence: confidence,
      format: format || null,
      formatId: format ? format.id : null,
      mime: format ? (format.mime && format.mime[0]) || null : null,
      category: format ? format.category : "unknown",
      warnings: [],
      mismatch: false,
      spoofed: false,
      expectedExtension: null,
      extension: null,
      extensionCatalogued: false,
      catalogued: !!format,
      declaredMime: null
    }, extra || {});
  }

  function detectFormat(input, fileName, declaredMime) {
    var bytes = toBytes(input);
    var ctx = {};
    var extInfo = extensionForName(fileName);
    var expected = extInfo ? extInfo.format : null;
    var expectedId = expected ? expected.id : null;
    var base = {
      expectedExtension: extInfo ? extInfo.extension : null,
      extension: extInfo ? extInfo.extension : null,
      extensionCatalogued: !!(extInfo && extInfo.format),
      declaredMime: declaredMime || null
    };

    if (!bytes.length) {
      return detectionResult(null, "none", "low", Object.assign(base, {
        catalogued: false,
        warnings: ["empty-file"]
      }));
    }

    // A password-protected OOXML package is an OLE2 container under a
    // .docx/.xlsx/.pptx name; report the extension's identity as encrypted.
    if (hexMatches(bytes, 0, "D0CF11E0A1B11AE1") && expectedId &&
        (expectedId === "docx" || expectedId === "xlsx" || expectedId === "pptx" || expectedId === "ods")) {
      return detectionResult(expected, "magic", "high", Object.assign(base, {
        encryptedOfficeContainer: true,
        warnings: ["office-encrypted-container"]
      }));
    }

    if (expected && entryMatches(expected, bytes, ctx)) {
      var method = (expected.signatures && expected.signatures.length) ? "magic" : "sniff";
      if (expected.signatures && expected.signatures.length === 0 && expected.sniff === "text") method = "text+extension";
      var result = detectionResult(expected, method, "high", base);
      if (expected.sniff === "text" || expected.sniff === "svg" || expected.sniff === "stl") {
        if (expected.signatures && expected.signatures.length) method = "magic";
        result.method = method;
      }
      return result;
    }

    var matches = [];
    for (var i = 0; i < FORMATS.length; i++) {
      var candidate = FORMATS[i];
      if (!candidate.signatures || !candidate.signatures.length) continue;
      if (candidate.sniff === "binary") continue;
      if (hasSignatureMatch(candidate, bytes, ctx)) matches.push(candidate);
    }
    if (matches.length) {
      matches.sort(function (a, b) { return specificity(b) - specificity(a); });
      var detected = matches[0];
      var sharesExtension = !!(expected && detected.extensions &&
        detected.extensions.indexOf(extInfo && extInfo.extension) !== -1);
      var mismatch = !!(expected && detected.id !== expected.id && !sharesExtension);
      var warnings = [];
      if (mismatch) warnings.push("extension-spoofed");
      if (!expected) warnings.push("extension-not-catalogued");
      return detectionResult(detected, "magic", "high", Object.assign(base, {
        mismatch: mismatch,
        spoofed: mismatch,
        catalogued: true,
        warnings: warnings
      }));
    }

    if (looksLikeText(bytes)) {
      if (expected && textFormatAllowed(expected, bytes)) {
        return detectionResult(expected, "text+extension", "medium", Object.assign(base, {
          catalogued: true
        }));
      }
      var textFormat = BY_ID.txt;
      var spoof = !!(expected && expected.id !== "txt");
      var textWarnings = [];
      if (spoof) textWarnings.push("extension-spoofed");
      if (!expected) textWarnings.push("extension-not-catalogued");
      return detectionResult(textFormat, "text", spoof ? "high" : "medium", Object.assign(base, {
        mismatch: spoof,
        spoofed: spoof,
        catalogued: !!expected,
        warnings: textWarnings
      }));
    }

    if (expected) {
      return detectionResult(expected, "extension", "low", Object.assign(base, {
        catalogued: true,
        warnings: ["signature-not-recognised"]
      }));
    }

    return detectionResult(null, "none", "low", Object.assign(base, {
      catalogued: false,
      warnings: ["format-not-catalogued"]
    }));
  }

  E.detectFormat = detectFormat;
  E.detectionResult = detectionResult;
  E.entryMatches = entryMatches;
  E.hasSignatureMatch = hasSignatureMatch;
  E.signatureMatches = signatureMatches;
  E.sniffMatches = sniffMatches;
  E.specificity = specificity;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
