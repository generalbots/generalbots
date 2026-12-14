#!/usr/bin/env node
"use strict";

/*
 * #3750 — Approvals and Translation must give long forms one scroll path on a
 * phone. This offline contract pins the compact geometry:
 *   1. the app is a definite-height flex column and the layout is the single
 *      vertical scroll owner (no nested list/diff scrollers);
 *   2. Create / Start / Approve sit in sticky footers with a reserved block
 *      space, so the action is never clipped by the form fields;
 *   3. every actionable control keeps a 44px target;
 *   4. at 360x640 the sticky footer and its action fit inside the viewport;
 *   5. both fragments actually load the shared contract and keep the action
 *      inside the footer in DOM order.
 *
 * Run: node botui/ui/suite/tests/issue_3750_compact_forms_offline.js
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

const compact = read("css/compact-forms.css");
const tokens = read("css/identity-tokens.css");
const approvals = read("approvals/approvals.html");
const translation = read("translation/translation.html");

const phone = blockAt(compact, "@media (max-width: 640px)");
const narrowApp = blockAt(compact, ".gb-window-narrow :is(.gb-approvals, .gb-translation) {");
const phoneApp = blockAt(phone, ":is(.gb-approvals, .gb-translation) {");
const narrowLayout = blockAt(compact, ".gb-window-narrow :is(.gb-appr-layout, .gb-tr-layout) {");
const phoneLayout = blockAt(phone, ":is(.gb-appr-layout, .gb-tr-layout) {");
const narrowNested = blockAt(
  compact,
  ".gb-window-narrow\n  :is(.gb-tr-segments, .gb-tr-checks, .gb-tr-drafts, .gb-appr-rev-diff,\n      .gb-appr-rev-preview) {"
);
const phoneNested = blockAt(
  phone,
  ":is(.gb-tr-segments, .gb-tr-checks, .gb-tr-drafts, .gb-appr-rev-diff,\n      .gb-appr-rev-preview) {"
);
const narrowFooter = blockAt(compact, ".gb-window-narrow :is(.gb-appr-form-footer, .gb-tr-start-footer) {");
const phoneFooter = blockAt(phone, ":is(.gb-appr-form-footer, .gb-tr-start-footer) {");
const narrowReviewFooter = blockAt(compact, ".gb-window-narrow .gb-tr-footer {");
const phoneReviewFooter = blockAt(phone, ".gb-tr-footer {");
const narrowReviewHead = blockAt(compact, ".gb-window-narrow .gb-tr-review-head {");
const phoneReviewHead = blockAt(phone, ".gb-tr-review-head {");
const narrowBody = blockAt(compact, ".gb-window-narrow .gb-appr-form-body {");
const phoneBody = blockAt(phone, ".gb-appr-form-body {");

/* 1. One scroll owner: the app is fixed; the layout scrolls. */
[narrowApp, phoneApp].forEach((block, index) => {
  assert(/display:\s*flex/.test(block), `app ${index}: compact app is a flex column`);
  assert(/flex-direction:\s*column/.test(block), `app ${index}: compact app stacks header and layout`);
  assert(/height:\s*100%/.test(block), `app ${index}: compact app has a definite height`);
  assert(/min-height:\s*0/.test(block), `app ${index}: compact app can shrink below its content`);
  assert(/overflow:\s*hidden/.test(block), `app ${index}: compact app never owns the scroll`);
  assert(!/overflow-y:\s*(auto|scroll)/.test(block), `app ${index}: the app root is not a second scroll owner`);
});
[narrowLayout, phoneLayout].forEach((block, index) => {
  assert(/flex:\s*1 1 auto/.test(block), `layout ${index}: layout fills the remaining height`);
  assert(/min-height:\s*0/.test(block), `layout ${index}: layout has a shrinkable height`);
  assert(/overflow-y:\s*auto/.test(block), `layout ${index}: layout is the vertical scroll owner`);
  assert(/overflow-x:\s*hidden/.test(block), `layout ${index}: layout does not grow a horizontal page scroll`);
  assert(/overscroll-behavior:\s*contain/.test(block), `layout ${index}: scroll gesture stays in the app`);
  assert(/scroll-padding-block-end:\s*var\(--gb-compact-footer-space\)/.test(block),
    `layout ${index}: scroll padding reserves the sticky footer`);
});
assert(!/overflow-y:\s*(auto|scroll)/.test(narrowApp + phoneApp),
  "the app root never competes with the layout for the vertical gesture");

