#!/usr/bin/env node
"use strict";

/*
 * #3785 — Office palette "Open document" and "Open spreadsheet" must open the
 * target app with the chosen record, never stage a Chat prompt.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). The fixture mirrors the serialized `/api/apps/catalog` shape: only
 * reviewed navigation rows carry `navigation: true` and are opened; a write
 * verb may declare a destination template but `navigation: false` keeps it in
 * Chat review.
 *
 * Contract:
 *   - Enter on a navigation row asks for its required key once and calls the
 *     deep-link launcher with that value;
 *   - no Chat send happens and the composer (empty or holding a draft) is left
 *     untouched;
 *   - cancelling or leaving the required value blank opens nothing and sends
 *     nothing;
 *   - a write verb (no navigation intent) still goes to Chat review, even when
 *     it declares a destination template;
 *   - a template naming a different app is a no-op, never a Chat draft.
 *
 * Run: node botui/ui/suite/tests/issue_3785_palette_office_open_offline.js
 */

const h = require("./webtest-office-search/00_harness");
const fx = require("./webtest-office-search/02_sandbox");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

// The serialized catalog of this build after #3785. docs.delete keeps its
// destination template but declares navigation false: a write verb must never
// be opened by the palette. docs.misdirected names another app on purpose: a
// template that does not match the row's app is not trusted.
function officeCatalog() {
  return [
    {
      id: "docs", title: "Docs", category: "office",
      commands: [
        {
          name: "docs.open", label: "Open document",
          summary: "Open a document by id in the Docs app.",
          derived: false, navigation: true,
          deep_link: "app://docs?id={id}",
        },
        {
          name: "docs.delete", label: "Delete document",
          summary: "Delete a document. Confirm first.",
          derived: false, navigation: false,
          deep_link: "app://docs?file={file_id}",
        },
        {
          name: "docs.misdirected", label: "Misdirected open",
          summary: "A navigation template that names another app.",
          derived: false, navigation: true,
          deep_link: "app://sheet?id={id}",
        },
      ],
    },
    {
      id: "sheet", title: "Sheet", category: "office",
      commands: [
        {
          name: "sheet.open", label: "Open spreadsheet",
          summary: "Open a spreadsheet and read cells.",
          derived: false, navigation: true,
          deep_link: "app://sheet?file_id={file_id}&cell={cell?}",
        },
      ],
    },
  ];
}

function create(opts) {
  const fixture = fx.create({ catalog: officeCatalog(), promptValue: opts.promptValue });
  const sends = [];
  const realSend = fixture.win.GBPaletteChat.send;
  fixture.win.GBPaletteChat.send = function (command, tr) {
    sends.push(command && command.name);
    return realSend(command, tr);
  };
  fixture.chatSends = sends;
  return fixture;
}

function enter(fixture) {
  const input = fixture.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(fixture.event({ type: "keydown", key: "Enter", target: input }));
}

// The shipped palette asks the catalog for the row's disposition before it
// activates it, so activation lands in a microtask even in this sandbox. One
// macrotask drains every pending microtask chain.
function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

async function select(fixture, query) {
  fixture.ctrlK();
  fixture.typeQuery(query);
  check(fixture.items().length === 1, query + " resolves to one row",
    fixture.items().map(function (item) { return item.getAttribute("aria-label"); }));
  enter(fixture);
  await flush();
}

(async function main() {
  // Open document: the required `id` reaches the Docs deep link.
  {
    const f = create({ promptValue: "qa-42" });
    await select(f, "Open document");
    check(f.chatSends.length === 0, "Open document issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "Open document leaves the composer untouched",
      f.chatInput.value);
    check(f.prompts.length === 1, "Open document asks for the required value once");
    check(f.prompts[0].indexOf("id") >= 0, "the prompt names the deep-link key", f.prompts[0]);
    check(f.deepLinks.length === 1, "Open document calls the deep-link launcher",
      f.deepLinks);
    check(f.deepLinks[0].app === "docs", "Open document targets Docs", f.deepLinks[0]);
    check(f.deepLinks[0].params.id === "qa-42",
      "the chosen document id reaches the deep link", f.deepLinks[0].params);
    check(!f.overlay(), "activating the row closes the palette");
  }

  // Open spreadsheet: `file_id` is required, the optional cell is omitted.
  {
    const f = create({ promptValue: "qa-42.xlsx" });
    await select(f, "Open spreadsheet");
    check(f.chatSends.length === 0, "Open spreadsheet issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "Open spreadsheet leaves the composer untouched",
      f.chatInput.value);
    check(f.prompts.length === 1, "Open spreadsheet asks for the required value once");
    check(f.deepLinks.length === 1, "Open spreadsheet calls the deep-link launcher",
      f.deepLinks);
    check(f.deepLinks[0].app === "sheet", "Open spreadsheet targets Sheet", f.deepLinks[0]);
    check(f.deepLinks[0].params.file_id === "qa-42.xlsx",
      "the chosen spreadsheet file reaches the deep link", f.deepLinks[0].params);
    check(!Object.prototype.hasOwnProperty.call(f.deepLinks[0].params, "cell"),
      "an absent optional cell is not sent", f.deepLinks[0].params);
  }

  // Cancelling the required value opens nothing and drafts nothing.
  {
    const f = create({ promptValue: null });
    await select(f, "Open document");
    check(f.deepLinks.length === 0, "cancelling opens no document", f.deepLinks);
    check(f.chatSends.length === 0, "cancelling issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "cancelling leaves the composer untouched",
      f.chatInput.value);
  }

  // A blank required value is a cancel: nothing opens, nothing is drafted.
  {
    const f = create({ promptValue: "   " });
    await select(f, "Open document");
    check(f.deepLinks.length === 0, "a blank required value opens no document", f.deepLinks);
    check(f.chatSends.length === 0, "a blank required value issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "a blank required value leaves the composer untouched",
      f.chatInput.value);
  }

  // An existing unsent draft is never replaced by a navigation row.
  for (const label of ["Open document", "Open spreadsheet"]) {
    const f = create({ promptValue: "qa-42" });
    f.chatInput.value = "unsent draft";
    await select(f, label);
    check(f.chatSends.length === 0, label + " issues no Chat send over a draft", f.chatSends);
    check(f.chatInput.value === "unsent draft",
      label + " keeps the existing Chat draft", f.chatInput.value);
    check(f.deepLinks.length === 1, label + " still opens the target app", f.deepLinks);
  }

  // A template that names another app is not trusted: no window, no draft.
  {
    const f = create({ promptValue: "qa-42" });
    await select(f, "Misdirected open");
    check(f.deepLinks.length === 0, "a mismatched target app opens nothing", f.deepLinks);
    check(f.chatSends.length === 0, "a mismatched target app issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "a mismatched target app leaves the composer untouched",
      f.chatInput.value);
  }

  // Control: a write verb has no navigation intent and keeps the Chat review.
  {
    const f = create({ promptValue: "qa-42" });
    await select(f, "Delete document");
    check(f.deepLinks.length === 0, "a write verb opens no deep link", f.deepLinks);
    check(f.chatSends.length === 1 && f.chatSends[0] === "docs.delete",
      "a write verb still goes to Chat review", f.chatSends);
    check(f.chatInput.value.indexOf("docs.delete") >= 0,
      "the write prompt is staged in the composer", f.chatInput.value);
  }

  console.log(`issue_3785_palette_office_open_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
