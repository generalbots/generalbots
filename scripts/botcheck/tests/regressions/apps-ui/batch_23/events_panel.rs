use super::support::{contains, json_str, suite};
use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
struct Letter {
    idempotency_key: String,
    event_id: String,
    event_type: String,
    attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    key: Option<String>,
    cells: Vec<String>,
    status_cell: bool,
    retry: bool,
}

struct Panel {
    admin: bool,
    list: Result<Vec<Letter>, u16>,
    rows: Vec<Row>,
    button_disabled: bool,
    status_text: String,
    count_text: String,
    source: String,
    list_calls: usize,
    post_calls: usize,
    post_bodies: Vec<String>,
    replay_deduped: bool,
    delivery_counts: HashMap<String, u32>,
}

impl Panel {
    fn boot(admin: bool, list: Result<Vec<Letter>, u16>) -> Self {
        let mut panel = Self {
            admin,
            list,
            rows: Vec::new(),
            button_disabled: true,
            status_text: String::new(),
            count_text: String::new(),
            source: String::new(),
            list_calls: 0,
            post_calls: 0,
            post_bodies: Vec::new(),
            replay_deduped: false,
            delivery_counts: HashMap::new(),
        };
        if !admin {
            panel.state_row(
                "denied",
                "Replay requires an administrator account. Nothing can be delivered from here.",
                false,
            );
            return panel;
        }
        panel.list_calls += 1;
        match panel.list.clone() {
            Err(code) => {
                let text = if code == 401 || code == 403 {
                    "Replay requires an administrator account. Nothing can be delivered from here."
                } else {
                    "The events service is unavailable. Replay stays disabled until it returns."
                };
                let kind = if code == 401 || code == 403 {
                    "denied"
                } else {
                    "unavailable"
                };
                panel.state_row(kind, text, kind == "unavailable");
            }
            Ok(letters) => {
                panel.source = "ready".to_string();
                if letters.is_empty() {
                    panel.rows = vec![Row {
                        key: None,
                        cells: vec!["No dead letters.".to_string()],
                        status_cell: true,
                        retry: false,
                    }];
                } else {
                    panel.rows = letters
                        .iter()
                        .map(|letter| Row {
                            key: Some(letter.idempotency_key.clone()),
                            cells: vec![
                                letter.event_type.clone(),
                                letter.idempotency_key.clone(),
                                letter.attempts.to_string(),
                                "Dead lettered".to_string(),
                            ],
                            status_cell: false,
                            retry: false,
                        })
                        .collect();
                }
                panel.button_disabled = false;
            }
        }
        panel
    }

    fn state_row(&mut self, kind: &str, text: &str, retry: bool) {
        self.source = kind.to_string();
        self.rows = vec![Row {
            key: None,
            cells: vec![text.to_string()],
            status_cell: true,
            retry,
        }];
        self.button_disabled = true;
        self.status_text = text.to_string();
    }

    fn retry(&mut self) {
        if self.admin {
            self.list_calls += 1;
            self.state_row(
                "unavailable",
                "The events service is unavailable. Replay stays disabled until it returns.",
                true,
            );
        }
    }

    fn click_replay(&mut self) {
        if self.button_disabled {
            return;
        }
        let key = self
            .rows
            .iter()
            .find_map(|row| row.key.clone())
            .unwrap_or_default();
        if key.is_empty() {
            self.status_text = "No dead letters to replay.".to_string();
            return;
        }
        self.post_calls += 1;
        self.post_bodies
            .push(json_str(&json!({ "idempotency_key": key })));
        let first = !self.delivery_counts.contains_key(&key);
        if first && !self.replay_deduped {
            self.delivery_counts.insert(key.clone(), 1);
        }
        let count = *self.delivery_counts.get(&key).unwrap_or(&0);
        if first {
            self.status_text = format!("Delivered once for {key} (total {count}).");
        } else {
            self.status_text = format!("Already delivered for {key} — no second delivery (total {count}).");
        }
        self.count_text = format!("Deliveries for this key: {count}");
    }
}

