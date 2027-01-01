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
        .find("validate_approval_for_publish(conn, draft, request, actor_role)")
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

#[test]
#[ignore = "requires GOALS_TEST_DATABASE_URL and migrated schema for temporary tables"]
fn task_failure_resumes_from_durable_project_checkpoint() {
    use super::{activity::ActivityContext, publish::publish_plan, review, store};
    use diesel::{connection::SimpleConnection, Connection, PgConnection};

    let mut db = PgConnection::establish(&std::env::var("GOALS_TEST_DATABASE_URL").expect("database"))
        .expect("connect");
    db.batch_execute("SET search_path TO pg_temp;
        CREATE TEMP TABLE okr_activity_log (LIKE public.okr_activity_log INCLUDING ALL);
        CREATE TEMP TABLE okr_objectives (LIKE public.okr_objectives INCLUDING ALL);
        CREATE TEMP TABLE okr_key_results (LIKE public.okr_key_results INCLUDING ALL);
        CREATE TEMP TABLE entity_links (LIKE public.entity_links INCLUDING ALL);
        CREATE TEMP TABLE project_snapshots (LIKE public.project_snapshots INCLUDING ALL);
        CREATE TEMP TABLE okr_org_units (LIKE public.okr_org_units INCLUDING ALL);
        CREATE TEMP TABLE okr_org_unit_members (LIKE public.okr_org_unit_members INCLUDING ALL);
        CREATE TEMP TABLE tasks (LIKE public.tasks INCLUDING ALL);
        ALTER TABLE tasks ADD CONSTRAINT simulate_outage CHECK (false);")
        .expect("isolated tables");
    let input = serde_json::from_value(serde_json::json!({
        "intent": "Increase net invoiced revenue by 30% for 2026",
        "period": "annual-2026", "currency": "BRL",
        "baseline": {
            "amount": "10000000", "currency": "BRL", "source_kind": "manual",
            "metric": "net_invoiced_revenue", "source_revision": "ledger-v1",
            "manual_provenance": "Synthetic annual report", "verified": true,
            "period_complete": true, "entity_scope": "Company", "gross_or_net": "net",
            "as_of_period_start": "2025-01-01", "as_of_period_end": "2025-12-31",
            "includes_cancellations": true, "includes_returns": true, "includes_taxes": false,
            "as_of": chrono::Utc::now()
        },
        "revenue": {
            "metric": "net_invoiced_revenue", "comparison_period": "annual-2025",
            "target_period_start": "2026-01-01", "target_period_end": "2026-12-31"
        }
    })).expect("fixture request");
    let mut draft = super::cascade_tests::sample_with_request(7, None, Some(input)).expect("fixture");
    use diesel::RunQueryDsl;
    for unit in &draft.org_units {
        let now = chrono::Utc::now();
        diesel::insert_into(crate::schema::okr_org_units::table)
            .values(super::OrgUnitRecord {
                id: unit.id, org_id: draft.org_id, branch_id: draft.branch_id,
                parent_id: unit.parent_id, kind: unit.kind.clone(), name: unit.name.clone(),
                slug: unit.slug.clone(), created_at: now, updated_at: now,
            }).execute(&mut db).expect("unit");
        if let Some(user_id) = unit.lead_user_id {
            diesel::insert_into(crate::schema::okr_org_unit_members::table)
                .values(super::OrgUnitMemberRecord {
                    id: Uuid::new_v4(), org_id: draft.org_id, branch_id: draft.branch_id,
                    unit_id: unit.id, user_id, role: "lead".to_string(), created_at: now, updated_at: now,
                }).execute(&mut db).expect("lead");
        }
    }
    let ctx = ActivityContext::new(draft.org_id, Uuid::new_v4(), draft.branch_id, draft.created_by);
    draft.approval = Some(review::bind_approval_scoped(
        draft.draft_id, draft.revision, draft.created_by, "admin", None, draft.revision,
        &draft.review.plan_hash, &draft.review.diff, None, None, draft.revenue.source_revision.clone(),
    ).expect("approve"));
    store::save_draft(&mut db, ctx, &draft).expect("save");
    let request: PublishRequest = serde_json::from_value(serde_json::json!({
        "expected_revision": draft.revision, "consent": true
    })).expect("publish request");
    let failed = publish_plan(&mut db, ctx, &mut draft, &request, "admin").expect("first attempt");
    assert!(failed.incomplete && failed.resumable_action.is_some());
    assert!(failed.created_ids.keys().any(|k| k.starts_with("goal:")));
    assert!(failed.created_ids.keys().any(|k| k.starts_with("project:")));
    assert!(!failed.created_ids.keys().any(|k| k.starts_with("task:")));
    db.batch_execute("ALTER TABLE tasks DROP CONSTRAINT simulate_outage").expect("restore");
    let mut restored = store::load_draft(&mut db, ctx.org_id, ctx.branch_id, draft.draft_id)
        .expect("reload").expect("checkpoint");
    let retry = PublishRequest { resume: Some(true), consent: None, ..request.clone() };
    let done = publish_plan(&mut db, ctx, &mut restored, &retry, "admin").expect("resume");
    assert!(!done.incomplete, "{:?}", done.publication.items);
    for (key, id) in failed.created_ids {
        assert_eq!(done.created_ids.get(&key), Some(&id));
    }
    assert_eq!(done.created_ids.keys().filter(|k| k.starts_with("task:")).count(), draft.work_items.len());
    #[derive(diesel::QueryableByName)]
    struct Dependencies {
        #[diesel(sql_type = diesel::sql_types::Array<diesel::sql_types::Uuid>)]
        dependencies: Vec<Uuid>,
    }
    for work in &draft.work_items {
        let row = diesel::sql_query("SELECT dependencies FROM tasks WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(work.stable_task_id)
            .get_result::<Dependencies>(&mut db).expect("published task");
        assert_eq!(row.dependencies, work.predecessor_task_ids);
    }
    #[derive(diesel::QueryableByName)]
    struct Snapshot {
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        payload: serde_json::Value,
    }
    let snapshot = diesel::sql_query("SELECT payload FROM project_snapshots")
        .get_result::<Snapshot>(&mut db).expect("published project");
    let tasks = snapshot.payload["tasks"].as_array().expect("activities");
    let mut links = 0;
    for work in &draft.work_items {
        let Some(activity) = work.linked_project_task_id else { continue };
        let Some(task) = tasks.iter().find(|t| t["id"] == activity.to_string()) else {
            assert!(work.standalone_allowed);
            continue;
        };
        let expected: Vec<_> = draft.work_items.iter()
            .filter(|w| w.initiative_key == work.initiative_key
                && work.predecessor_keys.contains(&w.item_key))
            .filter_map(|w| w.linked_project_task_id)
            .map(|id| id.to_string()).collect();
        let actual: Vec<_> = task["dependencies"].as_array().expect("project dependencies")
            .iter().map(|d| d["predecessor_id"].as_str().expect("activity ID")).collect();
        assert_eq!(actual, expected);
        links += actual.len();
    }
    assert!(links > 0);
    let replay = publish_plan(&mut db, ctx, &mut restored, &request, "admin").expect("lost response");
    assert_eq!(replay.created_ids, done.created_ids);
    assert_eq!(replay.publication.notifications_sent, 0);

    // Verify both sources independently before introducing the mirror.
    use serde_json::json;
    let person = Uuid::new_v4();
    let mirror = Uuid::new_v4();
    let monday = chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let mut activity = tasks[0].clone();
    activity["id"] = json!(mirror);
    activity["assigned_to"] = json!([person]);
    activity["start_date"] = json!(monday);
    activity["end_date"] = json!(monday);
    activity["estimated_hours"] = json!(4);
    activity["remaining_work_hours"] = json!(null);
    activity["notes"] = json!(null);
    activity["description"] = json!(null);
    activity["is_summary"] = json!(false);
    activity["is_milestone"] = json!(false);
    diesel::sql_query("UPDATE project_snapshots SET payload = $1")
        .bind::<diesel::sql_types::Jsonb, _>(json!({"tasks": [activity]}))
        .execute(&mut db).expect("project booking");
    db.batch_execute(&format!(
        "CREATE TEMP TABLE branches AS SELECT '{}'::uuid AS id, '{}'::uuid AS org_id, true AS is_active;",
        ctx.branch_id, ctx.org_id
    )).expect("active branch");
    for (id, hours) in [(Uuid::new_v4(), 28), (mirror, 4)] {
        diesel::sql_query("INSERT INTO tasks
            (id,title,branch_id,assignee_id,estimated_hours,due_date,status,priority,stage)
            VALUES ($1,'Booked',$2,$3,$4,'2026-12-28','todo','medium','plan')")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
            .bind::<diesel::sql_types::Uuid, _>(person)
            .bind::<diesel::sql_types::Integer, _>(hours)
            .execute(&mut db).expect("tasks booking");
        let bookings = super::live_bookings::load(&mut db, &draft, monday).expect("calendar");
        let mine: Vec<_> = bookings.iter().filter(|b| b.user_id == person).collect();
        assert_eq!(mine.len(), 2);
        assert_eq!(mine.iter().map(|b| b.hours).sum::<f64>(), 32.0);
        assert_eq!(mine.iter().any(|b| b.project_task_id == Some(mirror)), id != mirror);
    }
    let unknown = super::live_people::unknown_workload;
    assert!(!unknown(&mut db, &draft, monday).unwrap().contains(&person));
    diesel::sql_query("UPDATE tasks SET estimated_hours = NULL WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(mirror)
        .execute(&mut db).expect("missing effort");
    assert!(unknown(&mut db, &draft, monday).unwrap().contains(&person));
    let next = monday + chrono::Duration::weeks(1);
    assert!(!unknown(&mut db, &draft, next).unwrap().contains(&person));
    diesel::sql_query("UPDATE tasks SET estimated_hours = 4, due_date = NULL WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(mirror)
        .execute(&mut db).expect("unscheduled work");
    assert!(unknown(&mut db, &draft, next).unwrap().contains(&person));
}
