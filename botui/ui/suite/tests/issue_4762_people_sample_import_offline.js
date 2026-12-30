"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../..");
const fixture = fs.readFileSync(path.join(root, "botserver/crates/botpeople/src/fixture.rs"), "utf8");
const literal = fixture.match(/pub const SAMPLE_IMPORT_CSV: &str = ("[\s\S]*?");/);
assert.ok(literal, "downloadable sample must be available");
const csv = JSON.parse(literal[1].replace(/\\\r?\n/g, ""));

function element() {
    return {
        textContent: "", children: [],
        append(...nodes) { this.children.push(...nodes); },
        replaceChildren() { this.children = []; },
        setAttribute() {}, addEventListener() {},
    };
}
const review = element();
const nodes = { "people-import-review": review };
review.before = node => { nodes[node.id] = node; };
const document = {
    readyState: "loading", addEventListener() {}, querySelector: () => true,
    getElementById: id => nodes[id], createElement: element,
};
const writes = [];
let status = 201;
let done;
class FileReader {
    readAsText(file) {
        done = this.onload({ target: { result: file } });
    }
}
const context = vm.createContext({
    window: {}, document, FileReader, console, URLSearchParams,
    fetch: async (url, options) => {
        const write = options.method === "POST";
        if (write) {
            assert.equal(url, "/api/xrm/contacts?dedupe=person");
            writes.push(JSON.parse(options.body));
        } else {
            assert.equal(url, "/api/people/directory?limit=500");
        }
        return {
            status: write ? status : 200, ok: !write || status < 400,
            headers: { get: () => "application/json" },
            json: async () => [], text: async () => "internal SQL detail",
        };
    },
});
for (const file of ["people-state/01_state_helpers", "people-state/04_profile_actions", "people-io"]) {
    const source = fs.readFileSync(path.join(__dirname, "../people/modules", file + ".js"), "utf8");
    if (file === "people-io") context.window.__peopleScope.loadContacts = async () => {};
    vm.runInContext(source, context, { filename: file });
}

function content(node) {
    return [node.textContent, ...node.children.map(content)].join(" ");
}

async function upload(text) {
    const target = { files: [text], value: "sample.csv" };
    await context.window.importCsv({ target });
    await done;
    assert.equal(target.value, "", "can retry the same file");
    return nodes["people-io-status"].textContent;
}

async function run() {
    assert.match(await upload(csv), /Imported 2, skipped 0 duplicates/);
    assert.deepEqual(writes.map(row => row.job_title), ["Analyst", "Engineer"]);
    assert.equal(review.hidden, true);

    status = 403;
    assert.match(await upload(csv), /Imported 0, skipped 0 duplicates, 2 need review/);
    assert.match(content(review), /Line 2: .*permission/);
    assert.doesNotMatch(content(review), /no email or phone|internal SQL detail/);

    status = 500;
    await upload(csv + "Needs,Review,,,,\r\n");
    assert.match(content(review), /Line 2: Could not be saved/);
    assert.match(content(review), /Line 4: Needs .*no email or phone/);
    assert.doesNotMatch(content(review), /internal SQL detail/);

    const before = writes.length;
    assert.match(await upload('email\n"broken'), /unclosed quoted field.*2/);
    assert.equal(review.hidden, true);
    assert.equal(writes.length, before);
    status = 201;
    await upload("first_name,email,job title\nTest,t@example.invalid,Designer");
    assert.equal(writes.at(-1).job_title, "Designer");
    console.log("People #4762 sample CSV and standalone review: PASS");
}
run().catch(error => { console.error(error); process.exitCode = 1; });

// Contact writes from the People importer and the batch CSV endpoint must
// match the People fixture when an organization and its branch differ.
const migration = fs.readFileSync(path.join(root, "botserver/migrations/6.5.16-branch-id-isolation/up.sql"), "utf8");
assert.match(migration, /xrm_contacts_org_id_fkey FOREIGN KEY \(org_id\) REFERENCES branches\(id\)/);
for (const handler of ["contacts.rs", "contacts_csv.rs"]) {
    const source = fs.readFileSync(path.join(root, "botserver/crates/botxrm/src/handlers", handler), "utf8");
    assert.match(source, /let branch_id = workspace\.branch_id;/);
    assert.match(source, /let contact = XrmContact \{[^}]*org_id: branch_id,/, handler);
}
