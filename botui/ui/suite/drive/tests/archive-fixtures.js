"use strict";

/* Deterministic, disposable archive fixtures for #4663 offline tests. */

function le16(n) { return [n & 0xff, (n >> 8) & 0xff]; }
function le32(n) { return [n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, (n >>> 24) & 0xff]; }
function bytes(arr) { return Uint8Array.from(arr); }
function ascii(s) { return Array.from(new TextEncoder().encode(String(s))); }

function createZip(entries) {
  const out = [];
  const central = [];
  for (const entry of entries) {
    const name = ascii(entry.name);
    const body = ascii(entry.body || "");
    const flags = entry.encrypted ? 1 : 0;
    const csize = entry.compressedSize === undefined ? body.length : entry.compressedSize;
    const localOffset = out.length;
    out.push(...[0x50, 0x4b, 0x03, 0x04], ...le16(20), ...le16(flags), ...le16(0));
    out.push(...le16(0), ...le16(0), ...le32(0), ...le32(csize), ...le32(body.length));
    out.push(...le16(name.length), ...le16(0), ...name, ...body);
    central.push(...[0x50, 0x4b, 0x01, 0x02], ...le16(20), ...le16(20), ...le16(flags));
    central.push(...le16(0), ...le16(0), ...le16(0), ...le32(0), ...le32(csize), ...le32(body.length));
    central.push(...le16(name.length), ...le16(0), ...le16(0), ...le16(0), ...le16(0), ...le32(0), ...le32(localOffset));
    central.push(...name);
  }
  const cdOffset = out.length;
  const cdSize = central.length;
  out.push(...central, ...[0x50, 0x4b, 0x05, 0x06], ...le16(0), ...le16(0));
  out.push(...le16(entries.length), ...le16(entries.length), ...le32(cdSize), ...le32(cdOffset), ...le16(0));
  return bytes(out);
}

function tarHeader(name, size, typeflag, mode) {
  const header = new Uint8Array(512);
  header.set(ascii(name).slice(0, 100), 0);
  header.set(ascii(String((mode || 0o644).toString(8).padStart(7, "0")) + "\0"), 100);
  header.set(ascii("0000000\0"), 108);
  header.set(ascii("0000000\0"), 116);
  header.set(ascii(size.toString(8).padStart(11, "0") + "\0"), 124);
  header.set(ascii("00000000000\0"), 136);
  header.set(ascii("        "), 148);
  header[156] = typeof typeflag === "number" ? typeflag : String(typeflag || "0").charCodeAt(0);
  header.set(ascii("ustar\0"), 257);
  header.set(ascii("00"), 263);
  let sum = 0;
  for (let i = 0; i < 512; i += 1) sum += header[i];
  header.set(ascii(sum.toString(8).padStart(6, "0") + "\0 "), 148);
  return header;
}

function createTar(entries) {
  const out = [];
  for (const entry of entries) {
    const body = ascii(entry.body || "");
    out.push(...tarHeader(entry.name, body.length, entry.typeflag, entry.mode));
    out.push(...body);
    const pad = (512 - (body.length % 512)) % 512;
    for (let i = 0; i < pad; i += 1) out.push(0);
  }
  for (let i = 0; i < 1024; i += 1) out.push(0);
  return bytes(out);
}

function createAr(entries) {
  const out = ascii("!<arch>\n");
  for (const entry of entries) {
    const body = ascii(entry.body || "");
    const header = new Array(60).fill(32);
    const name = ascii(entry.name + "/");
    for (let i = 0; i < Math.min(16, name.length); i += 1) header[i] = name[i];
    header.splice(16, 10, ...ascii("1700000000"));
    header.splice(28, 6, ...ascii("000000"));
    header.splice(34, 6, ...ascii("000000"));
    header.splice(40, 8, ...ascii("100644  "));
    const sizeText = ascii(String(body.length).padEnd(10, " "));
    header.splice(48, 10, ...sizeText);
    header.splice(58, 2, ...ascii("`\n"));
    out.push(...header, ...body);
    if (body.length % 2 === 1) out.push(10);
  }
  return bytes(out);
}

function createCpio(entries) {
  const out = [];
  let ino = 1;
  for (const entry of entries) {
    const body = ascii(entry.body || "");
    const namesize = entry.name.length + 1;
    const header = "070701" +
      ino.toString(16).padStart(8, "0") +
      (entry.mode || 0o100644).toString(16).padStart(8, "0") +
      "00000000" + "00000000" + "00000001" + "6553f100" +
      body.length.toString(16).padStart(8, "0") +
      "00000000" + "00000000" + "00000000" + "00000000" +
      namesize.toString(16).padStart(8, "0") + "00000000";
    out.push(...ascii(header), ...ascii(entry.name), 0);
    while (out.length % 4 !== 0) out.push(0);
    out.push(...body);
    while (out.length % 4 !== 0) out.push(0);
    ino += 1;
  }
  const trailer = "TRAILER!!!";
  const header = "070701" + ino.toString(16).padStart(8, "0") + "00000000" + "00000000" + "00000000" +
    "00000001" + "00000000" + "00000000" + "00000000" + "00000000" + "00000000" + "00000000" +
    (trailer.length + 1).toString(16).padStart(8, "0") + "00000000";
  out.push(...ascii(header), ...ascii(trailer), 0);
  while (out.length % 4 !== 0) out.push(0);
  return bytes(out);
}

function validZip() {
  return createZip([
    { name: "docs/", body: "" },
    { name: "docs/readme.txt", body: "hello archive" },
    { name: "pasta/ção.txt", body: "unicode" }
  ]);
}

module.exports = { bytes, ascii, createZip, createTar, createAr, createCpio, validZip };
