#!/usr/bin/env node
"use strict";

/*
 * #3784 — the palette advertises "@ <command>" but every Office id missed.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). The fixture uses the real catalog response shape: command names are
 * fully qualified ids (docs.open, sheet.pivot.create, mail.list), exactly like
 * /api/apps/catalog.
 *
 * Contract:
 *   - a leading @ is parsed once and never reaches the needle;
 *   - "@docs", "@sheet" and "@mail" return their commands (ids and labels);
 *   - an exact qualified id ranks its own row first, with or without @ and
 *     with the optional space after the marker;
 *   - an unknown qualified id returns no row and an explicit empty reason;
 *   - typing never sends anything: only Enter activates the selected row.
 *
 * Run: node botui/ui/suite/tests/issue_3784_palette_at_commands_offline.js
 */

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

function officeCatalog() {
  return [
    {
      id: "docs", title: "Docs", category: "office",
      commands: [
        { name: "docs.list", label: "List documents",
          summary: "List documents in the workspace.", deep_link: "docs?id={id?}" },
        { name: "docs.open", label: "Open document",
          summary: "Open a document by id in the Docs app.", deep_link: "docs?id={id}" },
        { name: "docs.new", label: "New document",
          summary: "Create a blank document.", deep_link: "docs?new=1" },
      ],
    },
    {
      id: "sheet", title: "Sheet", category: "office",
      commands: [
        { name: "sheet.pivot.create", label: "Create pivot table",
          summary: "Create a pivot table from a range.", deep_link: "sheet?pivot=1" },
        { name: "sheet.chart.create", label: "Create chart",
          summary: "Create a chart from a range.", deep_link: "sheet?chart=1" },
      ],
    },
    {
      id: "slides", title: "Slides", category: "office",
      commands: [
        { name: "slides.presenter.start", label: "Start presenter",
          summary: "Start the presenter view.", deep_link: "slides?present=1" },
      ],
    },
    {
      id: "mail", title: "Mail", category: "office",
      commands: [
        { name: "mail.list", label: "List mail", summary: "List the inbox." },
        { name: "mail.send", label: "Send mail", summary: "Send a message." },
      ],
    },
    {
      id: "project", title: "Project", category: "office",
      commands: [
        { name: "project.tasks.list", label: "List tasks", summary: "List project tasks." },
      ],
    },
    {
      // Decoy: its prose mentions docs.open, but it must never shadow the
      // exact qualified id in assistant mode.
      id: "drive", title: "Drive", category: "files",
      commands: [
        { name: "drive.view", label: "Open file backup",
          summary: "Preview a docs.open export.", deep_link: "drive?f=1" },
      ],
    },
  ];
}

function open() {
  const f = fx.create({ catalog: officeCatalog() });
  f.ctrlK();
  return f;
}

function optionLabels(f) {
  return f.items().map(function (item) { return item.getAttribute("aria-label") || ""; });
}

function resultBody(f) {
  return f.doc.getElementById("gb-palette-body").innerHTML;
}

function enter(f) {
  const input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
}

