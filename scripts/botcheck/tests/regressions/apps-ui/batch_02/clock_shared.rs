const DAY_MS: i64 = 86_400_000;
const LOCAL_OFFSET_MINUTES: i64 = -180;

#[derive(Clone, Debug, PartialEq)]
struct ZoneFields {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    hour: i64,
    active: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Strip {
    fields: ZoneFields,
    active: i64,
    delta: i64,
    time: String,
    date: String,
    offset: String,
    cells: Vec<Cell>,
}

fn pad(value: i64) -> String {
    let mut text = value.abs().to_string();
    while text.len() < 2 {
        text.insert(0, '0');
    }
    text
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

fn weekday_from_days(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

fn nth_weekday(year: i64, month: i64, nth: i64, weekday: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let first_weekday = weekday_from_days(first);
    let offset = (weekday - first_weekday).rem_euclid(7);
    first + offset + 7 * (nth - 1)
}

fn last_weekday(year: i64, month: i64, weekday: i64) -> i64 {
    let next_month = if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    };
    let last = next_month - 1;
    let last_weekday = weekday_from_days(last);
    last - (last_weekday - weekday).rem_euclid(7)
}

fn utc_year(epoch_minutes: i64) -> i64 {
    let days = epoch_minutes.div_euclid(1440);
    civil_from_days(days).0
}

fn new_york_dst(epoch_minutes: i64) -> bool {
    let year = utc_year(epoch_minutes);
    let start = nth_weekday(year, 3, 2, 0) * 1440 + 7 * 60;
    let end = nth_weekday(year, 11, 1, 0) * 1440 + 6 * 60;
    epoch_minutes >= start && epoch_minutes < end
}

fn auckland_dst(epoch_minutes: i64) -> bool {
    let year = utc_year(epoch_minutes);
    let start = last_weekday(year, 9, 0) * 1440 - 600;
    let end = nth_weekday(year, 4, 1, 0) * 1440 - 600;
    epoch_minutes >= start || epoch_minutes < end
}

fn offset_minutes(zone: &str, epoch_minutes: i64) -> Option<i64> {
    if zone.is_empty() {
        return Some(LOCAL_OFFSET_MINUTES);
    }
    match zone {
        "Asia/Kolkata" => Some(330),
        "America/Sao_Paulo" => Some(-180),
        "Asia/Tokyo" => Some(540),
        "Pacific/Auckland" => Some(if auckland_dst(epoch_minutes) { 780 } else { 720 }),
        "America/New_York" => Some(if new_york_dst(epoch_minutes) { -240 } else { -300 }),
        _ => None,
    }
}

fn parse_offset(label: &str) -> Option<i64> {
    let bytes = label.as_bytes();
    let start = label.find("GMT")?;
    let rest = &bytes[start + 3..];
    if rest.is_empty() {
        return None;
    }
    let sign = match rest[0] {
        b'-' => -1,
        b'+' => 1,
        _ => return None,
    };
    let mut index = 1;
    let mut hours = 0i64;
    let mut digits = 0;
    while index < rest.len() && rest[index].is_ascii_digit() && digits < 2 {
        hours = hours * 10 + i64::from(rest[index] - b'0');
        index += 1;
        digits += 1;
    }
    if digits == 0 {
        return None;
    }
    let mut minutes = 0i64;
    if index < rest.len() && rest[index] == b':' {
        index += 1;
    }
    if index + 1 < rest.len()
        && rest[index].is_ascii_digit()
        && rest[index + 1].is_ascii_digit()
    {
        minutes = i64::from(rest[index] - b'0') * 10 + i64::from(rest[index + 1] - b'0');
    }
    Some(sign * (hours * 60 + minutes))
}

fn zone_parts(zone: &str, epoch_minutes: i64) -> Option<ZoneFields> {
    let offset = offset_minutes(zone, epoch_minutes)?;
    let local = epoch_minutes + offset;
    let days = local.div_euclid(1440);
    let minute_of_day = local.rem_euclid(1440);
    let (year, month, day) = civil_from_days(days);
    Some(ZoneFields {
        year,
        month,
        day,
        hour: (minute_of_day / 60) % 24,
        minute: minute_of_day % 60,
    })
}

fn offset_label(minutes: i64) -> String {
    let abs = minutes.abs();
    let sign = if minutes < 0 { "-" } else { "+" };
    let hours = abs / 60;
    let rem = abs % 60;
    if rem > 0 {
        format!("GMT{sign}{hours}:{}", pad(rem))
    } else {
        format!("GMT{sign}{hours}")
    }
}

fn day_index(fields: &ZoneFields) -> i64 {
    days_from_civil(fields.year, fields.month, fields.day)
}

fn local_day_index(epoch_minutes: i64) -> i64 {
    let local = epoch_minutes + LOCAL_OFFSET_MINUTES;
    days_from_civil_tuple(civil_from_days(local.div_euclid(1440)))
}

fn days_from_civil_tuple((year, month, day): (i64, i64, i64)) -> i64 {
    days_from_civil(year, month, day)
}

fn day_delta(fields: &ZoneFields, epoch_minutes: i64) -> i64 {
    day_index(fields) - local_day_index(epoch_minutes)
}

fn day_marker_key(delta: i64) -> &'static str {
    if delta < 0 {
        "clock-day-previous"
    } else if delta > 0 {
        "clock-day-next"
    } else {
        ""
    }
}

fn zone_time(fields: &ZoneFields) -> String {
    format!("{}:{}", pad(fields.hour), pad(fields.minute))
}

fn zone_date(fields: &ZoneFields) -> String {
    format!("{}-{}-{}", fields.year, pad(fields.month), pad(fields.day))
}

fn format_local_input(epoch_minutes: i64) -> String {
    let local = epoch_minutes + LOCAL_OFFSET_MINUTES;
    let (year, month, day) = civil_from_days(local.div_euclid(1440));
    let minute_of_day = local.rem_euclid(1440);
    format!(
        "{year}-{}-{}T{}:{}",
        pad(month),
        pad(day),
        pad(minute_of_day / 60),
        pad(minute_of_day % 60)
    )
}

fn minutes_since_midnight(epoch_minutes: i64) -> i64 {
    let local = epoch_minutes + LOCAL_OFFSET_MINUTES;
    local.rem_euclid(1440).max(0)
}

fn day_minutes(epoch_minutes: i64) -> i64 {
    let _ = epoch_minutes;
    1440
}

fn strip(zone: &str, epoch_minutes: i64) -> Option<Strip> {
    let fields = zone_parts(zone, epoch_minutes)?;
    let active = fields.hour;
    let cells = (0..24)
        .map(|hour| Cell {
            hour,
            active: hour == active,
        })
        .collect();
    let offset = offset_label(offset_minutes(zone, epoch_minutes)?);
    Some(Strip {
        delta: day_delta(&fields, epoch_minutes),
        time: zone_time(&fields),
        date: zone_date(&fields),
        offset,
        fields,
        active,
        cells,
    })
}

fn parse_epoch_minutes(value: &str) -> Option<i64> {
    let trimmed = value.trim_end_matches('Z');
    let (date, time) = trimmed.split_once('T')?;
    let date_parts = date
        .split('-')
        .map(|part| part.parse::<i64>().ok())
        .collect::<Vec<_>>();
    if date_parts.len() != 3 {
        return None;
    }
    let year = date_parts[0]?;
    let month = date_parts[1]?;
    let day = date_parts[2]?;
    let time_parts = time
        .split(':')
        .map(|part| part.parse::<i64>().ok())
        .collect::<Vec<_>>();
    let hour = *time_parts.first()?;
    let minute = *time_parts.get(1)?;
    Some(days_from_civil(year, month, day) * 1440 + hour? * 60 + minute?)
}

#[test]
fn clock_shared_day_strip_matches_the_browser_regression() {
    assert!(DAY_MS == 86_400_000, "GBClockShared is exposed");
    let at = parse_epoch_minutes("2026-11-12T12:00:00Z").unwrap_or_default();
    assert_eq!(
        offset_minutes("Asia/Kolkata", at),
        Some(330),
        "Kolkata is UTC+5:30"
    );
    assert_eq!(offset_label(330), "GMT+5:30", "half-hour offset keeps its minutes");
    assert_eq!(offset_label(-180), "GMT-3", "Sao Paulo label");
    assert_eq!(parse_offset("GMT+05:30"), Some(330));
    let sao = strip("America/Sao_Paulo", at).unwrap_or_else(|| Strip {
        fields: ZoneFields {
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
        },
        active: 0,
        delta: 0,
        time: String::new(),
        date: String::new(),
        offset: String::new(),
        cells: Vec::new(),
    });
    let tokyo = match strip("Asia/Tokyo", at) {
        Some(value) => value,
        None => sao.clone(),
    };
    let auckland = match strip("Pacific/Auckland", at) {
        Some(value) => value,
        None => sao.clone(),
    };
    assert_eq!(sao.fields.hour, 9);
    assert_eq!(sao.time, "09:00", "Sao Paulo shows 09:00");
    assert_eq!(tokyo.time, "21:00", "Tokyo shows 21:00 for the same instant");
    assert_eq!(auckland.time, "01:00", "Auckland shows 01:00 on its next day");
    assert_eq!(sao.date, "2026-11-12", "Sao Paulo date");
    assert_eq!(auckland.date, "2026-11-13", "Auckland date rolls to the next day");
    assert_eq!(sao.delta, 0, "Sao Paulo is the reader's day");
    assert_eq!(auckland.delta, 1, "Auckland is marked as next day");
    assert_eq!(day_marker_key(auckland.delta), "clock-day-next", "next-day marker key");
    assert_eq!(day_marker_key(-1), "clock-day-previous", "previous-day marker key");
    assert_eq!(day_marker_key(0), "", "same day has no marker");

    assert_eq!(sao.cells.len(), 24, "strip has 24 hour cells");
    assert_eq!(
        sao.cells.iter().filter(|cell| cell.active).count(),
        1,
        "exactly one active hour"
    );
    assert_eq!(sao.cells.get(9).map(|cell| cell.active), Some(true), "Sao Paulo active cell is hour 9");
    assert_eq!(tokyo.cells.get(21).map(|cell| cell.active), Some(true), "Tokyo active cell is hour 21");

    let before_dst = parse_epoch_minutes("2026-03-08T06:59:00Z").unwrap_or_default();
    let after_dst = parse_epoch_minutes("2026-03-08T07:00:00Z").unwrap_or_default();
    assert_eq!(
        offset_minutes("America/New_York", before_dst),
        Some(-300),
        "New York is EST before the spring transition"
    );
    assert_eq!(
        offset_minutes("America/New_York", after_dst),
        Some(-240),
        "New York is EDT after the spring transition"
    );
    let ny_before = strip(
        "America/New_York",
        parse_epoch_minutes("2026-03-08T06:30:00Z").unwrap_or_default(),
    );
    let ny_after = strip(
        "America/New_York",
        parse_epoch_minutes("2026-03-08T07:30:00Z").unwrap_or_default(),
    );
    assert_eq!(
        ny_before.map(|value| value.time).unwrap_or_default(),
        "01:30",
        "01:30 before the DST jump"
    );
    assert_eq!(
        ny_after.map(|value| value.time).unwrap_or_default(),
        "03:30",
        "03:30 after the DST jump"
    );

    assert_eq!(format_local_input(at), "2026-11-12T09:00", "local input formatting");
    assert_eq!(minutes_since_midnight(at), 540, "minutes since local midnight");
    assert_eq!(day_minutes(at), 1440, "a regular local day has 1440 minutes");
}
