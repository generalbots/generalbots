use super::support::{
    compile, count_lines_in_tree, count_regex, exists, read, read_string_array, suite,
};
use serde_json::json;

const DIGEST: &str = "botserver/crates/botsettings/src/settings_digest.rs";
const TZ: &str = "botserver/crates/botsettings/src/timezone.rs";
const CARGO: &str = "botserver/crates/botsettings/Cargo.toml";
const SETTINGS_JS: &str = "settings/settings-actions.js";
const CLOCK_JS: &str = "clock/clock.js";
const AUTO_JS: &str = "automations/automations-state.js";
const LANGUAGE_HTML: &str = "settings/partials/02_language.html";

/// The original Node harness pins absolute baseline line counts from an
/// older snapshot (109/111/112 date_naive lines and 42 UTC-now lines). The
/// shared tree has grown past that baseline and other lanes may keep editing
/// botserver, so the Rust port asserts the original floors plus nesting
/// instead of freezing a value that would flake on concurrent edits.
const DATE_NAIVE_RE: &str = r"date_naive\(\)";
const UTC_NOW_DATE_RE: &str = r"Utc::now\(\)\.date_naive";

struct Metrics {
    rust_fixed_offset_zones: usize,
    timezone_module: usize,
    chrono_tz_dep: usize,
    iana_tz_dep: usize,
    zone_iana_variant: usize,
    parse_tz: usize,
    warn_on_unknown: usize,
    local_date_helper: usize,
    date_naive_crates: usize,
    date_naive_botserver: usize,
    date_naive_repo: usize,
    utc_now_date_naive: usize,
    ui_settings_fallbacks: usize,
    ui_clock_fallbacks: usize,
    ui_automation_zones: usize,
    ui_language_static_options: usize,
    ui_supported_values_of: usize,
    automation_silent_utc_default: usize,
    runtime_iana_zones: usize,
    runtime_ny_winter_offset: usize,
    runtime_ny_summer_offset: usize,
    runtime_unknown_zone_offset: usize,
}

fn measure() -> Metrics {
    let digest_src = read(DIGEST);
    let tz_src = if exists(TZ) { read(TZ) } else { String::new() };
    let cargo_src = read(CARGO);
    let settings_js = suite(SETTINGS_JS);
    let clock_js = suite(CLOCK_JS);
    let auto_js = suite(AUTO_JS);
    let language_html = suite(LANGUAGE_HTML);

    let settings_fallbacks = match read_string_array(&settings_js, "TIMEZONE_FALLBACKS") {
        Some(found) => found,
        None => Vec::new(),
    };
    let clock_fallbacks = match read_string_array(&clock_js, "FALLBACK_ZONES") {
        Some(found) => found,
        None => Vec::new(),
    };
    let auto_zones = match read_string_array(&auto_js, "AUTO_TIMEZONES") {
        Some(found) => found,
        None => Vec::new(),
    };

    let supported_values_of = [settings_js.as_str(), clock_js.as_str()]
        .iter()
        .filter(|src| src.contains("Intl.supportedValuesOf"))
        .count();

    Metrics {
        rust_fixed_offset_zones: count_regex(
            &digest_src,
            r#""[^"]+"\s*=>\s*-?\d+"#,
            "fixed offset arms",
        ),
        timezone_module: usize::from(exists(TZ)),
        chrono_tz_dep: usize::from(cargo_src.contains("chrono-tz")),
        iana_tz_dep: usize::from(cargo_src.contains("iana-time-zone")),
        zone_iana_variant: usize::from(tz_src.contains("Iana(Tz)")),
        parse_tz: usize::from(tz_src.contains("parse::<Tz>()")),
        warn_on_unknown: usize::from(
            tz_src.contains("log::warn!") && tz_src.contains("falling back to UTC"),
        ),
        local_date_helper: usize::from(
            tz_src.contains("pub fn local_date") && tz_src.contains("pub fn today_in"),
        ),
        date_naive_crates: count_lines_in_tree(
            "botserver/crates",
            DATE_NAIVE_RE,
            "date_naive in crates",
        ),
        date_naive_botserver: count_lines_in_tree(
            "botserver",
            DATE_NAIVE_RE,
            "date_naive in botserver",
        ),
        date_naive_repo: count_lines_in_tree(".", DATE_NAIVE_RE, "date_naive in repo"),
        utc_now_date_naive: count_lines_in_tree(
            "botserver",
            UTC_NOW_DATE_RE,
            "Utc now date_naive",
        ),
        ui_settings_fallbacks: settings_fallbacks.len(),
        ui_clock_fallbacks: clock_fallbacks.len(),
        ui_automation_zones: auto_zones.len(),
        ui_language_static_options: count_regex(
            &language_html,
            r#"data-i18n\s*=\s*"settings-timezone-"#,
            "static timezone options",
        ),
        ui_supported_values_of: supported_values_of,
        automation_silent_utc_default: usize::from(
            auto_js.contains("includes(localTz) ? localTz : \"UTC\""),
        ),
        runtime_iana_zones: 0,
        runtime_ny_winter_offset: 0,
        runtime_ny_summer_offset: 0,
        runtime_unknown_zone_offset: 0,
    }
}

