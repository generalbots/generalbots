"use strict";

/* #4661 — Drive metadata card coverage for 7z/RAR, WOFF2, ISO, localization
   and the preview dialog aria-label (offline, deterministic fixtures). */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { loadArchiveHarness } = require(path.join(
  __dirname, "..", "..", "botui", "ui", "suite", "drive", "tests", "drive_archive_harness"
));

const ROOT = path.join(__dirname, "..", "..");
let passed = 0;
const tests = [];
function test(name, fn) { tests.push([name, fn]); }
function eq(actual, expected, message) { assert.deepStrictEqual(actual, expected, message); }
function ok(condition, message) { assert.ok(condition, message || "assertion failed"); }

function b64(text) { return Buffer.from(text, "base64"); }

const RAR5 = b64(
  "UmFyIRoHAQAAAAAAAwEAAAAAAAAWAgIIAgwAAPFTZQAACWhlbGxvLnR4dEFBQUFBQUFBAAAAABICAAMAAADxU2UAAAZmb2xkZXIAAAAAIQIDAgoCFAAA8VNlAAARZm9sZGVyL3NlY3JldC50eHQCAUFBQUFBQUFBQUEAAAAAAgUA"
);
const RAR4 = b64(
  "UmFyIRoHAAAAcwAADQAAAAAAAAAAAHQAACcAAwAAAAQAAAAAAAAAAAAAPlwUAAcAAAAAAG9sZC50eHRCQkIAAH0AAAcA"
);
const SEVEN_Z = b64(
  "N3q8ryccAARJlMY/ogAAAAAAAAAiAAAAAAAAANmhUoMBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgAAAIEzB64P0B3SfJ8/R0EtHqDWMwgy78yajCn05iX2IfX/J79cHFQlg/M9xCgDyytgCaWoimV8j2OMoiE2aUo/6MgM02KQEecwQNqO2Gwk3/P1mBxZVpuwh1KDj9yTXbaReNqcTE0A/t8OBL88NmXsdWcXeqkQCBCOcCfb0PCAAAAXBiEBCYCBAAcLAQABIwMBAQVdABAAAAyAqgoB0CyRyAAA"
);

function makeIso() {
  const bytes = new Uint8Array(33400);
  bytes.set([0x43, 0x44, 0x30, 0x30, 0x31], 32769); // CD001
  bytes.set(Buffer.from("TESTSYS"), 32776);
  bytes.set(Buffer.from("TESTVOL"), 32808);
  bytes.set(Buffer.from("VOLSET"), 32958);
  bytes.set(Buffer.from("PUBLISH"), 33086);
  bytes.set(Buffer.from("PREPARER"), 33214);
  bytes.set(Buffer.from("APP"), 33342);
  const u32 = (offset, value) => {
    bytes[offset] = value & 0xff;
    bytes[offset + 1] = (value >> 8) & 0xff;
    bytes[offset + 2] = (value >> 16) & 0xff;
    bytes[offset + 3] = (value >> 24) & 0xff;
  };
  const u16 = (offset, value) => {
    bytes[offset] = value & 0xff;
    bytes[offset + 1] = (value >> 8) & 0xff;
  };
  u32(32848, 123); // volume space size in blocks
  u16(32888, 1);   // volume set size
  u16(32892, 2);   // volume sequence number
  u32(32896, 2048); // logical block size
  return bytes;
}

