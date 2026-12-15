"use strict";

/*
 * GB7+BBSIA video-evidence runner.
 *
 * This runner used to launch Chromium through the forbidden browser-automation
 * package and record one .webm per case. AGENTS.md bans Playwright, Puppeteer
 * and Selenium, so the live capture is UAT-only: drive Chrome or Firefox with
 * Python over the CDP/DevTools endpoint, keep at most four tabs, and record the
 * evidence there. The case registry (10_cases_core, 20_cases_ui) stays
 * loadable so the same cases can be replayed over CDP.
 *
 * No browser, server or network is used here.
 * Run: node botui/ui/suite/tests/webtest_video.js
 */

const { GALLERY_PATH } = require("./00_common");

async function main(TESTS) {
  console.log("SKIP webtest-video: live video evidence is UAT-only; run over CDP " +
    "(Chrome/Firefox + Python, no Playwright/Puppeteer/Selenium).");
  for (const tc of TESTS) {
    console.log(`  ${tc.id} — ${tc.title}`);
  }
  console.log(`${TESTS.length} cases skipped; no .webm recorded and ${GALLERY_PATH} was not rewritten.`);
  return 0;
}

module.exports = main;
