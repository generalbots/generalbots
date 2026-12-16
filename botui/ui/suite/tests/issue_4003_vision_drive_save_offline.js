#!/usr/bin/env node
"use strict";

/*
 * #4003 — Vision → Drive: save a reviewed result as a separate file and
 * reopen the exact output.
 *
 * Offline regression over the shipped modules:
 *   1. exact UTF-8 bytes (accents, emoji, line endings) and the reviewed
 *      correction, with the source text/hash unchanged;
 *   2. plain text carries only the reviewed text, JSON keeps the technical
 *      record and both hashes;
 *   3. collision-safe names, Cancel, denied folder, insufficient space;
 *   4. a lost acknowledgement is resolved by reading the destination first —
 *      retry adopts the earlier write instead of duplicating or overwriting;
 *   5. reopen by the returned identity verifies folder, filename, version and
 *      reports changed bytes;
 *   6. the dialog's copy exists in all ten locale catalogues and its CSS uses
 *      identity tokens with 44 px actions.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4003_vision_drive_save_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ko", "ja", "zh-CN"];
const MODULES = path.join(SUITE, "vision", "modules");

require(path.join(MODULES, "23_vision_drive_format.js"));
require(path.join(MODULES, "23_vision_drive_core.js"));
const F = globalThis.GBVisionDriveFormat;
const C = globalThis.GBVisionDriveCore;

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

const SOURCE = "Fatura nº 0001\r\nLinha um: café — AB1O\r\nTotal: 12,50 € ✅\r\n";
const REVIEWED = "Fatura nº 0001\nLinha um: café — AB10\nTotal: 12,50 € ✅\n";

function fixture(extra) {
  return Object.assign({
    id: "run-4003",
    kind: "ocr",
    status: "completed",
    created_at: "2026-12-15T10:00:00Z",
    text: SOURCE,
    evidence: { sha256: "a".repeat(64), bytes: 4096 },
    parameters: { filename: "scan.png" }
  }, extra || {});
}

function fakeTransport(seed) {
  const files = Object.assign({}, seed || {});
  const state = { files, writes: [], reads: [], failNext: null, loseAck: false };
  return {
    state,
    list: async function (folder) {
      return Object.keys(files)
        .filter(function (key) { return F.folderOf(key) === folder; })
        .map(function (key) { return { name: F.fileNameOf(key), path: key, is_dir: false }; });
    },
    write: async function (snapshot) {
      if (state.failNext) {
        const error = state.failNext;
        state.failNext = null;
        throw error;
      }
      files[snapshot.path] = Buffer.from(snapshot.contentBase64, "base64").toString("utf8");
      state.writes.push(snapshot);
      if (state.loseAck) {
        state.loseAck = false;
        throw { status: 0, message: "connection lost", ambiguous: true };
      }
      return { bucket: "b1", path: snapshot.path };
    },
    read: async function (target) {
      state.reads.push(target.path);
      if (!(target.path in files)) throw { status: 404, message: "HTTP 404" };
      return files[target.path];
    },
    versions: async function () {
      return [{ stamp: "2026-12-15T10:05:00Z", version: "v/2026-12-15T10:05:00Z" }];
    }
  };
}

async function main() {
  const hashBefore = F.checksum(F.utf8Bytes(SOURCE));

  /* 1 — exact bytes and provenance. */
  const textOut = F.serialize(fixture(), {
    folder: "output", format: "txt", reviewedText: REVIEWED
  });
  check(textOut.ok, "txt export serialized");
  check(Buffer.from(textOut.bytes).equals(Buffer.from(REVIEWED, "utf8")),
    "txt bytes are exactly the reviewed UTF-8 text");
  check(textOut.text === REVIEWED, "no BOM, no trailing newline added");
  check(!/\r/.test(textOut.text), "line endings normalized to \\n");
  check(textOut.text.indexOf("café") > 0 && textOut.text.indexOf("✅") > 0,
    "accents and non-Latin-1 characters preserved");
  check(textOut.text.indexOf("AB10") > 0 && textOut.text.indexOf("AB1O") < 0,
    "reviewed correction is what gets exported");
  check(textOut.text.indexOf("a".repeat(64)) < 0 && textOut.text.indexOf("run-4003") < 0,
    "plain text keeps the source and technical record out");
  check(F.checksum(F.utf8Bytes(SOURCE)) === hashBefore, "source text/hash stays unchanged");
  check(textOut.snapshot.revision === textOut.checksum, "txt revision names the bytes");

  /* 2 — JSON keeps both sides; md only when the engine returned it. */
  const jsonOut = F.serialize(fixture(), {
    folder: "output", format: "json", reviewedText: REVIEWED
  });
  const parsed = JSON.parse(jsonOut.text);
  check(parsed.run.id === "run-4003" && parsed.revision === jsonOut.snapshot.revision,
    "JSON names the run and the edit revision");
  check(parsed.source.sha256 === "a".repeat(64), "JSON keeps the source hash");
  check(parsed.result.original_text.indexOf("AB1O") > 0 &&
    parsed.result.reviewed_text.indexOf("AB10") > 0, "JSON keeps original and reviewed text");
  check(parsed.result.original_checksum !== parsed.result.reviewed_checksum,
    "original and reviewed exports differ");
  check(jsonOut.text.endsWith("\n"), "JSON ends with one newline");
  check(F.formatsFor(fixture()).indexOf("md") < 0, "Markdown is not offered without a Markdown result");
  const withMd = fixture({ outputs: { markdown: "# Receipt\n\nAB10\n" } });
  check(F.formatsFor(withMd).indexOf("md") > 0, "Markdown offered when the result backs it");
  const mdOut = F.serialize(withMd, { format: "md", reviewedText: REVIEWED });
  check(mdOut.text === "# Receipt\n\nAB10\n", "Markdown export is the returned Markdown");
  const empty = F.serialize(fixture({ text: "", evidence: {} }), { format: "txt" });
  check(!empty.ok && ["empty_text", "unsupported_format"].indexOf(empty.error) >= 0,
    "empty result refuses a text file");
  check(F.formatsFor(fixture({ text: "", evidence: {} })).join(",") === "json",
    "empty result still offers the truthful JSON record");

  /* 3 — names: new name by default, counter on collision. */
  check(F.uniqueFileName(fixture(), "txt", []) === "scan - reviewed.txt",
    "default is a new recognizable name, never the source name");
  check(F.uniqueFileName(fixture(), "txt", ["SCAN - REVIEWED.TXT"]) === "scan - reviewed (2).txt",
    "name collision is case-insensitive and adds a counter");
  check(F.uniqueFileName(fixture(), "txt", ["scan - reviewed.txt", "scan - reviewed (2).txt"]) ===
    "scan - reviewed (3).txt", "two collisions keep counting");
  check(F.withExtension("scan - reviewed.txt", "json") === "scan - reviewed.json",
    "format change swaps the extension");
  check(F.joinPath("project/b", "scan - reviewed.txt") === "project/b/scan - reviewed.txt",
    "destination and filename join into the Drive path");

  /* 4 — happy path. */
  let transport = fakeTransport();
  let session = C.createSession(fixture(), {
    folder: "project/b", format: "txt", reviewedText: REVIEWED
  });
  await C.save(session, transport);
  check(session.state === "saved", "first save succeeds");
  check(transport.state.writes.length === 1, "exactly one write");
  check(transport.state.files["project/b/scan - reviewed.txt"] === REVIEWED,
    "the stored file is the reviewed result");
  check(session.receipt.folder === "project/b" &&
    session.receipt.fileName === "scan - reviewed.txt", "receipt names folder and filename");

  /* 5 — Cancel never writes. */
  transport = fakeTransport();
  session = C.createSession(fixture(), { folder: "project/b", format: "txt", reviewedText: REVIEWED });
  check(session.cancel() === true, "Cancel is allowed before the write");
  await C.save(session, transport);
  check(session.state === "cancelled" && transport.state.writes.length === 0,
    "cancelled session never writes");

  /* 6 — denied folder and insufficient space retain the review. */
  transport = fakeTransport();
  transport.state.failNext = { status: 403, message: "HTTP 403" };
  session = C.createSession(fixture(), { folder: "locked", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  check(session.state === "failed" && session.uncertain === false,
    "denied folder is a definite failure");
  check(session.review.reviewedText.indexOf("AB10") > 0, "corrections retained after denial");
  check(session.receipt === null && transport.state.writes.length === 0, "no receipt, no write");

  transport = fakeTransport();
  transport.state.failNext = { status: 507, message: "HTTP 507" };
  session = C.createSession(fixture(), { folder: "full", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  check(session.state === "failed", "insufficient space is a definite failure");
  await C.save(session, transport);
  check(session.state === "saved" && transport.state.writes.length === 1,
    "retry after space is freed writes once");

  /* 7 — collision on the first write: rename, never overwrite. */
  transport = fakeTransport({ "project/b/scan - reviewed.txt": "someone else" });
  session = C.createSession(fixture(), { folder: "project/b", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  check(session.state === "saved" && session.recovery === "renamed", "collision renames");
  check(transport.state.files["project/b/scan - reviewed.txt"] === "someone else",
    "the existing file is untouched");
  check(transport.state.files["project/b/scan - reviewed (2).txt"] === REVIEWED,
    "the reviewed copy lands beside it");

  /* 8 — lost acknowledgement: resolve, then adopt. */
  transport = fakeTransport();
  transport.state.loseAck = true;
  session = C.createSession(fixture(), { folder: "project/b", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  check(session.state === "uncertain" && session.uncertain === true,
    "lost acknowledgement leaves the session uncertain");
  check(transport.state.writes.length === 1, "the bytes may already be on the server");
  await C.save(session, transport);
  check(session.state === "saved" && session.receipt.recovered === true,
    "retry reads the folder and adopts the earlier write");
  check(transport.state.writes.length === 1, "retry does not post the bytes twice");
  check(Object.keys(transport.state.files).length === 1, "retry creates no duplicate file");

  /* 9 — lost acknowledgement with foreign bytes at that name. */
  transport = fakeTransport();
  transport.state.loseAck = true;
  session = C.createSession(fixture(), { folder: "project/b", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  transport.state.files["project/b/scan - reviewed.txt"] = "foreign edit";
  await C.save(session, transport);
  check(session.state === "saved" && transport.state.writes.length === 2,
    "uncertain write with different bytes writes a new copy");
  check(transport.state.files["project/b/scan - reviewed.txt"] === "foreign edit",
    "the foreign bytes stay untouched");
  check(transport.state.files["project/b/scan - reviewed (2).txt"] === REVIEWED,
    "the reviewed copy uses the next free name");

  /* 10 — reopen by the returned identity. */
  transport = fakeTransport();
  session = C.createSession(fixture(), { folder: "project/b", format: "txt", reviewedText: REVIEWED });
  await C.save(session, transport);
  let opened = await C.openSaved(session.receipt, transport);
  check(opened.ok, "saved file reopens by id/path");
  check(opened.text === REVIEWED, "reopened bytes are exactly the reviewed output");
  check(opened.receipt.folder === "project/b" && opened.receipt.fileName === "scan - reviewed.txt",
    "reopen verifies folder and filename");
  check(opened.version === "2026-12-15T10:05:00Z", "reopen reports the stored version");
  transport.state.files["project/b/scan - reviewed.txt"] = REVIEWED + "tampered";
  opened = await C.openSaved(session.receipt, transport);
  check(!opened.ok && opened.error === "changed", "changed bytes are reported, not shown as success");

  /* 11 — helpers. */
  const emoji = F.utf8Bytes("aé✅");
  check(Buffer.from(emoji).toString("hex") === "61c3a9e29c85", "UTF-8 encoder handles accents and emoji");
  check(Buffer.from(F.bytesToBase64(emoji), "base64").equals(Buffer.from(emoji)),
    "base64 round-trip keeps every byte");
  check(F.folderOf("project/b/scan.txt") === "project/b" &&
    F.fileNameOf("project/b/scan.txt") === "scan.txt", "path helpers split folder and file");

  /* 12 — shipped dialog wiring, catalogues and tokens. */
  const save = fs.readFileSync(path.join(MODULES, "23_vision_drive_save.js"), "utf8");
  const dialog = fs.readFileSync(path.join(MODULES, "23_vision_drive_dialog.js"), "utf8");
  const html = fs.readFileSync(path.join(SUITE, "vision", "vision.html"), "utf8");
  const order = ["23_vision_drive_format.js", "23_vision_drive_core.js",
    "23_vision_drive_transport.js", "23_vision_drive_dialog.js",
    "23_vision_drive_save.js", "vision.js"];
  let cursor = -1;
  order.forEach(function (file) {
    const index = html.indexOf(file);
    check(index > cursor, "vision.html loads " + file + " after the previous module");
    cursor = index;
  });
  const used = Array.from(new Set(Array.from(
    (save + dialog).matchAll(/t\("(vision-drive-[a-z0-9-]+)"/g),
    function (match) { return match[1]; })));
  check(used.length >= 30, "the dialog uses its catalogue keys, not literals");

  const english = fs.readFileSync(path.join(ROOT, "botlib", "locales", "en",
    "vision-drive-save.ftl"), "utf8");
  const englishKeys = Array.from(english.matchAll(/^([a-z0-9-]+) = /gm),
    function (match) { return match[1]; });
  check(LOCALES.length === 10, "ten shipped catalogues");
  LOCALES.forEach(function (locale) {
    const file = path.join(ROOT, "botlib", "locales", locale, "vision-drive-save.ftl");
    check(fs.existsSync(file), locale + " catalogue exists");
    const text = fs.readFileSync(file, "utf8");
    const keys = Array.from(text.matchAll(/^([a-z0-9-]+) = /gm), function (match) { return match[1]; });
    check(keys.join(",") === englishKeys.join(","), locale + " has the same keys in the same order");
    used.forEach(function (key) {
      check(keys.indexOf(key) >= 0, locale + " translates " + key);
    });
  });
  check(englishKeys.indexOf("vision-drive-save-summary") >= 0 &&
    englishKeys.indexOf("vision-drive-uncertain") >= 0, "summary and uncertain copy are catalogued");
  const pt = fs.readFileSync(path.join(ROOT, "botlib", "locales", "pt-BR",
    "vision-drive-save.ftl"), "utf8");
  check(pt.indexOf("Salvar resultado no Drive") > 0 && pt.indexOf("Não há texto revisado") > 0,
    "pt-BR copy is translated, including long labels");

  const css = fs.readFileSync(path.join(SUITE, "vision", "vision-drive-save.css"), "utf8");
  const cssRules = css.replace(/\/\*[\s\S]*?\*\//g, "");
  check(!/#[0-9a-fA-F]{3,8}\b/.test(cssRules), "CSS uses identity tokens, not hex colours");
  check(css.indexOf("var(--id-focus)") > 0, "focus ring uses the identity token");
  check(css.indexOf("min-block-size: 44px") > 0, "actions keep 44 px touch targets");
  check(css.indexOf("@media (max-width: 550px)") > 0, "compact layout stacks the comparison");

  await uiJourney();

  console.log("issue_4003_vision_drive_save_offline: " + passed + " checks passed");
}

/* The shipped dialog + mount module in a tiny DOM: default name, preview,
 * save, reopen the exact bytes, and Back returning to the same caret. */
async function uiJourney() {
  const document = createDocument();
  const root = document.createElement("div");
  root.setAttribute("data-gb-app", "vision");
  const actions = document.createElement("div");
  actions.className = "results-actions";
  const resultsBody = document.createElement("div");
  resultsBody.id = "resultsBody";
  const details = document.createElement("details");
  details.className = "vision-raw";
  const raw = document.createElement("pre");
  const record = fixture();
  raw.textContent = JSON.stringify({
    id: record.id, kind: record.kind, status: record.status,
    evidence: record.evidence, parameters: record.parameters, created_at: record.created_at
  });
  details.appendChild(raw);
  resultsBody.appendChild(details);
  const area = document.createElement("textarea");
  area.id = "visionRecognizedText";
  area.value = REVIEWED;
  area.setAttribute("data-original-text", SOURCE);
  area.setSelectionRange = function (start, end) {
    this.selectionStart = start;
    this.selectionEnd = end;
  };
  root.appendChild(actions);
  root.appendChild(resultsBody);
  root.appendChild(area);
  document.body.appendChild(root);

  const uiTransport = fakeTransport();
  const baseList = uiTransport.list;
  uiTransport.list = async function (folder) {
    const items = await baseList(folder);
    if (folder === "") items.push({ path: "output/vision", name: "vision", is_dir: true });
    return items;
  };
  const sandbox = {
    console: console, document: document, setTimeout: setTimeout, clearTimeout: clearTimeout,
    gbT: function (key, fallback) { return fallback || key; },
    GBVisionDriveFormat: F, GBVisionDriveCore: C, GBVisionDriveTransport: uiTransport
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "23_vision_drive_dialog.js"), "utf8"),
    sandbox, { filename: "23_vision_drive_dialog.js" });
  vm.runInContext(fs.readFileSync(path.join(MODULES, "23_vision_drive_save.js"), "utf8"),
    sandbox, { filename: "23_vision_drive_save.js" });
  const button = root.querySelector("#btnSaveToDrive");
  check(button && button.disabled === false, "the Vision result offers Save result to Drive");
  check(sandbox.document.head.children.some(function (node) {
    return node.id === "visionDriveSaveStyle";
  }), "the dialog loads its own identity-token stylesheet");

  document.activeElement = area;
  area.selectionStart = 3;
  area.selectionEnd = 7;
  const ctx = sandbox.GBVisionDriveSave.open(root);
  await new Promise(function (resolve) { setTimeout(resolve, 10); });
  check(ctx && ctx.session && ctx.session.output, "the dialog snapshots the run and reviewed text");
  check(ctx.reviewed.value === REVIEWED, "the reviewed text (not the original) is offered");
  check(ctx.name.value === "scan - reviewed.txt", "the filename defaults to a new recognizable name");
  check(ctx.folder.value === "output/vision", "an existing project folder is preselected");
  check(ctx.format.children.map(function (node) { return node.value; }).join(",") === "txt,json",
    "only formats backed by the result are offered");
  check(ctx.summary.textContent.indexOf("run-4003") > 0 &&
    ctx.summary.textContent.indexOf("scan - reviewed.txt") > 0,
    "the summary names the run, revision, format, folder and filename before writing");

  ctx.save.click();
  await new Promise(function (resolve) { setTimeout(resolve, 10); });
  check(ctx.session.state === "saved" && uiTransport.state.writes.length === 1,
    "the dialog writes one separate file");
  check(ctx.receipt.hidden === false &&
    ctx.receipt.textContent.indexOf("Saved scan - reviewed.txt") >= 0,
    "the receipt names the saved file");
  check(uiTransport.state.files["output/vision/scan - reviewed.txt"] === REVIEWED,
    "the stored bytes carry the reviewed correction");

  const open = ctx.receipt.querySelectorAll("button").filter(function (node) {
    return node.textContent === "Open saved file";
  })[0];
  open.click();
  await new Promise(function (resolve) { setTimeout(resolve, 10); });
  const reopened = root.querySelector("#visionDriveReopened");
  check(reopened && reopened.textContent === REVIEWED, "Open saved file shows the exact bytes again");
  check(ctx.status.textContent.indexOf("Reopened") >= 0 &&
    ctx.status.textContent.indexOf("output/vision") >= 0 &&
    ctx.status.textContent.indexOf("2026-12-15T10:05:00Z") >= 0,
    "reopening reports folder, filename and version");

  document.activeElement = null;
  area.selectionStart = 0;
  area.selectionEnd = 0;
  root.querySelector("#visionDriveBack").click();
  check(!root.querySelector("#vision-drive-save"), "Back closes the dialog");
  check(document.activeElement === area && area.selectionStart === 3 && area.selectionEnd === 7,
    "Back returns to the same result and caret");

  const again = sandbox.GBVisionDriveSave.open(root);
  await new Promise(function (resolve) { setTimeout(resolve, 10); });
  again.cancel.click();
  check(uiTransport.state.writes.length === 1 && !root.querySelector("#vision-drive-save"),
    "Cancel closes without writing or duplicating");
}

main().catch(function (error) {
  console.error(error);
  process.exit(1);
});
