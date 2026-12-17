//! Port of botui/ui/suite/tests/webtest-route-contract.js.

use super::support::{exists, require_text, suite};

#[test]
fn route_contract_entry_loads_harness_modules_and_finishes() {
    let entry = suite("tests/webtest-route-contract.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-route-contract/00_harness\");",
        "entry loads shared harness",
    );
    for name in [
        "10_observe_surface",
        "11_observe_stubs",
        "12_observe_contract",
        "20_criteria",
    ] {
        let line = format!("require(\"./webtest-route-contract/{name}\");");
        require_text(&entry, &line, &format!("entry loads {name}"));
        let rel = format!("botui/ui/suite/tests/webtest-route-contract/{name}.js");
        assert!(exists(&rel), "module file must exist: {rel}");
    }
    require_text(&entry, "harness.finish();", "entry finishes harness report");
}
