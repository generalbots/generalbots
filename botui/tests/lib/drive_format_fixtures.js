"use strict";

/* Synthetic, disposable Drive format fixtures for #4661 tests. */

const zlib = require("zlib");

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

function tarHeader(name, body, directory) {
  const header = new Uint8Array(512);
  const nameBytes = asciiBytes(name);
  header.set(nameBytes.subarray(0, 100), 0);
  header.set(asciiBytes("0000644\0"), 100);
  header.set(asciiBytes("0000000\0"), 108);
  header.set(asciiBytes("0000000\0"), 116);
  const size = directory ? 0 : body.length;
  header.set(asciiBytes(size.toString(8).padStart(11, "0") + "\0"), 124);
  header.set(asciiBytes(Math.floor(Date.now() / 1000).toString(8).padStart(11, "0") + "\0"), 136);
  header.set(asciiBytes("        "), 148);
  header[156] = (directory ? "5" : "0").charCodeAt(0);
  header.set(asciiBytes("ustar\0"), 257);
  header.set(asciiBytes("00"), 263);
  let checksum = 0;
  for (let i = 0; i < 512; i += 1) checksum += header[i];
  header.set(asciiBytes(checksum.toString(8).padStart(6, "0") + "\0 "), 148);
  return header;
}

function concatBytes(chunks) {
  const total = chunks.reduce((sum, chunk) => sum + chunk.length, 0);
  const out = new Uint8Array(total);
  let pos = 0;
  for (const chunk of chunks) { out.set(chunk, pos); pos += chunk.length; }
  return out;
}

function createTarEntries(entries) {
  const chunks = [];
  for (const entry of entries) {
    const directory = !!entry.directory;
    const body = directory ? new Uint8Array(0) : asciiBytes(entry.body || "");
    chunks.push(tarHeader(entry.name, body, directory));
    if (body.length) {
      const padded = new Uint8Array(Math.ceil(body.length / 512) * 512);
      padded.set(body, 0);
      chunks.push(padded);
    }
  }
  chunks.push(new Uint8Array(1024));
  return concatBytes(chunks);
}

function createTar(name, body) {
  return createTarEntries([{ name, body }]);
}

function createGzip(originalName, isize) {
  const parts = [0x1f, 0x8b, 0x08, 0x08, 0, 0, 0, 0, 0, 3];
  if (originalName) parts.push(...asciiBytes(originalName), 0);
  const emptyDeflate = zlib.deflateRawSync(Buffer.alloc(0));
  parts.push(...emptyDeflate);
  parts.push(0, 0, 0, 0);
  parts.push(...le32(isize));
  return bytes(parts);
}

