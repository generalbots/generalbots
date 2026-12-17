use super::date_time::{format_iso_ms, parse_iso_ms, zone_offset_minutes, MINUTE_MS};
use super::room_types::{
    Alternative, Busy, Candidate, CheckBody, Draft, FreeResponse, Outcome, Room, RoomView, Slot,
};
use std::cmp::Ordering;

pub fn is_room(calendar: &Room) -> bool {
    if calendar.id.is_empty() {
        return false;
    }
    if calendar.is_resource {
        return true;
    }
    let kind = calendar.kind.to_lowercase();
    kind == "resource" || kind == "room"
}

pub fn split_calendars(calendars: &[Room]) -> (Vec<Room>, Vec<Room>) {
    let mut rooms = Vec::new();
    let mut participants = Vec::new();
    for calendar in calendars {
        if calendar.id.is_empty() {
            continue;
        }
        if is_room(calendar) {
            rooms.push((*calendar).clone());
        } else {
            participants.push((*calendar).clone());
        }
    }
    (rooms, participants)
}

pub fn room_view(room: &Room, draft: &Draft) -> RoomView {
    let people = (draft.participant_ids.len() as f64) + 1.0;
    let duration = if draft.duration_minutes > 0.0 {
        draft.duration_minutes
    } else {
        30.0
    };
    let capacity = room.capacity;
    let minimum = room.min_duration_minutes;
    let turnaround = room.turnaround_minutes;
    if capacity > 0.0 && people > capacity {
        return RoomView {
            ok: false,
            reason: "capacity".to_string(),
            capacity,
            minimum,
            turnaround,
            people,
        };
    }
    if minimum > 0.0 && duration < minimum {
        return RoomView {
            ok: false,
            reason: "duration".to_string(),
            capacity,
            minimum,
            turnaround,
            people,
        };
    }
    if turnaround > 0.0 && draft.buffer_minutes < turnaround {
        return RoomView {
            ok: false,
            reason: "turnaround".to_string(),
            capacity,
            minimum,
            turnaround,
            people,
        };
    }
    RoomView {
        ok: true,
        reason: String::new(),
        capacity,
        minimum,
        turnaround,
        people,
    }
}

pub fn feasible_rooms(rooms: &[Room], draft: &Draft) -> Vec<Room> {
    let mut list: Vec<Room> = rooms
        .iter()
        .filter(|room| room_view(room, draft).ok)
        .cloned()
        .collect();
    list.sort_by(|left, right| {
        let by_capacity = if left.capacity < right.capacity {
            Ordering::Less
        } else if left.capacity > right.capacity {
            Ordering::Greater
        } else {
            Ordering::Equal
        };
        if by_capacity != Ordering::Equal {
            return by_capacity;
        }
        left.name.cmp(&right.name)
    });
    list
}

fn room_name(room: &Room) -> String {
    if room.name.is_empty() {
        "Room".to_string()
    } else {
        room.name.clone()
    }
}

pub fn candidate_for(draft: &Draft, room: &Room, slot_start: &str) -> Option<Candidate> {
    if draft.room_id.is_empty() && room.id.is_empty() {
        return None;
    }
    let start_raw = parse_iso_ms(slot_start)?;
    let start_ms = ((start_raw + MINUTE_MS - 1) / MINUTE_MS) * MINUTE_MS;
    let duration = if draft.duration_minutes > 0.0 {
        draft.duration_minutes
    } else {
        30.0
    };
    let end_ms = start_ms + (duration as i64) * MINUTE_MS;
    let participant_ids = draft.participant_ids.clone();
    let mut calendar_ids: Vec<String> = Vec::new();
    for id in std::iter::once(room.id.clone()).chain(participant_ids.iter().cloned()) {
        if !id.is_empty() && !calendar_ids.contains(&id) {
            calendar_ids.push(id);
        }
    }
    let timezone = match &room.timezone {
        Some(zone) => Some(zone.clone()),
        None => draft.timezone.clone(),
    };
    let offset = zone_offset_minutes(start_ms, timezone.as_deref());
    let mut sorted_participants = participant_ids.clone();
    sorted_participants.sort();
    let key = format!(
        "{}|{}|{}|{}",
        room.id,
        format_iso_ms(start_ms),
        format_iso_ms(end_ms),
        sorted_participants.join(",")
    );
    Some(Candidate {
        room_id: room.id.clone(),
        room_name: room_name(room),
        attendee_calendar_ids: participant_ids,
        calendar_ids,
        start_ms,
        end_ms,
        start_iso: format_iso_ms(start_ms),
        end_iso: format_iso_ms(end_ms),
        duration_minutes: duration,
        buffer_minutes: draft.buffer_minutes,
        timezone,
        timezone_offset_minutes: offset,
        key,
    })
}

pub fn check_body(candidate: &Candidate) -> CheckBody {
    let buffer = candidate.buffer_minutes;
    CheckBody {
        calendar_ids: candidate.calendar_ids.clone(),
        resource_id: candidate.room_id.clone(),
        duration_minutes: candidate.duration_minutes,
        buffer_minutes: buffer,
        window_end: format_iso_ms(candidate.end_ms + (buffer as i64) * MINUTE_MS),
        max_slots: 1,
    }
}

