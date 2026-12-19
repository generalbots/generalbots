use super::logic::*;
use super::types::*;
use crate::apps_ui::batch_31::folder_root::support::read_repo;
use regex::Regex;

fn course_fixture() -> Course {
    Course {
        id: "c1".to_string(),
        title: "Course".to_string(),
        enrolled: true,
        enrollment_id: Some("enr-1".to_string()),
        progress: 33.0,
        lesson_count: 3,
        current_lesson_id: Some("l3".to_string()),
        lessons: vec![
            Lesson::simple("l1", 1, "One", true),
            Lesson::simple("l2", 2, "Two", false),
            Lesson::simple("l3", 3, "Three", false),
        ],
        completed: false,
    }
}

#[test]
fn continue_and_resume_open_the_exact_named_lesson() {
    let mut app = LearnEnroll::new(vec![course_fixture()]);
    assert_eq!(
        app.course_by_id("c1").map(|course| course.title),
        Some("Course".to_string())
    );
    app.render_continue();
    assert!(!app.continue_hidden);
    assert!(app.continue_meta.contains("33% complete"), "shows confirmed percentage");
    assert!(app.continue_meta.contains("lesson 3 of 3"), "names exact next lesson");

    app.resume_course("c1");
    assert!(app.preview_body.contains("Lesson 3 of 3"), "resume opened lesson 3");
    assert!(app.preview_body.contains("Three"), "the lesson content is the named one");
    let puts = app
        .calls
        .iter()
        .filter(|call| call.starts_with("/api/learn/progress/enr-1 PUT"))
        .count();
    assert_eq!(puts, 1, "opening the lesson records exactly one progress read/write");
}

#[test]
fn mark_complete_posts_once_per_attempt_and_awards_server_progress() {
    let mut app = LearnEnroll::new(vec![course_fixture()]);
    app.resume_course("c1");
    app.calls.clear();
    app.mark_lesson_complete();
    app.mark_lesson_complete();
    assert_eq!(app.posts, 3, "each completion attempt posts exactly once");
    assert!(app.calls.iter().any(|call| call.starts_with("/api/learn/progress/enr-1 PUT")));
    assert!(app.calls.iter().any(|call| call == "courses"));
    assert!(app.calls.iter().any(|call| call == "progress"));
    assert!(!app.preview_status.is_empty(), "progress feedback is visible");
    assert!(!app.calls.iter().any(|call| call == "certifications"));
}

#[test]
fn rejected_save_changes_nothing_and_stays_retryable() {
    let mut app = LearnEnroll::new(vec![course_fixture()]);
    app.resume_course("c1");
    app.post_mode = PostMode::Rejected;
    app.preview_status.clear();
    app.mark_lesson_complete();
    assert!(app.preview_status.contains("Progress was not saved"));
    assert!(!app.calls.iter().any(|call| call == "certifications"));
}

#[test]
fn duplicate_enroll_click_produces_one_request() {
    let mut fresh = Course::fresh("c2", "Fresh");
    fresh.lesson_count = 2;
    fresh.lessons = vec![Lesson::simple("x1", 1, "One", false)];
    let mut app = LearnEnroll::new(vec![fresh]);
    app.post_mode = PostMode::EnrollResponse;
    app.enroll_disabled = false;
    app.preview_course("c2");
    app.posts = 0;
    let first = app.enroll_course();
    assert_eq!(app.enroll_text, "Enrolling…");
    let second = app.enroll_course();
    app.resolve_enrollments();
    assert!(first);
    assert!(!second);
    assert_eq!(app.posts, 1, "a double click produces one enrollment request");
    let updated = app.course_by_id("c2");
    assert_eq!(updated.as_ref().map(|course| course.enrolled), Some(true));
}

#[test]
fn server_side_contract_recomputes_progress() {
    let store = read_repo("botserver/crates/botlearn/src/content_store.rs");
    assert!(Regex::new(r"state\.completed\.insert\(lesson_id\)")
        .map(|pattern| pattern.is_match(&store))
        .unwrap_or(false));
    assert!(Regex::new(r"percent_for\(done, lessons\.len\(\)\)")
        .map(|pattern| pattern.is_match(&store))
        .unwrap_or(false));
    assert!(store.contains("lesson.lesson_order > order"));
    let routes = read_repo("botserver/crates/botlearn/src/routes_learn.rs");
    assert!(routes.contains("current_lesson_id"));
}
