//! #3726 — MS Project calendars carry the working week, the working hours per
//! day and the exception list. The project model stores a weekday list and
//! `hours_per_day`, so the *project* calendar can round-trip; other calendars
//! and exception days cannot and are disclosed by the importer instead of
//! being silently flattened into eight-hour days.

use super::*;

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectCalendars {
    #[serde(rename = "Calendar", default)]
    pub calendar: Vec<MsProjectCalendar>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectCalendar {
    #[serde(rename = "UID", default)]
    pub uid: i32,
    #[serde(rename = "Name", default)]
    pub name: Option<String>,
    #[serde(rename = "IsBaseCalendar", default)]
    pub is_base_calendar: Option<i32>,
    #[serde(rename = "BaseCalendarUID", default)]
    pub base_calendar_uid: Option<i32>,
    #[serde(rename = "WeekDays", default)]
    pub week_days: Option<MsProjectWeekDays>,
    #[serde(rename = "Exceptions", default)]
    pub exceptions: Option<MsProjectExceptions>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectWeekDays {
    #[serde(rename = "WeekDay", default)]
    pub week_day: Vec<MsProjectWeekDay>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectWeekDay {
    /// MS Project: 1=Sunday … 7=Saturday.
    #[serde(rename = "DayType", default)]
    pub day_type: Option<i32>,
    /// MS Project writes `1`/`0` here, not `true`/`false`.
    #[serde(rename = "DayWorking", default)]
    pub day_working: Option<i32>,
    #[serde(rename = "WorkingTimes", default)]
    pub working_times: Option<MsProjectWorkingTimes>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectWorkingTimes {
    #[serde(rename = "WorkingTime", default)]
    pub working_time: Vec<MsProjectWorkingTime>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectWorkingTime {
    #[serde(rename = "FromTime", default)]
    pub from_time: Option<String>,
    #[serde(rename = "ToTime", default)]
    pub to_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectExceptions {
    #[serde(rename = "Exception", default)]
    pub exception: Vec<MsProjectException>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectException {
    #[serde(rename = "Name", default)]
    pub name: Option<String>,
}

/// What the importer can and cannot take from the source calendars.
#[derive(Debug, Clone)]
pub(super) struct CalendarSummary {
    pub uid: Option<i32>,
    pub name: Option<String>,
    pub hours_per_day: f32,
    pub working_days: Vec<Weekday>,
    /// The selected calendar had exceptions (holidays / half days).
    pub exception_count: u32,
    /// Calendars other than the selected one (base or resource calendars).
    pub other_calendars: Vec<String>,
    /// Resources pointing at a calendar other than the project calendar.
    pub resource_calendars: usize,
    /// #4277 — explicit split-shift/overnight working windows for the selected
    /// calendar (inherited from its base calendar when not declared).
    pub working_windows: Vec<WorkingWindow>,
    /// The calendar's working times did not match `HoursPerDay`.
    pub hours_mismatch: Option<(f32, f32)>,
    /// A working weekday is shorter than the project's hours per day.
    pub partial_week: bool,
}

impl CalendarSummary {
    pub(super) fn from_project(
        declared_hours: Option<f32>,
        calendar_uid: Option<i32>,
        calendars: Option<&MsProjectCalendars>,
        resource_calendar_uids: &[i32],
    ) -> Self {
        let list = calendars.map(|c| c.calendar.as_slice()).unwrap_or(&[]);
        let selected = select_calendar(list, calendar_uid);
        let week = selected
            .map(|calendar| resolve_week_days(list, calendar))
            .unwrap_or_default();
        let calendar_hours = week
            .iter()
            .filter_map(|(_, hours)| *hours)
            .find(|hours| *hours > 0.0);
        let declared = declared_hours.filter(|hours| hours.is_finite() && *hours > 0.0);
        let hours_per_day = declared.or(calendar_hours).unwrap_or(8.0);
        let mismatch = match (declared, calendar_hours) {
            (Some(declared), Some(calendar)) if (declared - calendar).abs() > 0.05 => {
                Some((declared, calendar))
            }
            _ => None,
        };
        let working_days = week
            .iter()
            .filter(|(_, hours)| hours.map(|h| h > 0.0).unwrap_or(true))
            .map(|(day, _)| *day)
            .collect::<Vec<_>>();
        let working_days = if working_days.is_empty() {
            default_working_days()
        } else {
            working_days
        };
        let partial_week = week.iter().any(|(_, hours)| {
            hours
                .map(|h| h > 0.0 && h + 0.05 < hours_per_day)
                .unwrap_or(false)
        });
        let exception_count = selected
            .map(|calendar| {
                let own = calendar
                    .exceptions
                    .as_ref()
                    .map(|e| e.exception.len())
                    .unwrap_or(0);
                own + resolve_base(list, calendar)
                    .and_then(|base| base.exceptions.as_ref())
                    .map(|e| e.exception.len())
                    .unwrap_or(0)
            })
            .unwrap_or(0) as u32;
        let selected_uid = selected.map(|calendar| calendar.uid);
        let other_calendars = list
            .iter()
            .filter(|calendar| Some(calendar.uid) != selected_uid)
            .map(|calendar| {
                calendar
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("UID {}", calendar.uid))
            })
            .collect::<Vec<_>>();
        let resource_calendars = resource_calendar_uids
            .iter()
            .filter(|uid| Some(**uid) != selected_uid)
            .count();
        let working_windows = selected
            .map(|calendar| resolve_working_windows(list, calendar))
            .unwrap_or_default();
        Self {
            uid: selected_uid,
            name: selected.and_then(|calendar| calendar.name.clone()),
            hours_per_day,
            working_days,
            working_windows,
            exception_count,
            other_calendars,
            resource_calendars,
            hours_mismatch: mismatch,
            partial_week,
        }
    }
}

fn resolve_working_windows(
    list: &[MsProjectCalendar],
    calendar: &MsProjectCalendar,
) -> Vec<WorkingWindow> {
    let own = calendar
        .week_days
        .as_ref()
        .map(|week| &week.week_day[..])
        .unwrap_or(&[]);
    if own.is_empty() {
        return resolve_base(list, calendar)
            .map(|base| resolve_working_windows(list, base))
            .unwrap_or_default();
    }
    let mut windows = Vec::new();
    for day in own {
        let Some(weekday) = day.day_type.and_then(weekday_from_ms) else {
            continue;
        };
        let explicitly_working = match day.day_working {
            Some(value) => value != 0,
            None => day.working_times.is_some(),
        };
        if !explicitly_working {
            continue;
        }
        if let Some(times) = &day.working_times {
            for span in &times.working_time {
                let from = span.from_time.as_deref().and_then(clock_minutes);
                let to = span.to_time.as_deref().and_then(clock_minutes);
                if let (Some(start), Some(raw_end)) = (from, to) {
                    if start < 0 || start >= 1440 || raw_end <= start && raw_end != 0 {
                        continue;
                    }
                    let end = if raw_end == 0 { 1440 } else { raw_end };
                    windows.push(WorkingWindow {
                        weekday,
                        start_minute: start as u32,
                        end_minute: end as u32,
                    });
                }
            }
        }
    }
    windows
}

fn select_calendar<'a>(
    list: &'a [MsProjectCalendar],
    calendar_uid: Option<i32>,
) -> Option<&'a MsProjectCalendar> {
    if let Some(uid) = calendar_uid {
        if let Some(found) = list.iter().find(|calendar| calendar.uid == uid) {
            return Some(found);
        }
    }
    list.iter()
        .find(|calendar| calendar.is_base_calendar.unwrap_or(0) == 1)
        .or_else(|| list.first())
}

fn resolve_base<'a>(
    list: &'a [MsProjectCalendar],
    calendar: &'a MsProjectCalendar,
) -> Option<&'a MsProjectCalendar> {
    let base_uid = calendar.base_calendar_uid?;
    if base_uid < 0 || base_uid == calendar.uid {
        return None;
    }
    list.iter().find(|candidate| candidate.uid == base_uid)
}

/// Resolved `(weekday, working hours or None when not declared)` pairs. A
/// calendar without its own week days inherits them from `BaseCalendarUID`.
fn resolve_week_days(
    list: &[MsProjectCalendar],
    calendar: &MsProjectCalendar,
) -> Vec<(Weekday, Option<f32>)> {
    let own = calendar
        .week_days
        .as_ref()
        .map(|week| &week.week_day[..])
        .unwrap_or(&[]);
    if own.is_empty() {
        return resolve_base(list, calendar)
            .map(|base| resolve_week_days(list, base))
            .unwrap_or_default();
    }
    own.iter()
        .filter_map(|day| {
            day.day_type
                .and_then(weekday_from_ms)
                .map(|weekday| (weekday, day))
        })
        .map(|(weekday, day)| (weekday, working_hours(day)))
        .collect()
}

fn working_hours(day: &MsProjectWeekDay) -> Option<f32> {
    let explicitly_working = match day.day_working {
        Some(value) => value != 0,
        None => day.working_times.is_some(),
    };
    if !explicitly_working {
        return Some(0.0);
    }
    let minutes: i64 = day
        .working_times
        .as_ref()
        .map(|times| {
            times
                .working_time
                .iter()
                .map(|span| {
                    let from = span.from_time.as_deref().and_then(clock_minutes);
                    let to = span.to_time.as_deref().and_then(clock_minutes);
                    match (from, to) {
                        (Some(from), Some(to)) if to > from => to - from,
                        _ => 0,
                    }
                })
                .sum()
        })
        .unwrap_or(0);
    if minutes > 0 {
        Some(minutes as f32 / 60.0)
    } else {
        None
    }
}

fn clock_minutes(text: &str) -> Option<i64> {
    let mut parts = text.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next().unwrap_or("0").parse().ok()?;
    Some(hours * 60 + minutes)
}

fn weekday_from_ms(day_type: i32) -> Option<Weekday> {
    match day_type {
        1 => Some(Weekday::Sunday),
        2 => Some(Weekday::Monday),
        3 => Some(Weekday::Tuesday),
        4 => Some(Weekday::Wednesday),
        5 => Some(Weekday::Thursday),
        6 => Some(Weekday::Friday),
        7 => Some(Weekday::Saturday),
        _ => None,
    }
}

fn default_working_days() -> Vec<Weekday> {
    vec![
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ]
}
