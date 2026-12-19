//! #4290 — roster capacity, eligibility and interval expansion helpers.

use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use super::super::calendar::{add_days, WorkCalendar};
use super::super::types::*;

pub(super) fn normalize_token(value: &str) -> String {
    value.trim().to_lowercase()
}

pub(super) fn is_indivisible_marker(value: &str) -> bool {
    matches!(
        normalize_token(value).as_str(),
        "indivisible" | "indivisivel" | "indivisível" | "single_owner" | "whole"
    )
}

pub(super) fn task_is_indivisible(task: &PlanningTask) -> bool {
    let notes = task.notes.as_deref().unwrap_or("").to_lowercase();
    let note_marker = [
        "indivisible",
        "indivisivel",
        "indivisível",
        "nao pode ser dividido",
        "não pode ser dividido",
        "must not be split",
        "single owner",
    ]
    .iter()
    .any(|marker| notes.contains(marker));
    note_marker
        || task
            .required_disciplines
            .iter()
            .any(|value| is_indivisible_marker(value))
        || task
            .required_qualifications
            .iter()
            .any(|value| is_indivisible_marker(value))
}

pub(super) fn availability_allows(member: &RosterMember, date: NaiveDate) -> bool {
    if member.availability.is_empty() {
        return true;
    }
    member
        .availability
        .iter()
        .any(|range| date >= range.start && date <= range.end)
}

pub(super) fn is_absent(member: &RosterMember, date: NaiveDate) -> bool {
    member
        .absences
        .iter()
        .any(|range| date >= range.start && date <= range.end)
}

fn uses_private_availability(member: &RosterMember) -> bool {
    member.private_calendar && !member.availability.is_empty()
}

fn scheduled_on(member: &RosterMember, calendar: &WorkCalendar, date: NaiveDate) -> bool {
    if uses_private_availability(member) {
        availability_allows(member, date)
    } else {
        calendar.is_working(date)
    }
}

pub(super) fn gross_capacity(
    member: &RosterMember,
    calendar: &WorkCalendar,
    date: NaiveDate,
) -> f32 {
    if member.excluded
        || !member.capacity_percent.is_finite()
        || member.capacity_percent <= 0.0
    {
        return 0.0;
    }
    if is_absent(member, date) || !availability_allows(member, date) {
        return 0.0;
    }
    if !scheduled_on(member, calendar, date) {
        return 0.0;
    }
    let base_hours = member
        .hours_per_day
        .filter(|hours| hours.is_finite() && *hours > 0.0)
        .unwrap_or(calendar.hours_per_day);
    if !base_hours.is_finite() || base_hours <= 0.0 {
        return 0.0;
    }
    (base_hours * member.capacity_percent / 100.0).max(0.0)
}

pub(super) fn existing_booking_hours(
    member: &RosterMember,
    calendar: &WorkCalendar,
    date: NaiveDate,
) -> f32 {
    member
        .existing_bookings
        .iter()
        .filter(|booking| {
            date >= booking.start_date
                && date <= booking.end_date
                && scheduled_on(member, calendar, date)
        })
        .map(|booking| if booking.hours_per_day.is_finite() {
            booking.hours_per_day.max(0.0)
        } else {
            0.0
        })
        .sum()
}

/// Available hours for one ledger day: part-time capacity and private-calendar
/// availability are honored, then absences and existing bookings across
/// projects are removed. It never produces a negative number.
pub fn member_base_capacity(
    member: &RosterMember,
    calendar: &WorkCalendar,
    date: NaiveDate,
) -> f32 {
    let gross = gross_capacity(member, calendar, date);
    if gross <= 0.0 {
        return 0.0;
    }
    let booked = existing_booking_hours(member, calendar, date);
    (gross - booked).max(0.0)
}

