"use strict";

/* #4661 — 7z header primitive readers and stream/folder parser. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    u64le = E.u64le;

  /* ── 7z header primitives ───────────────────────────────────────────── */
  function readUint(bytes, state) {
    if (state.pos >= bytes.length) { state.err = true; return null; }
    var first = bytes[state.pos++];
    var mask = 0x80;
    var value = 0;
    for (var i = 0; i < 8; i++) {
      if ((first & mask) === 0) {
        value += (first & (mask - 1)) * Math.pow(2, 8 * i);
        return value;
      }
      if (state.pos >= bytes.length) { state.err = true; return null; }
      value += bytes[state.pos++] * Math.pow(2, 8 * i);
      mask >>= 1;
    }
    return value;
  }
  function sliceBytes(bytes, start, length) {
    var out = new Uint8Array(length);
    for (var i = 0; i < length; i++) out[i] = bytes[start + i] || 0;
    return out;
  }
  function bitVector(data, start, count) {
    var out = [];
    for (var i = 0; i < count; i++) {
      out.push((data[start + (i >> 3)] >> (7 - (i & 7))) & 1);
    }
    return out;
  }
  function parseFolder(bytes, state) {
    var numCoders = readUint(bytes, state);
    if (numCoders === null || numCoders > 64) { state.err = true; return null; }
    var coders = [];
    var totalIn = 0, totalOut = 0;
    for (var c = 0; c < numCoders; c++) {
      if (state.pos >= bytes.length) { state.err = true; return null; }
      var flags = bytes[state.pos++];
      var idSize = flags & 0x0f;
      var complex = (flags & 0x10) !== 0;
      var hasAttrs = (flags & 0x20) !== 0;
      if (state.pos + idSize > bytes.length) { state.err = true; return null; }
      var id = "";
      for (var j = 0; j < idSize; j++) {
        id += (bytes[state.pos++] < 16 ? "0" : "") + bytes[state.pos - 1].toString(16);
      }
      var numIn = 1, numOut = 1;
      if (complex) {
        numIn = readUint(bytes, state);
        numOut = readUint(bytes, state);
        if (numIn === null || numOut === null) { state.err = true; return null; }
      }
      var props = null;
      if (hasAttrs) {
        var psize = readUint(bytes, state);
        if (psize === null || state.pos + psize > bytes.length) { state.err = true; return null; }
        props = sliceBytes(bytes, state.pos, psize);
        state.pos += psize;
      }
      totalIn += numIn;
      totalOut += numOut;
      coders.push({ id: id, props: props, numIn: numIn, numOut: numOut });
    }
    var bindPairs = totalOut > 0 ? totalOut - 1 : 0;
    var boundIn = {};
    for (var b = 0; b < bindPairs; b++) {
      var inIndex = readUint(bytes, state);
      var outIndex = readUint(bytes, state);
      if (inIndex === null || outIndex === null) { state.err = true; return null; }
      boundIn[inIndex] = true;
    }
    var packedCount = totalIn - bindPairs;
    var packed = [];
    if (packedCount > 1) {
      for (var p = 0; p < packedCount; p++) {
        var idx = readUint(bytes, state);
        if (idx === null) { state.err = true; return null; }
        packed.push(idx);
      }
    } else if (packedCount === 1) {
      for (var t = 0; t < totalIn; t++) {
        if (!boundIn[t]) { packed.push(t); break; }
      }
    }
    var encrypted = coders.some(function (coder) { return coder.id === "06f10701"; });
    return {
      coders: coders, totalIn: totalIn, totalOut: totalOut,
      packed: packed, encrypted: encrypted
    };
  }
  function skipDigests(bytes, state, count) {
    if (state.pos >= bytes.length) { state.err = true; return; }
    var allDefined = bytes[state.pos++];
    var defined = [];
    var i;
    if (allDefined !== 0) {
      for (i = 0; i < count; i++) defined.push(1);
    } else {
      var size = (count + 7) >> 3;
      if (state.pos + size > bytes.length) { state.err = true; return; }
      defined = bitVector(bytes, state.pos, count);
      state.pos += size;
    }
    for (i = 0; i < count; i++) {
      if (defined[i]) {
        if (state.pos + 4 > bytes.length) { state.err = true; return; }
        state.pos += 4;
      }
    }
  }
  function parseStreamsInfo(bytes, state) {
    var info = {
      packPos: 0, packSizes: [], folders: [], folderUnpackSizes: [],
      subSizes: {}, encrypted: false
    };
    while (state.pos < bytes.length) {
      var id = bytes[state.pos++];
      if (id === 0) break;
      if (id === 0x06) {
        info.packPos = readUint(bytes, state) || 0;
        var numPack = readUint(bytes, state) || 0;
        if (state.err) return info;
        while (state.pos < bytes.length) {
          var pid = bytes[state.pos++];
          if (pid === 0) break;
          if (pid === 0x09) {
            for (var i = 0; i < numPack; i++) {
              var sz = readUint(bytes, state);
              if (sz === null) return info;
              info.packSizes.push(sz);
            }
          } else if (pid === 0x0a) {
            skipDigests(bytes, state, numPack);
          } else { state.err = true; return info; }
        }
      } else if (id === 0x07) {
        while (state.pos < bytes.length) {
          var uid = bytes[state.pos++];
          if (uid === 0) break;
          if (uid === 0x0b) {
            var nf = readUint(bytes, state);
            if (nf === null || nf > 256) { state.err = true; return info; }
            if (state.pos >= bytes.length) { state.err = true; return info; }
            state.pos++;
            for (var f = 0; f < nf; f++) {
              var folder = parseFolder(bytes, state);
              if (!folder) return info;
              info.folders.push(folder);
              if (folder.encrypted) info.encrypted = true;
            }
          } else if (uid === 0x0c) {
            for (var f2 = 0; f2 < info.folders.length; f2++) {
              var count = info.folders[f2].totalOut || 1;
              var sizes = [];
              for (var s = 0; s < count; s++) {
                var usz = readUint(bytes, state);
                if (usz === null) return info;
                sizes.push(usz);
              }
              info.folderUnpackSizes.push(sizes[sizes.length - 1]);
            }
          } else if (uid === 0x0a) {
            skipDigests(bytes, state, info.folders.length);
          } else { state.err = true; return info; }
        }
      } else if (id === 0x08) {
        var counts = info.folders.map(function () { return 1; });
        var subSizes = [];
        while (state.pos < bytes.length) {
          var sid = bytes[state.pos++];
          if (sid === 0) break;
          if (sid === 0x0d) {
            counts = [];
            for (var n = 0; n < info.folders.length; n++) {
              var cnt = readUint(bytes, state);
              if (cnt === null) return info;
              counts.push(cnt);
            }
          } else if (sid === 0x09) {
            for (var fi = 0; fi < info.folders.length; fi++) {
              var c2 = counts[fi] || 0;
              var folderSize = info.folderUnpackSizes[fi] || 0;
              if (c2 === 1) {
                subSizes.push([folderSize]);
              } else if (c2 > 1) {
                var arr = [];
                var sum = 0;
                for (var q = 0; q < c2 - 1; q++) {
                  var val = readUint(bytes, state);
                  if (val === null) return info;
                  arr.push(val);
                  sum += val;
                }
                arr.push(Math.max(0, folderSize - sum));
                subSizes.push(arr);
              } else {
                subSizes.push([]);
              }
            }
          } else if (sid === 0x0a) {
            var total = counts.reduce(function (a, b) { return a + b; }, 0);
            skipDigests(bytes, state, total);
          } else { state.err = true; return info; }
        }
        if (subSizes.length) {
          info.subSizes = {};
          for (var k = 0; k < subSizes.length; k++) info.subSizes[k] = subSizes[k];
        }
      } else { state.err = true; return info; }
    }
    return info;
  }
  E.read7zUint = readUint;
  E.slice7zBytes = sliceBytes;
  E.bitVector7z = bitVector;
  E.skip7zDigests = skipDigests;
  E.parse7zStreamsInfo = parseStreamsInfo;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
