//! Offline tests for #4297 publication fixes: idempotent project/task ids,
//! auto-resume, consent separation, approval binding and scope guards.

use super::publish::{
    publication_idempotency_key, publication_status, resolve_revalidation_flags,
    resolve_task_project_id,
};
use super::review::build_notifications;
use super::types::*;
use crate::goals_types::GoalsError;
use std::collections::BTreeMap;
use uuid::Uuid;

#[test]
fn publication_idempotency_key_is_subset_order_invariant() {
    let draft_id = Uuid::new_v4();
    let first = publication_idempotency_key(
        draft_id,
        4,
        Some(&["init:b".to_string(), "init:a".to_string()]),
    );
    let second = publication_idempotency_key(
        draft_id,
        4,
        Some(&["init:a".to_string(), "init:b".to_string()]),
    );
    assert_eq!(first, second);
    assert_ne!(
        first,
        publication_idempotency_key(draft_id, 4, None),
        "subset and full publication keys stay distinct"
    );
}

#[test]
fn task_requires_actual_created_project_id_and_never_falls_back() {
    let project_id = Uuid::new_v4();
    let mut created = BTreeMap::new();
    assert!(matches!(
        resolve_task_project_id(false, Some("init:1"), &created),
        Err(GoalsError::NotFound(_))
    ));
    created.insert("project:init:1".to_string(), project_id);
    assert_eq!(
        resolve_task_project_id(false, Some("init:1"), &created),
        Ok(Some(project_id))
    );
    assert_eq!(
        resolve_task_project_id(true, Some("init:1"), &BTreeMap::new()),
        Ok(None),
        "standalone task keeps no project link"
    );
}

#[test]
fn revalidation_flags_are_anded_with_server_checks_and_role() {
    let client_all_true = RevalidationInput {
        role_valid: Some(true),
        unit_membership_valid: Some(true),
        project_dates_valid: Some(true),
        availability_valid: Some(true),
        financial_source_revision: Some("forged".to_string()),
        note: None,
    };
    let (role, membership, dates, availability) = resolve_revalidation_flags(
        Some(&client_all_true),
        "vp",
        false,
        false,
        true,
    );
    assert!(role);
    assert!(!membership, "client true cannot override invalid membership");
    assert!(!dates, "client true cannot override invalid project dates");
    assert!(availability);
    let (observer_role, _, _, _) =
        resolve_revalidation_flags(None, "read_only_observer", true, true, true);
    assert!(!observer_role, "observer never revalidates as eligible");
}

#[test]
fn notification_send_consent_is_separate_from_autotask_and_outreach() {
    let draft_id = Uuid::new_v4();
    let recipient = Uuid::new_v4();
    let mut names = BTreeMap::new();
    names.insert(recipient, "Sales Lead".to_string());
    let preview = build_notifications(
        draft_id,
        4,
        &[recipient],
        &names,
        Some("Preview"),
        false,
        true,
    );
    let first = preview.first().map(|item| item.send_authorized);
    assert_eq!(first, Some(false));
    assert_eq!(preview.first().map(|item| item.outreach_authorized), Some(true));
    let preview = build_notifications(
        draft_id,
        4,
        &[recipient],
        &names,
        Some("Preview"),
        true,
        false,
    );
    assert_eq!(preview.first().map(|item| item.send_authorized), Some(true));
    assert_eq!(preview.first().map(|item| item.outreach_authorized), Some(false));
    assert!(preview.first().map(|item| !item.sent).unwrap_or(false));
    assert!(preview
        .first()
        .map(|item| item.separate_consent_required)
        .unwrap_or(false));
}

fn reconciliation(has_gap: bool, has_over_allocation: bool) -> ContributionReconciliation {
    ContributionReconciliation {
        target_delta: "0.00".to_string(),
        approved_delta: "0.00".to_string(),
        allocated_incremental: "0.00".to_string(),
        uncovered: "0.00".to_string(),
        over_allocated: "0.00".to_string(),
        has_duplicate_coverage: false,
        has_gap,
        has_over_allocation,
        duplicate_coverage: Vec::new(),
        gaps: Vec::new(),
        over_allocations: Vec::new(),
        supporting_total: "0.00".to_string(),
        non_revenue_components: Vec::new(),
        supports_not_revenue: false,
    }
}

