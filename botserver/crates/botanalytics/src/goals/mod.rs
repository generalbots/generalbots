pub(crate) use crate::goals_types::*;
pub(crate) use crate::schema::{
    okr_alert_rules, okr_alerts, okr_checkins, okr_commitment_revisions, okr_key_results,
    okr_objective_grades, okr_objectives, okr_org_unit_members, okr_org_units, okr_templates,
};
pub(crate) use crate::{AuthenticatedUser, DbPool, GetBotContextFn};
pub(crate) use axum::{
    extract::{Path, Query, State},
    routing::{delete, get, post},
    Json, Router,
};
pub(crate) use bigdecimal::{BigDecimal, ToPrimitive};
pub(crate) use chrono::Utc;
pub(crate) use diesel::prelude::*;
pub(crate) use log::info;
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;

pub(crate) fn bot_for_branch(pool: &DbPool, branch_id: Uuid) -> Uuid {
    let Ok(mut conn) = pool.get() else {
        return Uuid::nil();
    };
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .order((
            botschema::bots::is_default.desc(),
            botschema::bots::created_at.asc(),
        ))
        .select(botschema::bots::id)
        .first(&mut conn)
        .unwrap_or(Uuid::nil())
}

#[derive(QueryableByName)]
struct ViewerIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// Every user id that counts as "mine" for objective visibility (#3037).
///
/// A directory-backed account has a different cloud JWT subject and `users`
/// primary key, so the row resolved from the verified email is included too.
/// One helper for the list and the goal picker keeps both on the same rule.
pub(crate) fn viewer_ids(pool: &DbPool, user: &AuthenticatedUser) -> Vec<Uuid> {
    let mut ids = vec![user.user_id];
    let Some(email) = user.email.as_deref() else {
        return ids;
    };
    let Ok(mut conn) = pool.get() else {
        info!("goals: viewer id lookup skipped: no database connection");
        return ids;
    };
    match diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1)")
        .bind::<diesel::sql_types::Text, _>(email)
        .load::<ViewerIdRow>(&mut conn)
    {
        Ok(rows) => ids.extend(rows.into_iter().map(|row| row.id)),
        Err(error) => info!("goals: viewer id lookup failed: {error}"),
    }
    ids
}

