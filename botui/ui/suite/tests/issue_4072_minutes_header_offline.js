#!/usr/bin/env node
"use strict";

/*
 * #4072 — Refresh and the meeting actions stay inside the Minutes app.
 *
 * The app pane can be a 550px window on a wide desktop or a 390px phone. The
 * header used to be one fixed flex row, so Refresh and the meeting actions sat
 * outside the pane (550/390 headers required 639px). This regression pins the
 * offline half of the fix:
 *
 *   - the six header tasks keep their handlers, order and primary action, and
 *     are localised (English and pt-BR included; Refresh reuses the shared
 *     action-refresh key);
 *   - the app root is a size query container, so the form factor follows the
 *     app width and never the viewport;
 *   - header, action box and button labels wrap; a long heading cannot push
 *     the actions out; the actions take their own row below 800px and every
 *     button keeps a 44px touch target;
 *   - the content keeps its own scroll and a minimum height, so the meeting
 *     stays reachable when the controls wrap;
 *   - synthetic label widths fit 550px and 390px without horizontal scroll.
 *
 * Real focus, touch and screen-reader behaviour stays in the browser UAT.
 * Run: node botui/ui/suite/tests/issue_4072_minutes_header_offline.js
 */

const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const HEADER_KEYS = [
  "minutes-action-schedule",
  "minutes-action-new",
  "minutes-action-attendance",
  "minutes-action-create-document",
  "minutes-action-signature",
  "action-refresh",
];
const HANDLERS = [
  "openMinModal('min-meeting-modal')",
  "openMinModal('min-action-modal')",
  "openMinModal('min-attendance-modal')",
  "openMinModal('min-doc-modal')",
  "openMinModal('min-sign-modal')",
  "/suite/minutes/fragments/upcoming",
];

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return true;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? ": " + detail : ""));
  return false;
}

function read(relative) {
  return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function catalog(locale) {
  const dir = path.join(ROOT, "botlib", "locales", locale);
  return fs
    .readdirSync(dir)
    .filter(function (name) { return name.endsWith(".ftl"); })
    .map(function (name) { return fs.readFileSync(path.join(dir, name), "utf8"); })
    .join("\n");
}

function valueOf(source, key) {
  const match = source.match(new RegExp("^" + key + "\\s*=\\s*(.*)$", "m"));
  return match ? match[1].trim() : "";
}

function countOf(source, key) {
  const matches = source.match(new RegExp("^" + key + "\\s*=", "gm"));
  return matches ? matches.length : 0;
}

function block(selector) {
  const pattern = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\{";
  const match = new RegExp(pattern).exec(css);
  if (!match) return "";
  const start = match.index;
  const end = css.indexOf("}", start);
  return end === -1 ? "" : css.slice(start, end + 1);
}

const html = read("minutes/minutes.html");
const css = read("minutes/minutes.css");
const header = html.slice(html.indexOf('<header class="min-header">'), html.indexOf("</header>") + 9);
const buttons = header.match(/<button\b[^>]*>/g) || [];

// ---------------------------------------------------------------- handlers

check(header.length > 0, "minutes.html keeps the .min-header element");
check(buttons.length === 6, "the header keeps exactly six tasks", String(buttons.length));
HANDLERS.forEach(function (marker, index) {
  check(buttons[index] && buttons[index].indexOf(marker) !== -1,
    "header task " + (index + 1) + " keeps " + marker);
});
check(/hx-target="#min-content"/.test(header) && /hx-swap="innerHTML"/.test(header),
  "Refresh keeps its target and swap");
check(/class="[^"]*min-btn-primary/.test(buttons[0] || ""),
  "the most frequent action stays the visible primary");
check(/data-i18n="minutes-title"/.test(header), "the heading stays localised");
check(!/style="[^"]*(inline-size|width)/.test(header), "the header carries no fixed pixel width");

// ------------------------------------------------------------------ labels

buttons.forEach(function (tag, index) {
  check(/type="button"/.test(tag), "header task " + (index + 1) + " cannot submit a form");
  const key = (tag.match(/data-i18n="([a-z0-9-]+)"/) || [])[1];
  check(Boolean(key), "header task " + (index + 1) + " carries data-i18n");
  check(HEADER_KEYS.indexOf(key) !== -1, "header task " + (index + 1) + " uses a header key", key);
  check(!/>(?:Agendar|Nova Ação|Presença|Ata|Atualizar)</.test(tag),
    "header task " + (index + 1) + " no longer ships a hardcoded PT label");
});

// ---------------------------------------------------------------- catalogs

LOCALES.forEach(function (locale) {
  const source = catalog(locale);
  HEADER_KEYS.forEach(function (key) {
    check(countOf(source, key) === 1, locale + " defines " + key + " exactly once");
    check(valueOf(source, key).length > 0, locale + " translates " + key);
  });
});
HEADER_KEYS.forEach(function (key) {
  check(valueOf(catalog("en"), key) !== key, "en translates " + key + " instead of echoing it");
});
check(valueOf(catalog("pt-BR"), "minutes-action-schedule") === "Agendar reunião",
  "pt-BR keeps the tracked Agendar reunião label");
check(valueOf(catalog("pt-BR"), "minutes-action-attendance") === "Registrar presença",
  "pt-BR keeps a long attendance label for the wrap");
check(valueOf(catalog("fr"), "minutes-action-attendance") === "Enregistrer les présences",
  "fr keeps the longest shipped header label");

// --------------------------------------------------------------------- css

