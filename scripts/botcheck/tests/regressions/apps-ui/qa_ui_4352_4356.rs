//! Offline Rust source guards for the QA verification issues #4352-#4356:
//! Learn compact navigation, Memory references, Video AI job status, Vision
//! assets/history/clear, and Recycle Bin Empty Trash after a failed refresh.
//!
//! These are static repository checks run by the Rust `botcheck` package:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test qa_ui_4352_4356`.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).map_err(|error| {
        std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })?;
    Ok(text)
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = match source.find(start) {
        Some(index) => index,
        None => panic!("missing section start: {start}"),
    };
    let rest = &source[begin..];
    let finish = match rest.find(end) {
        Some(index) => index,
        None => panic!("missing section end: {end}"),
    };
    &rest[..finish]
}

fn assert_assets_exist(html_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let html = read_repo(html_path)?;
    let suite_root = repo_root().join("botui/ui/suite");
    let mut inspected = 0usize;
    for line in html.lines() {
        for attribute in ["src=\"/suite/", "href=\"/suite/"] {
            let mut remainder = line;
            while let Some(found) = remainder.find(attribute) {
                let start = found + attribute.len();
                let after = &remainder[start..];
                let end = match after.find('"') {
                    Some(index) => index,
                    None => panic!("unterminated asset attribute in {html_path}: {line}"),
                };
                let raw = &after[..end];
                let asset = raw.split('?').next().unwrap_or(raw).split('#').next().unwrap_or(raw);
                let asset_path = suite_root.join(asset);
                assert!(
                    asset_path.exists(),
                    "{html_path} references missing suite asset {asset}"
                );
                inspected += 1;
                remainder = &after[end..];
            }
        }
    }
    assert!(inspected > 0, "{html_path} should reference local suite assets");
    Ok(())
}

#[test]
fn learn_compact_navigation_and_unenroll_state() -> Result<(), Box<dyn std::error::Error>> {
    let enroll = read_repo("botui/ui/suite/learn/learn-enroll.js")?;
    let css = read_repo("botui/ui/suite/learn/learn-app.css")?;
    let html = read_repo("botui/ui/suite/learn/learn-app.html")?;

    assert!(
        enroll.contains("var unenrolling = false;"),
        "Learn declares the unenrolling guard used by Unenroll"
    );
    let unenroll = section(&enroll, "async function unenrollCourse", "async function openLesson");
    assert!(
        unenroll.contains("if (!course || !isEnrolled(course) || unenrolling)"),
        "Unenroll checks the busy guard"
    );
    assert!(
        unenroll.contains("finally {") && unenroll.contains("unenrolling = false;"),
        "Unenroll clears its busy guard even when the request throws"
    );

    assert!(
        css.contains("[data-gb-app=\"learn\"] { container: learn-content / inline-size; }"),
        "Learn is a named inline-size container"
    );
    assert!(
        css.contains("@container learn-content (max-width: 700px)"),
        "Learn compact rules follow the app container, not the browser viewport"
    );
    let compact = section(&css, "@container learn-content (max-width: 700px)", "@container learn-content (max-width: 420px)");
    for expected in [
        ".learn-app-tabs { flex-wrap: wrap;",
        ".learn-app-content { padding: 14px 12px; }",
        ".learn-app-grid { grid-template-columns: minmax(0, 1fr); }",
        ".learn-app-card-actions { flex-wrap: wrap; }",
    ] {
        assert!(compact.contains(expected), "Learn compact layout includes {expected}");
    }
    assert!(
        css.contains(".learn-app-outline-title") && css.contains("overflow-wrap: anywhere;"),
        "Course outline and lesson text can wrap inside a 360px window"
    );
    assert!(
        html.contains("data-i18n-aria-label=\"action-close\"") && html.contains("type=\"button\""),
        "Preview close control is a translated keyboard-reachable button"
    );
    assert_assets_exist("botui/ui/suite/learn/learn-app.html")?;
    Ok(())
}

#[test]
fn memory_reference_resolves_current_workspace() -> Result<(), Box<dyn std::error::Error>> {
    let state = read_repo("botui/ui/suite/memory/memory-state.js")?;
    let review = read_repo("botui/ui/suite/memory/memory-review.js")?;

    assert!(
        state.contains("error.status = response.status;"),
        "Memory API errors retain the HTTP status for 404 handling"
    );
    let unlisted = section(&review, "async function memSelectUnlisted", "async function memSaveDraft");
    assert!(
        unlisted.contains("await memApi(\"/api/memory/items/\" + encodeURIComponent(id))"),
        "A Chat reference always resolves through the single-item route"
    );
    assert!(
        !unlisted.contains("MemState.items.some(function (item) { return item.id === id; })"),
        "A Chat reference never trusts a cached row without server confirmation"
    );
    assert!(
        unlisted.contains("e.status === 404") && unlisted.contains("MemState.pendingSelection"),
        "A removed reference is dropped from local state and pending selection"
    );
    let save = section(&review, "async function memSaveDraft", "function memCancelDraft");
    assert!(
        save.contains("const itemId = item.id;") && save.contains("MemState.selectedId === itemId"),
        "Saving one item cannot overwrite the draft of another selected item"
    );
    assert_assets_exist("botui/ui/suite/memory/memory.html")?;
    Ok(())
}

