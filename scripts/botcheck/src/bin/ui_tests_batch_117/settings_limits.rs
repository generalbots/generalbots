use super::support::{
    forbid_match, line_count, locale_catalog, read, require_match, require_text,
};
use regex::Regex;
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

const SETTINGS: &str = "botui/ui/suite/settings";
const LOCALES: [&str; 8] = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const ENGINE_KEYS: [(&str, &str, &str); 12] = [
    ("local", "short", "eng-short-local"),
    ("local", "group", "eng-group-local"),
    ("local", "detail", "mdl-local"),
    ("free", "short", "eng-short-free"),
    ("free", "group", "eng-group-free"),
    ("free", "detail", "mdl-free"),
    ("own_key", "short", "eng-short-own-key"),
    ("own_key", "group", "eng-group-own-key"),
    ("own_key", "detail", "mdl-own"),
    ("acp", "short", "eng-short-acp"),
    ("acp", "group", "eng-group-acp"),
    ("acp", "detail", "eng-detail-acp"),
];

const ENGINE_FALLBACKS: [(&str, &str, &str); 12] = [
    ("local", "short", "Local"),
    ("local", "group", "Local models"),
    ("local", "detail", "On this computer"),
    ("free", "short", "Free"),
    ("free", "group", "Free model"),
    ("free", "detail", "Free hosted model"),
    ("own_key", "short", "Own key"),
    ("own_key", "group", "Own keys"),
    ("own_key", "detail", "Your server or provider key"),
    ("acp", "short", "Subscription"),
    ("acp", "group", "Subscriptions"),
    ("acp", "detail", "Subscription agent"),
];

fn lookup(
    table: &'static [(&'static str, &'static str, &'static str)],
    kind: &str,
    tier: &str,
) -> Option<&'static str> {
    table
        .iter()
        .find(|row| row.0 == kind && row.1 == tier)
        .map(|row| row.2)
}

fn gb_t(keys: &mut Vec<String>, key: &str, fallback: &str) -> String {
    keys.push(key.to_string());
    if fallback.is_empty() {
        key.to_string()
    } else {
        fallback.to_string()
    }
}

fn engine_name(keys: &mut Vec<String>, kind: &str, tier: &str) -> String {
    let tier = if tier.is_empty() { "short" } else { tier };
    let key = match lookup(&ENGINE_KEYS, kind, tier) {
        Some(value) => value,
        None => return kind.to_string(),
    };
    let fallback = match lookup(&ENGINE_FALLBACKS, kind, tier) {
        Some(value) => value,
        None => return kind.to_string(),
    };
    gb_t(keys, key, fallback)
}

fn engine_name_by_limit_kind(keys: &mut Vec<String>, kind: &str, tier: &str) -> String {
    let mapped = match kind {
        "subscription" => "acp",
        "api_key" => "own_key",
        "local" => "local",
        "free" => "free",
        other => return other.to_string(),
    };
    engine_name(keys, mapped, tier)
}

#[derive(Clone, Copy)]
struct WindowData {
    used_percent: Option<f64>,
    limit: Option<f64>,
    remaining: Option<f64>,
    name: &'static str,
    status: &'static str,
    resets_at: Option<&'static str>,
}

fn window(
    used_percent: Option<f64>,
    limit: Option<f64>,
    remaining: Option<f64>,
    name: &'static str,
    status: &'static str,
    resets_at: Option<&'static str>,
) -> WindowData {
    WindowData {
        used_percent,
        limit,
        remaining,
        name,
        status,
        resets_at,
    }
}

fn pct_of(data: &WindowData) -> Option<i64> {
    if let Some(used) = data.used_percent {
        let clamped = used.round().max(0.0).min(100.0);
        return Some(clamped as i64);
    }
    if let (Some(limit), Some(remaining)) = (data.limit, data.remaining) {
        if limit > 0.0 {
            let value = ((limit - remaining) / limit * 100.0).round();
            let clamped = value.max(0.0).min(100.0);
            return Some(clamped as i64);
        }
    }
    None
}

