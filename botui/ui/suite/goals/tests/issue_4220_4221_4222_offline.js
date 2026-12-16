#!/usr/bin/env node
"use strict";

// #4220/#4221/#4222 — offline regressions for partial review state, page
// walking, briefing counts/distinction and preview-confirmed follow-up rules.
const fs = require("fs");
const path = require("path");
const { assert, element, load } = require("./3373_3374_harness.js");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function response(status, body) {
    return Promise.resolve({
        ok: status >= 200 && status < 300,
        status: status,
        json: () => Promise.resolve(body),
    });
}

function item(id, extra) {
    return Object.assign({
        objective_id: "obj-" + id, objective_title: "Objective " + id,
        key_result_id: id, key_result_title: "Result " + id, period: "q4-2026",
        level: "team", owner_id: "owner-1", owner_name: "Ada", unit: "x",
        department_id: null, team_id: "team-1", team_name: "Growth",
        baseline: 0, current: 3, target: 10, trend: -1,
        last_evidence_at: "2026-12-10T10:00:00Z", last_evidence_source: "auto",
        due_date: "2026-12-01", days_overdue: 12, evidence_age_days: 20,
        has_data: true, categories: ["behind_pace"], reasons: ["behind_pace"],
        next_action: "review", run_id: null, task_id: null,
        run_status: null, run_reason: null,
    }, extra || {});
}

function reviewEnv(fetchImpl) {
    const elements = {
        "goals-review-list": element("goals-review-list"),
        "goals-review-status": element("goals-review-status"),
        "goals-review-briefing": element("goals-review-briefing"),
        "goals-review-incomplete": element("goals-review-incomplete"),
        "goals-review-period": element("goals-review-period"),
        "goals-review-owner": element("goals-review-owner"),
        "goals-review-team": element("goals-review-team"),
    };
    const instance = load([
        "01_state_utils.js",
        "17_weekly_review.js",
        "17b_review_briefing.js",
    ], { elements: elements, fetch: fetchImpl });
    return { app: instance.app, elements: elements, window: instance.window };
}

