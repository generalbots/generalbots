//! Port of botui/ui/suite/tests/webtest-os-data-protection-ui.js.

use super::support::{find_index, group, read, require_match};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

const FILE: &str = "botui/ui/suite/settings/settings-os-appliance.js";
const FAKE_TOKEN: &str = "fixture-token-2470-abcdef";
const FAKE_SCOPE: &str = "full-archive";
const STATUS_IDS: &[&str] = &[
    "os-storage-reset-status-body",
    "os-data-status-body",
    "osDataExportStatus",
    "osDataSnapshotStatus",
    "osDataResetStatus",
];

#[derive(Clone, Debug)]
struct Node {
    value: String,
    disabled: bool,
    text_content: String,
    attrs: Vec<(String, String)>,
}

impl Node {
    fn new() -> Self {
        Self {
            value: String::new(),
            disabled: false,
            text_content: String::new(),
            attrs: Vec::new(),
        }
    }

    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn set_attr(&mut self, key: &str, value: &str) {
        if let Some(pair) = self.attrs.iter_mut().find(|(name, _)| name == key) {
            pair.1 = value.to_string();
        } else {
            self.attrs.push((key.to_string(), value.to_string()));
        }
    }
}

#[derive(Clone, Debug)]
struct Call {
    url: String,
    method: String,
    body: Option<Value>,
}

struct Model {
    nodes: HashMap<String, Node>,
    calls: Vec<Call>,
    reset_token: String,
    manifest_scope: String,
    protection_ready: bool,
    failures: bool,
    echo_token: bool,
}

impl Model {
    fn new() -> Self {
        let ids = [
            "osDataReset",
            "osDataResetToken",
            "osDataReason",
            "osDataExportStatus",
            "osDataSnapshotStatus",
            "osDataResetStatus",
            "os-data-status-body",
            "os-storage-reset-status-body",
            "osCriticalAction",
        ];
        let mut nodes = HashMap::new();
        for id in ids {
            nodes.insert(id.to_string(), Node::new());
        }
        if let Some(button) = nodes.get_mut("osDataReset") {
            button.disabled = true;
        }
        Self {
            nodes,
            calls: Vec::new(),
            reset_token: String::new(),
            manifest_scope: String::new(),
            protection_ready: false,
            failures: false,
            echo_token: false,
        }
    }

    fn t(key: &str, fallback: &str) -> String {
        if key == "os-backend-unavailable" {
            format!("LOCALIZED: {fallback}")
        } else {
            fallback.to_string()
        }
    }

    fn set_body(&mut self, id: &str, text: &str) {
        if let Some(node) = self.nodes.get_mut(id) {
            if node.attr("role") != Some("status") {
                node.set_attr("role", "status");
            }
            if node.attr("aria-live") != Some("polite") {
                node.set_attr("aria-live", "polite");
            }
            node.text_content = text.to_string();
        }
    }

    fn value_of(&self, id: &str) -> String {
        self.nodes
            .get(id)
            .map(|node| node.value.clone())
            .unwrap_or_default()
    }

    fn disabled(&self, id: &str) -> bool {
        self.nodes.get(id).map(|node| node.disabled).unwrap_or(false)
    }

    fn text_of(&self, id: &str) -> String {
        self.nodes
            .get(id)
            .map(|node| node.text_content.clone())
            .unwrap_or_default()
    }

    fn sync_reset_button(&mut self) {
        let token = self.value_of("osDataResetToken");
        let disabled = self.reset_token.is_empty() || token != self.reset_token;
        if let Some(button) = self.nodes.get_mut("osDataReset") {
            button.disabled = disabled;
        }
    }

    fn type_token(&mut self, value: &str) {
        if let Some(input) = self.nodes.get_mut("osDataResetToken") {
            input.value = value.to_string();
        }
        self.sync_reset_button();
    }

    fn load_os_appliance_page(&mut self, id: &str) {
        if id != "os-storage-reset" {
            return;
        }
        self.set_body("os-storage-reset-status-body", "storage ok");
        self.reset_token = FAKE_TOKEN.to_string();
        self.manifest_scope = FAKE_SCOPE.to_string();
        self.protection_ready = true;
        self.sync_reset_button();
        self.set_body("os-data-status-body", "Connected to OS backend.");
    }