fn tightest(windows: &[WindowData]) -> Option<i64> {
    let mut best: Option<i64> = None;
    for data in windows {
        if let Some(pct) = pct_of(data) {
            best = match best {
                Some(current) if current >= pct => Some(current),
                _ => Some(pct),
            };
        }
    }
    best
}

fn status_text(status: &str) -> &'static str {
    match status {
        "allowed" => "lim-within",
        "allowed_warning" => "lim-close",
        "rejected" => "lim-full",
        _ => "",
    }
}

fn window_name(name: &str) -> String {
    let (key, fallback) = match name {
        "5h" => ("lim-w-5h", "5-hour window"),
        "weekly" => ("lim-w-weekly", "Weekly limit"),
        "daily" => ("lim-w-daily", "Daily limit"),
        "requests" => ("lim-w-requests", "Requests"),
        "tokens" => ("lim-w-tokens", "Tokens"),
        "input_tokens" => ("lim-w-input", "Input tokens"),
        "output_tokens" => ("lim-w-output", "Output tokens"),
        "plan" => ("lim-w-plan", "Plan quota"),
        _ => return name.to_string(),
    };
    if fallback.is_empty() {
        key.to_string()
    } else {
        fallback.to_string()
    }
}

fn updated_text(at_ms: Option<u64>) -> String {
    let millis = match at_ms {
        Some(value) if value > 0 => value,
        _ => return String::new(),
    };
    let seconds = millis / 1000;
    let hours = (seconds / 3600) % 24;
    let minutes = (seconds / 60) % 60;
    format!("Updated at {hours:02}:{minutes:02}")
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let yoe = year - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_ymd(iso: &str) -> Option<(i64, i64, i64)> {
    let date = iso.split('T').next()?;
    let mut parts = date.split('-');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<i64>().ok()?;
    let day = parts.next()?.parse::<i64>().ok()?;
    Some((year, month, day))
}

fn now_days() -> i64 {
    let millis = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis() as i64,
        Err(_) => 0,
    };
    millis / 86_400_000
}

fn reset_text(iso: &str) -> String {
    let (year, month, day) = match parse_ymd(iso) {
        Some(value) => value,
        None => return String::new(),
    };
    if days_from_civil(year, month, day) <= now_days() {
        return String::new();
    }
    "future".to_string()
}

fn js_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn value_text(data: &WindowData) -> String {
    match (data.limit, data.remaining) {
        (Some(limit), Some(remaining)) => {
            format!("{} of {} left", js_num(remaining), js_num(limit))
        }
        (None, Some(remaining)) => format!("{} left", js_num(remaining)),
        (Some(limit), None) => format!("Limit {}", js_num(limit)),
        (None, None) => String::new(),
    }
}

struct Bar {
    label: String,
    pct: Option<i64>,
    value: String,
}

fn bars(windows: &[WindowData]) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    for data in windows {
        let pct = pct_of(data);
        let said = status_text(data.status);
        if pct.is_none() && said.is_empty() {
            continue;
        }
        let text = value_text(data);
        let value = match (said.is_empty(), text.is_empty()) {
            (false, false) => format!("{said} \u{00b7} {text}"),
            (false, true) => said.to_string(),
            (true, false) => text,
            (true, true) => String::new(),
        };
        out.push(Bar {
            label: window_name(data.name),
            pct,
            value,
        });
    }
    out
}

