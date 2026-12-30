"use strict";
// Run with node. No publication, application intake or server access.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const source = fs.readFileSync(path.join(__dirname, "../hr/modules/04_recruitment.js"), "utf8");
const nodes = { jobList: {}, pipelineGrid: {}, pipelineNote: {} };
const pending = [];
const app = {
    fetchApi: () => new Promise((resolve, reject) => pending.push({ resolve, reject })),
    esc: String,
    escAttr: String,
};
vm.runInNewContext(source, {
    window: { __gbHr: app },
    document: { getElementById: id => nodes[id] },
});

async function check() {
    const old = app.loadRecruitment();
    const latest = app.loadRecruitment();
    pending[1].resolve({
        items: [
            { id: "a", position: "Analyst", candidates: 3, public_url: "/stale" },
            { id: "b", position: "Analyst", status: "closed", applications: 0 },
        ],
        pipeline: { applied: 0, screening: 2, interview: -1 },
    });
    await latest;
    pending[0].resolve({ items: [], pipeline: { hired: 10 } });
    await old;
    const internal = app.getRecruitmentJob("a");
    assert.equal(internal.candidate_count, 3);
    assert.equal(internal.applications, null);
    assert.equal(internal.public_url, "");
    assert.equal(app.getRecruitmentJob("b").status, "closed");
    assert.equal(app.getRecruitmentJob("b").applications, 0);
    assert.match(nodes.pipelineGrid.innerHTML, /pipeline-count">0</);
    assert.equal(nodes.pipelineGrid.innerHTML.match(/data-state="unavailable"/g).length, 2);

    const stale = app.loadRecruitment();
    const current = app.loadRecruitment();
    pending[3].resolve({ items: [{ id: "c" }] });
    await current;
    pending[2].reject(new Error("late failure"));
    await stale;
    assert.equal(app.getRecruitmentJob("c").id, "c");
    assert.equal(app.getRecruitmentJob("b"), null);
    console.log("issue 4441 internal vacancy selection, counts and stale responses: PASS");
}
check().catch(error => { console.error(error); process.exitCode = 1; });
