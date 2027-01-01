"use strict";

/* #4661 — Drive format registry, sniffing, metadata and preview-card tests. */
const fs = require("fs");
const path = require("path");
const assert = require("assert");
const fx = require("./lib/drive_format_fixtures");
const { loadPreviewHarness } = require("./lib/drive_preview_harness");
const ROOT = path.join(__dirname, "..", "..");
const SUITE = path.join(ROOT, "botui", "ui", "suite", "drive");
const REGISTRY_JSON = path.join(SUITE, "format_registry.v1.json");
const registryModuleNames = [
  "08_format_registry.js", "08_format_registry_archive.js",
  "08_format_registry_lzma.js", "08_format_registry_7z_streams.js",
  "08_format_registry_7z.js", "08_format_registry_gzip.js",
  "08_format_registry_rar.js", "08_format_registry_archive_more.js",
  "08_format_registry_sniff.js", "08_format_registry_extract.js",
  "08_format_registry_facts.js", "08_format_registry_metadata.js"
];
function loadRegistry() {
  const source = [fs.readFileSync(path.join(SUITE, "modules", "08_format_registry_data.js"), "utf8")]
    .concat(registryModuleNames.map(name => fs.readFileSync(path.join(SUITE, "modules", name), "utf8")))
    .join("\n");
  const sandbox = { window: {}, TextDecoder: globalThis.TextDecoder, crypto: globalThis.crypto };
  sandbox.window.window = sandbox.window;
  new Function("window", "TextDecoder", "crypto", source)(
    sandbox.window, globalThis.TextDecoder, globalThis.crypto
  );
  return sandbox.window.DriveFormatRegistry;
}
const R = loadRegistry();
let passed = 0;
const tests = [];
function test(name, fn) { tests.push([name, fn]); }
function ok(condition, message) { assert.ok(condition, message || "assertion failed"); }
function eq(actual, expected, message) { assert.deepStrictEqual(actual, expected, message); }
test("registry is versioned, covers >=100 formats and required families", () => {
  eq(R.version, "1.0.0");
  eq(R.schema, "gb.drive.format-registry.v1");
  ok(R.FORMATS.length >= 100, "registry must contain at least 100 formats");
  const json = JSON.parse(fs.readFileSync(REGISTRY_JSON, "utf8"));
  eq(json, R.REGISTRY, "embedded JS registry must match the shared JSON source of truth");
  const required = [
    "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4", "cab",
    "iso", "cpio", "ar", "deb", "rpm", "jar", "war", "doc", "docx", "odt", "rtf", "pdf",
    "txt", "md", "epub", "xls", "xlsx", "ods", "csv", "tsv", "ppt", "pptx", "odp",
    "pages", "numbers", "key", "png", "jpg", "gif", "webp", "bmp", "tiff", "svg", "ico",
    "avif", "heic", "psd", "cr2", "nef", "arw", "dng", "mp3", "wav", "flac", "aac", "ogg",
    "m4a", "opus", "mp4", "m4v", "mov", "webm", "mkv", "avi", "ogv", "wmv", "flv", "ts",
    "m3u", "m3u8", "json", "xml", "yaml", "toml", "ini", "cfg", "conf", "html", "css",
    "js", "ts", "jsx", "py", "rs", "go", "java", "c", "cpp", "cs", "php", "rb", "sh",
    "bat", "ps1", "sql", "sqlite", "log", "env", "ttf", "otf", "woff", "woff2", "exe",
    "dll", "so", "dylib", "msi", "apk", "dmg", "bin", "elf", "eml", "msg", "ics", "vcf",
    "stl", "obj", "glb", "gltf", "fbx", "step", "dwg"
  ];
  for (const id of required) ok(R.formatById(id), "missing required format " + id);
  for (const format of R.FORMATS) {
    ok(format.name && format.category && format.renderer, format.id + " identity incomplete");
    ok(format.extensions.length > 0, format.id + " missing extension");
    ok(format.mime.length > 0, format.id + " missing MIME");
    ok(format.fields.length > 0, format.id + " missing metadata fields");
    ok(format.signatures.length > 0 || !!format.sniff, format.id + " missing magic/sniff rule");
    for (const ext of format.extensions) ok(ext === ext.toLowerCase(), format.id + " extension must be lowercase");
  }
  eq(R.extensionForName("copy.tar.gz").extension, "tar.gz");
  eq(R.extensionForName("copy.tar.gz").format.id, "tgz");
  eq(R.extensionForName("photo.JPG").format.id, "jpg");
  eq(R.extensionForName("source.ts").format.id, "ts");
  eq(R.describeName("notes.zzz").format, null);
});
test("magic sniffing detects spoofing, archives, images and encrypted containers", () => {
  const spoof = R.detectFormat(new TextEncoder().encode("plain text not a zip"), "spoof.zip");
  eq(spoof.formatId, "txt");
  eq(spoof.spoofed, true);
  eq(spoof.mismatch, true);
  eq(spoof.expectedExtension, "zip");
  ok(spoof.warnings.includes("extension-spoofed"));
  const seven = R.detectFormat(fx.create7z(), "bundle.7z");
  eq(seven.formatId, "7z");
  eq(seven.method, "magic");
  eq(seven.spoofed, false);
  eq(R.detectFormat(fx.createPng(640, 480), "photo.png").formatId, "png");
  const rar = R.detectFormat(fx.createRar5Encrypted(), "locked.rar");
  eq(rar.formatId, "rar");
  eq(R.extractMetadata(fx.createRar5Encrypted(), "locked.rar").status_code, "metadata-encrypted");
  eq(R.detectFormat(fx.createGzip("inner.tar", 2048), "B4-UAT-preview.tar.gz").formatId, "tgz");
  const docx = R.detectFormat(fx.createZip([{ name: "word/document.xml", body: "<w:document/>" }]), "report.docx");
  eq(docx.formatId, "docx");
});
test("archive metadata covers ZIP/TAR/GZIP listings, sizes, encryption and truncation", () => {
  const zip = fx.createZip([
    { name: "docs/readme.txt", body: "hello" },
    { name: "secret.txt", body: "hidden", encrypted: true }
  ]);
  const zipMeta = R.extractMetadata(zip, "archive.zip");
  eq(zipMeta.format.id, "zip");
  eq(zipMeta.facts.archive.entryCount, 2);
  eq(zipMeta.facts.archive.totalUncompressed, 11);
  eq(zipMeta.facts.archive.encrypted, true);
  eq(zipMeta.facts.archive.entries[0].name, "docs/readme.txt");
  eq(zipMeta.facts.archive.entries[1].encrypted, true);
  eq(zipMeta.facts.archive.topLevelNames[0], "docs");
  ok(zipMeta.facts.archive.ratio > 0);
  eq(zipMeta.status_code, "metadata-encrypted");
  const tarMeta = R.extractMetadata(fx.createTar("folder/a.txt", "hello"), "bundle.tar");
  eq(tarMeta.format.id, "tar");
  eq(tarMeta.facts.archive.entryCount, 1);
  eq(tarMeta.facts.archive.totalUncompressed, 5);
  eq(tarMeta.facts.archive.entries[0].name, "folder/a.txt");
  eq(tarMeta.status, "ok");
  const gzMeta = R.extractMetadata(fx.createGzip("inner.tar", 12345), "B4-UAT-preview.tar.gz");
  eq(gzMeta.format.id, "tgz");
  eq(gzMeta.facts.archive.originalName, "inner.tar");
  eq(gzMeta.facts.archive.totalUncompressed, 12345);
  ok(gzMeta.facts.archive.ratio > 0);
  eq(gzMeta.facts.archive.entries.length, 0);
  const facts = R.keyFacts(gzMeta);
  ok(facts.length >= 3 && facts.length <= 12, "key facts count");
  const tgzMeta = R.extractMetadata(fx.createGzipTar([
    { name: "hello.txt", body: "hello world\n" },
    { name: "folder/", directory: true },
    { name: "folder/second.txt", body: "second\n" }
  ], "bundle.tar"), "bundle.tar.gz");
  eq(tgzMeta.format.id, "tgz");
  eq(tgzMeta.facts.archive.entryCount, 3);
  ok(tgzMeta.facts.archive.topLevelNames.includes("folder"));
  ok(tgzMeta.facts.archive.topLevelNames.includes("hello.txt"));
  ok(tgzMeta.facts.archive.entries.some(entry => entry.name === "folder/second.txt" && entry.size === 7));
  eq(tgzMeta.status, "ok");
  const truncated = R.extractMetadata(fx.bytes([0x1f, 0x8b, 0x08, 0, 0]), "broken.gz");
  eq(truncated.status_code, "metadata-truncated");
  ok(truncated.warnings.includes("archive-truncated"));
  const seven = R.extractMetadata(fx.create7z(), "bundle.7z");
  eq(seven.format.id, "7z");
  eq(seven.facts.archive.version, "0.4");
  eq(seven.status, "ok");
});
test("7z/RAR/XZ/ZST/LZ4/BZ2/CAB/CPIO archive headers expose accurate metadata", () => {
  for (const [bytes, encoded] of [[fx.create7zPlain(), true], [fx.create7zUnencoded(), false]]) {
    const meta = R.extractMetadata(bytes, "bundle.7z");
    eq(meta.status_code, "metadata-ok");
    eq(meta.format.id, "7z");
    eq(meta.facts.archive.headerEncoded, encoded);
    eq(meta.facts.archive.entryCount, 3);
    eq(meta.facts.archive.totalUncompressed, 29);
    eq(meta.facts.archive.totalCompressed, 33);
    ok(meta.facts.archive.ratio > 0.8 && meta.facts.archive.ratio < 1);
    eq(meta.facts.archive.encrypted, false);
    ok(meta.facts.archive.topLevelNames.includes("folder"));
    ok(meta.facts.archive.topLevelNames.includes("hello.txt"));
    ok(meta.facts.archive.entries.some(entry => entry.name === "folder/second.txt" && entry.size === 17));
  }
  const encHeader = R.extractMetadata(fx.create7zEncryptedHeader(), "locked.7z");
  eq(encHeader.status_code, "metadata-encrypted");
  eq(encHeader.facts.archive.encrypted, true);
  eq(encHeader.facts.archive.warning, "7z-header-encrypted");
  const encData = R.extractMetadata(fx.create7zEncryptedData(), "data-locked.7z");
  eq(encData.status_code, "metadata-encrypted");
  eq(encData.facts.archive.encrypted, true);
  eq(encData.facts.archive.entryCount, 1);
  eq(encData.facts.archive.entries[0].name, "hello.txt");
  const bad7z = R.extractMetadata(fx.asciiBytes("7z\xbc\xaf\x27\x1c\x00\x04"), "truncated.7z");
  eq(bad7z.status_code, "metadata-truncated");
  const spoof7z = R.extractMetadata(fx.asciiBytes("not really a seven zip"), "spoof.7z");
  eq(spoof7z.format.id, "txt");
  eq(spoof7z.detection.spoofed, true);
  const rar5 = R.extractMetadata(fx.createRar5([
    { name: "hello.txt", size: 12, compressedSize: 8 },
    { name: "folder", directory: true },
    { name: "folder/secret.txt", size: 20, compressedSize: 10, encrypted: true }
  ]), "bundle.rar");
  eq(rar5.status_code, "metadata-encrypted");
  eq(rar5.facts.archive.version, "5");
  eq(rar5.facts.archive.entryCount, 3);
  eq(rar5.facts.archive.totalUncompressed, 32);
  eq(rar5.facts.archive.totalCompressed, 18);
  ok(rar5.facts.archive.topLevelNames.includes("folder"));
  ok(rar5.facts.archive.entries.some(entry => entry.name === "folder/secret.txt" && entry.encrypted));
  const rar5Plain = R.extractMetadata(fx.createRar5([{ name: "plain.txt", size: 7, compressedSize: 5 }]), "plain.rar");
  eq(rar5Plain.status_code, "metadata-ok");
  eq(rar5Plain.facts.archive.encrypted, false);
  const rar4 = R.extractMetadata(fx.createRar4([{ name: "old.txt", size: 4, compressedSize: 3 }]), "old.rar");
  eq(rar4.status_code, "metadata-ok");
  eq(rar4.facts.archive.version, "4");
  eq(rar4.facts.archive.entryCount, 1);
  eq(rar4.facts.archive.totalUncompressed, 4);
  eq(R.extractMetadata(fx.createRar5([], { encryptedHeaders: true }), "hidden.rar").status_code, "metadata-encrypted");
  eq(R.extractMetadata(fx.createRar5Encrypted(), "locked.rar").status_code, "metadata-encrypted");
  const xz = R.extractMetadata(fx.createXzFile(), "hello.txt.xz");
  eq(xz.status_code, "metadata-ok");
  eq(xz.facts.archive.totalUncompressed, 12);
  eq(xz.facts.archive.blocks, 1);
  eq(xz.facts.archive.streamCheck, "CRC64");
  eq(xz.facts.archive.encrypted, false);
  ok(xz.facts.archive.ratio > 0);
  const xzTar = R.extractMetadata(fx.createXzTar(), "bundle.tar.xz");
  eq(xzTar.format.id, "txz");
  eq(xzTar.facts.archive.totalUncompressed, 10240);
  eq(R.extractMetadata(fx.bytes([0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00, 0, 0]), "bad.xz").status_code, "metadata-truncated");
  const zst = R.extractMetadata(fx.createZstdTar(), "bundle.tar.zst");
  eq(zst.status_code, "metadata-ok");
  eq(zst.facts.archive.totalUncompressed, 10240);
  eq(zst.facts.archive.blocks, 1);
  eq(zst.facts.archive.streamCheck, "XXH64");
  eq(zst.facts.archive.encrypted, false);
  ok(zst.facts.archive.ratio > 1);
  eq(R.extractMetadata(fx.bytes([0x28, 0xb5, 0x2f, 0xfd, 0]), "bad.zst").status_code, "metadata-truncated");
  const lz4 = R.extractMetadata(fx.createLz4(), "bundle.lz4");
  eq(lz4.status_code, "metadata-ok");
  eq(lz4.facts.archive.totalUncompressed, 12345);
  eq(lz4.facts.archive.blockMaxSize, 4096);
  eq(lz4.facts.archive.encrypted, false);
  ok(lz4.facts.archive.ratio > 0);
  eq(R.extractMetadata(fx.bytes([0x04, 0x22, 0x4d, 0x18]), "bad.lz4").status_code, "metadata-truncated");
  const bz2 = R.extractMetadata(fx.createBzip2Tar(), "bundle.tar.bz2");
  eq(bz2.status_code, "metadata-ok");
  eq(bz2.format.id, "tbz2");
  eq(bz2.facts.archive.compressionLevel, 9);
  eq(bz2.facts.archive.formatVersion, "BZh9");
  eq(bz2.facts.archive.encrypted, false);
  eq(R.extractMetadata(fx.bytes([0x42, 0x5a, 0x68, 0x39]), "bad.bz2").status_code, "metadata-truncated");
  const cpio = R.extractMetadata(fx.createCpioNewc([{ name: "a.txt", body: "hi" }]), "bundle.cpio");
  eq(cpio.status_code, "metadata-ok");
  eq(cpio.facts.archive.entryCount, 1);
  eq(cpio.facts.archive.topLevelNames[0], "a.txt");
  eq(cpio.facts.archive.totalUncompressed, 2);
  eq(R.extractMetadata(fx.asciiBytes("070701"), "bad.cpio").status_code, "metadata-corrupt");
  const cab = R.extractMetadata(fx.createCab(2, 1), "setup.cab");
  eq(cab.status_code, "metadata-ok");
  eq(cab.facts.archive.entryCount, 2);
  eq(cab.facts.archive.blocks, 1);
  eq(cab.facts.archive.formatVersion, "1.3");
  eq(cab.facts.archive.encrypted, false);
});
test("image, PDF and text metadata extractors are bounded and explicit", () => {
  const pngMeta = R.extractMetadata(fx.createPng(1024, 768), "image.png");
  eq(pngMeta.format.id, "png");
  eq(pngMeta.facts.image.width, 1024);
  eq(pngMeta.facts.image.height, 768);
  eq(pngMeta.facts.image.colorSpace, "rgba");
  ok(R.keyFacts(pngMeta).some(f => f.key === "dimensions" && f.value === "1024 × 768"));
  const pdf = new TextEncoder().encode("%PDF-1.7\n/Type /Page\n/Type /Page\n/Encrypt\n%%EOF");
  const pdfMeta = R.extractMetadata(pdf, "report.pdf");
  eq(pdfMeta.facts.document.pages, 2);
  eq(pdfMeta.facts.document.encrypted, true);
  eq(pdfMeta.status_code, "metadata-encrypted");
  const jsonMeta = R.extractMetadata(new TextEncoder().encode('{\n  "ok": true\n}'), "data.json");
  eq(jsonMeta.format.id, "json");
  eq(jsonMeta.facts.text.jsonValid, true);
  eq(jsonMeta.facts.text.lineCount, 3);
  eq(R.extractMetadata(new TextEncoder().encode("{nope"), "bad.json").facts.text.jsonValid, false);
  const unknownText = R.extractMetadata(new TextEncoder().encode("hello unknown format"), "file.zzz");
  eq(unknownText.status_code, "metadata-not-catalogued");
  const unknownBinary = R.extractMetadata(fx.bytes([0, 1, 2, 255, 254, 127]), "file.zzz");
  eq(unknownBinary.status_code, "metadata-not-catalogued");
  eq(unknownBinary.format, null);
  ok(R.keyFacts(unknownBinary).length >= 3);
  eq(R.extractMetadata(new Uint8Array(0), "empty.bin").status_code, "metadata-empty");
});
test("generic metadata facts retain the file modified timestamp", () => {
  const metadata = R.extractMetadata(new TextEncoder().encode("hello"), "notes.txt", {
    modified: "2026-12-28T09:00:00Z"
  });
  const modified = R.keyFacts(metadata).find(fact => fact.key === "modified");
  eq(modified && modified.value, "2026-12-28T09:00:00Z");
});
test("metadata card renders from registry for 7z, tar.gz, zip listing, text and unknown formats", async () => {
  const h = loadPreviewHarness();
  const { body, registry } = h;
  ok(registry && registry.available, "registry runtime must load in preview scope");
  await h.showPreviewModal(
    "B4-UAT-preview.7z", "7z", fx.blobOf(fx.create7zPlain()), "B4-UAT-preview.7z", null, "main.gbai"
  );
  const sevenMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  ok(sevenMeta, "7z preview must render a metadata card");
  eq(sevenMeta.getAttribute("data-format-id"), "7z");
  eq(sevenMeta.getAttribute("data-mime"), "application/x-7z-compressed");
  eq(sevenMeta.getAttribute("data-metadata-status"), "metadata-ok");
  ok(sevenMeta.getAttribute("data-sha256").length === 64, "SHA-256 must be present when computed");
  ok(sevenMeta.textContent.includes("7-Zip archive"), "format name shown");
  const sevenFacts = h.all(sevenMeta, el => el.getAttribute("data-fact-key"));
  const factByKey = {};
  for (const row of sevenFacts) factByKey[row.getAttribute("data-fact-key")] = row;
  ok(factByKey.entryCount && /\b3\b/.test(factByKey.entryCount.textContent), "7z entry count fact");
  ok(factByKey.totalUncompressed && factByKey.totalUncompressed.textContent.includes("29 B"), "7z uncompressed size fact");
  ok(factByKey.ratio && factByKey.ratio.textContent.includes("0.88"), "7z ratio fact");
  ok(factByKey.encrypted && factByKey.encrypted.textContent.includes("No"), "7z encryption fact");
  eq(factByKey.category.children[1].textContent, "Archive", "category fact value localized");
  eq(factByKey.detection.children[1].textContent, "Magic bytes / High", "detection fact value localized");
  eq(factByKey.confidence.children[1].textContent, "High", "confidence fact value localized");
  const dialog = h.all(body, el => el.getAttribute("role") === "dialog")[0];
  eq(dialog.getAttribute("aria-label"), "Preview of B4-UAT-preview.7z",
    "dialog aria-label includes space and file name");
  eq(h.all(body, el => /gb-preview-error/.test(el.className)).length, 0);
  eq(h.all(body, el => el.getAttribute("data-no-preview-reason") === "metadata-ok").length, 1,
    "catalogued unsupported format must show honest no-preview state");
  eq(sevenMeta.open, true, "no-preview metadata card starts expanded");
  h.closeModal();
  await h.showPreviewModal(
    "B4-UAT-preview.tar.gz", "gz", fx.blobOf(fx.createGzipTar([
      { name: "hello.txt", body: "hello\n" },
      { name: "folder/second.txt", body: "world\n" }
    ], "bundle.tar")), "B4-UAT-preview.tar.gz", null, "main.gbai"
  );
  const tgzMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(tgzMeta.getAttribute("data-format-id"), "tgz");
  ok(tgzMeta.getAttribute("data-format-name").includes("Gzip-compressed TAR"));
  ok(tgzMeta.textContent.includes("bundle.tar"));
  ok(tgzMeta.textContent.includes("folder"), "tar.gz top-level name shown");
  const tgzFacts = h.all(tgzMeta, el => el.getAttribute("data-fact-key"));
  ok(tgzFacts.some(row => row.getAttribute("data-fact-key") === "entryCount" && /\b2\b/.test(row.textContent)),
    "tar.gz entry count shown");
  ok(tgzFacts.some(row => row.getAttribute("data-fact-key") === "topLevelNames" &&
    row.textContent.includes("hello.txt") && row.textContent.includes("folder")), "tar.gz top-level names shown");
  ok(!body.textContent.includes("No preview for .gz"), "old error wall must be gone");
  h.closeModal();
  await h.showPreviewModal(
    "archive.zip", "zip", fx.blobOf(fx.createZip([
      { name: "docs/readme.txt", body: "hello" },
      { name: "image.png", body: "fakepng" }
    ])), "archive.zip", null, "main.gbai"
  );
  const zipTable = h.all(body, el => /gb-preview-archive-table/.test(el.className))[0];
  ok(zipTable, "ZIP preview must render an archive listing table");
  ok(zipTable.textContent.includes("docs/readme.txt") && zipTable.textContent.includes("image.png"));
  const zipMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(zipMeta.getAttribute("data-format-id"), "zip");
  ok(zipMeta.textContent.includes("ZIP archive"));
  h.closeModal();
  await h.showPreviewModal(
    "evil.html", "html", new Blob(["<script>window.__uat4661_xss=1</script>"], { type: "text/html" }),
    "evil.html", null, "main.gbai"
  );
  await new Promise(resolve => setTimeout(resolve, 10));
  ok(h.window.__uat4661_xss === undefined, "HTML scripts must not execute in preview");
  const pre = h.all(body, el => /gb-preview-pre/.test(el.className))[0];
  ok(pre && pre.innerHTML.includes("&lt;script&gt;"), "HTML must render escaped");
  const htmlMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(htmlMeta.getAttribute("data-mime"), "text/html");
  ok(htmlMeta.textContent.includes("Encoding"));
  h.closeModal();
  await h.showPreviewModal(
    "mystery.zzz", "zzz", new Blob([fx.bytes([0, 1, 2, 255, 254, 127])]), "mystery.zzz", null, "main.gbai"
  );
  const unknownMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(unknownMeta.getAttribute("data-format-id"), "unknown");
  eq(unknownMeta.getAttribute("data-metadata-status"), "metadata-not-catalogued");
  ok(h.all(body, el => el.className === "gb-preview-no-preview-title")[0].textContent.includes("Format not catalogued"));
  ok(h.all(body, el => el.tagName === "BUTTON").some(btn => btn.textContent === "Download" || btn.textContent === "Open"));
  h.closeModal();
  await h.showPreviewModal(
    "spoof.zip", "zip", new Blob(["plain text pretending to be zip"]), "spoof.zip", null, "main.gbai"
  );
  const spoofMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(spoofMeta.getAttribute("data-format-id"), "txt");
  ok(spoofMeta.textContent.includes("Extension does not match"));
  h.closeModal();
  const officeMeta = R.extractMetadata(fx.createZip([
    { name: "xl/workbook.xml", body: "<workbook/>" },
    { name: "xl/worksheets/sheet1.xml", body: "<worksheet/>" }
  ]), "budget.xlsx");
  h.showOfficePreviewModal("budget.xlsx", "<table><tr><td>42</td></tr></table>", {
    path: "budget.xlsx", bucket: "main.gbai", metadata: Object.assign(officeMeta, {
      file: Object.assign({}, officeMeta.file, { modified: "2026-12-28T09:00:00Z" })
    })
  });
  eq(h.all(body, el => el.getAttribute("data-format-metadata") === "1").length, 1, "office modal metadata panel");
  eq(h.all(body, el => /gb-preview-office/.test(el.className)).length, 1);
  eq(h.all(body, el => el.getAttribute("data-fact-key") === "modified").length, 1,
    "office metadata card renders the modified timestamp fact");
  h.closeModal();
});
test("API contract and client wiring exist", () => {
  const mainRs = fs.readFileSync(path.join(ROOT, "botserver", "src", "main_module", "routes", "api_setup.rs"), "utf8");
  ok(mainRs.includes('"/api/files/metadata"'), "metadata route registered");
  ok(mainRs.includes("file_metadata_get") && mainRs.includes("file_metadata"), "metadata handlers wired");
  const metaRs = fs.readFileSync(path.join(ROOT, "botserver", "crates", "botdrive", "src", "drive_handlers", "file_metadata.rs"), "utf8");
  const registryRs = fs.readFileSync(path.join(ROOT, "botserver", "crates", "botdrive", "src", "drive_handlers", "file_metadata_registry.rs"), "utf8");
  ok(metaRs.includes("extract_file_metadata"), "server metadata extractor present");
  ok(registryRs.includes("format_registry.v1.json"), "server shares the registry JSON");
  ok(metaRs.includes("spoofed"), "server detection contract includes spoofing");
  ok(metaRs.includes("seven::parse_7z") && metaRs.includes("compressed::parse_xz") &&
    metaRs.includes("rar::parse_rar"), "server archive metadata modules wired");
  const metadataApiJs = fs.readFileSync(path.join(SUITE, "modules", "08_drive_metadata_api.js"), "utf8");
  ok(metadataApiJs.includes('"/metadata"'), "client metadata fetch uses /api/files/metadata");
  const apiJs = fs.readFileSync(path.join(SUITE, "modules", "02_api.js"), "utf8");
  ok(apiJs.includes("showOfficePreviewModal(fileName, html, {"), "office preview metadata passed");
  const loader = fs.readFileSync(path.join(SUITE, "drive-module-loader.js"), "utf8");
  ok(loader.includes("08_format_registry_data.js") && loader.includes("08_format_registry.js") &&
    loader.includes("08_format_registry_metadata.js"), "registry modules loaded");
  ok(loader.includes("08_preview_metadata.js") && loader.includes("08_preview_archive.js"), "preview modules loaded");
  const badge = fs.readFileSync(path.join(SUITE, "modules", "06_file_badge.js"), "utf8");
  ok(badge.includes("DriveFormatRegistry") && badge.includes("data-format-category"), "file badge uses registry");
});
test("new Drive locale keys exist in every product locale", () => {
  const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
  const required = [
    "drive-format-metadata", "drive-format-open", "drive-format-retry",
    "drive-format-spoofed", "drive-format-encrypted-detail", "drive-format-truncated",
    "drive-format-corrupt", "drive-format-uncatalogued-title", "drive-format-archive-contents",
    "drive-format-status-encrypted", "drive-format-category-archive",
    "drive-format-fact-entry-count", "drive-format-fact-sha256", "drive-format-fact-modified",
    "drive-format-fact-blocks", "drive-format-fact-stream-check",
    "drive-format-fact-compression-level", "drive-format-preview-of",
    "drive-format-method-magic", "drive-format-method-text-extension",
    "drive-format-method-extension", "drive-format-confidence-high",
    "drive-format-confidence-medium", "drive-format-confidence-low",
    "drive-format-value-yes", "drive-format-value-no",
    "drive-preview-reading-metadata"
  ];
  for (const locale of locales) {
    const text = fs.readFileSync(path.join(ROOT, "botlib", "locales", locale, "ui-drive.ftl"), "utf8");
    for (const key of required) {
      const escaped = key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      ok(new RegExp("^" + escaped + "\\s*=", "m").test(text), locale + " missing key " + key);
    }
    const previewLine = text.split(/\r?\n/).find(line => line.startsWith("drive-format-preview-of ="));
    ok(previewLine && previewLine.includes("{ $name }"), locale + " preview-of must interpolate the file name");
    if (locale !== "en") ok(previewLine.trim() !== "drive-format-preview-of = Preview of { $name }",
      locale + " preview-of must be localized");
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