(async function main() {
  const f = open();
  const rank = f.win.GBPaletteRank;
  check(!!rank && typeof rank.parseQuery === "function", "GBPaletteRank.parseQuery is exported");
  if (!rank) {
    console.log(`issue_3784_palette_at_commands_offline: ${passed} passed, ${failed} failed`);
    process.exit(1);
  }

  const parsed = rank.parseQuery("  @ docs.open  ");
  check(parsed.assistant === true, "a leading @ selects assistant mode");
  check(parsed.text === "docs.open", "the marker and spacing are stripped from the needle",
    parsed.text);
  check(rank.parseQuery("docs.open").assistant === false, "a bare id stays plain search");

  // @docs: only Docs commands, never the Docs app row.
  f.typeQuery("@docs");
  const docsRows = optionLabels(f);
  check(docsRows.length === 3, "@docs returns the three Docs commands", docsRows.length);
  check(docsRows.every(function (label) { return label.indexOf("Docs · docs.") >= 0; }),
    "@docs rows are Docs commands, not the app row", docsRows);
  check(resultBody(f).indexOf('>App<') < 0, "@docs never renders an application row");

  // @sheet / @mail: Office app ids resolve to their own commands.
  f.typeQuery("@sheet");
  check(optionLabels(f).length === 2, "@sheet returns the Sheet commands",
    optionLabels(f).length);
  check(resultBody(f).indexOf("sheet.pivot.create") >= 0, "@sheet names sheet.pivot.create");
  check(resultBody(f).indexOf('>App<') < 0, "@sheet never renders an application row");

  f.typeQuery("@mail");
  const mailRows = optionLabels(f);
  check(mailRows.length === 2, "@mail returns the Mail commands", mailRows.length);
  check(resultBody(f).indexOf("mail.list") >= 0, "@mail names mail.list", resultBody(f));
  check(f.items()[0].getAttribute("aria-label").indexOf("Mail · mail.") >= 0,
    "@mail rows are Mail commands", mailRows[0]);

  // Table-driven: every Office id in the fixture ranks its own row first with
  // both prefix forms and as a bare name.
  const IDS = [
    "docs.list", "docs.open", "docs.new",
    "sheet.pivot.create", "sheet.chart.create",
    "slides.presenter.start",
    "mail.list", "mail.send",
    "project.tasks.list",
  ];
  IDS.forEach(function (id) {
    ["@" + id, "@ " + id, id].forEach(function (query) {
      f.typeQuery(query);
      const labels = optionLabels(f);
      check(labels[0] && labels[0].indexOf(id) >= 0,
        "exact id ranks first: " + JSON.stringify(query), labels[0]);
    });
  });

  // Both prefix forms and the bare qualified id rank the exact id first.
  ["@docs.open", "@ docs.open", "docs.open", "  @DOCS.OPEN  "].forEach(function (query) {
    f.typeQuery(query);
    const labels = optionLabels(f);
    check(labels.length > 0, "query returns a row: " + JSON.stringify(query));
    check(labels[0] && labels[0].indexOf("docs.open") >= 0,
      "the exact qualified id ranks its own row first: " + JSON.stringify(query), labels[0]);
    if (query.indexOf("@") === 0) {
      check(labels.length === 1,
        "assistant mode matches the qualified id, never the prose decoy: " +
          JSON.stringify(query), labels);
    }
  });

  // Typing and navigation never send: only Enter activates.
  const beforeTyping = f.deepLinks.length + f.prompts.length;
  f.typeQuery("@docs.open");
  check(f.deepLinks.length + f.prompts.length === beforeTyping,
    "typing a qualified id never runs or stages the command");
  enter(f);
  // #3663 routes activation through a policy promise; yield once so a real
  // browser (or this harness) runs the disposition microtask before asserting.
  await Promise.resolve();
  check(f.prompts.length === 1, "Enter on a command that needs a value asks for it");
  check(f.deepLinks.length === 1 && f.deepLinks[0].app === "docs",
    "Enter on docs.open opens the Docs deep link", f.deepLinks[0]);
  check(!f.overlay(), "activating a row closes the palette");

  // Unknown qualified id: explicit empty reason, nothing sent.
  if (!f.overlay()) f.ctrlK();
  f.typeQuery("@docs.zzz");
  const unknownBody = resultBody(f);
  check(f.items().length === 0, "@docs.zzz returns no unrelated selection",
    optionLabels(f));
  check(unknownBody.indexOf("No command matches") >= 0,
    "an unknown @ id explains that no command matches", unknownBody);
  check(unknownBody.indexOf("docs.zzz") >= 0, "the empty reason names the unknown id",
    unknownBody);
  check(unknownBody.indexOf("Nothing was sent") >= 0,
    "the empty reason states that nothing was sent", unknownBody);
  const beforeUnknownEnter = f.deepLinks.length + f.prompts.length;
  enter(f);
  check(f.deepLinks.length + f.prompts.length === beforeUnknownEnter,
    "Enter on an unknown id never sends anything");

  f.typeQuery("@zzz-unknown");
  check(f.items().length === 0, "an unknown @ command returns no unrelated selection",
    optionLabels(f));
  check(resultBody(f).indexOf("No command matches") >= 0,
    "an unknown @ command gets the same explicit empty reason", resultBody(f));

  // Empty @ lists available commands (no applications/tours) instead of failing.
  f.typeQuery("@");
  check(f.items().length > 0, "a bare @ lists the available commands");
  check(resultBody(f).indexOf('>Applications<') < 0, "a bare @ never lists applications");
  check(resultBody(f).indexOf("gb-palette-kind\">App<") < 0, "a bare @ has no app-kind rows");

  // The selected app filter still narrows @ commands.
  f.typeQuery("");
  const filter = f.overlay().querySelector("#gb-palette-app-filter");
  filter.value = "mail";
  filter.dispatchEvent(f.event({ type: "change", target: filter }));
  f.typeQuery("@docs.open");
  check(f.items().length === 0, "the app filter still excludes commands from other apps",
    optionLabels(f));
  f.typeQuery("@mail.list");
  check(optionLabels(f).length === 1 && optionLabels(f)[0].indexOf("mail.list") >= 0,
    "@mail.list resolves inside a Mail-only filter", optionLabels(f));

  console.log(`issue_3784_palette_at_commands_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
