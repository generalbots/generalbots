use super::types::*;
use serde_json::{json, Value};
use std::collections::HashMap;

fn detail_value() -> Value {
    json!({
        "lesson_count": 3,
        "lessons_completed": 2,
        "percent": 66,
        "current_lesson_id": "l3",
        "lessons": [
            {"id": "l1", "lesson_order": 1, "title": "One", "completed": true},
            {"id": "l2", "lesson_order": 2, "title": "Two", "completed": false},
            {"id": "l3", "lesson_order": 3, "title": "Three", "completed": false}
        ]
    })
}

pub(super) struct LearnEnroll {
    pub(super) courses: Vec<Course>,
    pub(super) selected: Option<String>,
    pub(super) open_lesson_id: Option<String>,
    pub(super) preview_generation: i64,
    pending_enrollments: HashMap<String, PendingEnrollment>,
    enrollment_sequences: HashMap<String, i64>,
    pub(super) post_mode: PostMode,
    pub(super) posts: usize,
    pub(super) calls: Vec<String>,
    pub(super) continue_hidden: bool,
    pub(super) continue_meta: String,
    pub(super) preview_body: String,
    pub(super) preview_status: String,
    pub(super) enroll_disabled: bool,
    pub(super) enroll_text: String,
    preview_visible: bool,
}

impl LearnEnroll {
    pub(super) fn new(courses: Vec<Course>) -> Self {
        Self {
            courses,
            selected: None,
            open_lesson_id: None,
            preview_generation: 0,
            pending_enrollments: HashMap::new(),
            enrollment_sequences: HashMap::new(),
            post_mode: PostMode::DefaultProgress,
            posts: 0,
            calls: Vec::new(),
            continue_hidden: false,
            continue_meta: String::new(),
            preview_body: String::new(),
            preview_status: String::new(),
            enroll_disabled: false,
            enroll_text: String::new(),
            preview_visible: true,
        }
    }

    fn post(&mut self, path: &str, method: &str) -> Option<Value> {
        self.posts += 1;
        self.calls.push(format!("{path} {method}"));
        match self.post_mode {
            PostMode::DefaultProgress => Some(json!({"progress": detail_value()})),
            PostMode::EnrollResponse => Some(json!({"enrollment_id": "enr-2", "progress_percent": 0})),
            PostMode::Rejected => None,
        }
    }

    pub(super) fn course_by_id(&self, course_id: &str) -> Option<Course> {
        self.courses.iter().find(|course| course.id == course_id).cloned()
    }

    fn selected_course(&self) -> Option<Course> {
        let id = self.selected.as_deref()?;
        self.course_by_id(id)
    }

    pub(super) fn preview_course(&mut self, course_id: &str) {
        self.preview_generation += 1;
        if self.course_by_id(course_id).is_none() {
            self.selected = None;
            return;
        }
        self.selected = Some(course_id.to_string());
        self.open_lesson_id = None;
        self.preview_visible = true;
    }

