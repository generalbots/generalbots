#!/usr/bin/env node
"use strict";

// #4339 regression: the MCP panel must mount inside the window's content
// surface. Mounting beside its full-height .gb-window-content puts it below
// the clipped window body, making the real health/discovery UI invisible.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const suite = path.resolve(__dirname, "..");
const palette = fs.readFileSync(path.join(suite, "vibe/vibe-shell/20_palettes.js"), "utf8");
const css = fs.readFileSync(path.join(suite, "vibe/vibe-shell/90_shell-partials/02_vibe-shell-tb-btn.css"), "utf8");

assert.ok(/body\.querySelector\(["']\.gb-window-content["']\)/.test(palette),
  "palette mount selects the window content surface");
assert.ok(/\(content\s*\|\|\s*body\)\.appendChild\(root\)/.test(palette),
  "palette root is appended inside the content surface");
assert.ok(/\.window-body-glass\.vibe-shell-palette-body[\s\S]*?display:\s*flex/.test(css),
  "palette body lays out the content surface");
assert.ok(/\.gb-window-content[\s\S]*?min-height:\s*0/.test(css) || /\.vibe-shell-palette-body[\s\S]*?min-height:\s*0/.test(css),
  "palette content can shrink within the window and scroll internally");
console.log("issue 4339 MCP palette mount offline regression: PASS");
