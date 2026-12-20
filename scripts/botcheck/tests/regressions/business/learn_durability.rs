//! Offline Rust botcheck regression for #4421.
//!
//! Learn courses, enrollments and Continue progress must survive a service
//! restart in the shared `learn_*` tables. These checks pin the durable source
//! path and exercise a deterministic fixture of the same rules for the three
//! acceptance scenarios: restart + idempotent completion, learner/workspace/
//! draft isolation, and failed-write truthfulness. No server or database runs.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[path = "../apps-ui/shared_support/issue_4421_learn_fixture.rs"]
mod fixture;

use fixture::{
    synthetic_store, Failure, Service,
};

#[test]
fn routes_use_the_durable_learn_tables_with_memory_only_as_fallback() {
    let routes = read("botserver/crates/botlearn/src/routes_learn.rs");
    for needle in [
        "durable_routes::list_courses(&headers, user_id)",
        "durable_routes::create_course(&headers, user_id, payload.clone())",
        "durable_routes::publish_course(&headers, user_id, course_id)",
        "durable_routes::enroll(&headers, user_id, course_id)",
        "durable_routes::update_progress(",
        "durable_routes::complete_course(user_id, enrollment_id)",
        "durable_routes::progress_summary(&headers, user_id)",
        "durable_routes::certifications(&headers, user_id)",
    ] {
        contains(&routes, needle, "durable route dispatch");
    }
    contains(&routes, "content_store::", "memory fallback remains for offline mode");
    contains(
        &routes,
        "Ok(Json(Vec::new()))",
        "certifications fall back to an empty list, never a fabricated credential",
    );

    let durable = read("botserver/crates/botlearn/src/routes_learn_durable.rs");
    contains(
        &durable,
        "if !durability::configured().map_err(http)?",
        "durable path only runs when a database is configured",
    );
    contains(&durable, "durability::connection().map_err(http)?", "database connection");
    contains(&durable, "progress::record_lesson(", "durable lesson progress");
    contains(&durable, "progress::progress_counts(", "durable progress counters");
    contains(&durable, "progress::hours_learned(", "durable hours");
    contains(&durable, "completion::list_certifications(", "durable certifications");
}

#[test]
fn completions_are_locked_single_row_and_recomputed_in_one_transaction() {
    let progress = read("botserver/crates/botlearn/src/durability/progress.rs");
    for needle in [
        "conn.transaction::<(Enrollment, CourseProgress), LearnError, _>",
        "learn_user_progress::lesson_id.is_null()",
        ".for_update()",
        "if enrollment_row.user_id != user_id",
        "row.completed_at.or(Some(now))",
        "learn_user_progress::status.eq(\"completed\")",
        "on_conflict_do_nothing()",
        "next_lesson(&lessons, &completed_set, lesson, completed)",
        "compute_progress(tx, user_id, enrollment_row.course_id, &lessons)?",
    ] {
        contains(&progress, needle, "durable completion transaction");
    }
    let upsert = progress
        .split("fn upsert_target_lesson(")
        .nth(1)
        .and_then(|rest| rest.split("pub fn record_lesson(").next())
        .unwrap_or("");
    assert!(!upsert.is_empty(), "single-row lesson upsert missing");
    contains(
        upsert,
        "learn_user_progress::lesson_id.eq(Some(lesson_id))",
        "one completion row per learner, course and lesson",
    );
    assert_eq!(
        upsert.matches("diesel::insert_into(learn_user_progress::table)").count(),
        1,
        "upsert inserts at most one lesson row"
    );
    let enrollment = progress
        .split("pub fn enroll(")
        .nth(1)
        .and_then(|rest| rest.split("pub fn unenroll(").next())
        .unwrap_or("");
    contains(
        &enrollment,
        "learn_user_progress::lesson_id.is_null()",
        "enrollment row is separate from lesson rows",
    );
    contains(
        &enrollment,
        "on_conflict_do_nothing()",
        "repeat enrollment keeps the same row",
    );

    let mod_source = read("botserver/crates/botlearn/src/durability/mod.rs");
    contains(&mod_source, "impl From<diesel::result::Error> for LearnError", "database errors are typed");
    contains(&mod_source, "Self::Unavailable(message)", "failed writes map to unavailable");
    contains(
        &mod_source,
        "Self::Unavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message)",
        "failed writes map to HTTP 503",
    );
    contains(
        &mod_source,
        "\"streak\": Value::Null",
        "unmeasured streak is explicitly null",
    );
    contains(
        &mod_source,
        "\"longest_streak\": Value::Null",
        "unmeasured longest streak is explicitly null",
    );
    contains(
        &mod_source,
        "\"avg_session\": Value::Null",
        "unmeasured average session is explicitly null",
    );
    contains(
        &mod_source,
        "\"badges\": Value::Null",
        "unmeasured badges are explicitly null",
    );
    contains(
        &mod_source,
        "\"unavailable\": [\"streak\", \"longest_streak\", \"avg_session\", \"badges\"]",
        "summary marks unavailable metrics",
    );
    contains(&mod_source, "pub fn next_lesson(", "pure Continue selection seam");
    contains(&mod_source, "pub fn progress_summary_value(", "summary builder");

    let completion = read("botserver/crates/botlearn/src/durability/completion.rs");
    contains(&completion, "learn_certificates::table", "certificates come from the real table");
    contains(&completion, "if completed_count < lessons.len()", "cannot complete before every lesson");
    contains(&completion, "course.title AS course_title", "certification names come from the course row");
}

