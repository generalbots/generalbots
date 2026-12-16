#!/usr/bin/env node
"use strict";

/*
 * #3787 — searching a Docs/Mail toolbar label must suggest that toolbar
 * command, never an unrelated Sheet catalogue verb.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). The fixture mirrors the issue: the server catalogue contains Docs
 * verbs and Sheet decoys whose prose mentions "bold", "insert table", "attach
 * file" or "undo"; the focused editor window carries the real decorated
 * controls (data-gb-command + aria-label), exactly as js/command-registry.js
 * leaves them.
 *
 * The six queries are the issue's reproduction table verbatim:
 *   Docs: Undo, Bold, Insert table, Version history
 *   Mail: Attach file, Insert signature
 *
 * Run: node botui/ui/suite/tests/issue_3787_palette_editor_labels_offline.js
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
        { name: "docs.track_changes.accept_reject", label: "Accept or reject change",
          summary: "Accept or reject one tracked change (undo: one batch entry)." },
        { name: "docs.track_changes.list", label: "List tracked changes",
          summary: "List tracked changes for this document." },
      ],
    },
    {
      id: "sheet", title: "Sheet", category: "office",
      commands: [
        { name: "sheet.format.apply", label: "Format cells",
          summary: "Apply number format, bold, colour or alignment to a range." },
        { name: "sheet.pivot.create", label: "Create pivot table",
          summary: "Create a pivot table; insert table rows into the source range." },
        { name: "sheet.import", label: "Import spreadsheet",
          summary: "Import a file from Drive; attach file path in the request." },
      ],
    },
    {
      id: "mail", title: "Mail", category: "office",
      commands: [
        { name: "mail.list", label: "List mail", summary: "List the inbox." },
        { name: "mail.send", label: "Send mail", summary: "Send a message." },
      ],
    },
  ];
}

/*
 * Every decorated control of the shipped Docs toolbar and Mail compose toolbar
 * (23 + 10 = 33), with the accessible label each one carries in the English
 * catalogue. This is the issue's inventory: each search must name its own
 * control, never an unrelated Sheet verb.
 */
const DOCS_CONTROLS = [
  { id: "docs.toggle-sidebar", label: "Toggle sidebar" },
  { id: "docs.undo", label: "Undo", shortcut: "Control+Z" },
  { id: "docs.redo", label: "Redo", shortcut: "Control+Y Control+Shift+Z" },
  { id: "docs.page-break", label: "Insert Page Break", shortcut: "Control+Enter" },
  { id: "docs.activity", label: "Activity log" },
  { id: "docs.versions", label: "Version history" },
  { id: "docs.bold", label: "Bold", shortcut: "Control+B" },
  { id: "docs.italic", label: "Italic", shortcut: "Control+I" },
  { id: "docs.underline", label: "Underline", shortcut: "Control+U" },
  { id: "docs.strikethrough", label: "Strikethrough", disabled: true },
  { id: "docs.font-colour", label: "Font colour" },
  { id: "docs.highlight", label: "Highlight colour" },
  { id: "docs.align-left", label: "Align left" },
  { id: "docs.align-center", label: "Align centre" },
  { id: "docs.align-right", label: "Align right" },
  { id: "docs.align-justify", label: "Justify" },
  { id: "docs.bulleted-list", label: "Bulleted list" },
  { id: "docs.numbered-list", label: "Numbered list" },
  { id: "docs.insert-table", label: "Insert table" },
  { id: "docs.insert-image", label: "Insert image" },
  { id: "docs.insert-link", label: "Insert link" },
  { id: "docs.ai-assistant", label: "AI assistant" },
  { id: "docs.comments", label: "Comments" },
];

const MAIL_CONTROLS = [
  { id: "mail.bold", label: "Bold", shortcut: "Control+B" },
  { id: "mail.italic", label: "Italic", shortcut: "Control+I" },
  { id: "mail.underline", label: "Underline", shortcut: "Control+U" },
  { id: "mail.bulleted-list", label: "Bullet list" },
  { id: "mail.numbered-list", label: "Numbered list" },
  { id: "mail.attach", label: "Attach file" },
  { id: "mail.insert-link", label: "Insert link" },
  { id: "mail.insert-image", label: "Insert image" },
  { id: "mail.insert-template", label: "Insert template" },
  { id: "mail.insert-signature", label: "Insert signature" },
];

/* pt-BR Mail labels from botlib/locales/pt-BR/email.ftl. Docs keys are still
 * English in that catalogue, so only Mail exercises a translated toolbar. */
