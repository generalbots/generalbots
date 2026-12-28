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
  "08_format_registry.js", "08_format_registry_archive.js", "08_format_registry_sniff.js",
  "08_format_registry_extract.js", "08_format_registry_facts.js", "08_format_registry_metadata.js"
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

  const truncated = R.extractMetadata(fx.bytes([0x1f, 0x8b, 0x08, 0, 0]), "broken.gz");
  eq(truncated.status_code, "metadata-truncated");
  ok(truncated.warnings.includes("archive-truncated"));

  const seven = R.extractMetadata(fx.create7z(), "bundle.7z");
  eq(seven.format.id, "7z");
  eq(seven.facts.archive.version, "0.4");
  eq(seven.status, "ok");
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
    "B4-UAT-preview.7z", "7z", fx.blobOf(fx.create7z()), "B4-UAT-preview.7z", null, "main.gbai"
  );
  const sevenMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  ok(sevenMeta, "7z preview must render a metadata card");
  eq(sevenMeta.getAttribute("data-format-id"), "7z");
  eq(sevenMeta.getAttribute("data-mime"), "application/x-7z-compressed");
  eq(sevenMeta.getAttribute("data-metadata-status"), "metadata-ok");
  ok(sevenMeta.getAttribute("data-sha256").length === 64, "SHA-256 must be present when computed");
  ok(sevenMeta.textContent.includes("7-Zip archive"), "format name shown");
  eq(h.all(body, el => /gb-preview-error/.test(el.className)).length, 0);
  eq(h.all(body, el => el.getAttribute("data-no-preview-reason") === "metadata-ok").length, 1,
    "catalogued unsupported format must show honest no-preview state");
  eq(sevenMeta.open, true, "no-preview metadata card starts expanded");
  h.closeModal();

  await h.showPreviewModal(
    "B4-UAT-preview.tar.gz", "gz", fx.blobOf(fx.createGzip("inner.tar", 12345)),
    "B4-UAT-preview.tar.gz", null, "main.gbai"
  );
  const tgzMeta = h.all(body, el => el.getAttribute("data-format-metadata") === "1")[0];
  eq(tgzMeta.getAttribute("data-format-id"), "tgz");
  ok(tgzMeta.getAttribute("data-format-name").includes("Gzip-compressed TAR"));
  ok(tgzMeta.textContent.includes("inner.tar"));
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
    "drive-preview-reading-metadata"
  ];
  for (const locale of locales) {
    const text = fs.readFileSync(path.join(ROOT, "botlib", "locales", locale, "ui-drive.ftl"), "utf8");
    for (const key of required) {
      const escaped = key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      ok(new RegExp("^" + escaped + "\\s*=", "m").test(text), locale + " missing key " + key);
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
