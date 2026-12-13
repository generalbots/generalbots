"use strict";
// Offline contract check of the People modules. No network or customer fixtures.
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const base = path.join(__dirname, "..", "ui", "suite", "people", "modules");
const next = () => new Promise(resolve => setImmediate(resolve));
const selectors = new Map();
const tabs = ["directory", "groups", "recent", "contacts"].map(view => node({ view }));
function node(dataset = {}) {
    return {
        dataset, hidden: false, isConnected: true, value: "", children: [],
        append(...children) { this.children.push(...children); },
        replaceChildren(...children) { this.children = children; },
        setAttribute(key, value) { this[key] = value; },
        removeAttribute(key) { delete this[key]; },
        focus() {}, addEventListener() {},
        querySelectorAll(selector) { return selector === ".pp-tabs button" ? tabs : []; },
        querySelector(selector) {
            if (!selectors.has(selector)) selectors.set(selector, node());
            return selectors.get(selector);
        }
    };
}
const root = node();
const lookup = root.querySelector;
lookup("#people-filters").elements = { letter: { add() {} } };
lookup("#contact-panel").hidden = true;
const requests = [];
const drafts = [];
const sample = {
    id: "fixture-01", first_name: "Ada", last_name: "Example", updated_at: "2026-06-01T00:00:00.000Z",
    email: "ada@example.invalid", department: "Research", custom_fields: { confidential: "omit" }
};
const data = {
    "/api/people": [sample],
    "/api/people/fixture-01": { person: sample, teams: [] },
    "/api/people/directory": [sample]
};
const window = {
    GBEntityChat: { open(draft) { drafts.push(draft); } },
    GBSession: {
        async fetch(url, options) {
            assert.equal(options.credentials, "same-origin");
            requests.push({ url, options });
            const route = url.split("?")[0];
            return {
                ok: true,
                headers: new Headers({ "X-Total-Count": "255" }),
                json: async () => data[route]
            };
        }
    }
};
const context = vm.createContext({
    window, document: { querySelector: () => root, cookie: "csrf_token=test", createElement: () => node() },
    clearTimeout, setTimeout, Headers, URLSearchParams, AbortController, Option: function () {}
});
async function test() {
    for (const name of ["01_state_helpers", "02_contacts", "03_directory_boot"]) {
        const file = path.join(base, "people-state", name + ".js");
        vm.runInContext(fs.readFileSync(file, "utf8"), context);
    }
    await next();
    assert.equal(lookup(".pp-count").textContent, "1–1 / 255");
    lookup('[data-action="next"]').onclick();
    await next();
    assert.match(requests.at(-1).url, /offset=30/);
    lookup("#people-search").value = "Ada Example";
    lookup("#people-search").onkeydown({ key: "Enter" });
    await next();
    assert.match(requests.at(-1).url, /^\/api\/people\?search=Ada\+Example&limit=30&offset=0$/);
    const row = lookup(".pp-list").children[0];
    await row.children[0].onclick();
    assert.equal(requests.at(-1).url, "/api/people/fixture-01");
    assert.equal(lookup("#contact-panel").hidden, false);
    row.children[1].onclick();
    assert.deepEqual({ ...drafts[0] }, { type: "person", id: sample.id, name: "Ada Example" });
    tabs[2].onclick();
    await next();
    assert.match(requests.at(-1).url, /recent=true/);
    tabs[3].onclick();
    await next();
    assert.match(requests.at(-1).url, /^\/api\/people\/directory\?/);
    lookup(".pp-list").children[0].children[1].onclick();
    assert.equal(drafts[1].type, "contact");
    const scope = window.__peopleScope;
    scope.state.filters = { letter: "A", company: "Example" };
    const query = scope.contactsQuery();
    assert.equal(query.get("company"), "Example");
    assert.equal(query.get("letter"), "A");
    assert.equal(query.has("offset"), false);
    await scope.request("/api/people/fixture-01", { method: "PUT", body: "{}" });
    assert.equal(requests.at(-1).options.headers.get("X-CSRF-Token"), "test");
    console.log("PASS People pagination, search, profiles, draft privacy, contact filters and CSRF");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