const MAIL_CONTROLS_PT = [
  { id: "mail.bold", label: "Negrito", shortcut: "Control+B" },
  { id: "mail.italic", label: "Itálico", shortcut: "Control+I" },
  { id: "mail.underline", label: "Sublinhado", shortcut: "Control+U" },
  { id: "mail.bulleted-list", label: "Lista com marcadores" },
  { id: "mail.numbered-list", label: "Lista numerada" },
  { id: "mail.attach", label: "Anexar arquivo" },
  { id: "mail.insert-link", label: "Inserir link" },
  { id: "mail.insert-image", label: "Inserir imagem" },
  { id: "mail.insert-template", label: "Inserir modelo" },
  { id: "mail.insert-signature", label: "Inserir assinatura" },
];

function addWindow(f, appId, controls, clicks) {
  const root = f.doc.createElement("div");
  root.id = "window-" + appId;
  root.setAttribute("data-gb-window-app", appId);
  f.doc.body.appendChild(root);
  controls.forEach(function (control) {
    const button = f.doc.createElement("button");
    button.setAttribute("data-gb-command", control.id);
    button.setAttribute("aria-label", control.label);
    if (control.shortcut) button.setAttribute("aria-keyshortcuts", control.shortcut);
    if (control.disabled) button.setAttribute("aria-disabled", "true");
    button.addEventListener("click", function () { clicks.push(control.id); });
    root.appendChild(button);
  });
  return root;
}

function createOffice(withToolbar) {
  const f = fx.create({ catalog: officeCatalog() });
  const clicks = [];
  f.toolbarClicks = clicks;
  if (withToolbar) {
    f.docsRoot = addWindow(f, "docs", DOCS_CONTROLS, clicks);
    addWindow(f, "mail", MAIL_CONTROLS, clicks);
  }
  return f;
}

function createLocaleOffice(mailControls) {
  const f = fx.create({ catalog: officeCatalog() });
  const clicks = [];
  f.toolbarClicks = clicks;
  addWindow(f, "mail", mailControls, clicks);
  return f;
}

function firstLocalId(f) {
  const item = f.items()[0];
  if (!item) return "";
  const node = item.querySelector("[data-command]");
  return node ? node.getAttribute("data-command") : "";
}

function firstHtml(f) {
  const item = f.items()[0];
  return item ? item.innerHTML : "";
}

function enter(f) {
  const input = f.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(f.event({ type: "keydown", key: "Enter", target: input }));
}

