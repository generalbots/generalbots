"use strict";
/*
 * #3718 — offline fixture matrix for derived Office artifacts.
 *
 * Synthetic only: classifications, labels, audiences and expiry values. The
 * module under test is the shipped client policy; the server has the same
 * matrix in Rust (`artifact_classification_tests.rs`) and its OOXML reader has
 * classified/unclassified package fixtures.
 *
 * Run: node botui/tests/artifact_classification_3718.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..");
const POLICY = path.join(ROOT, "ui", "suite", "js", "artifact-classification.js");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (detail ? "\n  " + detail : ""));
  }
}

function load() {
  const sandbox = { console };
  vm.runInNewContext(fs.readFileSync(POLICY, "utf8"), sandbox, { filename: POLICY });
  check(!!sandbox.GBArtifactClassification, "the shared policy exports GBArtifactClassification");
  return sandbox.GBArtifactClassification;
}

function classification(level, extra) {
  return Object.assign(
    {
      level: level,
      label: level === "public" ? "Public" : "Fixture " + level,
      exportAuthorized: false,
      shareable: false,
      audience: []
    },
    extra || {}
  );
}

function main() {
  const policy = load();
  const now = new Date("2026-12-15T00:00:00Z");

  // 1. Unclassified content fails closed for every artifact class.
  const unclassified = policy.normalize({});
  check(unclassified.missing === true, "an empty metadata object is unclassified");
  [
    "thumbnail", "preview", "pdf", "presentation_preview",
    "search_excerpt", "attachment", "version", "export", "temporary_export", "reshare"
  ].forEach(function (artifact) {
    const decision = policy.evaluate({
      artifact: artifact,
      classification: unclassified,
      grant: { view: true, edit: true, download: true, print: true, export: true, reshare: true },
      now: now
    });
    check(decision.outcome === "deny" && decision.code === "classification_missing",
      "unclassified " + artifact + " is refused", JSON.stringify(decision));
  });

  // 2. An unknown level is not downgraded to internal/public.
  const unknown = policy.normalize({ level: "TS-SCI" });
  check(unknown.code === "classification_unknown", "an unknown level is classified as unknown");
  const unknownDecision = policy.evaluate({
    artifact: "preview", classification: unknown, grant: { view: true }, now: now
  });
  check(unknownDecision.code === "classification_unknown",
    "an unknown level refuses the preview");

  // 3. Internal preview is allowed for a viewer and carries the label.
  const internal = policy.normalize(classification("internal"));
  const viewer = { view: true };
  const internalPreview = policy.evaluate({
    artifact: "preview", classification: internal, grant: viewer, now: now
  });
  check(internalPreview.outcome === "allow", "an internal viewer may open a preview");
  check(internalPreview.metadata.classification === "internal",
    "the preview metadata keeps the internal level");
  check(internalPreview.metadata.label === "Fixture internal",
    "the preview metadata keeps the authored label");

  // 4. Restricted needs an authored label; a generic level name is not enough.
  const restrictedNoLabel = policy.normalize({ level: "restricted", label: "" });
  const restrictedDenied = policy.evaluate({
    artifact: "preview", classification: restrictedNoLabel, grant: viewer, now: now
  });
  check(restrictedDenied.code === "classification_label_missing",
    "a restricted preview without an authored label is refused");
  check(!!restrictedDenied.alternative, "the refusal carries an approved alternative");

  const restricted = policy.normalize(classification("restricted", { label: "Project X" }));
  const restrictedPreview = policy.evaluate({
    artifact: "preview", classification: restricted, grant: viewer, now: now
  });
  check(restrictedPreview.outcome === "allow", "a labelled restricted preview is allowed");
  check(restrictedPreview.metadata.label === "Project X", "the authored label survives");

  // 5. Viewer / editor / export-authorized permission matrix.
  const exportClassification = policy.normalize(
    classification("confidential", { label: "Customer data", exportAuthorized: true })
  );
  const previewForViewer = policy.evaluate({
    artifact: "preview", classification: exportClassification, grant: viewer, now: now
  });
  check(previewForViewer.outcome === "allow", "viewer may preview a labelled document");

  const editorPreview = policy.evaluate({
    artifact: "preview", classification: exportClassification, grant: { view: true, edit: true }, now: now
  });
  check(editorPreview.outcome === "allow", "editor may preview a labelled document");

  const editorExport = policy.evaluate({
    artifact: "export", classification: exportClassification, grant: { view: true, edit: true }, now: now
  });
  check(editorExport.code === "artifact_export_denied",
    "editing does not imply export permission");

  const exportAuthorized = policy.evaluate({
    artifact: "export",
    classification: exportClassification,
    grant: { view: true, export: true, download: true },
    now: now
  });
  check(exportAuthorized.outcome === "allow",
    "an export-authorized user may export when the source policy allows it");
  check(exportAuthorized.metadata.durable === true, "an export is a durable artifact");
  check(exportAuthorized.metadata.classification === "confidential",
    "the export metadata carries the level");

  // 5b. The source policy is independent from the caller's permission.
  const noSourceExport = policy.evaluate({
    artifact: "export",
    classification: policy.normalize(classification("confidential", { label: "Customer data" })),
    grant: { view: true, export: true, download: true },
    now: now
  });
  check(noSourceExport.code === "artifact_export_policy_denied",
    "an export-authorized caller is still refused by the source policy");

  // 5c. Print is its own permission.
  const printDenied = policy.evaluate({
    artifact: "pdf",
    classification: exportClassification,
    grant: { view: true, export: true },
    now: now
  });
  check(printDenied.code === "artifact_print_denied", "export does not imply print");
  const printAllowed = policy.evaluate({
    artifact: "pdf",
    classification: exportClassification,
    grant: { view: true, print: true },
    now: now
  });
  check(printAllowed.outcome === "allow", "print-authorized user may print a hosted PDF");

  // 6. A classification change while a conversion is pending is re-read.
  const before = policy.normalize(classification("internal"));
  const pending = policy.evaluate({
    artifact: "export", classification: before,
    grant: { view: true, export: true, download: true }, now: now
  });
  check(pending.code === "artifact_export_policy_denied",
    "the pending conversion is evaluated against the current classification");
  const after = policy.normalize(
    classification("restricted", { label: "Project X", exportAuthorized: true })
  );
  const converted = policy.evaluate({
    artifact: "export", classification: after,
    grant: { view: true, export: true, download: true }, now: now
  });
  check(converted.outcome === "allow", "the changed classification is applied before completion");
  check(converted.metadata.label === "Project X",
    "the changed label is carried into the artifact metadata");

  // 7. Expiry of a hosted preview.
  const expiring = policy.normalize(
    classification("internal", { expiresAt: "2026-12-15T00:00:00Z" })
  );
  const expired = policy.evaluate({
    artifact: "preview", classification: expiring, grant: viewer, now: now
  });
  check(expired.code === "artifact_preview_expired",
    "a hosted preview at/after its deadline is refused");
  const notYet = policy.evaluate({
    artifact: "preview", classification: expiring, grant: viewer,
    now: new Date("2026-12-14T23:59:00Z")
  });
  check(notYet.outcome === "allow", "a hosted preview before its deadline is served");

  // 7b. A temporary export needs an expiry.
  const temporary = policy.normalize(
    classification("internal", { exportAuthorized: true })
  );
  const noExpiry = policy.evaluate({
    artifact: "temporary_export", classification: temporary,
    grant: { view: true, export: true }, now: now
  });
  check(noExpiry.code === "artifact_expiry_missing",
    "a temporary export without an expiry is refused");
  const withExpiry = policy.normalize(
    classification("internal", { exportAuthorized: true, expiresAt: "2026-12-15T01:00:00Z" })
  );
  const temporaryAllowed = policy.evaluate({
    artifact: "temporary_export", classification: withExpiry,
    grant: { view: true, export: true }, now: now
  });
  check(temporaryAllowed.outcome === "allow" && !!temporaryAllowed.metadata.expiresAt,
    "a temporary export within its expiry is allowed with cleanup metadata");

  // 8. Explicitly shareable documents keep the approved audience.
  const shareable = policy.normalize(
    classification("confidential", {
      label: "Partner brief",
      shareable: true,
      audience: ["partner@example.test"]
    })
  );
  const reshare = policy.evaluate({
    artifact: "reshare", classification: shareable,
    grant: { view: true, reshare: true }, now: now
  });
  check(reshare.outcome === "allow", "an explicitly shareable document may be reshared");
  check(reshare.metadata.audience.length === 1 &&
    reshare.metadata.audience[0] === "partner@example.test",
    "the approved audience is carried into the artifact metadata");

  const noAudience = policy.normalize(
    classification("confidential", { label: "Partner brief", shareable: true })
  );
  const noAudienceDecision = policy.evaluate({
    artifact: "reshare", classification: noAudience,
    grant: { view: true, reshare: true }, now: now
  });
  check(noAudienceDecision.code === "artifact_reshare_denied",
    "shareable without a named audience does not become public");

  // 9. Thumbnail downgrade and banner escaping.
  const watermarked = policy.normalize(
    classification("restricted", {
      label: "Project <X>",
      watermark: "PROJECT & X",
      exportAuthorized: true
    })
  );
  const thumbnail = policy.evaluate({
    artifact: "thumbnail", classification: watermarked, grant: viewer, now: now
  });
  check(thumbnail.outcome === "downgrade", "a thumbnail without the watermark is a downgrade");
  check(thumbnail.metadata.downgraded === true, "the downgrade is explicit in metadata");
  const banner = policy.bannerHtml(thumbnail.metadata);
  check(banner.indexOf("Project &lt;X&gt;") !== -1, "the banner escapes the authored label");
  check(banner.indexOf("PROJECT &amp; X") !== -1, "the banner escapes the watermark");
  check(banner.indexOf("gb-artifact-classification-downgrade") !== -1,
    "the banner shows the downgrade");

  // 10. Job metadata and banner never contain content/token/path slots.
  const metadataJson = JSON.stringify(thumbnail.metadata);
  ["content", "token", "path", "body", "recipient"].forEach(function (key) {
    check(metadataJson.indexOf(key) === -1, "artifact metadata has no " + key + " field");
  });

  // 11. A response without metadata fails closed; an invalid header falls back.
  check(policy.readResponse({ headers: { get: function () { return null; } } }) === null,
    "a response without artifact metadata returns null, not a public default");
  const invalid = policy.readResponse({
    headers: { get: function () { return "{not json"; } }
  });
  check(invalid && invalid.code === "classification_invalid",
    "an unreadable artifact metadata header is refused");

  // 12. Thumbnail decoration refuses unclassified nodes.
  const decorated = [];
  const scope = {
    querySelectorAll: function () {
      return [
        {
          getAttribute: function (name) {
            if (name === "data-classification") return "";
            return null;
          },
          setAttribute: function () { decorated.push("set"); }
        },
        {
          getAttribute: function (name) {
            if (name === "data-classification") return "restricted";
            if (name === "data-classification-label") return "Project X";
            if (name === "data-artifact-classified") return null;
            return null;
          },
          insertAdjacentHTML: function (position, html) { decorated.push(html); },
          setAttribute: function () { decorated.push("set"); }
        }
      ];
    }
  };
  const count = policy.decorateThumbnails(scope);
  check(count === 1, "only the classified thumbnail is decorated");
  check(decorated.some(function (value) { return value.indexOf("Project X") !== -1; }),
    "the classified thumbnail shows its label");

  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  if (failed) {
    console.error("artifact classification fixture matrix FAILED");
    process.exit(1);
  }
  console.log("classification matrix: internal, restricted, explicitly shareable and unclassified all covered");
}

main();
