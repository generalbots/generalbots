use super::support::{exists, require_text, suite};

#[test]
fn model_runner_wires_harness_and_model_suites() {
    let runner_path = "botui/ui/suite/tests/webtest-docs-model.js";
    let harness_path = "botui/ui/suite/tests/webtest-docs-model/00_harness.js";
    let model_path = "botui/ui/suite/tests/webtest-docs-model/10_model.js";
    let invariants_path = "botui/ui/suite/tests/webtest-docs-model/11_invariants.js";
    assert!(exists(runner_path), "docs model runner exists");
    assert!(exists(harness_path), "docs model harness exists");
    assert!(exists(model_path), "docs model suite exists");
    assert!(exists(invariants_path), "docs model invariants suite exists");

    let runner = suite("tests/webtest-docs-model.js");
    require_text(
        &runner,
        "var harness = require(\"./webtest-docs-model/00_harness\");",
        "runner loads model harness",
    );
    require_text(
        &runner,
        "require(\"./webtest-docs-model/10_model\");",
        "runner loads model tests",
    );
    require_text(
        &runner,
        "require(\"./webtest-docs-model/11_invariants\");",
        "runner loads invariant tests",
    );
    require_text(&runner, "harness.finish();", "runner reports results");

    // The runner itself contains no assertions; the model and invariant suites
    // are outside lines 721-728 of pending.txt and are ported separately.
    let harness = suite("tests/webtest-docs-model/00_harness.js");
    require_text(&harness, "function finish() {", "model harness finish helper");
    require_text(&harness, "function loadModel(options) {", "model loader fixture");
    require_text(&harness, "MODEL_MODULES", "model module list exported");
    require_text(&harness, "module.exports = {", "model harness exports helpers");
}