#[test]
fn publication_status_reports_incomplete_or_partial_honestly() {
    let mut item = PublishedItem {
        item_key: "project:init:1".to_string(),
        app: "project".to_string(),
        stable_id: Uuid::new_v4(),
        title: "Campaign".to_string(),
        status: "created".to_string(),
        created_id: None,
        error: None,
        attempts: 1,
        owner_id: None,
        linked_keys: Vec::new(),
        pre_existing: false,
        skipped: false,
    };
    let clean = reconciliation(false, false);
    assert_eq!(publication_status(&[item.clone()], &clean), "complete");
    item.status = "failed".to_string();
    assert_eq!(publication_status(&[item], &clean), "incomplete");
    let gap = reconciliation(true, false);
    let mut created = PublishedItem {
        item_key: "task:1".to_string(),
        app: "tasks".to_string(),
        stable_id: Uuid::new_v4(),
        title: "Task".to_string(),
        status: "created".to_string(),
        created_id: None,
        error: None,
        attempts: 1,
        owner_id: None,
        linked_keys: Vec::new(),
        pre_existing: false,
        skipped: false,
    };
    assert_eq!(publication_status(&[created.clone()], &gap), "partial");
    created.status = "reused".to_string();
    assert_eq!(publication_status(&[created], &gap), "partial");
}

#[test]
fn publish_source_contract_orders_scope_before_approval_and_uses_new_consent() {
    let publish = include_str!("publish.rs");
    let handlers = include_str!("handlers.rs");
    let store = include_str!("store.rs");
    let plan_start = publish
        .find("pub fn publish_plan(")
        .unwrap_or(0);
    let plan = &publish[plan_start..];
    let scope = plan
        .find("apply_subset_selection(draft, subset)")
        .unwrap_or(usize::MAX);
    let approval = plan
        .find("validate_approval_for_publish(draft, request, actor_role)")
        .unwrap_or(0);
    assert!(scope < approval, "subset/reject must apply before approval validation");
    assert!(publish.contains("botproject::merge_published_items"));
    assert!(!publish.contains(".or_else(|| initiative.map(|value| value.initiative_id))"));
    assert!(publish.contains("request.notification_send_consent.unwrap_or(false)"));
    assert!(!publish.contains("request.autotask_consent.unwrap_or(false),\n        request.outreach_consent.unwrap_or(false)"));
    assert!(publish.contains("let resume_record = existing.as_ref().filter(|record| {"));
    assert!(publish.contains("(record.status == \"incomplete\" || record.status == \"in_progress\")"));
    assert!(publish.contains("let current_source_revision = draft.revenue.source_revision.clone();"));
    assert!(!publish.contains("input\n        .and_then(|value| value.financial_source_revision.clone())"));
    assert!(store.contains("pub(crate) fn load_latest_publication"));
    assert!(handlers.contains("fn require_plan_scope("));
    assert!(handlers.contains("botproject::sync_registered_services_from_db().await"));
    assert!(!handlers.contains("if !led.is_empty() && !scope_covers_draft"));
    assert!(handlers.contains("editor_without_department_scope"));
    assert!(handlers.contains("publisher_without_department_scope"));
    assert!(handlers.contains("rejector_without_department_scope"));
    assert!(handlers.contains("canceller_without_department_scope"));
}

#[test]
fn project_replay_reports_reuse_for_the_same_stable_id() {
    use super::publish::project_merge_result;
    let id = Uuid::new_v4();
    let mut outcome = botproject::PublishedMergeOutcome::default();
    outcome.inserted_projects.push(id);
    outcome.changed = true;
    assert_eq!(project_merge_result(id, &outcome), (id, false));
    let replay = botproject::PublishedMergeOutcome::default();
    assert_eq!(project_merge_result(id, &replay), (id, true));
}

#[test]
fn missing_project_source_stays_failed_for_a_safe_retry() {
    let publish = include_str!("publish.rs");
    let start = publish.find("fn apply_project_item(").unwrap_or(0);
    let end = publish.find("fn apply_task_item(").unwrap_or(publish.len());
    let project_apply = &publish[start..end];
    assert!(project_apply.contains("initiative_not_found:{key}"));
    assert!(project_apply.contains("return Err(GoalsError::NotFound(format!("));
    assert!(
        !project_apply.contains("return Ok((item.stable_id, false));"),
        "a project without its source initiative must not be reported as created"
    );
}

#[test]
fn failures_distinguish_unavailable_parents_from_snapshot_errors() {
    use super::publish::publication_failure;
    assert_eq!(
        publication_failure("tasks", &GoalsError::NotFound("project_not_created:private".into())),
        "project_not_created"
    );
    assert_eq!(
        publication_failure("project", &GoalsError::Database(
            "project storage failed: project snapshot parse failed: private".into()
        )),
        "project_snapshot_invalid"
    );
    assert_eq!(
        publication_failure("tasks", &GoalsError::Database("private".into())),
        "task_or_link_failed"
    );
}

#[test]
fn skipped_work_is_never_full_coverage() {
    let skipped = PublishedItem {
        item_key: "project:excluded".into(),
        app: "project".into(),
        stable_id: Uuid::new_v4(),
        title: "Excluded".into(),
        status: "skipped".into(),
        created_id: None,
        error: None,
        attempts: 0,
        owner_id: None,
        linked_keys: Vec::new(),
        pre_existing: false,
        skipped: true,
    };
    assert_eq!(publication_status(&[skipped], &reconciliation(false, false)), "partial");
}
