#!/usr/bin/env node
"use strict";

/*
 * #3363 rows 3 and 4 — the phone-width shells must keep their commands.
 *
 * Row 3 (Vibe): on a 390px viewport the desktop toolbar grid is wider than the
 * window, so New Project and the tool tabs sat outside the frame. The shipped
 * compact bar (#vibeMobileBar) is the one rendered at the mobile breakpoint and
 * exposes New Project plus every labelled tool tab through a button menu.
 *
 * Row 4 (Attendant): below 768px the queue rail is an off-canvas drawer and the
 * empty conversation panel used to expose no visible control. #attendantQueueToggle
 * opens the drawer (queue + claim-next), Escape/backdrop closes it, and the empty
 * panel has its own "Open conversation queue" button.
 *
 * Everything runs offline against the committed markup, CSS and browser modules.
 * Run: node botui/ui/suite/tests/issue_3363_mobile_shell_offline.js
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

/* ── tiny CSS reading helpers ──────────────────────────────────────────── */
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
    const found = ruleBlocks(css).find((item) => item.selector === selector);
    return found ? found.body : null;
}
function has(block, pattern, label) {
    check(block !== null && pattern.test(block), label,
        block === null ? "rule not found" : "block was: " + block.replace(/\s+/g, " ").trim());
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

async function main() {
    /* ══════════ Row 3 — Vibe compact bar ══════════ */

    const vibeHtml = read("botui/ui/suite/partials/vibe.html");
    const buildJs = read("botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js");

    const barMatch = /<div class="vibe-mobile-bar"[\s\S]*?<div class="vibe-mobile-menu"[^>]*><\/div>\s*<\/div>/.exec(vibeHtml);
    const styleMatch = /<style>([\s\S]*?)<\/style>/.exec(vibeHtml);
    const scriptMatch = /<script>\s*\(function \(\) \{\s*"use strict";\s*var bar = document\.getElementById\("vibeMobileBar"\);[\s\S]*?\}\)\(\);\s*<\/script>/.exec(vibeHtml);
    check(!!barMatch, "row3: compact bar markup is present in partials/vibe.html");
    check(!!styleMatch, "row3: compact bar CSS is present in partials/vibe.html");
    check(!!scriptMatch, "row3: compact bar controller is present in partials/vibe.html");
    if (!barMatch || !styleMatch || !scriptMatch) {
        console.log(passed + " passed, " + failed + " failed");
        process.exitCode = 1;
        return;
    }
    const barMarkup = barMatch[0];
    const css = styleMatch[1];
    const controller = scriptMatch[0].replace(/^<script>/, "").replace(/<\/script>$/, "");

    // Real markup, not just ids: role, labels, menu wiring and hidden default.
    check(/id="vibeMobileBar"/.test(barMarkup) && /role="toolbar"/.test(barMarkup),
        "row3: compact bar is an ARIA toolbar");
    check(/id="vibeMobileNew"[\s\S]*?data-i18n="deploy-new-project"/.test(barMarkup),
        "row3: New Project command exists with its catalog label");
    check(/id="vibeMobileTools"/.test(barMarkup) && /aria-controls="vibeMobileMenu"/.test(barMarkup) &&
        /aria-expanded="false"/.test(barMarkup),
        "row3: Tools button owns a collapsed menu");
    check(/id="vibeMobileMenu"[\s\S]*?role="menu"[\s\S]*?\bhidden\b/.test(barMarkup),
        "row3: tool menu starts hidden");
    check(/<button[^>]*id="vibeMobileNew"/.test(barMarkup) && /<button[^>]*id="vibeMobileTools"/.test(barMarkup),
        "row3: both commands are real buttons (keyboard reachable)");

    // CSS: hidden by default, flex only inside the mobile query that covers 390.
    const mediaQuery = /@media\s*\(max-width:\s*(\d+)px\)/.exec(css);
    const breakpoint = mediaQuery ? Number(mediaQuery[1]) : NaN;
    check(breakpoint >= 390, "row3: mobile breakpoint covers a 390px viewport (got " + breakpoint + ")");
    has(rule(css, ".vibe-mobile-bar"), /display:\s*none/, "row3: compact bar is hidden above the breakpoint");
    const mobile = rule(css, "@media (max-width: " + breakpoint + "px)");
    check(mobile !== null, "row3: the 390px media query block exists");
    if (mobile) {
        has(rule(mobile, ".vibe-mobile-bar"), /display:\s*flex/, "row3: compact bar is the surface rendered at <=600px");
        has(rule(mobile, ".vibe-mobile-bar"), /position:\s*absolute[\s\S]*?bottom:\s*8px/,
            "row3: compact bar is pinned inside the window frame");
        has(rule(mobile, ".vibe-mobile-btn"), /min-height:\s*44px/, "row3: compact bar buttons keep 44px targets");
        has(rule(mobile, "#vibeShellToolbar"), /overflow-x:\s*auto/, "row3: toolbar also becomes horizontally scrollable");
        has(rule(mobile, "#vibeShellToolbar"), /overflow-y:\s*hidden/, "row3: scroll fallback does not add a vertical bar");
        has(rule(mobile, ".vibe-mobile-menu button"), /min-height:\s*44px/, "row3: menu items keep 44px targets");
        check(/\.vibe-mobile-menu\[hidden\]\s*\{\s*display:\s*none/.test(mobile),
            "row3: a closed menu is really removed from the layout");
    }

    // Real tool-tab list comes from the live toolbar builder.
    const labels = [];
    const defRe = /\[\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,\s*[^,\]]+/g;
    let m;
    while ((m = defRe.exec(buildJs)) !== null) labels.push(m[1]);
    labels.unshift("Run", "Deploy");
    check(labels.length === 14, "row3: live toolbar source defines 14 labelled tabs, got " + labels.length);
    ["New Project", "Browser", "Editor", "Canvas", "Chat", "Terminal", "Database", "Knowledge Graph",
        "Properties", "Run Logger", "Source Control", "Members", "Run", "Deploy"].forEach((label) => {
        check(labels.indexOf(label) !== -1, "row3: tool tab '" + label + "' exists in the toolbar build");
    });

    // Drive the real controller against a DOM built from the real markup.
    const doc = createDocument();
    doc.body.innerHTML = barMarkup;
    const toolbar = doc.createElement("div");
    toolbar.id = "vibeShellToolbar";
    toolbar.className = "vibe-shell-toolbar vibe-shell-tb-grid";
    doc.body.appendChild(toolbar);

    const fired = Object.create(null);
    const tabs = labels.map((label) => {
        const button = doc.createElement("button");
        button.className = "vibe-shell-tb-btn";
        button.type = "button";
        const span = doc.createElement("span");
        span.className = "vibe-shell-tb-label";
        span.textContent = label;
        button.appendChild(span);
        button.addEventListener("click", () => {
            fired[label] = (fired[label] || 0) + 1;
        });
        toolbar.appendChild(button);
        return button;
    });
    tabs[labels.indexOf("Terminal")].disabled = true;

    const sandbox = { window: null, document: doc, console, String, Object, Array, Math, Date, JSON, RegExp, Number };
    sandbox.window = sandbox;
    sandbox.gbT = (key, fallback) => fallback || key;
    vm.createContext(sandbox);
    vm.runInContext(controller, sandbox, { filename: "vibe-mobile-bar.js" });

    const newBtn = doc.getElementById("vibeMobileNew");
    const toolsBtn = doc.getElementById("vibeMobileTools");
    const menu = doc.getElementById("vibeMobileMenu");
    check(!!newBtn && !!toolsBtn && !!menu, "row3: controller resolves the shipped bar nodes");
    check(newBtn.textContent.trim() === "New Project", "row3: mobile New Project button reads New Project");

    newBtn.click();
    check(fired["New Project"] === 1, "row3: mobile New Project dispatches the live New Project command");
    check(!newBtn.getAttribute("draggable"), "row3: New Project is a plain button, not a drag target");

    toolsBtn.click();
    check(menu.hidden === false, "row3: Tools button opens the overflow menu");
    check(toolsBtn.getAttribute("aria-expanded") === "true", "row3: open menu updates aria-expanded");
    check(menu.children.length === labels.length,
        "row3: menu mirrors every labelled tool tab (got " + menu.children.length + "/" + labels.length + ")");
    const mirrored = labels.every((label, index) => {
        const item = menu.children[index];
        return item && item.tagName === "BUTTON" && item.type === "button" &&
            item.textContent.trim() === label;
    });
    check(mirrored, "row3: each mirrored command is a real button with the live label");
    const terminalIndex = labels.indexOf("Terminal");
    check(menu.children[terminalIndex].disabled === true,
        "row3: mirrored disabled state follows the live toolbar");

    // Every command is reachable by button activation (Tab + Enter), one by one.
    // A disabled tab keeps its mirrored disabled state instead of activating.
    let allReachable = true;
    labels.forEach((label, index) => {
        if (index === terminalIndex) return;
        if (menu.hidden) toolsBtn.click();
        const item = menu.children[index];
        const before = fired[label] || 0;
        item.focus();
        item.click();
        if ((fired[label] || 0) !== before + 1) allReachable = false;
        if (menu.hidden !== true) allReachable = false;
    });
    check(allReachable, "row3: every enabled menu command activates the live tab and closes the menu");

    // Keyboard Escape and pointer-outside close, with focus returned to Tools.
    if (menu.hidden) toolsBtn.click();
    doc.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {} });
    check(menu.hidden === true && toolsBtn.getAttribute("aria-expanded") === "false",
        "row3: Escape closes the tool menu");
    check(doc.activeElement === toolsBtn, "row3: Escape returns focus to the Tools button");

    if (menu.hidden) toolsBtn.click();
    doc.body.click();
    check(menu.hidden === true, "row3: clicking outside closes the tool menu");
    check(!/(dragstart|dragover|drop|mousedown|pointerdown|touchstart)/.test(controller),
        "row3: the compact bar has no pointer-drag path; commands are buttons and keys");

    /* ══════════ Row 4 — Attendant queue drawer ══════════ */

    const attendantHtml = read("botui/ui/suite/attendant/index.html");
    const attendantCss = read("botui/ui/suite/attendant/attendant-layout.css");
    const initQueue = read("botui/ui/suite/attendant/attendant-events/01_init_queue.js");

    check(attendantCss.indexOf("#3363") !== -1, "row4: attendant layout CSS is tagged with #3363");
    const atMobileEntry = ruleBlocks(attendantCss).find((item) =>
        /^@media\s*\(max-width:\s*\d+px\)/.test(item.selector) &&
        item.body.indexOf("attendant-queue-open") !== -1);
    const atBreakpoint = atMobileEntry
        ? Number(/max-width:\s*(\d+)px/.exec(atMobileEntry.selector)[1])
        : NaN;
    check(atBreakpoint >= 390, "row4: attendant drawer breakpoint covers 390px (got " + atBreakpoint + ")");

    has(rule(attendantCss, ".attendant-queue-toggle"), /display:\s*none/,
        "row4: queue toggle is hidden on the wide three-column layout");
    const atMobile = atMobileEntry ? atMobileEntry.body : null;
    check(atMobile !== null, "row4: the 390px attendant media block exists");
    if (atMobile) {
        has(rule(atMobile, ".queue-sidebar"), /position:\s*absolute/, "row4: queue rail becomes a drawer");
        has(rule(atMobile, ".queue-sidebar"), /transform:\s*translateX\(-100%\)/, "row4: closed drawer sits off-canvas");
        has(rule(atMobile, ".queue-sidebar"), /visibility:\s*hidden/, "row4: closed drawer is not focusable/visible");
        has(rule(atMobile, ".attendant-layout.attendant-queue-open .queue-sidebar"),
            /transform:\s*translateX\(0\)/, "row4: open class slides the drawer into frame");
        has(rule(atMobile, ".attendant-layout.attendant-queue-open .queue-sidebar"),
            /visibility:\s*visible/, "row4: open class makes the drawer visible");
        has(rule(atMobile, ".attendant-layout.attendant-queue-open .attendant-queue-backdrop"),
            /display:\s*block/, "row4: open class shows the backdrop");
        has(rule(atMobile, ".attendant-queue-toggle"), /display:\s*inline-flex/,
            "row4: the toggle is rendered at phone width");
        has(rule(atMobile, ".attendant-open-queue"), /display:\s*inline-flex/,
            "row4: the empty-panel picker is rendered at phone width");
        has(rule(attendantCss, ".attendant-queue-toggle"), /min-height:\s*44px/,
            "row4: drawer toggle keeps a 44px touch target");
    }

    const adoc = createDocument();
    adoc.readyState = "loading";
    adoc.cookie = "";
    adoc.body.innerHTML = attendantHtml;

    const slot = adoc.getElementById("attendantMainSlot");
    check(!!slot, "row4: console ships a main slot for the conversation panel");
    // mini_dom has no outerHTML; give this one node the browser replacement
    // semantics so attendant-templates.js injects its real markup unchanged.
    if (slot) {
        Object.defineProperty(slot, "outerHTML", {
            configurable: true,
            set(html) {
                const holder = adoc.createElement("div");
                holder.innerHTML = html;
                const node = holder.children.find((child) => child.nodeType === 1);
                if (node) slot.replaceWith(node);
            },
        });
    }

    const storage = {
        map: Object.create(null),
        getItem(key) { return this.map[key] === undefined ? null : this.map[key]; },
        setItem(key, value) { this.map[key] = String(value); },
        removeItem(key) { delete this.map[key]; },
    };
    const fetchStub = async (url) => {
        const body = String(url).indexOf("/claim-next") !== -1
            ? JSON.stringify({ status: "empty" })
            : String(url).indexOf("/attendance/queue") !== -1 ? "[]" : "{}";
        return { ok: true, status: 200, text: async () => body };
    };
    const app = {
        window: null,
        document: adoc,
        console,
        String, Object, Array, Math, Date, JSON, RegExp, Number, Promise, Headers,
        navigator: { onLine: true },
        location: { protocol: "http:", host: "localhost:3000" },
        sessionStorage: storage,
        localStorage: storage,
        setInterval: () => 1,
        clearInterval: () => {},
        setTimeout: () => 1,
        clearTimeout: () => {},
        fetch: fetchStub,
        gbT: (key, fallback) => fallback || key,
    };
    app.window = app;
    app.addEventListener = () => {};
    vm.createContext(app);
    ["botui/ui/suite/attendant/attendant-templates.js",
        "botui/ui/suite/attendant/attendant-state.js",
        "botui/ui/suite/attendant/attendant-events/03_queue_render.js",
        "botui/ui/suite/attendant/attendant-events/01_init_queue.js",
        "botui/ui/suite/attendant/attendant-queue-drawer.js"].forEach((rel) => {
        vm.runInContext(read(rel), app, { filename: path.basename(rel) });
    });

    const toggle = adoc.getElementById("attendantQueueToggle");
    const layout = adoc.querySelector(".attendant-layout");
    const queue = adoc.querySelector(".queue-sidebar");
    const claimBox = adoc.getElementById("queueClaimNext");
    const claimBtn = adoc.getElementById("claimNextBtn");
    const picker = adoc.getElementById("attendantOpenQueue");
    check(!!toggle && !!layout && !!queue, "row4: shipped drawer nodes exist");
    check(toggle.tagName === "BUTTON" && toggle.type === "button",
        "row4: queue toggle is a native button (Enter/Space reachable)");
    check(toggle.getAttribute("aria-controls") === "conversationList" &&
        toggle.getAttribute("aria-expanded") === "false",
        "row4: queue toggle declares the queue it owns and starts collapsed");
    check(layout.contains(queue) && queue.contains(adoc.getElementById("conversationList")),
        "row4: the conversation list lives inside the drawer");
    check(claimBox !== null && queue.contains(claimBox),
        "row4: claim-next is inside the queue drawer");
    check(claimBtn.tagName === "BUTTON" && claimBtn.type === "button",
        "row4: claim-next is a real button");
    check(claimBtn.getAttribute("aria-keyshortcuts") === "N",
        "row4: claim-next advertises its N shortcut");
    const claimLabel = claimBtn.querySelector('span[data-i18n="attendant-claim-next"]');
    check(!!claimLabel && claimLabel.textContent.trim() === "Claim next",
        "row4: claim-next carries its catalog label");
    check(picker !== null && picker.tagName === "BUTTON" && picker.type === "button" &&
        /attendant-open-queue/.test(picker.className),
        "row4: the empty conversation panel owns an Open conversation queue button");
    check(adoc.getElementById("noConversation").contains(picker),
        "row4: the empty-panel picker is inside the empty state, not off-screen");
    check(/event\.key\s*!==\s*"n"\s*&&\s*event\.key\s*!==\s*"N"/.test(initQueue) &&
        initQueue.indexOf("void claimNextConversation()") !== -1,
        "row4: source wires the N key to claim-next");
    check(/claimNextButton\.addEventListener\("click",\s*\(\)\s*=>\s*claimNextConversation\(\)\)/.test(initQueue),
        "row4: source wires the claim-next button click");

    check(typeof app.AttendantQueueToggle === "function", "row4: drawer module exposes AttendantQueueToggle");

    // Unjoined console: the claim-next block is hidden until an attendant joins.
    check(claimBox.hidden === true, "row4: claim-next stays hidden before joining");

    vm.runInContext('attendantJoined = true; currentAttendantId = "agent-1"; updateClaimNextButton();', app);
    check(claimBox.hidden === false, "row4: joining reveals claim-next in the drawer");
    check(claimBtn.disabled === false, "row4: claim-next becomes operable after joining");

    vm.runInContext("setupEventListeners();", app);
    adoc.body.dispatchEvent({
        type: "keydown",
        key: "n",
        target: adoc.body,
        preventDefault() { this.defaultPrevented = true; },
    });
    const claimState = adoc.getElementById("claimNextState");
    check(/Claiming the next conversation/.test(claimState.textContent),
        "row4: the N key starts a claim immediately");
    check(claimBtn.getAttribute("aria-busy") === "true",
        "row4: claim-next reports its busy state while the call runs");
    await flush(30);
    check(/No conversations are waiting/.test(claimState.textContent),
        "row4: the claim completes and reports the empty queue in the drawer",
        "state was: " + claimState.textContent);
    check(claimBtn.getAttribute("aria-busy") === "false" && claimBtn.disabled === false,
        "row4: claim-next returns to an operable state");

    // Drawer mechanics on the shipped module.
    check(!layout.classList.contains("attendant-queue-open"), "row4: drawer starts collapsed");
    toggle.click();
    check(layout.classList.contains("attendant-queue-open"), "row4: tapping the queue toggle opens the drawer");
    check(toggle.getAttribute("aria-expanded") === "true", "row4: opening updates aria-expanded");
    const backdrop = layout.querySelector(".attendant-queue-backdrop");
    check(!!backdrop && backdrop.hidden === false, "row4: opening creates and shows the backdrop");
    check(adoc.activeElement && queue.contains(adoc.activeElement),
        "row4: opening moves focus into the drawer (keyboard path)");

    adoc.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {} });
    check(!layout.classList.contains("attendant-queue-open"), "row4: Escape closes the drawer");
    check(toggle.getAttribute("aria-expanded") === "false", "row4: closing resets aria-expanded");
    check(backdrop.hidden === true, "row4: closing hides the backdrop");
    check(adoc.activeElement === toggle, "row4: Escape returns focus to the queue toggle");

    // The empty screen is not control-less: its picker opens the same drawer.
    picker.click();
    check(layout.classList.contains("attendant-queue-open"),
        "row4: the empty-panel picker opens the queue drawer");
    const reopened = layout.querySelector(".attendant-queue-backdrop");
    reopened.click();
    check(!layout.classList.contains("attendant-queue-open"),
        "row4: clicking the backdrop closes the drawer");
    check(toggle.getAttribute("aria-expanded") === "false",
        "row4: backdrop close resets aria-expanded");

    check(app.AttendantQueueToggle(true) === true && layout.classList.contains("attendant-queue-open"),
        "row4: the exported toggle opens the drawer programmatically");
    app.AttendantQueueToggle(false);
    check(!layout.classList.contains("attendant-queue-open"),
        "row4: the exported toggle closes the drawer programmatically");

    console.log(passed + " passed, " + failed + " failed");
    process.exitCode = failed ? 1 : 0;
}

main().catch((error) => {
    console.error("FAIL harness crashed: " + (error && error.stack ? error.stack : error));
    console.log(passed + " passed, " + (failed + 1) + " failed");
    process.exitCode = 1;
});
