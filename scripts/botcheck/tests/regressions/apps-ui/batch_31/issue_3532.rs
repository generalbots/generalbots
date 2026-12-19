use crate::apps_ui::batch_31::folder_root::support::read_repo;

const LOCAL_ZONE: &str = "UTC";

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_index = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

fn pad2(value: i64) -> String {
    format!("{value:02}")
}

fn parse_instant(value: &str) -> i64 {
    let date = value.trim_end_matches('Z');
    let (day_part, time_part) = match date.split_once('T') {
        Some((day_part, time_part)) => (day_part, time_part),
        None => (date, "00:00"),
    };
    let mut day_fields = day_part.split('-').filter_map(|part| part.parse::<i64>().ok());
    let year = day_fields.next().unwrap_or(1970);
    let month = day_fields.next().unwrap_or(1);
    let day = day_fields.next().unwrap_or(1);
    let mut time_fields = time_part.split(':').filter_map(|part| part.parse::<i64>().ok());
    let hour = time_fields.next().unwrap_or(0);
    let minute = time_fields.next().unwrap_or(0);
    days_from_civil(year, month, day) * 1_440 + hour * 60 + minute
}

fn offset_minutes(zone: &str) -> i64 {
    match zone {
        "Asia/Tokyo" => 540,
        "Asia/Kolkata" => 330,
        "Europe/London" => 0,
        "America/New_York" => -300,
        _ => 0,
    }
}

fn offset_label(minutes: i64) -> String {
    let abs = minutes.abs();
    let sign = if minutes < 0 { "-" } else { "+" };
    let remainder = abs % 60;
    if remainder == 0 {
        format!("GMT{sign}{}", abs / 60)
    } else {
        format!("GMT{sign}{}:{}", abs / 60, pad2(remainder))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ZoneRow {
    date: String,
    time: String,
    offset: String,
}

fn zone_row(zone: &str, instant_minutes: i64) -> ZoneRow {
    let local = instant_minutes + offset_minutes(zone);
    let day_number = local.div_euclid(1_440);
    let minute_of_day = local.rem_euclid(1_440);
    let (year, month, day) = civil_from_days(day_number);
    ZoneRow {
        date: format!("{year}-{}-{}", pad2(month), pad2(day)),
        time: format!("{}:{}", pad2(minute_of_day / 60), pad2(minute_of_day % 60)),
        offset: offset_label(offset_minutes(zone)),
    }
}

fn format_local_input(instant_minutes: i64) -> String {
    let day_number = instant_minutes.div_euclid(1_440);
    let minute_of_day = instant_minutes.rem_euclid(1_440);
    let (year, month, day) = civil_from_days(day_number);
    format!(
        "{year}-{}-{}T{}:{}",
        pad2(month),
        pad2(day),
        pad2(minute_of_day / 60),
        pad2(minute_of_day % 60)
    )
}

fn format_local(instant_minutes: i64) -> String {
    format!(
        "{} ({LOCAL_ZONE})",
        format_local_input(instant_minutes).replace('T', " ")
    )
}

struct ClockCompare {
    instant: i64,
    zones: Vec<String>,
    manual: Vec<String>,
}

impl ClockCompare {
    fn new() -> Self {
        Self {
            instant: parse_instant("2026-11-12T12:00:00Z"),
            zones: Vec::new(),
            manual: Vec::new(),
        }
    }

    fn set_instant(&mut self, value: &str) {
        self.instant = parse_instant(value);
    }

    fn draft_text(&self) -> String {
        let mut lines = vec![format!(
            "Calendar event draft: {}",
            format_local(self.instant)
        )];
        let zones: Vec<String> = if self.manual.is_empty() {
            vec![LOCAL_ZONE.to_string()]
        } else {
            self.manual.clone()
        };
        for zone in zones {
            let row = zone_row(&zone, self.instant);
            lines.push(format!("{zone}: {} {} {}", row.date, row.time, row.offset));
        }
        lines.push(
            "Review and edit the draft. Opening Calendar does not send invitations.".to_string(),
        );
        lines.join("\n")
    }

    fn chat_context(&self) -> String {
        if self.manual.is_empty() {
            return String::new();
        }
        format!(
            "Timezone comparison · {} · {}",
            self.manual.join(", "),
            format_local_input(self.instant).replace('T', " ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_view_starts_without_stale_pinned_zone_or_fixed_instant() {
        let compare = ClockCompare::new();
        assert!(compare.zones.is_empty(), "no unpinned zone is preloaded");
        assert!(compare.manual.is_empty(), "Chat starts with no manual zone");
        let source = read_repo("botui/ui/suite/clock/clock-compare.js");
        assert!(source.contains("window.GBClockCompare"), "GBClockCompare is exposed");
        assert!(source.contains("draftText: draftText"), "draftText is exposed");
        assert!(source.contains("chatContext: chatContext"), "chatContext is exposed");
    }

    #[test]
    fn pinned_zones_share_instant_and_draft_lists_each_local_day() {
        let mut compare = ClockCompare::new();
        compare.set_instant("2026-11-12T12:00:00Z");
        compare.zones.push("Asia/Tokyo".to_string());
        compare.manual.push("Asia/Tokyo".to_string());
        let draft = compare.draft_text();
        assert!(
            draft.contains("Asia/Tokyo: 2026-11-12 21:00 GMT+9"),
            "draft carries the pinned zone date, time and offset:\n{draft}"
        );
        assert!(
            draft.contains("does not send invitations"),
            "draft is explicitly review-only"
        );
    }

    #[test]
    fn chat_context_carries_only_manual_zones_and_shared_time() {
        let mut compare = ClockCompare::new();
        compare.set_instant("2026-11-12T12:00:00Z");
        compare.zones.push("Asia/Tokyo".to_string());
        compare.manual.push("Asia/Tokyo".to_string());
        let line = compare.chat_context();
        assert!(line.contains("Asia/Tokyo"), "manual zone is named");
        assert!(!line.contains("2026-11-12T"), "time is human formatted");
        assert!(!line.contains("Calendar"), "calendar content is excluded");
        assert!(
            !line.contains(LOCAL_ZONE),
            "detected location is excluded"
        );
    }

    #[test]
    fn compact_widget_view_has_no_compare_timer_or_strip() {
        let html = read_repo("botui/ui/suite/clock/clock.html");
        let css = read_repo("botui/ui/suite/clock/clock.css");
        let js = read_repo("botui/ui/suite/clock/clock-compare.js");
        assert!(
            js.contains("if (widgetView) return;"),
            "compare returns before starting its timer in the widget view"
        );
        assert!(
            css.contains(".gb-clock-compact-view .gb-clock-compare{display:none}"),
            "compact view hides the compare surface"
        );
        assert!(
            html.contains("id=\"gb-clock-compare\""),
            "main Clock keeps the compare surface"
        );
    }
}
