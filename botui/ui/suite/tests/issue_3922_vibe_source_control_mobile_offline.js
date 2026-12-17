#!/usr/bin/env node
"use strict";

/*
 * #3922 — Vibe mobile Source Control: the tool-window base rule lays dialogs
 * out as a row, which put the toolbar beside the diff and pushed the commit
 * actions past the right edge on narrow windows. The Git dialog now forces a
 * column and stacks Changes / Diff / Commit at <= 900px.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_3922_vibe_source_control_mobile_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const CSS = path.join(ROOT, "botui/ui/suite/vibe/vibe-dialogs-git.css");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

const css = fs.readFileSync(CSS, "utf8");

check(/\.vibe-dialog\.vibe-dialog-toolwindow\.vibe-git-dialog\s*\{[^}]*flex-direction:\s*column/.test(css),
  "the Git tool window forces a column so the toolbar stays above the review");
check(/\.vibe-git-shell\s*\{[^}]*min-width:\s*0/.test(css),
  "the Git shell can shrink inside the containing window");
check(/@media\s*\(max-width:\s*900px\)/.test(css),
  "the compact layout covers tablet-width windows, not only phones");
check(/@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-dialog\.vibe-git-dialog\s*\{[^}]*min-width:\s*0/.test(css),
  "the compact rule also covers the floating dialog opened from mobile Tools");
check(/@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-shell\s*\{[^}]*flex-direction:\s*column/.test(css),
  "compact widths stack the review and commit panes");
check(/@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-commit-panel\s*\{[^}]*width:\s*100%/.test(css),
  "the commit panel spans the compact pane");
check(/@media\s*\(max-width:\s*900px\)[\s\S]*?\.vibe-git-btnrow\s+\.vibe-btn,[\s\S]*?min-height:\s*44px/.test(css),
  "compact commit actions keep 44px touch targets");

console.log("issue_3922_vibe_source_control_mobile: " + passed + " checks passed");
