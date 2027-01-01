"use strict";

/* #4663 — Drive archive preview listing, folder navigation, extract actions
   and per-entry preview/download (offline DOM + mocked fetch). */

const assert = require("assert");
const fx = require("./archive-fixtures");
const { loadArchiveHarness } = require("./drive_archive_harness");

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

test("archive preview lists entries, navigates folders and exposes actions", async () => {
  const h = loadArchiveHarness();
  await h.showPreviewModal("bundle.zip", "zip", new Blob([fx.validZip()]), "bundle.zip", null, "main.gbai");
  const table = h.byClass("gb-preview-archive-table")[0];
  ok(table, "archive table rendered");
  ok(table.textContent.includes("docs/readme.txt"), "nested entry visible");
  ok(table.textContent.includes("pasta/ção.txt"), "unicode entry visible");
  ok(/\d+ B/.test(table.textContent), "sizes rendered");

  const buttons = h.all(h.body, node => node.tagName === "BUTTON");
  const labels = buttons.map(node => node.textContent);
  for (const wanted of ["Extract all", "Extract here", "Extract to…", "Extract selected", "Download"]) {
    ok(labels.includes(wanted), "missing action " + wanted);
  }
  const folderChip = h.all(h.body, node => node.getAttribute("data-archive-folder") === "docs")[0];
  ok(folderChip, "folder chip generated");
  h.trigger(folderChip, "click");
  const tableAfter = h.byClass("gb-preview-archive-table")[0];
  ok(tableAfter.textContent.includes("docs/readme.txt"), "folder keeps its nested entry");
  ok(!tableAfter.textContent.includes("pasta/ção.txt"), "folder filter hides other folders");
  const allChip = h.all(h.body, node => node.getAttribute("data-archive-folder") === "")[0];
  h.trigger(allChip, "click");
  ok(h.byClass("gb-preview-archive-table")[0].textContent.includes("pasta/ção.txt"),
    "all files restores full listing");
  h.closeModal();
});

test("unsupported archive shows the typed reason and Download action, never empty modal", async () => {
  const h = loadArchiveHarness();
  const seven = new Uint8Array(32);
  seven.set(fx.bytes([0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0x00, 0x04]), 0);
  await h.showPreviewModal("bundle.7z", "7z", new Blob([seven]), "bundle.7z", null, "main.gbai");
  const noPreview = h.byClass("gb-preview-no-preview")[0];
  ok(noPreview, "honest no-preview card present");
  ok(noPreview.textContent.includes("not supported for listing or extraction"),
    "typed unsupported reason explained");
  ok(h.all(noPreview, node => node.tagName === "BUTTON")
    .some(node => node.textContent === "Download"), "download remains available");
  ok(h.byClass("gb-preview-metadata")[0], "metadata card remains present");
  h.closeModal();
});

test("extract all/here/selected call the archive API with safe payloads", async () => {
  const h = loadArchiveHarness({ currentPath: "work" });
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    return jsonResponse({ success: true, created: 2, skipped: 0, folder: "bundle", audit_id: "audit-1" });
  });
  await h.showPreviewModal("bundle.zip", "zip", new Blob([fx.validZip()]), "bundle.zip", null, "main.gbai");
  const clickLabel = label => {
    const button = h.all(h.body, node => node.tagName === "BUTTON" && node.textContent === label)[0];
    ok(button, "button " + label + " exists");
    h.trigger(button, "click");
  };
  clickLabel("Extract all");
  await tick();
  eq(calls.length, 1);
  eq(calls[0].url, "/api/files/archive/extract");
  const allBody = JSON.parse(calls[0].init.body);
  eq(allBody.path, "bundle.zip");
  eq(allBody.destination, "work");
  eq(allBody.create_folder, true);
  eq(allBody.conflict_policy, "keep_both");
  ok(h.notifications.some(n => n[0].includes("Archive extracted") && n[1] === "success"),
    "extract success notified");
  eq(h.loadedFolders[0][0], "work", "destination folder reloaded");

  clickLabel("Extract here");
  await tick();
  eq(calls.length, 2);
  eq(JSON.parse(calls[1].init.body).create_folder, false);

  const checkbox = h.byClass("gb-archive-select")[0];
  ok(checkbox, "per-entry checkbox rendered");
  checkbox.checked = true;
  h.trigger(checkbox, "change");
  clickLabel("Extract selected");
  await tick();
  eq(calls.length, 3);
  const selectedBody = JSON.parse(calls[2].init.body);
  eq(selectedBody.entries.length, 1);
  ok(selectedBody.entries[0].length > 0, "selected entry name sent");
  h.closeModal();
});

