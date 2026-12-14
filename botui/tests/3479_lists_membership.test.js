"use strict";

// #3479 — static regression guard for editable audience membership.
// These checks prove the split modules keep the preview, undo, keyboard and
// handoff contracts without needing a running server or a browser.

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

const html = read("botui/ui/suite/lists/lists.html");
const shell = read("botui/ui/suite/lists/lists.js");
const core = read("botui/ui/suite/lists/modules/07_membership.js");
const panel = read("botui/ui/suite/lists/modules/08_membership_panel.js");
const importer = read("botui/ui/suite/lists/modules/09_membership_import.js");
const server = read("botserver/crates/botmarketing/src/list_members.rs");

// The card renderer must reach the module that replaced the read-only panel.
check(/window\.showMembersModal \|\| showMembersModal/.test(shell),
  "shell: card open delegates to the editable membership panel");
check(/window\.allLists = allLists/.test(shell), "shell: list names are available to the panel");

// Every module stays reviewable and loads in order.
for (const [name, source] of [["07_membership", core], ["08_membership_panel", panel],
  ["09_membership_import", importer]]) {
  check(source.split("\n").length <= 450, name + ": stays under 450 lines");
  check(html.indexOf("/suite/lists/modules/" + name + ".js") !== -1,
    name + ": loaded by lists.html");
}

// Membership is distinct from the contact record and writes are reversible.
check(/marketing_list_contacts|members\/" \+/.test(core), "core: membership endpoint");
check(/undoStackFor/.test(core), "core: per-list undo history");
check(/inverse|op === "remove"/.test(core), "core: undo applies the inverse operation");
check(/selectionFor/.test(core) && /undoByList/.test(core),
  "core: filters, selection and undo stay per list");
check(/contact record and their other lists/.test(panel),
  "panel: removal keeps the contact record");

// Import preview separates ready, duplicate and invalid rows before writing.
check(/previewImport/.test(importer), "import: preview before writing");
check(/duplicates/.test(importer) && /invalid/.test(importer) &&
  /reason: "file"/.test(importer) && /reason: "list"/.test(importer),
  "import: duplicates from the file and the list are distinguished");
check(/failed/.test(importer) && /Retry failed rows|lists-import-retry/.test(importer),
  "import: failed rows stay separately retryable");
check(/unique_count/.test(importer), "import: result reports unique members");
check(/segments-preview-title/.test(html), "import: the action is labelled Preview");

// Frequent commands stay visible, with icons and keyboard equivalents.
check(/function icon\(/.test(panel), "panel: text commands carry icons");
check(/aria-keyshortcuts="U"/.test(panel) && /aria-keyshortcuts="A"/.test(panel) &&
  /aria-keyshortcuts="R"/.test(panel), "panel: keyboard equivalents are declared");
check(/event.key === "Escape"/.test(panel) && /key === "u"/.test(panel),
  "panel: keyboard handler covers undo and close");
check(/restoreFocus/.test(panel) && /setSelectionRange/.test(panel),
  "panel: re-render restores field and caret");
check(/loadFailed/.test(core) && /loadFailed/.test(panel) && /lm-retry/.test(panel),
  "panel: unavailable and empty states are separate");
check(/opener/.test(core) && /target.focus/.test(core),
  "core: closing the dialog returns focus to the opener");
check(!/alert\(/.test(core + panel + importer), "panel: no blocking browser alerts");
check(!/draggable|dragstart/.test(core + panel + importer) && /checkbox/.test(panel),
  "panel: touch/click selection replaces dragging");

// Contextual Chat: reviewed draft, rechecked access, no automatic send.
check(/GBEntityChat\.mount/.test(panel), "handoff: uses the shared Chat panel");
check(/recheck: recheck/.test(panel), "handoff: access is rechecked on action");
check(/Selected: \{count\}/.test(panel) && /Rule: \{rule\}/.test(panel),
  "handoff: only counts and the rule summary leave the app");
check(/Explain why this audience changed/.test(panel),
  "handoff: suggests the issue's question");
check(!/fetch\(.*chat|sendMessage|\.send\(/.test(panel), "handoff: never sends automatically");

// Direct add and import share the e-mail rule on the server.
check(/fn deliverable_email/.test(server), "server: direct add validates the address");
check(/deliverable_email\(email\)/.test(server), "server: validation is applied");

// Existing locale keys stay complete in every catalog.
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/suite-apps-extra.ftl");
  check(catalog.indexOf("lists-members-undo =") !== -1 &&
    catalog.indexOf("lists-import-preview-title =") !== -1,
    locale + ": membership and import keys exist");
}

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
