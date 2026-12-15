"use strict";

/*
 * #3675 — one shared command catalogue for the Docs, Slides and Sheet
 * toolbars.
 *
 * The test proves the three apps cannot drift:
 *   - every shared key exists in all ten locale catalogues;
 *   - the same action keeps one key, fallback, tooltip and shortcut in every
 *     app, and the markup advertises exactly that shortcut;
 *   - toolbar controls take their name from the catalogue (`data-i18n-title`,
 *     `data-i18n-aria-label`) and never invent a divergent hardcoded label;
 *   - no toolbar borrows the Paper/Goals/Campaign keys of another app.
 *
 * Run: node botui/tests/issue_3675_command_catalog_parity.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
const SUITE = path.join(ROOT, "botui", "ui", "suite");
const REGISTRY = path.join(SUITE, "js", "command-registry.js");
const APPS = {
  docs: [path.join(SUITE, "docs", "docs.html")],
  slides: [path.join(SUITE, "slides", "slides.html")],
  sheet: [path.join(SUITE, "sheet", "sheet.html")],
};
const APP_JS = ["docs", "slides", "sheet"].map((app) => path.join(SUITE, app));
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

function commandTags(text) {
  const tags = [];
  for (const match of text.matchAll(/<(?:button|a|div|span|input)\b[^>]*>/g)) {
    const attrs = attrsOf(match[0]);
    if (attrs["data-gb-command"]) tags.push(attrs);
  }
  return tags;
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

function walkJs(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "vendor" || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkJs(full));
    else if (entry.name.endsWith(".js")) out.push(full);
  }
  return out;
}

// --- the catalogue ---------------------------------------------------------
const sandbox = {
  window: {},
  document: { readyState: "complete", addEventListener() {}, querySelectorAll() { return []; } },
  console,
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(REGISTRY, "utf8"), sandbox, { filename: REGISTRY });
const commands = sandbox.window.GBCommands;
check(!!commands && typeof commands.command === "function", "registry exports GBCommands.command");
const entries = (commands && commands.commands) || {};
const shared = (commands && commands.shared) || {};
const sharedNames = Object.keys(shared);
check(sharedNames.length >= 15, "shared catalogue declares the common actions (" + sharedNames.length + ")");

const byName = {};
for (const id of Object.keys(entries)) {
  const app = id.split(".")[0];
  if (!APPS[app]) continue;
  const entry = entries[id];
  const name = id.slice(app.length + 1);
  if (!entry.labelKey.startsWith("command-")) continue;
  check(entry.labelKey === "command-" + name, id + " uses the shared command key");
  check(typeof entry.fallback === "string" && entry.fallback.length > 0, id + " has an English fallback");
  check(typeof entry.tooltip === "string" && entry.tooltip.length > 0, id + " has an English tooltip");
  check(typeof entry.shortcut === "string", id + " declares a shortcut");
  byName[name] = byName[name] || [];
  byName[name].push(entry);
}

check(Object.keys(byName).length >= 15, "the three app toolbars share the common commands (" + Object.keys(byName).length + ")");
for (const [name, list] of Object.entries(byName)) {
  const first = list[0];
  for (const entry of list.slice(1)) {
    check(entry.labelKey === first.labelKey, name + " keeps one key across apps");
    check(entry.fallback === first.fallback, name + " keeps one fallback across apps");
    check(entry.tooltip === first.tooltip, name + " keeps one tooltip across apps");
    check(entry.shortcut === first.shortcut, name + " keeps one shortcut across apps");
  }
}

// --- markup: catalogue attributes, truthful shortcuts, no hardcoding ------
for (const [app, files] of Object.entries(APPS)) {
  for (const file of files) {
    const relative = path.relative(ROOT, file);
    check(fs.existsSync(file), "toolbar exists: " + relative);
    if (!fs.existsSync(file)) continue;
    const text = fs.readFileSync(file, "utf8");
    const tags = commandTags(text);
    check(tags.length >= 8, relative + " decorates its shared commands (" + tags.length + ")");
    for (const attrs of tags) {
      const id = attrs["data-gb-command"];
      const entry = commands.command(id);
      check(!!entry, relative + " references a registered command: " + id);
      if (!entry) continue;
      check(id.split(".")[0] === app, relative + " uses only its own app prefix: " + id);
      // Docs-only commands keep the Docs namespace until they are shared.
      if (!entry.labelKey.startsWith("command-")) continue;
      check(attrs["data-i18n-title"] === entry.tooltipKey,
        relative + " " + id + " titles from " + entry.tooltipKey);
      check(attrs["data-i18n-aria-label"] === entry.labelKey,
        relative + " " + id + " names from " + entry.labelKey);
      check(!attrs.title,
        relative + " " + id + " has no hardcoded title (registry supplies it)");
      check(!attrs["aria-label"],
        relative + " " + id + " has no hardcoded aria-label (registry supplies it)");
      check((attrs["aria-keyshortcuts"] || "") === entry.shortcut,
        relative + " " + id + " advertises " + (entry.shortcut || "no shortcut") +
        " (found " + (attrs["aria-keyshortcuts"] || "none") + ")");
    }
    for (const match of text.matchAll(/data-i18n[a-z-]*="(paper|goals|campaign)-[^"]*"/g)) {
      check(false, relative + " does not borrow another app's key: " + match[1]);
    }
  }
}

// Dynamic toolbars (mobile sidebar) must register their command too.
for (const directory of APP_JS) {
  for (const file of walkJs(directory)) {
    const relative = path.relative(ROOT, file);
    const text = fs.readFileSync(file, "utf8");
    for (const match of text.matchAll(/["']data-gb-command["']\s*,\s*["']([^"']+)["']/g)) {
      check(!!commands.command(match[1]), relative + " registers dynamic command " + match[1]);
    }
    for (const match of text.matchAll(/["'](paper|goals|campaign)-(bold|italic|underline|align-[a-z]+|toggle-sidebar)["']/g)) {
      check(false, relative + " hardcodes a foreign command key: " + match[0]);
    }
  }
}

// --- catalogues: every shared key in every locale --------------------------
const english = localeKeys("en");
for (const name of Object.keys(byName)) {
  const key = "command-" + name;
  check(english.has(key), "English defines " + key);
}
for (const locale of LOCALES) {
  check(fs.existsSync(path.join(ROOT, "botlib", "locales", locale, "office-commands.ftl")),
    locale + " has the shared command catalogue");
  const keys = localeKeys(locale);
  const missing = Object.keys(byName).map((name) => "command-" + name).filter((key) => !keys.has(key));
  check(missing.length === 0,
    locale + " defines every shared command key" + (missing.length ? ": " + missing.slice(0, 6).join(", ") : ""));
}

const apps = Object.keys(APPS).map((app) => Object.keys(entries).filter((id) => id.startsWith(app + ".")).length);
console.log(`issue_3675_command_catalog_parity: ${sharedNames.length} shared actions, ${Object.keys(entries).length} app commands (docs ${apps[0]}, slides ${apps[1]}, sheet ${apps[2]})`);
console.log(`issue_3675_command_catalog_parity: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
