#!/usr/bin/env node
"use strict";

/*
 * #3740 — the XRM stage-move confirmation panel must stay usable on short
 * screens (360x280 / 360x240). The old bottom sheet had a fixed 88vh height
 * with an inner scrolling body: the header and the action row overflowed the
 * sheet, so Cancel fell outside the hit area.
 *
 * This offline contract pins the layout fix:
 *   1. one vertical scroll owner (the sheet), natural-height sections;
 *   2. no fixed max-height that clips the actions;
 *   3. actions wrap and stay sticky/adjacent at the bottom edge;
 *   4. every touch target is at least 44px and the stage selector stays 36px;
 *   5. the sheet recomputes on visualViewport resize / orientation change;
 *   6. selection and validation survive; a rejected preview keeps Move off;
 *   7. Cancel returns focus to the originating card.
 *
 * Run: node botui/ui/suite/tests/issue_3740_xrm_mobile_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const css = read("xrm/xrm-pipeline-partials/03_stage_move.css");
const panel = read("xrm/xrm-pipeline-move-panel.js");
const html = read("xrm/xrm.html");

/* Extract the body of a CSS block so assertions never match a sibling rule. */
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

const mobile = blockAt(css, "@media (max-width: 767px)");
const mobilePanel = blockAt(mobile, ".xrm-stage-panel {");
const mobileHead = blockAt(mobile, ".xrm-stage-panel .xrm-stage-panel-head {");
const mobileHeadFoot = blockAt(mobile, ".xrm-stage-panel .xrm-stage-panel-head,");
const mobileBody = blockAt(mobile, ".xrm-stage-panel .xrm-stage-panel-body {");
const mobileFoot = blockAt(mobile, ".xrm-stage-panel .xrm-stage-panel-foot {", 2);
const mobileTargets = blockAt(mobile, ".xrm-stage-panel-close,");
const shortPanel = blockAt(css, ".xrm-stage-panel.xrm-stage-panel-short {");
const shortBody = blockAt(css, ".xrm-stage-panel.xrm-stage-panel-short .xrm-stage-panel-body {");
const selectRule = blockAt(css, ".xrm-stage-select {");
const footRule = blockAt(css, ".xrm-stage-panel-foot {");
const actionsRule = blockAt(css, ".xrm-stage-panel-actions {");

