#!/usr/bin/env node
"use strict";
/* #4858 — residual i18n parity for the Office suite apps and Rust ui_fragments.
 *
 * Scans botui/ui/suite/{docs,sheet,slides,project,mail,calendar} for keys passed
 * to i18n helper calls or data-i18n attributes, and botserver/crates/.../ui_fragments
 * for data-i18n attributes and keyed helper calls. Every referenced catalog key
 * must resolve non-empty in all ten shipped locales, and the residual catalog
 * added for #4858 must keep its key set and placeholders in parity. */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SUITE_DIRS = ["docs", "sheet", "slides", "project", "mail", "calendar"]
  .map((app) => `botui/ui/suite/${app}`);

const NEW_KEYS = [
  "docs-ai-empty",
  "docs-find-confirm-remove",
  "docs-find-no-change",
  "docs-find-position",
  "docs-input-destination",
  "docs-not-found",
  "docs-present-exit",
  "docs-present-next",
  "docs-present-prev",
  "docs-readonly",
  "docs-readonly-hint",
  "docs-readonly-status",
  "docs-share-link-active",
  "docs-shared-unavailable",
  "docs-template-failed",
  "docs-toc-title",
  "docs-untitled",
  "mail-draft-attachment-other-conversation",
  "mail-draft-attachment-other-conversation-name",
  "status-saving",
  "project-create-form-failed",
  "sheet-unhide-column",
  "sheet-unhide-failed",
  "sheet-unhide-row",
  "slides-deck-readonly",
  "slides-deck-unsaved-title",
  "slides-delete-failed-title",
  "slides-import-export-notice",
  "slides-local-only-objects",
  "slides-save-failed-action",
  "slides-save-failed-title",
  "slides-save-not-found",
  "slides-save-offline",
  "slides-save-unavailable",
  "slides-source-drive",
  "slides-source-drive-file",
  "slides-source-library",
  "slides-source-recent",
  "slides-target-library",
];

const BACKFILL_KEYS = [
  "dashboards-password",
  "dashboards-username",
  "project-create-failed",
  "project-create-task-failed",
  "project-critical-path",
  "project-dependency-add-failed",
  "project-dependency-remove-failed",
  "project-empty-tasks",
  "project-empty-tasks-found",
  "project-empty-tasks-short",
  "project-error",
  "project-export-failed",
  "project-import-failed",
  "project-milestones",
  "project-name-required",
  "project-resources-empty",
  "project-resources-error",
  "project-resources-failed",
  "project-select-project-first",
  "project-select-project-resources",
  "project-task-name-required",
  "project-task-not-found",
  "project-title",
];

const BACKFILL_LOCALES = new Set(["fr", "de", "ja", "zh-CN"]);

function parseFtl(text) {
  const entries = new Map();
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (match && !entries.has(match[1])) entries.set(match[1], match[2]);
  }
  return entries;
}

function placeholders(value) {
  return Array.from(value.matchAll(/\{\s*\$?\s*([A-Za-z0-9_]+)\s*\}/g))
    .map((match) => match[1])
    .sort()
    .join(",");
}

function localeCatalogs() {
  const byLocale = new Map();
  for (const locale of LOCALES) {
    const dir = path.join(root, "botlib/locales", locale);
    const files = fs.readdirSync(dir).filter((name) => name.endsWith(".ftl")).sort();
    const entries = new Map();
    for (const file of files) {
      const parsed = parseFtl(fs.readFileSync(path.join(dir, file), "utf8"));
      for (const [key, value] of parsed) {
        if (!entries.has(key)) entries.set(key, { value, file });
      }
    }
    byLocale.set(locale, entries);
  }
  return byLocale;
}

function walk(rel, extensions) {
  const full = path.join(root, rel);
  if (!fs.existsSync(full)) return [];
  const out = [];
  for (const entry of fs.readdirSync(full, { withFileTypes: true })) {
    const child = path.join(rel, entry.name);
    if (entry.isDirectory()) out.push(...walk(child, extensions));
    else if (extensions.some((ext) => child.endsWith(ext))) out.push(child);
  }
  return out;
}

