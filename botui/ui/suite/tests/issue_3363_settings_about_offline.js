"use strict";

/*
 * #3363 rows 1-2 — offline regression check for the Settings drawer/profile
 * fixes and the About version resolver.
 *
 * Row 1  Settings
 *   settings/settings-nav.js:3,87,163    one drawer owner; About has no section
 *   settings/settings-actions.js:74,87   showSection/toggle delegate to it
 *   settings/partials/01_profile_security.html:10,48,71
 *                                        inline save toast, read-only username,
 *                                        removed Public Profile card
 *
 * Row 2  About
 *   about/about-inline.js:43-57,97-107   resolveVersion priority, build line,
 *                                        unknown-version fallback
 *
 * The shipped modules run in the repository's shared MiniNode DOM
 * (botui/tests/lib/mini_dom.js). No browser, server or network is used.
 *
 * Run: node botui/ui/suite/tests/issue_3363_settings_about_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
    if (condition) {
        passed += 1;
        console.log("[PASS] " + label);
    } else {
        failed += 1;
        console.error("[FAIL] " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 8); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function node(document, tag, attrs, text) {
    const element = document.createElement(tag);
    Object.keys(attrs || {}).forEach((name) => element.setAttribute(name, attrs[name]));
    if (text !== undefined) element.textContent = text;
    return element;
}

/* ── Row 1: Settings ───────────────────────────────────────────────────── */

function bootSettings() {
    const document = createDocument();

    const rail = node(document, "aside", { id: "settings-sidebar", class: "settings-sidebar" });
    const nav = node(document, "nav", { class: "settings-nav" });
    rail.appendChild(nav);

    const profileLink = node(document, "a", { href: "#profile", class: "nav-item active" });
    const securityLink = node(document, "a", { href: "#security", class: "nav-item" });
    // 00_sidebar.html:367 — About opens its own window and has no section.
    const aboutLink = node(document, "a", {
        href: "#about",
        class: "nav-item",
        "data-nav-window": "about",
    });
    nav.appendChild(profileLink);
    nav.appendChild(securityLink);
    nav.appendChild(aboutLink);
    document.body.appendChild(rail);

    const overlay = node(document, "div", {
        id: "sidebar-overlay",
        class: "sidebar-overlay",
    });
    const toggle = node(document, "button", {
        id: "mobile-menu-toggle",
        class: "mobile-menu-toggle",
        "aria-expanded": "false",
    });
    document.body.appendChild(overlay);
    document.body.appendChild(toggle);

    const profileSection = node(document, "section", {
        id: "profile-section",
        class: "settings-section active",
    });
    profileSection.appendChild(node(document, "h1", {}, "Profile Settings"));
    const securitySection = node(document, "section", {
        id: "security-section",
        class: "settings-section",
    });
    const securityHeading = node(document, "h2", {}, "Security");
    securitySection.appendChild(securityHeading);
    document.body.appendChild(profileSection);
    document.body.appendChild(securitySection);

    const replaced = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        Intl,
        innerWidth: 400,
        location: { pathname: "/settings", hash: "" },
        history: {
            replaceState(state, title, url) { replaced.push(url); },
        },
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        // settings-actions.js:25 probes the directory config at load.
        fetch() {
            return Promise.resolve({ ok: false, json() { return Promise.resolve(null); } });
        },
        matchMedia(query) {
            return { matches: sandbox.innerWidth <= 768, media: query,
                addEventListener() {}, addListener() {} };
        },
        CustomEvent: class {
            constructor(type, init) { this.type = type; this.detail = init && init.detail; }
        },
        setTimeout,
        clearTimeout,
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.dispatchEvent = function () { return true; };

    const context = vm.createContext(sandbox);
    // Real page order: settings-nav.js (index.html:97) then settings-actions.js
    // (05_admin_scripts.html:270).
    vm.runInContext(src("settings/settings-nav.js"), context, {
        filename: "settings/settings-nav.js",
    });
    vm.runInContext(src("settings/settings-actions.js"), context, {
        filename: "settings/settings-actions.js",
    });

    return {
        document, sandbox, rail, overlay, toggle,
        profileLink, securityLink, aboutLink,
        profileSection, securitySection, securityHeading,
        replaced,
    };
}

function clickThroughNav(target, boot) {
    // MiniNode supports attribute selectors but not the ^= operator used by
    // settings-nav.js's closest(".settings-nav a[href^='#']"). Return the link
    // itself so the shipped capture listener still runs for real.
    const original = target.closest;
    target.closest = function () { return this; };
    try {
        const event = {
            type: "click",
            preventDefault() { this.defaultPrevented = true; },
            stopPropagation() { this._stopped = true; },
        };
        target.dispatchEvent(event);
        return event;
    } finally {
        target.closest = original;
    }
}

