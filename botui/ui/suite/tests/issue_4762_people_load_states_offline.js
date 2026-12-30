"use strict";
// Exercise the standalone People scripts without browser globals or live requests.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function element() {
    return {
        innerHTML: "",
        dataset: {},
        querySelector() { return this; },
        querySelectorAll() { return []; },
        addEventListener(event, callback) { this[event] = callback; },
    };
}

const nodes = Object.fromEntries([
    "contacts-list", "directory-tree", "people-search", "people-teams-list",
    "departments-list", "skills-list", "org-chart-tree", "activity-tab", "activity-timeline",
].map(id => [id, element()]));
const document = {
    readyState: "loading",
    addEventListener() {},
    getElementById: id => nodes[id],
    querySelector: () => element(),
};
let respond;
const context = vm.createContext({
    document, window: {}, URLSearchParams, setTimeout: fn => fn(), console: { error() {} },
    fetch: async url => {
        const { status = 200, body = [] } = respond(url);
        return {
            status, ok: status === 200, headers: { get: () => "application/json" },
            json: async () => body, text: async () => "private server details",
        };
    },
});
for (const file of [
    "people-state/01_state_helpers", "people-state/02_contacts",
    "people-state/03_directory_boot", "people-org", "people-activity",
]) {
    const filename = path.join(__dirname, "../people/modules", file + ".js");
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
}
const scope = context.window.__peopleScope;
const contacts = nodes["contacts-list"];
const directory = nodes["directory-tree"];
const search = nodes["people-search"];

async function run() {
    scope.bindSearch();
    respond = () => ({ body: [{ id: "a", first_name: "Ada" }] });
    await scope.loadContacts();
    assert.match(contacts.innerHTML, /Ada/);
    search.value = "zzz";
    search.input();
    assert.match(contacts.innerHTML, /No people match/);
    assert.doesNotMatch(contacts.innerHTML, /first contact/);
    search.value = "";
    search.input();
    assert.match(contacts.innerHTML, /Ada/);
    respond = () => ({});
    scope.state.filters.email = "missing@example.invalid";
    await scope.loadContacts();
    assert.match(contacts.innerHTML, /No people match/);
    scope.state.filters.email = "";
    scope.state.activeLetter = "Z";
    await scope.loadContacts();
    assert.match(contacts.innerHTML, /No people match/);
    scope.state.activeLetter = "all";
    await scope.loadContacts();
    assert.match(contacts.innerHTML, /No contacts yet/);

    for (const [status, expected] of [[401, /log in/], [403, /permission/], [500, /connection/]]) {
        respond = () => ({ status });
        await scope.loadContacts();
        search.input();
        assert.match(contacts.innerHTML, expected);
        assert.match(contacts.innerHTML, /Retry/);
        assert.doesNotMatch(contacts.innerHTML, /private server details/);
    }
    respond = () => ({ body: { items: [{ id: "b", first_name: "Ben" }] } });
    await contacts.click();
    assert.match(contacts.innerHTML, /Ben/);
    await scope.loadDirectory();
    assert.match(directory.innerHTML, /Ben/);
    respond = () => ({ body: {} });
    await scope.loadDirectory();
    search.input();
    assert.match(directory.innerHTML, /role="alert"/);
    respond = () => ({});
    await directory.click();
    assert.match(directory.innerHTML, /No directory entries/);

    let spec;
    context.window.gbStates = { skeleton() {}, error(host, options) { spec = options; } };
    respond = () => ({ status: 403 });
    await scope.loadContacts();
    assert.equal(spec.errorDescKey, "error-permission-denied");
    assert.equal(spec.retry, scope.loadContacts);
    delete context.window.gbStates;

    const teams = nodes["people-teams-list"];
    let detail = { status: 403 };
    respond = url => {
        if (url.endsWith("/teams")) return { body: [{ id: "t", name: "Team A" }] };
        if (url.endsWith("/teams/t")) return detail;
        return {};
    };
    await scope.loadOrganization();
    assert.match(teams.innerHTML, /Team A/);
    assert.match(teams.innerHTML, /permission/);
    assert.match(teams.innerHTML, /data-org-action="retry"/);
    assert.doesNotMatch(teams.innerHTML, /Members: 0/);
    detail = { body: { members: [] } };
    await scope.loadOrganization();
    assert.match(teams.innerHTML, /Members: 0/);
    respond = () => ({ body: null });
    await scope.loadOrganization();
    assert.match(teams.innerHTML, /role="alert"/);
    assert.doesNotMatch(teams.innerHTML, /Team A|Loading/);
    assert.equal(nodes["skills-list"].innerHTML, "");

    const timeline = nodes["activity-timeline"];
    respond = () => ({ body: [{ id: "1", contact_id: "a", due_date: "<bad>", subject: "Call Ada" }] });
    await scope.loadActivity();
    assert.match(timeline.innerHTML, /1 events/);
    assert.match(timeline.innerHTML, /Due &lt;bad&gt;/);
    timeline.value = "a";
    timeline.change();
    context.window.gbT = (key, fallback) => key === "people-activity-count" ? "{ $count } records" : fallback;
    respond = () => ({ body: [{ id: "2", contact_id: "b", completed_at: "2026-01-01", subject: "Call Ben" }] });
    await scope.loadActivity();
    assert.match(timeline.innerHTML, /1 records/);
    assert.match(timeline.innerHTML, /Call Ben/);
    assert.doesNotMatch(timeline.innerHTML, /\{date\}/);
    respond = () => ({ status: 403 });
    await scope.loadActivity();
    assert.match(timeline.innerHTML, /permission/);
    respond = () => ({ body: {} });
    await scope.loadActivity();
    assert.match(timeline.innerHTML, /data-activity-retry/);
    respond = () => ({});
    await timeline.click();
    assert.match(timeline.innerHTML, /No activity yet/);
    console.log("People #4762 standalone load states: PASS");
}
run().catch(error => { console.error(error); process.exitCode = 1; });
