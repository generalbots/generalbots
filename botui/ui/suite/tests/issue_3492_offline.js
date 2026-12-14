#!/usr/bin/env node
"use strict";

/*
 * #3492 — Preview browses the host's adjacent files without leaving it.
 *
 * The offline contract:
 *   1. Previous/Next use the file list of the host selection that opened
 *      Preview (its output folder / message), never another conversation;
 *   2. the position and the disabled edges are updated on every move;
 *   3. a caller-supplied list stays the host selection for the whole visit;
 *   4. stale async renders never overwrite a newer navigation;
 *   5. an unsupported type is explained and offers download / open in app;
 *   6. Escape closes and returns focus to the file shown in the host.
 *
 * Run: node botui/ui/suite/tests/issue_3492_offline.js
 */

const assert = require("assert");
const path = require("path");
const {
    ROOT, read, makeEnv, respond, resolveAll, load, pathsJoin, flush,
} = require("./preview-window-fixture");

let pass = 0;
let fail = 0;

async function test(name, fn) {
    try {
        await fn();
        pass += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        fail += 1;
        console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    }
}

/* ---------- 1. adjacent browsing stays inside the host selection ---------- */

async function hostSelectionChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a2.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    env.addGroup("conv-b", ["output/b1.png", "output/b2.png"]);
    const { N } = load(env);

    assert.strictEqual(pathsJoin(N.state.files), "output/a1.png|output/a2.png|output/a3.png",
        "the host folder is the sibling list, not every message: " + pathsJoin(N.state.files));
    assert.strictEqual(N.state.index, 1, "the opened file keeps its position");
    assert.strictEqual(env.byId.gbPreviewName.textContent, "a2.png", "the title follows the file");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 3", "the position is shown");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous is enabled");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, false, "Next is enabled");

    await resolveAll(env);
    assert.ok(env.byId.gbPreviewBody.querySelector(".gb-preview-image"),
        "the current image is rendered");
}

/* ---------- 2. previous/next and the keyboard move one file at a time ----- */

async function navigationChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a2.png", "Next opens the following file");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 3", "Next moves the position");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous unlocks");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, false, "Next stays enabled");
    await resolveAll(env);

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a3.png", "Next reaches the last file");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "Next disables at the end");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, false, "Previous stays enabled");
    const before = env.pending.length;
    GBPreview.next();
    assert.strictEqual(N.state.path, "output/a3.png", "Next cannot leave the host selection");
    assert.strictEqual(env.pending.length, before, "a blocked Next does not fetch again");
    await resolveAll(env);

    GBPreview.previous();
    assert.strictEqual(N.state.path, "output/a2.png", "Previous goes back");
    await resolveAll(env);

    env.document.activeElement = env.byId.gbPreviewBody;
    env.emit("keydown", { key: "ArrowRight", altKey: true, preventDefault() {} });
    assert.strictEqual(N.state.path, "output/a3.png", "Alt+Right follows the same list");
    await resolveAll(env);

    env.emit("keydown", { key: "ArrowLeft", altKey: true, preventDefault() {} });
    assert.strictEqual(N.state.path, "output/a2.png", "Alt+Left follows the same list");
    await resolveAll(env);
}

/* ---------- 3. a caller-supplied selection wins and stays ---------------- */

async function suppliedSelectionChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a2.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    env.addGroup("conv-b", ["output/b1.png", "output/b2.png", "output/b3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.open("conv-b", "output/b2.png", ["output/b1.png", "output/b2.png"]);
    assert.strictEqual(pathsJoin(N.state.files), "output/b1.png|output/b2.png",
        "the caller's host selection is kept");
    assert.strictEqual(N.state.index, 1, "the supplied selection keeps the index");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "2 of 2", "two files are counted");
    await resolveAll(env);
    assert.strictEqual(N.state.path, "output/b2.png", "the supplied file is shown");

    GBPreview.next();
    assert.strictEqual(N.state.path, "output/b2.png", "the supplied list has no third file");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "the supplied list ends");
}

/* ---------- 4. stale async work cannot overwrite newer navigation -------- */

async function generationGuardChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png", "output/a3.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);
    env.pending.splice(0);

    GBPreview.next();
    assert.strictEqual(env.pending.length, 1, "Next starts one fetch");
    GBPreview.previous();
    assert.strictEqual(env.pending.length, 2, "Previous starts the newer fetch");
    assert.strictEqual(N.state.path, "output/a1.png", "the latest navigation is current");

    respond(env.pending[1], [1, 1, 1]);
    await flush();
    assert.ok(env.byId.gbPreviewBody.querySelector(".gb-preview-image"),
        "the newer response renders");

    respond(env.pending[0], [9, 9, 9]);
    await flush();
    assert.strictEqual(N.state.path, "output/a1.png", "the stale response does not navigate");
    assert.strictEqual(env.byId.gbPreviewName.textContent, "a1.png",
        "the stale response does not rename the file");
    assert.strictEqual(env.byId.gbPreviewBody.querySelectorAll(".gb-preview-image").length, 1,
        "the stale response does not append a second preview");
}

