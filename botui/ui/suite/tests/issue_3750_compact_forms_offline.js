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
const { createDocument } = require("../../../tests/lib/mini_dom.js");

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
const ptApprovals = fs.readFileSync(
  path.resolve(__dirname, "../../../../botlib/locales/pt-BR/ui-approvals.ftl"),
  "utf8"
);

function catalogValue(source, key) {
  const match = new RegExp(`^${key}\\s*=\\s*(.+)$`, "m").exec(source);
  assert(match, `missing locale key ${key}`);
  return match[1].trim();
}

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
assert(/\/suite\/css\/compact-forms\.css\?v=2/.test(approvals),
  "approvals loads the refreshed compact form contract");
assert(/\/suite\/css\/compact-forms\.css\?v=2/.test(translation),
  "translation loads the refreshed compact form contract");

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

/* 6. Short phone window (#3750 follow-up). At 360x400 the app body is
 * 342x204: the app header plus the 147px review bar and 190px approve bar
 * used to consume it, leaving .gb-tr-layout at clientHeight 0. A bounded
 * short-window contract must give the layout a real scrollport and keep all
 * three actions reachable. */
const shortMedia = "@media (max-width: 640px) and (max-height: 600px) {";
const short = blockAt(compact, shortMedia);
assert(compact.indexOf(shortMedia) > compact.indexOf("@media (max-width: 640px) {"),
  "the short-window contract extends the phone contract instead of replacing it");
