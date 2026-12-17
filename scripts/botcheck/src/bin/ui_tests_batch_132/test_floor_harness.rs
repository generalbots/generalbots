use super::support::{
    count_matches, count_regex, crate_names, find_line, parse_exemptions, read, require_match,
    require_text, walk_rs,
};

const HARNESS: &str = "botui/ui/suite/tests/webtest-test-floor/00_harness.js";

#[test]
fn test_floor_harness_declares_roots_skip_dirs_and_regexes() {
    let src = read(HARNESS);
    require_text(
        &src,
        r#"var ROOT = path.resolve(__dirname, "..", "..", "..", "..", "..");"#,
        "harness root resolves repository root",
    );
    for dir in [
        r#"var SERVER_DIR = path.join(ROOT, "botserver");"#,
        r#"var CRATES_DIR = path.join(SERVER_DIR, "crates");"#,
        r#"var BOTTEST_DIR = path.join(ROOT, "bottest");"#,
        r#"var INTEGRATION_DIR = path.join(BOTTEST_DIR, "tests", "integration");"#,
        r#"var SKIP_DIRS = { target: true, work: true, node_modules: true };"#,
    ] {
        require_text(&src, dir, "harness directory constants");
    }
    require_text(
        &src,
        r#"var TEST_ATTR_RE = /#\s*\[\s*(?:tokio\s*::\s*)?test\b/g;"#,
        "test attribute regex",
    );
    require_text(
        &src,
        r#"var TOKIO_ATTR_RE = /#\s*\[\s*tokio\s*::\s*test\b/g;"#,
        "tokio test regex",
    );
    require_text(
        &src,
        r#"var IGNORE_ATTR_RE = /#\s*\[\s*ignore\b/g;"#,
        "ignore regex",
    );
}

#[test]
fn test_floor_harness_runner_helpers_and_report_contracts() {
    let src = read(HARNESS);
    for helper in [
        "function log(message)",
        "function test(name, fn)",
        "function defer(label, detail)",
        "function bug(id, detail, evidence)",
        "function assert(condition, msg)",
        "function equal(actual, expected, label)",
        "function read(relPath)",
        "function exists(relPath)",
        "function findLine(relPath, needle)",
        "function countMatches(text, re)",
        "function walkRs(dir, out)",
        "function scanDir(absDir)",
        "function listCrates()",
        "function scanIntegration()",
        "function readExemptions()",
        "function measureAll()",
        "function all()",
        "function report()",
        "function finish()",
    ] {
        require_text(&src, helper, "harness helper declared");
    }
    require_text(
        &src,
        "RESULTS.push({ name: name, status: \"PASS\" });",
        "passing result recorded",
    );
    require_text(
        &src,
        "RESULTS.push({ name: name, status: \"FAIL\", error: e && e.message ? e.message : String(e) });",
        "failing result recorded",
    );
    require_text(
        &src,
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "failure exit status",
    );
    require_text(&src, "ROOT, SERVER_DIR, CRATES_DIR, BOTTEST_DIR, INTEGRATION_DIR,", "path exports");
    require_text(&src, "countMatches, scanDir, all, finish,", "helper exports");
}

