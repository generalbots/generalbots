#!/usr/bin/env node
"use strict";
/* #4787 — malformed image-to-video history rows are ignored safely. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const source = fs.readFileSync(require.resolve("../video/modules/10_image_to_video.js"), "utf8");
assert.match(source, /payload && Array\.isArray\(payload\.items\) \? payload\.items : \[\]/,
  "only an actual items array is consumed from an envelope");
assert.match(source, /!item \|\| typeof item !== "object" \|\| Array\.isArray\(item\)/,
  "null, primitives, and arrays are ignored as records");
assert.match(source, /typeof item\.export_id !== "string" \|\| !item\.export_id\.trim\(\)/,
  "records without an export id cannot enter the rendering model");
assert.match(source, /known\.add\(item\.export_id\)/,
  "duplicates within the same response are also removed");
console.log("issue 4787 Video malformed history rows: PASS");
