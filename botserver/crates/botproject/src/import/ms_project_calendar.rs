//! #3726 / #4277 — MS Project calendars carry the working week, split or
//! overnight working times, exceptions (shutdowns and exceptional working
//! days) and base-calendar inheritance. The project keeps the selected
//! calendar as its primary calendar and stores every source calendar so task
//! and resource calendar identities round-trip through save and export.

use super::*;
use chrono::Datelike;
use std::collections::BTreeMap;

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
pub(super) struct MsProjectExceptionPeriod {
    #[serde(rename = "FromDate", default)]
    pub from_date: Option<String>,
    #[serde(rename = "ToDate", default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub(super) struct MsProjectException {
    #[serde(rename = "Name", default)]
    pub name: Option<String>,
    #[serde(rename = "TimePeriod", default)]
    pub time_period: Option<MsProjectExceptionPeriod>,
    #[serde(rename = "DayWorking", default)]
    pub day_working: Option<i32>,
    #[serde(rename = "WorkingTimes", default)]
    pub working_times: Option<MsProjectWorkingTimes>,
}

/// What the importer can and cannot take from the source calendars.
#[derive(Debug, Clone)]
pub(super) struct CalendarSummary {
    pub uid: Option<i32>,
    pub name: Option<String>,
    pub hours_per_day: f32,
    pub working_days: Vec<Weekday>,
    /// Exceptions that carried no usable date range and had to be dropped.
    pub exception_count: u32,
    /// Calendars other than the selected one that could not be stored.
    pub other_calendars: Vec<String>,
    /// Resource calendars that could not be stored.
    pub resource_calendars: usize,
    /// #4277 — explicit split-shift/overnight working windows for the selected
    /// calendar (inherited from its base calendar when not declared).
    pub working_windows: Vec<WorkingWindow>,
    /// #4277 — resolved shutdowns and exceptional working days.
    pub exceptions: Vec<CalendarException>,
    /// #4277 — every source calendar preserved with its identity and rules.
    pub calendars: Vec<CalendarDefinition>,
    /// The calendar's working times did not match `HoursPerDay`.
    pub hours_mismatch: Option<(f32, f32)>,
    /// A working weekday is shorter than the project's hours per day.
    pub partial_week: bool,
    /// P04 — the source declared no calendar hours; 8 hours/day was assumed.
    pub default_hours_assumed: bool,
    /// P04 — the referenced/selected calendar was missing from the file.
    pub calendar_missing: bool,
}

#[derive(Debug, Clone, Default)]
struct WeekDaySpec {
    working: bool,
    hours: Option<f32>,
    windows: Vec<WorkingWindow>,
}

fn weekday_index(day: Weekday) -> usize {
    match day {
        Weekday::Monday => 0,
        Weekday::Tuesday => 1,
        Weekday::Wednesday => 2,
        Weekday::Thursday => 3,
        Weekday::Friday => 4,
        Weekday::Saturday => 5,
        Weekday::Sunday => 6,
    }
}

fn weekday_from_index(index: usize) -> Weekday {
    match index {
        0 => Weekday::Monday,
        1 => Weekday::Tuesday,
        2 => Weekday::Wednesday,
        3 => Weekday::Thursday,
        4 => Weekday::Friday,
        5 => Weekday::Saturday,
        _ => Weekday::Sunday,
    }
}

fn date_weekday(date: chrono::NaiveDate) -> Weekday {
    weekday_from_ms_i(date.weekday())
}

