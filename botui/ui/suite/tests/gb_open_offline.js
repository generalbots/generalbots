#!/usr/bin/env node
"use strict";

/*
 * #3553 — the shared opener is the only place allowed to call `window.open`.
 *
 * Offline only: loads js/gb-open.js in a vm context with a fake window and
 * checks the app/window-manager/external paths, then runs the dialog guard.
 *
 * Run: node botui/ui/suite/tests/gb_open_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const ROOT = path.resolve(__dirname, "../../../..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/gb-open.js");
const GUARD = path.join(ROOT, "scripts/check_native_dialogs.py");

let passed = 0;
let failed = 0;

function assert(condition, label, detail) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL:", label, detail == null ? "" : detail);
}

function fakeWindow() {
    const opened = [];
    const win = {
        location: {
            href: "https://chat.example.test/suite/desktop.html",
            origin: "https://chat.example.test",
        },
        console: console,
        open(url, name, features) {
            const handle = { url: url, name: name, features: features, opener: {} };
            opened.push(handle);
            return handle;
        },
    };
    win.window = win;
    win.parent = win;
    win.opened = opened;
    return win;
}

function load(win) {
    const context = {
        window: win,
        URL: URL,
        console: console,
        encodeURIComponent: encodeURIComponent,
    };
    context.globalThis = context;
    vm.runInNewContext(fs.readFileSync(SOURCE, "utf8"), context, { filename: SOURCE });
    return win.GBOpen;
}

// 1. External links get one safe new tab and a cleared opener.
{
    const win = fakeWindow();
    const open = load(win);
    const handle = open.external("https://example.test/docs");
    assert(handle && win.opened.length === 1, "external opens one tab");
    assert(handle.name === "_blank", "external uses _blank");
    assert(handle.features === "noopener,noreferrer", "external keeps noopener/noreferrer");
    assert(handle.opener === null, "external clears the opener");
}

// 2. A blank handle for flows that navigate after resolving a URL.
{
    const win = fakeWindow();
    const open = load(win);
    const handle = open.popup("about:blank");
    assert(handle && handle.url === "about:blank", "popup opens about:blank");
    assert(handle.opener === null, "popup clears the opener");
}

// 3. A suite app goes through the window manager, not a browser tab.
{
    const win = fakeWindow();
    const calls = [];
    win.WindowManager = {
        openDeepLink(appId, params, opts) {
            calls.push({ appId: appId, params: params, opts: opts || {} });
        },
    };
    const open = load(win);
    const inApp = open.app("terminal", { run: "42" }, { ownerId: "chat" });
    assert(inApp === true, "app reports an in-app window");
    assert(calls.length === 1 && calls[0].appId === "terminal", "app uses openDeepLink");
    assert(calls[0].params.run === "42", "app forwards params");
    assert(calls[0].opts.ownerId === "chat", "app forwards options");
    assert(win.opened.length === 0, "app does not open a browser tab");
}

// 4. Without a manager the app route is still one shared, safe tab.
{
    const win = fakeWindow();
    const open = load(win);
    const inApp = open.app("terminal", { run: "42" });
    assert(inApp === false, "app reports the external fallback");
    assert(
        win.opened[0] && win.opened[0].url === "/suite/desktop.html?app=terminal&run=42",
        "app fallback targets the desktop route",
        win.opened[0] && win.opened[0].url,
    );
}

// 5. A suite route is recognized and handed to the app opener.
{
    const win = fakeWindow();
    const calls = [];
    win.WindowManager = {
        openDeepLink(appId, params) {
            calls.push({ appId: appId, params: params });
        },
    };
    const open = load(win);
    open.route("/suite/desktop.html?app=calendar&date=2026-12-14");
    assert(calls.length === 1 && calls[0].appId === "calendar", "route maps the app id");
    assert(calls[0].params.date === "2026-12-14", "route forwards query params");
    assert(win.opened.length === 0, "route uses the window manager");
}

// 6. A widget inside a frame reuses the desktop shell above it.
{
    const parent = fakeWindow();
    const calls = [];
    parent.WindowManager = {
        openDeepLink(appId) {
            calls.push(appId);
        },
    };
    const child = fakeWindow();
    child.parent = parent;
    const open = load(child);
    assert(open.app("photos", {}) === true, "nested frame reports an in-app window");
    assert(calls.length === 1 && calls[0] === "photos", "nested frame uses the parent manager");
}

// 7. The guard is clean and its self-test catches a synthetic raw popup.
{
    const check = spawnSync("python3", [GUARD, "--check"], { cwd: ROOT, encoding: "utf8" });
    assert(check.status === 0, "guard --check is clean", check.stdout + check.stderr);
    const self = spawnSync("python3", [GUARD, "--self-test"], { cwd: ROOT, encoding: "utf8" });
    assert(self.status === 0, "guard --self-test passes", self.stdout + self.stderr);
}

console.log(`${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
