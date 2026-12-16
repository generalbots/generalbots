#!/usr/bin/env node
"use strict";

// #3251 — offline regression for the Goals organization hierarchy (UI slice).
//
// Proves the contract the issue asks for, without a browser or a server:
//   * the four levels are the only values the client ever sends, and the level
//     field is part of the create and the update payload;
//   * the typed client validation mirrors the server (`unit_required` /
//     `unit_not_allowed`) per level;
//   * the header filter builds `/api/goals/objectives?level=…` and composes
//     with the period filter;
//   * `GET /api/goals/alignment/by-level` renders four labelled sections in
//     company → department → team → individual order, with nested children,
//     title, status and score;
//   * an empty group and a failed read say so in text (never fake data).
const harness = require("./3251_hierarchy_harness.js");

const {
    assert,
    scenario,
    formStub,
    GOALS_HTML,
    BY_LEVEL_PAYLOAD
} = harness;

function testValidateLevelUnitsMirrorsTheServer() {
    const { app } = scenario();

    assert.strictEqual(app.validateLevelUnits("company", "", "").ok, true,
        "a company objective with no unit is valid");
    assert.strictEqual(app.validateLevelUnits("company", "dept-1", "").reason, "unit_not_allowed",
        "a company objective cannot carry a department");
    assert.strictEqual(app.validateLevelUnits("company", "", "team-1").reason, "unit_not_allowed",
        "a company objective cannot carry a team");
    assert.strictEqual(app.validateLevelUnits("company", "", "team-1").field, "team_id",
        "the refusal names the offending field");

    assert.strictEqual(app.validateLevelUnits("department", "", "").reason, "unit_required",
        "a department objective needs its department");
    assert.strictEqual(app.validateLevelUnits("department", "dept-1", "").ok, true,
        "a department objective with its department is valid");
    assert.strictEqual(app.validateLevelUnits("department", "dept-1", "team-1").reason,
        "unit_not_allowed", "a department objective cannot carry a team");

    assert.strictEqual(app.validateLevelUnits("team", "dept-1", "").reason, "unit_required",
        "a team objective needs a team");
    assert.strictEqual(app.validateLevelUnits("team", "dept-1", "").field, "team_id",
        "the team refusal names the team field");
    assert.strictEqual(app.validateLevelUnits("team", "dept-1", "team-1").ok, true);
    assert.strictEqual(app.validateLevelUnits("individual", "", "").ok, true,
        "an individual objective needs no unit");
    assert.strictEqual(app.validateLevelUnits("individual", "dept-1", "team-1").ok, true,
        "an individual objective may carry units as context");

    assert.strictEqual(app.levelErrorKey("unit_required"), "goals-level-error-unit-required");
    assert.strictEqual(app.levelErrorKey("unit_not_allowed"), "goals-level-error-unit-not-allowed");
    assert.strictEqual(app.levelErrorKey("unknown_level"), "goals-level-error-unknown");
    assert.strictEqual(app.levelErrorKey("whatever"), "goals-level-error-generic");

    assert.strictEqual(app.normalizeLevel("Division"), "", "an undocumented level is not a level");
    assert.strictEqual(app.normalizeLevel(" team "), "team");
}

