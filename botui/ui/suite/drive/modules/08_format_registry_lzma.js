"use strict";

/* #4661 — Minimal bounded raw LZMA1 decoder for 7z metadata headers. */
(function (root) {
  var E = root.GBDriveFormatEngine = root.GBDriveFormatEngine || {};
  if (!E.available) return;

  /* ── Minimal raw LZMA1 decoder (metadata headers only) ─────────────── */
  function RangeDecoder(bytes) {
    this.bytes = bytes;
    this.pos = 0;
    this.range = 0xffffffff;
    this.code = 0;
  }
  RangeDecoder.prototype.init = function () {
    if (this.bytes.length < 5 || this.bytes[0] !== 0) return false;
    this.pos = 5;
    this.code = ((this.bytes[1] << 24) | (this.bytes[2] << 16) |
      (this.bytes[3] << 8) | this.bytes[4]) >>> 0;
    return true;
  };
  RangeDecoder.prototype.nextByte = function () {
    if (this.pos >= this.bytes.length) return 0;
    return this.bytes[this.pos++];
  };
  RangeDecoder.prototype.normalize = function () {
    if (this.range < 0x01000000) {
      this.range = (this.range << 8) >>> 0;
      this.code = ((this.code << 8) | this.nextByte()) >>> 0;
    }
  };
  RangeDecoder.prototype.bit = function (probs, index) {
    var prob = probs[index];
    var bound = (this.range >>> 11) * prob;
    var result;
    if (this.code < bound) {
      this.range = bound;
      probs[index] = prob + ((2048 - prob) >>> 5);
      result = 0;
    } else {
      this.range = (this.range - bound) >>> 0;
      this.code = (this.code - bound) >>> 0;
      probs[index] = prob - (prob >>> 5);
      result = 1;
    }
    this.normalize();
    return result;
  };
  RangeDecoder.prototype.direct = function (count) {
    var result = 0;
    for (var i = 0; i < count; i++) {
      this.range = this.range >>> 1;
      var bit = 0;
      if (this.code >= this.range) {
        this.code = (this.code - this.range) >>> 0;
        bit = 1;
      }
      result = result * 2 + bit;
      this.normalize();
    }
    return result;
  };
  function probs(size) {
    var out = new Uint16Array(size);
    for (var i = 0; i < size; i++) out[i] = 1024;
    return out;
  }
  function bitTree(rc, array, offset, bits) {
    var m = 1;
    for (var i = 0; i < bits; i++) m = (m << 1) | rc.bit(array, offset + m);
    return m - (1 << bits);
  }
  function bitTreeReverse(rc, array, offset, bits) {
    var m = 1;
    var symbol = 0;
    for (var i = 0; i < bits; i++) {
      var bit = rc.bit(array, offset + m);
      m = (m << 1) | bit;
      symbol |= bit << i;
    }
    return symbol;
  }
  function newLenModel() {
    return {
      choice: probs(1), choice2: probs(1), low: probs(16 * 8),
      mid: probs(16 * 8), high: probs(256)
    };
  }
  function decodeLen(rc, model, posState) {
    if (rc.bit(model.choice, 0) === 0) return bitTree(rc, model.low, posState * 8, 3) + 2;
    if (rc.bit(model.choice2, 0) === 0) return bitTree(rc, model.mid, posState * 8, 3) + 10;
    return bitTree(rc, model.high, 0, 8) + 18;
  }
  function decodeLzma(input, props, outSize, maxOut) {
    if (!input || input.length < 5 || !props || props.length < 5) return null;
    if (!(outSize >= 0) || outSize > maxOut) outSize = maxOut;
    var d = props[0];
    if (d >= 225) return null;
    var pb = Math.floor(d / 45);
    var rem = d % 45;
    var lp = Math.floor(rem / 9);
    var lc = rem % 9;
    if (lc + lp > 4) return null;
    var rc = new RangeDecoder(input);
    if (!rc.init()) return null;
    var out = new Uint8Array(outSize);
    var outPos = 0;
    var state = 0;
    var rep0 = 0, rep1 = 0, rep2 = 0, rep3 = 0;
    var isMatch = probs(12 * 16);
    var isRep = probs(12);
    var isRepG0 = probs(12);
    var isRepG1 = probs(12);
    var isRepG2 = probs(12);
    var isRep0Long = probs(12 * 16);
    var posSlotProbs = probs(4 * 64);
    var posDecoders = probs(114);
    var posAlign = probs(16);
    var literal = probs(0x300 << (lc + lp));
    var lenModel = newLenModel();
    var repLenModel = newLenModel();
    var lpMask = (1 << lp) - 1;
    var pbMask = (1 << pb) - 1;

    while (outPos < outSize) {
      var posState = outPos & pbMask;
      if (rc.bit(isMatch, state * 16 + posState) === 0) {
        var prev = outPos > 0 ? out[outPos - 1] : 0;
        var litState = ((outPos & lpMask) << lc) + (prev >>> (8 - lc));
        var base = litState * 0x300;
        var symbol = 1;
        if (state >= 7 && rep0 < outPos) {
          var matchByte = out[outPos - rep0 - 1];
          do {
            matchByte <<= 1;
            var matchBit = matchByte & 0x100;
            var bit = rc.bit(literal, base + ((1 + (matchBit >> 8)) << 8) + symbol);
            symbol = (symbol << 1) | bit;
            if (matchBit !== (bit << 8)) {
              while (symbol < 0x100) symbol = (symbol << 1) | rc.bit(literal, base + symbol);
              break;
            }
          } while (symbol < 0x100);
        } else {
          while (symbol < 0x100) symbol = (symbol << 1) | rc.bit(literal, base + symbol);
        }
        out[outPos++] = symbol & 0xff;
        state = state < 4 ? 0 : state < 10 ? state - 3 : state - 6;
        continue;
      }
      var len = 0;
      if (rc.bit(isRep, state) === 1) {
        if (rc.bit(isRepG0, state) === 0) {
          if (rc.bit(isRep0Long, state * 16 + posState) === 0) {
            state = state < 7 ? 9 : 11;
            if (rep0 >= outPos) return null;
            out[outPos] = out[outPos - rep0 - 1];
            outPos++;
            continue;
          }
        } else {
          var dist;
          if (rc.bit(isRepG1, state) === 0) {
            dist = rep1;
          } else {
            if (rc.bit(isRepG2, state) === 0) {
              dist = rep2;
            } else {
              dist = rep3;
              rep3 = rep2;
            }
            rep2 = rep1;
          }
          rep1 = rep0;
          rep0 = dist;
        }
        len = decodeLen(rc, repLenModel, posState);
        state = state < 7 ? 8 : 11;
      } else {
        rep3 = rep2;
        rep2 = rep1;
        rep1 = rep0;
        len = decodeLen(rc, lenModel, posState);
        state = state < 7 ? 7 : 10;
        var lenState = len < 6 ? len - 2 : 3;
        var posSlot = bitTree(rc, posSlotProbs, lenState * 64, 6);
        if (posSlot < 4) {
          rep0 = posSlot;
        } else {
          var directBits = (posSlot >> 1) - 1;
          rep0 = (2 | (posSlot & 1)) << directBits;
          if (posSlot < 14) {
            rep0 += bitTreeReverse(rc, posDecoders, rep0 - posSlot - 1, directBits);
          } else {
            rep0 += rc.direct(directBits - 4) * 16;
            rep0 += bitTreeReverse(rc, posAlign, 0, 4);
          }
        }
      }
      if (rep0 >= outPos) return null;
      for (var k = 0; k < len && outPos < outSize; k++) {
        out[outPos] = out[outPos - rep0 - 1];
        outPos++;
      }
    }
    return out;
  }

  E.decodeLzma = decodeLzma;
  E.available = true;
})(typeof window !== "undefined" ? window : this);