test("7z and RAR metadata include container, version, encryption and entry facts", () => {
  const h = loadArchiveHarness();
  const R = h.window.DriveFormatRegistry;
  for (const [name, bytes, container, version] of [
    ["bundle.7z", SEVEN_Z, "7z", "0.4"],
    ["bundle.rar", RAR5, "RAR 5", "5"],
    ["old.rar", RAR4, "RAR 4", "4"]
  ]) {
    const meta = R.extractMetadata(bytes, name);
    ok(meta.facts && meta.facts.archive, name + " archive facts");
    eq(meta.facts.archive.container, container, name + " container");
    eq(meta.facts.archive.version, version, name + " version");
    eq(typeof meta.facts.archive.encrypted, "boolean", name + " encrypted boolean");
    ok(meta.facts.archive.entryCount >= 1, name + " entry count");
    ok(meta.facts.archive.entries.length >= 1, name + " entries");
    ok(meta.facts.archive.entries[0].name.length > 0, name + " entry name");
    const facts = R.keyFacts(meta);
    const byKey = Object.fromEntries(facts.map(fact => [fact.key, fact.value]));
    eq(byKey.container, container, name + " key fact container");
    eq(byKey.formatVersion, version, name + " key fact version");
    ok(byKey.entryCount === String(meta.facts.archive.entryCount), name + " key fact entryCount");
    ok(byKey.encrypted === "true" || byKey.encrypted === "false", name + " key fact encrypted");
  }
  const rarMeta = R.extractMetadata(RAR5, "bundle.rar");
  eq(rarMeta.status_code, "metadata-encrypted");
  const sevenMeta = R.extractMetadata(SEVEN_Z, "bundle.7z");
  eq(sevenMeta.status_code, "metadata-ok");
  eq(sevenMeta.facts.archive.encrypted, false);
});

test("WOFF2 and WOFF cards expose formatVersion and tables (including short headers)", () => {
  const h = loadArchiveHarness();
  const R = h.window.DriveFormatRegistry;

  const woff2 = new Uint8Array(48);
  woff2.set([0x77, 0x4F, 0x46, 0x32], 0); // wOF2
  woff2.set([0x00, 0x01, 0x00, 0x00], 4); // flavor
  woff2[13] = 12; // numTables at offset 12
  woff2[25] = 1;  // majorVersion at 24
  woff2[27] = 0;  // minorVersion at 26
  let meta = R.extractMetadata(woff2, "font.woff2");
  eq(meta.status_code, "metadata-ok");
  eq(meta.facts.font.formatVersion, "WOFF2 1.0");
  eq(meta.facts.font.tables, 12);
  let facts = Object.fromEntries(R.keyFacts(meta).map(f => [f.key, f.value]));
  eq(facts.formatVersion, "WOFF2 1.0");
  eq(facts.tables, "12");

  const shortWoff2 = new Uint8Array(14);
  shortWoff2.set([0x77, 0x4F, 0x46, 0x32], 0);
  shortWoff2[13] = 7;
  meta = R.extractMetadata(shortWoff2, "short.woff2");
  eq(meta.facts.font.formatVersion, "WOFF2");
  eq(meta.facts.font.tables, 7);

  const woff = new Uint8Array(44);
  woff.set([0x77, 0x4F, 0x46, 0x46], 0); // wOFF
  woff[13] = 9;
  woff[21] = 2; // majorVersion at 20
  woff[23] = 1; // minorVersion at 22
  meta = R.extractMetadata(woff, "font.woff");
  eq(meta.facts.font.formatVersion, "WOFF 2.1");
  eq(meta.facts.font.tables, 9);
});

test("ISO metadata exposes volume facts and key facts", () => {
  const h = loadArchiveHarness();
  const R = h.window.DriveFormatRegistry;
  const iso = makeIso();
  const meta = R.extractMetadata(iso, "disk.iso");
  eq(meta.status_code, "metadata-ok");
  const archive = meta.facts.archive;
  eq(archive.container, "ISO 9660");
  eq(archive.formatVersion, "ISO 9660");
  eq(archive.volumeId, "TESTVOL");
  eq(archive.systemId, "TESTSYS");
  eq(archive.volumeSetId, "VOLSET");
  eq(archive.publisher, "PUBLISH");
  eq(archive.preparer, "PREPARER");
  eq(archive.application, "APP");
  eq(archive.blockCount, 123);
  eq(archive.blockSize, 2048);
  eq(archive.volumeSetSize, 1);
  eq(archive.volumeSequence, 2);
  const facts = Object.fromEntries(R.keyFacts(meta).map(f => [f.key, f.value]));
  eq(facts.container, "ISO 9660");
  eq(facts.formatVersion, "ISO 9660");
  eq(facts.volumeId, "TESTVOL");
  eq(facts.systemId, "TESTSYS");
  eq(facts.volumeSetId, "VOLSET");
  eq(facts.publisher, "PUBLISH");
  eq(facts.blockCount, "123");
  eq(facts.blockSize, "2.0 KB");
  eq(facts.volumeSetSize, "1");
  eq(facts.volumeSequence, "2");
});

