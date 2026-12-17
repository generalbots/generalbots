#[derive(Clone, Debug)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub is_resource: bool,
    pub capacity: f64,
    pub turnaround_minutes: f64,
    pub min_duration_minutes: f64,
    pub timezone: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub title: String,
    pub agenda: String,
    pub room_id: String,
    pub participant_ids: Vec<String>,
    pub duration_minutes: f64,
    pub buffer_minutes: f64,
    pub timezone: Option<String>,
    pub status: String,
    pub revision: i64,
    pub reservation: Option<String>,
}

impl Draft {
    pub fn new(
        title: &str,
        agenda: &str,
        room_id: &str,
        participant_ids: &[&str],
        duration_minutes: f64,
        buffer_minutes: f64,
    ) -> Self {
        Self {
            title: title.to_string(),
            agenda: agenda.to_string(),
            room_id: room_id.to_string(),
            participant_ids: participant_ids.iter().map(|id| id.to_string()).collect(),
            duration_minutes,
            buffer_minutes,
            timezone: None,
            status: "candidate".to_string(),
            revision: 0,
            reservation: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoomView {
    pub ok: bool,
    pub reason: String,
    pub capacity: f64,
    pub minimum: f64,
    pub turnaround: f64,
    pub people: f64,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub room_id: String,
    pub room_name: String,
    pub attendee_calendar_ids: Vec<String>,
    pub calendar_ids: Vec<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub start_iso: String,
    pub end_iso: String,
    pub duration_minutes: f64,
    pub buffer_minutes: f64,
    pub timezone: Option<String>,
    pub timezone_offset_minutes: i64,
    pub key: String,
}

#[derive(Clone, Debug)]
pub struct CheckBody {
    pub calendar_ids: Vec<String>,
    pub resource_id: String,
    pub duration_minutes: f64,
    pub buffer_minutes: f64,
    pub window_end: String,
    pub max_slots: i64,
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub start: String,
    pub end: String,
}

#[derive(Clone, Debug)]
pub struct Busy {
    pub calendar_id: String,
    pub title: String,
    pub start: String,
    pub end: String,
}

#[derive(Clone, Debug)]
pub struct FreeResponse {
    pub resource_supported: Option<bool>,
    pub stale: bool,
    pub searched_calendars: Option<f64>,
    pub free_slots: Vec<Slot>,
    pub busy: Vec<Busy>,
}

impl FreeResponse {
    pub fn new(
        searched_calendars: Option<f64>,
        free_slots: Vec<Slot>,
        busy: Vec<Busy>,
    ) -> Self {
        Self {
            resource_supported: None,
            stale: false,
            searched_calendars,
            free_slots,
            busy,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Alternative {
    pub kind: String,
    pub room_id: String,
    pub room_name: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub status: String,
    pub reason: String,
    pub busy: Vec<Busy>,
    pub alternatives: Vec<Alternative>,
    pub slot: Option<Slot>,
}

impl Outcome {
    pub(super) fn simple(status: &str, reason: &str) -> Self {
        Self {
            status: status.to_string(),
            reason: reason.to_string(),
            busy: Vec::new(),
            alternatives: Vec::new(),
            slot: None,
        }
    }
}
