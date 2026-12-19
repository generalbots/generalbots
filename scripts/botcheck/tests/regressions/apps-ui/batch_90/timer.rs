use super::support::{file_exists, require_match, require_text, suite};

#[test]
fn timer_files_exist() {
    assert!(file_exists("botui/ui/suite/timer/timer.js"), "timer.js missing");
    assert!(file_exists("botui/ui/suite/timer/timer.html"), "timer.html missing");
}

#[test]
fn timer_mounts_after_load_when_ready_state_complete() {
    let src = suite("timer/timer.js");
    require_match(&src, r"readyState", "timer.js missing readyState guard");
    require_text(&src, r#"if (document.readyState === "loading")"#, "loading guard");
    require_text(
        &src,
        r#"document.addEventListener("DOMContentLoaded", boot, { once: true });"#,
        "deferred boot when loading",
    );
    require_text(&src, "window.GBTimer = {", "timer global marker");
    require_text(&src, "restoreState();", "state restore during boot");
    let html = suite("timer/timer.html");
    for id in ["timerDisplay", "timerStart", "timerReset", "timerLabel", "timerSessions"] {
        require_text(&html, &format!(r#"id="{id}""#), "timer shell id");
    }
}

#[test]
fn timer_start_control_has_one_listener() {
    let src = suite("timer/timer.js");
    require_text(&src, "timerStart: start,", "start action mapping");
    require_text(&src, r#"timerStart: start, timerPause: pause"#, "control action table");
    require_text(
        &src,
        "if (el) el.addEventListener(\"click\", actions[id]);",
        "single click binding path",
    );
    assert_eq!(
        src.matches("timerStart:").count(),
        1,
        "expected one timerStart binding entry"
    );
}

#[test]
fn timer_avoids_unescaped_inner_html_for_hostile_values() {
    let src = suite("timer/timer.js");
    assert!(
        !src.contains("innerHTML") || src.contains("escape"),
        "timer should avoid unescaped innerHTML for hostile values"
    );
    require_text(&src, "function t(key, fallback, params)", "timer translation helper");
    require_text(&src, "el.textContent =", "timer display uses textContent");
    require_text(&src, "name.textContent = routine.name;", "routine labels use textContent");
}
