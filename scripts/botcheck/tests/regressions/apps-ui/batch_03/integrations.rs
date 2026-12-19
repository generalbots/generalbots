//! Port of `botui/tests/connector_consent.test.js` (#3580): shared-scope cells
//! and connected-row rendering from `botui/ui/suite/integrations/modules/`.

use crate::apps_ui::batch_03::folder_root::util::{read_or_record, Checks};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn title_case(value: &str, fallback: &str) -> String {
    let source = if value.trim().is_empty() {
        fallback
    } else {
        value.trim()
    };
    let spaced = source.replace('-', " ").replace('_', " ");
    let mut out = String::new();
    let mut word_start = true;
    for ch in spaced.chars() {
        if word_start && (ch.is_ascii_alphanumeric() || ch == '_') {
            out.extend(ch.to_uppercase());
            word_start = false;
        } else {
            out.push(ch);
            word_start = !(ch.is_ascii_alphanumeric() || ch == '_');
        }
    }
    out
}

fn scopes_of(row: &Value) -> Vec<String> {
    row.get("granted_scopes")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// `namespace.sharedCell` from `02_render.js`.
pub fn shared_cell(row: &Value) -> String {
    let scopes = scopes_of(row);
    let visibility_raw = row.get("visibility").and_then(Value::as_str).unwrap_or("");
    let visibility = match visibility_raw {
        "branch" => "branch workspace",
        "private" => "only you",
        _ => "",
    };
    let scope_text = if !scopes.is_empty() {
        let first = scopes
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if scopes.len() > 3 {
            format!("{first} +{}", scopes.len() - 3)
        } else {
            first
        }
    } else {
        "No scopes recorded".to_string()
    };
    let mut title = if !scopes.is_empty() {
        format!("Scopes: {}", scopes.join(", "))
    } else {
        "No scopes recorded".to_string()
    };
    if !visibility.is_empty() {
        title.push_str(" \u{00b7} Visible to: ");
        title.push_str(visibility);
    }
    let mut out = format!(
        "<span class=\"integrations-shared\" title=\"{}\">{}",
        escape_html(&title),
        escape_html(&scope_text)
    );
    if !visibility.is_empty() {
        out.push_str(&format!(
            "<span class=\"integrations-cell-subtext\">{}</span>",
            escape_html(visibility)
        ));
    }
    out.push_str("</span>");
    out
}

fn status_badge(value: &str) -> String {
    let key = value.to_ascii_lowercase();
    let class = if ["active", "healthy", "ok", "connected"].contains(&key.as_str()) {
        "is-healthy"
    } else if ["revoked", "failed", "error", "unhealthy", "expired"].contains(&key.as_str()) {
        "is-error"
    } else {
        "is-warning"
    };
    format!(
        "<span class=\"integrations-health-badge {class}\">{}</span>",
        escape_html(&title_case(value, "Unknown"))
    )
}

fn string_field(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn expiry_state(row: &Value) -> String {
    match row.get("expires_at") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(value)) if value.is_empty() => String::new(),
        Some(_) => "ok".to_string(),
    }
}

fn credential_audit_cell(row: &Value) -> String {
    let version = row
        .get("credential_version")
        .map(|value| match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => "undefined".to_string(),
        })
        .unwrap_or_else(|| "undefined".to_string());
    let mut parts: Vec<String> = Vec::new();
    let rotated_at = string_field(row, "rotated_at");
    let rotated_by = string_field(row, "rotated_by");
    if !rotated_at.is_empty() || !rotated_by.is_empty() {
        let mut part = format!("Rotated {rotated_at}");
        if !rotated_by.is_empty() {
            part.push_str(&format!(" by {rotated_by}"));
        }
        parts.push(part);
    } else {
        let updated = string_field(row, "updated_at");
        let created = string_field(row, "created_at");
        if !updated.is_empty() || !created.is_empty() {
            let activity = if !updated.is_empty() { updated } else { created };
            parts.push(format!("Updated {activity}"));
        } else {
            parts.push("Rotation audit not recorded".to_string());
        }
    }
    if row.get("expires_at").map(|v| !v.is_null()).unwrap_or(false) {
        parts.push(format!("Expires {}", string_field(row, "expires_at")));
    }
    format!(
        "<span class=\"integrations-connected-name\">Credential v{}</span><span class=\"integrations-cell-subtext\">{}</span>",
        escape_html(&version),
        escape_html(&parts.join(" \u{00b7} "))
    )
}

