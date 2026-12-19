use super::support::{count_matches, file_exists, require_text, suite};

#[test]
fn timeclock_files_exist() {
    assert!(file_exists("botui/ui/suite/timeclock/timeclock.js"), "timeclock.js missing");
    assert!(file_exists("botui/ui/suite/timeclock/timeclock.html"), "timeclock.html missing");
}

#[test]
fn timeclock_is_mount_safe_after_load() {
    let src = suite("timeclock/timeclock.js");
    let mount_safe = src.contains("readyState")
        || !src.contains("DOMContentLoaded")
        || src.contains("GBAppLifecycle");
    assert!(
        mount_safe,
        "timeclock should be mount-safe (readyState / GBAppLifecycle / no DOMContentLoaded)"
    );
    require_text(&src, "GBAppLifecycle.begin(\"timeclock\")", "lifecycle begin");
    let html = suite("timeclock/timeclock.html");
    for id in [
        "tc-clock", "tc-date", "tc-zone", "tc-content", "tc-ot-open", "tc-ot-modal",
        "tc-ot-cancel", "tc-ot-form", "tc-status",
    ] {
        require_text(&html, &format!(r#"id="{id}""#), "timeclock shell id");
    }
    require_text(&src, r#"document.getElementById("tc-clock")"#, "clock marker");
}

#[test]
fn timeclock_overtime_open_has_at_most_one_listener() {
    let src = suite("timeclock/timeclock.js");
    require_text(&src, r#"var openBtn = document.getElementById("tc-ot-open");"#, "open button lookup");
    assert_eq!(
        count_matches(&src, r#"openBtn.addEventListener("click""#),
        1,
        "expected one click listener on tc-ot-open"
    );
    require_text(&src, "if (openBtn) openBtn.addEventListener(\"click\"", "open guard");
}

#[test]
fn timeclock_renders_hostile_input_as_text() {
    let src = suite("timeclock/timeclock.js");
    assert!(
        src.contains("textContent") || src.contains("escape") || src.contains("innerText"),
        "timeclock should render hostile input as text"
    );
    require_text(&src, "c.textContent =", "clock text");
    require_text(&src, "option.textContent =", "employee option text");
    require_text(&src, "el.textContent = message || \"\";", "status text");
}
