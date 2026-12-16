"use strict";
/* #3686 — a failed publish leaves the draft editable, shows a targeted
 * receipt and retries only the failed destination; a successful post is
 * never replayed. Run: node botui/ui/suite/tests/issue_3686_social_receipt_offline.js */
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

function boot() {
    const document = createDocument();
    document.body.innerHTML = '<div id="composer"></div>';
    const host = document.getElementById("composer");
    const requests = [];
    const storage = new Map();
    const sandbox = {
        document,
        URLSearchParams,
        localStorage: {
            getItem(key) { return storage.get(key) ?? null; },
            setItem(key, value) { storage.set(key, value); },
            removeItem(key) { storage.delete(key); }
        },
        fetch(url) {
            if (url === "/api/social/my-communities") {
                return Promise.resolve({ ok: true, json: async () => [
                    { id: "A", name: "Community A" },
                    { id: "B", name: "Community B" }
                ] });
            }
            assert.equal(url, "/api/social/posts");
            return new Promise((resolve) => requests.push({
                finish(ok) { resolve({ ok, status: ok ? 201 : 503 }); }
            }));
        },
        showFeed() {},
        scrollTo() {},
        setTimeout() {}
    };
    sandbox.window = sandbox;
    vm.runInNewContext(source, sandbox, { filename: "social-inline.js" });
    sandbox.GBSocialInline.mount(host);
    const byId = (name) => document.getElementById("socialInline" + name);
    return {
        host, byId, requests,
        text(value) {
            const node = byId("Content");
            node.value = value;
            node.dispatchEvent({ type: "input", target: node });
        },
        publish() { byId("Publish").click(); },
        receipt() { return byId("Receipt"); },
    };
}

(async () => {
    const app = boot();
    await settle();
    app.text("Alpha");
    app.publish();
    assert.equal(app.requests.length, 1, "one publish request is sent");
    app.requests[0].finish(false);
    await settle();
    assert.equal(app.byId("Content").value, "Alpha", "the failed draft stays editable");
    assert.equal(app.byId("Status").textContent.includes("Could not publish"), true,
        "the failure is reported");
    const receipt = app.receipt();
    assert.equal(receipt.hidden, false, "a receipt is rendered");
    assert.equal(receipt.innerHTML.includes("is-error"), true, "the receipt marks the failure");
    assert.equal(receipt.innerHTML.includes("socialInlineRetry"), true, "a targeted retry is offered");

    app.publish();
    assert.equal(app.requests.length, 2, "retry sends only the failed destination again");
    app.requests[1].finish(true);
    await settle();
    assert.equal(app.byId("Content").value, "", "the successful retry clears the draft");
    assert.equal(receipt.innerHTML.includes("is-ok"), true, "the receipt marks the success");
    assert.equal(app.requests.length, 2, "the successful post is not replayed");
    console.log("issue_3686_social_receipt: 10 checks passed");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