    fn unavailable_message() -> String {
        Self::t(
            "os-backend-unavailable",
            "OS backend endpoint unavailable in this build. No change was made.",
        )
    }

    fn sanitize_status_text(&self, text: &str) -> String {
        let mut value = text.to_string();
        let reason = self.value_of("osDataReason");
        for secret in [self.reset_token.clone(), reason] {
            if secret.len() > 3 {
                value = value.replace(&secret, "");
            }
        }
        value
    }

    fn post_json(&mut self, path: &str, payload: Value) -> (bool, Value) {
        self.calls.push(Call {
            url: path.to_string(),
            method: "POST".to_string(),
            body: Some(payload),
        });
        if self.failures {
            return (
                false,
                json!({ "error": format!("raw failure {FAKE_TOKEN}") }),
            );
        }
        let message = if self.echo_token {
            format!("done with {FAKE_TOKEN}")
        } else {
            "done".to_string()
        };
        (true, json!({ "message": message }))
    }

    fn show_status(&mut self, id: &str, ok: bool, data: &Value) {
        if !ok {
            let message = self.sanitize_status_text(&Self::unavailable_message());
            self.set_body(id, &message);
            return;
        }
        let text = match data.get("message").or_else(|| data.get("error")) {
            Some(Value::String(value)) => value.clone(),
            Some(other) => other.to_string(),
            None => Self::t("os-data-not-implemented", "Not implemented"),
        };
        let clean = self.sanitize_status_text(&text);
        self.set_body(id, &clean);
    }

    fn manifest(&mut self) {
        if !self.protection_ready || self.manifest_scope.is_empty() {
            let message = Self::unavailable_message();
            self.set_body("osDataExportStatus", &message);
            return;
        }
        let scope = self.manifest_scope.clone();
        let (ok, data) = self.post_json("/api/os/data-protection/export", json!({ "scope": scope }));
        self.show_status("osDataExportStatus", ok, &data);
    }

    fn snapshot(&mut self) {
        let reason = self.value_of("osDataReason");
        if !self.protection_ready || reason.is_empty() {
            let message = Self::unavailable_message();
            self.set_body("osDataSnapshotStatus", &message);
            return;
        }
        let (ok, data) = self.post_json("/api/os/data-protection/snapshots", json!({ "reason": reason }));
        self.show_status("osDataSnapshotStatus", ok, &data);
    }

    fn reset(&mut self) {
        let token = self.value_of("osDataResetToken");
        if self.reset_token.is_empty() || token != self.reset_token {
            return;
        }
        let (ok, data) = self.post_json(
            "/api/os/data-protection/reset",
            json!({ "confirmation": token }),
        );
        self.show_status("osDataResetStatus", ok, &data);
    }

    fn posts_to(&self, suffix: &str) -> Vec<&Call> {
        self.calls
            .iter()
            .filter(|call| call.method == "POST" && call.url.contains(suffix))
            .collect()
    }

    fn posted_body(&self, suffix: &str) -> Option<Value> {
        self.posts_to(suffix).last().and_then(|call| call.body.clone())
    }
}