function testLevelFieldIsSent() {
    const { app } = scenario();

    const createForm = formStub({
        title: "Grow ARR",
        description: "Land the mid-market",
        level: "team",
        department_id: "dept-1",
        team_id: "team-1",
        owner_id: "",
        period: "q4-2026",
        visibility: "team"
    });
    const create = app.buildObjectivePayload(createForm, null);
    assert.strictEqual(create.level, "team", "the create payload carries the level");
    assert.strictEqual(create.department_id, "dept-1");
    assert.strictEqual(create.team_id, "team-1");
    assert.strictEqual(create.period, "q4-2026");
    assert.strictEqual(create.title, "Grow ARR");
    assert.ok(!("owner_id" in create), "an empty owner is left to the API default");

    const companyForm = formStub({
        title: "Reach every city",
        level: "company",
        department_id: "",
        team_id: ""
    });
    const company = app.buildObjectivePayload(companyForm, null);
    assert.strictEqual(company.level, "company");
    assert.ok(!("department_id" in company) && !("team_id" in company),
        "a company create omits the units it cannot carry");

    const editForm = formStub({
        title: "Reach every city",
        level: "company",
        department_id: "",
        team_id: ""
    });
    const edit = app.buildObjectivePayload(editForm, { id: "obj-company" });
    assert.strictEqual(edit.level, "company", "the update payload carries the level");
    assert.strictEqual(edit.department_id, null, "an update clears a unit the new level cannot carry");
    assert.strictEqual(edit.team_id, null);

    const fields = app.goalLevelFieldsHtml({ level: "department", department_id: "dept-1" });
    ["company", "department", "team", "individual"].forEach(function (level) {
        assert(fields.indexOf('value="' + level + '"') !== -1, level + " is offered by the form");
    });
    assert(fields.indexOf('name="level"') !== -1, "the form has a level control");
    assert(fields.indexOf('value="dept-1"') !== -1, "the stored department is prefilled");
    assert(fields.indexOf("Belongs to one department") !== -1, "the level help text is rendered");
    assert(fields.indexOf('data-goal-unit="team_id"') !== -1, "the team unit field exists");
}

function testLevelFilterBuildsTheQuery() {
    const { app } = scenario();

    assert.strictEqual(app.objectivesQuery({ level: "all", period: "", status: "all", owner: "all" }),
        "/api/goals/objectives", "no filter keeps the plain endpoint");

    assert.strictEqual(
        app.objectivesQuery({ level: "department", period: "q4-2026", status: "all", owner: "all" }),
        "/api/goals/objectives?level=department&period=q4-2026",
        "the level and the period compose in one request"
    );

    assert.strictEqual(app.objectivesQuery({ level: "division" }), "/api/goals/objectives",
        "an unknown level is never sent (the API answers 422)");

    assert.strictEqual(
        app.objectivesQuery({ level: "team", period: "all", status: "at_risk", owner: "" }),
        "/api/goals/objectives?level=team&status=at_risk",
        "'all' values are dropped from the query"
    );

    assert.strictEqual(
        app.dashboardQuery({ level: "team", period: "q4-2026", owner: "owner-1", status: "at_risk" }),
        "/api/goals/dashboard?level=team&period=q4-2026&owner_id=owner-1",
        "the dashboard carries period, level and owner but not the status tile dimension"
    );
    assert.strictEqual(
        app.dashboardQuery({ level: "all", period: "", owner: "all", status: "at_risk" }),
        "/api/goals/dashboard",
        "empty dashboard filters keep the plain endpoint"
    );
}