test("metadata card localizes enum values and dialog aria-label keeps its space", async () => {
  const pt = {
    "drive-format-category-archive": "Arquivo",
    "drive-format-category-disk-image": "Imagem de disco",
    "drive-format-method-magic": "Bytes mágicos",
    "drive-format-confidence-high": "Alta",
    "drive-format-value-yes": "Sim",
    "drive-format-value-no": "Não",
    "drive-format-preview-of": "Pré-visualização de { $name }",
    "drive-format-fact-container": "Contêiner",
    "drive-format-fact-format-version": "Versão do formato",
    "drive-format-fact-encrypted": "Criptografado",
    "drive-format-fact-entry-count": "Entradas"
  };
  const h = loadArchiveHarness({
    gbT: (key, fallback) => Object.prototype.hasOwnProperty.call(pt, key) ? pt[key] : (fallback || key)
  });
  await h.showPreviewModal("bundle.rar", "rar", new Blob([RAR5]), "bundle.rar", null, "main.gbai");
  const modal = h.document.getElementById("preview-modal");
  ok(modal, "preview modal opened");
  eq(modal.getAttribute("aria-label"), "Pré-visualização de bundle.rar");
  const rows = h.all(modal, node => node.getAttribute("data-fact-key"));
  const values = {};
  for (const row of rows) {
    const key = row.getAttribute("data-fact-key");
    const value = h.all(row, node => node.tagName === "DD")[0];
    if (value) values[key] = value.textContent;
  }
  eq(values.category, "Arquivo");
  eq(values.detection, "Bytes mágicos / Alta");
  eq(values.confidence, "Alta");
  eq(values.container, "RAR 5");
  eq(values.formatVersion, "5");
  eq(values.encrypted, "Sim");
  eq(values.entryCount, "3");
  ok(values.container !== "rar" && values.detection !== "magic / high" &&
    values.confidence !== "high", "no untranslated enum values");
  h.closeModal();

  // A catalogue entry that dropped the space before a trailing placeholder
  // must still produce readable "Preview of <file>" text.
  const badSpace = loadArchiveHarness({
    gbT: (key, fallback) => key === "drive-format-preview-of" ? "Preview of{ $name }" : (fallback || key)
  });
  await badSpace.showPreviewModal("plain.7z", "7z", new Blob([SEVEN_Z]), "plain.7z", null, "main.gbai");
  eq(badSpace.document.getElementById("preview-modal").getAttribute("aria-label"),
    "Preview of plain.7z");
  badSpace.closeModal();
});

test("all locales ship enum labels and the new archive/disk fact labels", () => {
  const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
  const keys = [
    "drive-format-category-archive",
    "drive-format-method-magic",
    "drive-format-confidence-high",
    "drive-format-preview-of",
    "drive-format-fact-container",
    "drive-format-fact-volume-id",
    "drive-format-fact-system-id",
    "drive-format-fact-volume-set-id",
    "drive-format-fact-publisher",
    "drive-format-fact-preparer",
    "drive-format-fact-application",
    "drive-format-fact-block-count",
    "drive-format-fact-block-size",
    "drive-format-fact-volume-set-size",
    "drive-format-fact-volume-sequence"
  ];
  for (const locale of locales) {
    const file = path.join(ROOT, "botlib", "locales", locale, "ui-drive.ftl");
    ok(fs.existsSync(file), "missing locale file " + locale);
    const source = fs.readFileSync(file, "utf8");
    for (const key of keys) {
      ok(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(source), locale + " missing " + key);
    }
  }
});

(async () => {
  for (const [name, fn] of tests) {
    try {
      await fn();
      passed += 1;
      console.log("[PASS] " + name);
    } catch (error) {
      console.error("[FAIL] " + name + " :: " + (error && error.stack ? error.stack : error));
      process.exitCode = 1;
    }
  }
  console.log(passed + "/" + tests.length + " passed");
})();