#[test]
fn engine_names_vocabulary_and_fallbacks() {
    let names = read(&format!("{SETTINGS}/settings-engine-names.js"));
    require_text(
        &names,
        "var TYPES = [\"local\", \"free\", \"own_key\", \"acp\"];",
        "four engine types declared",
    );
    require_text(&names, "local: { short: \"eng-short-local\", group: \"eng-group-local\", detail: \"mdl-local\" }", "local keys");
    require_text(&names, "own_key: { short: \"eng-short-own-key\", group: \"eng-group-own-key\", detail: \"mdl-own\" }", "own_key keys");
    require_text(&names, "acp: { short: \"eng-short-acp\", group: \"eng-group-acp\", detail: \"eng-detail-acp\" }", "acp keys");
    require_text(&names, "var LIMIT_KEYS = { subscription: \"acp\", api_key: \"own_key\", local: \"local\", free: \"free\" };", "limit kind map");
    require_text(&names, "W.GBSettingsEngineNames = {", "GBSettingsEngineNames published");

    let mut keys: Vec<String> = Vec::new();
    assert_eq!(engine_name(&mut keys, "acp", "group"), "Subscriptions");
    assert_eq!(engine_name(&mut keys, "acp", "short"), "Subscription");
    assert_eq!(
        engine_name(&mut keys, "own_key", "detail"),
        "Your server or provider key"
    );
    assert_eq!(
        engine_name(&mut keys, "acp", "detail"),
        "Subscription agent"
    );
    engine_name(&mut keys, "local", "detail");
    assert_eq!(
        engine_name_by_limit_kind(&mut keys, "subscription", "group"),
        "Subscriptions"
    );
    assert_eq!(
        engine_name_by_limit_kind(&mut keys, "api_key", "short"),
        "Own key"
    );
    assert_eq!(engine_name(&mut keys, "nope", "short"), "nope");
    assert!(keys.iter().any(|key| key == "eng-detail-acp"), "detail tier asks gbT for eng-detail-acp");
    assert!(keys.iter().any(|key| key == "mdl-local"), "detail tier asks gbT for mdl-local");
}

#[test]
fn limits_pure_helpers_and_hook_match_contract() {
    let limits = read(&format!("{SETTINGS}/settings-limits.js"));
    require_text(&limits, "window.loadLimitsPanel = function () {", "loadLimitsPanel hook published");
    require_text(&limits, "window.GBSettingsLimits = {", "GBSettingsLimits published");
    require_text(&limits, "pctOf: pctOf, tightest: tightest, statusText: statusText, windowName: windowName,", "pure helpers exported");
    require_text(&limits, "KIND: KIND", "kind map exported");
    require_text(&limits, "var KIND = { acp: \"subscription\", own_key: \"api_key\", free: \"free\", local: \"local\" };", "kind map source");
    require_text(&limits, "var STATUS = { allowed: \"lim-within\", allowed_warning: \"lim-close\", rejected: \"lim-full\" };", "status map source");
    require_text(&limits, "weekly: \"Weekly limit\"", "weekly fallback");
    require_text(&limits, "if (!date || isNaN(date.getTime()) || date <= now) { return \"\"; }", "reset past guard");
    require_text(&limits, "if (pct === null && !said) { return null; }", "bars drops windows without data");
    require_text(&limits, "return t(\"lim-left\", \"%n of %t left\").replace(\"%n\", String(w.remaining)).replace(\"%t\", String(w.limit));", "valueText remaining copy");

    assert_eq!(pct_of(&window(Some(90.0), None, None, "", "", None)), Some(90));
    assert_eq!(
        pct_of(&window(None, Some(100.0), Some(40.0), "", "", None)),
        Some(60)
    );
    assert_eq!(
        pct_of(&window(Some(140.0), None, None, "", "", None)),
        Some(100)
    );
    assert_eq!(pct_of(&window(None, None, None, "5h", "", None)), None);
    let tight = [
        window(Some(30.0), None, None, "", "", None),
        window(Some(75.0), None, None, "", "", None),
    ];
    assert_eq!(tightest(&tight), Some(75));
    assert_eq!(status_text("rejected"), "lim-full");
    assert_eq!(window_name("weekly"), "Weekly limit");
    let updated = updated_text(Some(1_700_000_000_000));
    require_match(&updated, r"Updated at \d\d:\d\d", "updatedText carries a time");
    assert_eq!(reset_text("2000-01-01T00:00:00Z"), "");
    assert_eq!(value_text(&window(None, Some(100.0), Some(40.0), "", "", None)), "40 of 100 left");
    let no_data = [window(None, None, None, "5h", "", None)];
    assert_eq!(bars(&no_data).len(), 0);
    let row_windows = [window(
        Some(90.0),
        None,
        None,
        "5h",
        "allowed_warning",
        Some("2999-01-02T10:00:00"),
    )];
    let rows = bars(&row_windows);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].pct, Some(90));
    assert_eq!(rows[0].label, "5-hour window");
    assert!(rows[0].value.contains("lim-close"));
    let kind_re = match Regex::new(r#"([a-z_]+): ""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "kind regex: {error}");
            return;
        }
    };
    let kind_src = match Regex::new(r#"var KIND = \{ ([^}]*) \};"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "kind map regex: {error}");
            return;
        }
    };
    let body = match kind_src.captures(&limits).and_then(|caps| caps.get(1)) {
        Some(value) => value.as_str(),
        None => "",
    };
    let mut kind_keys: BTreeSet<String> = BTreeSet::new();
    for caps in kind_re.captures_iter(body) {
        if let Some(value) = caps.get(1) {
            kind_keys.insert(value.as_str().to_string());
        }
    }
    let expected: Vec<String> = kind_keys.into_iter().collect();
    assert_eq!(expected, vec!["acp", "free", "local", "own_key"]);
}

