use super::*;
use super::super::date_time::{format_iso_ms, parse_hm, parse_iso_ms, MINUTE_MS};
use serde_json::{json, Value};

impl CalendarRace {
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
