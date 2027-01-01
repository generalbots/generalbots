"use strict";

/* #4661 — Text/font/binary/database/3D extractors, key facts and badge helpers. */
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
    extractMediaFacts = E.extractMediaFacts;
  function extractTextFacts(entry, bytes) {
    var decoded = decodeText(bytes, MAX_TEXT_BYTES);
    var text = decoded.text;
    var lines = text.length ? text.split(/\r\n|\r|\n/).length : 0;
    var facts = {
      encoding: decoded.encoding,
      lineCount: lines,
      language: entry.id || null,
      byteLimited: bytes.length > MAX_TEXT_BYTES,
      valid: null,
      jsonValid: null,
      xmlValid: null
    };
    if (entry.id === "json" || entry.id === "gltf") {
      try {
        JSON.parse(text);
        facts.valid = true;
        facts.jsonValid = true;
      } catch (error) {
        facts.valid = false;
        facts.jsonValid = false;
        facts.validityError = String(error && error.message ? error.message : error).slice(0, 120);
      }
    } else if (entry.id === "xml" || entry.id === "html" || entry.id === "svg") {
      facts.valid = /<[a-zA-Z!?]/.test(text) && />/.test(text);
      facts.xmlValid = facts.valid;
    } else if (entry.id === "eml") {
      var headers = text.split(/\r?\n\r?\n/)[0] || "";
      var subject = headers.match(/^Subject:\s*(.*)$/im);
      var from = headers.match(/^From:\s*(.*)$/im);
      var date = headers.match(/^Date:\s*(.*)$/im);
      facts.subject = subject ? subject[1].trim() : null;
      facts.from = from ? from[1].trim() : null;
      facts.date = date ? date[1].trim() : null;
    } else if (entry.id === "ics") {
      var summary = text.match(/^SUMMARY[^:]*:(.*)$/im);
      var start = text.match(/^DTSTART[^:]*:(.*)$/im);
      var end = text.match(/^DTEND[^:]*:(.*)$/im);
      facts.summary = summary ? summary[1].trim() : null;
      facts.start = start ? start[1].trim() : null;
      facts.end = end ? end[1].trim() : null;
    } else if (entry.id === "vcf") {
      var name = text.match(/^FN[^:]*:(.*)$/im);
      var email = text.match(/^EMAIL[^:]*:(.*)$/im);
      facts.name = name ? name[1].trim() : null;
      facts.email = email ? email[1].trim() : null;
    }
    return facts;
  }

  function fontMajorMinor(bytes, offset) {
    if (bytes.length < offset + 4) return null;
    return u16be(bytes, offset) + "." + u16be(bytes, offset + 2);
  }

  function extractFontFacts(entry, bytes) {
    var facts = { family: null, style: null, formatVersion: null, tables: null };
    if (entry.id === "ttf" || entry.id === "otf") {
      facts.formatVersion = entry.id === "otf" ? "OpenType" : "TrueType";
      if (bytes.length >= 6) facts.tables = u16be(bytes, 4);
    } else if (entry.id === "woff") {
      facts.formatVersion = "WOFF";
      var woffVersion = fontMajorMinor(bytes, 20);
      if (woffVersion) facts.formatVersion = "WOFF " + woffVersion;
      if (bytes.length >= 14) facts.tables = u16be(bytes, 12);
    } else if (entry.id === "woff2") {
      facts.formatVersion = "WOFF2";
      var woff2Version = fontMajorMinor(bytes, 24);
      if (woff2Version) facts.formatVersion = "WOFF2 " + woff2Version;
      if (bytes.length >= 14) facts.tables = u16be(bytes, 12);
    }
    return facts;
  }

  function extractBinaryFacts(entry, bytes) {
    var id = entry.id;
    var facts = { architecture: null, bits: null, formatVersion: null, signed: null };
    if (id === "exe" || id === "dll" || id === "msi" || id === "so" || id === "dylib" || id === "elf") {
      if (id === "exe" || id === "dll" || id === "msi") {
        if (bytes.length >= 64) {
          var pe = u32le(bytes, 0x3c);
          if (pe + 24 <= bytes.length && ascii(bytes, pe, 4) === "PE\u0000\u0000") {
            var machine = u16le(bytes, pe + 4);
            var arch = machine === 0x8664 ? "x86-64" : machine === 0x14c ? "x86" :
              machine === 0xaa64 ? "arm64" : "0x" + machine.toString(16);
            facts.architecture = arch;
            facts.bits = arch === "x86" ? 32 : 64;
            facts.formatVersion = "PE";
            var certificate = u32le(bytes, pe + 24 + 128);
            facts.signed = certificate > 0;
          } else if (id === "msi") {
            facts.formatVersion = "OLE2/MSI";
          }
        }
      } else if (hexMatches(bytes, 0, "7F454C46") && bytes.length >= 20) {
        facts.formatVersion = "ELF";
        facts.bits = bytes[4] === 2 ? 64 : bytes[4] === 1 ? 32 : null;
        var little = bytes[5] === 1;
        var machineElf = little ? u16le(bytes, 18) : u16be(bytes, 18);
        var names = { 0x03: "x86", 0x3e: "x86-64", 0x28: "arm", 0xb7: "arm64", 0xf3: "riscv" };
        facts.architecture = names[machineElf] || "0x" + machineElf.toString(16);
      } else if (id === "dylib" && bytes.length >= 8) {
        facts.formatVersion = "Mach-O";
        facts.bits = hexMatches(bytes, 0, "FEEDFACF") || hexMatches(bytes, 0, "CFFAEDFE") ? 64 : 32;
        var cpu = u32le(bytes, 4);
        facts.architecture = cpu === 0x01000007 ? "x86-64" : cpu === 0x0100000c ? "arm64" :
          cpu === 7 ? "x86" : cpu === 12 ? "arm" : "0x" + cpu.toString(16);
      }
    } else if (id === "dmg") {
      facts.formatVersion = "UDIF";
      if (bytes.length >= 512) {
        var footer = bytes.length - 512;
        facts.formatVersion = "UDIF v" + u32be(bytes, footer + 4);
      }
    } else if (id === "bin") {
      facts.formatVersion = "raw-binary";
    }
    return facts;
  }

  function extractDatabaseFacts(bytes) {
    var facts = { pageSize: null, encoding: null, tables: null, formatVersion: null };
    if (bytes.length >= 100 && ascii(bytes, 0, 15) === "SQLite format 3") {
      var pageSize = u16be(bytes, 16);
      facts.pageSize = pageSize === 1 ? 65536 : pageSize;
      var enc = u32be(bytes, 56);
      facts.encoding = enc === 1 ? "UTF-8" : enc === 2 ? "UTF-16LE" : enc === 3 ? "UTF-16BE" : "unknown";
      facts.formatVersion = "SQLite " + bytes[96] + "." + bytes[97] + "." + bytes[98];
      facts.pageCount = u32be(bytes, 28);
    }
    return facts;
  }

  function extract3dFacts(entry, bytes) {
    var facts = { formatVersion: null, triangles: null, vertices: null };
    if (entry.id === "glb" && bytes.length >= 12) {
      facts.formatVersion = "glTF " + u32le(bytes, 4);
      facts.declaredLength = u32le(bytes, 8);
    } else if (entry.id === "stl") {
      if (looksLikeText(bytes)) {
        var text = decodeUtf8(bytes, 0, Math.min(bytes.length, 1048576));
        facts.formatVersion = "ASCII STL";
        facts.triangles = (text.match(/^\s*facet\b/gim) || []).length;
        facts.vertices = (text.match(/^\s*vertex\b/gim) || []).length;
      } else if (bytes.length >= 84) {
        facts.formatVersion = "Binary STL";
        facts.triangles = u32le(bytes, 80);
        facts.vertices = facts.triangles * 3;
      }
    } else if (entry.id === "fbx" && bytes.length >= 23) {
      facts.formatVersion = "FBX binary " + u32le(bytes, 23);
    } else if (entry.id === "dwg") {
      facts.formatVersion = ascii(bytes, 0, 6).trim();
    } else if (entry.id === "obj" || entry.id === "gltf" || entry.id === "step") {
      var txt = decodeUtf8(bytes, 0, Math.min(bytes.length, 1048576));
      if (entry.id === "obj") {
        facts.formatVersion = "OBJ";
        facts.vertices = (txt.match(/^v\s/gm) || []).length;
        facts.triangles = (txt.match(/^f\s/gm) || []).length;
      } else if (entry.id === "step") {
        facts.formatVersion = /ISO-10303-21/i.test(txt) ? "STEP AP" : "STEP";
      } else {
        try { JSON.parse(txt); facts.formatVersion = "glTF JSON"; } catch (e) { facts.formatVersion = "glTF"; }
      }
    }
    return facts;
  }

  function formatBytes(value) {
    var n = Number(value);
    if (!isFinite(n) || n < 0) return "";
    if (n === 0) return "0 B";
    var units = ["B", "KB", "MB", "GB", "TB"];
    var i = Math.floor(Math.log(n) / Math.log(1024));
    if (i >= units.length) i = units.length - 1;
    return (n / Math.pow(1024, i)).toFixed(i > 0 ? 1 : 0) + " " + units[i];
  }

  function topFact(metadata, key) {
    var facts = metadata && metadata.facts ? metadata.facts : {};
    var groups = ["archive", "image", "document", "media", "text", "font", "binary", "database", "model", "email", "calendar", "contact"];
    for (var i = 0; i < groups.length; i++) {
      if (facts[groups[i]] && facts[groups[i]][key] !== undefined && facts[groups[i]][key] !== null) {
        return facts[groups[i]][key];
      }
    }
    return null;
  }

  function keyFacts(metadata) {
    if (!metadata) return [];
    var out = [];
    function push(key, value) {
      if (value === null || value === undefined || value === "" || value === false) return;
      out.push({ key: key, value: typeof value === "boolean" ? "true" : String(value) });
    }
    var format = metadata.format;
    if (format) {
      push("format", format.name);
      push("category", format.category);
      push("mime", format.mime);
      push("extension", "." + (metadata.detection && metadata.detection.extension ? metadata.detection.extension : format.primaryExtension || ""));
    } else {
      push("format", "unknown");
      push("category", "unknown");
    }
    push("size", formatBytes(metadata.file && metadata.file.size));
    if (metadata.file && metadata.file.sha256) push("sha256", metadata.file.sha256);
    if (metadata.file && metadata.file.modified) push("modified", metadata.file.modified);
    if (metadata.detection) {
      push("detection", metadata.detection.method + " / " + metadata.detection.confidence);
      push("confidence", metadata.detection.confidence);
      if (metadata.detection.spoofed) push("spoofed", "true");
    }
    var archive = metadata.facts && metadata.facts.archive;
    if (archive) {
      push("container", archive.container || archive.format);
      push("entryCount", archive.entryCount);
      push("totalUncompressed", archive.totalUncompressed !== null && archive.totalUncompressed !== undefined ? formatBytes(archive.totalUncompressed) : null);
      push("totalCompressed", archive.totalCompressed !== null && archive.totalCompressed !== undefined ? formatBytes(archive.totalCompressed) : null);
      push("ratio", archive.ratio !== null && archive.ratio !== undefined ? archive.ratio + ":1" : null);
      if (archive.encrypted === true) push("encrypted", "true");
      else if (archive.encrypted === false) push("encrypted", "false");
      if (archive.originalName) push("originalName", archive.originalName);
      if (archive.topLevelNames && archive.topLevelNames.length) push("topLevelNames", archive.topLevelNames.slice(0, 5).join(", "));
      if (archive.version) push("formatVersion", archive.version);
      else if (archive.formatVersion) push("formatVersion", archive.formatVersion);
      push("blocks", archive.blocks);
      push("streamCheck", archive.streamCheck);
      push("compressionLevel", archive.compressionLevel);
      push("volumeId", archive.volumeId);
      push("systemId", archive.systemId);
      push("volumeSetId", archive.volumeSetId);
      push("publisher", archive.publisher);
      push("preparer", archive.preparer);
      push("application", archive.application);
      push("blockCount", archive.blockCount);
      push("blockSize", archive.blockSize ? formatBytes(archive.blockSize) : null);
      push("volumeSetSize", archive.volumeSetSize);
      push("volumeSequence", archive.volumeSequence);
    }
    var image = metadata.facts && metadata.facts.image;
    if (image) {
      if (image.width && image.height) push("dimensions", image.width + " × " + image.height);
      push("colorSpace", image.colorSpace);
      push("depth", image.bitDepth);
      if (image.animated === true) push("animated", "true");
    }
    var doc = metadata.facts && metadata.facts.document;
    if (doc) {
      push("pages", doc.pages);
      push("sheets", doc.sheets);
      push("slides", doc.slides);
      push("title", doc.title);
      push("author", doc.author);
      if (doc.encrypted === true) push("encrypted", "true");
    }
    var media = metadata.facts && metadata.facts.media;
    if (media) {
      if (media.duration !== null && media.duration !== undefined) push("duration", media.duration + " s");
      push("codec", media.codec);
      push("sampleRate", media.sampleRate ? media.sampleRate + " Hz" : null);
      push("channels", media.channels);
    }
    var text = metadata.facts && metadata.facts.text;
    if (text) {
      push("encoding", text.encoding);
      push("lineCount", text.lineCount);
      if (text.valid === true) push("valid", "true");
      else if (text.valid === false) push("valid", "false");
    }
    var font = metadata.facts && metadata.facts.font;
    if (font) {
      push("formatVersion", font.formatVersion);
      push("tables", font.tables);
      push("family", font.family);
      push("style", font.style);
    }
    var binary = metadata.facts && metadata.facts.binary;
    if (binary) {
      push("architecture", binary.architecture);
      push("bits", binary.bits);
      push("formatVersion", binary.formatVersion);
    }
    var db = metadata.facts && metadata.facts.database;
    if (db) {
      push("formatVersion", db.formatVersion);
      push("pageSize", db.pageSize);
      push("encoding", db.encoding);
    }
    var model = metadata.facts && metadata.facts.model;
    if (model) {
      push("formatVersion", model.formatVersion);
      push("triangles", model.triangles);
      push("vertices", model.vertices);
    }
    var email = metadata.facts && metadata.facts.email;
    if (email) {
      push("subject", email.subject);
      push("from", email.from);
      push("date", email.date);
    }
    // Deduplicate by key (first value wins: specific facts after generic).
    var seen = {};
    return out.filter(function (fact) {
      if (seen[fact.key]) return false;
      seen[fact.key] = true;
      return true;
    });
  }

  var BADGE_LABEL = {
    jpg: "JPG", jpeg: "JPG", docx: "DOC", doc: "DOC", xlsx: "XLS", xls: "XLS",
    pptx: "PPT", ppt: "PPT", webp: "WEB", tiff: "TIF", heic: "HEIC", woff2: "WOFF2",
    sqlite: "SQL", markdown: "MD", md: "MD", tgz: "TGZ", tbz2: "TBZ", txz: "TXZ",
    gz: "GZ", bz2: "BZ2", xz: "XZ", zst: "ZST", lz4: "LZ4", jpeg: "JPG", pages: "PAGES",
    numbers: "NUM", key: "KEY", eml: "EML", msg: "MSG", ics: "ICS", vcf: "VCF"
  };

  function badgeForName(name) {
    var info = extensionForName(name);
    var format = info ? info.format : null;
    if (!format) {
      var ext = (info && info.extension) || "";
      return {
        label: (ext.slice(0, 4) || "FILE").toUpperCase(),
        tone: "neutral",
        icon: "unknown",
        format: null,
        category: "unknown",
        title: "Format not catalogued"
      };
    }
    var extOut = info.extension || format.id;
    var label = BADGE_LABEL[format.id] || BADGE_LABEL[extOut] ||
      String(extOut).replace(/[^a-z0-9]/gi, "").slice(0, 4).toUpperCase();
    return {
      label: label || "FILE",
      tone: format.tone || "neutral",
      icon: format.icon || format.category,
      format: format,
      category: format.category,
      title: format.name + " · " + format.category
    };
  }

  function describeName(name) {
    var info = extensionForName(name);
    if (!info) return null;
    return {
      extension: info.extension,
      format: info.format,
      category: info.format ? info.format.category : "unknown",
      mime: info.format ? (info.format.mime && info.format.mime[0]) || null : null,
      previewable: info.format ? !!info.format.previewable : false,
      renderer: info.format ? info.format.renderer : "metadata"
    };
  }

  E.BADGE_LABEL = BADGE_LABEL;
  E.badgeForName = badgeForName;
  E.describeName = describeName;
  E.extract3dFacts = extract3dFacts;
  E.extractBinaryFacts = extractBinaryFacts;
  E.extractDatabaseFacts = extractDatabaseFacts;
  E.extractFontFacts = extractFontFacts;
  E.extractTextFacts = extractTextFacts;
  E.formatBytes = formatBytes;
  E.keyFacts = keyFacts;
  E.topFact = topFact;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
