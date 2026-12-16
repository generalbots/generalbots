use super::run;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn test_runs_unchanged_static_mail_case() {
    let source = include_str!("../../../../botui/ui/suite/tests/issue_3680_mail_narrow_offline.js");
    assert!(run(root(), source)
        .expect("static mail case")
        .contains("2 passed, 0 failed"));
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
