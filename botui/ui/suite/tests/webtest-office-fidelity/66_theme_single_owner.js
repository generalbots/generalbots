"use strict";

const { boot } = require("../../../../tests/issue_3656_theme_state.test");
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
  return section(source.replace(/\/\*[\s\S]*?\*\//g, ""), selector + " {", "}");
}

h.staticTest("#2930/#3656 one shipped Appearance owner sets the accent and resolved scheme", function () {
  const owner = h.readSuite(RESOLVER);
  const themeWrite = /setAttribute\(\s*["']data-theme["']/g;
  const schemeWrite = /setAttribute\(\s*["']data-color-scheme["']/g;
  h.assertEqual(count(owner, themeWrite), 1, "exactly one root accent writer");
  const tab = boot({ entries: { "gb-appearance": '{"version":1,"scheme":"dark","accent":"carbon"}' } });
  tab.verify("dark", "carbon");
  h.assertEqual(JSON.stringify(tab.paints), JSON.stringify([
    ["data-theme", "carbon"], ["data-color-scheme", "dark"]
  ]), "each attribute is painted once during suite boot");

  for (const file of CONSUMERS) {
    const source = h.readSuite(file);
    h.assertEqual(count(source, themeWrite), 0, file + " delegates accent writes");
    h.assertEqual(count(source, schemeWrite), 0, file + " delegates scheme writes");
    h.assert(!/\.dataset\.(theme|colorScheme)\s*=(?!=)/.test(source), file + " delegates dataset writes");
  }

  for (const file of [RESOLVER, MANAGER]) {
    h.assert(h.readSuite(file).split("\n").length < 450, file + " stays under 450 lines");
  }
});

h.test("#2930/#3656 legacy migration writes only the canonical versioned preference", function () {
  const legacy = {
    "gb-theme": "system",
    "gb-theme-example": "nord",
    "gb-theme-data-example": '{"theme_base":"paper"}',
    "gb-accent": "#123abc"
  };
  const tab = boot({ entries: legacy, pathname: "/bot/example", osDark: true });
  tab.verify("dark", "custom");
  h.assertEqual(tab.writes.join(","), "gb-appearance", "one canonical write");
  h.assertEqual(tab.values.get("gb-appearance"),
    '{"version":1,"scheme":"system","accent":"custom","custom":"#123ABC"}');
  tab.flip();
  tab.verify("light", "custom");
  h.assertEqual(tab.writes.length, 1, "OS changes do not persist a new preference");
  for (const file of CONSUMERS) {
    h.assert(!/localStorage\s*\.\s*setItem\(\s*["'`]gb-(theme|accent|appearance)\b/.test(h.readSuite(file)),
      file + " cannot bypass Appearance persistence");
  }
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

h.test("#2930/#3656 the selector catalog and public APIs match the resolver", function () {
  const tab = boot();
  const { theme, manager } = tab;
  const ids = manager.getAvailableThemes().map((entry) => entry.id);
  h.assert(ids.length >= 30, "the shipped theme catalog survives the refactor");
  h.assertEqual(new Set(ids).size, ids.length, "selector IDs are unique");
  for (const id of ids) {
    h.assertEqual(theme.resolve({ scheme: "dark", accent: id }).accent, id, "resolver accepts " + id);
    h.assert(h.fileExistsRepo("botui/ui/suite/public/themes/" + id + ".css"), "missing theme asset " + id);
  }
  for (const name of ["init", "loadTheme", "setThemeFromServer", "loadSavedTheme",
    "applyCustomizations", "subscribe", "getAvailableThemes"]) {
    h.assertEqual(typeof manager[name], "function", "preserve ThemeManager." + name);
  }
  for (const name of ["get", "current", "currentScheme"]) {
    h.assertEqual(manager[name], theme[name], "the adapter delegates " + name);
  }
  h.assertEqual(tab.alias, theme, "both globals expose the same resolver");
  tab.storage('{"version":1,"scheme":"dark","accent":"default"}');
  h.assertEqual(tab.changes.length, 1, "one event for the scheme switch");
  h.assertEqual(tab.changes[0].resolvedScheme, "dark");
});
