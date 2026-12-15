"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");
const { Blob } = require("node:buffer");
const vm = require("node:vm");
const dom = require("./lib/apps_dom");

function mp4Box(type, ...payload) {
    const header = Buffer.alloc(8);
    header.writeUInt32BE(8 + payload.reduce((total, bytes) => total + bytes.length, 0), 0);
    header.write(type, 4, "ascii");
    return Buffer.concat([header, ...payload]);
}

function embeddedFixture(chapters, media = "test-video") {
    const header = Buffer.alloc(9);
    header[0] = 1;
    header[8] = chapters.length;
    const cues = chapters.map(([start, title]) => {
        const label = Buffer.from(title);
        const cue = Buffer.alloc(9);
        cue.writeBigUInt64BE(BigInt(start) * 10000000n, 0);
        cue[8] = label.length;
        return Buffer.concat([cue, label]);
    });
    return new Blob([
        mp4Box("mdat", Buffer.from(media)),
        mp4Box("moov", mp4Box("udta", mp4Box("chpl", header, ...cues))),
    ]);
}

function fixtureStorage() {
    const store = dom.memoryStorage({ "gb-local-identity": "workspace|branch|user" });
    return {
        ...store,
        get length() { return Object.keys(store.data).length; },
        key(index) { return Object.keys(store.data)[index] ?? null; },
    };
}

function makeHarness(storage) {
    const document = dom.makeDocument({ readyState: "loading" });
    const register = document.register;
    const createElement = document.createElement;
    function extend(element) {
        Object.defineProperty(element, "firstElementChild", { get() { return this.children[0] || null; } });
        let content = "";
        Object.defineProperty(element, "textContent", {
            get() { return content; },
            set(value) { content = value; this.children = []; },
        });
        element.append = (...children) => children.forEach((child) => element.appendChild(child));
        element.contains = (target) => !!target && (target === element || element.children.some((child) => child.contains(target)));
        element.focus = () => { document.activeElement = element; };
        element.select = () => {};
        return element;
    }
    document.createElement = (tag) => extend(createElement(tag));
    const markup = dom.readSuite("player/player.html");
    for (const match of markup.matchAll(/\bid="([^"]+)"/g)) extend(register(match[1]));
    for (const id of ["player-timeline", "player-bookmark-form", "player-bookmark-undo"]) {
        document.getElementById(id).hidden = true;
    }

    let nextId = 0;
    const windowEvents = new EventTarget();
    const sandbox = {
        document, localStorage: storage, AbortController, TextDecoder,
        addEventListener: windowEvents.addEventListener.bind(windowEvents),
        crypto: { randomUUID: () => `test-${++nextId}` },
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    for (const file of ["01_state", "03_playback", "03b_transport", "03c_media_chapters", "03d_bookmark_store", "03e_timeline_drawer", "99_init"]) {
        dom.runIn(context, `player/modules/${file}.js`);
    }
    dom.evaluate(context, "PL.timeline.bind(); plBindKeyboard();");

    async function open(blob, duration, tracks = []) {
        const media = new EventTarget();
        const textTracks = new EventTarget();
        for (const [index, track] of tracks.entries()) textTracks[index] = track;
        textTracks.length = tracks.length;
        Object.assign(media, {
            currentTime: 0, duration, paused: true, textTracks, played: 0,
            play() { this.played += 1; },
            seekable: { length: 1, start: () => 0, end: () => duration },
        });
        sandbox.media = media;
        sandbox.blob = blob;
        dom.evaluate(context, `
            PL.current = { path: "training.mp4", kind: "video" };
            PL.player = media;
            PL.timeline.begin(PL.current);
            plBindMedia(media);
            PL.timeline.attach(media, blob, "mp4");
            media.onloadedmetadata();
        `);
        await new Promise(setImmediate);
        document.getElementById("btn-player-timeline").click();
        return media;
    }

    function add(label, time) {
        document.getElementById("player-bookmark-add").click();
        document.getElementById("player-bookmark-name").value = label;
        document.getElementById("player-bookmark-time").value = time;
        document.getElementById("player-bookmark-form").dispatchEvent({ type: "submit", preventDefault() {} });
    }

    return { context, open, add, node: (id) => document.getElementById(id), document };
}

test("embedded chapters, duplicate-time bookmarks and resume share the current player", async () => {
    const storage = fixtureStorage();
    const video = embeddedFixture([[0, "Overview"], [300, "Lab"], [960, "Review"]]);
    const first = makeHarness(storage);
    const media = await first.open(video, 1200);
    const chapters = first.node("player-chapter-list");
    assert.deepEqual(chapters.children.map((row) => row.firstElementChild.textContent), ["0:00 · Overview", "5:00 · Lab", "16:00 · Review"]);
    media.playbackRate = 1.5;
    first.add("Setup", "2:14");
    first.add("Setup again", "2:14");
    chapters.children[2].firstElementChild.click();
    assert.equal(media.currentTime, 960);
    assert.equal(media.playbackRate, 1.5);
    assert.equal(media.played, 0);
    // One second of continuous playback after the intentional chapter jump.
    media.paused = false;
    media.currentTime = 1120;
    media.ontimeupdate();
    media.paused = true;
    media.onpause();

    const reopen = makeHarness(storage);
    const reopenedMedia = await reopen.open(video, 1200);
    const list = reopen.node("player-bookmark-list");
    assert.equal(reopenedMedia.currentTime, 1120);
    assert.equal(list.children.length, 2);
    list.children[0].firstElementChild.click();
    assert.equal(reopenedMedia.currentTime, 134);
    reopenedMedia.onpause();
    assert.equal(storage.getItem("gb-player-position:training.mp4"), "1120");
    reopen.node("player-timeline-resume").click();
    assert.equal(reopenedMedia.currentTime, 1120);

    list.children[0].children.at(-1).children[1].click();
    assert.equal(list.children.length, 1);
    reopen.node("player-bookmark-undo").click();
    assert.equal(list.children.length, 2);
    list.children[0].children.at(-1).children[0].click();
    reopen.node("player-bookmark-name").value = "Preparation";
    reopen.node("player-bookmark-time").value = "2:15";
    reopen.node("player-bookmark-form").dispatchEvent({ type: "submit", preventDefault() {} });
    assert.equal(list.children[1].firstElementChild.textContent, "2:15 · Preparation");
    reopen.document.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {} });
    assert.equal(reopen.node("player-timeline").hidden, true);
    assert.equal(reopen.document.activeElement, reopen.node("btn-player-timeline"));
});

