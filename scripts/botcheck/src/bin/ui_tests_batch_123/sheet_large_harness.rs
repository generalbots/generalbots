use super::support::{exists, read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-large/00_harness.js";

#[test]
fn sheet_large_harness_pins_repo_roots_helpers_and_exit_code() {
    let harness = read(HARNESS);
    for token in [
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var REPO_DIR = path.resolve(__dirname, \"..\", \"..\", \"..\", \"..\", \"..\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var SHEET_DIR = path.join(SUITE_DIR, \"sheet\");",
        "var RUST_ROOTS = [",
        "\"botserver/crates/botsheet\",",
        "\"botserver/crates/botsheet-core\",",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function equal(actual, expected, label) {",
        "function finding(name, detail) {",
        "function exists(relPath) {",
        "function readRepo(relPath) {",
        "function src(relPath) {",
        "function walk(relRoot, suffix) {",
        "var skipped = { tests: true, target: true, node_modules: true, vendor: true, \".git\": true };",
        "function sheetJsFiles() {",
        "return walk(\"botui/ui/suite/sheet\", \".js\");",
        "function rustFiles() {",
        "out = out.concat(walk(root, \".rs\"));",
        "function countMatches(text, regex) {",
        "function filesMatching(files, regex) {",
        "function containsAll(rel, needles, label) {",
        "function containsNone(rel, needles, label) {",
        "function loadModules(relPaths, sandbox) {",
        "function report() {",
        "log(\"SHEET LARGE .XLSX LOAD PATH OFFLINE STATIC AUDIT (#2528)\");",
        "log(\"This is a static/vm audit: no RSS, timing, byte-size or browser claim is made.\");",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "function finish() {",
        "fs, path, vm, REPO_DIR, SUITE_DIR, SHEET_DIR, RUST_ROOTS,",
        "log, test, assert, equal, finding, exists, readRepo, src, walk,",
        "sheetJsFiles, rustFiles, countMatches, filesMatching,",
        "containsAll, containsNone, loadModules, finish,",
    ] {
        require_text(&harness, token, "sheet-large harness contract");
    }
    require_match(
        &harness,
        r#"var context = vm\.createContext\(sandbox\);\s+relPaths\.forEach\(function \(relPath\) \{\s+vm\.runInContext\(readRepo\(relPath\), context, \{ filename: relPath \}\);\s+\}\);\s+return context;"#,
        "sheet-large harness executes modules in a vm context",
    );
    assert!(
        exists("botui/ui/suite/sheet"),
        "sheet suite directory missing"
    );
    assert!(
        exists("botserver/crates/botsheet"),
        "botsheet crate missing"
    );
    assert!(
        exists("botserver/crates/botsheet-core"),
        "botsheet-core crate missing"
    );
}

#[test]
fn sheet_large_harness_walk_skips_test_and_build_directories() {
    let harness = read(HARNESS);
    require_text(
        &harness,
        "if (entry.isDirectory()) {",
        "walk handles directories",
    );
    require_text(
        &harness,
        "if (!skipped[entry.name]) visit(path.join(dir, entry.name), rel);",
        "walk skips configured directories",
    );
    require_text(
        &harness,
        "out.push(relRoot + \"/\" + rel);",
        "walk returns repo-relative paths",
    );
    require_text(&harness, "FILE_CACHE[cacheKey] = out.sort();", "walk results sorted and cached");
    for dir in ["tests", "target", "node_modules", "vendor"] {
        require_text(
            &harness,
            &format!("{dir}: true"),
            &format!("walk skips {dir}"),
        );
    }
    require_text(&harness, "\".git\": true", "walk skips .git");
}
