use super::support::{read_string_array, require_text, suite};

const METRIC_ORDER: &[&str] = &[
    "rustFixedOffsetZones",
    "timezoneModule",
    "chronoTzDep",
    "ianaTzDep",
    "zoneIanaVariant",
    "parseTz",
    "warnOnUnknown",
    "localDateHelper",
    "dateNaiveCrates",
    "dateNaiveBotserver",
    "dateNaiveRepo",
    "utcNowDateNaive",
    "uiSettingsFallbacks",
    "uiClockFallbacks",
    "uiAutomationZones",
    "uiLanguageStaticOptions",
    "uiSupportedValuesOf",
    "automationSilentUtcDefault",
    "runtimeIanaZones",
    "runtimeNyWinterOffset",
    "runtimeNySummerOffset",
    "runtimeUnknownZoneOffset",
];

#[test]
fn timezone_harness_exposes_paths_assertions_and_finish_contract() {
    let harness = suite("tests/webtest-ui-timezone/00_harness.js");
    for needle in [
        "var TESTS_DIR = path.resolve(__dirname, \"..\");",
        "var SUITE_DIR = path.resolve(TESTS_DIR, \"..\");",
        "var UI_DIR = path.resolve(SUITE_DIR, \"..\");",
        "var REPO_ROOT = path.resolve(UI_DIR, \"..\", \"..\");",
        "function test(name, fn)",
        "function assert(condition, msg)",
        "function equal(actual, expected, label)",
        "function suiteFile(rel)",
        "function repoFile(rel)",
        "function suiteExists(rel)",
        "function repoExists(rel)",
        "function count(text, re)",
        "function walkRs(absRoot)",
        "function countInTree(absRoot, needle)",
        "function readStringArray(text, name)",
        "function extractFunction(text, name)",
        "function makeClockEngine()",
        "function makeSettingsListEngine()",
        "function gap(id, statement, reason)",
        "function bug(id, statement, evidence)",
        "function setMetrics(observed)",
        "function updateMetrics(patch)",
        "function report()",
        "function finish()",
        "module.exports = {",
    ] {
        require_text(&harness, needle, &format!("harness keeps {needle}"));
    }
}

#[test]
fn timezone_harness_scan_scope_skips_generated_directories() {
    let harness = suite("tests/webtest-ui-timezone/00_harness.js");
    for token in [
        "target: true",
        "\".git\": true",
        "node_modules: true",
        "dist: true",
        "\"botserver-stack\": true",
        "work: true",
        "\".opencode\": true",
    ] {
        require_text(
            &harness,
            token,
            &format!("harness skip dir {token}"),
        );
    }
    require_text(
        &harness,
        "/\\.rs$/.test(entry.name)",
        "walkRs filters Rust sources",
    );
    require_text(
        &harness,
        "readAbs(file).split(/\\r?\\n/).filter",
        "countInTree counts matching lines",
    );
    require_text(
        &harness,
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "report exposes failing exit code",
    );
}

#[test]
fn timezone_harness_metric_order_matches_report_contract() {
    let harness = suite("tests/webtest-ui-timezone/00_harness.js");
    let keys = match read_string_array(&harness, "METRIC_ORDER") {
        Some(keys) => keys,
        None => {
            assert!(false, "METRIC_ORDER array not found");
            Vec::new()
        }
    };
    let expected: Vec<String> = METRIC_ORDER.iter().map(|s| s.to_string()).collect();
    assert_eq!(keys, expected, "METRIC_ORDER keys and order");
}

#[test]
fn timezone_harness_engines_load_the_shipped_helpers() {
    let harness = suite("tests/webtest-ui-timezone/00_harness.js");
    require_text(
        &harness,
        "var source = suiteFile(\"clock/clock.js\");",
        "clock engine loads shipped clock.js",
    );
    require_text(
        &harness,
        "return { app: sandbox.window.GBClockApp,",
        "clock engine returns GBClockApp",
    );
    require_text(
        &harness,
        "var source = suiteFile(\"settings/settings-actions.js\");",
        "settings engine loads shipped settings-actions.js",
    );
    require_text(
        &harness,
        "var fn = extractFunction(source, \"timezoneList\");",
        "settings engine extracts shipped timezoneList",
    );
    require_text(
        &harness,
        "shipped timezoneList() helper not found in settings-actions.js",
        "missing timezoneList fails loudly",
    );
    require_text(
        &harness,
        "zones: vm.runInContext(\"timezoneList()\", context),",
        "settings engine executes timezoneList",
    );
    require_text(
        &harness,
        "assert(!!id && !!statement && !!reason,",
        "gap requires id/statement/reason",
    );
    require_text(
        &harness,
        "assert(/:[0-9]+/.test(evidence),",
        "bug evidence requires file:line",
    );
}
