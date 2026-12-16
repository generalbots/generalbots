#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const suite = path.join(__dirname, "../ui/suite");
const read = (file) => fs.readFileSync(path.join(suite, file), "utf8");
const source = read("identity/theme.js");
const key = "gb-appearance";
const stored = (scheme, accent) => JSON.stringify({ version: 1, scheme, accent });

function boot({ entries = {}, osDark = false, pathname = "/default" } = {}) {
    const values = new Map(Object.entries(entries));
    const attrs = new Map();
    const links = [];
    const events = new Map();
    const media = {
        matches: osDark,
        listeners: [],
        addEventListener(type, listener) { this.listeners.push(listener); }
    };
    const root = { style: {}, setAttribute: (name, value) => attrs.set(name, value) };
    const document = {
        currentScript: { hasAttribute: () => true },
        documentElement: root,
        head: { appendChild: (link) => links.push(link) },
        addEventListener() {},
        querySelectorAll: () => [],
        getElementById: (id) => links.find((link) => link.id === id),
        createElement: () => ({
            dataset: {},
            remove() { links.splice(links.indexOf(this), 1); }
        }),
        write(html) {
            const link = this.createElement("link");
            link.id = "theme-css";
            link.dataset.gbThemeId = html.match(/data-gb-theme-id="([^"]+)"/)[1];
            links.push(link);
        }
    };
    const sandbox = {
        document,
        location: { pathname },
        matchMedia: () => media,
        localStorage: {
            getItem: (name) => values.get(name) ?? null,
            setItem: (name, value) => values.set(name, value)
        },
        CustomEvent: class {
            constructor(type, { detail } = {}) { Object.assign(this, { type, detail }); }
        },
        addEventListener: (type, listener) => events.set(type, listener),
        dispatchEvent() {}
    };
    sandbox.window = sandbox.parent = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(source, sandbox);
    const theme = sandbox.GBThemeState;
    theme.boot();
    return {
        theme, values, links, media,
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

async function main() {
    for (const shell of ["desktop.html", "assistant/assistant.html"]) {
        const html = read(shell);
        assert.match(html, /identity\/theme\.js[^>]+data-suite-appearance/);
        assert.match(html, /<script>window\.GBThemeState\.boot\(\);<\/script>/);
    }

    boot({ osDark: true }).verify("light", "default");
    boot({ entries: { "gb-theme": "default" }, osDark: true }).verify("light", "default");
    boot({ entries: { "gb-theme": "aurora" }, osDark: true }).verify("light", "aurora");
    boot({ entries: { "gb-theme": "dark" } }).verify("dark", "carbon");
    boot({ entries: { [key]: stored("dark", "high-contrast") } }).verify("dark", "high-contrast");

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

    system.storage(stored("dark", "aurora"));
    system.verify("dark", "aurora");
    await system.theme.reset();
    system.verify("light", "default");

    const failure = system.theme.set("nord");
    system.links.at(-1).onerror();
    assert.equal(await failure, false);
    system.verify("light", "default");
    assert.equal(JSON.parse(system.values.get(key)).accent, "default");
    process.exitCode = 0;
}

// A pending stylesheet promise must fail CI even if Node has no live handles.
process.exitCode = 1;
main().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
