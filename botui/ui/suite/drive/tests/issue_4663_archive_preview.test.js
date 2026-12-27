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
