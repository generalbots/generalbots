#!/usr/bin/env node
"use strict";

/*
 * #3543 — Sticky Notes arrangement and recovery.
 *
 * Offline only: the real notes modules run in a small VM with a fake board.
 * Checks snapping, Arrange, board/list views, hide/show and the undo stack.
 *
 * Run: node botui/ui/suite/tests/issue_3543_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BASE = path.join(ROOT, "botui/ui/suite/notes");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SCRIPTS = [
    "notes.js",
    "modules/11_render.js",
    "modules/16_placement.js",
    "modules/10_view.js",
    "modules/12_actions.js",
    "modules/15_status.js",
    "modules/20_arrange.js",
    "modules/30_recover.js",
    "modules/13_delta.js",
];
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function node(extra) {
    return Object.assign({
        hidden: false, disabled: false, textContent: "", className: "", id: "",
        style: {}, dataset: {}, children: [], listeners: {},
        classList: {
            set: new Set(),
            contains(name) { return this.set.has(name); },
            toggle(name, on) { if (on) this.set.add(name); else this.set.delete(name); },
            add(name) { this.set.add(name); },
            remove(name) { this.set.delete(name); },
        },
        setAttribute() {},
        getAttribute() { return null; },
        appendChild(child) { this.children.push(child); child.parentNode = this; return child; },
        removeChild(child) { this.children = this.children.filter((item) => item !== child); },
        insertBefore(child) { this.children.push(child); child.parentNode = this; return child; },
        addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
        removeEventListener() {},
    }, extra || {});
}

function card(index, ts, html, key, rects) {
    const left = /left:(-?\d+)px/.exec(html || "");
    const top = /top:(-?\d+)px/.exec(html || "");
    const listeners = {};
    return {
        index, ts,
        style: { left: left ? left[1] + "px" : "", top: top ? top[1] + "px" : "" },
        attributes: { "data-ts": String(ts), "data-key": key || String(ts) },
        getAttribute(name) { return this.attributes[name]; },
        querySelector() { return null; },
        getBoundingClientRect() { return rects[key] || { left: 100, top: 200, width: 220, height: 120 }; },
        setPointerCapture() {},
        addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
        removeEventListener(type, fn) {
            const list = listeners[type] || [];
            const at = list.indexOf(fn);
            if (at > -1) list.splice(at, 1);
        },
        fire(type, ev) { (listeners[type] || []).slice().forEach((fn) => fn(ev)); },
        listeners,
    };
}

function load() {
    const store = {};
    const rects = {};
    let cards = [];
    const board = node({
        scrollLeft: 0, scrollTop: 0, clientLeft: 0, clientTop: 0, clientWidth: 1200,
        getBoundingClientRect() { return { left: 0, top: 0, width: 1200, height: 600 }; },
        querySelectorAll(selector) { return selector === ".note-card" ? cards : []; },
    });
    const root = node();
    const nodes = {
        notesBoard: board,
        "gb-notes": root,
        notesCount: node(),
        notesAdd: node(),
        notesArrange: node(),
        notesListView: node(),
        notesHideBoard: node(),
        notesUndo: node(),
        notesUndoStatus: node(),
        notesHiddenNote: node(),
    };
    Object.defineProperty(board, "innerHTML", {
        get() { return this._html || ""; },
        set(value) {
            this._html = value;
            cards = [];
            const re = /data-key="([^"]*)" data-ts="(\d+)"/g;
            let match = re.exec(value);
            let index = 0;
            while (match) {
                const fragment = value.slice(match.index, value.indexOf("</div>", match.index));
                cards.push(card(index, match[2], fragment, match[1], rects));
                index += 1;
                match = re.exec(value);
            }
        },
    });
    const listeners = {};
    const document = {
        readyState: "complete",
        hidden: false,
        addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
        getElementById(id) { return nodes[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        createElement() { return node(); },
        createTextNode(text) { return node({ textContent: text }); },
    };
    const sandbox = {
        console, Math, String, Number, JSON, Date, isFinite,
        setTimeout, clearTimeout,
        document,
        localStorage: {
            getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
            setItem(key, value) { store[key] = String(value); },
            removeItem(key) { delete store[key]; },
        },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        gbStoreGet(key, fallback) {
            const raw = store[key];
            if (raw == null) return fallback;
            try { return JSON.parse(raw); } catch (error) { return fallback; }
        },
        gbFormatDateTime() { return "now"; },
        gbT(key, fallback, params) {
            let text = fallback === undefined ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        },
        fetch() { return Promise.reject(new Error("offline test")); },
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    SCRIPTS.forEach((file) => {
        const full = path.join(BASE, file);
        vm.runInContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
    });
    return {
        sandbox, notes: sandbox.GBNotes, arrange: sandbox.GBNotesArrange,
        recover: sandbox.GBNotesRecover, view: sandbox.GBNotesView,
        board, root, nodes, store, cards: () => cards, rects,
        rows() { return JSON.parse(store["gb-sticky-notes"] || "[]"); },
        find(key) { return this.rows().filter((row) => String(row.ts) === String(key))[0]; },
    };
}

function check(name, run) {
    const env = run();
    console.log("ok - " + name);
    return env;
}

(async () => {
    check("snapping picks the nearest grid line and another note's edges", () => {
        const env = load();
        const grid = env.arrange.snapFor(123, 47, 220, 120, [], { width: 1200, height: 600 });
        assert.strictEqual(grid.x, 120, "the left edge snaps to the 20 px grid");
        assert.strictEqual(grid.y, 47, "47 is farther than 6 px from a grid line");
        const target = env.arrange.snapFor(247, 164, 220, 120,
            [{ x: 250, y: 160, w: 220, h: 120 }], { width: 1200, height: 600 });
        assert.strictEqual(target.x, 250, "the left edge aligns with the other note");
        assert.strictEqual(target.y, 160, "the top edge aligns with the other note");
        assert.strictEqual(target.guideX, 250, "the vertical snap guide is reported");
        assert.strictEqual(target.guideY, 160, "the horizontal snap guide is reported");
    });

    check("a delete is recoverable", () => {
        const env = load();
        const key = env.notes.add("call the accountant");
        assert.strictEqual(env.rows().length, 1);
        assert.strictEqual(env.notes.remove(key, { record: true }), true);
        assert.strictEqual(env.rows().length, 0, "the note is deleted");
        assert.strictEqual(env.recover.size(), 1, "the deletion is on the undo stack");
        assert.strictEqual(env.recover.undo(), true, "undo succeeds");
        assert.strictEqual(env.rows().length, 1, "the note is restored");
        assert.strictEqual(env.rows()[0].text, "call the accountant");
        env.recover.undo();
        assert.strictEqual(env.rows().length, 1, "a second undo does not delete it again");
    });

    check("an accidental edit is recoverable", () => {
        const env = load();
        const key = env.notes.add("buy milk");
        env.notes.textChanged(key, "buy milk and bread");
        env.notes.flushText(key);
        assert.strictEqual(env.find(key).text, "buy milk and bread");
        assert.strictEqual(env.recover.size(), 1, "the edit is on the undo stack");
        assert.strictEqual(env.recover.undo(), true);
        assert.strictEqual(env.find(key).text, "buy milk", "the previous text is restored");
    });

    check("Arrange lays notes on a grid and undo restores the old positions", () => {
        const env = load();
        const first = env.notes.add("one");
        const second = env.notes.add("two");
        env.notes.move(first, 50, 60);
        env.notes.move(second, 400, 80);
        assert.strictEqual(env.arrange.arrange(), true);
        assert.strictEqual(env.find(second).x, 16, "the newest note starts the grid");
        assert.strictEqual(env.find(second).y, 16);
        assert.strictEqual(env.find(first).x, 248, "the next note follows the 12 px gap");
        assert.strictEqual(env.find(first).y, 16);
        assert.strictEqual(env.recover.undo(), true);
        assert.strictEqual(env.find(first).x, 50, "the first note returns to its old column");
        assert.strictEqual(env.find(first).y, 60);
        assert.strictEqual(env.find(second).x, 400, "the second note returns to its old column");
        assert.strictEqual(env.find(second).y, 80);
    });

    check("list view ignores positions and the board can be hidden", () => {
        const env = load();
        const key = env.notes.add("visible");
        env.notes.move(key, 120, 140);
        assert(env.board.innerHTML.indexOf("position:absolute") > -1, "the board renders a free note");
        env.view.setList(true);
        assert(env.view.isList(), "the root carries the list mode");
        assert.strictEqual(env.board.innerHTML.indexOf("position:absolute"), -1, "list view drops positions");
        assert(env.board.innerHTML.indexOf("visible") > -1, "the note is still rendered");
        env.view.setHidden(true);
        assert.strictEqual(env.board.hidden, true, "the board is hidden");
        assert(env.nodes.notesHiddenNote.textContent.length > 0, "the hidden message is shown");
        assert.strictEqual(env.nodes.notesHiddenNote.hidden, false);
        env.view.setHidden(false);
        assert.strictEqual(env.board.hidden, false);
        assert.strictEqual(env.nodes.notesHiddenNote.hidden, true);
    });

    check("the page loads the modules in order and owns the new surfaces", () => {
        const html = read("botui/ui/suite/notes/notes.html");
        const order = [
            "/suite/notes/notes.js",
            "modules/11_render.js",
            "modules/16_placement.js",
            "modules/10_view.js",
            "modules/12_actions.js",
            "modules/15_status.js",
            "modules/20_arrange.js",
            "modules/30_recover.js",
            "modules/13_delta.js",
        ];
        let previous = -1;
        order.forEach((file) => {
            const at = html.indexOf(file);
            assert(at > previous, file + " loads after the previous module");
            previous = at;
        });
        ["notesArrange", "notesListView", "notesHideBoard", "notesUndo", "notesUndoStatus"]
            .forEach((id) => assert(html.indexOf('id="' + id + '"') > -1, id + " exists"));
        const css = read("botui/ui/suite/notes/notes.css");
        [".notes-snap-guide", ".notes-undo", ".notes-hidden-note", ".notes-board[hidden]"]
            .forEach((selector) => assert(css.indexOf(selector) > -1, "CSS owns " + selector));
    });

    check("all ten locales carry the arrangement and recovery strings", () => {
        const keys = ["notes-arrange", "notes-list-view", "notes-hide-board", "notes-board-view",
            "notes-undo-ready", "notes-undo-done", "notes-undo-empty"];
        LOCALES.forEach((locale) => {
            const catalog = read("botlib/locales/" + locale + "/apps.ftl");
            keys.forEach((key) => assert(("\n" + catalog).indexOf("\n" + key + " =") > -1,
                locale + " is missing " + key));
        });
    });

    check("the user guide describes arranging, snapping and undo", () => {
        const page = read("botbook/src/07-user-interface/apps/notes.md");
        assert(/Arrange/.test(page), "the guide names Arrange");
        assert(/snaps to a 20 px grid/i.test(page), "the guide names the snap grid");
        assert(/Undo/.test(page), "the guide names Undo");
        assert(/Ctrl\/Cmd\+Z/.test(page), "the guide names the keyboard shortcut");
    });

    console.log("issue #3543 offline: PASS");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
