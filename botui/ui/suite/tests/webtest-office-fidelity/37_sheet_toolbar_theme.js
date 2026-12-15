"use strict";

const assert = require("node:assert/strict");
const h = require("./00_harness");

function declarations(file, selector) {
  const css = h.readSuite(file).replace(/\/\*[\s\S]*?\*\//g, "");
  const results = new Map();
  for (const [, selectors, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (!selectors.split(",").some((part) => part.trim() === selector)) continue;
    for (const declaration of body.split(";")) {
      const colon = declaration.indexOf(":");
      if (colon < 0) continue;
      results.set(declaration.slice(0, colon).trim(), declaration.slice(colon + 1).trim());
    }
  }
  assert.ok(results.size, file + " has rules for " + selector);
  return results;
}

h.staticTest("Sheet toolbar and both rows use scheme-owned surfaces and separators", function () {
  const toolbar = declarations("css/suite.css", ".sheet-toolbar");
  assert.equal(toolbar.get("background"), "var(--surface-raised, var(--surface)) !important");
  assert.equal(toolbar.get("border-bottom"), "1px solid var(--border-color, var(--border)) !important");

  const theme = "sheet/css/99_theme.css";
  const scope = declarations(theme, ".sheet-app.sheet-app");
  assert.equal(scope.get("--surface"), "var(--id-surface)");
  assert.equal(scope.get("--surface-raised"), "var(--id-surface-solid)");
  assert.equal(scope.get("--surface-hover"), "var(--id-fill)");
  assert.equal(scope.get("--border-color"), "var(--id-line)");

  for (const row of ["main", "format"]) {
    const style = declarations(theme, ".sheet-app.sheet-app .sheet-toolbar-row-" + row);
    assert.equal(style.get("background"), "var(--surface-raised, var(--id-surface-solid))");
    assert.equal(style.get("background-color"), undefined);
  }
});

h.staticTest("Sheet toolbar base rows inherit identity colors without a fixed white fill", function () {
  const file = "sheet/css/01_toolbar.css";
  const main = declarations(file, ".sheet-toolbar-row-main");
  assert.equal(main.get("border-bottom"), "1px solid var(--id-line)");
  assert.equal(main.get("background"), undefined);
  assert.equal(main.get("background-color"), undefined);
  const format = declarations(file, ".sheet-toolbar-row-format");
  assert.equal(format.get("background"), "var(--id-paper)");
  assert.equal(format.get("background-color"), undefined);
});
