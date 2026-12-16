#!/usr/bin/env node
"use strict";

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const nodes = {};
function node() {
    const classes = new Set(["hidden"]);
    return {
        classList: {
            add(value) { classes.add(value); },
            remove(value) { classes.delete(value); },
            contains(value) { return classes.has(value); },
        },
        setAttribute() {},
        removeAttribute() {},
        textContent: "",
        style: {},
    };
}
for (const id of ["document-viewer", "document-frame", "document-text", "queue-now-playing", "file-name", "file-type", "file-size", "empty-state", "empty-title", "empty-hint"]) {
    nodes[id] = node();
}

const sandbox = {
    AbortController,
    TextDecoder,
    URL,
    console,
    document: {
        getElementById(id) { return nodes[id] || null; },
        querySelectorAll() { return []; },
    },
    window: {},
    PL: { current: null, queue: [], media: [], query: "", filter: "all", blobUrl: null },
    PL_SCOPE: "user",
    PL_INLINE_DOCS: ["pdf", "txt", "md"],
    plTr(key, fallback, fields) { return fallback.replace(/\{name\}/g, fields?.name || ""); },
    plExtension(name) { return name.split(".").pop().toLowerCase(); },
    plFormatBytes(size) { return String(size); },
    plLibraryMatches() { return true; },
    plRenderNext() {},
    plAnnounce() {},
    plOffline() { return false; },
    plSaveCurrentPosition() {},
    plResetProgress() {},
    plSyncActions() {},
    plMarkCurrent() { sandbox.plRenderNowPlaying(); },
};
vm.createContext(sandbox);
const modules = path.resolve(__dirname, "../player/modules");
vm.runInContext(fs.readFileSync(path.join(modules, "03_playback.js"), "utf8"), sandbox);
vm.runInContext(fs.readFileSync(path.join(modules, "04_queue.js"), "utf8"), sandbox);

async function checkText(name, contents) {
    const bytes = Buffer.from(contents, "utf8");
    sandbox.PL.media = [{ name, path: name, kind: "document", size: bytes.length }];
    sandbox.plFetch = async () => ({ ok: true, blob: async () => new Blob([bytes]) });
    await sandbox.plPlayEntry(sandbox.PL.media[0]);
    assert.equal(nodes["document-text"].textContent, contents);
    assert.equal(nodes["document-text"].classList.contains("hidden"), false);
    assert.equal(nodes["document-frame"].classList.contains("hidden"), true);
    assert.equal(nodes["queue-now-playing"].textContent, `Viewing: ${name}`);
}

(async () => {
    await checkText("receipt.txt", "Order 42\nMaçã: 3\n");
    await checkText("notes.md", "# Example\n[link](https://example.com)\n");
    assert.equal(nodes["document-text"].textContent.includes("<a"), false);

    const invalid = Uint8Array.from([0xff]);
    sandbox.PL.media = [{ name: "invalid.txt", path: "invalid.txt", kind: "document", size: 1 }];
    sandbox.plFetch = async () => ({ ok: true, blob: async () => new Blob([invalid]) });
    await sandbox.plPlayEntry(sandbox.PL.media[0]);
    assert.match(nodes["empty-hint"].textContent, /not valid UTF-8/);
    console.log("issue_4149_player_text_offline: all checks passed");
})().catch((error) => { console.error(error); process.exitCode = 1; });