    pub(super) fn render_continue(&mut self) {
        let mut candidates: Vec<Course> = self
            .courses
            .iter()
            .filter(|course| is_enrolled(course) && !is_completed(course))
            .cloned()
            .collect();
        candidates.sort_by(|a, b| {
            progress_of(b)
                .partial_cmp(&progress_of(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let course = match candidates.first() {
            Some(course) => course.clone(),
            None => {
                self.continue_hidden = true;
                return;
            }
        };
        self.continue_hidden = false;
        let pct = progress_of(&course).round() as i64;
        let lessons = lesson_count(&course);
        self.continue_meta = match current_lesson(&course) {
            Some(next) => format!("{pct}% complete · lesson {} of {lessons}", next.lesson_order),
            None => format!("{pct}% complete · {lessons} lessons · one next action"),
        };
    }

    fn apply_progress(&mut self, course_id: &str, detail: &Value) {
        let index = match self.courses.iter().position(|course| course.id == course_id) {
            Some(index) => index,
            None => return,
        };
        let course = &mut self.courses[index];
        if let Some(lessons) = detail.get("lessons").and_then(Value::as_array) {
            let parsed: Vec<Lesson> = lessons.iter().filter_map(Lesson::from_value).collect();
            if !parsed.is_empty() {
                course.lessons = parsed;
            }
        }
        if let Some(value) = detail.get("lesson_count").and_then(Value::as_i64) {
            course.lesson_count = value;
        }
        if let Some(value) = detail.get("percent").and_then(Value::as_f64) {
            course.progress = value;
            course.completed = value >= 100.0;
        }
        if let Some(value) = detail.get("current_lesson_id").and_then(Value::as_str) {
            course.current_lesson_id = Some(value.to_string());
        }
    }

    fn render_lesson(&mut self, lesson: &Lesson, detail: &Value) {
        let total = detail
            .get("lesson_count")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| {
                self.selected_course()
                    .map(|course| lesson_count(&course))
                    .unwrap_or(0)
            });
        let pct = detail.get("percent").and_then(Value::as_f64).unwrap_or(0.0);
        self.preview_body = format!(
            "<div class=\"learn-app-preview-meta\"><span class=\"learn-app-badge\">Lesson {} of {total}</span></div>\
             <h4 class=\"learn-app-lesson-title\">{}</h4>\
             <p class=\"learn-app-lesson-body\">{}</p>\
             <span class=\"learn-app-preview-duration\">{} min</span>\
             <div class=\"learn-app-progress\" role=\"progressbar\" aria-valuenow=\"{}\"></div>",
            lesson.lesson_order,
            escape_html(&lesson.title),
            escape_html(&lesson.content),
            lesson.duration_minutes,
            pct.round()
        );
    }

    fn is_current_preview(&self, course_id: &str, generation: i64) -> bool {
        self.selected.as_deref() == Some(course_id)
            && self.preview_generation == generation
            && self.preview_visible
    }

    fn is_current_course_preview(&self, course_id: &str) -> bool {
        self.selected.as_deref() == Some(course_id) && self.preview_visible
    }

    fn set_status(&mut self, text: &str) {
        self.preview_status = text.to_string();
    }

    pub(super) fn open_lesson(&mut self, lesson_id: &str) {
        let target = match self.selected_course() {
            Some(target) => target,
            None => return,
        };
        let target_id = target.id.clone();
        let generation = self.preview_generation;
        let lesson = match find_lesson(&target, lesson_id) {
            Some(lesson) => lesson.clone(),
            None => return,
        };
        self.preview_visible = true;
        if !is_enrolled(&target) {
            self.set_status("Enroll to open this lesson and keep your progress.");
            return;
        }
        let enrollment_id = match target.enrollment_id.clone() {
            Some(id) => id,
            None => return,
        };
        if !self.is_current_preview(&target_id, generation) {
            return;
        }
        self.open_lesson_id = Some(lesson_id.to_string());
        self.set_status("Opening lesson…");
        let path = format!("/api/learn/progress/{enrollment_id}");
        let data = self.post(&path, "PUT");
        let progress = match data.as_ref().and_then(|value| value.get("progress")) {
            Some(progress) if !progress.is_null() => progress.clone(),
            _ => {
                if self.is_current_preview(&target_id, generation) {
                    self.set_status("Progress was not saved. Check your session and try again.");
                }
                return;
            }
        };
        self.apply_progress(&target_id, &progress);
        if !self.is_current_preview(&target_id, generation) {
            return;
        }
        self.selected = Some(target_id.clone());
        let updated = self
            .course_by_id(&target_id)
            .and_then(|course| find_lesson(&course, lesson_id).cloned())
            .unwrap_or(lesson);
        self.render_lesson(&updated, &progress);
        self.set_status("Progress saved.");
        self.calls.push("courses".to_string());
    }

    pub(super) fn mark_lesson_complete(&mut self) {
        let target = match self.selected_course() {
            Some(target) => target,
            None => return,
        };
        let target_id = target.id.clone();
        let lesson_id = match self.open_lesson_id.clone() {
            Some(id) => id,
            None => return,
        };
        let generation = self.preview_generation;
        if !self.is_current_preview(&target_id, generation) {
            return;
        }
        let lesson = match find_lesson(&target, &lesson_id) {
            Some(lesson) => lesson.clone(),
            None => return,
        };
        if lesson.completed {
            self.set_status("Lesson completed");
            return;
        }
        let enrollment_id = match target.enrollment_id.clone() {
            Some(id) => id,
            None => return,
        };
        self.set_status("Saving progress…");
        let path = format!("/api/learn/progress/{enrollment_id}");
        let data = self.post(&path, "PUT");
        let progress = match data.as_ref().and_then(|value| value.get("progress")) {
            Some(progress) if !progress.is_null() => progress.clone(),
            _ => {
                if self.is_current_preview(&target_id, generation) {
                    self.set_status("Progress was not saved. Check your session and try again.");
                }
                return;
            }
        };
        self.apply_progress(&target_id, &progress);
        if !self.is_current_preview(&target_id, generation) {
            return;
        }
        self.selected = Some(target_id.clone());
        let updated = self
            .course_by_id(&target_id)
            .and_then(|course| find_lesson(&course, &lesson_id).cloned())
            .unwrap_or(lesson);
        self.render_lesson(&updated, &progress);
        let pct = progress.get("percent").and_then(Value::as_f64).unwrap_or(0.0);
        if pct >= 100.0 {
            self.set_status("Course completed.");
            self.calls.push("certifications".to_string());
        } else {
            self.set_status(&format!("Lesson completed. Progress: {}%.", pct.round() as i64));
        }
        self.calls.push("courses".to_string());
        self.calls.push("progress".to_string());
    }

    pub(super) fn enroll_course(&mut self) -> bool {
        let target = match self.selected_course() {
            Some(target) => target,
            None => return false,
        };
        let target_id = target.id.clone();
        let generation = self.preview_generation;
        if is_enrolled(&target) {
            if self.is_current_course_preview(&target_id) {
                self.set_status("You are already enrolled.");
            }
            return false;
        }
        if self.pending_enrollments.contains_key(&target_id) {
            return false;
        }
        let sequence = self
            .enrollment_sequences
            .get(&target_id)
            .copied()
            .unwrap_or(0)
            + 1;
        self.enrollment_sequences.insert(target_id.clone(), sequence);
        if self.is_current_preview(&target_id, generation) {
            self.enroll_disabled = true;
            self.enroll_text = "Enrolling…".to_string();
            self.set_status("Enrolling…");
        }
        let path = format!("/api/learn/courses/{target_id}/enroll");
        let data = self.post(&path, "POST");
        self.pending_enrollments.insert(
            target_id.clone(),
            PendingEnrollment {
                target,
                target_id,
                generation,
                sequence,
                data,
            },
        );
        true
    }

    pub(super) fn resolve_enrollments(&mut self) {
        let keys: Vec<String> = self.pending_enrollments.keys().cloned().collect();
        for key in keys {
            let pending = match self.pending_enrollments.remove(&key) {
                Some(pending) => pending,
                None => continue,
            };
            if self.enrollment_sequences.get(&key).copied() != Some(pending.sequence) {
                continue;
            }
            let mut course = self
                .course_by_id(&pending.target_id)
                .unwrap_or_else(|| pending.target.clone());
            if let Some(data) = pending.data {
                course.enrolled = true;
                if course.enrollment_id.is_none() {
                    course.enrollment_id = data
                        .get("enrollment_id")
                        .or_else(|| data.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                let next = course
                    .lessons
                    .iter()
                    .find(|lesson| !lesson.completed)
                    .map(|lesson| lesson.id.clone());
                if let Some(next_id) = next {
                    course.current_lesson_id = Some(next_id);
                }
                if let Some(index) = self.courses.iter().position(|entry| entry.id == pending.target_id) {
                    self.courses[index] = course.clone();
                }
                if self.is_current_course_preview(&pending.target_id) {
                    self.selected = Some(pending.target_id.clone());
                    if self.preview_generation == pending.generation {
                        self.set_status("Enrolled. Your progress will be saved as you complete lessons.");
                    }
                }
                self.calls.push("courses".to_string());
                self.calls.push("progress".to_string());
            } else if self.is_current_course_preview(&pending.target_id) {
                self.set_status("Enrollment was not saved. Check your session and try again.");
                self.enroll_disabled = false;
                self.enroll_text = "Retry enrollment".to_string();
            }
        }
    }

    pub(super) fn resume_course(&mut self, course_id: &str) {
        let course = match self.course_by_id(course_id) {
            Some(course) => course,
            None => return,
        };
        self.preview_generation += 1;
        self.selected = Some(course_id.to_string());
        if !is_enrolled(&course) || is_completed(&course) {
            self.preview_course(course_id);
            return;
        }
        let next = match current_lesson(&course) {
            Some(next) => next,
            None => {
                self.preview_course(course_id);
                return;
            }
        };
        self.open_lesson(&next.id);
    }
}
