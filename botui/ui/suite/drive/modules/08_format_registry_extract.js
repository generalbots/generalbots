"use strict";

/* #4661 — Archive/document/image/media metadata extractors. */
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
    specificity = E.specificity;
  function extractArchiveFacts(entry, bytes, ctx) {
    var id = entry.id;
    var zip = null;
    if (id === "zip" || id === "jar" || id === "war" || id === "apk" || id === "epub" ||
        id === "docx" || id === "xlsx" || id === "pptx" || id === "ods" || id === "odt" ||
        id === "odp" || id === "pages" || id === "numbers" || id === "key") {
      zip = parseZipEntries(bytes, ctx);
      var archive = archiveResultBase(id);
      archive.entryCount = zip.entryCount;
      archive.parsedEntries = zip.entries.length;
      archive.totalUncompressed = zip.totalUncompressed;
      archive.totalCompressed = zip.totalCompressed;
      archive.ratio = safeRatio(zip.totalCompressed, zip.totalUncompressed);
      archive.encrypted = zip.encrypted;
      archive.encryptedEntries = zip.encryptedEntries;
      archive.entries = zip.entries;
      archive.topLevelNames = topLevelNames(zip.entries);
      archive.truncated = zip.truncated;
      archive.corrupt = zip.corrupt;
      archive.zip64 = zip.zip64;
      archive.warning = zip.error || null;
      return { archive: archive, zip: zip };
    }
    if (id === "tar") return { archive: extractTarArchive(bytes), zip: null };
    if (id === "ar" || id === "deb") return { archive: extractArArchive(bytes, id), zip: null };
    if (id === "gz") return { archive: extractGzipArchive(bytes, "gz"), zip: null };
    if (id === "tgz") return { archive: extractGzipArchive(bytes, "tgz"), zip: null };
    if (id === "7z") return { archive: extract7zArchive(bytes), zip: null };
    if (id === "rar") return { archive: extractRarArchive(bytes), zip: null };
    if (id === "iso") return { archive: extractIsoFacts(bytes, "iso"), zip: null };
    if (entry.category === "archive" || entry.category === "disk-image") {
      var generic = archiveResultBase(id);
      if (id === "bz2" || id === "tbz2") {
        generic.version = "BZh" + String.fromCharCode(bytes[3] || 0);
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else if (id === "xz" || id === "txz") {
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else if (id === "zst") {
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else if (id === "lz4") {
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else if (id === "cab") {
        generic.compressedSize = bytes.length;
        generic.headerSize = bytes.length >= 12 ? u32le(bytes, 8) : null;
        generic.encrypted = false;
        generic.entryCount = null;
      } else if (id === "rpm") {
        generic.version = bytes.length >= 6 ? (bytes[4] + "." + bytes[5]) : null;
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else if (id === "cpio") {
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
        generic.entryCount = null;
      } else {
        generic.encrypted = false;
        generic.compressedSize = bytes.length;
      }
      return { archive: generic, zip: null };
    }
    if (entry.category === "disk-image") {
      if (id === "dmg") {
        var dmg = archiveResultBase("dmg");
        dmg.encrypted = null;
        dmg.compressedSize = bytes.length;
        if (bytes.length < 512) { dmg.truncated = true; }
        else {
          var footer = bytes.length - 512;
          dmg.version = u32be(bytes, footer + 4);
          dmg.trailerSignature = "koly";
        }
        return { archive: dmg, zip: null };
      }
    }
    return { archive: null, zip: null };
  }
  function extractDocumentFacts(entry, bytes, ctx) {
    var id = entry.id;
    var facts = {};
    if (id === "pdf") {
      var text = decodeUtf8(bytes, 0, Math.min(bytes.length, MAX_TEXT_BYTES));
      var pageMatches = text.match(/\/Type\s*\/Page\b/g);
      facts.pages = pageMatches ? pageMatches.length : null;
      facts.encrypted = /\/Encrypt\b/.test(text);
      var title = text.match(/\/Title\s*\(([^)]{0,300})\)/);
      var author = text.match(/\/Author\s*\(([^)]{0,300})\)/);
      facts.title = title ? title[1].trim() : null;
      facts.author = author ? author[1].trim() : null;
      var version = text.match(/^%PDF-([0-9.]+)/);
      facts.formatVersion = version ? version[1] : null;
      var tail = ascii(bytes, Math.max(0, bytes.length - 2048), 2048);
      if (!facts.encrypted && tail.indexOf("%%EOF") === -1) facts.truncated = true;
      return {
        document: facts,
        specific: facts
      };
    }
    if (id === "docx" || id === "xlsx" || id === "pptx" || id === "ods" || id === "odt" ||
        id === "odp" || id === "pages" || id === "numbers" || id === "key" ||
        id === "epub" || id === "jar" || id === "war" || id === "apk") {
      var zip = parseZipEntries(bytes, ctx);
      var names = zip.entries.map(function (e) { return e.name; });
      if (id === "docx") {
        facts.title = null;
        facts.author = null;
        facts.pages = null;
        facts.encrypted = zip.encrypted;
      } else if (id === "xlsx" || id === "ods" || id === "numbers") {
        facts.sheets = names.filter(function (n) { return /^xl\/worksheets\/sheet\d+\.xml$/.test(n); }).length || null;
        facts.title = null;
        facts.author = null;
        facts.encrypted = zip.encrypted;
      } else if (id === "pptx" || id === "odp" || id === "key") {
        facts.slides = names.filter(function (n) { return /^ppt\/slides\/slide\d+\.xml$/.test(n); }).length || null;
        facts.title = null;
        facts.author = null;
        facts.encrypted = zip.encrypted;
      } else {
        facts.encrypted = zip.encrypted;
      }
      return { document: facts, specific: facts };
    }
    if (id === "doc" || id === "xls" || id === "ppt" || id === "msg") {
      facts.encrypted = null;
      facts.formatVersion = "OLE2";
      return { document: facts, specific: facts };
    }
    return { document: facts, specific: facts };
  }
  function extractImageFacts(entry, bytes) {
    var id = entry.id;
    var facts = {
      width: null, height: null, bitDepth: null, colorSpace: null,
      animated: null, exif: null, formatVersion: null
    };
    if (id === "png" && bytes.length >= 33) {
      facts.width = u32be(bytes, 16);
      facts.height = u32be(bytes, 20);
      facts.bitDepth = bytes[24];
      var ct = bytes[25];
      facts.colorSpace = ct === 0 ? "grayscale" : ct === 2 ? "rgb" : ct === 3 ? "indexed" :
        ct === 4 ? "grayscale+alpha" : ct === 6 ? "rgba" : "unknown";
      facts.animated = indexOfBytes(bytes, "acTL", 0, Math.min(bytes.length, 1048576)) !== -1;
    } else if (id === "gif" && bytes.length >= 10) {
      facts.width = u16le(bytes, 6);
      facts.height = u16le(bytes, 8);
      facts.colorSpace = "indexed";
      var images = 0;
      for (var g = 13; g < Math.min(bytes.length, 1048576); g++) {
        if (bytes[g] === 0x2c) images++;
      }
      facts.animated = images > 1;
      facts.exif = null;
    } else if (id === "jpg" && bytes.length >= 4) {
      var pos = 2;
      var limit = Math.min(bytes.length, 1048576);
      while (pos + 4 <= limit) {
        if (bytes[pos] !== 0xFF) { pos++; continue; }
        var marker = bytes[pos + 1];
        if (marker === 0xD8 || marker === 0xD9 || (marker >= 0xD0 && marker <= 0xD7)) { pos += 2; continue; }
        if (marker === 0xDA) break;
        var segLen = u16be(bytes, pos + 2);
        if (segLen < 2) break;
        if ((marker >= 0xC0 && marker <= 0xC3) || (marker >= 0xC5 && marker <= 0xC7) ||
            (marker >= 0xC9 && marker <= 0xCB) || (marker >= 0xCD && marker <= 0xCF)) {
          facts.bitDepth = bytes[pos + 4];
          facts.height = u16be(bytes, pos + 5);
          facts.width = u16be(bytes, pos + 7);
          var comps = bytes[pos + 9];
          facts.colorSpace = comps === 1 ? "grayscale" : comps === 3 ? "ycbcr" : comps === 4 ? "cmyk" : "unknown";
          break;
        }
        pos += 2 + segLen;
      }
      facts.animated = false;
    } else if (id === "webp" && bytes.length >= 30) {
      var chunk = ascii(bytes, 12, 4);
      if (chunk === "VP8X") {
        facts.width = 1 + bytes[24] + (bytes[25] << 8) + (bytes[26] << 16);
        facts.height = 1 + bytes[27] + (bytes[28] << 8) + (bytes[29] << 16);
        facts.animated = (bytes[20] & 2) !== 0;
        facts.colorSpace = "rgb";
      } else if (chunk === "VP8 ") {
        facts.width = u16le(bytes, 26) & 0x3fff;
        facts.height = u16le(bytes, 28) & 0x3fff;
        facts.animated = false;
        facts.colorSpace = "ycbcr";
      } else if (chunk === "VP8L") {
        var bits = bytes[21] | (bytes[22] << 8) | (bytes[23] << 16) | (bytes[24] << 24);
        facts.width = (bits & 0x3fff) + 1;
        facts.height = ((bits >>> 14) & 0x3fff) + 1;
        facts.animated = false;
        facts.colorSpace = "rgba";
      }
    } else if (id === "bmp" && bytes.length >= 30) {
      facts.width = Math.abs(u32le(bytes, 18));
      facts.height = Math.abs(u32le(bytes, 22));
      facts.bitDepth = u16le(bytes, 28);
      facts.colorSpace = "rgb";
      facts.animated = false;
    } else if (id === "psd" && bytes.length >= 26) {
      facts.formatVersion = u16be(bytes, 4);
      facts.height = u32be(bytes, 14);
      facts.width = u32be(bytes, 18);
      facts.bitDepth = u16be(bytes, 22);
      var mode = u16be(bytes, 24);
      facts.colorSpace = mode === 1 ? "grayscale" : mode === 3 ? "rgb" : mode === 4 ? "cmyk" : "mode-" + mode;
      facts.animated = false;
    } else if ((id === "tiff" || id === "cr2" || id === "nef" || id === "arw" || id === "dng" ||
                id === "raw") && bytes.length >= 8) {
      var little = bytes[0] === 0x49 && bytes[1] === 0x49;
      var read16 = little ? u16le : u16be;
      var read32 = little ? u32le : u32be;
      var ifd = read32(bytes, 4);
      if (ifd && ifd + 2 <= bytes.length) {
        var count = read16(bytes, ifd);
        for (var e = 0; e < Math.min(count, 256); e++) {
          var at = ifd + 2 + e * 12;
          if (at + 12 > bytes.length) break;
          var tag = read16(bytes, at);
          var type = read16(bytes, at + 2);
          var num = read32(bytes, at + 4);
          var value = type === 3 ? read16(bytes, at + 8) : read32(bytes, at + 8);
          if (tag === 256) facts.width = value;
          if (tag === 257) facts.height = value;
          if (tag === 258) facts.bitDepth = type === 3 ? value : num;
        }
      }
      facts.exif = null;
      facts.animated = false;
    } else if (id === "svg") {
      var svg = decodeUtf8(bytes, 0, Math.min(bytes.length, 8192));
      var wm = svg.match(/\bwidth\s*=\s*["']([0-9.]+)(?:px)?["']/i);
      var hm = svg.match(/\bheight\s*=\s*["']([0-9.]+)(?:px)?["']/i);
      var vb = svg.match(/\bviewBox\s*=\s*["']\s*[-0-9.]+\s+[-0-9.]+\s+([0-9.]+)\s+([0-9.]+)\s*["']/i);
      facts.width = wm ? parseFloat(wm[1]) : vb ? parseFloat(vb[1]) : null;
      facts.height = hm ? parseFloat(hm[1]) : vb ? parseFloat(vb[2]) : null;
      facts.colorSpace = "vector";
      facts.animated = /<animate/i.test(svg);
    } else if (id === "ico" && bytes.length >= 22) {
      var icons = u16le(bytes, 4);
      facts.icons = icons;
      facts.width = bytes[6] === 0 ? 256 : bytes[6];
      facts.height = bytes[7] === 0 ? 256 : bytes[7];
      facts.bitDepth = u16le(bytes, 12) || null;
      facts.colorSpace = "rgba";
      facts.animated = false;
    } else if (id === "heic" || id === "avif") {
      facts.brand = ascii(bytes, 8, 4).trim() || null;
      var maxW = null;
      var maxH = null;
      var searchPos = 0;
      var searchLimit = Math.min(bytes.length, 2 * 1024 * 1024);
      while (searchPos < searchLimit - 16) {
        var found = indexOfBytes(bytes, "ispe", searchPos, searchLimit);
        if (found === -1) break;
        var w = u32be(bytes, found + 8);
        var h = u32be(bytes, found + 12);
        if (w > 0 && h > 0 && (maxW === null || w * h > maxW * maxH)) { maxW = w; maxH = h; }
        searchPos = found + 4;
      }
      facts.width = maxW;
      facts.height = maxH;
      facts.colorSpace = "yuv";
      facts.animated = false;
    } else if (id === "jp2" && bytes.length >= 24) {
      facts.colorSpace = "jp2";
      facts.animated = false;
    }
    return facts;
  }
  function extractMediaFacts(entry, bytes) {
    var id = entry.id;
    var facts = {
      duration: null, codec: null, codecs: null, bitrate: null,
      sampleRate: null, channels: null, resolution: null, frameRate: null
    };
    if (id === "wav" && bytes.length >= 44) {
      var pos = 12;
      while (pos + 8 <= bytes.length && pos < 65536) {
        var chunkId = ascii(bytes, pos, 4);
        var chunkSize = u32le(bytes, pos + 4);
        if (chunkId === "fmt " && pos + 24 <= bytes.length) {
          facts.codec = "PCM";
          facts.channels = u16le(bytes, pos + 10);
          facts.sampleRate = u32le(bytes, pos + 12);
          facts.bitrate = u32le(bytes, pos + 16);
          facts.bitDepth = u16le(bytes, pos + 22);
        } else if (chunkId === "data") {
          if (facts.sampleRate && facts.channels && facts.bitDepth) {
            var byteRate = facts.sampleRate * facts.channels * (facts.bitDepth / 8);
            if (byteRate > 0) facts.duration = Math.round((Math.min(chunkSize, bytes.length - pos - 8) / byteRate) * 1000) / 1000;
          }
          break;
        }
        pos += 8 + chunkSize + (chunkSize % 2);
      }
    } else if (id === "flac" && bytes.length >= 42) {
      facts.codec = "FLAC";
      var stream = 8;
      var packed = 0;
      for (var i = 0; i < 8; i++) packed = packed * 256 + bytes[stream + 4 + i];
      var sampleRate = (packed / Math.pow(2, 24)) % Math.pow(2, 20);
      var channels = Math.floor((packed / Math.pow(2, 44)) % Math.pow(2, 3)) + 1;
      var totalSamples = packed % Math.pow(2, 36);
      facts.sampleRate = Math.floor(sampleRate) || null;
      facts.channels = channels;
      facts.bitDepth = 1 + Math.floor((packed / Math.pow(2, 36)) % Math.pow(2, 5));
      if (facts.sampleRate && totalSamples) facts.duration = Math.round((totalSamples / facts.sampleRate) * 1000) / 1000;
    } else if (id === "mp3" && bytes.length >= 4) {
      var offset = 0;
      if (ascii(bytes, 0, 3) === "ID3") {
        var size = ((bytes[6] & 0x7f) << 21) | ((bytes[7] & 0x7f) << 14) | ((bytes[8] & 0x7f) << 7) | (bytes[9] & 0x7f);
        offset = 10 + size;
        facts.tags = "ID3v2." + bytes[3];
      }
      while (offset + 4 <= bytes.length && offset < 65536) {
        if (bytes[offset] === 0xff && (bytes[offset + 1] & 0xe0) === 0xe0) {
          var h = (bytes[offset] << 24) | (bytes[offset + 1] << 16) | (bytes[offset + 2] << 8) | bytes[offset + 3];
          var versionBits = (h >>> 19) & 3;
          var bitrateIndex = (h >>> 12) & 0xf;
          var rateIndex = (h >>> 10) & 3;
          var bitrates = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
          var rates = [44100, 48000, 32000];
          facts.codec = "MPEG-" + (versionBits === 3 ? "1" : "2") + " Layer III";
          if (bitrates[bitrateIndex]) facts.bitrate = bitrates[bitrateIndex] * 1000;
          if (rates[rateIndex]) facts.sampleRate = rates[rateIndex];
          facts.channels = ((h >>> 6) & 3) === 3 ? 1 : 2;
          break;
        }
        offset++;
      }
    } else if (id === "ogg" || id === "oga" || id === "ogv" || id === "opus") {
      var head = ascii(bytes, 0, Math.min(bytes.length, 512));
      facts.codec = head.indexOf("OpusHead") !== -1 ? "Opus" : head.indexOf("vorbis") !== -1 ? "Vorbis" :
        head.indexOf("theora") !== -1 ? "Theora" : "Ogg";
      facts.channels = id === "opus" || id === "ogg" ? 2 : null;
    } else if (id === "mp4" || id === "m4v" || id === "m4a" || id === "mov" || id === "avif" || id === "heic") {
      var pos2 = 0;
      while (pos2 + 8 <= bytes.length && pos2 < 2 * 1024 * 1024) {
        var boxSize = u32be(bytes, pos2);
        var boxType = ascii(bytes, pos2 + 4, 4);
        if (boxSize < 8) break;
        if (boxType === "ftyp") facts.codec = ascii(bytes, pos2 + 8, 4).trim() || null;
        if (boxType === "moov") {
          var inner = pos2 + 8;
          var innerEnd = Math.min(bytes.length, pos2 + boxSize);
          while (inner + 8 <= innerEnd) {
            var childSize = u32be(bytes, inner);
            var childType = ascii(bytes, inner + 4, 4);
            if (childSize < 8) break;
            if (childType === "mvhd" && inner + 32 <= bytes.length) {
              var version = bytes[inner + 8];
              var timescale = version === 1 ? u32be(bytes, inner + 28) : u32be(bytes, inner + 20);
              var duration = version === 1 ? (u32be(bytes, inner + 32) * 4294967296 + u32be(bytes, inner + 36)) : u32be(bytes, inner + 24);
              if (timescale > 0) facts.duration = Math.round((duration / timescale) * 1000) / 1000;
            }
            inner += childSize;
          }
          break;
        }
        pos2 += boxSize;
      }
    } else if (id === "aac") {
      facts.codec = "AAC";
      if (bytes.length >= 7) {
        var srIndex = (bytes[2] >> 2) & 0xf;
        var sampleRates = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
        if (sampleRates[srIndex]) facts.sampleRate = sampleRates[srIndex];
        facts.channels = ((bytes[2] & 1) << 2) | ((bytes[3] >> 6) & 3);
      }
    }
    if (facts.codecs === null && facts.codec) facts.codecs = [facts.codec];
    return facts;
  }

  E.extractArchiveFacts = extractArchiveFacts;
  E.extractDocumentFacts = extractDocumentFacts;
  E.extractImageFacts = extractImageFacts;
  E.extractMediaFacts = extractMediaFacts;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
