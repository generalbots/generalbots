"use strict";

const { strict: assert } = require("node:assert");
const { randomUUID } = require("node:crypto");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");

function node() {
    return {
        children: [], dataset: {}, classList: { add() {} }, isConnected: true,
        selectionStart: 0, selectionEnd: 0, scrollTop: 0, scrollLeft: 0,
        addEventListener() {}, setAttribute() {},
        setSelectionRange(start, end) { this.selectionStart = start; this.selectionEnd = end; },
        appendChild(child) { this.children.push(child); },
        prepend(child) { this.children.unshift(child); },
        replaceChildren() { this.children = []; },
    };
}

const window = { crypto: { randomUUID }, setTimeout() {}, clearTimeout() {} };
const sandbox = vm.createContext({ window, document: { createElement: node }, AbortController });
for (const source of ["03b_editor_diff.js", "05a_editor_shared_merge.js", "05b_editor_shared.js"]) {
    const path = join(__dirname, "../editor/modules", source);
    vm.runInContext(readFileSync(path, "utf8"), sandbox, { filename: path });
}

function reply(status, data) {
    return { ok: status >= 200 && status < 300, status, json: async () => data };
}

function fixture(content) {
    const file = { content, revision: 0, fileId: "original", applied: 0, clients: new Map() };
    const revision = () => String(file.revision);
    file.connect = function (name) {
        const buffer = { path: "fixture.txt", project: "fixture", pane: node(), textarea: node(),
            saved: file.content, value: file.content, editRevision: 0 };
        const state = { buffer, writable: true, offline: false, loseResponse: false, draft: null };
        buffer.textarea.value = buffer.value;
        const editor = {
            projectId: () => "fixture", redraw() {}, hideConflict() {},
            persistDraft() { if (buffer.value !== buffer.saved) state.draft = buffer.value; return true; },
            clearDraft() { state.draft = null; },
            async api(url, options) {
                assert.equal(url, "/api/vibe/projects/fixture/files/shared");
                if (state.offline) throw new Error("fixture disconnected");
                const req = JSON.parse(options.body);
                if (req.file_id && req.file_id !== file.fileId) return reply(410);
                if (req.leave) { file.clients.delete(req.client_id); return reply(204); }
                const client = file.clients.get(req.client_id) || { name, acknowledged: 0 };
                file.clients.set(req.client_id, client);
                if (state.writable && req.edit && req.revision === revision() && req.edit.sequence === client.acknowledged + 1) {
                    file.revision += 1;
                    file.applied += 1;
                    file.content = file.content.slice(0, req.edit.start) + req.edit.insert + file.content.slice(req.edit.end);
                    client.acknowledged = req.edit.sequence;
                }
                if (state.loseResponse) { state.loseResponse = false; throw new Error("fixture response lost"); }
                return reply(200, { file_id: file.fileId, revision: revision(),
                    content: req.revision === revision() ? null : file.content,
                    acknowledged: client.acknowledged, can_write: state.writable,
                    participants: Array.from(file.clients.values(), (peer) => peer.name) });
            },
        };
        state.session = window.GBEditorShared.attach(editor, buffer);
        state.input = function (value) {
            buffer.textarea.value = buffer.value = value;
            buffer.editRevision += 1;
            state.session.input();
        };
        state.session.join();
        return state;
    };
    return file;
}

async function checks() {
    const merge = window.GBEditorSharedMerge;
    assert.equal(merge.merge("a\nb\nc", "A\nb\nC", "a\nB\nc"), "A\nB\nC");
    assert.equal(merge.merge("port=5000\n", "port=5100\n", "port=5200\n"), null);
    const unicode = merge.splice("a🐝b", "a🐦b");
    assert.equal(unicode.start, 1);
    assert.equal(unicode.end, 3);
    assert.equal(unicode.insert, "🐦");

    const file = fixture("first\nsecond\n");
    const alice = file.connect("Alice");
    const bob = file.connect("Bob");
    await alice.session.sync();
    await bob.session.sync();
    assert.deepEqual(Array.from(bob.session.participants), ["Alice", "Bob"]);
    alice.input("first!\nsecond\n");
    bob.input("first\nsecond!\n");
    bob.offline = true;
    await bob.session.sync();
    assert.equal(bob.draft, "first\nsecond!\n");
    alice.loseResponse = true;
    await alice.session.sync();
    assert.equal(file.applied, 1);
    await alice.session.sync();
    assert.equal(file.applied, 1, "an acknowledged operation survives a lost response exactly once");
    bob.offline = false;
    await bob.session.sync();
    await bob.session.sync();
    await alice.session.sync();
    assert.equal(file.content, "first!\nsecond!\n");
    assert.equal(alice.buffer.value, bob.buffer.value);
    assert.equal(bob.draft, null);

    alice.session.history(false);
    await alice.session.sync();
    await bob.session.sync();
    assert.equal(file.content, "first\nsecond!\n", "undo leaves another participant’s change in place");
    const third = file.connect("Casey");
    await third.session.sync();
    assert.equal(third.buffer.value, file.content);

    alice.input("mine\nsecond!\n");
    bob.input("theirs\nsecond!\n");
    await bob.session.sync();
    await alice.session.sync();
    assert.equal(alice.session.conflict, true);
    assert.equal(alice.buffer.value, "mine\nsecond!\n");
    assert.equal(alice.session.base, "theirs\nsecond!\n");
    alice.session.resolve(true);
    assert.equal(alice.buffer.value, file.content);

    alice.input("theirs\nunsynced\n");
    alice.writable = false;
    await alice.session.sync();
    assert.equal(alice.buffer.textarea.readOnly, true);
    assert.equal(file.content, "theirs\nsecond!\n");
    assert.equal(alice.draft, "theirs\nunsynced\n");

    file.fileId = "renamed";
    await alice.session.sync();
    assert.equal(alice.session.mode, "stopped");
    assert.equal(alice.buffer.value, "theirs\nunsynced\n");
}

checks().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
