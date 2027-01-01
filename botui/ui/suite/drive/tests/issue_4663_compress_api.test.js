"use strict";

/* #4663 — Compress to ZIP dialog, archive API client, locales, botbook and
   source wiring regressions (offline, mocked fetch). */

const fs = require("fs");
const path = require("path");
const assert = require("assert");
const fx = require("./archive-fixtures");
const { loadArchiveHarness } = require("./drive_archive_harness");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const DRIVE = path.join(ROOT, "botui", "ui", "suite", "drive");
let passed = 0;
const tests = [];
function test(name, fn) { tests.push([name, fn]); }
function eq(actual, expected, message) { assert.deepStrictEqual(actual, expected, message); }
function ok(condition, message) { assert.ok(condition, message || "assertion failed"); }
function tick() { return new Promise(resolve => setTimeout(resolve, 0)); }
function jsonResponse(body, status) {
  return new Response(JSON.stringify(body), {
    status: status || 200,
    headers: { "Content-Type": "application/json" }
  });
}

test("archive API client uses /api/files/archive endpoints, scope and CSRF headers", async () => {
  const h = loadArchiveHarness({ currentPath: "work", currentBucket: "main.gbai" });
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    return jsonResponse({ success: true });
  });
  await h.test.api.list("bundle.zip", { bucket: "main.gbai", page: 2, pageSize: 50, folder: "docs" });
  eq(calls[0].url,
    "/api/files/archive?bucket=main.gbai&path=bundle.zip&scope=user&page=2&page_size=50&folder=docs");
  eq(calls[0].init.method, "GET");
  eq(calls[0].init.headers["X-Test"], "1");

  await h.test.api.compress({ bucket: "main.gbai", paths: ["work/a.txt"], name: "a.zip", conflict_policy: "overwrite" });
  eq(calls[1].url, "/api/files/archive/compress");
  eq(calls[1].init.method, "POST");
  eq(calls[1].init.headers["X-Test"], "1");
  const body = JSON.parse(calls[1].init.body);
  eq(body.bucket, "main.gbai");
  eq(body.scope, "user");
  eq(body.conflict_policy, "overwrite");

  await h.test.api.extractEntry({ path: "bundle.zip", entry: "a.txt", destination: "work" });
  eq(calls[2].url, "/api/files/archive/extract-entry");
  eq(JSON.parse(calls[2].init.body).entry, "a.txt");
});

test("Compress to ZIP dialog defaults, submits payload and offers Show in Drive", async () => {
  const h = loadArchiveHarness({ currentPath: "work" });
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    return jsonResponse({
      success: true, bucket: "main.gbai", path: "work/report.zip", name: "report.zip",
      size: 42, entry_count: 1, audit_id: "audit-c1", conflict_policy: "keep_both"
    });
  });
  h.test.actions.compressFromMenu("work/report.txt", "main.gbai", false);
  const dialog = h.document.getElementById("gb-archive-compress-dialog");
  ok(dialog, "compress dialog opened");
  const inputs = h.all(dialog, node => node.tagName === "INPUT");
  eq(inputs.length, 2, "name and destination fields");
  eq(inputs[0].value, "report.zip");
  eq(inputs[1].value, "work");
  const select = h.all(dialog, node => node.tagName === "SELECT")[0];
  eq(select.children.map(option => option.value), ["keep_both", "overwrite", "fail"]);
  const form = h.all(dialog, node => node.tagName === "FORM")[0];
  h.trigger(form, "submit", { preventDefault() {} });
  await tick();
  await tick();
  eq(calls.length, 1);
  eq(calls[0].url, "/api/files/archive/compress");
  const payload = JSON.parse(calls[0].init.body);
  eq(payload.paths, ["work/report.txt"]);
  eq(payload.folders, []);
  eq(payload.destination, "work");
  eq(payload.name, "report.zip");
  eq(payload.base, "work");
  eq(payload.conflict_policy, "keep_both");
  const status = h.all(dialog, node => node.classList.contains("gb-archive-status"))[0];
  ok(status.textContent.includes("ZIP archive created"), "success status announced");
  const show = h.all(dialog, node => node.tagName === "BUTTON" && node.textContent === "Show in Drive")[0];
  ok(show && show.hidden === false, "Show in Drive offered after success");
  h.trigger(show, "click");
  ok(!h.document.getElementById("gb-archive-compress-dialog"), "dialog closes on Show in Drive");
  eq(h.loadedFolders[h.loadedFolders.length - 1][0], "work");
});

