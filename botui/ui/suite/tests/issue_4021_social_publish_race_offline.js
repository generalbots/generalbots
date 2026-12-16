"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");
const source = fs.readFileSync(path.resolve(__dirname, "../social/social-inline.js"), "utf8");
const settle = () => new Promise((resolve) => setImmediate(resolve));

if (!Object.getOwnPropertyDescriptor(MiniNode.prototype, "options")) {
    Object.defineProperty(MiniNode.prototype, "options", {
        get() { return this.children.filter((child) => child.tagName === "OPTION"); }
    });
}

function boot(storage = new Map()) {
    const document = createDocument();
    document.body.innerHTML = '<div id="composer"></div><button id="other">Other</button>';
    const host = document.getElementById("composer");
    const requests = [];
    const feedRefreshes = [];
    const timers = [];
    const scrolls = [];
    const sandbox = {
        document,
        URLSearchParams,
        localStorage: {
            getItem(key) { return storage.get(key) ?? null; },
            setItem(key, value) { storage.set(key, value); },
            removeItem(key) { storage.delete(key); }
        },
        fetch(url, options) {
            if (url === "/api/social/my-communities") {
                return Promise.resolve({ ok: true, json: async () => [
                    { id: "A", name: "Community A" },
                    { id: "B", name: "Community B" }
                ] });
            }
            assert.equal(url, "/api/social/posts");
            assert.equal(options.method, "POST");
            return new Promise((resolve) => requests.push({
                data: Object.fromEntries(new URLSearchParams(options.body)),
                finish(ok) { resolve({ ok, status: ok ? 201 : 503 }); }
            }));
        },
        showFeed(guard) { feedRefreshes.push(guard); },
        scrollTo(x, y) { scrolls.push([x, y]); },
        setTimeout(callback) { timers.push(callback); }
    };
    sandbox.window = sandbox;
    vm.runInNewContext(source, sandbox, { filename: "social-inline.js" });
    sandbox.GBSocialInline.mount(host);
    const byId = (name) => document.getElementById("socialInline" + name);
    for (const name of ["Audience", "Community"]) {
        const select = byId(name);
        Object.defineProperty(select, "selectedIndex", {
            get() { return select.options.findIndex((option) => option.value === select.value); },
            set(index) { select.value = select.options[index]?.value || ""; }
        });
    }
    function set(name, type, value) {
        const node = byId(name);
        node.value = value;
        node.dispatchEvent({ type, target: node });
    }
    return {
        document, storage, requests, feedRefreshes, timers, scrolls, byId,
        destination(value) { set("Community", "change", value); },
        audience(value) { set("Audience", "change", value); },
        text(value) { set("Content", "input", value); },
        publish() { byId("Publish").click(); },
        draft(id) { return JSON.parse(storage.get("gb-social-draft:" + id) || "null"); }
    };
}

function submitA(app) {
    app.text("Alpha");
    app.publish();
    app.publish();
    assert.deepEqual(app.requests.map(({ data }) => data), [
        { content: "Alpha", visibility: "community", community_id: "A" }
    ]);
}

async function switchingDestinations(ok) {
    const app = boot();
    await settle();
    submitA(app);
    app.destination("B");
    app.audience("organization");
    app.text("Beta");
    const focus = app.byId("Audience");
    focus.focus();
    app.requests[0].finish(ok);
    await settle();
    assert.equal(app.byId("Community").value, "B");
    assert.equal(app.byId("Content").value, "Beta");
    assert.equal(app.byId("Audience").value, "organization");
    assert.equal(app.document.activeElement, focus);
    assert.equal(app.byId("Status").textContent, "");
    assert.equal(app.feedRefreshes.length, 0);
    assert.equal(app.draft("A")?.text ?? "", ok ? "" : "Alpha");
    assert.equal(app.draft("B").text, "Beta");
    assert.equal(app.draft("B").audience, "organization");
    const reopened = boot(app.storage);
    await settle();
    assert.equal(reopened.byId("Content").value, ok ? "" : "Alpha");
    reopened.destination("B");
    assert.equal(reopened.byId("Content").value, "Beta");
    assert.equal(reopened.byId("Audience").value, "organization");
}

async function newerDraftInSameCommunity(ok) {
    const app = boot();
    await settle();
    submitA(app);
    const submitted = app.draft("A").revision;
    app.text("Second draft");
    app.text("Alpha");
    const newer = app.draft("A").revision;
    assert.notEqual(submitted, newer, "returning to the same text still creates a newer revision");
    const focus = app.document.getElementById("other");
    focus.focus();
    app.requests[0].finish(ok);
    await settle();
    assert.equal(app.byId("Content").value, "Alpha");
    assert.equal(app.draft("A").revision, newer);
    assert.equal(app.byId("Status").textContent, "");
    assert.equal(app.document.activeElement, focus);
    assert.equal(app.feedRefreshes.length, 0);
}

async function currentAcknowledgementAndFeed() {
    const app = boot();
    await settle();
    submitA(app);
    app.requests[0].finish(true);
    await settle();
    assert.equal(app.byId("Content").value, "");
    assert.equal(app.byId("Status").textContent, "Published.");
    assert.equal(app.draft("A"), null);
    assert.equal(app.feedRefreshes.length, 1);
    assert.equal(app.feedRefreshes[0](), true);
    app.destination("B");
    assert.equal(app.feedRefreshes[0](), false);
    app.timers.forEach((callback) => callback());
    assert.deepEqual(app.scrolls, []);
}

(async () => {
    await switchingDestinations(true);
    await switchingDestinations(false);
    await newerDraftInSameCommunity(true);
    await newerDraftInSameCommunity(false);
    await currentAcknowledgementAndFeed();
    console.log("Social publish race regressions passed");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
