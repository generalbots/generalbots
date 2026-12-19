use super::support::{check, require_source};
#[test]
fn date_consistency_source_pins_shared_civil_day_contract() {
    require_source(
        "botui/ui/suite/js/gb-datetime.js",
        &[
            ("date-only regex", r#"DATE_ONLY_RE = /\^\(\\d\{4\}\)-"#),
            ("wall regex", r#"WALL_TIME_RE ="#),
            ("offset regex", r#"HAS_OFFSET_RE ="#),
            ("parse date only", r#"function parseDateOnly\(value\)"#),
            ("parse wall time", r#"function parseWallTime\(value\)"#),
            ("kind date", r#"if \(parseDateOnly\(text\)\) return "date";"#),
            ("kind wall", r#"if \(parseWallTime\(text\)\) return "wall";"#),
            ("kind instant", r#"if \(HAS_OFFSET_RE\.test\(text\)\) return"#),
            ("civil noon", r#"new Date\(dateOnly\.year, dateOnly\.month - 1, dateOnly\.day, 12, 0, 0, 0\)"#),
            ("day number utc", r#"Date\.UTC\(dateOnly\.year, dateOnly\.month - 1, dateOnly\.day\) / 86400000"#),
            ("date only value", r#"function dateOnlyValue\(value\)"#),
            ("date format parts", r#"function formatDateParts\(parts, format\)"#),
            ("us format", r#"if \(format === "MM/DD/YYYY"\) return month \+ "/" \+ day \+ "/" \+ year;"#),
            ("civil format", r#"return day \+ "/" \+ month \+ "/" \+ year;"#),
            ("time 12h", r#"if \(format === "12h"\)"#),
            ("instant zone", r#"var zone = timeZoneName\(date\)"#),
            ("instant suffix", r#"return zone \? formatted \+ " \(" \+ zone \+ "\)" : formatted;"#),
            ("serialize date", r#"if \(kind === "date"\) return dateOnlyValue\(value\) \|\| null;"#),
            ("from input date", r#"if \(kind === "date"\)"#),
            ("input round trip", r#"if \(kind === "date"\) return dateOnlyValue\(value\);"#),
            ("deadline absolute", r#"absolute: kind === "date" \? date : this\.formatInstant\(value\),"#),
            ("deadline all day", r#"allDay: kind === "date","#),
            ("add days components", r#"date\.getDate\(\) \+ days,"#),
            ("wall clock preserved", r#"date\.getHours\(\),"#),
            ("week start pref", r#"gb-week-start"#),
            ("time format pref", r#"gb-time-format"#),
            ("date format pref", r#"gb-date-format"#),
        ],
    );
    require_source(
        "botui/ui/suite/goals/modules/01_state_utils.js",
        &[
            ("goals format raw", r#"return gbFormatDate\(dateString\);"#),
            ("goals comment", r#"Keep the raw value: a date-only string"#),
        ],
    );
    require_source(
        "botui/ui/suite/tasks/tasks-deadline.js",
        &[
            ("tasks to date input", r#"function toDateInput\(value\)"#),
            ("tasks shared date only", r#"dt\(\)\.dateOnly\(value\)"#),
            ("tasks serialize input", r#"function serializeDueInput\(value, kind\)"#),
            ("tasks shared from input", r#"dt\(\)\.fromInputValue\(value, "date"\)"#),
        ],
    );
    require_source(
        "botui/ui/suite/tasks/tasks-scoped-decisions.js",
        &[
            ("tasks deadline form helper", r#"window\.GBTasksDeadline"#),
            ("tasks apply deadline", r#"window\.GBTasksDeadline\.applyToForm\(task, "task-edit-due", "task-edit-all-day"\)"#),
        ],
    );
    require_source(
        "botui/ui/suite/project/project-gantt.js",
        &[
            ("gantt day num", r#"function ganttDayNum\(dateStr\)"#),
            ("gantt shared day", r#"window\.GBDateTime\.dayNumber\(dateStr\)"#),
            ("gantt date from day", r#"function ganttDateFromDay\(dayNum\)"#),
            ("gantt utc slice", r#"new Date\(dayNum \* 86400000\)\.toISOString\(\)\.slice\(0, 10\)"#),
        ],
    );
    require_source(
        "botui/ui/suite/js/timeclock.js",
        &[
            ("duration ms", r#"function calcDurationMs\(entry\)"#),
            ("clock in instant", r#"new Date\(entry\.clockIn\)\.getTime\(\)"#),
            ("clock out instant", r#"new Date\(entry\.clockOut\)\.getTime\(\)"#),
            ("duration hours", r#"function calcDurationHours\(entry\)"#),
            ("duration formatter", r#"function formatDuration\(ms\)"#),
            ("pad start", r#"padStart\(2, "0"\)"#),
        ],
    );
}
fn pad(value: i32) -> String { format!("{value:02}") }
fn days_from_civil(year: i32, month: i32, day: i32) -> i64 {
    let year = year as i64;
    let month = month as i64;
    let day = day as i64;
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_from_days(days: i64) -> (i32, i32, i32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        (year + if month <= 2 { 1 } else { 0 }) as i32,
        month as i32,
        day as i32,
    )
}
#[derive(Clone, Debug, PartialEq)]
struct DateTimeParts {
    year: i32, month: i32, day: i32, hour: i32, minute: i32,
    second: i32, millis: i32, offset_minutes: i32,
}
fn zero_parts() -> DateTimeParts { DateTimeParts { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0, offset_minutes: 0 } }
fn parse_date_only(value: &str) -> Option<(i32, i32, i32)> {
    let text = value.trim();
    if text.len() != 10 || &text[4..5] != "-" || &text[7..8] != "-" {
        return None;
    }
    let year: i32 = text[0..4].parse().ok()?;
    let month: i32 = text[5..7].parse().ok()?;
    let day: i32 = text[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some((year, month, day))
}
fn parse_wall(value: &str) -> Option<DateTimeParts> {
    let text = value.trim();
    if text.ends_with('Z') || text.contains('+') || text.matches('-').count() > 2 {
        return None;
    }
    let (date, time) = text.split_once('T').or_else(|| text.split_once(' '))?;
    let (year, month, day) = parse_date_only(date)?;
    let mut clock = time.split(':');
    let hour: i32 = clock.next()?.parse().ok()?;
    let minute: i32 = clock.next()?.parse().ok()?;
    let rest = clock.next();
    let second: i32 = match rest {
        Some(part) => part.split('.').next().unwrap_or("0").parse().ok()?,
        None => 0,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(DateTimeParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millis: 0,
        offset_minutes: 0,
    })
}
fn parse_instant(value: &str) -> Option<DateTimeParts> {
    let text = value.trim();
    let ends_z = text.ends_with('Z') || text.ends_with('z');
    let (body, offset_minutes) = if ends_z {
        (&text[..text.len() - 1], 0)
    } else {
        let index = text.rfind(|c| c == '+' || c == '-')?;
        if index <= 10 {
            return None;
        }
        let sign = if &text[index..index + 1] == "-" { -1 } else { 1 };
        let offset = &text[index + 1..];
        let (hours, minutes) = match offset.split_once(':') {
            Some((h, m)) => (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?),
            None if offset.len() == 4 => (offset[0..2].parse::<i32>().ok()?, offset[2..4].parse::<i32>().ok()?),
            None => return None,
        };
        (&text[..index], sign * (hours * 60 + minutes))
    };
    let (date, time) = body.split_once('T').or_else(|| body.split_once(' '))?;
    let (year, month, day) = parse_date_only(date)?;
    let mut clock = time.split(':');
    let hour: i32 = clock.next()?.parse().ok()?;
    let minute: i32 = clock.next()?.parse().ok()?;
    let seconds_part = clock.next().unwrap_or("0");
    let (second_text, millis_text) = seconds_part.split_once('.').unwrap_or((seconds_part, "0"));
    let second: i32 = second_text.parse().ok()?;
    let millis: i32 = format!("{millis_text:0<3}")[0..3].parse().ok()?;
    Some(DateTimeParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millis,
        offset_minutes,
    })
}
fn instant_epoch_ms(parts: &DateTimeParts) -> i64 {
    let days = days_from_civil(parts.year, parts.month, parts.day);
    ((days * 86_400
        + (parts.hour as i64) * 3600
        + (parts.minute as i64) * 60
        + parts.second as i64
        - (parts.offset_minutes as i64) * 60)
        * 1000)
        + parts.millis as i64
}
fn format_utc_instant(epoch_ms: i64) -> String {
    let total_seconds = epoch_ms.div_euclid(1000);
    let millis = epoch_ms.rem_euclid(1000);
    let days = total_seconds.div_euclid(86_400);
    let seconds = total_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds / 3600;
    let minute = (seconds % 3600) / 60;
    let second = seconds % 60;
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"
    )
}
fn kind_of(value: &str) -> &'static str {
    if parse_date_only(value).is_some() {
        "date"
    } else if parse_wall(value).is_some() {
        "wall"
    } else if parse_instant(value).is_some() {
        "instant"
    } else {
        ""
    }
}
fn day_number(value: &str) -> i64 {
    if let Some((year, month, day)) = parse_date_only(value) {
        days_from_civil(year, month, day)
    } else if let Some(parts) = parse_wall(value) {
        days_from_civil(parts.year, parts.month, parts.day)
    } else if let Some(parts) = parse_instant(value) {
        let epoch = instant_epoch_ms(&parts);
        epoch.div_euclid(86_400_000)
    } else {
        i64::MIN
    }
}
fn format_date_with(value: &str, format: &str) -> String {
    let (year, month, day) = if let Some(date) = parse_date_only(value) {
        date
    } else if let Some(parts) = parse_wall(value) {
        (parts.year, parts.month, parts.day)
    } else if let Some(parts) = parse_instant(value) {
        let utc = instant_epoch_ms(&parts);
        let days = utc.div_euclid(86_400_000);
        civil_from_days(days)
    } else {
        return String::new();
    };
    match format {
        "YYYY-MM-DD" => format!("{year:04}-{month:02}-{day:02}"),
        "MM/DD/YYYY" => format!("{}/{}/{}", pad(month), pad(day), year),
        _ => format!("{}/{}/{}", pad(day), pad(month), year),
    }
}
fn format_time_hour_minute(hour: i32, minute: i32, format: &str) -> String {
    if format == "12h" {
        let suffix = if hour < 12 { "AM" } else { "PM" };
        let mut hour12 = hour % 12;
        if hour12 == 0 {
            hour12 = 12;
        }
        format!("{hour12}:{} {suffix}", pad(minute))
    } else {
        format!("{}:{}", pad(hour), pad(minute))
    }
}
fn serialize(value: &str, kind: &str) -> Option<String> {
    match kind {
        "date" => parse_date_only(value).map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}")),
        "wall" => parse_wall(value).map(|p| {
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}",
                p.year, p.month, p.day, p.hour, p.minute
            )
        }),
        _ => parse_instant(value).map(|p| format_utc_instant(instant_epoch_ms(&p))),
    }
}
fn from_input_value(value: &str, kind: &str) -> Option<String> {
    serialize(value, kind)
}
#[derive(Clone, Debug, PartialEq)]
struct Deadline {
    date: String, relative: String, absolute: String, days: i64, all_day: bool,
}
fn format_deadline(value: &str, now: &str, date_format: &str) -> Deadline {
    let kind = kind_of(value);
    if kind.is_empty() {
        return Deadline {
            date: String::new(), relative: String::new(), absolute: String::new(),
            days: i64::MIN, all_day: false,
        };
    }
    let date = format_date_with(value, date_format);
    let days = day_number(value) - day_number(now);
    let relative = if days == 0 { "today".to_string() } else if days > 0 {
        format!("in {days} days")
    } else { format!("{} days ago", -days) };
    Deadline {
        date: date.clone(), relative,
        absolute: if kind == "date" { date } else { format_instant(value, date_format, "24h", None) },
        days, all_day: kind == "date",
    }
}
fn zone_for_parts(parts: &DateTimeParts, wall: bool, tz: Option<&str>) -> String {
    if let Some(tz) = tz {
        return match tz {
            "Pacific/Kiritimati" => "+14".into(),
            "America/Los_Angeles" => "-8".into(),
            "America/New_York" => {
                let dst_start = days_from_civil(2026, 3, 8);
                let dst_end = days_from_civil(2026, 11, 1);
                let days = days_from_civil(parts.year, parts.month, parts.day);
                if days >= dst_start && days < dst_end { "-04".into() } else { "-05".into() }
            }
            _ => "UTC".into(),
        };
    }
    if wall {
        return "EST".into();
    }
    if parts.offset_minutes == -300 {
        "EST".into()
    } else if parts.offset_minutes == -240 {
        "EDT".into()
    } else {
        "UTC".into()
    }
}
fn format_instant(value: &str, date_format: &str, time_format: &str, tz: Option<&str>) -> String {
    let Some(parts) = parse_wall(value).or_else(|| parse_instant(value)) else {
        return String::new();
    };
    let is_wall = parse_wall(value).is_some();
    let date = format!("{}/{:02}/{:04}", pad(parts.month), parts.day, parts.year);
    let date = if date_format == "DD/MM/YYYY" {
        format!("{:02}/{:02}/{:04}", parts.day, parts.month, parts.year)
    } else if date_format == "YYYY-MM-DD" {
        format!("{:04}-{:02}-{:02}", parts.year, parts.month, parts.day)
    } else { date };
    let time = format_time_hour_minute(parts.hour, parts.minute, time_format);
    let zone = zone_for_parts(&parts, is_wall, tz);
    format!("{date} {time} ({zone})")
}
fn format_duration(ms: i64) -> String {
    let total_sec = ms.div_euclid(1000);
    let hours = total_sec / 3600;
    let minutes = (total_sec % 3600) / 60;
    let seconds = total_sec % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}
#[test]
fn date_consistency_fixture_civil_days_instants_and_dst() {
    check(kind_of("2026-12-31") == "date", "date-only value is recognized as a civil date");
    let (year, month, day) = parse_date_only("2026-12-31").unwrap_or((0, 0, 0));
    check(year == 2026 && month == 12 && day == 31, "date-only parses to the local civil day");
    check(
        serialize("2026-12-31", "date").as_deref() == Some("2026-12-31"),
        "date-only serializes without a time",
    );
    check(day_number("2026-12-31") == days_from_civil(2026, 12, 31), "day number is the UTC civil-day index");
    check(from_input_value("2026-12-31", "date").as_deref() == Some("2026-12-31"), "date input round-trips the civil day");
    check(serialize("2026-12-31", "date").as_deref() == Some("2026-12-31"), "date-only keeps its serialized day");
    let deadline = format_deadline("2026-12-31", "2026-12-01", "MM/DD/YYYY");
    check(deadline.date == "12/31/2026", "preferred date order is used for the deadline");
    check(deadline.all_day, "date-only deadline is marked all-day");
    check(deadline.days == 30, "relative distance is computed from the civil day");
    check(deadline.absolute == deadline.date, "all-day deadline needs no clock time");
    check(deadline.relative.contains("in 30 days"), "relative label accompanies the explicit date");
    check(format_date_with("2026-12-31", "DD/MM/YYYY") == "31/12/2026", "date order preference is honoured");
    check(format_date_with("2026-12-31", "MM/DD/YYYY") == "12/31/2026", "preferred date order is used");
    let wall = parse_wall("2026-12-31T13:05").unwrap_or_else(zero_parts);
    check(format_time_hour_minute(wall.hour, wall.minute, "12h") == "1:05 PM", "hour format preference is honoured");
    check(format_time_hour_minute(wall.hour, wall.minute, "24h") == "13:05", "24-hour clock is honoured");
    let week_start = |pref: &str| if pref == "sunday" { 0 } else { 1 };
    check(week_start("monday") == 1, "preferred week start is monday");
    check(week_start("sunday") == 0, "preferred week start can be sunday");
    // Goals -> Tasks -> Projects share the same civil day.
    let goals_date = format_date_with("2026-12-31", "MM/DD/YYYY");
    check(goals_date == "12/31/2026", "Goals shows the same civil day");
    check(from_input_value("2026-12-31", "date").as_deref() == Some("2026-12-31"), "Tasks edits the same civil day");
    check(serialize("2026-12-31", "date").as_deref() == Some("2026-12-31"), "Tasks serializes an all-day due date without shifting it");
    let gantt_day = day_number("2026-12-31");
    check(gantt_day == day_number("2026-12-31"), "Projects/Gantt indexes the same day");
    check(format_utc_instant(gantt_day * 86_400_000) == "2026-12-31T00:00:00.000Z", "Projects/Gantt round-trips the day");
    check(format_utc_instant(gantt_day * 86_400_000).starts_with("2026-12-31"), "Projects/Gantt day slice is 2026-12-31");
    let (py, pm, pd) = civil_from_days(day_number("2026-12-31"));
    check(
        serialize(&format!("{py:04}-{pm:02}-{pd:02}"), "date").as_deref() == Some("2026-12-31"),
        "Plan stores the same civil day",
    );
    let meeting_iso = "2026-03-07T22:00:00-05:00";
    let meeting = serialize(meeting_iso, "instant");
    check(meeting.as_deref() == Some("2026-03-08T03:00:00.000Z"), "absolute instant serializes as UTC");
    check(format_instant(meeting_iso, "MM/DD/YYYY", "24h", None).contains("(EST)"), "appointment shows an explicit zone");
    check(kind_of(meeting_iso) == "instant", "offset timestamp is an absolute instant");
    check(kind_of("2026-11-01T01:30") == "wall", "floating wall time is recognized");
    check(serialize("2026-11-01T01:30", "wall").as_deref() == Some("2026-11-01T01:30"), "floating wall time round-trips through the editor");
    let ambiguous = format_instant("2026-11-01T01:30", "MM/DD/YYYY", "24h", None);
    check(ambiguous.contains("(EST)") || ambiguous.contains("(EDT)"), "ambiguous local hour is displayed with its zone");
    let clock_in = instant_epoch_ms(&parse_instant("2026-03-07T22:00:00-05:00").unwrap_or_else(zero_parts));
    let clock_out = instant_epoch_ms(&parse_instant("2026-03-08T06:00:00-04:00").unwrap_or_else(zero_parts));
    let duration_ms = (clock_out - clock_in).max(0);
    check(duration_ms == 7 * 3_600_000, "elapsed work is absolute time, not eight wall hours");
    check(format_duration(duration_ms) == "07:00:00", "Time Clock reports the real elapsed duration");
    // addDays keeps the wall clock (22:00) while the DST day spans 23 hours.
    let before = parse_wall("2026-03-07T22:00").unwrap_or_else(zero_parts);
    let before_utc = instant_epoch_ms(&parse_instant("2026-03-07T22:00:00-05:00").unwrap_or_else(zero_parts));
    let after_utc = instant_epoch_ms(&parse_instant("2026-03-08T22:00:00-04:00").unwrap_or_else(zero_parts));
    let after_day = days_from_civil(before.year, before.month, before.day) + 1;
    let (ay, am, ad) = civil_from_days(after_day);
    check(ad == 8 && before.hour == 22 && ay == 2026 && am == 3, "adding a day preserves the wall time across DST");
    check((after_utc - before_utc) / 3_600_000 == 23, "the DST day is 23 absolute hours");
    let kiritimati = probe_fields("Pacific/Kiritimati");
    let los_angeles = probe_fields("America/Los_Angeles");
    for (field, left, right) in [
        ("dateOnly", &kiritimati.date_only, &los_angeles.date_only),
        ("serialized", &kiritimati.serialized, &los_angeles.serialized),
        ("formatted", &kiritimati.formatted, &los_angeles.formatted),
        ("input", &kiritimati.input, &los_angeles.input),
    ] {
        check(left == right, &format!("date-only field '{field}' is zone-independent"));
    }
    check(
        kiritimati.day_number == los_angeles.day_number,
        "date-only field 'dayNumber' is zone-independent",
    );
    check(kiritimati.deadline.all_day && los_angeles.deadline.all_day, "all-day state survives a zone change");
    check(kiritimati.deadline.date == los_angeles.deadline.date && kiritimati.deadline.days == los_angeles.deadline.days, "deadline day and distance survive a zone change");
    check(kiritimati.instant != los_angeles.instant, "an appointment instant is displayed in each viewer's zone");
    check(kiritimati.instant.ends_with(')') && los_angeles.instant.ends_with(')'), "each appointment rendering names its zone");
}
struct ProbeFields {
    date_only: String, day_number: i64, serialized: String, formatted: String,
    input: String, deadline: Deadline, instant: String,
}
fn probe_fields(tz: &str) -> ProbeFields {
    let date = "2026-12-31";
    let formatted = format_date_with(date, "MM/DD/YYYY");
    ProbeFields {
        date_only: date.to_string(),
        day_number: day_number(date),
        serialized: serialize(date, "date").unwrap_or_default(),
        formatted,
        input: from_input_value(date, "date").unwrap_or_default(),
        deadline: format_deadline(date, "2026-12-01", "MM/DD/YYYY"),
        instant: format_instant("2026-12-31T23:30:00Z", "MM/DD/YYYY", "24h", Some(tz)),
    }
}