test("compress folder default name, conflict policy and retry after typed error", async () => {
  const h = loadArchiveHarness({ currentPath: "" });
  let attempt = 0;
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    attempt += 1;
    if (attempt === 1) {
      return jsonResponse({ error: "ratio", code: "archive_bomb" }, 422);
    }
    return jsonResponse({
      success: true, bucket: "main.gbai", path: "folder.zip", name: "folder.zip",
      size: 12, entry_count: 2, audit_id: "audit-c2", conflict_policy: "overwrite"
    });
  });
  h.test.actions.openCompressDialog({ files: [], folders: ["folder"] }, "main.gbai");
  const dialog = h.document.getElementById("gb-archive-compress-dialog");
  const inputs = h.all(dialog, node => node.tagName === "INPUT");
  eq(inputs[0].value, "folder.zip");
  const select = h.all(dialog, node => node.tagName === "SELECT")[0];
  select.value = "overwrite";
  const form = h.all(dialog, node => node.tagName === "FORM")[0];
  h.trigger(form, "submit", { preventDefault() {} });
  await tick();
  await tick();
  const status = h.all(dialog, node => node.classList.contains("gb-archive-status"))[0];
  ok(status.textContent.includes("compression ratio is unsafe"), "typed bomb reason shown");
  const retry = h.all(dialog, node => node.tagName === "BUTTON" && node.textContent === "Retry")[0];
  ok(retry && retry.hidden === false, "Retry offered on failure");
  eq(JSON.parse(calls[0].init.body).folders, ["folder"]);
  eq(JSON.parse(calls[0].init.body).conflict_policy, "overwrite");
  h.trigger(retry, "click");
  await tick();
  await tick();
  ok(calls.length === 2, "retry sends a new request");
  ok(h.notifications.some(item => item[1] === "success"), "success notified after retry");
  h.trigger(dialog, "click", { target: dialog });
  ok(!h.document.getElementById("gb-archive-compress-dialog"), "overlay click closes");
});

test("selection toolbar gets Compress to ZIP and selected files/folders are split", async () => {
  const h = loadArchiveHarness({ currentPath: "work" });
  const toolbarButton = h.document.getElementById("archive-compress-selected-btn");
  ok(toolbarButton, "selection toolbar button injected");
  const row = h.document.createElement("div");
  row.setAttribute("data-path", "work/shot.png");
  row.setAttribute("data-type", "file");
  h.body.appendChild(row);
  h.state.selectedFiles.add("work/shot.png");
  h.test.actions.compressSelection();
  const dialog = h.document.getElementById("gb-archive-compress-dialog");
  ok(dialog, "selection dialog opened");
  const inputs = h.all(dialog, node => node.tagName === "INPUT");
  eq(inputs[0].value, "shot.zip");
  eq(inputs[1].value, "work");
  h.trigger(dialog, "click", { target: dialog });
});

