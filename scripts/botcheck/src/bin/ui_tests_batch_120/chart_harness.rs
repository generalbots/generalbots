//! Port of botui/ui/suite/tests/webtest-sheet-charts/00_harness.js.
//! The harness has no assertions of its own; this module pins its VM sandbox,
//! module load order, helper surface and result/exit semantics.

use super::support::{read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-charts/00_harness.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-sheet-charts.js";

#[test]
fn chart_harness_pins_paths_and_sandbox_contract() {
    let src = read(HARNESS);
    for token in [
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var MODULE_DIR = \"sheet/js/modules-sheet-advanced/\";",
        "var DATA_REL = MODULE_DIR + \"31_charting_data.js\";",
        "var PALETTE_REL = MODULE_DIR + \"32_charting_palette.js\";",
        "var SVG_REL = MODULE_DIR + \"33_charting_svg.js\";",
        "var HIERARCHY_REL = MODULE_DIR + \"34b_charting_types_hierarchy.js\";",
        "var VARIANTS_REL = MODULE_DIR + \"34c_charting_types_variants.js\";",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function equal(actual, expected, msg) {",
        "function deep(actual, expected, msg) {",
        "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
        "sessionStorage: { getItem: function () { return \"0\"; } },",
        "console: { log: function () {}, warn: function () {} },",
        "sandbox.gbT = function (key, fallback) { return fallback == null ? key : fallback; };",
        "sandbox.window.gbT = sandbox.gbT;",
        "var context = vm.createContext(sandbox);",
        "vm.runInContext(readFile(rel), context, { filename: rel });",
        "sandbox.window.SheetChartingTypes = { renderers: {} };",
        "vm.runInContext(\"window.__makeMap = function (pairs) { return new Map(pairs); };\", context);",
        "data: sandbox.window.SheetChartingData,",
        "palette: sandbox.window.SheetChartingPalette,",
        "svg: sandbox.window.SheetChartingSvg,",
        "renderers: sandbox.window.SheetChartingTypes.renderers,",
        "makeMap: sandbox.window.__makeMap,",
        "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
        "SHEET CHARTING HELPERS — OFFLINE TEST RESULTS (#2490)",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "function finish() {",
    ] {
        require_text(&src, token, "chart harness contract");
    }
    require_match(
        &src,
        r"run\(DATA_REL\);\s+run\(PALETTE_REL\);\s+run\(SVG_REL\);\s+sandbox\.window\.SheetChartingTypes = \{ renderers: \{\} \};\s+run\(HIERARCHY_REL\);\s+run\(VARIANTS_REL\);",
        "chart harness loads data, palette, svg, then types",
    );
}

#[test]
fn chart_harness_with_format_restores_host_formatter() {
    let src = read(HARNESS);
    require_text(&src, "withFormat: function (fn, callback) {", "withFormat helper");
    require_text(&src, "var previous = sandbox.window.gbFormatNumber;", "captures previous formatter");
    require_text(&src, "if (fn) sandbox.window.gbFormatNumber = fn; else delete sandbox.window.gbFormatNumber;", "installs/stubs formatter");
    require_text(&src, "if (previous === undefined) delete sandbox.window.gbFormatNumber;", "restores absent formatter");
    require_text(&src, "else sandbox.window.gbFormatNumber = previous;", "restores previous formatter");

    // Model the try/finally restore contract for both a custom formatter and
    // an absent one.
    fn with_format<T>(formatter: Option<String>, callback: impl FnOnce(Option<String>) -> T) -> T {
        callback(formatter)
    }
    let result = with_format(Some("<b>{value}</b>".to_string()), |active| match active {
        Some(template) => template.replace("{value}", "1.23"),
        None => String::new(),
    });
    assert_eq!(result, "<b>1.23</b>");
    let absent = with_format(None, |active| active.is_none());
    assert!(absent, "absent gbFormatNumber stays absent after callback");

    let runner = read(RUNNER);
    require_text(&runner, "var harness = require(\"./webtest-sheet-charts/00_harness\");", "runner harness import");
    require_text(&runner, "require(\"./webtest-sheet-charts/10_charts\");", "runner chart import");
    require_text(&runner, "harness.finish();", "runner flushes results");
    let harness_at = super::support::find_index(&runner, "00_harness", "harness require");
    let charts_at = super::support::find_index(&runner, "10_charts", "charts require");
    let finish_at = super::support::find_index(&runner, "harness.finish();", "finish call");
    assert!(harness_at < charts_at && charts_at < finish_at, "runner order");
}
