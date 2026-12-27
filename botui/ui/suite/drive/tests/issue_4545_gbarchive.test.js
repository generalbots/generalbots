"use strict";

/* #4545 — Drive mirrored {branch}.gbarchive bucket wiring, endpoints,
   locale catalog parity and documentation (offline source checks). */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const LOCALES = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
let passed = 0;
const tests = [];
function test(name, fn) { tests.push([name, fn]); }
function ok(condition, message) { assert.ok(condition, message || "assertion failed"); }
function eq(actual, expected, message) { assert.deepStrictEqual(actual, expected, message); }

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function ftlKeys(source) {
  const keys = [];
  for (const line of source.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const index = trimmed.indexOf("=");
    if (index > 0) keys.push(trimmed.slice(0, index).trim());
  }
  return keys;
}

test("gbarchive routes merge inside the drive feature block without dropping existing routes", () => {
  const setup = read("botserver/src/main_module/routes/api_setup.rs");
  const start = setup.indexOf('#[cfg(feature = "drive")]');
  const authMarker = "ApiUrls::AUTH";
  const end = setup.indexOf(authMarker, start);
  ok(start >= 0 && end > start, "drive feature block located before auth route");
  const block = setup.slice(start, end);
  const mergeLine = "api_router = api_router.merge(botdrive::gbarchive::configure());";
  eq(setup.split(mergeLine).length - 1, 1, "gbarchive configure merged exactly once");
  ok(block.includes(mergeLine), "gbarchive configure merged inside the drive feature block");
  for (const route of [
    "/api/files/bots", "/api/files/export", "/api/files/archive",
    "/api/files/archive/extract", "/api/files/archive/compress", "/api/files/list"
  ]) {
    ok(block.includes('"' + route + '"'), "existing drive route kept: " + route);
  }
});

test("gbarchive configure exposes all five endpoints and production handlers stay panic-free", () => {
  const handlers = read("botserver/crates/botdrive/src/gbarchive/handlers.rs");
  for (const [route, method] of [
    ["/api/files/archive/location", "get"],
    ["/api/files/archive/list", "get"],
    ["/api/files/archive/move", "post"],
    ["/api/files/archive/restore", "post"],
    ["/api/files/archive/audit", "get"]
  ]) {
    ok(handlers.includes('"' + route + '", ' + method + "("),
      "configure missing " + method + " " + route);
  }
  const dir = path.join(ROOT, "botserver", "crates", "botdrive", "src", "gbarchive");
  const sources = fs.readdirSync(dir)
    .filter(name => name.endsWith(".rs") && name !== "tests.rs" && name !== "fixture.rs");
  ok(sources.length >= 9, "gbarchive modules present");
  for (const name of sources) {
    const source = fs.readFileSync(path.join(dir, name), "utf8");
    ok(!/\.unwrap\(\)|\.expect\(|panic!|todo!|unimplemented!|#\[allow/.test(source),
      name + " contains a forbidden production pattern");
  }
});

test("Drive Archive tab is wired to the gbarchive module and API", () => {
  const html = read("botui/ui/suite/drive/drive.html");
  ok(html.includes('data-tab="archive"'), "Archive tab button present");
  ok(html.includes('data-i18n="drive-gbarchive-tab"'), "Archive tab translated");
  const loader = read("botui/ui/suite/drive/drive-module-loader.js");
  ok(loader.includes("/suite/drive/modules/16_gbarchive.js"), "gbarchive module loaded");
  const init = read("botui/ui/suite/drive/modules/99_init.js");
  ok(/case "archive":[\s\S]*?loadArchiveBucketTab/.test(init),
    "archive tab dispatches to loadArchiveBucketTab");
  const moduleSource = read("botui/ui/suite/drive/modules/16_gbarchive.js");
  for (const endpoint of ["/archive/list", "/archive/move", "/archive/restore"]) {
    ok(moduleSource.includes(endpoint), "gbarchive UI missing " + endpoint);
  }
  ok(moduleSource.includes("window.DriveArchiveBucket"), "restore/move API exposed");
  ok(moduleSource.includes("window.loadArchiveBucketTab"), "tab loader exposed");
  ok(moduleSource.includes("Move to archive"), "context menu action present");
});

test("all ten locales ship matching drive-gbarchive keys used by the UI", () => {
  const en = read("botlib/locales/en/drive-gbarchive.ftl");
  const enKeys = ftlKeys(en);
  ok(enKeys.length >= 15, "english gbarchive catalog complete");
  const moduleSource = read("botui/ui/suite/drive/modules/16_gbarchive.js");
  const used = [];
  const pattern = /archiveT\("([^"]+)"/g;
  let match;
  while ((match = pattern.exec(moduleSource))) used.push(match[1]);
  ok(used.length > 0, "module uses translated keys");
  for (const key of used) ok(enKeys.includes(key), "missing english key " + key);
  ok(enKeys.includes("drive-gbarchive-tab"), "drive.html tab key present");
  for (const locale of LOCALES) {
    const file = path.join(ROOT, "botlib", "locales", locale, "drive-gbarchive.ftl");
    ok(fs.existsSync(file), "missing locale catalog " + locale);
    eq(ftlKeys(fs.readFileSync(file, "utf8")), enKeys, locale + " gbarchive keys differ");
  }
});

test("docs and location resolver reference the branch sibling gbarchive bucket", () => {
  const keyFor = read("botserver/crates/botbasic_core/src/utils/key_for.rs");
  ok(keyFor.includes("pub fn archive_bucket"), "archive_bucket resolver present");
  ok(keyFor.includes("pub fn archive_key_for"), "archive_key_for resolver present");
  const filesApi = read("botbook/src/08-rest-api-tools/files-api.md");
  ok(filesApi.includes("{branch}.gbarchive"), "files-api documents archive bucket");
  for (const endpoint of [
    "/api/files/archive/location", "/api/files/archive/list",
    "/api/files/archive/move", "/api/files/archive/restore",
    "/api/files/archive/audit"
  ]) {
    ok(filesApi.includes(endpoint), "files-api missing " + endpoint);
  }
  const driveDocs = read("botbook/src/07-user-interface/apps/drive.md");
  ok(driveDocs.includes("{branch}.gbarchive"), "Drive docs document archive bucket");
  ok(driveDocs.includes("BotDriveLocation::archive_bucket"), "Drive docs cite resolver");
  const storageDocs = read("botbook/src/02-architecture-packages/gbdrive.md");
  ok(storageDocs.includes("{branch}.gbarchive"), "storage docs document archive bucket");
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