function testByLevelResponseRendersFourSections() {
    const { app } = scenario();
    const hierarchy = app.mergeHierarchy(BY_LEVEL_PAYLOAD);

    assert.strictEqual(hierarchy.levels.length, 4, "four level groups");
    assert.strictEqual(
        hierarchy.levels.map(function (group) { return group.level; }).join(","),
        "company,department,team,individual",
        "the groups are ordered company → department → team → individual");

    const html = app.hierarchyHtml(hierarchy);
    assert.strictEqual((html.match(/class="hierarchy-section"/g) || []).length, 4,
        "four sections render");
    const headingOrder = ["company", "department", "team", "individual"].map(function (level) {
        return html.indexOf('aria-labelledby="hierarchy-heading-' + level + '"');
    });
    assert(headingOrder.every(function (index, position) {
        return index !== -1 && (position === 0 || index > headingOrder[position - 1]);
    }), "the sections render in level order");

    assert(html.indexOf("Reach every city") !== -1, "the company root title renders");
    assert(html.indexOf("Open the north depot") !== -1, "the nested child renders");
    assert(/<ul class="hierarchy-children" role="group">[\s\S]*Open the north depot[\s\S]*<\/ul>/.test(html),
        "the child is nested inside its parent, not listed flat");
    assert(html.indexOf('aria-level="1"') !== -1 && html.indexOf('aria-level="2"') !== -1,
        "each tree node declares its depth");
    assert(html.indexOf('aria-expanded="true"') !== -1, "a parent node is expandable");
    assert(html.indexOf(">50%<") !== -1, "the root score renders as a percentage");
    assert(html.indexOf(">25%<") !== -1, "the child score renders as a percentage");
    assert(/hierarchy-node-status[^>]*>On track</.test(html), "the status is written out");
    assert(/hierarchy-node-status[^>]*>At risk</.test(html), "the child status is written out");
    assert(html.indexOf('role="tree"') !== -1 && html.indexOf('role="treeitem"') !== -1,
        "the sections are real ARIA trees");

    assert.strictEqual(app.hierarchyCount(hierarchy), 2, "the count covers roots and children");
    const index = app.indexHierarchy(hierarchy);
    assert(index["obj-department"] && index["obj-department"].title === "Open the north depot",
        "the node index resolves a nested objective for opening");

    const list = app.alignmentListHtml(hierarchy);
    assert(list.indexOf('class="alignment-open"') !== -1, "the flat alignment list stays available");
    assert(list.indexOf('data-depth="1"') !== -1, "the flat list keeps the tree depth");
}

function testEmptyAndErrorStatesRenderText() {
    const { app } = scenario();
    const empty = app.mergeHierarchy({ levels: [] });
    const html = app.hierarchyHtml(empty);

    ["No company objectives yet.", "No department objectives yet.",
        "No team objectives yet.", "No individual objectives yet."].forEach(function (text) {
        assert(html.indexOf(text) !== -1, "the empty state says: " + text);
    });
    assert.strictEqual((html.match(/class="hierarchy-section"/g) || []).length, 4,
        "every level still gets a labelled section when the payload is empty");
    assert(html.indexOf("hierarchy-node") === -1, "no node is invented for an empty level");
    assert(app.alignmentListHtml(empty).indexOf("This hierarchy has no objectives yet.") !== -1,
        "the alignment list explains an empty forest");

    const error = app.hierarchyErrorHtml();
    assert(error.indexOf("Hierarchy unavailable.") !== -1, "the error state names the failure");
    assert(error.indexOf('data-hierarchy-retry="true"') !== -1, "the error state offers a retry");
    assert(error.indexOf('role="alert"') !== -1, "the error state is announced");

    assert.strictEqual(app.objectivesEmptyMessage(), "No objectives yet",
        "with no filter the list keeps its generic empty state");
    app.state.filters.level = "team";
    assert.strictEqual(app.objectivesEmptyMessage(), "No team objectives yet.",
        "a level filter explains the empty list by level");
}

// End-to-end of the read: the boot module fetches the by-level endpoint and
// writes the four sections into the host it owns.
async function testLoadHierarchyFetchesByLevel() {
    const host = { innerHTML: "", querySelectorAll: function () { return []; } };
    const list = { innerHTML: "" };
    const status = { textContent: "" };
    const instance = scenario({
        elements: {
            "goals-hierarchy-sections": host,
            "goals-alignment-items": list,
            "hierarchy-status": status
        }
    });
    instance.net.handler = function () {
        return Promise.resolve({ ok: true, json: function () { return Promise.resolve(BY_LEVEL_PAYLOAD); } });
    };
    await instance.app.loadHierarchy();

    assert.strictEqual(instance.net.url, "/api/goals/alignment/by-level",
        "the tree reads the by-level endpoint, not the flat one");
    assert.strictEqual((host.innerHTML.match(/class="hierarchy-section"/g) || []).length, 4,
        "the response renders as four sections");
    assert(host.innerHTML.indexOf("Reach every city") !== -1, "the root title renders");
    assert(host.innerHTML.indexOf("Open the north depot") !== -1, "the nested child renders");
    assert(list.innerHTML.indexOf("Reach every city") !== -1,
        "the alignment list is filled from the same forest");
    assert(instance.app.state.hierarchyError === "", "a successful read clears the error flag");
    assert(instance.app.hierarchyCount(instance.app.state.hierarchy) === 2,
        "the loaded forest is kept in state");
}

