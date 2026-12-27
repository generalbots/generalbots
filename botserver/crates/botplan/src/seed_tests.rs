//! Offline fixture/seed checks for the Plan MVP (#4764).

use super::{sample_plan_fixture, seed_sample_plan, SAMPLE_IMPORT_FIXTURE};
use crate::get_store;
use chrono::Utc;
use std::collections::HashSet;
use uuid::Uuid;

#[test]
fn seed_fixture_has_four_tasks_across_statuses_priorities_and_owners() {
    let plan = sample_plan_fixture().expect("fixture parses as a plan");
    assert_eq!(plan.tasks.len(), 4);
    let statuses: HashSet<&str> = plan.tasks.values().map(|task| task.status.as_str()).collect();
    for status in ["todo", "inprogress", "review", "done"] {
        assert!(statuses.contains(status), "missing status {status}");
    }
    let priorities: HashSet<&str> = plan.tasks.values().map(|task| task.priority.as_str()).collect();
    for priority in ["low", "medium", "high", "urgent"] {
        assert!(priorities.contains(priority), "missing priority {priority}");
    }
    let owners: HashSet<&str> = plan
        .tasks
        .values()
        .filter_map(|task| task.assignee.as_deref())
        .collect();
    assert_eq!(owners.len(), 4, "each sample task has its own sample owner");
    let completed = plan
        .tasks
        .values()
        .find(|task| task.status == "done")
        .expect("one completed sample task");
    assert_eq!(completed.progress, 100);
    let now_ms = Utc::now().timestamp_millis();
    let overdue = plan.tasks.values().any(|task| {
        task.status != "done" && task.end.map(|end| end < now_ms).unwrap_or(false)
    });
    assert!(overdue, "the sample plan includes an overdue open task");
}

#[test]
fn import_fixture_is_a_valid_four_task_plan() {
    let parsed: serde_json::Value =
        serde_json::from_str(SAMPLE_IMPORT_FIXTURE).expect("import fixture is valid JSON");
    assert_eq!(parsed["title"], serde_json::json!("Sample project plan"));
    let tasks = parsed["tasks"].as_array().expect("tasks array");
    assert_eq!(tasks.len(), 4);
    let statuses: HashSet<&str> = tasks
        .iter()
        .filter_map(|task| task["status"].as_str())
        .collect();
    for status in ["todo", "inprogress", "review", "done"] {
        assert!(statuses.contains(status), "import fixture missing {status}");
    }
    let priorities: HashSet<&str> = tasks
        .iter()
        .filter_map(|task| task["priority"].as_str())
        .collect();
    assert_eq!(priorities.len(), 4);
    let ids: HashSet<&str> = tasks
        .iter()
        .filter_map(|task| task["id"].as_str())
        .collect();
    assert_eq!(ids.len(), 4, "task ids are present and unique");
}

#[tokio::test]
async fn seeding_the_same_scope_is_idempotent() {
    let plan_id = Uuid::new_v4().to_string();
    let branch = Uuid::from_u128(0x4764);
    let org = Uuid::from_u128(0x4765);
    let first = seed_sample_plan(&plan_id, "sample-owner", Some(org), Some(branch))
        .await
        .expect("first seed");
    let second = seed_sample_plan(&plan_id, "sample-owner", Some(org), Some(branch))
        .await
        .expect("second seed");
    assert_eq!(first.id, plan_id);
    assert_eq!(second.updated_at, first.updated_at);
    assert_eq!(second.tasks.len(), 4);
    assert_eq!(second.owner_id, "sample-owner");
    assert_eq!(second.branch_id, Some(branch.to_string()));
    let store = get_store().read().await;
    assert_eq!(
        store.values().filter(|plan| plan.id == plan_id).count(),
        1,
        "rerun must not duplicate the plan row"
    );
}

#[tokio::test]
async fn seeding_a_plan_id_for_another_scope_is_refused() {
    let plan_id = Uuid::new_v4().to_string();
    let branch = Uuid::from_u128(0x4766);
    seed_sample_plan(&plan_id, "sample-owner-a", None, Some(branch))
        .await
        .expect("seed owner A");
    let refusal = seed_sample_plan(&plan_id, "sample-owner-b", None, Some(branch)).await;
    assert!(refusal.is_err(), "another owner cannot take over the sample id");
}
