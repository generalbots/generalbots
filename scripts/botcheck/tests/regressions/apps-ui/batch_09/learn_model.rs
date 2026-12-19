use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Course {
    pub id: String,
    pub title: String,
    pub description: String,
    pub difficulty: String,
    pub duration_minutes: i64,
    pub duration: String,
    pub enrolled_count: i64,
    pub enrolled: bool,
    pub enrollment_id: Option<String>,
    pub completed: bool,
    pub progress: f64,
    pub lesson_count: i64,
}

impl Course {
    pub fn new(id: &str, title: &str) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: "fixture".to_string(),
            difficulty: "beginner".to_string(),
            duration_minutes: 20,
            duration: "20 min".to_string(),
            enrolled_count: 0,
            enrolled: false,
            enrollment_id: None,
            completed: false,
            progress: 0.0,
            lesson_count: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub hours_learned: f64,
    pub courses_completed: i64,
    pub courses_in_progress: i64,
    pub streak: i64,
    pub longest_streak: i64,
    pub avg_session: f64,
}

impl Progress {
    pub fn new(courses_in_progress: i64) -> Self {
        Self {
            hours_learned: 0.0,
            courses_completed: 0,
            courses_in_progress,
            streak: 0,
            longest_streak: 0,
            avg_session: 0.0,
        }
    }
}

pub fn progress_of(course: &Course) -> f64 {
    if !course.progress.is_finite() {
        return 0.0;
    }
    course.progress.clamp(0.0, 100.0)
}

pub fn is_enrolled(course: &Course) -> bool {
    course.enrolled
        || course
            .enrollment_id
            .as_deref()
            .map(|value| !value.is_empty())
            .unwrap_or(false)
        || progress_of(course) > 0.0
}

pub fn is_completed(course: &Course) -> bool {
    course.completed || progress_of(course) >= 100.0
}

pub fn render_courses(courses: &[Course]) -> String {
    if courses.is_empty() {
        return "<div class=\"learn-app-empty\" role=\"status\" aria-live=\"polite\"><h3>No Courses Available</h3><p>Check back later for new content</p></div>".to_string();
    }
    courses
        .iter()
        .map(|course| {
            let difficulty = match course.difficulty.as_str() {
                "beginner" => "beginner",
                "advanced" => "advanced",
                _ => "intermediate",
            };
            let pct = progress_of(course);
            let enrolled = is_enrolled(course);
            let completed = is_completed(course);
            let state_badge = if completed {
                "<span class=\"learn-app-badge earned\">Completed</span>"
            } else if enrolled {
                "<span class=\"learn-app-badge\">Enrolled</span>"
            } else {
                ""
            };
            let action = if completed {
                "Review"
            } else if enrolled {
                "Continue"
            } else {
                "Start Course"
            };
            let leave = if enrolled && !completed {
                format!(
                    "<button class=\"learn-app-btn\" onclick=\"event.stopPropagation();window._learnApp.unenrollCourse('{}')\">Unenroll</button>",
                    course.id
                )
            } else {
                String::new()
            };
            let duration = if !course.duration.is_empty() {
                course.duration.clone()
            } else if course.duration_minutes > 0 {
                format!("{} min", course.duration_minutes)
            } else {
                String::new()
            };
            let progress_html = if pct > 0.0 {
                format!(
                    "<div class=\"learn-app-progress\" role=\"progressbar\" aria-valuemin=\"0\" aria-valuemax=\"100\" aria-valuenow=\"{pct}\"><div class=\"learn-app-progress-fill\" style=\"width:{pct}%\"></div></div>"
                )
            } else {
                String::new()
            };
            format!(
                "<div class=\"learn-app-card\" onclick=\"window._learnApp.previewCourse('{id}')\"><div class=\"learn-app-card-header\"><span class=\"learn-app-card-title\">{title}</span><span class=\"learn-app-badge {difficulty}\">{difficulty}</span>{state_badge}</div><div class=\"learn-app-card-desc\">{description}</div><div class=\"learn-app-card-meta\"><span>{duration}</span><span>{lessons} lessons</span><span>{enrolled_count} enrolled</span></div>{progress_html}<div class=\"learn-app-card-actions\"><button class=\"learn-app-btn learn-app-btn-primary\" onclick=\"event.stopPropagation();window._learnApp.previewCourse('{id}')\">{action}</button>{leave}</div></div>",
                id = course.id,
                title = course.title,
                description = course.description,
                lessons = course.lesson_count,
                enrolled_count = course.enrolled_count,
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

pub fn render_progress(progress: &Progress) -> String {
    let stats: Vec<(&str, String)> = vec![
        (
            "Hours Learned",
            format!("{:.1}h", progress.hours_learned),
        ),
        ("Courses Done", progress.courses_completed.to_string()),
        (
            "Courses In Progress",
            progress.courses_in_progress.to_string(),
        ),
        (
            "Current Streak",
            format!("{} days", progress.streak),
        ),
        (
            "Longest Streak",
            format!("{} days", progress.longest_streak),
        ),
        (
            "Avg Session",
            format!("{} min", progress.avg_session),
        ),
    ];
    stats
        .iter()
        .map(|(label, value)| {
            format!(
                "<div class=\"learn-app-stat-row\"><span class=\"learn-app-stat-row-label\">{label}</span><span class=\"learn-app-stat-row-value\">{value}</span></div>"
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

pub struct PreviewRender {
    pub button_text: String,
    pub title: String,
    pub body_html: String,
    pub status: String,
}

pub fn render_preview(course: &Course, pending: bool) -> PreviewRender {
    let pct = progress_of(course);
    let enrolled = is_enrolled(course);
    let completed = is_completed(course);
    let state = if completed {
        "Completed"
    } else if enrolled {
        "Enrolled"
    } else {
        "Not enrolled"
    };
    let button_text = if pending {
        "Enrolling…"
    } else if enrolled {
        "Review"
    } else {
        "Enroll"
    };
    let title = if course.title.is_empty() {
        "Course Preview".to_string()
    } else {
        course.title.clone()
    };
    let body_html = format!(
        "<div class=\"learn-app-preview-meta\"><span class=\"learn-app-badge {}\">{}</span><span class=\"learn-app-preview-duration\">{} | {} lessons</span></div><p class=\"learn-app-preview-desc\">{}</p><p class=\"learn-app-preview-state\">{}{}</p>",
        course.difficulty,
        course.difficulty,
        course.duration,
        course.lesson_count,
        course.description,
        state,
        if pct > 0.0 {
            format!(" · {}%", pct.round())
        } else {
            String::new()
        }
    );
    let status = if enrolled {
        "You are already enrolled. This lesson keeps your confirmed progress."
    } else {
        "Enroll to open a lesson and keep your progress."
    };
    PreviewRender {
        button_text: button_text.to_string(),
        title,
        body_html,
        status: status.to_string(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub text_content: String,
    pub inner_html: String,
    pub display: Option<String>,
}

pub struct Elements {
    map: BTreeMap<String, Element>,
}

impl Elements {
    pub fn new() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }

    pub fn get(&mut self, id: &str) -> &mut Element {
        self.map.entry(id.to_string()).or_default()
    }

    pub fn show_modal(&mut self, id: &str) {
        self.get(id).display = Some("flex".to_string());
    }

    pub fn is_visible(&mut self, id: &str) -> bool {
        self.get(id).display.as_deref() != Some("none")
    }

    pub fn text_content(&mut self, id: &str) -> String {
        self.get(id).text_content.clone()
    }

    pub fn inner_html(&mut self, id: &str) -> String {
        self.get(id).inner_html.clone()
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub url: String,
    pub method: String,
}
