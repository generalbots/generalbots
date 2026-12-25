"use strict";

/* Synthetic, disposable Drive format fixtures for #4661 tests. */

function le16(n) { return [n & 0xff, (n >> 8) & 0xff]; }
function le32(n) { return [n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, (n >>> 24) & 0xff]; }
function bytes(arr) { return Uint8Array.from(arr); }
function asciiBytes(s) { return Uint8Array.from(Array.from(s, c => c.charCodeAt(0) & 0xff)); }

function createZip(entries) {
  const out = [];
  const central = [];
  for (const entry of entries) {
    const name = asciiBytes(entry.name);
    const body = asciiBytes(entry.body || "");
    const localOffset = out.length;
    out.push(...[0x50, 0x4b, 0x03, 0x04], ...le16(20), ...le16(entry.encrypted ? 1 : 0), ...le16(0));
    out.push(...le16(0), ...le16(0), ...le32(0), ...le32(body.length), ...le32(body.length));
    out.push(...le16(name.length), ...le16(0), ...name, ...body);
    central.push(...[0x50, 0x4b, 0x01, 0x02], ...le16(20), ...le16(20), ...le16(entry.encrypted ? 1 : 0));
    central.push(...le16(0), ...le16(0), ...le16(0), ...le32(0), ...le32(body.length), ...le32(body.length));
    central.push(...le16(name.length), ...le16(0), ...le16(0), ...le16(0), ...le16(0), ...le32(0), ...le32(localOffset));
    central.push(...name);
  }
  const cdOffset = out.length;
  const cdSize = central.length;
  out.push(...central, ...[0x50, 0x4b, 0x05, 0x06], ...le16(0), ...le16(0));
  out.push(...le16(entries.length), ...le16(entries.length), ...le32(cdSize), ...le32(cdOffset), ...le16(0));
  return bytes(out);
}

function createTar(name, body) {
  const header = new Uint8Array(512);
  const nameBytes = asciiBytes(name);
  header.set(nameBytes.subarray(0, 100), 0);
  header.set(asciiBytes("0000644\0"), 100);
  header.set(asciiBytes("0000000\0"), 108);
  header.set(asciiBytes("0000000\0"), 116);
  header.set(asciiBytes(body.length.toString(8).padStart(11, "0") + "\0"), 124);
  header.set(asciiBytes(Math.floor(Date.now() / 1000).toString(8).padStart(11, "0") + "\0"), 136);
  header.set(asciiBytes("        "), 148);
  header[156] = "0".charCodeAt(0);
  header.set(asciiBytes("ustar\0"), 257);
  header.set(asciiBytes("00"), 263);
  let checksum = 0;
  for (let i = 0; i < 512; i += 1) checksum += header[i];
  header.set(asciiBytes(checksum.toString(8).padStart(6, "0") + "\0 "), 148);
  const data = asciiBytes(body);
  const padded = Math.ceil(data.length / 512) * 512;
  const out = new Uint8Array(512 + padded);
  out.set(header, 0);
  out.set(data, 512);
  return out;
}

function createGzip(originalName, isize) {
  const parts = [0x1f, 0x8b, 0x08, 0x08, 0, 0, 0, 0, 0, 3];
  if (originalName) parts.push(...asciiBytes(originalName), 0);
  parts.push(1, 2, 3, 4);
  parts.push(...le32(isize));
  return bytes(parts);
}

function createPng(width, height) {
  const out = new Uint8Array(33);
  out.set(bytes([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), 0);
  out.set(bytes([0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]), 8);
  const dv = new DataView(out.buffer);
  dv.setUint32(16, width);
  dv.setUint32(20, height);
  out[24] = 8;
  out[25] = 6;
  return out;
}

function create7z() {
  const out = new Uint8Array(32);
  out.set(bytes([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0x00, 0x04]), 0);
  return out;
}

function createRar5Encrypted() {
  return bytes([0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00, 0, 0, 0, 0, 2, 4, 0]);
}

function blobOf(u8) {
  return new Blob([u8], { type: "application/octet-stream" });
}

module.exports = {
  bytes, asciiBytes, createZip, createTar, createGzip, createPng, create7z,
  createRar5Encrypted, blobOf
};
