#!/usr/bin/env node
"use strict";
/* #4761 — Paper history modal inclusion, dynamic-route UI contract and localized quota errors. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const html = read("botui/ui/suite/paper/paper.html");
assert.match(
  html,
  /hx-get="\/suite\/paper\/partials\/08_history_modal\.html"\s+hx-trigger="load"/,
  "paper.html loads the history modal partial",
);
assert.match(html, /15_paper_history\.js\?v=2/, "history module is loaded after the modal partial");

const modal = read("botui/ui/suite/paper/partials/08_history_modal.html");
for (const marker of [
  'id="history-modal"',
  'id="paper-history-list"',
  'id="paper-history-preview"',
  'id="paper-history-restore"',
  'id="paper-history-status"',
  'role="dialog"',
  'role="status"',
  'aria-live="polite"',
  'data-i18n="paper-history-title"',
  'data-i18n="paper-history-restore"',
]) {
  assert.ok(modal.includes(marker), `history modal keeps ${marker}`);
}

const history = read("botui/ui/suite/paper/modules/15_paper_history.js");
assert.ok(history.includes("function localizedError("), "history maps API errors to catalog keys");
assert.ok(history.includes('key = "paper-quota-unavailable"'), "history localizes 402 quota failures");
assert.ok(history.includes('key = "paper-quota-exceeded"'), "history localizes 429 quota failures");
assert.ok(history.includes('"/api/ui/paper/version/"'), "history preview route is wired");
assert.ok(history.includes('"/api/ui/paper/history/"'), "history list route is wired");
assert.ok(history.includes('"/api/ui/paper/restore/"'), "history restore route is wired");
assert.ok(history.includes('"/suite/paper/partials/08_history_modal.html"'), "history has an on-demand modal fallback");
assert.ok(history.includes('t("paper-history-save-first"'), "unsaved documents explain how to enable history");

const ai = read("botui/ui/suite/paper/modules/14_paper_ai.js");
assert.ok(ai.includes("function localizedError("), "AI panel maps API errors to catalog keys");
assert.ok(ai.includes('key = "paper-quota-unavailable"'), "AI localizes 402 quota failures");
assert.ok(ai.includes('key = "paper-quota-exceeded"'), "AI localizes 429 quota failures");
assert.ok(!ai.includes("data.error || t("), "AI no longer displays the raw server error code");
assert.ok(ai.includes('t("paper-ai-empty-selection"'), "empty selection validation remains localized");
assert.ok(ai.includes('t("paper-ai-custom-required"'), "custom command validation remains localized");

const exportModal = read("botui/ui/suite/paper/partials/07_export_modal.html");
assert.ok(exportModal.includes("localizedError(body, response.status)"), "export localizes API failures");
assert.ok(exportModal.includes('key = body && body.error_key'), "export keeps structured validation error keys");
assert.ok(exportModal.includes('t("paper-export-save-first"'), "export keeps no-document validation");
assert.ok(exportModal.includes('t("paper-auth-required"'), "export localizes unauthenticated state");

const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
function catalogKeys(locale) {
  const text = read(`botlib/locales/${locale}/paper-mvp.ftl`);
  return new Set(
    text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line && !line.startsWith("#") && line.includes("="))
      .map((line) => line.slice(0, line.indexOf("=")).trim()),
  );
}
const expected = catalogKeys("en");
for (const key of ["paper-quota-unavailable", "paper-quota-exceeded", "paper-permission-denied"]) {
  assert.ok(expected.has(key), `en catalog carries ${key}`);
}
for (const locale of locales) {
  const keys = catalogKeys(locale);
  for (const key of expected) {
    assert.ok(keys.has(key), `${locale} catalog carries ${key}`);
  }
}

console.log("issue 4761 paper history, quota localization and locale parity: PASS");
