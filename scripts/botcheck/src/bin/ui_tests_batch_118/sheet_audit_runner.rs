use super::support::{read, require_match, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-audit.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-audit/00_harness.js";

#[test]
fn audit_runner_loads_every_module_and_finalizes_report() {
    let runner = read(RUNNER);
    let harness = read(HARNESS);
    require_text(
        &runner,
        "require(\"./webtest-sheet-audit/00_harness\")",
        "runner requires the shared harness",
    );
    for module in ["10_graph", "20_eval", "30_reports", "40_ui", "50_static"] {
        require_text(
            &runner,
            &format!("require(\"./webtest-sheet-audit/{module}\")"),
            &format!("runner loads {module}"),
        );
    }
    require_text(&runner, "harness.finish();", "runner finalizes report");
    require_text(
        &harness,
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "harness reports non-zero exit code on failure",
    );
    require_text(
        &runner,
        "var harness = require(\"./webtest-sheet-audit/00_harness\");",
        "harness assigned before modules load",
    );
    require_match(
        &runner,
        r#"require\("./webtest-sheet-audit/50_static"\);\s*harness\.finish\(\);"#,
        "static module runs before finish",
    );
}
