"use strict";

/* #4661 — Bounded RAR 4/5 header metadata parser (no extraction). */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    MAX_TOP_LEVEL_NAMES = E.MAX_TOP_LEVEL_NAMES,
    decodeUtf8 = E.decodeUtf8,
    dosTime = E.dosTime,
    hexMatches = E.hexMatches,
    safeRatio = E.safeRatio,
    archiveResultBase = E.archiveResultBase,
    topLevelNames = E.topLevelNames,
    u16le = E.u16le,
    u32le = E.u32le;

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

  /* ── RAR 4 / RAR 5 header walk ──────────────────────────────────────── */
  function extractRarArchive(bytes) {
    var archive = archiveResultBase("rar");
    var isV5 = bytes.length >= 8 && hexMatches(bytes, 0, "526172211A070100");
    var isV4 = bytes.length >= 7 && hexMatches(bytes, 0, "526172211A0700");
    if (!isV5 && !isV4) {
      archive.corrupt = true;
      archive.warning = "rar-signature";
      return archive;
    }
    archive.version = isV5 ? "5" : "4";
    archive.container = "RAR " + archive.version;
    archive.encrypted = false;
    var entries = [];
    var totalUncompressed = 0;
    var totalCompressed = 0;
    var truncated = false;
    var corrupt = false;
    var pos = isV5 ? 8 : 7;
    var sawEnd = false;
    if (isV5) {
      while (pos < bytes.length && entries.length < MAX_ARCHIVE_ENTRIES) {
        if (pos + 5 > bytes.length) { truncated = true; break; }
        pos += 4;
        var state = { pos: pos, err: false };
        var headerSize = readVint(bytes, state);
        if (headerSize === null || headerSize < 2) { truncated = true; break; }
        var headerStart = state.pos;
        var headerEnd = headerStart + headerSize;
        if (headerEnd > bytes.length) { truncated = true; break; }
        var type = readVint(bytes, state);
        var flags = readVint(bytes, state);
        if (type === null || flags === null) { corrupt = true; break; }
        var extraSize = 0;
        var dataSize = 0;
        if (flags & 1) extraSize = readVint(bytes, state) || 0;
        if (flags & 2) dataSize = readVint(bytes, state) || 0;
        if (type === 4) {
          archive.encrypted = true;
          pos = headerEnd + dataSize;
        } else if (type === 5) {
          sawEnd = true;
          pos = headerEnd;
          break;
        } else if (type === 2) {
          var fileFlags = readVint(bytes, state) || 0;
          var unpacked = readVint(bytes, state) || 0;
          readVint(bytes, state); // attributes
          var mtime = 0;
          if (fileFlags & 2) mtime = u32le(bytes, state.pos), state.pos += 4;
          if (fileFlags & 4) state.pos += 4;
          readVint(bytes, state); // compression info
          readVint(bytes, state); // host OS
          var nameSize = readVint(bytes, state) || 0;
          if (state.pos + nameSize > headerEnd) { truncated = true; break; }
          var name = decodeUtf8(bytes, state.pos, state.pos + nameSize);
          state.pos += nameSize;
          var encryptedEntry = false;
          if (extraSize > 0) {
            var ep = headerEnd - extraSize;
            while (ep < headerEnd) {
              var recordStart = ep;
              var recState = { pos: ep, err: false };
              var recSize = readVint(bytes, recState);
              if (recSize === null || recSize <= 0) break;
              var recType = readVint(bytes, recState);
              if (recType === 1) encryptedEntry = true;
              ep = recordStart + recSize;
              if (ep <= recordStart) break;
            }
          }
          var directory = (fileFlags & 1) !== 0;
          if (encryptedEntry) archive.encrypted = true;
          entries.push({
            name: name,
            size: directory ? 0 : unpacked,
            compressedSize: directory ? 0 : dataSize,
            modified: mtime > 0 ? new Date(mtime * 1000).toISOString() : null,
            directory: directory,
            encrypted: encryptedEntry
          });
          if (!directory) {
            totalUncompressed += unpacked;
            totalCompressed += dataSize;
          }
          pos = headerEnd + dataSize;
        } else {
          pos = headerEnd + dataSize;
        }
        if (pos > bytes.length) { truncated = true; break; }
      }
    } else {
      while (pos + 7 <= bytes.length && entries.length < MAX_ARCHIVE_ENTRIES) {
        var blockStart = pos;
        var headType = bytes[pos + 2];
        var headFlags = u16le(bytes, pos + 3);
        var headSize = u16le(bytes, pos + 5);
        if (headSize < 7 || blockStart + headSize > bytes.length) {
          truncated = true;
          break;
        }
        if (headType === 0x73) {
          if (headFlags & 0x0080) archive.encrypted = true;
          pos = blockStart + headSize;
        } else if (headType === 0x74) {
          if (headSize < 32) { corrupt = true; break; }
          var packSize = u32le(bytes, blockStart + 7);
          var unpSize = u32le(bytes, blockStart + 11);
          var hostOs = bytes[blockStart + 15];
          var ftime = u32le(bytes, blockStart + 20);
          var nameLen = u16le(bytes, blockStart + 26);
          var attr = u32le(bytes, blockStart + 28);
          var safeNameLen = Math.min(nameLen, headSize - 32, bytes.length - (blockStart + 32));
          var r4name = decodeUtf8(bytes, blockStart + 32, blockStart + 32 + safeNameLen);
          var r4dir = /[\\/]$/.test(r4name) || (hostOs === 3 && (((attr >>> 16) & 0xf000) === 0x4000)) ||
            ((hostOs === 0 || hostOs === 2) && (attr & 0x10) !== 0);
          var r4enc = (headFlags & 0x0004) !== 0;
          if (r4enc) archive.encrypted = true;
          entries.push({
            name: r4name,
            size: r4dir ? 0 : unpSize,
            compressedSize: r4dir ? 0 : packSize,
            modified: ftime > 0 ? dosTime(ftime & 0xffff, ftime >>> 16) : null,
            directory: r4dir,
            encrypted: r4enc
          });
          if (!r4dir) {
            totalUncompressed += unpSize;
            totalCompressed += packSize;
          }
          pos = blockStart + headSize + packSize;
          if (pos > bytes.length) { truncated = true; break; }
        } else if (headType === 0x7b) {
          archive.encrypted = true;
          pos = blockStart + headSize;
        } else if (headType === 0x7d) {
          sawEnd = true;
          break;
        } else {
          var longData = (headFlags & 0x8000) !== 0 && blockStart + 11 <= bytes.length
            ? u32le(bytes, blockStart + 7) : 0;
          pos = blockStart + headSize + longData;
          if (pos > bytes.length) { truncated = true; break; }
        }
      }
    }
    if (!entries.length && !sawEnd && !archive.encrypted && bytes.length > 14) corrupt = true;
    archive.entryCount = entries.length;
    archive.parsedEntries = entries.length;
    archive.totalUncompressed = totalUncompressed;
    archive.totalCompressed = totalCompressed > 0 ? totalCompressed : bytes.length;
    archive.ratio = safeRatio(archive.totalCompressed, totalUncompressed);
    archive.entries = entries;
    archive.topLevelNames = topLevelNames(entries);
    archive.truncated = truncated;
    archive.corrupt = corrupt;
    if (corrupt) archive.warning = "rar-header-corrupt";
    else if (truncated) archive.warning = "rar-truncated";
    return archive;
  }

  E.extractRarArchive = extractRarArchive;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
