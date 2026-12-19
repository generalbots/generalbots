pub const MINUTE_MS: i64 = 60_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;

pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

pub fn weekday_from_days(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

pub fn weekday_of(year: i64, month: u32, day: u32) -> i64 {
    weekday_from_days(days_from_civil(year, month, day))
}

pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

pub fn add_days(year: i64, month: u32, day: u32, delta: i64) -> (i64, u32, u32) {
    let days = days_from_civil(year, month, day) + delta;
    civil_from_days(days)
}

pub fn parse_ymd(value: &str) -> Option<(i64, u32, u32)> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i64>().ok()?;
    let month = parts[1].parse::<u32>().ok()?;
    let day = parts[2].parse::<u32>().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

pub fn parse_hm(value: &str) -> Option<(u32, u32)> {
    let mut parts = value.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || hour > 23 || minute > 59 {
        return None;
    }
    Some((hour, minute))
}

pub fn parse_iso_ms(value: &str) -> Option<i64> {
    let text = value.trim();
    if text.len() < 16 {
        return None;
    }
    let bytes = text.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    let year = text.get(0..4)?.parse::<i64>().ok()?;
    let month = text.get(5..7)?.parse::<u32>().ok()?;
    let day = text.get(8..10)?.parse::<u32>().ok()?;
    let hour = text.get(11..13)?.parse::<u32>().ok()?;
    let minute = text.get(14..16)?.parse::<u32>().ok()?;
    let second = if text.len() >= 19 && bytes[16] == b':' {
        text.get(17..19)?.parse::<u32>().ok()?
    } else {
        0
    };
    let millis = if text.len() >= 20 && bytes[19] == b'.' {
        let digits = match text.get(20..) {
            Some(rest) => rest,
            None => "",
        };
        let cut: String = digits.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        let padded = format!("{cut:0<3}");
        padded.get(0..3)?.parse::<u32>().ok()?
    } else {
        0
    };
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * DAY_MS + hour as i64 * HOUR_MS + minute as i64 * MINUTE_MS
        + second as i64 * 1000 + millis as i64)
}

pub fn format_iso_ms(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / HOUR_MS;
    let minute = (rem % HOUR_MS) / MINUTE_MS;
    let second = (rem % MINUTE_MS) / 1000;
    let millis = rem % 1000;
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"
    )
}

fn nth_weekday_day(year: i64, month: u32, weekday: i64, nth: i64) -> u32 {
    let first = weekday_of(year, month, 1);
    let offset = (weekday - first).rem_euclid(7);
    (1 + offset + (nth - 1) * 7) as u32
}

fn new_york_offset_minutes(utc_ms: i64) -> i64 {
    let days = utc_ms.div_euclid(DAY_MS);
    let (year, _, _) = civil_from_days(days);
    let second_sunday = nth_weekday_day(year, 3, 0, 2);
    let first_sunday_nov = nth_weekday_day(year, 11, 0, 1);
    let dst_start = days_from_civil(year, 3, second_sunday) * DAY_MS + 7 * HOUR_MS;
    let dst_end = days_from_civil(year, 11, first_sunday_nov) * DAY_MS + 6 * HOUR_MS;
    if utc_ms >= dst_start && utc_ms < dst_end {
        -240
    } else {
        -300
    }
}

pub fn zone_offset_minutes(utc_ms: i64, timezone: Option<&str>) -> i64 {
    match timezone {
        Some("America/New_York") => new_york_offset_minutes(utc_ms),
        Some("UTC") | None => 0,
        Some(_) => 0,
    }
}

fn solve_wall(
    target: i64,
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    timezone: &str,
) -> Option<i64> {
    let mut stamp = target;
    for _ in 0..5 {
        let offset = zone_offset_minutes(stamp, Some(timezone));
        let next = target - offset * MINUTE_MS;
        if next == stamp {
            break;
        }
        stamp = next;
    }
    let offset = zone_offset_minutes(stamp, Some(timezone));
    let local_days = (stamp + offset * MINUTE_MS).div_euclid(DAY_MS);
    let (ly, lm, ld) = civil_from_days(local_days);
    let rem = (stamp + offset * MINUTE_MS).rem_euclid(DAY_MS);
    let lh = rem / HOUR_MS;
    let lmi = (rem % HOUR_MS) / MINUTE_MS;
    if ly == year && lm == month && ld == day && lh == hour as i64 && lmi == minute as i64 {
        Some(stamp)
    } else {
        None
    }
}

pub fn wall_to_utc_ms(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    timezone: &str,
) -> (i64, bool) {
    let target = days_from_civil(year, month, day) * DAY_MS
        + hour as i64 * HOUR_MS
        + minute as i64 * MINUTE_MS;
    if timezone == "UTC" {
        return (target, false);
    }
    if let Some(found) = solve_wall(target, year, month, day, hour, minute, timezone) {
        return (found, false);
    }
    for add in 1..=3 {
        let shifted = target + add * HOUR_MS;
        if let Some(found) = solve_wall(shifted, year, month, day, hour, minute, timezone) {
            return (found, true);
        }
        let shifted_hour = hour + add as u32;
        let shifted_target = days_from_civil(year, month, day) * DAY_MS
            + shifted_hour as i64 * HOUR_MS
            + minute as i64 * MINUTE_MS;
        if let Some(found) =
            solve_wall_of_local(shifted_target, year, month, day, shifted_hour, minute, timezone)
        {
            return (found, true);
        }
    }
    (target, true)
}

fn solve_wall_of_local(
    target: i64,
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    timezone: &str,
) -> Option<i64> {
    let mut stamp = target;
    for _ in 0..5 {
        let offset = zone_offset_minutes(stamp, Some(timezone));
        let next = target - offset * MINUTE_MS;
        if next == stamp {
            break;
        }
        stamp = next;
    }
    let offset = zone_offset_minutes(stamp, Some(timezone));
    let local = stamp + offset * MINUTE_MS;
    let expected = days_from_civil(year, month, day) * DAY_MS
        + hour as i64 * HOUR_MS
        + minute as i64 * MINUTE_MS;
    if local == expected {
        Some(stamp)
    } else {
        None
    }
}
