use serde_json::Value;

#[derive(Clone, Debug)]
pub(super) struct Lesson {
    pub(super) id: String,
    pub(super) lesson_order: i64,
    pub(super) title: String,
    pub(super) completed: bool,
    pub(super) content: String,
    pub(super) duration_minutes: i64,
}

impl Lesson {
    pub(super) fn simple(id: &str, order: i64, title: &str, completed: bool) -> Self {
        Self {
            id: id.to_string(),
            lesson_order: order,
            title: title.to_string(),
            completed,
            content: String::new(),
            duration_minutes: 0,
        }
    }

    pub(super) fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            id: value.get("id")?.as_str()?.to_string(),
            lesson_order: value.get("lesson_order").and_then(Value::as_i64).unwrap_or(0),
            title: value.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
            completed: value.get("completed").and_then(Value::as_bool).unwrap_or(false),
            content: value.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
            duration_minutes: value.get("duration_minutes").and_then(Value::as_i64).unwrap_or(0),
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Course {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) enrolled: bool,
    pub(super) enrollment_id: Option<String>,
    pub(super) progress: f64,
    pub(super) lesson_count: i64,
    pub(super) current_lesson_id: Option<String>,
    pub(super) lessons: Vec<Lesson>,
    pub(super) completed: bool,
}

impl Course {
    pub(super) fn fresh(id: &str, title: &str) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            enrolled: false,
            enrollment_id: None,
            progress: 0.0,
            lesson_count: 0,
            current_lesson_id: None,
            lessons: Vec::new(),
            completed: false,
        }
    }
}

pub(super) fn progress_of(course: &Course) -> f64 {
    if course.progress.is_finite() {
        course.progress.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub(super) fn is_enrolled(course: &Course) -> bool {
    course.enrolled || course.enrollment_id.is_some() || progress_of(course) > 0.0
}

pub(super) fn is_completed(course: &Course) -> bool {
    course.completed || progress_of(course) >= 100.0
}

pub(super) fn lesson_count(course: &Course) -> i64 {
    if course.lesson_count != 0 {
        course.lesson_count
    } else {
        course.lessons.len() as i64
    }
}

pub(super) fn find_lesson<'a>(course: &'a Course, lesson_id: &str) -> Option<&'a Lesson> {
    course.lessons.iter().find(|lesson| lesson.id == lesson_id)
}

pub(super) fn current_lesson(course: &Course) -> Option<Lesson> {
    if let Some(id) = &course.current_lesson_id {
        if let Some(found) = find_lesson(course, id) {
            return Some(found.clone());
        }
    }
    course.lessons.iter().find(|lesson| !lesson.completed).cloned()
}

pub(super) fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum PostMode {
    DefaultProgress,
    EnrollResponse,
    Rejected,
}

#[derive(Clone, Debug)]
pub(super) struct PendingEnrollment {
    pub(super) target: Course,
    pub(super) target_id: String,
    pub(super) generation: i64,
    pub(super) sequence: i64,
    pub(super) data: Option<Value>,
}
