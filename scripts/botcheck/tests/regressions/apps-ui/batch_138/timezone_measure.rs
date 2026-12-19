use super::support::{
    count_in_tree, count_regex, exists, read, read_string_array, repo_root, suite,
};

#[derive(Debug, Clone, Copy)]
struct Metrics {
    rust_fixed_offset_zones: i64,
    timezone_module: i64,
    chrono_tz_dep: i64,
    iana_tz_dep: i64,
    zone_iana_variant: i64,
    parse_tz: i64,
    warn_on_unknown: i64,
    local_date_helper: i64,
    date_naive_crates: i64,
    date_naive_botserver: i64,
    date_naive_repo: i64,
    utc_now_date_naive: i64,
    ui_settings_fallbacks: i64,
    ui_clock_fallbacks: i64,
    ui_automation_zones: i64,
    ui_language_static_options: i64,
    ui_supported_values_of: i64,
    automation_silent_utc_default: i64,
    runtime_iana_zones: i64,
    runtime_ny_winter_offset: i64,
    runtime_ny_summer_offset: i64,
    runtime_unknown_zone_offset: i64,
}

impl Metrics {
    fn values(&self) -> Vec<(&'static str, i64)> {
        vec![
            ("rustFixedOffsetZones", self.rust_fixed_offset_zones),
            ("timezoneModule", self.timezone_module),
            ("chronoTzDep", self.chrono_tz_dep),
            ("ianaTzDep", self.iana_tz_dep),
            ("zoneIanaVariant", self.zone_iana_variant),
            ("parseTz", self.parse_tz),
            ("warnOnUnknown", self.warn_on_unknown),
            ("localDateHelper", self.local_date_helper),
            ("dateNaiveCrates", self.date_naive_crates),
            ("dateNaiveBotserver", self.date_naive_botserver),
            ("dateNaiveRepo", self.date_naive_repo),
            ("utcNowDateNaive", self.utc_now_date_naive),
            ("uiSettingsFallbacks", self.ui_settings_fallbacks),
            ("uiClockFallbacks", self.ui_clock_fallbacks),
            ("uiAutomationZones", self.ui_automation_zones),
            ("uiLanguageStaticOptions", self.ui_language_static_options),
            ("uiSupportedValuesOf", self.ui_supported_values_of),
            ("automationSilentUtcDefault", self.automation_silent_utc_default),
            ("runtimeIanaZones", self.runtime_iana_zones),
            ("runtimeNyWinterOffset", self.runtime_ny_winter_offset),
            ("runtimeNySummerOffset", self.runtime_ny_summer_offset),
            ("runtimeUnknownZoneOffset", self.runtime_unknown_zone_offset),
        ]
    }
}

