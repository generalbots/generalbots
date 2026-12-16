"use strict";

/*
 * #3675 — Docs/Mail toolbars must use their own command ids and translation
 * keys. Paper/Goals/Campaign strings are other apps' catalogues; borrowing
 * them makes a change in one app silently rename a button in another. The
 * shortcut advertised through aria-keyshortcuts also has to match the shared
 * command registry.
 *
 * Run: node botui/tests/issue_3675_toolbar_command_registry.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
const REGISTRY = path.join(ROOT, "botui", "ui", "suite", "js", "command-registry.js");
const TOOLBARS = {
  docs: [path.join(ROOT, "botui", "ui", "suite", "docs", "docs.html")],
  mail: [
    path.join(ROOT, "botui", "ui", "suite", "mail", "partials", "05_compose_toolbar.html"),
    path.join(ROOT, "botui", "ui", "suite", "mail", "mail-templates.js"),
  ],
};
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

function attrsOf(tag) {
  const attrs = {};
  for (const match of tag.matchAll(/([a-z0-9-]+)="([^"]*)"/g)) attrs[match[1]] = match[2];
  return attrs;
}

function tagsIn(text) {
  const out = [];
  for (const match of text.matchAll(/<(?:button|a|div|span|input)\b[^>]*>/g)) out.push(attrsOf(match[0]));
  return out;
}

function keysIn(text) {
  const keys = new Set();
  for (const match of text.matchAll(
    /data-i18n(?:-html|-placeholder|-title|-aria-label|-value|-label)?="([^"]+)"/g,
  )) {
    keys.add(match[1]);
  }
  return keys;
}

function localeKeys(locale) {
  const dir = path.join(ROOT, "botlib", "locales", locale);
  const keys = new Set();
  for (const file of fs.readdirSync(dir)) {
    if (!file.endsWith(".ftl")) continue;
    const text = fs.readFileSync(path.join(dir, file), "utf8");
    for (const match of text.matchAll(/^([a-z0-9-]+)\s*=/gm)) keys.add(match[1]);
  }
  return keys;
}

// --- shared registry -------------------------------------------------------
check(fs.existsSync(REGISTRY), "shared command registry exists");
const sandbox = {
  window: {},
  document: {
    readyState: "complete",
    addEventListener() {},
    querySelectorAll() {
      return [];
    },
  },
  console,
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(REGISTRY, "utf8"), sandbox, { filename: REGISTRY });
const commands = sandbox.window.GBCommands;
check(!!commands && typeof commands.command === "function", "registry exports GBCommands.command");
const entries = (commands && commands.commands) || {};
const ids = Object.keys(entries);
check(ids.length >= 30, "registry covers the Docs and Mail toolbars (" + ids.length + " ids)");

for (const id of ids) {
  const entry = entries[id];
  const app = id.split(".")[0];
  check(["docs", "slides", "sheet", "mail"].includes(app),
    "registry id names an in-scope app: " + id);
  check(typeof entry.labelKey === "string" &&
    (entry.labelKey.startsWith(app + "-") || entry.labelKey.startsWith("command-")),
  id + " uses a shared or app label key (" + entry.labelKey + ")");
  check(typeof entry.tooltipKey === "string" &&
    (entry.tooltipKey.startsWith(app + "-") || entry.tooltipKey.startsWith("command-")),
  id + " uses a shared or app tooltip key (" + entry.tooltipKey + ")");
  check(typeof entry.shortcut === "string", id + " declares a shortcut field");
}

// --- toolbars: own keys only, registry ids, truthful shortcuts -------------
const SHARED = new Set(["app-service-unavailable", "status-loading"]);
for (const [app, files] of Object.entries(TOOLBARS)) {
  for (const file of files) {
    const relative = path.relative(ROOT, file);
    check(fs.existsSync(file), "toolbar file exists: " + relative);
    if (!fs.existsSync(file)) continue;
    const text = fs.readFileSync(file, "utf8");

    for (const key of keysIn(text)) {
      const owned = key.startsWith(app + "-") || key.startsWith("command-") ||
        key.startsWith("action-") || key.startsWith("status-") || SHARED.has(key);
      check(owned, relative + " does not borrow another app's key: " + key);
      if (!owned) {
        check(!/^(paper|goals|campaign|slides|sheet|chat|attendant|minutes|settings)-/.test(key),
          relative + " keeps cross-app prefixes out: " + key);
      }
    }

    const tags = tagsIn(text);
    let tagged = 0;
    for (const attrs of tags) {
      const id = attrs["data-gb-command"];
      if (!id) continue;
      tagged++;
      const entry = commands.command(id);
      check(!!entry, relative + " references a registered command: " + id);
      if (!entry) continue;
      check(attrs["data-i18n-title"] === entry.tooltipKey ||
        attrs["data-i18n-aria-label"] === entry.labelKey,
      relative + " " + id + " uses its registry label key");
      if (entry.shortcut) {
        check(attrs["aria-keyshortcuts"] === entry.shortcut,
          relative + " " + id + " advertises " + entry.shortcut +
          " (found " + (attrs["aria-keyshortcuts"] || "none") + ")");
      }
    }
    check(tagged > 0, relative + " marks its toolbar buttons with data-gb-command");
  }
}

// The three shortcuts the issue names must be visible in both toolbars.
const docsHtml = fs.readFileSync(TOOLBARS.docs[0], "utf8");
for (const shortcut of ["Control+Z", "Control+B", "Control+I", "Control+U", "Control+Enter"]) {
  check(docsHtml.includes('aria-keyshortcuts="' + shortcut + '"'),
    "Docs advertises " + shortcut);
}
const mailHtml = TOOLBARS.mail.map((file) => fs.readFileSync(file, "utf8")).join("\n");
for (const shortcut of ["Control+B", "Control+I", "Control+U"]) {
  check(mailHtml.includes('aria-keyshortcuts="' + shortcut + '"'),
    "Mail advertises " + shortcut);
}

// --- keyboard handlers keep the advertised shortcuts working ---------------
const docsFormat = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "docs", "modules", "04_ui_b_format.js"), "utf8");
const docsHistory = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "docs", "modules", "11_history_server.js"), "utf8");
const mailCompose = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "mail", "modules", "01_compose.js"), "utf8");
check(docsFormat.includes('key === "b"') && docsFormat.includes("docsFormat(command)"),
  "Docs handles Ctrl+B / Ctrl+I / Ctrl+U");
check(docsHistory.includes('key !== "y"'), "Docs handles Ctrl+Y for redo");
check(mailCompose.includes('key === "b"') && mailCompose.includes("formatText(command)"),
  "Mail compose handles Ctrl+B / Ctrl+I / Ctrl+U");

// --- catalogues: every registered key exists in every locale ---------------
const english = localeKeys("en");
for (const id of ids) {
  const entry = entries[id];
  check(english.has(entry.labelKey), "English defines " + entry.labelKey);
  check(english.has(entry.tooltipKey), "English defines " + entry.tooltipKey);
}
for (const locale of LOCALES) {
  const keys = localeKeys(locale);
  const missing = [];
  for (const id of ids) {
    const entry = entries[id];
    if (!keys.has(entry.labelKey)) missing.push(entry.labelKey);
    if (!keys.has(entry.tooltipKey)) missing.push(entry.tooltipKey);
  }
  check(missing.length === 0,
    locale + " defines every command key" + (missing.length ? ": " + missing.slice(0, 5).join(", ") : ""));
}

console.log(`issue_3675_toolbar_command_registry: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