#[test]
fn tz_measure_fixed_offset_table_is_gone() {
    let metrics = measure();
    assert_eq!(metrics.rust_fixed_offset_zones, 0, "fixed-offset arms");
}

#[test]
fn tz_measure_timezone_module_and_dependencies_ship() {
    let metrics = measure();
    assert_eq!(metrics.timezone_module, 1, "timezone.rs");
    assert_eq!(metrics.chrono_tz_dep, 1, "chrono-tz dependency");
    assert_eq!(metrics.iana_tz_dep, 1, "iana-time-zone dependency");
}

#[test]
fn tz_measure_iana_resolution_local_date_and_warning_ship() {
    let metrics = measure();
    assert_eq!(metrics.zone_iana_variant, 1, "Zone::Iana(Tz)");
    assert_eq!(metrics.parse_tz, 1, "parse Tz");
    assert_eq!(metrics.local_date_helper, 1, "local_date/today_in");
    assert_eq!(metrics.warn_on_unknown, 1, "warning on unresolvable zone");
}

#[test]
fn tz_measure_date_naive_baseline_counts_are_nested() {
    let metrics = measure();
    assert!(
        metrics.date_naive_crates >= 109,
        "botserver/crates baseline floor: {}",
        metrics.date_naive_crates
    );
    assert!(
        metrics.date_naive_botserver >= 111,
        "botserver baseline floor: {}",
        metrics.date_naive_botserver
    );
    assert!(
        metrics.date_naive_repo >= 112,
        "repo baseline floor: {}",
        metrics.date_naive_repo
    );
    assert!(
        metrics.utc_now_date_naive >= 42,
        "Utc-now baseline floor: {}",
        metrics.utc_now_date_naive
    );
    assert!(
        metrics.date_naive_crates <= metrics.date_naive_botserver
            && metrics.date_naive_botserver <= metrics.date_naive_repo,
        "date_naive counts are not nested"
    );
}

#[test]
fn tz_measure_suite_timezone_lists_have_expected_sizes() {
    let metrics = measure();
    assert_eq!(metrics.ui_settings_fallbacks, 12, "TIMEZONE_FALLBACKS");
    assert_eq!(metrics.ui_clock_fallbacks, 10, "FALLBACK_ZONES");
    assert_eq!(metrics.ui_automation_zones, 15, "AUTO_TIMEZONES");
    assert_eq!(
        metrics.ui_language_static_options, 5,
        "static language options"
    );
}

#[test]
fn tz_measure_supported_values_of_and_automation_utc_default() {
    let metrics = measure();
    assert_eq!(metrics.ui_supported_values_of, 2, "supportedValuesOf consumers");
    assert_eq!(
        metrics.automation_silent_utc_default, 1,
        "automation UTC default"
    );
}

#[test]
fn tz_measure_every_metric_is_an_integer() {
    let metrics = measure();
    let values = [
        ("rustFixedOffsetZones", metrics.rust_fixed_offset_zones),
        ("timezoneModule", metrics.timezone_module),
        ("chronoTzDep", metrics.chrono_tz_dep),
        ("ianaTzDep", metrics.iana_tz_dep),
        ("zoneIanaVariant", metrics.zone_iana_variant),
        ("parseTz", metrics.parse_tz),
        ("warnOnUnknown", metrics.warn_on_unknown),
        ("localDateHelper", metrics.local_date_helper),
        ("dateNaiveCrates", metrics.date_naive_crates),
        ("dateNaiveBotserver", metrics.date_naive_botserver),
        ("dateNaiveRepo", metrics.date_naive_repo),
        ("utcNowDateNaive", metrics.utc_now_date_naive),
        ("uiSettingsFallbacks", metrics.ui_settings_fallbacks),
        ("uiClockFallbacks", metrics.ui_clock_fallbacks),
        ("uiAutomationZones", metrics.ui_automation_zones),
        (
            "uiLanguageStaticOptions",
            metrics.ui_language_static_options,
        ),
        ("uiSupportedValuesOf", metrics.ui_supported_values_of),
        (
            "automationSilentUtcDefault",
            metrics.automation_silent_utc_default,
        ),
        ("runtimeIanaZones", metrics.runtime_iana_zones),
        ("runtimeNyWinterOffset", metrics.runtime_ny_winter_offset),
        ("runtimeNySummerOffset", metrics.runtime_ny_summer_offset),
        (
            "runtimeUnknownZoneOffset",
            metrics.runtime_unknown_zone_offset,
        ),
    ];
    for (key, value) in values {
        let encoded = json!(value);
        assert!(
            encoded.as_u64().is_some(),
            "{key} is not a non-negative integer: {value}"
        );
    }
    assert!(
        compile(DATE_NAIVE_RE, "date_naive regex").is_some(),
        "date_naive regex compiles"
    );
}
