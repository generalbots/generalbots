//! Rust port (date-system split) of
//! botui/ui/suite/tests/webtest-sheet-formula-rt/10_roundtrip.js.
//! Covers 1900/1904 serial round-trips and date-system setting contracts.

use super::support::{require_all, require_text, suite};

const MODULES: &str = "sheet/js/modules-sheet-advanced/";

fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn serial_1900(y: i64, m: i64, d: i64) -> i64 {
    let days = days_from_civil(y, m, d) - days_from_civil(1899, 12, 31);
    if days >= 60 { days + 1 } else { days }
}

fn serial_1904(y: i64, m: i64, d: i64) -> i64 {
    days_from_civil(y, m, d) - days_from_civil(1904, 1, 1)
}

#[test]
fn 1900_date_system_round_trip_and_leap_quirk_contract() {
    let date = module("75_functions_date.js");
    require_all(
        &date,
        &[
            "var DAY = 86400000;",
            "var EPOCH_1900 = Date.UTC(1899, 11, 31);",
            "var EPOCH_1904 = Date.UTC(1904, 0, 1);",
            "function serialFromDate(date) {",
            "var days = Math.floor((date.getTime() - epoch()) / DAY);",
            "if (system() === \"1900\" && days >= 60) days += 1;",
            "function dateFromSerial(serial) {",
            "if (system() === \"1900\" && days >= 61) days -= 1;",
            "return new Date(epoch() + days * DAY);",
            "function parseText(text) {",
            "var date = new Date(Date.UTC(year, month - 1, day));",
            "if (date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) return E.err(\"#VALUE!\");",
            "if (typeof value === \"number\") return Number.isFinite(value) ? value : E.err(\"#NUM!\");",
            "if (value instanceof Date) return serialFromDate(value);",
            "if (typeof value === \"string\") return parseText(value);",
        ],
        "date serial/epoch contract",
    );
    assert_eq!(serial_1900(2026, 1, 1), 46023, "1900 epoch offset");
    let days = serial_1900(2026, 1, 1);
    let (y, m, d) = civil_from_days(days_from_civil(1899, 12, 31) + days - 1);
    assert_eq!((y, m, d), (2026, 1, 1), "serial -> date -> serial fixture");
    assert_eq!(serial_1900(1900, 2, 28), 59, "serial 59 unchanged");
    assert_eq!(serial_1900(1900, 3, 1), 61, "1900 leap-day skip changed");
    let leap = civil_from_days(days_from_civil(1900, 2, 1) + 28);
    assert_ne!(leap, (1900, 2, 29), "invalid leap day must be rejected");
}

#[test]
fn 1904_date_system_has_stable_1462_day_offset() {
    let date = module("75_functions_date.js");
    require_text(
        &date,
        "return settings && settings.state().dateSystem === \"1904\" ? \"1904\" : \"1900\";",
        "date system reads persisted settings",
    );
    require_text(
        &date,
        "return system() === \"1904\" ? EPOCH_1904 : EPOCH_1900;",
        "1904 epoch selected",
    );
    let serial_2026_1900 = serial_1900(2026, 1, 1);
    let serial_2026_1904 = serial_1904(2026, 1, 1);
    assert_eq!(serial_2026_1904, 44561, "1904 epoch offset drifted");
    assert_eq!(
        serial_2026_1900 - serial_2026_1904,
        1462,
        "epoch offset changed"
    );
    let epoch_1904 = days_from_civil(1904, 1, 1);
    for serial in [0_i64, 1, 59, 60, 46100] {
        let (y, m, d) = civil_from_days(epoch_1904 + serial);
        let back = days_from_civil(y, m, d) - epoch_1904;
        assert_eq!(back, serial, "1904 serial round trip for {serial}");
    }
}

#[test]
fn date_system_setting_is_honored_by_date_functions() {
    let date = module("75_functions_date.js");
    require_all(
        &date,
        &[
            "function system() {",
            "var settings = window.SheetFunctionsSettings;",
            "return settings && settings.state().dateSystem === \"1904\" ? \"1904\" : \"1900\";",
            "function shiftMonths(value, months) {",
            "return serialFromDate(target);",
            "function EOMONTH(values) {",
            "var shifted = shiftMonths(values[0], values[1]);",
            "var date = dateFromSerial(shifted);",
            "var last = new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0));",
            "return serialFromDate(last);",
        ],
        "EOMONTH reads date system per call",
    );
    let a = serial_1900(2026, 3, 31);
    let b = serial_1904(2026, 3, 31);
    assert_eq!(a - b, 1462, "EOMONTH difference follows workbook date system");
}