function testSettings() {
    const boot = bootSettings();
    const { document, sandbox, rail, overlay, toggle } = boot;
    const drawer = sandbox.GBSettingsDrawer;

    check(drawer && typeof drawer.open === "function" &&
        typeof drawer.close === "function" && typeof drawer.toggle === "function",
        "settings-nav.js owns one GBSettingsDrawer with open/close/toggle");

    drawer.open();
    check(rail.classList.contains("open"), "opening the drawer adds .open to the rail");
    check(overlay.classList.contains("show"), "opening the drawer shows the overlay");
    check(toggle.getAttribute("aria-expanded") === "true",
        "opening the drawer sets aria-expanded=true on the toggle");
    check(rail.getAttribute("aria-hidden") === "false",
        "opening the compact drawer exposes it to assistive tech");
    check(document.body.classList.contains("gb-settings-drawer-open"),
        "opening the drawer locks the page with a body class");
    check(document.activeElement === boot.profileLink,
        "opening the drawer moves focus to the first nav item");

    drawer.close();
    check(!rail.classList.contains("open") && !overlay.classList.contains("show"),
        "closing removes .open and hides the overlay");
    check(toggle.getAttribute("aria-expanded") === "false" &&
        rail.getAttribute("aria-hidden") === "true",
        "closing restores aria-expanded=false and aria-hidden=true");
    check(!document.body.classList.contains("gb-settings-drawer-open"),
        "closing releases the page lock");

    /* Navigate to Security from the compact drawer. settings-nav.js:84-127
     * marks the section and its anchor, closes the drawer, and focuses the
     * heading. */
    drawer.open();
    const securityEvent = clickThroughNav(boot.securityLink, boot);
    check(securityEvent.defaultPrevented === true,
        "a normal nav click is handled by the capture listener");
    check(boot.securitySection.classList.contains("active") &&
        !boot.profileSection.classList.contains("active"),
        "the chosen section becomes the only active section");
    check(boot.securityLink.classList.contains("active") &&
        boot.securityLink.getAttribute("aria-current") === "page",
        "the chosen nav entry is marked active with aria-current=page");
    check(!boot.profileLink.classList.contains("active") &&
        boot.profileLink.getAttribute("aria-current") === null,
        "the previous nav entry loses its active marker");
    check(!rail.classList.contains("open") && !overlay.classList.contains("show"),
        "navigating closes the compact drawer");
    check(document.activeElement === boot.securityHeading,
        "navigating moves focus to the section heading");
    check(boot.replaced[boot.replaced.length - 1] === "#security",
        "navigating reflects the section in the URL hash");

    /* About opens a window: settings-nav.js:163-169 must not preventDefault,
     * must close the drawer, and must leave the current panel untouched. */
    drawer.open();
    const aboutEvent = clickThroughNav(boot.aboutLink, boot);
    check(!aboutEvent.defaultPrevented,
        "the About window entry lets its own inline handler run");
    check(!rail.classList.contains("open"),
        "the About window entry still closes the compact drawer");
    check(boot.securitySection.classList.contains("active") &&
        boot.securityLink.classList.contains("active"),
        "the About window entry does not blank the current panel or marker");

    /* settings-nav.js:87-89 — activate() for a section that is not mounted
     * returns without changing the panel. */
    sandbox.GBSettingsActivateSection("about", boot.aboutLink);
    check(boot.securitySection.classList.contains("active") &&
        boot.securityLink.classList.contains("active") &&
        boot.securityLink.getAttribute("aria-current") === "page",
        "activate() ignores a window-only entry and keeps the active section");

    /* settings-actions.js:74-81 — showSection on compact asks the drawer owner
     * to close with restoreFocus=false instead of toggling it back open. */
    drawer.open();
    let closeArgs = [];
    const originalClose = drawer.close;
    drawer.close = function (restoreFocus) {
        closeArgs.push(restoreFocus);
        return originalClose.call(drawer, restoreFocus);
    };
    const returned = sandbox.showSection("security", boot.securityLink);
    check(returned === false, "showSection returns false for its inline handler");
    check(closeArgs.length === 1 && closeArgs[0] === false,
        "showSection closes the drawer through GBSettingsDrawer.close(false)");
    check(!rail.classList.contains("open"),
        "showSection leaves the compact drawer closed over the panel");
    drawer.close = originalClose;

    /* settings-actions.js:86-97 — toggleSettingsSidebar delegates to the one
     * drawer implementation. */
    let toggleCalls = 0;
    const originalToggle = drawer.toggle;
    drawer.toggle = function () {
        toggleCalls += 1;
        return originalToggle.call(drawer);
    };
    check(typeof sandbox.toggleSettingsSidebar === "function",
        "toggleSettingsSidebar is exposed to the sidebar markup");
    sandbox.toggleSettingsSidebar();
    check(toggleCalls === 1 && rail.classList.contains("open"),
        "toggleSettingsSidebar opens through GBSettingsDrawer.toggle");
    sandbox.toggleSettingsSidebar();
    check(toggleCalls === 2 && !rail.classList.contains("open"),
        "toggleSettingsSidebar closes through GBSettingsDrawer.toggle");
    drawer.toggle = originalToggle;

    /* ── 01_profile_security.html ─────────────────────────────────────── */

    const profileDocument = createDocument();
    profileDocument.body.innerHTML = src("settings/partials/01_profile_security.html");
    const form = profileDocument.querySelector("form.settings-form");
    check(form && form.getAttribute("hx-put") === "/api/user/profile" &&
        form.getAttribute("hx-swap") === "none",
        "the profile form saves with hx-put /api/user/profile");

    const inline = form && form.getAttribute("hx-on::after-request");
    check(!!inline && inline.indexOf("settings-profile-saved") >= 0 &&
        inline.indexOf("showToast") >= 0,
        "the profile form carries an inline saved toast on after-request");

    let toasts = [];
    function runInline(handler, successful) {
        const win = {
            gbT(key, fallback) { return fallback; },
            showToast(message) { toasts.push(message); },
        };
        const context = vm.createContext({
            window: win,
            event: { detail: { successful: successful } },
            console: { log() {} },
        });
        vm.runInContext(handler, context, { filename: "profile-inline-handler" });
    }
    runInline(inline, true);
    check(toasts.length === 1 && toasts[0] === "Profile updated",
        "a successful profile save shows the inline 'Profile updated' toast");
    runInline(inline, false);
    check(toasts.length === 1,
        "a failed profile save does not show the success toast");

    const username = profileDocument.getElementById("profile-username");
    check(username && username.hasAttribute("readonly") &&
        username.getAttribute("aria-readonly") === "true",
        "the username field is a read-only mirror of the directory value");
    check(username && (username.getAttribute("title") || "")
        .indexOf("Managed by the Zitadel directory") >= 0,
        "the read-only username explains who owns it");

    const cards = profileDocument.querySelectorAll(".setting-card");
    const cardText = cards.map((card) => card.textContent).join("\n");
    check(cardText.indexOf("Public Profile") === -1 &&
        cardText.indexOf("Coming soon") === -1,
        "the unavailable Public Profile card is gone");
    check(profileDocument.querySelectorAll('[name="public_display_name"]').length === 0 &&
        profileDocument.querySelectorAll('[name="public_bio"]').length === 0,
        "no non-persisted public profile fields are submitted");
}