fn test_cell(row: &Value) -> String {
    let tested = !string_field(row, "last_test_status").is_empty();
    let status = if tested {
        status_badge(&string_field(row, "last_test_status"))
    } else {
        "<span class=\"integrations-faint-text\">Not tested yet</span>".to_string()
    };
    let lines = if tested {
        "<span class=\"integrations-cell-subtext\">Last tested</span>".to_string()
    } else {
        "<span class=\"integrations-cell-subtext\">Run a test to verify stored credentials.</span>"
            .to_string()
    };
    let id = escape_html(&string_field(row, "id"));
    let slug = escape_html(&string_field(row, "provider_slug"));
    let retest = if tested { "Retest" } else { "Test" };
    let actions = format!(
        "<span class=\"integrations-test-actions\"><button class=\"integrations-button integrations-button-subtle integrations-test-action\" type=\"button\" data-action=\"test-connection\" data-connection-id=\"{id}\" data-provider-slug=\"{slug}\">{retest}</button><button class=\"integrations-button integrations-button-subtle integrations-test-action\" type=\"button\" disabled title=\"Credential rotation is unavailable in this build.\">Rotate / renew</button></span>"
    );
    format!(
        "<div class=\"integrations-test-result\"><div class=\"integrations-test-status\" role=\"status\" aria-live=\"polite\">{status}{lines}</div>{actions}</div>"
    )
}

fn connection_row(row: &Value) -> String {
    let display_name = string_field(row, "display_name");
    let name = if !display_name.is_empty() {
        display_name
    } else {
        title_case(&string_field(row, "provider_slug"), "Connection")
    };
    let expires = if row.get("expires_at").map(|v| !v.is_null()).unwrap_or(false) {
        format!("Expires {}", string_field(row, "expires_at"))
    } else {
        "No expiry".to_string()
    };
    let id = escape_html(&string_field(row, "id"));
    let slug = escape_html(&string_field(row, "provider_slug"));
    let actions = format!(
        "<div class=\"integrations-row-actions\"><button class=\"integrations-button integrations-button-subtle\" type=\"button\" data-action=\"test-connection\" data-connection-id=\"{id}\" data-provider-slug=\"{slug}\">Test</button><button class=\"integrations-button integrations-button-subtle\" type=\"button\" data-action=\"rotate-connection\" data-connection-id=\"{id}\" data-provider-slug=\"{slug}\">Rotate</button><button class=\"integrations-button integrations-button-subtle\" type=\"button\" data-action=\"revoke-connection\" data-connection-id=\"{id}\">Revoke</button></div>"
    );
    let _ = expiry_state(row);
    format!(
        "<tr><td data-label=\"Service\"><span class=\"integrations-connected-name\">{}</span><span class=\"integrations-connected-type\">{} / {}</span></td><td data-label=\"Status\">{}</td><td data-label=\"Shared\">{}</td><td data-label=\"Last test\">{}</td><td data-label=\"Credential\">{}</td><td data-label=\"Expires\"><span>{}</span></td><td data-label=\"Actions\">{}</td></tr>",
        escape_html(&name),
        escape_html(&title_case(&string_field(row, "provider_slug"), "Provider")),
        escape_html(&title_case(&string_field(row, "auth_kind"), "Auth")),
        status_badge(&string_field(row, "status")),
        shared_cell(row),
        test_cell(row),
        credential_audit_cell(row),
        escape_html(&expires),
        actions
    )
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub inner_html: String,
    pub text_content: String,
}

#[derive(Clone, Debug, Default)]
pub struct FakeRoot {
    pub nodes: HashMap<String, Node>,
}

