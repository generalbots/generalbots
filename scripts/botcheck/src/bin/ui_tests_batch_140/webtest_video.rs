//! Port of `botui/ui/suite/tests/webtest_video.js`.
//!
//! The entry only concatenates the core/UI case registries and invokes the
//! UAT-only skip runner. Case modules are covered by the batch owning lines
//! 1075-1080; this port checks the entry wiring and registry shape.

use super::support::{exists, find_index, forbid_text, read, require_match, require_text};
use regex::Regex;

const WRAPPER: &str = "botui/ui/suite/tests/webtest_video.js";
const COMMON: &str = "botui/ui/suite/tests/webtest-video/00_common.js";
const CORE: &str = "botui/ui/suite/tests/webtest-video/10_cases_core.js";
const UI: &str = "botui/ui/suite/tests/webtest-video/20_cases_ui.js";
const GALLERY: &str = "botui/ui/suite/tests/webtest-video/30_gallery.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-video/40_runner.js";

#[test]
fn video_entry_concatenates_registries_and_invokes_the_runner() {
    let wrapper = read(WRAPPER);
    require_text(
        &wrapper,
        "const TESTS = [].concat(",
        "video entry concatenates case registries",
    );
    require_text(
        &wrapper,
        "require(\"./webtest-video/10_cases_core\")",
        "video entry loads core cases",
    );
    require_text(
        &wrapper,
        "require(\"./webtest-video/20_cases_ui\")",
        "video entry loads UI cases",
    );
    require_text(
        &wrapper,
        "const main = require(\"./webtest-video/40_runner\");",
        "video entry loads the runner",
    );
    require_text(&wrapper, "main(TESTS)", "video entry runs the case registry");
    require_text(
        &wrapper,
        "console.error(\"Fatal:\", e.message); process.exit(1);",
        "video entry reports fatal failures",
    );

    let core_at = find_index(&wrapper, "./webtest-video/10_cases_core", "core require");
    let ui_at = find_index(&wrapper, "./webtest-video/20_cases_ui", "ui require");
    let runner_at = find_index(&wrapper, "./webtest-video/40_runner", "runner require");
    let main_at = find_index(&wrapper, "main(TESTS)", "runner invocation");
    assert!(
        core_at < ui_at && ui_at < runner_at && runner_at < main_at,
        "video entry order must be core, ui, runner, main"
    );
    for path in [COMMON, CORE, UI, GALLERY, RUNNER] {
        assert!(exists(path), "missing webtest-video source {path}");
    }
}

#[test]
fn video_runner_is_uat_only_and_does_not_rewrite_the_gallery() {
    let runner = read(RUNNER);
    require_text(
        &runner,
        "const { GALLERY_PATH } = require(\"./00_common\");",
        "runner reuses the evidence gallery path",
    );
    require_text(
        &runner,
        "async function main(TESTS)",
        "runner accepts the concatenated case registry",
    );
    require_text(
        &runner,
        "SKIP webtest-video: live video evidence is UAT-only; run over CDP ",
        "runner skips live browser capture",
    );
    require_text(
        &runner,
        "(Chrome/Firefox + Python, no Playwright/Puppeteer/Selenium).",
        "runner points to the allowed CDP workflow",
    );
    require_text(
        &runner,
        "for (const tc of TESTS)",
        "runner enumerates all registered cases",
    );
    require_text(
        &runner,
        "cases skipped; no .webm recorded and ${GALLERY_PATH} was not rewritten.",
        "runner reports that no evidence file is rewritten",
    );
    require_text(&runner, "return 0;", "runner succeeds without browser");
    require_text(&runner, "module.exports = main;", "runner exports main");
    forbid_text(
        &runner,
        "writeFileSync(GALLERY_PATH",
        "runner must not rewrite the evidence gallery",
    );
    for forbidden in [
        "require(\"playwright\")",
        "require('playwright')",
        "require(\"puppeteer\")",
        "require('puppeteer')",
        "chromium.launch",
        "puppeteer.launch",
        "selenium-webdriver",
    ] {
        forbid_text(&runner, forbidden, "runner must not launch forbidden browsers");
    }

    let common = read(COMMON);
    for export in [
        "VIDEOS_DIR,",
        "GALLERY_PATH,",
        "startServer,",
        "overlayScript,",
        "activateStep,",
        "completeStep,",
        "showResult,",
        "W,",
        "loadHarness,",
    ] {
        require_text(&common, export, "webtest-video common export");
    }
    require_text(
        &common,
        "const GALLERY_PATH = path.join(VIDEOS_DIR, \"gallery.html\");",
        "gallery path is the evidence gallery",
    );
}

#[test]
fn video_case_registries_expose_fifteen_unique_cases_in_order() {
    let core = read(CORE);
    let ui = read(UI);
    for module in [CORE, UI] {
        let source = read(module);
        require_text(
            &source,
            "} = require(\"./00_common\");",
            "case module destructures helpers from common",
        );
        require_text(&source, "module.exports = [", "case module exports array");
    }

    let rx = match Regex::new(r#"id: "(TC\d\d)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad case id regex: {error}");
            return;
        }
    };
    let core_ids: Vec<String> = rx
        .captures_iter(&core)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let ui_ids: Vec<String> = rx
        .captures_iter(&ui)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    assert_eq!(core_ids.len(), 7, "core registry TC01-TC07");
    assert_eq!(ui_ids.len(), 8, "UI registry TC08-TC15");
    let combined: Vec<String> = core_ids.into_iter().chain(ui_ids).collect();
    let expected: Vec<String> = (1..=15).map(|n| format!("TC{n:02}")).collect();
    assert_eq!(combined, expected, "video case ids must be ordered TC01-TC15");

    let titles = [
        "Desktop Globals Load",
        "Window Manager Open & Close",
        "Preview Mode Event",
        "Deep-Link Blocking",
        "XSS Sanitization",
        "iframe Sandbox",
        "Citation URL Validation",
        "Backup Key Prefix Guard",
        "Drive Context Framing",
        "No Admin Self-Assignment",
        "Privacy Defaults",
        "Accessibility",
        "Settings Preview Toggle",
        "Auto-Update Module",
        "Apps Registry",
    ];
    let joined = format!("{core}\n{ui}");
    for title in titles {
        require_text(&joined, &format!("title: \"{title}\""), "registered video case title");
    }

    // The XSS/sandbox/citation checks remain source contracts over shipped modules.
    require_match(&joined, r#"fetch\("/suite/drive/modules/08_modals\.js"#, "TC05 loads modals sanitizer");
    require_text(&joined, "/suite/chat/modules/60_computer_use.js", "TC06 loads computer-use module");
    require_text(&joined, "/suite/chat/modules/30_citations.js", "TC07 loads citations module");
    assert_eq!(combined.first().map(String::as_str), Some("TC01"));
    assert_eq!(combined.last().map(String::as_str), Some("TC15"));
}
