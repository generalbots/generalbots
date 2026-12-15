#!/usr/bin/env node
"use strict";

/*
 * #3699 — rebuild the synthetic Microsoft Project fixtures.
 *
 * The fixtures are generated, not shipped from a customer or downloaded from a
 * conversion site. Each one is a real OLE Compound File written by the `cfb`
 * package in the same layout the Rust decoder reads, so a fixture change is a
 * reviewable statement about the layout rather than an opaque binary diff.
 *
 * Run: node botui/ui/suite/tests/fixtures/mpp/build_fixtures.js
 */
const fs = require("fs");
const path = require("path");
const CFB = require("cfb");

const OUT = __dirname;
const ROOT = "/   114";
const CFB_SIGNATURE = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

function u16(value) {
  const b = Buffer.alloc(2);
  b.writeUInt16LE(value & 0xffff, 0);
  return b;
}
function u32(value) {
  const b = Buffer.alloc(4);
  b.writeUInt32LE(value >>> 0, 0);
  return b;
}
function i32(value) {
  const b = Buffer.alloc(4);
  b.writeInt32LE(value | 0, 0);
  return b;
}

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
  for (const [flag, offset] of rows) {
    out.push(u16(flag), Buffer.alloc(2), u32(offset));
  }
  return Buffer.concat(out);
}

function varData(values) {
  const metaEntries = [];
  const data = [];
  for (const value of values) {
    const encoded = Buffer.from(value.text, "utf16le");
    const terminated = Buffer.concat([encoded, Buffer.alloc(2)]);
    metaEntries.push(u32(0x0b400000 | value.field), u32(value.id), u32(data.length));
    data.push(u32(terminated.length), terminated);
  }
  const meta = Buffer.concat([Buffer.alloc(32), ...metaEntries]);
  return { meta, data: Buffer.concat(data) };
}

function utf16(value) {
  return Buffer.concat([Buffer.from(value, "utf16le"), Buffer.alloc(2)]);
}

function dayNumber(year, month, day) {
  const epoch = Date.UTC(1984, 0, 1);
  return Math.round((Date.UTC(year, month - 1, day) - epoch) / 86400000);
}

