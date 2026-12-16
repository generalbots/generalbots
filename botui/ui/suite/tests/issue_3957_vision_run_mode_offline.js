#!/usr/bin/env node
"use strict";

/*
 * #3957 — a completed analysis must stay labelled with the mode that produced
 * it even when the tab changes, and Clear must stop the busy indicator.
 *
 * Guards the shipped vision.js contract without a browser: the request carries
 * its own mode, the completion guard ignores the live tab, the review adopts
 * the record's kind, and Clear removes the progress class.
 *
 * Run: node botui/ui/suite/tests/issue_3957_vision_run_mode_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SOURCE = path.resolve(__dirname, "../vision/vision.js");
const source = fs.readFileSync(SOURCE, "utf8");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

check(/runTab:\s*null/.test(source), "the view tracks the mode that owns the current run");
check(/async function analyzeImage\(file, mode\)/.test(source), "analysis receives its mode explicitly");
check(/var request = \{ token: token, file: file, tab: mode \|\| state\.tab \}/.test(source),
  "the request binds the mode at submit time");
check(/request\.file === state\.file &&\s*state\.reviewId === null/.test(source.replace(/\n\s*/g, " ")),
  "the completion guard no longer compares the live tab");
check(/tabLabel\(request\.tab\)/.test(source), "the result heading names the request mode");
check(/state\.runTab = item\.kind/.test(source), "a reviewed record adopts its own kind for Back");
check(/state\.uploadRunTab = state\.runTab/.test(source), "reviewing keeps the upload run's own mode");
check(/state\.runTab = state\.uploadRunTab \|\| state\.tab/.test(source),
  "Back restores the upload run's mode, not the reviewed record's");
check(/processQueue\(queueToken, mode, startIndex\)/.test(source), "the queue carries one mode across files");
check(/enqueueFiles\(files, mode\)/.test(source), "the batch captures its mode");
check(/clearProgress\.classList\.remove\("active"\)/.test(source), "Clear stops the progress bar");

console.log("issue_3957_vision_run_mode: " + passed + " checks passed");
