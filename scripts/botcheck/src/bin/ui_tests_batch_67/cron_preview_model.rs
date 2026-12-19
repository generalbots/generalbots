//! Cron preview debounce, sequence and draft-key model for #3967.

use serde_json::{json, Value};

struct PreviewTimer {
    seq: u64,
    draft_key: String,
    cron: String,
    timezone: String,
}

pub struct PreviewRequest {
    pub url: String,
    pub body: Value,
    seq: u64,
    draft_key: String,
    timezone: String,
}

pub struct CronPreviewModel {
    preset: String,
    cron_input: String,
    title: String,
    goal: String,
    time: String,
    timezone: String,
    error_text: String,
    next_runs: Vec<String>,
    next_runs_tz: String,
    save_disabled: bool,
    editing_id: Option<String>,
    preview_seq: u64,
    timer: Option<PreviewTimer>,
    pub requests: Vec<PreviewRequest>,
}

impl CronPreviewModel {
    pub fn new() -> Self {
        Self {
            preset: "custom".to_string(),
            cron_input: String::new(),
            title: "Nightly audit".to_string(),
            goal: "Audit the ledger".to_string(),
            time: "09:00".to_string(),
            timezone: "UTC".to_string(),
            error_text: String::new(),
            next_runs: Vec::new(),
            next_runs_tz: String::new(),
            save_disabled: true,
            editing_id: None,
            preview_seq: 0,
            timer: None,
            requests: Vec::new(),
        }
    }

    pub fn error_text(&self) -> &str {
        &self.error_text
    }

    pub fn next_runs(&self) -> &[String] {
        &self.next_runs
    }

    pub fn next_runs_tz(&self) -> &str {
        &self.next_runs_tz
    }

    pub fn save_disabled(&self) -> bool {
        self.save_disabled
    }

    pub fn set_timezone(&mut self, timezone: &str) {
        self.timezone = timezone.to_string();
    }

    fn draft_key(&self) -> String {
        match &self.editing_id {
            Some(id) => id.clone(),
            None => "new".to_string(),
        }
    }

    fn build_cron(&self) -> String {
        if self.preset == "custom" {
            return self.cron_input.trim().to_string();
        }
        let mut parts = self.time.split(':');
        let hour = match parts.next() {
            Some(value) => value,
            None => "0",
        };
        let minute = match parts.next() {
            Some(value) => value,
            None => "0",
        };
        if self.preset == "daily" {
            return format!("{minute} {hour} * * *");
        }
        String::new()
    }

    fn invalidate_preview(&mut self) -> u64 {
        self.timer = None;
        self.preview_seq += 1;
        self.preview_seq
    }

    pub fn set_cron(&mut self, value: &str) {
        self.preset = "custom".to_string();
        self.cron_input = value.to_string();
        self.update_cron_preview();
    }

    pub fn update_cron_preview(&mut self) {
        let cron = self.build_cron();
        let timezone = self.timezone.clone();
        let draft_key = self.draft_key();
        let message = validation_message(&self.preset, &cron);
        let seq = self.invalidate_preview();
        self.save_disabled = !message.is_empty()
            || self.title.trim().is_empty()
            || self.goal.trim().is_empty();
        if !message.is_empty() {
            self.error_text = message;
            self.next_runs.clear();
            self.next_runs_tz.clear();
            return;
        }
        self.error_text.clear();
        self.next_runs_tz = format!("Timezone: {timezone}");
        self.timer = Some(PreviewTimer {
            seq,
            draft_key,
            cron,
            timezone,
        });
    }

    pub fn run_timers(&mut self) {
        let Some(timer) = self.timer.take() else {
            return;
        };
        if timer.seq != self.preview_seq {
            return;
        }
        if self.draft_key() != timer.draft_key {
            return;
        }
        if self.build_cron() != timer.cron {
            return;
        }
        self.requests.push(PreviewRequest {
            url: "/api/automations/preview".to_string(),
            body: json!({ "cron_expr": timer.cron, "count": 3 }),
            seq: timer.seq,
            draft_key: timer.draft_key,
            timezone: timer.timezone,
        });
    }

    pub fn resolve_request(&mut self, index: usize, next_runs: &[&str]) {
        let Some(request) = self.requests.get(index) else {
            return;
        };
        let still_current = request.seq == self.preview_seq
            && request.draft_key == self.draft_key();
        if !still_current {
            return;
        }
        let timezone = request.timezone.clone();
        self.next_runs.clear();
        self.next_runs_tz = format!("Timezone: {timezone}");
        for iso in next_runs {
            self.next_runs.push(intl_format(&timezone, iso));
        }
    }

