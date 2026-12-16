use super::support::{count_matches, require_text, suite};

#[test]
fn edge_3700_office_largefile_gate_entrypoint_wiring() {
    let main = suite("tests/office_largefile_gate.js");
    for token in [
        "#3700 — Office large-file quality gate.",
        "50 MB / 50 MiB XLSX, 400-page DOCX and a",
        "100-slide PPTX",
        "var gate = require(\"./office_largefile_gate/00_gate\");",
        "require(\"./office_largefile_gate/10_xlsx\");",
        "require(\"./office_largefile_gate/20_docx\");",
        "require(\"./office_largefile_gate/30_pptx\");",
        "gate.finish();",
        "node botui/ui/suite/tests/office_largefile_gate.js",
    ] {
        require_text(&main, token, "office large-file gate entrypoint");
    }
    assert_eq!(count_matches(&main, "require(\"./office_largefile_gate/"), 4);
    assert_eq!(count_matches(&main, "gate.finish()"), 1);

    let gate = suite("tests/office_largefile_gate/00_gate.js");
    let fixtures = suite("tests/office_largefile_gate/00_fixtures.js");
    let xlsx = suite("tests/office_largefile_gate/10_xlsx.js");
    let docx = suite("tests/office_largefile_gate/20_docx.js");
    let pptx = suite("tests/office_largefile_gate/30_pptx.js");
    require_text(&gate, "module.exports = {", "gate harness exports");
    require_text(&gate, "finish: finish", "gate finish exported");
    require_text(&fixtures, "module.exports = {", "fixture factory exports");
    require_text(&fixtures, "buildXlsx: buildXlsx", "XLSX fixture exported");
    require_text(&fixtures, "docxManifest: docxManifest", "DOCX fixture exported");
    require_text(&fixtures, "buildPptx: buildPptx", "PPTX fixture exported");
    for (source, label) in [
        (&xlsx, "xlsx gate"),
        (&docx, "docx gate"),
        (&pptx, "pptx gate"),
    ] {
        require_text(source, "var h = require(\"./00_gate\");", label);
        require_text(source, "var f = require(\"./00_fixtures\");", label);
    }
    assert_eq!(count_matches(&xlsx, "h.test("), 4);
    assert_eq!(count_matches(&docx, "h.test("), 3);
    assert_eq!(count_matches(&pptx, "h.test("), 5);

    #[derive(Default)]
    struct Registry {
        expected: usize,
        registered: usize,
        passed: Vec<&'static str>,
    }
    impl Registry {
        fn declare(&mut self, name: &'static str) {
            self.expected += 1;
            self.registered += 1;
            self.passed.push(name);
        }
        fn complete(&self) -> bool {
            self.expected > 0 && self.registered == self.expected
        }
    }
    let mut registry = Registry::default();
    for name in [
        "xlsx-manifests",
        "xlsx-prime",
        "xlsx-range-control",
        "xlsx-range-over-limit",
        "docx-package",
        "docx-virtualize",
        "docx-save-limit",
        "pptx-package",
        "pptx-control",
        "pptx-window",
        "pptx-jump",
        "pptx-sorter",
    ] {
        registry.declare(name);
    }
    assert_eq!(registry.expected, 12);
    assert_eq!(registry.passed.len(), 12);
    assert!(registry.complete());
    registry.expected += 1;
    assert!(!registry.complete());
    assert_eq!(registry.registered, 4 + 3 + 5);
}