function stripComments(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

function isCatalogKey(key) {
  return /^[a-z][a-z0-9_.-]*$/.test(key);
}

function excludedKey(key) {
  // Dotted keys belong to per-app in-file catalogs (SheetI18n), not FTL.
  return key.includes(".") || key.endsWith("-");
}

const catalogs = localeCatalogs();
const en = catalogs.get("en");

const suiteFiles = SUITE_DIRS.flatMap((dir) => walk(dir, [".js", ".html", ".css"]));
const suiteKeys = new Set();
const helperBlocklist = new Set(["includes", "indexOf", "getItem", "setItem"]);
const helperBlockedMember = /(\.setAttribute|\.getAttribute|\.removeAttribute|\.hasAttribute|\.classList\.|\.getElementById|\.includes|\.indexOf|\.addEventListener|\.removeEventListener|\.getPropertyValue|\.removeProperty|\.getItem|\.setItem)$/;

for (const rel of suiteFiles) {
  const source = stripComments(read(rel));
  for (const match of source.matchAll(/\bdata-i18n(?:-(?!params\b)[a-z-]+)?\s*=\s*["']([^"']+)["']/g)) {
    if (isCatalogKey(match[1])) suiteKeys.add(match[1]);
  }
  for (const match of source.matchAll(/([A-Za-z_$][A-Za-z0-9_$.]*)\s*\(\s*["']([a-z][a-z0-9_.-]*)["']/g)) {
    const fn = match[1];
    const key = match[2];
    if (helperBlocklist.has(fn) || helperBlockedMember.test(fn)) continue;
    const looksLikeHelper =
      /(^|\.)(t|tr|T|_t)$/.test(fn) ||
      /(T|Tr)$/.test(fn) ||
      /(i18n|I18n)/.test(fn) ||
      fn === "gbDocsFindMessage";
    if (!looksLikeHelper || excludedKey(key)) continue;
    suiteKeys.add(key);
  }
}
assert.ok(suiteFiles.length > 500, `suite scan covers files (${suiteFiles.length})`);
assert.ok(suiteKeys.size > 2000, `suite scan finds catalog keys (${suiteKeys.size})`);

const rustFiles = fs.readdirSync(path.join(root, "botserver/crates"))
  .flatMap((crate) => walk(`botserver/crates/${crate}/src/ui_fragments`, [".rs", ".html"]))
  .filter((rel) => !/_tests\.rs$|\/tests\//.test(rel))
  .sort();
const rustDataKeys = new Set();
const rustHelperKeys = new Set();
for (const rel of rustFiles) {
  const source = stripComments(read(rel));
  for (const match of source.matchAll(/\bdata-i18n(?:-(?!params\b)[a-z-]+)?\s*=\s*(?:\\?["'])([a-z0-9][a-z0-9.-]*)(?:\\?["'])/g)) {
    rustDataKeys.add(match[1]);
  }
  for (const match of source.matchAll(/\b(?:i18n_span|i18n_text|i18n_attr|form_field_keyed|field_keyed|err_fragment_keyed)\s*\(\s*["']([a-z0-9][a-z0-9.-]*)["']/g)) {
    rustHelperKeys.add(match[1]);
  }
  for (const match of source.matchAll(/\b(?:error_box_keyed|error_box_message_keyed)\s*\(\s*[^,\n]+,\s*["']([a-z0-9][a-z0-9.-]*)["']/g)) {
    rustHelperKeys.add(match[1]);
  }
}
assert.ok(rustFiles.length > 30, `Rust fragment scan covers files (${rustFiles.length})`);
assert.ok(rustDataKeys.size > 300, `Rust fragments reference data-i18n keys (${rustDataKeys.size})`);
assert.ok(rustHelperKeys.size > 10, `Rust fragments reference keyed helper keys (${rustHelperKeys.size})`);

const referencedKeys = new Set([...suiteKeys, ...rustDataKeys, ...rustHelperKeys]);
let checked = 0;
for (const key of Array.from(referencedKeys).sort()) {
  if (excludedKey(key)) continue;
  const enEntry = en.get(key);
  assert.ok(enEntry, `en catalog carries referenced key ${key}`);
  const enPlaceholders = placeholders(enEntry.value);
  for (const locale of LOCALES) {
    const entry = catalogs.get(locale).get(key);
    assert.ok(entry, `${locale} catalog carries referenced key ${key}`);
    assert.ok(entry.value.trim().length > 0, `${locale} catalog has non-empty ${key}`);
    assert.equal(
      placeholders(entry.value),
      enPlaceholders,
      `${locale} placeholder parity for ${key}`,
    );
  }
  checked += 1;
}

/* Residual catalog added by #4858 stays in parity across all ten locales. */
for (const locale of LOCALES) {
  const entries = parseFtl(read(`botlib/locales/${locale}/issue-4858.ftl`));
  for (const key of NEW_KEYS) {
    assert.ok(entries.has(key), `${locale}/issue-4858.ftl carries ${key}`);
    assert.ok(entries.get(key).trim().length > 0, `${locale}/issue-4858.ftl has non-empty ${key}`);
  }
  for (const key of BACKFILL_KEYS) {
    if (BACKFILL_LOCALES.has(locale)) {
      assert.ok(entries.has(key), `${locale}/issue-4858.ftl carries backfilled ${key}`);
      assert.ok(entries.get(key).trim().length > 0, `${locale}/issue-4858.ftl has non-empty ${key}`);
    } else {
      assert.ok(
        catalogs.get(locale).has(key),
        `${locale} catalog already carries backfilled ${key}`,
      );
    }
  }
}
const enResidual = parseFtl(read("botlib/locales/en/issue-4858.ftl"));
assert.equal(enResidual.size, NEW_KEYS.length, "en issue-4858 catalog key count");
for (const key of NEW_KEYS) {
  for (const locale of LOCALES.slice(1)) {
    const entry = parseFtl(read(`botlib/locales/${locale}/issue-4858.ftl`)).get(key);
    assert.equal(
      placeholders(entry),
      placeholders(enResidual.get(key)),
      `${locale} issue-4858 placeholder parity for ${key}`,
    );
  }
}

console.log(
  `issue 4858 suite/fragment i18n parity: PASS (${checked} keys, ` +
  `${LOCALES.length} locales, ${suiteFiles.length} suite files, ${rustFiles.length} fragment files)`,
);