test("chapter navigation leaves captions alone and old bookmarks remain recoverable", async () => {
    const storage = fixtureStorage();
    const original = makeHarness(storage);
    await original.open(embeddedFixture([]), 180);
    original.add("Original", "2:14");

    const shorter = makeHarness(storage);
    await shorter.open(embeddedFixture([], "short replacement"), 65);
    assert.equal(shorter.node("player-chapter-empty").hidden, false);
    const list = shorter.node("player-bookmark-list");
    assert.equal(list.firstElementChild.firstElementChild.disabled, true);
    assert.match(list.firstElementChild.children[1].textContent, /Earlier file version/);
    list.firstElementChild.children.at(-1).children[0].click();
    assert.equal(shorter.node("player-bookmark-time").value, "");
    shorter.node("player-bookmark-time").value = "0:10";
    shorter.node("player-bookmark-form").dispatchEvent({ type: "submit", preventDefault() {} });
    assert.equal(list.firstElementChild.firstElementChild.disabled, false);

    const captions = new EventTarget();
    Object.assign(captions, { kind: "subtitles", mode: "showing", language: "pt-BR" });
    const native = new EventTarget();
    Object.assign(native, { kind: "chapters", mode: "disabled", cues: [{ startTime: 3, endTime: 10, text: "Native chapter" }] });
    const app = makeHarness(storage);
    const media = await app.open(embeddedFixture([]), 65, [captions, native]);
    app.node("player-chapter-list").firstElementChild.firstElementChild.click();
    assert.equal(media.currentTime, 3);
    assert.equal(native.mode, "hidden");
    assert.equal(captions.mode, "showing");
    assert.equal(captions.language, "pt-BR");
    media.seekable = { length: 0 };
    media.currentTime = 1;
    app.node("player-chapter-list").firstElementChild.firstElementChild.click();
    assert.equal(media.currentTime, 1);
    assert.match(app.node("player-timeline-status").textContent, /cannot be reached/);
});

test("failed storage writes preserve the editor and do not report a save", async () => {
    const storage = fixtureStorage();
    const app = makeHarness(storage);
    await app.open(embeddedFixture([]), 180);
    storage.setItem = () => { throw new Error("Storage blocked"); };
    app.add("Setup", "2:14");
    assert.equal(app.node("player-bookmark-list").children.length, 0);
    assert.equal(app.node("player-bookmark-form").hidden, false);
    assert.equal(app.node("player-bookmark-name").value, "Setup");
    assert.match(app.node("player-timeline-status").textContent, /changes were not saved/);
});
