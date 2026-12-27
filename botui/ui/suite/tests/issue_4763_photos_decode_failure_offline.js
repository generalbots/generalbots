#!/usr/bin/env node
"use strict";
/* #4763 — a downloaded but undecodable image shows an honest tile error. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/photos/photos.js"), "utf8");
assert.match(source, /img\.onerror = function \(\) \{/);
assert.match(source, /if \(markTileUnavailable\(tile, path, generation\)\) media\.revokeUrlFor\(path, generation\);/);

const start = source.indexOf("function markTileUnavailable(");
const end = source.indexOf("\n  async function openLightbox", start);
assert.ok(start >= 0 && end > start, "tile error renderer remains isolated");
let currentGeneration = 4;
const context = {
  ownsTile: (_tile, generation) => generation === currentGeneration,
  t: (_key, fallback, params) => fallback.replace("{name}", params.name),
  window: { GBIcons: null },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.markTileUnavailable = markTileUnavailable;", context);

const attrs = {};
const tile = {
  dataset: { loaded: "1" },
  title: "photo.png",
  html: "<img>",
  getAttribute: (name) => name === "title" ? "photo.png" : null,
  setAttribute: (name, value) => { attrs[name] = value; },
  set innerHTML(value) { this.html = value; },
};
assert.strictEqual(context.markTileUnavailable(tile, "photo.png", 4), true);
assert.strictEqual(tile.dataset.loaded, "");
assert.strictEqual(attrs["aria-label"], "photo.png — preview unavailable");
assert.match(tile.html, /photo-tile-placeholder/);
assert.strictEqual(context.markTileUnavailable(tile, "photo.png", 4), false);

currentGeneration = 5;
assert.strictEqual(context.markTileUnavailable(tile, "stale.png", 4), false);
assert.strictEqual(attrs["aria-label"], "photo.png — preview unavailable");

process.stdout.write("Photos decode failure checks passed\n");