/* 1. One scroll owner: the sheet scrolls, the body does not. */
assert(/overflow-y:\s*auto/.test(mobilePanel), "the mobile sheet owns the vertical scroll");
assert(/max-height:\s*var\(--xrm-stage-panel-max-h/.test(mobilePanel),
    "the mobile sheet height comes from the computed viewport variable");
assert(/flex:\s*0 0 auto/.test(mobileBody) && /overflow:\s*visible/.test(mobileBody),
    "the mobile body keeps its natural height instead of a nested scroller");
assert(!/overflow-y:\s*auto/.test(mobileBody), "the body is not a second scroll owner");
assert(/position:\s*sticky/.test(mobileHeadFoot) && /top:\s*0/.test(mobileHead),
    "the mobile header stays reachable while the sheet scrolls");
assert(/position:\s*sticky/.test(mobileHeadFoot) && /bottom:\s*0/.test(mobileFoot),
    "the action footer stays reachable at the bottom edge");
assert(/overflow-y:\s*auto/.test(shortPanel), "the short-viewport sheet is also one scroll owner");
assert(/max-height:\s*var\(--xrm-stage-panel-max-h/.test(shortPanel),
    "the short-viewport sheet uses the visualViewport max-height");
assert(/flex:\s*0 0 auto/.test(shortBody) && /overflow:\s*visible/.test(shortBody),
    "the short-viewport body never scrolls on its own");

/* 2. No fixed max-height clipping the actions. */
const fixedHeight = /max-height:\s*\d+(?:\.\d+)?(?:px|vh|dvh|rem)\s*;/;
assert(!fixedHeight.test(mobilePanel), "the mobile sheet has no fixed px/vh max-height");
assert(!fixedHeight.test(shortPanel), "the short sheet has no fixed px/vh max-height");

/* 3. Actions wrap into rows and always belong to the visible footer. */
assert(/flex-wrap:\s*wrap/.test(actionsRule), "the panel actions may wrap");
assert(/flex-wrap:\s*wrap/.test(mobile), "the mobile actions wrap instead of stacking off-screen");
assert(!/column-reverse/.test(mobile), "the mobile actions are not a tall column");
assert(/flex:\s*1 1 128px/.test(mobile), "each action keeps a wrap width on a short sheet");
assert(/flex:\s*0 0 auto/.test(footRule), "the footer keeps its natural height");

/* 4. Touch targets: 44px actions/close, 36px stage selector. */
assert(/min-width:\s*44px/.test(mobileTargets) && /min-height:\s*44px/.test(mobileTargets),
    "Close/Cancel/Move are at least 44px on touch screens");
assert(/min-height:\s*36px/.test(selectRule) && /flex:\s*0 0 auto/.test(selectRule),
    "the 36px stage selector keeps its height and stays reachable");

/* 5. Recompute on visualViewport resize and orientation change. */
assert(/window\.visualViewport/.test(panel), "the panel reads visualViewport");
assert(/visualViewport\.addEventListener\('resize', scheduleFit\)/.test(panel),
    "a visualViewport resize recomputes the sheet");
assert(/visualViewport\.addEventListener\('scroll', scheduleFit\)/.test(panel),
    "keyboard scroll also recomputes the sheet");
assert(/window\.addEventListener\('resize', scheduleFit\)/.test(panel),
    "window resize recomputes the sheet");
assert(/window\.addEventListener\('orientationchange'/.test(panel),
    "orientation change recomputes after the viewport settles");
assert(/setProperty\('--xrm-stage-panel-max-h'/.test(panel) &&
    /setProperty\('--xrm-stage-panel-bottom'/.test(panel),
    "the sheet writes its max-height and bottom offset from the viewport");
assert(/xrm-stage-panel-short/.test(panel) && /X\.fitPanel = fitPanel/.test(panel),
    "the short layout is applied and can be re-run");

/* 5b. Execute fitPanel() against a stubbed visualViewport and watch it recompute. */
const panelClasses = new Set();
const styleProps = {};
const viewportHandlers = {};
const fakeWindow = {
    innerHeight: 280,
    visualViewport: {
        height: 280,
        offsetTop: 0,
        addEventListener(type, handler) { viewportHandlers[type] = handler; }
    },
    addEventListener() {},
    requestAnimationFrame(callback) { callback(); return 0; },
    setTimeout(callback) { callback(); return 0; }
};
const fakePanel = {
    hidden: false,
    style: { setProperty(name, value) { styleProps[name] = value; } },
    classList: {
        toggle(name, on) { if (on) panelClasses.add(name); else panelClasses.delete(name); },
        add(name) { panelClasses.add(name); },
        remove(name) { panelClasses.delete(name); }
    }
};
const context = {
    window: fakeWindow,
    document: { getElementById: (id) => (id === "xrm-stage-panel" ? fakePanel : null) },
    console
};
vm.createContext(context);
vm.runInContext(panel, context);
const runtime = fakeWindow.XrmStageMove;
assert.strictEqual(typeof runtime.fitPanel, "function", "fitPanel is exported at runtime");

runtime.fitPanel();
assert.strictEqual(styleProps["--xrm-stage-panel-max-h"], "272px",
    "360x280 viewport leaves a 272px sheet, not a clipped 88vh box");
assert(panelClasses.has("xrm-stage-panel-short"), "280px tall viewport uses the short layout");

fakeWindow.innerHeight = 844;
fakeWindow.visualViewport.height = 844;
viewportHandlers.resize();
assert.strictEqual(styleProps["--xrm-stage-panel-max-h"], "836px",
    "a visualViewport resize recomputes the sheet height");
assert(!panelClasses.has("xrm-stage-panel-short"), "the short layout clears on a tall viewport");

fakeWindow.visualViewport.height = 360;
fakeWindow.visualViewport.offsetTop = 40;
fakeWindow.innerHeight = 400;
viewportHandlers.resize();
assert.strictEqual(styleProps["--xrm-stage-panel-max-h"], "352px",
    "rotation with a keyboard inset still sizes the sheet to the visible area");
assert.strictEqual(styleProps["--xrm-stage-panel-bottom"], "0px",
    "the bottom offset follows the visual viewport");

/* 6. Selection and validation survive a reopen / recompute. */
assert(/selectOptions\(from, preferred\)/.test(panel) && /select\.value = target/.test(panel),
    "the chosen stage is retained when the panel reopens");
assert(/openPanel\(activeCard, select \? select\.value : ''\)/.test(panel),
    "a locale reopen carries the current selection");
assert(/confirm\.disabled = blocked/.test(panel) && /missing_fields/.test(panel) &&
    /same_stage/.test(panel), "a rejected/missing-field preview cannot enable Move");
assert(/if \(!activeCard \|\| !stage \|\| !preview \|\| !preview\.can_move\) return;/.test(panel),
    "confirmMove refuses a preview that cannot move");

/* 7. Cancel returns focus to the originating card. */
assert(/if \(card && card\.isConnected\) target = card;/.test(panel),
    "Cancel targets the originating card");
assert(/target\.focus\(\)/.test(panel), "Cancel actually restores focus");

/* 8. Cache-busted assets ship the new layout. */
assert(/xrm-pipeline\.css\?v=3/.test(html), "the stage-move CSS is cache-busted");
assert(/xrm-pipeline-move-panel\.js\?v=2/.test(html), "the panel JS is cache-busted");

console.log("issue_3740_xrm_mobile_offline: all checks passed (single scroll owner, sticky wrapping actions, 44px targets, visualViewport recompute, focus return)");