#[test]
fn catalog_visibility_is_workspace_and_publication_scoped() {
    let catalog = read("botserver/crates/botlearn/src/durability/catalog.rs");
    for needle in [
        "learn_courses::organization_id.is_null()",
        "learn_courses::organization_id.eq(Some(ws))",
        "learn_courses::is_published",
        ".or(learn_courses::created_by.eq(Some(user_id)))",
        "learn_courses::created_by.eq(Some(user_id))",
    ] {
        contains(&catalog, needle, "catalog visibility filter");
    }
    let list = catalog
        .split("pub fn list_courses(")
        .nth(1)
        .and_then(|rest| rest.split("pub fn load_accessible_course(").next())
        .unwrap_or("");
    assert!(
        list.matches("learn_courses::organization_id").count() >= 2,
        "list_courses scopes both workspace and global catalogs"
    );
    let accessible = catalog
        .split("pub fn load_accessible_course(")
        .nth(1)
        .and_then(|rest| rest.split("pub fn create_course(").next())
        .unwrap_or("");
    contains(accessible, "is_published", "accessible course honors publication");
    contains(accessible, "created_by.eq(Some(user_id))", "author keeps draft access");
    contains(accessible, "organization_id", "accessible course honors workspace");
}

#[test]
fn visible_stats_distinguish_real_zero_from_unavailable_and_credentials() {
    let app = read("botui/ui/suite/learn/learn-app.js");
    for needle in [
        "progress.streak == null ? unavailable",
        "progress.longest_streak == null ? unavailable",
        "progress.avg_session == null ? unavailable",
        "progress.badges == null) badges.textContent = unavailable",
        "progress.hours_learned || 0",
        "progress.courses_completed || 0",
        "progress.courses_in_progress || 0",
        "\"learn-app-status-unavailable\"",
        "\"learn-app-complete-to-earn\"",
        "if (!response.ok)",
        "showFeedback(apiErrorMessage(lastApiStatus), \"error\")",
        "\"learn-app-error-request\"",
    ] {
        contains(&app, needle, "truthful Learn statistics");
    }
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"));
        contains(
            &catalog,
            "learn-app-status-unavailable = ",
            "localized unavailable status",
        );
    }
    absent(&app, "Streak: 0", "never fabricates a zero streak");
    absent(&app, "Learn content unavailable = 0", "never turns unavailable into zero");
}

#[test]
fn learner_continues_at_lesson_two_after_restart_with_one_completion() {
    let mut first_process = Service::restarted(synthetic_store());
    let enrolled = first_process.enroll("learner-a", "course-a", None);
    assert_eq!(enrolled, Ok("enroll-a"));
    assert!(first_process.cache.contains(&"course-a"));
    assert_eq!(
        first_process.record_lesson("learner-a", "course-a", "lesson-1", true, false),
        Ok(())
    );
    assert_eq!(
        first_process.record_lesson("learner-a", "course-a", "lesson-2", false, false),
        Ok(())
    );
    assert_eq!(
        first_process.record_lesson("learner-a", "course-a", "lesson-1", true, false),
        Ok(())
    );

    let mut restarted = Service::restarted(first_process.store.clone());
    let view = restarted.progress_for("learner-a", "course-a");
    assert_eq!(view.lesson_count, 3);
    assert_eq!(view.lessons_completed, 1);
    assert_eq!(view.current_lesson, Some("lesson-2"));
    assert_eq!(view.current_order, Some(2));
    assert!(view.percent < 50.0);
    assert_eq!(restarted.store.certificates.len(), 0);
    assert!(restarted.store.enrollments[0].completed_at.is_none());

    let completion_rows = restarted
        .store
        .progress
        .iter()
        .filter(|row| row.user == "learner-a" && row.status == "completed")
        .count();
    assert_eq!(completion_rows, 1, "repeating completion keeps one row");
    assert_eq!(
        restarted.record_lesson("learner-a", "course-a", "lesson-1", true, false),
        Ok(())
    );
    assert_eq!(
        restarted.progress_for("learner-a", "course-a").lessons_completed,
        1
    );
}

