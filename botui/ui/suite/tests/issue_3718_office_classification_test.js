#!/usr/bin/env node
"use strict";
/*
 * #3718 — derived Office artifacts keep the source classification.
 *
 * Offline only: the shared client policy is executed in a vm, and the shipped
 * preview/thumbnail/export wiring plus all ten catalogs are pinned by source
 * contract. No browser, server, Drive or package fixture is touched.
 *
 * Run: node botui/ui/suite/tests/issue_3718_office_classification_test.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const POLICY = path.join(ROOT, "botui/ui/suite/js/artifact-classification.js");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function load(gbT) {
  const sandbox = { console };
  if (gbT) sandbox.gbT = gbT;
  vm.runInNewContext(fs.readFileSync(POLICY, "utf8"), sandbox, { filename: POLICY });
  check(!!sandbox.GBArtifactClassification, "the shared policy exports its API");
  return sandbox.GBArtifactClassification;
}
function headers(map) {
  return { headers: { get: (name) => (map[name] === undefined ? null : map[name]) } };
}
function classification(level, extra) {
  return Object.assign({
    level,
    label: "Fixture " + level,
    exportAuthorized: false,
    shareable: false,
    audience: []
  }, extra || {});
}

// 1. Refusals, level labels and alternatives are translatable.
(function policyCopies() {
  const english = load();
  check(english.labelFor("confidential") === "Confidential", "English level label is the fallback");
  const missing = english.evaluate({ artifact: "preview", classification: english.normalize({}) });
  check(missing.code === "classification_missing", "missing classification is refused");
  check(/no classification/.test(missing.explanation), "English refusal copy is the fallback");
  check(english.messageForCode("classification_missing") === missing.explanation,
    "the service code resolves the same localized copy");

  const localized = load((key, fallback) => "T:" + key);
  check(localized.labelFor("restricted") === "T:artifact-classification-level-restricted",
    "a level label goes through the catalog");
  const labelled = localized.evaluate({
    artifact: "preview",
    classification: localized.normalize({ level: "restricted", label: "" }),
    grant: { view: true }
  });
  check(labelled.code === "classification_label_missing",
    "a restricted preview without an authored label is refused");
  check(labelled.explanation === "T:artifact-classification-label-missing",
    "the refusal explanation goes through the catalog");
  check(labelled.alternative === "T:artifact-classification-label-missing-alt",
    "the approved alternative goes through the catalog");
  check(localized.alternativeForCode("artifact_export_policy_denied") ===
    "T:artifact-classification-export-policy-alt", "export alternative is localized");
  const audience = localized.evaluate({
    artifact: "reshare",
    classification: localized.normalize(classification("confidential", {
      label: "Brief", shareable: true
    })),
    grant: { view: true, reshare: true }
  });
  check(audience.explanation === "T:artifact-classification-reshare-audience",
    "the missing-audience refusal has its own catalog key");
})();

// 2. Preview and export headers fail closed, and no metadata is invented.
(function artifactWire() {
  const policy = load();
  const empty = policy.classificationFromHtml("<div class=\"gb-office-preview\">body</div>");
  check(empty === null, "a preview fragment without classification stays unclassified");
  const preview = policy.classificationFromHtml(
    '<div class="gb-office-preview" data-classification="restricted"' +
    ' data-classification-label="Project &lt;X&gt; &#x27;Y&#x27;" data-watermark="PROJECT &amp; X">' +
    '<span class="gb-classification-badge">Project &lt;X&gt;</span></div>'
  );
  check(preview && preview.level === "restricted", "the preview level is read from the fragment");
  check(preview.label === "Project <X> 'Y'", "the escaped preview label is decoded");
  check(preview.watermark === "PROJECT & X", "the escaped watermark is decoded");

  const metadata = {
    artifact: "export", classification: "confidential", label: "Customer data",
    durable: true, downgraded: false
  };
  const response = headers({ "x-gb-artifact-metadata": JSON.stringify(metadata) });
  const parsed = policy.metadataFromResponse(response);
  check(parsed && parsed.label === "Customer data", "export metadata is read from the header");
  check(policy.readResponse(response).level === "confidential", "readResponse normalizes the header");
  check(policy.readResponse(response).label === "Customer data",
    "readResponse keeps the authored label from a service metadata header");
  check(policy.metadataFromResponse(headers({})) === null,
    "a response without classifier metadata returns null, not a public default");
  check(policy.readResponse(headers({ "x-gb-artifact-metadata": "{bad" })).code === "classification_invalid",
    "an unreadable header is refused");
})();

// 3. Thumbnail downgrade is explicit and the banner escapes authored text.
(function thumbnail() {
  const policy = load();
  const watermarked = policy.normalize(classification("restricted", {
    label: "Project <X>", watermark: "PROJECT & X", exportAuthorized: true
  }));
  const decision = policy.evaluate({ artifact: "thumbnail", classification: watermarked, grant: { view: true } });
  check(decision.outcome === "downgrade", "a watermark-only thumbnail is a downgrade");
  check(decision.metadata.downgraded === true, "the downgrade is explicit");
  const banner = policy.bannerHtml(decision.metadata);
  check(banner.includes("Project &lt;X&gt;"), "the banner escapes the authored label");
  check(banner.includes("PROJECT &amp; X"), "the banner escapes the watermark");
  check(banner.includes('role="status" aria-live="polite"'), "the banner is a polite status region");
  check(banner.includes('data-artifact-classified="1"'),
    "the banner marks itself so a second pass never nests another banner");
})();

// 4. Every catalog carries every key, in every locale.
(function catalogs() {
  const driveKeys = [
    "artifact-classification-downgrade",
    "artifact-classification-missing",
    "artifact-classification-expired",
    "artifact-classification-level-public",
    "artifact-classification-level-internal",
    "artifact-classification-level-confidential",
    "artifact-classification-level-restricted",
    "artifact-classification-unknown",
    "artifact-classification-view-denied",
    "artifact-classification-expiry-missing",
    "artifact-classification-label-missing",
    "artifact-classification-label-missing-alt",
    "artifact-classification-search-excerpt",
    "artifact-classification-search-excerpt-alt",
    "artifact-classification-reshare-policy",
    "artifact-classification-reshare-audience",
    "artifact-classification-print-denied",
    "artifact-classification-download-denied",
    "artifact-classification-export-denied",
    "artifact-classification-export-policy",
    "artifact-classification-export-policy-alt"
  ];
  const saveKeys = [
    "office-save-classification-export",
    "office-save-classification-downgrade"
  ];
  function values(rel, keys) {
    const text = read(rel);
    const found = {};
    keys.forEach((key) => {
      const match = new RegExp("^" + key + " = (.+)$", "m").exec(text);
      check(!!match && match[1].trim().length > 0, rel + " has " + key);
      found[key] = match ? match[1] : "";
    });
    return found;
  }
  const englishDrive = values("botlib/locales/en/ui-drive.ftl", driveKeys);
  const englishSave = values("botlib/locales/en/office-save.ftl", saveKeys);
  LOCALES.forEach((locale) => {
    if (locale === "en") return;
    const drive = values("botlib/locales/" + locale + "/ui-drive.ftl", driveKeys);
    const save = values("botlib/locales/" + locale + "/office-save.ftl", saveKeys);
    const translated = driveKeys.filter((key) => drive[key] !== englishDrive[key]).length;
    check(translated >= 15, locale + " translates the classification copy ("
      + translated + "/" + driveKeys.length + ")");
    saveKeys.forEach((key) => check(save[key] !== englishSave[key],
      locale + " translates " + key));
  });
  check(englishSave["office-save-classification-export"].includes("{label}"),
    "the export notice has its label placeholder");
  check(englishSave["office-save-classification-downgrade"].includes("{label}"),
    "the downgrade notice has its label placeholder");
  LOCALES.forEach((locale) => {
    check(read("botlib/locales/" + locale + "/office-save.ftl").split(
      "office-save-classification-export").length === 2,
    locale + " declares the export notice once");
  });
})();

// 5. Shipped wiring: preview, thumbnail and export surfaces use the policy.
(function wiring() {
  const driveApi = read("botui/ui/suite/drive/modules/02_api.js");
  check(driveApi.includes("classificationFromHtml"),
    "the Drive preview reads the classifier from the Office fragment");
  check(driveApi.includes("stampDriveClassification"),
    "the Drive preview labels the originating thumbnail");
  check(driveApi.includes("messageForCode"),
    "an Office preview refusal uses the localized explanation");

  const render = read("botui/ui/suite/drive/modules/06_render.js");
  check((render.match(/\+ driveClassificationAttributes\(file\) \+/g) || []).length === 2,
    "both the grid card and the list row emit classifier attributes");
  check(render.includes("file.classification"),
    "the row reads the listing classification instead of inventing one");

  const preview = read("botui/ui/suite/drive/modules/08_preview.js");
  check(preview.includes("classification: classification"),
    "the preview shell receives the classifier metadata");

  const docsExport = read("botui/ui/suite/docs/docs-export-helpers.js");
  check(docsExport.includes("messageForCode") && docsExport.includes("alternativeForCode"),
    "the Docs export shows a localized refusal and its alternative");
  check(docsExport.includes("exportHeaders = response.headers"),
    "the Docs export keeps the classifier headers for the save notice");

  const notice = read("botui/ui/suite/js/office-save-notice.js");
  check(notice.includes("x-gb-artifact-metadata"),
    "the Office save notice consumes the classifier header");
  check(notice.includes("classificationLine"),
    "the Office save notice renders a classification line");

  const outcomeSandbox = { console };
  outcomeSandbox.window = outcomeSandbox;
  vm.runInNewContext(read("botui/ui/suite/js/office-save-outcome.js"), outcomeSandbox,
    { filename: "office-save-outcome.js" });
  const outcome = outcomeSandbox.GBOfficeOutcome.normalize({
    success: true,
    classification: { classification: "confidential", label: "Customer data" }
  }, { kind: "export" });
  check(outcome.classification && outcome.classification.label === "Customer data",
    "the normalized export outcome carries the classifier metadata");

  const shell = read("botserver/crates/botdocs/src/preview/shell.rs");
  check(shell.includes("data-classification-label"),
    "the server Office preview exposes the authored label");
  check(shell.includes("data-watermark"),
    "the server Office preview exposes the required watermark");
  check(read("botui/ui/suite/drive/styles/drive-file-meta.css").includes(".gb-artifact-classification"),
    "the Drive thumbnail banner has identity-token styling");
})();

console.log("TOTAL: " + passed + " | PASS: " + passed + " | FAIL: 0");
console.log("classification carrier: preview, thumbnail, export, 10 catalogs");
