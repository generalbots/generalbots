#!/usr/bin/env node
"use strict";

/*
 * #3749 — phone project layout, live geometry.
 *
 * This file used to render the shipped project markup in headless Firefox
 * through the forbidden browser-automation package and measure the mobile bar,
 * the drawer, the bottom sheet and the More menu. AGENTS.md bans Playwright,
 * Puppeteer and Selenium, so live geometry is UAT-only: run it over CDP
 * (Chrome/Firefox + Python) and keep at most four tabs.
 *
 * The regression is still covered offline, without a browser, by
 * issue_3749_project_mobile_offline.js — it resolves the shipped CSS cascade at
 * 360/390/768/1024px and drives project-mobile.js in the tiny DOM. This runner
 * checks that the offline companion and the shipped hooks it depends on still
 * exist, then reports the skip.
 *
 * Run: node botui/ui/suite/tests/issue_3749_project_mobile_geometry.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const OFFLINE = path.join(__dirname, "issue_3749_project_mobile_offline.js");
const MOBILE_JS = path.join(ROOT, "botui/ui/suite/project/project-mobile.js");
const MOBILE_CSS = path.join(ROOT, "botui/ui/suite/project/project-mobile.css");

let failed = 0;
function check(condition, label, detail) {
    if (condition) return;
    failed += 1;
    console.error("FAIL:", label, detail === undefined ? "" : JSON.stringify(detail));
}

const offline = fs.existsSync(OFFLINE) ? fs.readFileSync(OFFLINE, "utf8") : "";
check(offline.includes("createDocument"), "offline companion drives the shipped module in the tiny DOM");
check(offline.includes("project-mobile.css"), "offline companion resolves the shipped mobile CSS");
check(offline.includes("44"), "offline companion still pins the 44px targets");

const css = fs.existsSync(MOBILE_CSS) ? fs.readFileSync(MOBILE_CSS, "utf8") : "";
const js = fs.existsSync(MOBILE_JS) ? fs.readFileSync(MOBILE_JS, "utf8") : "";
check(/max-width:\s*768px/.test(css), "shipped CSS still owns the phone breakpoint");
check(/min-height:\s*44px/.test(css), "shipped CSS still pins the 44px phone controls");
check(/#project-sidebar-toggle/.test(js) || /project-sidebar-toggle/.test(js),
    "shipped project-mobile.js still wires the picker toggle");
check(/project-more-toggle/.test(js), "shipped project-mobile.js still wires the More menu");

console.log("SKIP issue_3749_project_mobile_geometry: live geometry is UAT-only; " +
    "run over CDP with Chrome/Firefox + Python (no Playwright/Puppeteer/Selenium).");
console.log("  offline regression: node botui/ui/suite/tests/issue_3749_project_mobile_offline.js");
console.log("  shipped hooks present; nothing was rendered or measured here.");
if (failed) process.exitCode = 1;
