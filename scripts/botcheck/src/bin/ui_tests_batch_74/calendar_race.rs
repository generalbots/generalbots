use super::date_time::{format_iso_ms, parse_hm, parse_iso_ms, MINUTE_MS};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub calendar_ids: Vec<String>,
    pub window_start: String,
    pub window_end: String,
    pub duration_minutes: i64,
    pub buffer_minutes: i64,
    pub day_start_minute: i64,
    pub day_end_minute: i64,
    pub timezone_offset_minutes: i64,
    pub max_slots: i64,
}

impl Query {
    fn to_value(&self) -> Value {
        json!({
            "calendar_ids": self.calendar_ids,
            "window_start": self.window_start,
            "window_end": self.window_end,
            "duration_minutes": self.duration_minutes,
            "buffer_minutes": self.buffer_minutes,
            "day_start_minute": self.day_start_minute,
            "day_end_minute": self.day_end_minute,
            "timezone_offset_minutes": self.timezone_offset_minutes,
            "max_slots": self.max_slots,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RaceRequest {
    pub url: String,
    pub query: Value,
}

#[derive(Clone, Debug)]
struct SearchSnapshot {
    version: i64,
    query: Query,
}

#[derive(Clone, Debug)]
pub struct ResultButton {
    pub start_iso: String,
    pub end_iso: String,
    search: SearchSnapshot,
    query: Query,
}

#[derive(Clone, Debug)]
struct Availability {
    start: String,
    end: String,
    calendar_ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct PendingSave {
    version: i64,
    values: (String, String, String, String),
    start_time: String,
    end_time: String,
    calendar_ids: Vec<String>,
    destination: String,
}

#[derive(Clone, Debug, Default)]
struct Pending {
    search: Option<SearchSnapshot>,
    save: Option<PendingSave>,
    event: bool,
}

pub struct CalendarRace {
    modal_hidden: bool,
    quick_hidden: bool,
    calendars_ready: bool,
    search_version: i64,
    quick_version: i64,
    quick_busy: bool,
    duration: String,
    day_start: String,
    day_end: String,
    status: String,
    quick_status: String,
    title: String,
    quick_start: String,
    quick_end: String,
    availability: Option<Availability>,
    results: Vec<ResultButton>,
    requests: Vec<RaceRequest>,
    pending: Vec<Pending>,
}

impl CalendarRace {
    pub fn new() -> Self {
        Self {
            modal_hidden: true,
            quick_hidden: true,
            calendars_ready: false,
            search_version: 0,
            quick_version: 0,
            quick_busy: false,
            duration: "30".to_string(),
            day_start: "09:00".to_string(),
            day_end: "18:00".to_string(),
            status: String::new(),
            quick_status: String::new(),
            title: String::new(),
            quick_start: String::new(),
            quick_end: String::new(),
            availability: None,
            results: Vec::new(),
            requests: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn open(&mut self) {
        self.modal_hidden = false;
        self.invalidate();
        self.calendars_ready = true;
        self.status.clear();
    }

    pub fn close(&mut self) {
        if self.modal_hidden {
            return;
        }
        self.invalidate();
        self.modal_hidden = true;
    }

    fn invalidate(&mut self) {
        self.search_version += 1;
        self.results.clear();
    }

    fn criteria_changed(&mut self) {
        if self.modal_hidden {
            return;
        }
        self.invalidate();
        self.status = "Search again to see times for these settings.".to_string();
    }

    pub fn edit(&mut self, field: &str, value: &str) {
        match field {
            "duration" => self.duration = value.to_string(),
            "day_start" => self.day_start = value.to_string(),
            "day_end" => self.day_end = value.to_string(),
            _ => {}
        }
        self.criteria_changed();
    }

    fn minutes_from_input(value: &str) -> Option<i64> {
        let (hour, minute) = parse_hm(value)?;
        if hour > 24 || (hour == 24 && minute > 0) {
            return None;
        }
        Some(hour as i64 * 60 + minute as i64)
    }

    fn criteria(&self) -> Option<Query> {
        let duration = self.duration.parse::<i64>().ok()?;
        if !(1..=1440).contains(&duration) {
            return None;
        }
        let earliest = Self::minutes_from_input(&self.day_start)?;
        let latest = Self::minutes_from_input(&self.day_end)?;
        if latest <= earliest {
            return None;
        }
        Some(Query {
            calendar_ids: vec!["primary".to_string()],
            window_start: "2026-12-16T00:00:00.000Z".to_string(),
            window_end: "2026-12-17T00:00:00.000Z".to_string(),
            duration_minutes: duration,
            buffer_minutes: 0,
            day_start_minute: earliest,
            day_end_minute: latest,
            timezone_offset_minutes: 0,
            max_slots: 20,
        })
    }

    fn is_current(&mut self, search: &SearchSnapshot) -> bool {
        if self.modal_hidden || search.version != self.search_version {
            return false;
        }
        match self.criteria() {
            Some(active) if active == search.query => true,
            _ => {
                self.criteria_changed();
                false
            }
        }
    }

    pub fn submit(&mut self) -> Option<usize> {
        if self.modal_hidden || !self.calendars_ready {
            return None;
        }
        self.invalidate();
        let query = match self.criteria() {
            Some(query) => query,
            None => {
                self.status = "Select a calendar, enter a duration from 1 to 1440 minutes, and set the latest time after the earliest.".to_string();
                return None;
            }
        };
        if query.calendar_ids.is_empty() {
            return None;
        }
        let snapshot = SearchSnapshot {
            version: self.search_version,
            query: query.clone(),
        };
        self.status = "Searching…".to_string();
        let index = self.requests.len();
        self.requests.push(RaceRequest {
            url: "/api/calendar/free-slots".to_string(),
            query: query.to_value(),
        });
        self.pending.push(Pending {
            search: Some(snapshot),
            save: None,
            event: false,
        });
        Some(index)
    }

    fn render(&mut self, slots: &[(String, String)], search: &SearchSnapshot) {
        let query = &search.query;
        let window_start = parse_iso_ms(&query.window_start);
        let window_end = parse_iso_ms(&query.window_end);
        for (slot_start, slot_end) in slots {
            let available_start = match parse_iso_ms(slot_start) {
                Some(value) => value,
                None => continue,
            };
            let available_end = match parse_iso_ms(slot_end) {
                Some(value) => value,
                None => continue,
            };
            let start = ((available_start + MINUTE_MS - 1) / MINUTE_MS) * MINUTE_MS;
            let end = start + query.duration_minutes * MINUTE_MS;
            let within_start = match window_start {
                Some(limit) => start >= limit,
                None => false,
            };
            let within_end = match window_end {
                Some(limit) => end <= limit,
                None => false,
            };
            if !(within_start && within_end && end <= available_end) {
                continue;
            }
            self.results.push(ResultButton {
                start_iso: format_iso_ms(start),
                end_iso: format_iso_ms(end),
                search: search.clone(),
                query: query.clone(),
            });
        }
        if self.results.is_empty() {
            self.status = "No shared free slot in this window".to_string();
        } else {
            self.status = format!(
                "{} free windows across 1 calendars",
                self.results.len()
            );
        }
    }

    pub fn resolve_search(&mut self, index: usize, slots: Vec<(String, String)>, searched: usize) {
        let search = match self.pending.get(index).and_then(|entry| entry.search.clone()) {
            Some(snapshot) => snapshot,
            None => return,
        };
        if !self.is_current(&search) {
            return;
        }
        if searched != search.query.calendar_ids.len() {
            self.status = "Could not search for free slots".to_string();
            return;
        }
        self.render(&slots, &search);
    }

    pub fn reject_search(&mut self, index: usize) {
        let search = match self.pending.get(index).and_then(|entry| entry.search.clone()) {
            Some(snapshot) => snapshot,
            None => return,
        };
        if self.is_current(&search) {
            self.status = "Could not search for free slots".to_string();
        }
    }

    pub fn first_result(&self) -> Option<ResultButton> {
        self.results.first().cloned()
    }

    pub fn click_result(&mut self, button: &ResultButton) -> bool {
        if !self.is_current(&button.search) {
            return false;
        }
        self.close();
        self.quick_version += 1;
        self.availability = Some(Availability {
            start: button.start_iso.clone(),
            end: button.end_iso.clone(),
            calendar_ids: button.query.calendar_ids.clone(),
        });
        self.title.clear();
        self.quick_start = naive_local(&button.start_iso);
        self.quick_end = naive_local(&button.end_iso);
        self.quick_status.clear();
        self.quick_hidden = false;
        self.quick_busy = false;
        true
    }

    pub fn set_quick_title(&mut self, value: &str) {
        self.title = value.to_string();
    }

    fn quick_values(&self) -> (String, String, String, String) {
        (
            self.title.trim().to_string(),
            self.quick_start.clone(),
            self.quick_end.clone(),
            "primary".to_string(),
        )
    }

    pub fn save(&mut self) -> Option<usize> {
        if self.quick_busy {
            return None;
        }
        let values = self.quick_values();
        if values.0.is_empty() {
            self.quick_status = "Add a title".to_string();
            return None;
        }
        let availability = match self.availability.clone() {
            Some(value) => value,
            None => {
                self.quick_status = "The end must be after the start".to_string();
                return None;
            }
        };
        if self.quick_start >= self.quick_end {
            self.quick_status = "The end must be after the start".to_string();
            return None;
        }
        self.quick_busy = true;
        self.quick_status = "Checking availability…".to_string();
        let mut ids: Vec<String> = Vec::new();
        for id in availability
            .calendar_ids
            .iter()
            .cloned()
            .chain(std::iter::once("primary".to_string()))
        {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let start_ms = match parse_iso_ms(&availability.start) {
            Some(value) => value,
            None => {
                self.quick_busy = false;
                return None;
            }
        };
        let end_ms = match parse_iso_ms(&availability.end) {
            Some(value) => value,
            None => {
                self.quick_busy = false;
                return None;
            }
        };
        let duration = (end_ms - start_ms) / MINUTE_MS;
        let query = json!({
            "calendar_ids": ids,
            "window_start": availability.start,
            "window_end": availability.end,
            "timezone_offset_minutes": 0,
            "duration_minutes": duration,
            "max_slots": 1
        });
        let index = self.requests.len();
        self.requests.push(RaceRequest {
            url: "/api/calendar/free-slots".to_string(),
            query,
        });
        self.pending.push(Pending {
            search: None,
            save: Some(PendingSave {
                version: self.quick_version,
                values,
                start_time: availability.start.clone(),
                end_time: availability.end.clone(),
                calendar_ids: ids,
                destination: "primary".to_string(),
            }),
            event: false,
        });
        Some(index)
    }

    pub fn resolve_check(
        &mut self,
        index: usize,
        free_slots: &[(String, String)],
        searched: i64,
    ) -> Option<usize> {
        let save = match self.pending.get(index).and_then(|entry| entry.save.clone()) {
            Some(value) => value,
            None => return None,
        };
        let expected = {
            let mut ids: Vec<String> = Vec::new();
            for id in save
                .calendar_ids
                .iter()
                .cloned()
                .chain(std::iter::once(save.destination.clone()))
            {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids.len() as i64
        };
        let window_start = parse_iso_ms(&save.start_time);
        let window_end = parse_iso_ms(&save.end_time);
        let free = searched > 0
            && (save.calendar_ids.is_empty() || searched == expected)
            && free_slots.iter().any(|(start, end)| {
                parse_iso_ms(start) == window_start && parse_iso_ms(end) == window_end
            });
        if save.version != self.quick_version {
            return None;
        }
        if save.values != self.quick_values() {
            self.quick_status =
                "Your draft changed during the check. Save again to check the new details.".to_string();
            self.quick_busy = false;
            return None;
        }
        if !free {
            self.quick_status =
                "This time is no longer free. Change the time and save again. Your draft is still here."
                    .to_string();
            self.quick_busy = false;
            return None;
        }
        self.quick_status = "Saving…".to_string();
        let body = json!({
            "title": save.values.0,
            "start_time": save.start_time,
            "end_time": save.end_time,
            "all_day": false,
            "attendees": [],
            "organizer": "user",
            "calendar_id": "primary",
            "notify": "never"
        });
        let event_index = self.requests.len();
        self.requests.push(RaceRequest {
            url: "/api/calendar/events".to_string(),
            query: body,
        });
        self.pending.push(Pending {
            search: None,
            save: None,
            event: true,
        });
        Some(event_index)
    }

    pub fn resolve_event(&mut self, index: usize) -> bool {
        let is_event = match self.pending.get(index) {
            Some(entry) => entry.event,
            None => false,
        };
        if !is_event {
            return false;
        }
        self.quick_version += 1;
        self.quick_busy = false;
        self.availability = None;
        self.quick_hidden = true;
        true
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn quick_status(&self) -> &str {
        &self.quick_status
    }

    pub fn quick_start(&self) -> &str {
        &self.quick_start
    }

    pub fn quick_end(&self) -> &str {
        &self.quick_end
    }

    pub fn quick_title(&self) -> &str {
        &self.title
    }

    pub fn quick_hidden(&self) -> bool {
        self.quick_hidden
    }

    pub fn modal_hidden(&self) -> bool {
        self.modal_hidden
    }

    pub fn results_len(&self) -> usize {
        self.results.len()
    }

    pub fn request_count(&self) -> usize {
        self.requests.len()
    }

    pub fn request(&self, index: usize) -> Option<&RaceRequest> {
        self.requests.get(index)
    }
}

fn naive_local(iso: &str) -> String {
    if iso.len() >= 16 {
        iso[0..16].to_string()
    } else {
        iso.to_string()
    }
}
