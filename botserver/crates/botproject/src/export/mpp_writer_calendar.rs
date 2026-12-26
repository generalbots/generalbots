//! Calendar mapping for the native MPP14 candidate writer.

use std::collections::{BTreeMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use alterion_mpp_parser::{Calendar, CalendarDay, CalendarException as MppException, Shift};

use crate::types::*;

pub(super) struct CalendarSet {
    pub calendars: Vec<Calendar>,
    pub project_uid: u32,
    pub project_name: String,
    resource_uid_map: BTreeMap<Uuid, u32>,
}

impl CalendarSet {
    pub(super) fn resource_calendar_uid(&self, resource: &Resource) -> u32 {
        self.resource_uid_map
            .get(&resource.id)
            .copied()
            .unwrap_or(self.project_uid)
    }
}

const ALL_WEEKDAYS: [Weekday; 7] = [
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
];

fn weekday_index(weekday: Weekday) -> usize {
    match weekday {
        Weekday::Sunday => 0,
        Weekday::Monday => 1,
        Weekday::Tuesday => 2,
        Weekday::Wednesday => 3,
        Weekday::Thursday => 4,
        Weekday::Friday => 5,
        Weekday::Saturday => 6,
    }
}

fn default_shifts() -> Vec<Shift> {
    vec![
        Shift {
            start_minutes: 8 * 60,
            end_minutes: 12 * 60,
        },
        Shift {
            start_minutes: 13 * 60,
            end_minutes: 17 * 60,
        },
    ]
}

fn shifts_for_weekday(
    windows: &[WorkingWindow],
    weekday: Weekday,
) -> Result<Vec<Shift>, String> {
    let mut shifts = Vec::new();
    for window in windows.iter().filter(|window| window.weekday == weekday) {
        if window.start_minute >= 1440
            || window.end_minute <= window.start_minute
            || window.end_minute > 1440
        {
            return Err(format!(
                "working window on {:?} from {} to {} is not within one day",
                weekday, window.start_minute, window.end_minute
            ));
        }
        shifts.push(Shift {
            start_minutes: window.start_minute,
            end_minutes: window.end_minute,
        });
    }
    shifts.sort_by_key(|shift| shift.start_minutes);
    shifts.dedup();
    if shifts.len() > 5 {
        return Err(format!(
            "{weekday:?} has {} working windows; Microsoft Project stores at most 5",
            shifts.len()
        ));
    }
    Ok(shifts)
}

pub(super) fn calendar_days(
    working_days: &[Weekday],
    windows: &[WorkingWindow],
) -> Result<[CalendarDay; 7], String> {
    let effective_working: Vec<Weekday> = if working_days.is_empty() {
        vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
        ]
    } else {
        working_days.to_vec()
    };
    let mut days = std::array::from_fn(|_| CalendarDay::NonWorking);
    for weekday in ALL_WEEKDAYS {
        let index = weekday_index(weekday);
        let shifts = shifts_for_weekday(windows, weekday)?;
        if !shifts.is_empty() {
            days[index] = CalendarDay::Working(shifts);
        } else if effective_working.contains(&weekday) {
            days[index] = CalendarDay::Working(default_shifts());
        }
    }
    Ok(days)
}

fn exception_shifts(
    exception: &CalendarException,
    weekday: Weekday,
) -> Result<Vec<Shift>, String> {
    if !exception.working {
        return Ok(Vec::new());
    }
    let shifts = shifts_for_weekday(&exception.windows, weekday)?;
    if shifts.is_empty() {
        Ok(default_shifts())
    } else {
        Ok(shifts)
    }
}

fn exceptions_for(
    holidays: &[NaiveDate],
    exceptions: &[CalendarException],
) -> Result<Vec<MppException>, String> {
    let mut by_date: BTreeMap<NaiveDate, MppException> = BTreeMap::new();
    for date in holidays {
        by_date.insert(
            *date,
            MppException {
                name: Some("Holiday".to_string()),
                from: *date,
                to: *date,
                shifts: Vec::new(),
            },
        );
    }
    for exception in exceptions {
        let shifts = exception_shifts(exception, weekday_of(exception.date))?;
        by_date.insert(
            exception.date,
            MppException {
                name: exception.name.clone(),
                from: exception.date,
                to: exception.date,
                shifts,
            },
        );
    }
    Ok(by_date.into_values().collect())
}

