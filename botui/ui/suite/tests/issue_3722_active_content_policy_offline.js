#!/usr/bin/env node
"use strict";

/*
 * #3722 — active-content and external-reference policy contract.
 *
 * The policy table is shipped as data and consumed by the Rust boundary, so
 * this offline test reads the real table, executes its classification rules
 * against inert synthetic package/relationship names, and then checks the
 * shipped Rust wiring. It never starts a server, opens a package, fetches a
 * URL or writes a file.
 *
 * Run: node botui/ui/suite/tests/issue_3722_active_content_policy_offline.js
 */
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const POLICY_PATH =
  "botserver/crates/botsecurity-core/src/office_active_content/office_active_content_policy.json";
const MODULE_DIR = "botserver/crates/botsecurity-core/src/office_active_content/";
const PREVIEW = "botserver/crates/botdocs/src/preview/shell.rs";
const EXPORT = "botserver/crates/botdocs/src/handlers_api/export.rs";
const EXPORT_HELPER =
  "botserver/crates/botdocs/src/handlers_api/export_active_content.rs";

const policy = JSON.parse(read(POLICY_PATH));
const modSource = read(MODULE_DIR + "mod.rs");
const classifySource = read(MODULE_DIR + "classify.rs");
const htmlSource = read(MODULE_DIR + "html.rs");
const receiptSource = read(MODULE_DIR + "receipt.rs");
const testsSource = read(MODULE_DIR + "tests.rs");
const previewSource = read(PREVIEW);
const exportSource = read(EXPORT);
const exportHelper = read(EXPORT_HELPER);

let passed = 0;
let failed = 0;
const failures = [];

function check(label, ok, detail) {
  if (ok) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    failures.push(label + (detail ? " — " + detail : ""));
    console.error("FAIL " + label + (detail ? " — " + detail : ""));
  }
}

function matches(rule, value) {
  const needle = String(rule.value).toLowerCase();
  switch (rule.match) {
    case "equals":
      return value === needle;
    case "suffix":
      return value.endsWith(needle);
    case "prefix":
      return value.startsWith(needle);
    case "contains":
      return value.includes(needle);
    default:
      return false;
  }
}