/* ── Row 2: About ──────────────────────────────────────────────────────── */

function bootAbout(options) {
    const opts = options || {};
    const document = createDocument();

    const versionEl = node(document, "div", {
        id: "about-version",
        "data-i18n": "about-version",
    });
    versionEl.textContent = "Unknown version";
    const buildEl = node(document, "div", { id: "about-build" });
    buildEl.textContent = "";
    buildEl.hidden = true;
    const nameEl = node(document, "div", { id: "about-product-name" });
    document.body.appendChild(versionEl);
    document.body.appendChild(buildEl);
    document.body.appendChild(nameEl);

    if (opts.meta) {
        const meta = node(document, "meta", {
            name: "gb-version",
            content: opts.meta,
        });
        // MiniNode reflects only a few HTML properties, not
        // HTMLMetaElement.content; the browser exposes the attribute there and
        // resolveVersion() reads meta.content.
        meta.content = opts.meta;
        document.head.appendChild(meta);
    }

    const invokeCalls = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        Intl,
        innerWidth: 1200,
        localStorage: { getItem() { return null; }, setItem() {} },
        fetch: opts.fetch || function () {
            return Promise.resolve({
                ok: true,
                json() { return Promise.resolve({}); },
            });
        },
        CustomEvent: class {
            constructor(type, init) { this.type = type; this.detail = init && init.detail; }
        },
        setTimeout,
        clearTimeout,
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.dispatchEvent = function () { return true; };

    if (opts.updateVersion !== undefined) {
        sandbox.GBUpdate = { version: opts.updateVersion };
    }
    if (opts.invokeResult !== undefined || opts.invokeRejects) {
        sandbox.__TAURI_INTERNALS__ = {
            invoke(name) {
                invokeCalls.push(name);
                if (opts.invokeRejects) return Promise.reject(new Error("no plugin"));
                return Promise.resolve(opts.invokeResult);
            },
        };
    }

    const context = vm.createContext(sandbox);
    vm.runInContext(src("about/about-inline.js"), context, {
        filename: "about/about-inline.js",
    });

    return { document, sandbox, versionEl, buildEl, invokeCalls };
}