/* 1b. Nested review lists and diffs keep their natural height. */
[narrowNested, phoneNested].forEach((block, index) => {
  assert(/max-height:\s*none/.test(block), `nested ${index}: no fixed max-height trap`);
  assert(/overflow:\s*visible/.test(block), `nested ${index}: nested list is not a second scroller`);
  assert(!/overflow-y:\s*(auto|scroll)/.test(block), `nested ${index}: no nested vertical scroll owner`);
});

/* 2. Sticky footers reserve their own space; fields never sit underneath. */
[narrowFooter, phoneFooter].forEach((block, index) => {
  assert(/position:\s*sticky/.test(block), `footer ${index}: primary action footer is sticky`);
  assert(/bottom:\s*0/.test(block), `footer ${index}: footer sticks to the bottom of the scrollport`);
  assert(/z-index:\s*2/.test(block), `footer ${index}: footer paints above scrolled fields`);
  assert(/background:\s*var\(--id-surface-solid\)/.test(block),
    `footer ${index}: footer is opaque, not a see-through overlay`);
  assert(/flex:\s*0 0 auto/.test(block), `footer ${index}: footer keeps its natural height`);
});
[narrowReviewFooter, phoneReviewFooter].forEach((block, index) => {
  assert(/position:\s*sticky/.test(block), `review footer ${index}: approve/export footer is sticky`);
  assert(/bottom:\s*0/.test(block), `review footer ${index}: approve/export footer stays at the bottom`);
  assert(/background:\s*var\(--id-surface-solid\)/.test(block),
    `review footer ${index}: approve/export footer is opaque`);
});
[narrowReviewHead, phoneReviewHead].forEach((block, index) => {
  assert(/position:\s*sticky/.test(block), `review head ${index}: Translate/Cancel stay reachable`);
  assert(/top:\s*0/.test(block), `review head ${index}: review actions pin to the top edge`);
});
[narrowBody, phoneBody].forEach((block, index) => {
  assert(/padding-block-end:\s*var\(--gb-compact-footer-space\)/.test(block),
    `form body ${index}: fields reserve the footer block space`);
});
assert.strictEqual(px(token(compact, "gb-compact-footer-space")), 64,
  "the footer reserve is a real block size");
assert(px(token(compact, "gb-compact-footer-space")) >= px(token(compact, "gb-compact-action-min")),
  "the reserved block space is at least the action target");

/* 3. Every action keeps a 44px target. */
assert.strictEqual(px(token(compact, "gb-compact-action-min")), 44,
  "compact actions use the 44px design-system touch target");
const narrowTargets = blockAt(
  compact,
  ".gb-window-narrow\n  :is(.gb-approvals, .gb-translation)\n  :is(button, input:not([type=\"hidden\"]):not([type=\"checkbox\"]):not([type=\"radio\"]),\n      select, textarea, summary) {"
);
const phoneTargets = blockAt(
  phone,
  ":is(.gb-approvals, .gb-translation)\n    :is(button, input:not([type=\"hidden\"]):not([type=\"checkbox\"]):not([type=\"radio\"]),\n        select, textarea, summary) {"
);
[narrowTargets, phoneTargets].forEach((block, index) => {
  assert(/min-height:\s*var\(--gb-compact-action-min\)/.test(block),
    `targets ${index}: controls keep the 44px floor`);
});
const narrowPrimary = blockAt(
  compact,
  ".gb-window-narrow :is(.gb-appr-form-footer, .gb-tr-start-footer) .gb-appr-btn,"
);
const phonePrimary = blockAt(
  phone,
  ":is(.gb-appr-form-footer, .gb-tr-start-footer) .gb-appr-btn,"
);
[narrowPrimary, phonePrimary].forEach((block, index) => {
  assert(/width:\s*100%/.test(block), `primary ${index}: the action spans its footer instead of clipping`);
  assert(/flex:\s*1 1 auto/.test(block), `primary ${index}: the action fills the footer row`);
});
assert(/flex-wrap:\s*wrap/.test(phone), "review actions wrap at 360px");
assert(/flex:\s*1 1 128px/.test(phone), "review actions keep a readable wrap width");

/* 4. Geometry at the phone sizes named in the issue. */
const idSpace3 = px(token(tokens, "id-space-3"));
const footerSpace = px(token(compact, "gb-compact-footer-space"));
const actionMin = px(token(compact, "gb-compact-action-min"));

