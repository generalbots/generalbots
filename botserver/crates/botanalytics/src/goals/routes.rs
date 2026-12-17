//! The Goals HTTP surface (#3252 moved it out of `ai_suggest.rs`).
//!
//! One router for every Goals endpoint: objectives, key results, check-ins,
//! grading, metric sources, activity, links, comments, alerts, alignment,
//! templates, periods, AI suggestions, import and export. Handlers stay in
//! their own modules; this file only wires paths, so the route table is read in
//! one place.

use super::*;
use crate::business_plan::{get_business_plan, put_business_plan};

pub fn configure_goals_routes() -> Router<(Arc<DbPool>, GetBotContextFn)> {
    Router::new()
        .merge(super::growth_plan::routes())
        .route(
            "/api/goals/objectives",
            get(list_objectives).post(create_objective),
        )
        .route(
            "/api/goals/objectives/:id",
            get(get_objective)
                .put(update_objective)
                .delete(delete_objective),
        )
        // #3249 — reversible lifecycle: archive hides the objective from the
        // active views without deleting anything, restore brings it back whole.
        .route("/api/goals/objectives/:id/archive", post(archive_objective))
        .route("/api/goals/objectives/:id/restore", post(restore_objective))
        .route(
            "/api/goals/objectives/:id/key-results",
            get(list_key_results).post(create_key_result),
        )
        // #3221 — first read of the key result itself, with its audit feed.
        .route(
            "/api/goals/key-results/:id",
            get(get_key_result)
                .put(update_key_result)
                .delete(delete_key_result),
        )
        .route(
            "/api/goals/key-results/:id/check-in",
            get(check_in_form).post(create_check_in),
        )
        // #4280 — approved commitment freeze, reasoned revision proposals,
        // preview and accept/reject decisions. Pending/rejected revisions never
        // move the active score; an archived goal stays read-only.
        .route(
            "/api/goals/key-results/:id/commitment",
            get(get_commitment),
        )
        .route(
            "/api/goals/key-results/:id/commitment/approve",
            post(approve_commitment),
        )
        .route(
            "/api/goals/key-results/:id/commitment/revisions",
            post(propose_commitment_change),
        )
        .route(
            "/api/goals/key-results/:id/commitment/revisions/:revision/approve",
            post(approve_commitment_revision),
        )
        .route(
            "/api/goals/key-results/:id/commitment/revisions/:revision/reject",
            post(reject_commitment_revision),
        )
        .route(
            "/api/goals/key-results/:id/history",
            get(get_check_in_history),
        )
        // #4270 — link a key result to accepted engineering milestones,
        // preview the measurement effect and record append-only gate events.
        .route(
            "/api/goals/key-results/:id/milestones",
            get(get_milestone_links).post(link_milestones),
        )
        .route(
            "/api/goals/key-results/:id/milestones/preview",
            post(preview_milestone_links),
        )
        .route(
            "/api/goals/key-results/:id/milestones/:link_id",
            delete(unlink_milestone),
        )
        .route(
            "/api/goals/key-results/:id/milestones/:link_id/events",
            post(record_milestone_gate_event),
        )
        .route(
            "/api/goals/milestones",
            get(list_project_milestones),
        )
        // #3375 — the AutoTask outcome of a key result: bound run, evidence,
        // the proposal waiting for review, and the audited apply/reverse
        // actions. A proposal is persisted only when the owner confirms it.
        .route(
            "/api/goals/key-results/:id/autotask",
            get(get_autotask_outcome),
        )
        .route(
            "/api/goals/key-results/:id/autotask/apply",
            post(apply_autotask_outcome),
        )
        .route(
            "/api/goals/key-results/:id/autotask/reverse",
            post(reverse_autotask_outcome),
        )
        // #3248 — grading: derive the 0–1 score from the key results, read a
        // pace-derived suggestion, and store a validated manual override.
        .route(
            "/api/goals/objectives/:id/grade",
            get(get_objective_grade).put(set_objective_grade),
        )
        .route(
            "/api/goals/key-results/:id/grade",
            get(get_key_result_grade),
        )
        // #3216 — live metric sources: attach/clear the SQL that feeds a key
        // result, and run it now ("Sync now"). SQL is admin-only.
        .route(
            "/api/goals/key-results/:id/source",
            axum::routing::put(configure_key_result_source).delete(clear_key_result_source),
        )
        .route(
            "/api/goals/key-results/:id/refresh",
            post(refresh_key_result_source),
        )
        // #3221 — audit trail and collaboration.
        .route("/api/goals/activity", get(list_activity))
        // #3218 — one goal picker for every suite activity: the link is an
        // `entity_links` row (source = activity, target = goal), so the
        // Related panel and the picker render the same record.
        .route(
            "/api/goals/links",
            get(list_goal_links)
                .post(create_goal_link)
                .delete(delete_goal_link),
        )
        .route(
            "/api/goals/comments",
            get(list_comments).post(create_comment),
        )
        .route("/api/goals/comments/:id", delete(delete_comment))
        .route("/api/goals/dashboard", get(get_dashboard))
        // #3374 — one owner-focused weekly review of overdue check-ins,
        // off-track results, failed automations and outcomes to review.
        .route("/api/goals/review", get(get_weekly_review))
        // #4221 — the VP weekly briefing: changes since the previous review,
        // stale evidence, decisions due and an idempotent delivery marker.
        .route("/api/goals/briefing", get(get_weekly_briefing))
        .route("/api/goals/briefing/record", post(record_weekly_briefing))
        // #4222 — exception detail, preview-confirmed recovery assignment and
        // audited reassignment with impact verification.
        .route(
            "/api/goals/key-results/:id/review-context",
            get(get_review_context),
        )
        .route(
            "/api/goals/key-results/:id/followups",
            post(assign_followup),
        )
        .route("/api/goals/followups/:task_id/reassign", post(reassign_followup))
        // #3217 — thresholds, reminders and the weekly digest. Rule changes are
        // admin-only inside the handlers; every query is branch-scoped.
        .route(
            "/api/goals/alert-rules",
            get(list_alert_rules).put(upsert_alert_rule),
        )
        .route("/api/goals/alert-rules/:id", delete(delete_alert_rule))
        .route("/api/goals/alerts", get(list_goal_alerts))
        .route(
            "/api/goals/alerts/in-app-delivered",
            post(mark_alerts_in_app_delivered),
        )
        .route("/api/goals/alerts/:id/ack", post(ack_goal_alert))
        .route("/api/goals/alerts/evaluate", post(evaluate_goal_alerts))
        .route("/api/goals/digest", get(goals_digest))
        .route("/api/goals/alignment", get(get_alignment))
        // #3251 — the organization-unit registry and membership.
        .route(
            "/api/goals/org-units",
            get(list_org_units).post(create_org_unit),
        )
        .route(
            "/api/goals/org-units/:id",
            get(get_org_unit)
                .put(update_org_unit)
                .delete(delete_org_unit),
        )
        .route(
            "/api/goals/org-units/:id/members",
            get(list_org_unit_members),
        )
        .route(
            "/api/goals/org-units/:id/members/:user_id",
            axum::routing::put(set_org_unit_member).delete(remove_org_unit_member),
        )
        // #3251 — the same forest grouped by the level of each root, with the
        // same optional level/department/team filters.
        .route("/api/goals/alignment/by-level", get(get_alignment_by_level))
        // #3253 — the template library: list/create in one collection route,
        // edit/delete on the row, and apply copies the skeleton into a period.
        .route(
            "/api/goals/templates",
            get(list_templates).post(create_template),
        )
        .route(
            "/api/goals/templates/:id",
            axum::routing::put(update_template).delete(delete_template),
        )
        .route("/api/goals/templates/:id/apply", post(apply_template))
        // #3250 — the period registry: define/edit a custom range, register a
        // rolling rule, read the carry opt-in and roll a cycle into its next
        // period (with `dry_run` for the preview and a typed per-objective
        // report). The key is immutable; a rollover link makes a second roll
        // idempotent.
        .route("/api/goals/periods", get(list_periods).post(create_period))
        .route(
            "/api/goals/periods/:key",
            get(get_period).put(update_period),
        )
        .route(
            "/api/goals/periods/:key/carry",
            get(get_carry).put(set_carry),
        )
        .route("/api/goals/periods/:key/roll", post(roll_period))
        // #3252 — real AI suggestions: a dry-run LLM draft with provenance
        // and a deterministic rank score, or a typed refusal. Never a template.
        .route("/api/goals/ai/suggest", post(ai_suggest))
        // #3214 — CSV/JSON import with a dry-run report, idempotent upsert by
        // source key, and an undo token that deletes only what the batch made.
        .route("/api/goals/import", post(import_goals))
        .route("/api/goals/import/undo", post(undo_import))
        // #3328 — the company business plan is a versioned view inside Goals.
        .route(
            "/api/goals/business-plan",
            get(get_business_plan).put(put_business_plan),
        )
        // #3255 — export objectives, key results, check-in history, alignment
        // and scores as JSON (round-trip) or one flat CSV (review).
        .route("/api/goals/export", get(export_goals))
}
