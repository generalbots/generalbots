#!/usr/bin/env node
"use strict";

/*
 * #4153 — Mobile Mail opened from the launcher showed the window frame and a
 * brief spinner, then an empty body while the shared status still said Ready.
 *
 * Mail is injected as a desktop fragment after DOMContentLoaded. Three
 * shipped behaviours produced the blank/Ready pair:
 *   1. 12_mail_ui.js initialised only on DOMContentLoaded, so the launcher
 *      path never applied the mobile drawer, account list or view bindings;
 *   2. mail-templates.js captured #mail-list at script load, before
 *      mail-layout.js created it, so the initial 401/error guard never ran;
 *   3. the inbox request had no owner for its outcome: a request that never
 *      settled left the loading pane emptier and the window status Ready.
 *
 * The shipped 00d_mail_boot.js now awaits the session probe, renders
 * loading, requests the inbox, and upgrades the status to Ready only when the
 * list holds rows, an empty state or an actionable error. This test drives
 * that module with a MiniNode document and a controllable session, HTMX and
 * timers: no browser, server or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4153_mail_mobile_loading_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const SUITE = "botui/ui/suite";
const PAGE = read(SUITE + "/mail/mail.html");
const NO_SCRIPTS = PAGE.replace(/<script[\s\S]*?<\/script>/gi, "");

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
}
async function flush(rounds) {
    for (let i = 0; i < (rounds || 16); i += 1) await Promise.resolve();
}

/* ── shipped wiring ─────────────────────────────────────────────────── */
function shippedWiring() {
    const bootAt = PAGE.indexOf("00d_mail_boot.js");
    const templatesAt = PAGE.indexOf("mail-templates.js");
    const layoutAt = PAGE.indexOf("mail-layout.js");
    check(bootAt !== -1, "mail.html loads the Mail boot module");
    check(bootAt < templatesAt && bootAt < layoutAt,
        "the boot module loads before the template/layout owners");
    check(/05_init_extras\.js\?v=\d+/.test(PAGE), "mail.html loads the init module");

    const templates = read(SUITE + "/mail/mail-templates.js");
    check(/__gbMailSwapGuard/.test(templates),
        "the template module owns the swap guard through a document listener");
    check(!/var mailList = document\.getElementById\("mail-list"\)/.test(templates),
        "the template module no longer captures #mail-list before layout");
    check(/detail\.target\.id !== "mail-list"/.test(templates),
        "the guard resolves its target when the request happens");

    const ui = read(SUITE + "/mail/modules/12_mail_ui.js");
    check(/function mount\(\)/.test(ui) && /mount: mount/.test(ui),
        "the Mail UI exposes an idempotent mount()");
    check(/document\.readyState === "loading"[\s\S]*else \{[\s\S]*mount\(\)/.test(ui),
        "the Mail UI mounts immediately when the fragment is injected late");

    const init = read(SUITE + "/mail/modules/05_init_extras.js");
    check(/GBMailBoot[\s\S]*\.start\(\)/.test(init),
        "initMail delegates the first inbox load to the boot module");

    const boot = read(SUITE + "/mail/modules/00d_mail_boot.js");
    check(/mailSessionReady/.test(boot), "the boot waits for the session probe");
    check(/LOAD_TIMEOUT_MS/.test(boot), "the boot owns a request timeout");
    check(/data-mail-boot-error/.test(boot) && /action-retry/.test(boot),
        "the boot renders an actionable error with Retry");
    check(/state: "ready"/.test(boot) && /state: "loading"/.test(boot),
        "the boot reports loading and ready explicitly");
}

/* ── reused copy must resolve in every shipped catalogue ────────────── */
function reusedCopy() {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = [
        "status-loading", "status-ready", "mail-state-loading",
        "mail-list-error-title", "mail-list-error-desc", "action-retry",
        "mail-thread-signin-required", "mail-state-empty-title",
    ];
    const missing = [];
    locales.forEach((locale) => {
        const dir = path.join(ROOT, "botlib/locales", locale);
        const text = fs.readdirSync(dir)
            .filter((file) => file.endsWith(".ftl"))
            .map((file) => fs.readFileSync(path.join(dir, file), "utf8"))
            .join("\n");
        keys.forEach((key) => {
            if (!new RegExp("^" + key + " = ", "m").test(text)) {
                missing.push(locale + ":" + key);
            }
        });
    });
    check(missing.length === 0,
        "every reused Mail/status key exists in all ten catalogs", missing.join(", "));
}

/* ── tiny harness ───────────────────────────────────────────────────── */
function makeTimers() {
    let timers = [];
    let next = 0;
    return {
        setTimeout(fn, ms) {
            timers.push({ id: ++next, fn: fn, ms: Number(ms) || 0 });
            return next;
        },
        clearTimeout(id) {
            timers = timers.filter((timer) => timer.id !== id);
        },
        run(ms) {
            const due = timers.filter((timer) => timer.ms <= ms);
            timers = timers.filter((timer) => timer.ms > ms);
            due.forEach((timer) => timer.fn());
        },
        pending: () => timers.slice(),
    };
}

function setup(options) {
    const opts = options || {};
    const document = createDocument();
    const body = document.createElement("div");
    body.id = "window-body-mail";
    body.className = "window-body-glass";
    body.setAttribute("data-gb-window-app", "mail");
    document.body.appendChild(body);
    const content = document.createElement("div");
    content.className = "gb-window-content";
    body.appendChild(content);
    content.innerHTML = NO_SCRIPTS;

    const statuses = [];
    const requests = [];
    const timers = makeTimers();
    const storage = new Map();
    const listeners = {};
    let sessionResolve;
    const session = new Promise((resolve) => { sessionResolve = resolve; });

    const sandbox = {
        document,
        console: { debug() {}, warn() {}, error() {} },
        location: { origin: "https://suite.example", href: "https://suite.example/mail", pathname: "/mail" },
        navigator: { language: "en" },
        localStorage: {
            getItem(key) { return storage.has(key) ? storage.get(key) : null; },
            setItem(key, value) { storage.set(key, String(value)); },
            removeItem(key) { storage.delete(key); },
        },
        sessionStorage: {
            getItem() { return null; }, setItem() {}, removeItem() {},
        },
        matchMedia: () => ({
            matches: opts.mobile !== false,
            addEventListener() {},
        }),
        setTimeout: timers.setTimeout,
        clearTimeout: timers.clearTimeout,
        setInterval: () => 1,
        clearInterval() {},
        CustomEvent: class {
            constructor(type, init) {
                this.type = type;
                this.detail = init && init.detail;
            }
        },
        gbT: (key, fallback) => fallback || key,
        requestAnimationFrame: (fn) => { fn(); return 1; },
        cancelAnimationFrame() {},
        GBAppLifecycle: null,
        htmx: {
            ajax(method, url, request) {
                requests.push({ method: method, url: url, target: request && request.target });
                return Promise.resolve();
            },
            process() {},
            trigger() {},
        },
        fetch: () => Promise.resolve({ ok: false, json: () => Promise.resolve({}), text: () => Promise.resolve("") }),
        mailSessionReady: () => session,
        MailAccounts: [{ id: "acct-1", email: "ana@example.com", is_primary: true }],
        GB_LOGIN_URL: "https://login.example",
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    sandbox.addEventListener = (type, listener) => {
        (listeners[type] || (listeners[type] = [])).push(listener);
    };
    sandbox.dispatchEvent = (event) => {
        (listeners[event.type] || []).forEach((listener) => listener(event));
    };
    document.addEventListener("gb:status", (event) => statuses.push(event.detail));

    const context = vm.createContext(sandbox);
    const run = (rel) => vm.runInContext(read(rel), context, { filename: path.basename(rel) });
    run(SUITE + "/mail/mail-layout.js");
    run(SUITE + "/mail/mail-templates.js");
    run(SUITE + "/mail/modules/12_mail_ui.js");
    run(SUITE + "/mail/modules/12b_mail_view.js");
    run(SUITE + "/mail/modules/00d_mail_boot.js");

    return {
        sandbox,
        document,
        statuses,
        requests,
        timers,
        sessionResolve,
        list: () => document.getElementById("mail-list"),
        lastStatus: () => statuses[statuses.length - 1] || {},
        fire(type, detail) {
            document.dispatchEvent({ type: type, detail: detail });
        },
        swap(html) {
            const list = document.getElementById("mail-list");
            list.innerHTML = html;
            document.dispatchEvent({ type: "htmx:afterSwap", detail: { target: list } });
        },
        runScript(rel) { run(rel); },
    };
}

/* ── the same mount contract at 390, 650 and desktop widths ─────────── */
function widthModes() {
    [390, 650, 1024].forEach((width) => {
        const h = setup({ mobile: width <= 720 });
        const layout = h.document.querySelector(".mail-layout");
        const sidebar = h.document.getElementById("mail-sidebar");
        check(!!layout, width + "px: the Mail layout mounts");
        check(h.sandbox.GBMailUI.mountedRoot() === layout,
            width + "px: the controller binds the current layout");
        check(h.document.querySelectorAll("#mail-account-select option").length >= 2,
            width + "px: the mailbox selector is populated");
        if (width <= 720) {
            check(sidebar && sidebar.hasAttribute("inert"),
                width + "px: the off-canvas rail leaves the tab order");
            check(!layout.classList.contains("is-rail-open"),
                width + "px: the drawer starts closed");
        } else {
            check(sidebar && !sidebar.hasAttribute("inert"),
                width + "px: the desktop rail stays reachable");
        }
    });
}

/* ── fresh launcher open: wait for session, then inbox, then Ready ───── */
async function freshMount() {    const h = setup();
    check(h.sandbox.GBMailUI && typeof h.sandbox.GBMailUI.mount === "function",
        "the shell controller mounts even though DOMContentLoaded already fired");
    check(h.sandbox.GBMailUI.mountedRoot() === h.document.querySelector(".mail-layout"),
        "the late mount binds the current window layout");
    check(h.document.querySelectorAll("#mail-account-select option").length >= 2,
        "the late mount fills the mailbox selector from MailAccounts");

    h.sandbox.GBMailBoot.start();
    check(h.lastStatus().state === "loading",
        "the window reports Loading before the session probe resolves", h.lastStatus());
    check(h.lastStatus().text !== "Ready", "the status never claims Ready while loading");
    check(h.requests.length === 0, "the inbox request waits for the session probe");
    check(!!h.list().querySelector(".loading-state"), "the list shows an explicit loading view");

    h.sessionResolve(true);
    await flush();
    check(h.requests.length === 1, "one inbox request follows the session probe");
    check(h.requests[0].url === "/api/ui/email/list?folder=inbox",
        "the request loads the inbox", h.requests[0]);
    check(h.requests[0].target === "#mail-list", "the request targets the list pane");

    h.swap('<div class="mail-item mail-item-thread">Message</div>');
    check(h.lastStatus().state === "ready", "the rendered inbox upgrades the window to Ready");
    check(h.lastStatus().text === "Ready", "Ready uses the shared status text");
    check(/Inbox/.test(h.lastStatus().detail || ""), "Ready names the rendered mailbox");
}

/* ── an empty inbox is a usable view, not a blank pane ──────────────── */
async function emptyInbox() {
    const h = setup();
    h.sandbox.GBMailBoot.start();
    h.sessionResolve(true);
    await flush();
    h.swap('<div class="empty-state"><h3 data-i18n="mail-state-empty-title">This folder is empty</h3></div>');
    check(h.lastStatus().state === "ready", "an empty folder is a rendered view");
    check(!/Unable to load/.test(h.list().textContent), "an empty folder is not reported as an error");
}

/* ── a failed request is actionable and keeps the status out of Ready ── */
async function failureAndRetry() {
    const h = setup();
    h.sandbox.GBMailBoot.start();
    h.sessionResolve(true);
    await flush();
    const list = h.list();
    h.fire("htmx:responseError", { target: list, xhr: { status: 500 } });
    check(h.lastStatus().state === "error", "a failed inbox request reports Error", h.lastStatus());
    check(!!list.querySelector("[data-mail-boot-error]"), "the failure renders an explicit error state");
    const retry = list.querySelector("[data-mail-boot-error] button");
    check(!!retry && /Retry/.test(retry.textContent), "the failure offers Retry");
    check(!h.statuses.some((status) => status.state === "ready"),
        "the failure never emitted Ready");
    retry.click();
    await flush();
    check(h.requests.length === 2, "Retry requests the inbox again", h.requests.length);
    check(h.lastStatus().state === "loading", "Retry returns the window to Loading");
}

/* ── a request that never settles ends in Retry, not a blank pane ───── */
async function stalledRequest() {
    const h = setup();
    h.sandbox.GBMailBoot.start();
    h.sessionResolve(true);
    await flush();
    check(h.requests.length === 1, "the inbox request was sent");
    check(!!h.list().querySelector(".loading-state"), "the request is still loading");
    h.timers.run(h.sandbox.GBMailBoot.timeoutMs);
    check(h.lastStatus().state === "error", "the timeout reports Error", h.lastStatus());
    check(!!h.list().querySelector("[data-mail-boot-error]"),
        "the timeout replaces the spinner with an actionable error");
    check(!h.statuses.some((status) => status.state === "ready"),
        "a stalled request never reaches Ready");
}

/* ── a restored/reopened window mounts the new body and reloads ─────── */
async function restoredWindow() {
    const h = setup();
    h.sandbox.GBMailBoot.start();
    h.sessionResolve(true);
    await flush();
    h.swap('<div class="mail-item mail-item-thread">First window</div>');
    check(h.lastStatus().state === "ready", "the first window is usable");

    h.fire("gb-window-close", { id: "mail" });
    const old = h.document.getElementById("window-body-mail");
    old.parentNode.removeChild(old);
    const body = h.document.createElement("div");
    body.id = "window-body-mail";
    body.className = "window-body-glass";
    body.setAttribute("data-gb-window-app", "mail");
    h.document.body.appendChild(body);
    const content = h.document.createElement("div");
    content.className = "gb-window-content";
    body.appendChild(content);
    content.innerHTML = NO_SCRIPTS;
    h.runScript(SUITE + "/mail/mail-layout.js");
    check(h.sandbox.GBMailUI.mount() === true, "the controller mounts the reopened layout");
    check(h.sandbox.GBMailUI.mountedRoot() === h.document.querySelector(".mail-layout"),
        "the controller follows the new window body");

    h.fire("gb-window-first-frame", { appId: "mail", windowId: "mail" });
    h.timers.run(0);
    await flush();
    check(h.lastStatus().state === "loading", "the restored window starts in Loading");
    check(h.requests.length === 2, "the restored window requests its inbox", h.requests.length);
    h.swap('<div class="mail-item mail-item-thread">Restored</div>');
    check(h.lastStatus().state === "ready", "the restored window reaches Ready after rendering");
}

/* ── the swap guard works even when it loads before #mail-list ──────── */
function guardLoadedBeforeList() {
    const document = createDocument();
    const body = document.createElement("div");
    body.id = "window-body-mail";
    document.body.appendChild(body);
    const sandbox = {
        document,
        console: { debug() {}, warn() {}, error() {} },
        location: { origin: "https://suite.example" },
        encodeURIComponent,
        gbT: (key, fallback) => fallback || key,
        GB_LOGIN_URL: "https://login.example",
        gbStates: {
            empty(host, spec) { host.textContent = spec.descFallback; },
            error(host, spec) { host.textContent = "error"; },
        },
        htmx: { ajax() {} },
    };
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(read(SUITE + "/mail/mail-templates.js"), context,
        { filename: "mail-templates.js" });

    check(!document.getElementById("mail-list"),
        "the guard is loaded before the layout creates the list");
    const list = document.createElement("div");
    list.id = "mail-list";
    list.innerHTML = '<div class="loading-state">Loading</div>';
    body.appendChild(list);
    document.dispatchEvent({
        type: "htmx:beforeSwap",
        detail: { target: list, xhr: { status: 401 } },
    });
    check(/Sign in/i.test(list.textContent),
        "a 401 on the first request renders a sign-in state", list.textContent);
}

(async function main() {
    shippedWiring();
    reusedCopy();
    widthModes();
    await freshMount();
    await emptyInbox();
    await failureAndRetry();
    await stalledRequest();
    await restoredWindow();
    guardLoadedBeforeList();
    console.log(`issue_4153_mail_mobile_loading_offline: ${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
    console.error("FAIL unexpected error", error);
    process.exit(1);
});
