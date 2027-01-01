"use strict";

/* #4663 — .tzst/tar.zst upload support, typed unsupported extraction states
   and 7z/RAR metadata listing wiring (offline). */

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

function read(relative) {
  return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

test(".tzst and .tlz4 are accepted by the Drive upload policy and archive matrix", () => {
  const policy = read("botserver/crates/botsecurity-core/src/upload_policy.rs");
  const allowlist = /const DRIVE_EXTENSIONS: &\[&str\] = &\[([\s\S]*?)\];/.exec(policy);
  ok(allowlist, "DRIVE_EXTENSIONS present");
  for (const ext of ["tzst", "tlz4", "txz", "zst", "lz4"]) {
    ok(new RegExp('"' + ext + '"').test(allowlist[1]), "Drive allowlist missing ." + ext);
  }
  const tables = read("botserver/crates/botsecurity-core/src/upload_tables.rs");
  ok(/"tzst"\s*=>\s*"application\/zstd"/.test(tables), "tzst MIME mapping missing");
  ok(/"tlz4"\s*=>\s*"application\/x-lz4"/.test(tables), "tlz4 MIME mapping missing");

  const format = read("botserver/crates/botdrive/src/drive_handlers/archive_format.rs");
  const tzst = /const TAR_ZST: FormatSpec = supported\(([\s\S]*?)\);/.exec(format);
  ok(tzst && /"tar\.zst"\s*,\s*"tzst"/.test(tzst[1]), "server TAR_ZST spec includes tzst");
  ok(/"tar\.zst"\s*\|\s*"tzst"/.test(format), "magic/extension detection maps tzst");
  const safe = read("botserver/crates/botdrive/src/drive_handlers/archive_safe.rs");
  ok(safe.includes('".tzst"') && safe.includes('".tlz4"'),
    "default extract folder strips tzst/tlz4 suffixes");

  const h = loadArchiveHarness();
  const desc = h.window.DriveFormatRegistry.describeName("bundle.tzst");
  ok(desc && desc.extension === "tzst" && desc.format, "browser registry catalogs .tzst");
  const archiveJs = read("botui/ui/suite/drive/modules/08_preview_archive.js");
  ok(/"tzst"/.test(archiveJs) && /"tlz4"/.test(archiveJs),
    "archive preview uses server listing for tzst/tlz4");
});

test("7z/RAR extraction returns the typed unsupported reason in the UI", async () => {
  const h = loadArchiveHarness({ currentPath: "work" });
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    return new Response(JSON.stringify({
      error: "7-Zip archive cannot be extracted in Drive",
      code: "unsupported_format"
    }), { status: 422, headers: { "Content-Type": "application/json" } });
  });
  await h.test.actions.extractAll({ path: "bundle.7z", bucket: "main.gbai" });
  eq(calls.length, 1);
  eq(calls[0].url, "/api/files/archive/extract");
  eq(JSON.parse(calls[0].init.body).path, "bundle.7z");
  const last = h.notifications[h.notifications.length - 1];
  ok(last && last[1] === "error", "extraction failure notified as error");
  ok(/not supported for listing or extraction/i.test(last[0]),
    "typed unsupported_format reason shown to the user: " + last[0]);

  const format = read("botserver/crates/botdrive/src/drive_handlers/archive_format.rs");
  ok(/const SEVEN_Z: FormatSpec = unsupported\([\s\S]*?"7z"[\s\S]*?"unsupported_format"/.test(format),
    "7z stays a typed unsupported format");
  ok(/const RAR: FormatSpec = unsupported\([\s\S]*?"rar"[\s\S]*?"unsupported_format"/.test(format),
    "RAR/RAR5 stay typed unsupported formats");
  const unsupported = read("botserver/crates/botdrive/src/drive_handlers/archive_unsupported.rs");
  ok(unsupported.includes('"encrypted_archive"') && unsupported.includes('"multi_volume_archive"') ||
    unsupported.includes('spec.reason.unwrap_or("unsupported_format")'),
    "unsupported helper keeps explicit encrypted/multi-volume reasons");
  ok(unsupported.includes("sevenz_encrypted") && unsupported.includes("rar5_encrypted"),
    "encrypted 7z/RAR5 detection is wired before generic unsupported");
});

test("valid 7z metadata card shows entry facts and keeps extraction typed unsupported", async () => {
  const fixture = Buffer.from(
    "N3q8ryccAARJlMY/ogAAAAAAAAAiAAAAAAAAANmhUoMBABxzZWNvbmQgZmlsZSBib2R5CmhlbGxvIHdvcmxkCgAAAIEzB64P0B3SfJ8/R0EtHqDWMwgy78yajCn05iX2IfX/J79cHFQlg/M9xCgDyytgCaWoimV8j2OMoiE2aUo/6MgM02KQEecwQNqO2Gwk3/P1mBxZVpuwh1KDj9yTXbaReNqcTE0A/t8OBL88NmXsdWcXeqkQCBCOcCfb0PCAAAAXBiEBCYCBAAcLAQABIwMBAQVdABAAAAyAqgoB0CyRyAAA",
    "base64"
  );
  const h = loadArchiveHarness({ currentPath: "work" });
  const calls = [];
  h.setFetch(async (url, init) => {
    calls.push({ url, init });
    return new Response(JSON.stringify({ format: "7z", status: "unsupported", reason: "unsupported_format", entries: [] }), {
      status: 200,
      headers: { "Content-Type": "application/json" }
    });
  });
  await h.showPreviewModal("bundle.7z", "7z", new Blob([fixture]), "bundle.7z", null, "main.gbai");
  const meta = h.byClass("gb-preview-metadata")[0];
  ok(meta, "7z metadata card rendered");
  eq(meta.getAttribute("data-metadata-status"), "metadata-ok");
  const facts = {};
  h.all(meta, node => node.getAttribute("data-fact-key")).forEach(row => {
    const dd = h.all(row, node => node.tagName === "DD")[0];
    if (dd) facts[row.getAttribute("data-fact-key")] = dd.textContent;
  });
  eq(facts.container, "7z");
  eq(facts.formatVersion, "0.4");
  eq(facts.encrypted, "No");
  eq(facts.entryCount, "3");
  ok((facts.topLevelNames || "").includes("hello.txt"), "7z top-level entries in card");
  ok((facts.topLevelNames || "").includes("folder"), "7z folder entry in card");
  const noPreview = h.byClass("gb-preview-no-preview")[0];
  ok(noPreview && /not supported for listing or extraction/i.test(noPreview.textContent),
    "7z keeps the typed unsupported extraction/no-listing state");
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
