"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");

class Element {
    constructor() {
        this.children = [];
        this.textContent = "";
        this.isConnected = true;
    }
    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; }
    addEventListener() {}
}

function forecast(forecastMinor) {
    return {
        currency: "BRL", fraction_digits: 2, budget_minor: "50000", actual_minor: "20000",
        remaining_minor: "34000", known_minor: forecastMinor, forecast_minor: forecastMinor,
        variance_minor: "4000", partial: false, lines: [],
    };
}

function suiteFixture() {
    const panel = new Element();
    const status = new Element();
    const content = new Element();
    const refresh = new Element();
    panel.querySelector = selector => ({
        "[data-labor-status]": status,
        "[data-labor-content]": content,
        "[data-labor-refresh]": refresh,
    })[selector];
    const window = {};
    const document = {
        getElementById: () => panel,
        createElement: () => new Element(),
        documentElement: { lang: "en" },
    };
    const requests = [];
    const fetch = (url, options) => new Promise(resolve => {
        requests.push({ url, options, resolve });
    });
    const script = fs.readFileSync(path.resolve(__dirname, "../project/project-labor.js"), "utf8");
    vm.runInNewContext(script, { window, document, fetch, AbortController });
    return { api: window.GBProjectLabor, panel, status, content, requests };
}

function respond(request, data) {
    request.resolve({ ok: true, status: 200, json: async () => data });
}

function visibleTotal(content) {
    const totals = content.children[0];
    return totals.children[2].children[1].textContent;
}

test("switching projects clears the old forecast and ignores its delayed response", async () => {
    const { api, panel, content, requests } = suiteFixture();
    const first = api.load("old");
    api.reset();
    assert.equal(panel.hidden, true);
    assert.deepEqual(content.children, []);
    const second = api.load("new");
    assert.equal(requests[0].options.signal.aborted, true);
    assert.equal(requests[1].url, "/api/projects/new/labor-forecast");
    assert.equal(requests[1].options.method, undefined);
    respond(requests[1], forecast("54000"));
    await second;
    assert.match(visibleTotal(content), /540\.00/);
    respond(requests[0], forecast("99000"));
    await first;
    assert.match(visibleTotal(content), /540\.00/);
});

test("refresh loads a new forecast and a denial clears previously visible amounts", async () => {
    const { api, status, content, requests } = suiteFixture();
    const first = api.load("plan");
    respond(requests[0], forecast("54000"));
    await first;
    assert.match(visibleTotal(content), /540\.00/);
    const updated = api.load("plan", true);
    respond(requests[1], forecast("55000"));
    await updated;
    assert.match(visibleTotal(content), /550\.00/);
    const denied = api.load("plan", true);
    requests[2].resolve({ ok: false, status: 403 });
    await denied;
    assert.deepEqual(content.children, []);
    assert.match(status.textContent, /do not have access/);
});