// A failed read explains itself: "Hierarchy unavailable" plus a retry, and no
// objective is invented.
async function testLoadHierarchyFailureRendersTheErrorState() {
    const host = { innerHTML: "", querySelectorAll: function () { return []; } };
    const list = { innerHTML: "" };
    const status = { textContent: "" };
    const instance = scenario({
        elements: {
            "goals-hierarchy-sections": host,
            "goals-alignment-items": list,
            "hierarchy-status": status
        }
    });
    instance.net.handler = function () {
        return Promise.resolve({ ok: false, status: 503, json: function () { return Promise.resolve({}); } });
    };
    await instance.app.loadHierarchy();

    assert(host.innerHTML.indexOf("Hierarchy unavailable.") !== -1,
        "the error state is rendered in the host");
    assert(host.innerHTML.indexOf('data-hierarchy-retry="true"') !== -1,
        "the retry control is offered");
    assert(host.innerHTML.indexOf("hierarchy-node") === -1, "no node is invented on failure");
    assert.strictEqual(instance.app.state.hierarchyError, "unavailable",
        "the failure is recorded for the next reload check");
    assert.strictEqual(instance.app.state.hierarchy, null, "no stale forest is kept");
}

function testMarkupWiresTheTreeViewAndTheFilter() {
    assert(GOALS_HTML.indexOf('id="goals-level-filter"') !== -1,
        "the header has a level filter");
    ["all", "company", "department", "team", "individual"].forEach(function (value) {
        assert(GOALS_HTML.indexOf('value="' + value + '"') !== -1,
            "the filter offers " + value);
    });
    assert(/id="goals-level-filter"[\s\S]*?data-i18n="goals-level-all"/.test(GOALS_HTML),
        "the filter takes its labels from the catalogue");

    assert(GOALS_HTML.indexOf('id="goals-hierarchy-sections"') !== -1,
        "the tree view owns the by-level host");
    assert(GOALS_HTML.indexOf('id="goals-alignment-items"') !== -1,
        "the flat alignment list host exists");

    const treeBlock = GOALS_HTML.slice(
        GOALS_HTML.indexOf('id="tree-view"'),
        GOALS_HTML.indexOf('id="list-view"')
    );
    assert(treeBlock.indexOf("hx-get=\"/api/goals/alignment\"") === -1,
        "the tree view no longer dumps the alignment JSON through hx-get");
    assert(treeBlock.indexOf("hx-trigger") === -1 && treeBlock.indexOf("hx-swap") === -1,
        "the tree view has no HTMX trigger: it loads client-side");

    assert(GOALS_HTML.indexOf('/suite/goals/goals-hierarchy.css') !== -1,
        "the hierarchy stylesheet is loaded");
    [
        "modules/14_hierarchy_model.js",
        "modules/14b_hierarchy_view.js",
        "modules/14c_hierarchy_boot.js",
        "modules/14d_objective_form.js"
    ].forEach(function (module) {
        assert(GOALS_HTML.indexOf(module) !== -1, module + " is loaded");
    });
}

async function main() {
    testValidateLevelUnitsMirrorsTheServer();
    testLevelFieldIsSent();
    testLevelFilterBuildsTheQuery();
    testByLevelResponseRendersFourSections();
    testEmptyAndErrorStatesRenderText();
    await testLoadHierarchyFetchesByLevel();
    await testLoadHierarchyFailureRendersTheErrorState();
    testMarkupWiresTheTreeViewAndTheFilter();
    console.log("3251_hierarchy_test: 8 scenarios passed");
}

main().catch(function (error) {
    console.error(error);
    process.exit(1);
});