fn overlap(start_ms: i64, end_ms: i64, block: &Busy) -> bool {
    let block_start = match parse_iso_ms(&block.start) {
        Some(value) => value,
        None => return false,
    };
    let block_end = match parse_iso_ms(&block.end) {
        Some(value) => value,
        None => return false,
    };
    start_ms < block_end && end_ms > block_start
}

pub fn interpret(response: Option<&FreeResponse>, candidate: &Candidate) -> Outcome {
    let response = match response {
        Some(value) => value,
        None => return Outcome::simple("unavailable", "error"),
    };
    if response.resource_supported == Some(false) {
        return Outcome::simple("unsupported", "resources");
    }
    if response.stale {
        return Outcome::simple("unavailable", "stale");
    }
    let expected = candidate.calendar_ids.len() as f64;
    if expected > 0.0 {
        if let Some(searched) = response.searched_calendars {
            if searched < expected {
                return Outcome::simple("unavailable", "scope");
            }
        }
    }
    let busy: Vec<Busy> = response
        .busy
        .iter()
        .filter(|block| block.calendar_id == candidate.room_id)
        .cloned()
        .collect();
    if busy
        .iter()
        .any(|block| overlap(candidate.start_ms, candidate.end_ms, block))
    {
        let mut outcome = Outcome::simple("conflict", "occupied");
        outcome.busy = busy;
        return outcome;
    }
    for slot in &response.free_slots {
        let start = match parse_iso_ms(&slot.start) {
            Some(value) => value,
            None => continue,
        };
        let end = match parse_iso_ms(&slot.end) {
            Some(value) => value,
            None => continue,
        };
        if start <= candidate.start_ms && end >= candidate.end_ms {
            let mut outcome = Outcome::simple("candidate", "");
            outcome.slot = Some(slot.clone());
            return outcome;
        }
    }
    Outcome::simple("conflict", "no-window")
}

fn same_time_alternatives(
    response: &FreeResponse,
    candidate: &Candidate,
    rooms: &[Room],
    draft: &Draft,
) -> Vec<Alternative> {
    let mut options = Vec::new();
    for room in rooms {
        if room.id.is_empty() || room.id == candidate.room_id {
            continue;
        }
        if !room_view(room, draft).ok {
            continue;
        }
        let blocked = response.busy.iter().any(|block| {
            block.calendar_id == room.id && overlap(candidate.start_ms, candidate.end_ms, block)
        });
        if blocked {
            continue;
        }
        options.push(Alternative {
            kind: "room".to_string(),
            room_id: room.id.clone(),
            room_name: room_name(room),
            start_ms: candidate.start_ms,
            end_ms: candidate.end_ms,
        });
        if options.len() >= 3 {
            break;
        }
    }
    options
}

pub fn alternatives(
    response: &FreeResponse,
    candidate: &Candidate,
    rooms: &[Room],
    draft: &Draft,
) -> Vec<Alternative> {
    let current = candidate.start_ms;
    let mut times: Vec<Alternative> = Vec::new();
    for slot in &response.free_slots {
        let start = match parse_iso_ms(&slot.start) {
            Some(value) => value,
            None => continue,
        };
        if start == current {
            continue;
        }
        let end = match parse_iso_ms(&slot.end) {
            Some(value) => value,
            None => continue,
        };
        times.push(Alternative {
            kind: "time".to_string(),
            room_id: candidate.room_id.clone(),
            room_name: candidate.room_name.clone(),
            start_ms: start,
            end_ms: end,
        });
    }
    times.sort_by_key(|option| (option.start_ms - current).abs());
    let mut result = same_time_alternatives(response, candidate, rooms, draft);
    result.extend(times);
    result.truncate(5);
    result
}

pub fn closest_alternatives(
    searched: &FreeResponse,
    all: &FreeResponse,
    candidate: &Candidate,
    rooms: &[Room],
    draft: &Draft,
) -> Vec<Alternative> {
    let mut result = same_time_alternatives(all, candidate, rooms, draft);
    let time_options = alternatives(searched, candidate, &[], draft);
    result.extend(time_options);
    result.truncate(5);
    result
}

pub fn preserve_draft(previous: &Draft, patch_room_id: Option<&str>, outcome: &str) -> Draft {
    let mut draft = previous.clone();
    if let Some(room_id) = patch_room_id {
        draft.room_id = room_id.to_string();
    }
    draft.title = previous.title.clone();
    draft.agenda = previous.agenda.clone();
    draft.participant_ids = previous.participant_ids.clone();
    draft.duration_minutes = previous.duration_minutes;
    draft.buffer_minutes = previous.buffer_minutes;
    draft.timezone = previous.timezone.clone();
    draft.status = outcome.to_string();
    draft.revision = previous.revision + 1;
    draft
}

pub fn apply_room_change(draft: &Draft, room_id: &str, rooms: &[Room]) -> Draft {
    let known = rooms.iter().any(|room| room.id == room_id);
    if !known {
        return draft.clone();
    }
    preserve_draft(draft, Some(room_id), "candidate")
}

pub fn cancel_reservation(draft: &Draft) -> Draft {
    let mut next = preserve_draft(draft, None, "cancelled");
    next.reservation = None;
    next
}
