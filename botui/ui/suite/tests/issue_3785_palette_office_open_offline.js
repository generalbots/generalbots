#!/usr/bin/env node
"use strict";

/*
 * #3785 — Office palette "Open document" and "Open spreadsheet" must open the
 * target app with the chosen record, never stage a Chat prompt.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). The fixture mirrors the serialized `/api/apps/catalog` shape: only
 * reviewed navigation rows carry `navigation: true` and a `deep_link` template,
 * while write verbs keep their template private and stay in Chat review.
 *
 * Contract:
 *   - Enter on a navigation row asks for its required key once and calls the
 *     deep-link launcher with that value;
 *   - no Chat send happens and the composer is left untouched;
 *   - cancelling the required value opens nothing and sends nothing;
 *   - a write verb (no navigation intent) still goes to Chat review.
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

// The serialized catalog of this build after #3785. docs.delete deliberately
// declares no navigation intent: a write must never be opened by the palette.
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
          derived: false, navigation: false, deep_link: null,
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

function select(fixture, query) {
  fixture.ctrlK();
  fixture.typeQuery(query);
  check(fixture.items().length === 1, query + " resolves to one row",
    fixture.items().map(function (item) { return item.getAttribute("aria-label"); }));
  enter(fixture);
}

(function main() {
  // Open document: the required `id` reaches the Docs deep link.
  {
    const f = create({ promptValue: "qa-42" });
    select(f, "Open document");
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
    select(f, "Open spreadsheet");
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
    select(f, "Open document");
    check(f.deepLinks.length === 0, "cancelling opens no document", f.deepLinks);
    check(f.chatSends.length === 0, "cancelling issues no Chat send", f.chatSends);
    check(f.chatInput.value === "", "cancelling leaves the composer untouched",
      f.chatInput.value);
  }

  // Control: a write verb has no navigation intent and keeps the Chat review.
  {
    const f = create({ promptValue: "qa-42" });
    select(f, "Delete document");
    check(f.deepLinks.length === 0, "a write verb opens no deep link", f.deepLinks);
    check(f.chatSends.length === 1 && f.chatSends[0] === "docs.delete",
      "a write verb still goes to Chat review", f.chatSends);
    check(f.chatInput.value.indexOf("docs.delete") >= 0,
      "the write prompt is staged in the composer", f.chatInput.value);
  }

  console.log(`issue_3785_palette_office_open_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
