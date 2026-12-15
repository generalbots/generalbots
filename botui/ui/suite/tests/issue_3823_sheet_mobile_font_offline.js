#!/usr/bin/env node
"use strict";

/*
 * #3823 — at phone width the format row is hidden, but the More sheet still
 * listed Font family and Font size. Activating either closed the menu and then
 * focused a 0×0 original control, so no editor appeared and nothing applied.
 *
 * This drives the shipped overflow bootstrap in a tiny DOM at 390px:
 *   1. Font family opens a visible editor inside the open menu, preselects the
 *      current family, and dispatching its change applies to the range;
 *   2. the menu is still open, so Font size can be the very next command; a
 *      valid 18 applies once, an invalid size applies nothing and stays open;
 *   3. the panel fields and menu rows are 44px targets and the menu stays
 *      inside a 360/390px viewport instead of being clipped.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3823_sheet_mobile_font_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
    if (condition) {
        passed += 1;
    } else {
        failed += 1;
        console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

function closeBrace(text, openIndex) {
    let depth = 0;
    for (let i = openIndex; i < text.length; i += 1) {
        if (text[i] === "{") depth += 1;
        else if (text[i] === "}") {
            depth -= 1;
            if (depth === 0) return i;
        }
    }
    return text.length - 1;
}
function ruleBlocks(css) {
    const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const out = [];
    let i = 0;
    while (i < clean.length) {
        const open = clean.indexOf("{", i);
        if (open === -1) break;
        const end = closeBrace(clean, open);
        out.push({ selector: clean.slice(i, open).trim(), body: clean.slice(open + 1, end) });
        i = end + 1;
    }
    return out;
}
function rule(css, selector) {
    const found = ruleBlocks(css).find((item) => {
        if (item.selector === selector) return true;
        return item.selector.replace(/\s+/g, " ") === selector.replace(/\s+/g, " ");
    });
    return found ? found.body : null;
}
function has(block, pattern, label) {
    check(block !== null && pattern.test(block), label,
        block === null ? "rule not found" : "block was: " + block.replace(/\s+/g, " ").trim());
}

async function main() {
    const sheetHtml = read("botui/ui/suite/sheet/sheet.html");
    const contextCss = read("botui/ui/suite/sheet/css/04_context_menus.css");
    const commandJs = read("botui/ui/suite/js/toolbar-command.js");
    const sharedJs = read("botui/ui/suite/js/toolbar-overflow.js");
    const overflowJs = read("botui/ui/suite/sheet/sheet-inline/04_toolbar_overflow.js");

    /* ── committed markup the menu must reuse ───────────────────────────── */
    check(/id="fontFamilySelect"/.test(sheetHtml) && /<option value="Georgia, serif">/.test(sheetHtml),
        "shipped sheet.html still owns the real font-family select and options");
    check(/id="fontSizeInput"[\s\S]*?value="11"/.test(sheetHtml),
        "shipped sheet.html still owns the real font-size input");
    check(/#sheet-app \.sheet-toolbar-row-format \{ display: none !important; \}/.test(contextCss),
        "phone CSS still hides the format row (the menu must provide the editor)");

    /* ── CSS geometry: 44px panel controls and a viewport-fitted menu ───── */
    const panelEditor = rule(contextCss, ".sheet-type-panel .sheet-type-editor,\n.sheet-type-panel .sheet-type-apply,\n.sheet-type-panel .sheet-type-cancel");
    has(panelEditor, /min-height:\s*44px/, "font editor/action controls are 44px targets");
    has(panelEditor, /font-size:\s*1rem/, "font editor controls use 16px text (no iOS zoom)");

    const phone = rule(contextCss, "@media (max-width: 760px)");
    check(phone !== null, "the phone breakpoint block exists");
    if (phone) {
        has(rule(phone, ".toolbar-overflow-menu"), /max-width:\s*calc\(100vw - 16px\)/,
            "phone More menu is capped to the viewport width");
        has(rule(phone, ".toolbar-overflow-menu"), /overflow-y:\s*auto/,
            "phone More menu scrolls instead of clipping its command list");
        has(rule(phone, ".toolbar-overflow-menu"), /max-height:\s*min\(70vh, calc\(100dvh - 16px\)\)/,
            "phone More menu never grows past the reduced keyboard viewport");
        has(rule(phone, ".sheet-type-panel :is(select, input, button)"), /min-height:\s*44px/,
            "phone panel fields and buttons stay 44px");
        has(rule(phone, ".toolbar-overflow-menu .tb-overflow-item"), /min-height:\s*44px/,
            "phone More rows stay 44px");
    }

    /* ── a real DOM with the live overflow bootstrap at 390px ───────────── */
    const document = createDocument();
    const app = document.createElement("div");
    app.id = "sheet-app";
    document.body.appendChild(app);

    const mainRow = document.createElement("div");
    mainRow.className = "sheet-toolbar-row sheet-toolbar-row-main";
    mainRow._rect = { top: 0, bottom: 44, left: 16, right: 374, width: 358, height: 44 };
    mainRow.scrollWidth = 500;
    mainRow.clientWidth = 358;
    app.appendChild(mainRow);

    const center = document.createElement("div");
    center.className = "toolbar-center";
    center._rect = { top: 0, bottom: 44, left: 16, right: 374, width: 358, height: 44 };
    mainRow.appendChild(center);

    const bold = document.createElement("button");
    bold.id = "boldBtn";
    bold.textContent = "B";
    bold._rect = { top: 0, bottom: 44, left: 16, right: 60, width: 44, height: 44 };
    center.appendChild(bold);

    const formatRow = document.createElement("div");
    formatRow.className = "sheet-toolbar-row sheet-toolbar-row-format";
    app.appendChild(formatRow);

    const family = document.createElement("select");
    family.id = "fontFamilySelect";
    family.setAttribute("aria-label", "Font family");
    family.innerHTML =
        '<option value="">Default</option>' +
        '<option value="Arial, Helvetica, sans-serif">Arial</option>' +
        '<option value="Georgia, serif">Georgia</option>' +
        '<option value="\'Times New Roman\', Times, serif">Times New Roman</option>';
    family.value = "Georgia, serif";
    family._rect = { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
    formatRow.appendChild(family);

    const size = document.createElement("input");
    size.id = "fontSizeInput";
    size.setAttribute("aria-label", "Font size");
    size.value = "11";
    size._rect = { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
    formatRow.appendChild(size);

    // Stands in for the shipped bootstrap in 06_boot.js: one change per user
    // commit, applied to the range that was selected when More was opened.
    const applied = [];
    family.addEventListener("change", function () {
        applied.push({ font_family: family.value || "" });
    });
    size.addEventListener("change", function () {
        applied.push({ font_size: Number(size.value) });
    });

    const sandbox = {
        console,
        document,
        setTimeout: function (fn) { fn(); return 1; },
        clearTimeout: function () {},
        getComputedStyle: function () { return { position: "relative" }; },
        ResizeObserver: function () { this.observe = function () {}; },
        innerWidth: 390,
        innerHeight: 844,
        gbT: function (key, fallback) { return fallback; },
        gbLogError: function () {},
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.matchMedia = function (query) {
        return { matches: /max-width:\s*760px/.test(query) };
    };
    vm.createContext(sandbox);
    vm.runInContext(commandJs, sandbox, { filename: "toolbar-command.js" });
    vm.runInContext(sharedJs, sandbox, { filename: "toolbar-overflow.js" });
    vm.runInContext(overflowJs, sandbox, { filename: "04_toolbar_overflow.js" });

    const buttonOf = function (container) {
        const buttons = document.querySelectorAll(".toolbar-overflow-btn");
        return buttons.find((btn) => btn.parentNode === container) || null;
    };
    const menuOf = function (container) {
        const menus = document.querySelectorAll(".toolbar-overflow-menu");
        return menus.find((menu) => menu.__tbBtn && menu.__tbBtn.parentNode === container) || null;
    };
    const entry = function (menu, text) {
        return menu.querySelectorAll(".tb-overflow-item").find((item) => item.textContent === text) || null;
    };

    const more = buttonOf(mainRow);
    const menu = menuOf(mainRow);
    check(!!more, "the main toolbar exposes the 44px More button");
    check(!!menu, "the More button owns its overflow menu");

    if (more && menu) {
        more.click();
        check(menu.hidden === false, "More opens the menu");
        check(more.getAttribute("aria-expanded") === "true", "More reports aria-expanded=true");
        check(!!entry(menu, "Font family"), "Font family is listed in More");
        check(!!entry(menu, "Font size"), "Font size is listed in More");

        // ── Font family: visible editor, current value, applies, stays open ──
        entry(menu, "Font family").click();
        check(menu.hidden === false, "choosing Font family keeps the More menu open");
        check(more.getAttribute("aria-expanded") === "true", "Font family keeps aria-expanded=true");
        const familyPanel = menu.querySelector(".sheet-type-panel");
        check(!!familyPanel, "Font family opens a visible compact panel");
        const familyEditor = familyPanel && familyPanel.querySelector("select");
        check(!!familyEditor, "the family panel is a real select, not a hidden original");
        check(!!familyEditor && familyEditor.value === "Georgia, serif",
            "the family panel preselects the current typeface");
        check(familyEditor && familyPanel.querySelectorAll("option").length === family.querySelectorAll("option").length,
            "the family panel is populated from the real select options");

        if (familyEditor) {
            familyEditor.value = "Arial, Helvetica, sans-serif";
            familyEditor.dispatchEvent({ type: "change", target: familyEditor, preventDefault() {}, stopPropagation() {} });
        }
        check(applied.length === 1 && applied[0].font_family === "Arial, Helvetica, sans-serif",
            "choosing a family applies it to the selection", JSON.stringify(applied));
        check(menu.hidden === false, "the menu survives applying the family for the next command");

        // ── Font size: next command from the same open menu ─────────────────
        const sizeEntry = entry(menu, "Font size");
        check(!!sizeEntry, "Font size is still reachable after applying the family");
        sizeEntry.click();
        check(menu.hidden === false, "choosing Font size keeps the More menu open");
        const sizePanel = menu.querySelector(".sheet-type-panel");
        const sizeEditor = sizePanel && sizePanel.querySelector("input");
        const apply = sizePanel && sizePanel.querySelector(".sheet-type-apply");
        check(!!sizeEditor, "Font size opens a visible editable field");
        check(!!sizeEditor && sizeEditor.value === "11", "the size field starts from the current size");
        check(!!apply, "Font size panel has an explicit Apply action");

        if (sizeEditor && apply) {
            sizeEditor.value = "18";
            apply.click();
            check(applied.length === 2 && applied[1].font_size === 18,
                "Apply 18 commits exactly one font_size change", JSON.stringify(applied));
            check(menu.hidden === false, "Apply keeps the menu open for the next command");

            sizeEditor.value = "500";
            apply.click();
            check(applied.length === 2,
                "an out-of-range size is rejected without touching the range", JSON.stringify(applied));
            check(sizeEditor.getAttribute("aria-invalid") === "true",
                "an out-of-range size is marked invalid");
            check(menu.hidden === false, "a rejected size keeps the menu usable");
        }

        const cancel = sizePanel && sizePanel.querySelector(".sheet-type-cancel");
        check(!!cancel, "the panel has Cancel");
        if (cancel) {
            cancel.click();
            check(!menu.querySelector(".sheet-type-panel"), "Cancel dismisses only the editor");
            check(menu.hidden === false, "Cancel keeps the More menu open");
            check(document.activeElement === more, "Cancel returns focus to More commands");
        }

        // ── Geometry at 360 and 390: the 320px menu stays inside the frame ──
        [360, 390].forEach(function (width) {
            sandbox.innerWidth = width;
            mainRow._rect = { top: 0, bottom: 44, left: 16, right: width - 16, width: width - 32, height: 44 };
            center._rect = mainRow._rect;
            more._rect = { top: 8, bottom: 52, left: width - 60, right: width - 16, width: 44, height: 44 };
            if (!menu.hidden) more.click(); // close
            menu.offsetWidth = 320;
            more.click(); // reopen with a measured 320px menu
            const left = parseFloat(String(menu.style.left).replace("px", ""));
            check(isFinite(left) && left >= 8 && left + 320 <= width - 8,
                "at " + width + "px the More menu is not clipped (left=" + left + ")",
                "style.left=" + menu.style.left);
            check(String(menu.style.top).indexOf("px") > 0, "at " + width + "px the More menu has a top offset");
        });

        // The next command still works after all the geometry changes.
        check(menu.hidden === false, "the More menu remains open and usable after resizing");
        check(!!entry(menu, "Font family") && !!entry(menu, "Font size"),
            "both typography commands are still listed for a later edit");
    }

    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main().catch(function (error) {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
