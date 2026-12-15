#!/usr/bin/env node
"use strict";

/*
 * #3820 — a short compose window must not hide the account and To rows above
 * the scroll origin. The centred native dialog used to lay the taller form out
 * at a negative offset, so the top rows were unreachable and only the editor
 * could scroll. This offline contract pins the short-viewport geometry:
 *   1. the dialog top-aligns its content instead of centring it;
 *   2. #mailTplSlot2 is the single vertical scroll owner and fills the dialog;
 *   3. the form keeps its natural height (the slot scrolls it, not the body);
 *   4. the message body is not a second vertical scroll owner;
 *   5. at 360x400 and 360x480 the account, To and Send are reachable.
 *
 * Row heights below are the shipped template measured at 360px with one
 * recipient chip in each of To, Cc and Bcc: 33px account/subject input, 79px
 * To row, 112px Cc/Bcc row, 52px toolbar, 88px editor, 52px action row.
 *
 * Run: node botui/ui/suite/tests/issue_3820_mail_short_compose_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

function blockAt(source, selector, occurrence) {
  let start = -1;
  let from = 0;
  const wanted = occurrence || 1;
  for (let n = 0; n < wanted; n += 1) {
    start = source.indexOf(selector, from);
    assert(start >= 0, `missing CSS block: ${selector}`);
    from = start + selector.length;
  }
  const open = source.indexOf("{", start);
  assert(open >= 0, `missing opening brace for ${selector}`);
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === "{") depth += 1;
    else if (source[i] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(open + 1, i);
    }
  }
  throw new Error(`unclosed CSS block: ${selector}`);
}

function px(value) {
  const match = /^(-?\d+(?:\.\d+)?)px$/.exec(String(value).trim());
  assert(match, `not a px value: ${value}`);
  return Number(match[1]);
}

function token(text, name) {
  const match = new RegExp(`--${name}\\s*:\\s*([^;]+);`).exec(text);
  assert(match, `missing token --${name}`);
  return match[1].trim();
}

const COMPOSE = read("mail/mail/05_compose_status.css");
const MODAL = read("mail/mail/02_modal.css");
const TOKENS = read("css/identity-tokens.css");
const MANIFEST = read("mail/mail.css");
const PAGE = read("mail/mail.html");

const shortMedia =
  "@media (max-width: 768px) and (max-height: 600px) {";
const short = blockAt(COMPOSE, shortMedia);
const shortDialog = blockAt(short, "#compose-modal[open] {");
const shortSlot = blockAt(short, "#compose-modal #mailTplSlot2 {");
const shortForm = blockAt(short, "#compose-modal .compose-form {");
const shortBody = blockAt(short, "#compose-modal .compose-form > .compose-body {");

/* 1. The root cause: the base dialog centres oversized content. The short
 * viewport override must neutralise that vertical centring. */
const baseDialog = blockAt(MODAL, "dialog.modal[open] {");
assert(/align-items:\s*center/.test(baseDialog),
  "the base native dialog centres an oversized compose form");
assert(!/align-items:\s*center/.test(shortDialog),
  "the short dialog no longer centres the form");
assert(/align-items:\s*stretch/.test(shortDialog),
  "the short dialog stretches the slot from the top");
assert(/height:\s*calc\(100dvh - 8px\)/.test(shortDialog),
  "the short dialog keeps the remaining viewport height");

/* 2. One vertical scroll owner: the slot fills the dialog and scrolls. */
assert(/display:\s*block/.test(shortSlot), "the slot is a plain scroll container");
assert(/height:\s*100%/.test(shortSlot), "the slot fills the dialog height");
assert(/max-height:\s*100%/.test(shortSlot), "the slot cannot outgrow the dialog");
assert(/min-height:\s*0/.test(shortSlot), "the slot can shrink below its content");
assert(/overflow-y:\s*auto/.test(shortSlot), "the slot owns the vertical gesture");
assert(/overflow-x:\s*hidden/.test(shortSlot), "the slot has no horizontal page scroll");
assert(/overscroll-behavior:\s*contain/.test(shortSlot),
  "the scroll gesture stays inside the compose dialog");
assert(!/overflow-y:\s*auto/.test(shortDialog),
  "the dialog itself is not a second vertical scroll owner");

