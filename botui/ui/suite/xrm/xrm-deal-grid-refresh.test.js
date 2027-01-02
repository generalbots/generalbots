"use strict";

/* Offline regression: shared deal edits refresh both XRM grid views. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const source = fs.readFileSync(path.join(__dirname, "xrm-records.js"), "utf8");
const refresh = source.match(/function refreshEntity\(entity\) \{([\s\S]*?)\n    \}/);

assert.ok(refresh, "refreshEntity is present");
assert.match(refresh[1], /entity === 'lead' \|\| entity === 'deal' \|\| entity === 'opportunity'/,
  "all deal-backed form entities use the shared refresh path");
assert.match(refresh[1], /window\.reloadXrmGrid\('deals'\)/,
  "deal edits reload the Deals grid");
assert.match(refresh[1], /window\.reloadXrmGrid\('opportunities'\)/,
  "deal edits reload the Opportunities grid");
assert.match(refresh[1], /xrm:stage-changed/,
  "deal edits continue to refresh the pipeline and summary figures");

console.log("XRM shared deal grid refresh regression passed");