#[test]
fn learner_b_is_independent_and_workspaces_and_drafts_stay_isolated() {
    let mut service = Service::restarted(synthetic_store());
    assert_eq!(service.enroll("learner-a", "course-a", None), Ok("enroll-a"));
    assert_eq!(service.enroll("learner-b", "course-a", None), Ok("enroll-a"));
    assert_eq!(
        service.record_lesson("learner-a", "course-a", "lesson-1", true, false),
        Ok(())
    );

    let outline = service.courses_for("learner-a", None);
    let outline_b = service.courses_for("learner-b", None);
    assert_eq!(
        outline.iter().map(|course| course.id).collect::<Vec<_>>(),
        outline_b.iter().map(|course| course.id).collect::<Vec<_>>(),
        "both learners see the same published outline"
    );
    assert_eq!(service.progress_for("learner-a", "course-a").lessons_completed, 1);
    assert_eq!(service.progress_for("learner-b", "course-a").lessons_completed, 0);

    let workspace_one = service.courses_for("learner-b", Some("workspace-1"));
    assert!(workspace_one.iter().any(|course| course.id == "course-b"));
    assert!(!workspace_one.iter().any(|course| course.id == "draft"));
    assert!(workspace_one.iter().any(|course| course.id == "course-a"), "published global courses remain visible in every workspace");
    let workspace_two = service.courses_for("learner-b", Some("workspace-2"));
    assert_eq!(
        workspace_two.iter().map(|course| course.id).collect::<Vec<_>>(),
        ["course-a"],
        "another workspace sees global courses but not workspace-1 courses or drafts"
    );
    assert_eq!(
        service.enroll("learner-b", "course-b", Some("workspace-2")),
        Err(Failure::NotFound)
    );
    assert_eq!(
        service.enroll("learner-b", "draft", Some("workspace-1")),
        Err(Failure::NotFound)
    );
    let author_drafts = service.courses_for("author", Some("workspace-1"));
    assert!(author_drafts.iter().any(|course| course.id == "draft"));
}

#[test]
fn failed_write_preserves_progress_and_reports_unavailable_without_fabrication() {
    let mut service = Service::restarted(synthetic_store());
    assert_eq!(service.enroll("learner-a", "course-a", None), Ok("enroll-a"));
    assert_eq!(
        service.record_lesson("learner-a", "course-a", "lesson-1", true, false),
        Ok(())
    );
    assert_eq!(
        service.record_lesson("learner-a", "course-a", "lesson-2", false, false),
        Ok(())
    );
    let before = service.progress_for("learner-a", "course-a");

    let failed = service.record_lesson("learner-a", "course-a", "lesson-2", true, true);
    assert!(failed.is_err());
    assert_eq!(failed.err().map(|error| error.status()), Some(503));
    let after = service.progress_for("learner-a", "course-a");
    assert_eq!(after.lessons_completed, before.lessons_completed);
    assert_eq!(after.current_lesson, Some("lesson-2"));
    assert_eq!(after.percent, before.percent);
    assert!(service.store.certificates.is_empty());

    let summary = service.summary("learner-a", None);
    assert_eq!(summary.courses_completed, 0, "real zero stays measurable");
    assert_eq!(summary.courses_in_progress, 1);
    assert_eq!(summary.courses_total, 1);
    assert_eq!(summary.streak, None, "unmeasured streak is unavailable");
    assert_eq!(summary.hours_learned, 0.0);
    assert_eq!(
        summary.unavailable,
        ["streak", "longest_streak", "avg_session", "badges"]
    );
    assert!(
        service.store.certificates.is_empty(),
        "a failed write never issues a credential"
    );
}
