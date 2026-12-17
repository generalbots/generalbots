//! Port of `webtest-sheet-controls.js` entry wrapper.

use super::support::{read, require_text};

const ENTRY: &str = "botui/ui/suite/tests/webtest-sheet-controls.js";

#[test]
fn controls_entry_loads_harness_controls_and_finishes() {
    let entry = read(ENTRY);
    require_text(&entry, "require(\"./webtest-sheet-controls/00_harness\")", "controls harness require");
    require_text(&entry, "require(\"./webtest-sheet-controls/10_controls\")", "controls tests require");
    require_text(&entry, "harness.finish();", "controls finish call");
    let order = [
        "00_harness",
        "10_controls",
        "harness.finish",
    ];
    let mut last = 0usize;
    for needle in order {
        match entry.find(needle) {
            Some(at) => {
                assert!(at >= last, "controls entry order broken at {needle}");
                last = at;
            }
            None => assert!(false, "controls entry missing {needle}"),
        }
    }
}