test("all ten locales ship archive keys, menu/loader wired, botbook and sources updated", () => {
  const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
  const keys = [
    "drive-archive-compress", "drive-archive-compress-success",
    "drive-archive-extract-all", "drive-archive-extract-here",
    "drive-archive-extract-selected", "drive-archive-entry-preview",
    "drive-archive-reason-unsupported-format", "drive-archive-reason-archive-bomb"
  ];
  for (const locale of locales) {
    const file = path.join(ROOT, "botlib", "locales", locale, "drive-archive.ftl");
    ok(fs.existsSync(file), "missing locale fragment " + locale);
    const source = fs.readFileSync(file, "utf8");
    for (const key of keys) {
      ok(new RegExp("^" + key + "\\s*=", "m").test(source), locale + " missing " + key);
    }
  }
  const menu = fs.readFileSync(path.join(DRIVE, "modules", "07b_events_menus.js"), "utf8");
  ok(menu.includes("compressFromMenu") && menu.includes("drive-archive-compress"),
    "context menu exposes Compress to ZIP for file and folder");
  eq((menu.match(/compressFromMenu/g) || []).length >= 2, true, "both folder and file menus wired");
  const loader = fs.readFileSync(path.join(DRIVE, "drive-module-loader.js"), "utf8");
  for (const module of ["08_drive_archive_api.js", "08_drive_archive_ui.js",
    "08_preview_archive_dialog.js", "08_preview_archive_actions.js"]) {
    ok(loader.includes(module), "loader missing " + module);
  }
  const docs = fs.readFileSync(path.join(ROOT, "botbook", "src", "07-user-interface", "apps", "drive.md"), "utf8");
  ok(docs.includes("Compress to ZIP"), "Drive botbook documents Compress to ZIP");
  ok(docs.includes("Archive") && docs.includes("Extract all"), "Drive botbook documents extraction");
  const handlerDir = path.join(ROOT, "botserver", "crates", "botdrive", "src", "drive_handlers");
  const archiveFiles = fs.readdirSync(handlerDir).filter(name => /^archive_.*\.rs$/.test(name));
  ok(archiveFiles.length >= 8, "archive handler modules added");
  for (const name of archiveFiles) {
    if (name === "archive_tests.rs") continue;
    const source = fs.readFileSync(path.join(handlerDir, name), "utf8");
    ok(!/\.unwrap\(\)|\.expect\(|panic!|todo!|unimplemented!|#\[allow/.test(source),
      name + " contains a forbidden production pattern");
  }
  const handlers = ["archive_list_handler.rs", "archive_extract_handler.rs", "archive_compress_handler.rs"]
    .map(name => fs.readFileSync(path.join(handlerDir, name), "utf8")).join("\n");
  for (const fn of ["archive_list", "archive_entry", "archive_extract", "archive_extract_entry", "archive_compress"]) {
    ok(handlers.includes("pub async fn " + fn), "missing handler " + fn);
  }
  const apiSetup = fs.readFileSync(path.join(ROOT, "botserver", "src", "main_module", "routes", "api_setup.rs"), "utf8");
  const routes = [
    ["GET", "/api/files/archive", "archive_list"],
    ["GET", "/api/files/archive/entry", "archive_entry"],
    ["GET", "/api/files/archive/formats", "archive_formats"],
    ["POST", "/api/files/archive/extract", "archive_extract"],
    ["POST", "/api/files/archive/extract-entry", "archive_extract_entry"],
    ["POST", "/api/files/archive/compress", "archive_compress"]
  ];
  for (const [method, route, handler] of routes) {
    const pattern = new RegExp("\"" + route + "\",\\s*axum_" + method.toLowerCase() +
      "\\(crate::drive::drive_handlers::" + handler + "\\)");
    ok(pattern.test(apiSetup), "api_setup missing route " + method + " " + route);
  }
  const zip = fx.createZip([{ name: "a.txt", body: "hello" }, { name: "../evil", body: "x" }]);
  ok(zip.length > 40, "deterministic zip fixture generated");
  ok(fx.createTar([{ name: "a.txt", body: "hi" }]).length === 2048, "deterministic tar fixture size");
  ok(fx.createAr([{ name: "a", body: "x" }]).length > 68, "deterministic ar fixture");
  ok(fx.createCpio([{ name: "a", body: "x" }]).length > 110, "deterministic cpio fixture");
  const exportSource = fs.readFileSync(path.join(handlerDir, "export_archive.rs"), "utf8");
  ok(exportSource.includes("pub async fn export_archive") && exportSource.includes("EXPORT_MAX_ENTRIES"),
    "POST /api/files/export handler remains intact");
  ok(new RegExp("\"/api/files/export\",\\s*axum_post\\(crate::drive::drive_handlers::export_archive\\)")
    .test(apiSetup), "api_setup keeps POST /api/files/export route");
  const compressRs = fs.readFileSync(path.join(handlerDir, "archive_compress.rs"), "utf8");
  ok(compressRs.includes("lz4_flex::frame::FrameDecoder"), "LZ4 frame decoder wired");
  const formatRs = fs.readFileSync(path.join(handlerDir, "archive_format.rs"), "utf8");
  ok(formatRs.includes("CompressedStream(CompressedCodec::Lz4)"), "LZ4 stream format registered");
  ok(formatRs.includes("CompressedTar(CompressedCodec::Lz4)"), "TAR.LZ4 format registered");
  ok(fs.existsSync(path.join(handlerDir, "archive_unsupported.rs")), "typed unsupported helper exists");
  const rootCargo = fs.readFileSync(path.join(ROOT, "Cargo.toml"), "utf8");
  ok(rootCargo.includes("lz4_flex") && !rootCargo.includes("sevenz-rust") &&
    !rootCargo.includes("unrar"), "only license-safe LZ4 crate added");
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