/// Whether `owner_id`'s objective with `visibility` may be offered to a viewer.
///
/// A private objective stays with its owner, even when the viewer is an admin
/// (#3037). Team and organization objectives are visible inside the branch;
/// the `is_admin` argument is kept so callers stay explicit about the role they
/// evaluated, but it never widens a private objective.
pub(crate) fn goal_visible_to(
    owner_id: Uuid,
    visibility: &str,
    viewer_ids: &[Uuid],
    _is_admin: bool,
) -> bool {
    if visibility.eq_ignore_ascii_case("private") {
        return viewer_ids.contains(&owner_id);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_objective_record_creation() {
        let now = Utc::now();
        let objective = ObjectiveRecord {
            id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            bot_id: Uuid::new_v4(),
            owner_id: Uuid::new_v4(),
            parent_id: None,
            title: "Test Objective".to_string(),
            description: Some("Test description".to_string()),
            period: "Q1 2025".to_string(),
            period_start: None,
            period_end: None,
            status: "draft".to_string(),
            progress: BigDecimal::from(0),
            visibility: "team".to_string(),
            weight: BigDecimal::from(1),
            tags: vec![Some("test".to_string())],
            created_at: now,
            updated_at: now,
            branch_id: Uuid::new_v4(),
            archived_at: None,
            level: "individual".to_string(),
            department_id: None,
            team_id: None,
        };

        assert_eq!(objective.title, "Test Objective");
        assert_eq!(objective.status, "draft");
        assert_eq!(objective.progress, BigDecimal::from(0));
    }

    #[test]
    fn test_key_result_record_creation() {
        let now = Utc::now();
        let key_result = KeyResultRecord {
            id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            bot_id: Uuid::new_v4(),
            objective_id: Uuid::new_v4(),
            owner_id: Uuid::new_v4(),
            title: "Test Key Result".to_string(),
            description: Some("Test KR description".to_string()),
            metric_type: "numeric".to_string(),
            start_value: BigDecimal::from(0),
            target_value: BigDecimal::from(100),
            current_value: BigDecimal::from(0),
            unit: Some("units".to_string()),
            weight: BigDecimal::from(1),
            status: "not_started".to_string(),
            due_date: None,
            scoring_type: "linear".to_string(),
            created_at: now,
            updated_at: now,
            branch_id: Uuid::new_v4(),
        };

        assert_eq!(key_result.title, "Test Key Result");
        assert_eq!(key_result.metric_type, "numeric");
        assert_eq!(key_result.target_value, BigDecimal::from(100));
        assert_eq!(key_result.status, "not_started");
    }

    #[test]
    fn test_check_in_record_creation() {
        let now = Utc::now();
        let check_in = CheckInRecord {
            id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            bot_id: Uuid::new_v4(),
            key_result_id: Uuid::new_v4(),
            user_id: Uuid::new_v4(),
            previous_value: Some(BigDecimal::from(0)),
            new_value: BigDecimal::from(50),
            note: Some("Progress update".to_string()),
            confidence: Some("high".to_string()),
            blockers: Some("No blockers".to_string()),
            source: "manual".to_string(),
            created_at: now,
            branch_id: Uuid::new_v4(),
            commitment_revision: 0,
        };

        assert_eq!(check_in.new_value, BigDecimal::from(50));
        assert_eq!(check_in.confidence, Some("high".to_string()));
    }

    #[test]
    fn goal_visible_to_is_owner_only_for_private_even_for_admins() {
        let owner = Uuid::from_u128(1);
        let peer = Uuid::from_u128(2);
        assert!(goal_visible_to(owner, "private", &[owner], false));
        assert!(goal_visible_to(owner, "private", &[owner], true));
        assert!(!goal_visible_to(owner, "private", &[peer], false));
        assert!(!goal_visible_to(owner, "private", &[peer], true));
        assert!(goal_visible_to(owner, "team", &[peer], false));
        assert!(goal_visible_to(owner, "organization", &[peer], true));
    }

    #[test]
    fn test_goals_error_display() {
        let db_error = GoalsError::Database("Connection failed".to_string());
        assert!(format!("{}", db_error).contains("Database error"));

        let not_found = GoalsError::NotFound("Objective not found".to_string());
        assert!(format!("{}", not_found).contains("not found"));

        let validation = GoalsError::Validation("Invalid input".to_string());
        assert!(format!("{}", validation).contains("Validation error"));
    }
}

mod activity;
mod activity_read;
mod autotask_outcome;
mod ai_suggest;
mod alerts;
mod alerts_apply;
mod alerts_digest;
mod alerts_eval;
mod alerts_handlers;
mod alerts_pass;
mod alerts_store;
mod alerts_types;
mod alignment;
mod briefing;
mod briefing_handlers;
mod alignment_edge;
mod alignment_tree;
mod archive;
mod check_in;
mod check_in_form;
// #4280 — versioned approved commitments and revision history for key results.
mod commitment;
mod comments;
mod cadence;
mod dashboard;
mod export;
mod export_csv;
mod export_scope;
mod export_types;
mod followup_context;
mod followup_read;
mod followup_rules;
mod followups;
mod goal_schedule;
// #4294-#4300 — growth-plan draft/review/publish/reconcile flow.
mod growth_plan;
mod request_scope;
pub use request_scope::scoped_goals_router;
mod grade_handlers;
mod grade_status;
mod grade_store;
mod grade_write;
mod hierarchy;
mod import;
mod import_apply;
mod import_model;
mod import_parse;
mod import_parse_csv;
mod import_parse_sheet;
mod import_plan;
mod import_plan_links;
mod import_plan_rows;
mod import_state;
mod import_types;
mod import_undo;
mod links;
mod list_objectives;
mod metric_pace;
mod metric_source;
mod metric_source_handlers;
mod metric_source_live;
mod metric_source_run;
mod metric_source_selector;
mod metric_source_store;
mod milestone_api_types;
mod milestone_gate_handlers;
mod milestone_handlers;
mod milestone_model;
mod milestone_project_handler;
mod milestone_preview_handler;
mod milestone_review;
mod milestone_service;
mod milestone_snapshot;
mod milestone_snapshot_types;
mod milestone_store;
mod milestone_store_types;
mod milestone_tracking_store;
mod milestone_types;
mod objective_write;
mod objective_write_update;
// #3251 — organization units, membership, width of the unit RBAC and the
// unit-aware visibility rules used by every goals read.
mod org_unit_handlers;
mod org_unit_rules;
mod org_unit_store;
mod org_unit_types;
// #3250 — custom/rolling period registry and the cycle rollover.
mod period_custom;
mod period_handlers;
mod period_resolve;
mod period_roll;
mod period_roll_plan;
mod period_roll_run;
mod period_rule;
mod period_store;
// #3252 — the goals router is its own module so the AI suggestion handler does
// not also own the whole route table.
mod routes;
mod run_failure;
mod run_ledger;
mod run_ledger_store;
mod run_policy;
mod run_state;
mod run_store;
mod review;
mod review_query;
mod review_types;
mod run_store_write;
mod scoring;
mod templates;
mod templates_apply;
mod templates_handlers;
mod templates_plan;
mod templates_seed;
mod templates_store;
mod templates_types;
mod update_key_result;

pub use activity::*;
pub use activity_read::*;
pub use ai_suggest::*;
pub use alerts_handlers::*;
pub use alerts_pass::spawn_alert_pass;
pub use alerts_types::*;
pub use alignment::{get_alignment, get_alignment_by_level};
pub(crate) use alignment_edge::{
    ensure_child_alignment, ensure_children_alignment, ensure_parent_assignment,
};
pub use archive::*;
pub use autotask_outcome::{apply_autotask_outcome, get_autotask_outcome, reverse_autotask_outcome};
pub use check_in::*;
pub use check_in_form::*;
pub use comments::*;
pub use dashboard::*;
pub use export::*;
pub use export_types::*;
pub use goal_schedule::*;
pub use growth_plan::*;
pub use commitment::{
    approve_commitment, approve_commitment_revision, get_commitment, propose_commitment_change,
    reject_commitment_revision, ApproveCommitmentRequest, CommitmentDefinition,
    CommitmentDirection, CommitmentPreview, CommitmentState, CommitDecisionRequest,
    ProposeCommitmentRequest, RevisionView, TargetChangeEvent,
};
pub use grade_handlers::*;
pub use grade_status::GradeSuggestion;
pub use hierarchy::HierarchyQuery;
pub use import::*;
pub use import_types::*;
pub use import_parse_sheet::{install_sheet_csv_parser, SheetCsvParser};
pub use links::*;
pub use list_objectives::*;
pub use metric_source_handlers::*;
pub use metric_source_live::{
    install_live_source_provider, ApiCommandRequest, LiveSourceProvider, SheetSourceRequest,
};
pub use metric_source::SourceError;
pub use milestone_api_types::{
    MilestoneError, MilestoneGateEventBody, MilestoneLinkBody, MilestoneQuery,
};
pub use milestone_gate_handlers::*;
pub use milestone_handlers::*;
pub use milestone_preview_handler::*;
pub use milestone_project_handler::*;
pub use milestone_types::*;
pub use objective_write::*;
pub use objective_write_update::*;
pub use org_unit_handlers::*;
pub(crate) use org_unit_rules::{objective_visible_in_scope, ActorScope};
pub use org_unit_types::*;
// #3250 — only the HTTP handlers are wire API; the resolver, store and roll
// plan stay crate-visible.
pub use period_handlers::{
    create_period, get_carry, get_period, list_periods, set_carry, update_period,
};
pub use period_roll_run::roll_period;
// #3252 — the Goals route table (moved out of the AI suggestion handler).
pub use routes::configure_goals_routes;
pub use briefing_handlers::{get_weekly_briefing, record_weekly_briefing};
pub use followup_context::get_review_context;
pub use followups::{
    assign_followup, reassign_followup, AssignFollowupRequest, ReassignFollowupRequest,
};
pub use review::get_weekly_review;
pub use review_types::ReviewQuery;
pub use run_ledger::*;
pub use run_ledger_store::*;
pub use run_policy::*;
pub use run_state::*;
pub use run_store::*;
pub use scoring::{key_result_attainment, key_result_progress_percent, key_result_reached, ScoringType};
pub(crate) use templates::*;
pub use templates_apply::*;
pub use templates_handlers::*;
pub(crate) use templates_plan::*;
pub(crate) use templates_seed::*;
pub use templates_types::*;
pub use update_key_result::*;

// #3248 — grading internals are crate visible, not part of the wire API.
pub(crate) use grade_status::*;
pub(crate) use grade_store::*;
pub(crate) use grade_write::*;
pub(crate) use scoring::*;

#[cfg(test)]
#[path = "run_failure_tests.rs"]
mod run_failure_tests;

#[cfg(test)]
#[path = "goal_schedule_tests.rs"]
mod goal_schedule_tests;

#[cfg(test)]
#[path = "import_tests.rs"]
mod import_tests;

#[cfg(test)]
#[path = "import_sheet_tests.rs"]
mod import_sheet_tests;

#[cfg(test)]
#[path = "metric_source_live_tests.rs"]
mod metric_source_live_tests;

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;

#[cfg(test)]
#[path = "export_roundtrip_tests.rs"]
mod export_roundtrip_tests;

#[cfg(test)]
#[path = "export_test_fixtures.rs"]
mod export_test_fixtures;

#[cfg(test)]
#[path = "run_ledger_tests.rs"]
mod run_ledger_tests;

#[cfg(test)]
#[path = "run_policy_tests.rs"]
mod run_policy_tests;

#[cfg(test)]
#[path = "run_state_test_support.rs"]
mod run_state_test_support;

#[cfg(test)]
#[path = "run_state_ledger_tests.rs"]
mod run_state_ledger_tests;

#[cfg(test)]
#[path = "run_state_tests.rs"]
mod run_state_tests;

#[cfg(test)]
#[path = "templates_tests.rs"]
mod templates_tests;

#[cfg(test)]
#[path = "org_unit_tests.rs"]
mod org_unit_tests;

#[cfg(test)]
#[path = "org_unit_visibility_tests.rs"]
mod org_unit_visibility_tests;