/// Hard eligibility: explicit exclusions and required qualifications first,
/// then discipline/skill/role match. Missing or empty roster data never
/// matches a qualification and never invents a qualification.
pub fn member_qualifies(member: &RosterMember, task: &PlanningTask) -> bool {
    if member.excluded {
        return false;
    }
    if !task.required_qualifications.is_empty() {
        let has_all = task.required_qualifications.iter().all(|required| {
            let needle = normalize_token(required);
            !needle.is_empty()
                && !is_indivisible_marker(&needle)
                && member
                    .qualifications
                    .iter()
                    .chain(member.skills.iter())
                    .any(|token| normalize_token(token) == needle)
        });
        if !has_all {
            return false;
        }
    }
    let disciplines: Vec<String> = task
        .required_disciplines
        .iter()
        .map(|value| normalize_token(value))
        .filter(|value| !value.is_empty() && !is_indivisible_marker(value))
        .collect();
    if disciplines.is_empty() {
        return true;
    }
    let member_tokens: Vec<String> = member
        .skills
        .iter()
        .chain(member.qualifications.iter())
        .chain(std::iter::once(&member.role))
        .map(|value| normalize_token(value))
        .filter(|value| !value.is_empty())
        .collect();
    if member_tokens.is_empty() {
        return false;
    }
    disciplines.iter().any(|discipline| {
        member_tokens.iter().any(|token| {
            token == discipline
                || token.contains(discipline.as_str())
                || (token.len() >= 3 && discipline.contains(token.as_str()))
        })
    })
}

fn interval_contains_day(
    calendar: &WorkCalendar,
    member: Option<&RosterMember>,
    date: NaiveDate,
    single_day: bool,
) -> bool {
    if single_day || calendar.is_working(date) {
        return true;
    }
    member
        .map(|item| {
            item.private_calendar
                && !item.availability.is_empty()
                && availability_allows(item, date)
        })
        .unwrap_or(false)
}

/// Exact dates and daily hours represented by an assignment interval. An
/// interval spanning a weekend (Fri..Mon) contributes only on scheduled days,
/// while a single-day booking on a closed day stays visible so the zero
/// capacity day can surface the overload instead of hiding it.
pub fn expand_interval_days(
    intervals: &[AllocationInterval],
    member: Option<&RosterMember>,
    calendar: &WorkCalendar,
) -> Vec<(NaiveDate, f32)> {
    let mut out = Vec::new();
    for interval in intervals {
        if interval.end < interval.start
            || !interval.hours_per_day.is_finite()
            || interval.hours_per_day <= 0.0
        {
            continue;
        }
        let single_day = interval.start == interval.end;
        let mut cursor = interval.start;
        for _ in 0..20_000 {
            if cursor > interval.end {
                break;
            }
            if interval_contains_day(calendar, member, cursor, single_day) {
                out.push((cursor, interval.hours_per_day));
            }
            match cursor.succ_opt() {
                Some(next) => cursor = next,
                None => break,
            }
        }
    }
    out.sort_by_key(|(date, _)| *date);
    out
}

/// Add one proposal's exact daily hours into a workload ledger.
pub fn add_assignment_workload(
    assignment: &ProposedAssignment,
    member: Option<&RosterMember>,
    calendar: &WorkCalendar,
    workload: &mut HashMap<(Uuid, NaiveDate), f32>,
) {
    for (date, hours) in expand_interval_days(&assignment.intervals, member, calendar) {
        *workload.entry((assignment.resource_id, date)).or_insert(0.0) += hours;
    }
}

pub(super) fn working_days_between(
    calendar: &WorkCalendar,
    members: &[&RosterMember],
    start: NaiveDate,
    finish: NaiveDate,
) -> Vec<NaiveDate> {
    let mut days = Vec::new();
    let mut cursor = start;
    for _ in 0..20_000 {
        if cursor > finish {
            break;
        }
        let private_available = members.iter().any(|member| {
            member.private_calendar
                && !member.availability.is_empty()
                && availability_allows(member, cursor)
        });
        if calendar.is_working(cursor) || private_available {
            days.push(cursor);
        }
        match cursor.succ_opt() {
            Some(next) => cursor = next,
            None => break,
        }
    }
    if days.is_empty() {
        days.push(start);
    }
    days
}

pub(super) fn week_start(date: NaiveDate) -> NaiveDate {
    use chrono::Datelike;
    let offset = match date.weekday() {
        chrono::Weekday::Mon => 0,
        chrono::Weekday::Tue => 1,
        chrono::Weekday::Wed => 2,
        chrono::Weekday::Thu => 3,
        chrono::Weekday::Fri => 4,
        chrono::Weekday::Sat => 5,
        chrono::Weekday::Sun => 6,
    };
    add_days(date, -offset)
}
