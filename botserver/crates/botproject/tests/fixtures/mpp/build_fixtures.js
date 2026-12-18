#!/usr/bin/env node
"use strict";
/* #4267 — deterministic MPP14 fixture builder.
 * The committed .mpp fixtures are real OLE Compound Files laid out in the
 * MPP14 table streams read by alterion-mpp-parser 0.1.1. Regenerate with:
 *   NODE_PATH=<path-to-node_modules-with-cfb> node build_fixtures.js
 */
const fs = require("fs");
const path = require("path");
const CFB = require("cfb");

const OUT = process.argv[2] || __dirname;
const ROOT = "/   114";
const CFB_SIGNATURE = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

function u16(value) { const b = Buffer.alloc(2); b.writeUInt16LE(value & 0xffff, 0); return b; }
function u32(value) { const b = Buffer.alloc(4); b.writeUInt32LE(value >>> 0, 0); return b; }
function i32(value) { const b = Buffer.alloc(4); b.writeInt32LE(value | 0, 0); return b; }

function compObj(application, format) {
  const out = [Buffer.alloc(28)];
  for (const text of [application, format, "MSProject.Project.9"]) {
    const bytes = Buffer.from(text, "ascii");
    out.push(u32(bytes.length + 1), bytes, Buffer.from([0]));
  }
  return Buffer.concat(out);
}
function props(entries) {
  const out = [Buffer.alloc(16)];
  out[0].writeUInt16LE(entries.length, 12);
  for (const [key, value] of entries) {
    out.push(i32(value.length), u32(key), Buffer.alloc(4), value);
    if (value.length % 2 !== 0) out.push(Buffer.from([0]));
  }
  return Buffer.concat(out);
}
function fixedMeta(rows) {
  const out = [Buffer.alloc(16)];
  out[0].writeUInt32LE(rows.length, 8);
  for (const [flag, offset] of rows) out.push(u16(flag), Buffer.alloc(2), u32(offset));
  return Buffer.concat(out);
}
function varData(values) {
  const metaEntries = [];
  const data = [];
  let offset = 0;
  for (const value of values) {
    const encoded = Buffer.from(value.text, "utf16le");
    const terminated = Buffer.concat([encoded, Buffer.alloc(2)]);
    metaEntries.push(u32(0x0b400000 | value.field), u32(value.id), u32(offset));
    const entry = Buffer.concat([u32(terminated.length), terminated]);
    data.push(entry);
    offset += entry.length;
  }
  const meta = Buffer.concat([Buffer.alloc(32), ...metaEntries]);
  return { meta, data: Buffer.concat(data) };
}
function dayNumber(year, month, day) {
  const epoch = Date.UTC(1984, 0, 1);
  return Math.round((Date.UTC(year, month - 1, day) - epoch) / 86400000);
}
function stamp(hour, minute, year, month, day) {
  return Buffer.concat([u16(hour * 600 + minute * 10), u16(dayNumber(year, month, day))]);
}
function taskRow(position, uid, durationMinutes, percent, start, finish, outline) {
  const row = Buffer.alloc(40);
  row.writeUInt32LE(position, 0);
  row.writeUInt32LE(uid, 4);
  i32(durationMinutes * 10).copy(row, 8);
  u16(percent).copy(row, 12);
  start.copy(row, 16);
  finish.copy(row, 20);
  u16(outline).copy(row, 24);
  return row;
}
function mapEntry(offset, field, base) {
  const entry = Buffer.alloc(28);
  u16(offset).copy(entry, 4);
  u32((base || 0x0b400000) | field).copy(entry, 12);
  return entry;
}
function bookingRow(position, uid, taskUid, resourceUid, unitsPercent) {
  const row = Buffer.alloc(24);
  row.writeUInt32LE(position, 0);
  row.writeUInt32LE(uid, 4);
  i32(taskUid).copy(row, 8);
  i32(resourceUid).copy(row, 12);
  i32(unitsPercent).copy(row, 16);
  return row;
}
function dependencyRow(position, uid, predecessor, successor, kind, lagMinutes) {
  const row = Buffer.alloc(20);
  row.writeUInt32LE(position, 0);
  row.writeUInt32LE(uid, 4);
  row.writeUInt32LE(predecessor, 4);
  row.writeUInt32LE(successor, 8);
  u16(kind).copy(row, 12);
  i32(lagMinutes * 10).copy(row, 14);
  return row;
}
function createFile(application, format) {
  const file = CFB.utils.cfb_new();
  CFB.utils.cfb_add(file, "/\u0001CompObj", compObj(application, format));
  return file;
}
function put(file, p, bytes) { CFB.utils.cfb_add(file, p, bytes); }
function addTable(file, name, metaRows, data, values) {
  const base = ROOT + "/" + name;
  put(file, base + "/FixedMeta", fixedMeta(metaRows));
  put(file, base + "/FixedData", data);
  const vars = varData(values || []);
  put(file, base + "/VarMeta", vars.meta);
  put(file, base + "/Var2Data", vars.data);
}
function normalizeFatTail(bytes) {
  // npm cfb pads unused FAT entries with END_OF_CHAIN; CFB requires FREE_SECTOR
  // and the Rust cfb crate rejects any FAT entries beyond the file's sectors.
  if (bytes.length < 512 || bytes.readUInt16LE(0x1c) !== 3) return bytes;
  const sectorSize = 512;
  const numSectors = Math.floor((bytes.length - sectorSize) / sectorSize);
  const numFatSectors = bytes.readUInt32LE(0x2c);
  const fatSectors = [];
  for (let i = 0; i < 109 && fatSectors.length < numFatSectors; i++) {
    const sector = bytes.readUInt32LE(0x4c + i * 4);
    if (sector === 0xffffffff) break;
    if (sector <= 0xfffffffa) fatSectors.push(sector);
  }
  const entriesPerSector = sectorSize / 4;
  for (let index = 0; index < fatSectors.length; index++) {
    const base = sectorSize * (fatSectors[index] + 1);
    for (let j = 0; j < entriesPerSector; j++) {
      if (index * entriesPerSector + j >= numSectors) {
        bytes.writeUInt32LE(0xffffffff, base + j * 4);
      }
    }
  }
  return bytes;
}
function write(name, file) {
  const bytes = normalizeFatTail(CFB.write(file, { type: "buffer" }));
  fs.writeFileSync(path.join(OUT, name), bytes);
  return { name, bytes: bytes.length };
}

