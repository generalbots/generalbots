//! Content drafts and exact partial percentages survive a console reload.
//! The database remains authoritative for enrollment, status and completion.
//! Its course progress rows do not have a fractional percentage column.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::UserProgress;

type Owner = (Uuid, Option<Uuid>);

#[derive(Default)]
struct Store {
    partial: HashMap<Uuid, f32>,
    content: HashMap<Owner, Vec<Value>>,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn with_store<T>(work: impl FnOnce(&mut Store) -> T) -> T {
    let lock = STORE.get_or_init(|| Mutex::new(Store::default()));
    match lock.lock() {
        Ok(mut guard) => work(&mut guard),
        Err(poisoned) => work(&mut poisoned.into_inner()),
    }
}

pub(crate) fn remember_percentage(row: &UserProgress, percent: f32) {
    with_store(|store| {
        if row.status == "in_progress" {
            store.partial.insert(row.id, percent);
        } else {
            store.partial.remove(&row.id);
        }
    });
}

pub(crate) fn percentage(row: &UserProgress) -> f32 {
    match row.status.as_str() {
        "completed" => 100.0,
        "in_progress" => with_store(|store| store.partial.get(&row.id).copied().unwrap_or(0.0)),
        _ => 0.0,
    }
}

#[derive(Serialize)]
struct ProgressEntry<'a> {
    #[serde(flatten)]
    row: &'a UserProgress,
    progress_percent: f32,
}

pub(crate) fn progress_summary(user: Uuid, total: usize, rows: &[UserProgress]) -> Value {
    let minutes: i64 = rows.iter().map(|row| i64::from(row.time_spent_minutes)).sum();
    let entries: Vec<_> = rows
        .iter()
        .map(|row| ProgressEntry {
            row,
            progress_percent: percentage(row),
        })
        .collect();
    json!({
        "user_id": user,
        "hours_learned": minutes as f64 / 60.0,
        "courses_completed": rows.iter().filter(|r| r.status == "completed").count(),
        "courses_in_progress": rows.iter().filter(|r| r.status == "in_progress").count(),
        "courses_total": total,
        "enrollments": entries,
        "streak": 0,
        "longest_streak": 0,
        "avg_session": 0,
        "badges": [],
    })
}

pub(crate) fn save_content(
    owner: Owner,
    title: String,
    description: Option<String>,
    content_type: Option<String>,
    status: Option<String>,
) -> Value {
    let item = json!({
        "id": Uuid::new_v4(),
        "title": title,
        "description": description,
        "type": content_type.unwrap_or_else(|| "lesson".to_string()),
        "status": status.unwrap_or_else(|| "draft".to_string()),
        "created_at": chrono::Utc::now(),
    });
    with_store(|store| store.content.entry(owner).or_default().push(item.clone()));
    item
}

pub(crate) fn list_content(owner: Owner) -> Vec<Value> {
    with_store(|store| store.content.get(&owner).cloned().unwrap_or_else(Vec::new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_see_stored_enrollments() {
        let user = Uuid::new_v4();
        let mut row = UserProgress {
            id: Uuid::new_v4(),
            user_id: user,
            course_id: Uuid::new_v4(),
            lesson_id: None,
            status: "in_progress".into(),
            quiz_score: Some(87),
            quiz_attempts: 1,
            time_spent_minutes: 30,
            started_at: chrono::Utc::now(),
            completed_at: None,
            last_accessed_at: chrono::Utc::now(),
        };
        remember_percentage(&row, 42.0);
        let summary = progress_summary(user, 2, std::slice::from_ref(&row));
        assert_eq!(summary["courses_in_progress"], 1);
        assert_eq!(summary["hours_learned"], 0.5);
        assert_eq!(summary["enrollments"][0]["progress_percent"], 42.0);
        assert_eq!(summary["enrollments"][0]["quiz_score"], 87);
        row.status = "completed".into();
        let summary = progress_summary(user, 2, &[row]);
        assert_eq!(summary["courses_completed"], 1);
        assert_eq!(summary["courses_in_progress"], 0);
        assert_eq!(summary["enrollments"][0]["progress_percent"], 100.0);
    }

    #[test]
    fn saved_content_can_be_listed_for_its_owner() {
        let owner = (Uuid::new_v4(), Some(Uuid::new_v4()));
        let item = save_content(
            owner,
            "Draft".to_string(),
            None,
            None,
            Some("published".to_string()),
        );
        assert!(item["id"].is_string());
        assert_eq!(list_content(owner), vec![item]);
        assert!(list_content((Uuid::new_v4(), owner.1)).is_empty());
        assert!(list_content((owner.0, None)).is_empty());
    }
}
