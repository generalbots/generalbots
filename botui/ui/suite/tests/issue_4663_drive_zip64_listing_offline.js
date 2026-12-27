#!/usr/bin/env node
"use strict";
/* #4663 — ZIP64 metadata listing must resolve central-directory and entry sizes. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const formatData = JSON.parse(read("botui/ui/suite/drive/format_registry.v1.json"));
const sandbox = { window: { GB_DRIVE_FORMAT_REGISTRY_V1: formatData }, Uint8Array, ArrayBuffer, Number, Math, String, Object };
vm.runInNewContext(read("botui/ui/suite/drive/modules/08_format_registry.js"), sandbox);
vm.runInNewContext(read("botui/ui/suite/drive/modules/08_format_registry_archive.js"), sandbox);

function u16(value) { const b = Buffer.alloc(2); b.writeUInt16LE(value); return b; }
function u32(value) { const b = Buffer.alloc(4); b.writeUInt32LE(value); return b; }
function u64(value) { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(value)); return b; }
const name = Buffer.from("note.txt");
const local = Buffer.alloc(30);
local.writeUInt32LE(0x04034b50, 0);
local.writeUInt16LE(name.length, 26);
const localHeader = Buffer.concat([local, name]);

const zip64Extra = Buffer.concat([u16(1), u16(16), u64(7), u64(5)]);
const central = Buffer.alloc(46);
central.writeUInt32LE(0x02014b50, 0);
central.writeUInt32LE(0xffffffff, 20);
central.writeUInt32LE(0xffffffff, 24);
central.writeUInt16LE(name.length, 28);
central.writeUInt16LE(zip64Extra.length, 30);
const centralEntry = Buffer.concat([central, name, zip64Extra]);

const zip64Record = Buffer.alloc(56);
zip64Record.writeUInt32LE(0x06064b50, 0);
zip64Record.writeBigUInt64LE(44n, 4);
zip64Record.writeUInt32LE(0, 16);
zip64Record.writeUInt32LE(0, 20);
zip64Record.writeBigUInt64LE(1n, 24);
zip64Record.writeBigUInt64LE(1n, 32);
zip64Record.writeBigUInt64LE(BigInt(centralEntry.length), 40);
zip64Record.writeBigUInt64LE(BigInt(localHeader.length), 48);

const locator = Buffer.alloc(20);
locator.writeUInt32LE(0x07064b50, 0);
locator.writeBigUInt64LE(BigInt(localHeader.length + centralEntry.length), 8);
locator.writeUInt32LE(1, 16);
const eocd = Buffer.alloc(22);
eocd.writeUInt32LE(0x06054b50, 0);
eocd.writeUInt16LE(0xffff, 8);
eocd.writeUInt16LE(0xffff, 10);
eocd.writeUInt32LE(0xffffffff, 12);
eocd.writeUInt32LE(0xffffffff, 16);
const archiveBytes = new Uint8Array(Buffer.concat([localHeader, centralEntry, zip64Record, locator, eocd]));

const parsed = sandbox.window.GBDriveFormatEngine.parseZipEntries(archiveBytes);
assert.strictEqual(parsed.zip64, true);
assert.strictEqual(parsed.corrupt, false);
assert.strictEqual(parsed.truncated, false);
assert.strictEqual(parsed.entryCount, 1);
assert.strictEqual(parsed.entries[0].name, "note.txt");
assert.strictEqual(parsed.entries[0].size, 7);
assert.strictEqual(parsed.entries[0].compressedSize, 5);
console.log("issue 4663 ZIP64 listing metadata: PASS");
