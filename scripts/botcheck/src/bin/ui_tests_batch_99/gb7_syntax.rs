//! Port of `botui/ui/suite/tests/webtest-gb7/30_syntax.js`.
//!
//! Gap: without a JavaScript parser (and with Node/Python spawning forbidden)
//! this port cannot execute `new Function(src)`. It keeps the same file set
//! and checks that each logical feature file resolves (including `_a/_b/_c`
//! splits), is non-empty UTF-8 without NUL bytes or merge-conflict markers.

use super::gb7_harness::all_js_files;
use super::support::{harness_read, read, require_text};

#[test]
fn gb7_syntax_source_contract_lists_all_feature_scripts() {
    let source = read("botui/ui/suite/tests/webtest-gb7/30_syntax.js");
    for needle in [
        "const {",
        "allJsFiles,",
        "allJsFiles.forEach(function (f) {",
        "test(\"SYNTAX: \" + f, function () {",
        "var src = readFile(f);",
        "try { new Function(src); } catch (e) {",
    ] {
        require_text(&source, needle, "syntax harness contract");
    }
    assert_eq!(all_js_files().len(), 21, "allJsFiles count");
}

#[test]
fn gb7_syntax_feature_scripts_are_readable_and_clean() {
    for path in all_js_files() {
        let src = harness_read(path);
        assert!(!src.trim().is_empty(), "SYNTAX {path}: empty script");
        assert!(!src.contains('\0'), "SYNTAX {path}: NUL byte in script");
        assert!(
            !src.contains("<<<<<<<") && !src.contains(">>>>>>>"),
            "SYNTAX {path}: merge conflict marker in script"
        );
    }
}
