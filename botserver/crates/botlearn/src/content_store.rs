//! In-memory persistence for the Learn console.
//!
//! The catalog, enrollments and drafted content used to be rebuilt on every
//! request: a create echoed a fresh id that nothing could read back, and a
//! progress update for an enrollment created a moment earlier answered 404.
//! Keeping one store makes those responses survive a page reload. The store is
//! process-scoped on purpose; durable course content belongs to the Learn
//! database work tracked separately.
//!
//! #3536 — progress is derived from completed lessons, never from a percentage
//! supplied by the browser. The store also remembers the lesson the learner
//! opened last so "Continue" returns to that exact lesson.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::course::CourseService;
use crate::models::{Certification, Enrollment};
use crate::types::{CreateCourseRequest, LessonOutline};
use crate::Course;

#[derive(Clone, Default)]
struct LessonState {
    completed: HashSet<Uuid>,
    current: Option<Uuid>,
}

#[derive(Default)]
struct Store {
    courses: Vec<Course>,
    enrollments: HashMap<Uuid, Enrollment>,
    content: Vec<(Uuid, Value)>,
    lessons: HashMap<Uuid, Vec<LessonOutline>>,
    lesson_state: HashMap<Uuid, LessonState>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LessonProgressView {
    pub id: Uuid,
    pub title: String,
    pub content: String,
    pub lesson_order: i32,
    pub duration_minutes: i32,
    pub completed: bool,
    pub current: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CourseProgress {
    pub lesson_count: usize,
    pub lessons_completed: usize,
    pub current_lesson_id: Option<Uuid>,
    pub current_lesson_order: Option<i32>,
    pub percent: f32,
    pub lessons: Vec<LessonProgressView>,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn with_store<T>(work: impl FnOnce(&mut Store) -> T) -> T {
    let lock = STORE.get_or_init(|| Mutex::new(Store::default()));
    match lock.lock() {
        Ok(mut guard) => work(&mut guard),
        Err(poisoned) => work(&mut poisoned.into_inner()),
    }
}

/// Lessons are materialised once per course so their ids stay stable for the
/// life of the process.
fn lessons_in(store: &mut Store, course_id: Uuid) -> Vec<LessonOutline> {
    if let Some(lessons) = store.lessons.get(&course_id) {
        return lessons.clone();
    }
    let lessons = store
        .courses
        .iter()
        .find(|course| course.id == course_id)
        .map(CourseService::course_lessons)
        .unwrap_or_default();
    store.lessons.insert(course_id, lessons.clone());
    lessons
}

fn percent_for(completed: usize, total: usize) -> f32 {
    if total == 0 {
        return 0.0;
    }
    (completed as f32 * 100.0) / total as f32
}

fn current_id(state: &LessonState, lessons: &[LessonOutline]) -> Option<Uuid> {
    if let Some(current) = state.current {
        if lessons.iter().any(|lesson| lesson.id == current) {
            return Some(current);
        }
    }
    lessons
        .iter()
        .find(|lesson| !state.completed.contains(&lesson.id))
        .map(|lesson| lesson.id)
}

fn progress_from(lessons: &[LessonOutline], state: &LessonState) -> CourseProgress {
    let lessons_completed = lessons
        .iter()
        .filter(|lesson| state.completed.contains(&lesson.id))
        .count();
    let current = current_id(state, lessons);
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
        percent: percent_for(lessons_completed, lessons.len()),
        lessons: lessons
            .iter()
            .map(|lesson| LessonProgressView {
                id: lesson.id,
                title: lesson.title.clone(),
                content: lesson.content.clone(),
                lesson_order: lesson.lesson_order,
                duration_minutes: lesson.duration_minutes,
                completed: state.completed.contains(&lesson.id),
                current: current == Some(lesson.id),
            })
            .collect(),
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
    with_store(|store| {
        store.courses.push(course.clone());
        lessons_in(store, course.id);
    });
    Ok(course)
}

pub fn publish_course(course_id: Uuid) -> Result<Course, String> {
    with_store(|store| {
        let Some(course) = store
            .courses
            .iter_mut()
            .find(|course| course.id == course_id)
        else {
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
        with_store(|store| {
            let lessons = lessons_in(store, course_id);
            let state = store.lesson_state.entry(enrollment.id).or_default();
            if state.current.is_none() {
                state.current = lessons.first().map(|lesson| lesson.id);
            }
        });
        return Ok(enrollment);
    }
    let enrollment = CourseService::enroll_user(user_id, course_id)?;
    with_store(|store| {
        let lessons = lessons_in(store, course_id);
        let mut state = LessonState::default();
        state.current = lessons.first().map(|lesson| lesson.id);
        store.enrollments.insert(enrollment.id, enrollment.clone());
        store.lesson_state.insert(enrollment.id, state);
    });
    Ok(enrollment)
}

/// Remove only this learner's enrollment; lesson state goes with it (no-op if absent).
#[rustfmt::skip]
pub fn unenroll_user(user_id: Uuid, course_id: Uuid) -> Option<Enrollment> {
    with_store(|store| {
        let id = store.enrollments.values().find(|e| e.user_id == user_id && e.course_id == course_id)?.id;
        store.lesson_state.remove(&id);
        store.enrollments.remove(&id)
    })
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

/// Number of learners enrolled in a course, shown on its catalog card.
pub fn enrolled_count(course_id: Uuid) -> usize {
    with_store(|store| {
        store
            .enrollments
            .values()
            .filter(|enrollment| enrollment.course_id == course_id)
            .count()
    })
}

/// Everything the console needs to render a course outline and resume it.
pub fn course_progress(user_id: Uuid, course_id: Uuid) -> CourseProgress {
    with_store(|store| {
        let enrollment = store
            .enrollments
            .values()
            .find(|enrollment| enrollment.user_id == user_id && enrollment.course_id == course_id)
            .cloned();
        let lessons = lessons_in(store, course_id);
        let state = enrollment
            .as_ref()
            .and_then(|enrollment| store.lesson_state.get(&enrollment.id))
            .cloned()
            .unwrap_or_default();
        if enrollment.is_none() {
            return progress_from(&lessons, &LessonState::default());
        }
        progress_from(&lessons, &state)
    })
}

pub fn enrollment_progress(enrollment_id: Uuid) -> Option<(Enrollment, CourseProgress)> {
    with_store(|store| {
        let enrollment = store.enrollments.get(&enrollment_id)?.clone();
        let lessons = lessons_in(store, enrollment.course_id);
        let state = store
            .lesson_state
            .get(&enrollment_id)
            .cloned()
            .unwrap_or_default();
        Some((enrollment, progress_from(&lessons, &state)))
    })
}

/// Hours are the duration of lessons the learner actually completed, never a
/// rounded-up estimate for time spent with the app open.
pub fn hours_learned(user_id: Uuid) -> f32 {
    with_store(|store| {
        let entries: Vec<(Uuid, HashSet<Uuid>)> = store
            .enrollments
            .values()
            .filter(|enrollment| enrollment.user_id == user_id)
            .map(|enrollment| {
                let completed = store
                    .lesson_state
                    .get(&enrollment.id)
                    .map(|state| state.completed.clone())
                    .unwrap_or_default();
                (enrollment.course_id, completed)
            })
            .collect();
        let mut minutes = 0_i64;
        for (course_id, completed) in entries {
            let lessons = lessons_in(store, course_id);
            for lesson in lessons {
                if completed.contains(&lesson.id) {
                    minutes += i64::from(lesson.duration_minutes);
                }
            }
        }
        minutes as f32 / 60.0
    })
}

/// Aggregate bucket one enrollment contributes to. Kept as a pure predicate so
/// the rule is testable without the process store and cannot drift between the
/// catalog and the counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnrollmentBucket {
    Completed,
    InProgress,
}

/// Enrolled and not finished is in progress **even at zero percent**: the
/// learner already made the first decision. A fresh enrollment used to vanish
/// from `courses_in_progress` because only a percentage above zero counted
/// (build 405d4cee), which made a successful enroll look like a no-op.
pub fn enrollment_bucket(progress_percent: f32) -> EnrollmentBucket {
    if progress_percent >= 100.0 {
        EnrollmentBucket::Completed
    } else {
        EnrollmentBucket::InProgress
    }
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
            match enrollment_bucket(enrollment.progress_percent) {
                EnrollmentBucket::Completed => completed += 1,
                EnrollmentBucket::InProgress => in_progress += 1,
            }
        }
        (completed, in_progress, total)
    })
}

/// Record that the learner opened or completed one lesson. The percentage is
/// recomputed from the lesson list; the browser cannot send its own value.
pub fn record_lesson(
    enrollment_id: Uuid,
    lesson_id: Uuid,
    completed: bool,
) -> Option<Result<(Enrollment, CourseProgress), String>> {
    with_store(|store| {
        let enrollment = store.enrollments.get(&enrollment_id)?.clone();
        let lessons = lessons_in(store, enrollment.course_id);
        let Some(index) = lessons.iter().position(|lesson| lesson.id == lesson_id) else {
            return Some(Err("That lesson does not belong to this course".to_string()));
        };
        let order = lessons[index].lesson_order;
        let (state, percent) = {
            let state = store.lesson_state.entry(enrollment_id).or_default();
            if completed {
                state.completed.insert(lesson_id);
                state.current = lessons
                    .iter()
                    .find(|lesson| {
                        lesson.lesson_order > order && !state.completed.contains(&lesson.id)
                    })
                    .map(|lesson| lesson.id)
                    .or_else(|| {
                        lessons
                            .iter()
                            .find(|lesson| !state.completed.contains(&lesson.id))
                            .map(|lesson| lesson.id)
                    });
            } else {
                state.current = Some(lesson_id);
            }
            let done = lessons
                .iter()
                .filter(|lesson| state.completed.contains(&lesson.id))
                .count();
            ((*state).clone(), percent_for(done, lessons.len()))
        };
        let Some(stored) = store.enrollments.get_mut(&enrollment_id) else {
            return None;
        };
        if let Err(error) = CourseService::track_progress(&mut *stored, percent) {
            return Some(Err(error));
        }
        let enrollment = (*stored).clone();
        Some(Ok((enrollment, progress_from(&lessons, &state))))
    })
}

pub fn complete(enrollment_id: Uuid) -> Option<Result<(Enrollment, Certification), String>> {
    with_store(|store| {
        let enrollment = store.enrollments.get(&enrollment_id)?.clone();
        let lessons = lessons_in(store, enrollment.course_id);
        let state = store
            .lesson_state
            .get(&enrollment_id)
            .cloned()
            .unwrap_or_default();
        let done = lessons
            .iter()
            .filter(|lesson| state.completed.contains(&lesson.id))
            .count();
        if lessons.is_empty() {
            return Some(Err("This course has no lessons yet".to_string()));
        }
        if done < lessons.len() {
            return Some(Err(
                "Complete every lesson before finishing this course".to_string()
            ));
        }
        let stored = store.enrollments.get_mut(&enrollment_id)?;
        match CourseService::complete_course(&mut *stored) {
            Ok(certificate) => Some(Ok(((*stored).clone(), certificate))),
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
#[path = "content_store_tests.rs"]
mod tests;
