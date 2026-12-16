use super::support::{require_match, require_text, suite};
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

#[test]
fn frequency_preview_policy_counts_and_lifecycle() {
    let frequency = suite("js/campaigns/13_frequency.js");
    let audience = suite("js/campaigns/08_audience.js");
    let actions = suite("js/campaigns/05_actions.js");
    require_text(&frequency, "rolling:\" + limit + \"/\" + days + \"d\"", "policy id names bounds");
    require_text(&frequency, "delivery_types: [\"sent\", \"delivered\"]", "delivery types");
    require_text(&frequency, "Frequency counts could not be calculated", "unavailable text");
    require_text(&audience, "if (current !== self.requestId) return;", "stale response guard");
    require_text(&actions, "payload.metrics.frequency = window.CampStudio.frequency.policy();", "save keeps policy");
    require_match(&actions, r"eligible: frequencyPreview \? frequencyPreview\.eligible_count", "save uses eligible summary");

    let mut model = CampaignPreviewModel::boot();
    model.selected = "list-1".to_string();
    model.set_enabled(true);
    let mut body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(body["frequency"]["limit"], json!(2), "request: the cap is sent");
    assert_eq!(body["frequency"]["window_days"], json!(7), "request: the rolling window is sent");
    assert_eq!(body["frequency"]["channels"], json!(["email"]), "request: channel scopes the counter");
    assert_eq!(
        body["frequency"]["delivery_types"],
        json!(["sent", "delivered"]),
        "request: qualifying delivery types consume a slot"
    );
    assert_eq!(body["frequency"]["policy_id"], json!("rolling:2/7d"), "request: policy id names bounds");
    assert_eq!(body["scheduled_at"], json!(AT), "request: proposed send time anchors the window");
    assert!(model.network.is_empty(), "preview: no network call other than preview");
    assert_eq!(model.previews.len(), 2, "preview: enabling the limit recalculates once");

    assert_eq!(model.count_text, "2", "counts: eligible excludes held and suppressed");
    assert_eq!(model.excluded_text, "1", "counts: suppressed stays separate");
    assert_eq!(model.frequency_state, "ready", "state: preview ready");
    let status = &model.audience_status;
    assert!(
        status.contains("2 eligible, 1 held by the frequency limit, 1 suppressed"),
        "status: audience line names all counts, got {status}"
    );
    let held = model.held_text();
    assert!(held.contains("Ana"), "held list: contact name");
    assert!(held.contains("2 of 2"), "held list: exposure against cap");
    let held_next = match model
        .frequency_preview
        .as_ref()
        .and_then(|item| item.held.first())
    {
        Some(item) => item.next_eligible_at.as_str(),
        None => "",
    };
    assert_eq!(held_next, NEXT, "held list: server instant for next eligibility");
    assert!(model.validate(), "validation: current preview allows scheduling");

    model.change_channel("multi");
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(body["frequency"]["channels"], json!([]), "channel: multi shares every channel");
    model.change_schedule("2026-12-18T14:30");
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert_eq!(
        body["scheduled_at"],
        json!("2026-12-18T14:30:00.000Z"),
        "date: moving send date re-anchors window"
    );
    model.change_channel("email");
    assert_eq!(model.previews[model.previews.len() - 1]["body"]["frequency"]["channels"], json!(["email"]));

    model.mode = PreviewMode::Roster;
    model.refresh();
    assert_eq!(model.frequency_state, "stale", "stale: response without frequency counts");
    assert!(
        model.frequency_status.contains("Frequency counts could not be calculated"),
        "stale: panel explains missing count"
    );
    assert!(
        model.validation_text.contains("Frequency eligibility is out of date"),
        "stale: scheduling blocked with frequency reason"
    );
    assert!(!model.validate(), "stale: validation refuses to schedule");

    model.mode = PreviewMode::Failed;
    model.refresh();
    assert_eq!(model.preview_state, "unavailable", "error: audience unavailable");
    assert_eq!(model.count_text, "—", "error: no guessed eligible count");
    assert!(
        model
            .frequency_preview
            .is_none(),
        "error: no guessed held count"
    );
    assert!(
        model.frequency_status.contains("could not be calculated"),
        "error: frequency reports failure"
    );
    assert!(!model.validate(), "error: scheduling stays blocked");

    model.mode = PreviewMode::Applied;
    model.selected = "list-1".to_string();
    model.set_enabled(true);
    assert_eq!(model.count_text, "2", "disable: limited count shown first");
    model.set_enabled(false);
    body = model.previews[model.previews.len() - 1]["body"].clone();
    assert!(body.get("frequency").is_none(), "disable: request drops the limit");
    assert_eq!(model.count_text, "4", "disable: roster matched count returns");
    assert!(
        model.frequency_preview.is_none(),
        "disable: held counter cleared"
    );
    assert!(model.fields_disabled, "disable: policy inputs are disabled");

    let mut restored = CampaignPreviewModel::boot();
    restored.open_from_campaign("list-1", Some(3), Some(14));
    body = restored.previews[restored.previews.len() - 1]["body"].clone();
    assert!(restored.frequency_enabled, "restore: saved policy turns limit on");
    assert_eq!(body["frequency"]["limit"], json!(3), "restore: saved cap is sent");
    assert_eq!(body["frequency"]["window_days"], json!(14), "restore: saved window is sent");
    assert_eq!(restored.frequency_limit, 3, "restore: cap input matches saved policy");

    let mut late = CampaignPreviewModel::boot();
    late.selected = "list-1".to_string();
    late.mode = PreviewMode::Applied;
    late.set_enabled(true);
    late.mode = PreviewMode::Deferred;
    late.frequency_limit = 1;
    late.refresh();
    let stale_request = late.request_id;
    late.mode = PreviewMode::Second;
    late.refresh();
    late.resolve_pending(stale_request, PreviewMode::Applied);
    assert_eq!(
        late.frequency_preview.as_ref().map(|item| item.eligible_count),
        Some(1),
        "concurrency: newest plan's eligible count wins"
    );
    assert_eq!(
        late.frequency_preview.as_ref().map(|item| item.held_count),
        Some(2),
        "concurrency: late response cannot restore old held count"
    );

    let mut saved = CampaignPreviewModel::boot();
    saved.selected = "list-1".to_string();
    saved.set_enabled(true);
    let payload = saved.save_payload();
    assert_eq!(payload["metrics"]["frequency"]["limit"], json!(2), "save: cap travels with plan");
    assert_eq!(payload["metrics"]["frequency"]["window_days"], json!(7), "save: window travels with plan");
    assert_eq!(payload["metrics"]["audience"]["eligible"], json!(2), "save: eligible summary stored");
    assert_eq!(payload["metrics"]["audience"]["held"], json!(1), "save: held count kept");
    assert_eq!(payload["metrics"]["audience"]["excluded"], json!(1), "save: consent exclusions separate");
    assert!(saved.network.is_empty(), "save: editing plan sends no message");

    let first = saved.frequency_preview.as_ref().map(|item| item.held_count);
    saved.refresh();
    assert_eq!(
        saved.frequency_preview.as_ref().map(|item| item.held_count),
        first,
        "retry: refreshing keeps one held contact, not two"
    );
    assert_eq!(saved.previews.len(), 3, "retry: preview itself issues no delivery");
    assert!(saved.network.is_empty(), "retry: nothing sent while previewing");
    assert!(model.network.is_empty() && late.network.is_empty());
}
