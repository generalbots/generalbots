use serde_json::{json, Value};

const AT: &str = "2026-12-15T09:00:00.000Z";
const NEXT: &str = "2026-12-22T09:00:00.000Z";

#[derive(Clone, Debug, PartialEq)]
struct HeldContact {
    name: String,
    exposure: i32,
    limit: i32,
    next_eligible_at: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FrequencySummary {
    eligible_count: i32,
    held_count: i32,
    suppressed_count: i32,
    next_eligible_at: String,
    held: Vec<HeldContact>,
}

#[derive(Clone, Debug, PartialEq)]
struct Preview {
    matched_count: i32,
    suppressed_count: i32,
    frequency: Option<FrequencySummary>,
}

fn applied_preview() -> Preview {
    Preview {
        matched_count: 4,
        suppressed_count: 1,
        frequency: Some(FrequencySummary {
            eligible_count: 2,
            held_count: 1,
            suppressed_count: 1,
            next_eligible_at: NEXT.to_string(),
            held: vec![HeldContact {
                name: "Ana".to_string(),
                exposure: 2,
                limit: 2,
                next_eligible_at: NEXT.to_string(),
            }],
        }),
    }
}

fn roster_preview() -> Preview {
    Preview {
        matched_count: 4,
        suppressed_count: 1,
        frequency: None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PreviewMode {
    Applied,
    Roster,
    Second,
    Deferred,
    Failed,
}

struct CampaignPreviewModel {
    selected: String,
    channel: String,
    schedule: String,
    frequency_enabled: bool,
    frequency_limit: i32,
    frequency_window: i32,
    frequency_state: String,
    frequency_active: bool,
    frequency_status: String,
    fields_disabled: bool,
    preview: Option<Preview>,
    frequency_preview: Option<FrequencySummary>,
    preview_state: String,
    count_text: String,
    excluded_text: String,
    audience_status: String,
    validation_text: String,
    validation_ok: bool,
    request_id: usize,
    previews: Vec<Value>,
    network: Vec<String>,
    mode: PreviewMode,
    pending: Vec<(usize, PreviewMode)>,
}

impl CampaignPreviewModel {
    fn boot() -> Self {
        Self {
            selected: String::new(),
            channel: "email".to_string(),
            schedule: "2026-12-15T09:00".to_string(),
            frequency_enabled: false,
            frequency_limit: 2,
            frequency_window: 7,
            frequency_state: "idle".to_string(),
            frequency_active: false,
            frequency_status: String::new(),
            fields_disabled: true,
            preview: None,
            frequency_preview: None,
            preview_state: "idle".to_string(),
            count_text: "—".to_string(),
            excluded_text: "—".to_string(),
            audience_status: String::new(),
            validation_text: String::new(),
            validation_ok: false,
            request_id: 0,
            previews: Vec::new(),
            network: Vec::new(),
            mode: PreviewMode::Applied,
            pending: Vec::new(),
        }
    }

    fn iso_naive(value: &str) -> String {
        format!("{value}:00.000Z")
    }

    fn set_enabled(&mut self, on: bool) {
        self.frequency_enabled = on;
        self.frequency_active = on;
        self.fields_disabled = !on;
        if on {
            self.frequency_state = "stale".to_string();
            self.frequency_preview = None;
        } else {
            self.frequency_state = "idle".to_string();
            self.frequency_preview = None;
            self.frequency_status.clear();
        }
        self.refresh();
    }

    fn policy(&self) -> Value {
        let limit = if (1..=100).contains(&self.frequency_limit) {
            self.frequency_limit
        } else {
            2
        };
        let days = if (1..=365).contains(&self.frequency_window) {
            self.frequency_window
        } else {
            7
        };
        let channels = if self.channel.is_empty() || self.channel == "multi" {
            Vec::<String>::new()
        } else {
            vec![self.channel.clone()]
        };
        json!({
            "policy_id": format!("rolling:{limit}/{days}d"),
            "limit": limit,
            "window_days": days,
            "channels": channels,
            "delivery_types": ["sent", "delivered"]
        })
    }

    fn request_body(&self) -> Value {
        if !self.frequency_enabled {
            return json!({});
        }
        json!({
            "frequency": self.policy(),
            "scheduled_at": Self::iso_naive(&self.schedule)
        })
    }

    fn refresh(&mut self) {
        if self.selected.is_empty() {
            self.preview_state = "all".to_string();
            self.preview = None;
            self.frequency_preview = None;
            self.count_text = "—".to_string();
            self.excluded_text = "—".to_string();
            self.frequency_state = "idle".to_string();
            self.validate();
            return;
        }
        self.request_id += 1;
        let current = self.request_id;
        let body = self.request_body();
        self.previews.push(json!({"id": self.selected, "body": body}));
        let mode = if self.frequency_enabled {
            self.mode
        } else {
            PreviewMode::Roster
        };
        if mode == PreviewMode::Deferred {
            self.pending.push((current, mode));
            return;
        }
        self.apply_response(current, mode);
    }

    fn resolve_pending(&mut self, request_id: usize, mode: PreviewMode) {
        self.apply_response(request_id, mode);
    }

    fn apply_response(&mut self, request_id: usize, mode: PreviewMode) {
        if request_id != self.request_id {
            return;
        }
        if mode == PreviewMode::Failed {
            self.preview = None;
            self.frequency_preview = None;
            self.preview_state = "unavailable".to_string();
            self.count_text = "—".to_string();
            self.excluded_text = "—".to_string();
            self.frequency_state = "stale".to_string();
            self.frequency_status = "Frequency counts could not be calculated. Scheduling stays blocked until they return.".to_string();
            self.audience_status = "Audience preview is unavailable. Scheduling stays blocked until it returns.".to_string();
            self.validate();
            return;
        }
        let preview = match mode {
            PreviewMode::Applied | PreviewMode::Deferred => applied_preview(),
            PreviewMode::Roster => roster_preview(),
            PreviewMode::Second => Preview {
                matched_count: 4,
                suppressed_count: 1,
                frequency: Some(FrequencySummary {
                    eligible_count: 1,
                    held_count: 2,
                    suppressed_count: 1,
                    next_eligible_at: NEXT.to_string(),
                    held: vec![
                        HeldContact {
                            name: "Ana".to_string(),
                            exposure: 2,
                            limit: 1,
                            next_eligible_at: NEXT.to_string(),
                        },
                        HeldContact {
                            name: "Bea".to_string(),
                            exposure: 1,
                            limit: 1,
                            next_eligible_at: NEXT.to_string(),
                        },
                    ],
                }),
            },
            PreviewMode::Failed => roster_preview(),
        };
        self.preview = Some(preview.clone());
        self.preview_state = "ready".to_string();
        self.frequency_preview = preview.frequency.clone();
        if let Some(frequency) = &preview.frequency {
            self.count_text = frequency.eligible_count.to_string();
            self.frequency_state = "ready".to_string();
            self.frequency_status = format!(
                "{} eligible, {} held by the frequency limit, {} excluded by consent.",
                frequency.eligible_count, frequency.held_count, frequency.suppressed_count
            );
            self.audience_status = format!(
                "Eligibility recalculated: {} eligible, {} held by the frequency limit, {} suppressed.",
                frequency.eligible_count, frequency.held_count, preview.suppressed_count
            );
        } else {
            self.count_text = preview.matched_count.to_string();
            if self.frequency_enabled {
                self.frequency_state = "stale".to_string();
                self.frequency_status = "Frequency counts could not be calculated. Scheduling stays blocked until they return.".to_string();
            }
            self.audience_status = format!(
                "Eligibility recalculated: {} eligible, {} suppressed.",
                preview.matched_count, preview.suppressed_count
            );
        }
        self.excluded_text = preview.suppressed_count.to_string();
        self.validate();
    }

    fn validate(&mut self) -> bool {
        let mut problems = Vec::new();
        if self.preview_state == "denied" {
            problems.push("Audience preview was denied; scheduling is not allowed.");
        }
        if self.preview_state == "unavailable" {
            problems.push("Audience eligibility could not be verified; scheduling is not allowed.");
        }
        if self.frequency_enabled && self.frequency_state == "stale" && self.preview_state != "all" {
            problems.push("Frequency eligibility is out of date. Recalculate before scheduling.");
        }
        self.validation_text = problems.join(" ");
        self.validation_ok = problems.is_empty();
        self.validation_ok
    }

    fn change_channel(&mut self, value: &str) {
        self.channel = value.to_string();
        if self.frequency_active {
            self.frequency_state = "stale".to_string();
            self.refresh();
        }
    }

    fn change_schedule(&mut self, value: &str) {
        self.schedule = value.to_string();
        self.refresh();
    }

    fn open_from_campaign(&mut self, list_id: &str, limit: Option<i32>, days: Option<i32>) {
        self.selected = list_id.to_string();
        if let (Some(limit), Some(days)) = (limit, days) {
            self.frequency_active = true;
            self.frequency_enabled = true;
            self.fields_disabled = false;
            self.frequency_limit = if limit > 0 { limit } else { 2 };
            self.frequency_window = if days > 0 { days } else { 7 };
            self.frequency_state = "stale".to_string();
        } else {
            self.frequency_active = false;
            self.frequency_enabled = false;
            self.fields_disabled = true;
            self.frequency_state = "idle".to_string();
        }
        self.frequency_preview = None;
        self.refresh();
    }

    fn held_text(&self) -> String {
        match &self.frequency_preview {
            Some(frequency) if !frequency.held.is_empty() => frequency
                .held
                .iter()
                .map(|item| {
                    format!(
                        "{} — held by frequency ({} of {}), eligible again at {}.",
                        item.name, item.exposure, item.limit, item.next_eligible_at
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
            _ => String::new(),
        }
    }

    fn save_payload(&self) -> Value {
        let mut metrics = json!({});
        if let Some(preview) = &self.preview {
            let eligible = match &self.frequency_preview {
                Some(frequency) => frequency.eligible_count,
                None => preview.matched_count,
            };
            let mut audience = json!({
                "eligible": eligible,
                "excluded": preview.suppressed_count
            });
            if let Some(frequency) = &self.frequency_preview {
                audience["held"] = json!(frequency.held_count);
            }
            metrics["audience"] = audience;
        }
        if self.frequency_enabled {
            metrics["frequency"] = self.policy();
        }
        json!({
            "name": "Winter launch",
            "campaign_type": self.channel,
            "metrics": metrics,
            "scheduled_at": Self::iso_naive(&self.schedule)
        })
    }
}

#[path = "frequency_preview_policy_counts_and_lifecycle.rs"]
mod frequency_preview_policy_counts_and_lifecycle;
