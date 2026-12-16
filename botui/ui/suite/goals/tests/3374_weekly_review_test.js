#!/usr/bin/env node
"use strict";

// #3374 — the weekly review renders every actionable fact and distinguishes
// missing data from zero progress.
const { assert, element, load } = require("./3373_3374_harness.js");

const ITEMS = [
    {
        objective_id: "obj-1",
        objective_title: "Grow revenue",
        key_result_id: "kr-1",
        key_result_title: "Qualified leads",
        period: "q4-2026",
        level: "team",
        owner_id: "owner-1",
        owner_name: "Ada",
        unit: "leads",
        department_id: null,
        team_id: "team-1",
        baseline: 0,
        current: 12,
        target: 20,
        trend: 3,
        last_evidence_at: "2026-12-10T10:00:00Z",
        last_evidence_source: "auto",
        due_date: "2026-12-01",
        days_overdue: 12,
        has_data: true,
        categories: ["overdue_check_in", "pending_approval", "pending_task"],
        task_id: "task-1",
        task_title: "AutoTask paused",
        next_action: "review_outcome",
        next_run_at: "2026-12-14T10:00:00Z",
        run_id: "run-1",
        run_status: "running",
        run_reason: null,
    },
    {
        objective_id: "obj-2",
        objective_title: "Retention",
        key_result_id: "kr-2",
        key_result_title: "Churn",
        period: "q4-2026",
        level: "individual",
        owner_id: "owner-2",
        owner_name: "Grace",
        unit: "%",
        department_id: null,
        team_id: "team-2",
        baseline: 5,
        current: 0,
        target: 2,
        trend: null,
        last_evidence_at: null,
        last_evidence_source: null,
        due_date: "2026-12-01",
        days_overdue: 12,
        has_data: false,
        categories: ["off_track", "missing_data"],
        next_action: "check_in",
        next_run_at: null,
        run_id: null,
        run_status: null,
        run_reason: null,
    },
    {
        objective_id: "obj-3",
        objective_title: "Efficiency",
        key_result_id: "kr-3",
        key_result_title: "Cycle time",
        period: "q4-2026",
        level: "team",
        owner_id: "owner-3",
        owner_name: "Linus",
        unit: "days",
        department_id: null,
        team_id: "team-1",
        baseline: 10,
        current: 0,
        target: 4,
        trend: -2,
        last_evidence_at: "2026-12-11T10:00:00Z",
        last_evidence_source: "manual",
        due_date: "2026-12-20",
        days_overdue: null,
        has_data: true,
        categories: ["off_track"],
        next_action: "check_in",
        next_run_at: null,
        run_id: null,
        run_status: null,
        run_reason: null,
    },
];

function response(status, body) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: () => Promise.resolve(body),
    });
}

function scenario(status) {
    const elements = {
        "goals-review-list": element("goals-review-list"),
        "goals-review-status": element("goals-review-status"),
        "goals-review-period": element("goals-review-period"),
        "goals-review-owner": element("goals-review-owner"),
        "goals-review-team": element("goals-review-team"),
    };
    const instance = load(["01_state_utils.js", "17_weekly_review.js"], {
        elements: elements,
        fetch: () => status
            ? response(status, { error: "down" })
            : response(200, { items: ITEMS, counts: { overdue_check_in: 1 } }),
    });
    return { app: instance.app, elements: elements };
}

(async () => {
    let test = scenario(0);
    await test.app.loadWeeklyReview();
    const html = test.elements["goals-review-list"].innerHTML;
    assert(test.app.reviewState().loaded, "the review is loaded");
    assert(html.indexOf("Qualified leads") !== -1, "a key result is listed");
    assert(html.indexOf("Grow revenue") !== -1, "the objective is listed");
    assert(html.indexOf("Baseline") !== -1 && html.indexOf("Current") !== -1 &&
        html.indexOf("Target") !== -1, "baseline/current/target are named");
    assert(html.indexOf("▲ +3") !== -1, "the measured trend is shown");
    assert(html.indexOf("Last evidence") !== -1 && html.indexOf("2026-12-10") !== -1,
        "the last evidence date is shown");
    assert(html.indexOf("Overdue check-in") !== -1, "an overdue check-in is a category");
    assert(html.indexOf("Outcome to review") !== -1, "a pending approval is a category");
    assert(html.indexOf("Review outcome") !== -1, "the next action is explicit");
    assert(html.indexOf("Work in progress") !== -1,
        "an open task is work in progress, not an approval");
    assert(html.indexOf("Open task") !== -1, "the task action is reachable");
    assert(html.indexOf("Ada") !== -1, "the owner is visible");
    assert(html.indexOf("No data") !== -1, "missing data has its own label");
    // Zero progress with evidence is a measured zero, not a missing value.
    assert(html.indexOf("0 days") !== -1,
        "a measured zero is rendered as a value, not as missing data");
    assert(html.indexOf("next_action") === -1, "machine labels stay out of the visible text");

    // Filters keep their state and narrow the list in place.
    test.app.reviewState().filters.owner = "owner-2";
    test.app.renderWeeklyReview();
    const filtered = test.elements["goals-review-list"].innerHTML;
    assert(filtered.indexOf("Churn") !== -1, "the matching owner remains");
    assert(filtered.indexOf("Qualified leads") === -1, "another owner is filtered out");
    test.app.reviewState().filters.owner = "";

    // Scroll position survives a re-render.
    test.app.reviewState().scroll = 42;
    test.app.renderWeeklyReview();
    assert.strictEqual(test.elements["goals-review-list"].scrollTop, 42,
        "the scroll position is restored");

    // Filters survive a reload (a saved check-in triggers one).
    test.app.reviewState().filters.period = "q4-2026";
    await test.app.loadWeeklyReview({ announce: true });
    assert.strictEqual(test.app.reviewState().filters.period, "q4-2026",
        "the period filter is not reset by the reload");
    assert(test.elements["goals-review-status"].textContent.indexOf("updated") !== -1,
        "a reload after a save announces the update");

    // A failed load is an explicit error with a retry, never an empty review.
    test = scenario(503);
    await test.app.loadWeeklyReview();
    assert(test.app.reviewState().failed, "the failure is recorded");
    assert(test.elements["goals-review-status"].textContent.indexOf("could not be loaded") !== -1,
        "the error is announced");
    assert(test.elements["goals-review-list"].innerHTML.indexOf("could not be loaded") !== -1,
        "the list shows the error, not an empty week");

    console.log("3374 weekly review: PASS");
})().catch((error) => {
    console.error("3374 weekly review: FAIL", error);
    process.exit(1);
});
