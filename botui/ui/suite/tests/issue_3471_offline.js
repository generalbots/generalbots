#!/usr/bin/env node
"use strict";

/*
 * #3471 — About: compact product summary, expandable components, searchable
 * licences, an allowlisted diagnostics preview and a contextual Chat handoff.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3471_offline.js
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

const html = read("botui/ui/suite/about/about.html");
const inline = read("botui/ui/suite/about/about-inline.js");
const update = read("botui/ui/suite/about/about-update.js");
const licenses = read("botui/ui/suite/about/about-licenses-search.js");
const css = read("botui/ui/suite/about/about-update.css");
const resetCss = read("botui/ui/suite/about/about-inline.css");
const chat = read("botui/ui/suite/settings/context-chat.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

/* ── Compact summary and expandable, searchable records ────────────────── */
check(html.includes('class="about-summary"') && html.includes('id="about-summary-product"'),
  "the product summary is compact and labelled");
check(html.includes('id="about-components-list"') && update.includes('document.createElement("details")'),
  "components render as expandable entries");
check(update.includes("config.compiled_features") && update.includes("config.apps"),
  "the component list is built from the server's own report");
check(html.includes('id="gb-licenses-search"') && licenses.includes("function render(query)"),
  "licences are searchable");
check(licenses.includes("parseLicenses") && licenses.includes("haystack"),
  "licence entries are indexed by title and body");
check(html.includes('id="gb-licenses-empty"') && licenses.includes("show(empty"),
  "an empty licence search is a separate state");
check(licenses.includes("state.trigger = state.trigger || document.activeElement") &&
  licenses.includes('details.open = true') && licenses.includes("target.focus"),
  "closing a licence returns to the component that opened it");

/* ── Copy diagnostics: preview then copy exactly the allowlisted text ──── */
check(html.includes('id="about-diagnostics"') && html.includes('id="about-diagnostics-text"'),
  "Copy diagnostics previews the exact text first");
check(html.includes('id="about-diagnostics-copy"') && update.includes("navigator.clipboard.writeText(payload)"),
  "Copy writes the previewed payload, not a fresh dump");
check(update.includes("function summaryText(config, version)") &&
  update.indexOf("function showDiagnostics()") < update.indexOf("function copyDiagnostics()"),
  "the preview is built before the copy action exists");
check(update.includes('lines = [t("about-summary-product') &&
  update.includes('config.build_date') && update.includes('config.commit') &&
  update.includes('config.edition'),
  "only product, version, build, commit and edition are copied");
check(!/userAgent|navigator\.platform|deviceId|screen\.|language\(\)/.test(update + inline),
  "no device identifier or environment dump is copied");
check(update.includes('"Only the version summary above is copied') &&
  update.includes("no device identifiers or logs"),
  "the preview says exactly what will be copied");

/* ── A failed/missing build keeps help and retry separate ─────────────── */
check(html.includes('id="about-help-link"') && html.includes("docs.generalbots.org"),
  "Help & documentation stays available even when the build lookup fails");
check(html.includes('id="about-summary-retry"') && update.includes('show(retry, !!message)'),
  "the build failure offers Retry beside the summary");
check(update.includes("versionError") && update.includes("about-build-version-missing"),
  "a missing version keeps the summary honest and offers Retry");
check(update.includes("buildFailed(t(\"about-build-unavailable\"") &&
  update.includes("Help & documentation below"),
  "a failed build lookup is explained without hiding Help");
check(update.includes('function buildFailed(message)') && update.includes('node.hidden = !message'),
  "offline help and the build error are separate states");

/* ── Contextual Chat: section/component type only, editable and private ── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/settings/context-chat.js"),
  "About loads the shared Assistant/Chat context surface");
check(update.includes("window.GBContextChat.open") &&
  update.includes('section: t("about-components-title", "Components")') &&
  update.includes("key: item.name"),
  "Chat receives only the section and component type");
check(update.includes('question: t("about-component-question", "What does this component do?")'),
  "the requested question is pre-filled");
check(chat.includes("textarea") && chat.includes("question.value =") &&
  chat.includes("setSelectionRange"), "the question stays editable");
check(chat.includes("var previous = input.value") && chat.includes("previous + separator"),
  "an existing draft is preserved");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(chat),
  "the handoff never sends or executes automatically");
check(chat.includes("recheck") && chat.includes("settings-context-denied"),
  "access is rechecked when the reference is resolved");
check(chat.includes("settings-context-remove") && chat.includes("remove.addEventListener"),
  "the context chip is removable");
check(chat.includes("returnFocus.focus()") && chat.includes('event.key === "Escape"'),
  "closing the panel restores focus and Escape works");

/* ── Assistant style, inline guidance, responsive and i18n ────────────── */
check(html.includes("/suite/css/entity-chat.css"), "the shared Assistant panel style is loaded");
check(!/(^|[^.\w$])alert\s*\(/.test(update + inline + licenses),
  "About uses inline status, not blocking alerts");
check(update.includes("about-update-status") && update.includes("about-build-status"),
  "update and build failures have their own inline status regions");
check(/@media \(max-width: 640px\)/.test(css) && resetCss.includes("max-width: 900px"),
  "About has narrow-window and desktop rules");
check(update.includes("type = \"button\"") && update.includes("addEventListener(\"click\""),
  "component actions are real buttons, usable by touch");
check(!/draggable|dragstart/.test(update + licenses), "no command depends on dragging");

for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/about-summary.ftl");
  for (const key of ["about-summary-title", "about-components-title", "about-copy-diagnostics",
    "about-component-ask", "about-version-unavailable-short"]) {
    check(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

console.log("issue_3471_offline: " + passed + " checks passed");