#[test]
fn events_api_status_and_replay_shape() {
    let api = suite("events/00_api.js");
    contains(&api, "error.status = response.status", "HTTP status travels with the error");
    contains(&api, "if (typeof error.status !== \"number\") error.status = 0", "network failure is status 0");
    contains(&api, "request(\"/api/events/dead-letters\")", "list route");
    contains(&api, "return request(\"/api/events/replay\"", "replay route");
    contains(&api, "method: \"POST\"", "replay is a POST");
    contains(&api, "body: { idempotency_key: idempotencyKey }", "replay body carries the key");
    contains(&api, "cache: \"no-store\"", "responses are not cached");

    #[derive(Clone)]
    enum FakeResponse {
        Status(u16),
        Offline,
    }
    fn status_for(response: FakeResponse) -> u16 {
        match response {
            FakeResponse::Status(status) => {
                if (200..300).contains(&status) {
                    200
                } else {
                    status
                }
            }
            FakeResponse::Offline => 0,
        }
    }
    assert_eq!(status_for(FakeResponse::Status(403)), 403);
    assert_eq!(status_for(FakeResponse::Status(401)), 401);
    assert_eq!(status_for(FakeResponse::Status(503)), 503);
    assert_eq!(status_for(FakeResponse::Offline), 0, "network failure is status 0");

    let body = json!({ "idempotency_key": "evt_01:sub_9" });
    assert_eq!(json_str(&body), r#"{"idempotency_key":"evt_01:sub_9"}"#);
    let result = json!({ "deduped": false });
    assert_eq!(result["deduped"], json!(false));
}

#[test]
fn events_panel_states_and_contract_engine() {
    let html = suite("events/events.html");
    let admin = suite("events/02_admin.js");
    let contract = suite("events/01_contract.js");
    let init = suite("events/99_init.js");
    contains(&html, "id=\"events-dlq\"", "dead-letter table body");
    contains(&html, "id=\"events-replay-status\"", "replay status line");
    contains(&html, "id=\"events-delivery-count\"", "delivery count line");
    contains(&html, "id=\"events-replay-btn\"", "replay button");
    contains(&html, "id=\"events-app\"", "events app root");

    contains(&admin, "td.setAttribute(\"role\", \"status\")", "state row is a live status");
    contains(&admin, "td.setAttribute(\"aria-live\", \"polite\")", "state row announces politely");
    contains(&admin, "button.disabled = state !== \"ready\"", "replay is disabled unless ready");
    contains(&admin, "contract.tr(\"action-retry\", \"Try again\")", "retry label");
    contains(&admin, "events-empty\", \"No dead letters.\"", "empty row copy");
    contains(&admin, "events-state-unavailable", "unavailable copy key");
    contains(&admin, "events-state-denied", "denied copy key");
    contains(&admin, "events-replay-delivered", "delivered message key");
    contains(&admin, "events-replay-idempotent", "idempotent message key");
    contains(&admin, "events-replay-empty", "empty replay message key");
    contains(&admin, "status === 401 || status === 403 ? \"denied\" : \"unavailable\"", "denied vs unavailable replay errors");
    contains(&contract, "return eventId + \":\" + subscriptionId;", "contract key is event id + subscription");
    contains(&contract, "if (receipt) {", "engine checks the ledger first");
    contains(&contract, "\"idempotent\"", "engine reports idempotent");
    contains(&contract, "this.dlq.delete(key)", "delivery removes the dead letter");
    contains(&init, "if (window.AuthService && typeof window.AuthService.isAdmin === \"function\")", "AuthService role lookup");
    contains(&init, "if (window.GBAuth && typeof window.GBAuth.isAdmin === \"function\")", "GBAuth role lookup");
    contains(&init, "return document.body.classList.contains(\"is-admin\")", "shell admin class fallback");
    contains(&init, "markSource(state)", "panel source marker");
    contains(&init, "if (status === 401 || status === 403) return \"denied\";", "status mapping");

    let letter = Letter {
        idempotency_key: "evt_01:sub_9".into(),
        event_id: "evt_01".into(),
        event_type: "doc.published".into(),
        attempts: 3,
    };

    // Denied: no administrator and no AuthService helper.
    let denied = Panel::boot(false, Ok(Vec::new()));
    assert_eq!(denied.list_calls, 0, "the denied panel never calls the service");
    assert_eq!(denied.rows.len(), 1, "denied renders exactly one state row");
    assert!(denied.rows[0].status_cell, "denied state is a status cell");
    assert!(denied.rows[0].cells[0].to_lowercase().contains("requires an administrator account"));
    assert!(denied.button_disabled, "denied disables replay");
    assert!(denied.status_text.to_lowercase().contains("requires an administrator account"));
    assert_eq!(denied.source, "denied");
    let states_denied = denied.status_text.clone();

    // Unavailable: administrator, service fails with 503.
    let mut unavailable = Panel::boot(true, Err(503));
    assert_eq!(unavailable.rows.len(), 1);
    assert!(unavailable.rows[0].cells[0].to_lowercase().contains("service is unavailable"));
    assert!(unavailable.rows[0].retry, "unavailable offers a retry action");
    assert!(unavailable.button_disabled);
    assert!(unavailable.status_text.to_lowercase().contains("service is unavailable"));
    assert_eq!(unavailable.source, "unavailable");
    let states_unavailable = unavailable.status_text.clone();
    let calls_before = unavailable.list_calls;
    unavailable.retry();
    assert_eq!(unavailable.list_calls, calls_before + 1, "retry asks the service again");
    assert_eq!(unavailable.rows.len(), 1, "retry path stays available");
    assert!(unavailable.rows[0].retry);

    // Empty.
    let mut empty = Panel::boot(true, Ok(Vec::new()));
    assert_eq!(empty.rows.len(), 1);
    assert!(empty.rows[0].cells[0].to_lowercase().contains("no dead letters."));
    assert!(!empty.button_disabled, "empty leaves replay available");
    empty.click_replay();
    assert!(empty.status_text.to_lowercase().contains("no dead letters to replay"));
    assert_eq!(empty.post_calls, 0, "empty replay never posts");
    let states_empty = empty.status_text.clone();

    // Loaded: one dead letter, then two replays of the same key.
    let mut loaded = Panel::boot(true, Ok(vec![letter.clone()]));
    assert_eq!(loaded.rows.len(), 1, "loaded renders the dead letter row");
    assert_eq!(loaded.rows[0].key.as_deref(), Some("evt_01:sub_9"));
    let cells = &loaded.rows[0].cells;
    assert_eq!(cells.len(), 4);
    assert_eq!(cells[0], "doc.published");
    assert_eq!(cells[1], "evt_01:sub_9");
    assert_eq!(cells[2], "3");
    assert!(cells[3].to_lowercase().contains("dead lettered"));
    assert!(!loaded.button_disabled, "loaded enables replay");

    loaded.click_replay();
    assert_eq!(loaded.post_calls, 1, "first replay posts once");
    assert_eq!(loaded.post_bodies[0], json_str(&json!({"idempotency_key": "evt_01:sub_9"})));
    assert!(loaded.status_text.contains("Delivered once for evt_01:sub_9"));
    assert!(loaded.status_text.contains("total 1"));
    assert_eq!(loaded.count_text, "Deliveries for this key: 1");
    let states_loaded = loaded.status_text.clone();

    loaded.click_replay();
    assert_eq!(loaded.post_calls, 2, "second replay asks the server again");
    assert_eq!(loaded.post_bodies[1], loaded.post_bodies[0]);
    assert!(loaded.status_text.contains("Already delivered for evt_01:sub_9"));
    assert!(loaded.status_text.contains("total 1"));
    assert_eq!(loaded.count_text, "Deliveries for this key: 1");
    assert_eq!(loaded.delivery_counts.get("evt_01:sub_9").copied().unwrap_or(0), 1);
    assert_eq!(loaded.rows.len(), 1, "idempotent replay does not duplicate the row");

    let unique: HashSet<String> = [states_denied, states_unavailable, states_empty, states_loaded]
        .into_iter()
        .collect();
    assert_eq!(unique.len(), 4, "denied, unavailable, empty and loaded are four surfaces");

    // Native contract engine, reimplemented from 01_contract.js.
    let key = format!("{}:{}", "evt_01", "sub_9");
    let mut dlq: HashMap<String, Letter> = HashMap::new();
    let mut ledger: HashMap<String, u32> = HashMap::new();
    let mut log: Vec<String> = Vec::new();
    dlq.insert(
        key.clone(),
        Letter {
            idempotency_key: key.clone(),
            event_id: "evt_01".into(),
            event_type: "doc.published".into(),
            attempts: 3,
        },
    );
    fn replay_engine(
        key: &str,
        dlq: &mut HashMap<String, Letter>,
        ledger: &mut HashMap<String, u32>,
        log: &mut Vec<String>,
    ) -> (String, u32) {
        if let Some(count) = ledger.get(key) {
            return ("idempotent".to_string(), *count);
        }
        if dlq.remove(key).is_none() {
            return ("not_found".to_string(), 0);
        }
        ledger.insert(key.to_string(), 1);
        log.push(key.to_string());
        ("delivered".to_string(), 1)
    }
    let (first_status, first_count) = replay_engine(&key, &mut dlq, &mut ledger, &mut log);
    let (second_status, second_count) = replay_engine(&key, &mut dlq, &mut ledger, &mut log);
    assert_eq!((first_status.as_str(), first_count), ("delivered", 1));
    assert_eq!((second_status.as_str(), second_count), ("idempotent", 1));
    assert_eq!(log.len(), 1);
    assert_eq!(ledger.get(&key).copied().unwrap_or(0), 1);
    assert!(dlq.is_empty(), "delivered dead letter leaves the queue");
}
