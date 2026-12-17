use super::common::{read, require_text, suite, LOCALES};
use super::room_check::{
    alternatives, apply_room_change, cancel_reservation, candidate_for, check_body,
    feasible_rooms, interpret, is_room, preserve_draft, room_view, split_calendars,
};
use super::room_confirm::{
    confirm_once, verify, Ack, ConfirmCache, ConfirmResult, RoomSession, RoomTransport,
};
use super::room_types::{Busy, Candidate, Draft, FreeResponse, Room, Slot};

fn base_rooms() -> Vec<Room> {
    vec![
        Room {
            id: "room-a".to_string(),
            name: "Aurora".to_string(),
            kind: "resource".to_string(),
            is_resource: false,
            capacity: 6.0,
            turnaround_minutes: 10.0,
            min_duration_minutes: 30.0,
            timezone: Some("America/New_York".to_string()),
        },
        Room {
            id: "room-b".to_string(),
            name: "Boreal".to_string(),
            kind: "room".to_string(),
            is_resource: false,
            capacity: 10.0,
            turnaround_minutes: 5.0,
            min_duration_minutes: 0.0,
            timezone: None,
        },
        Room {
            id: "room-c".to_string(),
            name: "Cirrus".to_string(),
            kind: String::new(),
            is_resource: true,
            capacity: 8.0,
            turnaround_minutes: 10.0,
            min_duration_minutes: 0.0,
            timezone: None,
        },
        Room {
            id: "room-d".to_string(),
            name: "Deneb".to_string(),
            kind: "resource".to_string(),
            is_resource: false,
            capacity: 2.0,
            turnaround_minutes: 10.0,
            min_duration_minutes: 0.0,
            timezone: None,
        },
    ]
}

fn participant(id: &str, name: &str) -> Room {
    Room {
        id: id.to_string(),
        name: name.to_string(),
        kind: String::new(),
        is_resource: false,
        capacity: 0.0,
        turnaround_minutes: 0.0,
        min_duration_minutes: 0.0,
        timezone: None,
    }
}

fn base_draft() -> Draft {
    Draft::new(
        "Planning",
        "Roadmap",
        "room-a",
        &["p-ana", "p-bruno"],
        45.0,
        10.0,
    )
}

fn slot(start: &str, end: &str) -> Slot {
    Slot {
        start: start.to_string(),
        end: end.to_string(),
    }
}

fn busy(calendar: &str, title: &str, start: &str, end: &str) -> Busy {
    Busy {
        calendar_id: calendar.to_string(),
        title: title.to_string(),
        start: start.to_string(),
        end: end.to_string(),
    }
}

struct ScriptedTransport {
    responses: Vec<Result<FreeResponse, ()>>,
    rechecks: usize,
    creations: usize,
    create_ids: Vec<String>,
    all: Option<Result<FreeResponse, ()>>,
    asked_all: bool,
}

impl RoomTransport for ScriptedTransport {
    fn recheck(&mut self, candidate: &Candidate) -> Result<FreeResponse, ()> {
        let _ = candidate;
        let index = self.rechecks;
        self.rechecks += 1;
        match self.responses.get(index) {
            Some(response) => response.clone(),
            None => Err(()),
        }
    }

    fn create(&mut self, candidate: &Candidate) -> Result<Ack, ()> {
        let _ = candidate;
        let index = self.creations;
        self.creations += 1;
        let id = match self.create_ids.get(index) {
            Some(value) => value.clone(),
            None => format!("evt-{}", self.creations),
        };
        Ok(Ack {
            id: Some(id),
            event_id: None,
        })
    }

    fn recheck_all(&mut self, candidate: &Candidate) -> Option<Result<FreeResponse, ()>> {
        let _ = candidate;
        self.asked_all = true;
        self.all.clone()
    }
}

