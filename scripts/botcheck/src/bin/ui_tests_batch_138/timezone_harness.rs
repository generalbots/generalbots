use super::support::{extract_function, read_string_array, require_text, suite};

#[test]
fn timezone_harness_reads_shipped_timezone_arrays() {
    let settings = suite("settings/settings-actions.js");
    let settings_zones = match read_string_array(&settings, "TIMEZONE_FALLBACKS") {
        Some(values) => values,
        None => {
            assert!(false, "TIMEZONE_FALLBACKS declaration not found");
            Vec::new()
        }
    };
    assert_eq!(settings_zones.len(), 12, "settings fallback length");
    assert_eq!(settings_zones[0], "America/Sao_Paulo", "settings fallback first");
    assert_eq!(settings_zones[11], "UTC", "settings fallback last");

    let clock = suite("clock/clock.js");
    let clock_zones = match read_string_array(&clock, "FALLBACK_ZONES") {
        Some(values) => values,
        None => {
            assert!(false, "FALLBACK_ZONES declaration not found");
            Vec::new()
        }
    };
    assert_eq!(clock_zones.len(), 10, "clock fallback length");
    assert_eq!(clock_zones[0], "UTC", "clock fallback first");

    let auto = suite("automations/automations-state.js");
    let auto_zones = match read_string_array(&auto, "AUTO_TIMEZONES") {
        Some(values) => values,
        None => {
            assert!(false, "AUTO_TIMEZONES declaration not found");
            Vec::new()
        }
    };
    assert_eq!(auto_zones.len(), 15, "automation fallback length");
    assert!(auto_zones.iter().any(|zone| zone == "Asia/Kolkata"), "automation Kolkata entry");
    assert!(read_string_array(&settings, "NO_SUCH_ARRAY").is_none(), "missing array is null");
}

#[test]
fn timezone_harness_extracts_shipped_helper_functions() {
    let settings = suite("settings/settings-actions.js");
    let timezone_list = match extract_function(&settings, "timezoneList") {
        Some(body) => body,
        None => {
            assert!(false, "shipped timezoneList() helper not found");
            String::new()
        }
    };
    require_text(&timezone_list, "function timezoneList()", "function header retained");
    require_text(
        &timezone_list,
        "Intl.supportedValuesOf('timeZone')",
        "timezoneList consults runtime IANA list",
    );
    require_text(&timezone_list, "return TIMEZONE_FALLBACKS;", "timezoneList fallback");
    assert!(
        extract_function(&settings, "timezoneListMissing").is_none(),
        "missing function extraction returns None"
    );

    let clock = suite("clock/clock.js");
    let offset = match extract_function(&clock, "zoneOffsetMinutes") {
        Some(body) => body,
        None => {
            assert!(false, "zoneOffsetMinutes helper missing");
            String::new()
        }
    };
    require_text(&offset, "function zoneOffsetMinutes(zone, at)", "offset helper header");
    require_text(&offset, "timeZoneName: \"shortOffset\"", "shortOffset formatter");
    require_text(&offset, "return -at.getTimezoneOffset();", "local timezone fallback");

    let diff = match extract_function(&clock, "timezoneDiff") {
        Some(body) => body,
        None => {
            assert!(false, "timezoneDiff helper missing");
            String::new()
        }
    };
    require_text(&diff, "offsetLabel(zoneMin)", "diff builds offset label");
    require_text(&diff, "return offsetLabel(zoneMin);", "unknown zone label fallback");
}

#[test]
fn timezone_clock_and_settings_helpers_remain_exported() {
    let clock = suite("clock/clock.js");
    require_text(&clock, "app.zoneOffsetMinutes = zoneOffsetMinutes;", "clock offset export");
    require_text(&clock, "app.timezoneDiff = timezoneDiff;", "clock diff export");
    let settings = suite("settings/settings-actions.js");
    require_text(&settings, "function timezoneList() {", "settings list helper");
    require_text(&settings, "Intl.supportedValuesOf('timeZone')", "settings IANA list source");
}