test("per-entry preview renders safe text and download uses entry endpoint", async () => {
  const h = loadArchiveHarness();
  const requests = [];
  h.setFetch(async (url, init) => {
    requests.push({ url, init });
    if (url.includes("/archive/entry")) {
      return new Response("hello entry", {
        status: 200,
        headers: { "Content-Type": "text/plain; charset=utf-8" }
      });
    }
    return jsonResponse({});
  });
  await h.showPreviewModal("bundle.zip", "zip", new Blob([fx.validZip()]), "bundle.zip", null, "main.gbai");
  const preview = h.all(h.body, node => node.tagName === "BUTTON" && node.textContent === "Preview")[0];
  ok(preview, "row preview button exists");
  h.trigger(preview, "click");
  await tick();
  await tick();
  const dialog = h.document.getElementById("gb-archive-entry-preview");
  ok(dialog, "entry preview dialog opened");
  const firstUrl = requests[0].url;
  ok(firstUrl.indexOf("/api/files/archive/entry?") === 0, "entry endpoint used");
  ok(firstUrl.includes("entry=docs%2Freadme.txt"), "entry name encoded in query");
  ok(!firstUrl.includes("download=1"), "preview request is not a download");
  const pre = h.byClass("gb-archive-entry-text")[0];
  ok(pre && pre.textContent === "hello entry", "text entry rendered as text");
  h.trigger(dialog, "click", { target: dialog });
  ok(!h.document.getElementById("gb-archive-entry-preview"), "overlay closes");

  const download = h.all(h.body, node => node.tagName === "BUTTON" && node.textContent === "Download"
    && node.parentNode && node.parentNode.classList.contains("gb-archive-row-actions"))[0];
  ok(download, "row download button exists");
  h.setFetch(async url => {
    requests.push({ url });
    return new Response("bytes", {
      status: 200,
      headers: {
        "Content-Type": "application/octet-stream",
        "Content-Disposition": "attachment; filename=\"readme.txt\""
      }
    });
  });
  h.trigger(download, "click");
  await tick();
  await tick();
  ok(requests[requests.length - 1].url.includes("download=1"), "download request asks attachment");

  const extractButton = h.all(h.body, node => node.tagName === "BUTTON" && node.textContent === "Extract"
    && node.parentNode && node.parentNode.classList.contains("gb-archive-row-actions"))[0];
  ok(extractButton, "row extract button exists");
  h.setFetch(async (url, init) => {
    requests.push({ url, init });
    return jsonResponse({ success: true, created: 1, skipped: 0, audit_id: "a-e1" });
  });
  h.trigger(extractButton, "click");
  await tick();
  const extractCall = requests[requests.length - 1];
  eq(extractCall.url, "/api/files/archive/extract-entry");
  eq(JSON.parse(extractCall.init.body).entry, "docs/readme.txt");
  h.closeModal();
});

test("server-backed listing and extraction covers compressed streams and compressed TARs", async () => {
  const gzip = [0x1f, 0x8b, 0x08, 0, 0, 0, 0, 0, 0, 3];
  const bzip2 = [0x42, 0x5a, 0x68, 0x39];
  const xz = [0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00];
  const zstd = [0x28, 0xb5, 0x2f, 0xfd];
  const lz4 = [0x04, 0x22, 0x4d, 0x18];
  const cases = [
    { file: "hello.txt.gz", format: "gz", magic: gzip, entry: "hello.txt" },
    { file: "hello.txt.bz2", format: "bz2", magic: bzip2, entry: "hello.txt" },
    { file: "hello.txt.xz", format: "xz", magic: xz, entry: "hello.txt" },
    { file: "hello.txt.zst", format: "zst", magic: zstd, entry: "hello.txt" },
    { file: "hello.txt.lz4", format: "lz4", magic: lz4, entry: "hello.txt" },
    { file: "bundle.tar.gz", format: "tgz", magic: gzip, entry: "folder/a.txt" },
    { file: "bundle.tbz2", format: "tbz2", magic: bzip2, entry: "folder/a.txt" },
    { file: "bundle.txz", format: "txz", magic: xz, entry: "folder/a.txt" },
    { file: "bundle.tar.zst", format: "tzst", magic: zstd, entry: "folder/a.txt" },
    { file: "bundle.tar.lz4", format: "tlz4", magic: lz4, entry: "folder/a.txt" },
    { file: "bundle.tar.bz2", format: "tbz2", magic: bzip2, entry: "folder/a.txt" },
    { file: "bundle.tar.xz", format: "txz", magic: xz, entry: "folder/a.txt" },
    { file: "bundle.tzst", format: "tzst", magic: zstd, entry: "folder/a.txt" },
    { file: "bundle.tlz4", format: "tlz4", magic: lz4, entry: "folder/a.txt" }
  ];
  for (const item of cases) {
    const h = loadArchiveHarness({ currentPath: "work" });
    const calls = [];
    h.setFetch(async (url, init) => {
      calls.push({ url, init });
      if (init && init.method === "POST" && url === "/api/files/archive/extract") {
        return jsonResponse({ success: true, created: 1, skipped: 0, folder: "folder", audit_id: "a-1" });
      }
      return jsonResponse({
        format: item.format,
        formatName: item.format,
        status: "ok",
        statusCode: "archive-ok",
        reason: null,
        entryCount: 1,
        totalUncompressed: 5,
        totalCompressed: 40,
        ratio: 0.13,
        encrypted: false,
        truncated: false,
        corrupt: false,
        entries: [{
          name: item.entry, size: 5, compressedSize: 40, modified: null,
          encrypted: false, directory: false, entryType: "file", compression: item.format
        }],
        capabilities: { canList: true, canExtract: true, canCreate: false, encryption: false },
        limits: {}
      });
    });
    await h.showPreviewModal(item.file, item.file.split(".").pop(),
      new Blob([new Uint8Array(item.magic)]), item.file, null, "main.gbai");
    ok(calls.length >= 1, item.file + " calls server archive listing");
    ok(calls[0].url.indexOf("/api/files/archive?") === 0, item.file + " uses archive list endpoint");
    ok(calls[0].url.includes("path=" + encodeURIComponent(item.file)), item.file + " sends path");
    ok(calls[0].url.includes("bucket=main.gbai"), item.file + " sends bucket");
    const table = h.byClass("gb-preview-archive-table")[0];
    ok(table, item.file + " renders server-backed archive table");
    ok(table.textContent.includes(item.entry), item.file + " server entry visible");
    ok(!h.byClass("gb-preview-no-preview")[0], item.file + " does not show no-preview card");
    const extractAll = h.all(h.body, node => node.tagName === "BUTTON"
      && node.textContent === "Extract all")[0];
    ok(extractAll, item.file + " exposes Extract all");
    h.trigger(extractAll, "click");
    await tick();
    const extractCall = calls.find(call => call.url === "/api/files/archive/extract");
    ok(extractCall, item.file + " extracts through server endpoint");
    const body = JSON.parse(extractCall.init.body);
    eq(body.path, item.file);
    eq(body.destination, "work");
    eq(body.create_folder, true);
    h.closeModal();
  }
});

