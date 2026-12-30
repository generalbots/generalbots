#!/usr/bin/env node
"use strict";
/*
 * #4721 (Q05) — offline response-adapter coverage for release-gate refusals.
 *
 * The Rust release gate answers typed JSON such as
 * `office_release_rollback_active` with `fallback_allowed: false`. The shared
 * Office save outcome/notice adapter must treat those payloads as failures even
 * when the caller omits `success: false`, map every code to a localized reason
 * and next step, never claim the edit was saved, and keep all locale catalogs
 * in parity. No server, browser or network is used.
 * Run: node botui/ui/suite/tests/issue_4721_q05_release_response_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const h = require("./issue_4685_d07_ui_harness");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
const REASONS = {
  office_release_rollback_active: "release_rollback",
  office_release_config_invalid: "release_config_invalid",
  office_release_policy_not_fail_closed: "release_config_invalid",
  office_release_feature_disabled: "release_feature_disabled",
  office_release_disabled: "release_feature_disabled",
  office_release_opt_in_missing: "release_tenant_not_opted_in",
  office_release_opt_in_required: "release_tenant_not_opted_in",
  office_release_tenant_required: "release_tenant_not_opted_in",
  office_release_tenant_not_opted_in: "release_tenant_not_opted_in",
  office_release_shadow_disabled: "release_capability_unavailable",
  office_release_shadow_read_only: "release_shadow_read_only",
  office_release_write_not_allowed: "release_capability_unavailable",
  office_release_unsupported: "release_capability_unavailable",
  office_release_legacy_unsupported: "release_capability_unavailable",
  office_release_unknown_format: "release_capability_unavailable",
  office_release_unknown_operation: "release_capability_unavailable",
  office_release_unknown_capability: "release_capability_unavailable",
  office_release_ambiguous_capability: "release_capability_unavailable",
  office_release_unknown_output: "release_capability_unavailable",
  office_release_native_write_disabled: "release_capability_unavailable",
  office_release_output_format_mismatch: "release_capability_unavailable",
  mpp_native_write_disabled: "mpp_native_write_disabled"
};
const REQUIRED_KEYS = [
  "office-save-reason-release-rollback",
  "office-save-reason-release-config-invalid",
  "office-save-reason-release-feature-disabled",
  "office-save-reason-release-tenant-not-opted-in",
  "office-save-reason-release-shadow-read-only",
  "office-save-reason-release-capability-unavailable",
  "office-save-reason-mpp-native-write-disabled",
  "office-save-next-step-release-rollback",
  "office-save-next-step-release-config-invalid",
  "office-save-next-step-release-feature-disabled",
  "office-save-next-step-release-tenant-not-opted-in",
  "office-save-next-step-release-shadow-read-only",
  "office-save-next-step-release-capability-unavailable",
  "office-save-next-step-mpp-native-write-disabled"
];

function parseFtl(rel) {
  const map = {};
  for (const line of fs.readFileSync(path.join(ROOT, rel), "utf8").split(/\r?\n/)) {
    if (!line.trim() || line.trimStart().startsWith("#")) continue;
    const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (match) map[match[1]] = match[2].trim();
  }
  return map;
}

function placeholders(text) {
  return Array.from(new Set(
    Array.from(text.matchAll(/\{\s*\$?([A-Za-z0-9_]+)\s*\}/g), (part) => part[1])
  )).sort();
}

function testRefusalCodes() {
  const notice = h.makeNotice();
  const outcome = notice.sandbox.GBOfficeOutcome;
  for (const [code, reason] of Object.entries(REASONS)) {
    assert.strictEqual(outcome.isReleaseRefusal(code), true, code + " is a release refusal");
    assert.strictEqual(outcome.TOP_LEVEL_REASONS[code], reason, code + " reason mapping");
    const status = notice.show({ error: code, code, fallback_allowed: false });
    assert.strictEqual(status.visible, true, code + " notice visible");
    assert.strictEqual(status.title, "Save failed", code + " title");
    assert.ok(status.text.includes("Why:"), code + " renders reason line");
    assert.ok(status.text.includes("Next step:"), code + " renders next step line");
    assert.ok(!status.text.includes("Fidelity:"), code + " never claims fidelity");
    assert.ok(!status.text.includes("All changes saved") &&
      !status.text.includes("Saved") && !status.text.includes("Saved with a warning"),
      code + " never claims success");
    assert.strictEqual(status.state.ok, false, code + " normalized as failure");
    assert.strictEqual(status.state.code, code, code + " code preserved");
    assert.strictEqual(status.state.reason, reason, code + " reason normalized");
    assert.strictEqual(outcome.normalize({ success: false, code, error: code }).ok, false);
  }
  assert.strictEqual(outcome.isReleaseRefusal("doc_save_conflict"), false);
  assert.strictEqual(outcome.isReleaseRefusal(h.inPlaceResponse(1, 2)), false);
  const rollback = notice.show({
    error: "Office release rollback is active; the new Rust writer is stopped",
    code: "office_release_rollback_active",
    fallback_allowed: false,
    legacy_route_available: true,
    legacy_route: "/api/docs/save"
  });
  assert.ok(rollback.text.includes("Why:"), "raw rollback refusal renders a reason");
  assert.ok(rollback.text.includes("Next step:"), "raw rollback refusal renders a next step");
  const saved = notice.show(h.inPlaceResponse(1, 2));
  assert.strictEqual(saved.state.ok, true, "ordinary save stays successful");
  assert.strictEqual(saved.title, "Saved", "ordinary save keeps its success title");
}

function testLocaleParity() {
  const english = parseFtl("botlib/locales/en/office-save.ftl");
  for (const key of REQUIRED_KEYS) {
    assert.ok(english[key], "en office-save.ftl missing " + key);
  }
  for (const locale of LOCALES) {
    const catalog = parseFtl("botlib/locales/" + locale + "/office-save.ftl");
    for (const key of Object.keys(english)) {
      assert.ok(catalog[key], locale + " office-save.ftl missing " + key);
      assert.deepStrictEqual(
        placeholders(catalog[key]),
        placeholders(english[key]),
        locale + " placeholder mismatch for " + key
      );
    }
    for (const key of REQUIRED_KEYS) {
      assert.ok(catalog[key], locale + " missing release key " + key);
    }
  }
}

let passed = 0;
for (const [name, fn] of [
  ["release refusal response adapter and notice", testRefusalCodes],
  ["release refusal locale catalog parity", testLocaleParity]
]) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    console.error("[FAIL] " + name + " :: " + (error && error.stack ? error.stack : error));
    process.exitCode = 1;
  }
}
if (!process.exitCode) console.log("\nAll " + passed + " Q05 release response tests passed.");