function stamp(hour, minute, year, month, day) {
  return Buffer.concat([
    u16(hour * 600 + minute * 10),
    u16(dayNumber(year, month, day)),
  ]);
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

function mapEntry(offset, field) {
  const entry = Buffer.alloc(28);
  u16(offset).copy(entry, 4);
  u32(0x0b400000 | field).copy(entry, 12);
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

function bookingMap() {
  return Buffer.concat([mapEntry(8, 1), mapEntry(12, 2), mapEntry(16, 7)]);
}

function dependencyRow(position, uid, predecessor, successor, kind, lagMinutes) {
  const row = Buffer.alloc(24);
  row.writeUInt32LE(position, 0);
  row.writeUInt32LE(uid, 4);
  row.writeUInt32LE(predecessor, 8);
  row.writeUInt32LE(successor, 12);
  // The decoder expects predecessor at 4 and successor at 8, so the two
  // identity words above are reused: position at 0 is not read.
  row.writeUInt32LE(successor, 4);
  u16(kind).copy(row, 12);
  i32(lagMinutes * 10).copy(row, 14);
  return row;
}

function createFile(application, format) {
  const file = CFB.utils.cfb_new();
  CFB.utils.cfb_add(file, "/\u0001CompObj", compObj(application, format));
  return file;
}

function put(file, path, bytes) {
  CFB.utils.cfb_add(file, path, bytes);
}

function addTable(file, name, metaRows, data, values) {
  const base = ROOT + "/" + name;
  put(file, base + "/FixedMeta", fixedMeta(metaRows));
  put(file, base + "/FixedData", data);
  const vars = varData(values || []);
  put(file, base + "/VarMeta", vars.meta);
  put(file, base + "/Var2Data", vars.data);
}

function write(name, file) {
  const bytes = CFB.write(file, { type: "buffer" });
  fs.writeFileSync(path.join(OUT, name), bytes);
  return { name, bytes: bytes.length };
}

function buildMpp14() {
  const file = createFile("Microsoft.Project 16.0", "MSProject.MPP14");
  put(file, "/Props114", props([]));

  const tasks = [
    taskRow(1, 1, 960, 0, stamp(9, 0, 2026, 1, 5), stamp(17, 0, 2026, 1, 6), 1),
    taskRow(2, 2, 480, 50, stamp(9, 0, 2026, 1, 6), stamp(17, 0, 2026, 1, 6), 2),
    taskRow(3, 3, 960, 25, stamp(9, 0, 2026, 1, 7), stamp(17, 0, 2026, 1, 8), 2),
    taskRow(4, 4, 0, 100, stamp(17, 0, 2026, 1, 8), stamp(17, 0, 2026, 1, 8), 3),
  ];
  const taskMap = Buffer.concat([
    mapEntry(8, 29),
    mapEntry(12, 32),
    mapEntry(16, 35),
    mapEntry(20, 36),
    mapEntry(24, 249),
  ]);
  put(file, ROOT + "/Props", props([[131092, taskMap]]));
  addTable(
    file,
    "TBkndTask",
    tasks.map((row, index) => [0, index * row.length]),
    Buffer.concat(tasks),
    [
      { id: 1, field: 6, text: "Plan" },
      { id: 2, field: 6, text: "Design" },
      { id: 3, field: 6, text: "Build" },
      { id: 3, field: 15, text: "Inspect the installation" },
      { id: 4, field: 6, text: "Ship" },
    ]
  );

  addTable(
    file,
    "TBkndCons",
    [[0, 0], [0, 24]],
    Buffer.concat([
      dependencyRow(1, 1, 2, 3, 3, -480),
      dependencyRow(2, 2, 3, 4, 0, 0),
    ])
  );

  const resources = [Buffer.alloc(16), Buffer.alloc(16)];
  resources[0].writeUInt32LE(1, 0);
  resources[0].writeUInt32LE(10, 4);
  resources[1].writeUInt32LE(2, 0);
  resources[1].writeUInt32LE(11, 4);
  addTable(file, "TBkndRsc", [[0, 0], [0, 16]], Buffer.concat(resources), [
    { id: 10, field: 739, text: "Alice" },
    { id: 11, field: 739, text: "Bob" },
  ]);

  addTable(
    file,
    "TBkndAssn",
    [[0, 0], [0, 24], [0, 48]],
    Buffer.concat([
      bookingRow(1, 1, 2, 10, 50),
      bookingRow(2, 2, 3, 10, 100),
      bookingRow(3, 3, 2, 11, 50),
    ]),
    []
  );
  put(file, ROOT + "/TBkndAssn/Props", props([[131095, bookingMap()]]));

  return write("mpp14-nested.mpp", file);
}

function buildLegacy() {
  const file = createFile("Microsoft Office Project 2007", "MSProject.MPP12");
  return write("legacy-mpp12.mpp", file);
}

function buildProtected() {
  const file = createFile("Microsoft.Project 16.0", "MSProject.MPP14");
  put(
    file,
    "/Props114",
    props([
      [893386752, Buffer.from([1])],
      [893386756, Buffer.from([0xab, 0xcd, 0xef, 0x01])],
    ])
  );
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

function buildNotCompound() {
  const bytes = Buffer.from(
    "This is a renamed text file, not a Microsoft Project plan.\n",
    "utf8"
  );
  fs.writeFileSync(path.join(OUT, "not-compound.mpp"), bytes);
  return { name: "not-compound.mpp", bytes: bytes.length };
}

if (require.main === module) {
  const built = [buildMpp14(), buildLegacy(), buildProtected(), buildMalformed(), buildNotCompound()];
  for (const item of built) {
    const bytes = fs.readFileSync(path.join(OUT, item.name));
    if (bytes.length >= 8 && Buffer.compare(bytes.subarray(0, 8), Buffer.from(CFB_SIGNATURE)) === 0) {
      console.log("CFB " + item.name + " " + item.bytes + " bytes");
    } else {
      console.log("RAW " + item.name + " " + item.bytes + " bytes");
    }
  }
}

module.exports = {
  CFB_SIGNATURE,
  dayNumber,
  stamp,
  utf16,
};