function reachable(width, height) {
  // The phone sheet's window content is the containing block. Even before the
  // optional 8px outer window gutter is removed, the sticky footer bottom is
  // inside the viewport and its action top is positive.
  const appPadding = idSpace3;
  const footerBottom = height - appPadding;
  const footerTop = footerBottom - footerSpace;
  const actionTop = footerBottom - actionMin;
  const scrollport = height - appPadding * 2 - footerSpace;
  return { width, height, appPadding, footerTop, footerBottom, actionTop, scrollport };
}

const phone360 = reachable(360, 640);
assert(phone360.footerTop > 0, "360x640: the sticky footer is not pushed above the viewport");
assert(phone360.actionTop >= 0 && phone360.actionTop + actionMin <= phone360.height,
  "360x640: the Create/Start action is fully inside the viewport");
assert(phone360.scrollport > actionMin * 2,
  "360x640: the form body still has a usable scrollport above the footer");
const phone390 = reachable(390, 844);
assert(phone390.footerTop > 0, "390x844: the sticky footer is visible");
assert(phone390.actionTop >= 0 && phone390.actionTop + actionMin <= phone390.height,
  "390x844: the primary action is fully inside the viewport");

/* 5. Fragments load the shared contract and keep the action in the footer. */
assert(approvals.includes('/suite/css/compact-forms.css?v=1'),
  "approvals loads the compact form contract");
assert(translation.includes('/suite/css/compact-forms.css?v=1'),
  "translation loads the compact form contract");

function order(source, first, second, label) {
  const a = source.indexOf(first);
  const b = source.indexOf(second);
  assert(a >= 0, `${label}: missing ${first}`);
  assert(b >= 0, `${label}: missing ${second}`);
  assert(a < b, `${label}: ${first} must precede ${second}`);
}

const apprForm = approvals.slice(approvals.indexOf('id="apprForm"'), approvals.indexOf("</form>", approvals.indexOf('id="apprForm"')));
order(apprForm, 'class="gb-appr-form-body"', 'class="gb-appr-form-footer"', "approvals form");
assert(/<div class="gb-appr-form-footer">\s*<button[^>]*id="apprCreate"/.test(apprForm),
  "approvals: Create lives inside the sticky footer, after every field");
assert(/<div class="gb-appr-form-body">[\s\S]*id="apprSla"[\s\S]*<\/div>\s*<div class="gb-appr-form-footer">/.test(apprForm),
  "approvals: the last field belongs to the scrolling form body");

const trCompose = translation.slice(translation.indexOf('gb-tr-compose'), translation.indexOf('gb-tr-review"'));
assert(trCompose.includes('class="gb-tr-compose-form"'),
  "translation: compose fields share a wrapper that ends at the Start footer");
assert(/<div class="gb-tr-start-footer">\s*<button[^>]*id="trStart"/.test(trCompose),
  "translation: Start lives inside the sticky footer");
order(trCompose, 'id="trGlossaryCreate"', 'class="gb-tr-start-footer"', "translation compose");
assert(/class="gb-tr-start-footer"[\s\S]*<\/div>\s*<\/div>\s*<h3 data-i18n="translation-drafts"/.test(trCompose),
  "translation: drafts follow the compose wrapper, not the sticky footer");

const trReview = translation.slice(translation.indexOf('gb-tr-review"'));
assert(trReview.includes('class="gb-tr-review-form"'),
  "translation: review fields share a wrapper that ends at the approve footer");
assert(/id="trTranslate"[\s\S]*id="trCancel"/.test(trReview),
  "translation: Translate and Cancel are in the reachable review header");
assert(/<div class="gb-tr-footer">[\s\S]*id="trApprove"[\s\S]*id="trExportCsv"[\s\S]*id="trExportText"/.test(trReview),
  "translation: Approve and both exports live inside the sticky review footer");
assert(/id="trExportText"[\s\S]*<\/div>\s*<\/div>\s*<h3 data-i18n="translation-versions"/.test(trReview),
  "translation: versions follow the review wrapper, not the sticky footer");

console.log("issue_3750_compact_forms_offline: all checks passed");
console.log(`  360x640: action top ${phone360.actionTop}px, footer bottom ${phone360.footerBottom}px, scrollport ${phone360.scrollport}px`);
console.log(`  390x844: action top ${phone390.actionTop}px, footer bottom ${phone390.footerBottom}px, scrollport ${phone390.scrollport}px`);
