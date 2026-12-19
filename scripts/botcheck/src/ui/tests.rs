use super::run;
use std::fs;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|error| panic!("{rel}: {error}"))
}

#[test]
fn test_runs_unchanged_static_mail_case() {
    let source = include_str!("../../../../botui/ui/suite/tests/issue_3680_mail_narrow_offline.js");
    assert!(run(root(), source)
        .expect("static mail case")
        .contains("3 passed, 0 failed"));
}

#[test]
fn test_runs_static_chat_contracts() {
    for (source, summary) in [
        (
            include_str!("chat-composer-contract.js"),
            "2 passed, 0 failed",
        ),
        (
            include_str!("chat-render-contract.js"),
            "1 passed, 0 failed",
        ),
    ] {
        assert!(run(root(), source)
            .expect("static chat contract")
            .contains(summary));
    }
}

#[test]
fn test_shared_ui_requires_finish_and_assertions() {
    for (body, reason) in [
        (
            "h.test('checked', () => h.assert(true));",
            "did not complete h.finish()",
        ),
        (
            "h.test('empty', () => {}); h.assert(true); h.finish();",
            "ran no assertions",
        ),
        (
            "h.test('bad', () => h.assert(false, 'contract mismatch')); h.finish();",
            "contract mismatch",
        ),
    ] {
        let source = format!("const h = require('./shared_ui_harness'); {body}");
        assert!(run(root(), &source)
            .expect_err("case must fail")
            .contains(reason));
    }
}

#[test]
fn test_shared_ui_requires_asynchronous_completion() {
    let source = "const h = require('./shared_ui_harness');
        h.test('async', async () => { await 1; h.assert(true); });
        h.finish();";
    assert!(run(root(), source)
        .expect("async case")
        .contains("1 passed, 0 failed"));
    let rejected = format!("{source}\nPromise.reject(new Error('orphaned')); ");
    assert!(run(root(), &rejected)
        .expect_err("unhandled job must fail")
        .contains("unhandled promise rejection"));
    let pending = "const h = require('./shared_ui_harness');
        h.test('stuck', () => new Promise(() => {}));
        h.finish();";
    assert!(run(root(), pending)
        .expect_err("pending test must fail")
        .contains("did not complete h.finish()"));
}

#[test]
fn test_shared_ui_cannot_read_outside_suite_or_launch_processes() {
    assert!(run(root(), "require('child_process');")
        .expect_err("module must be unavailable")
        .contains("unsupported shared UI case module"));
    let traversal = "const path = require('path');
        require('fs').readFileSync(path.resolve(__dirname, '../../../../Cargo.toml'), 'utf8');";
    assert!(run(root(), traversal)
        .expect_err("fixture must stay in suite")
        .contains("fixture must be below"));
}

#[cfg(unix)]
#[test]
fn test_suite_fixture_rejects_symlinked_files_and_directories() {
    use super::Fixtures;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("current time");
    let path = std::env::temp_dir().join(format!(
        "botcheck-fixture-{}-{}",
        std::process::id(),
        now.as_nanos()
    ));
    fs::create_dir(&path).expect("temporary fixture root");
    let root = Directory(path);
    let suite = root.0.join("botui/ui/suite");
    let outside = root.0.join("outside");
    fs::create_dir_all(&suite).expect("suite fixture root");
    fs::create_dir(&outside).expect("directory outside suite");
    fs::write(outside.join("data.txt"), "outside suite").expect("file outside suite");
    symlink(outside.join("data.txt"), suite.join("file.txt")).expect("fixture file symlink");
    symlink(&outside, suite.join("folder")).expect("fixture directory symlink");
    let fixtures = Fixtures::new(&root.0).expect("fixture reader");
    for path in [
        "/botcheck-suite/file.txt",
        "/botcheck-suite/folder/data.txt",
    ] {
        assert!(fixtures
            .read(path)
            .expect_err("symlink must be rejected")
            .contains("invalid suite fixture"));
    }
}

#[test]
fn slides_shell_tabs_and_labels_expose_accessible_roles() {
    let html = read("botui/ui/suite/slides/slides.html");
    assert!(html.contains(r#"<aside class="slides-sidebar" id="slides-sidebar" aria-label="Slides""#));
    assert!(html.contains(r#"role="tablist""#));
    assert!(html.contains(r#"id="slidesTabThumbs" role="tab" aria-selected="true" aria-controls="sidebar-thumbs""#));
    assert!(html.contains(r#"id="slidesTabFiles" role="tab" aria-selected="false" aria-controls="slides-sidebar-files""#));
    assert!(html.contains(r#"id="sidebar-thumbs" role="tabpanel""#));
    assert!(html.contains(r#"id="slides-sidebar-files" role="tabpanel""#));
    let adapter = read("botui/ui/suite/slides/modules/08_toolbar_overflow.js");
    assert!(adapter.contains("aria-selected"));
    let save_state = adapter
        .find(r#"if (lastSaveResult === "failed") return "failed";"#)
        .expect("failed save state");
    let local_state = adapter
        .find(r#"if (isLocalDeck()) return "local";"#)
        .expect("local deck state");
    assert!(save_state < local_state, "a failed save must outrank local-only state");
}

#[test]
fn slides_compact_rules_follow_the_app_container_not_only_viewport() {
    let mobile = read("botui/ui/suite/slides/slides-mobile.css");
    assert!(mobile.contains("@container gb-office (max-width: 760px)"));
    assert!(mobile.contains(".slides-main.sidebar-open > .slides-sidebar { transform: translateY(0); }"));
    assert!(mobile.contains("height: min(62vh, 420px)"));
    let sidebar = read("botui/ui/suite/slides/slides-sidebar.css");
    assert!(sidebar.contains("@container gb-office (max-width: 760px)"));
    assert!(sidebar.contains("resize: none"));
    assert!(sidebar.contains(r#".sidebar-tab[aria-selected="true"]"#));
    let masters = read("botui/ui/suite/slides/slides-masters.css");
    assert!(!masters.contains("outline: 2px solid var(--id-accent)"));
    assert!(masters.contains(".sm-btn:focus-visible"));
    assert!(masters.contains("box-shadow: var(--id-focus)"));
}

#[test]
fn slides_master_panels_keep_selection_and_listen_to_pickers() {
    let panels_a = read("botui/ui/suite/slides/modules/63_masters_panels_a.js");
    assert!(panels_a.contains("M.selectedThemeId"));
    assert!(panels_a.contains("M.selectedInspectSlide"));
    assert!(panels_a.contains("picker.controlNode.addEventListener(\"change\""));
    assert!(panels_a.contains("var(--id-ink)"));
    assert!(!panels_a.contains("\"#0f172a\""));
    let panels_b = read("botui/ui/suite/slides/modules/64_masters_panels_b.js");
    assert!(panels_b.contains("M.selectedLayoutId"));
    assert!(panels_b.contains("picker.controlNode.addEventListener(\"change\""));
    assert!(panels_b.contains("api.rebuild();"));
    let prompt = read("botui/ui/suite/slides/modules/86_deck_prompt.js");
    assert!(prompt.contains("generateButton.disabled"));
    assert!(prompt.contains("event.isComposing"));
    assert!(prompt.contains("Math.min(40"));
    assert!(prompt.contains("The refinement could not be applied."));
}
