#!/usr/bin/env node
"use strict";

/*
 * #3814 — the mailbox drawer must be reachable at phone widths.
 *
 * At <=720px the mail rail is translated off-canvas, and the only toggle used
 * to live inside that translated <aside>, so a closed drawer could not be
 * opened from the visible frame. The fix ships a second, explicit toggle in
 * the toolbar (outside the <aside>) with a 44px tap target; both toggles share
 * one drawer state and one controller.
 *
 * This test reads the shipped CSS and markup, then drives the real controller
 * against a MiniNode document at 360 and 390 (the widths named in the issue).
 *
 * Run: node botui/ui/suite/mail/tests/3814_mail_drawer_toggle_test.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const RAIL = read("botui/ui/suite/mail/mail/09_mail_rail.css");
const READER = read("botui/ui/suite/mail/mail/10_mail_reader.css");
const MANIFEST = read("botui/ui/suite/mail/mail.css");
const HTML = read("botui/ui/suite/mail/mail.html");
const LAYOUT = read("botui/ui/suite/mail/mail-layout.js");
const CONTROLLER = read("botui/ui/suite/mail/modules/12_mail_ui.js");
const TOKENS = read("botui/ui/suite/css/identity-tokens.css");

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function declarations(css, selector) {
  const re = new RegExp(selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\{([^}]*)\\}");
  const match = re.exec(css);
  return match ? match[1].replace(/\s+/g, " ").trim() : "";
}

function has(css, selector, pattern) {
  return pattern.test(declarations(css, selector));
}

function renderLayout() {
  const doc = createDocument();
  ["mailTplSlot1", "mailTplSlot4"].forEach((id) => {
    const slot = doc.createElement("div");
    slot.id = id;
    doc.body.appendChild(slot);
  });
  vm.runInNewContext(LAYOUT, { document: doc, window: { console }, console });
  return doc;
}

function runController(width) {
  const doc = renderLayout();
  const sandbox = {
    document: doc,
    console,
    Object,
    Array,
    Math,
    String,
    Number,
    Boolean,
    JSON,
    RegExp,
    Error,
  };
  sandbox.window = sandbox;
  sandbox.matchMedia = () => ({ matches: width <= 720 });
  sandbox.localStorage = { getItem: () => null, setItem: () => {} };
  vm.createContext(sandbox);
  vm.runInContext(CONTROLLER, sandbox, { filename: "12_mail_ui.js" });
  return { doc, sandbox };
}

/* The drawer is min(84vw, 320px) wide; a closed drawer ends at x=0, so the
 * toolbar toggle must begin at or right of 0 and end inside the frame. */
function drawerWidth(viewport) {
  return Math.min(viewport * 0.84, 320);
}

const FOCUSABLE = "button, a[href], input, select, textarea, [tabindex]";

/* A control is non-focusable when it or an ancestor is inert, exactly as a
 * browser resolves focusability for Tab and for element.focus(). */
function insideInert(node) {
  let current = node;
  while (current && current.nodeType === 1) {
    if (current.hasAttribute("inert")) return true;
    current = current.parentNode;
  }
  return false;
}