impl CalendarSummary {
    pub(super) fn from_project(
        declared_hours: Option<f32>,
        calendar_uid: Option<i32>,
        calendars: Option<&MsProjectCalendars>,
        resource_calendar_uids: &[i32],
        source_plan_id: Option<&str>,
    ) -> Self {
        let list = calendars.map(|c| c.calendar.as_slice()).unwrap_or(&[]);
        let selected = select_calendar(list, calendar_uid);
        let specs = selected
            .map(|calendar| resolve_week_specs(list, calendar, 0))
            .unwrap_or_else(default_week_specs);
        let calendar_hours = specs
            .iter()
            .flatten()
            .filter_map(|spec| spec.hours)
            .find(|hours| *hours > 0.0);
        let declared = declared_hours.filter(|hours| hours.is_finite() && *hours > 0.0);
        let default_hours_assumed = declared.is_none() && calendar_hours.is_none();
        let calendar_missing = calendar_uid.is_some() && selected.is_none();
        let hours_per_day = declared.or(calendar_hours).unwrap_or(8.0);
        let mismatch = match (declared, calendar_hours) {
            (Some(declared), Some(calendar)) if (declared - calendar).abs() > 0.05 => {
                Some((declared, calendar))
            }
            _ => None,
        };
        let mut working_days = Vec::new();
        let mut working_windows = Vec::new();
        for (index, spec) in specs.iter().enumerate() {
            let Some(spec) = spec else { continue };
            if spec.working {
                let weekday = weekday_from_index(index);
                working_days.push(weekday);
                working_windows.extend(spec.windows.iter().cloned());
            }
        }
        let mut lost_exceptions = 0_u32;
        let exceptions = selected
            .map(|calendar| resolve_exceptions(list, calendar, 0, &mut lost_exceptions))
            .unwrap_or_default();
        let selected_uid = selected.map(|calendar| calendar.uid);
        let stored_calendars = list
            .iter()
            .enumerate()
            .map(|(index, calendar)| {
                calendar_definition(list, calendar, source_plan_id, index as u32)
            })
            .collect::<Vec<_>>();
        let stored_uids: Vec<i32> = stored_calendars
            .iter()
            .filter_map(|calendar| calendar.uid)
            .collect();
        // Resource calendars are preserved when their UID is in the stored set.
        let resource_calendars = resource_calendar_uids
            .iter()
            .filter(|uid| !stored_uids.contains(uid))
            .count();
        let other_calendars = if stored_calendars.len() >= list.len() {
            Vec::new()
        } else {
            list.iter()
                .filter(|calendar| Some(calendar.uid) != selected_uid)
                .map(|calendar| {
                    calendar
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("UID {}", calendar.uid))
                })
                .collect()
        };
        Self {
            uid: selected_uid,
            name: selected.and_then(|calendar| calendar.name.clone()),
            hours_per_day,
            working_days,
            working_windows,
            exceptions,
            calendars: stored_calendars,
            exception_count: lost_exceptions,
            other_calendars,
            resource_calendars,
            hours_mismatch: mismatch,
            partial_week: false,
            default_hours_assumed,
            calendar_missing,
        }
    }
}

fn default_week_specs() -> [Option<WeekDaySpec>; 7] {
    std::array::from_fn(|index| {
        if index < 5 {
            Some(WeekDaySpec {
                working: true,
                hours: None,
                windows: Vec::new(),
            })
        } else {
            None
        }
    })
}

fn parse_working_windows(
    times: Option<&MsProjectWorkingTimes>,
    weekday: Weekday,
) -> Vec<WorkingWindow> {
    let Some(times) = times else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for span in &times.working_time {
        let Some(start) = span.from_time.as_deref().and_then(clock_minutes) else {
            continue;
        };
        let Some(raw_end) = span.to_time.as_deref().and_then(clock_minutes) else {
            continue;
        };
        if !(0..1440).contains(&start) {
            continue;
        }
        let end = if raw_end == 0 {
            1440
        } else if raw_end <= start {
            raw_end + 1440
        } else {
            raw_end
        };
        if end <= start || end > 2880 {
            continue;
        }
        windows.push(WorkingWindow {
            weekday,
            start_minute: start as u32,
            end_minute: end as u32,
        });
    }
    windows
}

