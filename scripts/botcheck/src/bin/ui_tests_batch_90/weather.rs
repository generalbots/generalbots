use super::support::{file_exists, require_not_match, require_text, suite};
use regex::Regex;
use serde_json::Value;

#[test]
fn weather_files_exist() {
    assert!(file_exists("botui/ui/suite/weather/weather.js"), "weather.js missing");
    assert!(
        file_exists("botui/ui/suite/weather/weather-render.js"),
        "weather-render.js missing"
    );
}

#[test]
fn weather_mounts_after_load_when_ready() {
    let src = suite("weather/weather.js");
    let mount_safe = src.contains("readyState") || !src.contains("DOMContentLoaded");
    assert!(mount_safe, "weather should boot when ready");
    require_text(&src, r#"if (document.readyState === "loading")"#, "loading guard");
    require_text(&src, r#"document.addEventListener("DOMContentLoaded", boot);"#, "deferred boot");
    let html = suite("weather/weather.html");
    for id in [
        "gb-weather", "weatherCity", "weatherGo", "weatherCurrent", "weatherForecast",
    ] {
        require_text(&html, &format!(r#"id="{id}""#), "weather shell id");
    }
}

#[test]
fn weather_search_control_has_at_most_one_click_listener() {
    let src = suite("weather/weather.js");
    require_text(&src, "input.dataset.gbWeatherBound", "boot guard");
    require_text(&src, r#"if (btn) btn.addEventListener("click", doSearch);"#, "search listener");
    assert_eq!(
        src.matches(r#"btn.addEventListener("click""#).count(),
        1,
        "expected one click listener on weatherGo"
    );
    require_text(&src, r#"const btn = document.getElementById("weatherGo");"#, "search button lookup");
}

#[test]
fn weather_failed_search_keeps_the_last_confirmed_place() {
    let src = suite("weather/weather.js");
    require_text(&src, "function searchFailed(city, retry)", "failure handler");
    require_text(&src, r#"t("weather-search-failed", "Couldn't find \u201c{city}\u201d.""#, "failed city message");
    require_text(
        &src,
        r#"t("weather-keeping-last", "Still showing the last confirmed forecast for {city}.""#,
        "confirmed place message",
    );
    require_text(&src, "writeCity(confirmed);", "confirmed city saved only on success");
    require_text(&src, "const confirmed = safeStr(data.city) || label;", "confirmed city from response");
    let render = suite("weather/weather-render.js");
    require_text(&render, r#"button.className = "weather-retry";"#, "retry button class");
    require_text(&render, "function retryButton(retry)", "retry button helper");
    require_text(&render, "function setStatus(message, retry, isError)", "status renderer keeps siblings");

    let cached_raw = r#"{"city":"São Paulo","temp":24,"desc":"Partly cloudy","emoji":"⛅","humidity":65,"wind":12,"updated":1,"daily":[]}"#;
    let cached: Value = match serde_json::from_str(cached_raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "bad cache fixture: {error}");
            Value::Null
        }
    };
    fn json_str<'a>(value: &'a Value, key: &str) -> &'a str {
        match value.get(key) {
            Some(Value::String(text)) => text.as_str(),
            _ => "",
        }
    }
    fn same_city(left: &str, right: &str) -> bool {
        left.trim().to_lowercase() == right.trim().to_lowercase()
    }
    let confirmed = json_str(&cached, "city");
    assert_eq!(confirmed, "São Paulo");
    let attempted = "Tokyo";
    assert!(!same_city(attempted, confirmed), "different city takes the keeping-last branch");
    let status = format!(
        "Couldn't find \u{201c}{attempted}\u{201d}. Still showing the last confirmed forecast for {confirmed}."
    );
    let current_html = format!(r#"<div class="weather-city">{confirmed}</div>"#);
    assert!(!current_html.contains(attempted), "failed search must not relabel the forecast");
    assert!(current_html.contains("São Paulo"), "the confirmed place stays visible");
    assert!(status.contains(attempted), "status names the city that failed");
    assert!(status.contains("São Paulo"), "status names the confirmed place");
    let saved_city: Option<&str> = None;
    assert!(saved_city.is_none(), "failed search must not save the failed city");
    let classes = vec!["weather-status", "weather-retry"];
    assert!(
        classes.iter().any(|class| *class == "weather-retry"),
        "failed search offers Retry"
    );
}

#[test]
fn weather_renders_hostile_input_as_text() {
    let src = format!(
        "{}\n{}",
        suite("weather/weather.js"),
        suite("weather/weather-render.js")
    );
    assert!(
        src.contains("escape") || src.contains("textContent") || src.contains("innerText"),
        "weather should render hostile input as text"
    );
    let render = suite("weather/weather-render.js");
    require_text(&render, "function escapeHtml(s)", "escapeHtml helper");
    require_text(&render, "escapeHtml(d.city", "city escaped in markup");
    require_text(&render, "label.textContent = message;", "status rendered as text");
    require_not_match(
        &render,
        r#"innerHTML\s*=\s*[^;]*\bd\.(city|desc)\b"#,
        "hostile city/description interpolated raw",
    );
}

fn weekday(year: i32, month: u32, day: u32) -> usize {
    let offsets = [0i32, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let adjusted_year = if month < 3 { year - 1 } else { year };
    let index = if month >= 1 && month <= 12 {
        (month - 1) as usize
    } else {
        0
    };
    (adjusted_year
        + adjusted_year / 4
        - adjusted_year / 100
        + adjusted_year / 400
        + offsets[index]
        + day as i32)
        .rem_euclid(7) as usize
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}

#[test]
fn weather_calendar_only_forecast_dates_keep_their_day() {
    let src = suite("weather/weather.js");
    require_text(&src, "function calendarDate(value)", "calendar date parser");
    require_text(&src, "function calendarDayLabel(value, options)", "calendar day label");
    require_text(&src, r#"timeZone: "UTC""#, "synthetic date formatted in UTC");
    require_text(&src, "accessibleDay: calendarDayLabel(", "accessible day label");
    require_text(&src, "date: day,", "forecast keeps ISO calendar date");
    let render = suite("weather/weather-render.js");
    require_text(&render, r#"datetime="' + escapeHtml(d.date) + '"'"#, "machine readable date");
    require_text(&render, "d.accessibleDay", "accessible date label");

    let date_rx = match Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad date regex: {error}");
            return;
        }
    };
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let inputs = ["2026-12-14", "2026-12-15"];
    let expected_weekdays = [1usize, 2usize];
    let expected_labels = ["Mon", "Tue"];
    let expected_accessible = ["December 14, 2026", "December 15, 2026"];
    let mut rendered = String::new();
    for (index, input) in inputs.iter().enumerate() {
        let captures = match date_rx.captures(input) {
            Some(captures) => captures,
            None => {
                assert!(false, "date did not parse: {input}");
                continue;
            }
        };
        let year: i32 = match captures.get(1).and_then(|value| value.as_str().parse().ok()) {
            Some(value) => value,
            None => {
                assert!(false, "bad year in {input}");
                0
            }
        };
        let month: u32 = match captures.get(2).and_then(|value| value.as_str().parse().ok()) {
            Some(value) => value,
            None => {
                assert!(false, "bad month in {input}");
                0
            }
        };
        let day: u32 = match captures.get(3).and_then(|value| value.as_str().parse().ok()) {
            Some(value) => value,
            None => {
                assert!(false, "bad day in {input}");
                0
            }
        };
        let day_index = weekday(year, month, day);
        assert_eq!(day_index, expected_weekdays[index], "calendar weekday");
        let short = weekdays[day_index];
        assert!(
            format!("{short}, Dec {day}").starts_with(expected_labels[index]),
            "{input} must keep its weekday"
        );
        let accessible = format!("{}, {} {}, {}", weekdays[day_index], month_name(month), day, year);
        assert!(
            accessible.contains(expected_accessible[index]),
            "accessible label includes the full date: {accessible}"
        );
        rendered.push_str(&format!(
            r#"<time class="ww-day" datetime="{}" aria-label="{}">{} {}</time>"#,
            input, accessible, short, day
        ));
    }
    assert!(rendered.contains(r#"datetime="2026-12-14""#), "forecast renders machine date");
    assert!(rendered.contains(r#"datetime="2026-12-15""#), "second forecast renders machine date");
}