fn weekday_of(date: NaiveDate) -> Weekday {
    match chrono::Datelike::weekday(&date) {
        chrono::Weekday::Mon => Weekday::Monday,
        chrono::Weekday::Tue => Weekday::Tuesday,
        chrono::Weekday::Wed => Weekday::Wednesday,
        chrono::Weekday::Thu => Weekday::Thursday,
        chrono::Weekday::Fri => Weekday::Friday,
        chrono::Weekday::Sat => Weekday::Saturday,
        chrono::Weekday::Sun => Weekday::Sunday,
    }
}

fn next_uid(used: &mut HashSet<u32>) -> u32 {
    let mut candidate = 1u32;
    while !used.insert(candidate) {
        candidate = candidate.saturating_add(1);
    }
    candidate
}

pub(super) fn build_calendar_set(
    project: &Project,
    resources: &[Resource],
    resource_uids: &BTreeMap<Uuid, u32>,
) -> Result<CalendarSet, String> {
    let settings = &project.settings;
    let declared_uid = settings
        .source_calendar_uid
        .and_then(|uid| u32::try_from(uid).ok())
        .filter(|uid| *uid > 0)
        .unwrap_or(1);
    let project_name = settings
        .source_calendar_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Standard")
        .to_string();
    let mut used = HashSet::new();
    used.insert(declared_uid);
    let mut source_uid_map = BTreeMap::new();
    if let Some(raw) = settings.source_calendar_uid {
        source_uid_map.insert(raw, declared_uid);
    }
    let mut calendars = vec![Calendar {
        uid: declared_uid,
        name: Some(project_name.clone()),
        base_uid: None,
        resource_uid: None,
        days: calendar_days(&settings.working_days, &settings.working_windows)?,
        exceptions: exceptions_for(&settings.holidays, &settings.calendar_exceptions)?,
        work_weeks: Vec::new(),
    }];
    for definition in &settings.calendars {
        let raw_uid = definition.uid.filter(|uid| *uid > 0);
        let uid = match raw_uid.and_then(|raw| u32::try_from(raw).ok()) {
            Some(candidate) if used.insert(candidate) => candidate,
            _ => next_uid(&mut used),
        };
        if let Some(raw) = raw_uid {
            source_uid_map.entry(raw).or_insert(uid);
        }
        let working_days = if definition.working_days.is_empty() && definition.working_windows.is_empty()
        {
            settings.working_days.clone()
        } else {
            definition.working_days.clone()
        };
        calendars.push(Calendar {
            uid,
            name: definition
                .name
                .clone()
                .or_else(|| Some(format!("Calendar {uid}"))),
            base_uid: None,
            resource_uid: None,
            days: calendar_days(&working_days, &definition.working_windows)?,
            exceptions: exceptions_for(&[], &definition.exceptions)?,
            work_weeks: Vec::new(),
        });
    }
    let mut resource_uid_map = BTreeMap::new();
    for resource in resources {
        let Some(source_uid) = resource.meta.calendar_uid.filter(|uid| *uid > 0) else {
            continue;
        };
        let Some(&resource_uid) = resource_uids.get(&resource.id) else {
            continue;
        };
        let base_uid = source_uid_map
            .get(&source_uid)
            .copied()
            .unwrap_or(declared_uid);
        let uid = next_uid(&mut used);
        let base_name = calendars
            .iter()
            .find(|calendar| calendar.uid == base_uid)
            .and_then(|calendar| calendar.name.clone());
        calendars.push(Calendar {
            uid,
            name: Some(format!(
                "{} - {}",
                base_name.unwrap_or_else(|| project_name.clone()),
                resource.name
            )),
            base_uid: Some(base_uid),
            resource_uid: Some(resource_uid),
            days: std::array::from_fn(|_| CalendarDay::Default),
            exceptions: Vec::new(),
            work_weeks: Vec::new(),
        });
        resource_uid_map.insert(resource.id, uid);
    }
    Ok(CalendarSet {
        calendars,
        project_uid: declared_uid,
        project_name,
        resource_uid_map,
    })
}

pub(super) fn resource_calendar_uid(set: &CalendarSet, resource: &Resource) -> u32 {
    set.resource_calendar_uid(resource)
}
