use super::date_time::{
    add_days, days_from_civil, days_in_month, format_iso_ms, parse_hm, parse_iso_ms, parse_ymd,
    wall_to_utc_ms, weekday_of, DAY_MS,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, VecDeque};

#[derive(Clone, Debug)]
pub struct Schedule {
    pub repeat: String,
    pub start_date: String,
    pub time: String,
    pub timezone: String,
    pub weekday: Option<i64>,
    pub monthday: Option<i64>,
    pub end: String,
    pub count: i64,
    pub end_date: String,
}

impl Schedule {
    pub fn new(repeat: &str, start_date: &str, time: &str, timezone: &str) -> Self {
        Self {
            repeat: repeat.to_string(),
            start_date: start_date.to_string(),
            time: time.to_string(),
            timezone: timezone.to_string(),
            weekday: None,
            monthday: None,
            end: "never".to_string(),
            count: 1,
            end_date: String::new(),
        }
    }

    fn normalise(&self) -> Schedule {
        let mut schedule = self.clone();
        if schedule.timezone.is_empty() {
            schedule.timezone = "UTC".to_string();
        }
        if !matches!(schedule.repeat.as_str(), "daily" | "weekly" | "monthly") {
            schedule.repeat = "none".to_string();
        }
        let start = match parse_ymd(&schedule.start_date) {
            Some(parts) => parts,
            None => (1970, 1, 1),
        };
        schedule.start_date = format!("{:04}-{:02}-{:02}", start.0, start.1, start.2);
        let (hour, minute) = match parse_hm(&schedule.time) {
            Some(parts) => parts,
            None => (9, 0),
        };
        schedule.time = format!("{hour:02}:{minute:02}");
        let weekday = match schedule.weekday {
            Some(value) => value.rem_euclid(7),
            None => weekday_of(start.0, start.1, start.2),
        };
        schedule.weekday = Some(weekday);
        let monthday = match schedule.monthday {
            Some(value) => value,
            None => start.2 as i64,
        };
        schedule.monthday = Some(monthday.clamp(1, 31));
        if !matches!(schedule.end.as_str(), "never" | "until" | "count") {
            schedule.end = "never".to_string();
        }
        schedule.count = schedule.count.clamp(1, 366);
        if parse_ymd(&schedule.end_date).is_none() {
            schedule.end_date.clear();
        }
        schedule
    }
}

#[derive(Clone, Debug, Default)]
pub struct Exception {
    pub skipped: bool,
    pub moved_to_utc: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Occurrence {
    pub original_start_utc: String,
    pub start_utc: String,
    pub local_date: String,
    pub local_time: String,
    pub timezone: String,
    pub weekday: i64,
    pub shifted: bool,
    pub moved: bool,
}

pub struct GenerateOptions {
    pub exceptions: HashMap<String, Exception>,
    pub from_utc: Option<i64>,
    pub horizon_days: i64,
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self {
            exceptions: HashMap::new(),
            from_utc: None,
            horizon_days: 366,
        }
    }
}

