"use strict";

/* #4661 — RAR, XZ, Zstandard, LZ4, Bzip2, CAB and CPIO header metadata.
   Header/index inspection only; no entry decompression or extraction. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    MAX_TOP_LEVEL_NAMES = E.MAX_TOP_LEVEL_NAMES,
    ascii = E.ascii,
    decodeUtf8 = E.decodeUtf8,
    dosTime = E.dosTime,
    hexMatches = E.hexMatches,
    safeRatio = E.safeRatio,
    archiveResultBase = E.archiveResultBase,
    topLevelNames = E.topLevelNames,
    u16le = E.u16le,
    u32le = E.u32le,
    u64le = E.u64le;

  function readVint(bytes, state) {
    var value = 0;
    var shift = 0;
    var count = 0;
    while (state.pos < bytes.length && count < 9) {
      var b = bytes[state.pos++];
      value += (b & 0x7f) * Math.pow(2, shift);
      if ((b & 0x80) === 0) return value;
      shift += 7;
      count++;
    }
    state.err = true;
    return null;
  }
  function xzVli(bytes, state) {
    var value = 0;
    var shift = 0;
    for (var i = 0; i < 9; i++) {
      if (state.pos >= bytes.length) { state.err = true; return null; }
      var b = bytes[state.pos++];
      value += (b & 0x7f) * Math.pow(2, shift);
      if ((b & 0x80) === 0) return value;
      shift += 7;
    }
    state.err = true;
    return null;
  }

  /* ── XZ stream index metadata ───────────────────────────────────────── */
  function extractXzArchive(bytes, formatId) {
    var archive = archiveResultBase(formatId || "xz");
    archive.encrypted = false;
    archive.totalCompressed = bytes.length;
    archive.entries = [];
    archive.topLevelNames = [];
    if (bytes.length < 24) {
      archive.truncated = true;
      archive.warning = "xz-too-small";
      return archive;
    }
    if (!hexMatches(bytes, 0, "FD377A585A00")) {
      archive.corrupt = true;
      archive.warning = "xz-signature";
      return archive;
    }
    var checkNames = { 0: "none", 1: "CRC32", 4: "CRC64", 10: "SHA-256" };
    var headerFlags = (bytes[6] << 8) | bytes[7];
    var checkId = headerFlags & 0x0f;
    archive.streamCheck = checkNames[checkId] || ("check-" + checkId);
    archive.formatVersion = "XZ";
    if (bytes[bytes.length - 2] !== 0x59 || bytes[bytes.length - 1] !== 0x5a) {
      archive.truncated = true;
      archive.warning = "xz-footer-missing";
      return archive;
    }
    var footerStart = bytes.length - 12;
    var footerFlags = (bytes[footerStart + 8] << 8) | bytes[footerStart + 9];
    if (footerFlags !== headerFlags) {
      archive.corrupt = true;
      archive.warning = "xz-stream-flags-mismatch";
      return archive;
    }
    var backwardSize = u32le(bytes, footerStart + 4);
    var indexSize = (backwardSize + 1) * 4;
    var indexStart = footerStart - indexSize;
    if (indexSize < 8 || indexStart < 12 || indexStart >= footerStart) {
      archive.corrupt = true;
      archive.warning = "xz-index-invalid";
      return archive;
    }
    var state = { pos: indexStart, err: false };
    if (bytes[state.pos++] !== 0) {
      archive.corrupt = true;
      archive.warning = "xz-index-invalid";
      return archive;
    }
    var count = xzVli(bytes, state);
    if (count === null || count > 100000) {
      archive.corrupt = true;
      archive.warning = "xz-index-invalid";
      return archive;
    }
    var totalUncompressed = 0;
    for (var i = 0; i < count; i++) {
      var unpadded = xzVli(bytes, state);
      var unpacked = xzVli(bytes, state);
      if (unpadded === null || unpacked === null) {
        archive.corrupt = true;
        archive.warning = "xz-index-truncated";
        return archive;
      }
      totalUncompressed += unpacked;
      if (state.pos > footerStart - 4) {
        archive.corrupt = true;
        archive.warning = "xz-index-truncated";
        return archive;
      }
    }
    archive.blocks = count;
    archive.totalUncompressed = totalUncompressed;
    archive.ratio = safeRatio(bytes.length, totalUncompressed);
    return archive;
  }

  /* ── Zstandard frame header metadata ────────────────────────────────── */
  function extractZstdArchive(bytes) {
    var archive = archiveResultBase("zst");
    archive.encrypted = false;
    archive.totalCompressed = bytes.length;
    archive.entries = [];
    archive.topLevelNames = [];
    if (bytes.length < 5) {
      archive.truncated = true;
      archive.warning = "zstd-too-small";
      return archive;
    }
    if (!hexMatches(bytes, 0, "28B52FFD")) {
      archive.corrupt = true;
      archive.warning = "zstd-signature";
      return archive;
    }
    var pos = 0;
    var frames = 0;
    var totalUncompressed = 0;
    var hasSize = false;
    var checksum = false;
    var truncated = false;
    var dictId = null;
    while (pos + 4 <= bytes.length) {
      var magic = u32le(bytes, pos);
      if ((magic & 0xfffffff0) === 0x184d2a50) {
        if (pos + 8 > bytes.length) { truncated = true; break; }
        var skipSize = u32le(bytes, pos + 4);
        pos += 8 + skipSize;
        if (pos > bytes.length) { truncated = true; break; }
        continue;
      }
      if (magic !== 0xfd2fb528) {
        if (frames === 0) archive.corrupt = true;
        break;
      }
      if (pos + 5 > bytes.length) { truncated = true; break; }
      frames++;
      var fhd = bytes[pos + 4];
      pos += 5;
      var fcsFlag = (fhd >> 6) & 3;
      var singleSegment = (fhd >> 5) & 1;
      var contentChecksum = (fhd >> 2) & 1;
      var dictFlag = fhd & 3;
      if (contentChecksum) checksum = true;
      if (!singleSegment) {
        if (pos >= bytes.length) { truncated = true; break; }
        pos++;
      }
      var dictSize = dictFlag === 1 ? 1 : dictFlag === 2 ? 2 : dictFlag === 3 ? 4 : 0;
      if (pos + dictSize > bytes.length) { truncated = true; break; }
      if (dictSize) dictId = dictSize === 4 ? u32le(bytes, pos) : dictSize === 2 ? u16le(bytes, pos) : bytes[pos];
      pos += dictSize;
      var fcsSize = fcsFlag === 0 ? (singleSegment ? 1 : 0) : fcsFlag === 1 ? 2 : fcsFlag === 2 ? 4 : 8;
      if (pos + fcsSize > bytes.length) { truncated = true; break; }
      if (fcsSize === 1) { totalUncompressed += bytes[pos]; hasSize = true; }
      else if (fcsSize === 2) { totalUncompressed += u16le(bytes, pos) + 256; hasSize = true; }
      else if (fcsSize === 4) { totalUncompressed += u32le(bytes, pos); hasSize = true; }
      else if (fcsSize === 8) {
        var wide = u64le(bytes, pos);
        if (Number.isSafeInteger(wide)) { totalUncompressed += wide; hasSize = true; }
      }
      pos += fcsSize;
      var last = 0;
      while (!last) {
        if (pos + 3 > bytes.length) { truncated = true; break; }
        var bh = bytes[pos] | (bytes[pos + 1] << 8) | (bytes[pos + 2] << 16);
        pos += 3;
        last = bh & 1;
        var btype = (bh >> 1) & 3;
        var bsize = bh >>> 3;
        var dataLen = btype === 1 ? 1 : bsize;
        pos += dataLen;
        if (pos > bytes.length) { truncated = true; break; }
        if (last && contentChecksum) {
          pos += 4;
          if (pos > bytes.length) { truncated = true; break; }
        }
      }
      if (truncated) break;
    }
    archive.blocks = frames;
    archive.entryCount = null;
    archive.totalUncompressed = hasSize ? totalUncompressed : null;
    archive.ratio = hasSize ? safeRatio(bytes.length, totalUncompressed) : null;
    archive.streamCheck = checksum ? "XXH64" : null;
    archive.dictId = dictId;
    archive.truncated = truncated;
    archive.corrupt = archive.corrupt || false;
    if (archive.corrupt) archive.warning = "zstd-corrupt";
    else if (truncated) archive.warning = "zstd-truncated";
    return archive;
  }

  /* ── LZ4 frame header metadata ──────────────────────────────────────── */
  function extractLz4Archive(bytes) {
    var archive = archiveResultBase("lz4");
    archive.encrypted = false;
    archive.totalCompressed = bytes.length;
    archive.entries = [];
    archive.topLevelNames = [];
    if (bytes.length < 7) {
      archive.truncated = true;
      archive.warning = "lz4-too-small";
      return archive;
    }
    if (!hexMatches(bytes, 0, "04224D18")) {
      archive.corrupt = true;
      archive.warning = "lz4-signature";
      return archive;
    }
    var flg = bytes[4];
    var bd = bytes[5];
    var version = (flg >> 6) & 3;
    if (version !== 1) {
      archive.corrupt = true;
      archive.warning = "lz4-version";
      return archive;
    }
    var hasContentSize = (flg & 0x08) !== 0;
    var contentChecksum = (flg & 0x04) !== 0;
    var hasDict = (flg & 0x01) !== 0;
    var blockMax = [0, 0, 0, 0, 64, 256, 1024, 4096][(bd >> 4) & 7] || null;
    var pos = 6;
    var totalUncompressed = null;
    if (hasContentSize) {
      if (pos + 8 > bytes.length) {
        archive.truncated = true;
        archive.warning = "lz4-header-truncated";
        return archive;
      }
      var size = u64le(bytes, pos);
      totalUncompressed = Number.isSafeInteger(size) ? size : null;
      pos += 8;
    }
    if (hasDict) {
      if (pos + 4 > bytes.length) {
        archive.truncated = true;
        archive.warning = "lz4-header-truncated";
        return archive;
      }
      pos += 4;
    }
    if (pos >= bytes.length) {
      archive.truncated = true;
      archive.warning = "lz4-header-truncated";
      return archive;
    }
    archive.blockMaxSize = blockMax;
    archive.totalUncompressed = totalUncompressed;
    archive.ratio = totalUncompressed !== null ? safeRatio(bytes.length, totalUncompressed) : null;
    archive.streamCheck = contentChecksum ? "XXH32" : null;
    archive.entryCount = null;
    return archive;
  }

  /* ── Bzip2, CAB and CPIO header metadata ────────────────────────────── */
  function extractBzip2Archive(bytes, formatId) {
    var archive = archiveResultBase(formatId || "bz2");
    archive.encrypted = false;
    archive.totalCompressed = bytes.length;
    archive.entries = [];
    archive.topLevelNames = [];
    if (bytes.length < 10) {
      archive.truncated = true;
      archive.warning = "bzip2-too-small";
      return archive;
    }
    if (!hexMatches(bytes, 0, "425A68") || bytes[3] < 0x31 || bytes[3] > 0x39) {
      archive.corrupt = true;
      archive.warning = "bzip2-signature";
      return archive;
    }
    var level = bytes[3] - 0x30;
    archive.compressionLevel = level;
    archive.formatVersion = "BZh" + level;
    archive.blockSize = level * 100000;
    if (!hexMatches(bytes, 4, "314159265359")) {
      archive.corrupt = true;
      archive.warning = "bzip2-block-magic";
    }
    archive.entryCount = null;
    return archive;
  }
  function extractCabArchive(bytes) {
    var archive = archiveResultBase("cab");
    archive.encrypted = false;
    archive.entries = [];
    archive.topLevelNames = [];
    if (bytes.length < 36) {
      archive.truncated = true;
      archive.warning = "cab-too-small";
      return archive;
    }
    if (!hexMatches(bytes, 0, "4D534346")) {
      archive.corrupt = true;
      archive.warning = "cab-signature";
      return archive;
    }
    var cabinetSize = u32le(bytes, 8);
    var coffFiles = u32le(bytes, 16);
    var minor = bytes[24];
    var major = bytes[25];
    var folders = u16le(bytes, 26);
    var files = u16le(bytes, 28);
    archive.formatVersion = major + "." + minor;
    archive.entryCount = files;
    archive.blocks = folders;
    archive.coffFiles = coffFiles;
    archive.totalCompressed = cabinetSize > 0 ? cabinetSize : bytes.length;
    if (cabinetSize > bytes.length) {
      archive.truncated = true;
      archive.warning = "cab-truncated";
    }
    return archive;
  }
  function extractCpioArchive(bytes, formatId) {
    var archive = archiveResultBase(formatId || "cpio");
    archive.encrypted = false;
    archive.totalCompressed = bytes.length;
    var entries = [];
    var totalUncompressed = 0;
    var truncated = false;
    var corrupt = false;
    var seenTrailer = false;
    var pos = 0;
    var newc = hexMatches(bytes, 0, "303730373031") || hexMatches(bytes, 0, "303730373032");
    var odc = hexMatches(bytes, 0, "303730373037");
    if (!newc && !odc) {
      archive.corrupt = true;
      archive.warning = "cpio-signature";
      return archive;
    }
    archive.formatVersion = newc ? "newc" : "odc";
    if (newc) {
      while (pos + 110 <= bytes.length && entries.length < MAX_ARCHIVE_ENTRIES) {
        var magic = ascii(bytes, pos, 6);
        if (magic !== "070701" && magic !== "070702") { corrupt = true; break; }
        var mode = parseInt(ascii(bytes, pos + 14, 8), 16) || 0;
        var fileSize = parseInt(ascii(bytes, pos + 54, 8), 16);
        var nameSize = parseInt(ascii(bytes, pos + 94, 8), 16);
        if (!isFinite(fileSize) || !isFinite(nameSize) || fileSize < 0 || nameSize <= 0) {
          corrupt = true;
          break;
        }
        var nameStart = pos + 110;
        if (nameStart + nameSize > bytes.length) { truncated = true; break; }
        var name = decodeUtf8(bytes, nameStart, nameStart + nameSize - 1);
        if (name === "TRAILER!!!") { seenTrailer = true; break; }
        var directory = (mode & 0xf000) === 0x4000;
        entries.push({
          name: name, size: directory ? 0 : fileSize, compressedSize: directory ? 0 : fileSize,
          modified: null, directory: directory, encrypted: false
        });
        if (!directory) totalUncompressed += fileSize;
        var next = nameStart + nameSize + (directory ? 0 : fileSize);
        next = (next + 3) & ~3;
        if (next > bytes.length) { truncated = true; break; }
        pos = next;
      }
    } else {
      while (pos + 76 <= bytes.length && entries.length < MAX_ARCHIVE_ENTRIES) {
        if (ascii(bytes, pos, 6) !== "070707") { corrupt = true; break; }
        var modeOdc = parseInt(ascii(bytes, pos + 18, 6), 8) || 0;
        var nameSizeOdc = parseInt(ascii(bytes, pos + 59, 6), 8);
        var fileSizeOdc = parseInt(ascii(bytes, pos + 65, 11), 8);
        if (!isFinite(nameSizeOdc) || !isFinite(fileSizeOdc) || nameSizeOdc <= 0 || fileSizeOdc < 0) {
          corrupt = true;
          break;
        }
        var nameStartOdc = pos + 76;
        if (nameStartOdc + nameSizeOdc > bytes.length) { truncated = true; break; }
        var nameOdc = decodeUtf8(bytes, nameStartOdc, nameStartOdc + nameSizeOdc - 1);
        if (nameOdc === "TRAILER!!!") { seenTrailer = true; break; }
        var dirOdc = (modeOdc & 0xf000) === 0x4000;
        entries.push({
          name: nameOdc, size: dirOdc ? 0 : fileSizeOdc,
          compressedSize: dirOdc ? 0 : fileSizeOdc, modified: null,
          directory: dirOdc, encrypted: false
        });
        if (!dirOdc) totalUncompressed += fileSizeOdc;
        pos = nameStartOdc + nameSizeOdc + (dirOdc ? 0 : fileSizeOdc);
        if (pos > bytes.length) { truncated = true; break; }
      }
    }
    if (!entries.length && !seenTrailer && bytes.length > 0) corrupt = true;
    archive.entryCount = entries.length;
    archive.parsedEntries = entries.length;
    archive.totalUncompressed = totalUncompressed;
    archive.totalCompressed = bytes.length;
    archive.ratio = safeRatio(bytes.length, totalUncompressed);
    archive.entries = entries;
    archive.topLevelNames = topLevelNames(entries);
    archive.truncated = truncated;
    archive.corrupt = corrupt;
    if (corrupt) archive.warning = "cpio-corrupt";
    else if (truncated) archive.warning = "cpio-truncated";
    return archive;
  }

  E.extractXzArchive = extractXzArchive;
  E.extractZstdArchive = extractZstdArchive;
  E.extractLz4Archive = extractLz4Archive;
  E.extractBzip2Archive = extractBzip2Archive;
  E.extractCabArchive = extractCabArchive;
  E.extractCpioArchive = extractCpioArchive;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
