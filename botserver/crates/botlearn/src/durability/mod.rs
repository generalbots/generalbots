//! Durable Learn records backed by the shared `learn_*` tables.
//!
//! The catalog, lesson outlines, enrollments and completions live in
//! PostgreSQL; the process-wide store in `content_store` is only the
//! no-database fallback used by offline tests. A fresh server process reads
//! the same course, enrollment and Continue position from these tables.

use std::collections::HashSet;

use axum::http::{HeaderMap, StatusCode};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::content_store::{CourseProgress, LessonProgressView};
use crate::types::LessonOutline;

pub mod catalog;
pub mod completion;
pub mod progress;

#[derive(Debug)]
pub enum LearnError {
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    Unavailable(String),
}

impl LearnError {
    pub fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message),
            Self::Conflict(message) => (StatusCode::CONFLICT, message),
            Self::Unavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message),
        }
    }
}

impl From<diesel::result::Error> for LearnError {
    fn from(error: diesel::result::Error) -> Self {
        let (_, message) = botcore::shared::utils::map_diesel_err(error);
        Self::Unavailable(message)
    }
}

pub type DbConnection =
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

pub fn configured() -> Result<bool, LearnError> {
    if std::env::var_os("DATABASE_URL").is_none() {
        return Ok(false);
    }
    match botcore::shared::utils::pool() {
        Ok(_) => Ok(true),
        Err((_, message)) => Err(LearnError::Unavailable(message)),
    }
}

pub fn connection() -> Result<DbConnection, LearnError> {
    let pool = botcore::shared::utils::pool()
        .map_err(|(_, message)| LearnError::Unavailable(message))?;
    pool.get().map_err(|error| {
        LearnError::Unavailable(format!("Database connection error: {error}"))
    })
}

pub fn workspace_from_headers(headers: &HeaderMap) -> Option<Uuid> {
    botsecurity_core::tenant::branch_from_claims(headers)
        .filter(|branch| !branch.is_nil())
        .or_else(|| {
            botsecurity_core::tenant::org_from_claims(headers).filter(|org| !org.is_nil())
        })
}

pub fn progress_percent(completed: usize, total: usize) -> f32 {
    if total == 0 {
        0.0
    } else {
        (completed as f32 * 100.0) / total as f32
    }
}

pub fn build_progress(
    lessons: &[LessonOutline],
    completed: &HashSet<Uuid>,
    current: Option<Uuid>,
) -> CourseProgress {
    let lessons_completed = lessons
        .iter()
        .filter(|lesson| completed.contains(&lesson.id))
        .count();
    let current_lesson_order = current.and_then(|id| {
        lessons
            .iter()
            .find(|lesson| lesson.id == id)
            .map(|lesson| lesson.lesson_order)
    });
    CourseProgress {
        lesson_count: lessons.len(),
        lessons_completed,
        current_lesson_id: current,
        current_lesson_order,
        percent: progress_percent(lessons_completed, lessons.len()),
        lessons: lessons
            .iter()
            .map(|lesson| LessonProgressView {
                id: lesson.id,
                title: lesson.title.clone(),
                content: lesson.content.clone(),
                lesson_order: lesson.lesson_order,
                duration_minutes: lesson.duration_minutes,
                completed: completed.contains(&lesson.id),
                current: current == Some(lesson.id),
            })
            .collect(),
    }
}

pub fn next_lesson(
    lessons: &[LessonOutline],
    completed: &HashSet<Uuid>,
    lesson: &LessonOutline,
    completed_lesson: bool,
) -> Option<Uuid> {
    if !completed_lesson {
        return Some(lesson.id);
    }
    lessons
        .iter()
        .find(|item| {
            item.lesson_order > lesson.lesson_order && !completed.contains(&item.id)
        })
        .map(|item| item.id)
        .or_else(|| {
            lessons
                .iter()
                .find(|item| !completed.contains(&item.id))
                .map(|item| item.id)
        })
}

pub fn progress_summary_value(
    user_id: Uuid,
    hours_learned: f32,
    completed: usize,
    in_progress: usize,
    total: usize,
) -> Value {
    json!({
        "user_id": user_id,
        "hours_learned": hours_learned,
        "courses_completed": completed,
        "courses_in_progress": in_progress,
        "courses_total": total,
        "streak": Value::Null,
        "longest_streak": Value::Null,
        "avg_session": Value::Null,
        "badges": Value::Null,
        "unavailable": ["streak", "longest_streak", "avg_session", "badges"],
    })
}

pub fn catalog_json(
    user_id: Uuid,
    workspace: Option<Uuid>,
) -> Result<Vec<Value>, LearnError> {
    let mut conn = connection()?;
    let courses = catalog::list_courses(&mut conn, user_id, workspace)?;
    let mut result = Vec::with_capacity(courses.len());
    for course in courses {
        let lessons = catalog::lessons_for_course(&mut conn, course.id)?;
        let enrollment = progress::enrollment_for(&mut conn, user_id, course.id, &lessons)?;
        let detail = progress::compute_progress(&mut conn, user_id, course.id, &lessons)?;
        let enrolled_count = catalog::enrolled_count(&mut conn, course.id)?;
        let mut value = serde_json::to_value(&course).map_err(|error| {
            LearnError::Unavailable(format!("Encode course catalog: {error}"))
        })?;
        if let Some(map) = value.as_object_mut() {
            map.insert("enrolled".into(), json!(enrollment.is_some()));
            map.insert(
                "enrollment_id".into(),
                json!(enrollment.as_ref().map(|item| item.id)),
            );
            map.insert("enrolled_count".into(), json!(enrolled_count));
            map.insert(
                "duration".into(),
                json!(format!("{} min", course.duration_minutes)),
            );
            map.insert("progress".into(), json!(detail.percent));
            map.insert("completed".into(), json!(detail.percent >= 100.0));
            map.insert("lesson_count".into(), json!(detail.lesson_count));
            map.insert("lessons_completed".into(), json!(detail.lessons_completed));
            map.insert(
                "current_lesson_id".into(),
                json!(detail.current_lesson_id),
            );
            map.insert(
                "current_lesson_order".into(),
                json!(detail.current_lesson_order),
            );
            map.insert("lessons".into(), json!(detail.lessons));
        }
        result.push(value);
    }
    Ok(result)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
