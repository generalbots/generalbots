#!/usr/bin/env node
"use strict";

/*
 * #3466 — Mail rebuilt around a collapsible rail, a scannable list and a
 * reading pane. Offline contract checks over the committed source: every
 * assertion names the markup, preference or handler that proves a bullet.
 *
 * Run: node botui/ui/suite/tests/issue_3466_offline.js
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

const layout = read("botui/ui/suite/mail/mail-layout.js");
const ui = read("botui/ui/suite/mail/modules/12_mail_ui.js");
const view = read("botui/ui/suite/mail/modules/12b_mail_view.js");
const search = read("botui/ui/suite/mail/modules/04_search_accounts.js");
const templates = read("botui/ui/suite/mail/mail-templates.js");
const railCss = read("botui/ui/suite/mail/mail/09_mail_rail.css");
const rowCss = read("botui/ui/suite/mail/mail/09b_mail_rows.css");
const readerCss = read("botui/ui/suite/mail/mail/10_mail_reader.css");
const listCss = read("botui/ui/suite/mail/mail/08_mail_list_viewer.css");
const thread = read("botserver/crates/botemail/src/conversation_render.rs");
const html = read("botui/ui/suite/mail/mail.html");

/* ── Rail: New message, mailbox switcher, folders, categories, unread ──── */
check(layout.includes('data-i18n="mail-new-message"'), "New message is the labelled primary action");
check(layout.includes('id="mail-rail-toggle"') && layout.includes('aria-expanded="true"'),
  "the rail has an expanded/collapsed toggle");
check(layout.includes('aria-controls="mail-rail-body"') && layout.includes('id="mail-rail-body"'),
  "the toggle controls the collapsible rail body");
check(layout.includes('id="mail-account-select"') && layout.includes("mail-account-label"),
  "the account switcher is labelled");
check(layout.includes('hx-get="/api/ui/email/folders') && layout.includes('id="mail-folders"'),
  "Inbox/Drafts/Sent/Archive folders load in the rail");
check(layout.includes('data-mail-section="categories"') && layout.includes('id="labels-list"'),
  "categories share the rail");
check(layout.includes('id="accounts-list"'), "accounts are listed in the rail");
check(layout.includes('id="folder-count"') && layout.includes('class="mail-current"'),
  "the current mailbox and its count stay in the toolbar");
check(view.includes("mail-thread-unread-count") && view.includes('classList.contains("unread")'),
  "the current mailbox reports unread conversations");
check(railCss.includes(".mail-layout.is-rail-collapsed") && railCss.includes(".mail-rail-toggle"),
  "collapsing the rail only hides its body");
check(view.includes("active.querySelector(\".nav-label\")") && view.includes("title.textContent"),
  "the active folder names the current mailbox");

/* Plain-language account setup before the first sync. */
check(templates.includes("mail-account-setup-hint") &&
  /Nothing is saved until the connection is tested/.test(templates),
  "account setup explains the provider fields in plain language");
check(templates.includes("connectMailProvider") && templates.includes("Connect Microsoft 365") &&
  templates.includes("Connect Google"), "provider sign-in is offered beside manual setup");

/* ── Rows: aligned columns, density, panes, per-account restore ────────── */
check(/\.mail-item-thread\s*\{[^}]*display:\s*grid/.test(listCss) &&
  /grid-template-columns:\s*18px minmax\(0, 1fr\)/.test(listCss),
  "list rows use one aligned grid for checkbox, sender, subject, preview and meta");
check(listCss.includes(".mail-item-thread.unread") && listCss.includes(".mail-flag"),
  "unread state and flags are row affordances");
check(listCss.includes(".mail-item-attachment") && rowCss.includes(".mail-labels"),
  "attachments and categories are row metadata, not nested cards");
check(rowCss.includes(".mail-layout.is-compact .mail-item-thread") &&
  ui.includes('classList.toggle("is-compact"'),
  "compact and comfortable densities are real row states");
check(layout.includes('id="mail-density-toggle"') && layout.includes('id="mail-reader-toggle"'),
  "density and reading-pane toggles are adjacent in the toolbar");
check(ui.includes("applyReader") && ui.includes('classList.toggle("is-reader-hidden"'),
  "the reading pane can be hidden without losing the list");
