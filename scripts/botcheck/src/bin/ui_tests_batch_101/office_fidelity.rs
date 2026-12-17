use super::support::{require_match, require_text, suite, suite_exists};
use regex::Regex;

#[test]
fn office_fidelity_driver_loads_every_referenced_suite_and_finishes() {
    let driver = suite("tests/webtest-office-fidelity.js");
    require_text(&driver, "\"use strict\";", "strict driver");
    require_text(
        &driver,
        "var harness = require(\"./webtest-office-fidelity/00_harness\");",
        "driver loads office fidelity harness",
    );
    require_match(&driver, r"harness\.finish\(\);", "driver reports results");
    require_text(
        &driver,
        "require(\"./webtest-office-fidelity/30_coverage\");\n\nharness.finish();",
        "coverage suite runs before finish",
    );
    let rx = match Regex::new(r#"require\("\./webtest-office-fidelity/([^"]+)"\)"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad require regex: {error}");
            return;
        }
    };
    let mut referenced: Vec<String> = Vec::new();
    for caps in rx.captures_iter(&driver) {
        if let Some(found) = caps.get(1) {
            let name = found.as_str().to_string();
            if !referenced.contains(&name) {
                referenced.push(name);
            }
        }
    }
    assert_eq!(referenced.len(), 88, "driver references 88 suites including harness");
    assert!(referenced.contains(&"00_harness".to_string()));
    assert!(referenced.contains(&"105_calendar_standalone_shared".to_string()));
    for name in &referenced {
        let path = format!("tests/webtest-office-fidelity/{name}.js");
        assert!(suite_exists(&path), "{path} must exist");
    }
    let coverage = suite("tests/webtest-office-fidelity/30_coverage.js");
    assert!(!coverage.trim().is_empty(), "coverage suite is shipped");
}

#[test]
fn office_fidelity_harness_finish_sets_failure_exit_code() {
    let harness = suite("tests/webtest-office-fidelity/00_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    require_text(&harness, "function finish() {", "finish runner defined");
    require_text(&harness, "process.exitCode = FAIL > 0 ? 1 : 0;", "failure exit code");
    require_text(&harness, "OFFICE FIDELITY (#2457)", "report heading");
    require_text(&harness, "module.exports = {", "harness exports");
    for export in [
        "test: test,",
        "staticTest: staticTest,",
        "knownBug: knownBug,",
        "assert: assert,",
        "assertEqual: assertEqual,",
        "readSuite: readSuite,",
        "readRepo: readRepo,",
        "sourceHas: sourceHas,",
        "finish: finish,",
    ] {
        require_text(&harness, export, &format!("harness exports {export}"));
    }
}
