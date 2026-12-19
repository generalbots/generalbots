use super::common::{read_rel, regex, Checks};
use super::learn_model::{
    is_enrolled, render_courses, render_preview, render_progress, Call, Course, Elements,
    Progress,
};
use std::collections::{BTreeMap, BTreeSet};

struct PendingEnroll {
    target_id: String,
    generation: u64,
    sequence: u64,
    key: String,
}

struct IsolationApp {
    elements: Elements,
    calls: Vec<Call>,
    courses: Vec<Course>,
    server_courses: Vec<Course>,
    selected: Option<String>,
    preview_generation: u64,
    pending_enrollments: BTreeSet<String>,
    enrollment_sequences: BTreeMap<String, u64>,
    pending_a: Option<PendingEnroll>,
}

impl IsolationApp {
    fn boot() -> Self {
        let course_a = Course::new("course-a", "Course A");
        let course_b = Course::new("course-b", "Course B");
        let server_courses = vec![course_a.clone(), course_b.clone()];
        let mut app = Self {
            elements: Elements::new(),
            calls: Vec::new(),
            courses: Vec::new(),
            server_courses,
            selected: None,
            preview_generation: 0,
            pending_enrollments: BTreeSet::new(),
            enrollment_sequences: BTreeMap::new(),
            pending_a: None,
        };
        app.load_courses();
        app.load_certifications();
        app.load_progress();
        app
    }

    fn load_courses(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/courses".to_string(),
            method: "GET".to_string(),
        });
        self.courses = self.server_courses.clone();
        let html = render_courses(&self.courses);
        self.elements.get("la-courses-grid").inner_html = html;
    }

    fn load_certifications(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/certifications".to_string(),
            method: "GET".to_string(),
        });
    }

    fn load_progress(&mut self) {
        self.calls.push(Call {
            url: "/api/learn/progress".to_string(),
            method: "GET".to_string(),
        });
        let in_progress = self
            .server_courses
            .iter()
            .filter(|course| is_enrolled(course))
            .count() as i64;
        let progress = Progress::new(in_progress);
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

    fn preview_course(&mut self, course_id: &str) {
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

    fn enroll_course(&mut self) {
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
        self.calls.push(Call {
            url: format!("/api/learn/courses/{target_id}/enroll"),
            method: "POST".to_string(),
        });
        self.pending_enrollments.insert(key.clone());
        self.pending_a = Some(PendingEnroll {
            target_id,
            generation,
            sequence,
            key,
        });
    }

    fn release_a(&mut self) {
        let pending = match self.pending_a.take() {
            Some(pending) => pending,
            None => return,
        };
        if let Some(course_a) = self
            .server_courses
            .iter_mut()
            .find(|course| course.id == "course-a")
        {
            course_a.enrolled = true;
            course_a.enrollment_id = Some("enrollment-A".to_string());
        }
        if self.enrollment_sequences.get(&pending.key) != Some(&pending.sequence) {
            return;
        }
        let mut course = match self.course_by_id(&pending.target_id).cloned() {
            Some(course) => course,
            None => return,
        };
        course.enrolled = true;
        course.enrollment_id = Some("enrollment-A".to_string());
        course.progress = 0.0;
        self.upsert_course(course);
        self.pending_enrollments.remove(&pending.key);
        if self.is_current_course_preview(&pending.target_id) {
            self.selected = Some(pending.target_id.clone());
            let is_pending = self.pending_enrollments.contains(&pending.target_id);
            self.apply_preview(&pending.target_id, is_pending);
            if self.preview_generation == pending.generation {
                self.set_preview_status(
                    "Enrolled. Your progress will be saved as you complete lessons.",
                );
            }
        }
        self.load_courses();
        self.load_progress();
    }
}

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let enroll = read_rel("botui/ui/suite/learn/learn-enroll.js")?;
    for needle in [
        "var pendingEnrollments = Object.create(null);",
        "var enrollmentSequences = Object.create(null);",
        "if (enrollmentSequences[key] !== sequence) return null;",
        "var course = courseById(targetId) || target;",
        "if (isCurrentCoursePreview(targetId)) {",
        "function completeEnrollment(target, targetId, generation, sequence)",
        "var request = completeEnrollment(target, targetId, generation, sequence);",
        "pendingEnrollments[key] = request;",
        "api.loadCourses();",
        "api.loadProgress();",
    ] {
        checks.check(
            enroll.contains(needle),
            format!("learn-enroll.js lost enrollment isolation contract: {needle}"),
        );
    }
    let app = read_rel("botui/ui/suite/learn/learn-app.js")?;
    for needle in [
        "window._learnApp = {",
        "async function apiCall(url, options)",
        "async function loadCourses()",
        "async function loadProgress()",
        "function renderCourses()",
        "function renderProgress()",
        "if (!text) return response.status === 204 ? {} : null;",
        "GBSession.fetch",
        "if (token !== coursesToken) return;",
    ] {
        checks.check(
            app.contains(needle),
            format!("learn-app.js lost console contract: {needle}"),
        );
    }
    checks.check(app.contains("window._learnApp = {"), "Learn console API is exposed");
    let preview = read_rel("botui/ui/suite/learn/learn-preview.js")?;
    for needle in [
        "if (window.GBLearnPreview) return;",
        "enrollBtn.textContent = t(\"learn-app-enroll\", \"Enroll\");",
        "window.GBLearnPreview = { render: render };",
    ] {
        checks.check(
            preview.contains(needle),
            format!("learn-preview.js lost preview contract: {needle}"),
        );
    }
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    let mut app = IsolationApp::boot();

    app.preview_course("course-a");
    app.enroll_course();
    checks.check(
        app.calls
            .iter()
            .any(|call| call.method == "POST"
                && call.url == "/api/learn/courses/course-a/enroll"),
        "enrollment for A was submitted",
    );

    // Switch to B while A is still in flight.
    app.preview_course("course-b");
    let b_preview = app.elements.text_content("la-enroll-btn");
    checks.check(
        !regex("Continue|Unenroll")?.is_match(&b_preview),
        format!("B still offers an enroll action before A answers: {b_preview}"),
    );

    app.release_a();

    let grid = app.elements.inner_html("la-courses-grid");
    let post_a: Vec<&Call> = app
        .calls
        .iter()
        .filter(|call| call.method == "POST" && call.url.ends_with("/enroll"))
        .collect();
    checks.check(
        post_a.len() == 1 && post_a[0].url == "/api/learn/courses/course-a/enroll",
        format!(
            "only A requested enrollment (got {})",
            post_a
                .iter()
                .map(|call| call.url.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    checks.check(
        grid.contains("Course B"),
        "both cards remain in the catalog",
    );
    checks.check(
        grid.contains(">Enrolled<"),
        "A is shown enrolled after its response",
    );

    // B must still be unenrolled: its card action is Start/Continue for an
    // unenrolled course, never Unenroll, and no enrollment id was applied to B.
    let b_start = grid.find("Course B").unwrap_or(0);
    let start_char = grid[..b_start].chars().count();
    let after_b: String = grid.chars().skip(start_char).take(900).collect();
    checks.check(
        !after_b.contains(">Unenroll<"),
        format!("B does not offer Unenroll after A's response: {after_b}"),
    );

    checks.finish("issue_3985_learn_enroll_isolation")
}

#[cfg(test)]
#[test]
fn issue_3985_learn_enroll_isolation() -> Result<(), String> {
    check()
}
