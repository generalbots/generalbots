#!/usr/bin/env node
"use strict";

/*
 * #3470 — Settings: find a setting, preview appearance/density in place, make
 * Apply/Revert/pending changes explicit and offer a contextual Chat handoff.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3470_offline.js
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

const find = read("botui/ui/suite/settings/settings-find.js");
const preview = read("botui/ui/suite/settings/settings-preview.js");
const chat = read("botui/ui/suite/settings/context-chat.js");
const sidebar = read("botui/ui/suite/settings/partials/00_sidebar.html");
const appearance = read("botui/ui/suite/settings/partials/03_appearance_storage.html");
const index = read("botui/ui/suite/settings/index.html");
const findCss = read("botui/ui/suite/settings/settings-find-preview.css");
const responsive = read("botui/ui/suite/settings/settings-responsive.css");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

/* ── Find a setting: keyboard jump and highlight ────────────────────────── */
check(sidebar.includes('id="settings-find-input"') && sidebar.includes('role="combobox"'),
  "the sidebar offers a combobox labelled Find a setting");
check(sidebar.includes('role="listbox"') && sidebar.includes('id="settings-find-results"'),
  "results form a real listbox");
check(find.includes('control.closest("label")') && find.includes("control.getAttribute"),
  "the index reads the visible label of each nested control");
check(find.includes('event.key === "ArrowDown"') && find.includes('event.key === "ArrowUp"') &&
  find.includes('event.key === "Enter"'),
  "Arrow keys and Enter drive the result list");
check(find.includes("target.scrollIntoView") && find.includes("target.focus") &&
  find.includes('target.classList.add("settings-find-hit")'),
  "Enter jumps to, focuses and highlights the matching control");
check(find.includes("GBSettingsActivateSection"), "a collapsed section is activated before the jump");
check(find.includes('(event.ctrlKey || event.metaKey) && String(event.key).toLowerCase() === "k"'),
  "Find has a keyboard shortcut");

/* ── Preview, Apply/Revert, pending changes and denied saves ───────────── */
check(appearance.includes('id="settings-preview-card"') && appearance.includes("data-preview-line"),
  "appearance and density render a compact in-place preview");
check(preview.includes("function preview()") && preview.includes("data-density") &&
  preview.includes("data-preview-density"),
  "the preview follows the chosen theme and density");
check(index.includes('id="settings-preview-footer"') && index.includes("settings-preview-footer-copy"),
  "Apply, Revert and Cancel live in the sticky footer");
check(index.includes('id="settings-preview-apply"') && index.includes('id="settings-preview-revert"') &&
  index.includes('id="settings-preview-cancel"'),
  "the footer exposes all three decisions");
check(preview.includes("settings-preview-pending") && preview.includes("No pending changes"),
  "the footer names the pending change count");
check(preview.includes("settings-preview-changed") && preview.includes("settings-preview-key-"),
  "pending changes name the keys that changed");
check(preview.includes("function takeSnapshot()") && preview.includes("snapshot = values") &&
  preview.includes("persist(\"compact\", snapshot.compact)") &&
  preview.includes("persist(\"textsize\", snapshot.textsize)"),
  "Revert restores the density and text size snapshot");
check(preview.includes("window.GBThemeState.preview(choice)") &&
  preview.includes("window.GBThemeState.saved()") &&
  preview.includes("await window.GBThemeState.cancel()"),
  "theme preview and Revert use the resolver's draft and saved preference");
check(preview.includes("if (!hasDirty()) return"), "Apply is a no-op without pending changes");
check(preview.includes('"This browser refused to save the change. Your edit stays on screen') &&
  preview.includes("return;") && preview.indexOf("snapshot = values") > preview.indexOf("settings-preview-denied"),
  "a refused save keeps the edited control and explains the restriction");
const applyBody = preview.split("function apply()")[1].split("function restoreTextSize")[0];
check(applyBody.indexOf("window.GBThemeState.commit()") >= 0 &&
  applyBody.indexOf("window.GBThemeState.commit()") < applyBody.indexOf("settings-preview-saved"),
  "the resolver commits the Appearance choice before reporting Saved");
check(applyBody.indexOf("settings-preview-denied") < applyBody.indexOf("snapshot = values") &&
  applyBody.indexOf("snapshot = values") < applyBody.indexOf("settings-preview-saved"),
  "Saved comes after the write and never inside the failure branch");
check((applyBody.match(/settings-preview-saved/g) || []).length === 1,
  "a successful save is the only path that reports Saved");

/* ── Contextual Chat: section/key only, editable question, no auto-send ── */
check(chat.includes("window.GBEntityChat.mount") || chat.includes("GBEntityChat.handoff") ||
  chat.includes("GBSession"), "the handoff uses the shared #3469/#3369 Chat surface");
check(chat.includes("section: activeSection()") && chat.includes("key: sectionKey()"),
  "only the active section and preference key travel");
check(!chat.includes("localStorage") && !chat.includes("document.cookie") &&
  !/"value"\s*:/.test(chat),
  "stored values and credentials stay out of the context");
check(chat.includes("Explain what this setting affects") && chat.includes("settings-context-explain"),
  "the default question is the requested plain-language one");
check(chat.includes("textarea") && chat.includes("question.value =") && chat.includes("setSelectionRange"),
  "the question is editable and keeps the caret");
check(chat.includes("var previous = input.value") && chat.includes("previous + separator"),
  "an existing Chat draft is preserved");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(chat),
  "the handoff never sends or executes automatically");
check(chat.includes("recheck") && chat.includes("settings-context-denied"),
  "access is rechecked when resolving the reference");
check(chat.includes("settings-context-remove") && chat.includes("remove.addEventListener"),
  "the context chip is removable");
check(chat.includes("returnFocus.focus()"), "closing the panel restores focus");
check(chat.includes('event.key === "Escape"'), "Escape closes the panel");

/* ── Assistant style, inline guidance, keyboard and touch ──────────────── */
check(index.includes("/suite/css/entity-chat.css") && index.includes("context-chat.js"),
  "the shared Assistant panel style is loaded");
check(!/(^|[^.\w$])alert\s*\(/.test(find + preview + chat),
  "settings never uses a blocking alert");
check(preview.includes("settings-preview-denied") && chat.includes("settings-context-denied"),
  "refusals are explained inline");
check(!/draggable|dragstart/.test(find + preview + chat), "no command depends on dragging");
check(chat.includes("button.addEventListener(\"click\"") && chat.includes("button.type = \"button\""),
  "a visible button is the touch alternative to a drag gesture");
check(find.includes("settings-find-hit") && findCss.includes(".settings-find-hit"),
  "the jumped control keeps a visible highlight style");
check(responsive.includes("@media") && findCss.includes("@media"),
  "settings find/preview have narrow-window rules");
check(index.includes("settings-find.js") && index.includes("settings-preview.js"),
  "both interaction modules are loaded by the app entry");

for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/settings-preview-find.ftl");
  for (const key of ["settings-find-label", "settings-preview-pending",
    "settings-preview-denied", "settings-context-explain", "settings-context-title"]) {
    check(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

console.log("issue_3470_offline: " + passed + " checks passed");
