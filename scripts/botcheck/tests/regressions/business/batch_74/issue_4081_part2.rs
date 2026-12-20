use super::*;
use super::super::room_confirm::{Ack, RoomTransport};
use super::super::room_types::{Busy, Candidate, Draft, FreeResponse, Room, Slot};

pub(super) fn base_rooms() -> Vec<Room> {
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

pub(super) fn participant(id: &str, name: &str) -> Room {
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

pub(super) fn base_draft() -> Draft {
    Draft::new(
        "Planning",
        "Roadmap",
        "room-a",
        &["p-ana", "p-bruno"],
        45.0,
        10.0,
    )
}

pub(super) fn slot(start: &str, end: &str) -> Slot {
    Slot {
        start: start.to_string(),
        end: end.to_string(),
    }
}

pub(super) fn busy(calendar: &str, title: &str, start: &str, end: &str) -> Busy {
    Busy {
        calendar_id: calendar.to_string(),
        title: title.to_string(),
        start: start.to_string(),
        end: end.to_string(),
    }
}

pub(super) struct ScriptedTransport {
    pub(super) responses: Vec<Result<FreeResponse, ()>>,
    pub(super) rechecks: usize,
    pub(super) creations: usize,
    pub(super) create_ids: Vec<String>,
    pub(super) all: Option<Result<FreeResponse, ()>>,
    pub(super) asked_all: bool,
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
