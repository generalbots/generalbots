#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const suite = path.join(__dirname, "../ui/suite");
const read = (file) => fs.readFileSync(path.join(suite, file), "utf8");
const source = read("identity/theme.js");
const shells = ["desktop.html", "assistant/assistant.html"];
const key = "gb-appearance";
const stored = (scheme, accent) => JSON.stringify({ version: 1, scheme, accent });

function boot({
    entries = {}, osDark = false, pathname = "/default", shell, afterBoot = "", comment = ""
} = {}) {
    const values = new Map(Object.entries(entries));
    const attrs = new Map();
    const links = [];
    const events = new Map();
    const media = {
        matches: osDark,
        listeners: [],
        addEventListener(type, listener) { this.listeners.push(listener); }
    };
    const paints = [];
    const writes = [];
    const changes = [];
    const documentEvents = [];
    const queries = [];
    const forbidden = () => { throw new Error("Appearance boot must be synchronous and layout-free"); };
    const root = {
        style: {},
        setAttribute(name, value) { attrs.set(name, value); paints.push([name, value]); },
        getBoundingClientRect: forbidden,
        get offsetWidth() { return forbidden(); },
        get offsetHeight() { return forbidden(); }
    };
    const document = {
        currentScript: { hasAttribute: (name) => name === "data-suite-appearance" },
        documentElement: root,
        head: { appendChild: (link) => links.push(link) },
        addEventListener(type, callback, capture) { documentEvents.push({ type, callback, capture }); },
        querySelectorAll(selector) { queries.push(selector); return []; },
        getElementById: (id) => links.find((link) => link.id === id),
        createElement: () => ({
            dataset: {},
            remove() {
                const index = links.indexOf(this);
                if (index >= 0) links.splice(index, 1);
            }
        }),
        write(html) {
            const tag = html.match(/^<link rel="stylesheet" id="theme-css" data-gb-theme-id="([^"]+)" href="([^"]+)">$/);
            assert.ok(tag, "boot must insert the selected stylesheet during parsing");
            const link = this.createElement("link");
            link.href = tag[2];
            link.id = "theme-css";
            link.dataset.gbThemeId = tag[1];
            links.push(link);
        }
    };
    const sandbox = {
        document,
        location: { pathname },
        matchMedia: () => media,
        localStorage: {
            getItem: (name) => values.get(name) ?? null,
            setItem(name, value) { writes.push(name); values.set(name, value); }
        },
        CustomEvent: class {
            constructor(type, { detail } = {}) { Object.assign(this, { type, detail }); }
        },
        addEventListener: (type, listener) => events.set(type, listener),
        dispatchEvent(event) {
            if (event.type === "gb:themechange") changes.push(event.detail);
        },
        getComputedStyle: forbidden,
        setTimeout: forbidden,
        requestAnimationFrame: forbidden,
        requestIdleCallback: forbidden
    };
    sandbox.window = sandbox.parent = sandbox;
    vm.createContext(sandbox);
    const run = (code, filename) => vm.runInContext(code, sandbox, { filename });
    if (shell) {
        const head = read(shell).replace(/<!--[\s\S]*?-->/g, "").match(/<head\b[^>]*>([\s\S]*?)<\/head>/i)?.[1];
        assert.ok(head, shell + " has a head");
        assert.doesNotMatch(head, /<script\b[^>]*src="[^"]*\/theme-scheme\.js\b/);
        const scripts = [...head.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)];
        const resolver = scripts.findIndex(([, attrs]) => /\bsrc="\/suite\/identity\/theme\.js(?:\?[^"]*)?"/.test(attrs));
        const startup = scripts.findIndex(([, attrs, code]) => !attrs.includes("src=") && /GBThemeState\.boot\s*\(/.test(code));
        assert.ok(resolver >= 0 && startup > resolver, shell + " boots the resolver in its head");
        assert.match(scripts[resolver][1], /\sdata-suite-appearance(?:\s|$)/);
        assert.doesNotMatch(scripts[resolver][1], /\s(?:async|defer)\b/);
        assert.match(head.slice(0, scripts[resolver].index), /<link\b[^>]*href="\/suite\/public\/themes\/default\.css\b/);
        run(source + comment, "identity/theme.js");
        run(scripts[startup][2] + afterBoot, shell);
    } else {
        run(source, "identity/theme.js");
        sandbox.GBThemeState.boot();
    }
    const theme = sandbox.GBThemeState;
    run(read("js/theme-manager.js"), "js/theme-manager.js");
    return {
        theme, manager: sandbox.ThemeManager, alias: sandbox.GBTheme, values, links, media, paints, writes, changes,
        documentEvents, queries,
        verify(scheme, accent) {
            assert.equal(theme.current(), accent);
            assert.equal(theme.currentScheme(), scheme);
            assert.equal(attrs.get("data-theme"), accent);
            assert.equal(attrs.get("data-color-scheme"), scheme);
            assert.equal(root.style.colorScheme, scheme);
        },
        flip() {
            media.matches = !media.matches;
            media.listeners.forEach((listener) => listener());
        },
        storage(value) {
            values.set(key, value);
            events.get("storage")({ key, storageArea: sandbox.localStorage });
        }
    };
}

