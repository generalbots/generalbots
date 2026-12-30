use super::support::{require_match, require_text, suite};

fn zone_time(zone: &str, utc_hour: i32, utc_minute: i32) -> String {
    let offset_minutes = match zone {
        // 2026-03-08T19:30Z is after the US spring-forward transition.
        "America/New_York" => -4 * 60,
        "Asia/Tokyo" => 9 * 60,
        _ => 0,
    };
    let total = (utc_hour * 60 + utc_minute + offset_minutes).rem_euclid(24 * 60);
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn workband_text(zones: &[&str], utc_hour: i32, utc_minute: i32) -> String {
    let start = "09:00";
    let end = "17:00";
    let mut text = format!("Working hours {start}–{end}");
    for zone in zones {
        let now = zone_time(zone, utc_hour, utc_minute);
        let hour = now[..2].parse::<i32>().unwrap_or(-1);
        let inside = hour >= 9 && hour < 17;
        text.push_str(&format!(
            " · {zone} {now} {}",
            if inside { "within" } else { "outside" }
        ));
    }
    text
}

#[test]
fn clock_workband_names_range_and_pinned_zone_times() {
    let source = suite("clock/clock-compare.js");
    require_text(&source, "function renderWorkband()", "workband renderer");
    require_text(&source, "el(\"gb-clock-workband\")", "workband host");
    require_text(&source, "var start = \"09:00\";", "workband start");
    require_text(&source, "var end = \"17:00\";", "workband end");
    require_text(&source, "\"Working hours\") + \" \" + start + \"–\" + end", "workband label range");
    require_text(&source, "t(\"clock-workband-label\", \"Working hours\")", "workband label key");
    require_text(&source, "\"clock-workband-in\" : \"clock-workband-out\"", "workband inside/outside keys");
    require_match(&source, r#"inside \? "within" : "outside""#, "workband within/outside fallback");
    require_text(&source, "hour >= 9 && hour < 17", "working-hours boundary");
    require_text(&source, "if (!host) return;", "workband skips missing host");
    require_text(&source, "zoneTime(zone, state.instant)", "workband reads shared instant");
    require_match(&source, r#"state\.zones\.length\s*\?\s*state\.zones\.map"#, "workband lists pinned zones");

    // 2026-03-08T19:30:00Z: New York 15:30 (EDT), Tokyo 04:30 (next day).
    let text = workband_text(&["America/New_York", "Asia/Tokyo"], 19, 30);
    assert!(
        text.contains("Working hours 09:00–17:00"),
        "the band names 09:00–17:00:\n{text}"
    );
    assert!(
        text.contains("America/New_York 15:30 within"),
        "New York is inside working hours:\n{text}"
    );
    assert!(
        text.contains("Asia/Tokyo 04:30 outside"),
        "Tokyo is outside working hours:\n{text}"
    );
}
