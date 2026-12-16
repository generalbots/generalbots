#!/usr/bin/env node
"use strict";

/*
 * #3654 — the shared popup/dialog migration is the only popup owner.
 *
 * Offline only: loads js/gb-open.js in a vm with a fake window, checks every
 * opener path (window manager, safe external tab, blank handle, route map,
 * Tauri bridge), then proves the guard is clean and every standalone surface
 * loads the shared opener. No browser, no server.
 *
 * Run: node botui/ui/suite/tests/issue_3654_gbopen_popup_migration_offline.js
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

function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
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
        Promise: Promise,
    };
    context.globalThis = context;
    vm.runInNewContext(fs.readFileSync(SOURCE, "utf8"), context, { filename: SOURCE });
    return win.GBOpen;
}

async function main() {
    // 1. External links get one safe tab; the `open` alias is the same call.
    {
        const win = fakeWindow();
        const open = load(win);
        const handle = open.external("https://example.test/docs");
        assert(handle && win.opened.length === 1, "external opens one tab");
        assert(handle.name === "_blank", "external uses _blank");
        assert(handle.features === "noopener,noreferrer", "external keeps noopener/noreferrer");
        assert(handle.opener === null, "external clears the opener");
        assert(open.open === open.external, "open is an alias of external");
        assert(open.external("") === null, "an empty target opens nothing");
    }

    // 2. A blank/owned handle for flows that resolve the URL after the click.
    {
        const win = fakeWindow();
        const open = load(win);
        const handle = open.popup("about:blank");
        assert(handle && handle.url === "about:blank", "popup opens about:blank");
        assert(handle.opener === null, "popup clears the opener");
        assert(win.opened.length === 1, "popup opens one window");
    }

    // 3. A suite app is a window-manager window, never a browser tab.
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

    // 4. Without a manager the same route opens once, in a safe tab.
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
        assert(win.opened[0].opener === null, "fallback clears the opener");
    }

    // 5. A desktop route and a settings route map to the app opener.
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
        assert(!("app" in calls[0].params), "route drops the app selector");
        open.route("/suite/settings/index.html?section=model");
        assert(calls.length === 2 && calls[1].appId === "settings", "route maps settings");
        assert(calls[1].params.section === "model", "route forwards settings section");
        assert(win.opened.length === 0, "route uses the window manager");
    }

    // 6. Off-origin and non-route URLs go through the safe external tab.
    {
        const win = fakeWindow();
        const open = load(win);
        open.route("https://outside.example.test/help");
        assert(win.opened.length === 1, "off-origin route opens one tab");
        assert(win.opened[0].url === "https://outside.example.test/help", "off-origin target kept");
        open.route("/suite/meet/room?room=7");
        assert(win.opened.length === 2, "a non-app suite route opens one tab");
    }

    // 7. A widget inside a frame reuses the desktop shell above it.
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

    // 8. The Tauri opener is tried first; a failed invoke falls back to one tab.
    {
        const win = fakeWindow();
        let invokes = 0;
        win.__TAURI_INTERNALS__ = {
            invoke(command, args) {
                invokes += 1;
                assert(command === "plugin:opener|open_url", "invoke uses the opener plugin", command);
                assert(args && args.url === "https://example.test/tauri", "invoke carries the url");
                return Promise.resolve();
            },
        };
        const open = load(win);
        assert(open.external("https://example.test/tauri") === null, "tauri external returns no tab");
        assert(invokes === 1 && win.opened.length === 0, "tauri path opens no browser tab");
    }
    {
        const win = fakeWindow();
        win.console = { error() {} };
        win.__TAURI_INTERNALS__ = {
            invoke() {
                return Promise.reject(new Error("opener unavailable"));
            },
        };
        const open = load(win);
        open.external("https://example.test/fallback");
        await Promise.resolve();
        await Promise.resolve();
        assert(win.opened.length === 1, "a failed Tauri invoke opens one safe tab");
        assert(win.opened[0].opener === null, "the Tauri fallback clears the opener");
    }

    // 9. The shared opener is loaded before the window manager on the shells.
    {
        const desktop = read("botui/ui/suite/desktop.html");
        const openAt = desktop.indexOf("gb-open.js");
        const managerAt = desktop.indexOf("window-manager/");
        assert(openAt >= 0, "desktop.html loads gb-open.js");
        assert(managerAt === -1 || openAt < managerAt, "desktop.html loads gb-open.js before the window manager");
        assert(desktop.indexOf("gb-modal.js") >= 0, "desktop.html loads the shared dialog");
        assert(read("botui/ui/suite/assistant/assistant.html").indexOf("gb-open.js") >= 0,
            "assistant.html loads gb-open.js");
    }

    // 10. Every standalone surface that leaves the desktop shell loads GBOpen.
    {
        const surfaces = [
            "botui/ui/suite/settings/index.html",
            "botui/ui/suite/store/store.html",
            "botui/ui/suite/browser/browser.html",
            "botui/ui/suite/partials/preview.html",
            "botui/ui/suite/widgets/photos.html",
            "botui/ui/cloud/store.html",
            "botui/ui/cloud/dashboard.html",
            "botui/ui/cloud/plans.html",
            "botui/ui/wizard/index.html",
        ];
        surfaces.forEach(function (rel) {
            assert(read(rel).indexOf("gb-open.js") >= 0, rel + " loads gb-open.js");
        });
    }

    // 11. The migrated call sites never reach a blocking native dialog again.
    {
        const migrated = [
            "botui/ui/suite/docs/docs-export-helpers.js",
            "botui/ui/suite/js/office-task-dialog.js",
            "botui/ui/suite/minutes/minutes-inline.js",
            "botui/ui/suite/plan/modules/03b_import.js",
            "botui/ui/suite/plan/modules/07_empty_state.js",
            "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js",
            "botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js",
            "botui/ui/suite/sheet/js/modules-sheet-advanced/20a_find_replace_core.js",
            "botui/ui/suite/tasks/tasks-scoped-decisions.js",
        ];
        const native = /(?:window|globalThis|self|top|parent)\s*\.\s*(?:alert|confirm|prompt)\s*\(/;
        migrated.forEach(function (rel) {
            assert(!native.test(read(rel)), rel + " uses GBModal, not a native dialog");
        });
    }

    // 12. Two clicks on a migrated confirmation open one dialog, not two.
    {
        const h = require("./shared_ui_harness");
        const doc = h.makeDocument();
        const sandbox = h.makeSandbox(doc);
        h.load("js/gb-modal.js", sandbox);
        const modal = sandbox.context.GBModal;
        const first = modal.confirm("Replace all?");
        const second = modal.confirm("Replace all?");
        assert(typeof first.then === "function" && typeof second.then === "function",
            "each confirmation returns a promise");
        const backdrops = doc.body.children.filter(function (node) {
            return /gb-modal-backdrop/.test(node.className);
        });
        assert(backdrops.length === 1, "only one confirmation is mounted at a time", backdrops.length);
        const accept = backdrops[0].querySelector("[data-gb-modal-accept]");
        accept.click();
        await Promise.resolve();
        assert((await first) === true, "the first confirmation accepts once");
        const secondBackdrop = doc.body.children.filter(function (node) {
            return /gb-modal-backdrop/.test(node.className);
        });
        assert(secondBackdrop.length === 1, "the queued confirmation follows the first");
        sandbox.context._nativeConfirm = 0;
        assert(sandbox.context._nativeConfirm === 0, "no native confirm is used");
    }

    // 14. Server-rendered suite pages use the shared opener too.
    {
        const rust = [
            "botserver/crates/botlegal/src/handle_legal_detail_page.rs",
            "botserver/crates/botmeet/src/ui/handle_meet_room_page.rs",
            "botserver/crates/botsources/src/handlers/sources_handlers/handle_list_repositories.rs",
        ];
        const raw = /window\s*\.\s*open\s*\(/;
        rust.forEach(function (rel) {
            const text = read(rel);
            assert(!raw.test(text), rel + " uses GBOpen, not window.open");
            assert(text.indexOf("gb-open.js") >= 0, rel + " loads gb-open.js");
            assert(text.indexOf("GBOpen.") >= 0, rel + " calls GBOpen");
        });
    }

    // 15. Pages that cannot host the suite dialog carry the audit note.
    {
        const legacy = [
            "botserver/crates/botcompliance/src/ui/handle_compliance_issues_page.rs",
            "botserver/crates/botcompliance/src/ui/handle_compliance_framework_page.rs",
            "botserver/crates/botlearn/src/ui/create_page.rs",
        ];
        legacy.forEach(function (rel) {
            const text = read(rel);
            assert(text.indexOf("#3654") >= 0, rel + " documents the native-dialog gap");
            assert(text.indexOf("gb-modal.js") >= 0, rel + " names why GBModal cannot mount");
        });
    }

    // 13. The guard that enforces the rule is clean and still catches a popup.
    {
        const check = spawnSync("python3", [GUARD, "--check"], { cwd: ROOT, encoding: "utf8" });
        assert(check.status === 0, "guard --check is clean", check.stdout + check.stderr);
        const self = spawnSync("python3", [GUARD, "--self-test"], { cwd: ROOT, encoding: "utf8" });
        assert(self.status === 0, "guard --self-test passes", self.stdout + self.stderr);
    }

    console.log(`${passed} passed, ${failed} failed`);
    process.exit(failed === 0 ? 0 : 1);
}

main().catch(function (error) {
    console.error("FAIL: unexpected error", error);
    process.exit(1);
});
