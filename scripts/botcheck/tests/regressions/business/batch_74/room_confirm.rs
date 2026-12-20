use super::room_check::{closest_alternatives, interpret};
use super::room_types::{Candidate, Draft, FreeResponse, Outcome, Room};
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct RoomSession {
    memory: Option<Draft>,
    storage: HashMap<String, String>,
}

impl RoomSession {
    pub fn new() -> Self {
        Self {
            memory: None,
            storage: HashMap::new(),
        }
    }

    pub fn save_draft(&mut self, draft: &Draft) -> Draft {
        self.memory = Some(draft.clone());
        let value = json!({
            "title": draft.title,
            "agenda": draft.agenda,
            "roomId": draft.room_id,
            "participantIds": draft.participant_ids,
            "durationMinutes": draft.duration_minutes,
            "bufferMinutes": draft.buffer_minutes,
            "timezone": draft.timezone,
            "status": draft.status,
            "revision": draft.revision,
            "reservation": draft.reservation,
        });
        let encoded = match serde_json::to_string(&value) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        self.storage
            .insert("gb.calendar.room-draft.v1".to_string(), encoded);
        draft.clone()
    }

    pub fn load_draft(&mut self) -> Option<Draft> {
        if let Some(draft) = &self.memory {
            return Some(draft.clone());
        }
        let raw = self.storage.get("gb.calendar.room-draft.v1")?.clone();
        let value: Value = match serde_json::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(_) => return None,
        };
        let mut participant_ids = Vec::new();
        if let Some(items) = value.get("participantIds").and_then(Value::as_array) {
            for item in items {
                if let Some(id) = item.as_str() {
                    participant_ids.push(id.to_string());
                }
            }
        }
        let timezone = match value.get("timezone") {
            Some(Value::String(zone)) => Some(zone.clone()),
            _ => None,
        };
        let reservation = match value.get("reservation") {
            Some(Value::String(id)) => Some(id.clone()),
            _ => None,
        };
        let draft = Draft {
            title: value_text(&value, "title"),
            agenda: value_text(&value, "agenda"),
            room_id: value_text(&value, "roomId"),
            participant_ids,
            duration_minutes: value_f64(&value, "durationMinutes"),
            buffer_minutes: value_f64(&value, "bufferMinutes"),
            timezone,
            status: value_text(&value, "status"),
            revision: value_i64(&value, "revision"),
            reservation,
        };
        self.memory = Some(draft.clone());
        Some(draft)
    }
}

fn value_text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

fn value_f64(value: &Value, key: &str) -> f64 {
    match value.get(key).and_then(Value::as_f64) {
        Some(number) => number,
        None => 0.0,
    }
}

fn value_i64(value: &Value, key: &str) -> i64 {
    match value.get(key).and_then(Value::as_i64) {
        Some(number) => number,
        None => 0,
    }
}

pub struct Ack {
    pub id: Option<String>,
    pub event_id: Option<String>,
}

pub struct Reservation {
    pub id: Option<String>,
}

pub struct ConfirmResult {
    pub token: u64,
    pub status: String,
    pub reason: String,
    pub confirmed: bool,
    pub candidate_key: String,
    pub reservation: Option<Reservation>,
}

pub trait RoomTransport {
    fn recheck(&mut self, candidate: &Candidate) -> Result<FreeResponse, ()>;
    fn create(&mut self, candidate: &Candidate) -> Result<Ack, ()>;
    fn recheck_all(&mut self, candidate: &Candidate) -> Option<Result<FreeResponse, ()>>;
}

pub struct ConfirmCache {
    entries: HashMap<String, ConfirmResult>,
    next_token: u64,
}

impl ConfirmCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            next_token: 1,
        }
    }
}

fn clone_result(source: &ConfirmResult) -> ConfirmResult {
    ConfirmResult {
        token: source.token,
        status: source.status.clone(),
        reason: source.reason.clone(),
        confirmed: source.confirmed,
        candidate_key: source.candidate_key.clone(),
        reservation: source.reservation.as_ref().map(|item| Reservation {
            id: item.id.clone(),
        }),
    }
}

pub fn confirm_once(
    candidate: &Candidate,
    transport: &mut dyn RoomTransport,
    cache: &mut ConfirmCache,
) -> ConfirmResult {
    if let Some(cached) = cache.entries.get(&candidate.key) {
        return clone_result(cached);
    }
    let token = cache.next_token;
    cache.next_token += 1;
    let result = match transport.recheck(candidate) {
        Err(_) => ConfirmResult {
            token,
            status: "unavailable".to_string(),
            reason: "error".to_string(),
            confirmed: false,
            candidate_key: candidate.key.clone(),
            reservation: None,
        },
        Ok(response) => {
            let outcome = interpret(Some(&response), candidate);
            if outcome.status != "candidate" {
                ConfirmResult {
                    token,
                    status: outcome.status,
                    reason: outcome.reason,
                    confirmed: false,
                    candidate_key: candidate.key.clone(),
                    reservation: None,
                }
            } else {
                match transport.create(candidate) {
                    Ok(ack) => {
                        let id = match ack.id {
                            Some(value) if !value.is_empty() => Some(value),
                            _ => ack.event_id,
                        };
                        ConfirmResult {
                            token,
                            status: "confirmed".to_string(),
                            reason: String::new(),
                            confirmed: true,
                            candidate_key: candidate.key.clone(),
                            reservation: Some(Reservation { id }),
                        }
                    }
                    Err(_) => ConfirmResult {
                        token,
                        status: "unavailable".to_string(),
                        reason: "error".to_string(),
                        confirmed: false,
                        candidate_key: candidate.key.clone(),
                        reservation: None,
                    },
                }
            }
        }
    };
    if result.confirmed {
        cache
            .entries
            .insert(candidate.key.clone(), clone_result(&result));
    }
    result
}

pub fn verify(
    candidate: &Candidate,
    transport: &mut dyn RoomTransport,
    rooms: &[Room],
    draft: &Draft,
) -> Outcome {
    let response = match transport.recheck(candidate) {
        Ok(value) => value,
        Err(_) => return Outcome::simple("unavailable", "error"),
    };
    let mut outcome = interpret(Some(&response), candidate);
    if outcome.status == "conflict" {
        if let Some(all_result) = transport.recheck_all(candidate) {
            match all_result {
                Ok(all) => {
                    outcome.alternatives =
                        closest_alternatives(&response, &all, candidate, rooms, draft);
                }
                Err(_) => outcome.alternatives.clear(),
            }
        } else {
            outcome.alternatives.clear();
        }
    } else {
        outcome.alternatives.clear();
    }
    outcome
}