function verifyShell(shell, options = {}) {
    const tab = boot({ shell, entries: { [key]: stored("dark", "carbon") }, ...options });
    tab.verify("dark", "carbon");
    assert.deepEqual(tab.paints, [["data-theme", "carbon"], ["data-color-scheme", "dark"]]);
    assert.equal(tab.links.length, 1);
    assert.match(tab.links[0].href, /^\/suite\/public\/themes\/carbon\.css\b/);
    assert.deepEqual(tab.queries, [], "boot does not scan iframes while parsing the head");
    tab.theme.boot();
    assert.equal(tab.paints.length, 2);
    assert.equal(tab.links.length, 1);
    assert.equal(tab.media.listeners.length, 1);
    assert.deepEqual(tab.documentEvents.map(({ type, capture }) => [type, capture]), [
        ["load", true], ["DOMContentLoaded", undefined]
    ], "one frame load watcher and one deferred frame scan");
    tab.documentEvents.find(({ type }) => type === "DOMContentLoaded").callback();
    assert.deepEqual(tab.queries, ["iframe"]);
}

async function main() {
    for (const shell of shells) verifyShell(shell);
    verifyShell("desktop.html", { comment: "\n/* Comment-only change for #3678. */" });
    assert.throws(() => verifyShell("desktop.html", {
        afterBoot: '\ndocument.documentElement.setAttribute("data-color-scheme", "light");'
    }), { code: "ERR_ASSERTION", actual: "light", expected: "dark" });

    boot({ osDark: true }).verify("light", "default");
    boot({ entries: { "gb-theme": "default" }, osDark: true }).verify("light", "default");
    boot({ entries: { "gb-theme": "aurora" }, osDark: true }).verify("light", "aurora");
    boot({ entries: { "gb-theme": "dark" } }).verify("dark", "carbon");
    boot({ entries: { [key]: stored("dark", "high-contrast") } }).verify("dark", "high-contrast");

    const legacy = {
        "gb-theme": "carbon",
        "gb-theme-example": "aurora",
        "gb-theme-data-example": '{"theme_base":"nord"}',
        "gb-accent": "#123abc"
    };
    for (const [entries, scheme, accent, custom, writes] of [
        [{ ...legacy, [key]: stored("dark", "paper") }, "dark", "paper", null, []],
        [legacy, "light", "carbon", null, [key]],
        [{ ...legacy, "gb-theme": "unknown" }, "light", "aurora", null, [key]],
        [{ ...legacy, "gb-theme": "system" }, "dark", "custom", "#123ABC", [key]],
        [{ ...legacy, [key]: '{"version":2}' }, "light", "default", null, []]
    ]) {
        const tab = boot({ entries, osDark: true, pathname: "/bot/example" });
        tab.verify(scheme, accent);
        assert.equal(tab.theme.get().custom, custom);
        assert.deepEqual(tab.writes, writes);
        if (writes.length) {
            assert.deepEqual(JSON.parse(tab.values.get(key)), {
                version: 1, scheme: tab.theme.get().scheme, accent, custom
            });
        }
    }

    const migrated = boot({
        pathname: "/bot/example",
        entries: { "gb-theme-data-example": '{"theme_base":"nord"}' }
    });
    migrated.verify("light", "nord");
    assert.equal(JSON.parse(migrated.values.get(key)).version, 1);

    const system = boot({ entries: { [key]: stored("system", "aurora") } });
    assert.equal(system.media.listeners.length, 1);
    system.verify("light", "aurora");
    system.flip();
    system.verify("dark", "aurora");
    system.flip();
    system.verify("light", "aurora");

    const preview = system.theme.preview({ scheme: "dark", accent: "high-contrast" });
    system.verify("light", "aurora");
    system.links.at(-1).onload();
    assert.equal(await preview, true);
    system.verify("dark", "high-contrast");
    assert.equal(system.values.get(key), stored("system", "aurora"));
    const cancel = system.theme.cancel();
    system.links.at(-1).onload();
    await cancel;
    assert.equal(system.theme.get().scheme, "system");
    system.verify("light", "aurora");

    for (const osDark of [false, true]) {
        const entries = { [key]: stored("system", "aurora") };
        const assistant = boot({ shell: shells[1], entries, osDark });
        const desktop = boot({ shell: shells[0], entries, osDark });
        for (const scheme of ["dark", "light", "system"]) {
            assert.equal(await assistant.manager.set({ scheme, accent: "aurora" }), true);
            const value = assistant.values.get(key);
            desktop.storage(value);
            const resolved = scheme === "system" ? (osDark ? "dark" : "light") : scheme;
            assistant.verify(resolved, "aurora");
            desktop.verify(resolved, "aurora");
            boot({ shell: shells[0], entries: { [key]: value }, osDark }).verify(resolved, "aurora");
        }
        assert.deepEqual(desktop.writes, []);
    }
    await system.theme.reset();
    system.verify("light", "default");

    const failure = system.theme.set("nord");
    system.links.at(-1).onerror();
    assert.equal(await failure, false);
    system.verify("light", "default");
    assert.equal(JSON.parse(system.values.get(key)).accent, "default");
    console.log("Shared Appearance and forced-light/comment-only controls — PASS");
    process.exitCode = 0;
}

module.exports = { boot, verifyShell };

if (require.main === module) {
    // A pending stylesheet promise must fail CI even if Node has no live handles.
    process.exitCode = 1;
    main().catch((error) => console.error(error));
}