function classifyPart(name) {
  const normalized = String(name).replace(/^\.\//, "").toLowerCase();
  for (const rule of policy.part_rules) {
    if (matches(rule, normalized)) return rule.feature;
  }
  const base = normalized.split("/").pop();
  if (policy.passive_names.includes(base)) return "passive";
  if (policy.passive_suffixes.some((suffix) => normalized.endsWith(suffix))) return "passive";
  if (policy.passive_contains.some((part) => normalized.includes(part))) return "passive";
  return "unknown";
}

function decodeEntities(value) {
  return String(value)
    .replace(/&#x([0-9a-f]+);/gi, (_all, hex) => String.fromCodePoint(parseInt(hex, 16)))
    .replace(/&#([0-9]+);/g, (_all, digits) => String.fromCodePoint(parseInt(digits, 10)))
    .replace(/&amp;/g, "&")
    .replace(/&colon;/g, ":")
    .replace(/&sol;/g, "/")
    .replace(/&Tab;/g, "\t")
    .replace(/&NewLine;/g, "\n");
}

function classifyTarget(raw) {
  const trimmed = decodeEntities(raw).trim();
  if (!trimmed) return "internal";
  const normalized = trimmed.replace(/[\u0000-\u0020\u007f]/g, "").toLowerCase();
  if (normalized.startsWith("#")) return "internal";
  if (normalized.startsWith("//")) return "external";
  if (normalized.startsWith("data:")) {
    if (normalized.startsWith("data:image/svg") || normalized.startsWith("data:text/html")) {
      return "script";
    }
    return "inline_data";
  }
  const scheme = /^([a-z][a-z0-9+.-]*):/.exec(normalized);
  if (!scheme) return "internal";
  const name = scheme[1];
  if (policy.target_schemes.script.includes(name)) return "script";
  if (policy.target_schemes.local_file.includes(name)) return "local_file";
  if (policy.target_schemes.external.includes(name)) return "external";
  if (policy.target_schemes.inline_data.includes(name)) return "inline_data";
  return "unknown";
}

function classifyRelationship(relType, target) {
  const kind = classifyTarget(target);
  const rel = String(relType).toLowerCase();
  const rule = policy.relationship_rules.find((candidate) => matches(candidate, rel));
  if (kind === "script") return "script";
  if (kind === "unknown") return "unknown";
  if (kind === "external" || kind === "local_file") {
    return rule ? rule.feature : "external_link";
  }
  if (kind === "internal") {
    if (!rule || rule.feature === "external_link" || rule.feature === "remote_image") {
      return "passive";
    }
    return rule.feature;
  }
  return "passive";
}

function action(feature, surface) {
  const row = policy.policy.find(
    (candidate) => candidate.feature === feature && candidate.surface === surface
  );
  return row ? row.action : "missing";
}

function checkMatrix() {
  const pairs = new Set();
  let duplicate = "";
  for (const row of policy.policy) {
    const key = row.feature + "/" + row.surface;
    if (pairs.has(key)) duplicate = duplicate || key;
    pairs.add(key);
  }
  const expected = policy.features.length * policy.surfaces.length;
  check("policy covers every feature/surface pair (" + expected + ")", pairs.size === expected, "got " + pairs.size);
  check("policy has no duplicate pair", !duplicate, duplicate);
  check("all four Office families share the table", policy.features.length >= 9 && policy.surfaces.length >= 7);
  check("unknown policy is fail-closed", policy.unknown === "fail_closed");
  check(
    "unknown_type fails closed on every surface",
    policy.surfaces.every((surface) => action("unknown_type", surface) === "fail_closed")
  );
  const actions = ["preserve_inert", "strip", "neutralize", "refuse", "fail_closed"];
  const badAction = policy.policy.find((row) => !actions.includes(row.action));
  check("every action name is a Rust enum variant", !badAction,
    badAction && badAction.feature + "/" + badAction.surface + "=" + badAction.action);
  const badFeature = policy.policy.concat(policy.part_rules, policy.relationship_rules)
    .find((row) => !policy.features.includes(row.feature));
  check("every feature name is a Rust enum variant", !badFeature,
    badFeature && badFeature.feature);
  const badSurface = policy.policy.find((row) => !policy.surfaces.includes(row.surface));
  check("every surface name is a Rust enum variant", !badSurface,
    badSurface && badSurface.surface);
}

function checkClassification() {
  const fixtures = [
    ["xl/vbaProject.bin", "macro"],
    ["word/macrosheets/sheet1.xml", "macro"],
    ["word/embeddings/oleObject1.bin", "embedded_object"],
    ["ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx", "embedded_object"],
    ["xl/activeX/activeX1.xml", "embedded_object"],
    ["xl/externalLinks/externalLink1.xml", "external_link"],
    ["xl/connections.xml", "external_link"],
    ["xl/queryTables/queryTable1.xml", "external_link"],
    ["word/afchunk1.mht", "embedded_object"],
    ["Object 1/content.xml", "embedded_object"],
    ["customUI/customUI.xml", "interactive_field"],
    ["xl/calcChain.xml", "calculated_value"],
    ["customXml/item1.xml", "unsupported_metadata"],
    ["word/media/image1.svg", "script"],
    ["word/media/image1.png", "passive"],
    ["word/document.xml", "passive"],
    ["_rels/.rels", "passive"],
    ["META-INF/manifest.xml", "passive"],
    ["mimetype", "passive"],
    ["xl/worksheets/sheet1.bin", "passive"],
    ["xl/unknown.payload", "unknown"]
  ];
  for (const [name, expected] of fixtures) {
    check("part " + name + " -> " + expected, classifyPart(name) === expected, classifyPart(name));
  }
}

function checkTargets() {
  const fixtures = [
    ["https://example.invalid/report", "external"],
    ["//example.invalid/pixel.png", "external"],
    ["file:///C:/temp/a.xlsx", "local_file"],
    ["#bookmark", "internal"],
    ["media/image1.png", "internal"],
    ["mailto:someone@example.invalid", "external"],
    ["javascript:alert(1)", "script"],
    ["java\nscript:alert(1)", "script"],
    ["&#106;avascript:alert(1)", "script"],
    ["data:image/png;base64,iVBORw0KGgo=", "inline_data"],
    ["data:image/svg+xml,<svg onload=alert(1)>", "script"],
    ["data:text/html,<script>alert(1)</script>", "script"],
    ["ms-word:ofe|u|https://example.invalid", "unknown"]
  ];
  for (const [target, expected] of fixtures) {
    check("target " + target.replace(/\n/g, "\\n") + " -> " + expected,
      classifyTarget(target) === expected, classifyTarget(target));
  }
}

function checkRelationships() {
  const fixtures = [
    ["hyperlink", "https://example.invalid", "external_link"],
    ["image", "http://example.invalid/pixel.png", "remote_image"],
    ["hyperlink", "#bookmark", "passive"],
    ["image", "media/image1.png", "passive"],
    ["oleObject", "file:///C:/temp/a.bin", "embedded_object"],
    ["altChunk", "https://example.invalid/a.html", "embedded_object"],
    ["hyperlink", "javascript:alert(1)", "script"],
    ["hyperlink", "ms-word:ofe|u|https://example.invalid", "unknown"],
    ["image", "data:image/png;base64,iVBORw0KGgo=", "passive"],
    ["image", "data:image/svg+xml,<svg onload=alert(1)>", "script"]
  ];
  for (const [rel, target, expected] of fixtures) {
    check("relationship " + rel + " -> " + expected,
      classifyRelationship(rel, target) === expected, classifyRelationship(rel, target));
  }
}

function checkActions() {
  check("import strips macros", action("macro", "import") === "strip");
  check("all surfaces strip macros", policy.surfaces.every((surface) => action("macro", surface) === "strip"));
  check("all surfaces strip embedded objects",
    policy.surfaces.every((surface) => action("embedded_object", surface) === "strip"));
  check("import refuses external links", action("external_link", "import") === "refuse");
  check("preview neutralizes external links", action("external_link", "preview") === "neutralize");
  check("export neutralizes external links", action("external_link", "export") === "neutralize");
  check("import refuses remote images", action("remote_image", "import") === "refuse");
  check("preview strips remote images", action("remote_image", "preview") === "strip");
  check("calculated values stay inert", action("calculated_value", "preview") === "preserve_inert");
  check("interactive fields are neutralized in preview",
    action("interactive_field", "preview") === "neutralize");
}

function checkRustWiring() {
  check("module exports the policy from lib.rs",
    read("botserver/crates/botsecurity-core/src/lib.rs").includes("pub mod office_active_content;"));
  check("policy JSON is embedded by the module",
    modSource.includes('include_str!("office_active_content_policy.json")'));
  check("policy load has a fail-closed fallback",
    modSource.includes("fail_closed_table") && modSource.includes("FailClosed"));
  check("missing policy rows are fail-closed",
    modSource.includes("map_or(ContentAction::FailClosed"));
  check("classifier has an explicit unknown target class",
    classifySource.includes("TargetClass::Unknown") && classifySource.includes("PartClass::Unknown"));
  check("unknown inventory entries are refused by the assessment",
    classifySource.includes("ContentFeature::UnknownType"));
  check("receipt names and counters are bounded",
    receiptSource.includes("MAX_REPORT_ITEMS") && receiptSource.includes("MAX_REPORT_NAME_CHARS"));
  check("receipt serializes a preserved/omitted/unsupported breakdown",
    receiptSource.includes("pub preserved") && receiptSource.includes("pub omitted") &&
    receiptSource.includes("pub unsupported"));
  check("HTML sanitizer has a script and event-handler gate",
    htmlSource.includes("ContentFeature::Script") && htmlSource.includes("event_prefix"));
  check("HTML sanitizer strips remote images",
    htmlSource.includes("ContentFeature::RemoteImage"));
  check("HTML sanitizer neutralizes external links",
    htmlSource.includes("ContentFeature::ExternalLink"));
  check("HTML sanitizer has a fail-closed unknown-tag path",
    htmlSource.includes("record_unsupported"));
  check("no network or command execution in the policy module",
    ![modSource, classifySource, htmlSource, receiptSource].some((source) =>
      /\b(reqwest|TcpStream|Command::new|std::net)\b/.test(source)));
  check("preview runs the package assessment before conversion",
    previewSource.includes("assess_office_bytes") && previewSource.includes("sanitize_html_fragment"));
  check("preview refuses a failed assessment",
    previewSource.includes("!assessment.is_allowed()") && previewSource.includes("active content policy refused"));
  check("preview shows a receipt only when something changed",
    previewSource.includes("receipt_note") && previewSource.includes("Conversion receipt"));
  check("HTML export sanitizes the document body",
    exportHelper.includes("sanitize_html_fragment") &&
    exportSource.includes("export_active_content::sanitize_html"));
  check("Markdown export sanitizes before conversion",
    exportHelper.includes("html_to_markdown(&sanitized.html)") &&
    exportSource.includes("export_active_content::sanitize_markdown"));
  check("HTML export keeps a bounded receipt comment",
    exportHelper.includes("html_comment()"));
  const testNames = [
    "policy_matrix_covers_every_feature_and_surface",
    "macro_and_embedded_parts_are_classified_and_stripped",
    "external_relationships_are_refused_on_import_and_neutralized_for_preview",
    "remote_images_are_refused_on_import_and_stripped_from_preview",
    "unknown_parts_fail_closed",
    "unknown_target_schemes_fail_closed",
    "script_targets_are_never_treated_as_links",
    "receipt_items_are_bounded",
    "html_removes_scripts_handlers_and_embedded_objects",
    "html_neutralizes_external_links_and_keeps_anchors",
    "html_strips_remote_images_and_svg_data_images",
    "html_strips_remote_css_and_unknown_tags",
    "html_keeps_ordinary_formatting_and_receipt_is_empty",
    "inspecting_a_package_reads_relationships_without_fetching"
  ];
  const missing = testNames.filter((name) => !testsSource.includes("fn " + name));
  check("Rust unit tests cover classification, reporting and sanitization", missing.length === 0, missing.join(","));
  check("Rust tests are present (" + (testsSource.match(/#\[test\]/g) || []).length + ")",
    (testsSource.match(/#\[test\]/g) || []).length >= 14);
}

checkMatrix();
checkClassification();
checkTargets();
checkRelationships();
checkActions();
checkRustWiring();

console.log("");
console.log("issue #3722 active-content policy: " + passed + " passed, " + failed + " failed");
if (failed > 0) {
  console.error(failures.join("\n"));
  process.exit(1);
}