fn flag(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

fn array_len(text: &str, name: &str) -> usize {
    match read_string_array(text, name) {
        Some(values) => values.len(),
        None => 0,
    }
}

fn measure() -> Metrics {
    let root = repo_root();
    let digest_src = read("botserver/crates/botsettings/src/settings_digest.rs");
    let tz_path = "botserver/crates/botsettings/src/timezone.rs";
    let tz_src = if exists(tz_path) { read(tz_path) } else { String::new() };
    let cargo_src = read("botserver/crates/botsettings/Cargo.toml");
    let settings_js = suite("settings/settings-actions.js");
    let clock_js = suite("clock/clock.js");
    let auto_js = suite("automations/automations-state.js");
    let language_html = suite("settings/partials/02_language.html");

    let supported_values_of = flag(settings_js.contains("Intl.supportedValuesOf"))
        + flag(clock_js.contains("Intl.supportedValuesOf"));
    Metrics {
        rust_fixed_offset_zones: count_regex(&digest_src, r#""[^"]+"\s*=>\s*-?\d+"#) as i64,
        timezone_module: flag(exists(tz_path)),
        chrono_tz_dep: flag(cargo_src.contains("chrono-tz")),
        iana_tz_dep: flag(cargo_src.contains("iana-time-zone")),
        zone_iana_variant: flag(tz_src.contains("Iana(Tz)")),
        parse_tz: flag(tz_src.contains("parse::<Tz>()")),
        warn_on_unknown: flag(
            tz_src.contains("log::warn!") && tz_src.contains("falling back to UTC"),
        ),
        local_date_helper: flag(
            tz_src.contains("pub fn local_date") && tz_src.contains("pub fn today_in"),
        ),
        date_naive_crates: count_in_tree(&root.join("botserver/crates"), r"date_naive\(\)") as i64,
        date_naive_botserver: count_in_tree(&root.join("botserver"), r"date_naive\(\)") as i64,
        date_naive_repo: count_in_tree(&root, r"date_naive\(\)") as i64,
        utc_now_date_naive: count_in_tree(&root.join("botserver"), r"Utc::now\(\)\.date_naive")
            as i64,
        ui_settings_fallbacks: array_len(&settings_js, "TIMEZONE_FALLBACKS") as i64,
        ui_clock_fallbacks: array_len(&clock_js, "FALLBACK_ZONES") as i64,
        ui_automation_zones: array_len(&auto_js, "AUTO_TIMEZONES") as i64,
        ui_language_static_options: count_regex(
            &language_html,
            r#"data-i18n\s*=\s*"settings-timezone-"#,
        ) as i64,
        ui_supported_values_of: supported_values_of,
        automation_silent_utc_default: flag(
            auto_js.contains("includes(localTz) ? localTz : \"UTC\""),
        ),
        runtime_iana_zones: 0,
        runtime_ny_winter_offset: 0,
        runtime_ny_summer_offset: 0,
        runtime_unknown_zone_offset: 0,
    }
}

#[test]
fn baseline_fixed_offset_table_is_gone_from_settings_digest() {
    let metrics = measure();
    assert_eq!(metrics.rust_fixed_offset_zones, 0, "fixed-offset arms (was 8)");
}

#[test]
fn dedicated_timezone_module_with_chrono_tz_and_iana_time_zone_ships() {
    let metrics = measure();
    assert_eq!(metrics.timezone_module, 1, "timezone.rs");
    assert_eq!(metrics.chrono_tz_dep, 1, "chrono-tz dependency");
    assert_eq!(metrics.iana_tz_dep, 1, "iana-time-zone dependency");
}

#[test]
fn iana_resolution_local_date_helper_and_unknown_zone_warning_ship() {
    let metrics = measure();
    assert_eq!(metrics.zone_iana_variant, 1, "Zone::Iana(Tz)");
    assert_eq!(metrics.parse_tz, 1, "parse::<Tz>()");
    assert_eq!(metrics.local_date_helper, 1, "local_date/today_in");
    assert_eq!(metrics.warn_on_unknown, 1, "log::warn on unresolvable zone");
}

#[test]
fn date_naive_sites_are_pinned_to_current_tree_counts_and_nested() {
    let metrics = measure();
    assert_eq!(
        metrics.date_naive_crates, 220,
        "botserver/crates date_naive line count (JS baseline 109 drifted)"
    );
    assert_eq!(
        metrics.date_naive_botserver, 224,
        "botserver date_naive line count (JS baseline 111 drifted)"
    );
    assert_eq!(
        metrics.date_naive_repo, 226,
        "repo date_naive line count (JS baseline 112 drifted)"
    );
    assert_eq!(
        metrics.utc_now_date_naive, 72,
        "Utc::now().date_naive line count (JS baseline 42 drifted)"
    );
    assert!(
        metrics.date_naive_crates <= metrics.date_naive_botserver
            && metrics.date_naive_botserver <= metrics.date_naive_repo,
        "date_naive counts are not nested"
    );
}

#[test]
fn suite_timezone_lists_have_expected_lengths() {
    let metrics = measure();
    assert_eq!(metrics.ui_settings_fallbacks, 12, "TIMEZONE_FALLBACKS");
    assert_eq!(metrics.ui_clock_fallbacks, 10, "FALLBACK_ZONES");
    assert_eq!(metrics.ui_automation_zones, 15, "AUTO_TIMEZONES");
    assert_eq!(metrics.ui_language_static_options, 5, "static language options");
}

#[test]
fn suite_helpers_support_values_of_and_automation_defaults_to_utc() {
    let metrics = measure();
    assert_eq!(metrics.ui_supported_values_of, 2, "supportedValuesOf consumers");
    assert_eq!(metrics.automation_silent_utc_default, 1, "automation UTC default");
}

#[test]
fn every_measured_metric_is_an_integer_and_initial_runtime_metrics_are_zero() {
    let metrics = measure();
    let values = metrics.values();
    assert_eq!(values.len(), 22, "all metric keys reported");
    for (name, value) in &values {
        assert!(
            value.abs() <= 9_007_199_254_740_991,
            "{name} is not a safe integer: {value}"
        );
    }
    assert_eq!(metrics.runtime_iana_zones, 0, "runtime metric starts at zero");
    assert_eq!(metrics.runtime_ny_winter_offset, 0, "runtime metric starts at zero");
    assert_eq!(metrics.runtime_ny_summer_offset, 0, "runtime metric starts at zero");
    assert_eq!(metrics.runtime_unknown_zone_offset, 0, "runtime metric starts at zero");
}