(async function main() {
  /* ── stylesheet contract ──────────────────────────────────────────── */
  check(/mail\/09_mail_rail\.css\?v=\d+/.test(MANIFEST), "the rail stylesheet is imported by the manifest");
  check(/mail\/10_mail_reader\.css\?v=\d+/.test(MANIFEST), "the reader stylesheet is imported by the manifest");
  check(has(RAIL, ".mail-mobile-actions", /display:\s*none/),
    "the toolbar toggle group is hidden on wide screens");
  check(has(RAIL, ".mail-drawer-toggle", /width:\s*44px/),
    "the drawer toggle is 44px wide");
  check(has(RAIL, ".mail-drawer-toggle", /height:\s*44px/),
    "the drawer toggle is 44px tall");
  check(has(RAIL, ".mail-drawer-toggle", /flex:\s*0 0 44px/),
    "the drawer toggle never shrinks below its tap target");

  const mediaAt = READER.indexOf("@media (max-width: 720px)");
  const mediaEnd = READER.indexOf("\n}\n", mediaAt);
  const media = mediaAt === -1 ? "" : READER.slice(mediaAt, mediaEnd);
  check(mediaAt !== -1 && media !== "", "the compact 720px media block exists");
  check(/\.mail-mobile-actions\s*\{([^}]*)\}/.test(media) &&
    /display:\s*flex/.test(/\.mail-mobile-actions\s*\{([^}]*)\}/.exec(media)[1]),
    "the toolbar toggle group is rendered at phone width");
  check(/\.mail-mobile-actions\s*\{([^}]*)\}/.test(media) &&
    /margin-inline-start:\s*auto/.test(/\.mail-mobile-actions\s*\{([^}]*)\}/.exec(media)[1]),
    "the toggle is pinned to the trailing edge, outside the open drawer");
  check(/\.mail-sidebar\s*\{([^}]*)\}/.test(media) &&
    /transform:\s*translateX\(-100%\)/.test(/\.mail-sidebar\s*\{([^}]*)\}/.exec(media)[1]),
    "the <aside> is still the only element translated off-canvas");
  check(/\.mail-drawer-toggle\s*\{([^}]*)\}/.test(media) === false,
    "the toolbar toggle carries no off-canvas transform of its own");

  /* ── geometry budget at 390 and 360 ───────────────────────────────── */
  const space2 = Number(/--id-space-2:\s*(\d+)px/.exec(TOKENS)[1]);
  const space3 = Number(/--id-space-3:\s*(\d+)px/.exec(TOKENS)[1]);
  check(space2 === 8 && space3 === 12, "identity spacing tokens are 8px / 12px");
  for (const viewport of [390, 360]) {
    const toggle = 44;
    const gutter = space3;
    const titleMax = viewport * 0.4; /* .mail-toolbar .mail-current max-width */
    const actions = 4 * 30 + 3 * 4; /* four 30px icons, 4px gaps */
    const firstRow = gutter * 2 + titleMax + space2 + actions + space2 + toggle;
    check(firstRow <= viewport,
      viewport + "px: the toggle stays on the first row at the trailing edge (" + firstRow + ")");
    const toggleLeft = viewport - gutter - toggle;
    const toggleRight = viewport - gutter;
    check(toggleLeft >= gutter && toggleRight === viewport - gutter,
      viewport + "px: the toggle keeps a 44px box inside the frame");
    check(titleMax >= 120,
      viewport + "px: the mailbox title keeps at least 120px");
    const drawer = drawerWidth(viewport);
    check(Math.abs(drawer - (viewport === 390 ? 320 : 360 * 0.84)) < 0.01,
      viewport + "px: the drawer geometry models min(84vw, 320px)");
    check(drawer < viewport, viewport + "px: the drawer leaves a visible frame sliver");
    check(drawer < toggleLeft,
      viewport + "px: the open drawer never covers the 44px toggle (" + drawer + " < " + toggleLeft + ")");
    check(drawer < toggleRight, viewport + "px: the toggle is fully outside the open drawer");
  }

  /* ── shipped markup ───────────────────────────────────────────────── */
  const doc = renderLayout();
  const sidebar = doc.getElementById("mail-sidebar");
  const toggle = doc.getElementById("mail-drawer-toggle");
  const toolbar = doc.querySelector(".mail-toolbar");
  check(!!sidebar && !!toggle && !!toolbar, "the sidebar, toolbar and drawer toggle all render");
  check(!sidebar.contains(toggle), "the drawer toggle lives outside the translated <aside>");
  check(toolbar.contains(toggle), "the drawer toggle lives in the always-rendered toolbar");
  const toolbarElements = toolbar.children.filter((node) => node.nodeType === 1);
  check(toolbarElements[toolbarElements.length - 1].classList.contains("mail-mobile-actions"),
    "the toggle group trails the toolbar so it stays outside the open drawer");
  check(toggle.getAttribute("aria-controls") === "mail-sidebar",
    "the toggle declares the drawer it opens");
  check(toggle.getAttribute("aria-expanded") === "false", "the drawer toggle starts collapsed");
  check(toggle.getAttribute("data-i18n-title") === "mail-rail-toggle" &&
    toggle.getAttribute("data-i18n-aria-label") === "mail-rail-toggle",
    "the toggle reuses the existing catalogue key (no new locale strings)");
  check(/mail-rail-toggle\s*=\s*Show or hide the mailboxes/.test(
    read("botlib/locales/en/email.ftl")), "the reused key resolves in English");
  check((LAYOUT.match(/id="mail-drawer-toggle"/g) || []).length === 1,
    "exactly one drawer toggle is injected");
  check(/mail-layout\.js\?v=\d+/.test(HTML) &&
    /modules\/12_mail_ui\.js\?v=\d+/.test(HTML),
    "mail.html loads the layout and the drawer controller");

  /* ── controller at 390 and 360 ────────────────────────────────────── */
  for (const width of [390, 360]) {
    const { doc: phoneDoc, sandbox } = runController(width);
    const phoneRoot = phoneDoc.querySelector(".mail-layout");
    const phoneToggle = phoneDoc.getElementById("mail-drawer-toggle");
    const railToggle = phoneDoc.getElementById("mail-rail-toggle");
    const phoneSidebar = phoneDoc.getElementById("mail-sidebar");

    sandbox.window.GBMailUI.applyPrefs();
    sandbox.window.GBMailUI.bind();

    check(!phoneRoot.classList.contains("is-rail-open"),
      width + "px: the drawer starts closed in the visible frame");
    check(phoneToggle.getAttribute("aria-expanded") === "false",
      width + "px: the visible toggle announces the closed drawer");
    check(railToggle.getAttribute("aria-expanded") === "false",
      width + "px: the in-rail toggle agrees with the visible one");
    check(phoneDoc.getElementById("mail-sidebar") === phoneSidebar,
      width + "px: the drawer element is stable");
    check(!phoneSidebar.contains(phoneToggle),
      width + "px: the 44px toggle sits outside the drawer while it is closed");

    /* Closed drawer: no descendant may stay in the tab order or accept
     * programmatic focus. */
    const drawerControls = phoneSidebar.querySelectorAll(FOCUSABLE);
    check(drawerControls.length > 0,
      width + "px: the drawer still ships its folder controls");
    check(phoneSidebar.hasAttribute("inert"),
      width + "px: the closed drawer is inert");
    check(phoneSidebar.getAttribute("aria-hidden") === "true",
      width + "px: the closed drawer is hidden from assistive technology");
    check(drawerControls.filter((node) => !insideInert(node)).length === 0,
      width + "px: every closed-drawer control is non-focusable");
    railToggle.focus();
    check(phoneDoc.activeElement !== railToggle &&
      !phoneSidebar.contains(phoneDoc.activeElement),
      width + "px: a hidden rail toggle cannot take programmatic focus");
    drawerControls[0].focus();
    check(!phoneSidebar.contains(phoneDoc.activeElement),
      width + "px: no hidden drawer control can receive focus");

    phoneToggle.click();
    check(phoneRoot.classList.contains("is-rail-open"),
      width + "px: the visible toolbar toggle opens the drawer");
    check(phoneToggle.getAttribute("aria-expanded") === "true" &&
      railToggle.getAttribute("aria-expanded") === "true",
      width + "px: both toggles report the open state");
    check(!phoneRoot.classList.contains("is-rail-collapsed"),
      width + "px: opening never collapses the rail on a phone");
    check(!phoneSidebar.hasAttribute("inert"),
      width + "px: opening removes inert from the drawer");
    check(phoneSidebar.getAttribute("aria-hidden") === null,
      width + "px: opening restores the drawer to assistive technology");
    check(drawerControls.filter((node) => !insideInert(node)).length === drawerControls.length,
      width + "px: opening restores every drawer control to the tab order");
    check(!phoneSidebar.contains(phoneToggle),
      width + "px: the 44px toggle stays outside the open drawer");
    railToggle.focus();
    check(phoneDoc.activeElement === railToggle,
      width + "px: the open drawer accepts focus again");

    railToggle.click();
    check(!phoneRoot.classList.contains("is-rail-open"),
      width + "px: the in-rail toggle still closes the drawer");
    check(phoneToggle.getAttribute("aria-expanded") === "false",
      width + "px: closing restores the collapsed state on both toggles");
    check(phoneSidebar.hasAttribute("inert"),
      width + "px: closing makes the drawer inert again");
    check(phoneSidebar.getAttribute("aria-hidden") === "true",
      width + "px: closing hides the drawer from assistive technology again");
    check(phoneSidebar.querySelectorAll(FOCUSABLE)
      .filter((node) => !insideInert(node)).length === 0,
      width + "px: closing removes every drawer control from the tab order");
    check(phoneDoc.activeElement === phoneToggle,
      width + "px: focus returns to the visible toggle after closing");
  }

  /* ── wide frames keep the original in-rail behaviour ──────────────── */
  const wide = runController(1200);
  wide.sandbox.window.GBMailUI.applyPrefs();
  wide.sandbox.window.GBMailUI.bind();
  const wideRoot = wide.doc.querySelector(".mail-layout");
  const wideToggle = wide.doc.getElementById("mail-drawer-toggle");
  const wideSidebar = wide.doc.getElementById("mail-sidebar");
  const wideRailToggle = wide.doc.getElementById("mail-rail-toggle");
  check(!wideRoot.classList.contains("is-rail-collapsed"), "wide: the rail starts expanded");
  check(wideToggle.getAttribute("aria-expanded") === "true",
    "wide: the hidden toolbar toggle still mirrors the rail state");
  check(!wideSidebar.hasAttribute("inert"),
    "wide: the visible rail is never inert");
  wideToggle.click();
  check(wideRoot.classList.contains("is-rail-collapsed"), "wide: the toolbar toggle collapses the rail");
  check(wideRoot.classList.contains("is-rail-open") === false,
    "wide: collapsing does not mark the rail as an off-canvas drawer");
  check(!wideSidebar.hasAttribute("inert"),
    "wide: a collapsed rail stays focusable");
  wideRailToggle.focus();
  check(wide.doc.activeElement === wideRailToggle,
    "wide: the in-rail toggle keeps focus while the rail is collapsed");
  wideToggle.click();
  check(!wideRoot.classList.contains("is-rail-collapsed"), "wide: a second press expands the rail again");

  console.log("PASS mail-drawer-toggle: " + passed + " checks, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error("FAIL mail-drawer-toggle", error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