function buildMpp14() {
  const file = createFile("Microsoft.Project 16.0", "MSProject.MPP14");
  put(file, "/Props114", props([]));

  const taskMap = Buffer.concat([
    mapEntry(8, 29),
    mapEntry(12, 32),
    mapEntry(16, 35),
    mapEntry(20, 36),
    mapEntry(24, 249),
  ]);
  const resourceMap = Buffer.concat([mapEntry(65535, 739, 0x0c400000)]);
  const bookingMap = Buffer.concat([
    mapEntry(8, 1, 0x0f400000),
    mapEntry(12, 2, 0x0f400000),
    mapEntry(16, 7, 0x0f400000),
  ]);
  put(file, ROOT + "/Props", props([
    [131092, taskMap],
    [131093, resourceMap],
    [131095, bookingMap],
  ]));

  const tasks = [
    taskRow(1, 1, 480, 0, stamp(9, 0, 2026, 1, 5), stamp(17, 0, 2026, 1, 5), 1),
    taskRow(2, 2, 480, 50, stamp(9, 0, 2026, 1, 6), stamp(17, 0, 2026, 1, 6), 2),
    taskRow(3, 3, 960, 25, stamp(9, 0, 2026, 1, 7), stamp(17, 0, 2026, 1, 8), 2),
    taskRow(4, 4, 0, 100, stamp(17, 0, 2026, 1, 8), stamp(17, 0, 2026, 1, 8), 3),
  ];
  addTable(file, "TBkndTask", tasks.map((row, index) => [0, index * row.length]), Buffer.concat(tasks), [
    { id: 1, field: 6, text: "Design" },
    { id: 2, field: 6, text: "Build" },
    { id: 3, field: 6, text: "Inspect" },
    { id: 3, field: 15, text: "Inspect the installation" },
    { id: 4, field: 6, text: "Ship" },
  ]);

  const deps = [
    dependencyRow(1, 1, 1, 2, 1, 0),
    dependencyRow(2, 2, 2, 3, 3, -480),
    dependencyRow(3, 3, 3, 4, 1, 0),
  ];
  addTable(file, "TBkndCons", deps.map((row, index) => [0, index * row.length]), Buffer.concat(deps));

  const resources = [Buffer.alloc(16), Buffer.alloc(16)];
  resources[0].writeUInt32LE(1, 0); resources[0].writeUInt32LE(10, 4);
  resources[1].writeUInt32LE(2, 0); resources[1].writeUInt32LE(11, 4);
  addTable(file, "TBkndRsc", [[0, 0], [0, 16]], Buffer.concat(resources), [
    { id: 10, field: 739, text: "Alice" },
    { id: 11, field: 739, text: "Bob" },
  ]);

  const bookings = [
    bookingRow(1, 1, 2, 10, 50),
    bookingRow(2, 2, 3, 10, 100),
    bookingRow(3, 3, 2, 11, 50),
  ];
  addTable(file, "TBkndAssn", bookings.map((row, index) => [0, index * row.length]), Buffer.concat(bookings));
  return write("mpp14-nested.mpp", file);
}
function buildLegacy() {
  const file = createFile("Microsoft Office Project 2007", "MSProject.MPP12");
  return write("legacy-mpp12.mpp", file);
}
function buildProtected() {
  const file = createFile("Microsoft.Project 16.0", "MSProject.MPP14");
  put(file, "/Props114", props([
    [893386752, Buffer.from([1])],
    [893386756, Buffer.from([0xab, 0xcd, 0xef, 0x01])],
  ]));
  put(file, ROOT + "/Props", props([]));
  addTable(file, "TBkndTask", [[0, 0]], Buffer.concat([Buffer.alloc(16)]), [
    { id: 1, field: 6, text: "Secret" },
  ]);
  return write("protected-mpp14.mpp", file);
}
function buildMalformed() {
  const file = createFile("Microsoft.Project 16.0", "MSProject.MPP14");
  return write("malformed-mpp14.mpp", file);
}

const built = [buildMpp14(), buildLegacy(), buildProtected(), buildMalformed()];
const mpp14 = fs.readFileSync(path.join(OUT, "mpp14-nested.mpp"));
fs.writeFileSync(path.join(OUT, "truncated-mpp14.mpp"), mpp14.subarray(0, 128));
fs.writeFileSync(path.join(OUT, "not-compound.mpp"), Buffer.from("This is a renamed text file, not a Microsoft Project plan.\n", "utf8"));
fs.writeFileSync(path.join(OUT, "renamed-xml-mpp.mpp"), Buffer.from("<?xml version=\"1.0\"?><Project xmlns=\"http://schemas.microsoft.com/project\"><Name>Renamed</Name></Project>\n", "utf8"));
for (const name of fs.readdirSync(OUT).filter(n => n.endsWith(".mpp")).sort()) {
  const bytes = fs.readFileSync(path.join(OUT, name));
  const isCfb = bytes.length >= 8 && Buffer.compare(bytes.subarray(0, 8), Buffer.from(CFB_SIGNATURE)) === 0;
  console.log((isCfb ? "CFB" : "RAW") + " " + name + " " + bytes.length + " bytes");
}
