"use strict";

/* #4661 — Bounded 7z header parser. Decodes only metadata headers, never payloads. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    safeRatio = E.safeRatio,
    archiveResultBase = E.archiveResultBase,
    topLevelNames = E.topLevelNames,
    decodeLzma = E.decodeLzma,
    readUint = E.read7zUint,
    sliceBytes = E.slice7zBytes,
    bitVector = E.bitVector7z,
    skipDigests = E.skip7zDigests,
    parseStreamsInfo = E.parse7zStreamsInfo,
    u64le = E.u64le;

  function utf16Names(bytes, start, end) {
    var names = [];
    var pos = start;
    if (pos >= end) return names;
    var external = bytes[pos++];
    if (external !== 0) return names;
    var current = "";
    while (pos + 1 < end) {
      var code = bytes[pos] | (bytes[pos + 1] << 8);
      pos += 2;
      if (code === 0) {
        names.push(current);
        current = "";
        if (pos >= end) break;
      } else {
        current += String.fromCharCode(code);
      }
    }
    if (current) names.push(current);
    return names;
  }
  function parseTimes(bytes, start, end, numFiles) {
    var times = [];
    var pos = start;
    if (pos >= end) return times;
    var allDefined = bytes[pos++];
    var defined = [];
    var i;
    if (allDefined !== 0) {
      for (i = 0; i < numFiles; i++) defined.push(1);
    } else {
      var vsize = (numFiles + 7) >> 3;
      defined = bitVector(bytes, pos, numFiles);
      pos += vsize;
    }
    if (pos >= end) return times;
    var external = bytes[pos++];
    if (external === 0) {
      for (i = 0; i < numFiles; i++) {
        if (defined[i] && pos + 8 <= end) {
          var ft = u64le(bytes, pos);
          pos += 8;
          var ms = ft / 10000 - 11644473600000;
          times.push(ms > 0 && isFinite(ms) ? new Date(ms).toISOString() : null);
        } else {
          times.push(null);
        }
      }
    }
    return times;
  }
  function parseFilesInfo(bytes, state, numFiles, streams) {
    var emptyStream = [];
    var emptyFile = [];
    var names = [];
    var mtimes = [];
    var i;
    for (i = 0; i < numFiles; i++) {
      emptyStream.push(0);
      emptyFile.push(0);
    }
    while (state.pos < bytes.length) {
      var id = bytes[state.pos++];
      if (id === 0) break;
      var size = readUint(bytes, state);
      if (size === null || state.pos + size > bytes.length) { state.err = true; break; }
      var start = state.pos;
      var end = start + size;
      if (id === 0x0e) emptyStream = bitVector(bytes, start, numFiles);
      else if (id === 0x0f) emptyFile = bitVector(bytes, start, numFiles);
      else if (id === 0x11) names = utf16Names(bytes, start, end);
      else if (id === 0x14) mtimes = parseTimes(bytes, start, end, numFiles);
      state.pos = end;
    }
    var subFlat = [];
    for (var f = 0; f < streams.folders.length; f++) {
      var sizes = streams.subSizes[f];
      if (!sizes) sizes = [streams.folderUnpackSizes[f] || 0];
      for (var s = 0; s < sizes.length; s++) subFlat.push(sizes[s]);
    }
    var entries = [];
    var totalUncompressed = 0;
    var subIndex = 0;
    var folderEncrypted = streams.encrypted;
    for (i = 0; i < numFiles && entries.length < MAX_ARCHIVE_ENTRIES; i++) {
      var isDir = !!emptyStream[i] && !(emptyFile && emptyFile[i]);
      var name = names[i] || "";
      var size = 0;
      if (!emptyStream[i]) {
        size = subFlat[subIndex++] || 0;
        totalUncompressed += size;
      }
      entries.push({
        name: name,
        size: size,
        compressedSize: 0,
        modified: mtimes[i] || null,
        directory: isDir,
        encrypted: folderEncrypted
      });
    }
    if (numFiles > entries.length) state.err = true;
    return {
      entries: entries,
      entryCount: numFiles,
      totalUncompressed: totalUncompressed,
      topLevelNames: topLevelNames(entries)
    };
  }

  function extract7zArchive(bytes) {
    var archive = archiveResultBase("7z");
    archive.container = "7z";
    archive.entries = [];
    archive.topLevelNames = [];
    archive.encrypted = null;
    archive.headerEncoded = false;
    archive.nextHeaderSize = 0;
    archive.nextHeaderOffset = 0;
    if (bytes.length < 32) {
      archive.truncated = true;
      archive.warning = "7z-too-small";
      return archive;
    }
    archive.version = bytes[6] + "." + bytes[7];
    var nextOffset = u64le(bytes, 12);
    var nextSize = u64le(bytes, 20);
    archive.nextHeaderOffset = nextOffset;
    archive.nextHeaderSize = nextSize;
    archive.totalCompressed = bytes.length;
    if (nextSize > 0 && nextOffset + nextSize + 32 > bytes.length + 4) {
      archive.truncated = true;
      archive.warning = "7z-header-out-of-range";
      return archive;
    }
    if (nextSize === 0) return archive;
    var headerStart = 32 + nextOffset;
    if (headerStart < 0 || headerStart + nextSize > bytes.length) {
      archive.truncated = true;
      archive.warning = "7z-header-out-of-range";
      return archive;
    }
    var header = sliceBytes(bytes, headerStart, nextSize);
    var streams = null;
    if (header[0] === 0x17) {
      archive.headerEncoded = true;
      var encState = { pos: 1, err: false };
      var encStreams = parseStreamsInfo(header, encState);
      if (encState.err) {
        archive.corrupt = true;
        archive.warning = "7z-encoded-header-invalid";
        return archive;
      }
      if (encStreams.encrypted) {
        archive.encrypted = true;
        archive.warning = "7z-header-encrypted";
        return archive;
      }
      var folder = encStreams.folders[0];
      if (!folder || !folder.coders.length) {
        archive.corrupt = true;
        archive.warning = "7z-encoded-header-invalid";
        return archive;
      }
      var coder = folder.coders[0];
      var packIndex = folder.packed.length ? folder.packed[0] : 0;
      var packPos = encStreams.packPos || 0;
      var packOffset = 32 + packPos;
      for (var pi = 0; pi < packIndex && pi < encStreams.packSizes.length; pi++) {
        packOffset += encStreams.packSizes[pi];
      }
      var packSize = encStreams.packSizes[packIndex] || 0;
      if (packOffset < 0 || packOffset + packSize > bytes.length || !encStreams.packSizes.length) {
        archive.truncated = true;
        archive.warning = "7z-encoded-header-truncated";
        return archive;
      }
      var packed = sliceBytes(bytes, packOffset, packSize);
      var unpackSize = encStreams.folderUnpackSizes[0] || 0;
      var decoded = null;
      if (coder.id === "030101") {
        decoded = decodeLzma(packed, coder.props, unpackSize, 4 * 1024 * 1024);
      } else if (coder.id === "00") {
        decoded = packed;
      }
      if (!decoded) {
        archive.corrupt = true;
        archive.warning = "7z-header-decode-failed";
        return archive;
      }
      header = decoded;
    }
    if (!header.length || header[0] !== 0x01) {
      archive.corrupt = true;
      archive.warning = "7z-header-invalid";
      return archive;
    }
    var state = { pos: 1, err: false };
    var filesInfo = null;
    while (state.pos < header.length) {
      var id = header[state.pos++];
      if (id === 0) break;
      if (id === 0x03 || id === 0x04) {
        streams = parseStreamsInfo(header, state);
        if (state.err) { archive.corrupt = true; archive.warning = "7z-streams-invalid"; return archive; }
      } else if (id === 0x02) {
        while (state.pos < header.length) {
          var propId = header[state.pos++];
          if (propId === 0) break;
          var propSize = readUint(header, state);
          if (propSize === null) { state.err = true; break; }
          state.pos += propSize;
        }
      } else if (id === 0x05) {
        var numFiles = readUint(header, state);
        if (numFiles === null || state.err) { archive.corrupt = true; archive.warning = "7z-files-invalid"; return archive; }
        if (!streams) streams = { folders: [], folderUnpackSizes: [], subSizes: {}, encrypted: false, packSizes: [] };
        filesInfo = parseFilesInfo(header, state, numFiles, streams);
        if (state.err) archive.corrupt = true;
        break;
      } else {
        state.err = true;
        break;
      }
    }
    if (state.err && !archive.warning) archive.warning = "7z-header-corrupt";
    if (state.err) archive.corrupt = true;
    if (streams) {
      archive.encrypted = !!streams.encrypted;
      archive.blocks = streams.folders.length;
      var totalCompressed = 0;
      for (var p = 0; p < streams.packSizes.length; p++) totalCompressed += streams.packSizes[p];
      if (totalCompressed > 0) archive.totalCompressed = totalCompressed;
    }
    if (filesInfo) {
      archive.entries = filesInfo.entries;
      archive.entryCount = filesInfo.entryCount;
      archive.totalUncompressed = filesInfo.totalUncompressed;
      archive.topLevelNames = filesInfo.topLevelNames;
      archive.ratio = safeRatio(archive.totalCompressed, archive.totalUncompressed);
    } else if (!archive.corrupt) {
      archive.entryCount = 0;
      archive.totalUncompressed = 0;
    }
    return archive;
  }

  E.extract7zArchive = extract7zArchive;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