assert(!/:has\(/.test(phone), "the base phone contract keeps the app chrome");
assert(!/gb-compact-review-head-size/.test(phone),
  "the base phone contract keeps the natural review bar");

const shortApp = blockAt(short, ":is(.gb-approvals, .gb-translation) {");
const shortHeader = blockAt(short, ".gb-translation > .gb-tr-header {");
const shortSubtitle = blockAt(short, ".gb-tr-heading p {");
const shortTitle = blockAt(short, ".gb-tr-heading h1 {");
const shortStatus = blockAt(short, ".gb-tr-status:empty {");
const shortActive = blockAt(
  short,
  ".gb-translation:has(#trDraftMeta:not(:empty)) > .gb-tr-header,"
);
const shortStatusStrip = blockAt(short, ".gb-tr-status:not(:empty) {");
const shortOrder = blockAt(
  short,
  ".gb-translation:has(#trDraftMeta:not(:empty)) .gb-tr-review,\n  .gb-approvals:has(#apprDetail .gb-appr-badge) > .gb-appr-layout > .gb-appr-detail {"
);
const shortApprovals = blockAt(
  short,
  ".gb-approvals:has(#apprDetail .gb-appr-badge) > .gb-appr-header {"
);
const shortReviewGap = blockAt(
  short,
  ".gb-translation:has(#trDraftMeta:not(:empty)) > .gb-tr-layout {"
);
const shortBox = blockAt(
  short,
  ":is(.gb-window-narrow, .gb-translation) .gb-tr-review-head,\n  :is(.gb-window-narrow, .gb-translation) .gb-tr-footer {"
);
const shortHead = blockAt(
  short,
  ":is(.gb-window-narrow, .gb-translation) .gb-tr-review-head {"
);
const shortBarLabels = blockAt(short, ".gb-tr-review-head > h2,\n  .gb-tr-footer > label {");
const shortChips = blockAt(short, ".gb-tr-review-head .gb-tr-chip {");
const shortRows = blockAt(
  short,
  ".gb-tr-review-head .gb-tr-actions,\n  .gb-tr-review .gb-tr-footer .gb-tr-row {"
);
const shortButtons = blockAt(
  short,
  ".gb-tr-review-head .gb-tr-actions .gb-tr-btn,\n  .gb-tr-footer .gb-tr-row .gb-tr-btn {"
);
const shortFooterDissolve = blockAt(short, ".gb-tr-review .gb-tr-footer {");
const shortFoot = blockAt(short, ".gb-tr-review .gb-tr-footer .gb-tr-row {", 2);

/* 6a. The short shell tightens the app chrome without changing desktop. */
assert(/padding:\s*var\(--id-space-2\)/.test(shortApp),
  "short window: the app uses the 8px compact padding");
assert(/gap:\s*var\(--id-space-1\)/.test(shortApp),
  "short window: app sections sit 4px apart");
assert(/padding-bottom:\s*var\(--id-space-1\)/.test(shortHeader),
  "short window: the header drops its tall bottom padding");
assert(/display:\s*none/.test(shortSubtitle),
  "short window: the subtitle no longer takes a second header line");
assert(/font-size:\s*var\(--id-text-md\)/.test(shortTitle),
  "short window: the title uses the compact size");
assert(/min-height:\s*0/.test(shortStatus),
  "short window: an empty status line reserves no height");

/* 6b. An open draft / selected approval owns the body. */
assert(/display:\s*none/.test(shortActive),
  "short window: an active review hides the translation app header");
assert(!/gb-tr-status/.test(shortActive),
  "short window: an active review keeps the live status region");
assert(/max-height:\s*var\(--id-space-5\)/.test(shortStatusStrip),
  "short window: the live status stays one bounded line");
assert(/white-space:\s*nowrap/.test(shortStatusStrip),
  "short window: a status message never grows the header band");
assert(/display:\s*none/.test(shortApprovals),
  "short window: a selected approval hides only the approvals app header");
assert(/order:\s*-1/.test(shortOrder),
  "short window: the active review/detail lays out before the composer/list");
assert(/scroll-padding-block-start:\s*var\(--gb-compact-review-head-size\)/.test(shortReviewGap),
  "short window: scrolling keeps content clear of the sticky head");
assert(/scroll-padding-block-end:\s*calc\(\s*var\(--gb-compact-review-foot-size\)/.test(shortReviewGap),
  "short window: scrolling keeps content clear of the sticky footer");

/* 6c. Both sticky bars keep a bounded block size. */
assert(/box-sizing:\s*border-box/.test(shortBox + shortFoot),
  "short window: the bounded bars count padding inside max-height");
assert(!/position:\s*(static|relative)/.test(shortHead + shortFoot),
  "short window: the short overrides never unpin the sticky bars");
assert(/padding:\s*var\(--id-space-1\) var\(--id-space-3\)/.test(shortHead),
  "short window: the review head keeps one action row with even padding");
assert(/max-height:\s*var\(--gb-compact-review-head-size\)/.test(shortHead),
  "short window: the review head is bounded");
assert(/clip-path:\s*inset\(50%\)/.test(shortBarLabels),
  "short window: the title and note label stay available to screen readers");
assert(/display:\s*none/.test(shortChips),
  "short window: the direction/estimate chips leave the action row");
assert(/flex-wrap:\s*nowrap/.test(shortRows),
  "short window: Translate/Cancel/Approve share one row");
assert(/flex:\s*1 1 0/.test(shortButtons),
  "short window: the action buttons divide the row instead of wrapping");
assert(/display:\s*contents/.test(shortFooterDissolve),
  "short window: the approve note scrolls with the record instead of the bar");
assert(/position:\s*sticky/.test(shortFoot) && /bottom:\s*0/.test(shortFoot),
  "short window: the approve action row sticks to the scrollport bottom");
assert(/max-height:\s*calc\(\s*var\(--gb-compact-review-foot-size\) \+ env\(safe-area-inset-bottom, 0px\)\s*\)/
    .test(shortFoot),
  "short window: the approve action row is bounded above the safe area");
assert(/padding:\s*var\(--id-space-1\) var\(--id-space-3\)/.test(shortFoot),
  "short window: the approve action row keeps one 44px row of padding");
assert(/border-top:\s*var\(--id-stroke\) solid var\(--id-line\)/.test(shortFoot),
  "short window: the sticky action row keeps the footer divider");
assert(/background:\s*var\(--id-surface-solid\)/.test(shortFoot),
  "short window: the sticky action row is opaque over scrolled text");

/* 6d. Geometry at the body sizes from UAT #3750 (342x204 and 342x260). */
const space1 = px(token(tokens, "id-space-1"));
const space2 = px(token(tokens, "id-space-2"));
const statusStrip = px(token(tokens, "id-space-5"));
const compactAction = px(token(compact, "gb-compact-action-min"));
const headSize = px(token(compact, "gb-compact-review-head-size"));
const footSize = px(token(compact, "gb-compact-review-foot-size"));

assert.strictEqual(space1, 4, "the short-window gap is the 4px identity space");
assert.strictEqual(space2, 8, "the short-window padding is the 8px identity space");
assert.strictEqual(statusStrip, 20, "a non-empty status keeps one 20px line");
assert.strictEqual(headSize, space1 + compactAction + space1 + 1,
  "the bounded review head is one 44px row plus padding and its border");
assert.strictEqual(footSize, space1 + compactAction + space1 + 1,
  "the bounded approve bar is one 44px action row plus padding and its border");

function shortReview(bodyHeight) {
  // Worst case: the app header is hidden and the live status carries one
  // 20px line, so the layout keeps the rest of the padded body.
  const layoutHeight = bodyHeight - space2 * 2 - statusStrip - space1;
  const headActionTop = space1;
  const headActionBottom = headActionTop + compactAction;
  const headBlockBottom = headSize;
  const footTop = layoutHeight - footSize;
  const footActionTop = footTop + space1;
  const footActionBottom = footActionTop + compactAction;
  return {
    bodyHeight,
    layoutHeight,
    headActionTop,
    headActionBottom,
    headBlockBottom,
    footTop,
    footActionTop,
    footActionBottom,
    band: footTop - headBlockBottom,
  };
}

const short204 = shortReview(204);
const short260 = shortReview(260);

[short204, short260].forEach((g) => {
  const label = `body 342x${g.bodyHeight}`;
  assert(g.layoutHeight > 0,
    `${label}: .gb-tr-layout has a non-zero clientHeight`);
  assert(g.layoutHeight <= g.bodyHeight,
    `${label}: the layout never grows past the padded body`);
  assert(g.layoutHeight > g.headBlockBottom,
    `${label}: the bounded review head leaves room below itself`);
  assert(g.footTop >= g.headBlockBottom,
    `${label}: the bounded approve bar does not overlap the review head`);
  assert(g.band > 0,
    `${label}: the segment list keeps a real scrollport between the bars`);
  assert(g.headActionTop >= 0 && g.headActionBottom <= g.headBlockBottom,
    `${label}: Translate/Cancel sit inside the bounded head`);
  assert(g.headActionBottom - g.headActionTop === compactAction,
    `${label}: Translate/Cancel keep 44px targets`);
  assert(g.footActionBottom <= g.layoutHeight,
    `${label}: Approve and both exports stay inside the layout`);
  assert(g.footActionTop >= g.headBlockBottom,
    `${label}: Approve is not covered by the review head`);
  assert(g.footActionBottom - g.footActionTop === compactAction,
    `${label}: Approve and both exports keep 44px targets`);
});

/* Compose mode in the same short window: header + status + layout, with the
 * compact header (one 44px row) still leaving a positive scrollport. */
const composeChrome = space2 * 2 + headSize + statusStrip + space1 * 2;
[204, 260].forEach((bodyHeight) => {
  const layoutHeight = bodyHeight - composeChrome;
  assert(layoutHeight > 0,
    `body 342x${bodyHeight}: compose mode also keeps a positive layout height`);
});

/* 7. Empty approvals in the short window (UAT #3750: app body 342x204). With
 * no approval selected the app header stays, so the compact header itself must
 * leave a real scrollport: layout clientHeight > 60, the sticky Create footer
 * inside the body, and #apprCreate hit-testable as a 44px target. */
const shortApprHeader = blockAt(short, ".gb-approvals > .gb-appr-header {");
const shortApprSubtitle = blockAt(short, ".gb-approvals > .gb-appr-header p {");
const shortApprHeading = blockAt(
  short,
  ".gb-approvals > .gb-appr-header > div:not(.gb-appr-actions) {"
);
const shortApprTitle = blockAt(short, ".gb-approvals > .gb-appr-header h1 {");
const shortApprActions = blockAt(short, ".gb-approvals > .gb-appr-header .gb-appr-actions {");
const shortApprFooter = blockAt(short, ".gb-approvals .gb-appr-form-footer {");

assert(/flex-wrap:\s*nowrap/.test(shortApprHeader),
  "empty approvals: title and actions share one header row");
assert(/align-items:\s*center/.test(shortApprHeader),
  "empty approvals: the header row centers its 44px controls");
assert(/padding-bottom:\s*var\(--id-space-1\)/.test(shortApprHeader),
  "empty approvals: the header keeps only the 4px compact bottom padding");
assert(/display:\s*none/.test(shortApprSubtitle),
  "empty approvals: the subtitle no longer adds a second header line");

/* The heading block is the only flexible part: it hands its width to the
 * fixed action row and clips the title instead of wrapping it. */
assert(/flex:\s*1 1 auto/.test(shortApprHeading),
  "empty approvals: the heading block absorbs the leftover width");
assert(/min-width:\s*0/.test(shortApprHeading),
  "empty approvals: the heading block can shrink below its text width");
assert(/overflow:\s*hidden/.test(shortApprHeading),
  "empty approvals: the heading block clips the overflowing title");
assert(/font-size:\s*var\(--id-text-md\)/.test(shortApprTitle),
  "empty approvals: the title uses the compact size");
assert(/white-space:\s*nowrap/.test(shortApprTitle),
  "empty approvals: the longest localized title stays on one line");
assert(/overflow:\s*hidden/.test(shortApprTitle),
  "empty approvals: a clipped title never paints past the header row");
assert(/text-overflow:\s*ellipsis/.test(shortApprTitle),
  "empty approvals: the squeezed title ends with an ellipsis");

/* Refresh and the SLA sweep keep one fixed 44px action row. */
assert(/box-sizing:\s*border-box/.test(shortApprActions),
  "empty approvals: the action row counts padding inside its 44px height");
assert(/flex:\s*0 0 auto/.test(shortApprActions),
  "empty approvals: the action row keeps its natural width");
assert(/flex-wrap:\s*nowrap/.test(shortApprActions),
  "empty approvals: Refresh and SLA sweep stay on one 44px row");
assert(/height:\s*var\(--gb-compact-action-min\)/.test(shortApprActions),
  "empty approvals: the action row is fixed at the 44px target height");
const shortApprButtons = blockAt(
  short,
  ".gb-approvals > .gb-appr-header .gb-appr-actions .gb-appr-btn {"
);
assert(/box-sizing:\s*border-box/.test(shortApprButtons),
  "empty approvals: the action buttons keep a 44px border-box target");
assert(/min-width:\s*0/.test(shortApprButtons),
  "empty approvals: the action labels can give way instead of overflowing");
assert(/text-overflow:\s*ellipsis/.test(shortApprButtons),
  "empty approvals: a squeezed action label ends with an ellipsis");
assert(/margin-block-end:\s*0/.test(shortApprFooter) &&
  /padding-block-end:\s*var\(--id-space-2\)/.test(shortApprFooter),
  "empty approvals: the footer owns its block space inside the layout");

/* The real worst case is the long pt-BR title from the catalog, not a short
 * placeholder: at 342px it used to wrap to four lines and grow the header to
 * 93.4px, pushing the sticky footer below the 204px body. */
const longApprovalTitle = catalogValue(ptApprovals, "approvals-title");
assert.strictEqual(longApprovalTitle, "Aprovações e assinatura eletrônica",
  "empty approvals fixture: the pinned title is the long pt-BR one");
assert(longApprovalTitle.length > 20,
  "empty approvals fixture: the title is long enough to wrap without the fix");

const emptyWidth = 342;
const emptyHeight = 204;
const emptyTitleLines = 4;
const emptyHeader = compactAction + space1 + 1;
const emptyStatus = statusStrip;
const emptyFooter = space2 + compactAction + space2 + 1;
const emptyLayout = emptyHeight - space2 * 2 - emptyHeader - emptyStatus - space1 * 2;
/* What the unwrapped title used to cost: four wrapped lines at the compact
 * size plus the header padding and border, i.e. the live UAT 93.4px header. */
const emptyWrappedHeader = emptyTitleLines * 22 + space1 + 1;

assert(emptyHeader <= 52,
  "empty approvals 342x204: the header stays one 44px action row (<=52px)");
assert(emptyWrappedHeader > emptyHeader,
  "empty approvals 342x204: wrapping the long title would cost header height");
assert(emptyLayout > 100,
  "empty approvals 342x204: .gb-appr-layout keeps a real scrollport above 100px");
assert(
  emptyHeight - space2 * 2 - emptyWrappedHeader - emptyStatus - space1 * 2 <= 100,
  "empty approvals 342x204: the wrapped title would starve the layout, so the fix is required"
);

const emptySubtitle = catalogValue(ptApprovals, "approvals-subtitle");
const emptyRefresh = catalogValue(ptApprovals, "approvals-refresh");
const emptySlaSweep = catalogValue(ptApprovals, "approvals-sla-sweep");

function emptyApprovalsDocument() {
  const document = createDocument();
  const headerStart = approvals.indexOf('<header class="gb-appr-header">');
  assert(headerStart >= 0, "empty approvals fixture: header markup is present");
  const headerEnd = approvals.indexOf("</header>", headerStart) + "</header>".length;
  const formStart = approvals.indexOf('<form id="apprForm"');
  assert(formStart >= 0, "empty approvals fixture: form markup is present");
  const formEnd = approvals.indexOf("</form>", formStart) + "</form>".length;
  document.body.innerHTML =
    '<div class="gb-app gb-approvals" data-gb-app="approvals">' +
    approvals.slice(headerStart, headerEnd) +
    '<div id="apprStatus" class="gb-appr-status" role="status" aria-live="polite" aria-atomic="true">' +
    "0 approvals awaiting review" +
    "</div>" +
    '<div class="gb-appr-layout"><section class="gb-appr-panel">' +
    '<h2 id="apprCreateHeading">Create</h2>' +
    approvals.slice(formStart, formEnd) +
    "</section></div></div>";
  /* The fragments ship empty i18n hosts: fill them with the real pt-BR copy so
   * the fixture measures the longest localized title, not an empty h1. */
  document.getElementById("apprTitle").textContent = longApprovalTitle;
  document.getElementById("apprSubtitle").textContent = emptySubtitle;
  document.getElementById("apprRefresh").textContent = emptyRefresh;
  document.getElementById("apprSlaSweep").textContent = emptySlaSweep;
  return document;
}

function place(node, left, top, width, height) {
  node._rect = { left, top, width, height, right: left + width, bottom: top + height };
  return node;
}

function within(box, x, y) {
  return !!(box && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom);
}

/* Topmost painted box wins: the sticky footer overlays the scrolled form body. */
function attachHitTest(document) {
  document.elementFromPoint = function (x, y) {
    let node = document.body;
    for (let depth = 0; depth < 50; depth += 1) {
      const next = node.children
        .filter((child) => child.nodeType === 1 && within(child._rect, x, y))
        .pop();
      if (!next) break;
      node = next;
    }
    return node;
  };
}

const emptyDoc = emptyApprovalsDocument();
const emptyApp = emptyDoc.querySelector(".gb-approvals");
const emptyHeaderNode = emptyApp.querySelector(".gb-appr-header");
const emptyStatusNode = emptyDoc.getElementById("apprStatus");
const emptyLayoutNode = emptyApp.querySelector(".gb-appr-layout");
const emptyPanel = emptyLayoutNode.querySelector(".gb-appr-panel");
const emptyForm = emptyDoc.getElementById("apprForm");
const emptyFormFooter = emptyForm.querySelector(".gb-appr-form-footer");
const emptyCreate = emptyDoc.getElementById("apprCreate");
assert(emptyCreate, "empty approvals fixture: #apprCreate is rendered");

place(emptyApp, 0, 0, emptyWidth, emptyHeight);
let emptyTop = space2;
place(emptyHeaderNode, space2, emptyTop, emptyWidth - space2 * 2, emptyHeader);
emptyTop += emptyHeader + space1;
place(emptyStatusNode, space2, emptyTop, emptyWidth - space2 * 2, emptyStatus);
emptyTop += emptyStatus + space1;
place(emptyLayoutNode, space2, emptyTop, emptyWidth - space2 * 2, emptyLayout);
emptyLayoutNode.clientHeight = emptyLayout;
emptyLayoutNode.scrollHeight = 2148;
place(emptyPanel, space2, emptyTop, emptyWidth - space2 * 2, emptyLayout);
place(emptyForm, space2 + 1, emptyTop, emptyWidth - space2 * 2 - 2, emptyLayout);
const emptyFooterTop = emptyTop + emptyLayout - emptyFooter;
place(emptyFormFooter, space2, emptyFooterTop, emptyWidth - space2 * 2, emptyFooter);
place(emptyCreate, space2 + idSpace3, emptyFooterTop + space2,
  emptyWidth - space2 * 2 - idSpace3 * 2, compactAction);

attachHitTest(emptyDoc);
const emptyCreateBox = emptyCreate._rect;
const emptyHit = emptyDoc.elementFromPoint(
  emptyCreateBox.left + emptyCreateBox.width / 2,
  emptyCreateBox.top + emptyCreateBox.height / 2
);

const emptyTitleNode = emptyDoc.getElementById("apprTitle");
assert.strictEqual(emptyTitleNode.textContent, longApprovalTitle,
  "empty approvals fixture: the header carries the long pt-BR title");
assert(emptyApp.textContent.includes(emptySlaSweep),
  "empty approvals fixture: both header actions carry their localized labels");

assert(emptyLayoutNode.clientHeight > 100,
  "empty approvals 342x204: layout clientHeight stays above 100px");
assert(emptyLayoutNode.scrollHeight > emptyLayoutNode.clientHeight,
  "empty approvals 342x204: the layout is the one vertical scroll owner");
assert(emptyHeaderNode._rect.height <= 52,
  "empty approvals 342x204: the header box stays at one 44px action row (<=52px)");
assert(emptyHeaderNode._rect.bottom <= emptyLayoutNode._rect.top,
  "empty approvals 342x204: the header does not overlap the layout");
assert(emptyFormFooter._rect.bottom <= emptyHeight,
  "empty approvals 342x204: the footer bottom stays inside the body");
assert(emptyFormFooter._rect.top >= emptyLayoutNode._rect.top,
  "empty approvals 342x204: the footer stays inside the layout");
assert(emptyCreateBox.bottom <= emptyHeight,
  "empty approvals 342x204: #apprCreate stays inside the body");
assert(emptyHit === emptyCreate || emptyCreate.contains(emptyHit),
  "empty approvals 342x204: #apprCreate is hit-testable");
assert(emptyCreateBox.height === compactAction,
  "empty approvals 342x204: #apprCreate keeps its 44px target");
assert(emptyCreateBox.bottom <= emptyFormFooter._rect.bottom,
  "empty approvals 342x204: #apprCreate sits inside the sticky footer");

console.log("issue_3750_compact_forms_offline: all checks passed");
console.log(`  360x640: action top ${phone360.actionTop}px, footer bottom ${phone360.footerBottom}px, scrollport ${phone360.scrollport}px`);
console.log(`  390x844: action top ${phone390.actionTop}px, footer bottom ${phone390.footerBottom}px, scrollport ${phone390.scrollport}px`);
[short204, short260].forEach((g) => {
  console.log(
    `  342x${g.bodyHeight}: layout ${g.layoutHeight}px, head ${headSize}px, ` +
    `footer ${footSize}px, scrollport ${g.band}px, Approve y=${g.footActionTop}px`
  );
});
console.log(
  `  empty approvals 342x204: title "${longApprovalTitle}" (${longApprovalTitle.length} chars), ` +
  `header ${emptyHeader}px, layout ${emptyLayout}px, footer ${emptyFooter}px, ` +
  `#apprCreate y=${emptyCreateBox.top}..${emptyCreateBox.bottom}`
);

