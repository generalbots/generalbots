#!/usr/bin/env node
"use strict";

/*
 * #3497 — Browser: navigation, loading and failed embeds stay understandable;
 * Back/Forward/Reload-or-Stop and the address live together; state is per
 * window; an embed restriction ends loading and offers a deliberate external
 * open only. Chat receives the control/error category, never page data.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3497_offline.js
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

const html = read("botui/ui/suite/browser/browser.html");
const core = read("botui/ui/suite/browser/browser-core.js");
const nav = read("botui/ui/suite/browser/browser-nav.js");
const inline = read("botui/ui/suite/browser/browser-inline.js");
const assist = read("botui/ui/suite/browser/browser-assist.js");
const controls = read("botui/ui/suite/browser/browser-controls.js");

/* ── Back, Forward, Reload/Stop and a readable location together ──────── */
check(html.includes('id="btn-back"') && html.includes('id="btn-forward"'),
  "Back and Forward are named controls in the toolbar");
check(html.includes('id="btn-refresh"') && controls.includes("action-refresh") &&
  core.includes("browser-stop"),
  "the same control reloads or stops the current page");
check(html.includes('id="browser-url"') && html.includes("Address bar"),
  "a readable location field sits with the navigation controls");
check(core.includes("button.classList.toggle(\"is-stop\", loading)") &&
  core.includes("browser-stop"),
  "the reload control visibly changes to Stop while loading");
check(core.includes("setPageStatus(page, t(\"browser-stopped\"") ||
  core.includes("Loading stopped"),
  "stopping ends the loading indicator without a false success");

/* ── Navigation state is per window/page ─────────────────────────────── */
check(nav.includes("state.pages[state.activePage]") &&
  nav.includes("page.historyIndex") && nav.includes("page.history.length"),
  "history is stored on each page, not globally");
check(nav.includes("function goBack()") && nav.includes("function goForward()") &&
  nav.includes("navigateTo(page.history[page.historyIndex], true, page)"),
  "Back and Forward navigate the page they belong to");
check(nav.includes("function historyIndex(page)") &&
  nav.includes("page.history = page.history.slice(0, historyIndex(page) + 1)"),
  "a new navigation truncates that page's forward history only, keeping index 0 valid");
check(nav.includes("function navigateTo(url, skipHistory, targetPage)") &&
  nav.includes("targetPage"),
  "navigation can target a specific window");
check(inline.includes("state.pages.push") && inline.includes("history: [], historyIndex: -1"),
  "each window starts with its own history");
check(inline.includes("function onActivated(page)") &&
  inline.includes("core.renderActivePage(page)"),
  "the toolbar follows the active page");

/* ── Blocked/unavailable embeds: no false success, no auto external nav ─ */
check(core.includes("function showEmbedFailure(host, kind, message, url, page)") &&
  core.includes("setPageLoading(page, false)"),
  "an embed restriction ends the loading indicator");
check(core.includes("setPageStatus(page, errorStatus(kind)") &&
  core.includes("kind === \"empty\" ? \"warn\" : \"error\""),
  "an empty/failed embed is an error or warning, never a success");
check(core.includes("Choose an action below. Nothing opens unless you choose it."),
  "the fallback says nothing opens automatically");
check(core.includes("function externalOpenAllowed(url)") &&
  core.includes("return !!url && /^https?:\\/\\//i.test(url)"),
  "external open is limited to http(s) targets");
check(core.includes('addAction(t("browser-open-external", "Open in a new tab")') &&
  core.includes("window.open(targetUrl, \"_blank\", \"noopener,noreferrer\")"),
  "external navigation is a user-initiated button with noopener");
check(core.indexOf("window.open(") > core.indexOf("addAction(t(\"browser-open-external\""),
  "window.open is only inside the click handler");
check(!/window\.location\s*=|location\.assign\(/.test(core + nav),
  "an embed failure never navigates the host page");
check(core.includes('kind !== "empty" && kind !== "unsupported"') &&
  core.includes("browser-retry"),
  "a retry is offered for retryable embed failures");

/* ── Contextual Chat: selected control or error category only ─────────── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/js/entity-chat-app.js"),
  "Browser loads the shared Assistant/Chat surfaces");
check(assist.includes("window.GBAppAssist.mount") && assist.includes("context: api.assistContext()"),
  "the handoff is mounted with the selected context only");
check(inline.includes('setContext(t("browser-control-context", "Control: {control}"') &&
  core.includes('setContext(t("browser-error-context", "Error: {category}"'),
  "the context is a control label or an error category");
check(core.includes("state.contextLabel = label ||") &&
  !core.includes("state.contextLabel = page.url") &&
  inline.includes("return state.contextLabel ||"),
  "page text, addresses, cookies, history and screenshots stay out of the context");
check(inline.includes("recheckAssist: function ()") &&
  inline.includes("That control or error is no longer on screen"),
  "access is rechecked and a vanished reference is explained");
check(!/sendMessage\s*\(|\.send\s*\(/.test(assist),
  "the handoff never sends automatically");

/* ── Assistant style, keyboard and focus ─────────────────────────────── */
check(html.includes('aria-keyshortcuts="Alt+ArrowLeft"') &&
  html.includes('aria-keyshortcuts="Alt+ArrowRight"'),
  "Back and Forward declare keyboard equivalents");
check(html.includes('aria-keyshortcuts="Control+L"'), "the address bar has a keyboard shortcut");
check(core.includes("box.focus({ preventScroll: true })") ||
  core.includes("box.focus("),
  "an embed failure moves focus to its explanation");
check(!/(^|[^.\w$])alert\s*\(/.test(html + core + nav + inline),
  "no blocking browser alert is used");
check(controls.includes("registerHelp") && controls.includes("browser-help-reload"),
  "toolbar controls expose recognizable help text");
check(/@media/.test(html) || html.includes("browser-chrome.css"), "narrow-window chrome is styled");

console.log("issue_3497_offline: " + passed + " checks passed");