function createGzipTar(entries, originalName) {
  const tar = createTarEntries(entries);
  const deflated = zlib.deflateRawSync(Buffer.from(tar));
  const parts = [0x1f, 0x8b, 0x08, 0x08, 0, 0, 0, 0, 0, 3];
  if (originalName) parts.push(...asciiBytes(originalName), 0);
  parts.push(...deflated);
  const crc = typeof zlib.crc32 === "function" ? zlib.crc32(Buffer.from(tar)) : 0;
  parts.push(...le32(crc >>> 0));
  parts.push(...le32(tar.length >>> 0));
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

function fromBase64(text) {
  return new Uint8Array(Buffer.from(text, "base64"));
}

/* Real 7z fixtures generated with 7-Zip 26.06 (two files + folder). */
const SEVEN_PLAIN_B64 = "N3q8ryccAARJlMY/ogAAAAAAAAAiAAAAAAAAANmhUoMBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgAAAIEzB64P0B3SfJ8/R0EtHqDWMwgy78yajCn05iX2IfX/J79cHFQlg/M9xCgDyytgCaWoimV8j2OMoiE2aUo/6MgM02KQEecwQNqO2Gwk3/P1mBxZVpuwh1KDj9yTXbaReNqcTE0A/t8OBL88NmXsdWcXeqkQCBCOcCfb0PCAAAAXBiEBCYCBAAcLAQABIwMBAQVdABAAAAyAqgoB0CyRyAAA";
const SEVEN_UNENCODED_B64 = "N3q8ryccAAR9W2kIIQAAAAAAAACqAAAAAAAAANAskcgBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgABBAYAAQkhAAcLAQABISEBAAwdAAgNAgkRCgG9NRDJLTsIrwAABQMOAYAZAQARRwBmAG8AbABkAGUAcgAAAGYAbwBsAGQAZQByAC8AcwBlAGMAbwBuAGQALgB0AHgAdAAAAGgAZQBsAGwAbwAuAHQAeAB0AAAAGQQAAAAAFBoBANaVjLTjmd0B1pWMtOOZ3QFUXYu045ndARUOAQAQgP1BIIC0gSCAtIEAAA==";
const SEVEN_ENCRYPTED_HEADER_B64 = "N3q8ryccAASqKwrg0AAAAAAAAAA+AAAAAAAAADPXuz7NZbZHefnXGayarr4GXf5mBRlc16Nqb99L9DdxybG1nL8pfG2T5YBaZz6nOZUCAkbK15kGGNNtkYWIwU9uEgsGpNOEjsNuJ37RbKVcBMC+cLDl3XHuZ1+TN2FBRzTEd+wmqRkcNNx9AkzTMvjtyOEh/32LIsn0OBhY4l3fnlAFjAhnABSx92sAYBFThl0R3BTd5UujJj8IoB8g3lvm8MykT9lSQHN+bpjS/LQ+WvhASd69Z5Q03tIL6sjDErKnDkyM9RVs0xdC1SoJdYkrNSLzFwYwAQmAoAAHCwEAAiQG8QcBElMPEQYSmuSfdMYm+YWiD2lrcyMDAQEFXQAQAAABAAyAn4DKCgFWm0THAAA=";
const SEVEN_ENCRYPTED_DATA_B64 = "N3q8ryccAASTNRplEAAAAAAAAABqAAAAAAAAAK4kWxdRL+foTBvcPI7v4SdB1VLbAQQGAAEJEAAHCwEAAiQG8QcBElMPh0qvDbeYYyQ43X1AkKqu4SEhAQABAAwQDAAICgEtOwivAAAFARkBABEVAGgAZQBsAGwAbwAuAHQAeAB0AAAAFAoBAK++Ovfomd0BFQYBACCAtIEAAA==";
const XZ_TAR_B64 = "/Td6WFoAAATm1rRGBMDEAYBQIQEWAAAAAAAAAFw0T6/gJ/8AvF0ANBlJ7o3wusj/m//yDGmvGhjX4kgPha/lQz8pQ1H9zoZXEYRCLBNeqn6ibkS58+/Rwsrv0usgV6xO1mv/fgFNPm79SpvDMejk8C3LK/r3jJ3E3yb57u+YSFmeWN4Zv/hxRNnlER+/XygVMQnIDihkOvlNGRsTKzg24cSWKH/tFu6IOUHdTI6dm81Ug9ZW+d0ZdHhVknjDl22aDEmj+OxpmuPdf3WxmO5XsOvygY9roLTNJZW8eHUMg7q3tQAAg168DBp2nI0AAeABgFAAAGR+lGmxxGf7AgAAAAAEWVo=";
const XZ_FILE_B64 = "/Td6WFoAAATm1rRGBMAQDCEBFgAAAAAAAAAAAHuwVCgBAAtoZWxsbyB3b3JsZAoAofL/xGp/v88AASwMrpIBEB+2830BAAAAAARZWg==";
const ZST_TAR_B64 = "KLUv/WQAJ0UFABJHFxlwadvQ/J8hDj7wZWFAVQOllxpFDMf/WfFkhmJ7cKyQ4xQ9b/bQBE7yzKAjpqoFFq/qw1i1GnG24KWArO1ld0ugJIvhWTJ5jnbMzzV/8oaOqUcpISKaklAArRQbAhoA/W26egAFKkhAzr+wMAZUAjocMF8AFtCCedYAkQEwoBaA4AGyDXrBggQTZwI1FBgbIFqgAQqGwgGghABICLAFOK9Y5iaABNSXZwQ=";
const BZ2_TAR_B64 = "QlpoOTFBWSZTWUhG8noAAND/hMKYCABAAf+AAACAoH/lnvAAECAIMADZoMaNGgGTIaMRpoGmBGoTIyA0AAAABFKm0mKNlGygPKAH6p6eqfqlaMzr54km0wgVi4QHPTncOhho5WaWuA5sIhwdqWBJm8H2tnESLTkN4hrrt1ISGGB7ZA0IKtC0KCAcg1LQp4HIjg0xGELADrMQUkmEt5u4jJfJwzPyZBosfpM8Dcb61oMfOw9I5FuRiWEEh34nQ/qN52Dh3O7lvm1O9oVGr46mOQ4oh/i7kinChIJCN5PQ";
function create7z() {
  const out = new Uint8Array(32);
  out.set(bytes([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0x00, 0x04]), 0);
  return out;
}
function create7zPlain() { return fromBase64(SEVEN_PLAIN_B64); }
function create7zUnencoded() { return fromBase64(SEVEN_UNENCODED_B64); }
function create7zEncryptedHeader() { return fromBase64(SEVEN_ENCRYPTED_HEADER_B64); }
function create7zEncryptedData() { return fromBase64(SEVEN_ENCRYPTED_DATA_B64); }
function createXzTar() { return fromBase64(XZ_TAR_B64); }
function createXzFile() { return fromBase64(XZ_FILE_B64); }
function createZstdTar() { return fromBase64(ZST_TAR_B64); }
function createBzip2Tar() { return fromBase64(BZ2_TAR_B64); }
function createLz4() {
  const out = [0x04, 0x22, 0x4d, 0x18, 0x68, 0x70];
  out.push(...le32(12345), 0, 0, 0, 0);
  out.push(0);
  return bytes(out);
}
function pushVint(out, value) {
  let n = value;
  while (n >= 0x80) { out.push((n & 0x7f) | 0x80); n = Math.floor(n / 128); }
  out.push(n);
}
function rar5Block(type, flags, extraSize, dataSize, specific) {
  const body = [];
  pushVint(body, type);
  pushVint(body, flags);
  if (flags & 1) pushVint(body, extraSize);
  if (flags & 2) pushVint(body, dataSize);
  body.push(...specific);
  const out = [0, 0, 0, 0];
  pushVint(out, body.length);
  out.push(...body);
  return out;
}
function createRar5(entries, opts) {
  const options = opts || {};
  const out = [0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00];
  out.push(...rar5Block(1, 0, 0, 0, [0]));
  if (options.encryptedHeaders) out.push(...rar5Block(4, 0, 0, 0, []));
  for (const entry of entries) {
    const extra = entry.encrypted ? [2, 1] : [];
    const fileFlags = (entry.directory ? 1 : 0) | 2;
    const spec = [];
    pushVint(spec, fileFlags);
    pushVint(spec, entry.directory ? 0 : (entry.size || 0));
    pushVint(spec, 0);
    spec.push(...le32(1700000000));
    pushVint(spec, 0);
    pushVint(spec, 0);
    const nameBytes = asciiBytes(entry.name);
    pushVint(spec, nameBytes.length);
    spec.push(...nameBytes);
    spec.push(...extra);
    const dataSize = entry.directory ? 0 : (entry.compressedSize === undefined ? (entry.size || 0) : entry.compressedSize);
    const common = (dataSize > 0 ? 2 : 0) | (extra.length ? 1 : 0);
    out.push(...rar5Block(2, common, extra.length, dataSize, spec));
    for (let i = 0; i < dataSize; i++) out.push(0x41);
  }
  out.push(...rar5Block(5, 0, 0, 0, []));
  return bytes(out);
}
function createRar5Encrypted() {
  return bytes([0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00, 0, 0, 0, 0, 2, 4, 0]);
}
function createRar4(entries, opts) {
  const options = opts || {};
  const out = [0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x00];
  out.push(0, 0, 0x73, 0, 0, 13, 0, 0, 0, 0, 0, 0, 0);
  for (const entry of entries) {
    const name = asciiBytes(entry.name);
    const headSize = 32 + name.length;
    const packSize = entry.directory ? 0 : (entry.compressedSize === undefined ? (entry.size || 0) : entry.compressedSize);
    const unpSize = entry.directory ? 0 : (entry.size || 0);
    const block = [0, 0, 0x74];
    const flags = (options.encrypted ? 0x0004 : 0);
    block.push(flags & 0xff, (flags >> 8) & 0xff, headSize & 0xff, (headSize >> 8) & 0xff);
    block.push(...le32(packSize), ...le32(unpSize), 0);
    block.push(0, 0, 0, 0);
    block.push(...le32(0x5c3e0000));
    block.push(20, 0, name.length & 0xff, (name.length >> 8) & 0xff);
    block.push(0, 0, 0, 0);
    block.push(...name);
    out.push(...block);
    for (let i = 0; i < packSize; i++) out.push(0x42);
  }
  out.push(0, 0, 0x7d, 0, 0, 7, 0);
  return bytes(out);
}
function cpioNewcHeader(mode, fileSize, nameSize) {
  const fields = [1, mode, 0, 0, 1, 0, fileSize, 0, 0, 0, 0, nameSize, 0];
  return "070701" + fields.map(n => (n >>> 0).toString(16).padStart(8, "0")).join("");
}
function createCpioNewc(entries) {
  const out = [];
  const pad4 = () => { while (out.length % 4) out.push(0); };
  for (const entry of entries) {
    const name = [...asciiBytes(entry.name), 0];
    const data = asciiBytes(entry.body || "");
    out.push(...asciiBytes(cpioNewcHeader(0o100644, data.length, name.length)), ...name); pad4();
    out.push(...data); pad4();
  }
  const trailer = [...asciiBytes("TRAILER!!!"), 0];
  out.push(...asciiBytes(cpioNewcHeader(0, 0, trailer.length)), ...trailer); pad4();
  return bytes(out);
}
function createCab(files, folders) {
  const out = new Uint8Array(40);
  out.set(bytes([0x4d, 0x53, 0x43, 0x46]), 0);
  const dv = new DataView(out.buffer);
  dv.setUint32(8, 40, true);
  dv.setUint32(16, 36, true);
  out[24] = 3; out[25] = 1;
  dv.setUint16(26, folders || 1, true);
  dv.setUint16(28, files || 2, true);
  return out;
}

function blobOf(u8) {
  return new Blob([u8], { type: "application/octet-stream" });
}

module.exports = {
  bytes, asciiBytes, fromBase64, createZip, createTar, createTarEntries, createGzip,
  createGzipTar, createPng, create7z, create7zPlain, create7zUnencoded,
  create7zEncryptedHeader, create7zEncryptedData, createXzTar, createXzFile,
  createZstdTar, createBzip2Tar, createLz4, createRar5, createRar5Encrypted,
  createRar4, createCpioNewc, createCab, blobOf
};
