use super::support::{read, require_text, suite};
use std::fs;
use std::path::PathBuf;

const HARNESS: &str = "tests/webtest-ui-aria/00_harness.js";

pub const OBSERVED_KEYS: &[&str] = &[
    "filesScanned",
    "htmlFiles",
    "jsFiles",
    "vendorFiles",
    "topSegments",
    "ariaLiveMentions",
    "ariaLiveFiles",
    "ariaLiveDeclarations",
    "livePolite",
    "liveAssertive",
    "liveOff",
    "roleStatus",
    "roleAlert",
    "roleLog",
    "roleStatusAlertFiles",
    "dataI18nAttrs",
    "htmlWithI18n",
    "gbTCalls",
    "jsWithGbt",
    "dynamicWrites",
    "writesInRegionFiles",
    "writesOutsideRegionFiles",
    "filesWithWritesNoRegion",
];

#[test]
fn aria_harness_declares_roots_locales_and_source_extensions() {
    let src = suite(HARNESS);
    for line in [
        r#"var SUITE_ROOT = path.resolve(__dirname, "..", "..");"#,
        r#"var REPO_ROOT = path.resolve(SUITE_ROOT, "..", "..", "..");"#,
        r#"var LOCALES = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];"#,
        r#"var SOURCE_EXT = { ".html": true, ".js": true };"#,
        r#"var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };"#,
    ] {
        require_text(&src, line, "aria harness root/extension contract");
    }
    assert!(
        read("botlib/locales/en/sheet-a11y.ftl").contains('='),
        "locale fixture readable through repo root"
    );
    assert!(!suite("js/gb-toasts.js").is_empty(), "suite root resolves js sources");
}

#[test]
fn aria_harness_runner_assertion_and_gap_contracts() {
    let src = suite(HARNESS);
    for helper in [
        "function test(name, fn)",
        "function assert(condition, msg)",
        "function readSource(relPath)",
        "function readRepo(relPath)",
        "function walk(absDir, relDir, out)",
        "function readTree()",
        "function setMetrics(observed)",
        "function gap(id, statement, reason)",
        "function observedLines()",
        "function report()",
        "function finish()",
    ] {
        require_text(&src, helper, "aria harness helper declared");
    }
    for line in [
        "PASS++;",
        "RESULTS.push({ status: \"PASS\", name: name });",
        "FAIL++;",
        "RESULTS.push({ status: \"FAIL\", name: name, error: e.message });",
        "if (!condition) throw new Error(msg || \"Assertion failed\");",
        "GAPS.push({ id: id, statement: statement, reason: reason });",
        "test(\"[STATIC] documented gap \" + id, function () {",
        "var seen = GAPS.filter(function (g) { return g.id === id; });",
        "assert(seen.length === 1, \"duplicate gap id \" + id);",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "if (!metrics) throw new Error(\"scanner did not publish metrics\");",
    ] {
        require_text(&src, line, "aria harness runner contract");
    }
}

#[test]
fn aria_harness_tree_walk_excludes_tests_and_flags_vendor() {
    let src = suite(HARNESS);
    for line in [
        "entries.sort(function (a, b) { return a.name < b.name ? -1 : a.name > b.name ? 1 : 0; });",
        "if (entry.isDirectory()) {",
        "if (parts.indexOf(\"tests\") !== -1) return;",
        "if (!entry.isFile() || !SOURCE_EXT[path.extname(entry.name)]) return;",
        "vendor: parts.indexOf(\"vendor\") !== -1,",
        "walk(SUITE_ROOT, \"\", out);",
    ] {
        require_text(&src, line, "aria harness tree walk contract");
    }
    let suite_root = super::support::repo_root().join("botui/ui/suite");
    fn walk_mirror(dir: &PathBuf, rel: &str, out: &mut Vec<String>) {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child_rel = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let path = entry.path();
            if path.is_dir() {
                if name != "tests" {
                    walk_mirror(&path, &child_rel, out);
                }
            } else if name.ends_with(".html") || name.ends_with(".js") {
                out.push(child_rel);
            }
        }
    }
    let mut files = Vec::new();
    walk_mirror(&suite_root, "", &mut files);
    assert!(!files.is_empty(), "suite walk finds html/js sources");
    assert!(
        files
            .iter()
            .all(|rel| !rel.split('/').any(|part| part == "tests")),
        "tests subtree excluded from scan set"
    );
    assert!(
        files
            .iter()
            .any(|rel| rel.split('/').any(|part| part == "vendor")),
        "vendor files are retained and flagged"
    );
    assert!(files.iter().any(|rel| rel == "desktop.html"), "desktop entry scanned");
}

#[test]
fn aria_harness_reports_observed_keys_in_fixed_order() {
    let src = suite(HARNESS);
    for key in OBSERVED_KEYS {
        require_text(&src, &format!("\"{key}\""), "observed metric key listed");
    }
    let block = [
        "\"filesScanned\", \"htmlFiles\", \"jsFiles\", \"vendorFiles\", \"topSegments\",",
        "\"ariaLiveMentions\", \"ariaLiveFiles\", \"ariaLiveDeclarations\",",
        "\"livePolite\", \"liveAssertive\", \"liveOff\",",
        "\"roleStatus\", \"roleAlert\", \"roleLog\", \"roleStatusAlertFiles\",",
        "\"dataI18nAttrs\", \"htmlWithI18n\", \"gbTCalls\", \"jsWithGbt\",",
        "\"dynamicWrites\", \"writesInRegionFiles\", \"writesOutsideRegionFiles\",",
        "\"filesWithWritesNoRegion\",",
    ];
    for line in block {
        require_text(&src, line, "expected observed metric line");
    }
    require_text(
        &src,
        "return \"[OBSERVE] \" + key + \" = \" + metrics[key];",
        "observed line formatter",
    );
    assert_eq!(OBSERVED_KEYS.len(), 23, "23 observed metrics");
}

#[test]
fn aria_harness_exports_declared_helpers() {
    let src = suite(HARNESS);
    for line in [
        "module.exports = {",
        "SUITE_ROOT: SUITE_ROOT,",
        "REPO_ROOT: REPO_ROOT,",
        "LOCALES: LOCALES,",
        "test: test,",
        "assert: assert,",
        "readSource: readSource,",
        "readRepo: readRepo,",
        "readTree: readTree,",
        "gap: gap,",
        "setMetrics: setMetrics,",
        "finish: finish,",
        "gbLog.debug(\"SUITE UI A11Y STATIC AUDIT — ISSUE #2331\");",
        "gbLog.debug(\"BASELINE-OBSERVE locks are characterizations of this tree, not a ratchet.\");",
    ] {
        require_text(&src, line, "aria harness export/report contract");
    }
}
