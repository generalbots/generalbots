pub(crate) use crate::goals_types::*;
pub(crate) use crate::schema::{
    okr_alert_rules, okr_alerts, okr_checkins, okr_key_results, okr_objectives, okr_templates,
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
        .select(botschema::bots::id)
        .first(&mut conn)
        .unwrap_or(Uuid::nil())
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
            created_at: now,
            branch_id: Uuid::new_v4(),
        };

        assert_eq!(check_in.new_value, BigDecimal::from(50));
        assert_eq!(check_in.confidence, Some("high".to_string()));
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
mod alignment_tree;
mod check_in;
mod check_in_form;
mod comments;
mod dashboard;
mod import;
mod import_apply;
mod import_model;
mod import_parse;
mod import_plan;
mod import_plan_links;
mod import_plan_rows;
mod import_state;
mod import_types;
mod import_undo;
mod list_objectives;
mod metric_pace;
mod metric_source;
mod metric_source_handlers;
mod metric_source_run;
mod metric_source_store;
mod objective_write;
mod update_key_result;

pub use activity::*;
pub use activity_read::*;
pub use ai_suggest::*;
pub use alerts_pass::spawn_alert_pass;
pub use alerts_handlers::*;
pub use alerts_types::*;
pub(crate) use alignment::ensure_parent_assignment;
pub use alignment::get_alignment;
pub use check_in::*;
pub use check_in_form::*;
pub use comments::*;
pub use dashboard::*;
pub use import::*;
pub use import_types::*;
pub use list_objectives::*;
pub use metric_source_handlers::*;
pub use objective_write::*;
pub use update_key_result::*;

#[cfg(test)]
#[path = "import_tests.rs"]
mod import_tests;