const root = block(".min-container");
check(/min-inline-size:\s*0/.test(root), ".min-container can shrink below its content");
check(/(container-type:\s*inline-size|container:\s*min-app\s*\/\s*inline-size)/.test(root),
  ".min-container is a size query container named min-app");

const headerRule = block(".min-header");
check(/display:\s*flex/.test(headerRule), ".min-header is a flex row");
check(/flex-wrap:\s*wrap/.test(headerRule), ".min-header wraps instead of overflowing");
check(/min-inline-size:\s*0/.test(headerRule), ".min-header may shrink");
check(/gap:\s*var\(--id-space-/.test(headerRule), "the header spaces with the design tokens");

const titleRule = block(".min-header h1");
check(/min-inline-size:\s*0/.test(titleRule) && /overflow-wrap:\s*anywhere/.test(titleRule),
  "a long heading cannot push the actions out");

const actionsRule = block(".min-header-actions");
check(/flex-wrap:\s*wrap/.test(actionsRule), ".min-header-actions wraps the six buttons");
check(/min-inline-size:\s*0/.test(actionsRule) && /max-inline-size:\s*100%/.test(actionsRule),
  ".min-header-actions stays inside the header");

const buttonRule = block(".min-header-actions .min-btn");
check(/min-block-size:\s*44px/.test(buttonRule), "header buttons keep a 44px touch target");
check(/min-inline-size:\s*44px/.test(buttonRule), "header buttons keep a 44px minimum width");
check(/white-space:\s*normal/.test(buttonRule) && /overflow-wrap:\s*anywhere/.test(buttonRule),
  "a translated header button may wrap its own label");
check(/max-inline-size:\s*100%/.test(buttonRule), "a header button never exceeds the pane");
check(!/white-space:\s*nowrap/.test(css), "no header label is forced onto one line");
check(/box-shadow:\s*var\(--id-focus\)/.test(block(".min-header-actions .min-btn:focus-visible")),
  "header buttons show the design-system focus ring");

const narrow = (css.match(/@container\s+min-app\s*\(max-width:\s*(\d+)px\)\s*\{([\s\S]*?)\n\}/) || []);
check(narrow.length > 0, "a min-app container query owns the narrow header");
if (narrow.length > 0) {
  const limit = Number(narrow[1]);
  const body = narrow[2];
  check(limit >= 550 && limit <= 880, "the narrow query covers a 550px app window", String(limit));
  check(/\.min-header-actions\s*\{[^}]*flex-basis:\s*100%/.test(body),
    "the narrow header gives the six actions their own row");
  check(/\.min-header\s*\{[^}]*padding-inline:/.test(body), "the narrow header tightens its padding");
}

const contentRule = block(".min-content");
check(/overflow(-y)?:\s*auto/.test(contentRule), "the meeting content keeps its own scroll");
check(/min-block-size:/.test(contentRule), "the content keeps a height when the header wraps");

// ------------------------------------------------- synthetic label widths
// The browser measures the real glyphs; this only proves the layout contract
// with a conservative 12px font estimate (7px per Latin character, 12px per
// CJK glyph) and the shipped padding (8px x 2 + 1px border x 2).
const LATIN = 7;
const CJK = 12;
const CHROME = 34;
const GAP = 8;
const PHONE = 390 - 32;
const WINDOW = 550 - 32;
const DESKTOP = 1220 - 48;

function glyphs(text) {
  return Array.from(text).reduce(function (sum, char) {
    return sum + (/[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/.test(char) ? CJK : LATIN);
  }, 0);
}

function wrap(rows, available) {
  let used = 0;
  let lines = 1;
  rows.forEach(function (width, index) {
    if (index === 0) {
      used = width;
      return;
    }
    if (used + GAP + width > available) {
      lines += 1;
      used = width;
      return;
    }
    used += GAP + width;
  });
  return lines;
}

function labelsFor(locale) {
  return HEADER_KEYS.map(function (key) {
    const value = valueOf(catalog(locale), key);
    return { value: value, width: glyphs(value) + CHROME };
  });
}

let widest = { width: 0, value: "" };

LOCALES.forEach(function (locale) {
  const labels = labelsFor(locale);
  labels.forEach(function (label) {
    String(label.value).split(/\s+/).forEach(function (word) {
      const width = glyphs(word) + CHROME;
      if (width > widest.width) widest = { width: width, value: word };
      check(width <= PHONE, locale + " / " + word + " fits a 390px phone", width + "px");
    });
  });
  if (locale === "en" || locale === "pt-BR") {
    const widths = labels.map(function (label) { return label.width; });
    check(wrap(widths, PHONE) <= 3, locale + " six tasks fit a 390px phone in at most three rows");
    check(wrap(widths, WINDOW) <= 2, locale + " six tasks fit a 550px window in at most two rows");
    check(widths.reduce(function (sum, width) { return sum + width + GAP; }, 0) <= DESKTOP,
      locale + " six tasks stay on one row at 1220px");
  }
});
check(widest.width > 0, "the widest translated header label was measured");

// ------------------------------------------------------------- file sizes

[
  "minutes/minutes.html",
  "minutes/minutes.css",
  "minutes/minutes.js",
  "minutes/minutes-inline.js",
  "tests/issue_4072_minutes_header_offline.js",
].forEach(function (file) {
  const lines = read(file).split(/\r?\n/).length;
  check(lines < 450, file + " stays under 450 lines", String(lines));
});

if (failed) {
  console.error("FAILED " + failed + " of " + (passed + failed));
  process.exit(1);
}
console.log("PASSED " + passed + " / " + passed + " (widest word: " + widest.value + " " + widest.width + "px)");