(function main() {
  // Baseline: without the owned toolbar, the fixture reproduces the issue's
  // unrelated Sheet suggestions. This keeps the test honest about the query.
  {
    const f = createOffice(false);
    f.win.WindowManager.activeWindowId = "docs";
    f.ctrlK();
    f.typeQuery("Bold");
    check(firstHtml(f).indexOf("sheet.format.apply") >= 0,
      "fixture reproduces the unrelated Bold suggestion without a toolbar", firstHtml(f));
    f.typeQuery("Insert table");
    check(firstHtml(f).indexOf("sheet.pivot.create") >= 0,
      "fixture reproduces the unrelated Insert table suggestion without a toolbar",
      firstHtml(f));
  }

  const f = createOffice(true);
  const CASES = [
    { app: "docs", query: "Undo", id: "docs.undo", appTitle: "Docs" },
    { app: "docs", query: "Bold", id: "docs.bold", appTitle: "Docs" },
    { app: "docs", query: "Insert table", id: "docs.insert-table", appTitle: "Docs" },
    { app: "docs", query: "Version history", id: "docs.versions", appTitle: "Docs" },
    { app: "mail", query: "Attach file", id: "mail.attach", appTitle: "Mail" },
    { app: "mail", query: "Insert signature", id: "mail.insert-signature", appTitle: "Mail" },
  ];

  f.ctrlK();
  CASES.forEach(function (item) {
    f.win.WindowManager.activeWindowId = item.app;
    f.typeQuery(item.query);
    const rows = f.items();
    check(rows.length > 0, item.query + " returns a row", rows.length);
    check(firstLocalId(f) === item.id,
      item.query + " suggests the real toolbar command", firstLocalId(f));
    const aria = rows[0] ? (rows[0].getAttribute("aria-label") || "") : "";
    check(aria.indexOf(item.query) === 0,
      item.query + " row starts with its toolbar label", aria);
    check(aria.indexOf(item.appTitle) >= 0,
      item.query + " row names the editor destination", aria);
    check(aria.indexOf("Sheet") < 0 && firstHtml(f).indexOf("sheet.") < 0,
      item.query + " never suggests an unrelated Sheet command", [aria, firstHtml(f)]);
  });

  // Inventory: every decorated control in both toolbars must resolve to its own
  // command by its accessible label. A shortcut, when present, stays on the row.
  [
    { app: "docs", controls: DOCS_CONTROLS },
    { app: "mail", controls: MAIL_CONTROLS },
  ].forEach(function (group) {
    f.win.WindowManager.activeWindowId = group.app;
    group.controls.forEach(function (control) {
      f.typeQuery(control.label);
      check(firstLocalId(f) === control.id,
        "inventory: " + group.app + ' "' + control.label + '" names ' + control.id,
        firstLocalId(f));
      if (control.shortcut) {
        check(firstHtml(f).indexOf(control.shortcut) >= 0,
          "inventory: " + control.id + " keeps its shortcut " + control.shortcut,
          firstHtml(f));
      }
    });
  });

  // pt-BR Mail: the label comes from aria-label, so a translated toolbar is
  // discoverable without any English fallback query.
  const pt = createLocaleOffice(MAIL_CONTROLS_PT);
  pt.ctrlK();
  pt.win.WindowManager.activeWindowId = "mail";
  MAIL_CONTROLS_PT.forEach(function (control) {
    pt.typeQuery(control.label);
    check(firstLocalId(pt) === control.id,
      'pt-BR inventory: "' + control.label + '" names ' + control.id,
      firstLocalId(pt));
    const aria = pt.items()[0] ? (pt.items()[0].getAttribute("aria-label") || "") : "";
    check(aria.indexOf(control.label) === 0,
      'pt-BR row starts with "' + control.label + '"', aria);
    check(aria.indexOf("Mail") >= 0,
      "pt-BR row names the Mail destination", aria);
  });

  // Enter runs the captured toolbar control once; no Chat draft, no deep link.
  const beforeRun = f.toolbarClicks.length;
  f.win.WindowManager.activeWindowId = "docs";
  f.typeQuery("Bold");
  enter(f);
  check(f.toolbarClicks.length === beforeRun + 1,
    "Enter clicks the real Bold control once", f.toolbarClicks);
  check(f.toolbarClicks[f.toolbarClicks.length - 1] === "docs.bold",
    "the clicked control is docs.bold", f.toolbarClicks);
  check(f.chatInput.value === "", "a local action never writes to the Chat draft",
    f.chatInput.value);
  check(f.deepLinks.length === 0, "a local action never opens a deep link", f.deepLinks);

  // Switching the focused editor while the palette is open prevents a stale
  // Docs action.
  const beforeStale = f.toolbarClicks.length;
  f.ctrlK();
  f.win.WindowManager.activeWindowId = "docs";
  f.typeQuery("Undo");
  f.win.WindowManager.activeWindowId = "mail";
  enter(f);
  check(f.toolbarClicks.length === beforeStale,
    "a switched editor prevents the stale Docs command", f.toolbarClicks);

  // A disabled exact local match stays the first row and never falls back to
  // an unrelated catalogue command.
  f.ctrlK();
  f.win.WindowManager.activeWindowId = "docs";
  f.typeQuery("Strikethrough");
  const disabled = f.items()[0];
  check(firstLocalId(f) === "docs.strikethrough",
    "a disabled exact local label still names the real command", firstLocalId(f));
  check(disabled && disabled.getAttribute("aria-disabled") === "true",
    "the disabled toolbar command is marked disabled", disabled && disabled.getAttribute("aria-disabled"));
  const beforeDisabled = f.toolbarClicks.length;
  enter(f);
  check(f.toolbarClicks.length === beforeDisabled,
    "a disabled local command runs nothing", f.toolbarClicks);
  check(f.chatInput.value === "", "a disabled local command never falls back to Chat",
    f.chatInput.value);

  // The toolbar can disable a control while the palette stays open (for example
  // after the selection collapses). Activation reads the live state, not the
  // snapshot taken when the row was collected.
  f.ctrlK();
  f.win.WindowManager.activeWindowId = "docs";
  f.typeQuery("Bold");
  const liveBold = f.docsRoot.querySelector('[data-gb-command="docs.bold"]');
  liveBold.setAttribute("aria-disabled", "true");
  const beforeLive = f.toolbarClicks.length;
  enter(f);
  check(f.toolbarClicks.length === beforeLive,
    "a control disabled after collection runs nothing", f.toolbarClicks);
  check(f.chatInput.value === "", "a live-disabled local command never falls back to Chat",
    f.chatInput.value);
  liveBold.setAttribute("aria-disabled", "false");

  // Closing the source window while the palette is open also prevents a stale
  // click, even though the row was collected a moment earlier.
  const beforeClose = f.toolbarClicks.length;
  f.ctrlK();
  f.win.WindowManager.activeWindowId = "docs";
  f.typeQuery("Version history");
  f.docsRoot.remove();
  enter(f);
  check(f.toolbarClicks.length === beforeClose,
    "a closed editor window prevents the stale command", f.toolbarClicks);

  console.log(`issue_3787_palette_editor_labels_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
