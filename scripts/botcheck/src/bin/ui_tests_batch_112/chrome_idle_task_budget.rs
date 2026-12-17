use super::support::{
    count_matches, find_index, forbid_text, line_count, read, require_match, require_text, span,
};
use regex::Regex;

const CHROME: &str = "botui/ui/suite/js/window-manager/03_window_chrome.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/91_chrome_idle_task_budget.js";
const LAYOUT: &[&str] = &[
    "getComputedStyle",
    "getBoundingClientRect",
    "offsetWidth",
    "offsetHeight",
    "offsetTop",
    "scrollTop",
    "scrollHeight",
    "clientWidth",
    "clientHeight",
    "innerText",
    "visualViewport",
    "innerWidth",
];

fn ordered(text: &str, markers: &[&str], msg: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        let at = find_index(text, marker, &format!("{msg} must contain <{marker}>"));
        if let Some(previous) = last {
            assert!(at > previous, "{msg} order broken at <{marker}>");
        }
        last = Some(at);
    }
}

fn no_layout(text: &str, label: &str) {
    for read in LAYOUT {
        forbid_text(
            text,
            read,
            &format!("{label} must not read geometry: <{read}>"),
        );
    }
}

#[test]
fn boot_idle_task_flips_flag_and_class_and_runs_no_chrome_job() {
    let src = read(CHROME);
    assert!(
        src.len() > 500,
        "non-vacuity: 03_window_chrome.js is the shipped module"
    );
    let boot = span(&src, "function drainChromeWork() {", "var jobs = chromeWork;");
    assert!(
        boot.len() > 120,
        "non-vacuity: boot task has a real body, got {}",
        boot.len()
    );
    require_text(
        &boot,
        "if (!chromeBootFlipped) {",
        "the first task is gated by a one-shot flag",
    );
    require_text(
        &boot,
        "chromeBootFlipped = true;",
        "the flag is flipped in the boot task",
    );
    require_text(
        &boot,
        "document.documentElement.classList.add(",
        "the cheap class flip survives",
    );
    require_text(&boot, "return;", "the boot task returns before touching the queue");
    ordered(
        &boot,
        &[
            "if (!chromeBootFlipped) {",
            "chromeBootFlipped = true;",
            "document.documentElement.classList.add(",
            "return;",
        ],
        "boot task order is gate -> flag -> class flip -> early return",
    );
    assert_eq!(
        count_matches(&boot, "classList.add("),
        1,
        "the boot task performs exactly one class flip"
    );
    for call in [
        "jobs[",
        "forEach(",
        "splice(",
        "createElement",
        "appendChild",
        "innerHTML",
        "queueChromeWork(finish",
        "body.classList.add(\"gb-window-ready\")",
        "getTaskbarCenter",
        "getIconSvg",
    ] {
        forbid_text(
            &boot,
            call,
            &format!("boot task must not do chrome work: <{call}>"),
        );
    }
    no_layout(&boot, "the boot idle task");
    forbid_text(&boot, "gbT(", "the boot task adds no localized user string");
    forbid_text(&boot, "data-i18n", "the boot task adds no raw i18n key");
}

#[test]
fn queued_chrome_work_drains_in_bounded_coalesced_idle_slices() {
    let src = read(CHROME);
    let scheduler = span(
        &src,
        "var chromeWork = [], chromeWorkQueued = false;",
        "WM.defineMethods(",
    );
    require_text(
        &scheduler,
        "if (chromeWorkQueued) return;",
        "bursts coalesce into one scheduled task",
    );
    require_text(
        &scheduler,
        "window.requestIdleCallback(drainChromeWork, { timeout: 800 });",
        "the pass runs on idle",
    );
    require_text(
        &scheduler,
        "window.requestAnimationFrame(drainChromeWork);",
        "the pass keeps its rAF fallback",
    );
    assert_eq!(
        count_matches(
            &src,
            "window.requestIdleCallback(drainChromeWork, { timeout: 800 });"
        ),
        1,
        "there is exactly one chrome-drain scheduling site"
    );

    let drain = span(&src, "var jobs = chromeWork;", "function queueChromeWork(job) {");
    assert!(
        drain.len() > 200,
        "non-vacuity: bounded drain has a real body, got {}",
        drain.len()
    );
    for needle in [
        "CHROME_CHUNK",
        "Math.min(",
        "chromeCursor",
        "for (;",
        "jobs[chromeCursor]()",
        "scheduleChromeWork();",
        "chromeWork = [];",
        "chromeCursor = 0;",
    ] {
        require_text(&drain, needle, "bounded drain contract");
    }
    assert_eq!(
        count_matches(&drain, "jobs[chromeCursor]()"),
        1,
        "one job invocation site keeps the slice bounded"
    );

    let rx = match Regex::new(r"CHROME_CHUNK\s*=\s*(\d+)") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad CHROME_CHUNK regex: {error}");
            return;
        }
    };
    let chunk = match rx.captures(&src).and_then(|caps| caps.get(1)).and_then(|m| m.as_str().parse::<usize>().ok()) {
        Some(value) => value,
        None => {
            assert!(false, "CHROME_CHUNK must be a literal integer bound");
            return;
        }
    };
    assert!(
        (1..=16).contains(&chunk),
        "the chunk must stay small enough for the <=100 ms idle budget, got {chunk}"
    );
}

