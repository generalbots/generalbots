#!/usr/bin/env node
"use strict";

/*
 * #4338 offline regression: the MCP/vibe.mcp command is discoverable from the
 * Ctrl+K command palette even when Vibe is not the focused window, ranks for
 * both "MCP" and "vibe.mcp", and activates the single Vibe MCP panel.
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const h = require("./shared_ui_harness");

const SUITE = path.resolve(__dirname, "..");

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function addId(doc, id) {
  const el = doc.createElement("div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function runPaletteScenario() {
  const doc = h.makeDocument();
  addId(doc, "vibeMcpPanel");
  const sb = h.makeSandbox(doc);
  const ctx = sb.context;
  let opened = [];
  let closed = 0;
  let originalRun = null;
  ctx.gbT = function (key, fallback) {
    return key === "vibe-mcp-servers" ? "🔌 MCP Servers" : (fallback || key);
  };
  ctx.GBPaletteCatalog = {
    canOffer: function (id) { return id === "vibe"; },
    policyRevision: function () { return "rev-1"; },
  };
  const base = { id: "docs.bold", name: "docs.bold", label: "Bold", appId: "docs", appTitle: "Docs" };
  ctx.GBPaletteEditor = {
    collect: function () { return [base]; },
    run: function (row) { originalRun = row; return "original"; },
  };
  ctx.VibeShell = { palettes: { open: function (id) { opened.push(id); } } };
  ctx.GBCommandPalette = { close: function () { closed += 1; } };

  vm.runInContext(read("js/command-palette-rank.js"), ctx, { filename: "command-palette-rank.js" });
  vm.runInContext(read("vibe/vibe-mcp-palette.js"), ctx, { filename: "vibe-mcp-palette.js" });

  const apps = [{ id: "vibe", title: "Vibe", category: "ai" }];
  const rows = ctx.GBPaletteEditor.collect({ focused: "docs", apps: apps, appFilter: "" });
  assert.strictEqual(rows.length, 2, "collect keeps existing rows and adds one MCP row");
  const mcp = rows.find(function (row) { return row && row.id === "vibe.mcp"; });
  assert.ok(mcp, "MCP command row is offered while Vibe is not focused");
  assert.strictEqual(mcp.name, "vibe.mcp");
  assert.strictEqual(mcp.label, "🔌 MCP Servers");
  assert.strictEqual(mcp.appId, "vibe");
  assert.strictEqual(mcp.appTitle, "Vibe");
  assert.strictEqual(mcp.policyRevision, "rev-1");

  const filtered = ctx.GBPaletteEditor.collect({ focused: "docs", apps: apps, appFilter: "docs" });
  assert.ok(!filtered.some(function (row) { return row.id === "vibe.mcp"; }),
    "app filter for another app hides the Vibe MCP command");

  ctx.GBPaletteCatalog.canOffer = function (id) { return id !== "vibe"; };
  const denied = ctx.GBPaletteEditor.collect({ focused: "docs", apps: apps, appFilter: "" });
  assert.ok(!denied.some(function (row) { return row.id === "vibe.mcp"; }),
    "unauthorized Vibe app does not expose the command");
  ctx.GBPaletteCatalog.canOffer = function (id) { return id === "vibe"; };

  const rankedMcp = ctx.GBPaletteRank.rank({
    query: "MCP", apps: apps, catalog: [], localCommands: rows, focused: "docs",
  });
  assert.ok(rankedMcp.length > 0 && rankedMcp[0].id === "vibe.mcp",
    "searching MCP surfaces the MCP command first: " + rankedMcp.map(function (r) { return r.id; }).join(","));
  assert.strictEqual(rankedMcp[0].title, "🔌 MCP Servers");
  assert.strictEqual(rankedMcp[0].appTitle, "Vibe");

  const rankedId = ctx.GBPaletteRank.rank({
    query: "vibe.mcp", apps: apps, catalog: [], localCommands: rows, focused: "docs",
  });
  assert.ok(rankedId.length > 0 && rankedId[0].id === "vibe.mcp" && rankedId[0].exactId === true,
    "qualified vibe.mcp query matches the command id exactly");

  assert.strictEqual(ctx.GBPaletteEditor.run(rankedMcp[0]), true);
  assert.deepStrictEqual(opened, ["vibe-palette-mcp"], "running the MCP row opens the single panel palette");
  assert.strictEqual(closed, 1, "running the MCP row closes the command palette");
  assert.strictEqual(ctx.GBPaletteEditor.run(base), "original", "non-MCP rows still use the original editor run");
  assert.strictEqual(originalRun, base);

  // Re-loading the module must not double-wrap the palette collector.
  vm.runInContext(read("vibe/vibe-mcp-palette.js"), ctx, { filename: "vibe-mcp-palette.js" });
  const twice = ctx.GBPaletteEditor.collect({ focused: "docs", apps: apps, appFilter: "" });
  assert.strictEqual(twice.filter(function (row) { return row.id === "vibe.mcp"; }).length, 1,
    "palette hook is idempotent");
}

function runStaticChecks() {
  const shell = read("partials/vibe.html");
  const partial = read("partials/vibe-mcp-panel.html");
  const palette = read("vibe/vibe-mcp-palette.js");
  const editor = read("vibe/vibe-mcp-editor.js");
  const toolbar = read("vibe/vibe-shell/toolbar/05_build.js");
  const shellPalettes = read("vibe/vibe-shell/20_palettes.js");
  const registry = read("js/command-registry.js");

  assert.strictEqual(shell.split('id="vibeMcpPanel"').length - 1, 1, "Vibe shell mounts one MCP panel");
  assert.strictEqual(partial.split('id="vibeMcpPanel"').length - 1, 1, "standalone partial mounts one MCP panel");
  [shell, partial].forEach(function (html) {
    assert.ok(html.indexOf("/suite/vibe/vibe-mcp-palette.js") !== -1, "palette hook is loaded");
    assert.ok(html.indexOf("/suite/vibe/vibe-mcp-form.js") !== -1, "form module is loaded");
    assert.ok(html.indexOf("/suite/vibe/vibe-mcp-editor.js") !== -1, "editor is loaded");
    assert.ok(html.indexOf("vibeMcpEditor.openAdd()") !== -1, "Add server action is present");
    assert.ok(html.indexOf('id="vibeMcpEditor"') !== -1, "single editor host is present");
  });
  assert.ok(shell.indexOf("/suite/js/vibe-mcp.js") !== -1, "shell loads the MCP controller once");
  assert.ok(editor.indexOf("/api/sources/mcp/") !== -1 && editor.indexOf("?bot_id=") !== -1,
    "editor routes mutations through bot_id-scoped MCP paths");
  assert.ok(editor.indexOf('method: mode === "edit" ? "PUT" : "POST"') !== -1);
  assert.ok(editor.indexOf('method: "DELETE"') !== -1);
  assert.ok(toolbar.indexOf('data-gb-command') !== -1 && toolbar.indexOf('"vibe.mcp"') !== -1,
    "toolbar MCP control keeps its keyboard command id");
  assert.ok(toolbar.indexOf('"vibe-palette-mcp"') !== -1, "toolbar opens the Vibe MCP palette");
  assert.ok(shellPalettes.indexOf('root: "vibeMcpPanel"') !== -1, "palette mounts the reused panel root");
  assert.ok(registry.indexOf('"vibe.mcp"') !== -1 && registry.indexOf("vibe-mcp-servers") !== -1,
    "shared command registry defines vibe.mcp with the MCP label key");
  assert.ok(palette.indexOf('"MCP Servers"') !== -1, "label fallback is localized through vibe-mcp-servers");
  assert.ok(palette.indexOf("vibe-mcp-servers") !== -1);
  assert.ok(palette.indexOf('"vibe.mcp"') !== -1 && palette.indexOf('"vibe-palette-mcp"') !== -1);

  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const newKeys = [
    "vibe-mcp-add", "vibe-mcp-edit", "vibe-mcp-remove", "vibe-mcp-save",
    "vibe-mcp-cancel", "vibe-mcp-add-title", "vibe-mcp-edit-title",
    "vibe-mcp-connection-required", "vibe-mcp-command-required",
    "vibe-mcp-duplicate-name", "vibe-mcp-save-failed", "vibe-mcp-remove-failed",
    "vibe-mcp-saved", "vibe-mcp-removed", "vibe-mcp-readback-failed",
    "vibe-mcp-readback-remove-failed", "vibe-mcp-project-changed", "vibe-mcp-bot-changed",
  ];
  locales.forEach(function (locale) {
    const ftl = fs.readFileSync(
      path.join(SUITE, "..", "..", "..", "botlib", "locales", locale, "vibe-mcp.ftl"), "utf8");
    newKeys.forEach(function (key) {
      assert.ok(ftl.indexOf("\n" + key + " = ") !== -1, locale + " defines " + key);
    });
    const dup = ftl.split("\n").find(function (line) { return line.indexOf("vibe-mcp-duplicate-name = ") === 0; }) || "";
    assert.ok(dup.indexOf("{name}") !== -1, locale + " duplicate-name keeps the {name} placeholder");
  });
}

runPaletteScenario();
runStaticChecks();
console.log("issue 4338 MCP palette/keyboard offline regression: PASS");
