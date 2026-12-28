#!/usr/bin/env node
"use strict";
/* #4763 — unsupported image decoding must not present a false editor-ready state. */
const assert = require("node:assert/strict");
const fs = require("node:fs");

const editor = fs.readFileSync("botui/ui/suite/photos/photos-editor.js", "utf8");
const gallery = fs.readFileSync("botui/ui/suite/photos/photos.js", "utf8");
assert.match(editor, /if \(!st\.img \|\| !st\.img\.naturalWidth \|\| !st\.img\.naturalHeight\)/,
  "Save refuses an undecoded image");
assert.match(editor, /photo-editor-decode-failed/,
  "editor reports the decode limitation honestly");
assert.match(gallery, /img\.onload = function \(\) \{[\s\S]*?naturalWidth && img\.naturalHeight/,
  "gallery validates decoded image dimensions");
console.log("issue 4763 Photos decode state: PASS");
