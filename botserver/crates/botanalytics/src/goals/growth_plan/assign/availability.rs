//! Booking normalization and weekly availability for departmental assignment (#4298).

use super::super::types::*;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

struct BookingGroup {
    booking: BookingInput,
    aliases: HashSet<String>,
}

fn booking_aliases(booking: &BookingInput, week_key: &str) -> Vec<String> {
    let user = booking.user_id;
    let mut aliases = Vec::new();
    if let Some(activity) = booking.project_activity_key.as_deref() {
        let trimmed = activity.trim();
        if !trimmed.is_empty() {
            aliases.push(format!("activity:{user}:{week_key}:{trimmed}"));
        }
    }
    // Tasks and Project may repeat the same stable work id in either id field.
    for work_id in [booking.task_id, booking.project_task_id].into_iter().flatten() {
        aliases.push(format!("work:{user}:{week_key}:{work_id}"));
    }
    let source_id = booking.source_id.trim();
    if !source_id.is_empty() {
        aliases.push(format!("source:{user}:{week_key}:{source_id}"));
    }
    // Equal durations alone do not identify the same work.
    aliases.sort();
    aliases.dedup();
    aliases
}

fn booking_week<'a>(booking: &'a BookingInput, default_week: &'a str) -> &'a str {
    booking
        .week_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_week)
}

/// Collapses the same booking seen in Project and Tasks into one entry. The
/// first occurrence wins; a locked booking wins over an unlocked duplicate.
pub fn dedupe_bookings(
    bookings: &[BookingInput],
    default_week: &str,
) -> (Vec<BookingInput>, usize) {
    let mut groups: Vec<Option<BookingGroup>> = Vec::new();
    let mut alias_owner: HashMap<String, usize> = HashMap::new();
    for booking in bookings {
        let week = booking_week(booking, default_week);
        let aliases = booking_aliases(booking, week);
        let mut matched: Vec<usize> = aliases
            .iter()
            .filter_map(|alias| alias_owner.get(alias).copied())
            .filter(|index| groups.get(*index).is_some_and(|slot| slot.is_some()))
            .collect();
        matched.sort_unstable();
        matched.dedup();
        if matched.is_empty() {
            let index = groups.len();
            for alias in &aliases {
                alias_owner.insert(alias.clone(), index);
            }
            groups.push(Some(BookingGroup {
                booking: booking.clone(),
                aliases: aliases.into_iter().collect(),
            }));
            continue;
        }
        let target = matched[0];
        for other in matched.into_iter().skip(1) {
            let Some(other_group) = groups.get_mut(other).and_then(Option::take) else {
                continue;
            };
            let Some(target_group) = groups.get_mut(target).and_then(Option::as_mut) else {
                continue;
            };
            if other_group.booking.locked && !target_group.booking.locked {
                target_group.booking = other_group.booking.clone();
            }
            for alias in other_group.aliases {
                target_group.aliases.insert(alias.clone());
                alias_owner.insert(alias, target);
            }
        }
        if let Some(target_group) = groups.get_mut(target).and_then(Option::as_mut) {
            if booking.locked && !target_group.booking.locked {
                target_group.booking = booking.clone();
            }
            for alias in aliases {
                target_group.aliases.insert(alias.clone());
                alias_owner.insert(alias, target);
            }
        }
    }
    let deduped: Vec<BookingInput> = groups
        .into_iter()
        .flatten()
        .map(|group| group.booking)
        .collect();
    let duplicates = bookings.len().saturating_sub(deduped.len());
    (deduped, duplicates)
}

pub(super) fn round_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn resolve_availability(
    people: &[PersonInput],
    bookings: &[BookingInput],
    week_key: &str,
    locked_task_ids: &[Uuid],
) -> (Vec<PersonAvailability>, usize) {
    let locked: HashSet<Uuid> = locked_task_ids.iter().copied().collect();
    // Filter before grouping so duplicate counts and locked hours use the
    // same week. Carry explicit locks through cross-app alias resolution.
    let bookings: Vec<_> = bookings
        .iter()
        .filter(|booking| booking_week(booking, week_key) == week_key)
        .cloned()
        .map(|mut booking| {
            booking.locked |= booking.task_id.is_some_and(|id| locked.contains(&id))
                || booking.project_task_id.is_some_and(|id| locked.contains(&id));
            booking
        })
        .collect();
    let (deduped, duplicates) = dedupe_bookings(&bookings, week_key);
    let mut seen_users = HashSet::new();
    let mut rows = Vec::with_capacity(people.len());
    for person in people {
        if !seen_users.insert(person.user_id) {
            continue;
        }
        let active = person.active.unwrap_or(true);
        let in_scope = person.in_scope.unwrap_or(true);
        let role_eligible = person.role_eligible.unwrap_or(true);
        let raw_count = bookings
            .iter()
            .filter(|booking| booking.user_id == person.user_id)
            .count();
        let kept_count = deduped
            .iter()
            .filter(|booking| booking.user_id == person.user_id)
            .count();
        let mut booked_project = 0.0_f64;
        let mut booked_task = 0.0_f64;
        let mut locked_hours = 0.0_f64;
        for booking in deduped
            .iter()
            .filter(|booking| booking.user_id == person.user_id)
        {
            let hours = booking.hours.max(0.0);
            if booking.locked {
                locked_hours += hours;
            }
            if booking.source.to_ascii_lowercase().contains("project") {
                booked_project += hours;
            } else {
                booked_task += hours;
            }
        }
        let booked = booked_project + booked_task;
        let leave = person.leave_hours.unwrap_or(0.0).max(0.0);
        let availability_known = person.working_hours.is_some();
        let available = person
            .working_hours
            .map(|working| round_hours((working - booked - leave).max(0.0)));
        let policy_eligible = active && in_scope && role_eligible;
        let has_capacity = available.unwrap_or(0.0) > 0.0;
        let eligible = policy_eligible && availability_known && has_capacity;
        let exclusion_reason = if !active {
            Some("inactive".to_string())
        } else if !in_scope {
            Some("out_of_scope".to_string())
        } else if !role_eligible {
            Some("role_not_eligible".to_string())
        } else if !availability_known {
            Some("availability_unknown".to_string())
        } else if !has_capacity {
            Some("no_remaining_capacity".to_string())
        } else {
            None
        };
        let reason = if policy_eligible && availability_known {
            format!(
                "{} weekly hours - {:.1} booked ({:.1} project, {:.1} tasks, duplicates counted once) - {:.1} leave = {:.1} free",
                person.working_hours.unwrap_or(0.0),
                booked,
                booked_project,
                booked_task,
                leave,
                available.unwrap_or(0.0)
            )
        } else {
            exclusion_reason
                .clone()
                .unwrap_or_else(|| "not eligible".to_string())
        };
        rows.push(PersonAvailability {
            week_key: Some(week_key.to_string()),
            user_id: person.user_id,
            name: person.name.clone(),
            active,
            in_scope,
            role_eligible,
            eligible,
            weekly_hours: person.working_hours,
            booked_project_hours: round_hours(booked_project),
            booked_task_hours: round_hours(booked_task),
            booked_hours: round_hours(booked),
            leave_hours: round_hours(leave),
            locked_hours: round_hours(locked_hours),
            available_hours: available,
            availability_known,
            timezone: person.timezone.clone(),
            bookings_deduplicated: raw_count.saturating_sub(kept_count),
            exclusion_reason,
            reason,
        });
    }
    rows.sort_by(|left, right| {
        right
            .available_hours
            .partial_cmp(&left.available_hours)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.user_id.cmp(&right.user_id))
    });
    (rows, duplicates)
}
