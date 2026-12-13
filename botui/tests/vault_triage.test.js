"use strict";
// #3524 — offline checks for Vault triage: unique live regions, metadata-only
// classification, translation coverage and the masked inspector contract.
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else { failed++; console.error("FAIL " + label); }
}

const vaultDir = path.join(ROOT, "botui", "ui", "suite", "vault");
const html = fs.readFileSync(path.join(vaultDir, "vault.html"), "utf8");
const ids = [...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]);
const duplicates = ids.filter((id, index) => ids.indexOf(id) !== index);
check(duplicates.length === 0, "vault.html has no duplicate ids" + (duplicates.length ? ": " + [...new Set(duplicates)].join(", ") : ""));
check(ids.includes("vault-live"), "vault.html exposes the vault-live status region");
check((html.match(/id="vault-status"/g) || []).length === 1, "vault-status is only the filter select");
check(/<button[^>]+data-vault-summary="review"/.test(html), "review summary is an interactive filter");

const source = fs.readFileSync(path.join(vaultDir, "modules", "05_triage_access.js"), "utf8");
const fake = {
  state: { items: [] },
  t: (key, fallback) => fallback || key,
  fillFilters() {},
  filterValues() { return {}; },
  renderList() {},
  renderDrawer() {},
  update: async () => ({})
};
const sandbox = {
  window: { Vault: fake, addEventListener() {}, CSS: { escape: (value) => value } },
  document: {
    readyState: "loading",
    addEventListener() {},
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  },
  console
};
vm.createContext(sandbox);
vm.runInContext(source, sandbox);
check(typeof fake.triage === "function", "05_triage_access defines Vault.triage");

const DAY = 24 * 60 * 60 * 1000;
function item(overrides) {
  return Object.assign({
    secret_present: true,
    status: "active",
    can_reveal: true,
    can_manage: true
  }, overrides);
}
check(fake.triage(null) === "inaccessible", "missing metadata is inaccessible");
check(fake.triage(item({ secret_present: false })) === "missing", "absent secret is missing");
check(fake.triage(item({ status: "expired" })) === "review", "expired record needs review");
check(fake.triage(item({ status: "archived" })) === "review", "archived record needs review");
check(fake.triage(item({ expires_at: new Date(Date.now() - DAY).toISOString() })) === "review", "past expiry needs review");
check(fake.triage(item({ expires_at: new Date(Date.now() + 7 * DAY).toISOString() })) === "review", "expiry inside the review window needs review");
check(fake.triage(item({ expires_at: new Date(Date.now() + 60 * DAY).toISOString() })) === "available", "fresh credential is available");
check(fake.triage(item({ can_reveal: false, can_manage: false })) === "inaccessible", "viewer without reveal is inaccessible");
check(fake.triage(item({ can_reveal: false, can_manage: true })) === "available", "manager who can rotate is available");

const render = fs.readFileSync(path.join(vaultDir, "modules", "02_render.js"), "utf8");
check(/data-vault-masked="true"/.test(render), "inspector renders a masked state");
check(/if \(revealed\) \{\s*\n\s*html \+= Vault\.renderSecretBox/.test(render), "secret values only render after reveal");
check(!/data-masked="false" \.vault-secret-value/.test(fs.readFileSync(path.join(vaultDir, "vault.css"), "utf8")), "revealed values stay selectable");

const events = fs.readFileSync(path.join(vaultDir, "modules", "03_events.js"), "utf8");
check(events.includes("data-mask-now"), "revealed values can be hidden immediately");
check(/Vault\.refresh = async function[\s\S]{0,300}clearReveal\(\)/.test(events), "reload masks an open reveal");

const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];
const keys = ["vault-summary-missing", "vault-state-review", "vault-filter-review",
  "vault-secret-masked", "vault-reentry-title", "vault-mask-now", "vault-update-failed"];
for (const locale of locales) {
  const file = path.join(ROOT, "botlib", "locales", locale, "ui-app-workflows.ftl");
  const text = fs.readFileSync(file, "utf8");
  const defined = new Map();
  for (const match of text.matchAll(/^([a-z0-9-]+)\s*=\s*(.*)$/gm)) defined.set(match[1], match[2]);
  const missing = keys.filter((key) => !defined.has(key));
  check(missing.length === 0, locale + " defines the triage keys" + (missing.length ? ": " + missing.join(", ") : ""));
  if (locale !== "en") {
    check(defined.get("vault-reentry-title") !== "Guided secret re-entry",
      locale + " translates the re-entry title");
  }
}

console.log(`vault_triage: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
