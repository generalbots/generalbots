use super::learn_model::{
    is_enrolled, render_courses, render_preview, render_progress, Call, Course, Elements, Progress,
};
use std::collections::{BTreeMap, BTreeSet};

struct EnrollResponse {
    id: String,
    progress_percent: f64,
}

pub struct RefreshApp {
    pub elements: Elements,
    pub calls: Vec<Call>,
    pub confirm_calls: usize,
    courses: Vec<Course>,
    server_enrolled: bool,
    delete_fails: bool,
    confirm_answer: bool,
    selected: Option<String>,
    preview_generation: u64,
    pending_enrollments: BTreeSet<String>,
    enrollment_sequences: BTreeMap<String, u64>,
    unenrolling: bool,
}

impl RefreshApp {
    pub fn boot() -> Self {
        let mut app = Self {
            elements: Elements::new(),
            calls: Vec::new(),
            confirm_calls: 0,
            courses: Vec::new(),
            server_enrolled: false,
            delete_fails: false,
            confirm_answer: true,
            selected: None,
            preview_generation: 0,
            pending_enrollments: BTreeSet::new(),
            enrollment_sequences: BTreeMap::new(),
            unenrolling: false,
        };
        app.load_courses();
        app.load_certifications();
        app.load_progress();
        app
    }

    fn server_course(&self) -> Course {
        Course {
            id: "course-uat".to_string(),
            title: "Course Without Lessons".to_string(),
            description: "Seeded by the UAT".to_string(),
            difficulty: "beginner".to_string(),
            duration_minutes: 30,
            duration: "30 min".to_string(),
            enrolled_count: if self.server_enrolled { 1 } else { 0 },
            enrolled: self.server_enrolled,
            enrollment_id: if self.server_enrolled {
                Some("enrollment-uat".to_string())
            } else {
                None
            },
            completed: false,
            progress: 0.0,
            lesson_count: 0,
        }
    }

    fn server_progress(&self) -> Progress {
        Progress::new(if self.server_enrolled { 1 } else { 0 })
    }