#[test]
fn calendar_room_participants() {
    let model_source = suite("calendar/modules/09_room_check_model.js");
    for needle in [
        "window.CalendarRoomModel = {",
        "function splitCalendars(list)",
        "function roomView(room, draft)",
        "function feasibleRooms(rooms, draft)",
        "function candidateFor(draft, room, slot, range)",
        "function checkBody(candidate)",
        "function interpret(response, candidate)",
        "function confirmOnce(candidate, transport, cache)",
        "function verify(candidate, transport, rooms, draft)",
        "resource_id: candidate.roomId",
        "max_slots: 1",
    ] {
        require_text(&model_source, needle, "room model contract");
    }
    let ui_source = suite("calendar/modules/09_room_check.js");
    require_text(
        &ui_source,
        "window.CalendarRoomCheck",
        "the UI module exposes CalendarRoomCheck",
    );

    let rooms = base_rooms();
    let participants = vec![
        participant("p-ana", "Ana"),
        participant("p-bruno", "Bruno"),
        participant("p-carla", "Carla"),
    ];
    let mut all_calendars = rooms.clone();
    all_calendars.extend(participants.clone());
    let (room_list, participant_list) = split_calendars(&all_calendars);
    assert_eq!(room_list.len(), 4, "every resource calendar is a room");
    assert_eq!(participant_list.len(), 3, "people are not rooms");
    let normal = participant("x", "Normal");
    assert!(!is_room(&normal), "a normal calendar is not a room");

    let base = base_draft();
    assert!(
        room_view(&rooms[0], &base).ok,
        "capacity 6 fits three people"
    );
    assert_eq!(
        room_view(&rooms[3], &base).reason,
        "capacity",
        "a two-seat room is undersized"
    );
    let mut short = base.clone();
    short.duration_minutes = 15.0;
    assert_eq!(
        room_view(&rooms[0], &short).reason,
        "duration",
        "a room with a 30-minute minimum rejects a 15-minute booking"
    );
    let mut tight = base.clone();
    tight.buffer_minutes = 5.0;
    assert_eq!(
        room_view(&rooms[0], &tight).reason,
        "turnaround",
        "a 10-minute turnaround rejects a 5-minute buffer"
    );
    let feasible = feasible_rooms(&rooms, &base);
    let feasible_ids: Vec<&str> = feasible.iter().map(|room| room.id.as_str()).collect();
    assert!(
        !feasible_ids.contains(&"room-d"),
        "undersized rooms are not offered"
    );
    assert_eq!(
        feasible_ids.first().copied(),
        Some("room-a"),
        "smallest fitting room first"
    );

    let slot_start = "2026-01-15T10:00:00.000Z";
    let cabin = match candidate_for(&base, &rooms[0], slot_start) {
        Some(value) => value,
        None => {
            assert!(false, "candidate builds for the room and slot");
            return;
        }
    };
    assert_eq!(cabin.room_id, "room-a", "the room id binds to the candidate");
    assert_eq!(
        cabin.calendar_ids.join(","),
        "room-a,p-ana,p-bruno",
        "room and participants are checked together"
    );
    assert_eq!(
        cabin.end_iso, "2026-01-15T10:45:00.000Z",
        "the requested duration wins over the wider free window"
    );
    assert_eq!(
        cabin.timezone_offset_minutes, -300,
        "January in New York is UTC-5"
    );

    let body = check_body(&cabin);
    assert_eq!(body.calendar_ids.join(","), "room-a,p-ana,p-bruno");
    assert_eq!(
        body.resource_id, "room-a",
        "the stable resource id travels with the request"
    );
    assert_eq!(body.duration_minutes, 45.0);
    assert_eq!(body.buffer_minutes, 10.0);
    assert_eq!(
        body.window_end,
        cabin.end_iso.replace("10:45", "10:55"),
        "the window includes the turnaround after the booking"
    );
    assert_eq!(
        body.max_slots, 1,
        "a confirmation only asks whether this exact window is free"
    );

    let summer = match candidate_for(&base, &rooms[0], "2026-07-15T10:00:00.000Z") {
        Some(value) => value,
        None => {
            assert!(false, "summer candidate builds");
            return;
        }
    };
    assert_eq!(
        summer.timezone_offset_minutes, -240,
        "July in New York is UTC-4 (DST)"
    );
    let mut titled_draft = base.clone();
    titled_draft.title = "Other title".to_string();
    let titled = match candidate_for(&titled_draft, &rooms[0], slot_start) {
        Some(value) => value,
        None => {
            assert!(false, "titled candidate builds");
            return;
        }
    };
    assert_eq!(
        titled.key, cabin.key,
        "editing the title never creates a second reservation key"
    );

    let searched = cabin.calendar_ids.len() as f64;
    let free_response = FreeResponse::new(
        Some(searched),
        vec![slot("2026-01-15T09:30:00.000Z", "2026-01-15T11:30:00.000Z")],
        Vec::new(),
    );
    assert_eq!(
        interpret(Some(&free_response), &cabin).status,
        "candidate",
        "a covered free window is only a candidate"
    );
    let room_busy = FreeResponse::new(
        Some(searched),
        vec![slot("2026-01-15T16:00:00.000Z", "2026-01-15T17:00:00.000Z")],
        vec![busy(
            "room-a",
            "Board meeting",
            "2026-01-15T10:15:00.000Z",
            "2026-01-15T11:15:00.000Z",
        )],
    );
    let conflict = interpret(Some(&room_busy), &cabin);
    assert_eq!(
        conflict.status, "conflict",
        "a late room booking is a conflict"
    );
    assert_eq!(
        conflict.busy.first().map(|item| item.title.as_str()),
        Some("Board meeting")
    );
    let mut unsupported = FreeResponse::new(None, Vec::new(), Vec::new());
    unsupported.resource_supported = Some(false);
    assert_eq!(
        interpret(Some(&unsupported), &cabin).status,
        "unsupported",
        "a deployment without resources is labelled, not assumed free"
    );
    let partial = FreeResponse::new(Some(1.0), Vec::new(), Vec::new());
    assert_eq!(
        interpret(Some(&partial), &cabin).status,
        "unavailable",
        "a partial answer is unavailable data"
    );
    let mut stale = FreeResponse::new(None, Vec::new(), Vec::new());
    stale.stale = true;
    assert_eq!(
        interpret(Some(&stale), &cabin).status,
        "unavailable",
        "a stale answer is not free"
    );
    assert_eq!(
        interpret(None, &cabin).status,
        "unavailable",
        "a failed lookup is unavailable data"
    );

    let all_rooms = FreeResponse::new(
        Some(7.0),
        vec![slot("2026-01-15T14:00:00.000Z", "2026-01-15T15:00:00.000Z")],
        vec![busy(
            "room-b",
            "Standup",
            "2026-01-15T10:00:00.000Z",
            "2026-01-15T10:30:00.000Z",
        )],
    );
    let options = alternatives(&all_rooms, &cabin, &rooms, &base);
    assert_eq!(
        options.first().map(|option| option.kind.as_str()),
        Some("room"),
        "the closest option is another free room at the same time"
    );
    assert_eq!(
        options.first().map(|option| option.room_id.as_str()),
        Some("room-c"),
        "busy and undersized rooms are skipped"
    );
    assert!(
        options.iter().any(|option| option.kind == "time"),
        "later free windows are offered as alternatives"
    );
    assert!(
        options.len() <= 5,
        "the alternative list stays short"
    );

    let kept = preserve_draft(&base, Some("room-c"), "conflict");
    assert_eq!(kept.title, "Planning", "a late conflict keeps the title");
    assert_eq!(kept.agenda, "Roadmap", "a late conflict keeps the agenda");
    assert_eq!(
        kept.participant_ids.join(","),
        "p-ana,p-bruno",
        "a late conflict keeps the participants"
    );
    assert_eq!(
        kept.duration_minutes, 45.0,
        "a late conflict keeps the requested duration"
    );
    assert_eq!(
        kept.buffer_minutes, 10.0,
        "a late conflict keeps the buffer"
    );
    assert_eq!(kept.status, "conflict");
    assert_eq!(kept.revision, 1, "a preserved draft records a new revision");

    let room_only = apply_room_change(&base, "room-c", &rooms);
    assert_eq!(room_only.room_id, "room-c", "a room-only change swaps the room");
    assert_eq!(
        room_only.duration_minutes, 45.0,
        "a room-only change keeps the time and duration"
    );
    assert_eq!(
        room_only.agenda, "Roadmap",
        "a room-only change keeps the agenda"
    );
    assert_eq!(
        apply_room_change(&base, "missing", &rooms).room_id,
        "room-a",
        "an unknown room never replaces the draft room"
    );
    let mut with_reservation = base.clone();
    with_reservation.reservation = Some("evt-1".to_string());
    let cancelled = cancel_reservation(&with_reservation);
    assert_eq!(cancelled.status, "cancelled");
    assert!(
        cancelled.reservation.is_none(),
        "a cancellation clears only the reservation"
    );
    assert_eq!(cancelled.title, "Planning", "a cancellation keeps the draft");

    let mut session = RoomSession::new();
    session.save_draft(&base);
    let loaded = session.load_draft();
    assert_eq!(
        loaded
            .as_ref()
            .map(|draft| draft.participant_ids.join(",")),
        Some("p-ana,p-bruno".to_string()),
        "the draft survives in session storage"
    );

    let mut transport = ScriptedTransport {
        responses: vec![Ok(free_response.clone())],
        rechecks: 0,
        creations: 0,
        create_ids: vec!["evt-42".to_string()],
        all: None,
        asked_all: false,
    };
    let mut cache = ConfirmCache::new();
    let first: ConfirmResult = confirm_once(&cabin, &mut transport, &mut cache);
    let second: ConfirmResult = confirm_once(&cabin, &mut transport, &mut cache);
    assert_eq!(
        first.token, second.token,
        "a repeated confirmation shares one promise"
    );
    assert_eq!(transport.rechecks, 1, "the room is rechecked once");
    assert_eq!(transport.creations, 1, "two clicks never create two reservations");
    assert_eq!(first.status, "confirmed");
    assert_eq!(
        first
            .reservation
            .as_ref()
            .and_then(|reservation| reservation.id.as_deref()),
        Some("evt-42")
    );
    let third = confirm_once(&cabin, &mut transport, &mut cache);
    assert_eq!(transport.creations, 1, "a confirmed candidate stays acknowledged");
    assert!(third.confirmed, "the confirmed candidate stays acknowledged");

    let mut retry_transport = ScriptedTransport {
        responses: vec![Ok(room_busy.clone()), Ok(free_response.clone())],
        rechecks: 0,
        creations: 0,
        create_ids: vec!["evt-43".to_string()],
        all: None,
        asked_all: false,
    };
    let mut retry_cache = ConfirmCache::new();
    let lost = confirm_once(&cabin, &mut retry_transport, &mut retry_cache);
    assert_eq!(lost.status, "conflict", "the first claim loses the room");
    assert!(!lost.confirmed);
    assert_eq!(
        lost.candidate_key, cabin.key,
        "the losing candidate is returned with its draft"
    );
    let retried = confirm_once(&cabin, &mut retry_transport, &mut retry_cache);
    assert_eq!(retried.status, "confirmed", "a conflict clears the cache so a corrected draft may retry");
    assert_eq!(retry_transport.creations, 1, "the retried claim creates once");

    let mut unavailable_transport = ScriptedTransport {
        responses: vec![Err(())],
        rechecks: 0,
        creations: 0,
        create_ids: Vec::new(),
        all: None,
        asked_all: false,
    };
    let unavailable = verify(&cabin, &mut unavailable_transport, &rooms, &base);
    assert_eq!(
        unavailable.status, "unavailable",
        "a failed lookup is shown as unavailable data"
    );
    assert!(
        unavailable.alternatives.is_empty(),
        "a failed lookup offers no invented alternatives"
    );

    let mut alternative_transport = ScriptedTransport {
        responses: vec![Ok(room_busy.clone())],
        rechecks: 0,
        creations: 0,
        create_ids: Vec::new(),
        all: Some(Ok(all_rooms.clone())),
        asked_all: false,
    };
    let with_alternatives =
        verify(&cabin, &mut alternative_transport, &rooms, &base);
    assert_eq!(with_alternatives.status, "conflict");
    assert!(
        alternative_transport.asked_all,
        "a conflict asks for all-room availability before suggesting options"
    );
    assert_eq!(
        with_alternatives
            .alternatives
            .first()
            .map(|option| option.room_id.as_str()),
        Some("room-c")
    );
    assert!(
        with_alternatives
            .alternatives
            .iter()
            .any(|option| option.kind == "time"),
        "the searched room's later windows are offered next to a free room"
    );

    let keys = [
        "calendar-room-fallback",
        "calendar-room-title",
        "calendar-room-capacity",
        "calendar-room-capacity-too-small",
        "calendar-room-duration",
        "calendar-room-turnaround",
        "calendar-room-buffer",
        "calendar-room-list-label",
        "calendar-room-unsupported",
        "calendar-room-required",
        "calendar-room-checking",
        "calendar-room-available",
        "calendar-room-conflict",
        "calendar-room-unavailable",
        "calendar-room-alt-room",
        "calendar-room-alt-time",
        "calendar-room-candidate",
        "calendar-room-list-unavailable",
        "calendar-room-none",
        "calendar-room-alternatives",
    ];
    for locale in LOCALES {
        let path = format!("botlib/locales/{locale}/ui-productivity.ftl");
        let catalog = read(&path);
        for key in keys {
            require_text(
                &catalog,
                &format!("\n{key} = "),
                &format!("{locale} carries {key}"),
            );
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-productivity.ftl");
    require_text(
        &pt,
        "Reserva de sala indisponível nesta instalação",
        "pt-BR carries the long room sentence",
    );
    let english = read("botlib/locales/en/ui-productivity.ftl");
    require_text(
        &english,
        "Room booking is not available in this deployment",
        "English catalogs the unsupported label",
    );
}