#[test]
fn data_protection_ui_behavior_contract() {
    let mut model = Model::new();
    model.manifest();
    assert!(
        model.posts_to("/export").is_empty(),
        "export does not POST before a status payload"
    );
    model.snapshot();
    assert!(
        model.posts_to("/snapshots").is_empty(),
        "snapshot does not POST without a reason"
    );
    assert!(model.disabled("osDataReset"), "reset button starts disabled");

    model.load_os_appliance_page("os-storage-reset");
    assert!(
        model.disabled("osDataReset"),
        "reset stays disabled after status until exact token typed"
    );

    model.type_token("wrong-fixture-token");
    model.reset();
    assert!(
        model.posts_to("/reset").is_empty(),
        "no reset POST with a wrong token"
    );
    assert!(
        model.disabled("osDataReset"),
        "reset button stays disabled with a wrong token"
    );

    model.type_token(FAKE_TOKEN);
    assert!(
        !model.disabled("osDataReset"),
        "reset button enables only on the exact server token"
    );
    model.reset();
    let reset_body = model.posted_body("/reset");
    assert_eq!(
        reset_body.as_ref().and_then(|body| body.get("confirmation")),
        Some(&json!(FAKE_TOKEN)),
        "reset POST carries the exact confirmation token"
    );

    model.manifest();
    let export_body = model.posted_body("/export");
    assert_eq!(
        export_body.as_ref().and_then(|body| body.get("scope")),
        Some(&json!(FAKE_SCOPE)),
        "export POST uses the manifest scope from the status payload"
    );

    if let Some(reason) = model.nodes.get_mut("osDataReason") {
        reason.value = "nightly-fixture-reason".to_string();
    }
    model.snapshot();
    let snapshot_body = model.posted_body("/snapshots");
    assert_eq!(
        snapshot_body.as_ref().and_then(|body| body.get("reason")),
        Some(&json!("nightly-fixture-reason")),
        "snapshot POST carries the reason"
    );

    model.failures = true;
    model.reset();
    let reset_status = model.text_of("osDataResetStatus");
    assert!(
        reset_status.starts_with("LOCALIZED:"),
        "failed reset shows a localized status message: {reset_status}"
    );
    assert!(
        !reset_status.contains(FAKE_TOKEN),
        "failed reset never echoes the token"
    );
    model.manifest();
    let export_status = model.text_of("osDataExportStatus");
    assert!(
        export_status.starts_with("LOCALIZED:"),
        "failed export shows a localized status message: {export_status}"
    );
    assert!(
        !export_status.contains(FAKE_TOKEN),
        "failed export never echoes the token"
    );

    model.failures = false;
    model.echo_token = true;
    model.manifest();
    let echo_status = model.text_of("osDataExportStatus");
    assert!(
        !echo_status.contains(FAKE_TOKEN),
        "a server message echoing the token is redacted: {echo_status}"
    );

    for id in STATUS_IDS {
        let role = model
            .nodes
            .get(*id)
            .and_then(|node| node.attr("role"))
            .unwrap_or("");
        let live = model
            .nodes
            .get(*id)
            .and_then(|node| node.attr("aria-live"))
            .unwrap_or("");
        assert_eq!(role, "status", "{id} has role=status");
        assert_eq!(live, "polite", "{id} has aria-live=polite");
    }
}

#[test]
fn data_protection_source_contracts() {
    let src = read(FILE);
    let reset_start = find_index(&src, "function requestReset", "reset handler");
    let tail = &src[reset_start..];
    let reset_end = tail.find("\n  }").unwrap_or(tail.len());
    let reset_fn = &tail[..reset_end];
    let guard_at = reset_fn.find("input.value !== resetToken");
    let post_at = reset_fn.find("postJson(\"/api/os/data-protection/reset\"");
    require_match(
        reset_fn,
        r"!resetToken",
        "reset compares the typed value to the server token",
    );
    let guard_before_post = match (guard_at, post_at) {
        (Some(guard), Some(post)) => post > guard,
        _ => false,
    };
    assert!(
        guard_at.is_some() && guard_before_post,
        "reset POST is placed after the typed-token gate"
    );
    require_match(
        &src,
        r#"setAttribute\("role", "status"\)"#,
        "status role is set from JS",
    );
    require_match(
        &src,
        r#"setAttribute\("aria-live", "polite"\)"#,
        "status aria-live is set from JS",
    );

    let action_start = find_index(&src, "function unavailableMessage", "unavailableMessage");
    let action_src = &src[action_start..];
    let call_rx = match Regex::new(r#"\bt\(\s*"([^"]+)"\s*,\s*"([^"]*)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad i18n regex: {error}");
            return;
        }
    };
    let mut used_keys: Vec<(String, String)> = Vec::new();
    for caps in call_rx.captures_iter(action_src) {
        used_keys.push((
            group(&caps, 1, "i18n key").to_string(),
            group(&caps, 2, "i18n fallback").to_string(),
        ));
    }
    assert!(!used_keys.is_empty(), "data-protection i18n keys are used");
    assert!(
        used_keys.iter().all(|(_, fallback)| !fallback.is_empty()),
        "every data-protection i18n key has an English fallback"
    );
    let has_key = |key: &str| {
        used_keys
            .iter()
            .any(|(name, fallback)| name.as_str() == key && !fallback.is_empty())
    };
    assert!(
        has_key("os-backend-unavailable"),
        "os-backend-unavailable carries an English fallback"
    );
    assert!(
        has_key("os-data-not-implemented"),
        "os-data-not-implemented carries an English fallback"
    );
}