    fn load_courses(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/courses".to_string(),
            method: "GET".to_string(),
        });
        self.courses = vec![self.server_course()];
        let html = render_courses(&self.courses);
        self.elements.get("la-courses-grid").inner_html = html;
    }

    fn load_certifications(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/certifications".to_string(),
            method: "GET".to_string(),
        });
        self.elements.get("la-certs-grid").inner_html =
            "<div class=\"learn-app-empty\" role=\"status\" aria-live=\"polite\"><h3>No Certifications</h3><p>Complete courses to earn certifications</p></div>".to_string();
    }

    fn load_progress(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/progress".to_string(),
            method: "GET".to_string(),
        });
        let progress = self.server_progress();
        let html = render_progress(&progress);
        self.elements.get("la-stats-list").inner_html = html;
    }

    fn course_by_id(&self, id: &str) -> Option<&Course> {
        self.courses.iter().find(|course| course.id == id)
    }

    fn upsert_course(&mut self, course: Course) {
        if let Some(index) = self
            .courses
            .iter()
            .position(|entry| entry.id == course.id)
        {
            self.courses[index] = course;
        } else {
            self.courses.push(course);
        }
    }

    fn is_current_preview(&mut self, course_id: &str, generation: u64) -> bool {
        self.selected.as_deref() == Some(course_id)
            && self.preview_generation == generation
            && self.elements.is_visible("la-preview-modal")
    }

    fn is_current_course_preview(&mut self, course_id: &str) -> bool {
        self.selected.as_deref() == Some(course_id)
            && self.elements.is_visible("la-preview-modal")
    }

    fn set_preview_status(&mut self, message: &str) {
        self.elements.get("la-preview-status").text_content = message.to_string();
    }

    fn apply_preview(&mut self, course_id: &str, pending: bool) {
        let course = match self.course_by_id(course_id).cloned() {
            Some(course) => course,
            None => return,
        };
        let preview = render_preview(&course, pending);
        self.elements.get("la-preview-title").text_content = preview.title;
        self.elements.get("la-preview-body").inner_html = preview.body_html;
        self.elements.get("la-enroll-btn").text_content = preview.button_text;
        self.set_preview_status(&preview.status);
    }

    pub fn preview_course(&mut self, course_id: &str) {
        self.preview_generation += 1;
        if self.course_by_id(course_id).is_none() {
            self.selected = None;
            return;
        }
        self.selected = Some(course_id.to_string());
        let pending = self.pending_enrollments.contains(course_id);
        self.apply_preview(course_id, pending);
        self.elements.show_modal("la-preview-modal");
    }

    fn post_enroll(&mut self, course_id: &str) -> Option<EnrollResponse> {
        self.calls.push(Call {
            url: format!("/api/learn/courses/{course_id}/enroll"),
            method: "POST".to_string(),
        });
        self.server_enrolled = true;
        Some(EnrollResponse {
            id: "enrollment-uat".to_string(),
            progress_percent: 0.0,
        })
    }

    pub fn enroll_course(&mut self) {
        let target_id = match self.selected.clone() {
            Some(id) => id,
            None => return,
        };
        let target = match self.course_by_id(&target_id).cloned() {
            Some(course) => course,
            None => return,
        };
        let generation = self.preview_generation;
        let key = target_id.clone();
        if is_enrolled(&target) {
            if self.is_current_preview(&target_id, generation) {
                self.set_preview_status("You are already enrolled.");
            }
            return;
        }
        if self.pending_enrollments.contains(&key) {
            return;
        }
        let sequence = self.enrollment_sequences.get(&key).copied().unwrap_or(0) + 1;
        self.enrollment_sequences.insert(key.clone(), sequence);
        if self.is_current_preview(&target_id, generation) {
            self.elements.get("la-enroll-btn").text_content = "Enrolling…".to_string();
            self.set_preview_status("Enrolling…");
        }
        let data = self.post_enroll(&target_id);
        self.pending_enrollments.insert(key.clone());
        if let Some(data) = data {
            if self.enrollment_sequences.get(&key) != Some(&sequence) {
                return;
            }
            let mut course = match self.course_by_id(&target_id).cloned() {
                Some(course) => course,
                None => target,
            };
            course.enrolled = true;
            course.enrollment_id = Some(data.id);
            course.progress = data.progress_percent;
            self.upsert_course(course);
            self.pending_enrollments.remove(&key);
            if self.is_current_course_preview(&target_id) {
                self.selected = Some(target_id.clone());
                let is_pending = self.pending_enrollments.contains(&target_id);
                self.apply_preview(&target_id, is_pending);
                if self.preview_generation == generation {
                    self.set_preview_status(
                        "Enrolled. Your progress will be saved as you complete lessons.",
                    );
                }
            }
            self.load_courses();
            self.load_progress();
            return;
        }
        self.pending_enrollments.remove(&key);
        if self.is_current_course_preview(&target_id) {
            self.set_preview_status(
                "Enrollment was not saved. Check your session and try again.",
            );
            self.elements.get("la-enroll-btn").text_content = "Retry enrollment".to_string();
        }
    }

    fn delete_enroll(&mut self, course_id: &str) -> bool {
        self.calls.push(Call {
            url: format!("/api/learn/courses/{course_id}/enroll"),
            method: "DELETE".to_string(),
        });
        if self.delete_fails {
            return false;
        }
        self.server_enrolled = false;
        // The real endpoint answers 204 with no body; apiCall maps that to {}
        // (truthy), while a rejected request returns null.
        true
    }

    pub fn unenroll_course(&mut self, course_id: Option<&str>) -> Option<Course> {
        let course = match course_id {
            Some(id) => self.course_by_id(id).cloned(),
            None => self
                .selected
                .clone()
                .and_then(|id| self.course_by_id(&id).cloned()),
        };
        let course = match course {
            Some(course) => course,
            None => return None,
        };
        if !is_enrolled(&course) || self.unenrolling {
            return None;
        }
        self.confirm_calls += 1;
        if !self.confirm_answer {
            return None;
        }
        self.unenrolling = true;
        self.set_preview_status("Leaving course…");
        let data = self.delete_enroll(&course.id);
        self.unenrolling = false;
        if !data {
            // Nothing was removed on a rejected request: the card stays Enrolled.
            self.set_preview_status(
                "The course could not be left. Check your session and try again.",
            );
            return None;
        }
        let mut updated = course;
        updated.enrolled = false;
        updated.enrollment_id = None;
        updated.progress = 0.0;
        updated.completed = false;
        self.upsert_course(updated.clone());
        self.set_preview_status("You left the course. You can enroll again at any time.");
        self.load_courses();
        self.load_progress();
        Some(updated)
    }

    pub fn set_delete_fails(&mut self, value: bool) {
        self.delete_fails = value;
    }
}