#[test]
fn test_floor_harness_scanners_skip_heavy_dirs_and_list_root_crates() {
    let src = read(HARNESS);
    require_text(
        &src,
        "if (!SKIP_DIRS[entry.name]) walkRs(abs, out);",
        "recursive walk skips target/work/node_modules",
    );
    require_text(
        &src,
        "if (entry.isDirectory()) {",
        "directory traversal",
    );
    require_text(
        &src,
        "} else if (entry.isFile() && /\\.rs$/.test(entry.name)) {",
        "only rust sources scanned",
    );
    require_text(
        &src,
        "return e.isDirectory() && fs.existsSync(path.join(CRATES_DIR, e.name, \"Cargo.toml\"));",
        "crate discovery requires Cargo.toml",
    );
    require_text(
        &src,
        "names.push(\"botserver\", \"bottest\");",
        "root crates appended to scan set",
    );
    require_text(&src, ".filter(function (e) {", "crate filtering present");
    require_text(
        &src,
        "if (n > 0) c.filesWithTests++;",
        "files with tests counted",
    );
    for field in ["rsFiles", "tests", "tokioTests", "ignored", "filesWithTests"] {
        require_text(&src, field, "scan counter present");
    }
    let crates = crate_names();
    assert!(crates.iter().any(|name| name == "botserver"), "botserver in crate scan");
    assert!(crates.iter().any(|name| name == "bottest"), "bottest in crate scan");
    assert!(crates.len() > 2, "workspace crates discovered: {}", crates.len());
    let files = walk_rs("bottest/tests/integration");
    assert!(!files.is_empty(), "integration sources walked");
    for rel in &files {
        assert!(rel.ends_with(".rs"), "only .rs walked: {rel}");
        assert!(!rel.contains("/target/"), "target skipped: {rel}");
        assert!(!rel.contains("/work/"), "work skipped: {rel}");
        assert!(!rel.contains("/node_modules/"), "node_modules skipped: {rel}");
    }
}

#[test]
fn test_floor_harness_helpers_match_line_and_regex_counting() {
    let ci_line = find_line(".github/workflows/ci.yml", "cargo test -p botserver --bin botserver");
    assert!(ci_line > 0, "ci.yml --bin command found");
    let agents_line = find_line("AGENTS.md", "cargo test -p botserver --bin botserver");
    assert!(agents_line > 0, "AGENTS.md --bin documentation found");
    assert_eq!(find_line("AGENTS.md", "this marker cannot exist 132"), 0);
    assert_eq!(
        count_matches("#[test]\n#[test]\n", "#[test]"),
        2,
        "literal count matches JS indexOf counting"
    );
    assert_eq!(
        count_regex(
            "#[test]\n#[tokio::test]\n# [ test ]\n#[ignore]\n",
            r"#\s*\[\s*(?:tokio\s*::\s*)?test\b",
            "attr regex"
        ),
        3,
        "all test attribute spellings counted"
    );
    let src = read(HARNESS);
    require_match(
        &src,
        r"RESULTS\.forEach\(function \(r\)",
        "report iterates captured results",
    );
}

#[test]
fn test_floor_harness_integration_and_exemption_helpers_match_current_tree() {
    let src = read(HARNESS);
    require_text(
        &src,
        "return rel.filter(function (r) {",
        "integration mention filter",
    );
    require_text(
        &src,
        "return text.toLowerCase().indexOf(term.toLowerCase()) >= 0 &&",
        "case-insensitive mention",
    );
    require_text(
        &src,
        "countMatches(text, TEST_ATTR_RE) > 0;",
        "integration mention requires a test attribute",
    );
    require_text(
        &src,
        "return path.basename(r).toLowerCase().indexOf(term.toLowerCase()) >= 0;",
        "named integration file helper",
    );
    require_text(
        &src,
        "var m = line.match(/^\\s*crate\\s*=\\s*\"([^\"]+)\"/);",
        "exemption parser regex",
    );
    require_text(&src, "return crates.sort();", "exemptions sorted");
    let exemptions = parse_exemptions();
    assert_eq!(exemptions.len(), 8, "current exemption entries: {exemptions:?}");
    for known in [
        "botpublic",
        "botnvidia",
        "botchannels-core",
        "botcoresession",
        "bothandoff",
        "bothr",
        "botitsm",
        "botmultimodal",
    ] {
        assert!(
            exemptions.iter().any(|name| name == known),
            "exemption present for {known}"
        );
    }
    let mut sorted = exemptions.clone();
    sorted.sort();
    assert_eq!(exemptions, sorted, "exemptions are sorted");
}