test("server-backed corrupt compressed archive shows typed reason without extract actions", async () => {
  const h = loadArchiveHarness();
  h.setFetch(async () => jsonResponse({
    format: "gz",
    formatName: "Gzip compressed archive",
    status: "corrupt",
    statusCode: "archive-corrupt",
    reason: "corrupt_archive",
    entryCount: 0,
    totalUncompressed: 0,
    totalCompressed: 10,
    ratio: null,
    encrypted: false,
    truncated: false,
    corrupt: true,
    entries: [],
    capabilities: { canList: true, canExtract: true, canCreate: false, encryption: false },
    limits: {}
  }));
  await h.showPreviewModal("broken.gz", "gz",
    new Blob([new Uint8Array([0x1f, 0x8b, 0x08, 0, 0, 0])]), "broken.gz", null, "main.gbai");
  const noPreview = h.byClass("gb-preview-no-preview")[0];
  ok(noPreview, "typed corrupt state rendered");
  ok(noPreview.textContent.toLowerCase().includes("corrupt"), "corrupt reason localized");
  ok(!h.all(h.body, node => node.tagName === "BUTTON" && node.textContent === "Extract all").length,
    "no extract action for corrupt compressed archive");
  const meta = h.all(h.body, node => node.getAttribute("data-format-metadata") === "1")[0];
  eq(meta.getAttribute("data-metadata-status"), "metadata-corrupt");
  h.closeModal();
});

test("compressed formats use archive-list renderer and server wiring is present", async () => {
  const h = loadArchiveHarness();
  const registry = h.window.DriveFormatRegistry;
  for (const id of ["gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4"]) {
    const format = registry.formatById(id);
    ok(format, "registry format " + id);
    eq(format.renderer, "archive-list", id + " uses archive-list renderer");
    eq(format.previewable, true, id + " previewable");
  }
  ok(registry.extensionForName("bundle.tar.zst").format.id === "zst", "tar.zst alias");
  ok(registry.extensionForName("bundle.tar.lz4").format.id === "lz4", "tar.lz4 alias");
  const fs = require("fs");
  const path = require("path");
  const root = path.join(__dirname, "..", "..", "..", "..", "..");
  const archiveJs = fs.readFileSync(path.join(root, "botui", "ui", "suite", "drive",
    "modules", "08_preview_archive.js"), "utf8");
  ok(archiveJs.includes("driveArchiveMergeServerSummary"), "server merge helper wired");
  ok(archiveJs.includes("DriveArchiveApi") && archiveJs.includes("api.list("),
    "archive API listing wired");
  ok(!/\["gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz4"\]/.test(archiveJs),
    "compressed formats no longer marked codec unavailable");
  const uiJs = fs.readFileSync(path.join(root, "botui", "ui", "suite", "drive",
    "modules", "08_drive_archive_ui.js"), "utf8");
  ok(uiJs.includes("serverArchiveSummary"), "server summary adapter present");
  const docs = fs.readFileSync(path.join(root, "botbook", "src", "07-user-interface",
    "apps", "drive.md"), "utf8");
  ok(docs.includes("TAR.LZ4") && docs.includes("server archive service"),
    "Drive docs cover compressed archive support");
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
