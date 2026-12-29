"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const source = fs.readFileSync(require.resolve("../browser-nav.js"), "utf8");

test("nested preview visits track the same project, port and tab without recording credentials", async () => {
    const window = { location: new URL("https://suite.invalid/vibe") };
    vm.runInNewContext(source, { window, URL, setTimeout, clearTimeout });
    const page = { history: [], historyIndex: -1 };
    const controls = { "browser-url": {}, "btn-back": {}, "btn-forward": {} };
    const frame = {
        contentWindow: {}, contentDocument: { title: "Report" },
        getAttribute() {}, setAttribute() {}, removeAttribute() {}
    };
    const host = { querySelector: () => frame };
    const nav = window.GBBrowserNav.create({
        root: { querySelector: () => host }, state: { pages: [page], activePage: 0 },
        q: id => controls[id], t: (_, text) => text, updateTabs() {}, timeoutMs: 1000,
        core: {
            isUrl: () => true, ensureIframe: () => frame, clearNotice() {},
            titleFromUrl: url => url, setPageInfo() {}, setSecurityInfo() {},
            setPageLoading(p, loading) { p.loading = loading; },
            setPageStatus() {}, defaultContext() {}
        }
    });
    function load(url) {
        frame.contentWindow.location = new URL(url);
        frame.onload();
    }
    const root = "https://suite.invalid/api/vibe/projects/fixture/vm-preview?port=31100&path=/";
    const report = root + "reports/view.html%3Fpage%3D2";
    await nav.navigateTo(root);
    load(root);
    load(report);
    load(report);
    load(report.replace("fixture", "another"));
    load(report.replace("31100", "31101"));
    load(report + "&token=fixture");
    assert.deepEqual(page.history, [root, report]);
    assert.equal(controls["browser-url"].value, report);
    nav.goBack();
    assert.equal(frame.src, root);
    load(root);
    nav.goForward();
    assert.equal(frame.src, report);
    load(report);
    nav.reload();
    load(report);
    assert.deepEqual(page.history, [root, report]);
});