#[test]
fn no_idle_task_reads_layout_then_writes_and_geometry_stays_in_clamp() {
    let src = read(CHROME);
    let boot = span(&src, "function drainChromeWork() {", "var jobs = chromeWork;");
    let drain = span(&src, "var jobs = chromeWork;", "function queueChromeWork(job) {");
    let queue = span(&src, "function queueChromeWork(job) {", "WM.defineMethods(");

    no_layout(&boot, "the boot idle task");
    no_layout(&drain, "the bounded chrome drain");
    no_layout(&queue, "the chrome queue scheduler");
    forbid_text(&drain, ".style.", "the drain itself performs no inline style write");
    forbid_text(&drain, "classList.", "the drain itself performs no class write");

    let reveal = span(&src, "const reclampAfterReveal = () => {", "if (!links.length) {");
    require_text(
        &reveal,
        "window.requestIdleCallback(() => this._clampWindowIntoView(wid), { timeout: 800 })",
        "the clamp keeps its separate idle callback",
    );
    require_text(
        &reveal,
        "window.setTimeout(() => this._clampWindowIntoView(wid), 1)",
        "the clamp keeps its timer fallback",
    );

    let clamp = span(&src, "_clampWindowIntoView(id) {", "_sanityButton(id) {");
    assert_eq!(
        count_matches(&clamp, "getBoundingClientRect("),
        1,
        "the clamp still takes exactly one geometry snapshot"
    );
    ordered(
        &clamp,
        &[
            "// READ PHASE —",
            "const rect = win.getBoundingClientRect();",
            "// WRITE PHASE",
        ],
        "the clamp read phase still precedes its write phase",
    );
}

#[test]
fn guard_91_is_registered_focused_and_mutation_probe_ready() {
    let src = read(CHROME);
    let lines = line_count(&src);
    assert!(
        lines < 450,
        "03_window_chrome.js must stay under 450 lines, got {lines}"
    );
    let guard_src = read(GUARD);
    assert!(
        line_count(&guard_src) < 450,
        "guard must stay under 450 lines"
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/91_chrome_idle_task_budget\");",
        "guard 91 must be registered in webtest-office-fidelity.js to run in CI",
    );

    for literal in [
        "var chromeWork = [], chromeWorkQueued = false;",
        "if (chromeWorkQueued) return;",
        "if (remaining <= 0) queueChromeWork(finish);",
        "const timer = setTimeout(function () { queueChromeWork(finish); }, 3000);",
        "queueChromeWork(() => {",
        "// READ PHASE done",
        "body.classList.add(\"gb-window-ready\");",
        "reclampAfterReveal();",
        "_clampWindowIntoView(id) {",
    ] {
        require_text(
            &src,
            literal,
            &format!("pinned guard 68/76 literal survived: <{literal}>"),
        );
    }
    let finish = span(&src, "const finish = () => {", "const onOne = () => {");
    ordered(
        &finish,
        &[
            "body.classList.add(\"gb-window-ready\");",
            "reclampAfterReveal();",
        ],
        "guard 68 reveal-before-clamp order survives",
    );

    require_match(
        &guard_src,
        r"= process\.env\.GB_WCHROME_PROBE_ROOT",
        "probe root hook exists",
    );
    let hooks = match Regex::new(r"= process\.env\.GB_WCHROME_PROBE_ROOT") {
        Ok(rx) => rx.find_iter(&guard_src).count(),
        Err(error) => {
            assert!(false, "bad hook regex: {error}");
            0
        }
    };
    assert_eq!(
        hooks, 1,
        "the guard exposes exactly one probe-root hook for mutation testing"
    );
}
