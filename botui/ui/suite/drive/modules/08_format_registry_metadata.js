"use strict";

/* #4661 — Public extractMetadata contract, SHA-256 and DriveFormatRegistry export. */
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
    zipHasMarker = E.zipHasMarker,
    detectFormat = E.detectFormat,
    detectionResult = E.detectionResult,
    entryMatches = E.entryMatches,
    hasSignatureMatch = E.hasSignatureMatch,
    signatureMatches = E.signatureMatches,
    sniffMatches = E.sniffMatches,
    specificity = E.specificity,
    extractArchiveFacts = E.extractArchiveFacts,
    extractDocumentFacts = E.extractDocumentFacts,
    extractImageFacts = E.extractImageFacts,
    extractMediaFacts = E.extractMediaFacts,
    BADGE_LABEL = E.BADGE_LABEL,
    badgeForName = E.badgeForName,
    describeName = E.describeName,
    extract3dFacts = E.extract3dFacts,
    extractBinaryFacts = E.extractBinaryFacts,
    extractDatabaseFacts = E.extractDatabaseFacts,
    extractFontFacts = E.extractFontFacts,
    extractTextFacts = E.extractTextFacts,
    formatBytes = E.formatBytes,
    keyFacts = E.keyFacts,
    topFact = E.topFact;
  function statusCodeFor(status) {
    return "metadata-" + String(status || "ok").replace(/_/g, "-");
  }

  function extractMetadata(input, fileName, options) {
    var opts = options || {};
    var bytes = toBytes(input);
    var name = fileName || "file";
    var metadata = {
      registry_version: DATA.version,
      schema: DATA.schema,
      status: "ok",
      status_code: "metadata-ok",
      format: null,
      detection: null,
      file: {
        name: name,
        size: bytes.length,
        sha256: opts.sha256 || null,
        modified: opts.modified || null,
        created: opts.created || null,
        etag: opts.etag || null
      },
      facts: {},
      warnings: [],
      errors: [],
      limits: {
        maxMetadataBytes: MAX_METADATA_BYTES,
        maxArchiveEntries: MAX_ARCHIVE_ENTRIES,
        maxTopLevelNames: MAX_TOP_LEVEL_NAMES,
        maxTextBytes: MAX_TEXT_BYTES,
        maxTarScanBytes: MAX_TAR_SCAN_BYTES,
        readTruncated: false
      }
    };
    if (!bytes.length) {
      metadata.status = "empty";
      metadata.status_code = statusCodeFor("empty");
      metadata.detection = detectFormat(bytes, name);
      return metadata;
    }

    var ctx = {};
    var detection = detectFormat(bytes, name, opts.declaredMime);
    metadata.detection = detection;
    var format = detection.format;
    if (format) {
      metadata.format = {
        id: format.id,
        name: format.name,
        category: format.category,
        mime: (format.mime && format.mime[0]) || null,
        mimes: format.mime || [],
        extensions: format.extensions || [],
        primaryExtension: (format.extensions && format.extensions[0]) || null,
        renderer: format.renderer,
        previewable: !!format.previewable,
        icon: format.icon,
        tone: format.tone,
        fields: format.fields || [],
        officeKind: format.officeKind || null
      };
    }
    if (detection.warnings && detection.warnings.length) {
      metadata.warnings = metadata.warnings.concat(detection.warnings);
    }
    if (!format) {
      metadata.status = "not_catalogued";
      metadata.status_code = statusCodeFor(metadata.status);
      return metadata;
    }

    if (detection.encryptedOfficeContainer) {
      metadata.status = "encrypted";
      metadata.facts.document = { title: null, author: null, pages: null, encrypted: true, formatVersion: "OLE2" };
    }

    try {
      if (format.category === "archive" || format.category === "disk-image" ||
          format.id === "docx" || format.id === "xlsx" || format.id === "pptx" ||
          format.id === "ods" || format.id === "odt" || format.id === "odp" ||
          format.id === "epub" || format.id === "pages" || format.id === "numbers" || format.id === "key") {
        var archiveInfo = extractArchiveFacts(format, bytes, ctx);
        if (archiveInfo.archive) {
          metadata.facts.archive = archiveInfo.archive;
          if (archiveInfo.archive.corrupt) { metadata.status = "corrupt"; metadata.warnings.push("archive-corrupt"); }
          else if (archiveInfo.archive.truncated) {
            if (metadata.status === "ok") metadata.status = "truncated";
            metadata.warnings.push("archive-truncated");
          }
          if (archiveInfo.archive.encrypted === true) {
            metadata.warnings.push("archive-encrypted");
            if (metadata.status === "ok") metadata.status = "encrypted";
          }
        }
      }
      if (format.id === "pdf" || format.id === "docx" || format.id === "xlsx" ||
          format.id === "pptx" || format.id === "ods" || format.id === "odt" ||
          format.id === "odp" || format.id === "pages" || format.id === "numbers" ||
          format.id === "key" || format.id === "doc" || format.id === "xls" ||
          format.id === "ppt" || format.id === "msg" || format.id === "epub") {
        var df = extractDocumentFacts(format, bytes, ctx);
        if (df.specific) metadata.facts.document = df.specific;
        if (df.specific && df.specific.truncated && metadata.status === "ok") {
          metadata.status = "truncated";
          metadata.warnings.push("pdf-truncated");
        }
        if (df.specific && df.specific.encrypted === true && metadata.status === "ok") {
          metadata.status = "encrypted";
          metadata.warnings.push("document-encrypted");
        }
      }
      if (format.category === "image") metadata.facts.image = extractImageFacts(format, bytes);
      if (format.category === "audio" || format.category === "video") {
        metadata.facts.media = extractMediaFacts(format, bytes);
      }
      if (format.category === "font") metadata.facts.font = extractFontFacts(format, bytes);
      if (format.category === "executable" || format.category === "installer") {
        metadata.facts.binary = extractBinaryFacts(format, bytes);
      }
      if (format.id === "iso" || format.id === "dmg") metadata.facts.binary = extractBinaryFacts(format, bytes);
      if (format.category === "database") metadata.facts.database = extractDatabaseFacts(bytes);
      if (format.category === "3d" || format.category === "cad") metadata.facts.model = extract3dFacts(format, bytes);
      if (isTextEntry(format) || format.sniff === "text" || format.id === "eml" ||
          format.id === "ics" || format.id === "vcf" || format.id === "m3u" || format.id === "m3u8" ||
          format.id === "obj" || format.id === "gltf" || format.id === "step") {
        var tf = extractTextFacts(format, bytes);
        if (format.id === "eml") metadata.facts.email = tf;
        else if (format.id === "ics") metadata.facts.calendar = tf;
        else if (format.id === "vcf") metadata.facts.contact = tf;
        else metadata.facts.text = tf;
        if (tf.byteLimited) metadata.warnings.push("text-preview-truncated");
      }
    } catch (error) {
      metadata.warnings.push("metadata-extractor-error");
      metadata.errors.push(String(error && error.message ? error.message : error));
      if (metadata.status === "ok") metadata.status = "partial";
    }

    if (!detection.extensionCatalogued && detection.method === "text" && !detection.catalogued) {
      if (metadata.status === "ok") metadata.status = "not_catalogued";
    }
    if (detection.method === "extension") {
      metadata.warnings.push("detected-by-extension-only");
      if (metadata.status === "ok") metadata.status = "partial";
    }
    if (opts.readTruncated) {
      metadata.limits.readTruncated = true;
      metadata.warnings.push("metadata-read-bounded");
      if (metadata.status === "ok") metadata.status = "partial";
    }
    metadata.status_code = statusCodeFor(metadata.status);
    return metadata;
  }

  function computeSha256(input) {
    var bytes = toBytes(input);
    return new Promise(function (resolve) {
      try {
        if (typeof crypto !== "undefined" && crypto.subtle && crypto.subtle.digest) {
          var copy = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
          crypto.subtle.digest("SHA-256", copy).then(function (digest) {
            var view = new Uint8Array(digest);
            var hex = "";
            for (var i = 0; i < view.length; i++) {
              hex += (view[i] < 16 ? "0" : "") + view[i].toString(16);
            }
            resolve(hex);
          }, function () { resolve(null); });
          return;
        }
      } catch (error) { /* resolve null */ }
      resolve(null);
    });
  }

  function extractMetadataAsync(blob, fileName, options) {
    var opts = options || {};
    if (!blob || typeof blob.size !== "number") {
      return Promise.resolve(null);
    }
    var bounded = blob.size > MAX_METADATA_BYTES;
    var slice = bounded ? blob.slice(0, MAX_METADATA_BYTES) : blob;
    var read = typeof slice.arrayBuffer === "function"
      ? slice.arrayBuffer()
      : new Promise(function (resolve, reject) {
        var reader = new FileReader();
        reader.onload = function () { resolve(reader.result); };
        reader.onerror = function () { reject(new Error("read-failed")); };
        reader.readAsArrayBuffer(slice);
      });
    return read.then(function (buffer) {
      var bytes = new Uint8Array(buffer);
      var metadata = extractMetadata(bytes, fileName, Object.assign({}, opts, { readTruncated: bounded }));
      metadata.file.size = blob.size;
      metadata.file.boundedBytesRead = bytes.length;
      if (blob.size <= 33554432) {
        var hashBlob = bounded ? null : blob;
        if (hashBlob) {
          return computeSha256(bytes).then(function (hash) {
            metadata.file.sha256 = hash;
            return metadata;
          }, function () { return metadata; });
        }
      }
      return metadata;
    });
  }

  root.DriveFormatRegistry = {
    available: true,
    version: DATA.version,
    schema: DATA.schema,
    REGISTRY: DATA,
    FORMATS: FORMATS,
    CATEGORIES: DATA.categories || [],
    LIMITS: LIMITS,
    MAX_METADATA_BYTES: MAX_METADATA_BYTES,
    formatById: formatById,
    formatByName: formatByName,
    extensionForName: extensionForName,
    describeName: describeName,
    badgeForName: badgeForName,
    detectFormat: detectFormat,
    extractMetadata: extractMetadata,
    extractMetadataAsync: extractMetadataAsync,
    computeSha256: computeSha256,
    keyFacts: keyFacts,
    formatBytes: formatBytes,
    topFact: topFact,
    statusCodeFor: statusCodeFor,
    _parsers: {
      parseZipEntries: parseZipEntries,
      extractTarArchive: extractTarArchive,
      extractGzipArchive: extractGzipArchive,
      extract7zArchive: extract7zArchive,
      extractRarArchive: extractRarArchive,
      extractImageFacts: extractImageFacts,
      extractMediaFacts: extractMediaFacts,
      extractTextFacts: extractTextFacts,
      extractBinaryFacts: extractBinaryFacts
    }
  };
  E.computeSha256 = computeSha256;
  E.extractMetadata = extractMetadata;
  E.extractMetadataAsync = extractMetadataAsync;
  E.statusCodeFor = statusCodeFor;
})(typeof window !== "undefined" ? window : this);
