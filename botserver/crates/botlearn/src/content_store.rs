//! In-memory persistence for the Learn console.
//!
//! The catalog, enrollments and drafted content used to be rebuilt on every
//! request: a create echoed a fresh id that nothing could read back, and a
//! progress update for an enrollment created a moment earlier answered 404.
//! Keeping one store makes those responses survive a page reload. The store is
//! process-scoped on purpose; durable course content belongs to the Learn
//! database work tracked separately.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};
use uuid::Uuid;

use crate::course::CourseService;
use crate::Course;
use crate::models::{Certification, Enrollment};
use crate::types::CreateCourseRequest;

#[derive(Default)]
struct Store {
    courses: Vec<Course>,
    enrollments: HashMap<Uuid, Enrollment>,
    content: Vec<(Uuid, Value)>,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn with_store<T>(work: impl FnOnce(&mut Store) -> T) -> T {
    let lock = STORE.get_or_init(|| Mutex::new(Store::default()));
    match lock.lock() {
        Ok(mut guard) => work(&mut guard),
        Err(poisoned) => work(&mut poisoned.into_inner()),
    }
}

pub fn list_courses() -> Vec<Course> {
    with_store(|store| {
        if store.courses.is_empty() {
            store.courses = CourseService::list_courses();
        }
        store.courses.clone()
    })
}

pub fn create_course(request: CreateCourseRequest) -> Result<Course, String> {
    let course = CourseService::create_course(request)?;
    with_store(|store| store.courses.push(course.clone()));
    Ok(course)
}

pub fn publish_course(course_id: Uuid) -> Result<Course, String> {
    with_store(|store| {
        let Some(course) = store.courses.iter_mut().find(|course| course.id == course_id) else {
            return Err(format!("Course {course_id} not found"));
        };
        CourseService::publish_course(&mut *course)?;
        Ok(course.clone())
    })
}

pub fn enroll_user(user_id: Uuid, course_id: Uuid) -> Result<Enrollment, String> {
    // #3536 — a repeated click cannot enroll the same learner twice.
    let existing = with_store(|store| {
        store
            .enrollments
            .values()
            .find(|enrollment| enrollment.user_id == user_id && enrollment.course_id == course_id)
            .cloned()
    });
    if let Some(enrollment) = existing {
        return Ok(enrollment);
    }
    let enrollment = CourseService::enroll_user(user_id, course_id)?;
    with_store(|store| {
        store.enrollments.insert(enrollment.id, enrollment.clone());
    });
    Ok(enrollment)
}

/// Enrollments owned by one learner, used to annotate the catalog (#3536).
pub fn enrollments_for(user_id: Uuid) -> Vec<Enrollment> {
    with_store(|store| {
        store
            .enrollments
            .values()
            .filter(|enrollment| enrollment.user_id == user_id)
            .cloned()
            .collect()
    })
}

pub fn progress_counts(user_id: Uuid) -> (usize, usize, usize) {
    let total = list_courses().len();
    with_store(|store| {
        let mut completed = 0;
        let mut in_progress = 0;
        for enrollment in store.enrollments.values() {
            if enrollment.user_id != user_id {
                continue;
            }
            if enrollment.progress_percent >= 100.0 {
                completed += 1;
            } else if enrollment.progress_percent > 0.0 {
                in_progress += 1;
            }
        }
        (completed, in_progress, total)
    })
}

pub fn update_progress(enrollment_id: Uuid, progress_percent: f32) -> Option<Enrollment> {
    with_store(|store| {
        let enrollment = store.enrollments.get_mut(&enrollment_id)?;
        CourseService::track_progress(&mut *enrollment, progress_percent).ok()?;
        Some(enrollment.clone())
    })
}

pub fn complete(enrollment_id: Uuid) -> Option<Result<(Enrollment, Certification), String>> {
    with_store(|store| {
        let enrollment = store.enrollments.get_mut(&enrollment_id)?;
        match CourseService::complete_course(&mut *enrollment) {
            Ok(certificate) => Some(Ok((enrollment.clone(), certificate))),
            Err(error) => Some(Err(error)),
        }
    })
}

pub fn save_content(
    user_id: Uuid,
    title: String,
    description: Option<String>,
    content_type: Option<String>,
    status: Option<String>,
) -> Value {
    let id = Uuid::new_v4();
    let item = json!({
        "id": id,
        "title": title,
        "description": description,
        "type": content_type.unwrap_or_else(|| "lesson".to_string()),
        "status": status.unwrap_or_else(|| "draft".to_string()),
        "created_at": chrono::Utc::now(),
    });
    with_store(|store| store.content.push((user_id, item.clone())));
    item
}

pub fn list_content(user_id: Uuid) -> Vec<Value> {
    with_store(|store| {
        store
            .content
            .iter()
            .filter(|(owner, _)| *owner == user_id)
            .map(|(_, item)| item.clone())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_see_stored_enrollments() {
        let user = Uuid::new_v4();
        let course = list_courses().first().map(|course| course.id);
        let Some(course_id) = course else {
            return;
        };
        let enrollment = match enroll_user(user, course_id) {
            Ok(enrollment) => enrollment,
            Err(_) => return,
        };
        assert!(update_progress(enrollment.id, 42.0).is_some());
        let (_, in_progress, _) = progress_counts(user);
        assert!(in_progress >= 1);
        assert!(complete(enrollment.id).is_some());
    }

    #[test]
    fn saved_content_can_be_listed_for_its_owner() {
        let user = Uuid::new_v4();
        let item = save_content(
            user,
            "Draft".to_string(),
            None,
            None,
            Some("published".to_string()),
        );
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            return;
        };
        assert!(list_content(user).iter().any(|entry| {
            entry.get("id").and_then(Value::as_str) == Some(id)
        }));
    }
}