fn resolve_week_specs(
    list: &[MsProjectCalendar],
    calendar: &MsProjectCalendar,
    depth: usize,
) -> [Option<WeekDaySpec>; 7] {
    let mut specs: [Option<WeekDaySpec>; 7] = std::array::from_fn(|_| None);
    if depth < 8 {
        if let Some(base) = resolve_base(list, calendar) {
            specs = resolve_week_specs(list, base, depth + 1);
        }
    }
    let Some(week) = &calendar.week_days else {
        return specs;
    };
    for day in &week.week_day {
        let Some(weekday) = day.day_type.and_then(weekday_from_ms) else {
            continue;
        };
        let explicitly_working = match day.day_working {
            Some(value) => value != 0,
            None => day.working_times.is_some(),
        };
        let windows = if explicitly_working {
            parse_working_windows(day.working_times.as_ref(), weekday)
        } else {
            Vec::new()
        };
        let hours = if !explicitly_working {
            Some(0.0)
        } else if windows.is_empty() {
            None
        } else {
            Some(
                windows
                    .iter()
                    .map(|window| window.duration_minutes())
                    .sum::<u32>() as f32
                    / 60.0,
            )
        };
        specs[weekday_index(weekday)] = Some(WeekDaySpec {
            working: explicitly_working,
            hours,
            windows,
        });
    }
    specs
}

fn resolve_exceptions(
    list: &[MsProjectCalendar],
    calendar: &MsProjectCalendar,
    depth: usize,
    lost: &mut u32,
) -> Vec<CalendarException> {
    let mut resolved: BTreeMap<chrono::NaiveDate, CalendarException> = BTreeMap::new();
    if depth < 8 {
        if let Some(base) = resolve_base(list, calendar) {
            for exception in resolve_exceptions(list, base, depth + 1, lost) {
                resolved.insert(exception.date, exception);
            }
        }
    }
    let Some(exceptions) = &calendar.exceptions else {
        return resolved.into_values().collect();
    };
    for exception in &exceptions.exception {
        let from = exception
            .time_period
            .as_ref()
            .and_then(|period| period.from_date.as_deref())
            .and_then(parse_ms_date);
        let Some(from) = from else {
            *lost = lost.saturating_add(1);
            continue;
        };
        let to = exception
            .time_period
            .as_ref()
            .and_then(|period| period.to_date.as_deref())
            .and_then(parse_ms_date)
            .filter(|to| *to >= from)
            .unwrap_or(from);
        let working = match exception.day_working {
            Some(value) => value != 0,
            None => exception.working_times.is_some(),
        };
        let mut date = from;
        for _ in 0..7320 {
            if date > to {
                break;
            }
            let windows = if working {
                parse_working_windows(exception.working_times.as_ref(), date_weekday(date))
            } else {
                Vec::new()
            };
            resolved.insert(
                date,
                CalendarException {
                    date,
                    working,
                    windows,
                    name: exception.name.clone(),
                },
            );
            date = match date.succ_opt() {
                Some(next) => next,
                None => break,
            };
        }
    }
    resolved.into_values().collect()
}

fn calendar_definition(
    list: &[MsProjectCalendar],
    calendar: &MsProjectCalendar,
    source_plan_id: Option<&str>,
    sibling_order: u32,
) -> CalendarDefinition {
    let specs = resolve_week_specs(list, calendar, 0);
    let mut working_days = Vec::new();
    let mut working_windows = Vec::new();
    for (index, spec) in specs.iter().enumerate() {
        let Some(spec) = spec else { continue };
        if spec.working {
            working_days.push(weekday_from_index(index));
            working_windows.extend(spec.windows.iter().cloned());
        }
    }
    let mut lost = 0_u32;
    let exceptions = resolve_exceptions(list, calendar, 0, &mut lost);
    let _ = lost;
    CalendarDefinition {
        uid: Some(calendar.uid),
        name: calendar.name.clone(),
        working_days,
        working_windows,
        exceptions,
        source: SourceIdentity {
            source_plan_id: source_plan_id.map(str::to_string),
            source_uid: Some(i64::from(calendar.uid)),
            sibling_order: Some(sibling_order),
        },
    }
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

fn weekday_from_ms_i(weekday: chrono::Weekday) -> Weekday {
    use chrono::Weekday as W;
    match weekday {
        W::Mon => Weekday::Monday,
        W::Tue => Weekday::Tuesday,
        W::Wed => Weekday::Wednesday,
        W::Thu => Weekday::Thursday,
        W::Fri => Weekday::Friday,
        W::Sat => Weekday::Saturday,
        W::Sun => Weekday::Sunday,
    }
}