#[test]
fn settings_limits_markup_house_rules_and_locale_keys() {
    let index = read(&format!("{SETTINGS}/index.html"));
    let sidebar = read(&format!("{SETTINGS}/partials/00_sidebar.html"));
    let partial = read(&format!("{SETTINGS}/partials/17_limits.html"));
    let model = read(&format!("{SETTINGS}/settings-model.js"));
    require_text(&index, "/suite/settings/settings-engine-names.js", "index loads engine vocabulary");
    require_text(&index, "/suite/settings/settings-limits.js", "index loads limits module");
    require_text(&index, "/suite/settings/settings-limits.css", "index loads limits css");
    assert!(
        index.contains("href=\"#limits\"") || sidebar.contains("href=\"#limits\""),
        "limits nav anchor moved into the sidebar partial"
    );
    require_text(&index, "/suite/settings/partials/17_limits.html", "index loads limits partial");
    require_text(&partial, "id=\"limits-section\"", "partial owns limits-section");
    require_text(&model, "GBSettingsEngineNames", "model panel delegates to shared vocabulary");
    require_text(&model, "names.engineName(id, \"detail\")", "model panel calls detail engine name");

    for rel in [
        "settings-engine-names.js",
        "settings-limits.js",
        "settings-limits.css",
        "partials/17_limits.html",
    ] {
        let src = read(&format!("{SETTINGS}/{rel}"));
        let count = line_count(&src);
        assert!(count < 450, "{rel} has {count} lines (max 449)");
        forbid_match(
            &src,
            r"(?i)(https?:)?//(cdn|unpkg|jsdelivr)",
            &format!("no CDN link: {rel}"),
        );
    }

    let names = read(&format!("{SETTINGS}/settings-engine-names.js"));
    let limits = read(&format!("{SETTINGS}/settings-limits.js"));
    let key_re = match Regex::new(r#"["']((?:(?:lim|eng|mdl)-[a-z0-9-]+|settings-limits))["']"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "settings limits key regex: {error}");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for source in [&names, &limits, &partial] {
        for caps in key_re.captures_iter(source) {
            if let Some(value) = caps.get(1) {
                used.insert(value.as_str().to_string());
            }
        }
    }
    assert!(!used.is_empty(), "settings limits key extraction is non-vacuous");
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-settings.ftl");
        for key in &used {
            let newline = format!("\n{key} = ");
            let caret = format!("^{key} = ");
            assert!(
                catalog.contains(&newline) || catalog.contains(&caret),
                "locale {locale} missing key {key}"
            );
        }
    }
}