(async () => {
    // #4220 — an empty page with a cursor/has_more/truncated is never all-clear.
    let env = reviewEnv(() => response(200, {
        items: [], counts: {}, total: 501, authorized_total: 501,
        cursor: "c100", next_cursor: "c100", has_more: true,
        truncated: false, complete: true,
        filter_options: {
            periods: ["q4-2026"],
            owners: [{ id: "owner-1", name: "Ada" }],
            teams: [{ id: "team-z", name: "Z Team" }],
        },
    }));
    await env.app.loadWeeklyReview();
    let html = env.elements["goals-review-list"].innerHTML;
    assert(html.indexOf("Nothing needs review") === -1,
        "a partial empty page never declares all-clear");
    assert(html.indexOf("partial") !== -1, "the partial state is explicit");
    assert(env.elements["goals-review-incomplete"].hidden === false,
        "the incomplete region is visible");
    assert(env.app.reviewIsIncomplete(env.app.reviewState()),
        "the review is marked incomplete");
    assert(env.elements["goals-review-team"].innerHTML.indexOf("Z Team") !== -1,
        "filter options come from the independent options payload");

    // A truncated scan is also incomplete and offers retry.
    env = reviewEnv(() => response(200, {
        items: [], counts: {}, total: 5001, truncated: true, complete: false,
    }));
    await env.app.loadWeeklyReview();
    assert(env.elements["goals-review-incomplete"].innerHTML.indexOf("Retry") !== -1,
        "a truncated review exposes retry");
    assert(env.elements["goals-review-list"].innerHTML.indexOf("Nothing needs review") === -1,
        "a truncated review never declares all-clear");

    // Only a complete successful zero-match answer says nothing needs review.
    env = reviewEnv(() => response(200, {
        items: [], counts: {}, total: 0, complete: true, truncated: false, has_more: false,
    }));
    await env.app.loadWeeklyReview();
    assert(env.elements["goals-review-list"].innerHTML.indexOf("Nothing needs review") !== -1,
        "a complete zero-match review says nothing needs review");

    // Walking pages by cursor has no gaps or duplicates.
    const all = Array.from({ length: 501 }, (_, index) => item("kr-" + index));
    let cursor = null;
    env = reviewEnv((url) => {
        const match = /cursor=([^&]+)/.exec(String(url));
        cursor = match ? decodeURIComponent(match[1]) : null;
        const start = cursor ? Number(cursor.replace(/^c/, "")) : 0;
        const slice = all.slice(start, start + 100);
        const end = start + slice.length;
        return response(200, {
            items: slice, counts: {}, total: all.length,
            cursor: end < all.length ? "c" + end : null,
            has_more: end < all.length, complete: true, truncated: false,
        });
    });
    await env.app.loadWeeklyReview();
    assert.strictEqual(env.app.reviewState().items.length, 100, "first page is bounded");
    let guard = 0;
    while (env.app.reviewState().hasMore && guard < 10) {
        await env.app.loadMoreWeeklyReview();
        guard += 1;
    }
    const ids = env.app.reviewState().items.map((entry) => entry.key_result_id);
    assert.strictEqual(ids.length, 501, "every page is walked");
    assert.strictEqual(new Set(ids).size, 501, "no duplicate rows across pages");

    // #4221 — briefing distinguishes first review from zero change, and shows
    // new/worsened/unresolved/recovered with exact counts.
    env = reviewEnv(() => response(200, {
        items: [item("kr-1")], counts: { behind_pace: 1 }, total: 1, complete: true,
        briefing: {
            first_review: true, complete: true, period: "q4-2026",
            counts: { new: 1, worsened: 0, unresolved: 0, recovered: 0 },
            decisions: [{
                key_result_id: "kr-1", key_result_title: "Result kr-1",
                next_action: "review", change: "new", carried: false,
                recovery_proposal: { expected_value: 10, expected_delta: 7 },
            }],
            stale_evidence: [{
                key_result_id: "kr-1", key_result_title: "Result kr-1",
                evidence_age_days: 15, last_evidence_at: "2026-12-01T10:00:00Z",
                owner_name: "Ada",
            }],
            items: [{
                change: "new", item: item("kr-1"),
                recovery_proposal: { expected_value: 10, expected_delta: 7 },
            }],
        },
    }));
    await env.app.loadWeeklyReview();
    const briefing = env.elements["goals-review-briefing"].innerHTML;
    assert(briefing.indexOf("Weekly briefing") !== -1, "the briefing view is rendered");
    assert(briefing.indexOf("First review") !== -1, "first review is distinguished");
    assert(briefing.indexOf("Worsened: <strong>0") !== -1, "exact counts are shown");
    assert(briefing.indexOf("Decisions due") !== -1, "decisions due are shown");
    assert(briefing.indexOf("Stale evidence") !== -1, "stale evidence is shown");
    assert(briefing.indexOf("days since evidence") !== -1, "evidence age is shown");
    assert(briefing.indexOf("Preview recovery action") !== -1,
        "a factual recovery proposal can be requested without AI");

    // First review and zero change must not look the same.
    env.app.reviewState().briefing.first_review = false;
    env.app.reviewState().briefing.counts = { new: 0, worsened: 0, unresolved: 0, recovered: 0 };
    env.app.reviewState().briefing.decisions = [];
    env.app.reviewState().briefing.stale_evidence = [];
    env.app.renderReviewBriefing(env.app.reviewState());
    const zero = env.elements["goals-review-briefing"].innerHTML;
    assert(zero.indexOf("No change since the previous review.") !== -1,
        "zero change is distinguished from a first review");
    assert(zero.indexOf("First review") === -1, "zero change is not a first review");

    // #4222 — preview payload is stable per idempotency key and requires
    // confirmation; verification rejects completion/manual/old readings.
    const model = load([
        "01_state_utils.js",
        "17d_followup_view.js",
        "17c_review_followup.js",
    ], { elements: {}, fetch: () => response(200, {}) });
    const context = {
        key_result: {
            id: "kr-1", title: "Stock cover", unit: "days", baseline: 45,
            current: 45, target: 30, last_evidence_at: "2026-12-10T10:00:00Z",
            last_evidence_source: "auto", trend: 0,
        },
        assignees: [{ id: "user-2", name: "Grace" }],
    };
    const firstPreview = model.app.buildAssignmentPreview(context, {
        action: "Reduce stock cover", assignee_id: "user-2",
        due_date: "2026-12-20", expected_value: "30",
    }, null);
    assert.strictEqual(firstPreview.payload.confirmed, false,
        "preview is not yet confirmed");
    assert.strictEqual(firstPreview.payload.expected_value, 30,
        "expected measurable value is carried into the preview");
    assert.strictEqual(firstPreview.summary.direction, "decrease",
        "a lower target keeps its direction");
    const retryPreview = model.app.buildAssignmentPreview(context, {
        action: "Reduce stock cover", assignee_id: "user-2",
        due_date: "2026-12-20", expected_value: "30",
    }, firstPreview.payload.idempotency_key);
    assert.strictEqual(retryPreview.payload.idempotency_key,
        firstPreview.payload.idempotency_key,
        "a retry reuses the same idempotency key");

    assert(model.app.followupVerificationLabel({ status: "verified", observed_value: 30,
        verified_at: "2026-12-12T10:00:00Z" }).indexOf("Verified") === 0,
        "a verified outcome names the trusted reading");
    assert(model.app.followupVerificationLabel({ status: "pending_reading", expected_value: 30 })
        .indexOf("trusted reading") !== -1,
        "a pending reading is not announced as verified");

    // Source contracts for server and UI.
    const reviewQuery = read("botserver/crates/botanalytics/src/goals/review_query.rs");
    assert(reviewQuery.indexOf("LIMIT $9") !== -1 && reviewQuery.indexOf("VISIBILITY_PREDICATE") !== -1,
        "review applies scope and filters before the bounded limit");
    assert(reviewQuery.indexOf("REVIEW_SCAN_LIMIT") !== -1, "review scan stays bounded");
    assert(reviewQuery.indexOf("load_filter_options") !== -1,
        "filter options are loaded independently of the page");
    const review = read("botserver/crates/botanalytics/src/goals/review.rs");
    assert(review.indexOf("\"cursor\"") !== -1 && review.indexOf("\"truncated\"") !== -1,
        "review returns cursor and truncated state");
    assert(review.indexOf("\"authorized_total\"") !== -1, "review returns full authorized counts");
    const cadence = read("botserver/crates/botanalytics/src/goals/cadence.rs");
    assert(cadence.indexOf("CATEGORY_MISSED_DEADLINE") !== -1 &&
        cadence.indexOf("CATEGORY_BEHIND_PACE") !== -1 &&
        cadence.indexOf("CATEGORY_FAILED_AUTOMATION") !== -1,
        "cadence separates deadline, pace, evidence and automation reasons");
    const briefingSource = read("botserver/crates/botanalytics/src/goals/briefing.rs");
    assert(briefingSource.indexOf("record_briefing_once") !== -1 &&
        briefingSource.indexOf("pg_advisory_xact_lock") !== -1,
        "weekly briefing delivery is idempotent under retry");
    assert(briefingSource.indexOf("first_review") !== -1 &&
        briefingSource.indexOf("recovered") !== -1,
        "briefing distinguishes first review, recovered and change counts");
    const followups = read("botserver/crates/botanalytics/src/goals/followups.rs");
    assert(followups.indexOf("preview_confirmation_required") !== -1,
        "assignment requires preview confirmation");
    assert(followups.indexOf("entity_links") !== -1 &&
        followups.indexOf("'key_result'") !== -1,
        "follow-up persists the durable key-result entity link");
    assert(followups.indexOf("FollowUpReassigned") !== -1,
        "reassignment writes an audit entry");
    assert(followups.indexOf("ON CONFLICT (id) DO NOTHING") !== -1 &&
        followups.indexOf("pg_advisory_xact_lock") !== -1,
        "duplicate submit creates exactly one task");
    const rules = read("botserver/crates/botanalytics/src/goals/followup_rules.rs");
    assert(rules.indexOf("is_trusted_source") !== -1 &&
        rules.indexOf("reading.created_at > completed_at") !== -1,
        "only a subsequent trusted reading verifies impact");
    const followupUi = read("botui/ui/suite/goals/modules/17c_review_followup.js");
    assert(followupUi.indexOf("data-followup-preview") !== -1 &&
        followupUi.indexOf("data-followup-confirm") !== -1 &&
        followupUi.indexOf("data-followup-reassign") !== -1,
        "the UI previews/confirms assignment and supports reassignment");
    assert(followupUi.indexOf("approvalsHtml") !== -1 &&
        read("botui/ui/suite/goals/modules/17d_followup_view.js").indexOf("Actual approvals waiting") !== -1,
        "actual approvals are rendered separately from work in progress");

    console.log("4220 4221 4222 review/briefing/followup: PASS");
})().catch((error) => {
    console.error("4220 4221 4222 review/briefing/followup: FAIL", error);
    process.exit(1);
});