    pub fn open_schedule_modal(&mut self, draft_id: &str) {
        self.editing_id = Some(draft_id.to_string());
        self.invalidate_preview();
        self.error_text.clear();
        self.next_runs.clear();
        self.next_runs_tz.clear();
        self.preset = "daily".to_string();
        self.timezone = "UTC".to_string();
        self.cron_input = self.build_cron();
        self.update_cron_preview();
    }

    pub fn close_schedule_modal(&mut self) {
        self.invalidate_preview();
        self.error_text.clear();
        self.next_runs.clear();
        self.next_runs_tz.clear();
        self.editing_id = None;
    }
}

fn intl_format(timezone: &str, iso: &str) -> String {
    let normalized = if iso.ends_with('Z') && !iso.contains('.') {
        format!("{}.000Z", &iso[..iso.len().saturating_sub(1)])
    } else {
        iso.to_string()
    };
    format!("{timezone}@{normalized}")
}

fn validation_message(preset: &str, cron: &str) -> String {
    if cron.is_empty() {
        if preset == "minutes" {
            return "Every N minutes needs a value between 1 and 59.".to_string();
        }
        if preset == "monthly" || preset == "yearly" {
            return "Day must be between 1 and 31.".to_string();
        }
        return "Choose a repeat option.".to_string();
    }
    let range = cron_range_error(cron);
    if !range.is_empty() {
        return range;
    }
    if !cron_has_values(cron) {
        return "The schedule is invalid.".to_string();
    }
    String::new()
}

fn cron_range_error(expr: &str) -> String {
    let fields: Vec<&str> = expr.trim().split_whitespace().collect();
    if fields.len() != 5 {
        return "A cron expression needs exactly 5 fields.".to_string();
    }
    let ranges = [(0i64, 59i64), (0, 23), (1, 31), (1, 12), (0, 7)];
    for (index, field) in fields.iter().enumerate() {
        let (min, max) = ranges[index];
        for raw in field.split(',') {
            let mut part = raw;
            if let Some(slash) = part.find('/') {
                let step_text = &part[slash + 1..];
                match step_text.parse::<i64>() {
                    Ok(step) if step >= 1 => {}
                    _ => return "Step must be 1 or greater.".to_string(),
                }
                part = &part[..slash];
            }
            if part == "*" {
                continue;
            }
            let (lo_text, hi_text) = match part.find('-') {
                Some(dash) => (&part[..dash], &part[dash + 1..]),
                None => (part, part),
            };
            let lo = match lo_text.parse::<i64>() {
                Ok(value) => value,
                Err(_) => return "Field must be a number.".to_string(),
            };
            let hi = match hi_text.parse::<i64>() {
                Ok(value) => value,
                Err(_) => return "Field must be a number.".to_string(),
            };
            if lo < min || hi > max || lo > hi {
                return format!("Field must be {min}–{max}.");
            }
        }
    }
    String::new()
}

fn cron_has_values(expr: &str) -> bool {
    let fields: Vec<&str> = expr.trim().split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    let domains = [60i64, 24, 31, 12, 7];
    fields.iter().zip(domains).all(|(field, domain)| {
        let mut any = false;
        for raw in field.split(',') {
            let mut part = raw;
            let mut step = 1i64;
            if let Some(slash) = part.find('/') {
                step = match part[slash + 1..].parse::<i64>() {
                    Ok(value) if value >= 1 => value,
                    _ => return false,
                };
                part = &part[..slash];
            }
            let (lo, hi) = if part == "*" || part.is_empty() {
                (0, domain - 1)
            } else if let Some(dash) = part.find('-') {
                match (
                    part[..dash].parse::<i64>(),
                    part[dash + 1..].parse::<i64>(),
                ) {
                    (Ok(lo), Ok(hi)) => (lo, hi),
                    _ => return false,
                }
            } else {
                match part.parse::<i64>() {
                    Ok(value) => (value, if step == 1 { value } else { domain - 1 }),
                    Err(_) => return false,
                }
            };
            if lo < 0 || hi < lo {
                return false;
            }
            let mut value = lo;
            while value <= hi {
                any = true;
                value += step;
            }
        }
        any
    })
}