#[test]
fn video_status_recovery_and_output_isolation() -> Result<(), Box<dyn std::error::Error>> {
    let module = read_repo("botui/ui/suite/video/modules/10_image_to_video.js")?;

    assert!(
        module.contains("function clearResult()") && module.contains("download.removeAttribute(\"href\")"),
        "Video AI can clear a previous job's download output"
    );
    let set_job = section(&module, "function setJob(", "function restoreJob");
    assert!(
        set_job.contains("previousId !== job.id") && set_job.contains("clearResult();"),
        "Changing jobs clears the previous output"
    );
    let poll = section(&module, "async function poll(", "async function checkCurrentJob");
    assert!(
        poll.contains("clearResult();") && poll.contains("if (result) result.hidden = false;"),
        "A failed job clears output while completion shows only its own output"
    );
    let submit = section(&module, "form.addEventListener(\"submit\"", "if (refresh) refresh.addEventListener");
    assert!(
        submit.contains("clearResult();") && submit.contains("let accepted = false;"),
        "A new export clears old output and tracks whether the job was accepted"
    );
    assert!(
        submit.contains("if (accepted)") &&
            submit.contains("video-image-to-video-status-error"),
        "A transient status failure after creation keeps the accepted job recoverable"
    );
    assert_assets_exist("botui/ui/suite/video/video.html")?;
    Ok(())
}

#[test]
fn vision_assets_modes_history_and_clear() -> Result<(), Box<dyn std::error::Error>> {
    let html = read_repo("botui/ui/suite/vision/vision.html")?;
    let vision = read_repo("botui/ui/suite/vision/vision.js")?;

    assert!(
        !html.contains("23_compare_scans.js"),
        "vision.html no longer references the removed compare-scans script"
    );
    assert_assets_exist("botui/ui/suite/vision/vision.html")?;

    assert!(
        vision.contains("tabLabel(state.runTab || state.tab) + \" · \" + t(\"vision-results\", \"Results\")"),
        "Completed results restore their own mode heading"
    );
    assert!(
        vision.contains("state.status !== \"checking\""),
        "Switching tabs while pending does not replace the pending analysis pane"
    );
    let clear = section(&vision, "var clear = document.getElementById(\"btnClearResults\");", "loadHistory();");
    assert!(
        clear.contains("resultsTitle.textContent = t(\"vision-results\", \"Results\")") &&
            clear.contains("resultsArea.classList.remove(\"vision-mobile-source\", \"vision-mobile-grid\")") &&
            clear.contains("setStatus(\"idle\");"),
        "Clear resets the busy state, heading and layout classes"
    );
    assert!(
        clear.contains("state.token += 1;") && clear.contains("state.queueToken += 1;"),
        "Clear invalidates late analysis and queue responses"
    );
    Ok(())
}

#[test]
fn recycle_failed_refresh_cancels_pending_empty() -> Result<(), Box<dyn std::error::Error>> {
    let recycle = read_repo("botui/ui/suite/recycle/recycle.js")?;

    let load = section(&recycle, "function load()", "function ensurePreview");
    let pending = match load.find("clearPending();") {
        Some(index) => index,
        None => panic!("recycle load must clear an armed countdown"),
    };
    let invalidate = match load.find("invalidateItems();") {
        Some(index) => index,
        None => panic!("recycle load must invalidate the old list"),
    };
    assert!(
        pending < invalidate,
        "Refresh cancels the countdown before dropping the stale list"
    );
    assert!(
        load.contains("hideStatus();"),
        "Refresh replaces any old countdown status with the loading/failure state"
    );

    let failure = section(&recycle, "function showLoadFailure", "function updatePreviewDom");
    assert!(
        failure.contains("clearPending();") && failure.contains("setEmptyDisabled(true);"),
        "A failed refresh cancels pending work and disables Empty Trash"
    );
    let countdown = section(&recycle, "function beginEmptyCountdown", "function empty()");
    assert!(
        countdown.contains("running || pending || loading || !currentItems.length"),
        "Empty Trash cannot arm a countdown while loading or after invalidation"
    );
    let empty = section(&recycle, "function empty()", "function runEmpty");
    assert!(
        empty.contains("if (running || pending || loading) return;"),
        "Empty Trash ignores calls while a refresh is loading"
    );
    assert_assets_exist("botui/ui/suite/recycle/recycle.html")?;
    Ok(())
}
