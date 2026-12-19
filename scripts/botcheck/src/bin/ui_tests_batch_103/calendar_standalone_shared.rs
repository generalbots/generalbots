use regex::Regex;

use super::support::{find_index, read, require_match, require_text};

const HTML: &str = "botui/ui/suite/calendar/calendar.html";
const CAL: &str = "botui/ui/suite/calendar/calendar.js";
const SHARED_B: &str = "botui/ui/suite/js/gb-shared_b.js";

#[test]
fn calendar_direct_page_loads_formatter_before_calendar_js() {
    let html = read(HTML);
    let shared_a = find_index(&html, "/suite/js/gb-shared_a.js", "loads shared_a");
    let shared_b = find_index(&html, "/suite/js/gb-shared_b.js", "loads shared_b");
    let calendar = find_index(
        &html,
        "/suite/calendar/calendar.js",
        "loads calendar.js",
    );
    assert!(
        shared_a < shared_b,
        "canonical order is gb-shared_a.js then gb-shared_b.js"
    );
    assert!(
        shared_b < calendar,
        "shared formatter loads before calendar.js uses it"
    );
    let cal_src = read(CAL);
    require_text(
        &cal_src,
        "gbFormatDate(",
        "non-vacuity: calendar.js renders dates through gbFormatDate",
    );
    let shared = read(SHARED_B);
    require_match(
        &shared,
        r"window\.gbFormatDate = gbFormatDate;",
        "gb-shared_b.js owns window.gbFormatDate",
    );
    require_match(
        &shared,
        r"window\.gbFormatTime = gbFormatTime;",
        "gb-shared_b.js owns window.gbFormatTime",
    );
}

#[test]
fn calendar_direct_page_guards_shell_only_i18n_global() {
    let cal_src = read(CAL);
    require_text(
        &cal_src,
        "typeof window.gbT === 'function'",
        "loader guards window.gbT instead of assuming desktop shell",
    );
    let rx = match Regex::new(r"window\.gbT\s*\(") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad gbT regex: {error}");
            return;
        }
    };
    let calls = rx.find_iter(&cal_src).count();
    assert_eq!(calls, 1, "only guarded t() helper reaches window.gbT");
    require_match(
        &cal_src,
        r"typeof window\.gbT === 'function' \? window\.gbT\(key, fallback\) : fallback",
        "t() helper returns English fallback without i18n runtime",
    );
    assert!(
        cal_src.contains("'Sign in to your General Bots account'")
            && cal_src.contains("'Calendar unavailable'"),
        "both status messages keep their English fallback text"
    );
}
