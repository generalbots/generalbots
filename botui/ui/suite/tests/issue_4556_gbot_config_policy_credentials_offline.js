#!/usr/bin/env node
"use strict";

/*
 * #4556 — shipped .gbot/config.csv files carry ordinary preferences only:
 * credentials and security-policy/auth/encryption/retention/consent flags are
 * removed, trusted owners stay authoritative, and legacy CSV import refuses
 * aliases/security policy keys.
 * Run: node botui/ui/suite/tests/issue_4556_gbot_config_policy_credentials_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function walk(dir, out) {
  for (const name of fs.readdirSync(dir)) {
    const full = path.join(dir, name);
    const stat = fs.statSync(full);
    if (stat.isDirectory()) walk(full, out);
    else if (name === "config.csv" && /\.gbot[\\/]/.test(full)) out.push(full);
  }
  return out;
}

const norm = (key) => key.replace(/[^a-z0-9]/gi, "").toLowerCase();
const policy = new Set([
  "accesscontrolmodel", "accountingofdisclosures", "auditlogretentiondays",
  "authorizationformversion", "autodeletecompletedrequests", "autoanonymization",
  "baarequired", "breachnotificationhours", "breakglassauditrequired",
  "breakglassenabled", "confidentialcommunications", "consentrequired",
  "consentversion", "corsallowedorigins", "dataretentiondays", "designatedrecordset",
  "enableauditlog", "enablehipaamode", "encryptionatrest", "encryptionintransit",
  "eprescribingenabled", "hieparticipation", "incidentresponseplan",
  "minimumnecessarystandard", "nppversion", "phiautoredaction",
  "phidetectionenabled", "phiprocessingenabled", "piidetectionenabled",
  "require2fa", "requireauthentication", "requireemailverification", "requiredrole",
  "restrictionrequestsenabled", "sessiontimeout", "telehealthenabled",
  "trainingfrequencydays", "workforcetrainingrequired"
]);
const credentialKeys = new Set(["llm-key", "embedding-key", "email-pass", "custom-password", "param-blingclientsecret", "param-whatsappaccesstoken", "param-whatsappverifytoken"]);

const files = walk(path.join(ROOT, "bottemplates"), []);
assert.ok(files.length > 10, "templates scanned");
for (const file of files) {
  for (const line of read(path.relative(ROOT, file)).split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#") || !trimmed.includes(",")) continue;
    const key = trimmed.split(",")[0].trim().replace(/^"|"$/g, "");
    if (/^(name|key)$/i.test(key)) continue;
    const n = norm(key);
    const words = new Set(key.replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase().split(/[^a-z0-9]+/));
    const credential = credentialKeys.has(n) || n.startsWith("oauth") ||
      ["key", "token", "secret", "password", "pass", "credential", "credentials"].some((w) => words.has(w));
    assert.ok(!credential, `${path.relative(ROOT, file)} still ships credential ${key}`);
    assert.ok(!policy.has(n), `${path.relative(ROOT, file)} still ships security policy ${key}`);
  }
}

const def = read("bottemplates/bots/core/default.gbai/default.gbot/config.csv");
assert.ok(def.includes("llm-model,"));
assert.ok(def.includes("botmodels-enabled,true"));
assert.ok(!def.includes("llm-key"));
assert.ok(!/oauth-/.test(def));
assert.ok(read("bottemplates/bots/communications/office.gbai/office.gbot/config.csv").includes("max-tokens,"));
assert.ok(read("bottemplates/bots/legal/privacy.gbai/privacy.gbot/config.csv").includes("Bot Name,"));

const registry = read("botserver/crates/botsecurity-crypto/src/secrets/config_key_registry.rs");
assert.match(registry, /pub fn is_security_policy_key\(key: &str\) -> bool/);
assert.match(registry, /SECURITY_POLICY_KEYS/);
const plan = read("botserver/crates/botdrive/src/drive_monitor/types/config_import/plan.rs");
assert.match(plan, /is_security_policy_key\(&entry\.key\)/);
assert.match(plan, /trusted security settings or deployment policy/);
assert.ok(read("botbook/src/10-configuration-deployment/config-csv.md").includes("security policy"));
assert.ok(read("botbook/src/02-architecture-packages/gbot.md").includes("security policy"));

console.log("issue 4556 .gbot config policy/credential separation: PASS");