/* 3. The form keeps its natural height, so the slot can scroll all of it. */
assert(/flex:\s*0 0 auto/.test(shortForm),
  "the short form does not stretch or compress rows");
assert(/padding:\s*var\(--id-space-2\)/.test(shortForm),
  "the short form keeps the tight 8px padding");
assert(/gap:\s*var\(--id-space-1\)/.test(shortForm),
  "the short form keeps the tight 4px row gap");

/* 4. The editor grows with its text instead of adding a second scrollbar. */
assert(/flex:\s*0 0 auto/.test(shortBody),
  "the short editor keeps its natural height");
assert(/overflow-y:\s*visible/.test(shortBody),
  "the short editor is not a competing vertical scroll owner");
assert(/min-height:\s*4rem/.test(shortBody),
  "the short editor keeps a usable 4rem writing area");

const shortAutoScrollers = short.match(/overflow-y:\s*auto/g) || [];
assert.strictEqual(shortAutoScrollers.length, 1,
  "the short viewport has exactly one vertical scroll owner");

/* 5. Geometry at the sizes named in the issue. */
const space1 = px(token(TOKENS, "id-space-1"));
const space2 = px(token(TOKENS, "id-space-2"));
assert.strictEqual(space1, 4, "the short row gap is the 4px identity space");
assert.strictEqual(space2, 8, "the short form padding is the 8px identity space");

const ROWS = {
  account: 33,
  to: 79,
  cc: 112,
  subject: 33,
  toolbar: 52,
  editor: 88,
  actions: 52,
};
const ROW_NAMES = Object.keys(ROWS);
const formPadding = space2 * 2;
const gaps = (ROW_NAMES.length - 1) * space1;
const content =
  formPadding + gaps + ROW_NAMES.reduce((sum, name) => sum + ROWS[name], 0);
assert.strictEqual(content, 489,
  "the populated compose form is 489px tall at 360px");

function geometry(height) {
  const dialogHeight = height - 8; // calc(100dvh - 8px)
  const maxScroll = Math.max(0, content - dialogHeight);
  const accountTop = space2;
  const toTop = accountTop + ROWS.account + space1;
  const sendBottom = content - space2;
  const sendTopAtRest = sendBottom - ROWS.actions;
  const sendTopAtBottom = sendTopAtRest - maxScroll;
  return {
    height,
    dialogHeight,
    content,
    maxScroll,
    accountTop,
    toTop,
    sendTopAtRest,
    sendTopAtBottom,
    sendBottomAtBottom: sendBottom - maxScroll,
  };
}

[400, 480].forEach((height) => {
  const g = geometry(height);
  assert(g.accountTop >= 0,
    `360x${height}: the account starts at or below the dialog top`);
  assert(g.toTop > g.accountTop,
    `360x${height}: To follows the account without a negative offset`);
  assert(g.content > g.dialogHeight,
    `360x${height}: the populated form is taller than the dialog and must scroll`);
  assert(g.maxScroll > 0, `360x${height}: the slot has a scroll range`);
  assert(g.sendTopAtBottom >= 0,
    `360x${height}: Send stays below the top edge when scrolled`);
  assert(g.sendBottomAtBottom <= g.dialogHeight,
    `360x${height}: Send fits inside the dialog at maximum scroll`);
  /* At rest the top rows are visible; scrolling down reaches Send. */
  assert(g.accountTop + ROWS.account <= g.dialogHeight,
    `360x${height}: the account row is inside the initial dialog bounds`);
  assert(g.toTop + ROWS.to <= g.dialogHeight,
    `360x${height}: the To row is inside the initial dialog bounds`);
});

/* 6. The page ships the new short-viewport rules, not a cached sheet. */
assert(/mail\/05_compose_status\.css\?v=4/.test(MANIFEST),
  "the mail manifest busts the compose-status cache");
assert(/mail\.css\?v=9/.test(PAGE),
  "the mail page loads the refreshed manifest");

console.log("issue_3820_mail_short_compose_offline: all checks passed");
[400, 480].forEach((height) => {
  const g = geometry(height);
  console.log(
    `  360x${height}: account y=${g.accountTop}, To y=${g.toTop}, ` +
    `content=${g.content}, scroll=${g.maxScroll}, Send y=${g.sendTopAtBottom}`
  );
});
