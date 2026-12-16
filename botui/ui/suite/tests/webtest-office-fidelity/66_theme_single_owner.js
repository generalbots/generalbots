"use strict";

const h = require("./00_harness");

const RESOLVER = "identity/theme.js";
const MANAGER = "js/theme-manager.js";
const SHELLS = ["desktop.html", "assistant/assistant.html"];
const CONSUMERS = [
  MANAGER,
  ...SHELLS,
  "desktop-inline/04_auth_fullscreen_a.js",
  "js/base/01_product_config.js",
  "js/base/02_theme.js",
  "js/control-center.js",
  "settings/main/05_ui_bindings.js",
  "settings/main/07_appearance.js",
  "settings/settings-preferences.js",
  "settings/settings-preview.js",
  "assistant/modules/09b_patterns.js",
];

function count(source, pattern) {
  return (source.match(pattern) || []).length;
}

function section(source, start, end) {
  const first = source.indexOf(start);
  const last = source.indexOf(end, first + start.length);
  h.assert(first >= 0 && last > first, "missing source section " + start);
  return source.slice(first, last);
}

function cssRule(source, selector) {
  return section(source, selector + " {", "}");
}

h.staticTest("#2930/#3656 one shipped Appearance owner sets the accent and resolved scheme", function () {
  const owner = h.readSuite(RESOLVER);
  const themeWrite = /setAttribute\(\s*["']data-theme["']/g;
  const schemeWrite = /setAttribute\(\s*["']data-color-scheme["']/g;
  h.assertEqual(count(owner, themeWrite), 1, "exactly one root accent writer");
  const apply = section(owner, "function applyAttributes(", "function stylesheet(");
  h.assertEqual(count(apply, themeWrite), 1, "the shared painter writes the root accent");
  h.assertEqual(count(apply, schemeWrite), 1, "the shared painter writes the resolved scheme");
  h.assert(apply.includes("root.style.colorScheme = state.resolvedScheme"), "native controls use the resolved scheme");
  h.assert(apply.includes("window.GBIdentity?.applyChoice(root, state.custom, state.resolvedScheme)"),
    "the same painter applies and clears inline custom accents");

  for (const file of CONSUMERS) {
    const source = h.readSuite(file);
    h.assertEqual(count(source, themeWrite), 0, file + " delegates accent writes");
    h.assertEqual(count(source, schemeWrite), 0, file + " delegates scheme writes");
    h.assert(!/\.dataset\.(theme|colorScheme)\s*=(?!=)/.test(source), file + " delegates dataset writes");
  }

  for (const file of SHELLS) {
    const head = section(h.readSuite(file), "<head>", "</head>");
    const load = head.search(/<script\s+src="\/suite\/identity\/theme\.js[^"]*"\s+data-suite-appearance><\/script>/);
    const boot = head.indexOf("window.GBThemeState.boot()");
    h.assert(load >= 0 && boot > load, file + " loads and boots the shared resolver in its head");
    h.assert(!head.includes("/suite/js/theme-scheme.js"), file + " does not mount a second scheme owner");
  }

  for (const file of [RESOLVER, MANAGER]) {
    h.assert(h.readSuite(file).split("\n").length < 450, file + " stays under 450 lines");
  }
});

h.staticTest("#2930/#3656 one versioned write path and ordered legacy migration", function () {
  const owner = h.readSuite(RESOLVER);
  const read = section(owner, "function read()", "function sameChoice(");
  const write = section(owner, "function write(", "function resolve(");
  const sources = [
    "localStorage.getItem(STORAGE_KEY)",
    "state?.version === VERSION",
    'localStorage.getItem("gb-theme")',
    'localStorage.getItem("gb-theme-" + bot)',
    'localStorage.getItem("gb-theme-data-" + bot)',
    'localStorage.getItem("gb-accent")',
    "write(migrated)",
  ];
  let last = -1;
  for (const source of sources) {
    const index = read.indexOf(source);
    h.assert(index > last, "missing or reordered migration step " + source);
    last = index;
  }

  h.assert(owner.includes('const STORAGE_KEY = "gb-appearance"'), "scheme and accent use one storage record");
  h.assert(write.includes("JSON.stringify({ version: VERSION, ...choice })"), "persist a versioned preference");
  h.assertEqual(count(owner, /localStorage\.setItem\(/g), 1, "the resolver writes one key");
  h.assert(write.includes("localStorage.setItem(STORAGE_KEY, value)"), "writes use the canonical key");
  for (const file of CONSUMERS) {
    h.assert(!/localStorage\s*\.\s*setItem\(\s*["'`]gb-(theme|accent|appearance)\b/.test(h.readSuite(file)),
      file + " cannot bypass Appearance persistence");
  }

  const resolve = section(owner, "function resolve(", "function hasSheet(");
  h.assert(resolve.includes("scheme, accent"), "scheme and accent stay independent");
  h.assert(resolve.includes('scheme === "system"'), "only System resolves against OS polarity");
  h.assertEqual(count(owner, /matchMedia\("\(prefers-color-scheme: dark\)"\)/g), 1, "one media query per owner");
});

h.staticTest("#2930/#3656 named accents inherit the same paper, ink, border and focus roles", function () {
  const tokens = h.readSuite("css/identity-tokens.css");
  const light = cssRule(tokens, ":root");
  const dark = cssRule(tokens, ':root[data-color-scheme="dark"]');
  h.assert(light.includes("color-scheme: light"), "canonical light tokens also style native controls");
  h.assert(dark.includes("color-scheme: dark"), "canonical dark tokens also style native controls");
  for (const role of ["--id-paper:", "--id-ink:", "--id-line:"]) {
    h.assert(light.includes(role) && dark.includes(role), role + " comes from the scheme");
  }
  h.assert(light.includes("--id-accent: #F28C28;"), "Default keeps the design system accent");
  h.assert(light.includes("--id-focus: 0 0 0 2px var(--id-accent-text);"), "focus tracks accent text");

  const defaults = cssRule(h.readSuite("public/themes/default.css"), ":root[data-theme][data-color-scheme]");
  for (const alias of ["--background: var(--id-paper);", "--bg: var(--id-paper);",
    "--foreground: var(--id-ink);", "--text: var(--id-ink);", "--border-color: var(--id-line);"]) {
    h.assert(defaults.includes(alias), "legacy role stays tied to identity tokens: " + alias);
  }

  for (const id of ["light", "carbon", "high-contrast", "3dbevel"]) {
    const css = h.readSuite("public/themes/" + id + ".css");
    const selector = ':root[data-theme="' + id + '"]';
    for (const rule of [cssRule(css, selector), cssRule(css, selector + '[data-color-scheme="dark"]')]) {
      h.assert(rule.includes("--id-accent:"), id + " retains its scheme-aware accent");
      h.assert(rule.includes("--id-accent-text:"), id + " retains its accessible accent text");
      h.assert(!/--id-(?:paper|ink|line|surface|focus|radius)[\w-]*\s*:/.test(rule),
        id + " inherits neutral and layout tokens");
    }
  }
});

h.staticTest("#2930/#3656 the selector catalog and public APIs match the resolver", function () {
  const owner = h.readSuite(RESOLVER);
  const manager = h.readSuite(MANAGER);
  const catalog = section(manager, "const themes = [", "];");
  const ids = Array.from(catalog.matchAll(/\bid:\s*"([^"]+)"/g), (match) => match[1]);
  const allowed = Array.from(section(owner, "const ACCENTS = new Set([", "]);").matchAll(/"([^"]+)"/g),
    (match) => match[1]);
  h.assert(ids.length >= 30, "the shipped theme catalog survives the refactor");
  h.assertEqual(new Set(ids).size, ids.length, "selector IDs are unique");
  h.assertEqual(ids.slice().sort().join(","), allowed.sort().join(","), "every selector ID is accepted by the resolver");
  for (const id of ids) {
    h.assert(h.fileExistsRepo("botui/ui/suite/public/themes/" + id + ".css"), "missing theme asset " + id);
  }

  const api = section(manager, "const api = {", "window.ThemeManager = api;");
  for (const name of ["init", "loadTheme", "setThemeFromServer", "loadSavedTheme",
    "applyCustomizations", "subscribe", "getAvailableThemes"]) {
    h.assert(new RegExp("\\b" + name + "[(),:]").test(api), "preserve ThemeManager." + name);
  }
  for (const binding of ["get: state.get", "current: state.current", "currentScheme: state.currentScheme"]) {
    h.assert(api.includes(binding), "the adapter delegates " + binding);
  }
  h.assert(owner.includes("window.GBThemeState = window.GBTheme = api;"), "legacy and current globals share one API");
  h.assert(owner.includes('new CustomEvent("gb:themechange"'), "preserve the shared change event");
  h.assert(manager.includes('translate("theme-high-contrast", theme.name)'), "preserve the translated high-contrast label");
});