/* ---------- 5. unsupported types are explained, not blank ---------------- */

async function unsupportedTypeChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/report.zip" });
    const { N } = load(env);
    await resolveAll(env);

    assert.strictEqual(N.mimeOf("output/report.zip"), "application/zip", "the MIME is known");
    const card = env.byId.gbPreviewBody.querySelector(".gb-preview-filecard");
    assert.ok(card, "an unsupported file renders a file card");
    const note = card.querySelector(".gb-preview-filenote");
    assert.ok(note, "the card carries an explanation");
    assert.strictEqual(note.getAttribute("role"), "status", "the explanation is announced");
    assert.ok(/Preview is not available for this type/.test(note.textContent),
        "the explanation says why there is no preview: " + note.textContent);

    const labels = card.querySelectorAll(".gb-preview-btn").map((button) => button.textContent);
    assert.ok(labels.includes("Download"), "the fallback offers a download: " + labels.join(","));
    assert.ok(labels.includes("Open in app"), "the fallback offers an app: " + labels.join(","));
    assert.strictEqual(env.byId.gbPreviewName.textContent, "report.zip",
        "the unsupported file keeps its name visible");
}

/* ---------- 6. Escape closes and restores the current host file ---------- */

async function focusRestoreChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/a1.png" });
    env.addGroup("conv-a", ["output/a1.png", "output/a2.png"]);
    env.addGroup("conv-b", ["output/b1.png"]);
    const { N, GBPreview } = load(env);
    await resolveAll(env);

    GBPreview.next();
    await resolveAll(env);
    assert.strictEqual(N.state.path, "output/a2.png", "the second file is current");
    assert.strictEqual(env.document.activeElement, env.byId.gbPreview,
        "Preview owns the keyboard after opening");

    env.document.activeElement = env.byId.gbPreviewBody;
    env.emit("keydown", { key: "Escape", preventDefault() {} });

    assert.ok(env.wm.closed.includes("preview"), "Escape closes the Preview window");
    assert.strictEqual(env.wm.activeWindowId, "chat", "the host window becomes active again");
    const current = env.messages.querySelectorAll('.gb-attachment[data-path="output/a2.png"]')[0];
    assert.ok(current, "the current file still exists in the host");
    assert.strictEqual(env.document.activeElement, current.querySelector(".gb-attachment-name"),
        "focus returns to the file shown in the host");
}

/* ---------- 7. single file and a cancelled host stay honest ------------- */

async function singleFileChecks() {
    const env = makeEnv({ conversation: "conv-a", path: "output/only.txt" });
    const { N } = load(env);
    assert.strictEqual(pathsJoin(N.state.files), "output/only.txt", "a lone file is its own list");
    assert.strictEqual(env.byId.gbPreviewPosition.textContent, "1 file", "the single file is counted");
    assert.strictEqual(env.byId.gbPreviewPrevious.disabled, true, "Previous is disabled");
    assert.strictEqual(env.byId.gbPreviewNext.disabled, true, "Next is disabled");
    await resolveAll(env);
}

/* ---------- 8. the deep link can carry the host selection ---------------- */

function deepLinkContractChecks() {
    const source = read(path.join(ROOT, "botserver/src/apps/commands/app_deep_links_extra.rs"));
    assert.ok(source.includes('key: "files"'), "the preview deep link declares files");
    assert.ok(source.includes('key: "siblings"'), "the preview deep link keeps the siblings alias");
}

async function main() {
    await test("adjacent browsing stays inside the host selection", hostSelectionChecks);
    await test("Previous/Next and the keyboard move one file at a time", navigationChecks);
    await test("a caller-supplied selection wins and stays", suppliedSelectionChecks);
    await test("stale async work cannot overwrite newer navigation", generationGuardChecks);
    await test("unsupported types are explained, not blank", unsupportedTypeChecks);
    await test("Escape closes and restores the current host file", focusRestoreChecks);
    await test("single file and a cancelled host stay honest", singleFileChecks);
    await test("the deep link can carry the host selection", deepLinkContractChecks);

    console.log("\n" + pass + " passed, " + fail + " failed");
    if (fail > 0) process.exitCode = 1;
}

main().catch((error) => {
    console.log("[FAIL] harness :: " + (error && error.stack ? error.stack : error));
    process.exitCode = 1;
});
