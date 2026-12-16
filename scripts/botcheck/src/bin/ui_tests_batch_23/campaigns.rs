use super::support::{contains, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct Campaign {
    id: String,
    name: String,
    campaign_type: String,
    status: String,
    created_at: String,
}

fn campaign_fixture() -> Vec<Campaign> {
    vec![Campaign {
        id: "c1".into(),
        name: "Spring launch".into(),
        campaign_type: "email".into(),
        status: "draft".into(),
        created_at: "2026-12-01T10:00:00Z".into(),
    }]
}

struct CampaignVm {
    root_state: Option<String>,
    body_text: String,
    buttons: Vec<String>,
    list_calls: usize,
    in_flight: bool,
    warns: Vec<String>,
}

impl CampaignVm {
    fn new() -> Self {
        Self {
            root_state: None,
            body_text: "Loading campaigns…".into(),
            buttons: Vec::new(),
            list_calls: 0,
            in_flight: false,
            warns: Vec::new(),
        }
    }

    fn begin_load(&mut self) -> bool {
        if self.in_flight {
            return false;
        }
        self.in_flight = true;
        self.root_state = None;
        self.body_text = "Loading campaigns…".into();
        self.buttons.clear();
        self.list_calls += 1;
        true
    }

    fn finish_load(&mut self, list: Result<Vec<Campaign>, u16>, instagram_fails: bool) {
        self.in_flight = false;
        match list {
            Err(status) if status == 401 || status == 403 => {
                self.root_state = Some("permission".into());
                self.body_text = "You don't have permission to perform this action.".into();
                self.buttons = vec!["Try again".into()];
            }
            Err(_) => {
                self.root_state = Some("error".into());
                self.body_text = "Campaigns are unavailable right now. Nothing was sent.".into();
                self.buttons = vec!["Try again".into()];
            }
            Ok(campaigns) => {
                self.root_state = None;
                self.body_text = campaigns
                    .iter()
                    .map(|campaign| campaign.name.clone())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.buttons.clear();
                if instagram_fails {
                    self.warns
                        .push("Campaigns: Instagram feed unavailable".into());
                }
            }
        }
    }
}

struct Post {
    body: Value,
}

struct PublishVm {
    pending: bool,
    button_disabled: bool,
    aria_busy: String,
    status_display: String,
    status_text: String,
    dialog_display: String,
    notice_text: String,
    publish_calls: usize,
    posts: Vec<Post>,
    key: Option<String>,
    key_seq: usize,
}

impl PublishVm {
    fn new() -> Self {
        Self {
            pending: false,
            button_disabled: false,
            aria_busy: "false".into(),
            status_display: "none".into(),
            status_text: String::new(),
            dialog_display: "flex".into(),
            notice_text: String::new(),
            publish_calls: 0,
            posts: Vec::new(),
            key: None,
            key_seq: 0,
        }
    }

    fn start_publish(&mut self) -> Option<Value> {
        if self.pending {
            return None;
        }
        self.publish_calls += 1;
        self.pending = true;
        self.button_disabled = true;
        self.aria_busy = "true".into();
        self.status_display = "block".into();
        self.status_text = "Publishing…".into();
        if self.key.is_none() {
            self.key_seq += 1;
            self.key = Some(format!("pk-test-{}", self.key_seq));
        }
        let body = json!({
            "list_id": "list-1",
            "channels": ["email"],
            "idempotency_key": self.key.clone().unwrap_or_default(),
        });
        self.posts.push(Post { body: body.clone() });
        Some(body)
    }

    fn settle_success(&mut self, channels: Value) {
        self.pending = false;
        self.button_disabled = false;
        self.aria_busy = "false".into();
        self.status_display = "none".into();
        self.dialog_display = "none".into();
        self.key = None;
        let mut sent = 0i64;
        let mut failed = 0i64;
        let mut skipped = 0i64;
        if let Some(map) = channels.as_object() {
            for row in map.values() {
                sent += row["sent"].as_i64().unwrap_or(0);
                failed += row["failed"].as_i64().unwrap_or(0);
                skipped += row["skipped"].as_i64().unwrap_or(0);
            }
        }
        self.notice_text = format!(
            "Published: {sent} sent, {failed} failed, {skipped} skipped across email."
        );
    }

    fn settle_reject(&mut self, message: &str) {
        self.pending = false;
        self.button_disabled = false;
        self.aria_busy = "false".into();
        self.status_display = "block".into();
        self.status_text = format!("Publish failed: {message}");
    }

    fn settle_failed_response(&mut self, message: &str) {
        self.pending = false;
        self.button_disabled = false;
        self.aria_busy = "false".into();
        self.status_display = "block".into();
        self.status_text = format!("Publish failed: {message}. Nothing was sent.");
    }
}

#[test]
fn campaigns_recovery_contracts_and_load_paths() {
    let recovery = suite("campaigns/campaigns-recovery.js");
    let monitor = suite("js/campaigns/04_monitor.js");
    let actions = suite("js/campaigns/05_actions.js");
    let html = suite("campaigns/campaigns.html");
    let harness = super::support::read("botui/tests/lib/campaigns_harness.js");

    contains(&recovery, "data-gb-state", "load failure marks the app root");
    contains(&recovery, "if (loadInFlight) return loadInFlight", "parallel loads reuse one promise");
    contains(&recovery, "Campaigns are unavailable right now. Nothing was sent.", "campaign failure copy");
    contains(&recovery, "You don't have permission to perform this action.", "permission copy");
    contains(&recovery, "const denied = failure(listFailure)", "denied state uses failure mapping");
    contains(&recovery, "Instagram feed unavailable", "Instagram partial warning");
    contains(&recovery, "if (publishPending) return Promise.resolve()", "publish double-tap guard");
    contains(&recovery, "button.setAttribute(\"aria-busy\", pending ? \"true\" : \"false\")", "publish busy state");
    contains(&recovery, "campaigns-publishing", "publishing label key");
    contains(&recovery, "campaigns-publish-failed", "publish failure key");
    contains(&monitor, "Loading campaigns", "loading row render");
    contains(&monitor, "No campaigns yet", "empty monitor copy");
    contains(&actions, "publishIdempotencyKey", "publish state carries an idempotency key");
    contains(&actions, "if (!st.publishIdempotencyKey) st.publishIdempotencyKey = campaignsPublishKey()", "key generated per publish intent");
    contains(&actions, "idempotency_key: idempotencyKey", "publish body sends key");
    contains(&actions, "if (st.publishIdempotencyKey === idempotencyKey)", "accepted publish rotates key");
    contains(&actions, "campaigns-published-totals", "publish totals summary key");
    contains(&actions, "Nothing was sent.", "failed publish reports nothing sent");
    contains(&html, "data-gb-app=\"campaigns\"", "campaign app root");
    contains(&html, "id=\"studio-monitor-body\"", "monitor body");
    contains(&html, "id=\"studio-publish-btn\"", "publish button");
    contains(&harness, "Spring launch", "campaign fixture name");

    // Failed load paints the error row and a working retry.
    let mut failed = CampaignVm::new();
    assert!(failed.begin_load());
    failed.finish_load(Err(503), false);
    assert_eq!(failed.root_state.as_deref(), Some("error"));
    assert!(failed.body_text.contains("Campaigns are unavailable right now. Nothing was sent."));
    assert!(!failed.body_text.contains("Loading campaigns"));
    assert_eq!(failed.buttons, vec!["Try again".to_string()]);
    assert_eq!(failed.list_calls, 1);
    assert!(failed.begin_load(), "Try again re-runs the list load");
    failed.finish_load(Err(503), false);
    assert_eq!(failed.list_calls, 2);
    assert_eq!(failed.root_state.as_deref(), Some("error"));
    assert_eq!(failed.buttons.len(), 1);

    // Denied load then successful retry.
    let mut denied = CampaignVm::new();
    denied.begin_load();
    denied.finish_load(Err(403), false);
    assert_eq!(denied.root_state.as_deref(), Some("permission"));
    assert!(denied.body_text.contains("permission to perform this action"));
    denied.begin_load();
    denied.finish_load(Ok(campaign_fixture()), false);
    assert_eq!(denied.root_state, None);
    assert!(denied.body_text.contains("Spring launch"));
    assert!(!denied.body_text.contains("Try again"));

    // Parallel loads reuse one in-flight request.
    let mut parallel = CampaignVm::new();
    assert!(parallel.begin_load());
    assert!(!parallel.begin_load(), "second load reuses the in-flight promise");
    assert_eq!(parallel.list_calls, 1);
    assert!(!parallel.begin_load(), "further loads still share the open promise");
    assert_eq!(parallel.list_calls, 1);
    parallel.finish_load(Ok(campaign_fixture()), false);
    assert_eq!(parallel.list_calls, 1);
    assert!(parallel.body_text.contains("Spring launch"));

    // Instagram-only failure keeps the list.
    let mut instagram = CampaignVm::new();
    instagram.begin_load();
    instagram.finish_load(Ok(campaign_fixture()), true);
    assert_eq!(instagram.root_state, None);
    assert!(instagram.body_text.contains("Spring launch"));
    assert!(!instagram.body_text.contains("Loading campaigns"));
    assert!(instagram.warns.iter().any(|line| line.contains("Instagram feed unavailable")));
}

impl CampaignVm {
}

#[test]
fn campaigns_publish_guard_and_idempotency_reimplemented() {
    // Pending guard sends exactly one fan-out.
    let mut vm = PublishVm::new();
    let first = vm.start_publish();
    let second = vm.start_publish();
    assert!(second.is_none());
    assert_eq!(vm.posts.len(), 1, "double tap sends one request");
    let sent = &vm.posts[0].body;
    assert_eq!(sent["list_id"], json!("list-1"));
    assert_eq!(sent["channels"], json!(["email"]));
    let key = sent["idempotency_key"].as_str().unwrap_or("");
    assert!(!key.is_empty(), "publish carries a non-empty idempotency key");
    assert!(vm.button_disabled && vm.aria_busy == "true");
    assert_eq!(vm.status_display, "block");
    assert_eq!(vm.status_text, "Publishing…");
    assert!(first.is_some());
    vm.settle_success(json!({"email": {"sent": 2, "failed": 0, "skipped": 0}}));
    assert_eq!(vm.posts.len(), 1);
    assert!(!vm.button_disabled && vm.aria_busy == "false");
    assert_eq!(vm.dialog_display, "none", "dialog closes after send");
    assert!(vm.notice_text.contains("Published: 2 sent"));

    // Rejected wrapper publish reports inline and retries after settling.
    let mut rejected = PublishVm::new();
    assert!(rejected.start_publish().is_some());
    assert!(rejected.start_publish().is_none());
    assert_eq!(rejected.publish_calls, 1);
    rejected.settle_reject("network");
    assert_eq!(rejected.status_display, "block");
    assert_eq!(rejected.status_text, "Publish failed: network");
    assert!(!rejected.button_disabled);
    assert!(rejected.start_publish().is_some());
    assert_eq!(rejected.publish_calls, 2);

    // Failed HTTP response is honest and re-enables publish.
    let mut failed = PublishVm::new();
    failed.start_publish();
    failed.settle_failed_response("provider down");
    assert_eq!(failed.posts.len(), 1);
    assert_eq!(failed.status_text, "Publish failed: provider down. Nothing was sent.");
    assert!(!failed.button_disabled);

    // A publish retry reuses the same idempotency key and channels.
    let mut retry = PublishVm::new();
    retry.start_publish();
    let failed_key = retry.key.clone();
    retry.settle_failed_response("provider down");
    retry.start_publish();
    assert_eq!(retry.posts.len(), 2);
    assert_eq!(retry.posts[1].body["idempotency_key"], retry.posts[0].body["idempotency_key"]);
    assert_eq!(retry.posts[1].body["channels"], retry.posts[0].body["channels"]);
    assert_eq!(retry.posts[1].body["idempotency_key"], json!(failed_key.clone().unwrap_or_default()));
    retry.settle_success(json!({"email": {"sent": 1, "failed": 0, "skipped": 0}}));
    assert!(retry.notice_text.contains("Published: 1 sent"));
    assert_eq!(retry.key, None, "a completed publish releases the key");

    // Same key replays the server ledger; a new intent generates a new key.
    let mut ledger: HashMap<String, Value> = HashMap::new();
    let mut served = 0;
    let mut seen = PublishVm::new();
    for attempt in 0..3 {
        let body = match seen.start_publish() {
            Some(body) => body,
            None => panic!("publish should start on attempt {attempt}"),
        };
        let key = body["idempotency_key"].as_str().unwrap_or("").to_string();
        if !ledger.contains_key(&key) {
            served += 1;
            ledger.insert(
                key.clone(),
                json!({"channels": {"email": {"sent": 1, "failed": 0, "skipped": 0}}, "deduped": false}),
            );
            if attempt == 0 {
                seen.settle_reject("connection reset after send");
                assert!(seen.status_text.contains("connection reset"));
                continue;
            }
        }
        let response = ledger.get(&key).cloned().unwrap_or(Value::Null);
        seen.settle_success(response["channels"].clone());
        if attempt == 1 {
            assert_eq!(seen.posts.len(), 2);
            assert_eq!(served, 1, "reused key does not fan out twice");
            assert!(seen.notice_text.contains("Published: 1 sent"));
        }
    }
    assert_eq!(seen.posts.len(), 3);
    assert_eq!(served, 2, "two keys mean two publishes");
    assert_ne!(
        seen.posts[2].body["idempotency_key"],
        seen.posts[1].body["idempotency_key"]
    );
}