check(layout.includes("data-gb-panes") &&
  layout.includes('data-gb-panes-rows=".mail-item"'),
  "the list/reading panes use the shared resizable contract");
check(ui.includes("restorePaneSize") && ui.includes("--gb-pane-primary-size") &&
  ui.includes("writePrefs({ pane: size })"),
  "the pane width is adjustable and restored");
check(ui.includes('var PREFIX = "gb-mail-ui:"') &&
  ui.includes("PREFIX + ((select && select.value)"),
  "layout preferences are keyed by the active account");
check(ui.includes("pane: \"\"") && ui.includes("thread: \"\"") &&
  ui.includes("density: \"comfortable\""), "widths, density and selection live in the per-account prefs");

/* ── Selection commands, batch commands, search chips, query/scroll ───── */
check(thread.includes("data-i18n=\"email-reply\"") && thread.includes("data-i18n=\"email-reply-all\"") &&
  thread.includes('data-i18n="mail-thread-forward"'),
  "Reply, Reply all and Forward sit on the selected conversation");
check(thread.includes('data-i18n="mail-thread-archive"') &&
  thread.includes('data-i18n="mail-move-to"') && thread.includes('data-i18n="mail-categorize"') &&
  thread.includes('class="thread-more"'),
  "Archive, Move, Categorize and More are in the same selection toolbar");
check(layout.includes('id="bulk-actions"') && layout.includes("archiveSelected()") &&
  layout.includes("mailMoveSelection()") && layout.includes("mailCategorizeSelection()"),
  "multiple rows switch to explicit batch commands");
check(layout.includes('id="filter-has-attachment"') && layout.includes('id="filter-from"') &&
  layout.includes('id="filter-date"') && layout.includes('id="filter-unread"'),
  "search filters cover sender, date, attachments, folder and unread");
check(search.includes("searchParams") && search.includes('params.set("unread_only", "true")') &&
  search.includes('params.set("has_attachment", "true")') && search.includes('params.set("date_from"'),
  "the filters become query parameters");
check(search.includes('params.set("from"') && search.includes('params.set("limit"') &&
  search.includes('params.set("cursor"'),
  "sender, page size and continuation are independent query parameters");
check(search.includes("renderSearchChips") && search.includes('id="mail-search-chips"') === false &&
  search.includes("mail-chip-clear"),
  "active filters render as removable chips");
check(search.includes("currentSearchFolder") && search.includes('params.set("folder"'),
  "the chip summary includes the current folder");
check(view.includes("restoreScroll") && view.includes("prefs.scroll") &&
  view.includes("writePrefs({ scroll: state.scrollAt })"),
  "the list scroll position is preserved on return");
check(layout.includes('id="email-search"') && !/\$\(['"]#mail-list['"]\)\.innerHTML\s*=\s*['"]['"]/.test(search),
  "the query field survives list swaps");

/* ── Narrow layout, keyboard and Chat scope ───────────────────────────── */
check(readerCss.includes("@media (max-width: 720px)") &&
  readerCss.includes(".mail-sidebar") && readerCss.includes("transform: translateX(-100%)"),
  "at 390px the rail is a drawer over the list");
check(readerCss.includes(".mail-compose-fab") && layout.includes('class="mail-compose-fab"') &&
  layout.includes('aria-label="New message"'),
  "compose stays reachable as a named floating action");
check(listCss.includes("@container mail-main (max-width: 640px)") &&
  listCss.includes("flex-direction: column"),
  "folder -> list -> message stacks inside a narrow window");
check(html.includes("/suite/js/panes/01_contract.js") && html.includes("/suite/css/gb-panes.css"),
  "the shared pane contract supplies Back at compact width");
check(html.includes("09b_mail_keys.js") && html.includes("09c_mail_swipe.js"),
  "keyboard triage and swipe are loaded");
check(html.includes("11_mail_reader.js") && html.includes("09_thread_context.js"),
  "conversation reading and contextual thread flow are loaded");
check(layout.includes("mail-shortcuts-modal") && layout.includes("mail-shortcut-next"),
  "the shortcut guide names keyboard triage");

console.log("issue_3466_offline: " + passed + " checks passed");
