"use strict";

/* Offline regression for #4541 — run with `node xrm-historical.test.js`. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const read = (rel) => fs.readFileSync(path.join(__dirname, rel), "utf8");
const readRoot = (rel) => fs.readFileSync(path.join(__dirname, "../../../..", rel), "utf8");
const script = read("xrm-historical.js");
const extra = read("xrm-extra-views.js");
const workspace = read("xrm-workspace.js");
const html = read("xrm.html");
const fixturePath = path.join(__dirname, "../../../../botserver/crates/botxrm/fixtures/historical_intelligence_sample.json");
const fixture = JSON.parse(fs.readFileSync(fixturePath, "utf8"));
const backend = [
  "historical_intelligence.rs",
  "historical_intelligence/builders.rs",
  "historical_intelligence/apply.rs"
].map((file) => readRoot("botserver/crates/botxrm/src/" + file)).join("\n");

const checks = [];
function check(name, condition) {
  checks.push(name);
  assert.ok(condition, name);
}

check("xrm.html loads the historical importer and tab", html.includes("/suite/xrm/xrm-historical.js") &&
  html.includes('data-view="historical"') && html.includes('data-i18n="xrm-historical"'));
check("workspace wires the historical view", workspace.includes("historical:") &&
  workspace.includes("window.loadXrmHistorical"));
check("panel markup carries the inventory form", extra.includes('id="xrm-historical-view"') &&
  extra.includes('id="xrm-historical-inventory"') && extra.includes('id="xrm-historical-bucket"') &&
  extra.includes('id="xrm-historical-preview"') && extra.includes('id="xrm-historical-apply"') &&
  extra.includes('id="xrm-historical-status"'));
check("status region is announced", extra.includes('id="xrm-historical-status" role="status" aria-live="polite"'));
check("importer calls the owned historical endpoint", script.includes("/api/xrm/historical/import"));
check("importer supports dry run and apply", script.includes('mode: mode === "apply" ? "apply" : "dry_run"') &&
  script.includes('run("dry_run")') && script.includes('run("apply")'));
check("importer renders metadata-safe text only", !script.includes("innerHTML") &&
  !script.includes("eval(") && script.includes("textContent"));
check("importer reports unmatched, duplicates, sensitive and errors",
  script.includes("xrm-historical-unmatched") && script.includes("xrm-historical-duplicates") &&
  script.includes("xrm-historical-sensitive") && script.includes("xrm-historical-errors"));
check("importer shows archive attachment links", script.includes("xrm-historical-attachment") &&
  script.includes("attachment_id"));

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = [
  "xrm-historical", "xrm-historical-heading", "xrm-historical-summary",
  "xrm-historical-choose-file", "xrm-historical-inventory",
  "xrm-historical-inventory-placeholder", "xrm-historical-bucket",
  "xrm-historical-bucket-placeholder", "xrm-historical-preview",
  "xrm-historical-apply", "xrm-historical-loading", "xrm-historical-running",
  "xrm-historical-parse-error", "xrm-historical-file-required",
  "xrm-historical-request-failed", "xrm-historical-preview-done",
  "xrm-historical-done", "xrm-historical-scanned", "xrm-historical-planned",
  "xrm-historical-applied", "xrm-historical-already", "xrm-historical-unmatched",
  "xrm-historical-duplicates", "xrm-historical-sensitive", "xrm-historical-errors",
  "xrm-historical-records", "xrm-historical-empty", "xrm-historical-path",
  "xrm-historical-account", "xrm-historical-deal", "xrm-historical-attachment",
  "xrm-historical-confidential"
];
locales.forEach((locale) => {
  const catalogs = fs.readdirSync(path.join(__dirname, "../../../../botlib/locales", locale))
    .filter((name) => name.endsWith(".ftl"))
    .map((name) => readRoot("botlib/locales/" + locale + "/" + name))
    .join("\n");
  keys.forEach((key) => {
    assert.ok(new RegExp("^" + key + "\\s*=", "m").test(catalogs), locale + " missing " + key);
  });
});

check("fixture covers proposals and contracts with metadata", Array.isArray(fixture.files) &&
  fixture.files.length === 3 &&
  fixture.files.some((file) => file.kind === "proposal") &&
  fixture.files.some((file) => file.kind === "contract") &&
  fixture.files.every((file) => typeof file.path === "string" && file.path.startsWith("Clients/")));
check("backend exposes deterministic scoped import contracts",
  backend.includes("historical_import_key") && backend.includes("historical_source") &&
  backend.includes("xrm_attachments") && backend.includes("xrm_activities") &&
  backend.includes("normalize_path") && backend.includes("archive_bucket"));

console.log("xrm-historical regression passed (" + checks.length + " checks)");