pub fn generate(schedule: &Schedule, limit: i64, options: &GenerateOptions) -> Vec<Occurrence> {
    let normalized = schedule.normalise();
    if normalized.repeat == "none" {
        return Vec::new();
    }
    let wanted = limit.max(1);
    let start = match parse_ymd(&normalized.start_date) {
        Some(parts) => parts,
        None => (1970, 1, 1),
    };
    let (clock_h, clock_m) = match parse_hm(&normalized.time) {
        Some(parts) => parts,
        None => (9, 0),
    };
    let horizon_days = if options.horizon_days > 0 {
        options.horizon_days
    } else {
        366
    };
    let end_count = if normalized.end == "count" {
        normalized.count
    } else {
        i64::MAX
    };
    let horizon_ms = days_from_civil(start.0, start.1, start.2) * DAY_MS + horizon_days * DAY_MS;
    let weekday = normalized.weekday.unwrap_or(0);
    let monthday = normalized.monthday.unwrap_or(1) as u32;
    let mut out = Vec::new();
    let mut sequence = 0i64;
    let mut cursor = start;
    let mut month_index = start.0 * 12 + (start.1 as i64 - 1);
    let mut guard = 0;
    while (out.len() as i64) < wanted && sequence < end_count && guard < 5000 {
        guard += 1;
        let candidate;
        if normalized.repeat == "daily" {
            candidate = cursor;
            cursor = add_days(cursor.0, cursor.1, cursor.2, 1);
        } else if normalized.repeat == "weekly" {
            while weekday_of(cursor.0, cursor.1, cursor.2) != weekday {
                cursor = add_days(cursor.0, cursor.1, cursor.2, 1);
            }
            candidate = cursor;
            cursor = add_days(cursor.0, cursor.1, cursor.2, 7);
        } else {
            let year = month_index.div_euclid(12);
            let month = (month_index.rem_euclid(12) + 1) as u32;
            month_index += 1;
            if monthday > days_in_month(year, month) {
                continue;
            }
            candidate = (year, month, monthday);
            if days_from_civil(candidate.0, candidate.1, candidate.2)
                < days_from_civil(start.0, start.1, start.2)
            {
                continue;
            }
        }
        let local_date = format!("{:04}-{:02}-{:02}", candidate.0, candidate.1, candidate.2);
        if normalized.end == "until"
            && !normalized.end_date.is_empty()
            && local_date > normalized.end_date
        {
            break;
        }
        if days_from_civil(candidate.0, candidate.1, candidate.2) * DAY_MS > horizon_ms {
            break;
        }
        let (instant_ms, shifted) = wall_to_utc_ms(
            candidate.0,
            candidate.1,
            candidate.2,
            clock_h,
            clock_m,
            &normalized.timezone,
        );
        let original_start_utc = format_iso_ms(instant_ms);
        sequence += 1;
        if let Some(from) = options.from_utc {
            if instant_ms < from {
                continue;
            }
        }
        let exception = options
            .exceptions
            .get(&original_start_utc)
            .or_else(|| options.exceptions.get(&local_date));
        if let Some(entry) = exception {
            if entry.skipped {
                continue;
            }
        }
        let mut start_utc = original_start_utc.clone();
        let mut moved = false;
        if let Some(entry) = exception {
            if let Some(moved_to) = &entry.moved_to_utc {
                moved = true;
                if let Some(parsed) = parse_iso_ms(moved_to) {
                    start_utc = format_iso_ms(parsed);
                } else {
                    start_utc = moved_to.clone();
                }
            }
        }
        out.push(Occurrence {
            original_start_utc,
            start_utc,
            local_date,
            local_time: normalized.time.clone(),
            timezone: normalized.timezone.clone(),
            weekday: weekday_of(candidate.0, candidate.1, candidate.2),
            shifted,
            moved,
        });
    }
    out
}

pub fn preview(
    schedule: &Schedule,
    exceptions: &HashMap<String, Exception>,
    count: i64,
    from_utc: Option<i64>,
    horizon_days: i64,
) -> Vec<Occurrence> {
    generate(
        schedule,
        count.max(1),
        &GenerateOptions {
            exceptions: exceptions.clone(),
            from_utc,
            horizon_days,
        },
    )
}

pub fn occurrence_key(series_id: &str, original_start_utc: &str) -> String {
    format!("{series_id}/{original_start_utc}")
}

pub fn describe_schedule(schedule: &Schedule) -> String {
    let normalized = schedule.normalise();
    if normalized.repeat == "none" {
        return "Does not repeat".to_string();
    }
    let names = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let mut rule = if normalized.repeat == "daily" {
        format!(
            "Repeats every day at {} ({}).",
            normalized.time, normalized.timezone
        )
    } else if normalized.repeat == "monthly" {
        format!(
            "Repeats on day {} of every month at {} ({}). Months without day {} are skipped.",
            normalized.monthday.unwrap_or(1),
            normalized.time,
            normalized.timezone,
            normalized.monthday.unwrap_or(1)
        )
    } else {
        let weekday = normalized.weekday.unwrap_or(0) as usize;
        let name = names.get(weekday).copied().unwrap_or("Monday");
        format!(
            "Repeats every {} at {} ({}).",
            name, normalized.time, normalized.timezone
        )
    };
    if normalized.end == "until" && !normalized.end_date.is_empty() {
        rule.push_str(&format!(" Ends on {}.", normalized.end_date));
    } else if normalized.end == "count" {
        rule.push_str(&format!(" Ends after {} occurrences.", normalized.count));
    } else {
        rule.push_str(" No end date.");
    }
    rule
}


#[path = "tasks_recurrence_part2.rs"]
mod tasks_recurrence_part2;
pub use tasks_recurrence_part2::*;
