"use strict";

/*
 * #3753 — 71-app mobile command audit.
 *
 * The registry is the source of truth for the apps a launcher can open. A
 * compact (touch) window may not keep a desktop-only interaction alive: a
 * hover-only action, a drag-only reorder, a right-click menu, a key chord or a
 * permanently docked pane has to move behind an explicit tap path. If a
 * desktop interaction has no meaningful touch equivalent it must be disabled
 * with a written reason, together with its trigger, focus target and pointer
 * handler.
 *
 * This test is deliberately data driven. `issues/app-contracts/app-smoke.toml`
 * carries one [mobile.<id>] contract per registry app:
 *
 *   primary            the task that stays immediately discoverable
 *   desktop_only       ids of interactions that do not exist on touch
 *   touch_alternative  "<desktop-only-id>=<tap path>" entries
 *   disabled_reason    "<desktop-only-id>=<why it is disabled>" entries
 *
 * The test fails when:
 *   - the server registry, the window-manager registry and the mobile contract
 *     do not describe the same 71 apps;
 *   - an app has no primary task or repeats a desktop-only id;
 *   - a desktop-only id is unknown or has neither an alternative nor a reason;
 *   - an id has both an alternative and a reason (ambiguous handling);
 *   - an alternative/reason names an id the app did not declare;
 *   - an alternative is empty, is only the id, or a reason is too short to be
 *     an explanation.
 *
 * It does not claim browser acceptance. Real touch, keyboard, Back, screen
 * reader and seeded-data checks stay in the #3753 evidence table.
 *
 * Run: node botui/tests/issue_3753_mobile_command_audit.test.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const REGISTRY_FILES = [
  "botserver/src/apps/registry/entries.rs",
  "botserver/src/apps/registry/entries_extra.rs",
];
const WINDOW_REGISTRY = "botui/ui/suite/js/window-manager/01_registry.js";
const MANIFEST = process.env.GB_MOBILE_CONTRACT || "issues/app-contracts/app-smoke.toml";
const EXPECTED_APPS = 71;

// One shared vocabulary keeps the contract comparable across 71 apps. A new
// interaction type must be declared here first, so the audit cannot silently
// accept a free-form label that no one reviews.
const DESKTOP_ONLY = {
  "hover-only": "an affordance revealed only by a mouse hover",
  "drag-only": "reordering, precision dragging or resizing by pointer drag",
  "right-click": "a context menu opened with the secondary mouse button",
  "keyboard-chord": "a shortcut or key chord as the only trigger",
  "multi-pane": "fixed side-by-side panes, columns or tabs",
  "permanent-rail": "an always-visible tree, sidebar or inspector",
  "desktop-shortcut": "a desktop-shell shortcut or hint",
  "fixed-layout": "a layout that only fits a wide window",
  "desktop-drop": "a desktop drag-and-drop drop zone",
  "free-float": "free-floating windows that overlap by design",
  "desktop-command": "a command that only the desktop shell can execute",
  "device-feature": "a control for a device capability this client lacks",
};

const read = (rel) => fs.readFileSync(path.isAbsolute(rel) ? rel : path.join(ROOT, rel), "utf8");

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed++;
    return true;
  }
  failed++;
  console.error("FAIL " + label + (detail ? ": " + detail : ""));
  return false;
}

// --- registry parsing ------------------------------------------------------

function matchingBrace(source, openIndex) {
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let i = openIndex; i < source.length; i++) {
    const ch = source[i];
    if (inString) {
      if (escaped) escaped = false;
      else if (ch === "\\") escaped = true;
      else if (ch === '"') inString = false;
      continue;
    }
    if (ch === '"') inString = true;
    else if (ch === "{") depth++;
    else if (ch === "}" && --depth === 0) return i;
  }
  return -1;
}

function serverRegistryIds() {
  const ids = [];
  for (const rel of REGISTRY_FILES) {
    const source = read(rel);
    const marker = /AppSpec\s*\{/g;
    let match;
    while ((match = marker.exec(source)) !== null) {
      const open = match.index + match[0].length - 1;
      const close = matchingBrace(source, open);
      if (close < 0) continue;
      const id = (source.slice(open + 1, close).match(/\bid:\s*"([^"]+)"/) || [])[1];
      if (id) ids.push(id);
    }
  }
  return ids;
}

function windowRegistryIds() {
  const source = read(WINDOW_REGISTRY);
  const start = source.indexOf("const APPS_REGISTRY = [");
  const end = source.indexOf("\n];", start);
  check(start >= 0 && end > start, "window-manager APPS_REGISTRY is parseable");
  const block = start >= 0 && end > start ? source.slice(start, end) : "";
  const ids = [];
  for (const match of block.matchAll(/\{\s*id:\s*"([^"]+)"/g)) ids.push(match[1]);
  return ids;
}

// --- tiny TOML subset parser for the mobile contract -----------------------

function stripComment(line) {
  let quote = null;
  let escaped = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (quote === '"') {
      if (escaped) escaped = false;
      else if (ch === "\\") escaped = true;
      else if (ch === '"') quote = null;
    } else if (ch === '"') {
      quote = ch;
    } else if (ch === "#") {
      return line.slice(0, i);
    }
  }
  return line;
}

function parseString(raw) {
  const value = raw.trim();
  if (value.startsWith('"') && value.endsWith('"')) return JSON.parse(value);
  if (value.startsWith("'") && value.endsWith("'")) {
    return value.slice(1, -1).replace(/\\'/g, "'");
  }
  throw new Error("unsupported string " + value);
}

function parseArray(raw) {
  const value = raw.trim();
  if (!value.startsWith("[") || !value.endsWith("]")) {
    throw new Error("unsupported array " + value);
  }
  const inner = value.slice(1, -1);
  const out = [];
  let current = "";
  let quote = null;
  let escaped = false;
  for (let i = 0; i < inner.length; i++) {
    const ch = inner[i];
    if (quote) {
      current += ch;
      if (quote === '"') {
        if (escaped) escaped = false;
        else if (ch === "\\") escaped = true;
        else if (ch === '"') quote = null;
      } else if (ch === "'") {
        quote = null;
      }
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      current += ch;
    } else if (ch === ",") {
      if (current.trim()) out.push(parseString(current));
      current = "";
    } else {
      current += ch;
    }
  }
  if (current.trim()) out.push(parseString(current));
  return out;
}

function mobileContracts() {
  const lines = read(MANIFEST).split(/\r?\n/);
  const contracts = {};
  let current = null;
  let currentLine = 0;
  for (let index = 0; index < lines.length; index++) {
    const raw = stripComment(lines[index]).trim();
    if (!raw) continue;
    const section = /^\[mobile\.([a-z0-9-]+)\]$/.exec(raw);
    if (section) {
      current = section[1];
      currentLine = index + 1;
      contracts[current] = {};
      continue;
    }
    if (raw.startsWith("[")) {
      current = null;
      continue;
    }
    if (!current) continue;
    const pair = /^([a-z_]+)\s*=\s*(.+)$/.exec(raw);
    if (!pair) {
      check(false, `mobile.${current} line ${currentLine} is not key = value`);
      continue;
    }
    const key = pair[1];
    if (Object.prototype.hasOwnProperty.call(contracts[current], key)) {
      check(false, `mobile.${current} repeats ${key}`);
      continue;
    }
    try {
      contracts[current][key] =
        pair[2].trim().startsWith("[") ? parseArray(pair[2]) : parseString(pair[2]);
    } catch (error) {
      check(false, `mobile.${current} ${key} cannot be parsed`, error.message);
    }
  }
  return contracts;
}

function mappingOf(entry, field, app) {
  const map = new Map();
  for (const item of entry[field] || []) {
    const at = item.indexOf("=");
    if (at <= 0) {
      check(false, `mobile.${app} ${field} must be "<id>=<text>"`, item);
      continue;
    }
    const id = item.slice(0, at).trim();
    const text = item.slice(at + 1).trim();
    if (map.has(id)) {
      check(false, `mobile.${app} ${field} repeats ${id}`);
      continue;
    }
    map.set(id, text);
  }
  return map;
}

// --- 1. the registries describe the same apps ------------------------------

const serverIds = serverRegistryIds();
const windowIds = windowRegistryIds();
const serverSet = new Set(serverIds);
const windowSet = new Set(windowIds);

check(serverIds.length === EXPECTED_APPS,
  `server registry has ${EXPECTED_APPS} apps`, String(serverIds.length));
check(windowIds.length === EXPECTED_APPS,
  `window manager has ${EXPECTED_APPS} apps`, String(windowIds.length));
check(serverSet.size === serverIds.length, "server registry ids are unique");
check(windowSet.size === windowIds.length, "window-manager ids are unique");

const serverOnly = [...serverSet].filter((id) => !windowSet.has(id));
const windowOnly = [...windowSet].filter((id) => !serverSet.has(id));
check(serverOnly.length === 0, "no server app is missing from the window manager",
  serverOnly.join(", "));
check(windowOnly.length === 0, "no window-manager app is missing from the server",
  windowOnly.join(", "));

// --- 2. every app declares a complete mobile contract ----------------------

const contracts = mobileContracts();
const contractIds = Object.keys(contracts);
const contractSet = new Set(contractIds);
check(contractIds.length === EXPECTED_APPS,
  `mobile contract covers ${EXPECTED_APPS} apps`, String(contractIds.length));
check(contractSet.size === contractIds.length, "mobile contract ids are unique");

const missing = [...serverSet].filter((id) => !contractSet.has(id));
const extra = [...contractSet].filter((id) => !serverSet.has(id));
check(missing.length === 0, "every registry app has a mobile contract", missing.join(", "));
check(extra.length === 0, "the mobile contract names only registry apps", extra.join(", "));

let alternativeCount = 0;
let disabledCount = 0;
let desktopOnlyCount = 0;

for (const app of serverIds) {
  const entry = contracts[app];
  if (!entry) continue;

  const primary = typeof entry.primary === "string" ? entry.primary.trim() : "";
  check(primary.length >= 20,
    `mobile.${app} declares a usable primary task`, String(primary.length));

  const declared = entry.desktop_only;
  check(Array.isArray(declared),
    `mobile.${app} declares desktop_only as an array`, typeof declared);
  if (!Array.isArray(declared)) continue;

  const seen = new Set();
  const tokens = [];
  for (const token of declared) {
    check(typeof token === "string" && Object.prototype.hasOwnProperty.call(DESKTOP_ONLY, token),
      `mobile.${app} uses a known desktop-only id`, String(token));
    if (seen.has(token)) {
      check(false, `mobile.${app} repeats desktop-only id ${token}`);
      continue;
    }
    seen.add(token);
    tokens.push(token);
  }
  desktopOnlyCount += tokens.length;

  if (tokens.length === 0) {
    check(typeof entry.no_desktop_only_reason === "string" &&
      entry.no_desktop_only_reason.trim().length >= 20,
    `mobile.${app} explains why it has no desktop-only interaction`);
    continue;
  }

  check(typeof entry.no_desktop_only_reason !== "string",
    `mobile.${app} does not claim both no desktop-only interaction and a list`);

  const alternatives = mappingOf(entry, "touch_alternative", app);
  const disabled = mappingOf(entry, "disabled_reason", app);

  for (const id of alternatives.keys()) {
    check(seen.has(id), `mobile.${app} touch_alternative names a declared id`, id);
  }
  for (const id of disabled.keys()) {
    check(seen.has(id), `mobile.${app} disabled_reason names a declared id`, id);
  }

  for (const token of tokens) {
    const hasAlternative = alternatives.has(token);
    const hasReason = disabled.has(token);
    check(hasAlternative !== hasReason,
      `mobile.${app} ${token} has exactly one handling`,
      hasAlternative ? "both alternative and reason" : "neither alternative nor reason");

    if (hasAlternative) {
      const text = alternatives.get(token).trim();
      alternativeCount++;
      check(text.length >= 20 && text !== token,
        `mobile.${app} ${token} touch alternative is a real tap path`, text);
      check(!/\bhover\b/i.test(text) || /\btap\b/i.test(text),
        `mobile.${app} ${token} alternative does not depend on hover`, text);
    }
    if (hasReason) {
      const text = disabled.get(token).trim();
      disabledCount++;
      check(text.length >= 30,
        `mobile.${app} ${token} disabled reason explains the omission`, text);
      check(/\b(hide|hidden|disable|disabled|no touch|not available|cannot|unsupported|no equivalent)\b/i.test(text),
        `mobile.${app} ${token} disabled reason says what happens`, text);
    }
  }
}

// The audit must exercise both outcomes, otherwise "disabled with a reason"
// could rot into an unused branch that never gets reviewed.
check(alternativeCount >= 60, "most desktop-only interactions have a tap path",
  String(alternativeCount));
check(disabledCount >= 1, "at least one desktop-only interaction is explicitly disabled",
  String(disabledCount));
check(desktopOnlyCount >= EXPECTED_APPS,
  "the contract covers at least one desktop-only interaction per app on average",
  String(desktopOnlyCount));

// --- 3. desktop-only app commands are covered by the same contract ---------

function commandDefinitions() {
  const root = path.join(ROOT, "botserver", "src", "apps", "commands");
  const files = [];
  const visit = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) visit(full);
      else if (entry.name.endsWith(".rs") && !entry.name.endsWith("_tests.rs")) files.push(full);
    }
  };
  visit(root);

  const commands = [];
  for (const file of files) {
    const source = fs.readFileSync(file, "utf8");
    const pattern = /\bcmd\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"/g;
    let match;
    while ((match = pattern.exec(source)) !== null) {
      commands.push({
        app: match[1],
        name: match[2],
        label: match[3],
        summary: match[4],
        file: path.relative(ROOT, file),
      });
    }
  }
  return commands;
}

const commands = commandDefinitions();
check(commands.length >= EXPECTED_APPS,
  "parsed the per-app command registry", String(commands.length));

const commandsByApp = new Map();
for (const command of commands) {
  if (!commandsByApp.has(command.app)) commandsByApp.set(command.app, []);
  commandsByApp.get(command.app).push(command);
}
for (const app of commandsByApp.keys()) {
  check(serverSet.has(app), `command ${commandsByApp.get(app)[0].name} names a registry app`, app);
}

function contractTokens(app) {
  const entry = contracts[app];
  return entry && Array.isArray(entry.desktop_only) ? entry.desktop_only : [];
}

for (const command of commands) {
  const tokens = contractTokens(command.app);
  if (command.app === "desktop") {
    check(tokens.includes("desktop-shortcut") || tokens.includes("desktop-command"),
      `${command.name} is covered as a desktop-only command`, tokens.join(", "));
    const entry = contracts[command.app] || {};
    const reasons = (entry.disabled_reason || []).join(" ");
    check(/\b(remote-desktop|desktop|keyboard shortcuts)\b/i.test(reasons),
      `${command.name} has an explicit disabled reason for touch`,
      reasons || "none");
  }
  if (/\bdrag(?:-and-drop)?\b/i.test(command.summary)) {
    check(tokens.includes("drag-only"),
      `${command.name} drag interaction has a touch contract`, tokens.join(", "));
  }
  if (/\bhover\b/i.test(command.summary)) {
    check(tokens.includes("hover-only"),
      `${command.name} hover interaction has a touch contract`, tokens.join(", "));
  }
}

// --- 4. the token vocabulary is not dead -----------------------------------

const used = new Set();
for (const entry of Object.values(contracts)) {
  for (const token of entry.desktop_only || []) used.add(token);
}
const unused = Object.keys(DESKTOP_ONLY).filter((token) => !used.has(token));
check(unused.length === 0, "every desktop-only id is exercised by an app", unused.join(", "));

// #3753 — the runtime mounted-fragment policy must stay present alongside the
// manifest. Without this guard a complete TOML audit could still leave a
// newly mounted desktop-only button active on a phone.
const commandRegistry = read("botui/ui/suite/js/command-registry.js");
check(commandRegistry.includes("data-gb-desktop-only"),
  "runtime mobile policy recognizes desktop-only commands");
check(commandRegistry.includes("data-gb-mobile-alternative") &&
  commandRegistry.includes("data-gb-mobile-disabled-reason"),
  "runtime mobile policy requires an alternative or disabled reason");

console.log(
  `issue_3753_mobile_command_audit: ${passed} passed, ${failed} failed ` +
  `(${serverIds.length} apps, ${desktopOnlyCount} desktop-only interactions, ` +
  `${alternativeCount} touch alternatives, ${disabledCount} disabled with a reason)`,
);
process.exit(failed === 0 ? 0 : 1);