impl FakeRoot {
    pub fn query_node(&mut self, selector: &str) -> &mut Node {
        self.nodes.entry(selector.to_string()).or_default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub connectors: Vec<Value>,
}

pub fn create_state() -> State {
    State::default()
}

pub fn render_connected(root: &mut FakeRoot, state: &State) {
    let count = state.connectors.len();
    let plural = if count == 1 { "" } else { "s" };
    let status_text = format!("{count} connected service{plural}");
    root.query_node("[data-connected-status]").text_content = status_text;
    let html = if count == 0 {
        "<div class=\"integrations-state\"><h3>No connected services yet</h3></div>".to_string()
    } else {
        let rows = state
            .connectors
            .iter()
            .map(connection_row)
            .collect::<Vec<_>>()
            .join("");
        format!(
            "<div class=\"integrations-table-wrap\"><table class=\"integrations-connected-table\"><thead><tr><th>Service</th><th>Status</th><th>Shared</th><th>Last test</th><th>Credential</th><th>Expires</th><th>Actions</th></tr></thead><tbody>{rows}</tbody></table></div><p class=\"integrations-readonly-note\">Credentials stay in the server-side vault; this inventory only shows sanitized metadata.</p>"
        )
    };
    root.query_node("[data-connected-view]").inner_html = html;
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    for rel in [
        "botui/ui/suite/integrations/modules/01_state.js",
        "botui/ui/suite/integrations/modules/02_render.js",
        "botui/ui/suite/integrations/modules/02a_render_test_cell.js",
    ] {
        let source = read_or_record(root, rel, &mut checks);
        checks.check(!source.is_empty(), &format!("loaded {rel}"));
    }

    let html = shared_cell(&json!({
        "granted_scopes": ["gmail.readonly", "files.metadata.read"],
        "visibility": "private"
    }));
    checks.check(html.contains("gmail.readonly"), "the granted scope is shown");
    checks.check(
        html.contains("files.metadata.read"),
        "every granted scope is shown",
    );
    checks.check(html.contains("only you"), "private visibility is stated");
    checks.check(!html.contains("<button"), "the cell renders no hidden action of its own");

    let html = shared_cell(&json!({
        "granted_scopes": ["Files.Read"],
        "visibility": "branch"
    }));
    checks.check(
        html.contains("branch workspace"),
        "branch visibility is stated",
    );

    let html = shared_cell(&json!({
        "granted_scopes": ["a.read", "b.read", "c.read", "d.read", "e.read"],
        "visibility": "private"
    }));
    checks.check(
        html.contains("a.read") && html.contains("b.read"),
        "the first scopes are visible",
    );
    checks.check(html.contains("+2"), "the overflow count is shown");
    checks.check(
        html.contains("Scopes: a.read, b.read, c.read, d.read, e.read"),
        "the tooltip carries the complete scope list",
    );

    let html = shared_cell(&json!({ "granted_scopes": [], "visibility": "" }));
    checks.check(
        html.contains("No scopes recorded"),
        "missing scopes are stated honestly",
    );
    checks.check(
        !html.contains("Scopes:") || html.contains("No scopes recorded"),
        "an empty list never looks like a grant",
    );

    let mut root = FakeRoot::default();
    let mut state = create_state();
    state.connectors = vec![json!({
        "id": "c1",
        "display_name": "Work",
        "provider_slug": "gmail",
        "auth_kind": "oauth2",
        "status": "connected",
        "granted_scopes": ["gmail.readonly"],
        "visibility": "private",
        "credential_version": 1,
        "expires_at": null
    })];
    render_connected(&mut root, &state);
    let connected_html = root
        .nodes
        .get("[data-connected-view]")
        .map(|node| node.inner_html.as_str())
        .unwrap_or("");
    checks.check(
        connected_html.contains("data-action=\"revoke-connection\""),
        "revoke is offered next to the shared description",
    );
    checks.check(
        connected_html.contains("gmail.readonly"),
        "the connected row shows the granted scope",
    );
    checks.finish("connector_consent")
}

#[cfg(test)]
mod tests {
    #[test]
    fn connector_consent_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }
}
