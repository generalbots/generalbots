"use strict";

/* #4661 — Archive listing/metadata parsers (ZIP central directory, TAR, GZIP, 7z, RAR, AR, ISO). */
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
    u64le = E.u64le;
  /* ── ZIP central directory (listing only; no decompression) ───────── */
  function parseZipEntries(bytes, ctx) {
    if (ctx && ctx.zip) return ctx.zip;
    var result = {
      entries: [], entryCount: 0, totalUncompressed: 0, totalCompressed: 0,
      encrypted: false, encryptedEntries: 0, zip64: false, truncated: false,
      corrupt: false, error: null
    };
    var len = bytes.length;
    if (len < 22) {
      result.corrupt = true;
      result.error = "zip-too-small";
      if (ctx) ctx.zip = result;
      return result;
    }
    var minEocd = Math.max(0, len - 65557);
    var eocd = -1;
    for (var i = len - 22; i >= minEocd; i--) {
      if (bytes[i] === 0x50 && bytes[i + 1] === 0x4b && bytes[i + 2] === 0x05 && bytes[i + 3] === 0x06) {
        eocd = i;
        break;
      }
    }
    if (eocd === -1) {
      result.truncated = hexMatches(bytes, 0, "504B0304");
      result.corrupt = !result.truncated;
      result.error = result.truncated ? "zip-eocd-missing" : "zip-not-an-archive";
      if (ctx) ctx.zip = result;
      return result;
    }
    var count = u16le(bytes, eocd + 10);
    var cdSize = u32le(bytes, eocd + 12);
    var cdOffset = u32le(bytes, eocd + 16);
    if (count === 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff) {
      result.zip64 = true;
      var locator = eocd - 20;
      if (locator < 0 || !hexMatches(bytes, locator, "504B0607")) {
        result.truncated = true;
        result.error = "zip64-locator-missing";
        if (ctx) ctx.zip = result;
        return result;
      }
      var zip64Disk = u32le(bytes, locator + 4);
      var zip64Offset = u64le(bytes, locator + 8);
      var diskCount = u32le(bytes, locator + 16);
      if (zip64Disk !== 0 || diskCount !== 1) {
        result.corrupt = true;
        result.error = "zip-multivolume-unsupported";
        if (ctx) ctx.zip = result;
        return result;
      }
      if (!Number.isSafeInteger(zip64Offset) || zip64Offset < 0 || zip64Offset + 56 > locator ||
          !hexMatches(bytes, zip64Offset, "504B0606")) {
        result.truncated = true;
        result.error = "zip64-record-invalid";
        if (ctx) ctx.zip = result;
        return result;
      }
      var recordSize = u64le(bytes, zip64Offset + 4);
      if (!Number.isSafeInteger(recordSize) || recordSize < 44 || zip64Offset + 12 + recordSize > locator) {
        result.truncated = true;
        result.error = "zip64-record-truncated";
        if (ctx) ctx.zip = result;
        return result;
      }
      var diskNumber = u32le(bytes, zip64Offset + 16);
      var startDisk = u32le(bytes, zip64Offset + 20);
      var entriesOnDisk = u64le(bytes, zip64Offset + 24);
      var zip64Count = u64le(bytes, zip64Offset + 32);
      var zip64Size = u64le(bytes, zip64Offset + 40);
      var zip64CdOffset = u64le(bytes, zip64Offset + 48);
      if (diskNumber !== 0 || startDisk !== 0 || entriesOnDisk !== zip64Count) {
        result.corrupt = true;
        result.error = "zip-multivolume-unsupported";
        if (ctx) ctx.zip = result;
        return result;
      }
      if (![zip64Count, zip64Size, zip64CdOffset].every(Number.isSafeInteger) ||
          zip64CdOffset < 0 || zip64Size < 0 || zip64CdOffset + zip64Size > len) {
        result.truncated = true;
        result.error = "zip64-central-directory-out-of-range";
        if (ctx) ctx.zip = result;
        return result;
      }
      count = zip64Count;
      cdSize = zip64Size;
      cdOffset = zip64CdOffset;
    }
    if (!Number.isSafeInteger(cdOffset) || !Number.isSafeInteger(cdSize) || cdOffset < 0 ||
        cdSize < 0 || cdOffset >= len || cdOffset + cdSize > len) {
      result.truncated = true;
      result.error = "zip-central-directory-out-of-range";
      if (ctx) ctx.zip = result;
      return result;
    }
    result.entryCount = count;
    var pos = cdOffset;
    var directoryEnd = cdOffset + cdSize;
    var parsed = 0;
    var limit = Math.min(count, MAX_ARCHIVE_ENTRIES);
    while (parsed < limit && pos + 46 <= directoryEnd && bytes[pos] === 0x50 && bytes[pos + 1] === 0x4b &&
           bytes[pos + 2] === 0x01 && bytes[pos + 3] === 0x02) {
      var flags = u16le(bytes, pos + 8);
      var method = u16le(bytes, pos + 10);
      var time = u16le(bytes, pos + 12);
      var date = u16le(bytes, pos + 14);
      var csize = u32le(bytes, pos + 20);
      var usize = u32le(bytes, pos + 24);
      var nameLen = u16le(bytes, pos + 28);
      var extraLen = u16le(bytes, pos + 30);
      var commentLen = u16le(bytes, pos + 32);
      var nameStart = pos + 46;
      var nameEnd = Math.min(len, nameStart + nameLen);
      var extraStart = nameStart + nameLen;
      var extraEnd = extraStart + extraLen;
      if (extraEnd + commentLen > directoryEnd) { result.truncated = true; break; }
      if (csize === 0xffffffff || usize === 0xffffffff) {
        var extraPos = extraStart;
        var foundZip64 = false;
        while (extraPos + 4 <= extraEnd) {
          var extraId = u16le(bytes, extraPos);
          var extraSize = u16le(bytes, extraPos + 2);
          var dataPos = extraPos + 4;
          var dataEnd = dataPos + extraSize;
          if (dataEnd > extraEnd) { result.truncated = true; break; }
          if (extraId === 1) {
            foundZip64 = true;
            if (usize === 0xffffffff) {
              usize = extraSize >= 8 ? u64le(bytes, dataPos) : NaN;
              dataPos += 8;
              extraSize -= 8;
            }
            if (csize === 0xffffffff) csize = extraSize >= 8 ? u64le(bytes, dataPos) : NaN;
            break;
          }
          extraPos = dataEnd;
        }
        if (!foundZip64 || !Number.isSafeInteger(csize) || !Number.isSafeInteger(usize)) {
          result.truncated = true;
          result.error = "zip64-entry-extra-invalid";
          break;
        }
      }
      if (nameStart + nameLen > len) { result.truncated = true; break; }
      var name = decodeUtf8(bytes, nameStart, nameEnd) || ascii(bytes, nameStart, nameLen);
      var entry = {
        name: name,
        compressedSize: csize,
        size: usize,
        compression: method === 0 ? "none" : method === 8 ? "deflate" : ("method-" + method),
        encrypted: !!(flags & 1),
        modified: dosTime(time, date),
        directory: /\/$/.test(name)
      };
      if (entry.encrypted) { result.encrypted = true; result.encryptedEntries++; }
      if (!entry.directory) {
        result.totalUncompressed += usize;
        result.totalCompressed += csize;
      }
      result.entries.push(entry);
      parsed++;
      pos = extraEnd + commentLen;
    }
    if (parsed < count) result.truncated = result.truncated || parsed < limit;
    if (result.truncated && !result.error) result.error = "zip-entry-limit";
    if (ctx) ctx.zip = result;
    return result;
  }

  function zipHasMarker(zip, marker, bytes) {
    var names = zip.entries;
    for (var i = 0; i < names.length; i++) {
      var name = names[i].name;
      if (name === marker || name.indexOf(marker + "/") === 0 ||
          name.slice(-(marker.length + 1)) === "/" + marker ||
          (marker.slice(-1) === "/" && name.indexOf(marker) === 0)) {
        return true;
      }
    }
    // ODF keeps the MIME type as an uncompressed entry near the start.
    if (marker.indexOf("application/vnd.") === 0) {
      var headEnd = Math.min(bytes.length, 262144);
      if (indexOfBytes(bytes, marker, 0, headEnd) !== -1) return true;
    }
    return false;
  }
  /* ── Metadata extractors (bounded, fail-open) ─────────────────────── */

  function archiveResultBase(formatId) {
    return {
      format: formatId, entryCount: null, totalUncompressed: null,
      totalCompressed: null, ratio: null, encrypted: null,
      topLevelNames: [], entries: [], truncated: false, corrupt: false,
      warning: null
    };
  }

  function topLevelNames(entries) {
    var seen = {};
    var out = [];
    for (var i = 0; i < entries.length && out.length < MAX_TOP_LEVEL_NAMES; i++) {
      var name = entries[i].name || "";
      var top = name.split("/")[0];
      if (top && !seen[top]) {
        seen[top] = true;
        out.push(top);
      }
    }
    return out;
  }

  function extractTarArchive(bytes) {
    var archive = archiveResultBase("tar");
    var entries = [];
    var offset = 0;
    var totalSize = 0;
    var truncated = false;
    var corrupt = false;
    var scanLimit = Math.min(bytes.length, MAX_TAR_SCAN_BYTES);
    var count = 0;
    while (offset + 512 <= scanLimit && count < MAX_ARCHIVE_ENTRIES) {
      var allZero = true;
      for (var z = 0; z < 512; z++) {
        if (bytes[offset + z] !== 0) { allZero = false; break; }
      }
      if (allZero) break;
      var name = ascii(bytes, offset, 100);
      var prefix = ascii(bytes, offset + 345, 155);
      if (prefix) name = prefix + "/" + name;
      var sizeField = ascii(bytes, offset + 124, 12).replace(/\0.*$/, "").trim();
      var size = 0;
      if (bytes[offset + 124] & 0x80) {
        // GNU base-256 size (bounded to 53-bit).
        for (var bi = 1; bi < 12; bi++) size = size * 256 + bytes[offset + 124 + bi];
      } else {
        size = parseInt(sizeField, 8);
        if (!isFinite(size) || size < 0) size = 0;
      }
      var mtimeField = ascii(bytes, offset + 136, 12).replace(/\0.*$/, "").trim();
      var mtime = parseInt(mtimeField, 8);
      var typeflag = String.fromCharCode(bytes[offset + 156] || 48);
      var type = typeflag === "5" ? "directory" : typeflag === "2" ? "symlink" : "file";
      var entry = {
        name: name,
        size: size,
        compressedSize: size,
        modified: isFinite(mtime) && mtime > 0 ? new Date(mtime * 1000).toISOString() : null,
        directory: type === "directory",
        encrypted: false
      };
      entries.push(entry);
      count++;
      if (type !== "directory") totalSize += size;
      offset += 512;
      if (offset + size > bytes.length) {
        truncated = true;
        break;
      }
      offset += Math.ceil(size / 512) * 512;
    }
    if (!entries.length && bytes.length > 0) corrupt = true;
    if (offset < bytes.length && offset >= scanLimit && count >= MAX_ARCHIVE_ENTRIES) truncated = true;
    archive.entryCount = entries.length;
    archive.totalUncompressed = totalSize;
    archive.totalCompressed = bytes.length;
    archive.ratio = safeRatio(bytes.length, totalSize);
    archive.encrypted = false;
    archive.entries = entries;
    archive.topLevelNames = topLevelNames(entries);
    archive.truncated = truncated;
    archive.corrupt = corrupt;
    if (truncated) archive.warning = "tar-truncated";
    if (corrupt) archive.warning = "tar-corrupt";
    return archive;
  }

  function extractArArchive(bytes, formatId) {
    var archive = archiveResultBase(formatId);
    var entries = [];
    var offset = 8;
    var totalSize = 0;
    var corrupt = false;
    while (offset + 60 <= bytes.length && entries.length < MAX_ARCHIVE_ENTRIES) {
      if (ascii(bytes, offset + 58, 2) !== "`\n") { corrupt = true; break; }
      var name = ascii(bytes, offset, 16).trim().replace(/\/$/, "");
      var size = parseInt(ascii(bytes, offset + 48, 10).trim(), 10);
      if (!isFinite(size) || size < 0) { corrupt = true; break; }
      var mtime = parseInt(ascii(bytes, offset + 16, 12).trim(), 10);
      entries.push({
        name: name,
        size: size,
        compressedSize: size,
        modified: isFinite(mtime) && mtime > 0 ? new Date(mtime * 1000).toISOString() : null,
        directory: false
      });
      totalSize += size;
      offset += 60 + size + (size % 2);
      if (offset > bytes.length + 1) { archive.truncated = true; break; }
    }
    if (!entries.length) archive.corrupt = true;
    archive.corrupt = archive.corrupt || corrupt;
    archive.entryCount = entries.length;
    archive.totalUncompressed = totalSize;
    archive.totalCompressed = bytes.length;
    archive.ratio = safeRatio(bytes.length, totalSize);
    archive.encrypted = false;
    archive.entries = entries;
    archive.topLevelNames = topLevelNames(entries);
    return archive;
  }

  function extractGzipArchive(bytes, formatId) {
    var archive = archiveResultBase(formatId);
    if (bytes.length < 18) {
      archive.truncated = true;
      archive.warning = "gzip-too-small";
      archive.encrypted = false;
      return archive;
    }
    var flags = bytes[3];
    var mtime = u32le(bytes, 4);
    var os = bytes[9];
    var pos = 10;
    var originalName = null;
    try {
      if (flags & 4) {
        var xlen = u16le(bytes, pos);
        pos += 2 + xlen;
      }
      if (flags & 8) {
        var endName = pos;
        while (endName < bytes.length && bytes[endName] !== 0) endName++;
        if (endName >= bytes.length) { archive.truncated = true; }
        originalName = ascii(bytes, pos, endName - pos);
        pos = endName + 1;
      }
      if (flags & 16) {
        while (pos < bytes.length && bytes[pos] !== 0) pos++;
        pos++;
      }
      if (flags & 2) pos += 2;
    } catch (error) {
      archive.corrupt = true;
    }
    var isize = u32le(bytes, bytes.length - 4);
    archive.format = formatId;
    archive.originalName = originalName || null;
    archive.modified = mtime > 0 ? new Date(mtime * 1000).toISOString() : null;
    archive.os = os;
    archive.encrypted = false;
    archive.totalUncompressed = isize;
    archive.totalCompressed = bytes.length;
    archive.ratio = safeRatio(bytes.length, isize);
    archive.entryCount = null;
    if (originalName && /\.tar$/i.test(originalName) && formatId === "gz") archive.format = "tgz";
    if (archive.truncated && !archive.warning) archive.warning = "gzip-truncated";
    return archive;
  }

  function extract7zArchive(bytes) {
    var archive = archiveResultBase("7z");
    if (bytes.length < 32) {
      archive.truncated = true;
      archive.warning = "7z-too-small";
      return archive;
    }
    var major = bytes[6];
    var minor = bytes[7];
    var nextHeaderOffset = u64le(bytes, 12);
    var nextHeaderSize = u64le(bytes, 20);
    archive.version = major + "." + minor;
    archive.nextHeaderOffset = nextHeaderOffset;
    archive.nextHeaderSize = nextHeaderSize;
    archive.encrypted = null;
    if (nextHeaderSize > 0 && nextHeaderOffset + nextHeaderSize + 32 > bytes.length + 4) {
      archive.truncated = true;
      archive.warning = "7z-header-out-of-range";
    }
    if (nextHeaderSize > 0 && nextHeaderOffset + 32 < bytes.length) {
      var headerStart = 32 + nextHeaderOffset;
      var first = bytes[headerStart];
      if (first === 0x17) archive.headerEncoded = true;
      var headerEnd = Math.min(bytes.length,
        headerStart + Math.min(nextHeaderSize, 4096));
      for (var i = headerStart; i + 3 < headerEnd; i++) {
        if (bytes[i] === 0x06 && bytes[i + 1] === 0xf1 &&
            bytes[i + 2] === 0x07 && bytes[i + 3] === 0x01) {
          archive.encrypted = true;
          break;
        }
      }
    }
    archive.compressedSize = bytes.length;
    return archive;
  }

  function readVint(bytes, state) {
    var value = 0;
    var shift = 0;
    var count = 0;
    while (state.pos < bytes.length && count < 9) {
      var b = bytes[state.pos++];
      value += (b & 0x7f) * Math.pow(2, shift);
      count++;
      if ((b & 0x80) === 0) return value;
      shift += 7;
    }
    return value;
  }

  function extractRarArchive(bytes) {
    var archive = archiveResultBase("rar");
    archive.encrypted = null;
    var isV5 = bytes.length >= 8 && hexMatches(bytes, 0, "526172211A070100");
    var isV4 = bytes.length >= 7 && hexMatches(bytes, 0, "526172211A0700");
    if (!isV5 && !isV4) {
      archive.corrupt = true;
      archive.warning = "rar-signature";
      return archive;
    }
    archive.version = isV5 ? "5" : "4";
    if (isV5) {
      if (bytes.length < 15) { archive.truncated = true; archive.warning = "rar-too-small"; return archive; }
      var state = { pos: 12 }; // skip signature(8) + CRC32(4)
      var headerSize = readVint(bytes, state);
      var headerEnd = state.pos + headerSize;
      if (headerEnd > bytes.length) { archive.truncated = true; archive.warning = "rar-header-truncated"; return archive; }
      var headerType = readVint(bytes, state);
      var headerFlags = readVint(bytes, state);
      if (headerType === 4 || (headerFlags & 0x0004) !== 0) archive.encrypted = true;
      else archive.encrypted = false;
    } else {
      if (bytes.length < 14) { archive.truncated = true; archive.warning = "rar-too-small"; return archive; }
      var headType = bytes[9];
      var flags = u16le(bytes, 10);
      if (headType === 0x7b || (headType === 0x73 && (flags & 0x0080) !== 0)) archive.encrypted = true;
      else archive.encrypted = false;
    }
    archive.compressedSize = bytes.length;
    return archive;
  }

  function extractIsoFacts(bytes, formatId) {
    var archive = archiveResultBase(formatId);
    archive.encrypted = false;
    if (bytes.length < 32841) {
      archive.truncated = true;
      archive.warning = "iso-too-small";
      return archive;
    }
    archive.volumeId = ascii(bytes, 32808, 32).trim() || null;
    archive.systemId = ascii(bytes, 32776, 32).trim() || null;
    archive.blockCount = u32le(bytes, 32848);
    archive.compressedSize = bytes.length;
    return archive;
  }

  E.archiveResultBase = archiveResultBase;
  E.extract7zArchive = extract7zArchive;
  E.extractArArchive = extractArArchive;
  E.extractGzipArchive = extractGzipArchive;
  E.extractIsoFacts = extractIsoFacts;
  E.extractRarArchive = extractRarArchive;
  E.extractTarArchive = extractTarArchive;
  E.parseZipEntries = parseZipEntries;
  E.readVint = readVint;
  E.topLevelNames = topLevelNames;
  E.zipHasMarker = zipHasMarker;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
