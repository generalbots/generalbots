#!/usr/bin/env node
"use strict";

/*
 * #3758 — the XRM New-record menu clipped Account at 320x340 and left only
 * Lead reachable at 320x240. This offline contract pins the placement fix:
 *   1. the menu is an app-level overlay (outside the 44px trigger wrapper);
 *   2. it flips above the trigger when that side has more room;
 *   3. it becomes a sheet with one vertical scroller when neither side fits
 *      two full 44px actions;
 *   4. every one of the five items can be scrolled into a positive visible
 *      area inside the XRM window at 320x240 and 320x340;
 *   5. labels keep their 44px target and stay focus-visible, Escape returns
 *      focus to the trigger, and resize listeners are detached on close.
 *
 * Run: node botui/ui/suite/tests/issue_3758_xrm_new_menu_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const css = read("xrm/xrm-crud.css");
const menuJs = read("xrm/xrm-new-menu.js");
const html = read("xrm/xrm.html");
const mainJs = read("xrm/xrm.js");
const workspaceJs = read("xrm/xrm-workspace.js");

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

const hostRule = blockAt(css, ".xrm-new-host {");
const dropdownRule = blockAt(css, ".xrm-new-dropdown {");
const sheetRule = blockAt(css, ".xrm-new-dropdown.xrm-new-dropdown--sheet {");
const itemRule = blockAt(css, ".xrm-new-dropdown button {");
const focusRule = blockAt(css, ".xrm-new-dropdown button:focus-visible {");

/* 1. App-level overlay: the host fills the app content, not the trigger. */
assert(/position:\s*absolute/.test(hostRule), "menu host is positioned inside the app");
assert(/inset:\s*0/.test(hostRule), "menu host fills the usable app content");
assert(/pointer-events:\s*none/.test(hostRule), "the host never blocks the app");
assert(/position:\s*absolute/.test(dropdownRule), "the menu is positioned by geometry, not by the trigger wrapper");
assert(!/right:\s*0/.test(dropdownRule) && !/top:\s*calc\(100%/.test(dropdownRule),
    "the old trigger-anchored CSS offsets are gone");

/* 2. One vertical scroll owner with an explicit room budget. */
assert(/box-sizing:\s*border-box/.test(dropdownRule), "the menu includes its border in the room budget");
assert(/max-block-size:\s*var\(--xrm-menu-room/.test(dropdownRule),
    "the menu height follows the measured room");
assert(sheetRule.trim().length > 0, "sheet mode has its own rule");
assert(!/max-height:\s*\d+(?:\.\d+)?(?:px|vh|dvh)\s*;/.test(dropdownRule + sheetRule),
    "no fixed height can clip the sheet");
assert(/overflow-y:\s*auto/.test(dropdownRule), "the menu owns the vertical scroll");
assert(/overscroll-behavior:\s*contain/.test(dropdownRule), "a menu pan does not scroll the page behind it");
assert(!/overflow:\s*hidden/.test(dropdownRule), "the menu is not clipped with overflow hidden");
assert(/pointer-events:\s*auto/.test(dropdownRule), "the menu itself stays interactive");

/* 3. 44px targets and unclipped labels. */
assert(/flex:\s*0\s+0\s+auto/.test(itemRule), "rows keep their natural height inside the scroller");
assert(/min-block-size:\s*44px/.test(itemRule), "every row keeps the 44px touch target");
assert(!/(^|\s)height:\s*\d+px/.test(itemRule), "rows are not fixed to a clipped height");
assert(/white-space:\s*normal/.test(itemRule), "labels wrap instead of clipping");
assert(/overflow-wrap:\s*anywhere/.test(itemRule), "long labels cannot overflow the row");
assert(/box-shadow:\s*var\(--id-focus\)/.test(focusRule), "focused rows use the design-system focus ring");
assert(/outline:\s*none/.test(focusRule), "focus is not doubled by an outline");

/* 4. HTML: one dropdown, hosted outside the trigger wrapper, five actions. */
const hostMatches = html.match(/id="xrm-new-host"/g) || [];
const menuMatches = html.match(/id="xrm-new-dropdown"/g) || [];
assert.strictEqual(hostMatches.length, 1, "exactly one menu host exists");
assert.strictEqual(menuMatches.length, 1, "exactly one menu exists");
assert(/aria-controls="xrm-new-dropdown"/.test(html), "the trigger points at the menu");
assert(/role="menu"/.test(html), "the dropdown exposes menu semantics");
const actions = ["lead", "deal", "opportunity", "contact", "account"];
actions.forEach((name) => {
    assert(new RegExp(`data-create="${name}"`).test(html), `missing the ${name} action`);
});
assert.strictEqual((html.match(/role="menuitem"/g) || []).length, 5, "all five rows are menu items");
const hostStart = html.indexOf('id="xrm-new-host"');
const menuStart = html.indexOf('id="xrm-new-dropdown"');
assert(hostStart > 0 && menuStart > hostStart, "the dropdown lives inside the app-level host");
assert(menuStart > html.indexOf("</header>"), "the dropdown is outside the header (and its trigger wrapper)");
assert(/xrm\/xrm-new-menu\.js\?v=1/.test(html), "the placement module is cache-busted");
assert(/xrm-crud\.css\?v=3/.test(html), "the menu CSS is cache-busted");
assert(/xrm\.js\?v=11/.test(html) && /xrm-workspace\.js\?v=2/.test(html),
    "the modal/focus helpers are cache-busted");

/* 5. Runtime geometry is pure and executable offline. */
const fakeWindow = {
    innerWidth: 320,
    innerHeight: 240,
    visualViewport: null,
    setTimeout,
    clearTimeout,
    requestAnimationFrame(callback) { callback(); return 1; },
    cancelAnimationFrame() {}
};
const context = {
    window: fakeWindow,
    document: {
        querySelector() { return null; },
        getElementById() { return null; },
        addEventListener() {},
        removeEventListener() {}
    },
    console
};
vm.createContext(context);
vm.runInContext(menuJs, context);
const geo = fakeWindow.XrmNewMenu;
assert(geo && typeof geo.computeLayout === "function", "computeLayout is exported for testing");

const ITEM = 44;
const COUNT = 5;

function itemReach(layout, index) {
    const menuHeight = Math.min(layout.itemCount * layout.itemHeight, layout.maxHeight);
    const menuBottom = layout.top + menuHeight;
    const scrollMax = Math.max(0, layout.itemCount * layout.itemHeight - menuHeight);
    const scrollTop = Math.min(Math.max(0, index * layout.itemHeight), scrollMax);
    const itemTop = layout.top + index * layout.itemHeight - scrollTop;
    const itemBottom = itemTop + layout.itemHeight;
    return {
        menuHeight,
        menuBottom,
        scrollMax,
        scrollTop,
        itemTop,
        itemBottom,
        visible: Math.max(0, Math.min(itemBottom, menuBottom) - Math.max(itemTop, layout.top))
    };
}

function assertReachable(label, layout, bounds) {
    assert(layout.room > 0, `${label}: the menu has a positive room budget`);
    assert(layout.width > 0, `${label}: the menu has a positive width`);
    assert(layout.left >= bounds.left && layout.left + layout.width <= bounds.right + 0.5,
        `${label}: the menu stays horizontally inside the window content`);
    assert(layout.top >= bounds.top && layout.top < bounds.bottom,
        `${label}: the menu starts inside the window content`);
    const menuHeight = Math.min(layout.itemCount * layout.itemHeight, layout.maxHeight);
    assert(layout.top + menuHeight <= bounds.bottom + 0.5,
        `${label}: the menu bottom never leaves the window content`);
    const scrollMax = Math.max(0, layout.itemCount * layout.itemHeight - menuHeight);

    for (let i = 0; i < COUNT; i += 1) {
        const reach = itemReach(layout, i);
        assert.strictEqual(reach.scrollMax, scrollMax, `${label}: item ${i} shares one scroller`);
        assert(reach.visible > 0, `${label}: item ${i} has a positive visible area after scrolling`);
        assert(reach.itemTop >= layout.top - 0.5 && reach.itemBottom <= layout.top + menuHeight + 0.5,
            `${label}: item ${i} is fully inside the menu once scrolled`);
        assert(reach.itemTop >= bounds.top && reach.itemBottom <= bounds.bottom + 0.5,
            `${label}: item ${i} is inside the visible window content`);
    }
    return scrollMax;
}

/* 320x240 — the deployed reproduction: body x=59 y=79 w=318 h=178; the New
   trigger sits at the header's second row, menu top was y=192. */
const phoneShort = { left: 59, top: 79, right: 377, bottom: 257, width: 318, height: 178 };
const triggerShort = { left: 300, top: 144, right: 344, bottom: 188, width: 44, height: 44 };
const shortLayout = geo.computeLayout(triggerShort, phoneShort, { itemCount: COUNT, itemHeight: ITEM });
assert.strictEqual(shortLayout.mode, "sheet",
    "320x240: neither side fits two actions, so the menu becomes a sheet");
const shortScroll = assertReachable("320x240", shortLayout, phoneShort);
assert(shortScroll > 0, "320x240: the five-row menu scrolls because it is taller than the screen");
assert(shortLayout.top + shortLayout.maxHeight <= phoneShort.bottom + 0.5,
    "320x240: the sheet is bounded by the 178px content area, not the browser height");

/* 320x340 — the deployed reproduction: the same header, but a 278px body.
   There is room below for more than two actions, so the menu flips below and
   scrolls; Account is reachable instead of ending at y=413 outside the body. */
const phoneTall = { left: 59, top: 79, right: 377, bottom: 357, width: 318, height: 278 };
const triggerTall = { left: 300, top: 144, right: 344, bottom: 188, width: 44, height: 44 };
const tallLayout = geo.computeLayout(triggerTall, phoneTall, { itemCount: COUNT, itemHeight: ITEM });
assert.strictEqual(tallLayout.mode, "below", "320x340: the anchored menu opens below the trigger");
assert(tallLayout.top >= triggerTall.bottom, "320x340: the menu starts under the trigger");
const tallScroll = assertReachable("320x340", tallLayout, phoneTall);
assert(tallScroll > 0, "320x340: the menu scrolls the remaining rows into view");
assert.strictEqual(itemReach(tallLayout, 4).visible, 44,
    "320x340: Account reaches a full 44px visible area after scrolling");

/* Trigger near the bottom: flip above instead of opening off-screen. */
const triggerBottom = { left: 300, top: 300, right: 344, bottom: 344, width: 44, height: 44 };
const flipped = geo.computeLayout(triggerBottom, phoneTall, { itemCount: COUNT, itemHeight: ITEM });
assert.strictEqual(flipped.mode, "above", "a low trigger flips the menu above itself");
assert(flipped.top + flipped.maxHeight <= triggerBottom.top,
    "the flipped menu stays above the trigger");
assert(flipped.top >= phoneTall.top, "the flipped menu stays inside the window content");
assertReachable("320x340 flipped", flipped, phoneTall);
assert.strictEqual(geo.computeLayout({ left: 10, top: 10, right: 54, bottom: 54, width: 44, height: 44 },
    { left: 0, top: 0, right: 320, bottom: 240, width: 320, height: 240 },
    { itemCount: COUNT, itemHeight: ITEM }).mode, "below",
    "a top trigger keeps the menu below");

/* Wide desktop: the natural five-row height fits, so no scroll is needed. */
const wide = { left: 40, top: 40, right: 1240, bottom: 840, width: 1200, height: 800 };
const wideLayout = geo.computeLayout({ left: 1100, top: 60, right: 1144, bottom: 104, width: 44, height: 44 },
    wide, { itemCount: COUNT, itemHeight: ITEM });
assert.strictEqual(wideLayout.mode, "below", "a wide desktop keeps the anchored menu");
assert.strictEqual(assertReachable("wide", wideLayout, wide), 0,
    "a wide desktop fits all five rows without scrolling");

/* 6. Keyboard, dismissal, resize and focus-return contract. */
assert(/visualViewport/.test(menuJs), "the menu reads the visual viewport");
assert(/"resize", schedulePlace/.test(menuJs),
    "a viewport resize recomputes the geometry");
assert(/"scroll", schedulePlace/.test(menuJs),
    "a keyboard scroll recomputes the geometry");
assert(/orientationchange/.test(menuJs), "orientation changes recompute the geometry");
assert(/ResizeObserver/.test(menuJs) && /observer\.observe\(host\)/.test(menuJs),
    "the desktop window resize grip recomputes the geometry");
assert(/gb-window-close/.test(menuJs) && /function destroy\(/.test(menuJs),
    "window close detaches the resize/focus listeners");
assert(/removeEventListener/.test(menuJs), "listeners are actually removed");
assert(/event\.key === "Escape"[\s\S]*?restoreFocus:\s*true/.test(menuJs),
    "Escape closes the menu and restores focus");
assert(/ArrowDown/.test(menuJs) && /ArrowUp/.test(menuJs), "keyboard arrows move between rows");
assert(/scrollTop/.test(menuJs) && /clientHeight/.test(menuJs),
    "the focused row is scrolled into the menu viewport");
assert(/pointerdown/.test(menuJs) && /pointermove/.test(menuJs) && /panned/.test(menuJs),
    "a vertical pan does not activate a row");
assert(/aria-expanded/.test(menuJs), "the trigger exposes its expanded state");
assert(/__xrmNewMenuReturnFocus/.test(menuJs) && /__xrmNewMenuReturnFocus/.test(mainJs),
    "dismissing the opened form returns focus to the New trigger");
assert(/returnFocus\.isConnected\) returnFocus\.focus\(\)/.test(mainJs),
    "focus return is a real focus call");
assert(/XrmNewMenu\.close\(\{ restoreFocus: true \}\)/.test(workspaceJs),
    "the workspace Escape path uses the same close/focus helper");

console.log("issue_3758_xrm_new_menu_offline: all checks passed");
console.log(`  320x240: ${shortLayout.mode} room=${shortLayout.room}px scroll=${shortScroll}px, every item visible when scrolled`);
console.log(`  320x340: ${tallLayout.mode} room=${tallLayout.room}px scroll=${tallScroll}px, Account reaches ${itemReach(tallLayout, 4).visible}px`);
console.log(`  320x340 low trigger: ${flipped.mode} room=${flipped.room}px, stays inside the content`);
console.log(`  wide: ${wideLayout.mode} room=${wideLayout.room}px, no scroll required`);