function product(config) {
    return function () {
        return Promise.resolve({
            ok: true,
            json() { return Promise.resolve(config); },
        });
    };
}

async function aboutScenario(options, rounds) {
    const boot = bootAbout(options);
    await flush(rounds || 24);
    return boot;
}

async function testAbout() {
    /* resolveVersion() priority — meta[name=gb-version] first, then the shell
     * update module, then the packaged Tauri plugin. */
    const meta = await aboutScenario({
        fetch: product({}),
        meta: "7.7.7",
        updateVersion: "3.2.1",
        invokeResult: "2.5.0",
    });
    check(meta.versionEl.textContent === "7.7.7",
        "meta[name=gb-version] wins over GBUpdate and the packaged plugin",
        "got " + JSON.stringify(meta.versionEl.textContent));
    check(meta.invokeCalls.length === 0,
        "the packaged plugin is not consulted when the meta tag exists");
    check(!meta.versionEl.hasAttribute("data-i18n"),
        "a resolved version releases the i18n placeholder");

    const fromUpdate = await aboutScenario({
        fetch: product({}),
        updateVersion: "3.2.1",
        invokeResult: "2.5.0",
    });
    check(fromUpdate.versionEl.textContent === "3.2.1",
        "GBUpdate.version wins when the meta tag is absent",
        "got " + JSON.stringify(fromUpdate.versionEl.textContent));
    check(fromUpdate.invokeCalls.length === 0,
        "the packaged plugin is not consulted when GBUpdate reports a version");

    const fromPlugin = await aboutScenario({
        fetch: product({}),
        invokeResult: "2.5.0",
    });
    check(fromPlugin.versionEl.textContent === "2.5.0",
        "the packaged plugin version is the last non-empty source",
        "got " + JSON.stringify(fromPlugin.versionEl.textContent));
    check(fromPlugin.invokeCalls.length === 1 &&
        fromPlugin.invokeCalls[0] === "plugin:app|version",
        "the packaged plugin is asked for its app version");

    const serverManifest = await aboutScenario({
        fetch: product({ version: "1.4.0" }),
        meta: "9.9.9",
        updateVersion: "8.8.8",
    });
    check(serverManifest.versionEl.textContent === "1.4.0",
        "a usable server build-manifest version is the highest priority");

    const unknownManifest = await aboutScenario({
        fetch: product({ version: "unknown" }),
        meta: "9.9.9",
    });
    check(unknownManifest.versionEl.textContent === "9.9.9",
        "an 'unknown' manifest version falls through to the meta tag");

    /* Unknown-version fallback (about-inline.js:77-90). */
    const unknown = await aboutScenario({ fetch: product({}) });
    check(unknown.versionEl.textContent ===
        "Version unavailable — the service did not report one.",
        "with no source at all the panel says why the version is unavailable",
        "got " + JSON.stringify(unknown.versionEl.textContent));
    check(unknown.sandbox.GBAboutState.version === "" &&
        unknown.sandbox.GBAboutState.versionError === true &&
        unknown.sandbox.GBAboutState.loaded === true,
        "the unknown version is recorded as an error in GBAboutState");

    const offline = await aboutScenario({
        fetch() {
            return Promise.resolve({
                ok: false,
                status: 503,
                json() { return Promise.resolve({}); },
            });
        },
        meta: "6.6.6",
    });
    check(offline.versionEl.textContent === "6.6.6",
        "the meta tag still supplies a version when /api/product fails");
    check(offline.sandbox.GBAboutState.buildError === true,
        "a failed /api/product request is recorded as a build error");

    /* Build date / commit rendering (about-inline.js:97-107). */
    const build = await aboutScenario({
        fetch: product({
            name: "General Bots",
            build_date: "2026-01-02",
            commit: "abc1234",
        }),
    });
    check(build.buildEl.textContent === "Built 2026-01-02 · commit abc1234",
        "the build line renders both date and commit",
        "got " + JSON.stringify(build.buildEl.textContent));
    check(build.buildEl.hidden === false,
        "the build line is unhidden once it has details");

    const dateOnly = await aboutScenario({
        fetch: product({ build_date: "2026-01-02" }),
        meta: "5.5.5",
    });
    check(dateOnly.buildEl.textContent === "Built 2026-01-02",
        "the build line renders when only the date is reported");
}

(async function main() {
    try {
        testSettings();
        await testAbout();
    } catch (error) {
        failed += 1;
        console.error("[FAIL] harness crashed :: " + (error && error.stack ? error.stack : error));
    }
    console.log(passed + " passed, " + failed + " failed");
    process.exitCode = failed === 0 ? 0 : 1;
})();
