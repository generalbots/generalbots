#!/usr/bin/env node
"use strict";

/*
 * #4007 — Sticky Notes: find a note by its text and return to its exact place.
 * Drives the real store, renderer, placement, view, recovery and find modules
 * over a fake board, list view, hidden board and a read-only server note.
 * Pixel layout and screen-reader speech stay browser UAT.
 * Run: node botui/ui/suite/tests/issue_4007_notes_find_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BASE = path.join(ROOT, "botui/ui/suite/notes");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["notes-find", "notes-find-label", "notes-find-placeholder", "notes-find-count",
    "notes-find-none", "notes-find-prev", "notes-find-next", "notes-find-close", "notes-find-results",
    "notes-find-hidden"];
const SCRIPTS = ["notes.js", "modules/11_render.js", "modules/16_placement.js", "modules/10_view.js",
    "modules/12_actions.js", "modules/30_recover.js", "modules/18_find.js"];
const NODE_IDS = ["gb-notes", "notesAdd", "notesArrange", "notesListView", "notesHideBoard", "notesFind",
    "notesUndo", "notesUndoStatus", "notesHiddenNote", "notesCount", "notesAddStatus", "notesReminderStatus",
    "notesReminderBanner", "notesReminderTitle", "notesReminderItems", "notesFindPanel", "notesFindInput",
    "notesFindCount", "notesFindResults", "notesFindPrev", "notesFindNext", "notesFindClose"];
const CAFE = "Plan the offsite agenda and remember the café at the corner. Café closes at six.";
const MENU = "CAFÉ menu draft for the week";
const LONG_KEY = "1700000000011";
const FIRST = CAFE.indexOf("café");
const SECOND = CAFE.indexOf("Café", FIRST + 4);
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const eq = (actual, expected, label) => assert.strictEqual(actual, expected, label);
const ok = (value, label) => assert.ok(value, label);
const deep = (actual, expected, label) => assert.deepStrictEqual(actual, expected, label);
const placeholders = (value) => (String(value || "").match(/\{[a-z]+\}/g) || []).map((m) => m.slice(1, -1)).sort();

function catalog(locale) {
    return read("botlib/locales/" + locale + "/apps.ftl").split("\n").reduce((map, line) => {
        const match = /^(notes-find[\w-]*) = (.*)$/.exec(line);
        if (match) map[match[1]] = match[2];
        return map;
    }, {});
}

const parseStyle = (style) => Object.fromEntries(String(style || "").split(";").map((part) => {
    const at = part.indexOf(":");
    return at === -1 ? null : [part.slice(0, at).trim(), part.slice(at + 1).trim()];
}).filter(Boolean));

function makeNode(doc, extra) {
    const listeners = {}, classes = new Set(), attrs = {};
    const node = Object.assign({
        hidden: false, textContent: "", style: {}, dataset: {}, focused: false, __appElement: true,
        classList: {
            add: (name) => classes.add(name),
            remove: (...names) => names.forEach((name) => classes.delete(name)),
            contains: (name) => classes.has(name),
            toggle: (name, force) => {
                const on = force === undefined ? !classes.has(name) : !!force;
                if (on) classes.add(name); else classes.delete(name);
                return on;
            },
        },
        setAttribute(name, value) { attrs[String(name).toLowerCase()] = String(value); },
        getAttribute(name) { return String(name).toLowerCase() in attrs ? attrs[String(name).toLowerCase()] : null; },
        addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
        dispatch(type, ev) { (listeners[type] || []).slice().forEach((fn) => fn(ev)); },
        click() { node.dispatch("click", { type: "click", target: node, preventDefault() {}, stopPropagation() {} }); },
        focus() { doc.activeElement = node; node.focused = true; },
        contains: (other) => !!(other && other.__appElement),
    }, extra || {});
    return node;
}

function event(key, extra) {
    return Object.assign({ type: "keydown", key: key, defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; }, stopPropagation() {} }, extra || {});
}

function makeCard(doc, style, key, ts, z, text, readOnly) {
    const parsed = parseStyle(style);
    const editor = {
        __appElement: true, dataset: { key: key }, value: text, readOnly: readOnly, focused: false,
        scrolled: false, selectionStart: 0, selectionEnd: 0, addEventListener() {},
        focus() { this.focused = true; doc.activeElement = this; },
        setSelectionRange(start, end) { this.selectionStart = start; this.selectionEnd = end; },
        scrollIntoView() { this.scrolled = true; },
    };
    const card = makeNode(doc, { key: key, ts: ts, z: Number(z), editor: editor });
    [["data-key", key], ["data-ts", ts], ["data-z", z]].forEach(([name, value]) => card.setAttribute(name, String(value)));
    card.style = { left: parsed.left || "", top: parsed.top || "", position: parsed.position || "", zIndex: parsed["z-index"] || "" };
    card.getBoundingClientRect = () => ({ left: parseFloat(parsed.left) || 0, top: parseFloat(parsed.top) || 0, width: 220, height: 140 });
    card.querySelector = (selector) => (selector === "textarea[data-key]" ? editor : null);
    return card;
}

function htmlSlot(target, parse) {
    Object.defineProperty(target, "innerHTML", {
        get() { return target._html || ""; },
        set(value) { target._html = String(value); target.children = parse(target._html); },
    });
    target.children = [];
}

function rowsFrom(html, doc) {
    const re = /<button type="button" class="notes-find-result([^"]*)"[^>]*data-find-at="(\d+)"/g;
    return [...html.matchAll(re)].map((match) => {
        const at = Number(match[2]);
        const row = makeNode(doc, { at: at });
        row.classList.add("notes-find-result");
        match[1].split(/\s+/).filter(Boolean).forEach((name) => row.classList.add(name));
        row.getAttribute = (name) => (String(name).toLowerCase() === "data-find-at" ? String(at) : null);
        return row;
    });
}

function cardsFrom(html, doc) {
    const re = /<div class="note-card" style="([^"]*)" data-key="([^"]*)" data-ts="([^"]*)" data-z="([^"]*)"/g;
    return [...html.matchAll(re)].map((match) => {
        const area = /<textarea[^>]*>([\s\S]*?)<\/textarea>/.exec(html.slice(match.index));
        return makeCard(doc, match[1], match[2], match[3], match[4],
            area ? area[1] : "", area ? /\sreadonly/.test(area[0]) : false);
    });
}

function seedNotes() {
    const notes = [];
    for (let i = 0; i < 30; i += 1) {
        notes.push({ text: "Note number " + i, color: "#fef3c7", ts: 1700000000000 + i,
            x: 16 + (i % 4) * 240, y: 16 + Math.floor(i / 4) * 160 });
    }
    notes[3].text = "Budget supplies for the quarter";
    notes[7].text = "Budget supplies for the week";
    notes[11].text = CAFE;
    notes[12].text = MENU;
    return notes;
}

function load(options) {
    const opts = options || {};
    const store = { "gb-sticky-notes": JSON.stringify(opts.notes || seedNotes()) };
    const calls = [];
    let chat = 0;
    const nodes = {};
    const doc = {
        readyState: "complete", hidden: false, activeElement: null, listeners: {},
        addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
        getElementById: (id) => nodes[id] || null,
        createElement: (tag) => makeNode(doc, { tagName: tag }),
        createTextNode: (text) => ({ textContent: String(text), nodeType: 3 }),
        querySelector: () => null,
        querySelectorAll: () => [],
    };
    doc.body = makeNode(doc, { __appElement: false });
    doc.documentElement = { dataset: {}, hidden: false };
    doc.activeElement = doc.body;    NODE_IDS.forEach((id) => { nodes[id] = makeNode(doc); });
    nodes.notesFindPanel.hidden = true;    const board = makeNode(doc, {
        scrollLeft: 0, scrollTop: 0, clientWidth: 900, clientHeight: 600,
        querySelectorAll: (selector) => (selector === ".note-card" ? board.children : []),
        getBoundingClientRect: () => ({ left: 0, top: 0, width: 900, height: 600 }),
    });
    nodes.notesBoard = board;
    htmlSlot(board, (html) => cardsFrom(html, doc));
    const results = nodes.notesFindResults;
    htmlSlot(results, (html) => rowsFrom(html, doc));
    results.querySelectorAll = (selector) => (selector === "[data-find-at]" ? results.children : []);
    const sandbox = {
        console: console, setTimeout: setTimeout, clearTimeout: clearTimeout, document: doc,
        localStorage: {
            getItem: (key) => (key in store ? store[key] : null),
            setItem(key, value) { store[key] = String(value); },
            removeItem(key) { delete store[key]; },
        },
        sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
        gbStoreGet(key, fallback) {
            try { return key in store ? JSON.parse(store[key]) : fallback; } catch (err) { return fallback; }
        },
        gbFormatDateTime: () => "now",
        gbT: (key, fallback) => (fallback === undefined ? key : String(fallback)),
        GBCommands: { commands: {}, decorated: [], decorate(node) { this.decorated.push(node); return true; } },
        GBEntityChat: { open() { chat += 1; } },
        fetch(url, request) {
            calls.push({ url: url, method: (request && request.method) || "GET" });
            if (opts.mode === "server" && url === "/api/notes") {
                return Promise.resolve({ ok: true, json: () => Promise.resolve({ notes: opts.serverNotes }) });
            }
            return Promise.reject(new Error("offline test"));
        },
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    SCRIPTS.forEach((file) => {
        const full = path.join(BASE, file);
        vm.runInContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
    });
    return {
        sandbox: sandbox, notes: sandbox.GBNotes, find: sandbox.GBNotesFind, view: sandbox.GBNotesView,
        recover: sandbox.GBNotesRecover, doc: doc, board: board, nodes: nodes, input: nodes.notesFindInput,
        count: nodes.notesFindCount, results: results, button: nodes.notesFind, root: nodes["gb-notes"],
        cards: () => board.children,
        calls: () => calls, chatCalls: () => chat,
        rows: () => JSON.parse(store["gb-sticky-notes"] || "[]"),        cardFor: (key) => board.children.filter((card) => card.key === String(key))[0] || null,
        openFind() { doc.activeElement = nodes.notesFind; nodes.notesFind.click(); },
        search(query) {
            nodes.notesFindInput.value = query;
            nodes.notesFindInput.dispatch("input", { type: "input" });
        },
        press(key, extra) {
            const ev = event(key, extra);
            nodes.notesFindInput.dispatch("keydown", ev);
            return ev;
        },
        escape() {
            const ev = event("Escape");
            nodes["gb-notes"].dispatch("keydown", ev);
            return ev;
        },
    };
}

function opened(query, options) {
    const env = load(options);
    env.openFind();
    env.search(query);
    return env;
}

const geometry = (env) => plain(env.cards().map((card) => ({ key: card.key, left: card.style.left, top: card.style.top, z: card.style.zIndex })));
const marks = (env) => env.cards().filter((card) => card.classList.contains("is-find-match"));

let passed = 0;
let failed = 0;
async function check(name, run) {
    try {
        await run();
        passed += 1;
        console.log("ok - " + name);
    } catch (err) {
        failed += 1;
        process.exitCode = 1;
        console.log("FAIL - " + name + " :: " + err.message);
    }
}
(async () => {
    await check("one find surface is mounted with a live status and listbox", () => {
        const html = read("botui/ui/suite/notes/notes.html");
        ok(/id="notesFind"[^>]*data-gb-command="notes\.find"/.test(html), "palette command on the button");
        ok(/id="notesFindCount"[^>]*role="status"[^>]*aria-live="polite"/.test(html), "live count");
        ok(/id="notesFindResults"[^>]*role="listbox"/.test(html), "results listbox");
        ["notesFindPanel", "notesFindInput", "notesFindResults"].forEach((id) => {
            eq(html.split('id="' + id + '"').length - 1, 1, "exactly one " + id);
        });
        ok(html.indexOf("/suite/notes/modules/18_find.js") !== -1, "module loaded");
        ok(html.indexOf("/suite/notes/notes-find.css") !== -1, "stylesheet loaded");
    });
    await check("find styles use identity tokens, 44 px targets and no fixed page width", () => {
        const css = read("botui/ui/suite/notes/notes-find.css").replace(/\/\*[\s\S]*?\*\//g, "");
        ok(!/#[0-9a-f]{3,8}\b/i.test(css), "no ad-hoc colours");
        ok(css.indexOf("min-height: 44px") !== -1 && css.indexOf("min-width: 44px") !== -1, "44 px targets");
        ok(css.indexOf("@media (max-width: 550px)") !== -1, "compact window rule");
        ok(css.indexOf("overflow-y: auto") !== -1, "results scroll inside the panel");
        ok(!/(^|[^-])width:\s*\d+px/m.test(css), "no fixed panel width");
    });
    await check("all ten catalogs carry every find key with the same placeholders", () => {
        const en = catalog("en");
        KEYS.forEach((key) => ok(en[key], "en is missing " + key));
        const expected = placeholders(en["notes-find-count"]);
        deep(expected, ["current", "total"]);
        LOCALES.forEach((locale) => {
            const map = catalog(locale);
            KEYS.forEach((key) => ok(map[key], locale + " is missing " + key));
            deep(placeholders(map["notes-find-count"]), expected, locale + " placeholders");
            deep(placeholders(map["notes-find-placeholder"]), [], locale + " placeholder params");
        });
        ok(catalog("pt-BR")["notes-find"].length > 0, "pt-BR has a label");
    });
    await check("Ctrl+F opens and focuses the search; the palette offers the same command", () => {
        const env = load();
        const ev = event("f", { ctrlKey: true });
        env.root.dispatch("keydown", ev);
        eq(ev.defaultPrevented, true, "browser find replaced");
        eq(env.nodes.notesFindPanel.hidden, false);
        eq(env.doc.activeElement, env.input, "input focused");
        eq(env.button.getAttribute("aria-expanded"), "true");
        const command = env.sandbox.GBCommands.commands["notes.find"];
        ok(command, "notes.find registered");
        eq(command.labelKey, "notes-find");
        eq(command.fallback, "Find notes");
        eq(command.shortcut, "Control+F");
        ok(env.sandbox.GBCommands.decorated.indexOf(env.button) !== -1, "button decorated");
    });
    await check("search ignores accents and case, marks every match and reports none", () => {
        const env = opened("café");
        eq(env.find.matches().length, 3, "two occurrences plus the uppercase menu");
        eq(env.count.textContent, "Match 1 of 3");
        eq(env.doc.activeElement, env.input, "typing does not steal focus");
        ok(env.results.innerHTML.indexOf("<mark>café</mark>") !== -1, "lower-case match marked");
        ok(env.results.innerHTML.indexOf("<mark>CAFÉ</mark>") !== -1, "upper-case match marked");
        const key = env.find.matches()[0].key;
        ok(env.cardFor(key).classList.contains("is-find-match"), "matching card outlined");
        ok(env.cardFor(key).classList.contains("is-find-current"), "chosen card stronger");
        env.search("CAFE");
        eq(env.find.matches().length, 3, "unaccented upper-case matches too");
        eq(env.find.current(), 0);
        env.search("zzz");
        eq(env.find.matches().length, 0);
        eq(env.count.textContent, "No notes match.");
        eq(env.results.innerHTML, "");
        eq(marks(env).length, 0, "no stale outline");
        eq(env.find.current(), -1);
    });
    await check("Enter, next, previous and a result click open their own occurrence and wrap", () => {
        const env = opened("café");
        const match = plain(env.find.matches())[0];
        eq(match.key, LONG_KEY, "first match is the long note");
        eq(match.start, FIRST);
        const long = env.cardFor(LONG_KEY);
        const top = parseFloat(long.style.top) || 0;
        env.press("Enter");
        eq(long.editor.focused, true, "editor focused");
        eq(long.editor.selectionStart, FIRST);
        eq(long.editor.selectionEnd, FIRST + 4);
        eq(env.board.scrollTop, Math.max(0, top - 16), "board scrolled to the card");
        env.press("Enter");
        eq(env.find.current(), 1);
        eq(long.editor.selectionStart, SECOND, "second occurrence in the same note");
        env.press("Enter");
        eq(env.find.current(), 2);
        const menu = env.cardFor("1700000000012");
        eq(menu.editor.focused, true);
        eq(menu.editor.selectionStart, MENU.indexOf("CAFÉ"));
        env.press("Enter");
        eq(env.find.current(), 0, "next wraps");
        eq(long.editor.selectionStart, FIRST);
        env.press("Enter", { shiftKey: true });
        eq(env.find.current(), 2, "previous wraps");
        eq(env.count.textContent, "Match 3 of 3");
        env.results.children[1].click();
        eq(env.find.current(), 1);
        eq(long.editor.selectionStart, SECOND);
        ok(env.results.children[1].classList.contains("is-current"), "chosen row marked");
    });
    await check("searching writes nothing: coordinates, stacking, storage and undo stay", () => {
        const env = opened("budget");
        const before = plain(env.rows());
        const shape = geometry(env);
        const undoBefore = env.recover.size();
        env.press("Enter");
        env.press("Enter");
        env.results.children[0].click();
        deep(plain(env.rows()), before, "store untouched");
        eq(env.recover.size(), undoBefore, "no undo entry");
        deep(geometry(env), shape, "no card moved or restacked");
    });
    await check("list view keeps the query, excerpts and jump; clearing and reopening is safe", () => {
        const env = load();
        env.view.setList(true);
        env.openFind();
        env.search("café");
        env.press("Enter");
        eq(env.cardFor(LONG_KEY).editor.selectionStart, FIRST);
        eq(env.find.query(), "café");
        eq(env.results.children.length, 3, "excerpts survive the view");
        env.notes.render();
        eq(env.find.query(), "café", "re-render keeps the query");
        ok(env.cardFor(LONG_KEY).classList.contains("is-find-match"), "re-render re-applies the outline");
        ok(env.board.innerHTML.indexOf("position:absolute") === -1, "list view stays a list");
        const undoBefore = env.recover.size();
        env.notes.move(LONG_KEY, 500, 320);
        env.escape();
        env.view.setList(false);
        env.button.click();
        eq(env.input.value, "", "reopening starts with an empty query");
        eq(marks(env).length, 0);
        eq(env.recover.size(), undoBefore, "no undo entry from find");
        eq(parseFloat(env.cardFor(LONG_KEY).style.left), 500, "the moved note keeps its place");
        eq(env.rows().filter((note) => String(note.ts) === LONG_KEY)[0].x, 500);
    });
    await check("Escape closes, clears the query and returns focus to the source", () => {
        const env = opened("café");
        env.press("Enter");
        eq(env.doc.activeElement, env.cardFor(LONG_KEY).editor, "the note owns focus after a jump");
        const ev = env.escape();
        eq(ev.defaultPrevented, true, "Escape consumed by find");
        deep({ hidden: env.nodes.notesFindPanel.hidden, expanded: env.button.getAttribute("aria-expanded"),
            input: env.input.value, count: env.count.textContent, results: env.results.innerHTML,
            marks: marks(env).length }, { hidden: true, expanded: "false", input: "", count: "", results: "", marks: 0 },
        "the surface is cleared");
        eq(env.doc.activeElement, env.button, "focus back on the find button");
        env.button.click();
        eq(env.nodes.notesFindPanel.hidden, false, "reopening shows the panel");
        const height = env.board.style.minHeight;
        env.search("café");
        env.press("Escape");
        eq(env.nodes.notesFindPanel.hidden, true, "Escape in the input closes too");
        eq(env.board.style.minHeight, height, "board height unchanged");
    });
    await check("hidden mode shows no snippets and sends nothing to Chat", () => {
        const env = load();
        env.view.setHidden(true);
        env.openFind();
        env.search("café");
        eq(env.results.innerHTML, "", "no stale excerpts while hidden");
        eq(env.count.textContent, "Show the board to see search results.");
        eq(env.find.matches().length, 3, "matches still known");
        eq(marks(env).length, 0, "no outlines while hidden");
        env.view.setHidden(false);
        env.search("café");
        eq(env.results.children.length, 3, "showing the board restores excerpts");
        eq(env.chatCalls(), 0, "Chat never opened by search");
    });
    await check("a read-only server note can be found and never edited", async () => {
        const env = load({ mode: "server", serverNotes: [
            { id: "ro-1", ts: 1700000099000, text: "Read-only brief mentions the café patio",
                color: "#bfdbfe", role: "viewer", x: 16, y: 16 },
            { id: "ed-1", ts: 1700000098000, text: "Café order for the team",
                color: "#d9f99d", role: "editor", x: 256, y: 16 }] });
        await env.notes.sync();
        eq(env.sandbox.GBNotesCore.isServer(), true, "server mode active");
        eq(env.cardFor("ro-1").editor.readOnly, true);
        const before = plain(env.notes.list());
        const seen = env.calls().length;
        env.openFind();
        env.search("café");
        env.press("Enter");
        const match = plain(env.find.matches())[0];
        const target = env.cardFor(match.key);
        eq(target.editor.selectionStart, match.start, "range selected");
        eq(target.editor.focused, true);
        eq(target.editor.readOnly, match.key === "ro-1");
        deep(env.calls().slice(seen).filter((call) => call.method !== "GET"), [], "no request writes");
        deep(plain(env.notes.list()), before, "server list unchanged");
    });
    await check("the shipped notes page keeps its old toolbar behaviour", () => {
        const env = load();
        env.nodes.notesListView.click();
        eq(env.view.isList(), true, "list view still toggles");
        env.nodes.notesHideBoard.click();
        eq(env.view.isHidden(), true, "hide board still toggles");
        env.nodes.notesHideBoard.click();
        eq(env.view.isHidden(), false);
        eq(env.nodes.notesFindPanel.hidden, true, "find starts closed");
    });
    console.log((failed ? "FAILED " : "OK ") + passed + " checks" + (failed ? ", " + failed + " failed" : ""));
})();
