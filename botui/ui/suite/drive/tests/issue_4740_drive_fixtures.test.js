"use strict";

/* #4740 — sample Drive objects stay deterministic and synthetic in memory. */

const assert = require("node:assert/strict");
const { FIXTURE_PREFIX, createDriveFixtures } = require("./issue_4740_drive_fixtures");

const first = createDriveFixtures();
const second = createDriveFixtures();
assert.equal(first.scope, "synthetic-only");
assert.equal(first.prefix, FIXTURE_PREFIX);
assert.deepEqual(first.files, second.files, "rebuilding gives identical fixture records and bytes");
assert.ok(Object.isFrozen(first) && Object.isFrozen(first.files), "manifest collections are immutable");
assert.ok(first.files.every(file => file.path.startsWith(FIXTURE_PREFIX)), "all paths stay in the synthetic namespace");
assert.equal(new Set(first.files.map(file => file.id)).size, first.files.length, "object ids are unique");

const byId = id => first.files.find(file => file.id === "GB-DRIVE-UAT-4740-" + id);
assert.equal(byId("FOLDER-ROOT").state.kind, "folder");
assert.equal(byId("FOLDER-ORGANIZED").state.kind, "folder");
assert.equal(byId("FOLDER-SHARED").state.kind, "folder");
assert.match(new TextDecoder().decode(byId("PDF").bytes), /^%PDF-1\.4/);
assert.match(new TextDecoder().decode(byId("CSV").bytes), /^item,quantity,status\n/);
assert.deepEqual(Array.from(byId("PNG").bytes.slice(0, 8)), [137, 80, 78, 71, 13, 10, 26, 10]);
assert.equal(byId("PDF").state.starred, true);
assert.equal(byId("SHARED").state.sharedLinkId, first.sharedLink.id);
assert.equal(first.sharedLink.synthetic, true);
assert.equal(first.sharedLink.permission, "read");
assert.equal(byId("TRASHED").state.trashed, true);
assert.equal(byId("TRASHED").state.originalPath, FIXTURE_PREFIX + "Sample Retired.csv");
assert.equal(first.files.length, 8, "fixture includes three folders and five file objects");


const pdf = new TextDecoder().decode(byId("PDF").bytes);
assert.match(pdf, /\/Count 1\b/);
const offset = Number(pdf.match(/startxref\n(\d+)/)[1]);
assert.equal(pdf.slice(offset, offset + 4), "xref");
const png = Buffer.from(byId("PNG").bytes);
for (let start = 8; start < png.length;) {
  const end = start + 8 + png.readUInt32BE(start);
  assert.equal(require("node:zlib").crc32(png.subarray(start + 4, end)), png.readUInt32BE(end));
  start = end + 4;
}
console.log("issue 4740 synthetic Drive object fixtures: PASS");
