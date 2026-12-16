use super::common::{read_rel, regex, Checks};
use super::learn_refresh_app::RefreshApp;

fn source_contains_checked(checks: &mut Checks) -> Result<(), String> {
    let app = read_rel("botui/ui/suite/learn/learn-app.js")?;
    for needle in [
        "async function apiCall(url, options)",
        "if (!text) return response.status === 204 ? {} : null;",
        "async function loadCourses()",
        "async function loadProgress()",
        "function renderCourses()",
        "function renderProgress()",
        "window._learnApp = {",
    ] {
        checks.check(
            app.contains(needle),
            format!("learn-app.js lost refresh/204 contract: {needle}"),
        );
    }
    let enroll = read_rel("botui/ui/suite/learn/learn-enroll.js")?;
    for needle in [
        "async function unenrollCourse(courseId)",
        "if (!course || !isEnrolled(course) || unenrolling) return null;",
        "var data = await api.post(\"/api/learn/courses/\" + course.id + \"/enroll\", { method: \"DELETE\" });",
        "if (!data) {",
        "api.loadCourses();",
        "api.loadProgress();",
        "\"The course could not be left. Check your session and try again.\"",
    ] {
        checks.check(
            enroll.contains(needle),
            format!("learn-enroll.js lost enroll refresh contract: {needle}"),
        );
    }
    let preview = read_rel("botui/ui/suite/learn/learn-preview.js")?;
    checks.check(
        preview.contains("enrollBtn.textContent = t(\"learn-app-enroll\", \"Enroll\");"),
        "learn-preview.js exposes the Enroll action",
    );
    Ok(())
}

fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    source_contains_checked(&mut checks)?;

    let mut app = RefreshApp::boot();

    let grid = app.elements.inner_html("la-courses-grid");
    checks.check(
        grid.contains("Start Course"),
        "unenrolled card must offer Start Course",
    );
    checks.check(
        !grid.contains(">Enrolled<"),
        "card must not claim enrollment before the POST",
    );

    // Leaving a course the learner never joined must not touch the API.
    let before_noop = app.calls.len();
    let noop = app.unenroll_course(Some("course-uat"));
    checks.check(noop.is_none(), "unenroll must be a no-op when not enrolled");
    checks.check(
        !app.calls[before_noop..]
            .iter()
            .any(|call| call.method == "DELETE"),
        "a card that is not enrolled must not send DELETE",
    );
    checks.check(
        app.confirm_calls == 0,
        "no confirmation when there is nothing to leave",
    );

    app.preview_course("course-uat");
    checks.check_eq(
        app.elements.text_content("la-enroll-btn"),
        "Enroll".to_string(),
        "preview must offer Enroll",
    );

    let before = app.calls.len();
    app.enroll_course();
    let during = app.calls[before..].to_vec();
    checks.check(
        during
            .iter()
            .any(|call| call.method == "POST" && call.url.contains("/api/learn/courses/course-uat/enroll")),
        "enroll must POST to the RESTful route",
    );
    let enroll_index = during.iter().position(|call| call.url.contains("/enroll"));
    let after_enroll = match enroll_index {
        Some(index) => &during[index + 1..],
        None => &during[..],
    };
    checks.check(
        after_enroll
            .iter()
            .any(|call| call.method == "GET" && call.url == "/api/learn/courses"),
        "successful enroll must re-read the catalog (card state)",
    );
    checks.check(
        after_enroll
            .iter()
            .any(|call| call.method == "GET" && call.url == "/api/learn/progress"),
        "successful enroll must re-read progress (counters)",
    );

    // The refreshed read model is what the learner sees.
    let grid = app.elements.inner_html("la-courses-grid");
    checks.check(
        grid.contains(">Enrolled<"),
        "card must show Enrolled after the refresh",
    );
    checks.check(
        grid.contains("1 enrolled"),
        "card must show the new enrolled_count",
    );
    let stats = app.elements.inner_html("la-stats-list");
    checks.check(
        stats.contains("Courses In Progress"),
        "progress tab must list Courses In Progress",
    );
    checks.check(
        regex(r#"learn-app-stat-row-value">1<"#)?.is_match(&stats),
        "progress tab must show 1 course in progress",
    );
    checks.check(
        grid.contains("Continue"),
        "card action must switch to Continue",
    );
    checks.check(
        grid.contains(">Unenroll<"),
        "enrolled card must offer Unenroll",
    );

    // Leaving: DELETE the RESTful enrollment route, then re-read both read models.
    let before_leave = app.calls.len();
    let left = app.unenroll_course(Some("course-uat"));
    checks.check(left.is_some(), "unenroll must resolve to the course on 204");
    let during_leave = app.calls[before_leave..].to_vec();
    let delete_at = during_leave.iter().position(|call| {
        call.method == "DELETE" && call.url == "/api/learn/courses/course-uat/enroll"
    });
    checks.check(
        delete_at.is_some(),
        "unenroll must DELETE /api/learn/courses/course-uat/enroll",
    );
    let after_leave = match delete_at {
        Some(index) => &during_leave[index + 1..],
        None => &during_leave[..],
    };
    checks.check(
        after_leave
            .iter()
            .any(|call| call.method == "GET" && call.url == "/api/learn/courses"),
        "successful unenroll must re-read the catalog (card state)",
    );
    checks.check(
        after_leave
            .iter()
            .any(|call| call.method == "GET" && call.url == "/api/learn/progress"),
        "successful unenroll must re-read progress (counters)",
    );
    let grid = app.elements.inner_html("la-courses-grid");
    checks.check(
        !grid.contains(">Enrolled<"),
        "card must stop showing Enrolled after leaving",
    );
    checks.check(
        grid.contains("Start Course"),
        "card action must return to Start Course",
    );
    checks.check(
        !grid.contains(">Unenroll<"),
        "unenrolled card must not offer Unenroll",
    );
    let stats = app.elements.inner_html("la-stats-list");
    checks.check(
        regex(r#"learn-app-stat-row-value">0<"#)?.is_match(&stats),
        "progress tab must drop back to 0 in progress",
    );

    // A rejected DELETE keeps the enrollment and must not announce success.
    app.preview_course("course-uat");
    app.enroll_course();
    app.set_delete_fails(true);
    let before_fail = app.calls.len();
    let failed_leave = app.unenroll_course(Some("course-uat"));
    checks.check(
        failed_leave.is_none(),
        "failed unenroll must not report a removed enrollment",
    );
    let during_fail = app.calls[before_fail..].to_vec();
    let failed_delete = during_fail.iter().position(|call| {
        call.method == "DELETE" && call.url == "/api/learn/courses/course-uat/enroll"
    });
    checks.check(
        failed_delete.is_some(),
        "failed unenroll must still send the DELETE",
    );
    let after_fail = match failed_delete {
        Some(index) => &during_fail[index + 1..],
        None => &during_fail[..],
    };
    checks.check(
        !after_fail.iter().any(|call| {
            call.method == "GET"
                && (call.url == "/api/learn/courses" || call.url == "/api/learn/progress")
        }),
        "a failed unenroll must not refresh as if it succeeded",
    );
    let grid = app.elements.inner_html("la-courses-grid");
    checks.check(
        grid.contains(">Enrolled<"),
        "failed unenroll must keep the card Enrolled",
    );
    checks.check(
        grid.contains("1 enrolled"),
        "failed unenroll must keep the enrolled count",
    );
    let stats = app.elements.inner_html("la-stats-list");
    checks.check(
        regex(r#"learn-app-stat-row-value">1<"#)?.is_match(&stats),
        "failed unenroll must keep 1 course in progress",
    );
    let preview_status = app.elements.text_content("la-preview-status");
    checks.check(
        preview_status.contains("could not be left"),
        format!("failed unenroll must show the failure: {preview_status}"),
    );

    checks.finish("learn_enroll_refresh")
}

#[cfg(test)]
#[test]
fn learn_enroll_refresh() -> Result<(), String> {
    check()
}
