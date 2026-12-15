#!/usr/bin/env node
"use strict";

/*
 * #3720 — static guards for the Docs AI destination notice.
 *
 * Proves the shell loads the policy before the notice, the server fragment
 * carries the endpoint it really calls and the classification, the direct
 * driver path is guarded, and every locale catalog names the notice.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3720_docs_ai_destination_static_offline.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SHELL = "botui/ui/suite/docs/docs.html";
const POLICY = "botui/ui/suite/docs/modules/04d_ai_destination_policy.js";
const NOTICE = "botui/ui/suite/docs/modules/04d_ai_destination_notice.js";
const DRIVER = "botui/ui/suite/docs/modules/02_save.js";
const FORM_FRAGMENT = "botserver/crates/botdocs/src/ui_fragments/toolbar.rs";
const AI_SOURCE = "botserver/crates/botdocs/src/handlers_api/ai.rs";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "docs-ai-destination-title",
  "docs-ai-destination-scope",
  "docs-ai-destination-scope-label",
  "docs-ai-destination-provider",
  "docs-ai-destination-provider-unknown",
  "docs-ai-destination-region",
  "docs-ai-destination-classification",
  "docs-ai-destination-class-public",
  "docs-ai-destination-class-internal",
  "docs-ai-destination-class-confidential",
  "docs-ai-destination-class-restricted",
  "docs-ai-destination-class-unclassified",
  "docs-ai-destination-machine",
  "docs-ai-destination-network",
  "docs-ai-destination-network-plain",
  "docs-ai-destination-external",
  "docs-ai-destination-external-plain",
  "docs-ai-destination-unknown-destination",
  "docs-ai-destination-selection",
  "docs-ai-destination-document",
  "docs-ai-destination-consent",
  "docs-ai-destination-consent-external",
  "docs-ai-destination-consent-required",
  "docs-ai-destination-no-consent",
  "docs-ai-destination-allowed",
  "docs-ai-destination-blocked",
  "docs-ai-destination-unknown",
  "docs-ai-destination-sending"
];

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const shell = read(SHELL);
const policy = read(POLICY);
const notice = read(NOTICE);
const driver = read(DRIVER);
const fragment = read(FORM_FRAGMENT);
const aiSource = read(AI_SOURCE);
const formsCss = read("botui/ui/suite/docs/docs-forms.css");

check(shell.includes("/suite/docs/modules/04d_ai_destination_policy.js"),
  "the Docs shell loads the destination policy");
check(shell.includes("/suite/docs/modules/04d_ai_destination_notice.js"),
  "the Docs shell loads the destination notice");
check(shell.indexOf("04d_ai_destination_policy.js") > shell.indexOf("04c_ai_actions.js"),
  "the destination policy loads after the action module");
check(shell.indexOf("04d_ai_destination_notice.js") > shell.indexOf("04d_ai_destination_policy.js"),
  "the notice loads after the policy");
check(aiSource.includes("pub fn processing_destination"),
  "the server exposes the endpoint llm_complete really calls");
check(aiSource.includes("describe_processing_endpoint"),
  "the server reports the host and scope of that endpoint");
check(fragment.includes("data-docs-ai-destination="),
  "the form fragment carries the server-resolved destination");
check(fragment.includes("data-docs-ai-classification="),
  "the form fragment carries the document classification");
check(fragment.includes("processing_destination()"),
  "the fragment asks the server for the real destination");
check(driver.includes("DocsAiDestination.authorize"),
  "a direct DocumentAIDriver call is guarded too");
check(policy.includes("POLICY") && policy.includes("unclassified"),
  "the policy names the destination matrix and fails closed");
check(notice.includes("preventDefault"),
  "the notice blocks the request, not just the button");
check(policy.includes("docs-ai-destination-blocked"),
  "a blocked destination has an explicit message");
check(policy.includes("docs-ai-destination-unknown"),
  "an unknown destination has an explicit message");
check(notice.includes("consent.checked = false"),
  "editing the passage clears consent");
check(formsCss.includes(".docs-ai-destination"),
  "the notice has a styled state in the Docs form stylesheet");
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/docs-nav.ftl");
  for (const key of KEYS) {
    check(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

console.log("\nissue #3720 docs AI destination static: " + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
