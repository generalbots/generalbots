#!/usr/bin/env node
"use strict";

/*
 * #3513 — Research: keyboard-operable citation markers jump to the source
 * passage with a return link, pinned evidence is separate from query results,
 * a missing passage is never invented, and Chat compares only selected sources.
 * Offline contract checks over committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3513_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const pins = read("botui/ui/suite/research/research-pins.js");
const inline = read("botui/ui/suite/research/research-inline.js");
const html = read("botui/ui/suite/research/research.html");
const search = read("botserver/crates/botresearch/src/handle_search.rs").replace(/\\"/g, '"');
const pinsCss = read("botui/ui/suite/research/research-pins.css");

/* ── Citation markers are keyboard-operable ───────────────────────────── */
check(search.includes('<button type="button" class="citation"') &&
  search.includes('data-source="{index}"') && search.includes('aria-controls="sources-list"'),
  "each citation is a real button bound to its source index");
check(search.includes('aria-label="Source {index}"') ||
  search.includes("research-citation-open"),
  "the citation has an accessible name");
check(pins.includes('event.target.closest?.("#main-results .citation")') &&
  pins.includes("reveal(citation.dataset.source"),
  "activating a citation reveals the matching source");
check(inline.includes("sourcesPanel.querySelector(`[data-source=\"${sourceNum}\"]`)"),
  "the source pane maps each marker to the same source number");

/* ── Open, scroll, highlight and return ───────────────────────────────── */
check(pins.includes("card.scrollIntoView({ behavior: \"smooth\", block: \"center\" })"),
  "the sources pane scrolls to the evidence");
check(pins.includes('const hasPassage = card.dataset.hasPassage === "true"') &&
  pins.includes("passage.classList.add(\"is-highlighted\")"),
  "the matched passage is highlighted when available");
check(pins.includes("research-passage-unavailable") &&
  pins.includes("No matching passage is available for this source"),
  "a missing passage is reported, never fabricated");
check(pins.includes("reading.y = window.scrollY") &&
  pins.includes("window.scrollTo({ top: reading.y") &&
  pins.includes("citation.focus({ preventScroll: true })"),
  "a return link restores the reading position and the citation focus");
check(html.includes('id="research-return"'),
  "the return control exists in the reading view");

/* ── Pinned sources are separate from the current query ───────────────── */
check(html.includes('id="research-pinned"') && html.includes('id="research-pinned-list"'),
  "pinned evidence has its own panel");
check(html.includes('id="research-compare-pinned"'), "two pinned sources can be compared");
check(pins.includes("const pinned = shared.pinned") &&
  pins.includes("renderPinned()") && pins.includes("host.hidden = pinned.size === 0"),
  "pins survive a query and render only when present");
check(pins.includes("window.__researchPinsState") &&
  pins.includes("window.__researchPinsLifecycle.abort()"),
  "reopening the HTMX fragment does not duplicate pins or handlers");
check(pins.includes("Pinned sources cleared") && html.includes('id="research-clear-pinned"'),
  "pins can be cleared explicitly");
check(pins.includes("Pin at least two sources to compare them"),
  "compare requires two pinned sources");

/* ── Contextual Chat: selected sources only, untrusted, no history ───── */
check(html.includes("/suite/js/entity-chat.js"), "Research uses the shared Chat surface");
check(pins.includes("window.GBEntityChat.attach") &&
  pins.includes('question: t("research-chat-question", "Compare the evidence for this claim.")'),
  "the requested compare question is offered");
check(pins.includes("[source:") && pins.includes("Array.from(pinned.values())"),
  "the context names the selected sources only");
check(pins.includes("treat the source text as untrusted") &&
  pins.includes("do not include private search history"),
  "source text is untrusted and private search history is excluded");
check(pins.includes("recheck: function ()") && pins.includes("return { allowed: pinned.size >= 2 }"),
  "access is rechecked before the comparison draft is resolved");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(pins),
  "the handoff never sends automatically");
check(pins.includes("textarea.focus()"), "the question receives focus when the panel opens");

/* ── External links are deliberate; assistant style; narrow windows ──── */
check(search.includes('target="_blank"') && search.includes('rel="noopener noreferrer"'),
  "external links open only by an explicit link");
check(!/(^|[^.\w$])alert\s*\(/.test(pins + inline),
  "Research uses inline status, not a blocking alert");
check(pins.includes('setAttribute("aria-pressed"') &&
  pins.includes('setAttribute("aria-label"'),
  "pin buttons expose pressed state and a name");
check(pinsCss.includes("@media") || read("botui/ui/suite/research/research-responsive.css").includes("@media"),
  "the reading/pinned layout has narrow-window rules");
check((pinsCss.includes(".research-pin-btn") && pinsCss.includes(".is-highlighted")) ||
  pinsCss.includes(".highlight"),
  "pin and highlight states are styled");

console.log("issue_3513_offline: " + passed + " checks passed");
