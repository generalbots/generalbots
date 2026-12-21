#!/usr/bin/env node
"use strict";

/*
 * #4628 — htmx must not swap a response into a target that was detached by a
 * newer window launch or Slides navigation. This offline regression pins the
 * connected-target guards and the latest-request-wins slides fetch path.
 * Run: node botui/ui/suite/tests/issue_4628_htmx_insert_before_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const chrome = read("js/window-manager/03_window_chrome.js");
const htmxErrors = read("js/base/03_htmx_errors.js");
const slidesLoader = read("slides/slides-htmx-loader.js");
const slidesEvents = read("slides/modules/04_events.js");

assert.match(chrome, /function abortWindowHtmxRequests\(scope\)/);
assert.match(chrome, /htmx\.trigger\(el, "htmx:abort"\)/);
const abortAt = chrome.indexOf("abortWindowHtmxRequests(body);");
const replaceAt = chrome.indexOf("body.innerHTML =");
assert.ok(abortAt >= 0 && replaceAt > abortAt, "window body must abort old htmx requests before replacement");
assert.match(chrome, /htmx:beforeSwap[\s\S]*?isLiveTarget\(detail\.target\)[\s\S]*?detail\.shouldSwap = false/);
assert.match(chrome, /if \(window\.htmx && isLiveTarget\(content\)\) htmx\.process\(content\)/);

assert.match(htmxErrors, /htmx:beforeSwap[\s\S]*?target\.isConnected[\s\S]*?detail\.shouldSwap = false/);
assert.match(slidesLoader, /htmx:beforeSwap[\s\S]*?target\.isConnected[\s\S]*?detail\.shouldSwap = false/);

const navStart = slidesEvents.indexOf("function gbSlidesNavigateThumb(thumb)");
const navEnd = slidesEvents.indexOf("window.gbSlidesNavigateThumb = gbSlidesNavigateThumb");
assert.ok(navStart >= 0 && navEnd > navStart, "slides thumb navigation function must exist");
const navigate = slidesEvents.slice(navStart, navEnd);
assert.match(navigate, /new AbortController\(\)/);
assert.match(navigate, /slidesThumbNav\.controller\.abort\(\)/);
assert.match(navigate, /slidesFetchView\(seq, url, deckId, controller \? controller\.signal : null\)/);
assert.ok(!/htmx\.ajax/.test(navigate), "slides navigation must use fetch with abort, not htmx.ajax");
assert.match(slidesEvents, /error\.name === "AbortError"/);

console.log("issue 4628 htmx stale-target guards: PASS");
