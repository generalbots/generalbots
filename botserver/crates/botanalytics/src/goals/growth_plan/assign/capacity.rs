use super::*;

/// Size initiatives from the same deduplicated weekly ledger as task allocation.
pub(in super::super) fn unit_capacity(
    people: &[PersonInput],
    bookings: &[BookingInput],
) -> std::collections::BTreeMap<Uuid, f64> {
    let (rows, _) = resolve_availability(people, bookings, "current", &[]);
    aggregate_capacity(people, &rows)
}

pub(super) fn aggregate_capacity(
    people: &[PersonInput],
    rows: &[PersonAvailability],
) -> std::collections::BTreeMap<Uuid, f64> {
    let mut totals = std::collections::BTreeMap::new();
    for row in rows {
        let Some(free) = row.available_hours else {
            continue;
        };
        if !row.active || !row.in_scope || !row.role_eligible {
            continue;
        }
        if let Some(person) = people.iter().find(|p| p.user_id == row.user_id) {
            for unit in person.unit_ids.iter().copied().collect::<HashSet<_>>() {
                *totals.entry(unit).or_insert(0.0) += free;
            }
        }
    }
    totals
}

/// Full utilization prevents additional assignments, but does not invalidate
/// the work that consumed the last free hour.
pub(in super::super) fn fits_capacity(preview: &AssignmentPreview) -> bool {
    let mut totals = std::collections::HashMap::new();
    for split in &preview.assignments {
        if !split.hours.is_finite() || split.hours <= 0.0 {
            return false;
        }
        *totals.entry(split.user_id).or_insert(0.0) += split.hours;
    }
    totals.into_iter().all(|(id, total)| {
        preview
            .people
            .iter()
            .find(|row| row.user_id == id)
            .is_some_and(|row| {
                row.active
                    && row.in_scope
                    && row.role_eligible
                    && row.availability_known
                    && (row.eligible
                        || row.exclusion_reason.as_deref() == Some("no_remaining_capacity"))
                    && row.weekly_hours.is_some_and(|weekly| {
                        round_hours(total)
                            <= round_hours(weekly - row.booked_hours - row.leave_hours)
                    })
            })
    })
}
