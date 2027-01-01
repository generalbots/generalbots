"use strict";

/* #4661 — Bounded GZIP/DEFLATE metadata (header facts + TAR stream inspection).
   Inflates only enough bytes to read a bounded TAR metadata stream. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;
  var MAX_TAR_SCAN_BYTES = E.MAX_TAR_SCAN_BYTES,
    MAX_ARCHIVE_ENTRIES = E.MAX_ARCHIVE_ENTRIES,
    ascii = E.ascii,
    safeRatio = E.safeRatio,
    archiveResultBase = E.archiveResultBase,
    extractTarArchive = E.extractTarArchive,
    u16le = E.u16le,
    u32le = E.u32le;
  var MAX_INFLATE = Math.min(MAX_TAR_SCAN_BYTES, 4 * 1024 * 1024);

  /* ── Raw DEFLATE (RFC 1951) inflater ────────────────────────────────── */
  function BitReader(bytes, start) {
    this.bytes = bytes;
    this.pos = start || 0;
    this.buf = 0;
    this.count = 0;
  }
  BitReader.prototype.bits = function (n) {
    while (this.count < n) {
      if (this.pos >= this.bytes.length) throw new Error("deflate-eof");
      this.buf |= this.bytes[this.pos++] << this.count;
      this.count += 8;
    }
    var value = this.buf & ((1 << n) - 1);
    this.buf = this.buf >>> n;
    this.count -= n;
    return value;
  };
  BitReader.prototype.align = function () {
    this.buf = 0;
    this.count = 0;
  };
  function buildHuffman(lengths) {
    var maxBits = 0;
    var i;
    for (i = 0; i < lengths.length; i++) if (lengths[i] > maxBits) maxBits = lengths[i];
    if (maxBits === 0) return null;
    var counts = new Array(maxBits + 1).fill(0);
    for (i = 0; i < lengths.length; i++) if (lengths[i] > 0) counts[lengths[i]]++;
    var next = new Array(maxBits + 1).fill(0);
    var code = 0;
    for (var bits = 1; bits <= maxBits; bits++) {
      code = (code + counts[bits - 1]) << 1;
      next[bits] = code;
    }
    var byLen = new Array(maxBits + 1).fill(null);
    for (i = 0; i < lengths.length; i++) {
      var len = lengths[i];
      if (!len) continue;
      if (!byLen[len]) byLen[len] = new Map();
      byLen[len].set(next[len]++, i);
    }
    return { maxBits: maxBits, byLen: byLen };
  }
  function decodeSymbol(br, tree) {
    if (!tree) throw new Error("deflate-no-tree");
    var code = 0;
    for (var len = 1; len <= tree.maxBits; len++) {
      code = (code << 1) | br.bits(1);
      var map = tree.byLen[len];
      if (map) {
        var value = map.get(code);
        if (value !== undefined) return value;
      }
    }
    throw new Error("deflate-bad-code");
  }
  var LENGTH_BASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35,
    43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
  var LENGTH_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3,
    4, 4, 4, 4, 5, 5, 5, 5, 0];
  var DIST_BASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257,
    385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
  var DIST_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8,
    9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
  var FIXED_LIT = null, FIXED_DIST = null;
  function fixedTrees() {
    if (!FIXED_LIT) {
      var lit = new Array(288);
      var i;
      for (i = 0; i < 144; i++) lit[i] = 8;
      for (; i < 256; i++) lit[i] = 9;
      for (; i < 280; i++) lit[i] = 7;
      for (; i < 288; i++) lit[i] = 8;
      FIXED_LIT = buildHuffman(lit);
      var dist = new Array(32).fill(5);
      FIXED_DIST = buildHuffman(dist);
    }
    return { lit: FIXED_LIT, dist: FIXED_DIST };
  }
  function dynamicTrees(br) {
    var hlit = br.bits(5) + 257;
    var hdist = br.bits(5) + 1;
    var hclen = br.bits(4) + 4;
    var order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    var clLengths = new Array(19).fill(0);
    for (var i = 0; i < hclen; i++) clLengths[order[i]] = br.bits(3);
    var clTree = buildHuffman(clLengths);
    var lengths = [];
    var total = hlit + hdist;
    while (lengths.length < total) {
      var sym = decodeSymbol(br, clTree);
      if (sym < 16) {
        lengths.push(sym);
      } else if (sym === 16) {
        if (!lengths.length) throw new Error("deflate-repeat");
        var prev = lengths[lengths.length - 1];
        var repeat = br.bits(2) + 3;
        while (repeat-- > 0 && lengths.length < total) lengths.push(prev);
      } else if (sym === 17) {
        var r17 = br.bits(3) + 3;
        while (r17-- > 0 && lengths.length < total) lengths.push(0);
      } else if (sym === 18) {
        var r18 = br.bits(7) + 11;
        while (r18-- > 0 && lengths.length < total) lengths.push(0);
      } else {
        throw new Error("deflate-code-length");
      }
    }
    return {
      lit: buildHuffman(lengths.slice(0, hlit)),
      dist: buildHuffman(lengths.slice(hlit, total))
    };
  }
  function inflateRaw(bytes, start, maxOut) {
    var br = new BitReader(bytes, start);
    var out = new Uint8Array(maxOut);
    var outPos = 0;
    var truncated = false;
    var finalBlock = 0;
    while (!finalBlock) {
      finalBlock = br.bits(1);
      var type = br.bits(2);
      if (type === 0) {
        br.align();
        var len = br.bits(16);
        var nlen = br.bits(16);
        if ((len ^ 0xffff) !== nlen) throw new Error("deflate-stored-len");
        for (var s = 0; s < len; s++) {
          if (outPos >= maxOut) { truncated = true; break; }
          out[outPos++] = br.bits(8);
        }
        if (truncated) break;
      } else if (type === 1 || type === 2) {
        var trees = type === 1 ? fixedTrees() : dynamicTrees(br);
        while (true) {
          var sym = decodeSymbol(br, trees.lit);
          if (sym < 256) {
            if (outPos >= maxOut) { truncated = true; break; }
            out[outPos++] = sym;
          } else if (sym === 256) {
            break;
          } else {
            var li = sym - 257;
            if (li < 0 || li >= LENGTH_BASE.length) throw new Error("deflate-length");
            var length = LENGTH_BASE[li] + br.bits(LENGTH_EXTRA[li]);
            var dsym = decodeSymbol(br, trees.dist);
            if (dsym < 0 || dsym >= DIST_BASE.length) throw new Error("deflate-distance");
            var dist = DIST_BASE[dsym] + br.bits(DIST_EXTRA[dsym]);
            if (dist > outPos) throw new Error("deflate-distance-range");
            for (var c = 0; c < length; c++) {
              if (outPos >= maxOut) { truncated = true; break; }
              out[outPos] = out[outPos - dist];
              outPos++;
            }
            if (truncated) break;
          }
        }
        if (truncated) break;
      } else {
        throw new Error("deflate-block-type");
      }
    }
    return { data: out.slice(0, outPos), truncated: truncated };
  }

  function extractGzipArchive(bytes, formatId) {
    var archive = archiveResultBase(formatId);
    archive.encrypted = false;
    archive.originalName = null;
    archive.decompressed = false;
    if (bytes.length < 18) {
      archive.truncated = true;
      archive.warning = "gzip-too-small";
      return archive;
    }
    var flags = bytes[3];
    var mtime = u32le(bytes, 4);
    var pos = 10;
    var corrupt = false;
    try {
      if (flags & 4) {
        if (pos + 2 > bytes.length) throw new Error("gzip-fextra");
        var xlen = u16le(bytes, pos);
        pos += 2 + xlen;
      }
      if (flags & 8) {
        var nameStart = pos;
        while (pos < bytes.length && bytes[pos] !== 0) pos++;
        if (pos >= bytes.length) {
          archive.truncated = true;
          pos = bytes.length;
        } else {
          archive.originalName = ascii(bytes, nameStart, pos - nameStart);
          pos++;
        }
      }
      if (flags & 16) {
        while (pos < bytes.length && bytes[pos] !== 0) pos++;
        if (pos < bytes.length) pos++;
      }
      if (flags & 2) pos += 2;
    } catch (error) {
      corrupt = true;
    }
    var isize = u32le(bytes, bytes.length - 4);
    archive.format = formatId;
    archive.modified = mtime > 0 ? new Date(mtime * 1000).toISOString() : null;
    archive.os = bytes[9];
    archive.totalUncompressed = isize;
    archive.totalCompressed = bytes.length;
    archive.ratio = safeRatio(bytes.length, isize);
    archive.entryCount = null;
    if (archive.originalName && /\.tar$/i.test(archive.originalName) && formatId === "gz") {
      archive.format = "tgz";
    }
    if (!corrupt && pos >= 0 && pos < bytes.length - 8) {
      try {
        var inflated = inflateRaw(bytes, pos, MAX_INFLATE);
        archive.decompressed = true;
        var data = inflated.data;
        var looksTar = data.length >= 512 &&
          (formatId === "tgz" || archive.format === "tgz" ||
           (archive.originalName && /\.tar$/i.test(archive.originalName)) ||
           ascii(data, 257, 5) === "ustar");
        if (looksTar) {
          var tar = extractTarArchive(data);
          if (tar.entryCount > 0 && !tar.corrupt) {
            archive.entryCount = tar.entryCount;
            archive.parsedEntries = tar.entries.length;
            archive.entries = tar.entries;
            archive.topLevelNames = tar.topLevelNames;
            archive.tarUncompressed = tar.totalUncompressed;
            archive.format = "tgz";
          } else if (tar.corrupt) {
            archive.warning = "gzip-tar-corrupt";
          }
          if (tar.truncated || inflated.truncated) {
            archive.truncated = true;
            if (!archive.warning) archive.warning = "gzip-tar-truncated";
          }
        } else if (formatId === "tgz" || (archive.originalName && /\.tar$/i.test(archive.originalName))) {
          if (data.length > 0) {
            archive.corrupt = true;
            archive.warning = "gzip-tar-invalid";
          }
        }
      } catch (error) {
        if (formatId === "tgz" || (archive.originalName && /\.tar$/i.test(archive.originalName))) {
          archive.truncated = true;
          archive.warning = "gzip-payload-truncated";
        }
      }
    }
    if (corrupt) {
      archive.corrupt = true;
      archive.warning = "gzip-header-corrupt";
    } else if (archive.truncated && !archive.warning) {
      archive.warning = "gzip-truncated";
    }
    return archive;
  }

  E.inflateRaw = inflateRaw;
  E.extractGzipArchive = extractGzipArchive;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
